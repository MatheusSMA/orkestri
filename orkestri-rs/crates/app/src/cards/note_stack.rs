// ui/src/cards/NoteStackCard.jsx and the `.ork-stack*` rules of ui/styles/cards.css: a Fichário, a stack of notes shown
// as one card. The notes stay cards of the workspace (the canvas does not draw them while a stack holds them). Here: the
// name of the stack in the strip, only when it was given one; the front note in full, drawn by the note card itself;
// and in the 23 of the frame kept for them, one tab per page (all of one height between 12 and 120, each over the next
// by 10, the first 10 from the top); when they do not all fit, the first ones keep their tabs and a last "+N" opens the
// list of all the pages. A press on a tab brings its page to the front; its menu has rows of that note, then Adicionar
// Nota, Remover do Fichário and Apagar Nota; a tab dragged up or down changes the order, more than 60 to the side it
// leaves (over another Fichário it becomes that one's front page).
// Entry points: `paint`, `toolbar` (Nova Página, then the tools of the front note), `front(app, workspace, node)` (the
// front note: the canvas paints the paper of the strip with `sticky_note::colors` of it), `title`.
// ponytail: "Renomear" of a tab, "Renomear o Fichário" and the search and drag of the list of pages are not ported (the
// rows are drawn unavailable / the list shows, picks and adds only).
use super::tools::{self, Bar, pick};
use super::{Ask, Card, sticky_note};
use crate::menu::Item;
use crate::{App, dialog, draw};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

const TAB_WIDTH: f32 = 25.0;
const TAB_OVERLAP: f32 = 10.0;
const RAIL_INSET: f32 = 10.0;
const TAB_MIN: f32 = 12.0;
const TAB_MAX: f32 = 120.0;
const TAB_SLOT: f32 = 54.0;
const TAB_BEND: f32 = 26.0;
const MORE_MAX: f32 = 64.0;
const SPILL: f32 = 60.0;
const GHOST: Vec2 = Vec2::new(140.0, 90.0);

fn pages(app: &App, workspace: &str, node: &Value) -> Vec<Value> {
    let w = app.store.state.workspaces.iter().find(|w| w["id"] == workspace);
    let nodes = w.and_then(|w| w["nodes"].as_array()).cloned().unwrap_or_default();
    node["content"]["noteStack"]["memberNodeIds"].as_array().map(|ids| ids.iter().filter_map(|id| nodes.iter().find(|n| n["id"] == *id && n["content"]["kind"] == "stickyNote").cloned()).collect()).unwrap_or_default()
}

/// The page shown: the front note, or the first page.
pub fn front(app: &App, workspace: &str, node: &Value) -> Option<Value> {
    let pages = pages(app, workspace, node);
    pages.iter().find(|p| p["id"] == node["content"]["noteStack"]["frontNoteId"]).or(pages.first()).cloned()
}

pub fn title(node: &Value) -> String {
    let s = &node["content"]["noteStack"];
    if s["hasCustomName"] == true { s["name"].as_str().unwrap_or_default().to_owned() } else { String::new() }
}

/// The tabs as the original fits them to the height of the card: how many have a tab, their height.
pub fn tabs(high: f32, count: usize) -> (usize, bool, f32) {
    let fits = ((high - RAIL_INSET * 2.0 - TAB_OVERLAP) / TAB_SLOT).floor().max(1.0) as usize;
    let shown = if count > fits { (fits - 1).max(1) } else { count };
    let rest = count > shown;
    let n = shown + rest as usize;
    let tall = if n == 0 { 0.0 } else { ((high - RAIL_INSET * 2.0 + TAB_OVERLAP * (n as f32 - 1.0)) / n as f32).clamp(TAB_MIN, TAB_MAX) };
    (shown, rest, tall)
}

