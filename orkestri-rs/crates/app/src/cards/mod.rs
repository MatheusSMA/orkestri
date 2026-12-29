// ui/src/cards/index.js: one module per card kind. The canvas (canvas/) draws the frame of a card (paper, shadow, the
// strip of its header, selection, resize) and calls the module of its kind to paint what is inside, at the camera's zoom.
//
// A kind module `cards/<kind>.rs` adds its arm to each `match` below that it answers (`paint` at least):
//   paint    what is inside the frame: the contents of the header strip and the body (`Card::rect`, every css px is
//            `zoom` points). The canvas already painted the paper and the strip's own paper.
//   toolbar  the tools of the one selected card (`Toolbar` of the JS entry), in the slot the canvas gives.
//   create   the size and fields of a new card (`create` of the JS entry); a kind without it cannot be placed.
//   form     the box that asks something before the card is made (`Form` of the JS entry).
pub mod app_window; // Own (owner request 2026-11-19, item 59): an app extension's program window
pub mod service_item; // Own (owner request 2026-11-20, BUGS #102): an item of an extension's service (an n8n workflow)
pub mod service_block; // Own (owner request 2026-11-20, BUGS #110): a block of an extension's service (an n8n node)
pub mod album; // Own (owner request 2026-11-25, BUGS #296): a terminal's pictures in one card
pub mod band;
pub mod board;
pub mod bot; // Own (owner request 2026-11-24, BUGS #203): a chat bot (Telegram, Slack) answered by a linked agent // Own (owner request 2026-11-20, BUGS #116): an agent's drawing board
pub mod file;
pub mod code; // Own (owner request 2026-11-24, BUGS #197): Git, Diff, Cliente de API
pub mod emulator; // Own (BUGS #277): the emulator's screen and touches by its gRPC
pub mod device; // Own (owner request 2026-11-24, BUGS #198): an Android phone or emulator
pub mod docker; // Own (owner request 2026-11-26): Docker's containers, drawn here (orkestri.docker 2.0.0 unlocks it)
pub mod file_tree;
pub mod image_flow; // Own (owner request 2026-11-24, BUGS #196): images made by a linked Codex
pub mod lists; // Own (owner request 2026-11-24, BUGS #194, #201): tasks, checklist, calendar
pub mod calendar_view; // Own (owner request 2026-11-29, BUGS #392): the calendar's day, week, month and year
pub mod note_stack;
pub mod notebook_cell; // Own (owner request 2026-11-19, BUGS #75): a Jupyter notebook cell
pub mod number_drag;
pub mod portal;
pub mod sketch; // Own (owner request 2026-11-30): Esboço, a native Excalidraw
pub mod ssh; // Own (owner verdict 2026-11-26): a remote computer (orkestri.ssh 2.0.0)
pub mod sticky_note;
pub mod terminal;
pub mod text_block;
pub mod tools;

use crate::App;
use eframe::egui::{self, Pos2, Rect};
use serde_json::Value;

/// One card as the canvas hands it to its kind: the node of the workspace snapshot and where it is on screen.
pub struct Card<'a> {
    pub workspace_id: &'a str,
    pub node: &'a Value,
    /// The card's frame on screen (world frame through the camera), in egui points.
    pub rect: Rect,
    /// The camera's zoom: every css px of the card is `zoom` points.
    pub zoom: f32,
    pub selected: bool,
}

/// Own (BUGS #193): a card's own close button asks the canvas to delete it (as its tool bar's delete does).
/// Own (owner request 2026-11-24, BUGS #214): how cards close, preference `cardCloseButtons`: "both" (the X of the
/// header and the trash of the toolbar, the default), "x" or "trash".
pub fn shows_x(app: &App) -> bool {
    app.store.state.preferences["cardCloseButtons"] != "trash"
}
/// Own (owner request 2026-12-02, BUGS #492, #494): a card that is dynamic (`grow`: it takes the height its content
/// needs) or fixed (its content scrolls), `default` unless set. Own (owner request 2026-12-16, BUGS #570): the last
/// choice for its kind (`growsByKind`) holds for every card of that kind until it is changed again.
pub fn grows(app: &App, card: &Card, default: bool) -> bool {
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default();
    app.store.state.preferences["growsByKind"][kind].as_bool().or_else(|| card.node["content"][kind]["grow"].as_bool()).unwrap_or(default)
}

