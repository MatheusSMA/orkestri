// Own (owner request 2026-11-19, BUGS item 59): the window of an app extension's program (VSCodium) inside its card,
// no server. The program's own top-level window is caught as it is created (a WinEvent hook on its process) and moved
// off every screen before it is first shown, then its caption and frame are stripped and it is kept over the card's
// body, right above Orkestri's window, cut by a window region to what no egui shape covers (webview.rs `uncovered` and
// `place`, the portal's rules: off screen, under a menu, a dialog or a later card, the tilted canvas); hidden while its
// card is not painted or Orkestri is minimised.
// Chosen by measuring (docs/store.md, "Native windows in a card"): a parent or an owner in Orkestri's process attaches
// the two threads' input queues, and then even SWP_ASYNCWINDOWPOS waits for the program; unowned, a move and a show are
// posted and never wait. The calls that can wait (style, region) run, like everything done to that window, on a thread
// of its own: a hung program never stalls Orkestri.
// Own (owner request 2026-11-19, BUGS #69): Windows 11 paints the program window's system backdrop over its whole
// rectangle, uncut by the region: the program's picture was cut to the card, but a dark plate the card's size stayed
// over the sidebar and past the app's edge. The backdrop is switched off. The place reaches the window as the frame that
// paints the card is presented; the window is the card's body at every zoom (BUGS #96, #104).
use crate::App;
use eframe::egui::{self, LayerId, Rect, layers::ShapeIdx};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMSBT_NONE, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, SetWindowRgn};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Where the window goes: the card's body in pixels of Orkestri's client area ([x, y, width, height]; the window is
/// exactly that at every zoom, BUGS #96, #104), its region in the body (webview.rs `place`), the radius of the body's
/// bottom corners, and whether it shows at all.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Place {
    pub at: [i32; 4],
    pub region: Vec<[i32; 4]>,
    pub radius: i32,
    pub shown: bool,
    /// Own (BUGS #85): its card is selected: the window takes the mouse (otherwise the mouse goes through to Orkestri).
    pub input: bool,
}

#[derive(Default)]
struct Shared {
    place: Place,
    quit: bool,
    /// The program's main window once caught (0 before, or after it closed).
    window: isize,
    /// Own (BUGS #311): a window that was already open, taken into a card: how it was, to give it back as it was.
    saved: Option<Saved>,
}

/// Own (BUGS #311): a taken window as it was: its styles and place, and whether it was maximised.
#[derive(Clone, Copy)]
struct Saved {
    window: isize,
    style: i32,
    ex: i32,
    rect: RECT,
    zoomed: bool,
}

/// Gives a taken window back as it was: its frame, its place, no region, Windows' own corners and backdrop, shown.
unsafe fn give_back(s: Saved) {
    unsafe {
        let h = s.window as HWND;
        if IsWindow(h) == 0 {
            return;
        }
        SetWindowRgn(h, null_mut(), 1);
        SetWindowLongW(h, GWL_STYLE, s.style);
        SetWindowLongW(h, GWL_EXSTYLE, s.ex);
        let (round, border, frame, backdrop) = (0i32, 0xFFFF_FFFFu32, 0i32, 0i32); // DWMWCP_DEFAULT, DWMWA_COLOR_DEFAULT, DWMNCRP_USEWINDOWSTYLE, DWMSBT_AUTO
        DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &round as *const i32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, &border as *const u32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_NCRENDERING_POLICY as u32, &frame as *const i32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as u32, &backdrop as *const i32 as *const _, 4);
        let r = s.rect;
        SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS);
        ShowWindowAsync(h, if s.zoomed { SW_SHOWMAXIMIZED } else { SW_SHOWNA });
    }
}

/// Own (owner request 2026-11-26, BUGS #311): the windows taken into cards, by card.
static GRABS: Mutex<Vec<(String, Host)>> = Mutex::new(Vec::new());

/// Takes window `window` (already open, any program's) into card `card`: it leaves its place and the taskbar and lives
/// in the card until the card lets it go (`release`), which gives it back as it was. A card holds one window.
pub fn grab(card: &str, window: isize) {
    release(card);
    let host = unsafe {
        let h = window as HWND;
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let zoomed = IsZoomed(h) != 0;
        if IsIconic(h) != 0 || zoomed {
            ShowWindow(h, SW_RESTORE); // its place as a window, not minimised or maximised, is the one given back
        }
        GetWindowRect(h, &mut rect);
        let saved = Saved { window, style: GetWindowLongW(h, GWL_STYLE), ex: GetWindowLongW(h, GWL_EXSTYLE), rect, zoomed };
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        Host::start(pid, card, Some(saved))
    };
    GRABS.lock().unwrap().push((card.to_owned(), host));
}

/// The window taken into card `card`: Some(true) while it is open, Some(false) once it closed.
pub fn grabbed(card: &str) -> Option<bool> {
    GRABS.lock().unwrap().iter().find(|(c, _)| c == card).map(|(_, h)| h.found())
}

/// The program (its file name) of the window taken into card `card`, while it is open.
pub fn program_of_card(card: &str) -> Option<String> {
    let all = GRABS.lock().unwrap();
    let (_, host) = all.iter().find(|(c, h)| c == card && h.found())?;
    let window = host.shared.lock().unwrap().window;
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window as HWND, &mut pid) };
    Some(program_of(pid)).filter(|p| !p.is_empty())
}

