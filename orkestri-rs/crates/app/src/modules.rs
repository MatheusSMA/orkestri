// Own (owner request 2026-11-19, ROADMAP item 2): the modules of the app. The essentials (canvas, terminals, notes,
// workspaces, agents) are always on; note stacks (Fichário) belong to the notes, card groups and text blocks to the
// canvas. The optional modules of `OPTIONAL` are switched in the store's Orkestri Essentials (preference `modules`,
// { drawing: true, ... }, all on by default: crates/store preference_defaults.rs), read at start and followed live by
// `follow`. Off, a module is not loaded and its data stays as it is. The gates are its entry points, each asking
// `app.modules.on(id)` (`kind_on(kind)` for a card), marked `// modules:`:
//   canvas    the tool bar (canvas/paint.rs `toolbar`), the contextual bar's Criar Banda, the corner's floors, the band
//             a terminal is dropped into, the drawings of the scene (canvas/mod.rs `scene`), every menu (menus.rs
//             `show` drops the rows of an off module through `keep`), the card menu of an off kind
//   cards     the dispatch (cards/mod.rs): an off kind paints `placeholder`, has no tool bar and cannot be made, so a
//             portal makes no WebView2 page and the environment (the browser process) is never started
//   shell     the sidebar's routines button and floor rows, the workspace menu's Novo Andar, the partituras pill
//             (shell.rs); the panels of routines and partituras are kept closed by `follow`
//   composer  the "@" row Novo Portal (cards/terminal/composer.rs)
//   desktop   the routine timer of the worker (crates/desktop lib.rs `worker`)
// Own (owner decision 2026-11-19, BUGS #86): a built-in card kind an extension unlocks (`UNLOCKED`, the notebook cells of
// orkestri.jupyter) is gated the same way under its own id ("notebook"), on while an installed, enabled extension's
// `contributes.cards` names it (extensions::unlocks): the menus, the cards (`placeholder` then offers the store), the
// cells' kernels (notebook.rs `follow`: all stop when it goes off) and `orkestri cell` (facade.rs, `notebook::on`).
use crate::App;
use crate::draw::{self, sans};
use crate::menu::Item;
use eframe::egui::{self, Align2, Pos2, Rect, Stroke, Vec2};
use serde_json::{Value, json};

pub struct Module {
    /// The key in the preference `modules`; its texts are `modules.<id>` and `modules.<id>Hint`.
    pub id: &'static str,
    /// The card kind it adds.
    pub kind: Option<&'static str>,
    pub glyph: &'static str,
    /// Switched off, part of it stays until the next start: the portals' browser process, once a page was made.
    pub restart: bool,
}

const fn module(id: &'static str, kind: Option<&'static str>, glyph: &'static str, restart: bool) -> Module {
    Module { id, kind, glyph, restart }
}

pub const OPTIONAL: [Module; 18] = [
    module("drawing", None, "pencil", false),
    module("fileTree", Some("fileTree"), "folder-tree", false),
    module("portal", Some("portal"), "globe", true),
    module("bands", Some("band"), "users", false),
    module("floors", None, "layers-2", false),
    module("routines", None, "calendar-clock", false),
    module("partituras", None, "book-open", false),
    // Own (owner request 2026-11-24, BUGS #194, #201): the list cards an agent manages.
    module("tasks", Some("tasks"), "square-kanban", false),
    module("checklist", Some("checklist"), "list-checks", false),
    module("calendar", Some("calendar"), "calendar", false),
    // Own (BUGS #198): an Android phone or emulator on the canvas.
    module("device", Some("device"), "smartphone", false),
    // Own (BUGS #197): the cards of the "Código" button.
    module("git", Some("git"), "git-branch", false),
    module("diff", Some("diff"), "git-merge", false),
    module("apiClient", Some("apiClient"), "send", false),
    // Own (BUGS #196): images made by a linked Codex.
    module("imageFlow", Some("imageFlow"), "image", false),
    // Own (BUGS #203): chat bots answered by a linked agent.
    module("bot", Some("bot"), "messages-square", false),
    // Own (owner request 2026-11-30): Esboço, a native Excalidraw.
    module("sketch", Some("sketch"), "shapes", false),
    // Own (owner checklist 2026-11-26, BUGS #325): the Lead (its pet or crown in the canvas corner, and its panel).
    module("lead", None, "crown", false),
];

