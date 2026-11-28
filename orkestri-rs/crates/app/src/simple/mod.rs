// Own (owner request 2026-11-19, ROADMAP item 4): the simple view, a workspace without the canvas, for people who do
// not like canvases. The sidebar stays; the main area is a row of pages beside the sidebar's toggle, a strip of tabs
// under it (one per card, and the "+" that makes cards as the canvas's tool bar does) and the panes of the page shown
// (layout.rs). Each pane shows one card at the pane's size through the card's own painter (cards::paint), with its tool
// bar when it has the focus. Links, notes, portals and terminals are the canvas's own: the same desktop calls, so the
// agents talk as they do on the canvas.
// The mode and the layout are per workspace, kept in its document under `simpleView` (workspace.setSimpleView, which
// leaves the cards' generation alone, as the camera does); the canvas's frames are never touched. A card made here
// lands in the middle of the canvas's view. Drawings, groups and floors are the canvas's: a chip of the strip says so
// and opens it.
// Own (owner request 2026-11-19, BUGS #68): pages (a press shows one, a double press renames it, its cross closes it,
// Ctrl+PageUp / PageDown); each pane's bar: "Conectar" and a chip per link (the other card's glyph in its colour and
// its name; a press shows it beside, its cross unlinks, the pane that shows it is outlined while the chip is under the
// pointer), then Dividir à direita / para baixo, Fechar painel and the menu (keys in Settings › Atalhos); a card's
// header dragged onto another pane's edge splits there; the dividers dragged (each pane keeps its least room, a double
// press halves); a new split is an empty pane that offers the cards no pane of the page shows.
// Own (owner request 2026-11-19, BUGS #81): each page has its own tab row (a card is on one page) that behaves as a
// browser's (strip_ui, keys); linked cards are tab groups; every card kind shows in a pane through its own painter, a
// window app's program window too (native_window.rs follows the cards painted each frame: a card not shown hides it).
// Own (owner request 2026-11-20, BUGS #111): the sidebar lists the agents of every workspace (agents.rs).
pub mod agents;
pub mod layout;

use crate::App;
use crate::cards::{self, tools};
use crate::draw;
use crate::menu::{Item, Menu, Outcome};
use crate::settings::shortcuts::{Press, action_for, binding_of, describe, key_of};
use crate::ui::{self as kit, icon, radius, space, type_};
use eframe::egui::{self, Align2, Color32, CursorIcon, Event, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use layout::{Divider, Layout, Side};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The rows of pages and of tabs: as tall as the sidebar's toggle, 26 px tabs inside.
const STRIP: f32 = 32.5;
const TAB: f32 = 26.0;
/// A pane's bar: the card's tool bar (`tools::pill`) is this tall.
const PANE_BAR: f32 = 35.75;
/// Around the work area, as the shell's toggle stands 12 from the corner.
const EDGE: f32 = 12.0;
/// A link chip in a pane's bar.
const CHIP: f32 = 22.0;

/// The actions of Settings › Atalhos this view hears (settings/shortcuts.rs lists them too).
pub const SHORTCUTS: [&str; 5] = ["nextPage", "previousPage", "splitRight", "splitDown", "closePane"];

#[derive(Clone)]
enum Act {
    New(&'static str),
    Preset(Value),
    Attach,
    Connect(String, String),
    Unlink(String),
    Canvas(String),
    Delete(String),
    Split(usize, Side),
    Close(usize),
    Show(String),
    Put(String, usize),
    /// A link chip pressed: the card shown beside pane `.0` (`.2`: the pane has room to split).
    Beside(usize, String, bool),
    Page(usize),
    StepPage(bool),
    NewPage,
    RenamePage(usize),
    ClosePage(usize),
    // Own (owner request 2026-11-19, BUGS #81): a tab closed (its card goes, as Apagar), a tab group folded, a card
    // dragged onto a page's tab, an extension's app made.
    CloseTab(String),
    Fold(String),
    ToPage(String, usize),
    App(String),
}

/// A tab group of the row: linked cards of the page (`members`, in the row's order), its label named after its first
/// terminal (else its first card) in that terminal's colour (else the accent); `key` (its least id) names it folded.
struct Group {
    key: String,
    members: Vec<String>,
    name: String,
    colour: Color32,
}

/// What the simple view keeps between frames (App field `simple`).
#[derive(Default)]
pub struct State {
    /// The layout of each workspace seen, read once from its document.
    views: HashMap<String, Layout>,
    /// The card being dragged, by its tab or its pane's header.
    drag: Option<String>,
    menu: Option<(Menu, Vec<Item<Act>>)>,
    /// The kind whose form is open (the canvas's boxes: terminal, portal, file tree).
    form: Option<&'static str>,
    /// A card was made here: the next new card is shown in the focused pane.
    show_new: bool,
    /// Anexar asked the system for files.
    picking: bool,
    deleting: Option<String>,
    /// How wide each card's tool bar was drawn last: it stands at the right of its pane's bar, before the tools.
    bar_width: HashMap<String, f32>,
    /// Where it was drawn: it may stand over a neighbour pane, whose focus a press there does not take.
    bar_rect: Option<Rect>,
    /// What a control of this frame asked: done once the frame is drawn, so every pane draws the same layout.
    asked: Option<Act>,
    /// The page whose name is being edited, and the name so far.
    renaming: Option<(usize, String)>,
    /// A divider moved and not stored yet: it is stored when let go.
    resized: bool,
    /// The card whose link chip is under the pointer: the pane that shows it is outlined.
    hinted: Option<String>,
    /// The sidebar's Agents list (BUGS #111).
    pub agents: agents::State,
}

fn writable(app: &App) -> Option<Value> {
    app.store.state.workspaces.iter().find(|w| w["id"].as_str() == app.active_id() && w["readOnly"] != true).cloned()
}

fn view<'a>(s: &'a mut State, ws: &Value) -> &'a mut Layout {
    s.views.entry(ws["id"].as_str().unwrap_or_default().to_owned()).or_insert_with(|| Layout::of(&ws["simpleView"]))
}

fn save(app: &mut App, ws: &str, l: &Layout) {
    let _ = app.store.call("workspace.setSimpleView", vec![json!(ws), l.json()]);
}

/// Shows the workspace `ws` simple or on the canvas, at once; nothing else changes.
fn set_mode(app: &mut App, ws: &Value, on: bool) {
    let mut s = std::mem::take(&mut app.simple);
    let l = view(&mut s, ws);
    l.on = on;
    let l = l.clone();
    app.simple = s;
    save(app, ws["id"].as_str().unwrap_or_default(), &l);
}

/// Member id -> the band or stack that holds it.
fn holders(ws: &Value) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for holder in ws["nodes"].as_array().into_iter().flatten() {
        let kind = holder["content"]["kind"].as_str().unwrap_or_default();
        if matches!(kind, "band" | "noteStack") {
            for m in holder["content"][kind]["memberNodeIds"].as_array().into_iter().flatten() {
                out.insert(m.as_str().unwrap_or_default().to_owned(), holder["id"].as_str().unwrap_or_default().to_owned());
            }
        }
    }
    out
}

/// The cards of the strip: the ones the canvas shows by themselves, in the workspace's order. Own (owner request
/// 2026-11-25, BUGS #272): the canvas's texts (its titles and labels) stay on the canvas, a tab of one says nothing.
fn shown(ws: &Value) -> Vec<String> {
    let members = holders(ws);
    ws["nodes"].as_array().into_iter().flatten().filter(|n| kind_of(n) != "textBlock").filter_map(|n| n["id"].as_str()).filter(|id| !members.contains_key(*id)).map(str::to_owned).collect()
}

fn node_of<'a>(ws: &'a Value, id: &str) -> Option<&'a Value> {
    ws["nodes"].as_array()?.iter().find(|n| n["id"] == id)
}

fn kind_of(node: &Value) -> &str {
    node["content"]["kind"].as_str().unwrap_or_default()
}

/// What a card's links are about: a band acts for the member it shows, as its tool bar does on the canvas.
fn subject<'a>(ws: &'a Value, node: &'a Value) -> &'a Value {
    if kind_of(node) == "band" {
        return node["content"]["band"]["selectedMemberId"].as_str().and_then(|m| node_of(ws, m)).unwrap_or(node);
    }
    node
}

/// The links of `id`: (link id, the card at the other end).
fn links(ws: &Value, id: &str) -> Vec<(String, Value)> {
    crate::canvas::links_of(ws).into_iter().filter(|(_, a, b)| a == id || b == id)
        .filter_map(|(link, a, b)| node_of(ws, if a == id { &b } else { &a }).map(|n| (link, n.clone()))).collect()
}

/// The tab groups of `tabs` (BUGS #81): the cards linked to each other among them (`linked`).
fn groups_of(app: &App, ws: &Value, tabs: &[String]) -> Vec<Group> {
    layout::groups(tabs, &linked(ws)).into_iter().map(|members| {
        let (name, colour) = look(app, ws, &members);
        Group { key: members.iter().min().cloned().unwrap_or_default(), name, colour, members }
    }).collect()
}

/// The pairs of linked cards, by the links the canvas and the agents use: every stored link, and (own, BUGS #111) a
/// terminal's link to a group of the canvas joins it to each card of the group, to an area to each card the area
/// overlaps, as the core's `see` reaches them. A member of a band or a stack counts for its holder.
fn linked(ws: &Value) -> Vec<(String, String)> {
    let held = holders(ws);
    let holder = |id: &str| held.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let id = |n: &Value| holder(n["id"].as_str().unwrap_or_default());
    let mut out = vec![];
    for (_, a, b) in crate::canvas::links_of(ws) {
        out.push((holder(&a), holder(&b)));
        out.extend(nodes.iter().filter(|n| n["groupId"] == b.as_str()).map(|n| (holder(&a), id(n))));
    }
    for link in crate::canvas::ends::regions(ws) {
        let area = crate::canvas::ends::region_of(link);
        let terminal = holder(link["terminalId"].as_str().unwrap_or_default());
        out.extend(nodes.iter().filter(|n| crate::canvas::Frame::of(&n["frame"]).touches(&area)).map(|n| (terminal.clone(), id(n))));
    }
    out
}