/// Own (owner checklist 2026-11-26, BUGS #327): every sound of `program` (its file name, any of its processes: a browser
/// plays from a child) muted or back, in the mixer of the default output device, as its volume mixer row would.
/// ponytail: the default device only; a program playing on another output is not reached.
pub fn mute(program: &str, on: bool) {
    let program = program.to_owned();
    std::thread::spawn(move || unsafe {
        use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender};
        use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
        use windows::core::Interface;
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let run = || -> windows::core::Result<()> {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let sessions: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let list = sessions.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                let session = list.GetSession(i)?;
                let pid = session.cast::<IAudioSessionControl2>()?.GetProcessId().unwrap_or(0);
                if pid != 0 && program_of(pid).eq_ignore_ascii_case(&program) {
                    session.cast::<ISimpleAudioVolume>()?.SetMute(on, std::ptr::null())?;
                }
            }
            Ok(())
        };
        if let Err(e) = run() {
            eprintln!("mute {program}: {e}");
        }
    });
}

/// Own (owner report 2026-12-11, BUGS #553): the volume (0 to 1) of the program whose file name holds `key`, as its row
/// of the volume mixer; with no such program (a browser's app id is a hash), of the other programs sounding now.
/// `set` changes it first. Blocks: called off the window's thread. None when no program is found.
/// ponytail: the default device only, as `mute`.
pub fn app_volume(key: &str, set: Option<f32>) -> Option<f32> {
    unsafe {
        use windows::Win32::Media::Audio::{AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender};
        use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
        use windows::core::Interface;
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let sessions: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()?;
        let list = sessions.GetSessionEnumerator().ok()?;
        let (key, own) = (key.to_lowercase(), std::process::id());
        let (mut named, mut sounding) = (vec![], vec![]);
        for i in 0..list.GetCount().ok()? {
            let Ok(session) = list.GetSession(i) else { continue };
            let Ok(control) = session.cast::<IAudioSessionControl2>() else { continue };
            let pid = control.GetProcessId().unwrap_or(0);
            if pid == 0 || pid == own {
                continue;
            }
            let Ok(volume) = session.cast::<ISimpleAudioVolume>() else { continue };
            if !key.is_empty() && program_of(pid).to_lowercase().contains(&key) {
                named.push(volume);
            } else if control.GetState() == Ok(AudioSessionStateActive) {
                sounding.push(volume);
            }
        }
        let chosen = if named.is_empty() { sounding } else { named };
        if let Some(level) = set {
            for v in &chosen {
                let _ = v.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null());
            }
        }
        chosen.first().and_then(|v| v.GetMasterVolume().ok())
    }
}

/// Gives card `card`'s window back.
pub fn release(card: &str) {
    let gone: Vec<Host> = {
        let mut all = GRABS.lock().unwrap();
        let (gone, kept) = std::mem::take(&mut *all).into_iter().partition(|(c, _)| c == card);
        *all = kept;
        gone.into_iter().map(|(_, h)| h).collect()
    };
    gone.into_iter().for_each(Host::give_back);
}

/// Every taken window back, as Orkestri closes (each card's thread would, but the process ends first).
pub fn release_all() {
    let all = std::mem::take(&mut *GRABS.lock().unwrap());
    all.into_iter().for_each(|(_, h)| h.give_back());
}

/// Windows open now that a card can take: shown, top-level, with a caption and a title, not Orkestri's own; (window,
/// title, program file name).
pub fn open_windows() -> Vec<(isize, String, String)> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        unsafe {
            let out = &mut *(l as *mut Vec<(isize, String, String)>);
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            let cloaked = {
                let mut c = 0u32;
                windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as u32, &mut c as *mut u32 as *mut _, 4);
                c != 0
            };
            if pid == std::process::id() || IsWindowVisible(h) == 0 || cloaked || !framed(h) {
                return 1;
            }
            let mut title = [0u16; 512];
            let n = GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32);
            if n <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&title[..n as usize]);
            out.push((h as isize, title, program_of(pid)));
            1
        }
    }
    let mut out = vec![];
    unsafe { EnumWindows(Some(each), &mut out as *mut _ as LPARAM) };
    out
}

/// The file name of process `pid`'s program ("" when it cannot be read).
fn program_of(pid: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(p);
        if !ok {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or_default().to_owned()
    }
}

/// The window of one running program, followed by its own thread. Dropped, the thread lets it go (the program itself
/// ends with its job).
pub struct Host {
    shared: Arc<Mutex<Shared>>,
    thread: u32,
}

impl Host {
    /// Starts watching process `pid` (right after it starts: its window is caught as it is created), the program of
    /// card `card`.
    pub fn new(pid: u32, card: &str) -> Host {
        Host::start(pid, card, None)
    }
    fn start(pid: u32, card: &str, saved: Option<Saved>) -> Host {
        let shared = Arc::new(Mutex::new(Shared { saved, ..Default::default() }));
        let (tell, told) = std::sync::mpsc::channel();
        let s = shared.clone();
        std::thread::spawn(move || unsafe { run(pid, s, tell) });
        let thread = told.recv().unwrap_or(0);
        THREADS.lock().unwrap().push(thread);
        CARDS.lock().unwrap().push((card.to_owned(), thread, shared.clone()));
        Host { shared, thread }
    }
    /// Whether the program's window was found (it shows once it is).
    pub fn found(&self) -> bool {
        self.shared.lock().unwrap().window != 0
    }
    /// The window's place this frame; the thread wakes at once (also when Orkestri's window moves, `moved`, and every
    /// 100 ms on its own).
    pub fn set(&self, place: Place) {
        post(&self.shared, self.thread, place);
    }
}