/// Own (BUGS #86): the built-in card kinds an extension unlocks (ork_ext::CARDS), each as (id, kind, glyph).
/// Own (owner request 2026-11-20, BUGS #110): and the blocks of a service (n8n's nodes, orkestri.n8n).
/// Own (owner request 2026-11-26): and the Docker card (orkestri.docker 2.0.0).
pub const UNLOCKED: &[(&str, &str, &str)] = &[
    ("notebook", "notebookCell", "notebook-tabs"),
    ("blocks", "serviceBlock", "zap"),
    ("docker", "docker", "box"),
    // Own (owner verdict 2026-11-26): a remote computer, the SSH card (cards/ssh.rs, orkestri.ssh 2.0.0).
    ("ssh", "ssh", "server"),
    // Own (owner request 2026-11-30, BUGS #422): Design is FigCraft, installed from the store: the tool bar's Design
    // and the Adicionar row open its card (extensions::open_design).
    ("design", "design", "pencil-ruler"),
];

/// The essentials, shown in the settings as always on (texts `modules.<id>`, `modules.<id>Hint`).
pub const ESSENTIALS: [&str; 5] = ["canvas", "terminals", "notes", "workspaces", "agents"];

/// The optional modules that are off: one bit per entry of `OPTIONAL` (so the default is all on), and the same as the
/// app started with them.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Modules {
    off: u32,
    started: Option<u32>,
    /// One bit per entry of `UNLOCKED`: set while an extension unlocks it.
    unlocked: u8,
}

fn bit(id: &str) -> u32 {
    OPTIONAL.iter().position(|m| m.id == id).map_or(0, |i| 1 << i)
}

impl Modules {
    /// Whether module `id` is on; an essential (any other id) always is.
    pub fn on(self, id: &str) -> bool {
        match UNLOCKED.iter().position(|u| u.0 == id) {
            Some(i) => self.unlocked & (1 << i) != 0,
            None => self.off & bit(id) == 0,
        }
    }
    /// Whether cards of `kind` are loaded.
    pub fn kind_on(self, kind: &str) -> bool {
        if let Some(u) = UNLOCKED.iter().find(|u| u.1 == kind) {
            return self.on(u.0);
        }
        OPTIONAL.iter().find(|m| m.kind == Some(kind)).is_none_or(|m| self.on(m.id))
    }
    /// The modules switched off since the start whose work ends only at the next start.
    pub fn restart(self) -> Vec<&'static Module> {
        let started = self.started.unwrap_or(self.off);
        OPTIONAL.iter().filter(|m| m.restart && started & bit(m.id) == 0 && !self.on(m.id)).collect()
    }
}

/// The bits of the modules `preferences` switch off (a missing entry is on).
fn off_of(preferences: &Value) -> u32 {
    OPTIONAL.iter().filter(|m| preferences["modules"][m.id] == false).fold(0, |b, m| b | bit(m.id))
}

/// Keeps `app.modules` on the preference, once a frame (App::ui), and closes what an off module had open: its panels,
/// and the floor shown (every workspace goes back to its ground floor when the floors go off; the floors are kept).
pub fn follow(app: &mut App) {
    if app.store.state.status != crate::store::Status::Ready {
        return;
    }
    let was = app.modules;
    app.modules.off = off_of(&app.store.state.preferences);
    app.modules.started.get_or_insert(app.modules.off);
    app.modules.unlocked = UNLOCKED.iter().enumerate().filter(|(_, u)| crate::extensions::unlocks(app, u.1)).fold(0, |b, (i, _)| b | 1 << i);
    let m = app.modules;
    if !m.on("routines") {
        app.routines_open = false;
    }
    if !m.on("partituras") {
        app.partituras_open = false;
    }
    crate::notebook::follow(m.on("notebook"), &app.store.state.workspaces);
    crate::cards::docker::follow(crate::extensions::card_of(app, "docker"));
    crate::cards::ssh::follow(m.on("ssh")); // Own (owner verdict 2026-11-26): its controller ends with the extension
    if was.on("floors") && !m.on("floors") {
        let upstairs: Vec<String> = app.store.state.workspaces.iter().filter(|w| w["activeFloorId"].is_string() && w["readOnly"] != true)
            .filter_map(|w| w["id"].as_str().map(str::to_owned)).collect();
        for id in upstairs {
            let _ = app.store.change("floor.switch", &id, vec![Value::Null]);
        }
    }
}

/// Switches module `id` on or off (the whole map is written: preferences merge one level deep).
pub fn set(app: &mut App, id: &str, on: bool) {
    let mut map = app.store.state.preferences["modules"].as_object().cloned().unwrap_or_default();
    map.insert(id.to_owned(), json!(on));
    let _ = app.store.set_preferences(json!({ "modules": map }));
}

