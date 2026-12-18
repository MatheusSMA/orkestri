// Own (owner request 2026-11-20, BUGS #99): the composer's `@` menu from inside a native terminal's own input, for the
// program reading it (Claude Code, Codex, a shell), without the composer bar. `@@` typed quickly opens it: the second
// `@` is not typed and the first, already typed, is erased with a backspace. A lone `@` stays the program's (Claude Code
// and Codex open their own file menu on it) and a pasted `@@` is a paste. The shortcut "Mencionar no terminal"
// (settings/shortcuts.rs, Ctrl Shift 2) opens it too. It shows the composer's `@` rows at the terminal's cursor; while it
// is open every key is its own (typed letters filter it, ↑/↓ move, Enter/Tab insert, Esc or a Backspace with nothing
// typed close it) and none reaches the program. The chosen row goes into the program's input as one paste (bracketed
// when the program asked for it): the tag the composer sends for that kind, which the `orkestri` skill already explains,
// and a space. Nothing runs: the tag has no line end.
// Own (owner request 2026-11-20, BUGS #129): every row of the composer's `@`, not only its connections, each doing what
// it does there: Nova Nota and Novo Portal type what the composer sends for them, Arquivo the paths its file dialog
// picked, Prompts and Notificações open their panels, an Indisponível row does nothing.
// Own (owner request 2026-11-20, BUGS #105): the same picker for an extension's terminal (Warp, WezTerm, Alacritty),
// whose program draws its own screen and takes its own keys, so neither `@@` nor the cursor is Orkestri's there: the
// card's `@` tool or Mencionar no terminal (with the card selected) opens it at the card's bottom left, where the
// programs keep their input; the row goes into the program as the asks do (its controller's `write`, else typed keys),
// with no Enter, and the keyboard goes back to the program. While the program has the keyboard Orkestri hears no key, so
// a keyboard hook, held only while such a card is selected, takes the shortcut and, while the picker is open, its keys.
use super::composer::{self, Act, Target};
#[cfg(test)]
use super::composer::Row;
use crate::App;
use crate::settings::shortcuts;
use eframe::egui::{self, Event, Id, Key, Modifiers, Pos2, Rect, Vec2};
use serde_json::json;

/// Two `@` typed this close (seconds) open the picker: as close as the two Escapes that leave focus mode.
pub const WINDOW: f64 = 0.4;
/// The picker's width, in points (it keeps its size whatever the zoom, as the composer's menu does).
const WIDTH: f32 = 260.0;

/// The picker shown: its terminal, the word typed into it, the lit row and the row Enter or Tab took.
struct Open {
    terminal: String,
    word: String,
    lit: usize,
    chosen: Option<usize>,
    /// Own (BUGS #519): the responsibility taken, whose agents it lists.
    role: Option<usize>,
}

#[derive(Default)]
pub struct State {
    /// The terminal a lone `@` was last typed into, and when.
    armed: Option<(String, f64)>,
    open: Option<Open>,
    /// Own (BUGS #129): the terminal whose Arquivo row asked the file dialog.
    picking: Option<String>,
    /// Own (BUGS #105): the extension terminals' cards painted with their window since the last frame began (card,
    /// workspace, selected), and the hook held while one is selected.
    cards: Vec<(String, String, bool)>,
    hook: Option<hook::Hook>,
}

/// What one event typed into a terminal at `now` does to the trigger, `armed` the time of the lone `@` typed last:
/// whether it is the second `@` of `@@`, and the time kept. A key that types nothing (the Shift and 2 of an `@`, a
/// release) keeps it; anything else typed or pasted ends it.
pub fn trigger(event: &Event, armed: Option<f64>, now: f64) -> (bool, Option<f64>) {
    match event {
        Event::Text(t) if t == "@" => match armed {
            Some(at) if now - at <= WINDOW => (true, None),
            _ => (false, Some(now)),
        },
        Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_) => (false, None),
        Event::Key { key, pressed: true, modifiers, .. } if crate::terminal_view::key_bytes(*key, *modifiers, false).is_some() => (false, None),
        _ => (false, armed),
    }
}