fn post(shared: &Mutex<Shared>, thread: u32, place: Place) {
    shared.lock().unwrap().place = place;
    unsafe { PostThreadMessageW(thread, WM_APP, 0, 0) };
}

/// Own (BUGS #69): the windows' threads, woken as Orkestri's window moves or is resized (a subclass of it, `moved`), so a
/// window follows the app's window at once, not at its next frame (measured: 20-25 ms later, a trail while dragged).
static THREADS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

unsafe extern "system" fn moved(hwnd: HWND, msg: u32, wp: usize, lp: isize, _: usize, _: usize) -> isize {
    if msg == WM_WINDOWPOSCHANGED {
        for t in THREADS.lock().unwrap().iter() {
            unsafe { PostThreadMessageW(*t, WM_APP, 0, 0) };
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Own (BUGS #72): each card's window (its thread names it), for what is typed into the program (`type_line`) and its
/// controller (`window_of`).
static CARDS: Mutex<Vec<(String, u32, Arc<Mutex<Shared>>)>> = Mutex::new(Vec::new());

/// Own (owner request 2026-11-19, BUGS #94): the main window of card `card`'s program (0 while it has none), which its
/// package's controller is told (ORKESTRI_WINDOW).
pub fn window_of(card: &str) -> isize {
    CARDS.lock().unwrap().iter().find(|(c, _, _)| c == card).map_or(0, |(_, _, s)| s.lock().unwrap().window)
}

/// Own (owner request 2026-11-19, BUGS #82): types `line` and Enter into the window of card `card`'s program
/// (Alacritty and Warp, which offer no API for it on Windows), as keys reach it: each character a key down, its character and a key
/// up (winit takes no character alone). Nothing is activated. ponytail: what the person types there at that moment
/// interleaves with it. Own (BUGS #105): without `enter`, the text only (a mention put into the program's input).
pub fn type_line(card: &str, line: &str, enter: bool) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME};
    let shared = CARDS.lock().unwrap().iter().find(|(c, _, _)| c == card).map(|(_, _, s)| s.clone()).ok_or("its program is not open")?;
    let h = shared.lock().unwrap().window as HWND;
    if h.is_null() {
        return Err("its program is still starting".into());
    }
    // A thread's queue holds 10 000 posted messages, three a character.
    if line.encode_utf16().count() > 3000 {
        return Err("the line is too long to type: 3000 characters at most".into());
    }
    unsafe {
        // Measured with Alacritty (its own log of key events): winit takes a key down's character only if that character
        // is the next message in its queue as it handles the key down, so the window's thread waits while the line is
        // queued (posted one by one, half of the lines lost characters). The key code makes no character of its own
        // (0xFF): a real one, Windows' TranslateMessage adds a second character after the queued ones (doubled, moved).
        let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, GetWindowThreadProcessId(h, null_mut()));
        if !thread.is_null() {
            SuspendThread(thread);
        }
        for unit in line.encode_utf16() {
            PostMessageW(h, WM_KEYDOWN, 0xFF, 1);
            PostMessageW(h, WM_CHAR, unit as usize, 1);
            PostMessageW(h, WM_KEYUP, 0xFF, 0xC000_0001u32 as isize);
        }
        // Own (BUGS #74c): Enter is the real key (Warp submits its input on the key, not on a carriage return
        // character); the second character TranslateMessage makes of it comes after its key up and is dropped.
        if enter {
            let enter = 1 | (0x1C << 16);
            PostMessageW(h, WM_KEYDOWN, 0x0D, enter);
            PostMessageW(h, WM_CHAR, 0x0D, enter);
            PostMessageW(h, WM_KEYUP, 0x0D, (0xC000_0001u32 as isize) | (0x1C << 16));
        }
        if !thread.is_null() {
            ResumeThread(thread);
            CloseHandle(thread);
        }
    }
    Ok(())
}

impl Host {
    /// Own (BUGS #311): lets a taken window go: its thread stops, and the window is given back as it was (by its thread,
    /// or here when the thread has not within half a second).
    fn give_back(self) {
        {
            let mut s = self.shared.lock().unwrap();
            s.quit = true;
        }
        unsafe { PostThreadMessageW(self.thread, WM_APP, 0, 0) };
        let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while std::time::Instant::now() < until && self.shared.lock().unwrap().saved.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if let Some(saved) = self.shared.lock().unwrap().saved.take() {
            unsafe { give_back(saved) };
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        THREADS.lock().unwrap().retain(|t| *t != self.thread);
        CARDS.lock().unwrap().retain(|(_, t, _)| *t != self.thread);
        self.shared.lock().unwrap().quit = true;
        unsafe { PostThreadMessageW(self.thread, WM_APP, 0, 0) };
    }
}

thread_local! {
    /// The windows it moved off screen as they were created.
    static PARKED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// A top-level, unowned window with a caption, as a program's main window is created (Electron's hidden helper windows
/// have one too, but are never shown).
unsafe fn framed(h: HWND) -> bool {
    // Own (BUGS #74c): a caption with neither a system menu nor a sizing frame is a helper window (the OpenGL driver's
    // `NVOpenGLPbuffer`, wgpu's `wgpu Device Class`, made by Warp's render threads, which read no messages: changing
    // one of them waited forever, and the card never found Warp's window).
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) as u32 };
    let top = unsafe { GetAncestor(h, GA_ROOT) == h && GetWindow(h, GW_OWNER).is_null() };
    // Own (BUGS #403): OrcaSlicer draws its own title bar: its main window is a popup with a sizing frame, a system menu
    // and the minimise/maximise boxes, and no caption.
    let chromeless = style & WS_THICKFRAME != 0 && style & WS_SYSMENU != 0 && style & (WS_MINIMIZEBOX | WS_MAXIMIZEBOX) != 0;
    top && (style & WS_CAPTION == WS_CAPTION || chromeless) && style & (WS_SYSMENU | WS_THICKFRAME) != 0
}

/// EVENT_OBJECT_CREATE of the program's windows: each new one is moved below and to the right of every screen and kept
/// off the taskbar, before the program first shows it (the first shown is the card's; BUGS #67: a later one is refused).
unsafe extern "system" fn created(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    unsafe {
        if object != OBJID_WINDOW || child != CHILDID_SELF as i32 || !framed(h) {
            return;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        SetWindowLongW(h, GWL_EXSTYLE, ((ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW) as i32);
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) + 100, GetSystemMetrics(SM_YVIRTUALSCREEN) + GetSystemMetrics(SM_CYVIRTUALSCREEN) + 100);
        SetWindowPos(h, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        PARKED.with_borrow_mut(|p| p.push(h as isize));
    }
}

/// The program's main window: a parked one it has shown, else any shown framed window of its process (one made before
/// the hook, or after the first one closed).
unsafe fn find(pid: u32) -> HWND {
    unsafe {
        let parked = PARKED.with_borrow(|p| p.iter().map(|h| *h as HWND).find(|h| IsWindow(*h) != 0 && IsWindowVisible(*h) != 0));
        if let Some(h) = parked {
            return h;
        }
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
            unsafe {
                let s = &mut *(l as *mut (u32, HWND));
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                if pid == s.0 && IsWindowVisible(h) != 0 && framed(h) {
                    s.1 = h;
                    return 0;
                }
                1
            }
        }
        let mut search = (pid, null_mut::<core::ffi::c_void>());
        EnumWindows(Some(each), &mut search as *mut _ as LPARAM);
        search.1
    }
}

/// No caption, frame or taskbar button: a plain popup the card frames. Hidden, so the taskbar lets it go; `apply` shows
/// it where it belongs.
unsafe fn strip(h: HWND) {
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        SetWindowLongW(h, GWL_STYLE, ((style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) | WS_POPUP) as i32);
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        SetWindowLongW(h, GWL_EXSTYLE, ((ex & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME)) | WS_EX_TOOLWINDOW) as i32);
        SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // Own (BUGS #78): hidden only while it may still have a taskbar button: WezTerm puts its frame back at each
        // reload of its config (each zoom step), and hiding it then would make it blink.
        if ex & WS_EX_TOOLWINDOW == 0 || ex & WS_EX_APPWINDOW != 0 {
            ShowWindow(h, SW_HIDE);
        }
    }
}

