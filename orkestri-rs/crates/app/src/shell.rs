// ui/src/shell/AppShell.jsx and ui/styles/shell.css: the sidebar of workspaces, its groups and folders, the controls
// over the main area, and (in `frame`) what the shell draws over everything: notice, toast, menus, boxes, the panels
// of partituras and routines, the boxes of the floors, the introduction and the quit layer.
pub(crate) mod boxes;
mod onboarding;
mod quitting;
mod slide;

use crate::dialog;
use crate::draw::{self, sans};
use crate::{App, Workspace};
use eframe::egui::{self, Align2, Color32, CursorIcon, Id, Key, Order, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};

use crate::menu::{Item, Outcome};
pub use boxes::emoji;

/// The width of the window's own buttons at the top right (min, max, close), drawn by `caption_buttons`.
pub const CAPTION_WIDTH: f32 = 3.0 * CAPTION_BUTTON;
const CAPTION_BUTTON: f32 = 46.0;

/// What a workspace row carries while it is dragged: its id.
#[derive(Clone)]
struct Carried(String);

enum Target {
    Workspace(Value),
    Group(Value),
    Folder(Value),
    /// Own (BUGS #642): another computer whose workspaces are listed: which (`id`) and its name here.
    Computer(Value),
}

/// The menu of computer `id`, called `name` here.
pub fn computer_menu(app: &mut App, at: Pos2, id: &str, name: &str) {
    app.shell.menu = Some((crate::menu::Menu::new(at), Target::Computer(json!({ "id": id, "name": name }))));
}

/// A box of one name (GroupDialog): what it makes or renames.
#[derive(Clone)]
enum Naming {
    NewGroup,
    RenameGroup(String),
    NewFolder { group: Option<String>, after: Option<String> },
    RenameFolder(String),
    RenameComputer(String),
}

enum Asking {
    Workspace(String, String),
    Group(String, String),
    Folder(String, String),
}

/// The state of the shell (AppShell's useState), and of the hosts it draws.
pub struct State {
    /// Whether the sidebar is asked to be shown (`sidebar`); `App::sidebar_open` says whether it is drawn, during a slide too.
    pub open: bool,
    /// The width chosen with the handle.
    pub width: f32,
    slide: Option<(f32, f32, f64)>,
    resizing: Option<(f32, f32)>,
    pub(crate) layout: Value,
    loaded: bool,
    scroll: f32,
    menu: Option<(crate::menu::Menu, Target)>,
    /// The select whose options are open, and their menu.
    select: Option<(Id, crate::menu::Menu)>,
    renaming: Option<(String, String, bool)>,
    naming: Option<(Naming, String, bool)>,
    asking: Option<Asking>,
    workspace_box: Option<boxes::WorkspaceBox>,
    /// Own (BUGS #121): the workspaces whose terminals are listed under their row (Mostrar Terminais).
    terminals_shown: std::collections::HashSet<String>,
    /// Own (owner request 2026-11-25, BUGS #288): the workspace whose card list a press on its terminal count opened, and
    /// where (the count's right top).
    count_popup: Option<(String, Pos2)>,
    /// A short message at the foot of the window, and when it was shown (it goes after 4 s).
    pub toast: Option<(String, f64)>,
    /// The desktop said the app is ending ('app.onQuitting'): the quit layer is shown and stays.
    pub quitting: bool,
    intro: onboarding::Intro,
    pub floors: crate::floors::State,
    pub partituras: crate::partituras::State,
    pub routines: crate::routines::State,
}

impl Default for State {
    fn default() -> Self {
        State {
            open: true,
            width: slide::MIN,
            slide: None,
            resizing: None,
            layout: json!({ "groups": [], "topLevelItems": [] }),
            loaded: false,
            scroll: 0.0,
            menu: None,
            select: None,
            renaming: None,
            naming: None,
            asking: None,
            workspace_box: None,
            terminals_shown: Default::default(),
            count_popup: None,
            toast: None,
            quitting: false,
            intro: Default::default(),
            floors: Default::default(),
            partituras: Default::default(),
            routines: Default::default(),
        }
    }
}

/// Shows a short message at the foot of the window for 4 seconds.
pub fn toast(app: &mut App, ui: &egui::Ui, text: &str) {
    app.shell.toast = Some((text.to_owned(), ui.input(|i| i.time)));
}

/// The shell's part of a frame, called before anything is drawn: the keys of the window and the slide of the sidebar;
/// then, on layers of their own, everything the shell shows over the app. (The theme and language: settings::follow.)
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    if !app.shell.loaded {
        app.shell.loaded = true;
        if let Ok(layout) = app.store.call("sidebar.get", vec![]) {
            app.shell.layout = layout;
        }
    }
    // The window is asked to close: the app ends, and says so until it is gone (the desktop's app.onQuitting).
    if ui.input(|i| i.viewport().close_requested()) {
        app.shell.quitting = true;
    }
    keys(app, ui);
    hear(app);
    step_slide(app, ui);
    let fg = app.theme.fg;
    ui.data_mut(|d| d.insert_temp(Id::NULL.with(CAPTION_INK), fg));
    let window = ui.max_rect();
    let main = Rect::from_min_max(Pos2::new(window.left() + if app.sidebar_open { app.sidebar_width } else { 0.0 }, window.top()), window.max);
    notice(app, ui, main);
    toast_layer(app, ui, window);
    crate::recruits::show(app, ui, main);
    crate::partituras::host(app, ui);
    crate::routines::host(app, ui);
    crate::floors::host(app, ui);
    boxes_layer(app, ui);
    menus(app, ui);
    transfers(app, ui);
    if !app.store.state.onboarded {
        onboarding::show(app, ui);
    }
    if app.shell.quitting {
        quitting::show(app, ui);
    }
}

/// The window events the canvas queued for the shell's hosts (`Canvas::asks`): the boxes of the floors, of the scores and
/// the panel of the scores. The others stay for their modules.
fn hear(app: &mut App) {
    let asks = std::mem::take(&mut app.canvas.asks);
    for (name, d) in asks {
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_owned();
        let floor = |kind: &'static str| crate::floors::Ask {
            kind,
            workspace_id: text("workspaceId"),
            floor_id: text("floorId"),
            name: text("name"),
            cards: d["cards"].as_array().map_or_else(|| d["cards"].as_u64().unwrap_or(0) as usize, Vec::len),
            status: d["status"].clone(),
            isolation: d["isolation"].clone(),
        };
        match name {
            "ork-floors-opened" => crate::floors::opened(app),
            "ork-floor-new" => crate::floors::ask(app, floor("new")),
            "ork-floor-rename" => crate::floors::ask(app, floor("rename")),
            "ork-floor-delete" => crate::floors::ask(app, floor("delete")),
            "ork-floor-status" => crate::floors::ask(app, floor("status")),
            "ork-floor-land" => crate::floors::ask(app, floor("land")),
            "ork-floor-info" => crate::floors::ask(app, floor("info")),
            "ork-partituras-toggle" => app.partituras_open = !app.partituras_open,
            "ork-partitura-new" | "ork-partitura-update" => {
                let ids = d["ids"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
                crate::partituras::ask(app, if name == "ork-partitura-new" { "new" } else { "update" }, &text("workspaceId"), ids);
            }
            _ => app.canvas.asks.push((name, d)),
        }
    }
}

/// Ctrl+comma opens the settings; the changeable shortcuts move to the next or previous workspace, unless a box is open.
/// Both are the window's (AppShell.jsx): a terminal with the keyboard keeps a press it types.
fn keys(app: &mut App, ui: &egui::Ui) {
    use crate::settings::shortcuts as keymap;
    // While a shortcut is recorded the keys belong to its button alone.
    if app.settings_ui.panel.part.recording.is_some() {
        return;
    }
    let ctx = ui.ctx();
    let nodes = app.store.state.workspaces.iter().find(|w| w["id"].as_str() == app.active_id()).and_then(|w| w["nodes"].as_array().cloned()).unwrap_or_default();
    let held = keymap::keyboard_terminal(ctx, &nodes).is_some();
    for (key, m) in keymap::presses(ctx) {
        if key == Key::Comma && m.ctrl && !m.alt && !m.shift {
            keymap::take(ctx, key, m);
            app.settings.get_or_insert("general");
            return;
        }
        if keymap::boxed(app, ctx) {
            return;
        }
        // The other actions belong to the canvas.
        let step = match keymap::action_of(key, m, &app.store.state.preferences) {
            Some("nextWorkspace") if !(held && keymap::typed(key, m)) => 1,
            Some("previousWorkspace") if !(held && keymap::typed(key, m)) => -1,
            // Own (owner request 2026-11-19): notifications.rs; the original's partituras key (BUGS #80). Heard before a
            // terminal would type them.
            Some(action @ ("nextNotification" | "showNotifications" | "partituras")) => {
                keymap::take(ctx, key, m);
                match action {
                    "nextNotification" => crate::notifications::next(app),
                    "showNotifications" => crate::notifications::toggle(app),
                    _ if app.modules.on("partituras") => app.partituras_open = !app.partituras_open,
                    _ => {}
                }
                continue;
            }
            _ => continue,
        };
        let list: Vec<Workspace> = app.workspaces().into_iter().filter(|w| !w.read_only).collect();
        if list.is_empty() {
            continue;
        }
        let n = list.len() as i64;
        let at = list.iter().position(|w| Some(w.id.as_str()) == app.active_id()).map_or(-1, |a| a as i64);
        // As the JS: (at + 1) or (at + n - 1), modulo n, with at = -1 when no workspace is active.
        let next = &list[(at + if step > 0 { 1 } else { n - 1 }).rem_euclid(n) as usize];
        if Some(next.id.as_str()) != app.active_id() {
            let id = next.id.clone();
            app.switch_to(&id);
        }
    }
}

fn step_slide(app: &mut App, ui: &egui::Ui) {
    let Some((from, to, started)) = app.shell.slide else {
        app.sidebar_open = app.shell.open;
        app.sidebar_width = app.shell.width;
        return;
    };
    let width = slide::width(from, to, (ui.input(|i| i.time) - started) as f32);
    let ended = if app.shell.open { to - width < 0.05 } else { width <= slide::HIDDEN };
    if ended {
        app.shell.slide = None;
        app.sidebar_open = app.shell.open;
        app.sidebar_width = app.shell.width;
    } else {
        app.sidebar_open = true;
        app.sidebar_width = width;
        ui.ctx().request_repaint();
    }
}

pub(crate) fn toggle_sidebar(app: &mut App, ui: &egui::Ui) {
    let now = ui.input(|i| i.time);
    app.shell.open = !app.shell.open;
    app.shell.slide = Some(if app.shell.open { (slide::HIDDEN, app.shell.width, now) } else { (app.sidebar_width, 0.0, now) });
}