/// A menu without the rows whose value `ok` refuses: a submenu left empty goes, and so do the rules left at an end or
/// next to another rule.
pub fn keep<T>(items: Vec<Item<T>>, ok: &impl Fn(&T) -> bool) -> Vec<Item<T>> {
    let mut out: Vec<Item<T>> = vec![];
    for mut item in items {
        if item.value.as_ref().is_some_and(|v| !ok(v)) {
            continue;
        }
        if !item.items.is_empty() {
            item.items = keep(std::mem::take(&mut item.items), ok);
            if item.items.is_empty() {
                continue;
            }
        }
        if item.separator && out.last().is_none_or(|l| l.separator) {
            continue;
        }
        out.push(item);
    }
    if out.last().is_some_and(|l| l.separator) {
        out.pop();
    }
    out
}

/// A card of an off module: its paper with the module's glyph and name, "Módulo desligado" and a button that switches the
/// module on again. The card's data is not touched.
pub fn placeholder(app: &mut App, ui: &mut egui::Ui, card: &crate::cards::Card, kind: &str) {
    // Own (BUGS #86): an unlocked kind's card asks for its extension: the button opens the store.
    let unlocked = UNLOCKED.iter().find(|u| u.1 == kind);
    let Some((id, glyph)) = OPTIONAL.iter().find(|m| m.kind == Some(kind)).map(|m| (m.id, m.glyph)).or(unlocked.map(|u| (u.0, u.2))) else { return };
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    draw::rounded(ui, r, 8.125 * z, t.bg, Stroke::new(z, t.border));
    let clip = r.intersect(ui.clip_rect());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(r));
    ui.set_clip_rect(clip);
    let label = app.texts.get(if unlocked.is_some() { "modules.openStore" } else { "modules.turnOn" });
    let font = sans(11.0 * z, 500.0);
    let button = Vec2::new(draw::width(ui, label, font) + 20.0 * z, 23.0 * z);
    // The glyph 16, 8, the name (13 / 18.2), 2, the line (11 / 15.4), 10, the button 23: centred in the card.
    let top = r.center().y - (16.0 + 8.0 + 18.2 + 2.0 + 15.4 + 10.0 + 23.0) * z / 2.0;
    let c = r.center().x;
    crate::ui::glyph(app, ui, glyph, Pos2::new(c - 8.0 * z, top), 16.0 * z, t.fg_muted);
    let name = app.texts.get(&format!("modules.{id}"));
    draw::text(ui, c, top + 24.0 * z, 18.2 * z, name, sans(13.0 * z, 500.0), t.fg, Align2::CENTER_TOP, Some(r.width() - 16.0 * z));
    let off = match unlocked {
        // Own (2026-11-26): the extension's own words; the generic text named Jupyter.
        Some(u) if u.0 != "notebook" => crate::cards::tools::pick(app, "Extensão não instalada ou desligada", "Extension not installed or off"),
        Some(_) => app.texts.get("modules.extensionOff"),
        None => app.texts.get("modules.off"),
    };
    draw::text(ui, c, top + 44.2 * z, 15.4 * z, off, sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(r.width() - 16.0 * z));
    let rect = Rect::from_center_size(Pos2::new(c, top + 69.6 * z + button.y / 2.0), button);
    let button = egui::Id::NULL.with(("module-on", card.node["id"].as_str().unwrap_or_default()));
    if crate::ui::plain_button(ui, button, rect, 6.0 * z, t.bg_elevated, Some(t.border_strong), label, font, t.fg, true).clicked() {
        if unlocked.is_some() {
            crate::extensions::show_store(app, ui);
        } else {
            set(app, id, true);
        }
    }
}