/// What was last given to the window: its region, corner radius and the card body's size.
type Applied = (Vec<[i32; 4]>, i32, [i32; 2]);

// Own (owner request 2026-11-20, BUGS #89): the mouse only after a click (BUGS #85) without touching the program's
// window. #85 made the window layered and transparent to hit tests while its card was not selected; the owner's
// Alacritty card then stayed blank (WezTerm, drawn by ANGLE on Direct3D, and Zed and VSCodium, on DirectComposition,
// still drew): a window drawn with OpenGL (WGL) or a DXGI flip swap chain shows nothing once it is layered, and a
// layered style cannot be taken back without the program redrawing. Now the program's window is never changed for
// this: while its card is not selected a window of Orkestri's own, with no surface (nothing drawn, so nothing seen),
// lies over it, cut by the same region, and takes the mouse; what it gets goes to egui as Orkestri's own pointer
// events (`Catch`), so hover, the wheel and the first click reach the canvas. Selected, it is hidden and the program
// takes the mouse. ponytail: over it the pointer is the arrow (egui's cursor shapes are Orkestri's window's).

/// The pointer events the catchers got, for egui's next frame; egui's context (to wake it) and its scale.
static CAUGHT: Mutex<Vec<egui::Event>> = Mutex::new(Vec::new());

/// Own (BUGS #314): input from elsewhere (Wire's taps and typing) as the next frame's own events.
pub fn inject(events: Vec<egui::Event>) {
    CAUGHT.lock().unwrap().extend(events);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}
static CONTEXT: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();
static SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);

/// Hands the catchers' events to egui as the frame's input.
struct Catch;

impl egui::Plugin for Catch {
    fn debug_name(&self) -> &'static str {
        "ork-native-window-catch"
    }
    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        input.events.extend(CAUGHT.lock().unwrap().drain(..));
    }
}

/// A catcher: a popup of this thread with no surface (WS_EX_NOREDIRECTIONBITMAP), never activated, no taskbar button.
unsafe fn catcher() -> HWND {
    unsafe {
        let class: Vec<u16> = "OrkestriNativeWindowCatch\0".encode_utf16().collect();
        static REGISTERED: std::sync::Once = std::sync::Once::new();
        REGISTERED.call_once(|| {
            let wc = WNDCLASSW { lpfnWndProc: Some(caught), lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..std::mem::zeroed() };
            RegisterClassW(&wc);
        });
        CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), std::ptr::null())
    }
}

