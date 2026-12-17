// ui/src/drawing/DrawingLayer.jsx and `.ork-drawing-*` of ui/styles/drawing.css: the drawings of the workspace, over the
// cards and under the tool bars. Armed (draw tool): every left press on the canvas draws one item of the pill's tool; the
// tool stays armed. Not armed: only the strokes take presses; a press selects one and a drag moves it. A selected drawing
// shows its box with eight resize handles and a rotation handle, or, for a line or an arrow, its two end handles. Each
// drag is drawn live and stored once, on release (drawing.patch). The items are drawn as the page draws its svg: the same
// paths, rasterised by resvg (Skia's geometry) into one picture of the part of the view they cover.
// Entry points (called by canvas/ through `View`): `pressed`, `moved`, `released`, `paint`, `remove`, `restore`, `paste`, `touched`.
use super::bind::{Binding, Target, binding_at, connection_of, resolved};
use super::model::{self, Item, P, Spec, absolute, bounds_of, centre_of, endpoint_moved_to, item_from_stroke, moved_by, patched, resized_by, rotated_by, shapes_of, transform_of, unrotate};
use super::recognise::{head_for, recognise};
use super::shapes::is_shape;
use crate::App;
use crate::canvas::{Frame, Scene, js_round};
use crate::menu::{Item as Row, Menu, Outcome};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Id, Mesh, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
    epaint::{TextShape, Vertex},
    text::{LayoutJob, TextFormat},
};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};

/// The state of the layer and of the pill, kept by the canvas (`Canvas::drawing`).
#[derive(Default)]
pub struct Layer {
    pub state: model::DrawState,
    draft: Option<Draft>,
    /// The patches of the items being moved, resized, rotated or reshaped, drawn live.
    live: Vec<(String, Value)>,
    /// The binding an arrow end being drawn or dragged would take (U17).
    hover: Option<Binding>,
    edit: Option<Edit>,
    /// The shape whose text is being written, and the text of its field.
    pub editing: Option<String>,
    text: String,
    field: Option<Rect>,
    menu: Option<(Menu, String)>,
    menu_on_up: Option<String>,
    /// The popover of the pill that is open: shapes, color, pattern, fill, radius (and the custom colour picker).
    pub open: Option<&'static str>,
    pub picking: bool,
    /// Where the pill and its popover were drawn last: a press there does not end the text being written.
    pub pill: Vec<Rect>,
    /// Own (owner report 2026-12-16, BUGS #577): each change of the drawings (made, moved, restyled, removed, pasted) as
    /// they were and as they are (`model::changed`), one step of the canvas's Ctrl+Z each (drained by the canvas).
    pub undo: Vec<(Vec<Value>, Vec<Value>)>,
    picture: Option<(u64, TextureHandle)>,
    pub icons: std::collections::HashMap<(String, u32, u32, u32), TextureHandle>,
    /// Own (BUGS #428): the drawings the eraser went over while it is held (removed at its release).
    erasing: Option<Vec<String>>,
    /// Own (BUGS #428): where a text box was just placed: its field opens once the store has it.
    pending_text: Option<P>,
}

struct Draft {
    samples: Vec<P>,
    from: Option<Binding>,
    to: Option<Binding>,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    Move,
    Resize(&'static str),
    Rotate,
    End(bool),
}

struct Edit {
    items: Vec<Item>,
    start: P,
    how: How,
}

/// What the canvas tells the layer: the workspace on screen, its camera, whether the draw tool is armed, the selection.
pub struct View<'a> {
    pub layer: &'a mut Layer,
    pub scene: &'a Scene,
    pub origin: (f64, f64),
    pub zoom: f64,
    pub armed: bool,
    /// Own (BUGS #429): the pencil is on (its bar shows), whatever its tool; `armed` is a tool that draws or erases.
    pub mode: bool,
    pub selected: &'a mut Vec<String>,
    pub overlays: &'a [Rect],
}