/// An event the program would type (or the picker reads while it is open).
fn typing(e: &Event) -> bool {
    matches!(e, Event::Text(_) | Event::Key { .. } | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

/// The events of a frame typed into a terminal, the trigger applied: what goes on to the program, the events the picker
/// gets when it opens (the ones after the `@@` or the `shortcut` press), and the time of a lone `@` kept. The second `@`
/// becomes a Backspace that erases the first.
pub fn split(events: Vec<Event>, armed: Option<f64>, now: f64, shortcut: impl Fn(&Event) -> bool) -> (Vec<Event>, Option<Vec<Event>>, Option<f64>) {
    let (mut program, mut armed) = (vec![], armed);
    let mut rest = events.into_iter();
    while let Some(e) = rest.next() {
        let (second, kept) = trigger(&e, armed, now);
        armed = kept;
        if second || shortcut(&e) {
            if second {
                program.push(Event::Key { key: Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
            }
            let (picker, other): (Vec<Event>, Vec<Event>) = rest.partition(typing);
            program.extend(other);
            return (program, Some(picker), None);
        }
        program.push(e);
    }
    (program, None, armed)
}

/// What taking row `act` types into the program: what the composer sends for it (the core's serializer: a mention's tag,
/// Nova Nota's and Novo Portal's request to the agent), and a space; nothing for a row that opens something.
pub(super) fn typed(workspace: &str, act: Act, targets: &[Target]) -> Option<String> {
    let segment = match act {
        Act::Mention(i) => json!({ "kind": targets.get(i)?.kind, "name": targets[i].name }),
        Act::Note => json!({ "kind": "newNote" }),
        Act::Portal => json!({ "kind": "newPortal" }),
        Act::Computer => return Some(composer::COMPUTER.to_owned()),
        _ => return None,
    };
    let made = ork_core::serialize::serialize(&json!({ "workspaceId": workspace, "segments": [segment] })).ok()?;
    Some(format!("{} ", made["prompt"].as_str()?))
}

/// Own (BUGS #129): the files Arquivo's dialog picked as typed into the program: each path (in double quotes when it
/// holds a space) and a space. Own (BUGS #138): in a terminal of WSL distro `wsl`, as Linux names it (`/mnt/c/...`).
fn paths(files: &serde_json::Value, wsl: Option<&str>) -> Option<String> {
    let named = |p: &str| wsl.map_or_else(|| p.to_owned(), |d| ork_pty::wsl::linux_dir(p, d));
    let out: String = files.as_array()?.iter().filter_map(|p| p.as_str()).map(named).map(|p| if p.contains(' ') { format!("\"{p}\" ") } else { format!("{p} ") }).collect();
    (!out.is_empty()).then_some(out)
}

/// The picker's rows for `word`: the composer's `@` menu's, every one of them (BUGS #129: it kept only the mentions).
/// Own (BUGS #235): the kinds "Criar …" offers: those whose module is on.
fn creatable(app: &App) -> Vec<&'static str> {
    composer::CREATABLE.iter().map(|(k, _)| *k).filter(|k| app.modules.kind_on(k)).collect()
}

#[cfg(test)]
fn rows(x: crate::texts::Texts, portals: bool, targets: &[Target], word: &str) -> Vec<Row> {
    composer::rows(x, portals, targets, word)
}

/// The rows that can be taken.
fn acting(app: &App, workspace: &str, targets: &[Target], word: &str, role: Option<usize>) -> Vec<composer::Row> {
    let roles = composer::Roles::of(app, workspace, role);
    let mut list = composer::rows_with(app.texts, app.modules.on("portal"), targets, word, &creatable(app), &composer::app_rows(app), &roles);
    list.retain(|r| r.act.is_some());
    list
}

/// Terminal `id` of `workspace`, before its screen reads the keys: while the screen has the keyboard, `@@` and the
/// shortcut open the picker, and while it is open every key is the picker's.
pub fn keys(app: &mut App, ui: &egui::Ui, workspace: &str, id: &str) {
    let ctx = ui.ctx();
    if !ctx.memory(|m| m.has_focus(crate::terminal_view::focus_id(id))) {
        return;
    }
    let now = ui.input(|i| i.time);
    let events = ctx.input_mut(|i| std::mem::take(&mut i.events));
    let bound = shortcuts::binding_of(&app.store.state.preferences, "mentionInTerminal");
    let shortcut = |e: &Event| matches!(e, Event::Key { key, pressed: true, modifiers, .. }
        if shortcuts::matches(&shortcuts::Press { key: &shortcuts::key_of(*key), ctrl: modifiers.ctrl, shift: modifiers.shift, alt: modifiers.alt, meta: false }, &bound));
    let here = app.terminals.mention.open.as_ref().is_some_and(|o| o.terminal == id);
    let (program, picker) = if here {
        let (picker, program): (Vec<Event>, Vec<Event>) = events.into_iter().partition(typing);
        (program, picker)
    } else {
        let armed = app.terminals.mention.armed.as_ref().filter(|a| a.0 == id).map(|a| a.1);
        let (program, picker, armed) = split(events, armed, now, shortcut);
        app.terminals.mention.armed = armed.map(|t| (id.to_owned(), t));
        if picker.is_some() {
            app.terminals.mention.open = Some(Open { terminal: id.to_owned(), word: String::new(), lit: 0, chosen: None, role: None });
        }
        (program, picker.unwrap_or_default())
    };
    ctx.input_mut(|i| i.events = program);
    if !picker.is_empty() {
        let targets = composer::targets(app, workspace, id);
        picker.iter().for_each(|e| key(app, workspace, &targets, e));
    }
}

/// One key of the open picker.
fn key(app: &mut App, workspace: &str, targets: &[Target], e: &Event) {
    let Some(mut o) = app.terminals.mention.open.take() else { return };
    match e {
        // A letter that would leave nothing to choose is not taken.
        Event::Text(t) => {
            let next = format!("{}{t}", o.word);
            if !acting(app, workspace, targets, &next, o.role).is_empty() {
                (o.word, o.lit) = (next, 0);
            }
        }
        Event::Copy => return, // Ctrl+C
        Event::Key { key, pressed: true, .. } => {
            let list = acting(app, workspace, targets, &o.word, o.role);
            let n = list.len().max(1);
            match key {
                Key::Backspace if o.word.pop().is_none() => return,
                Key::Backspace => o.lit = 0,
                Key::ArrowDown => o.lit = (o.lit + 1) % n,
                Key::ArrowUp => o.lit = (o.lit + n - 1) % n,
                // BUGS #625: → and ← open and fold the notebook lit.
                Key::ArrowRight | Key::ArrowLeft => {
                    let rows: Vec<usize> = (0..list.len()).collect();
                    if let Some((notebook, lit)) = composer::fold_key(&list, &rows, o.lit, *key == Key::ArrowRight) {
                        composer::unfold(app, targets, notebook);
                        o.lit = lit;
                    }
                }
                Key::Enter | Key::Tab => o.chosen = Some(o.lit),
                Key::Escape => return,
                _ => {}
            }
        }
        _ => {}
    }
    app.terminals.mention.open = Some(o);
}

/// The picker of terminal `id`, after its screen was drawn: at the cursor's cell (under it, over it when the window has
/// no room below; neither: on the roomier side, scrolled), the composer's menu. A row taken (Enter, Tab, a click) is
/// typed into the program; a press outside closes it.
pub fn picker(app: &mut App, ui: &egui::Ui, workspace: &str, id: &str, manager: &ork_pty::Manager) {
    let cell = app.terminals.views.get(id).and_then(|v| v.cursor_cell());
    let window = ui.ctx().content_rect();
    let text = shown(app, ui, workspace, id, |height| Some(at_cell(cell?, window, height)));
    // A press on the picker takes the keyboard from the screen under it (egui's focus on a press elsewhere): it goes back.
    let open = app.terminals.mention.open.as_ref().is_some_and(|o| o.terminal == id);
    if text.is_some() || (open && ui.input(|i| i.pointer.any_pressed())) {
        ui.ctx().memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(id)));
    }
    if let Some(text) = text {
        app.terminals.views.entry(id.to_owned()).or_default().paste(id, manager, &text);
    }
}

/// The picker `height` tall (the whole list) at the cursor's `cell` in `window`: under it, over it when only there it
/// fits; when neither, on the roomier side, as tall as it can be (it scrolls).
fn at_cell(cell: Rect, window: Rect, height: f32) -> Rect {
    let left = cell.left().min(window.right() - 4.0 - WIDTH).max(window.left() + 4.0);
    let (below, above) = (window.bottom() - 4.0 - (cell.bottom() + 4.0), cell.top() - 4.0 - (window.top() + 4.0));
    let up = height > below && (height <= above || above > below);
    let height = height.min(if up { above } else { below });
    let top = if up { cell.top() - 4.0 - height } else { cell.bottom() + 4.0 };
    Rect::from_min_size(Pos2::new(left, top), Vec2::new(WIDTH, height))
}

/// The open picker of terminal `id` at the rect `place` gives for its height (None: nowhere to show it): the composer's
/// menu. The text the row taken (Enter, Tab, a click) types, if one was, or the files its Arquivo picked; a press
/// outside closes it, and so does nothing left to choose.
fn shown(app: &mut App, ui: &egui::Ui, workspace: &str, id: &str, place: impl FnOnce(f32) -> Option<Rect>) -> Option<String> {
    if app.terminals.mention.picking.as_deref() == Some(id) && let Some(answer) = app.store.answer("composer.pickFiles") {
        app.terminals.mention.picking = None;
        let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned().unwrap_or_default();
        let terminal = ws["nodes"].as_array().into_iter().flatten().map(|n| &n["content"]["terminal"]).find(|t| t["id"] == id).cloned().unwrap_or_default();
        let wsl = ork_pty::wsl::place(&ws, &terminal).filter(|_| app.store.state.preferences["wslEnabled"] != false).map(|(d, _)| d);
        return paths(&answer.ok()?, wsl.as_deref());
    }
    let o = app.terminals.mention.open.as_ref().filter(|o| o.terminal == id)?;
    let (word, lit, chosen, role) = (o.word.clone(), o.lit, o.chosen, o.role);
    let targets = composer::targets(app, workspace, id);
    let roles = composer::Roles::of(app, workspace, role);
    let list = composer::rows_with(app.texts, app.modules.on("portal"), &targets, &word, &creatable(app), &composer::app_rows(app), &roles);
    let acting: Vec<usize> = (0..list.len()).filter(|i| list[*i].act.is_some()).collect();
    let Some(rect) = place(composer::menu_height(&list)).filter(|_| !acting.is_empty()) else {
        app.terminals.mention.open = None;
        return None;
    };
    let (lit, pressed) = composer::menu(app, ui, Id::NULL.with(("ork-terminal-mention", id)), rect, &list, &acting, lit.min(acting.len() - 1));
    if ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| !rect.contains(p)) {
        app.terminals.mention.open = None;
        return None;
    }
    let Some(act) = pressed.or(chosen.map(|n| list[acting[n]].act.unwrap())).filter(|a| *a != Act::Unavailable) else {
        if let Some(o) = app.terminals.mention.open.as_mut() {
            (o.lit, o.chosen) = (lit, None);
        }
        return None;
    };
    // BUGS #611: a notebook's arrow shows its cells under it; the picker stays open.
    if let Act::Unfold(i) = act {
        composer::unfold(app, &targets, i);
        return None;
    }
    app.terminals.mention.open = None;
    app.terminals.composer.unfolded = None;
    // BUGS #425: a folded section opens again with its word typed.
    if let Act::More(n) = act {
        app.terminals.mention.open = Some(Open { terminal: id.to_owned(), word: composer::more_word(app, n), lit: 0, chosen: None, role: None });
        return None;
    }
    // BUGS #519: a responsibility taken lists the agents to start it with.
    if let Act::Role(i) = act {
        app.terminals.mention.open = Some(Open { terminal: id.to_owned(), word, lit: 0, chosen: None, role: Some(i) });
        return None;
    }
    // BUGS #235: "Criar …": the card is made beside the terminal and linked; the program gets its mention. BUGS #519: a
    // responsibility's terminal, the same, mentioned as an agent.
    if let Act::Create(_) | Act::App(_) | Act::RoleWith(_) = act {
        let (name, kind) = match act {
            Act::App(i) => (composer::app_linked(app, workspace, id, i)?, "item"),
            Act::Create(kind) => (crate::cards::create_linked(app, workspace, id, kind)?, "item"),
            Act::RoleWith(n) => (composer::role_linked(app, workspace, id, &roles, n)?, "agent"),
            _ => return None,
        };
        let made = ork_core::serialize::serialize(&json!({ "workspaceId": workspace, "segments": [{ "kind": kind, "name": name }] })).ok()?;
        return Some(format!("{} ", made["prompt"].as_str()?));
    }
    // What the composer's menu does for the row (composer::mentions).
    match act {
        Act::Mention(i) => composer::mentioned(app, ui.ctx(), workspace, id, &targets[i]),
        Act::Prompts => crate::settings::open_at(app, "agents", "prompts"),
        Act::Notifications => app.notifications.open = true,
        Act::File => {
            app.terminals.mention.picking = Some(id.to_owned());
            app.store.post("composer.pickFiles", vec![]);
        }
        _ => {}
    }
    typed(workspace, act, &targets)
}