unsafe extern "system" fn caught(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    use windows::Win32::UI::Input::KeyboardAndMouse as k;
    unsafe {
        let owner = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        // A point of this window (or of the screen) in egui's points of Orkestri's window.
        let at = |mut p: POINT, screen: bool| {
            if !screen {
                ClientToScreen(h, &mut p);
            }
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(owner, &mut p);
            let scale = f32::from_bits(SCALE.load(std::sync::atomic::Ordering::Relaxed));
            egui::pos2(p.x as f32 / scale, p.y as f32 / scale)
        };
        let point = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
        let modifiers = egui::Modifiers { alt: k::GetKeyState(k::VK_MENU.0 as i32) < 0, ctrl: wp & 0x8 != 0, shift: wp & 0x4 != 0, mac_cmd: false, command: wp & 0x8 != 0 };
        let button = |b: egui::PointerButton, pressed: bool| egui::Event::PointerButton { pos: at(point, false), button: b, pressed, modifiers };
        let event = match msg {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
            WM_MOUSEMOVE => {
                let mut track = k::TRACKMOUSEEVENT { cbSize: std::mem::size_of::<k::TRACKMOUSEEVENT>() as u32, dwFlags: k::TME_LEAVE, hwndTrack: windows::Win32::Foundation::HWND(h), dwHoverTime: 0 };
                let _ = k::TrackMouseEvent(&mut track);
                egui::Event::PointerMoved(at(point, false))
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                // Drags go on here until the button is let go; the click brings Orkestri forward, as a click on it would.
                k::SetCapture(windows::Win32::Foundation::HWND(h));
                if GetForegroundWindow() != owner {
                    SetForegroundWindow(owner);
                }
                button([egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle][[WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN].iter().position(|m| *m == msg).unwrap()], true)
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let _ = k::ReleaseCapture();
                button([egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle][[WM_LBUTTONUP, WM_RBUTTONUP, WM_MBUTTONUP].iter().position(|m| *m == msg).unwrap()], false)
            }
            // As winit gives them to egui: lines, the horizontal one inverted.
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let lines = ((wp >> 16) & 0xFFFF) as i16 as f32 / WHEEL_DELTA as f32;
                let delta = if msg == WM_MOUSEWHEEL { egui::vec2(0.0, lines) } else { egui::vec2(-lines, 0.0) };
                CAUGHT.lock().unwrap().push(egui::Event::PointerMoved(at(point, true)));
                egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers }
            }
            // WM_MOUSELEAVE. Left for Orkestri's own window, which then has the pointer: nothing to say.
            0x02A3 => {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                if GetAncestor(WindowFromPoint(p), GA_ROOT) == owner {
                    return 0;
                }
                egui::Event::PointerGone
            }
            _ => return DefWindowProcW(h, msg, wp, lp),
        };
        CAUGHT.lock().unwrap().push(event);
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
        0
    }
}

/// Puts the catcher `c` over the program's window `h` (where it is now, cut like it) while the card is not selected,
/// or hides it; kept while a button pressed on it is held.
unsafe fn cover(c: HWND, h: HWND, place: &Place, at: [i32; 4], cut: bool) {
    unsafe {
        let held = windows::Win32::UI::Input::KeyboardAndMouse::GetCapture().0 == c;
        if c.is_null() || place.input && !held {
            if !c.is_null() && IsWindowVisible(c) != 0 {
                ShowWindow(c, SW_HIDE);
            }
            return;
        }
        let above = GetWindow(h, GW_HWNDPREV);
        if above != c {
            SetWindowPos(c, if above.is_null() { HWND_TOP } else { above }, at[0], at[1], at[2], at[3], SWP_NOACTIVATE);
        } else {
            SetWindowPos(c, null_mut(), at[0], at[1], at[2], at[3], SWP_NOACTIVATE | SWP_NOZORDER);
        }
        if cut {
            let region = crate::webview::clip_region(place.at[2], place.at[3], place.radius, &place.region);
            SetWindowRgn(c, region.0, 0);
        }
        if IsWindowVisible(c) == 0 {
            ShowWindow(c, SW_SHOWNA);
        }
    }
}