impl View<'_> {
    pub fn to_screen(&self, p: P) -> Pos2 {
        self.scene.rect.min + Vec2::new(((p[0] - self.origin.0) * self.zoom) as f32, ((p[1] - self.origin.1) * self.zoom) as f32)
    }
    fn to_canvas(&self, p: Pos2) -> P {
        [self.origin.0 + (p.x - self.scene.rect.left()) as f64 / self.zoom, self.origin.1 + (p.y - self.scene.rect.top()) as f64 / self.zoom]
    }
    fn ws_id(&self) -> String {
        self.scene.id.clone()
    }
    /// The items as stored, back to front, each with its live patch: what every edit is computed from.
    fn stored(&self) -> Vec<Item> {
        let mut all: Vec<Item> = self.scene.ws["drawings"].as_array().into_iter().flatten().map(|v| match self.layer.live.iter().find(|(id, _)| v["id"] == id.as_str()) {
            Some((_, patch)) => Item::of(&patched(v, patch)),
            None => Item::of(v),
        }).collect();
        all.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
        all
    }
    /// What an arrow end may bind to: the closed shapes (topmost first), then every card (a band by its whole frame),
    /// topmost first, then the groups of two or more cards by their dashed frame.
    fn targets(&self, stored: &[Item]) -> Vec<Target> {
        let mut out: Vec<Target> = stored.iter().rev().filter(|i| is_shape(&i.tool)).map(|i| Target { r#ref: json!({ "drawingId": i.id }), frame: bounds_of(i) }).collect();
        out.extend(self.scene.cards.iter().rev().map(|(n, f)| Target { r#ref: json!({ "nodeId": n["id"] }), frame: *f }));
        for group in self.scene.ws["groups"].as_array().into_iter().flatten() {
            let frames: Vec<Frame> = self.scene.ws["nodes"].as_array().into_iter().flatten().filter(|n| n["groupId"] == group["id"]).map(|n| self.frame_of_node(n)).collect();
            if frames.len() < 2 {
                continue;
            }
            let x = frames.iter().map(|f| f.x).fold(f64::INFINITY, f64::min) - 16.0;
            let y = frames.iter().map(|f| f.y).fold(f64::INFINITY, f64::min) - 16.0;
            let right = frames.iter().map(|f| f.x + f.width).fold(f64::NEG_INFINITY, f64::max) + 16.0;
            let bottom = frames.iter().map(|f| f.y + f.height).fold(f64::NEG_INFINITY, f64::max) + 16.0;
            out.push(Target { r#ref: json!({ "groupId": group["id"] }), frame: Frame { x, y, width: right - x, height: bottom - y } });
        }
        out
    }
    /// A card where the canvas draws it (a member of a band or a stack where its holder is).
    fn frame_of_node(&self, node: &Value) -> Frame {
        let id = node["id"].as_str().unwrap_or_default();
        let shown = self.scene.members.get(id).map_or(id, String::as_str);
        self.scene.cards.iter().find(|(n, _)| n["id"] == shown).map_or_else(|| Frame::of(&node["frame"]), |(_, f)| *f)
    }
    /// The items as drawn: a bound arrow's ends moved to where their targets are now.
    fn items(&self, stored: &[Item], targets: &[Target]) -> Vec<Item> {
        let frame_of = |c: &Value| targets.iter().find(|t| ["drawingId", "nodeId", "groupId"].iter().any(|k| c[k].is_string() && t.r#ref[k] == c[k])).map(|t| t.frame);
        let erased = |i: &&Item| self.layer.erasing.as_ref().is_some_and(|e| e.contains(&i.id));
        stored.iter().filter(|i| !erased(i)).map(|i| resolved(i, frame_of)).collect()
    }
    fn only<'b>(&self, items: &'b [Item]) -> Option<&'b Item> {
        match self.selected.as_slice() {
            [one] => items.iter().find(|i| i.id == *one),
            _ => None,
        }
    }
}

/// An arrow end at a canvas point: the binding it takes, never one to the arrow itself (`self_id`).
fn bind_end(targets: &[Target], point: P, self_id: Option<&str>) -> Option<Binding> {
    let own: Vec<Target> = targets.iter().filter(|t| self_id.is_none_or(|s| t.r#ref["drawingId"] != s)).cloned().collect();
    binding_at(point, &own)
}

// ---- selection chrome --------------------------------------------------------------------------------------------

/// The handles of the one selected drawing, in the order the page stacks them: (centre on screen, diameter, what).
/// `.ork-drawing-box` is the box on screen, turned with the item; its children sit in its padding box (1 px inside the
/// border): 16 px resize handles at the corners and side middles, the 24 px rotation handle 22 px above the top middle.
/// A line or an arrow has two 20 px end handles instead.
fn handles(v: &View, item: &Item) -> Vec<(Pos2, f32, How)> {
    if model::endpoint_tool(&item.tool) {
        let ends = absolute(item);
        return vec![(v.to_screen(ends[0]), 20.0, How::End(false)), (v.to_screen(ends[ends.len() - 1]), 20.0, How::End(true))];
    }
    if item.is_locked {
        return vec![];
    }
    let (r, turn) = screen_box(v, item);
    let at = |fx: f32, y: f32| turn(Pos2::new(r.left() + 1.0 + (r.width() - 2.0) * fx, y));
    let mut out: Vec<(Pos2, f32, How)> = model::HANDLES.iter().map(|h| {
        let fx = match h.as_bytes()[1] { b'l' => 0.0, b'c' => 0.5, _ => 1.0 };
        let fy = match h.as_bytes()[0] { b't' => 0.0, b'm' => 0.5, _ => 1.0 };
        (at(fx, r.top() + 1.0 + (r.height() - 2.0) * fy), 16.0, How::Resize(h))
    }).collect();
    out.push((at(0.5, r.top() + 1.0 - 35.0 + 12.0), 24.0, How::Rotate));
    out
}

/// The box of an item on screen (unturned) and the turn of a screen point about its centre by the item's rotation.
fn screen_box(v: &View, item: &Item) -> (Rect, impl Fn(Pos2) -> Pos2 + use<>) {
    let b = bounds_of(item);
    let r = Rect::from_min_size(v.to_screen([b.x, b.y]), Vec2::new((b.width * v.zoom) as f32, (b.height * v.zoom) as f32));
    let (c, (s, k)) = (r.center(), (item.rotation as f32).sin_cos());
    (r, move |p: Pos2| c + Vec2::new((p.x - c.x) * k - (p.y - c.y) * s, (p.x - c.x) * s + (p.y - c.y) * k))
}

/// The middle of a 1 px border inside the box, turned.
fn border(r: Rect, turn: &impl Fn(Pos2) -> Pos2) -> Vec<Pos2> {
    vec![turn(r.left_top() + Vec2::splat(0.5)), turn(r.right_top() + Vec2::new(-0.5, 0.5)), turn(r.right_bottom() - Vec2::splat(0.5)), turn(r.left_bottom() + Vec2::new(0.5, -0.5))]
}

fn handle_at(v: &View, items: &[Item], p: Pos2) -> Option<(String, How)> {
    if v.armed {
        return None;
    }
    let only = v.only(items)?;
    handles(v, only).into_iter().rev().find(|(c, d, _)| c.distance(p) <= d / 2.0).map(|(_, _, how)| (only.id.clone(), how))
}

/// The topmost drawing whose stroke (half its drawn width + 4 px) or, filled, whose inside is under a canvas point: the
/// wide line the page lays over each item to take its presses (`.ork-drawing-hit`).
fn stroke_at(items: &[Item], p: P, zoom: f64) -> Option<&Item> {
    items.iter().rev().find(|item| {
        let specs = shapes_of(item);
        let Some(first) = specs.iter().find(|s| s.clip.is_none() && s.fill.is_none()).or(specs.last()) else { return false };
        let q = unrotate(item, p);
        let reach = ((if item.tool == "highlighter" { item.line_width * 4.0 } else { item.line_width }) + 8.0 / zoom) / 2.0;
        ((item.filled() || item.tool == "text") && model::inside(&first.path, q)) || first.path.subs.iter().any(|s| s.windows(2).any(|w| model::segment_distance(q, w[0], w[1]) <= reach))
    })
}

// ---- gestures ----------------------------------------------------------------------------------------------------

/// A press on the canvas (after its overlays and the middle button): answers whether the layer took it.
pub fn pressed(v: &mut View, p: Pos2, button: PointerButton) -> bool {
    if v.layer.field.is_some_and(|f| f.contains(p)) {
        return true;
    }
    let stored = v.stored();
    let targets = v.targets(&stored);
    let items = v.items(&stored, &targets);
    let at = v.to_canvas(p);
    if v.armed {
        if button != PointerButton::Primary {
            return false;
        }
        // BUGS #428: the eraser takes every drawing it goes over, removed at the release.
        if v.layer.state.tool == "eraser" {
            v.layer.erasing = Some(stroke_at(&items, at, v.zoom).map(|i| vec![i.id.clone()]).unwrap_or_default());
            return true;
        }
        let mut samples = vec![at];
        let from = if v.layer.state.tool == "arrow" { bind_end(&targets, at, None) } else { None };
        if let Some(b) = &from {
            samples[0] = b.point;
        }
        v.layer.draft = Some(Draft { samples, from, to: None });
        return true;
    }
    if let Some((id, how)) = handle_at(v, &items, p) {
        if button == PointerButton::Primary
            && let Some(own) = stored.iter().find(|i| i.id == id && !i.is_locked)
        {
            v.layer.edit = Some(Edit { items: vec![own.clone()], start: at, how });
        }
        return true;
    }
    let Some(item) = stroke_at(&items, at, v.zoom) else { return false };
    let id = item.id.clone();
    match button {
        PointerButton::Primary => {
            // A press on a drawing already among several selected moves them all; otherwise it selects that one.
            let group: Vec<Item> = if v.selected.contains(&id) && v.selected.len() > 1 {
                items.iter().filter(|i| v.selected.contains(&i.id)).filter_map(|i| stored.iter().find(|s| s.id == i.id).cloned()).collect()
            } else {
                stored.iter().filter(|s| s.id == id).cloned().collect()
            };
            if group.len() == 1 {
                *v.selected = vec![id];
            }
            let group: Vec<Item> = group.into_iter().filter(|i| !i.is_locked).collect();
            if !group.is_empty() {
                v.layer.edit = Some(Edit { items: group, start: at, how: How::Move });
            }
            true
        }
        // The right button on a stroke opens its menu (contextmenu, at the release).
        PointerButton::Secondary => {
            *v.selected = vec![id.clone()];
            v.layer.menu_on_up = Some(id);
            true
        }
        _ => false,
    }
}

/// A move of the pointer while a press of the layer is held: the stroke grows, or the held items follow, drawn live.
pub fn moved(v: &mut View, p: Pos2) {
    if v.layer.erasing.is_some() {
        let stored = v.stored();
        let targets = v.targets(&stored);
        let items = v.items(&stored, &targets);
        if let Some(id) = stroke_at(&items, v.to_canvas(p), v.zoom).map(|i| i.id.clone()) {
            v.layer.erasing.get_or_insert_with(Vec::new).push(id);
        }
        return;
    }
    if v.layer.draft.is_none() && v.layer.edit.is_none() {
        return;
    }
    let at = v.to_canvas(p);
    let stored = v.stored();
    let targets = v.targets(&stored);
    let arrow = v.layer.state.tool == "arrow";
    if let Some(d) = &mut v.layer.draft {
        d.samples.push(at);
        if arrow {
            d.to = bind_end(&targets, at, None);
            if let Some(b) = &d.to {
                *d.samples.last_mut().unwrap() = b.point;
            }
            v.layer.hover = d.to.clone();
        }
        return;
    }
    let Some(edit) = &v.layer.edit else { return };
    let (dx, dy) = (at[0] - edit.start[0], at[1] - edit.start[1]);
    let mut hover = None;
    let live: Vec<(String, Value)> = edit.items.iter().filter_map(|one| {
        let patch = match edit.how {
            How::Move => (js_round(dx) != 0.0 || js_round(dy) != 0.0).then(|| moved_by(one, dx, dy))?,
            How::Resize(h) => resized_by(one, h, dx, dy),
            How::Rotate => rotated_by(one, edit.start, at),
            How::End(end) => {
                let bound = if one.tool == "arrow" { bind_end(&targets, at, Some(&one.id)) } else { None };
                let to = bound.as_ref().map_or(at, |b| b.point);
                let mut patch = endpoint_moved_to(one, end, to);
                if one.tool == "arrow" {
                    patch[if end { "targetConnection" } else { "sourceConnection" }] = connection_of(bound.as_ref());
                }
                hover = bound;
                patch
            }
        };
        Some((one.id.clone(), patch))
    }).collect();
    v.layer.hover = hover;
    v.layer.live = live;
}

/// The release of a press of the layer: the stroke, or the patches of the drag, are stored. Answers whether it was one.
pub fn released(app: &mut App, v: &mut View, p: Pos2, button: PointerButton) -> bool {
    if button == PointerButton::Secondary
        && let Some(id) = v.layer.menu_on_up.take()
    {
        v.layer.menu = Some((Menu::new(p), id));
        return true;
    }
    if button != PointerButton::Primary {
        return false;
    }
    if let Some(ids) = v.layer.erasing.take() {
        if !ids.is_empty() {
            remove(v.layer, app, &v.scene.ws, &ids);
        }
        return true;
    }
    // Own (BUGS #577): what the release stored (a stroke, a text box, the patches of a drag) is one step of Ctrl+Z.
    let ws = v.ws_id();
    let before = drawings_of(app, &ws);
    let took = store_release(app, v, ws.clone());
    note(v.layer, app, &ws, before);
    took
}

fn store_release(app: &mut App, v: &mut View, ws: String) -> bool {
    if let Some(draft) = v.layer.draft.take() {
        v.layer.hover = None;
        let state = v.layer.state.clone();
        // Desenho Inteligente: a ">" drawn at an end of a line already there turns that line into an arrow (U14).
        if state.tool == "smart" && recognise(&draft.samples).is_none() {
            let stored = v.stored();
            let lines: Vec<(String, P, P)> = stored.iter().filter(|i| i.tool == "line" && !i.is_locked).map(|i| {
                let ends = absolute(i);
                (i.id.clone(), ends[0], ends[ends.len() - 1])
            }).collect();
            if let Some((id, at_end)) = head_for(&draft.samples, &lines)
                && let Some(line) = stored.iter().find(|i| i.id == id)
            {
                let mut points = line.raw["points"].as_array().cloned().unwrap_or_default();
                if !at_end {
                    points.reverse();
                }
                let _ = app.store.change("drawing.patch", &ws, vec![json!(id), json!({ "tool": "arrow", "points": points })]);
                return true;
            }
        }
        // BUGS #428: a click of the text tool places a box of one line there and opens its field.
        let typed = (state.tool == "text").then(|| item_from_stroke(&state, &draft.samples).unwrap_or_else(|| {
            let at = [js_round(draft.samples[0][0]), js_round(draft.samples[0][1] - 20.0)];
            json!({ "tool": "text", "color": state.color, "lineWidth": model::num(state.line_width), "opacity": 1, "origin": at, "size": [240, 40], "originalSize": [240, 40],
                "points": [[0, 0], [240, 40]], "rotation": 0, "strokePattern": state.stroke_pattern, "textFontSize": 20, "isLocked": false, "textContent": "" })
        }));
        if let Some(item) = typed {
            v.layer.pending_text = item["origin"].as_array().and_then(|o| Some([o.first()?.as_f64()?, o.get(1)?.as_f64()?]));
            let _ = app.store.change("drawing.create", &ws, vec![item]);
            give_back(v);
            return true;
        }
        if let Some(mut item) = item_from_stroke(&state, &draft.samples) {
            if state.tool == "arrow" {
                if draft.from.is_some() {
                    item["sourceConnection"] = connection_of(draft.from.as_ref());
                }
                if draft.to.is_some() {
                    item["targetConnection"] = connection_of(draft.to.as_ref());
                }
            }
            let _ = app.store.change("drawing.create", &ws, vec![item]);
            give_back(v);
        }
        return true;
    }
    if v.layer.edit.take().is_some() {
        v.layer.hover = None;
        for (id, patch) in std::mem::take(&mut v.layer.live) {
            let _ = app.store.change("drawing.patch", &ws, vec![json!(id), patch]);
        }
        return true;
    }
    false
}

/// Own (BUGS #429): as Excalidraw, a shape, a line, an arrow or a text drawn gives the select tool back unless the lock
/// is on; the hand-drawn tools and the eraser stay.
fn give_back(v: &mut View) {
    let s = &mut v.layer.state;
    if !s.lock && !matches!(s.tool, "pen" | "brush" | "smart" | "highlighter" | "eraser") {
        s.tool = "select";
    }
}

/// The drawings a box on the canvas touches (owner, U13: a box over every drawing selected none).
pub fn touched(ws: &Value, a: &Frame) -> Vec<String> {
    ws["drawings"].as_array().into_iter().flatten().map(Item::of).filter(|i| {
        let f = bounds_of(i);
        f.x < a.x + a.width && f.x + f.width > a.x && f.y < a.y + a.height && f.y + f.height > a.y
    }).map(|i| i.id).collect()
}

/// Removes the drawings among `ids` at once (no question, as observed), remembered for Ctrl+Z; answers the other ids.
pub fn remove(layer: &mut Layer, app: &mut App, ws: &Value, ids: &[String]) -> Vec<String> {
    let all = ws["drawings"].as_array().cloned().unwrap_or_default();
    let gone: Vec<Value> = all.into_iter().filter(|d| ids.iter().any(|id| d["id"] == id.as_str())).collect();
    if !gone.is_empty() {
        let list: Vec<Value> = gone.iter().map(|d| d["id"].clone()).collect();
        layer.undo.push((gone, vec![]));
        let _ = app.store.change("drawing.deleteMany", ws["id"].as_str().unwrap_or_default(), vec![json!(list)]);
    }
    ids.iter().filter(|id| !ws["drawings"].as_array().into_iter().flatten().any(|d| d["id"] == id.as_str())).cloned().collect()
}

/// The drawings of a workspace as the store has them now.
pub(super) fn drawings_of(app: &App, ws_id: &str) -> Vec<Value> {
    app.store.state.workspaces.iter().find(|w| w["id"] == ws_id).and_then(|w| w["drawings"].as_array().cloned()).unwrap_or_default()
}

/// Own (owner report 2026-12-16, BUGS #577): what the store's changes since `before` did to the drawings, one step of Ctrl+Z.
pub fn note(layer: &mut Layer, app: &App, ws_id: &str, before: Vec<Value>) {
    let (was, now) = model::changed(&before, &drawings_of(app, ws_id));
    if !was.is_empty() || !now.is_empty() {
        layer.undo.push((was, now));
    }
}

/// Ctrl+Z (or Ctrl+Shift+Z) of a step of the drawings (BUGS #577): the store goes from `from` back to `to`. An item made
/// again comes back under a new id from the host, at the place it had among the others: answers (old id, new id) of each.
pub fn restore(app: &mut App, ws_id: &str, from: &[Value], to: &[Value]) -> Vec<(Value, Value)> {
    let (gone, made, patches) = model::undo_plan(from, to);
    if !gone.is_empty() {
        let _ = app.store.change("drawing.deleteMany", ws_id, vec![json!(gone)]);
    }
    for (id, patch) in patches {
        let _ = app.store.change("drawing.patch", ws_id, vec![id, patch]);
    }
    let mut renamed = vec![];
    for item in made {
        let mut fields = item.clone();
        let z = fields.as_object_mut().and_then(|o| { o.remove("id"); o.remove("zIndex") });
        let before = drawings_of(app, ws_id);
        let Ok(shown) = app.store.change("drawing.create", ws_id, vec![fields]) else { continue };
        let Some(made) = shown["drawings"].as_array().into_iter().flatten().find(|d| !before.iter().any(|b| b["id"] == d["id"])).cloned() else { continue };
        if let Some(z) = z.as_ref().filter(|z| z.is_i64() && made["zIndex"] != **z) {
            let _ = app.store.change("drawing.patch", ws_id, vec![made["id"].clone(), json!({ "zIndex": z })]);
        }
        renamed.push((item["id"].clone(), made["id"].clone()));
    }
    renamed
}

/// Own (BUGS #577): Ctrl+V of drawings copied with Ctrl+C (`model::clip_of`): made at `at`, one step of Ctrl+Z. Answers
/// their ids, to select them, or None when the text is not drawings.
pub fn paste(layer: &mut Layer, app: &mut App, ws_id: &str, text: &str, at: P) -> Option<Vec<String>> {
    let items = model::pasted(text, at)?;
    let before = drawings_of(app, ws_id);
    for item in items {
        let _ = app.store.change("drawing.create", ws_id, vec![item]);
    }
    let made: Vec<String> = drawings_of(app, ws_id).iter().filter(|d| !before.iter().any(|b| b["id"] == d["id"])).filter_map(|d| d["id"].as_str().map(str::to_owned)).collect();
    note(layer, app, ws_id, before);
    Some(made)
}

// ---- painting ----------------------------------------------------------------------------------------------------

/// The text of a shape: on a solid fill white (own), otherwise the colour of the shape.
fn ink_of(item: &Item) -> Color32 {
    if item.fill_style.as_deref() == Some("solidOpaque") { Color32::WHITE } else { crate::draw::css_color(&item.color).unwrap_or(Color32::BLACK) }
}

fn safe_color(c: &str) -> &str {
    if c.len() <= 9 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit()) { c } else { "#000000" }
}

/// The svg of the items (and the stroke being drawn), as the page writes it, through `transform` onto the picture.
fn svg_of(items: &[Item], preview: Option<&Item>, transform: &str, size: [u32; 2]) -> String {
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}"><g transform="{transform}">"#, size[0], size[1]);
    let mut clips = 0;
    let mut spec = |out: &mut String, s: &Spec| {
        let mut path = format!(r#"<path d="{}" fill="{}""#, s.path.d, s.fill.as_deref().map_or("none", safe_color));
        if let Some(o) = s.fill_opacity {
            path += &format!(r#" fill-opacity="{o}""#);
        }
        path += &format!(r#" stroke="{}""#, s.stroke.as_deref().map_or("none", safe_color));
        for (name, value) in [("stroke-opacity", s.stroke_opacity), ("stroke-width", s.stroke_width)] {
            if let Some(x) = value {
                path += &format!(r#" {name}="{x}""#);
            }
        }
        if let Some(d) = &s.dash {
            path += &format!(r#" stroke-dasharray="{d}""#);
        }
        if s.cap_round {
            path += r#" stroke-linecap="round""#;
        }
        if s.join_round {
            path += r#" stroke-linejoin="round""#;
        }
        path += "/>";
        match &s.clip {
            // A shape spec with `clip` (hatch lines) is drawn inside a clipPath of that outline, as observed.
            Some(clip) => {
                clips += 1;
                *out += &format!(r#"<clipPath id="c{clips}"><path d="{clip}"/></clipPath><g clip-path="url(#c{clips})">{path}</g>"#);
            }
            None => *out += &path,
        }
    };
    for item in items {
        out += &match transform_of(item) {
            Some(t) => format!(r#"<g transform="{t}">"#),
            None => "<g>".into(),
        };
        for s in shapes_of(item) {
            spec(&mut out, &s);
        }
        out += "</g>";
    }
    if let Some(item) = preview {
        for s in shapes_of(item) {
            spec(&mut out, &s);
        }
    }
    out + "</g></svg>"
}

/// The part of the canvas an item covers on screen: its points turned with it, grown by what its stroke can reach.
fn screen_bounds(v: &View, item: &Item) -> Rect {
    let c = centre_of(item);
    let (s, k) = item.rotation.sin_cos();
    let reach = ((6.0 * item.line_width * if item.tool == "highlighter" { 4.0 } else { 1.0 } + 4.0) * v.zoom) as f32;
    let b = bounds_of(item);
    let pts = absolute(item).into_iter().chain([[b.x, b.y], [b.x + b.width, b.y + b.height]]);
    let mut r = Rect::NOTHING;
    for p in pts {
        let q = [c[0] + (p[0] - c[0]) * k - (p[1] - c[1]) * s, c[1] + (p[0] - c[0]) * s + (p[1] - c[1]) * k];
        r.extend_with(v.to_screen(q));
    }
    r.expand(reach)
}

/// Rasterises the items into the picture of the view and paints it (a grid mesh, so the floors view can bend it).
fn picture(ui: &egui::Ui, v: &mut View, items: &[Item], preview: Option<&Item>) {
    let ppp = ui.ctx().pixels_per_point();
    let mut cover = Rect::NOTHING;
    for item in items.iter().chain(preview) {
        cover = cover.union(screen_bounds(v, item));
    }
    let cover = cover.intersect(v.scene.rect);
    if !cover.is_positive() {
        return;
    }
    let (x0, y0) = ((cover.left() * ppp).floor(), (cover.top() * ppp).floor());
    let size = [((cover.right() * ppp).ceil() - x0) as u32, ((cover.bottom() * ppp).ceil() - y0) as u32];
    let z = v.zoom * ppp as f64;
    let (tx, ty) = (v.scene.rect.left() as f64 * ppp as f64 - x0 as f64 - v.origin.0 * z, v.scene.rect.top() as f64 * ppp as f64 - y0 as f64 - v.origin.1 * z);
    let svg = svg_of(items, preview, &format!("translate({tx} {ty}) scale({z})"), size);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut hasher);
    let key = hasher.finish();
    if v.layer.picture.as_ref().is_none_or(|(k, _)| *k != key) {
        let Some(image) = raster(&svg, size) else { return };
        let (k, handle) = v.layer.picture.get_or_insert_with(|| (key, ui.ctx().load_texture("ork-drawings", egui::ColorImage::filled([1, 1], Color32::TRANSPARENT), TextureOptions::LINEAR)));
        crate::webview::mask(handle.id(), &image); // webview: a portal page under the drawings is hidden only where they are inked
        handle.set(image, TextureOptions::LINEAR);
        *k = key;
    }
    let Some((_, handle)) = &v.layer.picture else { return };
    let at = Rect::from_min_size(Pos2::new(x0 / ppp, y0 / ppp), Vec2::new(size[0] as f32, size[1] as f32) / ppp);
    let mut mesh = Mesh::with_texture(handle.id());
    const N: u32 = 16;
    for j in 0..=N {
        for i in 0..=N {
            let uv = Pos2::new(i as f32 / N as f32, j as f32 / N as f32);
            mesh.vertices.push(Vertex { pos: at.min + at.size() * uv.to_vec2(), uv, color: Color32::WHITE });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = j * (N + 1) + i;
            mesh.add_triangle(a, a + 1, a + N + 2);
            mesh.add_triangle(a, a + N + 2, a + N + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn raster(svg: &str, size: [u32; 2]) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size[0], size[1])?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([size[0] as usize, size[1] as usize], pixmap.data()))
}

/// The font of the text in a shape: `system-ui, sans-serif` (Segoe UI), 1.2 of its size a line.
fn label_job(ui: &egui::Ui, text: &str, item: &Item, zoom: f32, width: f32) -> LayoutJob {
    let size = item.text_font_size as f32 * zoom;
    let (family, _) = crate::editor::family(ui, "Segoe UI", 0);
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::new(size, family), color: ink_of(item), line_height: Some(size * 1.2), ..Default::default() });
    job.wrap.max_width = width.max(1.0);
    job.halign = Align::Center;
    job
}

/// The text inside a shape (U15), drawn centred in its box, 16 narrower, in its colour; the lines that do not fit the
/// height of the box are not drawn.
fn label(ui: &egui::Ui, v: &View, item: &Item, text: &str) {
    let z = v.zoom as f32;
    let b = bounds_of(item);
    let line = item.text_font_size as f32 * 1.2 * z;
    let job = label_job(ui, text, item, z, (b.width as f32 - 16.0) * z);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let fits = ((b.height as f32 * z / line).floor()).max(1.0) * line;
    let span = galley.size().y.min(fits);
    let (r, turn) = screen_box(v, item);
    let top = r.center().y - span / 2.0;
    let pos = turn(Pos2::new(r.center().x, top));
    let shape = TextShape::new(pos, galley, ink_of(item)).with_angle(item.rotation as f32);
    // ponytail: a turned text is not cut to its box (a clip is upright); upright, it is cut to the box and the lines that fit.
    let clip = if item.rotation == 0.0 { r.intersect(Rect::from_x_y_ranges(r.x_range(), top..=top + span)) } else { ui.clip_rect() };
    ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())).add(shape);
}

/// The layer, after the cards and the boxes of the canvas: the picture, the texts in the shapes, the selection chrome, the
/// target of an arrow end, the field of a shape's text, and the menu of a stroke. `hit` registers a widget of the canvas
/// (canvas/mod.rs `classify`): the armed layer, the handles and the stroke under the pointer take the presses there.
pub fn paint(app: &mut App, ui: &mut egui::Ui, v: &mut View, hit: &mut dyn FnMut(&egui::Ui, Rect, Id, Sense) -> Response) {
    let t = app.theme;
    let stored = v.stored();
    let targets = v.targets(&stored);
    let items = v.items(&stored, &targets);
    let preview = v.layer.draft.as_ref().and_then(|d| item_from_stroke(&v.layer.state, &d.samples)).map(|i| Item::of(&i));
    picture(ui, v, &items, preview.as_ref());
    for item in &items {
        if let Some(text) = item.text_content.as_deref().filter(|s| !s.is_empty())
            && (is_shape(&item.tool) || item.tool == "text")
            && v.layer.editing.as_deref() != Some(item.id.as_str())
        {
            label(ui, v, item, text);
        }
    }
    let accent = t.accent;
    let painter = ui.painter().clone();
    let pointer = ui.ctx().pointer_latest_pos();
    let base = Id::NULL.with("ork-drawing-layer");
    // The selection chrome, in screen px: the box turned with the item, as observed (run vela-td5).
    if !v.armed {
        if let Some(only) = v.only(&items).cloned() {
            if !model::endpoint_tool(&only.tool) {
                // `.ork-drawing-box`: 1 px of the accent inside the box.
                let (r, turn) = screen_box(v, &only);
                painter.add(Shape::closed_line(border(r, &turn), Stroke::new(1.0, accent)));
                if !only.is_locked {
                    // The stem of the rotation handle: 1 x 24 from 22 above the top middle, under the handles.
                    let x = r.center().x;
                    painter.add(Shape::line(vec![turn(Pos2::new(x, r.top() + 1.0 - 23.0)), turn(Pos2::new(x, r.top() + 1.0))], Stroke::new(1.0, accent)));
                }
            }
            for (i, (c, d, how)) in handles(v, &only).into_iter().enumerate() {
                let response = hit(ui, Rect::from_center_size(c, Vec2::splat(d)), base.with(("handle", i)), Sense::click_and_drag());
                let held = v.layer.edit.as_ref().is_some_and(|e| e.how == how);
                if response.hovered() || held {
                    ui.ctx().set_cursor_icon(match how {
                        How::Resize("tl" | "br") => CursorIcon::ResizeNwSe,
                        How::Resize("tr" | "bl") => CursorIcon::ResizeNeSw,
                        How::Resize("tc" | "bc") => CursorIcon::ResizeVertical,
                        How::Resize(_) => CursorIcon::ResizeHorizontal,
                        How::Rotate => CursorIcon::Grab,
                        _ => CursorIcon::Move,
                    });
                }
                if how == How::Rotate {
                    // A 12 px white disc ringed in the accent.
                    painter.circle(c, 6.0, Color32::WHITE, Stroke::NONE);
                    painter.circle_stroke(c, 5.5, Stroke::new(1.0, accent));
                } else {
                    // An 8 px accent dot ringed in white.
                    painter.circle_filled(c, 4.0, Color32::WHITE);
                    painter.circle_filled(c, 3.0, accent);
                }
                if response.hovered() || held {
                    let _ = response.on_hover_text(match how {
                        How::Resize(_) => model::RESIZE,
                        How::Rotate => model::ROTATE,
                        How::End(false) => model::MOVE_START,
                        How::End(true) => model::MOVE_END,
                        How::Move => "",
                    });
                }
            }
        } else if v.selected.len() > 1 {
            // Several selected (a box drag, U13): each shows its box, without handles.
            for item in items.iter().filter(|i| v.selected.contains(&i.id)) {
                let (r, turn) = screen_box(v, item);
                painter.add(Shape::closed_line(border(r, &turn), Stroke::new(1.0, accent)));
            }
        }
    }
    // The target an arrow end would bind to, as observed: a blue frame 3 px outside it and a 10 px dot on the place.
    if let Some(b) = &v.layer.hover {
        let blue = Color32::from_rgb(0, 122, 255);
        let r = Rect::from_min_size(v.to_screen([b.frame.x, b.frame.y]), Vec2::new((b.frame.width * v.zoom) as f32, (b.frame.height * v.zoom) as f32)).expand(3.0);
        painter.rect_stroke(r, 4, Stroke::new(2.0, blue), StrokeKind::Inside);
        painter.circle_filled(v.to_screen(b.point), 5.0, blue);
    }
    // What takes the presses: armed, the whole layer (under the strip that moves the window); else the stroke under the pointer.
    let rect = v.scene.rect;
    let over_bar = |p: Pos2| v.overlays.iter().any(|r| r.contains(p));
    if v.armed {
        let area = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + crate::theme::TITLEBAR_HEIGHT), rect.max);
        if hit(ui, area, base.with("armed"), Sense::click_and_drag()).hovered() && pointer.is_some_and(|p| !over_bar(p)) {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
    } else if let Some(p) = pointer.filter(|p| rect.contains(*p) && !over_bar(*p))
        && stroke_at(&items, v.to_canvas(p), v.zoom).is_some()
    {
        hit(ui, Rect::from_center_size(p, Vec2::splat(2.0)), base.with("stroke"), Sense::click_and_drag());
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
    // BUGS #428: the text box just placed has its field open.
    if let Some(at) = v.layer.pending_text
        && let Some(item) = items.iter().find(|i| i.tool == "text" && i.origin == at)
    {
        v.layer.pending_text = None;
        end_text(app, v);
        v.layer.editing = Some(item.id.clone());
        v.layer.text = item.text_content.clone().unwrap_or_default();
        *v.selected = vec![item.id.clone()];
        ui.ctx().memory_mut(|m| m.request_focus(Id::NULL.with(("ork-drawing-text", item.id.as_str()))));
    }
    double_click(app, ui, v, &items);
    field(app, ui, v, &items);
    menu(app, ui, v);
}

/// A double click inside a shape, or on its border, opens the field of its text: armed or not, selected or not. One on a
/// card, a button or a field is theirs (unless a stroke is under it). Own: every shape of the rectangle tool takes a text.
fn double_click(app: &mut App, ui: &egui::Ui, v: &mut View, items: &[Item]) {
    let Some(p) = ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary).then(|| i.pointer.interact_pos()).flatten()) else { return };
    if !v.scene.rect.contains(p) || v.overlays.iter().any(|r| r.contains(p)) || v.layer.field.is_some_and(|f| f.contains(p)) {
        return;
    }
    let at = v.to_canvas(p);
    let on_card = v.scene.cards.iter().any(|(_, f)| at[0] >= f.x && at[0] <= f.x + f.width && at[1] >= f.y && at[1] <= f.y + f.height);
    if !v.armed && on_card && stroke_at(items, at, v.zoom).is_none() {
        return;
    }
    let found = items.iter().rev().find(|i| {
        if !(is_shape(&i.tool) || i.tool == "text") || i.is_locked {
            return false;
        }
        let [x, y] = unrotate(i, at);
        let (b, reach) = (bounds_of(i), i.line_width / 2.0 + 4.0);
        x >= b.x - reach && x <= b.x + b.width + reach && y >= b.y - reach && y <= b.y + b.height + reach
    });
    if let Some(item) = found {
        end_text(app, v);
        v.layer.editing = Some(item.id.clone());
        v.layer.text = item.text_content.clone().unwrap_or_default();
        // Its pill is shown while it is written: the size of the text is there.
        *v.selected = vec![item.id.clone()];
        ui.ctx().memory_mut(|m| m.request_focus(Id::NULL.with(("ork-drawing-text", item.id.as_str()))));
    }
}

/// Stores the text of the open field when it changed, and closes it.
pub fn end_text(app: &mut App, v: &mut View) {
    let Some(id) = v.layer.editing.take() else { return };
    v.layer.field = None;
    let text = std::mem::take(&mut v.layer.text);
    let item = v.scene.ws["drawings"].as_array().into_iter().flatten().find(|d| d["id"] == id.as_str());
    let stored = item.and_then(|d| d["textContent"].as_str()).unwrap_or_default().to_owned();
    let (ws, before) = (v.ws_id(), drawings_of(app, &v.ws_id()));
    // BUGS #428: a text box left empty goes.
    if text.trim().is_empty() && item.is_some_and(|d| d["tool"] == "text") {
        let _ = app.store.change("drawing.deleteMany", &ws, vec![json!([id])]);
    } else if text != stored {
        let _ = app.store.change("drawing.patch", &ws, vec![json!(id), json!({ "textContent": text })]);
    }
    note(v.layer, app, &ws, before); // BUGS #577
}

/// `.ork-drawing-text-field`: a field centred on the box that grows with its lines, 16 narrower than the box, the font
/// of the shape's text. Enter is a new line; Escape, or a press anywhere but on the pill, ends it.
fn field(app: &mut App, ui: &mut egui::Ui, v: &mut View, items: &[Item]) {
    let Some(item) = v.layer.editing.as_ref().and_then(|id| items.iter().find(|i| i.id == *id)).cloned() else {
        v.layer.editing = None;
        v.layer.field = None;
        return;
    };
    let id = Id::NULL.with(("ork-drawing-text", item.id.as_str()));
    let (pressed, at, escape) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos(), i.key_pressed(egui::Key::Escape)));
    // Only once the field was drawn: the presses of the double click that opened it are not "elsewhere".
    let elsewhere = pressed && v.layer.field.is_some_and(|f| at.is_some_and(|p| !f.contains(p) && !v.layer.pill.iter().any(|r| r.contains(p))));
    if escape || elsewhere {
        end_text(app, v);
        return;
    }
    let z = v.zoom as f32;
    let width = (item.size()[0] as f32 - 16.0).max(1.0) * z;
    let size = item.text_font_size as f32 * z;
    let job = label_job(ui, &v.layer.text, &item, z, width);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let height = galley.size().y.max(size * 1.2);
    let centre = v.to_screen(centre_of(&item));
    // ponytail: the field stands upright on a turned shape (the page turns it with the shape); its text is drawn turned.
    let rect = Rect::from_center_size(centre, Vec2::new(width, height));
    v.layer.field = Some(rect);
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let job = label_job(ui, text.as_str(), &item, z, wrap);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let edit = egui::TextEdit::multiline(&mut v.layer.text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(width).desired_rows(1)
        .align(Align2::CENTER_TOP).layouter(&mut layouter);
    let response = ui.put(rect, edit);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    // The field keeps the keyboard (a press in the pill takes it for a moment; typing goes on there).
    if !response.has_focus() && ui.ctx().memory(|m| m.focused().is_none_or(|f| f == id)) {
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
}

/// The menu of a stroke (observed: Trazer para Frente, Enviar para Trás, Bloquear / Desbloquear, Duplicar, Apagar).
fn menu(app: &mut App, ui: &mut egui::Ui, v: &mut View) {
    let Some((mut menu, id)) = v.layer.menu.take() else { return };
    let Some(item) = v.scene.ws["drawings"].as_array().into_iter().flatten().find(|d| d["id"] == id.as_str()).cloned() else { return };
    let locked = item["isLocked"] == true;
    let rows = vec![Row::row(model::MENU_FRONT, "front"), Row::row(model::MENU_BACK, "back"), Row::row(if locked { model::MENU_UNLOCK } else { model::MENU_LOCK }, "lock"),
        Row::row(model::MENU_DUPLICATE, "duplicate"), Row::row(model::MENU_REMOVE, "remove")];
    let ws = v.ws_id();
    match menu.show(app, ui, &rows) {
        None => v.layer.menu = Some((menu, id)),
        Some(Outcome::Closed) => {}
        Some(Outcome::Chosen(what)) => {
            let before = drawings_of(app, &ws);
            let _ = match what {
                "front" => app.store.change("drawing.patch", &ws, vec![json!(id), model::to_front(&v.scene.ws)]),
                "back" => app.store.change("drawing.patch", &ws, vec![json!(id), model::to_back(&v.scene.ws)]),
                "lock" => app.store.change("drawing.patch", &ws, vec![json!(id), json!({ "isLocked": !locked })]),
                "duplicate" => app.store.change("drawing.create", &ws, vec![model::duplicate_of(&item)]),
                _ => {
                    v.selected.clear();
                    remove(v.layer, app, &v.scene.ws, &[id]);
                    return;
                }
            };
            note(v.layer, app, &ws, before); // BUGS #577
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_the_svg_the_page_writes() {
        let item = Item::of(&json!({ "id": "a", "tool": "rectangle", "color": "#FF3B30", "lineWidth": 3, "opacity": 1, "origin": [0, 0], "size": [160, 60], "originalSize": [160, 60],
            "points": [[0, 0], [160, 60]], "rotation": 1.5, "strokePattern": "dashed", "fillStyle": "hachure" }));
        let svg = svg_of(&[item], None, "translate(0 0) scale(1)", [200, 100]);
        assert!(svg.contains(r#"<g transform="rotate("#) && svg.contains(r#"<clipPath id="c1">"#) && svg.contains(r#"stroke-dasharray="14 8""#), "{svg}");
        let image = raster(&svg, [200, 100]).unwrap();
        assert!(image.pixels.iter().any(|p| p.a() > 0), "something is drawn");
        assert_eq!(safe_color("\"/><script"), "#000000");
    }
}