/// Own (BUGS #105): opens the picker on extension terminal card `card` (its `@` tool, the shortcut).
pub fn open_on_card(app: &mut App, card: &str) {
    app.terminals.mention.open = Some(Open { terminal: card.to_owned(), word: String::new(), lit: 0, chosen: None, role: None });
}

/// Own (BUGS #105): extension terminal card `card` of `workspace`, painted with its program's window over `body`
/// (`selected`: the card is): kept for the next frame's keys and hook; its picker at the body's bottom left, where the
/// programs keep their input. The row taken is put into the program with no Enter, then the program gets the keyboard
/// back. Whether the picker is open there (the program then gets no mouse, so a press beside the picker closes it).
pub fn window_card(app: &mut App, ui: &egui::Ui, workspace: &str, card: &str, body: Rect, selected: bool) -> bool {
    app.terminals.mention.cards.push((card.to_owned(), workspace.to_owned(), selected));
    let window = ui.ctx().content_rect();
    let text = shown(app, ui, workspace, card, |height| {
        let left = (body.left() + 8.0).min(window.right() - 4.0 - WIDTH).max(window.left() + 4.0);
        // Within the window: a taller list scrolls (BUGS #129).
        let bottom = (body.bottom() - 8.0).min(window.bottom() - 4.0);
        let top = (bottom - height).max(window.top() + 4.0);
        Some(Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + WIDTH, bottom)))
    });
    if let Some(text) = text {
        let card = card.to_owned();
        // A controller's `write` runs a program (up to 10 s): never on the frame's thread.
        std::thread::spawn(move || {
            if crate::app_bridge::terminal_insert(&card, &text).is_ok() {
                hook::give_back(crate::native_window::window_of(&card));
            }
        });
    }
    app.terminals.mention.open.as_ref().is_some_and(|o| o.terminal == card)
}