/// A group's label and colour (BUGS #81): named after its first terminal in the workspace's order (else its first
/// card), in that terminal's colour (else the accent); by the workspace's order, so the sidebar's Agents list (BUGS
/// #111) draws the same group alike, whatever the order of the tabs.
fn look(app: &App, ws: &Value, members: &[String]) -> (String, Color32) {
    let lead = leader(ws, members);
    let colour = lead.filter(|n| kind_of(n) == "terminal").and_then(|n| cards::terminal::tint(&n["content"]["terminal"]));
    (lead.map(|n| name_of(app, n)).unwrap_or_default(), colour.unwrap_or(app.theme.accent))
}

fn leader<'a>(ws: &'a Value, members: &[String]) -> Option<&'a Value> {
    let nodes = || ws["nodes"].as_array().into_iter().flatten().filter(|n| members.iter().any(|m| n["id"] == m.as_str()));
    nodes().find(|n| kind_of(n) == "terminal").or_else(|| nodes().next())
}

/// The cards `node` can be linked to and is not yet: what "Conectar a…" lists.
fn targets(app: &App, ws: &Value, node: &Value) -> Vec<Item<Act>> {
    let id = node["id"].as_str().unwrap_or_default();
    // canvas: Own (owner report 52): a terminal links to any card, a group or a drawing (canvas/ends.rs); an extension's
    // terminal too (BUGS #105).
    if crate::canvas::link_kind(node) == Some("terminal") {
        let name = |n: &Value| (name_of(app, n), glyph_of(app, n));
        return crate::canvas::ends::targets(ws, id, &name).into_iter()
            .map(|(to, title, glyph)| Item::row(title, Act::Connect(id.to_owned(), to)).icon(glyph)).collect();
    }
    let linked: Vec<String> = links(ws, id).into_iter().map(|(_, n)| n["id"].as_str().unwrap_or_default().to_owned()).collect();
    // Own (BUGS #92): a terminal too, whose link to this card it makes (canvas/ends.rs `resolve`).
    ws["nodes"].as_array().into_iter().flatten()
        .filter(|n| n["id"] != id && !linked.iter().any(|l| n["id"] == l.as_str()) && crate::canvas::ends::resolve(ws, id, n["id"].as_str().unwrap_or_default()).is_some())
        .map(|n| Item::row(name_of(app, n), Act::Connect(id.to_owned(), n["id"].as_str().unwrap_or_default().to_owned())).icon(glyph_of(app, n)))
        .collect()
}

/// The glyph of a card in a tab, a chip or a menu row: the canvas's, and its own for the kinds the canvas names by text.
fn glyph_of(app: &App, node: &Value) -> &'static str {
    match kind_of(node) {
        "band" => "users",
        "noteStack" => "notebook-tabs",
        "fileTree" => "folder-tree",
        "file" => "file",
        "textBlock" => "type",
        // Own (BUGS #81): a window app's, as its card's header shows it (its manifest's icon).
        "appWindow" => crate::extensions::enabled_spec(app, node["content"]["appWindow"]["app"].as_str().unwrap_or_default())
            .and_then(|s| s["icon"].as_str().and_then(crate::glyph::known)).unwrap_or("monitor"),
        _ => crate::canvas::glyph_of(node, &app.store.state.preferences),
    }
}

/// The colour of a card's glyph: a terminal's own colour, else the muted ink.
fn tint_of(node: &Value, t: &kit::Theme) -> Color32 {
    (kind_of(node) == "terminal").then(|| cards::terminal::tint(&node["content"]["terminal"])).flatten().unwrap_or(t.fg_muted)
}

fn name_of(app: &App, node: &Value) -> String {
    let title = cards::title_of(node);
    if title.is_empty() { tools::pick(app, "Sem título", "Untitled").to_owned() } else { title }
}

/// A page's name: its own, or "Página N".
fn page_name(app: &App, l: &Layout, i: usize) -> String {
    match l.pages.get(i).map(|p| p.name.as_str()) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => app.texts.call("simple.page", &[&(i + 1).to_string()]),
    }
}

fn page_field(i: usize) -> Id {
    Id::NULL.with(("simple-page", i)).with("name")
}

/// A label with the keys that do the same, as Settings › Atalhos has them.
fn with_keys(app: &App, label: &str, action: &str) -> String {
    match describe(&binding_of(&app.store.state.preferences, action)) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    }
}

/// The menu of the card of pane `pane` (its index and size), or of a tab no pane shows.
fn card_menu(app: &App, ws: &Value, l: &Layout, node: &Value, pane: Option<(usize, Vec2)>) -> Vec<Item<Act>> {
    let x = app.texts;
    let id = node["id"].as_str().unwrap_or_default().to_owned();
    let about = subject(ws, node);
    let connect = targets(app, ws, about);
    let mut unlink: Vec<Item<Act>> = links(ws, about["id"].as_str().unwrap_or_default()).into_iter().map(|(link, n)| Item::row(name_of(app, &n), Act::Unlink(link))).collect();
    // canvas: Own (owner report 52): the links to a group, a drawing or a region too.
    unlink.extend(crate::canvas::ends::far_ends(ws, about["id"].as_str().unwrap_or_default()).into_iter().map(|(link, e)| Item::row(e.name, Act::Unlink(link)).icon(e.glyph)));
    let (has_connect, has_unlink) = (!connect.is_empty(), !unlink.is_empty());
    let mut items = vec![
        Item::sub(x.get("simple.connectTo"), connect).icon("git-branch").disabled(!has_connect),
        Item::sub(x.get("simple.disconnect"), unlink).icon("link").disabled(!has_unlink),
        Item::separator(),
    ];
    if let Some((i, size)) = pane {
        items.push(Item::row(x.get("simple.splitRight"), Act::Split(i, Side::Right)).icon("panel-right").disabled(!layout::room_to_cut(size, Side::Right)));
        items.push(Item::row(x.get("simple.splitDown"), Act::Split(i, Side::Bottom)).icon("panel-bottom").disabled(!layout::room_to_cut(size, Side::Bottom)));
        items.push(Item::row(x.get("simple.closePane"), Act::Close(i)).icon("x").disabled(l.panes().len() < 2));
        items.push(Item::separator());
    }
    // Own (BUGS #81): to another page, as a tab dragged onto that page's tab.
    let pages: Vec<Item<Act>> = (0..l.pages.len()).filter(|j| *j != l.page).map(|j| Item::row(page_name(app, l, j), Act::ToPage(id.clone(), j))).collect();
    let none = pages.is_empty();
    items.push(Item::sub(x.get("simple.toPage"), pages).icon("layers").disabled(none));
    items.push(Item::row(x.get("simple.openCanvas"), Act::Canvas(id.clone())).icon("map"));
    items.push(Item::separator());
    items.push(Item::row(x.get("menuErase"), Act::Delete(id)).icon("trash-2").danger());
    items
}

/// What "+" offers: what the canvas's tool bar and its "Adicionar" make; drawing is the canvas's.
fn new_menu(app: &App) -> Vec<Item<Act>> {
    let x = app.texts;
    let presets: Vec<Value> = app.store.state.preferences["agentPresets"].as_array().into_iter().flatten()
        .filter(|p| p["isActive"] != false && p["name"].as_str().is_some_and(|n| !n.is_empty())).cloned().collect();
    let mut terminal = vec![Item::row(x.get("menuNewTerminal"), Act::New("terminal")).icon("terminal-window")];
    if !presets.is_empty() {
        terminal.push(Item::separator());
    }
    terminal.extend(presets.into_iter().map(|p| Item::row(p["name"].as_str().unwrap_or_default().to_owned(), Act::Preset(p.clone())).icon(crate::cards::terminal::brand_of(&p).unwrap_or("terminal-window"))));
    // Own (owner request 2026-11-20, BUGS #97): the extensions' terminals in the same group, as the canvas's Adicionar.
    let terminals = crate::extensions::usable(app, true);
    if !terminals.is_empty() {
        terminal.push(Item::separator());
    }
    terminal.extend(terminals.into_iter().map(|(key, name, glyph)| Item::row(name, Act::App(key)).icon(glyph)));
    let mut items = vec![
        Item::sub(x.get("menuTerminals"), terminal).icon("terminal-window"),
        Item::row(x.get("menuNote"), Act::New("stickyNote")).icon("scroll"),
        Item::row(x.get("attach"), Act::Attach).icon("paperclip"),
        Item::row(x.get("fileTree"), Act::New("fileTree")).icon("folder-tree"),
        Item::row(x.get("portal"), Act::New("portal")).icon("globe"),
        Item::not(format!("{} · {}", x.get("text"), x.get("simple.canvasOnly"))).icon("type"),
        Item::not(format!("{} · {}", x.get("draw"), x.get("simple.canvasOnly"))).icon("pencil"),
    ];
    // Own (BUGS #75): a notebook cell, as the canvas's Adicionar has it (while its extension is on, BUGS #86).
    if app.modules.on("notebook") {
        items.insert(items.len() - 1, Item::row(x.get("notebook.add"), Act::New("notebookCell")).icon("notebook-tabs"));
    }
    // Own (2026-11-26): the Docker card, while orkestri.docker unlocks it.
    if app.modules.on("docker") {
        items.insert(items.len() - 1, Item::row(x.get("modules.docker"), Act::New("docker")).icon("box"));
    }
    // Own (owner verdict 2026-11-26): a remote computer, while the SSH extension is on.
    if app.modules.on("ssh") {
        items.insert(items.len() - 1, Item::row(x.get("modules.ssh"), Act::New("ssh")).icon("server"));
    }
    // Own (BUGS #81): what the installed, enabled extensions add, after a rule, as the canvas's Adicionar.
    let apps = crate::extensions::usable(app, false);
    if !apps.is_empty() {
        items.push(Item::separator());
    }
    items.extend(apps.into_iter().map(|(key, name, glyph)| Item::row(name, Act::App(key)).icon(glyph)));
    items
}

