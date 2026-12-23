// Own (owner request 2026-11-19, BUGS #84): focus mode (the Electron Orkestri has none). A double press on a card's
// title bar, or the "Modo foco" key of Settings › Atalhos, gives the card the whole window, over the sidebar and the
// bars, its content at 100% whatever the canvas zoom. The canvas (or the simple view) is not drawn meanwhile, so it is
// back as it was (pan, zoom, selection) when the mode ends. The bars come back while the pointer is near their edge
// (`reveal`): the top brings the card's title bar and, under it, the window's controls, the tool bar and the card's own
// bar; the left brings the sidebar. One Escape stays the card's (its terminal, its page, its program); two within
// DOUBLE_ESC end the mode, as do a double press on the title bar, the key again and any X: the card's or the window's
// (owner request 2026-12-23, BUGS #652: it never closes the card, nor Orkestri).
use crate::App;
use crate::settings::shortcuts as keymap;
use eframe::egui::{self, Event, Id, Key, Order, PointerButton, Pos2, Rect, Sense, UiBuilder, Vec2};
use std::cell::RefCell;

/// Two Escapes at most this far apart (seconds) end focus mode.
const DOUBLE_ESC: f64 = 0.4;
/// How near the window's top or left edge (px) the pointer brings the bars of that edge.
const EDGE: f32 = 4.0;
/// How deep the top bars reach under the card's title bar: the card's own bar at 56, 35.75 tall, and a margin.
const BARS: f32 = 104.0;
/// Own (BUGS #289): the margin around a card in focus mode not in the whole window.
const MARGIN: f32 = 24.0;

#[derive(Default)]
pub struct Focus {
    /// The card in focus mode: (workspace, node).
    card: Option<(String, String)>,
    /// The card whose title bar was just pressed twice: it takes the window next frame, once the canvas or the simple
    /// view has seen the press end (a drag of its header is over).
    next: Option<(String, String, Rect)>,
    /// When the last Escape came (`clock`).
    last_escape: Option<f64>,
    /// Own (owner request 2026-11-25, BUGS #289): the card fills the whole window (the button above it); off, it sits
    /// under the top bar, which stays, with a margin around it.
    full: bool,
    /// Where the card was on the canvas and when it took the window: it grows from there.
    from: Option<Rect>,
    since: f64,
    /// The bars of the top edge, of the left edge, are shown.
    top: bool,
    left: bool,
    /// Held while focus mode is on: dropped, the hook goes.
    _hook: Option<hook::Hook>,
}

impl Focus {
    pub fn on(&self) -> bool {
        self.card.is_some()
    }
}

/// What an X says in focus mode.
pub fn leave_tip(app: &App) -> &'static str {
    crate::cards::tools::pick(app, "Sair do modo foco", "Leave focus mode")
}

/// A card painted last frame (`cards::paint`): its workspace and node, its title bar on screen, whether it is selected.
struct Painted {
    workspace: String,
    node: String,
    header: Rect,
    rect: Rect,
    selected: bool,
}

thread_local! {
    static PAINTED: RefCell<Vec<Painted>> = const { RefCell::new(Vec::new()) };
}

/// `cards::paint` tells every card it paints: the ones on screen with a title bar are remembered for the next frame.
pub fn painted(ui: &egui::Ui, card: &crate::cards::Card) {
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default();
    if matches!(kind, "band" | "textBlock") || !card.rect.intersect(ui.clip_rect()).is_positive() {
        return;
    }
    let header = Rect::from_min_size(card.rect.min, Vec2::new(card.rect.width(), crate::canvas::header_height(kind) as f32 * card.zoom));
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    PAINTED.with_borrow_mut(|p| p.push(Painted { workspace: card.workspace_id.to_owned(), node, header, rect: card.rect, selected: card.selected }));
}

/// Seconds on one clock for the presses egui reads and those the hook sees.
fn clock() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// Whether an Escape at `at` is the second of two within DOUBLE_ESC; a second one starts no new pair.
fn second(last: &mut Option<f64>, at: f64) -> bool {
    let twice = last.is_some_and(|t| at - t <= DOUBLE_ESC);
    *last = if twice { None } else { Some(at) };
    twice
}

/// Whether the bars of an edge show: the pointer within EDGE of it brings them; they stay while it is within `reach`
/// of it (as deep as they go) or over a menu or a box (`held`). No pointer (out of the window, or over a page or a
/// program's window) hides them.
fn reveal(shown: bool, distance: Option<f32>, reach: f32, held: bool) -> bool {
    distance.is_some_and(|d| d <= EDGE || (shown && (d <= reach || held)))
}