/// The outline of a tab of `height`: its ends curve back to the page over at most 26 (a third of it at most).
fn tab_outline(height: f32) -> Vec<Pos2> {
    let turn = TAB_BEND.min(height / 3.0);
    let w = TAB_WIDTH;
    let cubic = |p: [Pos2; 4], s: f32| {
        let u = 1.0 - s;
        (p[0].to_vec2() * u * u * u + p[1].to_vec2() * 3.0 * u * u * s + p[2].to_vec2() * 3.0 * u * s * s + p[3].to_vec2() * s * s * s).to_pos2()
    };
    let top = [Pos2::new(0.0, 0.0), Pos2::new(0.0, turn * 0.55), Pos2::new(w, turn * 0.45), Pos2::new(w, turn)];
    let bottom = [Pos2::new(w, height - turn), Pos2::new(w, height - turn * 0.45), Pos2::new(0.0, height - turn * 0.55), Pos2::new(0.0, height)];
    (0..=16).map(|i| cubic(top, i as f32 / 16.0)).chain((0..=16).map(|i| cubic(bottom, i as f32 / 16.0))).collect()
}

/// A tab at `min` (scaled by `z`): filled with `paper` in strips (the outline is x-monotone), its outline in `line`.
fn paint_tab(ui: &Ui, min: Pos2, z: f32, height: f32, paper: Color32, line: Color32) {
    let outline: Vec<Pos2> = tab_outline(height).into_iter().map(|p| min + p.to_vec2() * z).collect();
    let mut mesh = egui::Mesh::default();
    for pair in outline.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let base = mesh.vertices.len() as u32;
        for p in [Pos2::new(min.x, a.y), a, b, Pos2::new(min.x, b.y)] {
            mesh.colored_vertex(p, paper);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    ui.painter().add(mesh);
    ui.painter().add(egui::Shape::closed_line(outline, Stroke::new(z, line)));
}

/// Own (owner request 2026-11-30, BUGS #436): the page's name written down the tab, cut with "…" to the straight part.
fn tab_label(ui: &Ui, rect: Rect, z: f32, height: f32, text: &str, ink: Color32) {
    let room = (height - 2.0 * TAB_BEND.min(height / 3.0)) * z;
    if room < 14.0 * z {
        return;
    }
    let g = draw::galley(ui, text, draw::Font { size: 10.0 * z, weight: 500.0, spacing: 0.0, mono: false }, ink, Some(room));
    let size = g.size();
    let pos = rect.center() + Vec2::new(size.y / 2.0, -size.x / 2.0);
    ui.painter().add(egui::epaint::TextShape::new(pos, g, ink).with_angle(std::f32::consts::FRAC_PI_2));
}

/// `filter: brightness(.9)`.
fn dim(c: Color32) -> Color32 {
    let m = |v: u8| (v as f32 * 0.9).round() as u8;
    Color32::from_rgba_unmultiplied(m(c.r()), m(c.g()), m(c.b()), c.a())
}


/// addPage: a new empty note becomes a page, right after the page `after` or first; it is then the page shown.
fn add_page(app: &mut App, workspace: &str, node: &Value, after: Option<&str>) {
    let p = app.store.state.preferences.clone();
    let id = ork_core::random_uuid();
    let at = ork_store::iso_now();
    let nodes = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).and_then(|w| w["nodes"].as_array()).cloned().unwrap_or_default();
    let z = nodes.iter().filter_map(|n| n["zIndex"].as_f64()).fold(0.0, f64::max) + 1.0;
    let size = &p["defaultNoteSize"];
    let made = json!({ "id": id, "frame": { "x": node["frame"]["x"], "y": node["frame"]["y"], "width": size["width"].as_f64().unwrap_or(260.0), "height": size["height"].as_f64().unwrap_or(220.0) },
        "zIndex": z, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": at, "lastModifiedAt": at,
        "content": { "kind": "stickyNote", "stickyNote": { "id": id, "fileName": "", "text": "", "color": p["defaultStickyNoteColor"].as_str().unwrap_or("yellow"), "customColor": null,
            "fontSize": p["defaultNoteFontSize"].as_f64().unwrap_or(14.0), "fontName": p["defaultNoteFontFamily"], "isPreviewing": p["defaultNoteIsPreviewing"] != false,
            "hasCustomName": false, "isContentLocked": false, "storageMode": { "kind": "managed" } } } });
    let stack = node["id"].as_str().unwrap_or_default();
    if app.store.change("node.create", workspace, vec![made]).is_ok() {
        let _ = app.store.change("noteStack.insert", workspace, vec![stack.into(), id.clone().into(), after.map_or(Value::Null, Value::from)]);
        app.editors.focus = Some(id);
    }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let t = app.theme;
    let z = card.zoom;
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let all = pages(app, card.workspace_id, card.node);
    let shown_front = front(app, card.workspace_id, card.node);
    let o = card.rect.min;
    let width = card.rect.width() / z;
    let high = card.rect.height() / z;
    let page_right = width - 23.0;
    let english = app.texts.english;

    // The strip (the canvas leaves a stack's frame clear): 23 short of the right, corners of 8 at the top, in the
    // strip colour of the front note; then the name, when the stack was given one (NoteCard's `.ork-note-name`).
    if let Some(f) = &shown_front {
        let strip = Rect::from_min_size(o, Vec2::new(page_right, sticky_note::HEADER) * z);
        let r = draw::radius_of(8.0 * z);
        ui.painter().rect_filled(strip, egui::CornerRadius { nw: r.nw, ne: r.ne, ..Default::default() }, sticky_note::strip_color(&f["content"]["stickyNote"]));
    }
    let name = title(card.node);
    if !name.is_empty() {
        let ink = shown_front.as_ref().map_or(t.note_ink, |f| sticky_note::colors(&f["content"]["stickyNote"]).1);
        tools::text(ui, o.x + 8.125 * z, o.y + 1.0 * z, 14.0 * z, &name, sans(10.0 * z, 500.0), ink.gamma_multiply(0.6), Align2::LEFT_TOP, Some((page_right - 16.25) * z));
    }

    // The tabs: the ones behind the page first, then the page, then the tab of the page shown over its edge.
    let (count, rest, tall) = tabs(high, all.len());
    let rail_x = o.x + (page_right - 2.0) * z;
    let drag_id = Id::NULL.with(("stack-drag", node_id.as_str()));
    let drag: Option<(usize, Vec2)> = ui.data(|d| d.get_temp(drag_id)).flatten();
    let tab_rect = |i: usize, h: f32| Rect::from_min_size(Pos2::new(rail_x, o.y + (RAIL_INSET + i as f32 * (tall - TAB_OVERLAP)) * z), Vec2::new(TAB_WIDTH, h) * z);
    let mut front_tab = None;
    let mut pressed = None;
    let mut menu_at = None;
    let mut released = None;
    for (i, page) in all.iter().take(count).enumerate() {
        let note = &page["content"]["stickyNote"];
        let (paper, ink, _) = sticky_note::colors(note);
        let rect = tab_rect(i, tall);
        let response = ui.interact(rect, Id::NULL.with(("stack-tab", node_id.as_str(), i)), Sense::click_and_drag());
        let label = { let n = sticky_note::title(page); if n.is_empty() { if english { format!("Page {}", i + 1) } else { format!("Página {}", i + 1) } } else { n } };
        let response = response.on_hover_text(&label);
        if response.clicked() { pressed = Some(i) }
        if response.secondary_clicked() { menu_at = Some((i, response.interact_pointer_pos().unwrap_or(rect.center()))) }
        if response.dragged() && response.drag_delta() != Vec2::ZERO || drag.is_some_and(|d| d.0 == i) {
            let total = response.total_drag_delta().unwrap_or_default() / z;
            if response.dragged() { ui.data_mut(|d| d.insert_temp(drag_id, Some((i, total)))); }
        }
        if response.drag_stopped() { released = drag.filter(|d| d.0 == i) }
        let moved = drag.filter(|d| d.0 == i).map(|d| d.1);
        if moved.is_some_and(|d| d.x.abs() > SPILL) { continue }
        let rect = rect.translate(Vec2::new(0.0, moved.map_or(0.0, |d| d.y) * z));
        if Some(&page["id"]) == shown_front.as_ref().map(|f| &f["id"]) {
            front_tab = Some((rect, paper, label, ink));
        } else {
            paint_tab(ui, rect.min, z, tall, dim(paper), dim(Color32::from_black_alpha(0x2e)));
            tab_label(ui, rect, z, tall, &label, ink.gamma_multiply(0.6));
        }
    }
    let more_rect = rest.then(|| tab_rect(count, tall.min(MORE_MAX)));
    if let Some(rect) = more_rect {
        paint_tab(ui, rect.min, z, tall.min(MORE_MAX), t.bg, Color32::from_black_alpha(0x2e));
        let text = format!("+{}", all.len() - count);
        let g = draw::galley(ui, &text, draw::Font { size: 10.0 * z, weight: 700.0, spacing: 0.0, mono: true }, t.fg_muted, None);
        let size = g.size();
        // rotate(90deg) about the middle of the tab.
        let pos = rect.center() + Vec2::new(size.y / 2.0, -size.x / 2.0);
        ui.painter().add(egui::epaint::TextShape::new(pos, g, t.fg_muted).with_angle(std::f32::consts::FRAC_PI_2));
        let label = if english { format!("{} more {}", all.len() - count, if all.len() - count == 1 { "page" } else { "pages" }) } else { format!("Mais {} {}", all.len() - count, if all.len() - count == 1 { "página" } else { "páginas" }) };
        if ui.interact(rect, Id::NULL.with(("stack-more", node_id.as_str())), Sense::click()).on_hover_text(label).clicked() {
            tools::toggle(ui, Id::NULL.with(("stack-pages", node_id.as_str())), rect);
        }
    }
    if all.is_empty() {
        let rect = tab_rect(0, TAB_MAX);
        paint_tab(ui, rect.min, z, TAB_MAX, dim(t.note_paper), dim(Color32::from_black_alpha(0x2e)));
        if ui.interact(rect, Id::NULL.with(("stack-new", node_id.as_str())), Sense::click()).on_hover_text(pick(app, "Nova Página", "New Page")).clicked() {
            add_page(app, card.workspace_id, card.node, None);
        }
    }

    // The page: the frame without the 23 at its right, under the strip; its paper is the front note's.
    let page = Rect::from_min_max(o + Vec2::new(0.0, sticky_note::HEADER * z), o + Vec2::new(page_right, high) * z);
    let radius = draw::radius_of(8.0 * z);
    match &shown_front {
        Some(f) => {
            let (paper, _, _) = sticky_note::colors(&f["content"]["stickyNote"]);
            ui.painter().rect_filled(page, egui::CornerRadius { sw: radius.sw, se: radius.se, ..Default::default() }, paper);
            let id = f["id"].as_str().unwrap_or_default().to_owned();
            sticky_note::body(app, ui, card.workspace_id, f, page, z);
            if app.editors.focus.as_deref() == Some(id.as_str()) {
                ui.ctx().memory_mut(|m| m.request_focus(Id::NULL.with(("editor", id.as_str()))));
                app.editors.focus = None;
            }
        }
        None => {
            ui.painter().rect_filled(page, egui::CornerRadius { sw: radius.sw, se: radius.se, ..Default::default() }, t.note_paper);
            let c = page.center();
            tools::text(ui, c.x, c.y - 8.125 * z, 16.25 * z, pick(app, "Solte notas aqui", "Drop notes here"), sans(11.375 * z, 400.0), t.note_ink, Align2::CENTER_TOP, None);
        }
    }
    if let Some((rect, paper, label, ink)) = front_tab {
        paint_tab(ui, rect.min, z, tall, paper, Color32::from_black_alpha(0x2e));
        tab_label(ui, rect, z, tall, &label, ink.gamma_multiply(0.85));
    }

    // While a tab is dragged out: the ghost of 140 by 90 in its paper, where the tab's centre moved with the pointer.
    if let Some((i, d)) = drag
        && d.x.abs() > SPILL {
            let centre = tab_rect(i, tall).center() + d * z;
            let ghost = Rect::from_center_size(centre, GHOST * z);
            let paper = all.get(i).map_or(t.note_paper, |p| sticky_note::colors(&p["content"]["stickyNote"]).0);
            let painter = tools::page_painter(ui, drag_id);
            painter.rect(ghost, draw::radius_of(8.0 * z), paper.gamma_multiply(0.9), Stroke::new(1.0, Color32::from_black_alpha(0x2e)), egui::StrokeKind::Inside);
        }
    if let Some((i, d)) = released {
        ui.data_mut(|data| data.insert_temp::<Option<(usize, Vec2)>>(drag_id, None));
        let page = &all[i];
        if d.x.abs() > SPILL {
            let f = &card.node["frame"];
            let (fx, fy) = (f["x"].as_f64().unwrap_or(0.0) as f32, f["y"].as_f64().unwrap_or(0.0) as f32);
            let centre = Pos2::new(fx + page_right - 2.0 + TAB_WIDTH / 2.0 + d.x, fy + RAIL_INSET + i as f32 * (tall - TAB_OVERLAP) + tall / 2.0 + d.y);
            let nodes = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["nodes"].as_array()).cloned().unwrap_or_default();
            let inside = |n: &Value| { let f = &n["frame"]; let (x, y, w, h) = (f["x"].as_f64().unwrap_or(0.0) as f32, f["y"].as_f64().unwrap_or(0.0) as f32, f["width"].as_f64().unwrap_or(0.0) as f32, f["height"].as_f64().unwrap_or(0.0) as f32);
                centre.x >= x && centre.x <= x + w && centre.y >= y && centre.y <= y + h };
            let other = nodes.iter().filter(|n| n["content"]["kind"] == "noteStack" && n["id"] != card.node["id"] && inside(n)).max_by(|a, b| a["zIndex"].as_f64().unwrap_or(0.0).total_cmp(&b["zIndex"].as_f64().unwrap_or(0.0)));
            match other {
                Some(o) => { let _ = app.store.change("noteStack.drop", card.workspace_id, vec![o["id"].clone(), page["id"].clone()]); }
                None => { let _ = app.store.change("noteStack.spill", card.workspace_id, vec![node_id.clone().into(), page["id"].clone(), json!({ "x": centre.x - GHOST.x / 2.0, "y": centre.y - GHOST.y / 2.0 })]); }
            }
        } else {
            let to = (i as f32 + (d.y / (tall - TAB_OVERLAP)).round()).clamp(0.0, all.len() as f32 - 1.0) as usize;
            if to != i {
                let _ = app.store.change("noteStack.reorder", card.workspace_id, vec![node_id.clone().into(), i.into(), to.into()]);
            }
        }
    } else if let Some(i) = pressed
        && all.get(i).map(|p| &p["id"]) != shown_front.as_ref().map(|f| &f["id"]) {
            let _ = app.store.change("noteStack.front", card.workspace_id, vec![node_id.clone().into(), all[i]["id"].clone()]);
        }
    let menu_key = format!("stack-tab:{node_id}");
    let page_id = Id::NULL.with(("stack-menu-page", node_id.as_str()));
    if let Some((i, at)) = menu_at {
        ui.data_mut(|d| d.insert_temp(page_id, all[i].clone()));
        tools::open_menu(app, &menu_key, at);
    }
    if let Some(page) = ui.data(|d| d.get_temp::<Value>(page_id)) {
        tab_menu(app, ui, card, &node_id, &page, &menu_key);
    }
    pages_popover(app, ui, card, &node_id, &all, shown_front.as_ref());
    ask_delete(app, ui, card.workspace_id, &node_id);
}