pub fn sidebar(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let t = app.theme;
    let texts = app.texts;
    draw::fill(ui, rect, 0.0, t.sidebar_bg);
    ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, t.sidebar_border));
    count_popup(app, ui.ctx());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect));
    ui.set_clip_rect(rect);

    // .ork-sidebar-bottom: 1 px rule above, padding 4.875 8.125, "Novo grupo" at the left, two 19.5 px buttons at the right.
    let bottom = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 30.25), Pos2::new(rect.right() - 1.0, rect.bottom()));
    ui.painter().hline(bottom.x_range(), bottom.top() + 0.5, Stroke::new(1.0, t.sidebar_border));
    let mid = bottom.top() + 1.0 + 4.875 + 9.75;
    app.glyphs.paint(ui, "folder", Pos2::new(bottom.left() + 8.125, mid - 11.375 / 2.0), 11.375, 2.0, t.fg_muted);
    let w = draw::text(ui, bottom.left() + 8.125 + 11.375 + 4.875, mid - 7.7, 15.4, texts.get("newGroup"), sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    let group = Rect::from_min_size(Pos2::new(bottom.left() + 8.125, mid - 9.75), Vec2::new(11.375 + 4.875 + w, 19.5));
    if ui.interact(group, ui.scope_id().with("new-group"), Sense::click()).on_hover_text(texts.get("newGroup")).clicked() {
        app.grouping = true;
    }
    let settings = Rect::from_min_size(Pos2::new(bottom.right() - 8.125 - 19.5, mid - 9.75), Vec2::splat(19.5));
    let routines = settings.translate(Vec2::new(-19.5 - 1.625, 0.0));
    if app.modules.on("routines") && small_button(app, ui, routines, "calendar-clock", texts.get("routines")).clicked() { // modules:
        app.routines_open = !app.routines_open;
    }
    if small_button(app, ui, settings, "settings", texts.get("settings")).clicked() {
        app.settings = Some("general");
    }

    // Own (owner request 2026-11-19, BUGS #91): no <UsageView compact> here; the limits are only in the canvas's corner (usage.rs).
    // Own (owner request 2026-11-19, BUGS #62): the store's row (extensions.rs) above the bottom, a rule above it.
    let store = Rect::from_min_max(Pos2::new(rect.left() + 4.875, bottom.top() - 4.875 - 27.95), Pos2::new(rect.right() - 1.0 - 4.875, bottom.top() - 4.875));
    ui.painter().hline(rect.left()..=rect.right() - 1.0, store.top() - 4.875 - 0.5, Stroke::new(1.0, t.sidebar_border));
    if store_row(app, ui, store) {
        app.extensions.open = !app.extensions.open;
    }
    // Own (owner request 2026-11-19, BUGS #70): while the store is open, it takes the place of the workspaces.
    let above = store.top() - 4.875 - 1.0;
    if app.extensions.open {
        crate::extensions::sidebar(app, ui, Rect::from_min_max(rect.min, Pos2::new(rect.right() - 1.0, above)));
    } else if crate::simple::agents::shown(app) {
        // Own (owner request 2026-11-20, BUGS #111): in the simple view, the agents of every workspace.
        crate::simple::agents::panel(app, ui, Rect::from_min_max(rect.min, Pos2::new(rect.right() - 1.0, above)));
    } else {
        workspaces(app, ui, rect, above);
    }

    // .ork-sidebar-resize: 6 px at the right edge, over everything; a drag sets the width between the measured limits.
    let handle = Rect::from_min_max(Pos2::new(rect.right() - 6.0, rect.top()), rect.max);
    let grip = ui.interact(handle, ui.scope_id().with("resize"), Sense::drag()).on_hover_cursor(CursorIcon::ResizeColumn);
    if grip.drag_started() {
        app.shell.resizing = Some((ui.input(|i| i.pointer.press_origin().map_or(0.0, |p| p.x)), app.shell.width));
    }
    if let (Some((start, width)), Some(p)) = (app.shell.resizing, grip.interact_pointer_pos()) {
        app.shell.width = (width + p.x - start).clamp(slide::MIN, slide::MAX);
        app.sidebar_width = app.shell.width;
    }
    if grip.drag_stopped() {
        app.shell.resizing = None;
    }
}