fn enter(app: &mut App, ctx: &egui::Context, workspace: &str, node: &str, from: Option<Rect>) {
    app.focus = Focus { card: Some((workspace.to_owned(), node.to_owned())), from, since: clock(), _hook: hook::Hook::start(ctx), ..Default::default() };
    // A terminal takes the keyboard (a name being typed in its title then closes unchanged).
    let terminal = app.store.state.workspaces.iter().filter(|w| w["id"] == workspace).flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .find(|n| n["id"] == node).and_then(|n| n["content"]["terminal"]["id"].as_str()).map(crate::terminal_view::focus_id);
    if let Some(screen) = terminal {
        ctx.memory_mut(|m| m.request_focus(screen));
    }
}

/// Focus mode's part of a frame, before the canvas or the simple view: false when the mode is off (they are drawn as
/// usual), true when it drew the card over the whole `window` and the bars the pointer brought.
pub fn ui(app: &mut App, ui: &mut egui::Ui, window: Rect) -> bool {
    let ctx = ui.ctx().clone();
    let painted = PAINTED.take();
    let boxed = keymap::boxed(app, &ctx);
    let mut leave = false;
    if let Some((workspace, node, from)) = app.focus.next.take() {
        enter(app, &ctx, &workspace, &node, Some(from));
    }
    // The key: the selected card takes the window, or gives it back.
    for (key, m) in keymap::presses(&ctx) {
        if boxed || keymap::action_of(key, m, &app.store.state.preferences) != Some("focusMode") {
            continue;
        }
        keymap::take(&ctx, key, m);
        match painted.iter().rev().find(|c| c.selected) {
            _ if app.focus.card.is_some() => leave = true,
            Some(c) => enter(app, &ctx, &c.workspace, &c.node, Some(c.rect)),
            None => {}
        }
    }
    // A double press on a card's title bar, where egui gives the press to the title bar itself (not to a button on it).
    if app.focus.card.is_none() && ctx.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)) {
        let hit = ctx.viewport(|v| {
            [v.hits.click, v.hits.drag].into_iter().flatten().filter_map(|w| Some((w.rect, v.prev_pass.widgets.order(w.id)?))).max_by_key(|(_, (l, i))| (l.order, *i)).map(|(r, _)| r)
        });
        if let Some(c) = painted.iter().rev().find(|c| Some(c.header) == hit) {
            app.focus.next = Some((c.workspace.clone(), c.node.clone(), c.rect));
            ctx.request_repaint();
        }
    }
    let Some((wid, id)) = app.focus.card.clone() else { return false };
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == wid.as_str() && app.active_id() == Some(wid.as_str()) && w["readOnly"] != true).cloned();
    let Some((ws, node)) = ws.and_then(|ws| Some((ws.clone(), ws["nodes"].as_array()?.iter().find(|n| n["id"] == id.as_str())?.clone()))) else {
        app.focus = Focus::default(); // another workspace or floor is shown, or the card is gone
        return false;
    };

    // Escape: egui's presses (a terminal, a note), and those the hook saw (a page, a program); two in a row leave.
    let now = clock();
    let mut escapes = hook::presses();
    if !boxed {
        let n = ctx.input(|i| i.events.iter().filter(|e| matches!(e, Event::Key { key: Key::Escape, pressed: true, repeat: false, .. })).count());
        escapes.extend(std::iter::repeat_n(now, n));
    }
    for at in escapes {
        leave |= second(&mut app.focus.last_escape, at);
    }
    hook::PROGRAM.store(app.extensions.window(&id).and_then(|w| w.running.as_ref()).map_or(0, |(r, _)| r.pid()), std::sync::atomic::Ordering::Relaxed);

    let t = app.theme;
    let kind = node["content"]["kind"].as_str().unwrap_or_default().to_owned();
    let h = crate::canvas::header_height(&kind) as f32;
    let mut p = ctx.input(|i| i.pointer.latest_pos());
    // Over a page or a program's window egui has no pointer: while bars show, the system's is read (10 times a second
    // until it leaves them), so going from one bar to the next over the page keeps them.
    if p.is_none() && (app.focus.top || app.focus.left) {
        p = hook::pointer(ctx.pixels_per_point()).filter(|p| window.contains(*p));
        if p.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    let held = p.is_some_and(|p| ctx.layer_id_at(p).is_some_and(|l| l.order != Order::Background));
    // Not in the whole window, the top bar stays (BUGS #289).
    let full = app.focus.full;
    app.focus.top = !full || reveal(app.focus.top, p.map(|p| p.y - window.top()), h + BARS, held);
    app.focus.left = reveal(app.focus.left, p.map(|p| p.x - window.left()), app.shell.width + EDGE, held);
    let ease = crate::ui::motion::ease;
    let top = ctx.animate_bool_with_time_and_easing(Id::NULL.with("ork-focus-top"), app.focus.top, crate::ui::motion::DURATION, ease);
    let left = ctx.animate_bool_with_time_and_easing(Id::NULL.with("ork-focus-left"), app.focus.left, crate::ui::motion::DURATION, ease);

    // The card, its title bar above the window until the top bars come (it slides in, the card keeps its size); not in
    // the whole window, under the top bar with a margin. It grows there from where it was on the canvas (BUGS #289).
    let target = if full {
        Rect::from_min_size(Pos2::new(window.left(), window.top() - h * (1.0 - top)), Vec2::new(window.width(), window.height() + h))
    } else {
        // Own (owner report 2026-11-25, BUGS #301): a margin to press beside it (a twelfth of the width, at least MARGIN).
        let (side, below) = ((window.width() / 12.0).max(MARGIN), (window.height() / 16.0).max(MARGIN));
        Rect::from_min_max(Pos2::new(window.left() + side, window.top() + BARS), Pos2::new(window.right() - side, window.bottom() - below))
    };
    let grow = ease(((clock() - app.focus.since) / 0.3).clamp(0.0, 1.0) as f32);
    if grow < 1.0 {
        ctx.request_repaint();
    }
    let r = match app.focus.from {
        Some(from) if grow < 1.0 => Rect::from_min_max(from.min.lerp(target.min, grow), from.max.lerp(target.max, grow)),
        _ => target,
    };
    ui.painter().rect_filled(window, 0.0, t.background); // opaque: nothing of the canvas, no other page cut out over it
    let w = &mut ui.new_child(UiBuilder::new().max_rect(window));
    w.set_clip_rect(window);
    // What the card's own widgets do not take is the card's (not the strip that moves the window); its title bar moves
    // the window, and a double press on it leaves.
    w.interact(window, Id::NULL.with("ork-focus-card"), Sense::click());
    let head = Rect::from_min_size(r.min, Vec2::new(r.width(), h));
    let bar = w.interact(head, Id::NULL.with("ork-focus-head"), Sense::click_and_drag());
    if bar.drag_started() {
        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    leave |= bar.double_clicked();
    // Outside the card (its margin, under the bars), a press gives the window back; not one on a menu, a box or the
    // button that gives the card the whole window (BUGS #301: it did not leave; BUGS #449: #443 had read the owner's
    // "sempre sai" backwards and taken it away).
    let toggle = Rect::from_min_size(Pos2::new(r.right() - 28.0, r.top() - 32.0), Vec2::splat(26.0)).expand(4.0);
    let pressed_out = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten())
        .is_some_and(|p| window.contains(p) && !r.contains(p) && !toggle.contains(p) && p.y > window.top() + BARS - 8.0 && ctx.layer_id_at(p).is_none_or(|l| l.order == Order::Background));
    leave |= !full && grow >= 1.0 && pressed_out;
    app.canvas.paper(app, w, &node, r, 1.0, true);
    crate::cards::paint(app, w, &crate::cards::Card { workspace_id: &wid, node: &node, rect: r, zoom: 1.0, selected: true });
    // Own (BUGS #652): the card's X leaves the mode. The request was left for the canvas, which deleted the card once back.
    leave |= crate::cards::asked_delete(&ctx).is_some();
    // A page or a program's window at the window's edge would keep the pointer from Orkestri: a strip of paper stays
    // (at the top only when no address bar is there).
    if matches!(kind.as_str(), "portal" | "appWindow") {
        if !app.focus.top && (kind == "appWindow" || node["content"]["portal"]["chromeHidden"] == true) {
            w.painter().rect_filled(Rect::from_min_size(window.min, Vec2::new(window.width(), EDGE)), 0.0, t.background);
        }
        if !app.focus.left {
            w.painter().rect_filled(Rect::from_min_size(window.min, Vec2::new(EDGE, window.height())), 0.0, t.background);
        }
    }
    // The other portals keep their pages, hidden (a page is closed when its card is not drawn).
    let mut hidden = ui.new_child(UiBuilder::new().max_rect(window));
    hidden.set_clip_rect(Rect::from_min_size(window.min, Vec2::ZERO));
    for other in ws["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "portal" && n["id"] != id.as_str()) {
        crate::cards::paint(app, &mut hidden, &crate::cards::Card { workspace_id: &wid, node: other, rect: window, zoom: 1.0, selected: false });
    }

    // The button between the card in the window and in the whole window (BUGS #289).
    if top > 0.0 && grow >= 1.0 {
        let b = Rect::from_min_size(Pos2::new(if full { window.right() - MARGIN - 28.0 } else { r.right() - 28.0 }, if full { window.top() + h + crate::theme::TITLEBAR_HEIGHT + 8.0 } else { r.top() - 32.0 }), Vec2::splat(26.0));
        let tip = if full { crate::cards::tools::pick(app, "Sair da tela toda", "Leave the whole window") } else { crate::cards::tools::pick(app, "Tela toda", "Whole window") };
        let hit = w.interact(b, Id::NULL.with("ork-focus-full"), Sense::click()).on_hover_text(tip);
        crate::draw::rounded(w, b, 6.0, if hit.hovered() { t.bg_hover } else { t.bg }, egui::Stroke::new(1.0, t.border));
        app.glyphs.paint(w, if full { "minimize-2" } else { "maximize-2" }, b.center() - Vec2::splat(7.0), 14.0, 2.0, t.fg_muted);
        if hit.clicked() {
            app.focus.full = !full;
            app.focus.from = Some(r);
            app.focus.since = clock();
        }
    }
    if top > 0.0 {
        let band = Rect::from_min_max(Pos2::new(window.left(), if full { window.top() + h * top } else { window.top() }), window.max);
        let mut bars = crate::ui::dimmed(w, top);
        crate::shell::main_controls(app, &mut bars, band, band);
        // The window's buttons have no paper of their own: on glass, as the other floating controls (over a program's
        // window a glyph alone would not cut it).
        let caption = Rect::from_min_size(Pos2::new(band.right() - crate::shell::CAPTION_WIDTH, band.top()), Vec2::new(crate::shell::CAPTION_WIDTH, crate::theme::TITLEBAR_HEIGHT));
        crate::draw::glass(&bars, caption, &t);
        leave |= crate::shell::caption_buttons_in_focus(app, &mut bars, band);
        leave |= crate::canvas::focus::bars(app, &mut bars, band, &id, ws["simpleView"]["mode"] == "simple");
    }
    if left > 0.0 {
        let width = app.shell.width;
        let side = Rect::from_min_size(Pos2::new(window.left() - width * (1.0 - left), window.top()), Vec2::new(width, window.height()));
        w.painter().rect_filled(side, 0.0, t.background); // under the sidebar's translucent paper
        crate::shell::sidebar(app, w, side);
    }
    if leave {
        app.focus = Focus::default();
    }
    true
}