/// The switch beside Partituras (shell::main_controls): the workspace open now, simple or on the canvas.
pub fn switch(app: &mut App, ui: &mut egui::Ui, pill: Rect) {
    let Some(ws) = writable(app) else { return };
    let t = app.theme;
    let on = view(&mut app.simple, &ws).on;
    draw::fill(ui, pill, 999.0, t.canvas_bg);
    let label = app.texts.get(if on { "simple.switchOff" } else { "simple.switchOn" });
    if crate::shell::tool(app, ui, pill.shrink(3.25), "layout-grid", icon::MENU, if on { t.accent } else { t.icon_soft }, label).clicked() {
        set_mode(app, &ws, !on);
    }
}

/// Settings › Geral: the display mode of the workspace open now (per workspace: each keeps the view it was left in).
pub fn setting(app: &mut App, ui: &mut egui::Ui, f: &mut kit::Flow) {
    let x = app.texts;
    let ws = writable(app);
    let value = if ws.as_ref().is_some_and(|w| view(&mut app.simple, w).on) { "simple" } else { "canvas" };
    let options = vec![("canvas".to_owned(), x.get("simple.modeCanvas").to_owned()), ("simple".to_owned(), x.get("simple.modeSimple").to_owned())];
    let ctl = kit::Ctl::Select { value, options, disabled: ws.is_none() };
    if let (Some(kit::Out::Pick(v)), Some(ws)) = (kit::row(app, ui, f, x.get("simple.mode"), Some(x.get("simple.modeHint")), false, vec![ctl]).pop(), ws) {
        set_mode(app, &ws, v == "simple");
    }
}

/// The simple view in `main`, when the workspace open now asks for it; false leaves `main` to the canvas.
pub fn ui(app: &mut App, ui: &mut egui::Ui, main: Rect) -> bool {
    let Some(ws) = writable(app) else { return false };
    let mut s = std::mem::take(&mut app.simple);
    let on = view(&mut s, &ws).on;
    if on {
        frame(&mut s, app, ui, main, &ws);
    }
    app.simple = s;
    on
}

fn frame(s: &mut State, app: &mut App, ui: &mut egui::Ui, main: Rect, ws: &Value) {
    let t = app.theme;
    let wid = ws["id"].as_str().unwrap_or_default().to_owned();
    let members = holders(ws);
    let mut l = view(s, ws).clone();
    let before = l.clone();
    let new = l.sync(&shown(ws));
    if s.show_new && let Some(id) = new.last() {
        s.show_new = false;
        l.show(id);
    }
    // A notification's card (notifications.rs asks the canvas to bring it up): its pane takes the focus.
    if let Some(id) = app.canvas.reveal.take() {
        match members.get(&id).unwrap_or(&id) {
            shown if l.pages.iter().any(|p| p.tabs.contains(shown)) => {
                l.reveal(shown);
                // Own (BUGS #111): a band's member comes up in its band, and a terminal takes the keyboard.
                if let Some(band) = node_of(ws, shown).filter(|n| kind_of(n) == "band" && n["content"]["band"]["selectedMemberId"] != id.as_str()) {
                    let _ = app.store.change("band.select", &wid, vec![band["id"].clone(), json!(id)]);
                }
                if let Some(node) = node_of(ws, &id) {
                    keyboard_to(ui, node);
                }
            }
            _ => app.canvas.reveal = Some(id), // a card of another workspace: kept for when it is open
        }
    }

    draw::fill(ui, main, 0.0, t.background);
    // The pages beside the sidebar's toggle, the strip of cards under them, the panes under the strip.
    let toggle = if app.shell.open { 32.5 } else { 32.5 + 26.0 + 1.0 };
    let pages = Rect::from_min_max(Pos2::new(main.left() + EDGE + toggle + space::L, main.top() + EDGE),
        Pos2::new(main.right() - crate::shell::CAPTION_WIDTH - EDGE - 2.0 * 32.5 - space::S - space::L, main.top() + EDGE + STRIP));
    let strip = Rect::from_min_size(Pos2::new(main.left() + EDGE, pages.bottom() + space::L), Vec2::new(main.width() - 2.0 * EDGE, STRIP));
    let work = Rect::from_min_max(Pos2::new(main.left() + EDGE, strip.bottom() + space::L), Pos2::new(main.right() - EDGE, main.bottom() - EDGE));
    let (panes, dividers) = l.pages[l.page].tree.place(work);
    let ids = l.panes();
    // Own (BUGS #81): the linked cards of the page are tab groups, gathered in the row.
    let groups = groups_of(app, ws, l.tabs());
    let order = layout::gather(l.tabs(), &groups.iter().map(|g| g.members.clone()).collect::<Vec<_>>());
    let quiet = s.drag.is_none() && s.menu.is_none() && s.form.is_none() && s.deleting.is_none() && s.renaming.is_none();
    if quiet && app.settings.is_none() && ui.ctx().memory(|m| m.top_modal_layer().is_none()) {
        keys(s, app, ui, &l, &panes, &order);
    }

    // A press in a pane gives it the focus before anything is drawn, so its card is the selected one this frame.
    let floating = [s.bar_rect.take(), cards::terminal::pinned_composer(app)];
    if quiet && let Some(p) = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten())
        && ui.ctx().layer_id_at(p).is_none_or(|layer| layer.order == Order::Background)
        && !floating.iter().flatten().any(|r| r.contains(p))
        && let Some(i) = panes.iter().position(|r| r.contains(p))
    {
        l.set_focus(i);
    }

    let page_tabs = pages_ui(s, app, ui, &mut l, pages);
    let tabs = strip_ui(s, app, ui, ws, &l, strip, &panes, &groups, &order);
    // Before the panes: a card's tool bar standing over a divider takes the press.
    let held = dividers_ui(s, app, ui, &mut l, &dividers);
    // The pinned composer stands under its card: the focused terminal leaves it room (its height of the last frame).
    let pinned = cards::terminal::pinned_composer(app).map_or(0.0, |r| r.height() + 12.0);
    let hint = s.hinted.take();
    // The focused pane last: its tool bar may stand over a neighbour's bar (it is never cut to fit).
    let focus = l.focus();
    for i in (0..panes.len()).filter(|i| *i != focus).chain((focus < panes.len()).then_some(focus)) {
        match node_of(ws, &ids[i]).cloned() {
            Some(node) => pane_ui(s, app, ui, ws, &l, i, panes[i], &node, pinned, work, hint.as_deref()),
            None => empty_ui(s, app, ui, ws, &l, i, panes[i]),
        }
    }
    // A portal no pane shows keeps its page, hidden (a page is closed when its card is not drawn).
    let mut hidden = ui.new_child(egui::UiBuilder::new().max_rect(main));
    hidden.set_clip_rect(Rect::from_min_size(main.min, Vec2::ZERO));
    for id in shown(ws).iter().filter(|id| !ids.contains(id)) {
        if let Some(node) = node_of(ws, id).filter(|n| kind_of(n) == "portal") {
            cards::paint(app, &mut hidden, &cards::Card { workspace_id: &wid, node, rect: main, zoom: 1.0, selected: false });
        }
    }

    drag_ui(s, app, ui, ws, &mut l, &tabs, &order, strip, &panes, &page_tabs);
    boxes(s, app, ui, ws, &mut l, main);
    crate::webview::hold(s.drag.is_some() || s.menu.is_some() || s.form.is_some() || s.deleting.is_some());
    // A divider is stored once let go, not at every step of the drag.
    if !held && (l != before || s.resized) {
        s.resized = false;
        save(app, &wid, &l);
    }
    *view(s, ws) = l;
}