/// The sidebar's search field (`.ork-sidebar-top` filter): the pill, the search glyph, the placeholder while empty.
pub(crate) fn search(app: &mut App, ui: &mut egui::Ui, filter: Rect, text: &mut String, placeholder: &str, id: Id) {
    let t = app.theme;
    draw::fill(ui, filter, 999.0, t.bg_hover);
    app.glyphs.paint(ui, "search", Pos2::new(filter.left() + 11.375, filter.center().y - 6.5), 13.0, 2.0, t.fg_muted);
    let input = Rect::from_min_max(Pos2::new(filter.left() + 11.375 + 13.0 + 6.5, filter.top()), Pos2::new(filter.right() - 11.375, filter.bottom()));
    if text.is_empty() {
        // Measured: the browser draws the placeholder of an input 0.95 px above the line box of plain text.
        draw::text(ui, input.left(), input.center().y - 9.1 - 0.95, 18.2, placeholder, sans(13.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    }
    let edit = egui::TextEdit::singleline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(egui::FontId::proportional(13.0))
        .text_color(t.fg)
        .desired_width(input.width());
    ui.put(Rect::from_center_size(input.center(), Vec2::new(input.width(), 18.2)), edit);
}

/// The top of the sidebar (the filter, "+" and the heading) and the list of workspaces, down to `bottom`.
fn workspaces(app: &mut App, ui: &mut egui::Ui, rect: Rect, bottom: f32) {
    let t = app.theme;
    let texts = app.texts;
    // .ork-sidebar-top: padding 12 9.75 4, a row (filter + "+") and the heading, 16 apart.
    let left = rect.left() + 9.75;
    let right = rect.right() - 1.0 - 9.75;
    let row_top = rect.top() + 12.0;
    let plus = Rect::from_min_size(Pos2::new(right - 32.5, row_top), Vec2::splat(32.5));
    let filter = Rect::from_min_max(Pos2::new(left, row_top), Pos2::new(plus.left() - 6.5, row_top + 32.5));
    let mut typed = std::mem::take(&mut app.filter);
    search(app, ui, filter, &mut typed, texts.get("filter"), Id::unique("ork-sidebar-filter"));
    app.filter = typed;
    if icon_button(app, ui, plus, "plus", 16.25, t.icon_softer, texts.get("newWorkspace")).clicked() {
        app.creating = true;
    }
    let heading_top = row_top + 32.5 + 16.0;
    // Own (BUGS #627): Computadores (BUGS #647), beside the list's name.
    let aside = if crate::simple::agents::offered(app) { 36.0 } else { 11.0 };
    let join = Rect::from_center_size(Pos2::new(right - aside, heading_top + 7.7), Vec2::splat(22.0));
    if icon_button(app, ui, join, "monitor", 13.0, t.fg_muted, crate::cards::tools::pick(app, "Computadores conectados", "Connected computers")).clicked() {
        crate::coop::ui::ask_computers(app);
    }
    draw::text(ui, left + 3.25, heading_top, 15.4, &texts.get("workspaces").to_uppercase(), sans(11.0, 600.0).spacing(0.275), t.fg_muted, Align2::LEFT_TOP, None);
    // Own (BUGS #111): in the simple view, back to the Agents list.
    if crate::simple::agents::offered(app) {
        crate::simple::agents::switch(app, ui, Rect::from_center_size(Pos2::new(right - 11.0, heading_top + 7.7), Vec2::splat(22.0)), false);
    }

    // .ork-workspaces: padding 3.25 4.875 6.5, items 1.625 apart; it scrolls.
    let list = Rect::from_min_max(Pos2::new(rect.left() + 4.875, heading_top + 15.4 + 4.0 + 3.25), Pos2::new(rect.right() - 1.0 - 4.875, bottom - 6.5));
    let needle = app.filter.trim().to_lowercase();
    let all = app.workspaces();
    let shown: Vec<Workspace> = all.iter().filter(|w| w.name.to_lowercase().contains(&needle)).cloned().collect();
    if shown.is_empty() {
        let message = if all.is_empty() { texts.get("noWorkspace") } else { texts.get("noMatch") };
        let top = heading_top + 15.4 + 4.0 + 20.0;
        dialog::centred(ui, rect.center().x, top, rect.width() - 21.0, 18.2, message, sans(13.0, 400.0), t.fg_muted);
    } else {
        let flat = !needle.is_empty();
        // Own (owner request 2026-12-22, BUGS #638: "os espaços de trabalho ficar com cada pc q ele ta conectado"): the
        // workspaces of another computer stand under it, after this one's; a filter lists them all together.
        let mut computers: Vec<(String, Vec<Workspace>)> = vec![];
        let shown: Vec<Workspace> = shown.into_iter().filter(|w| {
            let Some(host) = app.store.state.workspaces.iter().find(|s| s["id"] == w.id.as_str()).and_then(crate::coop::computer).filter(|_| !flat) else { return true };
            match computers.iter_mut().find(|(h, _)| h == host) { Some((_, held)) => held.push(w.clone()), None => computers.push((host.to_owned(), vec![w.clone()])) }
            false
        }).collect();
        let (pinned, rest) = pinned_first(&app.store.state.workspaces, &shown);
        let ids: Vec<String> = rest.iter().map(|w| w.id.clone()).collect();
        let (top, groups) = entries(&app.shell.layout, &ids, flat);
        let lui = &mut ui.new_child(egui::UiBuilder::new().max_rect(list.with_max_y(list.bottom() + 6.5)));
        lui.set_clip_rect(list.with_min_y(list.top() - 3.25).with_max_y(list.bottom() + 6.5));
        let mut y = list.top() - app.shell.scroll;
        for w in &pinned {
            y = workspace_row(app, lui, list.left(), list.width(), y, w, true) + 1.625;
        }
        for entry in &top {
            y = draw_entry(app, lui, list.left(), list.width(), y, entry, &rest, true) + 1.625;
        }
        if !flat {
            for (group, held) in &groups {
                y = group_row(app, lui, list.left(), list.width(), y, group, held, &rest) + 1.625;
            }
        }
        for (host, held) in &computers {
            let (end, open) = crate::coop::ui::computer_row(app, lui, list.left(), list.width(), y, host, held.len());
            y = end + 1.625;
            for w in held.iter().filter(|_| open) {
                y = workspace_row(app, lui, list.left() + 13.0, list.width() - 13.0, y, w, false) + 1.625;
            }
        }
        // The list scrolls under the pointer when it is longer than its box.
        let overflow = (y - 1.625 + app.shell.scroll - list.bottom()).max(0.0);
        if ui.rect_contains_pointer(list) {
            app.shell.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        app.shell.scroll = app.shell.scroll.clamp(0.0, overflow);
    }
}

/// Own (owner request 2026-11-20, BUGS #121): the workspaces `shown` split into the pinned ones (Fixar: their snapshot's
/// `isPinned`), listed above everything else and out of their groups and folders, and the rest; each in the list's order.
fn pinned_first(snapshots: &[Value], shown: &[Workspace]) -> (Vec<Workspace>, Vec<Workspace>) {
    shown.iter().cloned().partition(|w| snapshots.iter().any(|s| s["id"] == w.id.as_str() && s["isPinned"] == true))
}

/// An item of a list of the sidebar: a workspace, or a folder (its JSON, read through the `_0` wrapper).
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Workspace(String),
    Folder(Value),
}

fn folder_of(item: &Value) -> Option<&Value> {
    let f = &item["folder"];
    if f["_0"].is_object() { Some(&f["_0"]) } else if f.is_object() { Some(f) } else { None }
}

/// The top of the list and each group with what it holds, for the workspaces `shown` (AppShell's `topLevel`, `itemsOf`):
/// a workspace in a group or a folder is listed there, the top of the list follows the stored order and then every
/// other workspace. With a filter typed (`flat`) every workspace that matches is listed at the top.
pub fn entries(layout: &Value, shown: &[String], flat: bool) -> (Vec<Entry>, Vec<(Value, Vec<Entry>)>) {
    let empty = vec![];
    let groups = layout["groups"].as_array().unwrap_or(&empty);
    let top_items = layout["topLevelItems"].as_array().unwrap_or(&empty);
    let ws_of = |item: &Value| item["workspace"]["id"].as_str().map(str::to_owned);
    let held_of = |item: &Value| folder_of(item).and_then(|f| f["workspaceIds"].as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>();
    let mut elsewhere: Vec<String> = vec![];
    if !flat {
        for group in groups {
            for item in group["items"].as_array().unwrap_or(&empty) {
                match ws_of(item) {
                    Some(id) => elsewhere.push(id),
                    None => elsewhere.extend(held_of(item)),
                }
            }
        }
        for item in top_items {
            elsewhere.extend(held_of(item));
        }
    }
    let items_of = |list: &[Value]| -> Vec<Entry> {
        list.iter().filter_map(|item| match folder_of(item) {
            Some(f) => Some(Entry::Folder(f.clone())),
            None => ws_of(item).filter(|id| shown.contains(id)).map(Entry::Workspace),
        }).collect()
    };
    let named: Vec<Value> = if flat { vec![] } else { top_items.iter().filter(|item| folder_of(item).is_some() || !ws_of(item).is_some_and(|id| elsewhere.contains(&id))).cloned().collect() };
    let mut top = items_of(&named);
    for id in shown {
        if !elsewhere.contains(id) && !named.iter().any(|item| ws_of(item).as_deref() == Some(id)) {
            top.push(Entry::Workspace(id.clone()));
        }
    }
    let grouped = groups.iter().map(|g| (g.clone(), items_of(g["items"].as_array().unwrap_or(&empty)))).collect();
    (top, grouped)
}

/// Draws an entry from `y` and answers where it ends. `top`: a row of the top of the list takes a workspace dropped on it.
#[allow(clippy::too_many_arguments)]
fn draw_entry(app: &mut App, ui: &mut egui::Ui, left: f32, width: f32, y: f32, entry: &Entry, shown: &[Workspace], top: bool) -> f32 {
    match entry {
        Entry::Workspace(id) => match shown.iter().find(|w| &w.id == id) {
            Some(w) => workspace_row(app, ui, left, width, y, w, top),
            None => y - 1.625,
        },
        Entry::Folder(folder) => folder_row(app, ui, left, width, y, folder, shown),
    }
}

/// `.ork-group`: 3.25 above, the heading of 21.9 (chevron in 13 px, the name 11 px 600 in capitals), what it holds 13 in.
#[allow(clippy::too_many_arguments)]
fn group_row(app: &mut App, ui: &mut egui::Ui, left: f32, width: f32, y: f32, group: &Value, held: &[Entry], shown: &[Workspace]) -> f32 {
    let t = app.theme;
    let id = group["id"].as_str().unwrap_or_default().to_owned();
    let open = group["isExpanded"] != false;
    let row = Rect::from_min_size(Pos2::new(left, y + 3.25), Vec2::new(width, 21.9));
    let ink = if t.dark { Color32::from_rgba_unmultiplied(235, 235, 245, 153) } else { Color32::from_rgba_unmultiplied(60, 60, 67, 153) };
    let r = ui.interact(row, Id::unique(("group-row", &id)), Sense::click());
    let toggle = Rect::from_min_size(Pos2::new(row.left() + 6.5, row.center().y - 6.5), Vec2::splat(13.0));
    let label = if open { app.texts.get("groupCollapse") } else { app.texts.get("groupExpand") };
    let tr = ui.interact(toggle, Id::unique(("group-toggle", &id)), Sense::click()).on_hover_text(label);
    app.glyphs.paint(ui, if open { "chevron-down" } else { "chevron-right" }, toggle.center() - Vec2::splat(9.75 / 2.0), 9.75, 2.0, ink);
    let name = group["name"].as_str().unwrap_or_default().to_uppercase();
    draw::text(ui, toggle.right() + 4.875, row.center().y - 7.7, 15.4, &name, sans(11.0, 600.0).spacing(0.275), ink, Align2::LEFT_TOP, Some(row.right() - 6.5 - toggle.right() - 4.875));
    if tr.clicked() {
        arrange(app, "sidebar.setGroupExpanded", vec![json!(id), json!(!open)]);
    }
    if r.secondary_clicked() {
        app.shell.menu = r.interact_pointer_pos().map(|p| (crate::menu::Menu::new(p), Target::Group(group.clone())));
    }
    if let Some(carried) = r.dnd_release_payload::<Carried>() {
        arrange(app, "sidebar.moveWorkspace", vec![json!(carried.0), json!(id), Value::Null]);
    }
    let mut bottom = row.bottom();
    if open {
        for (i, entry) in held.iter().enumerate() {
            let from = if i == 0 { bottom } else { bottom + 1.625 };
            bottom = draw_entry(app, ui, left + 13.0, width - 13.0, from, entry, shown, false);
        }
    }
    bottom
}

/// `.ork-folder`: its row (chevron, folder glyph, name at 13) opens and closes it and takes a workspace dropped on it.
#[allow(clippy::too_many_arguments)]
fn folder_row(app: &mut App, ui: &mut egui::Ui, left: f32, width: f32, y: f32, folder: &Value, shown: &[Workspace]) -> f32 {
    let t = app.theme;
    let id = folder["id"].as_str().unwrap_or_default().to_owned();
    let open = folder["isExpanded"] != false;
    let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 26.0));
    let r = ui.interact(row, Id::unique(("folder-row", &id)), Sense::click());
    let toggle = Rect::from_min_size(Pos2::new(row.left() + 6.5, row.center().y - 6.5), Vec2::splat(13.0));
    let label = if open { app.texts.get("folderCollapse") } else { app.texts.get("folderExpand") };
    let tr = ui.interact(toggle, Id::unique(("folder-toggle", &id)), Sense::click()).on_hover_text(label);
    app.glyphs.paint(ui, if open { "chevron-down" } else { "chevron-right" }, toggle.center() - Vec2::splat(9.75 / 2.0), 9.75, 2.0, t.sidebar_fg);
    app.glyphs.paint(ui, "folder", Pos2::new(toggle.right() + 4.875, row.center().y - 6.0), 12.0, 2.0, t.fg_muted);
    let name_left = toggle.right() + 4.875 + 12.0 + 4.875;
    draw::text(ui, name_left, row.center().y - 9.1, 18.2, folder["name"].as_str().unwrap_or_default(), sans(13.0, 400.0), t.sidebar_fg, Align2::LEFT_TOP, Some(row.right() - 6.5 - name_left));
    if tr.clicked() {
        arrange(app, "sidebar.setFolderExpanded", vec![json!(id), json!(!open)]);
    }
    if r.secondary_clicked() {
        app.shell.menu = r.interact_pointer_pos().map(|p| (crate::menu::Menu::new(p), Target::Folder(folder.clone())));
    }
    if let Some(carried) = r.dnd_release_payload::<Carried>() {
        arrange(app, "sidebar.moveWorkspaceToFolder", vec![json!(carried.0), json!(id)]);
    }
    let mut bottom = row.bottom();
    if open {
        let held: Vec<&Workspace> = folder["workspaceIds"].as_array().into_iter().flatten().filter_map(|v| shown.iter().find(|w| Some(w.id.as_str()) == v.as_str())).collect();
        for (i, w) in held.into_iter().enumerate() {
            let from = if i == 0 { bottom } else { bottom + 1.625 };
            bottom = workspace_row(app, ui, left + 16.25, width - 16.25, from, w, false);
        }
    }
    bottom
}

/// A call that answers the layout of the sidebar; a refusal changes nothing.
fn arrange(app: &mut App, name: &str, args: Vec<Value>) {
    if let Ok(layout) = app.store.call(name, args) {
        app.shell.layout = layout;
    }
}

fn workspace_row(app: &mut App, ui: &mut egui::Ui, left: f32, width: f32, y: f32, workspace: &Workspace, top: bool) -> f32 {
    let t = app.theme;
    // 4.875 above and below the tallest of its items: the name (18.2) or the terminal count (19.5).
    let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, if workspace.terminals > 0 { 29.25 } else { 27.95 }));
    // While it is being renamed the name is a field: Enter keeps it, Escape does not, leaving it keeps it.
    if let Some((_, draft, fresh)) = app.shell.renaming.as_mut().filter(|(id, _, _)| *id == workspace.id) {
        // .ork-workspace-rename: 27.95 high whatever the row shows, padding 0 8 inside its 1 px border.
        let row = Rect::from_min_size(row.min, Vec2::new(row.width(), 27.95));
        draw::rounded(ui, row, 6.125, t.bg, Stroke::new(1.0, t.accent));
        let focus = std::mem::take(fresh);
        let id = Id::unique(("rename", &workspace.id));
        let r = dialog::input(ui, id, row.shrink(1.0), 8.0, draft, sans(13.0, 400.0), 18.2, t.fg, "", t.fg_muted, 200, focus);
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if escape {
            app.shell.renaming = None;
        } else if (r.lost_focus() || enter) && !focus {
            let (_, draft, _) = app.shell.renaming.take().unwrap();
            let name = draft.trim();
            if !name.is_empty() && name != workspace.name {
                let _ = app.store.rename_workspace(&workspace.id, name);
            }
        }
        return row.bottom();
    }
    let sense = if workspace.read_only { Sense::hover() } else { Sense::click_and_drag() };
    let response = ui.interact(row, ui.scope_id().with(("workspace", &workspace.id)), sense);
    let far = workspace.id.starts_with("coop-");
    if !far { response.dnd_set_drag_payload(Carried(workspace.id.clone())); } // it stays under its computer
    let active = app.active_id() == Some(workspace.id.as_str());
    let hover = ui.ctx().animate_bool_with_time_and_easing(response.id, response.hovered() && !workspace.read_only, 0.15, ease);
    if active {
        draw::fill(ui, row, 6.125, t.sidebar_active);
    } else if hover > 0.0 {
        draw::fill(ui, row, 6.125, t.sidebar_hover.gamma_multiply(hover));
    }
    // button:disabled { opacity: .45 } for a workspace that can only be read.
    let a = if workspace.read_only { 0.45 } else { 1.0 };
    let mid = row.center().y;
    // The icon: a glyph by its id; own (owner, 2026-11-18): an emoji typed by the emoji panel, or the picture chosen when
    // the workspace was made (`picture:<file of its media folder>`), in the 16 px of the glyph.
    let icon = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.id.as_str()).and_then(|w| w["icon"].as_str()).unwrap_or_default().to_owned();
    let place = Rect::from_min_size(Pos2::new(row.left() + 6.5, mid - 8.0), Vec2::splat(16.0));
    if let Some(tex) = icon.strip_prefix("picture:").and_then(|file| boxes::workspace_picture(app, ui.ctx(), &workspace.id, file)) {
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter().add(egui::epaint::RectShape::filled(place, draw::radius_of(3.0), Color32::WHITE.gamma_multiply(a)).with_texture(tex.id(), uv));
    } else if boxes::is_emoji(&icon) {
        draw::text(ui, place.center().x, place.top(), 16.0, &icon, sans(13.0, 400.0), Color32::WHITE.gamma_multiply(a), Align2::CENTER_TOP, None);
    } else {
        app.glyphs.paint(ui, &workspace.glyph, place.min, 16.0, 2.0, workspace.color.gamma_multiply(a));
    }
    let mut right = row.right() - 8.0;
    if workspace.terminals > 0 {
        // .ork-workspace-count: padding 2.75 4.875, glyph 14, 3.25 gap, number 10 px 500 at least 13.5 wide.
        let count = workspace.terminals.to_string();
        let number = draw::width(ui, &count, sans(10.0, 500.0)).max(13.5);
        let left = right - 4.875 - number - 3.25 - 14.0 - 4.875;
        // Own (owner request 2026-11-25, BUGS #288): a click on the count lists the workspace's cards under it (a click on
        // one takes the canvas there), and closes the list again.
        let badge = Rect::from_min_max(Pos2::new(left, row.top() + 3.0), Pos2::new(right, row.bottom() - 3.0));
        let hit = ui.interact(badge, ui.scope_id().with(("workspace-count", &workspace.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.hovered() {
            draw::fill(ui, badge, 5.0, t.sidebar_hover);
        }
        if hit.clicked() {
            let open = app.shell.count_popup.as_ref().is_some_and(|(w, _)| *w == workspace.id);
            app.shell.count_popup = (!open).then(|| (workspace.id.clone(), Pos2::new(ui.clip_rect().right() + 8.0, row.top())));
        }
        app.glyphs.paint(ui, "terminal-window", Pos2::new(left + 4.875, mid - 7.0), 14.0, 2.0, t.fg_muted.gamma_multiply(a));
        draw::text(ui, left + 4.875 + 14.0 + 3.25, mid - 7.0, 14.0, &count, sans(10.0, 500.0), t.fg_muted.gamma_multiply(a), Align2::LEFT_TOP, None);
        right = left - 6.5;
    }
    // Own (BUGS #627): it runs on another computer, whose row it stands under but in a filtered list.
    if far && !app.filter.trim().is_empty() && let Some(w) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.id.as_str()).cloned() {
        right -= crate::coop::ui::row_mark(app, ui, &w, right, mid);
    }
    if workspace.floors > 0 && app.modules.on("floors") { // modules:
        app.glyphs.paint(ui, "layers", Pos2::new(right - 12.0, mid - 6.0), 12.0, 2.0, t.fg_muted.gamma_multiply(a));
        right -= 12.0 + 6.5;
    }
    // Own (owner request 2026-11-30, BUGS #435: "descansar um workspace todo ... fica descansado ali na barra"): a moon on
    // a resting workspace's row.
    if app.store.state.workspaces.iter().any(|w| w["id"] == workspace.id.as_str() && w["isUnloaded"] == true) {
        app.glyphs.paint(ui, "moon", Pos2::new(right - 12.0, mid - 6.0), 12.0, 2.0, t.fg_muted.gamma_multiply(a));
        right -= 12.0 + 6.5;
    }
    if workspace.read_only {
        let label = app.texts.get("readOnly");
        let w = draw::width(ui, label, sans(11.0, 400.0));
        draw::text(ui, right - w, mid - 9.1, 18.2, label, sans(11.0, 400.0), t.fg_muted.gamma_multiply(a), Align2::LEFT_TOP, None);
        right -= w + 6.5;
    }
    let name_left = row.left() + 6.5 + 16.0 + 6.5;
    // Own (BUGS #121): an unloaded workspace (Descarregar) is named in the muted ink.
    let unloaded = app.store.state.workspaces.iter().any(|w| w["id"] == workspace.id.as_str() && w["isUnloaded"] == true);
    let ink = if unloaded { t.fg_muted } else { t.sidebar_fg };
    draw::text(ui, name_left, mid - 9.1, 18.2, &workspace.name, sans(13.0, 400.0), ink.gamma_multiply(a), Align2::LEFT_TOP, Some(right - name_left));
    if response.double_clicked() && !far {
        app.shell.renaming = Some((workspace.id.clone(), workspace.name.clone(), true));
    } else if response.clicked() {
        app.switch_to(&workspace.id);
    }
    if response.secondary_clicked() {
        let snapshot = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.id.as_str()).cloned().unwrap_or_default();
        app.shell.menu = response.interact_pointer_pos().map(|p| (crate::menu::Menu::new(p), Target::Workspace(snapshot)));
    }
    if top && let Some(carried) = response.dnd_release_payload::<Carried>() && carried.0 != workspace.id {
        arrange(app, "sidebar.moveWorkspace", vec![json!(carried.0), Value::Null, json!(workspace.id)]);
    }
    let bottom = if app.modules.on("floors") { floor_rows(app, ui, row, workspace, active) } else { row.bottom() }; // modules: no floor rows
    if app.shell.terminals_shown.contains(&workspace.id) { terminal_rows(app, ui, row, bottom, workspace) } else { bottom }
}

