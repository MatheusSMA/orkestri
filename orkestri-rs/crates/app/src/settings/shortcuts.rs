// ui/src/shortcuts.js and ui/src/settings/ShortcutsTab.jsx. A binding is stored under preferences.shortcuts as
// `<action>Shortcut: { command, option, control, shift, keyCode, character }`; `command` and `control` both mean Ctrl,
// `option` Alt; `character` is the lowercased `key` of the keyboard event ('k', 'arrowdown'), `keyCode` never compared.
// A shortcut is changed by pressing its button and then the new keys; Escape leaves it as it was.
use super::controls::{self, Face, Flow, section};
use super::{set, t, texts};
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Event, Id, Key, Modifiers, Pos2, Rect, Stroke, Vec2};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// The actions that have an effect in this version, in the order they are matched (docs/shortcuts.md has them all).
/// The six after zoomToSelection are the app's own (owner request 2026-11-18): the element shortcuts the original listed
/// as unavailable (canvas/navigate.rs), labelled by texts.js `shortcuts.later.elements` in this order.
/// The two after them are the notifications' (notifications.rs; own, owner request 2026-11-19), labelled by `later.notifications`.
/// The six after them are the original's other keys (own, owner request 2026-11-19, BUGS #80: navigate.rs, shell.rs).
/// The five after them are the simple view's pages and panes (simple::SHORTCUTS; own, owner request 2026-11-19, BUGS #68).
/// Then focus mode's (focus.rs; own, owner request 2026-11-19, BUGS #84).
/// The last opens the `@` picker in the terminal with the keyboard (cards/terminal/mention.rs; own, owner request 2026-11-20, BUGS #99).
pub const ACTIONS: [&str; 24] = ["nextWorkspace", "previousWorkspace", "zoomToSelection", "nextElement", "previousElement", "toggleFocus", "raiseElement",
    "nextConnectedElement", "previousConnectedElement", "nextNotification", "showNotifications",
    "deleteElement", "connect", "partituras", "minimap", "tidy", "floorOverview",
    "nextPage", "previousPage", "splitRight", "splitDown", "closePane", "focusMode", "mentionInTerminal"];

/// A key press as the page sees it (KeyboardEvent `key` and its modifiers).
pub struct Press<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

/// The default keys (owner request 2026-11-19, BUGS #80), the keymap the owner was used to (`command` is Ctrl on
/// Windows). shortcuts.js DEFAULTS had only the first two and left zoom to
/// selection without keys; the original has Ctrl+Alt+\ for it. Raise element (`liftShortcut`) has none there either.
pub fn default_of(action: &str) -> Value {
    let (character, shift, alt) = match action {
        "nextWorkspace" => ("arrowdown", false, false),
        "previousWorkspace" => ("arrowup", false, false),
        "zoomToSelection" => ("\\", false, true),
        "nextElement" => ("tab", false, false),       // nextTerminalShortcut
        "previousElement" => ("tab", true, false),    // prevTerminalShortcut
        "toggleFocus" => ("\\", false, false),        // zoomToggleShortcut
        "nextConnectedElement" => ("arrowright", false, true),
        "previousConnectedElement" => ("arrowleft", false, true),
        "nextNotification" => ("a", true, false),     // jumpToAttentionShortcut
        "showNotifications" => ("a", false, true),
        "deleteElement" => ("w", false, false),
        "connect" => ("l", false, false),
        "partituras" => ("l", true, false),
        "minimap" => ("m", true, false),
        "tidy" => ("t", true, false),
        "floorOverview" => ("\\", true, false),
        // Own (owner request 2026-11-19, BUGS #68): the simple view's, as browsers and Warp have them.
        "nextPage" => ("pagedown", false, false),
        "previousPage" => ("pageup", false, false),
        "splitRight" => ("d", true, false),
        "splitDown" => ("e", true, false),
        "closePane" => ("w", true, false),
        // Own (owner request 2026-11-19, BUGS #84): Ctrl+Shift+F, which no key of the original's has.
        "focusMode" => ("f", true, false),
        // Own (owner request 2026-11-20, BUGS #99): Ctrl+Shift+2, Ctrl with the `@` key (Shift+2 on ABNT2 and US). No key of
        // the original's, and no terminal types it (key_bytes: nothing for Ctrl+Shift with a digit).
        "mentionInTerminal" => ("2", true, false),
        _ => return Value::Null,
    };
    json!({ "command": true, "option": alt, "control": false, "shift": shift, "keyCode": 0, "character": character })
}

