// Own (owner request 2026-12-02, BUGS #486): the archive of a workspace. Cards dragged onto the box beside the simple
// view's switch are put away as one resting piece (desktop `workspace.archive`: a workspace of their own, marked
// `archiveOf` this one and kept out of the sidebar); the box opens the list of what was put away, and a piece dragged
// from it onto the canvas comes back there, awake (`workspace.unarchive`).
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Id, Order, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use std::sync::Mutex;

/// The box's rect in the last frame, for the canvas's drop.
static BOX: Mutex<Option<Rect>> = Mutex::new(None);
/// The piece taken from the list and where it was let go, for the canvas.
static DROPPED: Mutex<Option<(String, Pos2, f64)>> = Mutex::new(None);

/// Whether a drag of cards let go at `p` is let go on the box.
pub fn over_box(p: Pos2) -> bool {
    BOX.lock().unwrap().is_some_and(|r| r.expand(4.0).contains(p))
}

/// The piece let go on the canvas in the last half second, once.
pub fn take_dropped(now: f64) -> Option<(String, Pos2)> {
    DROPPED.lock().unwrap().take().filter(|d| now - d.2 < 0.5).map(|(id, p, _)| (id, p))
}

/// The archived pieces of workspace `ws`.
fn pieces(app: &App, ws: &str) -> Vec<Value> {
    app.store.state.workspaces.iter().filter(|w| w["archiveOf"] == ws).cloned().collect()
}

/// What a piece is called in the list: its group's name, else the names of its first cards.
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

/// Puts the cards `ids` of workspace `ws` away.
pub fn archive(app: &mut App, ws: &str, ids: Vec<String>) {
    if ids.is_empty() {
        return;
    }
    if app.store.change("workspace.archive", ws, vec![json!(ids)]).is_ok() {
        let _ = app.store.reload();
    }
}

/// Brings piece `piece` back to workspace `ws`, its top left at `at` (canvas units).
pub fn unarchive(app: &mut App, ws: &str, piece: &str, at: (f64, f64)) {
    if app.store.change("workspace.unarchive", ws, vec![json!(piece), json!({ "x": at.0.round(), "y": at.1.round() })]).is_ok() {
        let _ = app.store.reload();
    }
}