/// Own (owner request 2026-11-20, BUGS #121): Mostrar Terminais, the terminals of the floor shown listed under the
/// workspace's rows as its floors are, in the full ink while they run; a press shows that terminal on the canvas.
fn terminal_rows(app: &mut App, ui: &mut egui::Ui, row: Rect, from: f32, workspace: &Workspace) -> f32 {
    let t = app.theme;
    let snapshot = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.id.as_str()).cloned().unwrap_or_default();
    // Own (BUGS #288): the terminals first, then the workspace's other cards (not its text blocks), each by its glyph.
    let mut terminals: Vec<(String, String, String, &'static str, bool)> = snapshot["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] != "textBlock").map(|n| {
        let kind = n["content"]["kind"].as_str().unwrap_or_default();
        let f = &n["content"]["terminal"];
        let name = if kind == "terminal" { f["name"].as_str().unwrap_or_default().to_owned() } else { crate::cards::title_of(n) };
        (n["id"].as_str().unwrap_or_default().to_owned(), f["id"].as_str().unwrap_or_default().to_owned(), name, kind_glyph(kind), kind == "terminal" && f["isUnloaded"] == true)
    }).filter(|(_, _, name, ..)| !name.is_empty()).collect();
    terminals.sort_by_key(|(_, _, _, g, _)| *g != "terminal-window");
    if terminals.is_empty() {
        return from;
    }
    let top = from + 1.625;
    let left = row.left() + 14.625 + 1.0 + 8.125;
    let mut y = top;
    let mut picked = None;
    for (node, terminal, name, glyph, off) in &terminals {
        let r = Rect::from_min_size(Pos2::new(left, y), Vec2::new(row.right() - left, 24.0));
        let response = ui.interact(r, Id::unique(("terminal-row", &workspace.id, node)), Sense::click());
        if response.hovered() {
            draw::fill(ui, r, 6.125, t.sidebar_hover);
        }
        let running = terminal.is_empty() || app.terminals.manager.as_ref().is_some_and(|m| m.is_running(terminal));
        let ink = if running { t.fg } else { t.fg_muted };
        app.glyphs.paint(ui, glyph, Pos2::new(r.left() + 6.5, r.center().y - 6.0), 12.0, 2.0, ink);
        let x = r.left() + 6.5 + 12.0 + 6.5;
        // Own (owner request 2026-12-28, BUGS #666): a moon on one that is off; a press on it turns it on.
        let moon = Rect::from_center_size(Pos2::new(r.right() - 12.0, r.center().y), Vec2::splat(20.0));
        let wake = off.then(|| ui.interact(moon, Id::unique(("terminal-row-moon", &workspace.id, node)), Sense::click()).on_hover_text(if app.texts.english { "Off: turn on" } else { "Desligado: ligar" }));
        if let Some(w) = &wake {
            app.glyphs.paint(ui, "moon", moon.center() - Vec2::splat(6.0), 12.0, 2.0, if w.hovered() { t.accent } else { t.fg_muted });
        }
        let end = if *off { moon.left() } else { r.right() - 6.5 };
        draw::text(ui, x, r.center().y - 15.925 / 2.0, 15.925, name, sans(11.375, 400.0), ink, Align2::LEFT_TOP, Some(end - x));
        if wake.is_some_and(|w| w.clicked()) {
            let _ = app.store.change("terminal.reload", &workspace.id, vec![json!(terminal)]);
        } else if response.clicked() {
            picked = Some(node.clone());
        }
        y += 24.0 + 1.625;
    }
    ui.painter().vline(row.left() + 14.625 + 0.5, top..=y - 1.625, Stroke::new(1.0, t.border));
    if let Some(node) = picked {
        if app.active_id() != Some(workspace.id.as_str()) {
            app.switch_to(&workspace.id);
        }
        app.canvas.reveal = Some(node);
        ui.ctx().request_repaint();
    }
    y - 1.625
}

