#![cfg(windows)]
//! Own (owner request 2026-11-20, BUGS #119): the window of OrkestriSetup.exe and of the updater (`Orkestri.exe
//! --apply-update`, crates/desktop/src/updates.rs), in the introduction's look (paint.rs). One window for the whole run:
//! `run` makes it and hands a `Ui` to the work on a thread of its own, which `ask`s a screen (and waits for a button),
//! `show`s one or moves its bar (`progress`). Keyboard: Tab moves a visible focus, Enter presses it (else the pill),
//! Space presses it, Esc and the close box press the last button; a screen without buttons cannot be closed.
//! ponytail: the controls are painted, so a screen reader hears only the window title; child BUTTON windows if one must.
mod paint;
pub use paint::{SETUP, Screen, UPDATE, View};
use paint::{Canvas, Control, Layout, State};
use std::{cell::RefCell, sync::{Arc, Mutex, mpsc}};
use windows_sys::Win32::{Foundation::*, Graphics::{Dwm::*, Gdi::*}, System::LibraryLoader::GetModuleHandleW, UI::{Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*}};

/// Portuguese, or English when the Windows UI language is English.
pub fn t(pt: &'static str, en: &'static str) -> &'static str {
    if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 0x09 { en } else { pt }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

const SYNC: u32 = WM_APP;
const END: u32 = WM_APP + 1;
const STYLE: WINDOW_STYLE = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;

/// What the work set for the window to take.
#[derive(Default)]
struct Shared {
    screen: Screen,
    serial: u64,
    asking: bool,
}

/// The window, for the work that drives it.
pub struct Ui {
    hwnd: usize,
    shared: Arc<Mutex<Shared>>,
    answers: mpsc::Receiver<(i32, bool)>,
}

impl Ui {
    fn change(&self, f: impl FnOnce(&mut Shared)) {
        f(&mut self.shared.lock().unwrap());
        unsafe { PostMessageW(self.hwnd as HWND, SYNC, 0, 0) };
    }
    pub fn show(&self, screen: Screen) {
        self.change(|s| { s.screen = screen; s.serial += 1; s.asking = false });
    }
    /// Shows `screen` and waits for one of its buttons: (its answer, whether the check box is ticked).
    pub fn ask(&self, screen: Screen) -> (i32, bool) {
        while self.answers.try_recv().is_ok() {}
        self.change(|s| { s.screen = screen; s.serial += 1; s.asking = true });
        self.answers.recv().unwrap_or((0, false))
    }
    /// The window, as the owner of a system box (0 without one).
    pub fn hwnd(&self) -> usize {
        self.hwnd
    }
    pub fn progress(&self, at: f32, step: &str) {
        self.change(|s| { s.screen.progress = Some(at); s.screen.step = step.into() });
    }
}

struct Win {
    hwnd: HWND,
    view: View,
    scale: f32,
    serial: u64,
    shared: Arc<Mutex<Shared>>,
    answer: mpsc::Sender<(i32, bool)>,
    screen: Screen,
    layout: Layout,
    base: Canvas,
    st: State,
    ticking: bool,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

/// The window's state, unless a call of Windows re-entered while it is in use (the message is then left as it is).
fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f))
}

