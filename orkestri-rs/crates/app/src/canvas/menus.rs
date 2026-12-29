// The menus of Canvas.jsx: of the canvas, of a card (`cardItems`), of a selection of cards (`selectionItems`), of a group
// and of a floor, with their rows, glyphs and rules as on the reference, and what each row does.
// ponytail: the rows the page shows only once a card says it answers them (orkBandEdit, orkFloorStatusBox,
// orkFloorBoxes) are drawn unavailable, as the page does without them.
use super::{Canvas, Frame, MenuOf, Scene, Step, align, id_of, kind_of, num, snap};
use crate::App;
use crate::menu::{Item, Outcome};
use eframe::egui;
use serde_json::{Value, json};

#[derive(Clone)]
pub enum Act {
    /// A change of the workspace through the store, and a call that is not one.
    Change(&'static str, Vec<Value>),
    Call(&'static str, Vec<Value>),
    /// A window event for the module that answers it (`Canvas::asks`).
    Tell(&'static str, Value),
    Ask(&'static str, (f64, f64)),
    Preset(Value, (f64, f64)),
    Paste((f64, f64)),
    Copy(String),
    CopyContent(String),
    Delete(Vec<String>),
    ClearChat(String),
    Regroup(&'static str, Vec<Value>),
    Group(Vec<String>),
    Name(String, String),
    Align(&'static str),
    Arrange,
    LockAll(Vec<String>, bool),
    BandUnload(Vec<String>),
    Unselect(Box<Act>),
    /// Own (owner request 2026-11-19, BUGS #64): an extension's app (`<extension>/<app>`), its card made at the point.
    App(String, (f64, f64)),
    /// Own (owner request 2026-11-30, BUGS #423): the chosen cards go to a new workspace, shown at once.
    MoveToWorkspace(Vec<String>, Option<String>),
}

/// The kinds of card that have a menu (the others have no observed menu and get none).
pub fn has_card_menu(kind: &str) -> bool {
    matches!(kind, "stickyNote" | "terminal" | "file" | "fileTree" | "portal" | "noteStack" | "band")
}

/// The pairs of a text that is a list ([value, label]): noteColors, groupColors, portalReadouts, portalScopes.
pub(super) fn pairs(app: &App, key: &str) -> Vec<(String, String)> {
    static ALL: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| serde_json::from_str(include_str!("../texts.json")).unwrap_or_default());
    all[if app.texts.english { "en" } else { "pt" }][key].as_array().into_iter().flatten()
        .map(|p| (p[0].as_str().unwrap_or_default().to_owned(), p[1].as_str().unwrap_or_default().to_owned())).collect()
}

/// The glyph of each row of a card menu, by what the row says (run vela-uat-u75).
fn row_glyph(app: &App, label: &str) -> Option<&'static str> {
    let x = app.texts;
    [("menuCopy", "copy"), ("menuCopyContent", "copy"), ("menuCopyItem", "copy"), ("paste", "clipboard-paste"), ("menuSelectAll", "text-select"), ("menuRename", "pencil"),
        ("menuEdit", "sliders-horizontal"), ("menuBlur", "eye-off"), ("menuUnblur", "eye-off"), ("menuReload", "rotate-cw"), ("menuUnload", "moon"), ("menuDefaults", "settings-2"),
        ("menuDuplicate", "copy-plus"), ("menuLock", "square-dashed"), ("menuUnlock", "square-dashed"), ("menuErase", "trash-2"), ("menuLockContent", "lock-keyhole"), ("menuUnlockContent", "lock-keyhole"),
        ("menuShowInFolder", "folder-open"), ("menuMoveFile", "file-output"), ("menuColor", "palette"), ("menuOpenFile", "square-arrow-out-up-right"), ("menuOpenInBrowser", "globe"),
        ("menuStorage", "database"), ("menuHideBar", "panel-top-close"), ("menuShowBar", "panel-top-close")]
        .into_iter().find(|(k, _)| x.get(k) == label).map(|(_, g)| g)
}

fn with_glyphs(app: &App, items: Vec<Item<Act>>) -> Vec<Item<Act>> {
    items.into_iter().map(|mut i| {
        if !i.separator && i.icon.is_none() {
            i.icon = row_glyph(app, &i.label);
        }
        i
    }).collect()
}

/// The Partituras row: Criar Nova… and Atualizar Existente… for the cards the menu is about, a rule, Abrir Partituras.
fn score_row(app: &App, ws: &str, ids: &[String]) -> Item<Act> {
    let x = app.texts;
    let detail = json!({ "workspaceId": ws, "ids": ids });
    Item::sub(x.get("partituras"), vec![
        Item::row(x.get("scoreNew"), Act::Tell("ork-partitura-new", detail.clone())).disabled(ids.is_empty()),
        Item::row(x.get("scoreUpdate"), Act::Tell("ork-partitura-update", detail)).disabled(ids.is_empty()),
        Item::separator(),
        Item::row(x.get("scoreOpen"), Act::Tell("ork-partituras-toggle", Value::Null)),
    ]).icon("book-open")
}

/// What a floor box needs to know of a floor (`tellFloors`).
pub fn floor_detail(ws: &str, floor: &Value) -> Value {
    let mut d = json!({ "workspaceId": ws, "floorId": floor["id"], "name": floor["name"], "cards": floor["cards"] });
    if floor["isolation"].is_object() {
        d["isolation"] = floor["isolation"].clone();
    }
    d
}

fn card_items(c: &Canvas, app: &App, scene: &Scene, node: &Value) -> Option<Vec<Item<Act>>> {
    let x = app.texts;
    let ws = scene.id.as_str();
    let kind = kind_of(node);
    let id = id_of(node);
    let f = &node["content"][kind];
    let patch = |values: Value| Act::Change("node.patch", vec![json!(id), json!({ "content": { "kind": kind, "patch": values } })]);
    // Bloquear and Desfocar are marks of the card itself (isLocked, isRedacted); each then offers its undoing.
    let flag = |name: &str, on: &str, off: &str| {
        let set = node[name] == true;
        Item::row(x.get(if set { off } else { on }), Act::Change("node.setFlags", vec![json!(id), json!({ name: !set })]))
    };
    let blur = flag("isRedacted", "menuBlur", "menuUnblur");
    let copy_item = Item::row(x.get("menuCopyItem"), Act::Copy(id.clone()));
    let duplicate = Item::row(x.get("menuDuplicate"), Act::Change("node.duplicate", vec![json!(id), Value::Null]));
    let frame = c.frame_of(scene.nodes(), &scene.members, node);
    let use_size = |key: &str| Item::row(x.get("menuUseSize"), Act::Call("preferences.set", vec![json!({ key: { "width": num(frame.width), "height": num(frame.height) } })]));
    let tell = |event: &'static str| Act::Tell(event, json!(id));
    let mut tail = vec![Item::separator()];
    if node["groupId"].is_string() {
        tail.push(Item::row(x.get("menuUngroup"), Act::Regroup("group.dissolve", vec![json!([id])])).icon("ungroup"));
        tail.push(Item::separator());
    }
    tail.extend([flag("isLocked", "menuLock", "menuUnlock"), Item::separator(), Item::row(x.get("menuErase"), Act::Delete(vec![id.clone()])), Item::separator(), score_row(app, ws, std::slice::from_ref(&id))]);
    let tail_rest = || tail.iter().skip(1).map(clone_item).collect::<Vec<_>>();
    let mut out = match kind {
        "stickyNote" => {
            let locked = f["isContentLocked"] == true;
            let external = f["storageMode"]["kind"] == "external";
            let colors = pairs(app, "noteColors").into_iter().map(|(color, label)| Item::row(label, patch(json!({ "color": color, "customColor": null })))).collect();
            let defaults = vec![use_size("defaultNoteSize"), Item::row(x.get("menuUseColor"), Act::Call("preferences.set", vec![json!({ "defaultStickyNoteColor": f["color"].as_str().unwrap_or("yellow") })])).disabled(f["customColor"].is_string()), Item::not(x.get("menuUseFont"))];
            vec![
                Item::row(x.get("menuRename"), tell("ork-note-rename")),
                Item::row(x.get(if locked { "menuUnlockContent" } else { "menuLockContent" }), patch(json!({ "isContentLocked": !locked }))),
                blur,
                Item::separator(),
                Item::row(x.get("menuCopyContent"), Act::CopyContent(id.clone())),
                Item::row(x.get("menuShowInFolder"), Act::Call("note.reveal", vec![json!(ws), json!(id)])),
                if external { Item::row(x.get("menuSaveInApp"), Act::Change("note.saveInApp", vec![json!(id)])) } else { Item::row(x.get("menuMoveFile"), Act::Change("note.moveFile", vec![json!(id)])) },
                copy_item,
                duplicate,
                Item::sub(x.get("menuColor"), colors),
                Item::sub(x.get("menuDefaults"), defaults),
            ].into_iter().chain(tail).collect()
        }
        "terminal" => {
            let tid = f["id"].clone();
            // Own (owner request 2026-12-23, BUGS #653): on an agent's panel (a mod) the size is the mods' own, not every terminal's.
            let size = if f["modHidden"] != true && crate::cards::terminal::panel_of(app, ws, f).is_object() {
                Item::row(crate::cards::tools::pick(app, "Usar Este Tamanho nos Mods", "Use This Size for Mods"), Act::Call("preferences.set", vec![json!({ "defaultModSize": { "width": num(frame.width), "height": num(frame.height) } })]))
            } else {
                use_size("defaultTerminalSize")
            };
            let mut v = vec![
                Item::row(x.get("menuCopy"), tell("ork-terminal-copy")),
                Item::row(x.get("paste"), tell("ork-terminal-paste")),
                Item::row(x.get("menuSelectAll"), tell("ork-terminal-select-all")),
                Item::separator(),
                Item::row(x.get("menuRename"), tell("ork-terminal-rename")),
                Item::row(x.get("menuEdit"), tell("ork-terminal-edit")),
                // Own (owner request 2026-11-20, BUGS #118): the picture, animation or video behind its text.
                Item::row(x.get("backdrop.menu"), Act::Tell("ork-backdrop", json!({ "node": id }))).icon("image"),
                Item::not(x.get("menuMonitor")),
                // Own (owner request 2026-12-28, BUGS #669): automatic, it opens terminals on its own; manual, it asks first.
                if f["isManager"] == true { Item::row(crate::cards::tools::pick(app, "Passar para o Modo Manual", "Switch to Manual Mode"), patch(json!({ "isManager": false }))).icon("crown") }
                    else { Item::row(crate::cards::tools::pick(app, "Passar para o Modo Automático", "Switch to Automatic Mode"), patch(json!({ "isManager": true }))).icon("crown") },
                Item::separator(),
                blur,
                Item::row(x.get("menuReload"), Act::Change("terminal.reload", vec![tid.clone()])),
                Item::row(x.get("menuUnload"), Act::Change("terminal.unload", vec![tid.clone()])).disabled(f["isUnloaded"] == true),
                // As measured (run vela-chat): the whole chat of the terminal is cleared from its menu, and it asks first.
                Item::row(x.get("menuClearChat"), Act::ClearChat(tid.as_str().unwrap_or_default().to_owned())),
                Item::sub(x.get("menuDefaults"), vec![size, Item::not(x.get("menuUseFont")), Item::not(x.get("menuUseTheme"))]),
                Item::separator(),
                copy_item,
                duplicate,
            ];
            v.extend(tail_rest());
            v
        }
        "file" => [
            Item::row(x.get("menuOpenFile"), Act::Call("file.openAttachment", vec![json!(ws), json!(id)])),
            Item::row(x.get("menuShowInFolder"), Act::Call("file.revealAttachment", vec![json!(ws), json!(id)])),
            Item::not(x.get("menuCopy")), Item::not(x.get("menuCopyItem")), Item::not(x.get("menuDuplicate")),
        ].into_iter().chain(tail).collect(),
        "fileTree" => {
            let root = f["rootPath"].as_str().filter(|r| !r.is_empty()).or(scene.ws["workingDirectory"].as_str().filter(|r| !r.is_empty()));
            let mut v = vec![
                Item::row(x.get("menuShowInFolder"), Act::Call("file.reveal", vec![json!(ws), json!(root)])).disabled(root.is_none()),
                Item::not(x.get("menuCopyItem")), Item::not(x.get("menuDuplicate")),
            ];
            v.extend(tail_rest());
            v
        }
        "portal" => {
            let hidden = f["chromeHidden"] == true;
            let scope = f["storageScope"].as_str().unwrap_or("global");
            // Own (owner item 128): Armazenamento is the portal's login, its rows say whose it is; the last one makes every
            // portal of the workspace share the workspace's login (one sign-in for all of them).
            let mut scopes: Vec<Item<Act>> = ["isolated", "workspace", "global"].into_iter().map(|value| {
                let row = Item::row(x.get(&format!("portal.scope.{value}")), patch(json!({ "storageScope": value })));
                if scope == value { row.icon("check") } else { row }
            }).collect();
            let alone = scene.nodes().iter().any(|n| kind_of(n) == "portal" && n["content"]["portal"]["storageScope"] != "workspace");
            scopes.extend([Item::separator(), Item::row(x.get("portal.shareAll"), Act::Tell("ork-portal-share-all", Value::Null)).icon("users").disabled(!alone)]);
            let (unloaded, muted) = (f["isUnloaded"] == true, f["isMuted"] == true);
            let readout = app.store.state.preferences["portalSizeReadout"].as_str().unwrap_or("onResize").to_owned();
            let readouts = pairs(app, "portalReadouts").into_iter().map(|(value, label)| {
                let row = Item::row(label, Act::Call("preferences.set", vec![json!({ "portalSizeReadout": value })]));
                if readout == value { row.icon("check") } else { row }
            }).collect();
            let mut v = vec![
                Item::row(x.get("menuRename"), tell("ork-portal-rename")), Item::row(x.get("menuEdit"), tell("ork-portal-edit")),
                Item::row(x.get(if hidden { "menuShowBar" } else { "menuHideBar" }), patch(json!({ "chromeHidden": !hidden }))),
                // Own (BUGS #188): kept open while another workspace is shown (else closed and loaded again on return).
                { let kept = f["keepInBackground"] == true; let row = Item::row(x.get("menuKeepInBackground"), patch(json!({ "keepInBackground": !kept }))); row.icon(if kept { "check" } else { "layers" }) },
                Item::sub(x.get("menuShowSize"), readouts),
                // ponytail: the screenshot needs the page's own id, which the card does not hand out yet.
                Item::not(x.get("menuCopyShot")),
                if unloaded { Item::row(x.get("menuReload"), patch(json!({ "isUnloaded": false, "status": "idle" }))) } else { Item::row(x.get("menuReload"), tell("ork-portal-reload")) },
                Item::row(x.get("menuUnload"), patch(json!({ "isUnloaded": true, "status": "idle" }))).disabled(unloaded),
                Item::row(x.get(if muted { "menuUnmute" } else { "menuMute" }), patch(json!({ "isMuted": !muted }))).icon(if muted { "volume-2" } else { "volume-x" }).disabled(unloaded),
                Item::row(x.get("menuOpenInBrowser"), Act::Call("portal.openInBrowser", vec![json!(ws), json!(id)])),
                Item::sub(x.get("portal.login"), scopes).icon("lock"),
                Item::row(x.get("portal.forget"), tell("ork-portal-forget")).icon("rotate-ccw").disabled(crate::webview::contents_id(&id).is_none()),
                Item::sub(x.get("menuDefaults"), vec![use_size("defaultPortalSize")]),
                Item::separator(),
                copy_item,
                duplicate,
            ];
            v.extend(tail_rest());
            v
        }
        "noteStack" => [Item::row(x.get("stackRename"), tell("ork-note-stack-rename")), Item::row(x.get("stackUnstack"), Act::Change("noteStack.unstack", vec![json!(id)])).icon("layers")]
            .into_iter().chain(tail).collect(),
        "band" => {
            let members: Vec<&Value> = f["memberNodeIds"].as_array().into_iter().flatten().filter_map(|m| scene.node(m.as_str().unwrap_or_default())).map(|n| &n["content"]["terminal"]).collect();
            let loaded: Vec<String> = members.iter().filter(|t| t["isUnloaded"] != true).filter_map(|t| t["id"].as_str().map(str::to_owned)).collect();
            vec![
                Item::row(x.get("bandEdit"), tell("ork-band-edit")),
                Item::row(x.get("bandUnload"), Act::BandUnload(loaded.clone())).disabled(loaded.is_empty()),
                Item::row(x.get("bandDissolve"), Act::Change("band.dissolve", vec![json!(id)])),
            ]
        }
        _ => return None,
    };
    out = with_glyphs(app, out);
    Some(out)
}

fn clone_item(i: &Item<Act>) -> Item<Act> {
    Item { label: i.label.clone(), icon: i.icon, value: i.value.clone(), items: i.items.iter().map(clone_item).collect(), disabled: i.disabled, unavailable: i.unavailable, danger: i.danger, separator: i.separator }
}

/// The Fichário row of a selection (its text key): two or more loose notes become one stack; a stack with loose notes,
/// or several stacks, are joined. Only notes and stacks may be selected for it.
pub(super) fn stack_row(kinds: &[&str]) -> Option<&'static str> {
    let piles = kinds.iter().filter(|k| **k == "noteStack").count();
    let loose = kinds.iter().filter(|k| **k == "stickyNote").count();
    match (piles + loose == kinds.len(), piles, loose) {
        (false, _, _) => None,
        (true, 0, 2..) => Some("stackMake"),
        (true, 1, 1..) | (true, 2.., _) => Some("stackAdd"),
        _ => None,
    }
}

/// The menu of several selected cards: Alinhar, Organizar, Grupo (and Desagrupar), Criar Banda for terminals, then what
/// applies to them all.
fn selection_items(c: &Canvas, app: &App, scene: &Scene, node: &Value) -> Vec<Item<Act>> {
    let x = app.texts;
    let chosen: Vec<&Value> = c.selected.iter().filter_map(|id| scene.node(id)).collect();
    let free = chosen.iter().filter(|n| n["isLocked"] != true).count();
    let ids: Vec<String> = chosen.iter().map(|n| id_of(n)).collect();
    let align = |how: &'static str, label: &str, icon: &'static str| Item::row(x.get(label), Act::Align(how)).icon(icon).disabled(how.starts_with("spread") && free < 3);
    let every_locked = chosen.iter().all(|n| n["isLocked"] == true);
    let mut v = vec![
        Item::sub(x.get("menuAlign"), vec![
            align("left", "alignLeft", "align-start-vertical"), align("centreX", "alignCentreX", "align-center-vertical"), align("right", "alignRight", "align-end-vertical"), Item::separator(),
            align("top", "alignTop", "align-start-horizontal"), align("centreY", "alignCentreY", "align-center-horizontal"), align("bottom", "alignBottom", "align-end-horizontal"), Item::separator(),
            align("spreadX", "spreadX", "align-horizontal-distribute-center"), align("spreadY", "spreadY", "align-vertical-distribute-center"),
        ]).icon("align-start-vertical"),
        Item::row(x.get("menuArrange"), Act::Arrange).icon("layout-grid").disabled(free < 2),
        Item::row(x.get("menuGroup"), Act::Group(ids.clone())).icon("group"),
    ];
    if chosen.iter().any(|n| n["groupId"].is_string()) {
        v.push(Item::row(x.get("menuUngroup"), Act::Regroup("group.dissolve", vec![json!(ids)])).icon("ungroup"));
    }
    if let Some(label) = stack_row(&chosen.iter().map(|n| kind_of(n)).collect::<Vec<_>>()) {
        v.push(Item::row(x.get(label), Act::Unselect(Box::new(Act::Change("noteStack.create", vec![json!(ids)])))).icon("notebook-tabs"));
    }
    let bandable = chosen.len() >= 2 && chosen.len() == c.selected.len() && chosen.iter().all(|n| kind_of(n) == "terminal" && !scene.members.contains_key(n["id"].as_str().unwrap_or_default()));
    if bandable {
        v.push(Item::row(x.get("bandCreate"), Act::Unselect(Box::new(Act::Change("band.create", vec![json!(ids)])))).icon("users"));
    }
    // Own (owner request 2026-12-01, BUGS #454): to a workspace there is, or a new one.
    let mut to = vec![Item::row(x.get("newWorkspaceRow"), Act::Unselect(Box::new(Act::MoveToWorkspace(ids.clone(), None)))).icon("plus")];
    let others: Vec<(String, String)> = app.store.state.workspaces.iter().filter(|w| w["id"] != scene.id.as_str() && w["readOnly"] != true)
        .map(|w| (w["id"].as_str().unwrap_or_default().to_owned(), w["name"].as_str().unwrap_or_default().to_owned())).collect();
    if !others.is_empty() {
        to.push(Item::separator());
    }
    to.extend(others.into_iter().map(|(id, name)| Item::row(&name, Act::Unselect(Box::new(Act::MoveToWorkspace(ids.clone(), Some(id)))))));
    v.push(Item::sub(x.get("menuMoveToWorkspace"), to).icon("square-arrow-out-up-right"));
    v.push(Item::separator());
    for item in card_items(c, app, scene, node).unwrap_or_default() {
        v.push(if item.label == x.get("menuErase") {
            Item { value: Some(Act::Delete(ids.clone())), ..item }
        } else if item.label == x.get("partituras") {
            score_row(app, &scene.id, &ids)
        } else if item.label == x.get("menuLock") || item.label == x.get("menuUnlock") {
            Item::row(x.get(if every_locked { "menuUnlock" } else { "menuLock" }), Act::LockAll(ids.clone(), !every_locked)).icon("square-dashed")
        } else {
            item
        });
    }
    v
}

fn canvas_items(app: &App, scene: &Scene, selected: &[String], at: (f64, f64), copied: Option<&String>) -> Vec<Item<Act>> {
    let x = app.texts;
    // What "Adicionar" offers, as the owner's picture of the original shows it; Terminal opens "Novo Terminal…" and a
    // row per agent preset of the person.
    let presets: Vec<Value> = app.store.state.preferences["agentPresets"].as_array().into_iter().flatten()
        .filter(|p| p["isActive"] != false && p["name"].as_str().is_some_and(|n| !n.is_empty())).cloned().collect();
    let mut terminal = vec![Item::row(x.get("menuNewTerminal"), Act::Ask("terminal", at)).icon("terminal-window")];
    if !presets.is_empty() {
        terminal.push(Item::separator());
    }
    terminal.extend(presets.into_iter().map(|p| Item::row(p["name"].as_str().unwrap_or_default().to_owned(), Act::Preset(p.clone(), at)).icon(crate::cards::terminal::brand_of(&p).unwrap_or("terminal-window"))));
    // Own (owner request 2026-11-20, BUGS #97): the terminals of the extensions beside the native one, each its glyph.
    let terminals = crate::extensions::usable(app, true);
    if !terminals.is_empty() {
        terminal.push(Item::separator());
    }
    terminal.extend(terminals.into_iter().map(|(key, name, glyph)| Item::row(name, Act::App(key, at)).icon(glyph)));
    let mut add = vec![
        Item::sub(x.get("menuTerminals"), terminal).icon("terminal-window"),
        Item::row(x.get("menuNote"), Act::Ask("stickyNote", at)).icon("scroll"),
        Item::row(x.get("fileTree"), Act::Ask("fileTree", at)).icon("folder-tree"),
        Item::row(x.get("portal"), Act::Ask("portal", at)).icon("globe"),
        Item::row(x.get("text"), Act::Ask("textBlock", at)).icon("type"),
        // Own (owner request 2026-11-19, BUGS #75): a Jupyter cell (BUGS #565: a .ipynb is imported from the store's Jupyter entry).
        Item::row(x.get("notebook.add"), Act::Ask("notebookCell", at)).icon("notebook-tabs"),
        // Own (owner request 2026-11-26): the Docker card, while orkestri.docker unlocks it.
        Item::row(x.get("modules.docker").to_owned(), Act::Ask("docker", at)).icon("box"),
        Item::row(x.get("modules.ssh"), Act::Ask("ssh", at)).icon("server"), // Own (owner verdict 2026-11-26): a remote computer
    ];
    // Own (owner request 2026-11-27, BUGS #370): music, while orkestri.music unlocks it.
    if crate::music::on(app) {
        // Own (BUGS #377): the music card (Spotify or YouTube Music inside it).
        add.push(Item::row(if x.english { "Music" } else { "Música" }.to_owned(), Act::Ask("music", at)).icon("music"));
    }
    // Own (owner request 2026-11-25, BUGS #237): the module cards of the tool bar, here too (Checklist one click away).
    let card = |k: &'static str| Item::row(x.get(&format!("modules.{k}")).to_owned(), Act::Ask(k, at)).icon(super::paint::group_glyph(k));
    let on = |ks: &[&'static str]| ks.iter().copied().filter(|k| app.modules.kind_on(k)).map(card).collect::<Vec<_>>();
    let (lists, code) = (on(&["checklist", "tasks", "calendar"]), on(&["git", "apiClient", "device", "bot", "appWindow"]));
    if !lists.is_empty() || !code.is_empty() {
        add.push(Item::separator());
    }
    add.extend(lists);
    // Own (owner request 2026-11-29, BUGS #398): an Uptime Kuma status page read from outside.
    // Own (BUGS #403): while orkestri.uptime unlocks it.
    if crate::extensions::unlocks(app, "uptime") {
        add.push(Item::row("Uptime".to_owned(), Act::Ask("uptime", at)).icon("radio-tower"));
    }
    if !code.is_empty() {
        add.push(Item::sub(x.get("modules.code"), code).icon("code-xml"));
    }
    for k in ["imageFlow", "design", "sketch"].into_iter().filter(|k| app.modules.kind_on(k)) {
        add.push(Item::row(x.get(&format!("modules.{k}")).to_owned(), Act::Ask(k, at)).icon(match k { "imageFlow" => "image", "sketch" => "shapes", _ => "pencil-ruler" }));
    }
    // Own (owner request 2026-11-20, BUGS #110): the blocks of a service (n8n's nodes): Buscar bloco…, the common ones,
    // then each category (its first ones, Mais… opening the palette).
    if app.modules.kind_on("serviceBlock") && let Some((name, list)) = crate::blocks::menu_rows(app) {
        let block = |e: &Value| Item::row(e["name"].as_str().unwrap_or_default().to_owned(), Act::Tell("ork-block-new", json!({ "entry": e, "at": [at.0, at.1] }))).icon("zap");
        let mut rows = vec![Item::row(x.get("blocks.search"), Act::Tell("ork-block-palette", json!([at.0, at.1]))).icon("search")];
        if list.is_empty() {
            rows.push(Item::not(x.get("blocks.loading")));
        }
        let common: Vec<&Value> = crate::blocks::COMMON.iter().filter_map(|c| list.iter().find(|e| e["type"] == *c)).collect();
        if !common.is_empty() {
            rows.push(Item::separator());
            rows.extend(common.into_iter().map(block));
        }
        let mut categories: Vec<String> = list.iter().filter_map(|e| e["category"].as_str().map(|c| c.trim().to_owned())).collect();
        categories.sort();
        categories.dedup();
        if !categories.is_empty() {
            rows.push(Item::separator());
        }
        for c in categories {
            let mut sub: Vec<Item<Act>> = list.iter().filter(|e| e["category"].as_str().is_some_and(|k| k.trim() == c)).take(20).map(block).collect();
            sub.push(Item::separator());
            sub.push(Item::row(x.get("blocks.more"), Act::Tell("ork-block-palette", json!([at.0, at.1]))).icon("search"));
            rows.push(Item::sub(c, sub));
        }
        add.push(Item::separator());
        add.push(Item::sub(x.call("blocks.group", &[&name]), rows).icon("zap"));
    }
    // Own (owner request 2026-11-19, BUGS #64): what the installed, enabled extensions add, after a rule.
    let apps = crate::extensions::usable(app, false);
    if !apps.is_empty() {
        add.push(Item::separator());
    }
    // Own (owner request 2026-11-29, BUGS #403: "muitas extensões, a barra fica enorme"): past five, in one submenu.
    let rows: Vec<Item<Act>> = apps.into_iter().map(|(key, name, glyph)| Item::row(name, Act::App(key, at)).icon(glyph)).collect();
    if rows.len() > 5 {
        add.push(Item::sub(if x.english { "Extensions" } else { "Extensões" }, rows).icon("box"));
    } else {
        add.extend(rows);
    }
    vec![
        Item::sub(x.get("add"), add).icon("plus"),
        Item::separator(),
        // Colar puts a second card of the one taken with Copiar Elemento where the menu was opened.
        Item::row(x.get("paste"), Act::Paste(at)).icon("clipboard-paste").disabled(copied.is_none_or(|id| scene.node(id).is_none())),
        Item::separator(),
        // Own (owner request 2026-11-20, BUGS #118): the picture, animation or video behind this workspace's grid.
        Item::row(x.get("backdrop.canvasMenu"), Act::Tell("ork-backdrop", json!({}))).icon("image"),
        Item::separator(),
        score_row(app, &scene.id, selected),
    ]
}

fn group_items(app: &App, scene: &Scene, group: &Value, ids: &[String]) -> Vec<Item<Act>> {
    let x = app.texts;
    let gid = group["id"].clone();
    let hex = group["colorHex"].as_str();
    let mut colors = vec![{
        let row = Item::row(x.get("groupNeutral"), Act::Regroup("group.update", vec![gid.clone(), json!({ "colorHex": null })]));
        if hex.is_none() { row.icon("check") } else { row }
    }];
    colors.extend(pairs(app, "groupColors").into_iter().map(|(color, label)| {
        let row = Item::row(label, Act::Regroup("group.update", vec![gid.clone(), json!({ "colorHex": color })]));
        if hex == Some(color.as_str()) { row.icon("check") } else { row }
    }));
    vec![
        Item::row(x.get("menuRename"), Act::Name(gid.as_str().unwrap_or_default().to_owned(), group["name"].as_str().unwrap_or_default().to_owned())).icon("pencil"),
        Item::sub(x.get("menuColor"), colors).icon("palette"),
        Item::separator(),
        score_row(app, &scene.id, ids),
        Item::separator(),
        Item::row(x.get("menuUngroup"), Act::Regroup("group.dissolve", vec![json!(ids)])).icon("ungroup").danger(),
    ]
}

fn floor_items(app: &App, scene: &Scene, floor: &Value) -> Vec<Item<Act>> {
    let x = app.texts;
    let detail = floor_detail(&scene.id, floor);
    let mut v = vec![
        Item::row(x.get("floorStatus"), Act::Tell("ork-floor-status", { let mut d = detail.clone(); d["status"] = floor["status"].clone(); d })).icon("list-checks"),
        Item::separator(),
        Item::row(x.get("menuRename"), Act::Tell("ork-floor-rename", detail.clone())).icon("pencil"),
        Item::row(x.get("menuUnload"), Act::Call("floor.unload", vec![json!(scene.id), floor["id"].clone()])).icon("zap-off"),
        Item::separator(),
    ];
    if floor["isolation"].is_object() {
        v.push(Item::row(x.get("floorLand"), Act::Tell("ork-floor-land", detail.clone())).icon("git-merge"));
    }
    v.extend([
        Item::row(x.get("floorInfo"), Act::Tell("ork-floor-info", detail.clone())).icon("info"),
        Item::separator(),
        Item::row(x.get("floorDelete"), Act::Tell("ork-floor-delete", detail)).icon("trash-2"),
        Item::separator(),
        Item::row(x.get("newFloor"), Act::Tell("ork-floor-new", json!({ "workspaceId": scene.id }))),
    ]);
    v
}

/// modules: the optional module a row belongs to, by the event, method or card kind it acts on; None for the essentials.
fn module_of(act: &Act) -> Option<&'static str> {
    let by_name = |name: &str| [("partitura", "partituras"), ("floor", "floors"), ("band", "bands"), ("portal", "portal"), ("notebook", "notebook")]
        .into_iter().find(|(p, _)| name.trim_start_matches("ork-").starts_with(p)).map(|(_, m)| m);
    match act {
        Act::Tell(name, _) | Act::Change(name, _) | Act::Call(name, _) => by_name(name),
        Act::Ask(kind, _) => crate::modules::OPTIONAL.iter().find(|m| m.kind == Some(*kind)).map(|m| m.id)
            .or_else(|| crate::modules::UNLOCKED.iter().find(|u| u.1 == *kind).map(|u| u.0)), // Own (BUGS #86): a kind an extension unlocks
        Act::BandUnload(_) => Some("bands"),
        Act::Unselect(inner) => module_of(inner),
        _ => None,
    }
}

/// Own (owner request 2026-11-29, BUGS #403): "Ctrl+P pra pesquisar rápido no que quer usar, tipo tem no VS Code". A box at
/// the top of the canvas: every row of "Adicionar" (its submenus flattened, "Terminais › Claude"), filtered by the words
/// typed; Enter (or a click) makes it at the middle of the view, Escape closes. Arrows move the pick.
pub fn palette(c: &mut Canvas, app: &mut App, ui: &mut egui::Ui, scene: &Scene) {
    let Some((mut text, mut pick)) = c.palette.take() else { return };
    let t = app.theme;
    let centre = c.view_centre(scene.rect);
    let add = canvas_items(app, scene, &[], centre, None).into_iter().next().map(|i| i.items).unwrap_or_default();
    let m = c.modules;
    let add = crate::modules::keep(add, &|a: &Act| module_of(a).is_none_or(|id| m.on(id)));
    fn flat(items: Vec<Item<Act>>, path: &str, out: &mut Vec<(String, &'static str, Act)>) {
        for i in items {
            if i.separator || i.disabled || i.unavailable {
                continue;
            }
            let label = if path.is_empty() { i.label.clone() } else { format!("{path} › {}", i.label) };
            match i.value {
                Some(v) => out.push((label, i.icon.unwrap_or("plus"), v)),
                None => flat(i.items, &label, out),
            }
        }
    }
    let mut all = vec![];
    flat(add, "", &mut all);
    let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let fold = |s: &str| s.to_lowercase().replace(['á', 'à', 'ã', 'â'], "a").replace(['é', 'ê'], "e").replace('í', "i").replace(['ó', 'õ', 'ô'], "o").replace('ú', "u").replace('ç', "c");
    let shown: Vec<(String, &'static str, Act)> = all.into_iter().filter(|(l, _, _)| words.iter().all(|w| fold(l).contains(&fold(w)))).take(12).collect();
    pick = pick.min(shown.len().saturating_sub(1));
    let width = 520.0_f32.min(scene.rect.width() - 40.0);
    let row_h = 30.0;
    let height = 46.0 + shown.len().max(1) as f32 * row_h + 8.0;
    let rect = egui::Rect::from_min_size(egui::pos2(scene.rect.center().x - width / 2.0, scene.rect.top() + 70.0), egui::vec2(width, height));
    let mut chosen = None;
    let mut close = false;
    egui::Area::new(egui::Id::NULL.with("ork-palette")).order(egui::Order::Foreground).fixed_pos(rect.min).show(ui.ctx(), |ui| {
        let painter = ui.painter();
        crate::cards::tools::shadow(painter, rect, 12.0, 6.0, 24.0, 0.0, egui::Color32::from_black_alpha(90));
        crate::draw::rounded(ui, rect, 12.0, t.bg_elevated, egui::Stroke::new(1.0, t.border));
        app.glyphs.paint(ui, "search", egui::pos2(rect.left() + 14.0, rect.top() + 15.0), 15.0, 2.0, t.fg_muted);
        let field = egui::Rect::from_min_size(egui::pos2(rect.left() + 38.0, rect.top() + 12.0), egui::vec2(width - 52.0, 22.0));
        let id = egui::Id::NULL.with("ork-palette-field");
        let edit = egui::TextEdit::singleline(&mut text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
            .font(egui::FontId::new(15.0, crate::editor::family(ui, crate::editor::SANS, 0).0)).text_color(t.fg).desired_width(field.width());
        let response = ui.put(field, edit);
        response.request_focus();
        if text.is_empty() {
            crate::draw::text(ui, field.left(), field.top(), 22.0, if app.texts.english { "Search what to add…" } else { "Buscar o que adicionar…" }, crate::draw::sans(15.0, 400.0), t.fg_muted, egui::Align2::LEFT_TOP, None);
        }
        ui.painter().hline(rect.x_range(), rect.top() + 44.0, egui::Stroke::new(1.0, t.border));
        if shown.is_empty() {
            crate::draw::text(ui, rect.left() + 16.0, rect.top() + 52.0, 20.0, if app.texts.english { "Nothing found" } else { "Nada encontrado" }, crate::draw::sans(13.0, 400.0), t.fg_muted, egui::Align2::LEFT_TOP, None);
        }
        for (i, (label, icon, _)) in shown.iter().enumerate() {
            let r = egui::Rect::from_min_size(egui::pos2(rect.left() + 6.0, rect.top() + 48.0 + i as f32 * row_h), egui::vec2(width - 12.0, row_h - 2.0));
            let hit = ui.interact(r, egui::Id::NULL.with(("ork-palette-row", i)), egui::Sense::click());
            if hit.hovered() && ui.input(|inp| inp.pointer.delta() != egui::Vec2::ZERO) {
                pick = i;
            }
            if i == pick {
                crate::draw::fill(ui, r, 7.0, t.bg_active);
            }
            app.glyphs.paint(ui, icon, egui::pos2(r.left() + 10.0, r.center().y - 7.0), 14.0, 2.0, if i == pick { t.accent } else { t.fg_muted });
            crate::draw::text(ui, r.left() + 34.0, r.top() + 5.0, 18.0, label, crate::draw::sans(13.0, if i == pick { 600.0 } else { 500.0 }), t.fg, egui::Align2::LEFT_TOP, Some(r.width() - 44.0));
            if hit.clicked() {
                chosen = Some(i);
            }
        }
        let (down, up, enter, escape) = ui.input_mut(|inp| (inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), inp.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            inp.key_pressed(egui::Key::Enter), inp.key_pressed(egui::Key::Escape)));
        if down { pick = (pick + 1).min(shown.len().saturating_sub(1)); }
        if up { pick = pick.saturating_sub(1); }
        if enter && !shown.is_empty() { chosen = Some(pick); }
        let outside = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.interact_pos().is_some_and(|p| !rect.contains(p)));
        close = escape || outside;
    });
    match chosen {
        Some(i) => {
            let act = shown.into_iter().nth(i).map(|(_, _, a)| a);
            if let Some(act) = act {
                run(c, app, ui, scene, act);
            }
        }
        None if close => {}
        None => c.palette = Some((text, pick)),
    }
}

/// The open menu of the canvas, drawn; the chosen row done.
pub fn show(c: &mut Canvas, app: &mut App, ui: &mut egui::Ui, scene: &Scene) {
    let Some((mut menu, of)) = c.menu.take() else { return };
    let items = match &of {
        MenuOf::Canvas { at } => canvas_items(app, scene, &c.selected, *at, c.copied.as_ref()),
        MenuOf::Card { id, many } => match scene.node(id) {
            Some(node) if *many && c.selected.len() >= 2 => selection_items(c, app, scene, node),
            Some(node) => card_items(c, app, scene, node).unwrap_or_default(),
            None => return,
        },
        MenuOf::Group { id, ids } => match scene.ws["groups"].as_array().into_iter().flatten().find(|g| g["id"] == id.as_str()) {
            Some(group) => group_items(app, scene, group, ids),
            None => return,
        },
        MenuOf::Floor { id } => match scene.ws["floors"].as_array().into_iter().flatten().find(|f| f["id"] == id.as_str()) {
            Some(floor) => floor_items(app, scene, floor),
            None => return,
        },
    };
    // modules: the rows of an off module are not offered.
    let m = c.modules;
    let items = crate::modules::keep(items, &|a: &Act| module_of(a).is_none_or(|id| m.on(id)));
    match menu.show(app, ui, &items) {
        None => c.menu = Some((menu, of)),
        Some(Outcome::Closed) => {}
        Some(Outcome::Chosen(act)) => run(c, app, ui, scene, act),
    }
}

pub(super) fn run(c: &mut Canvas, app: &mut App, ui: &egui::Ui, scene: &Scene, act: Act) {
    let ws = scene.id.clone();
    match act {
        Act::Change(name, args) => {
            let _ = app.store.change(name, &ws, args);
        }
        Act::Call(name, args) => {
            let _ = app.store.call(name, args);
        }
        Act::Tell(name, detail) => {
            // The rows that belong to a card set what the card's own control sets (cards/*); the others go to their hosts.
            let id = detail.as_str().unwrap_or_default();
            let node = scene.node(id);
            let set = |key: &'static str, value: Option<String>| { ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with((key, id)), value)); };
            match name {
                // Own (owner item 128): the card asks before its login is forgotten; every portal shares the workspace's.
                "ork-portal-forget" => { ui.data_mut(|d| d.insert_temp(crate::cards::portal::forget_id(id), true)); }
                "ork-portal-share-all" => {
                    for n in scene.nodes().iter().filter(|n| kind_of(n) == "portal" && n["content"]["portal"]["storageScope"] != "workspace") {
                        let _ = app.store.change("node.patch", &ws, vec![n["id"].clone(), json!({ "content": { "kind": "portal", "patch": { "storageScope": "workspace" } } })]);
                    }
                }
                "ork-portal-edit" => { ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with(("ork-portal-editing", id)), true)); }
                "ork-portal-reload" => {
                    crate::webview::act(id, crate::webview::Act::Reload);
                }
                "ork-portal-rename" => set("portal-rename", node.map(crate::cards::title_of)),
                "ork-backdrop" => crate::backdrop::picker::from_menu(app, &ws, &detail),
                // Own (owner request 2026-11-20, BUGS #110): a block of a node type, or the palette of all of them.
                "ork-block-new" => drop(crate::blocks::new_block(app, &ws, &detail["entry"], (detail["at"][0].as_f64().unwrap_or(0.0), detail["at"][1].as_f64().unwrap_or(0.0)), None)),
                "ork-block-palette" => {
                    let screen = ui.input(|i| i.pointer.interact_pos()).unwrap_or_default();
                    crate::blocks::open_palette(&ws, (detail[0].as_f64().unwrap_or(0.0), detail[1].as_f64().unwrap_or(0.0)), screen);
                }
                "ork-note-rename" => {
                    let file = node.and_then(|n| n["content"]["stickyNote"]["fileName"].as_str()).unwrap_or_default();
                    set("note-rename", Some(file.strip_suffix(".md").or_else(|| file.strip_suffix(".MD")).unwrap_or(file).to_owned()));
                }
                // Editar Banda…: the box the band's glyph opens, under the head of its list.
                "ork-band-edit" => {
                    if let Some(n) = node {
                        let (r, z) = (c.rect_of(scene.rect, &c.frame_of(scene.nodes(), &scene.members, n)), c.zoom as f32);
                        let side = n["content"]["band"]["sidebarWidth"].as_f64().unwrap_or(240.0) as f32;
                        crate::cards::tools::toggle(ui, egui::Id::NULL.with(("band-edit-box", id)), egui::Rect::from_min_size(r.min, egui::vec2(side, 28.0) * z));
                    }
                }
                _ if name.starts_with("ork-terminal-") && node.is_some() => {
                    crate::cards::terminal::command(app, &ws, node.unwrap(), name.trim_start_matches("ork-terminal-"));
                }
                _ => c.asks.push((name, detail)),
            }
        }
        Act::Ask(kind, at) => c.ask(app, scene, kind, Some(at), None),
        Act::Preset(p, at) => {
            let fields = json!({ "name": p["name"], "agentType": p["agentType"], "command": p["command"].as_str().unwrap_or_default(), "icon": p["icon"] });
            c.add(app, scene, "terminal", &fields, Some(at), None);
        }
        Act::Paste(at) => {
            if let Some(id) = c.copied.clone() {
                let _ = app.store.change("node.duplicate", &ws, vec![json!(id), json!({ "x": num(snap(at.0)), "y": num(snap(at.1)) })]);
            }
        }
        Act::Copy(id) => c.copied = Some(id),
        Act::CopyContent(id) => {
            if let Ok(text) = app.store.call("note.read", vec![json!(ws), json!(id)]) {
                ui.ctx().copy_text(text.as_str().unwrap_or_default().to_owned());
            }
        }
        Act::Delete(ids) => c.deleting = Some(ids),
        Act::ClearChat(id) => c.clearing = Some(id),
        Act::Regroup(name, args) => {
            let _ = c.regroup(app, &ws, name, args);
        }
        // Right after a group is made its name is asked.
        Act::Group(ids) => {
            let before: Vec<Value> = scene.ws["groups"].as_array().cloned().unwrap_or_default();
            if let Some(next) = c.regroup(app, &ws, "group.create", vec![json!(ids)])
                && let Some(made) = next["groups"].as_array().into_iter().flatten().find(|g| !before.iter().any(|b| b["id"] == g["id"]))
            {
                c.group_naming = Some((made["id"].as_str().unwrap_or_default().to_owned(), String::new()));
            }
        }
        Act::Name(id, name) => c.group_naming = Some((id, name)),
        Act::Align(how) => {
            let cards = free_frames(c, scene);
            for (id, frame) in align::aligned(how, &cards) {
                set_frame(app, scene, &id, &frame);
            }
        }
        Act::Arrange => {
            // Pressed again on the same cards, untouched since, it takes the next shape.
            let mut frames = free_frames(c, scene);
            frames.sort_by(|a, b| a.0.cmp(&b.0));
            let names = frames.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(",");
            let shape = |f: &[(String, Frame)]| format!("{f:?}");
            let variant = if c.tidied.0 == names && c.tidied.1 == shape(&frames) { c.tidied.2 + 1 } else { 0 };
            let aspect = (scene.rect.width() / scene.rect.height()) as f64;
            let moved = align::organised(&frames, aspect, variant);
            for (id, frame) in &moved {
                set_frame(app, scene, id, frame);
            }
            let placed: Vec<(String, Frame)> = frames.iter().map(|(id, f)| (id.clone(), moved.iter().find(|(m, _)| m == id).map_or(*f, |(_, g)| *g))).collect();
            c.tidied = (names, shape(&placed), variant);
            if !moved.is_empty() {
                let was = frames.iter().filter(|(id, _)| moved.iter().any(|(m, _)| m == id)).cloned().collect();
                c.history.0.push(Step::Frames { was, placed: moved });
                c.history.1.clear();
            }
        }
        Act::LockAll(ids, lock) => {
            for id in ids {
                let _ = app.store.change("node.setFlags", &ws, vec![json!(id), json!({ "isLocked": lock })]);
            }
        }
        Act::BandUnload(terminals) => {
            for t in terminals {
                let _ = app.store.change("terminal.unload", &ws, vec![json!(t)]);
            }
        }
        Act::Unselect(then) => {
            c.selected.clear();
            run(c, app, ui, scene, *then);
        }
        Act::App(key, at) => crate::extensions::open_at(app, &key, at),
        Act::MoveToWorkspace(ids, to) => {
            let moved = match to {
                Some(to) => app.store.change("workspace.moveNodes", &ws, vec![json!(ids), json!(to)]),
                None => app.store.change("workspace.fromNodes", &ws, vec![json!(ids)]),
            };
            if let Ok(made) = moved
                && let Some(id) = made["id"].as_str() {
                let _ = app.store.switch_workspace(id);
            }
        }
    }
}

fn free_frames(c: &Canvas, scene: &Scene) -> Vec<(String, Frame)> {
    c.selected.iter().filter_map(|id| scene.node(id)).filter(|n| n["isLocked"] != true).map(|n| (id_of(n), c.frame_of(scene.nodes(), &scene.members, n))).collect()
}

fn set_frame(app: &mut App, scene: &Scene, id: &str, frame: &Frame) {
    let band = scene.node(id).map(kind_of) == Some("band");
    let _ = if band {
        app.store.change("band.move", &scene.id, vec![json!(id), json!({ "x": num(frame.x), "y": num(frame.y) })])
    } else {
        app.store.change("node.setFrame", &scene.id, vec![json!(id), frame.json()])
    };
}

#[cfg(test)]
mod tests {
    use super::stack_row;

    #[test]
    fn the_fichario_row_joins_notes_and_stacks_only() {
        assert_eq!(stack_row(&["stickyNote", "stickyNote"]), Some("stackMake"));
        assert_eq!(stack_row(&["noteStack", "stickyNote"]), Some("stackAdd"));
        assert_eq!(stack_row(&["noteStack", "noteStack"]), Some("stackAdd"));
        assert_eq!(stack_row(&["stickyNote"]), None);
        assert_eq!(stack_row(&["noteStack"]), None);
        assert_eq!(stack_row(&["stickyNote", "stickyNote", "terminal"]), None);
    }

    #[test]
    fn each_row_of_a_module_is_known_by_what_it_acts_on() {
        use super::{Act, module_of};
        use serde_json::Value;
        let tell = |n| Act::Tell(n, Value::Null);
        for (act, module) in [
            (tell("ork-partitura-new"), Some("partituras")), (tell("ork-partituras-toggle"), Some("partituras")),
            (tell("ork-floor-new"), Some("floors")), (Act::Call("floor.unload", vec![]), Some("floors")),
            (Act::Unselect(Box::new(Act::Change("band.create", vec![]))), Some("bands")), (tell("ork-band-edit"), Some("bands")), (Act::BandUnload(vec![]), Some("bands")),
            (Act::Ask("portal", (0.0, 0.0)), Some("portal")), (Act::Ask("fileTree", (0.0, 0.0)), Some("fileTree")),
            (Act::Ask("textBlock", (0.0, 0.0)), None), (Act::Ask("stickyNote", (0.0, 0.0)), None), (tell("ork-note-rename"), None),
            (Act::Change("noteStack.create", vec![]), None), (Act::Change("node.duplicate", vec![]), None), (Act::Arrange, None),
        ] {
            assert_eq!(module_of(&act), module);
        }
    }
}