/// Own (owner request 2026-11-25, BUGS #288): the list a press on a workspace's terminal count opens beside the
/// sidebar, as the simple view lists cards: each card of the workspace (terminals first) by its glyph and colour, its
/// name, and a terminal's state (working arc, ready dot, idle or stopped ring). A press on one takes the canvas there in a
/// glide, selects it and closes the list; a press outside or Escape closes it.
fn count_popup(app: &mut App, ctx: &egui::Context) {
    let Some((wid, at)) = app.shell.count_popup.clone() else { return };
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == wid.as_str()).cloned() else {
        app.shell.count_popup = None;
        return;
    };
    let t = app.theme;
    let preferences = app.store.state.preferences.clone();
    let mut cards: Vec<&Value> = ws["nodes"].as_array().into_iter().flatten().filter(|n| !matches!(n["content"]["kind"].as_str(), Some("textBlock" | "band"))).collect();
    // Own (owner request 2026-12-09, BUGS #535): the terminals first, those working on top, then those waiting for you,
    // the idle ones, and the stopped ones at the bottom; the workspace's order within each.
    let rank = |n: &Value| n["content"]["terminal"]["id"].as_str().map_or(0, |id| match crate::simple::agents::status(app, ctx, id) {
        crate::simple::agents::Mark::Working => 0,
        crate::simple::agents::Mark::Ready => 1,
        crate::simple::agents::Mark::Fresh | crate::simple::agents::Mark::Idle => 2,
        crate::simple::agents::Mark::Stopped => 3,
    });
    cards.sort_by_cached_key(|n| (n["content"]["kind"] != "terminal", rank(n)));
    // Own (owner request 2026-11-28, BUGS #381): as the Lead's `@` tree, what a terminal is connected to sits under it,
    // folded; the arrow at the row's right unfolds it, the row itself still takes the canvas there.
    let links = crate::canvas::links_of(&ws);
    let is_terminal = |n: &Value| n["content"]["kind"] == "terminal";
    let kids_of = |n: &Value| -> Vec<&Value> {
        let (card, term) = (n["id"].as_str().unwrap_or_default(), n["content"]["terminal"]["id"].as_str().unwrap_or("-"));
        let ends = |x: &str| x == card || x == term;
        let mut out: Vec<&Value> = vec![];
        for (_, a, b) in &links {
            let other = if ends(a) { b } else if ends(b) { a } else { continue };
            if let Some(k) = cards.iter().find(|k| k["id"] == other.as_str() || k["content"]["terminal"]["id"] == other.as_str())
                && k["id"] != n["id"] && !out.iter().any(|o| o["id"] == k["id"]) {
                out.push(k);
            }
        }
        out
    };
    let under: std::collections::HashSet<String> = cards.iter().filter(|n| is_terminal(n)).flat_map(|n| kids_of(n)).filter(|k| !is_terminal(k))
        .filter_map(|k| k["id"].as_str().map(str::to_owned)).collect();
    let fold_id = Id::new("ork-count-popup-open");
    let mut opened: Vec<String> = ctx.data(|d| d.get_temp(fold_id)).unwrap_or_default();
    // (depth, card, has connections, unfolded)
    let mut rows: Vec<(usize, &Value, bool, bool)> = vec![];
    for n in cards.iter().filter(|n| !under.contains(n["id"].as_str().unwrap_or_default())) {
        let kids = if is_terminal(n) { kids_of(n) } else { vec![] };
        let open = opened.iter().any(|o| n["id"] == o.as_str());
        rows.push((0, n, !kids.is_empty(), open));
        if open {
            rows.extend(kids.into_iter().map(|k| (1, k, false, false)));
        }
    }
    let (row_h, width) = (30.0, 280.0);
    let height = (rows.len() as f32 * row_h + 12.0).min(420.0);
    let frame = Rect::from_min_size(at, Vec2::new(width, height));
    let (mut picked, mut wake) = (None, None);
    egui::Area::new(Id::new("ork-count-popup")).order(egui::Order::Foreground).fixed_pos(frame.min).constrain(true).show(ctx, |ui| {
        ui.set_min_size(frame.size());
        let frame = Rect::from_min_size(ui.min_rect().min, frame.size());
        crate::cards::tools::shadow(ui.painter(), frame, 10.0, 6.0, 18.0, 0.0, Color32::from_black_alpha(80));
        draw::rounded(ui, frame, 10.0, t.bg_elevated, Stroke::new(1.0, t.border));
        let inner = frame.shrink(6.0);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        egui::ScrollArea::vertical().id_salt("ork-count-popup-scroll").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for &(depth, node, has_kids, open) in &rows {
                let (r, hit) = ui.allocate_exact_size(Vec2::new(inner.width(), row_h), Sense::click());
                let arrow = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(22.0));
                let arrow_hit = has_kids.then(|| ui.interact(arrow, Id::new("ork-count-popup-arrow").with(node["id"].as_str()), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand));
                let on_arrow = arrow_hit.as_ref().is_some_and(|h| h.hovered());
                if hit.hovered() && !on_arrow {
                    draw::fill(ui, r, 6.0, t.bg_hover);
                }
                let kind = node["content"]["kind"].as_str().unwrap_or_default();
                let tint = match kind {
                    "terminal" => crate::cards::terminal::tint(&node["content"]["terminal"]),
                    "stickyNote" => Some(crate::cards::sticky_note::colors(&node["content"]["stickyNote"]).0),
                    _ => None,
                }.unwrap_or(t.fg_muted);
                let left = r.left() + depth as f32 * 20.0;
                if depth > 0 {
                    ui.painter().vline(r.left() + 14.0, r.y_range(), Stroke::new(1.0, t.border));
                }
                app.glyphs.paint(ui, crate::canvas::glyph_of(node, &preferences), Pos2::new(left + 8.0, r.center().y - 7.0), 14.0, 2.0, tint);
                let mut end = r.right() - 8.0;
                if let Some(arrow_hit) = &arrow_hit {
                    if on_arrow {
                        ui.painter().circle_filled(arrow.center(), 11.0, t.fg.gamma_multiply(0.1));
                    }
                    app.glyphs.paint(ui, if open { "chevron-down" } else { "chevron-right" }, arrow.center() - Vec2::splat(6.0), 12.0, 2.0, t.fg_muted);
                    if arrow_hit.clicked() {
                        let id = node["id"].as_str().unwrap_or_default().to_owned();
                        if open { opened.retain(|o| *o != id); } else { opened.push(id); }
                    }
                    end = arrow.left() - 4.0;
                }
                if kind == "terminal" {
                    let terminal = node["content"]["terminal"]["id"].as_str().unwrap_or_default();
                    // Own (BUGS #299): working, waiting for you, not used yet, idle or stopped.
                    let dot = Pos2::new(end - 5.0, r.center().y);
                    let state = crate::simple::agents::status(app, ui.ctx(), terminal);
                    // Own (owner request 2026-12-28, BUGS #666): one that is off has a moon; a press on it turns it on.
                    if node["content"]["terminal"]["isUnloaded"] == true {
                        let moon = ui.interact(Rect::from_center_size(dot, Vec2::splat(20.0)), Id::new("ork-count-popup-moon").with(node["id"].as_str()), Sense::click())
                            .on_hover_text(if app.texts.english { "Off: turn on" } else { "Desligado: ligar" });
                        app.glyphs.paint(ui, "moon", dot - Vec2::splat(6.0), 12.0, 2.0, if moon.hovered() { t.accent } else { t.fg_muted });
                        if moon.clicked() {
                            wake = Some(json!(terminal));
                        }
                    } else if crate::simple::agents::paint_mark(ui, dot, state, &t).is_finite() {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                    }
                    let label = crate::simple::agents::label(app, state);
                    end -= 14.0 + draw::text(ui, end - 14.0, r.center().y - 7.5, 15.0, label, sans(11.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None) + 6.0;
                }
                let name = crate::cards::title_of(node);
                let name = if name.is_empty() { crate::cards::kind_word(kind).to_owned() } else { name };
                let w = draw::text(ui, left + 30.0, r.center().y - 9.0, 18.0, &name, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, Some((end - left - 30.0 - 18.0).max(0.0)));
                // Own (BUGS #390): a Maestro's crown after its name, as in the Lead.
                if node["content"]["terminal"]["isManager"] == true {
                    app.glyphs.paint(ui, "crown", Pos2::new(left + 30.0 + w + 5.0, r.center().y - 6.0), 12.0, 2.0, crate::cards::terminal::MAESTRO_GOLD);
                }
                if hit.clicked() && !on_arrow {
                    picked = node["id"].as_str().map(str::to_owned);
                }
            }
        });
    });
    ctx.data_mut(|d| d.insert_temp(fold_id, opened));
    if let Some(terminal) = wake {
        let _ = app.store.change("terminal.reload", &wid, vec![terminal]);
    }
    if let Some(node) = picked {
        if app.active_id() != Some(wid.as_str()) {
            app.switch_to(&wid);
        }
        if let Some(terminal) = ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == node.as_str()).and_then(|n| n["content"]["terminal"]["id"].as_str()) {
            crate::simple::agents::looked(terminal);
        }
        app.canvas.reveal = Some(node);
        app.shell.count_popup = None;
        return;
    }
    // A press beyond it (not in the sidebar, whose count toggles it) or Escape closes it.
    let outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !frame.contains(p) && p.x > at.x - 8.0));
    if outside || ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.shell.count_popup = None;
    }
}

/// The glyph of a card of `kind` in the workspace's list (BUGS #288).
fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "terminal" => "terminal-window",
        "stickyNote" => "scroll",
        "portal" => "globe",
        "fileTree" => "folder",
        "file" => "file",
        "tasks" | "checklist" | "calendar" | "uptime" => crate::cards::lists::glyph(kind),
        "device" => "smartphone",
        "git" | "diff" => "git-branch",
        "apiClient" => "code-xml",
        "imageFlow" | "album" => "image",
        "design" | "board" => "pencil-ruler",
        "sketch" => "shapes",
        "docker" => "box",
        "ssh" => "server",
        "music" => "music",
        _ => "square",
    }
}

/// `.ork-floor-rows`: under a workspace with floors, joined by a thin line at 14.625: each floor, then the ground floor.
fn floor_rows(app: &mut App, ui: &mut egui::Ui, row: Rect, workspace: &Workspace, active: bool) -> f32 {
    let t = app.theme;
    let snapshot = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.id.as_str()).cloned().unwrap_or_default();
    let Some(floors) = snapshot["floors"].as_array().filter(|f| !f.is_empty()) else { return row.bottom() };
    let shown_floor = snapshot["activeFloorId"].as_str();
    let mut rows: Vec<(Option<String>, String, &str, Option<String>)> = floors.iter().map(|f| {
        let status = f["status"]["text"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        (f["id"].as_str().map(str::to_owned), f["name"].as_str().unwrap_or_default().to_owned(), "circle", status)
    }).collect();
    rows.push((None, app.texts.get("groundFloor").to_owned(), "layers", None));
    let top = row.bottom() + 1.625;
    let left = row.left() + 14.625 + 1.0 + 8.125;
    let mut y = top;
    let mut picked = None;
    for (i, (id, name, glyph, status)) in rows.iter().enumerate() {
        // A floor with a status is a second line taller: 3.25 above and below, the status at 9.75 px in orange.
        let h = if status.is_some() { 3.25 + 15.925 + 13.65 + 3.25 } else { 24.0 };
        let r = Rect::from_min_size(Pos2::new(left, y), Vec2::new(row.right() - left, h));
        let response = ui.interact(r, Id::unique(("floor-row", &workspace.id, i)), Sense::click());
        if active && shown_floor == id.as_deref() {
            draw::fill(ui, r, 6.125, Color32::from_black_alpha(0x14));
        }
        let text_top = if status.is_some() { r.top() + 3.25 } else { r.center().y - 15.925 / 2.0 };
        app.glyphs.paint(ui, glyph, Pos2::new(r.left() + 6.5, r.center().y - 6.0), 12.0, 2.0, t.fg);
        let x = r.left() + 6.5 + 12.0 + 6.5;
        let max = r.right() - 6.5 - x;
        draw::text(ui, x, text_top, 15.925, name, sans(11.375, 400.0), t.fg, Align2::LEFT_TOP, Some(max));
        if let Some(status) = status {
            draw::text(ui, x, text_top + 15.925, 13.65, status, sans(9.75, 400.0), Color32::from_rgb(0xff, 0x95, 0x00), Align2::LEFT_TOP, Some(max));
        }
        if response.clicked() {
            picked = Some(id.clone());
        }
        y += h + 1.625;
    }
    ui.painter().vline(row.left() + 14.625 + 0.5, top..=y - 1.625, Stroke::new(1.0, t.border));
    if let Some(floor) = picked {
        if !active {
            app.switch_to(&workspace.id);
        }
        let _ = app.store.change("floor.switch", &workspace.id, vec![floor.map_or(Value::Null, Value::from)]);
    }
    y - 1.625
}

pub fn ease(t: f32) -> f32 {
    bezier(0.4, 0.0, 0.2, 1.0, t)
}

/// A CSS cubic-bezier(x1, y1, x2, y2) at progress `t`, solved for x by a few Newton steps.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let bez = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    let mut s = t;
    for _ in 0..8 {
        let dx = 3.0 * (1.0 - s).powi(2) * x1 + 6.0 * (1.0 - s) * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
        if dx.abs() < 1e-6 {
            break;
        }
        s -= (bez(x1, x2, s) - t) / dx;
    }
    bez(y1, y2, s.clamp(0.0, 1.0))
}

/// `.ork-icon-button`: transparent, the hover paper behind it; round when `round`.
pub(crate) fn icon_button(app: &mut App, ui: &egui::Ui, rect: Rect, glyph: &str, size: f32, color: Color32, label: &str) -> egui::Response {
    let t = app.theme;
    let response = ui.interact(rect, ui.scope_id().with(("icon", glyph, rect.min.x as i32, rect.min.y as i32)), Sense::click()).on_hover_text(label);
    if response.hovered() {
        draw::fill(ui, rect, rect.height() / 2.0, t.bg_hover);
    }
    let ink = if response.hovered() { t.fg } else { color };
    app.glyphs.paint(ui, glyph, rect.center() - Vec2::splat(size / 2.0), size, 2.0, ink);
    response.on_hover_cursor(CursorIcon::Default)
}

/// Own (owner request 2026-11-19, BUGS #62): the store's row, drawn as a workspace row (its glyph, its name), lit while
/// the store is open.
fn store_row(app: &mut App, ui: &egui::Ui, row: Rect) -> bool {
    let t = app.theme;
    let response = ui.interact(row, ui.scope_id().with("store"), Sense::click());
    let hover = ui.ctx().animate_bool_with_time_and_easing(response.id, response.hovered(), 0.15, ease);
    if app.extensions.open {
        draw::fill(ui, row, 6.125, t.sidebar_active);
    } else if hover > 0.0 {
        draw::fill(ui, row, 6.125, t.sidebar_hover.gamma_multiply(hover));
    }
    let mid = row.center().y;
    app.glyphs.paint(ui, "store", Pos2::new(row.left() + 6.5, mid - 8.0), 16.0, 2.0, t.fg_muted);
    draw::text(ui, row.left() + 6.5 + 16.0 + 6.5, mid - 9.1, 18.2, app.texts.get("store.title"), sans(13.0, 400.0), t.sidebar_fg, Align2::LEFT_TOP, None);
    response.clicked()
}

fn small_button(app: &mut App, ui: &egui::Ui, rect: Rect, glyph: &str, label: &str) -> egui::Response {
    let t = app.theme;
    let response = ui.interact(rect, ui.scope_id().with(("small", glyph)), Sense::click()).on_hover_text(label);
    if response.hovered() {
        draw::fill(ui, rect, 6.125, t.bg_hover);
    }
    app.glyphs.paint(ui, glyph, rect.center() - Vec2::splat(11.375 / 2.0), 11.375, 2.0, if response.hovered() { t.fg } else { t.fg_muted });
    response
}