/// Puts the window where `place` says, as it stands now: over the card (Orkestri's client area may have moved since the
/// frame), right above Orkestri's window, cut by the region; hidden when the card is not shown or Orkestri is minimised.
/// True when it had to undo what the program did (its frame or its region gone): its thread then looks again sooner.
/// `c`: its catcher (BUGS #89).
unsafe fn apply(h: HWND, c: HWND, place: &Place, applied: &mut Applied) -> bool {
    unsafe {
        let owner = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        let away = owner.is_null() || IsIconic(owner) != 0 || IsWindowVisible(owner) == 0;
        if !place.shown || away || place.at[2] <= 0 || place.at[3] <= 0 || place.region.is_empty() {
            if IsWindowVisible(h) != 0 {
                ShowWindowAsync(h, SW_HIDE);
            }
            if !c.is_null() && IsWindowVisible(c) != 0 {
                ShowWindow(c, SW_HIDE);
            }
            return false;
        }
        // The program may put its frame back, or maximise itself (its own shortcuts): undone.
        let framed = (GetWindowLongW(h, GWL_STYLE) as u32) & (WS_CAPTION | WS_THICKFRAME) != 0;
        if framed {
            strip(h);
        }
        if IsZoomed(h) != 0 || IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
        let mut origin = POINT { x: 0, y: 0 };
        ClientToScreen(owner, &mut origin);
        let want = [origin.x + place.at[0], origin.y + place.at[1], place.at[2], place.at[3]];
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(h, &mut r);
        if [r.left, r.top, r.right - r.left, r.bottom - r.top] != want {
            SetWindowPos(h, null_mut(), want[0], want[1], want[2], want[3], SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        // Right above Orkestri: under the window that is above it (its own dialogs, another app's window), or at the top
        // of the ordinary windows when that one is always on top (put among those, it would become one too).
        let topmost = |w: HWND| (GetWindowLongW(w, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0;
        let above = GetWindow(owner, GW_HWNDPREV);
        if above != h || topmost(h) {
            let after = if topmost(h) { HWND_NOTOPMOST } else if above.is_null() || topmost(above) { HWND_TOP } else { above };
            SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        let next = (place.region.clone(), place.radius, [place.at[2], place.at[3]]);
        // Own (BUGS #78): a window that lost its region (WezTerm, as it starts) gets it again.
        let mut held = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let lost = windows_sys::Win32::Graphics::Gdi::GetWindowRgnBox(h, &mut held) == 0;
        if lost {
            *applied = Applied::default();
        }
        let cut = *applied != next;
        if cut {
            // Own (BUGS #69): no system backdrop. Windows 11 fills the window's whole rectangle with it (#202020 in dark
            // mode, measured with PrintWindow in VS Code's dark and light themes alike) and the region does not cut it.
            let none = DWMSBT_NONE;
            DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as u32, &none as *const i32 as *const _, 4);
            // Own (owner request 2026-11-20, BUGS #96): no frame of Windows' around the window either: the owner saw a
            // large empty rounded frame around Warp's card (Warp asks for round corners, DWMWCP_ROUND, and Windows 11
            // then draws their border and shadow round the whole window, uncut by the region). Square corners, no
            // border colour, no non-client rendering (its shadow), for every program in a card.
            let (square, no_border, no_frame) = (DWMWCP_DONOTROUND, DWMWA_COLOR_NONE, DWMNCRP_DISABLED);
            DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &square as *const i32 as *const _, 4);
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, &no_border as *const u32 as *const _, 4);
            DwmSetWindowAttribute(h, DWMWA_NCRENDERING_POLICY as u32, &no_frame as *const i32 as *const _, 4);
            // The one call here that waits for the program's thread (measured): only on this thread.
            let region = crate::webview::clip_region(place.at[2], place.at[3], place.radius, &place.region);
            SetWindowRgn(h, region.0, 1);
            *applied = next;
        }
        if IsWindowVisible(h) == 0 {
            ShowWindowAsync(h, SW_SHOWNA);
        }
        // Own (BUGS #85, #89): until its card is selected the mouse goes to Orkestri, through the catcher over it.
        cover(c, h, place, want, cut);
        framed || lost
    }
}

unsafe fn run(pid: u32, shared: Arc<Mutex<Shared>>, tell: std::sync::mpsc::Sender<u32>) {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // This thread's message queue, so that `set` can wake it.
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let _ = tell.send(GetCurrentThreadId());
        let taken = shared.lock().unwrap().saved.map(|s| s.window as HWND);
        // Own (BUGS #311): a taken window's program goes on as it was: no window of it is parked.
        let hook = if taken.is_some() { null_mut() } else { SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, null_mut(), Some(created), pid, 0, WINEVENT_OUTOFCONTEXT) };
        let mut window: HWND = null_mut();
        if let Some(h) = taken.filter(|h| IsWindow(*h) != 0) {
            window = h;
            strip(h);
            shared.lock().unwrap().window = h as isize;
        }
        let mut applied: Applied = Default::default();
        let catch = catcher();
        let mut fast = std::time::Instant::now();
        loop {
            // The hook's events arrive while the queue is read.
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let (place, quit) = {
                let s = shared.lock().unwrap();
                (s.place.clone(), s.quit)
            };
            if quit {
                break;
            }
            if !window.is_null() && IsWindow(window) == 0 {
                // It closed: the next window it opens takes the card.
                window = null_mut();
                applied = Default::default();
                shared.lock().unwrap().window = 0;
                ShowWindow(catch, SW_HIDE);
            }
            if window.is_null() && taken.is_none() {
                window = find(pid);
                if !window.is_null() {
                    PARKED.with_borrow_mut(Vec::clear);
                    strip(window);
                    shared.lock().unwrap().window = window as isize;
                }
            }
            if !window.is_null() {
                // Own (owner request 2026-11-19, BUGS #67): another window of the program (File › New Window, an editor
                // moved out) stays inside Orkestri or nowhere: parked off screen as it was made, closed once shown.
                PARKED.with_borrow_mut(|p| p.retain(|h| {
                    let h = *h as HWND;
                    let extra = h != window && IsWindow(h) != 0 && IsWindowVisible(h) != 0;
                    if extra {
                        PostMessageW(h, WM_CLOSE, 0, 0);
                    }
                    !extra && IsWindow(h) != 0
                }));
                // Own (BUGS #78): a program that undoes the card's frame or region (WezTerm, at each reload of its
                // config) is looked at every 16 ms for the next second, so it shows uncut for one frame at most.
                if apply(window, catch, &place, &mut applied) {
                    fast = std::time::Instant::now() + std::time::Duration::from_secs(1);
                }
            }
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, if std::time::Instant::now() < fast { 16 } else { 100 }, QS_ALLINPUT);
        }
        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        DestroyWindow(catch);
        let saved = shared.lock().unwrap().saved.take();
        if let Some(saved) = saved {
            give_back(saved);
        }
    }
}