/// The keys of Settings › Atalhos for the pages and panes, and (own, BUGS #81) a browser's keys for the tabs while no
/// action of Atalhos has them: Ctrl+Tab / Ctrl+Shift+Tab the next / previous tab, Ctrl+1..8 the tab at that place,
/// Ctrl+9 the last, Ctrl+T a new terminal, Ctrl+W closes the focused pane's tab. Done, and taken from the input so that
/// a terminal with the keyboard does not type them; Ctrl+T is the terminal's while one has the keyboard, and closing
/// waits while a text is being typed (docs/shortcuts.md).
fn keys(s: &mut State, app: &mut App, ui: &egui::Ui, l: &Layout, panes: &[Rect], order: &[String]) {
    use egui::Key;
    let presses: Vec<(Key, egui::Modifiers)> = ui.input(|i| i.events.iter().filter_map(|e| match e {
        Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
        _ => None,
    }).collect());
    let focus = l.focus();
    let room = |side| panes.get(focus).is_some_and(|r| layout::room_to_cut(r.size(), side));
    let current = l.panes().get(focus).filter(|p| !p.is_empty()).cloned();
    let (held, pane) = terminals_here(app, ui.ctx(), current.as_deref());
    let typing = held.is_none() && ui.ctx().memory(|m| m.focused().is_some());
    let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    for (key, m) in presses {
        let name = key_of(key);
        let press = Press { key: &name, ctrl: m.ctrl, shift: m.shift, alt: m.alt, meta: false };
        let act = match action_for(&press, &app.store.state.preferences) {
            Some(a @ ("nextPage" | "previousPage")) => Some(Act::StepPage(a == "nextPage")),
            Some("splitRight") => room(Side::Right).then_some(Act::Split(focus, Side::Right)),
            Some("splitDown") => room(Side::Bottom).then_some(Act::Split(focus, Side::Bottom)),
            Some("closePane") => Some(Act::Close(focus)),
            // The original's keys (BUGS #80) mean here what they mean on the canvas: the next / previous card is the
            // next / previous tab; the focused pane's card goes as its tab's cross makes it go.
            Some(a @ ("nextElement" | "previousElement")) => layout::next_tab(order, current.as_deref(), a == "nextElement").map(Act::Show),
            Some("deleteElement") if !typing => current.clone().map(Act::CloseTab),
            // The keyboard into the focused pane's terminal, or back out (canvas/navigate.rs).
            Some("toggleFocus") => {
                let focus_of = |n: Value| crate::terminal_view::focus_id(n["content"]["terminal"]["id"].as_str().unwrap_or_default());
                match (held.clone(), pane.clone()) {
                    (Some(held), _) => ui.ctx().memory_mut(|m| m.surrender_focus(focus_of(held))),
                    (None, Some(pane)) => ui.ctx().memory_mut(|m| m.request_focus(focus_of(pane))),
                    _ => continue,
                }
                None
            }
            Some(_) => continue, // another part of the app's
            // Canvas.jsx's Ctrl+Shift+J (BUGS #80): the chat of the terminal with the keyboard, or of the focused pane's.
            None if key == Key::J && m.ctrl && m.shift && !m.alt => {
                let (Some(node), Some(ws)) = (held.clone().or(pane.clone()), app.active_id().map(str::to_owned)) else { continue };
                crate::cards::terminal::command(app, &ws, &node, "chat");
                None
            }
            None if !(m.ctrl && !m.alt) => continue,
            None => match key {
                Key::Tab => layout::next_tab(order, current.as_deref(), !m.shift).map(Act::Show),
                Key::T if !m.shift && held.is_none() => Some(Act::New("terminal")),
                Key::W if !m.shift && !typing => current.clone().map(Act::CloseTab),
                k if !m.shift => match digits.iter().position(|d| *d == k) {
                    Some(n) => layout::nth_tab(order, n + 1).map(Act::Show),
                    None => continue,
                },
                _ => continue,
            },
        };
        ui.ctx().input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && *modifiers == m)));
        s.asked = act.or(s.asked.take());
    }
}

/// BUGS #80: the terminal whose screen has the keyboard, and the focused pane's card when it is a terminal.
fn terminals_here(app: &App, ctx: &egui::Context, current: Option<&str>) -> (Option<Value>, Option<Value>) {
    let nodes = writable(app).and_then(|w| w["nodes"].as_array().cloned()).unwrap_or_default();
    let held = crate::settings::shortcuts::keyboard_terminal(ctx, &nodes).cloned();
    let pane = current.and_then(|c| nodes.iter().find(|n| n["id"] == c)).filter(|n| kind_of(n) == "terminal").cloned();
    (held, pane)
}

/// The pages, as tabs in a pill beside the sidebar's toggle: a press shows one, a double press renames it, its cross
/// closes it (its tabs go to the page shown after it), "+" adds one, the right press opens its menu. Answers where
/// each page's tab was drawn (a card dragged onto one goes to that page).
fn pages_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, l: &mut Layout, room: Rect) -> Vec<(usize, Rect)> {
    let t = app.theme;
    let x = app.texts;
    let (font, line) = type_::UI_MEDIUM;
    let many = l.pages.len() > 1;
    let cross = if many { space::XS + icon::SMALL } else { 0.0 };
    let names: Vec<String> = (0..l.pages.len()).map(|i| page_name(app, l, i)).collect();
    let widths: Vec<f32> = names.iter().enumerate().map(|(i, name)| match &s.renaming {
        Some((r, _)) if *r == i => 140.0,
        _ => (space::M + draw::width(ui, name, font).ceil() + 1.0 + cross + space::M).min(180.0),
    }).collect();
    let pad = (STRIP - TAB) / 2.0;
    let natural: f32 = widths.iter().map(|w| w + space::HAIR).sum::<f32>() + TAB + 2.0 * pad;
    let pill = Rect::from_min_size(room.min, Vec2::new(natural.min(room.width()), STRIP));
    draw::glass(ui, pill, &t);
    let mut left = pill.left() + pad;
    let mut out = vec![];
    for (i, (name, w)) in names.iter().zip(widths).enumerate() {
        let tab = Rect::from_min_size(Pos2::new(left, pill.top() + pad), Vec2::new(w, TAB));
        if tab.right() + space::HAIR + TAB > pill.right() - pad + 0.5 {
            break; // ponytail: pages past the row are not drawn (the keys still reach them); a scroll when people make that many
        }
        left += w + space::HAIR;
        out.push((i, tab));
        let chosen = i == l.page;
        let id = Id::NULL.with(("simple-page", i));
        if chosen {
            kit::shadow(ui, tab, TAB / 2.0, &kit::elevation::SEGMENT);
            draw::fill(ui, tab, TAB / 2.0, t.bg);
        }
        if let Some((_, text)) = s.renaming.as_mut().filter(|(r, _)| *r == i) {
            let field = page_field(i);
            let first = !ui.ctx().memory(|m| m.has_focus(field));
            let response = kit::input(ui, field, tab, space::M, text, font, line, t.fg, name, t.fg_muted, 60, first);
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if escape || response.lost_focus() {
                let typed = text.trim().to_owned();
                if !escape && !typed.is_empty() {
                    // The name it was given by its place stays that: it follows the page's place.
                    l.pages[i].name = if typed == x.call("simple.page", &[&(i + 1).to_string()]) { String::new() } else { typed };
                }
                s.renaming = None;
            }
            continue;
        }
        let response = ui.interact(tab, id, Sense::click()).on_hover_text(x.get("simple.pageHint"));
        if !chosen && response.hovered() {
            draw::fill(ui, tab, TAB / 2.0, t.bg_hover);
        }
        draw::text(ui, tab.left() + space::M, tab.center().y - line / 2.0, line, name, font, if chosen { t.fg } else { t.fg_muted }, Align2::LEFT_TOP,
            Some(w - 2.0 * space::M - cross));
        if many {
            let close = Rect::from_center_size(Pos2::new(tab.right() - space::M - icon::SMALL / 2.0, tab.center().y), Vec2::splat(icon::SMALL + 4.0));
            let c = ui.interact(close, id.with("close"), Sense::click()).on_hover_text(x.get("simple.closePage"));
            if c.hovered() {
                draw::fill(ui, close, close.height() / 2.0, t.bg_hover);
            }
            kit::glyph(app, ui, "x", close.center() - Vec2::splat(icon::SMALL / 2.0), icon::SMALL, if c.hovered() { t.fg } else { t.fg_subtle });
            if c.clicked() {
                s.asked = Some(Act::ClosePage(i));
            }
        }
        if response.double_clicked() {
            s.asked = Some(Act::RenamePage(i));
        } else if response.clicked() {
            s.asked = Some(Act::Page(i));
        } else if response.secondary_clicked() && s.menu.is_none() {
            let at = response.interact_pointer_pos().unwrap_or(tab.left_bottom());
            let items = vec![
                Item::row(x.get("simple.renamePage"), Act::RenamePage(i)).icon("pencil"),
                Item::row(x.get("simple.newPage"), Act::NewPage).icon("plus"),
                Item::separator(),
                Item::row(x.get("simple.closePage"), Act::ClosePage(i)).icon("x").disabled(!many),
            ];
            s.menu = Some((Menu::new(at), items));
        }
    }
    let plus = Rect::from_min_size(Pos2::new(left, pill.top() + pad), Vec2::splat(TAB));
    if kit::tool(app, ui, plus, Some("plus"), x.get("simple.newPage"), false, false).clicked() {
        s.asked = Some(Act::NewPage);
    }
    out
}

