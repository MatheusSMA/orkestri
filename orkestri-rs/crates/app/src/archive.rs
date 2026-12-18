// Own (owner request 2026-12-02, BUGS #486): the archive of a workspace. Cards dragged onto the box beside the simple
// view's switch are put away as one resting piece (desktop `workspace.archive`: a workspace of their own, marked
// `archiveOf` this one and kept out of the sidebar); the box opens the list of what was put away, and a piece dragged
// from it onto the canvas comes back there, awake (`workspace.unarchive`).
// Own (owner request 2026-12-17, BUGS #620): the cards put away fly into the box, which pops; the list is a small panel
// of floating capsules, each the shape of its cards; a capsule dragged pops out at the canvas's size under the pointer,
// a capsule clicked comes back in the middle of the view.
use crate::App;
use crate::canvas::Frame;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use std::sync::Mutex;

/// The box's rect in the last frame, for the canvas's drop.
static BOX: Mutex<Option<Rect>> = Mutex::new(None);
/// The piece taken from the list, where it was let go and when, and half its size (canvas units): the canvas puts its
/// middle there.
static DROPPED: Mutex<Option<(String, Pos2, f64, (f64, f64))>> = Mutex::new(None);
/// The canvas in the last frame: its rect on screen and its zoom.
static VIEW: Mutex<Option<(Rect, f64)>> = Mutex::new(None);
/// The cards just put away, flying into the box: their rects on screen and when they took off (their first frame).
static FLYING: Mutex<Vec<(Rect, Option<f64>)>> = Mutex::new(Vec::new());
/// When the last flying card reached the box: it pops.
static LANDED: Mutex<Option<f64>> = Mutex::new(None);

/// Seconds a card flies into the box, the box pops, a carried piece grows to its size.
const FLY: f64 = 0.42;
const POP: f64 = 0.32;
const GROW: f64 = 0.28;
/// A capsule of the list.
const CAPSULE: Vec2 = Vec2::new(78.0, 46.0);

/// Whether a drag of cards let go at `p` is let go on the box.
pub fn over_box(p: Pos2) -> bool {
    BOX.lock().unwrap().is_some_and(|r| r.expand(4.0).contains(p))
}

/// The piece let go on the canvas in the last half second, once: its id, the point and half its size.
pub fn take_dropped(now: f64) -> Option<(String, Pos2, (f64, f64))> {
    DROPPED.lock().unwrap().take().filter(|d| now - d.2 < 0.5).map(|(id, p, _, half)| (id, p, half))
}

/// The canvas's rect on screen and zoom, each frame.
pub fn set_view(rect: Rect, zoom: f64) {
    *VIEW.lock().unwrap() = Some((rect, zoom));
}

/// The archived pieces of workspace `ws`.
fn pieces(app: &App, ws: &str) -> Vec<Value> {
    app.store.state.workspaces.iter().filter(|w| w["archiveOf"] == ws).cloned().collect()
}

/// What a piece is called: its group's name, else the names of its first cards.
fn label(piece: &Value) -> String {
    if let Some(name) = piece["groups"].as_array().into_iter().flatten().filter_map(|g| g["name"].as_str()).find(|n| !n.trim().is_empty()) {
        return name.to_owned();
    }
    let names: Vec<String> = piece["nodes"].as_array().into_iter().flatten().filter_map(|n| {
        let body = n["content"].as_object()?.iter().find(|(k, _)| k.as_str() != "kind").map(|(_, v)| v)?;
        let body = if body["_0"].is_object() { &body["_0"] } else { body };
        ["name", "title", "fileName"].iter().find_map(|k| body[*k].as_str().filter(|s| !s.trim().is_empty())).map(str::to_owned)
    }).collect();
    match names.len() {
        0 => "—".to_owned(),
        1 | 2 => names.join(", "),
        n => format!("{}, {} +{}", names[0], names[1], n - 2),
    }
}