/// `.ork-tool`: a round 26 px button of a floating control.
pub fn tool(app: &mut App, ui: &egui::Ui, rect: Rect, glyph: &str, size: f32, color: Color32, label: &str) -> egui::Response {
    let t = app.theme;
    let response = ui.interact(rect, ui.scope_id().with(("tool", glyph, rect.min.x as i32)), Sense::click()).on_hover_text(label);
    let hover = ui.ctx().animate_bool_with_time_and_easing(response.id, response.hovered(), 0.15, ease);
    if hover > 0.0 {
        draw::fill(ui, rect, 13.0, t.bg_hover.gamma_multiply(hover));
    }
    app.glyphs.paint(ui, glyph, rect.center() - Vec2::splat(size / 2.0), size, 2.0, color);
    response
}

/// The controls over the main area: the sidebar toggle at the top left, the window tools at the top right.
pub fn main_controls(app: &mut App, ui: &mut egui::Ui, main: Rect, window: Rect) {
    let t = app.theme;
    if app.store.state.workspaces.is_empty() {
        empty(app, ui, main);
    }
    let open = app.shell.open;
    let width = if open { 32.5 } else { 32.5 + 26.0 + 1.0 };
    let toggle = Rect::from_min_size(main.min + Vec2::splat(12.0), Vec2::new(width, 32.5));
    draw::glass(ui, toggle, &t);
    let label = if open { app.texts.get("closeSidebar") } else { app.texts.get("openSidebar") };
    let menu = Rect::from_min_size(toggle.min + Vec2::splat(3.25), Vec2::splat(26.0));
    if tool(app, ui, menu, "menu", 16.25, t.icon, label).clicked() {
        toggle_sidebar(app, ui);
    }
    if !open {
        let plus = menu.translate(Vec2::new(27.0, 0.0));
        let label = app.texts.get("newWorkspace");
        if tool(app, ui, plus, "plus", 16.25, t.icon, label).clicked() {
            app.creating = true;
        }
    }
    // simple: the switch between the canvas and the simple view, left of Partituras.
    crate::simple::switch(app, ui, Rect::from_min_size(Pos2::new(window.right() - CAPTION_WIDTH - 12.0 - 32.5 * 2.0 - 6.5, window.top()), Vec2::splat(32.5)));
    // Own (owner request 2026-12-02, BUGS #486): the archive's box, left of the switch.
    crate::archive::button(app, ui, Rect::from_min_size(Pos2::new(window.right() - CAPTION_WIDTH - 12.0 - 32.5 * 3.0 - 6.5 * 2.0, window.top()), Vec2::splat(32.5)));
    if !app.modules.on("partituras") {
        return; // modules: no partituras pill
    }
    let pill = Rect::from_min_size(Pos2::new(window.right() - CAPTION_WIDTH - 12.0 - 32.5, window.top()), Vec2::splat(32.5));
    draw::fill(ui, pill, 999.0, t.canvas_bg);
    let label = app.texts.get("partituras");
    if tool(app, ui, pill.shrink(3.25), "book-open", 13.0, t.icon_soft, label).clicked() {
        app.partituras_open = !app.partituras_open;
    }
}

/// `.ork-empty`, instead of the canvas when there is no workspace: the title, the line and the primary button, 12 apart
/// in the middle of the main area, all in the muted ink but the button (measured on shell-empty).
fn empty(app: &mut App, ui: &mut egui::Ui, main: Rect) {
    let t = app.theme;
    draw::fill(ui, main, 0.0, t.background);
    let c = main.center();
    let top = c.y - (25.2 + 12.0 + 18.2 + 12.0 + 26.1) / 2.0;
    draw::text(ui, c.x, top, 25.2, app.texts.get("welcomeTitle"), sans(18.0, 600.0), t.fg_muted, Align2::CENTER_TOP, None);
    draw::text(ui, c.x, top + 37.2, 18.2, app.texts.get("firstWorkspaceBody"), sans(13.0, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
    let label = app.texts.get("firstWorkspace");
    let w = draw::width(ui, label, sans(11.5, 500.0)) + 20.0;
    let button = Rect::from_min_size(Pos2::new(c.x - w / 2.0, top + 67.4), Vec2::new(w, 26.1));
    draw::fill(ui, button, 8.0, t.accent);
    draw::text(ui, c.x, button.top() + 5.0, 16.1, label, sans(11.5, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
    if ui.interact(button, Id::unique("ork-empty-first"), Sense::click()).clicked() {
        app.creating = true;
    }
}

/// The strip at the top that moves the window: a press drags it, a double press maximises or restores it.
pub fn title_strip(ui: &egui::Ui, window: Rect) {
    let strip = Rect::from_min_size(window.min, Vec2::new(window.width() - CAPTION_WIDTH, crate::theme::TITLEBAR_HEIGHT));
    let drag = ui.interact(strip, ui.scope_id().with("titlebar"), Sense::click_and_drag());
    if drag.double_clicked() {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    } else if drag.drag_started() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

const CAPTION_INK: &str = "ork-caption-ink";

/// The ink of the window's buttons for a layer with no theme at hand (`dialog::modal`): the theme's text, kept by `frame`.
pub fn caption_ink(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp(Id::NULL.with(CAPTION_INK))).unwrap_or(Color32::WHITE)
}

/// Own (owner request 2026-11-20, BUGS #124): a layer over the whole window (a box, the introduction) keeps the window
/// movable and its buttons working: it calls this over its backdrop and under its content, as Electron's drag region
/// stays under a backdrop and the system draws its buttons over the page. `ink`: the buttons' glyphs.
pub fn window_bar(ui: &mut egui::Ui, window: Rect, ink: Color32) {
    title_strip(ui, window);
    window_buttons(ui, window, ink, None);
}

/// The window's own buttons (minimise, maximise, close), drawn as the system draws them over the 38 px strip.
pub fn caption_buttons(app: &mut App, ui: &mut egui::Ui, window: Rect) {
    window_buttons(ui, window, app.theme.fg, None);
}

/// Own (owner request 2026-12-23, BUGS #652): the same in focus mode, where the X only leaves the mode: whether it was
/// pressed.
pub fn caption_buttons_in_focus(app: &mut App, ui: &mut egui::Ui, window: Rect) -> bool {
    window_buttons(ui, window, app.theme.fg, Some(crate::focus::leave_tip(app)))
}

/// `leaves`: the X closes nothing and says this; the answer is whether it was pressed.
fn window_buttons(ui: &mut egui::Ui, window: Rect, ink: Color32, leaves: Option<&str>) -> bool {
    let mut left = false;
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let glyphs = ['\u{E921}', if maximized { '\u{E923}' } else { '\u{E922}' }, '\u{E8BB}'];
    for (i, glyph) in glyphs.into_iter().enumerate() {
        let rect = Rect::from_min_size(Pos2::new(window.right() - CAPTION_WIDTH + i as f32 * CAPTION_BUTTON, window.top()), Vec2::new(CAPTION_BUTTON, crate::theme::TITLEBAR_HEIGHT));
        let mut response = ui.interact(rect, ui.scope_id().with(("caption", i)), Sense::click());
        let close = i == 2;
        if let (true, Some(tip)) = (close, leaves) {
            response = response.on_hover_text(tip);
        }
        let (paper, ink) = match (close, response.is_pointer_button_down_on(), response.hovered()) {
            (true, true, _) => (Color32::from_rgb(0xf1, 0x70, 0x7a), Color32::WHITE),
            (true, false, true) => (Color32::from_rgb(0xc4, 0x2b, 0x1c), Color32::WHITE),
            (false, true, _) => (ink.gamma_multiply(0.06), ink),
            (false, false, true) => (ink.gamma_multiply(0.04), ink),
            _ => (Color32::TRANSPARENT, ink),
        };
        draw::fill(ui, rect, 0.0, paper);
        if cfg!(windows) {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, egui::FontId::new(10.0, egui::FontFamily::Name("icons".into())), ink);
        } else {
            // Own (BUGS #353): Linux has no Segoe Fluent Icons: the same glyphs drawn as lines, 10 px.
            let (c, s, line) = (rect.center(), 5.0, egui::Stroke::new(1.0, ink));
            let p = ui.painter();
            match i {
                0 => { p.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(s, 0.0)], line); }
                1 if maximized => {
                    p.rect_stroke(Rect::from_center_size(c + Vec2::new(-1.0, 1.0), Vec2::splat(8.0)), 1.0, line, egui::StrokeKind::Middle);
                    p.line_segment([c + Vec2::new(-2.0, -s), c + Vec2::new(s, -s)], line);
                    p.line_segment([c + Vec2::new(s, -s), c + Vec2::new(s, 2.0)], line);
                }
                1 => { p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 1.0, line, egui::StrokeKind::Middle); }
                _ => {
                    p.line_segment([c + Vec2::new(-s, -s), c + Vec2::new(s, s)], line);
                    p.line_segment([c + Vec2::new(-s, s), c + Vec2::new(s, -s)], line);
                }
            }
        }
        if response.clicked() {
            if close && leaves.is_some() {
                left = true;
                continue;
            }
            let command = match i {
                0 => egui::ViewportCommand::Minimized(true),
                1 => egui::ViewportCommand::Maximized(!maximized),
                _ => egui::ViewportCommand::Close,
            };
            ui.ctx().send_viewport_cmd(command);
        }
    }
    left
}

/// `.ork-notice`: a refused action, at 56 from the top of the main area in its middle, with the button that dismisses it.
fn notice(app: &mut App, ui: &egui::Ui, main: Rect) {
    let Some(n) = &app.store.state.notice else { return };
    let t = app.theme;
    let text = if n.code == "stale" { app.texts.get("noticeStale").to_owned() } else { format!("{} {}", app.texts.get("noticeFailed"), n.detail) };
    // Shrink to fit inside half the main area (left: 50%) and 70% of it; the text and the 28 px button share what is
    // missing by their widths (flex-shrink), the text wrapping (measured: 510 wide, the button 20.1).
    let natural = draw::width(ui, &text, sans(13.0, 400.0));
    let (width, w, button) = notice_layout(natural, main.width());
    let rows = dialog::wrap(ui, &text, sans(13.0, 400.0), w + 0.5);
    let inner = (rows.len() as f32 * 18.2).max(28.0);
    let size = Vec2::new(width, 2.0 + 12.0 + inner);
    let rect = Rect::from_min_size(Pos2::new(main.center().x - size.x / 2.0, main.top() + 56.0), size);
    let mut dismiss = false;
    egui::Area::new(Id::unique("ork-notice")).order(Order::Middle).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(size);
        // --shadow-node.
        let alpha = if t.dark { 0x52 } else { 0x24 };
        ui.painter().add(egui::epaint::Shadow { offset: [0, 3], blur: 18, spread: 0, color: Color32::from_black_alpha(alpha) }.as_shape(rect, draw::radius_of(10.0)));
        draw::rounded(ui, rect, 10.0, t.bg_elevated, Stroke::new(1.0, t.border_strong));
        let top = rect.center().y - rows.len() as f32 * 9.1;
        for (k, row) in rows.iter().enumerate() {
            draw::text(ui, rect.left() + 13.0, top + k as f32 * 18.2, 18.2, row, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
        }
        let x = Rect::from_min_size(Pos2::new(rect.right() - 9.0 - button, rect.center().y - 14.0), Vec2::new(button, 28.0));
        dismiss = icon_button(app, ui, x, "x", 12.0, t.fg_muted, app.texts.get("dismiss")).clicked();
    });
    if dismiss {
        app.store.dismiss_notice();
    }
}