/// Own (BUGS #105): before the frame's cards read their keys: the hook held while an extension terminal's card is
/// selected; what it heard (the shortcut while the program had the keyboard, the picker's keys); with Orkestri's own
/// keyboard, the shortcut on such a selected card and the open picker's keys, taken before the canvas sees them.
pub fn window_keys(app: &mut App, ctx: &egui::Context) {
    let cards = std::mem::take(&mut app.terminals.mention.cards);
    let windows: Vec<(isize, String)> = cards.iter().filter(|c| c.2).map(|c| (crate::native_window::window_of(&c.0), c.0.clone())).filter(|w| w.0 != 0).collect();
    let open = app.terminals.mention.open.as_ref().and_then(|o| cards.iter().find(|c| c.0 == o.terminal)).cloned();
    let bound = shortcuts::binding_of(&app.store.state.preferences, "mentionInTerminal");
    if windows.is_empty() {
        app.terminals.mention.hook = None;
    } else if app.terminals.mention.hook.is_none() {
        app.terminals.mention.hook = hook::Hook::start(ctx);
    }
    let routed = open.as_ref().map_or(0, |o| crate::native_window::window_of(&o.0));
    hook::follow(windows, bound.clone(), routed);
    for heard in hook::heard() {
        match heard {
            hook::Heard::Open(card) => {
                if cards.iter().any(|c| c.0 == card) {
                    open_on_card(app, &card);
                }
            }
            hook::Heard::Key(e) => {
                if let Some((card, ws, _)) = &open {
                    let targets = composer::targets(app, ws, card);
                    key(app, ws, &targets, &e);
                }
            }
        }
    }
    // With Orkestri's own keyboard (the `@` tool pressed, the card's header clicked): the picker's keys go to it before
    // anything else reads them; the shortcut opens it on the one selected card, unless a field or a screen has the keys.
    if let Some((card, ws, _)) = &open {
        let (picker, rest): (Vec<Event>, Vec<Event>) = ctx.input_mut(|i| std::mem::take(&mut i.events)).into_iter().partition(typing);
        ctx.input_mut(|i| i.events = rest);
        let targets = composer::targets(app, ws, card);
        picker.iter().for_each(|e| key(app, ws, &targets, e));
    } else if let Some((card, _, _)) = cards.iter().find(|c| c.2).filter(|_| ctx.memory(|m| m.focused().is_none())) {
        let shortcut = |e: &Event| matches!(e, Event::Key { key, pressed: true, modifiers, .. }
            if shortcuts::matches(&shortcuts::Press { key: &shortcuts::key_of(*key), ctrl: modifiers.ctrl, shift: modifiers.shift, alt: modifiers.alt, meta: false }, &bound));
        if ctx.input(|i| i.events.iter().any(shortcut)) {
            ctx.input_mut(|i| i.events.retain(|e| !shortcut(e)));
            open_on_card(app, card);
        }
    }
}