/// What an app-window card asks for this frame (from its paint): the window of the program of card `card` over `page`,
/// seen through `clip`, with bottom corners of `radius`; `fill` is the paper the card painted under it in `layer`;
/// `zoom` the canvas zoom its content follows (BUGS #66, through its bridge).
pub struct Want {
    pub card: String,
    pub zoom: f32,
    pub page: Rect,
    pub clip: Rect,
    pub radius: f32,
    pub layer: LayerId,
    pub fill: ShapeIdx,
    /// Own (BUGS #85): the card is selected (with focusNodeOnHover the canvas selects it on hover): its window takes the
    /// mouse.
    pub input: bool,
}

thread_local! {
    static WANTED: RefCell<Vec<Want>> = const { RefCell::new(Vec::new()) };
    /// The places of this frame, handed to the windows' threads as it is presented.
    static PLACES: RefCell<Vec<(Arc<Mutex<Shared>>, u32, Place)>> = const { RefCell::new(Vec::new()) };
}

pub fn want(w: Want) {
    WANTED.with_borrow_mut(|v| v.push(w));
}

/// After the whole UI is painted: each app's window goes over its card as this frame paints it, or hides; the windows
/// are told as the frame is presented, so the card and its window move in the same frame.
pub fn frame(app: &mut App, ui: &egui::Ui) {
    let wanted = WANTED.take();
    let ctx = ui.ctx();
    let scale = ctx.pixels_per_point();
    // Own (BUGS #89): the catchers' events reach egui through `Catch`, at Orkestri's scale.
    SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
    if CONTEXT.set(ctx.clone()).is_ok() {
        ctx.add_plugin(Catch);
    }
    let order = crate::webview::layers(ctx);
    let native = ctx.native_pixels_per_point().unwrap_or(scale);
    let mut places = vec![];
    let stale: Vec<String> = GRABS.lock().unwrap().iter().map(|(c, _)| c.clone())
        .filter(|c| !app.store.state.workspaces.iter().any(|w| w["nodes"].as_array().is_some_and(|n| n.iter().any(|n| n["id"] == c.as_str())))).collect();
    stale.iter().for_each(|c| release(c));
    let grabs = GRABS.lock().unwrap();
    for (card, host) in app.extensions.hosts().chain(grabs.iter().map(|(c, h)| (c, h))) {
        let want = wanted.iter().find(|w| w.card == *card);
        if let Some(w) = want {
            crate::app_bridge::zoom(card, crate::app_bridge::level(w.zoom, scale, native));
        }
        let place = want.and_then(|w| {
            let open = ctx.graphics(|g| crate::webview::uncovered(g, &order, w.layer, w.fill, w.page, w.clip)).map(|(v, shapes)| (v, ctx.tessellate(shapes, scale)))?;
            let (at, region) = crate::webview::place_now(w.page, Some(&open), scale);
            // Own (owner request 2026-11-20, BUGS #96): the window fills its card at every zoom. Below the readable
            // floor (app_bridge.rs FLOOR) its content keeps its size and shows less; the window no longer grows past
            // the card to keep the floor's layout (BUGS #69), which cut its bottom and right away: Warp's prompt, at the
            // bottom of its window, was gone (a black shell), and the window's own frame showed round the card.
            Some(Place { at, region, radius: (w.radius * scale).round() as i32, shown: true, input: w.input })
        });
        places.push((host.shared.clone(), host.thread, place.unwrap_or_default()));
    }
    drop(grabs);
    if !places.is_empty() {
        static HOOKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let owner = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed);
        if owner != 0 && !HOOKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            unsafe { SetWindowSubclass(owner as HWND, Some(moved), 0x4F52_4E57, 0) };
        }
        PLACES.set(places);
        crate::webview::at_present(ctx, "ork-native-window-present", || PLACES.take().into_iter().for_each(|(s, t, p)| post(&s, t, p)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program's window that asks for a minimum size larger than the cards below (Warp's 480×192, BUGS #104).
    unsafe extern "system" fn at_least(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
        if msg == WM_GETMINMAXINFO {
            unsafe { (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 480, y: 192 } };
            return 0;
        }
        unsafe { DefWindowProcW(h, msg, wp, lp) }
    }

    // Item 59: the window thread follows a real window of this process: caught, stripped, placed over the client
    // area of the window it is told about, cut by its region, hidden when not shown, let go when its thread is dropped.
    // BUGS #96, #104: the window is the card's body at every zoom, also smaller than the minimum its program asks for
    // (stripped to a popup, Windows no longer holds it to that minimum).
    #[test]
    fn a_window_is_caught_placed_and_hidden() {
        unsafe {
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            let big: Vec<u16> = "OrkestriTestAtLeast\0".encode_utf16().collect();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(at_least), lpszClassName: big.as_ptr(), ..std::mem::zeroed() });
            // Off every screen, never activated, no taskbar button: nothing of the test reaches the person's screen.
            let make = |class: &[u16], style: u32, x: i32| CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), style, x, 20000, 600, 400, null_mut(), null_mut(), null_mut(), std::ptr::null());
            // "Orkestri": a plain popup far off screen; "the program": a framed window, shown (made before the hook,
            // it is found by enumeration).
            let owner = make(&class, WS_POPUP | WS_VISIBLE, 20000);
            let program = make(&big, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 21000);
            crate::bridge::WINDOW.store(owner as isize, std::sync::atomic::Ordering::Relaxed);
            let host = Host::new(std::process::id(), "card-59");
            let pump = |until: &dyn Fn() -> bool| {
                for _ in 0..200 {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&msg);
                    }
                    if until() {
                        return true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                false
            };
            assert!(pump(&|| host.found()), "the window is found");
            host.set(Place { at: [10, 20, 120, 80], region: vec![[0, 0, 120, 60], [0, 0, 30, 30]], radius: 0, shown: true, input: false });
            let rect = || {
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetWindowRect(program, &mut r);
                [r.left, r.top, r.right - r.left, r.bottom - r.top]
            };
            assert!(pump(&|| rect() == [20010, 20020, 120, 80] && IsWindowVisible(program) != 0), "{:?}", rect());
            assert_eq!(GetWindowLongW(program, GWL_STYLE) as u32 & WS_CAPTION, 0, "no caption");
            assert_ne!(GetWindowLongW(program, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW, 0, "no taskbar button");
            let cut = || {
                let mut b = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                windows_sys::Win32::Graphics::Gdi::GetWindowRgnBox(program, &mut b) != 0 && b.bottom == 60
            };
            assert!(pump(&cut), "cut to the visible part");
            // Items 85 and 89: its card not selected, the mouse goes to Orkestri: Orkestri's catcher lies over it, with
            // the same place and cut; the program's window itself is left as it is (a layered one stays blank).
            let class: Vec<u16> = "OrkestriNativeWindowCatch\0".encode_utf16().collect();
            // This process's catcher (a running Orkestri has its own of the same class).
            let catch = || {
                let mut c = FindWindowExW(null_mut(), null_mut(), class.as_ptr(), std::ptr::null());
                while !c.is_null() {
                    let mut pid = 0;
                    GetWindowThreadProcessId(c, &mut pid);
                    if pid == std::process::id() {
                        return c;
                    }
                    c = FindWindowExW(null_mut(), c, class.as_ptr(), std::ptr::null());
                }
                c
            };
            let over = || {
                let c = catch();
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetWindowRect(c, &mut r);
                !c.is_null() && IsWindowVisible(c) != 0 && GetWindow(program, GW_HWNDPREV) == c && [r.left, r.top, r.right - r.left, r.bottom - r.top] == [20010, 20020, 120, 80]
            };
            assert!(pump(&over), "a catcher over it");
            assert_eq!(GetWindowLongW(program, GWL_EXSTYLE) as u32 & (WS_EX_LAYERED | WS_EX_TRANSPARENT), 0, "its window untouched");
            // A card zoomed out further: the window still is the body, cut to its visible part.
            host.set(Place { at: [10, 20, 60, 40], region: vec![[0, 0, 60, 30]], radius: 0, shown: true, input: true });
            let body = || {
                let mut b = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                windows_sys::Win32::Graphics::Gdi::GetWindowRgnBox(program, &mut b) != 0 && [b.left, b.top, b.right, b.bottom] == [0, 0, 60, 30]
            };
            assert!(pump(&|| rect() == [20010, 20020, 60, 40] && body()), "{:?}", rect());
            // ...selected (`input`), the catcher is hidden: the program takes the mouse.
            assert!(pump(&|| IsWindowVisible(catch()) == 0), "the catcher hidden");
            host.set(Place::default());
            assert!(pump(&|| IsWindowVisible(program) == 0), "hidden when its card is not shown");
            drop(host);
            // Own (BUGS #311): a window already open, taken into a card: stripped and placed like a program's, then given
            // back as it was (its frame, its place, shown) when the card lets it go.
            let other = make(&big, WS_OVERLAPPEDWINDOW | WS_VISIBLE, 22000);
            let style = GetWindowLongW(other, GWL_STYLE);
            grab("card-311", other as isize);
            assert!(pump(&|| grabbed("card-311") == Some(true)), "taken");
            assert_eq!(GetWindowLongW(other, GWL_STYLE) as u32 & WS_CAPTION, 0, "no caption while taken");
            let place = GRABS.lock().unwrap().iter().find(|(c, _)| c == "card-311").map(|(_, h)| (h.shared.clone(), h.thread)).unwrap();
            post(&place.0, place.1, Place { at: [10, 20, 120, 80], region: vec![[0, 0, 120, 80]], radius: 0, shown: true, input: true });
            let at = || {
                let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                GetWindowRect(other, &mut r);
                [r.left, r.top, r.right - r.left, r.bottom - r.top]
            };
            assert!(pump(&|| at() == [20010, 20020, 120, 80]), "{:?}", at());
            release("card-311");
            assert!(pump(&|| at() == [22000, 20000, 600, 400] && IsWindowVisible(other) != 0), "given back: {:?}", at());
            assert_eq!(GetWindowLongW(other, GWL_STYLE), style, "its frame back");
            assert_eq!(grabbed("card-311"), None);
            DestroyWindow(other);
            DestroyWindow(program);
            DestroyWindow(owner);
        }
    }
}