/// The rows of the menu of a tab (the short one of a row of the list: its last two).
fn tab_menu(app: &mut App, ui: &mut Ui, card: &Card, node_id: &str, page: &Value, key: &str) {
    let locked = page["content"]["stickyNote"]["isContentLocked"] == true;
    let x = app.texts;
    let english = x.english;
    let colors: Vec<Item<u8>> = sticky_note::COLORS.iter().enumerate().map(|(i, c)| Item::row(if english { c.4 } else { c.3 }, 10 + i as u8)).collect();
    let l = |pt: &str, en: &str| if english { en.to_owned() } else { pt.to_owned() };
    let items = vec![
        Item::not(format!("{} ({})", x.get("menuRename"), x.get("unavailable"))),
        Item::row(if locked { x.get("menuUnlockContent") } else { x.get("menuLockContent") }, 1),
        Item::row(x.get("menuCopyContent"), 2),
        Item::row(x.get("menuShowInFolder"), 3),
        Item::sub(x.get("menuColor"), colors),
        Item::separator(),
        Item::row(l("Adicionar Nota", "Add Note"), 4),
        Item::row(l("Remover do Fichário", "Remove from the Binder"), 5),
        Item::row(l("Apagar Nota", "Delete Note"), 6).danger(),
    ];
    let Some(choice) = tools::menu(app, ui, key, &items) else { return };
    let ws = card.workspace_id;
    let page_id = page["id"].as_str().unwrap_or_default().to_owned();
    let patch = |app: &mut App, fields: Value| { let _ = app.store.change("node.patch", ws, vec![page_id.clone().into(), json!({ "content": { "kind": "stickyNote", "patch": fields } })]); };
    match choice {
        1 => patch(app, json!({ "isContentLocked": !locked })),
        2 => if let Ok(text) = app.store.call("note.read", vec![ws.into(), page_id.clone().into()]) { ui.ctx().copy_text(text.as_str().unwrap_or_default().to_owned()) },
        3 => { let _ = app.store.call("note.reveal", vec![ws.into(), page_id.clone().into()]); }
        4 => add_page(app, ws, card.node, Some(&page_id)),
        5 => { let _ = app.store.change("noteStack.spill", ws, vec![node_id.into(), page_id.clone().into(), Value::Null]); }
        6 => ui.data_mut(|d| { d.insert_temp(Id::NULL.with(("stack-ask-delete", node_id)), page_id.clone()); }),
        c if c >= 10 => patch(app, json!({ "color": sticky_note::COLORS[(c - 10) as usize].0, "customColor": null })),
        _ => {}
    }
}