/// The notice's width, its text's and its button's, for a text `natural` wide on one line in a main area `main` wide.
fn notice_layout(natural: f32, main: f32) -> (f32, f32, f32) {
    let width = (2.0 + 12.0 + natural + 8.0 + 28.0 + 8.0).min(main / 2.0).min(main * 0.7);
    let over = (natural + 8.0 + 28.0 - (width - 2.0 - 20.0)).max(0.0);
    (width, natural - natural * over / (natural + 28.0), 28.0 - 28.0 * over / (natural + 28.0))
}

/// `.ork-toast`: 26 above the foot of the window, in its middle.
fn toast_layer(app: &mut App, ui: &egui::Ui, window: Rect) {
    let Some((text, since)) = app.shell.toast.clone() else { return };
    let now = ui.input(|i| i.time);
    if now - since > 4.0 {
        app.shell.toast = None;
        return;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(4.0 - (now - since)));
    let t = app.theme;
    let w = draw::width(ui, &text, sans(11.375, 400.0)).min(420.0 - 28.0);
    let size = Vec2::new(w + 28.0, 15.925 + 16.25 + 2.0);
    let rect = Rect::from_min_size(Pos2::new(window.center().x - size.x / 2.0, window.bottom() - 26.0 - size.y), size);
    egui::Area::new(Id::unique("ork-toast")).order(Order::Tooltip).fixed_pos(rect.min).interactable(false).show(ui.ctx(), |ui| {
        for (blur, y, spread) in [(6.0, 4.0, 1.0), (4.0, 2.0, 2.0)] {
            let s = egui::epaint::Shadow { offset: [0, y as i8], blur: blur as u8, spread: 0, color: Color32::from_black_alpha(0x1a) };
            ui.painter().add(s.as_shape(rect.shrink(spread), draw::radius_of(9.75)));
        }
        draw::rounded(ui, rect, 9.75, t.bg, Stroke::new(1.0, t.border));
        draw::text(ui, rect.left() + 14.0, rect.top() + 9.125, 15.925, &text, sans(11.375, 400.0), t.fg, Align2::LEFT_TOP, Some(w));
    });
}

fn rest_row(w: &Value, english: bool) -> Item<usize> {
    let l = |pt: &'static str, en: &'static str| if english { en } else { pt };
    if w["isUnloaded"] == true { Item::row(l("Acordar espaço", "Wake workspace"), 11).icon("rotate-cw") } else { Item::row(l("Descansar espaço", "Rest workspace"), 11).icon("moon") }
}