/// The row of the page's tabs (own, BUGS #81: as a browser's): a tab per card of the page, in the row's order, the one
/// the focused pane shows lifted, the ones other panes show tinted. Its cross (under the pointer, or on the lifted one)
/// and a middle press close it; it is dragged along the row, onto a pane, or onto a page's tab. Linked cards are a tab
/// group: a label in the group's colour leads its tabs, a line of that colour runs under them, and a press on the label
/// folds them away or back. "+" after the last tab makes a card; at the right, the chip of what only the canvas shows.
/// Answers where each tab was drawn.
#[allow(clippy::too_many_arguments)]
fn strip_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &Layout, strip: Rect, panes: &[Rect], groups: &[Group], order: &[String]) -> Vec<(String, Rect)> {
    enum Entry {
        Label(usize),
        Tab(String, Value, String, Option<usize>),
    }
    let t = app.theme;
    let x = app.texts;
    draw::glass(ui, strip, &t);
    let pad = (STRIP - TAB) / 2.0;
    let mut left = strip.left() + pad;
    let mut right = strip.right() - pad;

    // Drawings, groups and floors live on the canvas only: a chip says so and opens it.
    let count = |k: &str| ws[k].as_array().map_or(0, Vec::len);
    if count("drawings") + count("groups") + count("floors") > 0 {
        let (font, line) = type_::SMALL;
        let label = x.get("simple.moreOnCanvas");
        let chip = Rect::from_min_max(Pos2::new(right - (draw::width(ui, label, font) + icon::SMALL + space::XS + 2.0 * space::M), strip.top() + 3.25), Pos2::new(right, strip.bottom() - 3.25));
        let r = ui.interact(chip, Id::NULL.with("simple-canvas-only"), Sense::click()).on_hover_text(x.get("simple.moreOnCanvasHint"));
        if r.hovered() {
            draw::fill(ui, chip, chip.height() / 2.0, t.bg_hover);
        }
        kit::glyph(app, ui, "map", Pos2::new(chip.left() + space::M, chip.center().y - icon::SMALL / 2.0), icon::SMALL, t.fg_muted);
        draw::text(ui, chip.left() + space::M + icon::SMALL + space::XS, chip.center().y - line / 2.0, line, label, font, t.fg_muted, Align2::LEFT_TOP, None);
        if r.clicked() {
            s.asked = Some(Act::Canvas(String::new()));
        }
        right = chip.left() - space::XS;
    }

    let (font, line) = type_::UI_MEDIUM;
    let shown = l.panes();
    let folded = &l.pages[l.page].folded;
    let label_of = |g: &Group| if folded.contains(&g.key) { format!("{} · {}", g.name, g.members.len()) } else { g.name.clone() };
    let mut entries = vec![];
    for id in order {
        let g = groups.iter().position(|g| g.members.contains(id));
        if let Some(g) = g && groups[g].members.first() == Some(id) {
            entries.push(Entry::Label(g));
        }
        if g.is_some_and(|g| folded.contains(&groups[g].key)) {
            continue;
        }
        if let Some(node) = node_of(ws, id) {
            entries.push(Entry::Tab(id.clone(), node.clone(), name_of(app, node), g));
        }
    }
    // Each tab as wide as its glyph, name and cross, at most 200; all narrower when they do not fit (labels keep theirs).
    let cross = space::XS + icon::SMALL;
    let width = |e: &Entry| match e {
        Entry::Label(g) => (space::M + draw::width(ui, &label_of(&groups[*g]), font).ceil() + 1.0 + space::M).min(160.0),
        Entry::Tab(_, _, name, _) => (space::M + icon::MENU + space::XS + draw::width(ui, name, font).ceil() + 1.0 + cross + space::M).min(200.0),
    };
    let labels: f32 = entries.iter().filter(|e| matches!(e, Entry::Label(_))).map(|e| width(e) + space::HAIR).sum();
    let natural: f32 = entries.iter().filter(|e| matches!(e, Entry::Tab(..))).map(|e| width(e) + space::HAIR).sum();
    let room = right - left - TAB - space::HAIR - labels;
    let k = if natural > room { (room / natural).max(0.0) } else { 1.0 };
    let mut out = vec![];
    // The line under each unfolded group: (group, from, to).
    let mut spans: Vec<(usize, f32, f32)> = vec![];
    for entry in entries {
        let w = match &entry {
            Entry::Label(_) => width(&entry),
            Entry::Tab(..) => (width(&entry) * k).max(48.0),
        };
        if left + w > right - TAB - space::HAIR + 0.5 {
            break; // ponytail: tabs past the row are not drawn (Ctrl+Tab still reaches them); a scroll when pages get that many
        }
        match entry {
            Entry::Label(g) => {
                let group = &groups[g];
                let rect = Rect::from_min_size(Pos2::new(left, strip.center().y - 10.0), Vec2::new(w, 20.0));
                let r = ui.interact(rect, Id::NULL.with(("simple-group", &group.key)), Sense::click()).on_hover_text(x.call("simple.groupHint", &[&group.name]));
                draw::fill(ui, rect, 10.0, if r.hovered() { group.colour.gamma_multiply(0.85) } else { group.colour });
                draw::text(ui, rect.center().x, rect.center().y - line / 2.0, line, &label_of(group), font, Color32::WHITE, Align2::CENTER_TOP, Some(w - 2.0 * space::M));
                if r.clicked() {
                    s.asked = Some(Act::Fold(group.key.clone()));
                }
                if !folded.contains(&group.key) {
                    spans.push((g, rect.left(), rect.right()));
                }
            }
            Entry::Tab(id, node, name, g) => {
                let tab = Rect::from_min_size(Pos2::new(left, strip.top() + pad), Vec2::new(w, TAB));
                let response = ui.interact(tab, Id::NULL.with(("simple-tab", &id)), Sense::click_and_drag()).on_hover_text(&name);
                let pane = shown.iter().position(|p| *p == id);
                let lifted = pane == Some(l.focus());
                let under = ui.rect_contains_pointer(tab);
                if lifted {
                    kit::shadow(ui, tab, TAB / 2.0, &kit::elevation::SEGMENT);
                    draw::fill(ui, tab, TAB / 2.0, t.bg);
                } else if pane.is_some() {
                    draw::fill(ui, tab, TAB / 2.0, t.bg_active);
                } else if under {
                    draw::fill(ui, tab, TAB / 2.0, t.bg_hover);
                }
                let gx = tab.left() + space::M;
                let glyph = glyph_of(app, &node);
                kit::glyph(app, ui, glyph, Pos2::new(gx, tab.center().y - icon::MENU / 2.0), icon::MENU, tint_of(&node, &t));
                let tx = gx + icon::MENU + space::XS;
                draw::text(ui, tx, tab.center().y - line / 2.0, line, &name, font, if pane.is_some() { t.fg } else { t.fg_muted }, Align2::LEFT_TOP,
                    Some((tab.right() - space::M - cross - tx).max(0.0)));
                // The cross: on the lifted tab and under the pointer, as a browser's.
                let close = Rect::from_center_size(Pos2::new(tab.right() - space::M - icon::SMALL / 2.0, tab.center().y), Vec2::splat(icon::SMALL + 4.0));
                let shut = (lifted || under).then(|| ui.interact(close, Id::NULL.with(("simple-tab-close", &id)), Sense::click()).on_hover_text(x.get("simple.closeTab")));
                if let Some(c) = &shut {
                    if c.hovered() {
                        draw::fill(ui, close, close.height() / 2.0, t.bg_hover);
                    }
                    kit::glyph(app, ui, "x", close.center() - Vec2::splat(icon::SMALL / 2.0), icon::SMALL, if c.hovered() { t.fg } else { t.fg_muted });
                }
                if let Some(span) = spans.last_mut().filter(|span| Some(span.0) == g) {
                    span.2 = tab.right();
                }
                if response.middle_clicked() || shut.is_some_and(|c| c.clicked()) {
                    s.asked = Some(Act::CloseTab(id.clone()));
                } else if response.drag_started() {
                    s.drag = Some(id.clone());
                } else if response.clicked() {
                    s.asked = Some(Act::Show(id.clone()));
                    keyboard_to(ui, &node);
                } else if response.secondary_clicked() && s.menu.is_none() {
                    let at = response.interact_pointer_pos().unwrap_or(tab.left_bottom());
                    let pane = pane.and_then(|i| panes.get(i).map(|r| (i, r.size())));
                    s.menu = Some((Menu::new(at), card_menu(app, ws, l, &node, pane)));
                }
                out.push((id, tab));
            }
        }
        left += w + space::HAIR;
    }
    for (g, from, to) in spans {
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(from + 4.0, strip.bottom() - 3.0), Pos2::new(to - 4.0, strip.bottom() - 1.5)), 0.75, groups[g].colour);
    }
    let plus = Rect::from_min_size(Pos2::new(left, strip.top() + pad), Vec2::splat(TAB));
    if kit::tool(app, ui, plus, Some("plus"), x.get("simple.newTab"), false, false).clicked() && s.menu.is_none() {
        s.menu = Some((Menu::new(Pos2::new(plus.left(), strip.bottom() + space::XS)), new_menu(app)));
    }
    out
}

/// A terminal shown by a press on its tab takes the keyboard, as a press on its screen gives it.
fn keyboard_to(ui: &egui::Ui, node: &Value) {
    if let Some(terminal) = node["content"]["terminal"]["id"].as_str() {
        ui.ctx().memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(terminal)));
    }
}