/// The Escapes Orkestri's own input never gets in focus mode: those that go to a portal's page (a window of its own
/// inside Orkestri's) or to a window app's program (another process's window). A low-level keyboard hook on a thread of
/// its own, only while focus mode is on; it looks at Escape alone and lets every key through. And the system's pointer.
// Own (BUGS #353): Linux: no portal or app window takes the keyboard from Orkestri's own window yet, so nothing is
// missed: no hook, the same calls.
#[cfg(unix)]
pub(crate) mod hook {
    use std::sync::atomic::AtomicU32;
    pub static PROGRAM: AtomicU32 = AtomicU32::new(0);
    pub struct Hook;
    impl Hook {
        pub fn start(_ctx: &eframe::egui::Context) -> Option<Hook> {
            None
        }
    }
    pub fn pointer(_ppp: f32) -> Option<eframe::egui::Pos2> {
        None
    }
    pub fn presses() -> Vec<f64> {
        vec![]
    }
    pub fn missed(front_process: u32, program: u32, front_is_main: bool, focus_is_main: bool) -> bool {
        (program != 0 && front_process == program) || (front_is_main && !focus_is_main)
    }
}

#[cfg(windows)]
pub(crate) mod hook {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// The process of the card's program (a window app), 0 for none.
    pub static PROGRAM: AtomicU32 = AtomicU32::new(0);
    static PRESSES: Mutex<Vec<f64>> = Mutex::new(Vec::new());
    static CTX: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);
    /// Escape is held (the hook sees each repeat as a press).
    static DOWN: AtomicBool = AtomicBool::new(false);

    /// The hook's thread; dropped, it ends and the hook goes.
    pub struct Hook(u32);

    impl Hook {
        pub fn start(ctx: &eframe::egui::Context) -> Option<Hook> {
            *CTX.lock().unwrap() = Some(ctx.clone());
            PRESSES.lock().unwrap().clear();
            let (tell, told) = std::sync::mpsc::channel();
            std::thread::spawn(move || unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE); // the queue `Drop` posts to
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(escape), std::ptr::null_mut(), 0);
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

    /// The system's pointer in Orkestri's window, in points of `ppp` pixels.
    pub fn pointer(ppp: f32) -> Option<eframe::egui::Pos2> {
        let main = crate::bridge::WINDOW.load(Relaxed) as HWND;
        let mut at = POINT { x: 0, y: 0 };
        unsafe { (!main.is_null() && GetCursorPos(&mut at) != 0 && ScreenToClient(main, &mut at) != 0).then(|| eframe::egui::pos2(at.x as f32 / ppp, at.y as f32 / ppp)) }
    }

    /// The presses seen since the last call (`super::clock`).
    pub fn presses() -> Vec<f64> {
        std::mem::take(&mut *PRESSES.lock().unwrap())
    }

    /// Whether Orkestri's own input misses a key: the card's program is in front, or Orkestri is with the keyboard in a
    /// window of its own other than the main one (a page).
    pub fn missed(front_process: u32, program: u32, front_is_main: bool, focus_is_main: bool) -> bool {
        (program != 0 && front_process == program) || (front_is_main && !focus_is_main)
    }

    unsafe extern "system" fn escape(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        unsafe {
            if code == HC_ACTION as i32 && (*(lp as *const KBDLLHOOKSTRUCT)).vkCode == 0x1B {
                // VK_ESCAPE
                let pressed = matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if pressed && !DOWN.swap(true, Relaxed) {
                    let main = crate::bridge::WINDOW.load(Relaxed) as HWND;
                    let front = GetForegroundWindow();
                    let mut process = 0;
                    GetWindowThreadProcessId(front, &mut process);
                    let mut info: GUITHREADINFO = std::mem::zeroed();
                    info.cbSize = size_of::<GUITHREADINFO>() as u32;
                    let focus = if GetGUIThreadInfo(0, &mut info) != 0 { info.hwndFocus } else { std::ptr::null_mut() };
                    if missed(process, PROGRAM.load(Relaxed), !main.is_null() && front == main, focus == main) {
                        PRESSES.lock().unwrap().push(super::clock());
                        if let Some(ctx) = CTX.lock().unwrap().as_ref() {
                            ctx.request_repaint();
                        }
                    }
                } else if !pressed {
                    DOWN.store(false, Relaxed);
                }
            }
            CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
        }
    }

    #[cfg(test)]
    #[test]
    fn the_hook_counts_only_what_orkestri_misses() {
        assert!(missed(42, 42, false, false), "the card's program is in front");
        assert!(!missed(42, 0, false, false), "no program: another app in front");
        assert!(!missed(7, 42, false, false), "another app in front");
        assert!(missed(1, 0, true, false), "Orkestri in front, a page has the keyboard");
        assert!(!missed(1, 0, true, true), "Orkestri's own input has it");
        // The hook is set and goes again (it only reads Escape and passes every key on).
        let ctx = eframe::egui::Context::default();
        let hook = Hook::start(&ctx).expect("a low-level keyboard hook");
        drop(hook);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_escapes_in_a_row_leave_one_does_not() {
        let mut last = None;
        assert!(!second(&mut last, 10.0), "one Escape is the card's");
        assert!(second(&mut last, 10.25), "a second within 400 ms leaves");
        assert!(!second(&mut last, 10.5), "a third starts a new pair");
        assert!(!second(&mut last, 11.0), "too late: 500 ms after");
        assert!(second(&mut last, 11.375), "375 ms after the last one still counts");
    }

    #[test]
    fn the_bars_come_at_their_edge_and_go_when_the_pointer_leaves() {
        let reach = 132.0;
        assert!(reveal(false, Some(0.0), reach, false) && reveal(false, Some(EDGE), reach, false), "at the edge");
        assert!(!reveal(false, Some(EDGE + 1.0), reach, false), "not yet shown: only the edge brings them");
        assert!(reveal(true, Some(100.0), reach, false), "shown, they stay while the pointer is over them");
        assert!(!reveal(true, Some(reach + 1.0), reach, false), "below them they go");
        assert!(reveal(true, Some(400.0), reach, true), "over a menu or a box they stay");
        assert!(!reveal(false, Some(400.0), reach, true), "a menu alone does not bring them");
        assert!(!reveal(true, None, reach, false), "the pointer left the window, or went over a page");
    }

    #[test]
    fn ctrl_shift_f_is_the_key_of_focus_mode() {
        let press = keymap::Press { key: "f", ctrl: true, shift: true, alt: false, meta: false };
        assert_eq!(keymap::action_for(&press, &serde_json::json!({})), Some("focusMode"));
        assert_eq!(keymap::describe(&keymap::default_of("focusMode")).as_deref(), Some("Ctrl Shift F"));
    }
}