/// Own (BUGS #105): the keyboard hook of the extension terminals (focus.rs holds one the same way in focus mode). Their
/// programs are other processes: while one has the keyboard, the shortcut and the picker's keys reach Orkestri only here.
/// Modifier keys always go on to the program (its Ctrl or Shift would stay down otherwise).
// Own (BUGS #353): Linux: an extension terminal's program does not take Orkestri's keyboard there yet (its window is
// not in the card): nothing to hear, the same calls.
#[cfg(unix)]
mod hook {
    use eframe::egui::{self, Event};
    use serde_json::Value;
    pub enum Heard {
        Open(String),
        Key(Event),
    }
    pub struct Hook;
    impl Hook {
        pub fn start(_ctx: &egui::Context) -> Option<Hook> {
            None
        }
    }
    pub fn follow(_windows: Vec<(isize, String)>, _bound: Value, _routed: isize) {}
    pub fn heard() -> Vec<Heard> {
        vec![]
    }
    pub fn give_back(_h: isize) {}
}

#[cfg(windows)]
mod hook {
    use eframe::egui::{self, Event, Key, Modifiers};
    use serde_json::Value;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
    use windows::Win32::UI::Input::KeyboardAndMouse as k;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// What the hook heard: the shortcut in card `.0`'s program, or a key for the open picker.
    pub enum Heard {
        Open(String),
        Key(Event),
    }

    /// The selected cards' program windows, the shortcut's binding, and the window whose keys go to the picker (0: none).
    static WINDOWS: Mutex<(Vec<(isize, String)>, Value)> = Mutex::new((Vec::new(), Value::Null));
    static ROUTED: AtomicIsize = AtomicIsize::new(0);
    static HEARD: Mutex<Vec<Heard>> = Mutex::new(Vec::new());
    static CTX: Mutex<Option<egui::Context>> = Mutex::new(None);

    pub fn follow(windows: Vec<(isize, String)>, bound: Value, routed: isize) {
        *WINDOWS.lock().unwrap() = (windows, bound);
        ROUTED.store(routed, Relaxed);
    }

    pub fn heard() -> Vec<Heard> {
        std::mem::take(&mut *HEARD.lock().unwrap())
    }

    /// The hook's thread; dropped, it ends and the hook goes.
    pub struct Hook(u32);