/// AskDelete: the question before a note is deleted, in the words the canvas uses for any card.
fn ask_delete(app: &mut App, ui: &mut Ui, workspace: &str, node_id: &str) {
    let id = Id::NULL.with(("stack-ask-delete", node_id));
    let Some(page) = ui.data(|d| d.get_temp::<String>(id)) else { return };
    let title = pick(app, "Excluir este item?", "Delete this item?");
    let (body, go, cancel) = (app.texts.get("deleteItemsBody"), app.texts.get("delete"), app.texts.get("cancel"));
    if let Some(answer) = dialog::confirm(app, ui, id.with("box"), title, body, go, cancel) {
        ui.data_mut(|d| d.remove::<String>(id));
        if answer {
            let _ = app.store.change("node.deleteMany", workspace, vec![json!([page])]);
        }
    }
}

/// The list of the pages, opened by "+N": 330 by 460 at the right of that tab, 6 away. The name of the stack and how
/// many pages it has, every page tinted with its paper (the shown one ringed), its name and its first line that is not
/// empty; a press shows that page; "Nova Página" makes one first.
fn pages_popover(app: &mut App, ui: &mut Ui, card: &Card, node_id: &str, all: &[Value], front: Option<&Value>) {
    let pop = Id::NULL.with(("stack-pages", node_id));
    let Some(anchor) = tools::opened(ui, pop) else { return };
    let window = ui.ctx().content_rect();
    let at = Pos2::new((anchor.right() + 6.0).round().clamp(8.0, window.right() - 338.0), anchor.top().round().clamp(8.0, window.bottom() - 468.0));
    let rect = Rect::from_min_size(at, Vec2::new(330.0, 460.0));
    let t = app.theme;
    let stack_name = card.node["content"]["noteStack"]["name"].as_str().unwrap_or_default().to_owned();
    let lines: Vec<String> = all.iter().map(|p| {
        let id = p["id"].as_str().unwrap_or_default();
        let text = app.editors.open.get(id).map(|e| e.text.clone()).or_else(|| app.store.call("note.read", vec![card.workspace_id.into(), id.into()]).ok().and_then(|v| v.as_str().map(str::to_owned))).unwrap_or_default();
        text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned()
    }).collect();
    let english = app.texts.english;
    let picked = tools::floating(app, ui, pop, rect, anchor, |app, ui, r| {
        let inner = r.shrink(1.0 + 9.75);
        let mut y = inner.top();
        app.glyphs.paint(ui, "folder", Pos2::new(inner.left(), y + (17.1 - 12.0) / 2.0), 12.0, 2.0, t.fg);
        tools::text(ui, inner.left() + 18.5, y, 17.1, &stack_name, sans(12.0, 600.0), t.fg, Align2::LEFT_TOP, Some(inner.width() - 40.0));
        tools::text(ui, inner.right(), y + 1.0, 17.1, &all.len().to_string(), draw::mono(11.0), t.fg_muted, Align2::RIGHT_TOP, None);
        y += 17.1 + 6.5;
        let search = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 26.0));
        draw::rounded(ui, search, 6.125, Color32::TRANSPARENT, Stroke::new(1.0, t.border));
        app.glyphs.paint(ui, "search", Pos2::new(search.left() + 8.125, search.center().y - 5.5), 11.0, 2.0, t.fg_muted);
        tools::text(ui, search.left() + 8.125 + 11.0 + 6.5, search.center().y - 8.4 - 0.95, 16.8, if english { "Search pages" } else { "Buscar páginas" }, sans(12.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 26.0 + 6.5;
        let add = Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 30.0), inner.max);
        let mut picked = None;
        for (i, page) in all.iter().enumerate() {
            let row = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 40.75));
            if row.bottom() > add.top() - 6.5 { break }
            let (paper, _, _) = sticky_note::colors(&page["content"]["stickyNote"]);
            let response = ui.interact(row, pop.with(("row", i)), Sense::click());
            let chosen = Some(&page["id"]) == front.map(|f| &f["id"]);
            draw::rounded(ui, row, 6.125, paper.gamma_multiply(if response.hovered() { 0.24 } else { 0.15 }), if chosen { Stroke::new(1.0, paper.gamma_multiply(0.55)) } else { Stroke::NONE });
            let name = { let n = sticky_note::title(page); if n.is_empty() { if english { format!("Page {}", i + 1) } else { format!("Página {}", i + 1) } } else { n } };
            let top = row.top() + (40.75 - 16.0 - 1.0 - 14.0) / 2.0;
            tools::text(ui, row.left() + 8.125, top, 16.0, &name, sans(12.0, 500.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 16.25));
            tools::text(ui, row.left() + 8.125, top + 17.0, 14.0, &lines[i], sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(row.width() - 16.25));
            if response.clicked() { picked = Some(Some(i)) }
            y += 40.75 + 3.25;
        }
        let response = ui.interact(add, pop.with("add"), Sense::click());
        draw::rounded(ui, add, 6.125, t.fg.gamma_multiply(0.06), Stroke::new(1.0, t.border));
        tools::text(ui, add.center().x, add.center().y - 8.4, 16.8, if english { "New Page" } else { "Nova Página" }, sans(12.0, 400.0), t.fg, Align2::CENTER_TOP, None);
        if response.clicked() { picked = Some(None) }
        picked
    }).flatten();
    match picked {
        Some(Some(i)) => {
            tools::close(ui, pop);
            let _ = app.store.change("noteStack.front", card.workspace_id, vec![node_id.into(), all[i]["id"].clone()]);
        }
        Some(None) => {
            tools::close(ui, pop);
            add_page(app, card.workspace_id, card.node, None);
        }
        None => {}
    }
}