/// Its mode set (the tool bar's `Bar::grow`), for its kind too (BUGS #570).
pub fn set_grows(app: &mut App, workspace: &str, node: &Value, on: bool) {
    let kind = node["content"]["kind"].as_str().unwrap_or_default();
    let _ = app.store.change("node.patch", workspace, vec![node["id"].clone(), serde_json::json!({ "content": { "kind": kind, "patch": { "grow": on } } })]);
    let mut by_kind = app.store.state.preferences["growsByKind"].as_object().cloned().unwrap_or_default();
    by_kind.insert(kind.to_owned(), on.into());
    let _ = app.store.set_preferences(serde_json::json!({ "growsByKind": by_kind }));
}

/// The card's frame as stored, `{ x, y, width, height }` or `[[x, y], [width, height]]`.
pub(crate) fn frame(card: &Card) -> (f64, f64, f64, f64) {
    let (f, n) = (&card.node["frame"], |v: &Value| v.as_f64().unwrap_or(0.0));
    if f.is_array() { (n(&f[0][0]), n(&f[0][1]), n(&f[1][0]), n(&f[1][1])) } else { (n(&f["x"]), n(&f["y"]), n(&f["width"]), n(&f["height"])) }
}

/// Whether the card is drawn at its frame (the canvas), not in the simple view or focus, whose rect is not its frame.
pub fn on_canvas(card: &Card) -> bool {
    (card.rect.height() - frame(card).3 as f32 * card.zoom).abs() < 1.0
}

thread_local! {
    /// A dynamic card's content and width (hashed) and the zoom they last changed at (or were first seen at).
    static FITTED: std::cell::RefCell<std::collections::HashMap<String, (u64, f32)>> = Default::default();
}

/// Whether dynamic card `id`, its content and width hashed to `key`, may shrink at `zoom`.
fn shrinks(id: &str, key: u64, zoom: f32) -> bool {
    FITTED.with_borrow_mut(|f| {
        let at = f.entry(id.to_owned()).or_insert((key, zoom));
        if at.0 != key {
            *at = (key, zoom);
        }
        at.1 == zoom
    })
}

/// A dynamic card's height changed by `extra` screen px (what its content lacks, or has over when negative), on the
/// canvas only.
pub fn fit(app: &mut App, card: &Card, extra: f32) {
    let (x, y, width, height) = frame(card);
    let want = (height + (extra / card.zoom) as f64).max(120.0).ceil();
    if !on_canvas(card) {
        return;
    }
    // Own (owner report 2026-12-08, BUGS #515): text is laid out in whole screen pixels, so what a card measures changes a
    // little with the zoom (a line wrapped more or less): it shrank and grew back at each step of a zoom. A card shrinks
    // only at the zoom its content or width last changed at (where it was fitted); at another it only grows (nothing cut).
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (card.node["content"].to_string(), width.to_bits()).hash(&mut h);
        h.finish()
    };
    let shrinks = shrinks(card.node["id"].as_str().unwrap_or_default(), key, card.zoom);
    if want - height >= 1.0 || shrinks && height - want >= 1.0 {
        // Own (owner report 2026-12-16, BUGS #574): its place as stored now, not as this frame began: a notebook may have
        // moved it this frame (notebook_cell.rs `stack`), and the old place written back undid that move, each frame.
        let (x, y, width, _) = stored_frame(app, card).unwrap_or((x, y, width, height));
        let _ = app.store.change("node.setFrame", card.workspace_id, vec![card.node["id"].clone(), serde_json::json!({ "x": x, "y": y, "width": width, "height": want })]);
    }
}

/// The card's frame as the store holds it now (changed this frame, maybe).
pub(crate) fn stored_frame(app: &App, card: &Card) -> Option<(f64, f64, f64, f64)> {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id)?;
    let node = ws["nodes"].as_array()?.iter().find(|n| n["id"] == card.node["id"])?;
    let (f, n) = (&node["frame"], |v: &Value| v.as_f64().unwrap_or(0.0));
    Some(if f.is_array() { (n(&f[0][0]), n(&f[0][1]), n(&f[1][0]), n(&f[1][1])) } else { (n(&f["x"]), n(&f["y"]), n(&f["width"]), n(&f["height"])) })
}