/// The binding of an action: the stored one, also when it was cleared (null), otherwise the default.
pub fn binding_of(preferences: &Value, action: &str) -> Value {
    match preferences["shortcuts"].as_object().and_then(|s| s.get(&format!("{action}Shortcut"))) {
        Some(stored) => stored.clone(),
        None => default_of(action),
    }
}

fn on(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

pub fn matches(press: &Press, bound: &Value) -> bool {
    let Some(character) = bound["character"].as_str().filter(|c| !c.is_empty()) else { return false };
    press.key.to_lowercase() == character.to_lowercase() && press.ctrl == (on(&bound["command"]) || on(&bound["control"]))
        && press.alt == on(&bound["option"]) && press.shift == on(&bound["shift"]) && !press.meta
}

/// The action a key press asks for, or None.
pub fn action_for(press: &Press, preferences: &Value) -> Option<&'static str> {
    ACTIONS.into_iter().find(|action| matches(press, &binding_of(preferences, action)))
}

/// The binding a key press would record. None for a modifier alone and for a key without Ctrl or Alt.
pub fn from_event(press: &Press) -> Option<Value> {
    if ["Control", "Shift", "Alt", "Meta", "AltGraph"].contains(&press.key) || press.meta || !(press.ctrl || press.alt) {
        return None;
    }
    Some(json!({ "command": press.ctrl, "option": press.alt, "control": false, "shift": press.shift, "keyCode": 0, "character": press.key.to_lowercase() }))
}

fn same(a: &Value, b: &Value) -> bool {
    let character = |v: &Value| v["character"].as_str().map(str::to_lowercase);
    a.is_object() && b.is_object() && character(a) == character(b)
        && (on(&a["command"]) || on(&a["control"])) == (on(&b["command"]) || on(&b["control"])) && on(&a["option"]) == on(&b["option"]) && on(&a["shift"]) == on(&b["shift"])
}

/// The `shortcuts` preference after `action` gets `bound` (null clears it). Another action that had the same keys loses
/// them: one key press never means two actions.
pub fn rebind(preferences: &Value, action: &str, bound: Value) -> Value {
    let mut next = preferences["shortcuts"].as_object().cloned().unwrap_or_default();
    for other in ACTIONS {
        if other != action && same(&binding_of(preferences, other), &bound) {
            next.insert(format!("{other}Shortcut"), Value::Null);
        }
    }
    next.insert(format!("{action}Shortcut"), bound);
    Value::Object(next)
}

/// How a binding is shown: "Ctrl ↓", "Ctrl Shift K". None when there is none.
pub fn describe(bound: &Value) -> Option<String> {
    let character = bound["character"].as_str().filter(|c| !c.is_empty())?.to_lowercase();
    let key = match character.as_str() {
        "arrowdown" => "↓".to_owned(),
        "arrowup" => "↑".to_owned(),
        "arrowleft" => "←".to_owned(),
        "arrowright" => "→".to_owned(),
        " " => "Space".to_owned(),
        "pageup" => "PgUp".to_owned(), // simple: Own (BUGS #68)
        "pagedown" => "PgDn".to_owned(),
        c if c.chars().count() == 1 => c.to_uppercase(),
        c => c[..1].to_uppercase() + &c[1..],
    };
    let parts = [(on(&bound["option"]), "Alt"), (on(&bound["command"]) || on(&bound["control"]), "Ctrl"), (on(&bound["shift"]), "Shift")];
    let mut out: Vec<String> = parts.iter().filter(|(on, _)| *on).map(|(_, n)| n.to_string()).collect();
    out.push(key);
    Some(out.join(" "))
}

/// The KeyboardEvent `key` of an egui key, lowercased as it is stored.
pub fn key_of(key: Key) -> String {
    match key {
        Key::ArrowDown => "arrowdown".into(),
        Key::ArrowUp => "arrowup".into(),
        Key::ArrowLeft => "arrowleft".into(),
        Key::ArrowRight => "arrowright".into(),
        Key::Space => " ".into(),
        Key::Minus => "-".into(), // egui's symbol is U+2212
        _ => key.symbol_or_name().to_lowercase(),
    }
}

/// The key presses of this frame.
pub fn presses(ctx: &egui::Context) -> Vec<(Key, Modifiers)> {
    ctx.input(|i| i.events.iter().filter_map(|e| match e {
        Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
        _ => None,
    }).collect())
}