    impl Hook {
        pub fn start(ctx: &egui::Context) -> Option<Hook> {
            *CTX.lock().unwrap() = Some(ctx.clone());
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE); // the queue `Drop` posts to
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(heard_key), std::ptr::null_mut(), 0);
                let _ = tell.send((!hook.is_null()).then(|| GetCurrentThreadId()));
                while !hook.is_null() && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(hook);
            });
            told.recv().ok().flatten().map(Hook)
        }
    }

    impl Drop for Hook {
        fn drop(&mut self) {
            unsafe { PostThreadMessageW(self.0, WM_QUIT, 0, 0) };
        }
    }

    /// What a key pressed (`down`) or let go in window `front` does, `routed` the window whose keys are the picker's:
    /// Some(None) swallows it, Some(Some(h)) swallows it and tells Orkestri, None lets it go on.
    pub fn decide(front: isize, routed: isize, card: Option<&str>, vk: u32, down: bool, shortcut: bool, event: impl FnOnce() -> Option<Event>) -> Option<Option<Heard>> {
        let card = card?;
        if matches!(vk, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5) {
            return None; // Shift, Ctrl, Alt, Caps Lock, Windows
        }
        if front == routed {
            return Some(if down { event().map(Heard::Key) } else { None });
        }
        (down && shortcut).then(|| Some(Heard::Open(card.to_owned())))
    }

    /// The picker's event for virtual key `vk`: its arrows, Enter, Tab, Escape and Backspace as keys, anything else as
    /// the text the keyboard's layout makes of it (`text`), when it makes one.
    pub fn event_of(vk: u32, text: impl FnOnce() -> Option<String>) -> Option<Event> {
        let key = match vk {
            0x25 => Key::ArrowLeft,
            0x26 => Key::ArrowUp,
            0x27 => Key::ArrowRight,
            0x28 => Key::ArrowDown,
            0x0D => Key::Enter,
            0x09 => Key::Tab,
            0x1B => Key::Escape,
            0x08 => Key::Backspace,
            _ => return text().filter(|t| !t.chars().any(char::is_control)).map(Event::Text),
        };
        Some(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE })
    }

    unsafe extern "system" fn heard_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if code == HC_ACTION as i32 {
                let at = &*(lp as *const KBDLLHOOKSTRUCT);
                let down = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let front = GetForegroundWindow() as isize;
                let held = |vk: k::VIRTUAL_KEY| k::GetAsyncKeyState(vk.0 as i32) < 0;
                let (windows, bound) = WINDOWS.lock().unwrap().clone();
                let card = windows.iter().find(|w| w.0 == front).map(|w| w.1.clone());
                let shortcut = || {
                    let c = k::MapVirtualKeyW(at.vkCode, k::MAPVK_VK_TO_CHAR) & 0x7FFF;
                    let key = char::from_u32(c).filter(|_| c != 0).map(|c| c.to_lowercase().to_string()).unwrap_or_default();
                    crate::settings::shortcuts::matches(&crate::settings::shortcuts::Press { key: &key, ctrl: held(k::VK_CONTROL), shift: held(k::VK_SHIFT), alt: held(k::VK_MENU), meta: false }, &bound)
                };
                let text = || {
                    let mut state = [0u8; 256];
                    for vk in [k::VK_SHIFT, k::VK_CONTROL, k::VK_MENU] {
                        state[vk.0 as usize] = if held(vk) { 0x80 } else { 0 };
                    }
                    state[k::VK_CAPITAL.0 as usize] = (k::GetKeyState(k::VK_CAPITAL.0 as i32) & 1) as u8;
                    let mut out = [0u16; 8];
                    let layout = k::GetKeyboardLayout(GetWindowThreadProcessId(front as HWND, std::ptr::null_mut()));
                    // 4: the keyboard's state (a dead key typed before) is left as it was.
                    let n = k::ToUnicodeEx(at.vkCode, at.scanCode, &state, &mut out, 4, Some(layout));
                    (n > 0).then(|| String::from_utf16_lossy(&out[..n as usize]))
                };
                let shortcut = card.is_some() && down && ROUTED.load(Relaxed) != front && shortcut();
                if let Some(told) = decide(front, ROUTED.load(Relaxed), card.as_deref(), at.vkCode, down, shortcut, || event_of(at.vkCode, text)) {
                    if let Some(h) = told {
                        HEARD.lock().unwrap().push(h);
                        if let Some(ctx) = CTX.lock().unwrap().as_ref() {
                            ctx.request_repaint();
                        }
                    }
                    return 1;
                }
            }
            CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
        }
    }

    /// The keyboard back to program window `h` after a mention went in, when Orkestri has it (its `@` tool was pressed):
    /// the person goes on typing there.
    pub fn give_back(h: isize) {
        unsafe {
            let main = crate::bridge::WINDOW.load(Relaxed) as HWND;
            if h != 0 && !main.is_null() && GetForegroundWindow() == main {
                SetForegroundWindow(h as HWND);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_view::{key_bytes, paste_bytes};

    fn text(t: &str) -> Event {
        Event::Text(t.into())
    }
    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }
    /// What the screen sends the program for `events` (terminal_view.rs: a key's bytes, a text as it is).
    fn bytes(events: &[Event]) -> String {
        events.iter().map(|e| match e {
            Event::Text(t) => t.clone(),
            Event::Key { key, pressed: true, modifiers, .. } => key_bytes(*key, *modifiers, false).unwrap_or_default(),
            _ => String::new(),
        }).collect()
    }
    fn none(_: &Event) -> bool {
        false
    }

    #[test]
    fn two_at_signs_typed_quickly_open_the_picker_and_erase_the_first() {
        // As a person types `@` (Shift and 2, then its text) twice, 150 ms apart, in two frames.
        let first = vec![press(Key::Num2, Modifiers::SHIFT), text("@")];
        let (program, picker, armed) = split(first, None, 10.0, none);
        assert_eq!((bytes(&program), picker.is_none(), armed), ("@".into(), true, Some(10.0)), "a lone @ is the program's");
        let (program, picker, armed) = split(vec![press(Key::Num2, Modifiers::SHIFT), text("@"), text("c")], armed, 10.15, none);
        assert_eq!(bytes(&program), "\x7f", "the second @ is not typed; a Backspace erases the first");
        assert_eq!(picker, Some(vec![text("c")]), "what follows filters the picker");
        assert_eq!(armed, None);
        // Both in one frame (injected): the same.
        let (program, picker, _) = split(vec![text("@"), text("@"), text("co")], None, 0.0, none);
        assert_eq!((bytes(&program), picker), ("@\x7f".into(), Some(vec![text("co")])));
    }

    #[test]
    fn a_slow_or_interrupted_at_sign_and_a_paste_do_not_trigger() {
        // 0.5 s apart: two lone @, both typed.
        let (_, _, armed) = split(vec![text("@")], None, 0.0, none);
        let (program, picker, armed) = split(vec![text("@")], armed, 0.5, none);
        assert_eq!((bytes(&program), picker.is_none(), armed), ("@".into(), true, Some(0.5)));
        // Something typed between them ends the first.
        let (program, picker, _) = split(vec![text("@"), text("a"), text("@")], None, 0.0, none);
        assert_eq!((bytes(&program), picker.is_none()), ("@a@".into(), true));
        let (program, picker, _) = split(vec![text("@"), press(Key::ArrowLeft, Modifiers::NONE), text("@")], None, 0.0, none);
        assert_eq!((bytes(&program), picker.is_none()), ("@\x1b[D@".into(), true));
        // A paste or an IME commit holding `@@` is one event: typed (pasted) as it is, never the trigger.
        for e in [Event::Paste("a@@b".into()), text("@@"), Event::Ime(egui::ImeEvent::Commit("@@".into()))] {
            let (program, picker, armed) = split(vec![e.clone()], None, 0.0, none);
            assert_eq!((program, picker.is_none(), armed), (vec![e], true, None));
        }
        let (_, picker, _) = split(vec![text("@"), Event::Paste("x".into()), text("@")], None, 0.0, none);
        assert!(picker.is_none(), "a paste between them ends the first");
    }

    #[test]
    fn the_shortcut_opens_it_and_types_nothing() {
        let shortcut = |e: &Event| matches!(e, Event::Key { key: Key::Num2, modifiers, .. } if modifiers.ctrl && modifiers.shift);
        let (program, picker, _) = split(vec![text("a"), press(Key::Num2, Modifiers::CTRL | Modifiers::SHIFT), text("b")], None, 0.0, shortcut);
        assert_eq!((bytes(&program), picker), ("a".into(), Some(vec![text("b")])));
        assert_eq!(shortcuts::describe(&shortcuts::default_of("mentionInTerminal")).as_deref(), Some("Ctrl Shift 2"));
        assert!(!shortcuts::typed(Key::Num2, Modifiers::CTRL | Modifiers::SHIFT), "a terminal never types it: it reaches the window");
    }

    // BUGS #105: in the program of a selected extension terminal's card the hook takes the shortcut (it opens the picker
    // and is not typed), then, while the picker is open, every key but the modifiers; elsewhere it takes nothing.
    #[cfg(windows)]
    #[test]
    fn the_hook_takes_the_shortcut_and_the_open_pickers_keys_in_a_cards_program() {
        // BUGS #625: the side arrows too, which open and fold a notebook.
        for (vk, want) in [(0x25, Key::ArrowLeft), (0x27, Key::ArrowRight)] {
            assert!(matches!(event_of(vk, || None), Some(Event::Key { key, .. }) if key == want));
        }
        use super::hook::{Heard, decide, event_of};
        assert!(decide(7, 0, None, 0x32, true, true, || None).is_none(), "not a selected card's program");
        assert!(matches!(decide(7, 0, Some("c"), 0x32, true, true, || None), Some(Some(Heard::Open(c))) if c == "c"));
        assert!(decide(7, 0, Some("c"), 0x41, true, false, || None).is_none(), "another key is the program's");
        assert!(matches!(decide(7, 7, Some("c"), 0x28, true, false, || event_of(0x28, || None)), Some(Some(Heard::Key(Event::Key { key: Key::ArrowDown, .. })))));
        assert!(matches!(decide(7, 7, Some("c"), 0x41, true, false, || event_of(0x41, || Some("a".into()))), Some(Some(Heard::Key(Event::Text(t)))) if t == "a"));
        assert!(matches!(decide(7, 7, Some("c"), 0x41, false, false, || None), Some(None)), "its key up is not the program's either");
        assert!(decide(7, 7, Some("c"), 0x10, true, false, || None).is_none(), "Shift goes on: it would stay down in the program");
        assert!(event_of(0x41, || Some("\u{1}".into())).is_none(), "Ctrl with a letter makes no text");
    }

    #[test]
    fn the_mention_is_typed_as_the_composers_tag_in_one_paste() {
        let t = |name: &str, kind| Target { name: name.into(), kind, glyph: "", color: None, id: String::new(), inside: None };
        let agent = typed("w", Act::Mention(0), &[t("Receiver", "agent")]).unwrap();
        assert_eq!(agent, "<orkestri-canvas-agent name=\"Receiver\" /> ");
        // Bracketed when the program asked for it (Claude Code, Codex), plain otherwise; never a line end.
        assert_eq!(paste_bytes(&agent, true), "\x1b[200~<orkestri-canvas-agent name=\"Receiver\" /> \x1b[201~");
        assert_eq!(paste_bytes(&agent, false), agent);
        assert_eq!(typed("w", Act::Mention(0), &[t("plano", "note")]).unwrap(), "<orkestri-canvas-note name=\"plano\" /> ");
        assert_eq!(typed("w", Act::Mention(0), &[t("Docs", "portal")]).unwrap(), "<orkestri-canvas-portal name=\"Docs\" /> ");
        assert_eq!(typed("w", Act::Mention(0), &[t("Equipe \"A\"", "group")]).unwrap(), "<orkestri-canvas-group name=\"Equipe &quot;A&quot;\" /> ");
        assert!(!typed("w", Act::Mention(0), &[t("Área 1", "item")]).unwrap().contains(['\r', '\n']));
        // The skill already explains every one of them.
        let skill = &ork_core::skills::skills("orkestri").unwrap()[0].1;
        for tag in ["<orkestri-canvas-agent name=", "<orkestri-canvas-note name=", "<orkestri-canvas-portal name=", "<orkestri-canvas-item name=", "<orkestri-canvas-group name="] {
            assert!(skill.contains(tag), "{tag}");
        }
    }

    // BUGS #129 (owner, 2026-11-20): `@@` showed only the connections. The picker's rows are the composer's `@` menu's
    // for the same texts, portals module and targets: every heading in its order, the Indisponível rows as there, the
    // typed word filtering them all.
    #[test]
    fn the_picker_has_every_row_of_the_composers_menu() {
        let x = crate::texts::Texts::default();
        let t = |name: &str, kind| Target { name: name.into(), kind, glyph: "brain", color: None, id: String::new(), inside: None };
        let targets = [t("Codex", "agent"), t("Plano", "note")];
        let of = |list: Vec<Row>| list.into_iter().map(|r| (r.label, r.act)).collect::<Vec<_>>();
        let shown = |portals, word| of(rows(x, portals, &targets, word));
        for (portals, word) in [(true, ""), (false, ""), (true, "no")] {
            assert_eq!(shown(portals, word), of(composer::rows(x, portals, &targets, word)), "the composer's, for {portals} {word:?}");
        }
        let s = |k: &str| x.get(k).to_owned();
        assert_eq!(shown(true, ""), vec![
            (s("mention.terminals"), None), ("Codex".into(), Some(Act::Mention(0))),
            (s("mention.connections"), None), ("Plano".into(), Some(Act::Mention(1))),
            (s("mention.context"), None), (s("mention.prompts"), Some(Act::Prompts)), (s("mention.file"), Some(Act::File)),
            (s("mention.actions"), None), (s("mention.note"), Some(Act::Note)), (s("mention.portal"), Some(Act::Portal)),
            (s("mention.notifications"), Some(Act::Notifications)), (s("mention.computer"), Some(Act::Computer))]);
        assert!(!shown(false, "").iter().any(|r| r.1 == Some(Act::Portal)), "no Novo Portal while the portals are off");
        // BUGS #235: "Criar …" for the kinds whose module is on, after the actions.
        let made = of(composer::rows_with(x, true, &targets, "", &["tasks", "device"], &[], &composer::Roles::default()));
        assert_eq!(made[made.len() - 3..], [(s("mention.create"), None), (format!("{} {}", s("mention.createOne"), s("modules.tasks")), Some(Act::Create("tasks"))),
            (format!("{} {}", s("mention.createOne"), s("modules.device")), Some(Act::Create("device")))]);
        // BUGS #425: past three, the section is one row until a word is typed; the apps are "Usar …".
        let many = ["tasks", "checklist", "calendar", "device"];
        let apps = [("WordCraft".to_owned(), "file-text")];
        let folded = of(composer::rows_with(x, true, &targets, "", &many, &apps, &composer::Roles::default()));
        assert_eq!(folded[folded.len() - 4..], [(s("mention.create"), None), (format!("{}…", s("mention.createOne")), Some(Act::More(0))),
            (s("mention.apps"), None), (format!("{} WordCraft", s("mention.useOne")), Some(Act::App(0)))]);
        let word = s("mention.createOne").to_lowercase();
        assert_eq!(of(composer::rows_with(x, true, &targets, &word, &many, &apps, &composer::Roles::default())).iter().filter(|r| matches!(r.1, Some(Act::Create(_)))).count(), 4);
        assert_eq!(shown(true, "not"), vec![(s("mention.actions"), None), (s("mention.note"), Some(Act::Note)), (s("mention.notifications"), Some(Act::Notifications))]);
    }

    // BUGS #129: what each row types into the program (one paste, no line end): a mention its tag, Nova Nota and Novo
    // Portal the composer's request to the agent, Arquivo the paths picked; the rows that open a panel and an
    // Indisponível row type nothing.
    #[test]
    fn each_row_types_what_the_composer_sends_for_it() {
        let targets = [Target { name: "Codex".into(), kind: "agent", glyph: "", color: None, id: String::new(), inside: None }];
        let of = |act| typed("w", act, &targets);
        assert_eq!(of(Act::Mention(0)).as_deref(), Some("<orkestri-canvas-agent name=\"Codex\" /> "));
        assert_eq!(of(Act::Note).as_deref(), Some("<orkestri-new-note /> "));
        assert_eq!(of(Act::Portal).as_deref(), Some("<orkestri-new-portal /> "));
        for act in [Act::Prompts, Act::File, Act::Notifications, Act::Unavailable, Act::Mention(1)] {
            assert_eq!(of(act), None, "{act:?}");
        }
        let skill = &ork_core::skills::skills("orkestri").unwrap()[0].1;
        assert!(skill.contains("<orkestri-new-note />") && skill.contains("<orkestri-new-portal />"), "the agent knows the requests");
        // Arquivo: each path picked, in double quotes when it holds a space; a dialog closed with none types nothing.
        assert_eq!(paths(&json!([r"C:\a\b.txt", r"C:\my files\c d.png"]), None).as_deref(), Some(r#"C:\a\b.txt "C:\my files\c d.png" "#));
        assert_eq!(paths(&json!([]), None), None);
        assert_eq!(paths(&serde_json::Value::Null, None), None);
        // BUGS #138: a WSL terminal is given the paths as Linux names them.
        assert_eq!(paths(&json!([r"C:\a\b.txt", r"C:\my files\c d.png"]), Some("Ubuntu")).as_deref(), Some(r#"/mnt/c/a/b.txt "/mnt/c/my files/c d.png" "#));
    }

    // BUGS #129: the longer list keeps the picker's place (under the cursor, over it when only there it fits) and, when
    // it fits on neither side, takes the roomier one, as tall as the window lets it be: it scrolls there.
    #[test]
    fn a_list_taller_than_the_room_scrolls_on_the_roomier_side() {
        let window = Rect::from_min_max(Pos2::ZERO, Pos2::new(1000.0, 600.0));
        let cell = |y: f32| Rect::from_min_size(Pos2::new(100.0, y), Vec2::new(8.0, 16.0));
        let at = |top: f32, bottom: f32| Rect::from_min_max(Pos2::new(100.0, top), Pos2::new(100.0 + WIDTH, bottom));
        assert_eq!(at_cell(cell(100.0), window, 300.0), at(120.0, 420.0), "under the cursor");
        assert_eq!(at_cell(cell(500.0), window, 300.0), at(196.0, 496.0), "over it");
        assert_eq!(at_cell(cell(400.0), window, 450.0), at(4.0, 396.0));
        assert_eq!(at_cell(cell(100.0), window, 700.0), at(120.0, 596.0));
    }
}