pub fn shows_trash(app: &App) -> bool {
    app.store.state.preferences["cardCloseButtons"] != "x"
}

/// The X of a card's header at `rect` (none while only the trash is kept): pressed, the card goes as by its trash. Own
/// (owner request 2026-12-23, BUGS #652): in focus mode it only leaves the mode, in the simple view it only closes the
/// pane (who draws the card there takes `asked_delete`).
pub fn close_x(app: &mut App, ui: &egui::Ui, rect: egui::Rect, z: f32, node: &str) {
    if !shows_x(app) {
        return;
    }
    let t = app.theme;
    let hit = ui.interact(rect, egui::Id::NULL.with(("card-close", node)), egui::Sense::click()).on_hover_text(if app.focus.on() { crate::focus::leave_tip(app) } else if app.texts.english { "Close" } else { "Fechar" });
    if hit.hovered() {
        crate::draw::fill(ui, rect, 6.0 * z, t.bg_hover);
    }
    let size = rect.height() * 0.62;
    app.glyphs.paint(ui, "x", rect.center() - egui::Vec2::splat(size / 2.0), size, 2.0, if hit.hovered() { t.fg } else { t.fg_muted });
    if hit.clicked() {
        ask_delete(ui, node);
    }
}

pub fn ask_delete(ui: &egui::Ui, node: &str) {
    ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("ork-card-delete"), node.to_owned()));
}

/// Own (BUGS #196): files a card made, to be put on the canvas beside it (images as image cards).
pub fn ask_attach(ui: &egui::Ui, node: &str, paths: &[String]) {
    ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with("ork-card-attach"), (node.to_owned(), paths.to_vec())));
}

pub fn asked_attach(ctx: &egui::Context) -> Option<(String, Vec<String>)> {
    ctx.data_mut(|d| d.remove_temp::<(String, Vec<String>)>(egui::Id::NULL.with("ork-card-attach")))
}

/// The card whose own close button was pressed (asked once).
pub fn asked_delete(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::NULL.with("ork-card-delete")))
}

/// Paints the inside of `card` by its kind; false when its kind has no module yet (the canvas then leaves it empty).
pub fn paint(app: &mut App, ui: &mut egui::Ui, card: &Card) -> bool {
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default();
    crate::crashlog::at(kind); // Own (BUGS #271): a hang names the card kind it was in
    crate::focus::painted(ui, card); // Own (owner request 2026-11-19, BUGS #84): its title bar brings focus mode
    // Own (BUGS #627): of another computer: nothing of it runs or opens here.
    if crate::coop::ui::card(app, ui, card) {
        return true;
    }
    // modules: a card of an off module is not loaded; it says so and offers to switch the module on. Own (BUGS #627): what
    // runs on another computer needs nothing of this one.
    if !app.modules.kind_on(kind) && !card.workspace_id.starts_with("coop-") {
        crate::modules::placeholder(app, ui, card, kind);
        return true;
    }
    match kind {
        "stickyNote" => sticky_note::paint(app, ui, card),
        "noteStack" => note_stack::paint(app, ui, card),
        "textBlock" => text_block::paint(app, ui, card),
        "file" => file::paint(app, ui, card),
        "album" => album::paint(app, ui, card),
        "fileTree" => file_tree::paint(app, ui, card),
        "band" => band::paint(app, ui, card),
        "portal" => portal::paint(app, ui, card),
        "appWindow" => app_window::paint(app, ui, card),
        "notebookCell" => notebook_cell::paint(app, ui, card),
        "docker" => docker::paint(app, ui, card),
        "music" => crate::music::paint(app, ui, card), // Own (BUGS #377)
        "serviceBlock" => service_block::paint(app, ui, card),
        "ssh" => ssh::paint(app, ui, card),
        "board" => board::paint(app, ui, card),
        "tasks" | "checklist" | "calendar" | "uptime" => lists::paint(app, ui, card),
        "device" => device::paint(app, ui, card),
        "imageFlow" => image_flow::paint(app, ui, card),
        "bot" => bot::paint(app, ui, card),
        "sketch" => sketch::paint(app, ui, card),
        "git" | "diff" | "apiClient" => code::paint(app, ui, card),
        "terminal" => terminal::paint(app, ui, card),
        _ => return false,
    }
    true
}