/// The window's scale: its monitor's (96 dpi is 1), or ORK_SETUP_SCALE (tools/setup-shots.py).
fn scale_of(hwnd: HWND) -> f32 {
    std::env::var("ORK_SETUP_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0)
}

fn colorref(rgb: u32) -> u32 {
    (rgb & 0xff) << 16 | (rgb & 0xff00) | rgb >> 16
}

impl Win {
    fn relayout(&mut self) {
        self.layout = paint::layout(self.view, &self.screen, self.scale);
        self.base = paint::base(self.view, &self.layout, self.scale);
    }

    fn redraw(&self) {
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    /// Takes what the work changed. True for the first screen: the window shows then.
    fn sync(&mut self) -> bool {
        let first = self.serial == 0;
        let shared = self.shared.lock().unwrap();
        if shared.serial != self.serial {
            self.serial = shared.serial;
            self.screen = shared.screen.clone();
            drop(shared);
            self.st = State::default();
            self.relayout();
        } else {
            (self.screen.progress, self.screen.step) = (shared.screen.progress, shared.screen.step.clone());
        }
        if self.screen.progress.is_some() && !self.ticking {
            self.ticking = true;
            unsafe { SetTimer(self.hwnd, 1, 16, None) };
        }
        self.redraw();
        first && self.serial != 0
    }

    fn tick(&mut self) {
        match self.screen.progress {
            Some(p) if p < 0.0 => self.st.phase += 0.016 / 1.4,
            Some(p) => self.st.shown = paint::ease(self.st.shown, p),
            None => {}
        }
        if self.screen.progress.is_none_or(|p| p >= 0.0 && self.st.shown == p) {
            self.ticking = false;
            unsafe { KillTimer(self.hwnd, 1) };
        }
        self.redraw();
    }

    fn hit(&self, l: LPARAM) -> Option<usize> {
        let (x, y) = ((l & 0xffff) as i16 as f32 / self.scale, (l >> 16 & 0xffff) as i16 as f32 / self.scale);
        self.layout.controls.iter().position(|(r, _)| r.holds(x, y))
    }

    /// Presses control `i`: an answer goes to the work, the box toggles; a link answers the address to open.
    fn press(&mut self, i: usize) -> Option<String> {
        self.redraw();
        match self.layout.controls.get(i)?.1 {
            Control::Check => self.st.checked = !self.st.checked,
            Control::Link => return self.screen.link.as_ref().map(|l| l.1.clone()),
            Control::Button(b) => {
                let mut shared = self.shared.lock().unwrap();
                if shared.asking {
                    shared.asking = false;
                    let _ = self.answer.send((self.screen.buttons[b].0, self.st.checked));
                }
            }
        }
        None
    }

    /// Esc and the close box: the last button, when there is one.
    fn cancel(&mut self) -> Option<String> {
        let last = self.layout.controls.len().checked_sub(1)?;
        matches!(self.layout.controls[last].1, Control::Button(_)).then(|| self.press(last)).flatten()
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Option<String> {
        let n = self.layout.controls.len();
        let pill = self.layout.controls.iter().position(|c| c.1 == Control::Button(0));
        match key {
            VK_TAB if n > 0 => {
                let back = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                self.st.focus = Some(match (self.st.focus, back) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                });
                self.redraw();
                None
            }
            VK_RETURN => match self.st.focus {
                Some(i) if self.layout.controls[i].1 != Control::Check => self.press(i),
                _ => pill.and_then(|i| self.press(i)),
            },
            VK_SPACE => self.st.focus.and_then(|i| self.press(i)),
            VK_ESCAPE => self.cancel(),
            _ => None,
        }
    }

    fn pixels(&self) -> Canvas {
        paint::frame(&self.base, &self.screen, &self.layout, &self.st)
    }
}

fn open(url: String) {
    let (verb, url) = (wide("open"), wide(&url));
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

fn draw(dc: HDC) {
    if let Some(c) = with(|win| win.pixels()) {
        let (w, h) = (c.w as i32, c.h as i32);
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, c.px.as_ptr() as _, &info, DIB_RGB_COLORS);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            SYNC => {
                if with(Win::sync) == Some(true) {
                    ShowWindow(hwnd, SW_SHOWNORMAL);
                }
            }
            END => _ = DestroyWindow(hwnd),
            WM_DESTROY => PostQuitMessage(0),
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                draw(BeginPaint(hwnd, &mut ps));
                EndPaint(hwnd, &ps);
            }
            WM_PRINTCLIENT => draw(w as HDC), // PrintWindow (tools/setup-shots.py)
            WM_TIMER => _ = with(Win::tick),
            WM_MOUSEMOVE => {
                with(|win| {
                    let hover = win.hit(l);
                    if hover != win.st.hover {
                        win.st.hover = hover;
                        win.redraw();
                    }
                });
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut track);
            }
            WM_MOUSELEAVE => _ = with(|win| { win.st.hover = None; win.redraw() }),
            WM_SETCURSOR if (l & 0xffff) as u32 == HTCLIENT => {
                let hand = with(|win| win.st.hover.is_some()).unwrap_or(false);
                SetCursor(LoadCursorW(std::ptr::null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
                return 1;
            }
            WM_LBUTTONDOWN => {
                with(|win| { win.st.pressed = win.hit(l); win.st.focus = None; win.redraw() });
                SetCapture(hwnd);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                if let Some(url) = with(|win| {
                    let pressed = win.st.pressed.take();
                    win.redraw();
                    pressed.filter(|i| win.hit(l) == Some(*i)).and_then(|i| win.press(i))
                }).flatten() {
                    open(url);
                }
            }
            WM_KEYDOWN => {
                if let Some(url) = with(|win| win.key(w as VIRTUAL_KEY)).flatten() {
                    open(url);
                }
            }
            WM_CLOSE => _ = with(Win::cancel),
            WM_DPICHANGED => {
                if std::env::var_os("ORK_SETUP_SCALE").is_none() {
                    with(|win| { win.scale = (w >> 16 & 0xffff) as f32 / 96.0; win.relayout(); win.redraw() });
                }
                let r = &*(l as *const RECT);
                SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}

/// Sizes the window for `scale` and centres it on its monitor's work area.
fn place(hwnd: HWND, view: View, scale: f32) {
    unsafe {
        let mut r = RECT { left: 0, top: 0, right: (view.w * scale).round() as i32, bottom: (view.h * scale).round() as i32 };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, GetDpiForWindow(hwnd));
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
        let (work, w, h) = (info.rcWork, r.right - r.left, r.bottom - r.top);
        SetWindowPos(hwnd, std::ptr::null_mut(), work.left + (work.right - work.left - w) / 2, work.top + (work.bottom - work.top - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Opens the window (shown with the first screen), runs `work` on a thread of its own with it, closes it when the work
/// ends and answers what the work answered (1 if it panicked).
pub fn run(view: View, work: impl FnOnce(&Ui) -> i32 + Send) -> i32 {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (answer, answers) = mpsc::channel();
    let hwnd = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide("OrkestriWindow");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as _), // the icon group 1 of the exe (icon_res.rs)
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(colorref(paint::GROUND)),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("Orkestri").as_ptr(), STYLE, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
        // A dark title bar in the ground's colour (Windows 11; Windows 10 takes only the dark mode, 19 before 20H1).
        let dark: i32 = 1;
        if DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, &dark as *const i32 as _, 4) != 0 {
            DwmSetWindowAttribute(hwnd, 19, &dark as *const i32 as _, 4);
        }
        for (attribute, rgb) in [(DWMWA_CAPTION_COLOR, paint::GROUND), (DWMWA_TEXT_COLOR, paint::LAVENDER), (DWMWA_BORDER_COLOR, paint::PLUM)] {
            DwmSetWindowAttribute(hwnd, attribute as u32, &colorref(rgb) as *const u32 as _, 4);
        }
        place(hwnd, view, scale_of(hwnd));
        place(hwnd, view, scale_of(hwnd)); // again if centring moved it to a monitor of another scale
        hwnd
    };
    if hwnd.is_null() {
        // No window (nowhere to show one): the work runs all the same, its questions answered with no button.
        drop(answer);
        return work(&Ui { hwnd: 0, shared, answers });
    }
    let screen = Screen::default();
    let scale = scale_of(hwnd);
    let layout = paint::layout(view, &screen, scale);
    let base = paint::base(view, &layout, scale);
    WIN.set(Some(Win { hwnd, view, scale, serial: 0, shared: shared.clone(), answer, screen, layout, base, st: State::default(), ticking: false }));
    let ui = Ui { hwnd: hwnd as usize, shared, answers };
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            struct End(usize);
            impl Drop for End {
                fn drop(&mut self) {
                    unsafe { PostMessageW(self.0 as HWND, END, 0, 0) };
                }
            }
            let _end = End(ui.hwnd);
            work(&ui)
        });
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        worker.join().unwrap_or(1)
    })
}

/// Waits, at most `ms`, until `child` shows a window (or has ended): the update window stays until the new version is
/// on the screen.
pub fn wait_window(child: &mut std::process::Child, ms: u64) {
    unsafe extern "system" fn other(h: HWND, pid: LPARAM) -> windows_sys::core::BOOL {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(h, &mut owner) };
        (owner != pid as u32 || unsafe { IsWindowVisible(h) } == 0) as _
    }
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    while std::time::Instant::now() < end && matches!(child.try_wait(), Ok(None)) && unsafe { EnumWindows(Some(other), child.id() as LPARAM) } != 0 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