/// The menus of a workspace, a group and a folder. A row's value is its index; the groups of "Mover para" are 100 on.
fn menus(app: &mut App, ui: &mut egui::Ui) {
    let Some((mut menu, target)) = app.shell.menu.take() else { return };
    let x = app.texts;
    let groups: Vec<Value> = app.shell.layout["groups"].as_array().cloned().unwrap_or_default();
    let rows = |labels: &[&str]| labels.iter().enumerate().map(|(k, l)| Item::row(*l, k)).collect::<Vec<_>>();
    let items = match &target {
        // The thirteen rows of the reference, in its order (run vela-uat-u1). Own (owner request 2026-11-20, BUGS #121):
        // every row does what it says (workspace_menu.rs of the desktop); Mostrar Terminais, Fixar and Descarregar then say
        // their undoing.
        // Own (BUGS #627): a workspace of another computer: what is done to it as a whole is done there.
        Target::Workspace(w) if crate::coop::remote(w).is_some() => {
            let l = |pt: &'static str, en: &'static str| if x.english { en } else { pt };
            // Own (owner request 2026-12-28, BUGS #666): put to rest and woken from here too, by who has full control there.
            let may = w["coop"]["online"] == true && w["coop"]["caps"]["total"] == true;
            vec![Item::row(l("Mostrar Terminais", "Show Terminals"), 0), rest_row(w, x.english).disabled(!may), Item::row(l("Sair deste computador", "Leave this computer"), 14).danger()]
        }
        Target::Workspace(w) => {
            let folder = w["workingDirectory"].as_str().is_some_and(|d| !d.is_empty());
            let l = |pt: &'static str, en: &'static str| if x.english { en } else { pt };
            let cards = w["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
            let terminal_of = |n: &Value| (n["content"]["kind"] == "terminal").then(|| n["content"]["terminal"]["id"].as_str().unwrap_or_default().to_owned());
            let listed = app.shell.terminals_shown.contains(w["id"].as_str().unwrap_or_default());
            let mut items = vec![
                Item::row(if listed { l("Ocultar Terminais", "Hide Terminals") } else { x.get("rowTerminals") }, 0).disabled(!cards.iter().any(|n| terminal_of(n).is_some())),
                Item::row(if w["isPinned"] == true { l("Desafixar", "Unpin") } else { x.get("rowPin") }, 1),
                Item::row(x.get("rowReveal"), 2).disabled(!folder),
                Item::row(x.get("rowCopyPath"), 3).disabled(!folder),
                Item::row(x.get("rowEdit"), 4),
                Item::row(x.get("rename"), 5),
                Item::row(x.get("menuDuplicate"), 6),
                Item::row(x.get("rowExport"), 7),
                Item::row(x.get("rowImport"), 8),
                Item::row(x.get("rowNewFloor"), 9),
                Item::row(x.get("rowNewFolder"), 10),
                // Own (BUGS #435): Descansar: everything of it stops (terminals, pages, the apps' programs) until Acordar.
                rest_row(w, x.english),
                Item::row(l("Compartilhar…", "Share…"), 13).icon("users"),
                Item::row(x.get("menuErase"), 12).danger(),
            ];
            if !app.modules.on("floors") {
                items.remove(9); // modules: no Novo Andar (each row keeps its value)
            }
            items
        }
        Target::Group(_) => {
            let mut items = rows(&[x.get("newWorkspaceRow"), x.get("rowNewFolder"), x.get("rename"), x.get("groupDelete")]);
            items[3].danger = true;
            items
        }
        Target::Computer(_) => rows(&[x.get("rename")]),
        Target::Folder(_) => {
            let to = std::iter::once(Item::row(x.get("ungrouped"), 100)).chain(groups.iter().enumerate().map(|(k, g)| Item::row(g["name"].as_str().unwrap_or_default(), 101 + k))).collect();
            vec![Item::row(x.get("newWorkspaceRow"), 0), Item::sub(x.get("folderMoveTo"), to), Item::row(x.get("rename"), 2), Item::row(x.get("folderDelete"), 3).danger()]
        }
    };
    let picked = match menu.show(app, ui, &items) {
        None => {
            app.shell.menu = Some((menu, target));
            return;
        }
        Some(Outcome::Closed) => return,
        Some(Outcome::Chosen(k)) => k,
    };
    let id_of = |v: &Value| v["id"].as_str().unwrap_or_default().to_owned();
    let name_of = |v: &Value| v["name"].as_str().unwrap_or_default().to_owned();
    match (target, picked) {
        (Target::Workspace(w), 0) => {
            let id = id_of(&w);
            if !app.shell.terminals_shown.remove(&id) {
                app.shell.terminals_shown.insert(id);
            }
        }
        (Target::Workspace(w), 1) => { let _ = app.store.change("workspace.setPinned", &id_of(&w), vec![json!(w["isPinned"] != true)]); }
        (Target::Workspace(w), 4) => app.shell.workspace_box = Some(boxes::WorkspaceBox::edit(app, &w)),
        (Target::Workspace(w), 6) => match app.store.call("workspace.duplicate", vec![json!(id_of(&w))]) {
            Ok(made) => opened(app, &made),
            Err(e) => failed(app, e),
        },
        (Target::Workspace(w), 7) => app.store.post("workspace.export", vec![json!(id_of(&w))]),
        (Target::Workspace(_), 8) => app.store.post("workspace.import", vec![]),
        (Target::Workspace(w), 11) => {
            let rest = w["isUnloaded"] != true;
            let _ = app.store.change("workspace.setUnloaded", &id_of(&w), vec![json!(rest)]);
        }
        (Target::Workspace(w), 2) => { let _ = app.store.call("file.reveal", vec![w["id"].clone(), w["workingDirectory"].clone()]); }
        (Target::Workspace(w), 3) => ui.ctx().copy_text(w["workingDirectory"].as_str().unwrap_or_default().to_owned()),
        (Target::Workspace(w), 5) => app.shell.renaming = Some((id_of(&w), name_of(&w), true)),
        (Target::Workspace(w), 9) => crate::floors::ask(app, crate::floors::Ask::new("new", &id_of(&w))),
        (Target::Workspace(w), 10) => app.shell.naming = Some((Naming::NewFolder { group: None, after: Some(id_of(&w)) }, x.get("rowNewFolder").to_owned(), true)),
        (Target::Workspace(w), 13) => crate::coop::ui::ask_share(app, &id_of(&w), &name_of(&w)),
        (Target::Workspace(w), 14) => if let Some(c) = crate::coop::get() { c.forget(w["coop"]["key"].as_str().unwrap_or_default()); },
        (Target::Workspace(w), 12) => app.shell.asking = Some(Asking::Workspace(id_of(&w), name_of(&w))),
        (Target::Computer(c), _) => app.shell.naming = Some((Naming::RenameComputer(id_of(&c)), name_of(&c), true)),
        (Target::Group(_) | Target::Folder(_), 0) => app.creating = true,
        (Target::Group(g), 1) => app.shell.naming = Some((Naming::NewFolder { group: Some(id_of(&g)), after: None }, x.get("rowNewFolder").to_owned(), true)),
        (Target::Group(g), 2) => app.shell.naming = Some((Naming::RenameGroup(id_of(&g)), name_of(&g), true)),
        (Target::Group(g), 3) => app.shell.asking = Some(Asking::Group(id_of(&g), name_of(&g))),
        (Target::Folder(f), 100) => arrange(app, "sidebar.moveFolder", vec![json!(id_of(&f)), Value::Null]),
        (Target::Folder(f), n @ 101..) => arrange(app, "sidebar.moveFolder", vec![json!(id_of(&f)), json!(id_of(&groups[n - 101]))]),
        (Target::Folder(f), 2) => app.shell.naming = Some((Naming::RenameFolder(id_of(&f)), name_of(&f), true)),
        (Target::Folder(f), 3) => app.shell.asking = Some(Asking::Folder(id_of(&f), name_of(&f))),
        _ => {}
    }
}

/// Own (BUGS #121): what the dialogs of Exportar and Importar Espaço de Trabalho answered: a toast, the workspace made,
/// or the notice of a refusal. A closed dialog says nothing.
fn transfers(app: &mut App, ui: &egui::Ui) {
    let exported = if app.texts.english { "Workspace exported." } else { "Espaço de trabalho exportado." };
    match app.store.answer("workspace.export") {
        Some(Ok(Value::String(_))) => toast(app, ui, exported),
        Some(Err(e)) => failed(app, e),
        _ => {}
    }
    match app.store.answer("workspace.import") {
        Some(Ok(made)) => opened(app, &made),
        Some(Err(e)) => failed(app, e),
        None => {}
    }
}

/// A workspace the desktop made (Duplicar, Importar), listed and opened.
fn opened(app: &mut App, made: &Value) {
    if let Some(id) = made["id"].as_str() {
        let _ = app.store.reload();
        app.switch_to(id);
    }
}

fn failed(app: &mut App, detail: String) {
    app.store.state.notice = Some(crate::store::Notice { code: "failed", detail });
}

/// The boxes of the shell: a new workspace, the box of one name, and the questions before something is removed.
fn boxes_layer(app: &mut App, ui: &mut egui::Ui) {
    if app.creating && app.shell.workspace_box.is_none() {
        app.shell.workspace_box = Some(boxes::WorkspaceBox::new(ui));
    }
    if let Some(mut b) = app.shell.workspace_box.take() {
        if boxes::workspace(app, ui, &mut b) {
            app.creating = false;
        } else {
            app.shell.workspace_box = Some(b);
        }
    }
    if app.grouping && app.shell.naming.is_none() {
        app.shell.naming = Some((Naming::NewGroup, app.texts.get("newGroup").to_owned(), true));
    }
    if let Some((naming, mut name, mut fresh)) = app.shell.naming.take() {
        let x = app.texts;
        let (title, action, label) = match &naming {
            Naming::NewGroup => (x.get("newGroup"), x.get("create"), x.get("groupName")),
            Naming::RenameGroup(_) => (x.get("rename"), x.get("save"), x.get("groupName")),
            Naming::NewFolder { .. } => (x.get("rowNewFolder"), x.get("create"), x.get("folderName")),
            Naming::RenameFolder(_) => (x.get("rename"), x.get("save"), x.get("folderName")),
            Naming::RenameComputer(_) => (x.get("rename"), x.get("save"), if x.english { "Computer name" } else { "Nome do computador" }),
        };
        match boxes::name_box(app, ui, title, action, label, &mut name, &mut fresh) {
            Some(true) => {
                let name = name.trim().to_owned();
                if let Naming::RenameComputer(id) = &naming {
                    let mut names = app.store.state.preferences["coopNames"].as_object().cloned().unwrap_or_default();
                    names.insert(id.clone(), json!(name));
                    let _ = app.store.set_preferences(json!({ "coopNames": names }));
                    return;
                }
                let (call, args) = match &naming {
                    Naming::RenameComputer(_) => return,
                    Naming::NewGroup => ("sidebar.createGroup", vec![json!(name)]),
                    Naming::RenameGroup(id) => ("sidebar.renameGroup", vec![json!(id), json!(name)]),
                    Naming::NewFolder { group, after } => ("sidebar.createFolder", vec![json!(name), json!(after), json!(group)]),
                    Naming::RenameFolder(id) => ("sidebar.renameFolder", vec![json!(id), json!(name)]),
                };
                // A refused name leaves the box open, as the JS does (it closes only once the call answered).
                match app.store.call(call, args) {
                    Ok(layout) => { app.shell.layout = layout; app.grouping = false; }
                    Err(_) => app.shell.naming = Some((naming, name, fresh)),
                }
            }
            Some(false) => app.grouping = false,
            None => app.shell.naming = Some((naming, name, fresh)),
        }
    }
    if let Some(asking) = app.shell.asking.take() {
        let x = app.texts;
        let (title, body, go) = match &asking {
            Asking::Workspace(_, name) => (x.get("deleteWorkspaceTitle").to_owned(), x.call("deleteWorkspaceBody", &[name]), x.get("delete")),
            Asking::Group(_, name) => (x.call("groupDeleteTitle", &[name]), x.get("groupDeleteBody").to_owned(), x.get("groupDelete")),
            Asking::Folder(_, name) => (x.call("groupDeleteTitle", &[name]), x.get("folderDeleteBody").to_owned(), x.get("folderDelete")),
        };
        match dialog::confirm(app, ui, Id::unique("ork-shell-ask"), &title, &body, go, x.get("cancel")) {
            Some(true) => match asking {
                Asking::Workspace(id, _) => { let _ = app.store.delete_workspace(&id); }
                Asking::Group(id, _) => arrange(app, "sidebar.deleteGroup", vec![json!(id)]),
                Asking::Folder(id, _) => arrange(app, "sidebar.deleteFolder", vec![json!(id)]),
            },
            Some(false) => {}
            None => app.shell.asking = Some(asking),
        }
    }
}

/// A native `<select>` drawn closed (its paper, the chosen text, the chevron `chevron` from the right); a press opens its
/// options as a menu under it. Answers the option picked.
#[allow(clippy::too_many_arguments)]
pub fn select(app: &mut App, ui: &mut egui::Ui, id: Id, rect: Rect, radius: f32, fill: Color32, font: draw::Font, pad: f32, chevron: f32, options: &[(String, bool)], chosen: usize, on: bool) -> Option<usize> {
    let t = app.theme;
    let r = ui.interact(rect, id, if on { Sense::click() } else { Sense::hover() });
    let a = if on { 1.0 } else { 0.45 };
    draw::rounded(ui, rect, radius, fill.gamma_multiply(a), Stroke::new(1.0, dialog::edge(&t, false).gamma_multiply(a)));
    let line = font.size * 1.4286;
    let label = options.get(chosen).map_or("", |o| o.0.as_str());
    draw::text(ui, rect.left() + 1.0 + pad, rect.center().y - line / 2.0, line, label, font, t.fg.gamma_multiply(a), Align2::LEFT_TOP, Some(rect.width() - pad - chevron - 12.0));
    app.glyphs.paint(ui, "chevron-down", Pos2::new(rect.right() - chevron - 9.75, rect.center().y - 4.875), 9.75, 2.0, t.fg_muted.gamma_multiply(a));
    // Own (owner report 2026-12-11, BUGS #552): another select left open (its field gone, as the portal form's Motor once
    // the Servo extension was removed) no longer keeps every select shut: a click opens this one in its place.
    if r.clicked() && !matches!(&app.shell.select, Some((open, _)) if *open == id) {
        app.shell.select = Some((id, crate::menu::Menu::new(rect.left_bottom())));
        return None;
    }
    if !matches!(&app.shell.select, Some((open, _)) if *open == id) {
        return None;
    }
    let (open, mut menu) = app.shell.select.take()?;
    let items: Vec<Item<usize>> = options.iter().enumerate().map(|(k, (text, enabled))| Item::row(text.as_str(), k).disabled(!enabled)).collect();
    match menu.show(app, ui, &items) {
        Some(Outcome::Chosen(k)) => Some(k),
        Some(Outcome::Closed) => None,
        None => {
            app.shell.select = Some((open, menu));
            None
        }
    }
}

/// cards/TerminalDialog.jsx `glyphOfIcon`: the glyph drawn for a stored icon id, or None for an unknown one.
pub fn glyph_of_icon(icon: &str) -> Option<&str> {
    const RENAMED: [(&str, &str); 3] = [("terminal", "terminal-window"), ("rectangle", "square"), ("bar-chart-3", "chart-column")];
    RENAMED.iter().find(|(id, _)| *id == icon).map(|(_, glyph)| *glyph).or_else(|| TERMINAL_ICONS.iter().find(|id| **id == icon && !RENAMED.iter().any(|(r, _)| r == *id)).copied())
}

/// cards/TerminalDialog.jsx `TERMINAL_ICONS`: the icon ids, in the order of the grids that offer them.
pub const TERMINAL_ICONS: [&str; 39] = ["terminal", "sparkles", "brain", "shield", "message-circle", "settings", "rectangle", "server", "globe", "hammer", "wrench",
    "zap", "cpu", "memory-stick", "laptop", "monitor", "paintbrush", "folder", "file-text", "box", "shield-check", "eye", "wand", "theater", "contact", "lightbulb",
    "leaf", "flask-conical", "graduation-cap", "book-open", "bar-chart-3", "radio", "pencil-ruler", "test-tube", "stethoscope", "music", "camera", "gamepad", "flag"];

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #652: in focus mode the window's X only leaves the mode; it closed Orkestri with every terminal in it.
    #[test]
    fn the_x_of_the_window_closes_nothing_in_focus_mode() {
        use egui::{Event, PointerButton, RawInput, ViewportCommand};
        let run = |leaves: Option<&str>| {
            let ctx = egui::Context::default();
            let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
            let at = Pos2::new(1280.0 - 23.0, 19.0);
            let (mut left, mut closed) = (false, false);
            for (i, press) in [None, Some(true), Some(false)].into_iter().enumerate() {
                let mut events = vec![Event::PointerMoved(at)];
                events.extend(press.map(|pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }));
                let input = RawInput { screen_rect: Some(window), time: Some(i as f64 * 0.05), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| left |= window_buttons(ui, window, Color32::WHITE, leaves));
                out.textures_delta.clear();
                closed |= out.viewport_output[&egui::ViewportId::ROOT].commands.contains(&ViewportCommand::Close);
            }
            (left, closed)
        };
        assert_eq!(run(Some("Sair do modo foco")), (true, false));
        assert_eq!(run(None), (false, true), "outside it, it closes the window");
    }

    fn ws(id: &str) -> Value {
        json!({ "workspace": { "id": id } })
    }

    #[test]
    fn the_top_of_the_list_follows_the_stored_order_then_the_rest() {
        let layout = json!({ "groups": [], "topLevelItems": [ws("b"), ws("a")] });
        let (top, groups) = entries(&layout, &["a".into(), "b".into(), "c".into()], false);
        assert_eq!(top, [Entry::Workspace("b".into()), Entry::Workspace("a".into()), Entry::Workspace("c".into())]);
        assert!(groups.is_empty());
    }

    #[test]
    fn a_workspace_in_a_group_or_a_folder_is_listed_there_only() {
        let folder = json!({ "id": "f", "name": "F", "workspaceIds": ["c"] });
        let layout = json!({ "groups": [{ "id": "g", "name": "G", "items": [ws("a"), { "folder": { "_0": { "id": "f2", "workspaceIds": ["d"] } } }] }],
            "topLevelItems": [{ "folder": { "_0": folder } }, ws("a")] });
        let (top, groups) = entries(&layout, &["a".into(), "b".into(), "c".into(), "d".into()], false);
        assert_eq!(top, [Entry::Folder(folder), Entry::Workspace("b".into())]);
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(groups[0].1[0], Entry::Workspace("a".into()));
    }

    // BUGS #121: Fixar lists a workspace above everything else; the pinned ones keep the list's order among themselves.
    #[test]
    fn pinned_workspaces_come_first_in_the_lists_order_and_leave_the_rest() {
        let snapshots = [json!({ "id": "a" }), json!({ "id": "b", "isPinned": true }), json!({ "id": "c", "isPinned": false }), json!({ "id": "d", "isPinned": true })];
        let shown: Vec<Workspace> = snapshots.iter().map(Workspace::of).collect();
        let (pinned, rest) = pinned_first(&snapshots, &shown);
        assert_eq!(pinned.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["b", "d"]);
        assert_eq!(rest.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }

    #[test]
    fn a_folder_written_without_the_wrapper_is_read_too() {
        let layout = json!({ "groups": [], "topLevelItems": [{ "folder": { "id": "f", "workspaceIds": ["a"] } }] });
        let (top, _) = entries(&layout, &["a".into()], false);
        assert!(matches!(&top[..], [Entry::Folder(f)] if f["id"] == "f"));
    }

    #[test]
    fn with_a_filter_every_match_is_at_the_top() {
        let layout = json!({ "groups": [{ "id": "g", "items": [ws("a")] }], "topLevelItems": [{ "folder": { "id": "f", "workspaceIds": ["b"] } }] });
        let (top, _) = entries(&layout, &["a".into(), "b".into()], true);
        assert_eq!(top, [Entry::Workspace("a".into()), Entry::Workspace("b".into())]);
    }

    #[test]
    fn a_long_notice_shrinks_its_text_and_its_button_as_flex_does() {
        // shell-notice-light: 510 wide in a main area of 1020, the text 459.9, the button 20.1.
        let (w, text, button) = notice_layout(640.65, 1020.0);
        assert!((w - 510.0).abs() < 0.01 && (text - 459.9).abs() < 0.1 && (button - 20.1).abs() < 0.1, "{w} {text} {button}");
        assert_eq!(notice_layout(100.0, 1020.0), (158.0, 100.0, 28.0));
    }

    #[test]
    fn icons_map_to_their_glyphs() {
        assert_eq!(glyph_of_icon("terminal"), Some("terminal-window"));
        assert_eq!(glyph_of_icon("brain"), Some("brain"));
        assert_eq!(glyph_of_icon("nope"), None);
    }
}