/// The dividers between the panes: dragged, they share the room again (each pane keeps its least); a double press
/// halves it. A short grip says they move; the whole line lights under the pointer. Answers whether one is held.
fn dividers_ui(s: &mut State, app: &App, ui: &egui::Ui, l: &mut Layout, dividers: &[Divider]) -> bool {
    let t = app.theme;
    let mut held = false;
    for d in dividers {
        let cursor = if d.row { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        let r = ui.interact(d.rect, Id::NULL.with(("simple-divider", l.page, d.split)), Sense::click_and_drag()).on_hover_cursor(cursor);
        if r.dragged() && let Some(p) = r.interact_pointer_pos() {
            l.resize(d.split, layout::drag(d, p));
            ui.ctx().set_cursor_icon(cursor);
            held = true;
            s.resized = true;
        } else if r.double_clicked() {
            l.resize(d.split, 0.5);
        }
        let (line, grip) = if d.row { (Vec2::new(2.0, d.rect.height()), Vec2::new(3.0, 28.0)) } else { (Vec2::new(d.rect.width(), 2.0), Vec2::new(28.0, 3.0)) };
        if r.hovered() || r.dragged() {
            ui.painter().rect_filled(Rect::from_center_size(d.rect.center(), line), 1.0, t.accent);
        } else {
            draw::fill(ui, Rect::from_center_size(d.rect.center(), grip), 1.5, t.fg_subtle);
        }
    }
    held
}

/// The tools of pane `i` at the right of its bar: Dividir à direita, Dividir para baixo, Fechar painel and, for a card,
/// its menu. Answers the left of their pill.
#[allow(clippy::too_many_arguments)]
fn pane_tools(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &Layout, i: usize, pane: Rect, node: Option<&Value>) -> f32 {
    let x = app.texts;
    let tools = [
        ("panel-right", with_keys(app, x.get("simple.splitRight"), "splitRight"), layout::room_to_cut(pane.size(), Side::Right), Act::Split(i, Side::Right)),
        ("panel-bottom", with_keys(app, x.get("simple.splitDown"), "splitDown"), layout::room_to_cut(pane.size(), Side::Bottom), Act::Split(i, Side::Bottom)),
        ("x", with_keys(app, x.get("simple.closePane"), "closePane"), l.panes().len() > 1, Act::Close(i)),
    ];
    let n = tools.len() + node.is_some() as usize;
    let w = 2.0 * space::S + n as f32 * TAB + (n - 1) as f32 * space::HAIR;
    let pill = Rect::from_min_max(Pos2::new(pane.right() - w, pane.top()), Pos2::new(pane.right(), pane.top() + PANE_BAR));
    draw::glass(ui, pill, &app.theme);
    let mut at = pill.left() + space::S;
    for (glyph, label, on, act) in tools {
        let rect = Rect::from_min_size(Pos2::new(at, pill.center().y - TAB / 2.0), Vec2::splat(TAB));
        at += TAB + space::HAIR;
        let mut faded = kit::faded(ui, !on);
        if kit::tool(app, &mut faded, rect, Some(glyph), &label, false, false).clicked() && on {
            s.asked = Some(act);
        }
    }
    if let Some(node) = node {
        let rect = Rect::from_min_size(Pos2::new(at, pill.center().y - TAB / 2.0), Vec2::splat(TAB));
        if kit::tool(app, ui, rect, Some("ellipsis"), x.get("simple.paneMenu"), false, false).clicked() && s.menu.is_none() {
            s.menu = Some((Menu::new(pill.left_bottom() + Vec2::new(0.0, space::XS)), card_menu(app, ws, l, node, Some((i, pane.size())))));
        }
    }
    pill.left()
}

/// Pane `i`: its bar (Conectar and the links as chips, the card's tool bar when it has the focus, the pane's tools) over
/// the card, whose header moves the pane.
#[allow(clippy::too_many_arguments)]
fn pane_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &Layout, i: usize, pane: Rect, node: &Value, pinned: f32, work: Rect, hint: Option<&str>) {
    let t = app.theme;
    let x = app.texts;
    let wid = ws["id"].as_str().unwrap_or_default();
    let id = node["id"].as_str().unwrap_or_default();
    let focused = i == l.focus();
    let many = l.panes().len() > 1;
    let bar = Rect::from_min_size(pane.min, Vec2::new(pane.width(), PANE_BAR));
    let mut r = Rect::from_min_max(Pos2::new(pane.left(), bar.bottom() + space::S), pane.max);
    if focused && kind_of(node) == "terminal" && pinned > 0.0 {
        r.max.y -= pinned;
    }

    // The card's header moves the pane: held under the card, whose own buttons there keep their presses.
    let head = Rect::from_min_size(r.min, Vec2::new(r.width(), crate::canvas::header_height(kind_of(node)) as f32));
    let grip = ui.interact(head, Id::NULL.with(("simple-pane-head", wid, id)), Sense::drag()).on_hover_cursor(CursorIcon::Grab);
    if grip.drag_started() && s.drag.is_none() {
        s.drag = Some(id.to_owned());
    }
    // The card, as the canvas draws it at 100%: its paper, then its kind's painter.
    app.canvas.paper(app, ui, node, r, 1.0, focused && many);
    if (focused && many) || hint == Some(id) {
        ui.painter().rect_stroke(r.expand(3.25), 9.25, Stroke::new(1.5, t.accent), StrokeKind::Middle);
    }
    let card = cards::Card { workspace_id: wid, node, rect: r, zoom: 1.0, selected: focused };
    cards::paint(app, ui, &card);
    if node["isRedacted"] == true && !matches!(kind_of(node), "band" | "textBlock") {
        // Desfocar: the content stays covered, as on the canvas; the eye uncovers it.
        let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + crate::canvas::header_height(kind_of(node)) as f32), r.max);
        let round = radius::NODE as u8;
        ui.painter().rect_filled(body, egui::CornerRadius { nw: 0, ne: 0, sw: round, se: round }, t.bg);
        kit::glyph(app, ui, "eye-off", body.center() - Vec2::splat(11.0), 22.0, t.fg_muted);
        if ui.interact(body, Id::NULL.with(("simple-redacted", wid, i)), Sense::click()).on_hover_text(x.get("menuUnblur")).clicked() {
            let _ = app.store.change("node.setFlags", wid, vec![node["id"].clone(), json!({ "isRedacted": false })]);
        }
    }

    let mut limit = pane_tools(s, app, ui, ws, l, i, pane, Some(node)) - space::S;

    // The focused card's own tool bar, the one the canvas shows under its tool bar for the selected card.
    let about = subject(ws, node).clone();
    let about_id = about["id"].as_str().unwrap_or_default().to_owned();
    let chips = chips_of(app, ws, &about_id);
    let (mut connect, mut compact) = (true, false);
    if focused {
        let mut list: Vec<cards::Link> = links(ws, &about_id).iter().map(|(id, n)| cards::Link { id: id.clone(), title: cards::title_of(n), glyph: glyph_of(app, n).to_owned() }).collect();
        // canvas: Own (owner report 52): its links to a group, a drawing or a region, by name.
        list.extend(crate::canvas::ends::far_ends(ws, &about_id).into_iter().map(|(id, e)| cards::Link { id, title: e.name, glyph: e.glyph.to_owned() }));
        // Its width as drawn last frame. It stands in the bar before the pane's tools when the chips keep their room
        // (without "Conectar", which the tool bar has, then as glyphs alone); else it floats over the foot of its card,
        // so that it never hides the links nor another pane's bar.
        let w = s.bar_width.get(id).copied().unwrap_or(0.0);
        let room = |connect, compact| limit - w - space::S >= pane.left() + chips_width(ui, x, &chips, connect, compact);
        let fit = [(true, false), (false, false), (false, true)].into_iter().find(|(connect, compact)| w == 0.0 || room(*connect, *compact));
        let top_centre = match fit {
            Some(how) => {
                (connect, compact) = how;
                Pos2::new(limit - w / 2.0, bar.top())
            }
            None => Pos2::new(pane.center().x.clamp(work.left() + w / 2.0, (work.right() - w / 2.0).max(work.left() + w / 2.0)), r.bottom() - PANE_BAR - space::S),
        };
        let mut slot = cards::Toolbar { top_centre, connecting: false, links: list, rect: None, asked: None };
        cards::toolbar(app, ui, &card, &mut slot);
        limit = slot.rect.filter(|r| r.top() < bar.bottom()).map_or(limit, |r| r.left() - space::S);
        s.bar_width.insert(id.to_owned(), slot.rect.map_or(0.0, |r| r.width()));
        s.bar_rect = slot.rect;
        match slot.asked {
            Some(cards::Ask::Connect) => {
                let mut items = targets(app, ws, &about);
                if items.is_empty() {
                    items.push(Item::not(x.get("simple.nothingToConnect")));
                }
                let at = ui.ctx().pointer_latest_pos().unwrap_or(bar.center());
                s.menu = Some((Menu::new(at), items));
            }
            Some(cards::Ask::Unlink(link)) => s.asked = Some(Act::Unlink(link)),
            Some(cards::Ask::Delete) => s.deleting = Some(about_id.clone()),
            None => {}
        }
    }
    chips_ui(s, app, ui, ws, i, pane, limit, &about, &chips, connect, compact);
}

/// A link of a pane's card: to a card (`card`), or to a group, a drawing or a region.
struct Chip {
    link: String,
    card: Option<String>,
    name: String,
    glyph: &'static str,
    tint: Color32,
}

fn chips_of(app: &App, ws: &Value, about: &str) -> Vec<Chip> {
    let t = app.theme;
    let mut chips: Vec<Chip> = links(ws, about).into_iter().map(|(link, n)| Chip {
        link, card: n["id"].as_str().map(str::to_owned), name: name_of(app, &n), glyph: glyph_of(app, &n), tint: tint_of(&n, &t),
    }).collect();
    chips.extend(crate::canvas::ends::far_ends(ws, about).into_iter().map(|(link, e)| Chip { link, card: None, name: e.name, glyph: e.glyph, tint: t.fg_muted }));
    chips
}

/// The width of "Conectar" (labelled while nothing is linked) and of a chip (its glyph, name and cross; the glyph alone
/// when `compact`).
fn connect_width(ui: &egui::Ui, x: crate::texts::Texts, empty: bool) -> f32 {
    if empty { space::M + icon::SMALL + space::XS + draw::width(ui, x.get("simple.connect"), type_::SMALL.0) + space::M } else { CHIP }
}

fn chip_width(ui: &egui::Ui, chip: &Chip, compact: bool) -> f32 {
    if compact { CHIP } else { (space::M + icon::SMALL + space::XS + draw::width(ui, &chip.name, type_::SMALL.0) + space::XS + icon::SMALL + space::S).min(170.0) }
}

fn chips_width(ui: &egui::Ui, x: crate::texts::Texts, chips: &[Chip], connect: bool, compact: bool) -> f32 {
    let connect = if connect { connect_width(ui, x, chips.is_empty()) + space::XS } else { 0.0 };
    connect + chips.iter().map(|c| chip_width(ui, c, compact) + space::XS).sum::<f32>()
}