/// The action a press asks for, or None.
pub fn action_of(key: Key, m: Modifiers, preferences: &Value) -> Option<&'static str> {
    let key = key_of(key);
    action_for(&Press { key: &key, ctrl: m.ctrl, shift: m.shift, alt: m.alt, meta: false }, preferences)
}

/// Takes a press out of this frame's input: what reads the keys later (a terminal with the keyboard) does not get it.
pub fn take(ctx: &egui::Context, key: Key, m: Modifiers) {
    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && *modifiers == m)));
}

/// A terminal with the keyboard types this press: xterm sends it to the program and stops it there (`_keyDown`
/// cancels what it sends), so the page's window shortcuts never hear it. Ctrl+Alt is AltGr on Windows (xterm's third
/// level shift), which it leaves alone; Alt with a key it sends as Escape and the key.
pub fn typed(key: Key, m: Modifiers) -> bool {
    !(m.ctrl && m.alt) && (m.alt || crate::terminal_view::key_bytes(key, m, false).is_some())
}

/// The terminal card among `nodes` whose screen has the keyboard.
pub fn keyboard_terminal<'a>(ctx: &egui::Context, nodes: &'a [Value]) -> Option<&'a Value> {
    let focused = ctx.memory(|m| m.focused())?;
    nodes.iter().find(|n| n["content"]["terminal"]["id"].as_str().is_some_and(|t| crate::terminal_view::focus_id(t) == focused))
}

/// A dialog or the settings has the keyboard (the page's `[aria-modal="true"]`): the shortcuts wait.
pub fn boxed(app: &App, ctx: &egui::Context) -> bool {
    app.settings.is_some() || ctx.memory(|m| m.top_modal_layer().is_some())
}