/// StackToolbar: "Nova Página", then the tools of its front note; the one that deletes asks about that note.
pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    let front = front(app, card.workspace_id, card.node);
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    tools::pill(app, ui, slot, |app, ui, bar: &mut Bar| {
        if bar.tool(app, ui, "plus", pick(app, "Nova Página", "New Page"), false, false).is_some_and(|r| r.clicked()) {
            add_page(app, card.workspace_id, card.node, None);
        }
        let Some(front) = &front else { return None };
        bar.separator(app, ui);
        let ask = sticky_note::toolbar_of(app, ui, card.workspace_id, front, &links, connecting, bar);
        if matches!(ask, Some(Ask::Delete)) {
            ui.data_mut(|d| d.insert_temp(Id::NULL.with(("stack-ask-delete", node_id.as_str())), front["id"].as_str().unwrap_or_default().to_owned()));
            return None;
        }
        ask
    });
    slot.links = links;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tabs_fit_the_height_of_the_card() {
        // fichario-light: a card of 378 with two pages has two tabs of 120, the second 110 under the first.
        assert_eq!(tabs(378.0, 2), (2, false, 120.0));
        // One less than fits keeps a tab, and a last one stands for the rest.
        let (shown, rest, tall) = tabs(220.0, 9);
        assert_eq!((shown, rest), (2, true));
        assert!((tall - (220.0 - 20.0 + 20.0) / 3.0).abs() < 1e-4);
        assert_eq!(tabs(30.0, 3).2, TAB_MIN);
        assert_eq!(tabs(300.0, 0), (0, false, 0.0));
    }

    #[test]
    fn a_tab_curves_back_over_a_third_of_it_at_most() {
        let outline = tab_outline(30.0);
        assert_eq!(outline[0], Pos2::ZERO);
        assert_eq!(*outline.last().unwrap(), Pos2::new(0.0, 30.0));
        assert!((outline[16].y - 10.0).abs() < 1e-4 && (outline[16].x - TAB_WIDTH).abs() < 1e-4);
    }
}