/// The links of the pane's card at the left of its bar: "Conectar" (the cards and places it can be linked to; its glyph
/// alone once there are links; left out with `connect` false), then a chip per card or place linked: its glyph in its
/// colour and its name (the glyph alone when `compact`). A press on a chip shows the card beside this one, its cross
/// unlinks; under the pointer, the pane that shows the card is outlined.
#[allow(clippy::too_many_arguments)]
fn chips_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, i: usize, pane: Rect, limit: f32, about: &Value, chips: &[Chip], connect: bool, compact: bool) {
    let t = app.theme;
    let x = app.texts;
    let wid = ws["id"].as_str().unwrap_or_default();
    let (font, line) = type_::SMALL;
    let mid = pane.top() + PANE_BAR / 2.0;
    let mut cx = pane.left();

    let button = Rect::from_min_size(Pos2::new(cx, mid - CHIP / 2.0), Vec2::new(connect_width(ui, x, chips.is_empty()), CHIP));
    if connect && button.right() <= limit {
        let r = ui.interact(button, Id::NULL.with(("simple-connect", wid, i)), Sense::click()).on_hover_text(x.get("simple.connectTo"));
        draw::rounded(ui, button, CHIP / 2.0, if r.hovered() { t.bg_elevated } else { t.bg }, Stroke::new(1.0, t.border));
        if chips.is_empty() {
            kit::glyph(app, ui, "link", Pos2::new(button.left() + space::M, mid - icon::SMALL / 2.0), icon::SMALL, t.accent);
            draw::text(ui, button.left() + space::M + icon::SMALL + space::XS, mid - line / 2.0, line, x.get("simple.connect"), font, t.fg, Align2::LEFT_TOP, None);
        } else {
            kit::glyph(app, ui, "link", button.center() - Vec2::splat(icon::SMALL / 2.0), icon::SMALL, t.accent);
        }
        if r.clicked() && s.menu.is_none() {
            let mut items = targets(app, ws, about);
            if items.is_empty() {
                items.push(Item::not(x.get("simple.nothingToConnect")));
            }
            s.menu = Some((Menu::new(button.left_bottom() + Vec2::new(0.0, space::XS)), items));
        }
        cx = button.right() + space::XS;
    }

    let members = holders(ws);
    for (n, chip) in chips.iter().enumerate() {
        let w = chip_width(ui, chip, compact);
        let rest = format!("+{}", chips.len() - n);
        let rest_w = draw::width(ui, &rest, font) + 2.0 * space::M;
        let last = n + 1 == chips.len();
        if cx + w > limit - if last { 0.0 } else { rest_w + space::XS } {
            if cx + rest_w <= limit {
                let more = Rect::from_min_size(Pos2::new(cx, mid - CHIP / 2.0), Vec2::new(rest_w, CHIP));
                draw::rounded(ui, more, CHIP / 2.0, t.bg, Stroke::new(1.0, t.border));
                draw::text(ui, more.center().x, mid - line / 2.0, line, &rest, font, t.fg_muted, Align2::CENTER_TOP, None);
                let names: Vec<&str> = chips[n..].iter().map(|c| c.name.as_str()).collect();
                ui.interact(more, Id::NULL.with(("simple-chips-rest", wid, i)), Sense::hover()).on_hover_text(names.join("\n"));
            }
            break;
        }
        let rect = Rect::from_min_size(Pos2::new(cx, mid - CHIP / 2.0), Vec2::new(w, CHIP));
        let tip = if chip.card.is_some() { x.call("simple.show", &[&chip.name]) } else { chip.name.clone() };
        let body = ui.interact(rect, Id::NULL.with(("simple-chip", wid, i, &chip.link)), if chip.card.is_some() { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
        draw::rounded(ui, rect, CHIP / 2.0, if body.hovered() && chip.card.is_some() { t.bg_elevated } else { t.bg }, Stroke::new(1.0, t.border));
        if compact {
            kit::glyph(app, ui, chip.glyph, rect.center() - Vec2::splat(icon::SMALL / 2.0), icon::SMALL, chip.tint);
        } else {
            kit::glyph(app, ui, chip.glyph, Pos2::new(rect.left() + space::M, mid - icon::SMALL / 2.0), icon::SMALL, chip.tint);
        }
        let cross = Rect::from_center_size(Pos2::new(rect.right() - space::S - icon::SMALL / 2.0, mid), Vec2::splat(icon::SMALL + 4.0));
        let unlink = (!compact).then(|| ui.interact(cross, Id::NULL.with(("simple-unlink", wid, i, &chip.link)), Sense::click()).on_hover_text(x.call("simple.unlink", &[&chip.name])));
        if (body.hovered() || unlink.as_ref().is_some_and(|u| u.hovered())) && let Some(card) = &chip.card {
            s.hinted = Some(members.get(card).unwrap_or(card).clone());
        }
        cx = rect.right() + space::XS;
        let Some(unlink) = unlink else {
            if body.clicked() && let Some(card) = &chip.card {
                s.asked = Some(Act::Beside(i, card.clone(), layout::room_to_cut(pane.size(), Side::Right)));
            }
            continue;
        };
        let tx = rect.left() + space::M + icon::SMALL + space::XS;
        draw::text(ui, tx, mid - line / 2.0, line, &chip.name, font, t.fg, Align2::LEFT_TOP, Some(cross.left() - space::HAIR - tx));
        if unlink.hovered() {
            draw::fill(ui, cross, cross.height() / 2.0, t.bg_hover);
        }
        kit::glyph(app, ui, "x", cross.center() - Vec2::splat(icon::SMALL / 2.0), icon::SMALL, if unlink.hovered() { t.fg } else { t.fg_muted });
        if unlink.clicked() {
            s.asked = Some(Act::Unlink(chip.link.clone()));
        } else if body.clicked() && let Some(card) = &chip.card {
            s.asked = Some(Act::Beside(i, card.clone(), layout::room_to_cut(pane.size(), Side::Right)));
        }
    }
}

/// An empty pane (a split just made, or a page with nothing yet): the cards no pane of the page shows, each a press
/// away, and "Novo"; with no card in the workspace, how to make one.
fn empty_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &Layout, i: usize, pane: Rect) {
    let t = app.theme;
    let x = app.texts;
    pane_tools(s, app, ui, ws, l, i, pane, None);
    let r = Rect::from_min_max(Pos2::new(pane.left(), pane.top() + PANE_BAR + space::S), pane.max);
    draw::rounded(ui, r, radius::NODE, t.bg, Stroke::new(1.0, t.border));
    if i == l.focus() && l.panes().len() > 1 {
        ui.painter().rect_stroke(r.expand(3.25), 9.25, Stroke::new(1.5, t.accent), StrokeKind::Middle);
    }
    // The page's tabs no pane shows, then (own, BUGS #81) the cards of the other pages, which a press brings here.
    let shown = l.panes();
    let free: Vec<(Value, Option<String>)> = l.tabs().iter().filter(|id| !shown.contains(id)).filter_map(|id| node_of(ws, id).map(|n| (n.clone(), None)))
        .chain((0..l.pages.len()).filter(|j| *j != l.page).flat_map(|j| l.pages[j].tabs.iter().filter_map(move |id| node_of(ws, id).map(|n| (n.clone(), Some(j))))))
        .map(|(n, j)| (n, j.map(|j| x.call("simple.onPage", &[&page_name(app, l, j)])))).collect();
    let (title, hint) = match (free.is_empty() && l.tabs().is_empty(), free.is_empty()) {
        (true, _) => (x.get("simple.empty"), x.get("simple.emptyHint")),
        (false, true) => (x.get("simple.emptyPane"), x.get("simple.allShown")),
        _ => (x.get("simple.emptyPane"), x.get("simple.emptyPaneHint")),
    };
    let (title_font, title_line) = type_::TITLE;
    let (hint_font, hint_line) = type_::SMALL;
    let (row_font, row_line) = type_::UI_MEDIUM;
    let row_h = 28.0;
    let new = x.get("simple.new");
    let button = kit::button_size(ui, new, kit::Kind::Primary);
    let fixed = title_line + space::XS + hint_line + 2.0 * space::XL + button.y;
    let fit = ((r.height() - 2.0 * space::XL - fixed) / (row_h + space::HAIR)).floor().max(0.0) as usize;
    let rows = free.len().min(fit);
    let height = fixed + rows as f32 * (row_h + space::HAIR);
    let width = (r.width() - 2.0 * space::XL).min(300.0);
    let mut y = (r.center().y - height / 2.0).max(r.top() + space::XL);
    let c = r.center().x;
    draw::text(ui, c, y, title_line, title, title_font, t.fg, Align2::CENTER_TOP, Some(width));
    y += title_line + space::XS;
    draw::text(ui, c, y, hint_line, hint, hint_font, t.fg_muted, Align2::CENTER_TOP, Some(width));
    y += hint_line + space::XL;
    for (node, page) in &free[..rows] {
        let row = Rect::from_min_size(Pos2::new(c - width / 2.0, y), Vec2::new(width, row_h));
        y += row_h + space::HAIR;
        let card = node["id"].as_str().unwrap_or_default().to_owned();
        let name = name_of(app, node);
        let response = ui.interact(row, Id::NULL.with(("simple-pick", i, &card)), Sense::click()).on_hover_text(&name);
        draw::fill(ui, row, radius::MENU_ROW, if response.hovered() { t.bg_hover } else { Color32::TRANSPARENT });
        let glyph = glyph_of(app, node);
        kit::glyph(app, ui, glyph, Pos2::new(row.left() + space::M, row.center().y - icon::MENU / 2.0), icon::MENU, tint_of(node, &t));
        let tx = row.left() + space::M + icon::MENU + space::S;
        let mut end = row.right() - space::M;
        if let Some(page) = page {
            let (small, small_line) = type_::SMALL;
            end -= draw::text(ui, end, row.center().y - small_line / 2.0, small_line, page, small, t.fg_muted, Align2::RIGHT_TOP, Some(width / 2.0)) + space::S;
        }
        draw::text(ui, tx, row.center().y - row_line / 2.0, row_line, &name, row_font, t.fg, Align2::LEFT_TOP, Some(end - tx));
        if response.clicked() {
            s.asked = Some(Act::Put(card, i));
            keyboard_to(ui, node);
        }
    }
    y += space::XL - space::HAIR;
    let at = Rect::from_min_size(Pos2::new(c - button.x / 2.0, y), button);
    if kit::button(app, ui, Id::NULL.with(("simple-empty-new", i)), at, new, kit::Kind::Primary, true).clicked() && s.menu.is_none() {
        s.menu = Some((Menu::new(at.left_bottom() + Vec2::new(0.0, space::XS)), new_menu(app)));
    }
}

/// A card dragged by its tab or its pane's header: along the strip it moves its tab; on a pane it shows there, or
/// splits the pane at the edge it is held near (when the pane has room for two).
#[allow(clippy::too_many_arguments)]
fn drag_ui(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &mut Layout, tabs: &[(String, Rect)], order: &[String], strip: Rect, panes: &[Rect],
    pages: &[(usize, Rect)]) {
    let Some(id) = s.drag.clone() else { return };
    let t = app.theme;
    let Some(p) = ui.ctx().pointer_latest_pos() else { return };
    // Over everything: the place it would go and the card itself.
    let top = ui.new_child(egui::UiBuilder::new().layer_id(egui::LayerId::new(Order::Tooltip, Id::NULL.with("simple-drag"))));
    enum Drop {
        Strip(usize),
        Pane(usize, Option<Side>),
        Page(usize),
    }
    // Own (BUGS #81): onto another page's tab, the card goes to that page.
    let target = if let Some((j, r)) = pages.iter().find(|(j, r)| *j != l.page && r.contains(p)) {
        top.painter().rect(*r, TAB / 2.0, t.accent_soft, Stroke::new(1.5, t.accent), StrokeKind::Inside);
        Some(Drop::Page(*j))
    } else if strip.contains(p) {
        let gap = tabs.iter().filter(|(_, r)| r.center().x < p.x).count();
        let x = tabs.get(gap).map_or(tabs.last().map_or(strip.left(), |(_, r)| r.right() + 1.0), |(_, r)| r.left() - 1.0);
        top.painter().rect_filled(Rect::from_center_size(Pos2::new(x, strip.center().y), Vec2::new(2.0, TAB)), 1.0, t.accent);
        Some(Drop::Strip(gap))
    } else if let Some(i) = panes.iter().position(|r| r.contains(p)) {
        let (side, area) = match layout::zone(panes[i], p) {
            (Some(side), _) if !layout::room_to_cut(panes[i].size(), side) => (None, panes[i]),
            zone => zone,
        };
        top.painter().rect(area.shrink(2.0), radius::NODE, t.accent_soft, Stroke::new(1.5, t.accent), StrokeKind::Inside);
        Some(Drop::Pane(i, side))
    } else {
        None
    };
    // The card follows the pointer, as a tab.
    if let Some(node) = node_of(ws, &id) {
        let name = name_of(app, node);
        let (font, line) = type_::UI_MEDIUM;
        let w = (space::M + icon::MENU + space::XS + draw::width(&top, &name, font) + space::M).min(200.0);
        // Beside the pointer, below it: the place it would go stays in sight.
        let ghost = Rect::from_min_size(p + Vec2::new(12.0, 10.0), Vec2::new(w, TAB));
        kit::shadow(&top, ghost, TAB / 2.0, &kit::elevation::FLOATING);
        top.painter().rect(ghost, TAB / 2.0, t.bg, Stroke::new(1.0, t.border), StrokeKind::Inside);
        let glyph = glyph_of(app, node);
        kit::glyph(app, &top, glyph, Pos2::new(ghost.left() + space::M, ghost.center().y - icon::MENU / 2.0), icon::MENU, tint_of(node, &t));
        let tx = ghost.left() + space::M + icon::MENU + space::XS;
        draw::text(&top, tx, ghost.center().y - line / 2.0, line, &name, font, t.fg, Align2::LEFT_TOP, Some(ghost.right() - space::M - tx));
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    if ui.input(|i| i.pointer.any_down()) {
        return;
    }
    s.drag = None;
    match target {
        // The gap among the tabs drawn, as a place in the row (folded groups and all).
        Some(Drop::Strip(gap)) => l.move_tab(order, &id, tabs.get(gap).and_then(|(t, _)| order.iter().position(|o| o == t)).unwrap_or(order.len())),
        Some(Drop::Page(j)) => l.to_page(&id, j),
        Some(Drop::Pane(i, None)) => l.put(&id, i),
        Some(Drop::Pane(i, Some(side))) => l.split(i, side, &id),
        None => {}
    }
}

/// The menus, the canvas's forms, the files of Anexar and the question before deleting; then what was asked this frame.
fn boxes(s: &mut State, app: &mut App, ui: &mut egui::Ui, ws: &Value, l: &mut Layout, main: Rect) {
    let wid = ws["id"].as_str().unwrap_or_default().to_owned();
    let mut act = s.asked.take();
    if let Some((mut menu, items)) = s.menu.take() {
        match menu.show(app, ui, &items) {
            None => s.menu = Some((menu, items)),
            Some(Outcome::Closed) => {}
            Some(Outcome::Chosen(chosen)) => act = Some(chosen),
        }
    }
    if let Some(act) = act {
        apply(s, app, ui, ws, l, main, act);
    }
    if let Some(kind) = s.form {
        match cards::form(app, ui, kind) {
            Some(Some(fields)) => {
                s.form = None;
                crate::canvas::add_card(app, ws, main, kind, &fields, &[]);
                s.show_new = true;
            }
            Some(None) => s.form = None,
            None => {}
        }
    }
    if s.picking && let Some(answer) = app.store.answer("page.pickFiles") {
        s.picking = false;
        let paths: Vec<String> = answer.ok().and_then(|v| v.as_array().cloned()).into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        if !paths.is_empty() {
            crate::canvas::add_card(app, ws, main, "", &Value::Null, &paths);
            s.show_new = true;
        }
    }
    if let Some(id) = s.deleting.clone() {
        match crate::canvas::confirm_delete(app, ui, Id::NULL.with("simple-delete"), 1) {
            Some(true) => {
                s.deleting = None;
                let _ = app.store.change("node.deleteMany", &wid, vec![json!([id])]);
            }
            Some(false) => s.deleting = None,
            None => {}
        }
    }
}

fn apply(s: &mut State, app: &mut App, ui: &egui::Ui, ws: &Value, l: &mut Layout, main: Rect, act: Act) {
    let wid = ws["id"].as_str().unwrap_or_default().to_owned();
    match act {
        Act::New(kind) if cards::has_form(kind) => s.form = Some(kind),
        Act::New(kind) => {
            crate::canvas::add_card(app, ws, main, kind, &json!({}), &[]);
            s.show_new = true;
        }
        Act::Preset(p) => {
            let fields = json!({ "name": p["name"], "agentType": p["agentType"], "command": p["command"].as_str().unwrap_or_default(), "icon": p["icon"] });
            crate::canvas::add_card(app, ws, main, "terminal", &fields, &[]);
            s.show_new = true;
        }
        Act::Attach => {
            app.store.post("page.pickFiles", vec![]);
            s.picking = true;
        }
        // canvas: Own (owner report 52): from a terminal, to anything; own (BUGS #92): to a terminal, its link too (canvas/ends.rs).
        Act::Connect(a, b) => {
            let _ = crate::canvas::ends::connect(app, ws, &a, &b);
        }
        Act::Unlink(link) => {
            let _ = app.store.change("connection.delete", &wid, vec![json!(link)]);
        }
        Act::Canvas(id) => {
            l.on = false;
            if !id.is_empty() {
                app.canvas.reveal = Some(id);
            }
        }
        Act::Delete(id) => s.deleting = Some(id),
        Act::Split(i, side) => l.split(i, side, ""),
        Act::Close(i) => l.close(i),
        Act::Show(id) => {
            l.show(&id);
            if let Some(node) = node_of(ws, &id) {
                keyboard_to(ui, node);
            }
        }
        Act::Put(id, i) => l.put(&id, i),
        Act::Beside(i, id, room) => {
            // A member of a band or a stack shows in its holder; a band shows that member.
            // On another page, that page comes up (BUGS #81).
            let members = holders(ws);
            let card = members.get(&id).cloned().unwrap_or_else(|| id.clone());
            if !l.tabs().contains(&card) {
                l.reveal(&card);
            } else if l.panes().contains(&card) || !room {
                l.show(&card);
            } else {
                l.split(i, Side::Right, &card);
            }
            if card != id && node_of(ws, &card).is_some_and(|n| kind_of(n) == "band") {
                let _ = app.store.change("band.select", &wid, vec![json!(card), json!(id)]);
            }
        }
        Act::Page(i) => l.page = i.min(l.pages.len().saturating_sub(1)),
        Act::StepPage(forward) => l.step_page(forward),
        Act::NewPage => l.add_page(),
        // The field starts empty, the name as its placeholder: what is typed replaces it.
        Act::RenamePage(i) => s.renaming = Some((i, String::new())),
        Act::ClosePage(i) => {
            l.close_page(i);
            s.renaming = None;
        }
        // A tab closed, as Apagar: a terminal whose program still runs, and any other card, are asked about first with
        // the canvas's question; a terminal that ended goes at once.
        Act::CloseTab(id) => {
            let terminal = node_of(ws, &id).filter(|n| kind_of(n) == "terminal").map(|n| n["content"]["terminal"]["id"].as_str().unwrap_or_default().to_owned());
            let running = terminal.as_ref().is_some_and(|t| app.terminals.manager.as_ref().is_some_and(|m| m.is_running(t)));
            if terminal.is_some() && !running {
                let _ = app.store.change("node.deleteMany", &wid, vec![json!([id])]);
            } else {
                s.deleting = Some(id);
            }
        }
        Act::Fold(key) => l.fold(&key),
        Act::ToPage(id, page) => l.to_page(&id, page),
        // An extension's app: its card lands in the middle of the canvas's view, as from the canvas's Adicionar.
        Act::App(key) => {
            let z = ws["canvasZoom"].as_f64().unwrap_or(1.0).clamp(0.1, 8.0);
            let origin = |k: &str| ws["canvasOrigin"][k].as_f64().unwrap_or_default();
            let at = (origin("x") + main.width() as f64 / 2.0 / z, origin("y") + main.height() as f64 / 2.0 / z);
            crate::extensions::open_at(app, &key, at);
            s.show_new = true;
        }
    }
}