/// The two lists of actions that have no effect yet (texts.js `shortcuts.later`), read from texts.json, where they
/// are the only lists.
fn later(english: bool, group: &str) -> Vec<String> {
    static TEXTS: OnceLock<Value> = OnceLock::new();
    let all = TEXTS.get_or_init(|| serde_json::from_str(include_str!("../texts.json")).unwrap_or_default());
    let list = &all[if english { "en" } else { "pt" }][format!("settings.shortcuts.later.{group}")];
    list.as_array().map(|l| l.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// `.ork-shortcut`: at least 84 wide, 11 px mono, the accent while it records.
fn shortcut_button(app: &App, ui: &egui::Ui, x_right: f32, mid: f32, text: &str, pressed: bool, disabled: bool, id: Id) -> (Rect, bool) {
    let th = app.theme;
    let w = (draw::width(ui, text, mono(11.0)) + 18.0).max(84.0);
    let rect = Rect::from_min_size(Pos2::new(x_right - w, mid - 11.5), Vec2::new(w, 23.0));
    let clicked = !disabled && ui.interact(rect, id, egui::Sense::click()).clicked();
    let ui = &controls::faded(ui, disabled);
    draw::rounded(ui, controls::px(rect), 6.0, th.bg, Stroke::new(1.0, if pressed { th.accent } else { th.border_strong }));
    // The button's 16.25 line, centred in it (the mono text inherits the line height).
    draw::text(ui, rect.center().x, rect.center().y - 8.125, 16.25, text, mono(11.0), if pressed { th.accent_text() } else { th.fg }, Align2::CENTER_TOP, None);
    (rect, clicked)
}

/// A row of the tab: the label, the shortcut button and, for a working action, the clear button (28 px).
fn line(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, unavailable: bool) -> (f32, f32) {
    let top = f.item(30.0);
    let th = app.theme;
    let w = draw::text(ui, f.left, top + 5.7, 18.59375, label, sans(13.0, 400.0), if unavailable { th.fg_muted } else { th.fg }, Align2::LEFT_TOP, None);
    if unavailable {
        controls::paint_tag(app, ui, f.left + w + 6.0, top + 7.0, t(app, "unavailable"));
    }
    (top, top + 15.0)
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let s = texts(app, "shortcuts");
    let th = app.theme;
    let preferences = app.store.state.preferences.clone();
    // .ork-settings-filter: a 28 px pill, the search glyph, the field; 14 below.
    let pill = Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 28.0));
    draw::fill(ui, pill, 14.0, th.bg_hover);
    super::icon(app, ui, "search", Pos2::new(pill.left() + 10.0, pill.center().y - 6.5), 13.0, th.fg_muted);
    let mut filter = app.settings_ui.panel.part.filter.clone();
    let field = Rect::from_min_max(Pos2::new(pill.left() + 29.0, pill.top()), Pos2::new(pill.right() - 10.0, pill.bottom()));
    if filter.is_empty() {
        // The search field keeps the UA padding (1 2) inside its 18.3 px box, the 16.25 line on top (measured).
        draw::text(ui, field.left() + 2.0, pill.top() + 4.85 + 1.0, 16.25, s("filter"), sans(13.0, 400.0), Color32::from_rgb(0x75, 0x75, 0x75), Align2::LEFT_TOP, None);
    }
    let edit = egui::TextEdit::singleline(&mut filter).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(egui::FontId::proportional(13.0)).text_color(th.fg).desired_width(field.width());
    ui.put(Rect::from_center_size(field.center(), Vec2::new(field.width(), 18.2)), edit);
    app.settings_ui.panel.part.filter = filter.clone();
    f.y += 28.0 + 14.0;
    let shown = |label: &str| label.to_lowercase().contains(&filter.trim().to_lowercase());
    let recording = app.settings_ui.panel.part.recording;
    let mut save = None;

    let mut working = |app: &mut App, ui: &mut egui::Ui, f: &mut Flow, action: &'static str, label: &str| {
        if !shown(label) {
            return;
        }
        let bound = binding_of(&preferences, action);
        let (_, mid) = line(app, ui, f, label, false);
        let clear = Rect::from_min_size(Pos2::new(f.right - 28.0, mid - 14.0), Vec2::splat(28.0));
        let text = if recording == Some(action) { s("pressKeys").to_owned() } else { describe(&bound).unwrap_or_else(|| s("none").to_owned()) };
        let (rect, clicked) = shortcut_button(app, ui, clear.left() - 12.0, mid, &text, recording == Some(action), false, Id::unique(("shortcut", action)));
        if clicked {
            app.settings_ui.panel.part.recording = if recording == Some(action) { None } else { Some(action) };
        }
        if recording == Some(action) {
            // While recording, the keys belong to this button alone; a press elsewhere ends the recording.
            let (keys, pressed_out) = ui.input(|i| {
                let keys: Vec<(Key, egui::Modifiers)> = i.events.iter().filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                }).collect();
                (keys, i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !rect.contains(p)))
            });
            for (key, m) in keys {
                if key == Key::Escape {
                    app.settings_ui.panel.part.recording = None;
                    break;
                }
                let key = key_of(key);
                if let Some(next) = from_event(&Press { key: &key, ctrl: m.ctrl, shift: m.shift, alt: m.alt, meta: false }) {
                    app.settings_ui.panel.part.recording = None;
                    save = Some((action, next));
                    break;
                }
            }
            if pressed_out {
                app.settings_ui.panel.part.recording = None;
            }
        }
        if controls::icon_button(app, ui, clear, Face::Icon("x", 11.0), bound.is_null(), s("clear"), Id::unique(("shortcut-clear", action))) {
            save = Some((action, Value::Null));
        }
    };
    section(app, ui, f, Some(s("workspaces")));
    for action in ["nextWorkspace", "previousWorkspace"] {
        working(app, ui, f, action, s(&format!("actions.{action}")));
    }
    f.end();
    section(app, ui, f, Some(s("elements")));
    working(app, ui, f, "zoomToSelection", s("actions.zoomToSelection"));
    for (action, label) in ACTIONS[3..].iter().zip(later(app.texts.english, "elements")) {
        working(app, ui, f, action, &label);
    }
    f.end();
    section(app, ui, f, Some(s("notifications")));
    for (action, label) in ACTIONS[9..].iter().zip(later(app.texts.english, "notifications")) {
        working(app, ui, f, action, &label);
    }
    f.end();
    // Own (owner request 2026-11-19, BUGS #80): the original's other keys.
    section(app, ui, f, Some(s("more")));
    // Own (owner request 2026-11-19, BUGS #84): and focus mode's; (2026-11-20, BUGS #99) and the terminal's `@` picker.
    for action in ACTIONS[11..17].iter().copied().chain(["focusMode", "mentionInTerminal"]) {
        working(app, ui, f, action, s(&format!("actions.{action}")));
    }
    f.end();
    // Own (owner request 2026-11-19, BUGS #68): the simple view's pages and panes.
    section(app, ui, f, Some(s("simple")));
    for action in crate::simple::SHORTCUTS {
        working(app, ui, f, action, s(&format!("actions.{action}")));
    }
    f.end();
    if let Some((action, bound)) = save {
        set(app, json!({ "shortcuts": rebind(&preferences, action, bound) }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // ui/src/shortcuts.test.cjs
    fn press(key: &str, ctrl: bool, shift: bool, alt: bool) -> Press<'_> {
        Press { key, ctrl, shift, alt, meta: false }
    }
    fn ported() -> Value {
        json!({ "command": true, "option": false, "control": false, "shift": true, "keyCode": 40, "character": "k" })
    }

    #[test]
    fn the_defaults_act() {
        let none = json!({});
        assert_eq!(action_for(&press("ArrowDown", true, false, false), &none), Some("nextWorkspace"));
        assert_eq!(action_for(&press("ArrowUp", true, false, false), &none), Some("previousWorkspace"));
        assert_eq!(action_for(&press("ArrowDown", false, false, false), &none), None);
        assert_eq!(action_for(&press("ArrowDown", true, true, false), &none), None);
        assert_eq!(action_for(&press("ArrowDown", true, false, true), &none), None);
    }

    #[test]
    fn the_simple_view_has_its_keys() {
        let none = json!({});
        assert_eq!(action_for(&press("pagedown", true, false, false), &none), Some("nextPage"));
        assert_eq!(action_for(&press("pageup", true, false, false), &none), Some("previousPage"));
        assert_eq!(action_for(&press("d", true, true, false), &none), Some("splitRight"));
        assert_eq!(action_for(&press("e", true, true, false), &none), Some("splitDown"));
        assert_eq!(action_for(&press("w", true, true, false), &none), Some("closePane"));
        assert_eq!(action_for(&press("d", true, false, false), &none), None);
        assert_eq!(describe(&default_of("nextPage")).as_deref(), Some("Ctrl PgDn"));
        assert_eq!(key_of(Key::PageDown), "pagedown");
        assert!(crate::simple::SHORTCUTS.iter().all(|a| ACTIONS.contains(a)));
    }

    #[test]
    fn a_rebound_action_answers_to_the_new_keys_only() {
        let preferences = json!({ "shortcuts": rebind(&json!({}), "nextWorkspace", ported()) });
        assert_eq!(binding_of(&preferences, "nextWorkspace"), ported());
        assert_eq!(action_for(&press("K", true, true, false), &preferences), Some("nextWorkspace"));
        assert_eq!(action_for(&press("ArrowDown", true, false, false), &preferences), None);
        assert_eq!(action_for(&press("ArrowUp", true, false, false), &preferences), Some("previousWorkspace"));
    }

    #[test]
    fn a_cleared_action_answers_to_nothing() {
        let preferences = json!({ "shortcuts": rebind(&json!({}), "nextWorkspace", Value::Null) });
        assert_eq!(binding_of(&preferences, "nextWorkspace"), Value::Null);
        assert_eq!(action_for(&press("ArrowDown", true, false, false), &preferences), None);
    }

    #[test]
    fn keys_given_to_one_action_are_taken_from_the_other() {
        let shortcuts = rebind(&json!({}), "nextWorkspace", default_of("previousWorkspace"));
        assert_eq!(shortcuts["previousWorkspaceShortcut"], Value::Null);
        let preferences = json!({ "shortcuts": shortcuts });
        assert_eq!(action_for(&press("ArrowUp", true, false, false), &preferences), Some("nextWorkspace"));
        assert_eq!(binding_of(&preferences, "previousWorkspace"), Value::Null);
    }

    #[test]
    fn a_press_is_recorded_only_with_ctrl_or_alt() {
        assert_eq!(from_event(&press("Control", true, false, false)), None);
        assert_eq!(from_event(&press("k", false, false, false)), None);
        assert_eq!(from_event(&press("K", false, true, false)), None);
        assert_eq!(from_event(&press("K", true, true, false)), Some(json!({ "command": true, "option": false, "control": false, "shift": true, "keyCode": 0, "character": "k" })));
    }

    #[test]
    fn a_binding_is_shown_by_its_keys() {
        assert_eq!(describe(&default_of("nextWorkspace")).as_deref(), Some("Ctrl ↓"));
        assert_eq!(describe(&ported()).as_deref(), Some("Ctrl Shift K"));
        let mut alt = ported();
        alt["option"] = json!(true);
        alt["shift"] = json!(false);
        alt["character"] = json!("arrowright");
        assert_eq!(describe(&alt).as_deref(), Some("Alt Ctrl →"));
        assert_eq!(describe(&Value::Null), None);
    }

    #[test]
    fn egui_keys_are_stored_as_the_page_names_them() {
        assert_eq!(key_of(Key::ArrowDown), "arrowdown");
        assert_eq!(key_of(Key::K), "k");
        assert_eq!(key_of(Key::Comma), ",");
        assert_eq!(key_of(Key::Tab), "tab");
        assert_eq!(key_of(Key::Backslash), "\\");
        assert_eq!(key_of(Key::Minus), "-");
    }

    #[test]
    fn the_original_keys_act() {
        let none = json!({});
        let ctrl = |key| press(key, true, false, false);
        let expected = [
            (ctrl("w"), "deleteElement"), (ctrl("tab"), "nextElement"), (press("tab", true, true, false), "previousElement"),
            (ctrl("\\"), "toggleFocus"), (press("\\", true, false, true), "zoomToSelection"), (press("\\", true, true, false), "floorOverview"),
            (press("arrowright", true, false, true), "nextConnectedElement"), (press("arrowleft", true, false, true), "previousConnectedElement"),
            (press("a", true, true, false), "nextNotification"), (press("a", true, false, true), "showNotifications"),
            (ctrl("l"), "connect"), (press("l", true, true, false), "partituras"), (press("m", true, true, false), "minimap"), (press("t", true, true, false), "tidy"),
        ];
        for (p, action) in &expected {
            assert_eq!(action_for(p, &none), Some(*action), "{}", p.key);
        }
        assert_eq!(default_of("raiseElement"), Value::Null);
        // Ctrl+T, Ctrl+Z, Ctrl+0 and Ctrl+comma stay the canvas's and the shell's fixed keys.
        for key in ["t", "z", "0", ","] {
            assert_eq!(action_for(&ctrl(key), &none), None);
        }
        assert_eq!(describe(&default_of("zoomToSelection")).as_deref(), Some("Alt Ctrl \\"));
        assert_eq!(describe(&default_of("previousElement")).as_deref(), Some("Ctrl Shift Tab"));
        assert_eq!(describe(&default_of("deleteElement")).as_deref(), Some("Ctrl W"));
    }

    #[test]
    fn no_two_actions_share_their_default_keys() {
        for (i, a) in ACTIONS.iter().enumerate() {
            for b in &ACTIONS[i + 1..] {
                assert!(!same(&default_of(a), &default_of(b)), "{a} and {b}");
            }
        }
    }

    #[test]
    fn keys_given_to_an_action_are_taken_from_an_original_one() {
        let shortcuts = rebind(&json!({}), "raiseElement", default_of("deleteElement"));
        assert_eq!(shortcuts["deleteElementShortcut"], Value::Null);
        let preferences = json!({ "shortcuts": shortcuts });
        assert_eq!(action_for(&press("w", true, false, false), &preferences), Some("raiseElement"));
        let cleared = json!({ "shortcuts": rebind(&json!({}), "deleteElement", Value::Null) });
        assert_eq!(action_for(&press("w", true, false, false), &cleared), None);
    }

    #[test]
    fn a_terminal_types_what_xterm_types() {
        let m = |ctrl, shift, alt| Modifiers { ctrl, shift, alt, ..Default::default() };
        // Ctrl with a letter, an arrow, Tab or \: sent to the program (xterm stops it there); Alt+K is Escape and k.
        for (key, mods) in [(Key::W, m(true, false, false)), (Key::T, m(true, false, false)), (Key::ArrowDown, m(true, false, false)),
            (Key::ArrowUp, m(true, false, false)), (Key::Tab, m(true, false, false)), (Key::Tab, m(true, true, false)), (Key::Backslash, m(true, false, false)),
            (Key::K, m(false, false, true))] {
            assert!(typed(key, mods), "{key:?} {mods:?}");
        }
        // Ctrl with a digit, = - or a comma, Ctrl+Shift with a letter, Ctrl+Alt (AltGr): left to the window.
        for (key, mods) in [(Key::Num0, m(true, false, false)), (Key::Equals, m(true, false, false)), (Key::Minus, m(true, false, false)),
            (Key::Comma, m(true, false, false)), (Key::K, m(true, true, false)), (Key::J, m(true, true, false)), (Key::Backslash, m(true, false, true)),
            (Key::ArrowRight, m(true, false, true))] {
            assert!(!typed(key, mods), "{key:?} {mods:?}");
        }
    }
}