/// A link of the selected card, as its tool bar lists it: the link's id and the card at its other end.
pub struct Link {
    pub id: String,
    pub title: String,
    pub glyph: String,
}

/// What a card's tool bar asks of the canvas.
pub enum Ask {
    Connect,
    Unlink(String),
    Delete,
}

/// The slot of the contextual tool bar: the kind paints its glass pill (`draw::glass`) with its top edge centred on
/// `top_centre`, sets `rect` to where it drew it (presses there are kept from the canvas) and `asked` to what it wants.
pub struct Toolbar {
    pub top_centre: Pos2,
    /// The card's "connect" tool is armed.
    pub connecting: bool,
    pub links: Vec<Link>,
    pub rect: Option<Rect>,
    pub asked: Option<Ask>,
}

pub fn toolbar(app: &mut App, ui: &mut egui::Ui, card: &Card, bar: &mut Toolbar) {
    match card.node["content"]["kind"].as_str().unwrap_or_default() {
        kind if !app.modules.kind_on(kind) => {} // modules: no tool bar for a card of an off module
        "stickyNote" => sticky_note::toolbar(app, ui, card, bar),
        "noteStack" => note_stack::toolbar(app, ui, card, bar),
        "fileTree" => file_tree::toolbar(app, ui, card, bar),
        "band" => band::toolbar(app, ui, card, bar),
        "portal" => portal::toolbar(app, ui, card, bar),
        "appWindow" => app_window::toolbar(app, ui, card, bar),
        "notebookCell" => notebook_cell::toolbar(app, ui, card, bar),
        "serviceBlock" => service_block::toolbar(app, ui, card, bar),
        "ssh" => device::toolbar(app, ui, card, bar),
        "board" => board::toolbar(app, ui, card, bar),
        "tasks" | "checklist" | "calendar" | "uptime" => lists::toolbar(app, ui, card, bar),
        // Own (BUGS #294): the link tools and delete, nothing of their own.
        "device" | "file" | "album" | "imageFlow" | "bot" | "sketch" | "git" | "diff" | "apiClient" => device::toolbar(app, ui, card, bar),
        "docker" | "music" => device::toolbar(app, ui, card, bar),
        "terminal" => terminal::toolbar(app, ui, card, bar),
        "textBlock" => text_block::toolbar(app, ui, card, bar),
        _ => {}
    }
}

/// Own (BUGS #235): what a card of `kind` is called when it has no name of its own.
pub fn kind_word(kind: &str) -> &str {
    match kind {
        "tasks" => "Tarefas",
        "checklist" => "Checklist",
        "calendar" => "Calendário",
        "uptime" => "Uptime",
        "device" => "Celular",
        "git" => "Git",
        "diff" => "Diff",
        "apiClient" => "Cliente de API",
        "imageFlow" => "Fluxo de imagens",
        "bot" => "Bot",
        "sketch" => "Esboço",
        "board" => "Desenho",
        "docker" => "Docker",
        "music" => "Música",
        "ssh" => "SSH",
        other => other,
    }
}

/// Own (owner request 2026-11-24, BUGS #235): "Criar …" of the `@` menu: a card of `kind` beside terminal `terminal`
/// (its node or terminal id), linked to it, named apart from the other cards of the workspace. Answers its name.
pub fn create_linked(app: &mut App, workspace: &str, terminal: &str, kind: &str) -> Option<String> {
    create_beside(app, workspace, terminal, kind, &Value::Null)
}