/// The frames of a piece's cards from the top left of all of them, and the size of all of them (canvas units).
fn shapes(piece: &Value) -> (Vec<Frame>, (f64, f64)) {
    let frames: Vec<Frame> = piece["nodes"].as_array().into_iter().flatten().map(|n| Frame::of(&n["frame"])).filter(|f| f.width > 0.0 && f.height > 0.0).collect();
    let (Some(x0), Some(y0)) = (frames.iter().map(|f| f.x).reduce(f64::min), frames.iter().map(|f| f.y).reduce(f64::min)) else { return (vec![], (0.0, 0.0)) };
    let x1 = frames.iter().map(|f| f.x + f.width).fold(x0, f64::max);
    let y1 = frames.iter().map(|f| f.y + f.height).fold(y0, f64::max);
    (frames.into_iter().map(|f| Frame { x: f.x - x0, y: f.y - y0, ..f }).collect(), (x1 - x0, y1 - y0))
}

/// The cards of a piece drawn `scale` times their size, their middle at `centre`.
fn silhouette(painter: &egui::Painter, centre: Pos2, frames: &[Frame], size: (f64, f64), scale: f64, fill: Color32, stroke: Stroke, radius: f32) {
    let origin = centre - Vec2::new((size.0 * scale) as f32, (size.1 * scale) as f32) / 2.0;
    for f in frames {
        let r = Rect::from_min_size(origin + Vec2::new((f.x * scale) as f32, (f.y * scale) as f32), Vec2::new((f.width * scale) as f32, (f.height * scale) as f32));
        painter.rect(r, radius.min(r.height() / 3.0), fill, stroke, egui::StrokeKind::Inside);
    }
}

/// easeOutBack: past 1 a little, then back.
fn back(t: f32) -> f32 {
    let (c1, u) = (1.70158, t - 1.0);
    1.0 + (c1 + 1.0) * u * u * u + c1 * u * u
}

/// Puts the cards `ids` of workspace `ws` away; `rects` are where they are on screen, to fly from.
pub fn archive(app: &mut App, ws: &str, ids: Vec<String>, rects: Vec<Rect>) {
    if ids.is_empty() {
        return;
    }
    if app.store.change("workspace.archive", ws, vec![json!(ids)]).is_ok() {
        FLYING.lock().unwrap().extend(rects.into_iter().map(|r| (r, None)));
        let _ = app.store.reload();
    }
}

/// Brings piece `piece` back to workspace `ws`, its top left at `at` (canvas units).
pub fn unarchive(app: &mut App, ws: &str, piece: &str, at: (f64, f64)) {
    if app.store.change("workspace.unarchive", ws, vec![json!(piece), json!({ "x": at.0.round(), "y": at.1.round() })]).is_ok() {
        let _ = app.store.reload();
    }
}

/// The cards flying into the box at `target`, drawn over everything; the box's scale while it pops.
fn fly(ui: &egui::Ui, app: &App, target: Pos2, now: f64) -> f32 {
    let t = app.theme;
    let mut flying = FLYING.lock().unwrap();
    if !flying.is_empty() {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(Order::Foreground, Id::NULL.with("ork-archive-fly")));
        for (rect, start) in flying.iter_mut() {
            let k = ((now - *start.get_or_insert(now)) / FLY).clamp(0.0, 1.0) as f32;
            let e = k * k; // speeding up into the box
            let centre = rect.center().lerp(target, e) - Vec2::new(0.0, (k * std::f32::consts::PI).sin() * 36.0);
            let size = rect.size() + (Vec2::splat(6.0) - rect.size()) * e;
            let r = Rect::from_center_size(centre, size);
            painter.rect(r, (10.0 * (1.0 - e)).max(2.0), t.bg_elevated.gamma_multiply(1.0 - 0.5 * k), Stroke::new(1.5, t.accent.gamma_multiply(1.0 - 0.4 * k)), egui::StrokeKind::Inside);
        }
        let before = flying.len();
        flying.retain(|(_, start)| start.is_some_and(|s| now - s < FLY));
        if flying.len() < before && flying.is_empty() {
            *LANDED.lock().unwrap() = Some(now);
        }
        ui.ctx().request_repaint();
    }
    match *LANDED.lock().unwrap() {
        Some(at) if now - at < POP => {
            ui.ctx().request_repaint();
            1.0 + 0.22 * (((now - at) / POP) as f32 * std::f32::consts::PI).sin()
        }
        _ => 1.0,
    }
}