/// The box at `rect` (beside the simple view's switch) and, opened, its list under it.
pub fn button(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let Some(ws) = app.active_id().map(str::to_owned) else { return };
    let t = app.theme;
    *BOX.lock().unwrap() = Some(rect);
    let list = pieces(app, &ws);
    let open_id = Id::NULL.with("ork-archive-open");
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let carrying = ui.input(|i| i.pointer.primary_down()) && ui.ctx().dragged_id().is_none() && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| rect.expand(4.0).contains(p));
    draw::fill(ui, rect, 999.0, if carrying { t.accent.gamma_multiply(0.35) } else { t.canvas_bg });
    let english = app.texts.english;
    let tip = if english { "Archive: drag cards here to put them away" } else { "Arquivo: arraste cards para cá para guardar" };
    if crate::shell::tool(app, ui, rect.shrink(3.25), "archive", crate::ui::icon::MENU, if open || carrying { t.accent } else { t.icon_soft }, tip).clicked() {
        open = !open;
    }
    if !list.is_empty() {
        let dot = Pos2::new(rect.right() - 7.0, rect.top() + 7.0);
        ui.painter().circle_filled(dot, 7.0, t.accent);
        ui.painter().text(dot, Align2::CENTER_CENTER, list.len().to_string(), egui::FontId::proportional(9.0), egui::Color32::WHITE);
    }
    let dragging_id = Id::NULL.with("ork-archive-dragging");
    let dragging: Option<String> = ui.data(|d| d.get_temp(dragging_id));
    let mut panel_at = None;
    if open {
        let width = 260.0;
        let rows = list.len().max(1) as f32;
        let panel = Rect::from_min_size(Pos2::new(rect.right() - width, rect.bottom() + 8.0), Vec2::new(width, 40.0 + rows * 44.0));
        let layer = egui::LayerId::new(Order::Foreground, Id::NULL.with("ork-archive-panel"));
        let fg = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(ui.ctx().content_rect()));
        draw::outer_shadow(&fg, panel.shrink(1.0), 22.0, 4.0, 6.0, 0x1a);
        draw::rounded(&fg, panel, 10.0, t.bg_elevated, Stroke::new(1.0, t.border));
        fg.interact(panel, Id::NULL.with("ork-archive-paper"), Sense::click());
        panel_at = Some(panel);
        let head = if english { "Archive · drag one onto the canvas" } else { "Arquivo · arraste um para o canvas" };
        draw::text(&fg, panel.left() + 12.0, panel.top() + 11.0, 16.0, head, sans(11.5, 600.0), t.fg_muted, Align2::LEFT_TOP, Some(width - 24.0));
        if list.is_empty() {
            let none = if english { "Drag selected cards onto the box to put them away." } else { "Arraste cards selecionados até a caixa para guardar." };
            draw::text(&fg, panel.left() + 12.0, panel.top() + 40.0, 16.0, none, sans(11.5, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width - 24.0));
        }
        for (i, piece) in list.iter().enumerate() {
            let pid = piece["id"].as_str().unwrap_or_default().to_owned();
            let row = Rect::from_min_size(Pos2::new(panel.left() + 6.0, panel.top() + 34.0 + i as f32 * 44.0), Vec2::new(width - 12.0, 40.0));
            let hit = fg.interact(row, Id::NULL.with(("ork-archive-row", &pid)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
            if hit.hovered() || dragging.as_deref() == Some(pid.as_str()) {
                draw::fill(&fg, row, 6.0, t.fg.gamma_multiply(0.06));
            }
            crate::ui::glyph(app, &fg, "square-dashed", Pos2::new(row.left() + 8.0, row.top() + 7.0), 13.0, t.accent);
            draw::text(&fg, row.left() + 28.0, row.top() + 4.0, 16.0, &label(piece), sans(12.0, 600.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 36.0));
            let count = piece["nodes"].as_array().map_or(0, Vec::len);
            let sub = if english { format!("{count} cards · resting") } else { format!("{count} cards · em descanso") };
            draw::text(&fg, row.left() + 28.0, row.top() + 21.0, 14.0, &sub, sans(10.5, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(row.width() - 36.0));
            if hit.drag_started() {
                ui.data_mut(|d| d.insert_temp(dragging_id, pid.clone()));
            }
        }
        // A press out of the box and the list closes it.
        let away = ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| !panel.contains(p) && !rect.contains(p)));
        if away && dragging.is_none() {
            open = false;
        }
    }
    // The piece carried: its name under the pointer; let go out of the list, the canvas takes it.
    if let Some(pid) = dragging {
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if let (Some(p), Some(piece)) = (pointer, list.iter().find(|w| w["id"] == pid.as_str())) {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(Order::Tooltip, Id::NULL.with("ork-archive-ghost")));
            let text = label(piece);
            let w = draw::width(ui, &text, sans(12.0, 600.0)) + 40.0;
            let ghost = Rect::from_min_size(p + Vec2::new(10.0, 10.0), Vec2::new(w, 30.0));
            painter.rect(ghost, 8.0, t.bg_elevated, Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
            painter.text(ghost.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), t.fg);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if ui.input(|i| i.pointer.any_released()) {
            ui.data_mut(|d| d.remove::<String>(dragging_id));
            if let Some(p) = pointer.filter(|p| !rect.contains(*p) && !panel_at.is_some_and(|r: Rect| r.contains(*p))) {
                *DROPPED.lock().unwrap() = Some((pid, p, ui.input(|i| i.time)));
                open = false;
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
}