/// `create_linked` from any card `host` (a terminal's node or terminal id), the new card made of `given` fields
/// (own, owner verdict 2026-11-26: the SSH card's Abrir terminal, a terminal running ssh, linked to it).
pub fn create_beside(app: &mut App, workspace: &str, host: &str, kind: &str, given: &Value) -> Option<String> {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace)?.clone();
    let nodes = ws["nodes"].as_array()?;
    let host = nodes.iter().find(|n| n["id"] == host || n["content"]["terminal"]["id"] == host)?.clone();
    // Own (BUGS #519): a terminal's id is its card's (newNode gives both one id): the links and `ask` reach it by that.
    let id = ork_core::random_uuid();
    let mut given = given.clone();
    if kind == "terminal" {
        given = if given.is_object() { given } else { serde_json::json!({}) };
        given["id"] = Value::from(id.clone());
    }
    let ((w, h), mut fields) = create(app, kind, &given)?;
    let base = kind_word(kind).to_owned();
    let taken: Vec<String> = nodes.iter().map(title_of).collect();
    let mut name = fields["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&base).to_owned();
    let first = name.clone();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{first} {n}");
        n += 1;
    }
    if fields.is_object() {
        fields["name"] = Value::from(name.clone());
    }
    // Own (2026-11-26): at its right, under the cards already there. Own (BUGS #664): a terminal another one calls (the `@`
    // menu's DevOps Review) goes where the settings put a Maestro's recruits.
    let calls = kind == "terminal" && host["content"]["kind"] == "terminal";
    if calls {
        fields["isManager"] = Value::from(false); // Own (BUGS #670): one that comes from another terminal starts in manual mode
    }
    let shape = app.store.state.preferences["terminalPlacement"].as_str().filter(|_| calls).unwrap_or("freeSpace");
    let host_terminal = &host["content"]["terminal"]["id"];
    let last = ws["connections"].as_array().into_iter().flatten().rev().find_map(|l| {
        let (a, b) = (&l["terminalIdA"], &l["terminalIdB"]);
        let peer = if a == host_terminal { b } else if b == host_terminal { a } else { return None };
        nodes.iter().find(|n| n["content"]["terminal"]["id"] == *peer)
    }).map(|n| &n["frame"]);
    let (x, y) = ork_core::recruitment::beside(shape, &host["frame"], (w, h), last, &nodes.iter().map(|n| &n["frame"]).collect::<Vec<_>>())?;
    let z = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let stamp = ork_store::iso_now();
    let node = serde_json::json!({ "id": id, "frame": { "x": x.round(), "y": y.round(), "width": w, "height": h }, "zIndex": z, "isLocked": false, "isRedacted": false, "groupId": null,
        "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": kind, kind: fields } });
    app.store.change("node.create", workspace, vec![node]).ok()?;
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace)?.clone();
    let host_id = host["id"].as_str()?.to_owned();
    crate::canvas::ends::connect(app, &ws, &host_id, &id)?.ok()?;
    Some(name)
}

/// Own (owner request 2026-11-30, BUGS #425): app `key` (an extension's window app named `name`) beside terminal
/// `terminal`, linked to it: its card already on the canvas, else a new one, started at once and showing its result (as
/// `orkestri app` makes it). The card's name.
pub fn app_linked(app: &mut App, workspace: &str, terminal: &str, key: &str, name: &str) -> Option<String> {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace)?.clone();
    let nodes = ws["nodes"].as_array()?;
    if let Some(card) = nodes.iter().find(|n| n["content"]["appWindow"]["app"] == key) {
        let host = nodes.iter().find(|n| n["id"] == terminal || n["content"]["terminal"]["id"] == terminal)?;
        let _ = crate::canvas::ends::connect(app, &ws, host["id"].as_str()?, card["id"].as_str()?);
        return Some(title_of(card));
    }
    create_beside(app, workspace, terminal, "appWindow", &serde_json::json!({ "app": key, "name": name, "autostart": true, "resultView": true }))
}