/// The switch of each optional module and the note of a change that ends only at the next start, in the store's Orkestri
/// Essentials (extensions.rs; own, owner request 2026-11-19, BUGS #62; the settings tab is gone, BUGS #73).
pub fn switches(app: &mut App, ui: &mut egui::Ui, f: &mut crate::ui::Flow) {
    use crate::ui::{Ctl, Out, note, row};
    let x = app.texts;
    for m in &OPTIONAL {
        let on = app.store.state.preferences["modules"][m.id] != false;
        if let Some(Out::Toggle(v)) = row(app, ui, f, x.get(&format!("modules.{}", m.id)), Some(x.get(&format!("modules.{}Hint", m.id))), false, vec![Ctl::Switch { on, disabled: false }]).pop() {
            set(app, m.id, v);
        }
    }
    let waiting: Vec<&str> = app.modules.restart().iter().map(|m| x.get(&format!("modules.{}", m.id))).collect();
    if !waiting.is_empty() {
        note(app, ui, f, &x.call("modules.restart", &[&waiting.join(", ")]), false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(prefs: Value) -> Modules {
        let off = off_of(&prefs);
        Modules { off, started: Some(off), unlocked: 0 }
    }

    #[test]
    fn every_module_is_on_by_default() {
        let defaults = Value::Object(ork_store::preference_defaults::preference_defaults());
        for m in &OPTIONAL {
            assert_eq!(defaults["modules"][m.id], true, "{} has its default", m.id);
        }
        assert_eq!(off_of(&defaults), 0);
        assert_eq!(off_of(&json!({})), 0, "no preference: all on");
        assert_eq!(off_of(&json!({ "modules": { "drawing": true } })), 0, "a module missing from the map is on");
    }

    #[test]
    fn an_off_module_gates_its_kind_and_nothing_else() {
        let m = of(json!({ "modules": { "portal": false, "bands": false } }));
        assert!(!m.on("portal") && !m.on("bands") && m.on("drawing") && m.on("floors"));
        assert!(!m.kind_on("portal") && !m.kind_on("band") && m.kind_on("fileTree"));
        for essential in ["terminal", "stickyNote", "noteStack", "textBlock", "file"] {
            assert!(m.kind_on(essential), "{essential} is an essential card");
        }
        for id in ESSENTIALS {
            assert!(m.on(id), "{id} is always on");
        }
    }

    // Own (2026-11-24): one bit per module however many there are (a u8 held eight: the ninth aliased the first).
    #[test]
    fn each_module_has_a_bit_of_its_own() {
        for m in &OPTIONAL {
            let one = of(json!({ "modules": { m.id: false } }));
            assert!(OPTIONAL.iter().all(|o| one.on(o.id) == (o.id != m.id)), "only {} is off", m.id);
        }
    }

    // BUGS #86: the notebook cells are on only while an extension unlocks them; the module preferences do not reach them.
    #[test]
    fn an_unlocked_kind_is_on_only_with_its_extension() {
        let m = of(json!({ "modules": { "notebook": true } }));
        assert!(!m.on("notebook") && !m.kind_on("notebookCell") && m.kind_on("portal"));
        let m = Modules { unlocked: 1, ..of(json!({ "modules": { "notebook": false } })) };
        assert!(m.on("notebook") && m.kind_on("notebookCell"));
        assert!(!m.kind_on("docker") && Modules { unlocked: 1 << 2, ..m }.kind_on("docker"), "the Docker card has a bit of its own");
    }

    #[test]
    fn only_a_portal_switched_off_since_the_start_waits_for_a_restart() {
        let started = of(json!({}));
        assert!(Modules { off: bit("portal"), ..started }.restart().iter().map(|m| m.id).eq(["portal"]));
        assert!(Modules { off: bit("drawing") | bit("routines"), ..started }.restart().is_empty(), "the others stop at once");
        let off_at_start = of(json!({ "modules": { "portal": false } }));
        assert!(off_at_start.restart().is_empty(), "never started: nothing to free");
        assert!(Modules { off: 0, ..off_at_start }.restart().is_empty(), "switched on: it loads at once");
    }

    #[test]
    fn a_menu_loses_the_rows_of_an_off_module_and_its_loose_rules() {
        let rows = |items: &[Item<&str>]| items.iter().map(|i| if i.separator { "-".to_owned() } else { i.label.clone() }).collect::<Vec<_>>();
        let menu = vec![
            Item::sub("Adicionar", vec![Item::row("Nota", "note"), Item::row("Portal", "portal")]),
            Item::separator(),
            Item::row("Colar", "paste"),
            Item::separator(),
            Item::sub("Partituras", vec![Item::row("Nova", "score"), Item::separator(), Item::row("Abrir", "score")]),
            Item::separator(),
            Item::row("Apagar", "erase"),
        ];
        let kept = keep(menu, &|v: &&str| !matches!(*v, "portal" | "score"));
        assert_eq!(rows(&kept), ["Adicionar", "-", "Colar", "-", "Apagar"]);
        assert_eq!(rows(&kept[0].items), ["Nota"]);
        let tail = keep(vec![Item::row("Bloquear", "lock"), Item::separator(), Item::row("Nova", "score")], &|v: &&str| *v != "score");
        assert_eq!(rows(&tail), ["Bloquear"], "no rule left at the end");
    }
}
