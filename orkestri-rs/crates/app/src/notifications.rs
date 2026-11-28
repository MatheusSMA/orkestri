// Own (owner request 2026-11-19): the app's notifications, kept while it runs: the ones the desktop sends to the system
// (a routine that fired, a monitored terminal that finished working: desktop_host.rs `watch_work`) also land here. The
// composer's `@` "Notificações" and the shortcut "Mostrar todas as notificações" open the list; "Ir para a próxima
// notificação" brings the canvas to the terminal of the oldest one not seen yet.
use crate::App;
use crate::draw;
use crate::ui::type_;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::Value;

pub struct Item {
    title: String,
    detail: String,
    at: f64,
    workspace: Option<String>,
    terminal: Option<String>,
    seen: bool,
}

#[derive(Default)]
pub struct Notifications {
    list: Vec<Item>,
    pub open: bool,
}

const KEEP: usize = 100;

/// The event `ork.notification` of the desktop: { title, subtitle, body, workspaceId?, terminalId? }.
pub fn posted(app: &mut App, note: &Value) {
    let s = |k: &str| note[k].as_str().unwrap_or_default().to_owned();
    let detail = [s("subtitle"), s("body")].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
    app.notifications.list.insert(0, Item { title: s("title"), detail, at: ork_core::now_ms(), workspace: note["workspaceId"].as_str().map(str::to_owned),
        terminal: note["terminalId"].as_str().map(str::to_owned), seen: false });
    app.notifications.list.truncate(KEEP);
}

impl Notifications {
    /// Own (BUGS #111): the terminal finished and waits for the person: a notification of it not seen yet.
    pub fn waiting(&self, terminal: &str) -> bool {
        self.list.iter().any(|n| !n.seen && n.terminal.as_deref() == Some(terminal))
    }

    /// The person went to the terminal: its notifications are seen.
    pub fn seen(&mut self, terminal: &str) {
        self.list.iter_mut().filter(|n| n.terminal.as_deref() == Some(terminal)).for_each(|n| n.seen = true);
    }
}

pub fn toggle(app: &mut App) {
    app.notifications.open = !app.notifications.open;
}

/// "Ir para a próxima notificação": the oldest not seen yet, its terminal brought to the middle and selected.
pub fn next(app: &mut App) {
    let Some(i) = app.notifications.list.iter().rposition(|n| !n.seen) else { return };
    go(app, i);
}

fn go(app: &mut App, i: usize) {
    let item = &mut app.notifications.list[i];
    item.seen = true;
    let (ws, terminal) = (item.workspace.clone(), item.terminal.clone());
    open(app, ws.as_deref(), terminal.as_deref());
}

/// Opens workspace `ws` on `terminal`'s card, brought to the middle and selected anew (so it takes the keyboard).
fn open(app: &mut App, ws: Option<&str>, terminal: Option<&str>) {
    if let Some(ws) = ws.filter(|w| Some(*w) != app.active_id()) {
        app.switch_to(ws);
    }
    let Some(terminal) = terminal else { return };
    app.notifications.seen(terminal);
    // The card that holds that terminal.
    let node = app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .find(|n| n["content"]["terminal"]["id"] == terminal).and_then(|n| n["id"].as_str()).map(str::to_owned);
    if let Some(node) = &node {
        crate::cards::terminal::forget_selected(app, node);
    }
    app.canvas.reveal = node;
}

/// Own (owner checklist 2026-11-26, BUGS #324): a terminal's notification of the system was clicked: Orkestri, already
/// brought up by the click, opens on that terminal.
pub fn clicked(app: &mut App) {
    let Some((ws, terminal)) = crate::desktop_host::os::CLICKED.lock().unwrap().take() else { return };
    open(app, Some(&ws), Some(&terminal));
}

/// "há 3 min", "agora".
fn ago(app: &App, at: f64) -> String {
    let min = ((ork_core::now_ms() - at) / 60000.0).floor().max(0.0) as i64;
    match min {
        0 => app.texts.get("notifications.now").to_owned(),
        m if m < 60 => app.texts.call("notifications.minutes", &[&m.to_string()]),
        m => app.texts.call("notifications.hours", &[&(m / 60).to_string()]),
    }
}

/// The list, while it is open: a box of 340 under the window's top right corner, newest first; a row goes to its
/// terminal. A press outside it or Esc closes it.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !app.notifications.open {
        return;
    }
    let t = app.theme;
    let window = ui.ctx().content_rect();
    let (row_h, head) = (46.0, 40.0);
    let rows = app.notifications.list.len().max(1) as f32;
    let height = (head + rows * row_h + 8.0).min(window.height() - 120.0);
    let rect = Rect::from_min_size(Pos2::new(window.right() - 340.0 - 12.0, window.top() + 52.0), Vec2::new(340.0, height));
    let mut chosen = None;
    let id = Id::NULL.with("ork-notifications");
    let open = crate::cards::tools::floating(app, ui, id, rect, Rect::NOTHING, |app, ui, rect| {
        let (f, l) = type_::TITLE;
        draw::text(ui, rect.left() + 16.0, rect.top() + (head - l) / 2.0, l, app.texts.get("notifications.title"), f, t.fg, Align2::LEFT_TOP, None);
        ui.painter().hline(rect.x_range(), rect.top() + head, Stroke::new(1.0, t.border));
        let mut y = rect.top() + head + 4.0;
        if app.notifications.list.is_empty() {
            let (f, l) = type_::BODY;
            draw::text(ui, rect.left() + 16.0, y + 10.0, l, app.texts.get("notifications.none"), f, t.fg_muted, Align2::LEFT_TOP, None);
        }
        for i in 0..app.notifications.list.len() {
            if y + row_h > rect.bottom() {
                break;
            }
            let row = Rect::from_min_size(Pos2::new(rect.left() + 4.0, y), Vec2::new(rect.width() - 8.0, row_h));
            let r = ui.interact(row, id.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hovered() {
                ui.painter().rect_filled(row, draw::radius_of(6.0), t.bg_hover);
            }
            let (glyph, color, title, detail, at, seen) = {
                let n = &app.notifications.list[i];
                (if n.terminal.is_some() { "bell-dot" } else { "calendar-clock" }, if n.seen { t.fg_muted } else { egui::Color32::from_rgb(0xed, 0x4d, 0x1d) }, n.title.clone(), n.detail.clone(), n.at, n.seen)
            };
            crate::ui::glyph(app, ui, glyph, Pos2::new(row.left() + 10.0, y + 9.0), 14.0, color);
            let (f, l) = if seen { type_::BODY_MEDIUM } else { type_::BODY_STRONG };
            let when = ago(app, at);
            let (sf, sl) = type_::SMALL;
            let ww = draw::width(ui, &when, sf);
            draw::text(ui, row.right() - 10.0, y + 6.0, sl, &when, sf, t.fg_muted, Align2::RIGHT_TOP, None);
            draw::text(ui, row.left() + 32.0, y + 5.0, l, &title, f, t.fg, Align2::LEFT_TOP, Some(row.width() - 32.0 - ww - 18.0));
            draw::text(ui, row.left() + 32.0, y + 5.0 + l, sl, &detail, sf, t.fg_muted, Align2::LEFT_TOP, Some(row.width() - 42.0));
            if r.clicked() {
                chosen = Some(i);
            }
            y += row_h;
        }
    });
    if let Some(i) = chosen {
        go(app, i);
        app.notifications.open = false;
    }
    if open.is_none() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.notifications.open = false;
    }
}