/// The box at `rect` (beside the simple view's switch) and, opened, its capsules under it.
pub fn button(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let Some(ws) = app.active_id().map(str::to_owned) else { return };
    let t = app.theme;
    let now = ui.input(|i| i.time);
    *BOX.lock().unwrap() = Some(rect);
    let pop = fly(ui, app, rect.center(), now);
    let shown = Rect::from_center_size(rect.center(), rect.size() * pop);
    let list = pieces(app, &ws);
    let open_id = Id::NULL.with("ork-archive-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let carrying = ui.input(|i| i.pointer.primary_down()) && ui.ctx().dragged_id().is_none() && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| rect.expand(4.0).contains(p));
    draw::fill(ui, shown, 999.0, if carrying { t.accent.gamma_multiply(0.35) } else { t.canvas_bg });
    let english = app.texts.english;
    let tip = if english { "Archive: drag cards here to put them away" } else { "Arquivo: arraste cards para cá para guardar" };
    if crate::shell::tool(app, ui, shown.shrink(3.25), "archive", crate::ui::icon::MENU, if open || carrying { t.accent } else { t.icon_soft }, tip).clicked() {
        open = !open;
    }
    if !list.is_empty() {
        let dot = Pos2::new(shown.right() - 7.0, shown.top() + 7.0);
        ui.painter().circle_filled(dot, 7.0, t.accent);
        ui.painter().text(dot, Align2::CENTER_CENTER, list.len().to_string(), egui::FontId::proportional(9.0), egui::Color32::WHITE);
    }
    let dragging_id = Id::NULL.with("ork-archive-dragging");
    let dragging: Option<(String, f64)> = ui.data(|d| d.get_temp(dragging_id));
    let view = *VIEW.lock().unwrap();
    let mut panel_at = None;
    if open {
        let (gap, pad) = (8.0, 10.0);
        let cols = list.len().clamp(1, 4);
        let rows = list.len().div_ceil(cols).max(1);
        let size = if list.is_empty() { Vec2::new(330.0, 40.0) } else {
            Vec2::new(2.0 * pad + cols as f32 * CAPSULE.x + (cols - 1) as f32 * gap, 2.0 * pad + rows as f32 * CAPSULE.y + (rows - 1) as f32 * gap)
        };
        let panel = Rect::from_min_size(Pos2::new(rect.right() - size.x, rect.bottom() + 8.0), size);
        let layer = egui::LayerId::new(Order::Foreground, Id::NULL.with("ork-archive-panel"));
        let fg = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(ui.ctx().content_rect()));
        draw::outer_shadow(&fg, panel.shrink(1.0), 22.0, 4.0, 6.0, 0x1a);
        draw::rounded(&fg, panel, 14.0, t.bg_elevated, Stroke::new(1.0, t.border));
        fg.interact(panel, Id::NULL.with("ork-archive-paper"), Sense::click());
        panel_at = Some(panel);
        if list.is_empty() {
            let none = if english { "Drag selected cards onto the box to put them away." } else { "Arraste cards selecionados até a caixa para guardar." };
            draw::text(&fg, panel.left() + 12.0, panel.top() + 11.0, 16.0, none, sans(11.5, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(size.x - 24.0));
        }
        for (i, piece) in list.iter().enumerate() {
            let pid = piece["id"].as_str().unwrap_or_default().to_owned();
            let cell = Pos2::new(panel.left() + pad + (i % cols) as f32 * (CAPSULE.x + gap), panel.top() + pad + (i / cols) as f32 * (CAPSULE.y + gap));
            let home = Rect::from_min_size(cell, CAPSULE);
            let carried = dragging.as_ref().is_some_and(|d| d.0 == pid);
            let hit = fg.interact(home, Id::NULL.with(("ork-archive-row", &pid)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Grab);
            let count = piece["nodes"].as_array().map_or(0, Vec::len);
            let hit = hit.on_hover_text(format!("{} · {count} cards", label(piece)));
            // Floating: each a little out of step with the next.
            let lift = (now * 1.7 + i as f64 * 1.1).sin() as f32 * 2.5 - if hit.hovered() { 2.0 } else { 0.0 };
            let capsule = home.translate(Vec2::new(0.0, lift));
            if !carried {
                draw::outer_shadow(&fg, capsule.shrink(2.0), CAPSULE.y / 2.0, 3.0, 2.0 + lift.abs() * 0.4, 0x14);
                draw::rounded(&fg, capsule, CAPSULE.y / 2.0, t.bg, Stroke::new(1.0, if hit.hovered() { t.accent } else { t.border }));
                let (frames, all) = shapes(piece);
                let area = capsule.shrink2(Vec2::new(18.0, 10.0));
                let scale = (area.width() as f64 / all.0.max(1.0)).min(area.height() as f64 / all.1.max(1.0));
                silhouette(fg.painter(), area.center(), &frames, all, scale, t.accent.gamma_multiply(0.3), Stroke::new(1.0, t.accent), 2.0);
            } else {
                draw::rounded(&fg, home, CAPSULE.y / 2.0, Color32::TRANSPARENT, Stroke::new(1.0, t.border));
            }
            if hit.drag_started() {
                ui.data_mut(|d| d.insert_temp(dragging_id, (pid.clone(), now)));
            } else if hit.clicked() && let Some((view, _)) = view {
                // A click: back in the middle of the view.
                let (_, all) = shapes(piece);
                *DROPPED.lock().unwrap() = Some((pid.clone(), view.center(), now, (all.0 / 2.0, all.1 / 2.0)));
                open = false;
            }
        }
        ui.ctx().request_repaint(); // they float
        // A press out of the box and the panel closes it.
        let away = ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| !panel.contains(p) && !rect.contains(p)));
        if away && dragging.is_none() {
            open = false;
        }
    }
    // The piece carried: its cards pop out at the canvas's size, their middle under the pointer; let go out of the
    // panel, the canvas takes it.
    if let Some((pid, since)) = dragging {
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let piece = list.iter().find(|w| w["id"] == pid.as_str());
        let (frames, all) = piece.map(shapes).unwrap_or_default();
        if let (Some(p), Some(_)) = (pointer, piece) {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(Order::Tooltip, Id::NULL.with("ork-archive-ghost")));
            let zoom = view.map_or(1.0, |v| v.1);
            let k = ((now - since) / GROW).clamp(0.0, 1.0) as f32;
            let scale = zoom * (0.15 + 0.85 * back(k)) as f64;
            silhouette(&painter, p, &frames, all, scale, t.bg_elevated.gamma_multiply(0.9), Stroke::new(1.5, t.accent), (10.0 * scale) as f32);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
        }
        if ui.input(|i| i.pointer.any_released()) {
            ui.data_mut(|d| d.remove::<(String, f64)>(dragging_id));
            if let Some(p) = pointer.filter(|p| !rect.contains(*p) && !panel_at.is_some_and(|r: Rect| r.contains(*p))) {
                *DROPPED.lock().unwrap() = Some((pid, p, now, (all.0 / 2.0, all.1 / 2.0)));
                open = false;
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
}