/// The size (width, height) and the fields of a new card of `kind` (`create` of its entry).
pub fn create(app: &App, kind: &str, fields: &Value) -> Option<((f64, f64), Value)> {
    match kind {
        _ if !app.modules.kind_on(kind) => None, // modules: an off module makes no card
        "terminal" => Some(terminal::create(app, fields)),
        "stickyNote" => Some(sticky_note::create(app, fields)),
        "textBlock" => Some(text_block::create(fields)),
        "file" => Some(file::create(fields)),
        "fileTree" => Some(file_tree::create(app, fields)),
        "portal" => Some(portal::create(&app.store.state.preferences, fields)),
        "notebookCell" => Some(notebook_cell::create(app, fields)),
        "docker" => Some(docker::create()),
        "music" => Some(crate::music::create()), // Own (BUGS #377)
        "ssh" => Some(ssh::create()),
        "tasks" | "checklist" | "calendar" | "uptime" => Some(lists::create(kind, app)),
        "device" => Some(device::create()),
        // Own (owner request 2026-11-26, BUGS #311): a window of any program already open, picked in the card.
        // Own (BUGS #425): an extension's app taken in the `@` menu comes with its fields.
        "appWindow" => Some(((900.0, 628.0), if fields["app"].is_string() { fields.clone() } else { serde_json::json!({ "app": "window", "name": "" }) })),
        "imageFlow" => Some(image_flow::create(app)),
        "bot" => Some(bot::create(app)),
        "sketch" => Some(sketch::create(app)),
        "git" | "diff" | "apiClient" => Some(code::create(kind)),
        // Own (owner request 2026-11-25, BUGS #248): a blank board the linked agent draws on with `orkestri draw`.
        "board" => Some((ork_core::board::SIZE, serde_json::json!({ "name": "Desenho", "svg": "" }))),
        _ => None,
    }
}

/// Whether `kind` asks something before its card is made.
pub fn has_form(kind: &str) -> bool {
    // Own (owner request 2026-11-24, BUGS #195): a portal opens at once, empty, its address typed in it.
    matches!(kind, "terminal" | "fileTree")
}

/// The box of `kind`'s form, drawn each frame while it is open: None while it stays open, Some(None) when it was closed,
/// Some(Some(fields)) to make the card with those fields.
pub fn form(app: &mut App, ui: &mut egui::Ui, kind: &str) -> Option<Option<Value>> {
    let workspace = app.active_id().unwrap_or_default().to_owned();
    match kind {
        "terminal" => terminal::form(app, ui),
        "fileTree" => file_tree::root_form(app, ui, &workspace, None),
        "portal" => portal::form(app, ui, &workspace, None),
        _ => Some(None),
    }
}

/// `titleOf`: the text of a card's header, by its kind's `title` or the usual fields.
pub fn title_of(node: &Value) -> String {
    let kind = node["content"]["kind"].as_str().unwrap_or_default();
    let f = &node["content"][kind];
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let base = |path: &str| path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    match kind {
        "terminal" => s(&f["name"]),
        "stickyNote" => sticky_note::title(node),
        "portal" => match s(&f["name"]) {
            name if !name.is_empty() => name,
            _ => s(&f["url"]).split("://").nth(1).unwrap_or_default().split(['/', '?', '#']).next().unwrap_or_default().to_owned(),
        },
        "fileTree" => base(f["rootPath"].as_str().unwrap_or_default()),
        "file" => s(&f["displayName"]),
        "album" => f["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Álbum").to_owned(),
        "band" => s(&f["name"]),
        "noteStack" => if f["hasCustomName"] == true { s(&f["name"]) } else { String::new() },
        // Own (owner report 52): a text is named by its first words, as its terminal's agent names it (`orkestri list`).
        "textBlock" => ork_core::host::facade::first_words(f["text"].as_str().unwrap_or_default()).unwrap_or_default(),
        // Own (BUGS #235): the cards of the round go by their name, else by their kind's word (not the kind's id).
        _ => [&f["name"], &f["fileName"], &f["title"]].into_iter().find_map(|v| v.as_str()).filter(|n| !n.trim().is_empty()).map_or_else(|| kind_word(kind).to_owned(), str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    // Owner report 2026-12-08 (BUGS #515): a dynamic card shrank and grew back at each step of a zoom.
    #[test]
    fn a_zoom_alone_never_shrinks_a_dynamic_card() {
        let shrinks = |key, zoom| super::shrinks("card", key, zoom);
        assert!(shrinks(1, 1.0)); // first seen: fitted there
        assert!(!shrinks(1, 0.5));
        assert!(shrinks(2, 0.5)); // its content changed at 0.5: fitted there
        assert!(!shrinks(2, 1.25)); // zoomed in: it only grows
        assert!(shrinks(2, 0.5)); // back at 0.5: fitted again
    }
}
