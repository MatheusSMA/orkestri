// The page of a portal card: what Electron's <webview> is in ui/src/cards/PortalCard.jsx, hardened as
// desktop/portal-host.cjs does, here a WebView2 composition controller whose frames the card paints (`Grab`).
// One environment for every portal (one browser process); each partition is a WebView2 profile of it, kept in
// `<profile>/WebView2` (the profile of this run, where Electron keeps its Partitions). A page exists only
// while its card is painted with an address; it is made the first time it is on screen, hidden while off screen and
// closed when its card is gone, unloaded, or asks for another partition or user agent.
// Own (owner request 2026-11-24): the page is painted by the app, in the card's own frame, so whatever egui paints over
// it covers it (no window to clip) and it moves and zooms with its card. It used to be a child window placed over the
// card, which Windows composed apart from the app's frame: on a zoom the two never changed together.
// The page takes the pointer only while its card is selected and the canvas needs no press of its own (an armed tool,
// a link being made, a drag, a menu, a box); the card hands it on (`hand_pointer`). A canvas that moved the page
// elsewhere (the tilted floors view) hides it. Under the page the card paints its paper (white until the page exists,
// as `.ork-portal-view` while loading).
// webview2-com, not wry: wry 0.53 cannot give a controller a profile (its controller options set only the private
// mode), and one environment per partition would be one browser process per partition.
// Own (owner item 128, 2026-11-20): logins. Cookies with an expiry outlive a restart (the browser saves them even when
// the app is killed), but WebView2 drops a session cookie (no expiry) when its browser ends, as a browser that does not
// restore its session: most sites sign in with one, so every portal was signed out after each restart, and password
// saving is off by default in WebView2. With "Manter o login dos portais" (`Want::keep`, on by default) each session
// cookie of a portal's partition is saved again with an expiry (`kept_until`) after each load, each minute while a page
// is open and as the app quits, and the browser offers to save passwords and fills them (kept by the browser in the
// partition's folder, encrypted for the Windows user; the app never reads them). `forget` clears one partition's login.
use eframe::egui::{self, ClippedPrimitive, LayerId, Rect, Shape, TextureId, epaint::Primitive, layers::ShapeIdx};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    BasicAuthenticationRequestedEventHandler, CallDevToolsProtocolMethodCompletedHandler, ClearBrowsingDataCompletedHandler, CreateCoreWebView2CompositionControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CursorChangedEventHandler, DevToolsProtocolEventReceivedEventHandler, GetCookiesCompletedHandler, HistoryChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, ScriptDialogOpeningEventHandler, SourceChangedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_AND, RGN_DIFF, RGN_OR, SetWindowRgn};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};

/// What a portal card asks for this frame: its page at `page` (egui points), seen through `clip`, with bottom corners
/// of `radius`, at the camera's `zoom`. `fill` is the white page the card painted in `layer`.
pub struct Want {
    pub node: String,
    pub partition: String,
    pub agent: Option<String>,
    pub url: String,
    pub page: Rect,
    pub clip: Rect,
    pub zoom: f32,
    pub muted: bool,
    pub layer: LayerId,
    pub fill: ShapeIdx,
    /// The card is selected: its page may take the pointer.
    pub input: bool,
    /// Own (owner item 128): "Manter o login dos portais": its session cookies are kept, passwords offered and filled.
    pub keep: bool,
    /// Own (owner request 2026-11-24): the page's own zoom (its card's `pageZoom`).
    pub page_zoom: f64,
    /// Own (BUGS #630): someone on another computer looks at it: it is made and runs even while nothing of it shows here
    /// (its card off the screen or covered; with an empty `clip`, no card at all).
    pub behind: bool,
}

pub enum Act {
    Back,
    Forward,
    Reload,
    Load(String),
    /// Own (owner request 2026-11-24, BUGS #195): the page's DevTools in a window of their own.
    DevTools,
}

/// Own (BUGS #195): the element picker put on the page: hovered elements are outlined; a click keeps the element's
/// selector, text, tag and box in `window.__orkPicked` (JSON) and ends it; Escape keeps "cancel".
const PICK_JS: &str = r#"(()=>{if(window.__orkPick)return 'on';window.__orkPicked=null;const box=document.createElement('div');
box.style.cssText='position:fixed;pointer-events:none;z-index:2147483647;border:2px solid #e84a8a;background:rgba(232,74,138,.12);border-radius:3px';
document.documentElement.appendChild(box);
const sel=e=>{if(e.id)return '#'+CSS.escape(e.id);const p=[];while(e&&e.nodeType===1&&e!==document.documentElement){let s=e.localName;
if(e.classList.length)s+='.'+[...e.classList].slice(0,2).map(c=>CSS.escape(c)).join('.');const sib=e.parentElement?[...e.parentElement.children].filter(x=>x.localName===e.localName):[];
if(sib.length>1)s+=':nth-of-type('+(sib.indexOf(e)+1)+')';p.unshift(s);e=e.parentElement;if(e&&e.id){p.unshift('#'+CSS.escape(e.id));break;}}return p.join(' > ');};
const move=ev=>{const r=ev.target.getBoundingClientRect();Object.assign(box.style,{left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'});};
const stop=()=>{removeEventListener('mousemove',move,true);removeEventListener('click',click,true);removeEventListener('keydown',key,true);box.remove();window.__orkPick=null;};
const click=ev=>{ev.preventDefault();ev.stopPropagation();const e=ev.target,r=e.getBoundingClientRect();window.__orkPicked=JSON.stringify({selector:sel(e),text:(e.innerText||'').trim().slice(0,200),tag:e.localName,rect:[Math.round(r.left),Math.round(r.top),Math.round(r.width),Math.round(r.height)]});stop();};
const key=ev=>{if(ev.key==='Escape'){window.__orkPicked='cancel';stop();}};
addEventListener('mousemove',move,true);addEventListener('click',click,true);addEventListener('keydown',key,true);window.__orkPick=stop;return 'on';})()"#;

thread_local! {
    /// Own (BUGS #195): what the picker of each page answered (its JSON, or "cancel"), not taken yet.
    static PICKED: RefCell<HashMap<String, String>> = RefCell::default();
}

/// Own (BUGS #195): the picker put on the card's page.
pub fn pick(node: &str) {
    call(node, "Runtime.evaluate", json!({ "expression": PICK_JS, "returnByValue": true }), |_| {});
}

/// Own (BUGS #195): asks the page what its picker kept (the answer comes in a later frame) and takes the last answer.
pub fn picked(node: &str) -> Option<String> {
    let key = node.to_owned();
    call(node, "Runtime.evaluate", json!({ "expression": "(()=>{const v=window.__orkPicked;window.__orkPicked=null;return v})()", "returnByValue": true }), move |r| {
        if let Some(v) = r.ok().and_then(|v| v["result"]["value"].as_str().map(str::to_owned)) {
            PICKED.with_borrow_mut(|p| p.insert(key, v));
        }
    });
    PICKED.with_borrow_mut(|p| p.remove(node))
}

/// Own (owner request 2026-11-24, BUGS #207): the cards whose page asked for its default right-click menu (the page has
/// no menu of its own there): the canvas opens the card's menu for them. A page with its own menu never asks.
static MENU_ASKED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Own (owner report 2026-11-24, BUGS #230: right click on ClickUp opened nothing): a page that takes every right click
/// (preventDefault: no default menu, so no ContextMenuRequested) and shows a menu of its own only over some things. At
/// the press the page's tree is watched; when it blocked the menu and added nothing within 300 ms, the card's opens.
const MENU_JS: &str = r#"(() => {
  if (window.top !== window) return;
  addEventListener('contextmenu', (e) => {
    let added = false;
    const watch = new MutationObserver((changes) => { for (const c of changes) for (const n of c.addedNodes) if (n.nodeType === 1) added = true; });
    watch.observe(document.documentElement, { childList: true, subtree: true });
    setTimeout(() => {
      watch.disconnect();
      if (e.defaultPrevented && !added && window.chrome && window.chrome.webview) window.chrome.webview.postMessage('orkestri:card-menu');
    }, 300);
  }, true);
})();"#;

pub fn take_menu_asked() -> Option<String> {
    MENU_ASKED.lock().unwrap_or_else(|e| e.into_inner()).pop()
}

/// Own (BUGS #207): the pointer is over a page that takes it (its right button goes to the page first).
pub fn page_has_pointer(p: egui::Pos2) -> bool {
    VIEWS.with_borrow(|v| v.live.values().any(|view| view.grab.taking.is_some_and(|r| r.contains(p))))
}

/// Own (BUGS #195): the pages shown on the canvas this frame (an agent may be kept off a portal not shown).
static SHOWN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn shown(node: &str) -> bool {
    if crate::servo_view::shown(node) {
        return true;
    }
    SHOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|n| n == node)
}

#[derive(Default)]
struct Live {
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    /// The last address the page navigated to (did-navigate), and whether the card has yet to store it.
    address: Option<String>,
    unread: bool,
    closed: bool,
    /// The page's console since it was made, one line each, the last `LOGS` (`orkestri portal logs`).
    logs: std::collections::VecDeque<String>,
    keep: bool,
    /// Own (BUGS #131): what the page waits for the person to answer, in turn, and how each answer is given (yes, two
    /// texts).
    asks: std::collections::VecDeque<(Asked, Answer)>,
    /// The DevTools calls not answered yet, since when; the stall the person chose to wait out; how its process failed.
    calls: HashMap<u64, std::time::Instant>,
    next_call: u64,
    waited: Option<std::time::Instant>,
    failed: Option<COREWEBVIEW2_PROCESS_FAILED_KIND>,
    /// The page's own zoom since it last changed (Ctrl+wheel, Ctrl+plus and minus on it), for its card to keep.
    page_zoom: Option<f64>,
}

type Answer = Box<dyn FnOnce(bool, String, String)>;

/// Own (BUGS #131, 2026-11-20): what a portal's page waits on, shown in a strip of its card (the page is a window the app
/// cannot draw over, and WebView2's own boxes for these would stand off the card or block the window).
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// An alert, confirm or prompt: its text and a prompt's default answer. The page is frozen until it is answered.
    Dialog { kind: &'static str, text: String, default: String },
    /// A permission the site asks for (`permission_name`), from `origin`.
    Permission { what: &'static str, origin: String },
    /// An HTTP sign-in (basic authentication) `origin` asks for.
    Login { origin: String },
    /// The page's process ended (`crashed`) or the page does not answer.
    Stopped { crashed: bool },
}

/// A page that leaves an agent's call unanswered this long counts as not responding.
pub const STALL: std::time::Duration = std::time::Duration::from_secs(10);

/// Own (BUGS #131): a dialog the page opens: a page about to leave asks nothing (None: accepted at once, it leaves); an
/// alert, confirm or prompt waits for the person.
fn dialog_kind(kind: COREWEBVIEW2_SCRIPT_DIALOG_KIND) -> Option<&'static str> {
    match kind {
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => Some("alert"),
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => Some("confirm"),
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => Some("prompt"),
        _ => None,
    }
}

/// Own (BUGS #131): where a new window the page asks for goes: a web address opens in the same portal (the original
/// opened none: links with target=_blank did nothing); about:blank, scripts and other schemes nowhere.
fn popup_target(uri: &str) -> Option<&str> {
    web(uri).then_some(uri)
}

/// Own (BUGS #165): a popup the page sized (a sign-in window, often opened blank and sent on after) opens as the
/// browser's own window: in the portal it would replace the page waiting for it (`window.opener` gone: a white page).
fn own_window(uri: &str, sized: bool) -> bool {
    sized && (web(uri) || uri == "about:blank")
}

/// Own (owner report 2026-12-02, BUGS #473): the window of its own a popup opens in comes up in front. The browser
/// process makes it, not the one the person works in, so Windows left it behind Orkestri (or minimized with it):
/// "continue with Google" seemed to open nothing. The first new captioned window of browser `pid` in the next 5 s is
/// made Orkestri's own (always above it, minimized with it, like a dialog), restored and brought to the front.
fn bring_up(pid: u32) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging as wm;
    fn shown(pid: u32) -> Vec<isize> {
        unsafe extern "system" fn each(h: HWND, all: LPARAM) -> i32 {
            let all = unsafe { &mut *(all as *mut (u32, Vec<isize>)) };
            let mut owner = 0u32;
            unsafe { wm::GetWindowThreadProcessId(h, &mut owner) };
            let style = unsafe { wm::GetWindowLongW(h, wm::GWL_STYLE) } as u32;
            if owner == all.0 && unsafe { wm::IsWindowVisible(h) } != 0 && style & wm::WS_CAPTION == wm::WS_CAPTION {
                all.1.push(h as isize);
            }
            1
        }
        let mut all = (pid, Vec::new());
        unsafe { wm::EnumWindows(Some(each), &mut all as *mut _ as LPARAM) };
        all.1
    }
    unsafe { wm::AllowSetForegroundWindow(pid) };
    let before = shown(pid);
    std::thread::spawn(move || {
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Some(h) = shown(pid).into_iter().find(|h| !before.contains(h)) {
                let h = h as HWND;
                let app = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed);
                unsafe {
                    if app != 0 {
                        wm::SetWindowLongPtrW(h, wm::GWLP_HWNDPARENT, app);
                    }
                    wm::ShowWindow(h, if wm::IsIconic(h) != 0 { wm::SW_RESTORE } else { wm::SW_SHOW });
                    wm::SetWindowPos(h, wm::HWND_TOP, 0, 0, 0, 0, wm::SWP_NOMOVE | wm::SWP_NOSIZE);
                    wm::SetForegroundWindow(h);
                }
                return;
            }
        }
    });
}

/// The site of an address as the card names it: its scheme, host and port.
fn origin(uri: &str) -> String {
    match uri.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or_default().rsplit('@').next().unwrap_or_default()),
        None => uri.to_owned(),
    }
}

/// The text key (portal.perm.<name>) of a permission a page asks for.
fn permission_name(kind: COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "geolocation",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
        _ => "other",
    }
}

/// Whether a call has waited STALL or more, counting only calls made after the person last chose to wait.
fn stalled(calls: &HashMap<u64, std::time::Instant>, waited: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    calls.values().any(|at| now.duration_since(*at) >= STALL && waited.is_none_or(|w| *at > w))
}

const LOGS: usize = 200;

#[derive(PartialEq)]
#[derive(Clone)]
struct Applied {
    at: [i32; 4],
    scale: f32,
    shown: bool,
    muted: bool,
    input: bool,
    keep: bool,
    /// The page's size (px) at zoom 1.
    natural: [i32; 2],
}

struct View {
    id: u64,
    key: String,
    host: HWND,
    live: Rc<RefCell<Live>>,
    applied: Option<Applied>,
    /// What the last frame asked for, applied once that frame is presented.
    pending: Option<Applied>,
    /// What the host window hands the page (the pointer) and how it draws it.
    input: Rc<RefCell<Host>>,
    ctx: egui::Context,
    /// The size (px) the page was given.
    size: [i32; 2],
    /// Own (owner request 2026-11-24): the page's frames, drawn by the app.
    grab: Grab,
}

#[derive(Default)]
enum Env {
    #[default]
    Idle,
    Pending,
    Ready(ICoreWebView2Environment),
    Failed,
}

#[derive(Default)]
struct Views {
    env: Rc<RefCell<Env>>,
    live: HashMap<String, View>,
    wanted: Vec<Want>,
    next: u64,
    /// The canvas needs the pointer this frame.
    held: bool,
    /// The alpha of a picture painted over the cards (the drawings): its size and one byte a pixel.
    masks: HashMap<TextureId, ([usize; 2], Vec<u8>)>,
    /// When the open pages' session cookies were last kept.
    kept: Option<std::time::Instant>,
}

/// Own (owner item 128): how often the session cookies of the open pages are saved again.
const KEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// The longest a browser keeps any cookie (Chromium caps an expiry at 400 days).
const KEPT: f64 = 400.0 * 86400.0;

/// Own (owner item 128): the expiry (seconds since the epoch) a portal's cookie is saved again with at `now`, or None
/// to leave it as it is: a session cookie is kept as long as a browser keeps any; one with an expiry keeps its own.
fn kept_until(session: bool, now: f64) -> Option<f64> {
    session.then_some(now + KEPT)
}

/// Every session cookie of the page's partition saved again with `kept_until`'s expiry (the rest of the cookie as it
/// was), so that the browser keeps it when it ends.
fn keep_sessions(webview: &ICoreWebView2) {
    let Ok(manager) = webview.cast::<ICoreWebView2_2>().and_then(|w| unsafe { w.CookieManager() }) else { return };
    let saver = manager.clone();
    let handler = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
        result?;
        let Some(list) = list else { return Ok(()) };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let mut count = 0;
        unsafe { list.Count(&mut count)? };
        for i in 0..count {
            let cookie = unsafe { list.GetValueAtIndex(i)? };
            let mut session = BOOL(0);
            unsafe { cookie.IsSession(&mut session)? };
            if let Some(until) = kept_until(session.as_bool(), now) {
                unsafe {
                    cookie.SetExpires(until)?;
                    saver.AddOrUpdateCookie(&cookie)?;
                }
            }
        }
        Ok(())
    }));
    // No address: every cookie of the profile.
    let _ = unsafe { manager.GetCookies(PCWSTR::null(), &handler) };
}

/// Own (owner request 2026-11-28, BUGS #386): the cookies (name, value) card `node`'s page holds for `url`, answered on
/// the window's thread; false while it has no page.
pub fn cookies_of(node: &str, url: &str, done: impl FnOnce(Vec<(String, String)>) + 'static) -> bool {
    let Some(webview) = webview_of(node) else { return false };
    let Ok(manager) = webview.cast::<ICoreWebView2_2>().and_then(|w| unsafe { w.CookieManager() }) else { return false };
    let done = std::cell::RefCell::new(Some(done));
    let handler = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
        let mut out = vec![];
        if let (Ok(()), Some(list)) = (result, list) {
            let mut count = 0;
            unsafe { list.Count(&mut count)? };
            for i in 0..count {
                let cookie = unsafe { list.GetValueAtIndex(i)? };
                let (mut name, mut value) = (PWSTR::null(), PWSTR::null());
                unsafe {
                    cookie.Name(&mut name)?;
                    cookie.Value(&mut value)?;
                }
                out.push((take_pwstr(name), take_pwstr(value)));
            }
        }
        if let Some(done) = done.borrow_mut().take() {
            done(out);
        }
        Ok(())
    }));
    unsafe { manager.GetCookies(&HSTRING::from(url), &handler) }.is_ok()
}

/// Own (owner item 128): the session cookies of every open page kept now (the app is quitting).
pub fn keep_logins() {
    let _ = VIEWS.try_with(|v| {
        let Ok(v) = v.try_borrow() else { return };
        for view in v.live.values() {
            let live = view.live.borrow();
            if let (true, Some(webview)) = (live.keep, live.webview.as_ref()) {
                keep_sessions(webview);
            }
        }
    });
}

/// The partition a page key names (`key`: "<partition>|<user agent>").
fn partition_of_key(key: &str) -> &str {
    key.split('|').next().unwrap_or_default()
}

/// The WebView2 profile of a partition: `persist:portal-<id>` becomes `portal-<id>` (a profile name takes no colon).
fn profile_name(partition: &str) -> &str {
    partition.trim_start_matches("persist:")
}

/// The folder of a partition's profile under the environment's folder `root` (`<profile>\WebView2`), as WebView2 names it:
/// the same for every run and every copy of the profile, whatever the app's own folder.
pub fn profile_folder(root: &std::path::Path, partition: &str) -> std::path::PathBuf {
    root.join("EBWebView").join(format!("WV2Profile_{}", profile_name(partition)))
}

/// Own (owner item 128): the partitions whose folders a page still held when they were to go (a portal card is deleted
/// while its page is open): removed at the next start, before any page exists.
const PENDING: &str = "forget.txt";

/// The folder of a portal partition removed (all it kept), or, while a page holds it, at the next start; only a
/// partition name of letters, digits, `-` and `_` (a name read from a stored card never leaves the folder).
pub fn forget_folder(root: &std::path::Path, partition: &str) -> Result<(), String> {
    let name = profile_name(partition);
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("not a portal partition: {partition}"));
    }
    let folder = profile_folder(root, partition);
    match std::fs::remove_dir_all(&folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            use std::io::Write;
            let _ = std::fs::OpenOptions::new().create(true).append(true).open(root.join(PENDING)).and_then(|mut f| writeln!(f, "{partition}"));
            Err(format!("{}: {e} (removed at the next start)", folder.display()))
        }
        _ => Ok(()),
    }
}

/// At the start, before any page: the folders the last run could not remove.
pub fn forget_pending(root: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(root.join(PENDING)) else { return };
    let _ = std::fs::remove_file(root.join(PENDING));
    for partition in text.lines().filter(|l| !l.is_empty()) {
        let _ = forget_folder(root, partition); // still held: written down again
    }
}

/// Own (owner item 128): "Esquecer login": the cookies, the sites' storage and the saved passwords of the partition of
/// the card's page are cleared (not its cache or history), then every open page of that partition is loaded again.
/// False while the card has no page.
pub fn forget(node: &str) -> bool {
    VIEWS.with_borrow(|v| {
        let Some(view) = v.live.get(node) else { return false };
        let Some(webview) = view.live.borrow().webview.clone() else { return false };
        let Ok(profile) = webview.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).and_then(|p| p.cast::<ICoreWebView2Profile2>()) else { return false };
        let partition = partition_of_key(&view.key);
        let pages: Vec<ICoreWebView2> = v.live.values().filter(|o| partition_of_key(&o.key) == partition).filter_map(|o| o.live.borrow().webview.clone()).collect();
        let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0);
        let reload = ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
            for page in &pages {
                let _ = unsafe { page.Reload() };
            }
            Ok(())
        }));
        unsafe { profile.ClearBrowsingData(kinds, &reload) }.is_ok()
    })
}

thread_local! {
    static VIEWS: RefCell<Views> = RefCell::default();
}

/// The canvas needs the pointer this frame (an armed tool, a link being made, a drag, a menu, a box): no page takes it.
pub fn hold(on: bool) {
    VIEWS.with_borrow_mut(|v| v.held = on);
}

/// A picture painted over the cards (the drawings): it covers a page only where it is inked.
pub fn mask(texture: TextureId, image: &egui::ColorImage) {
    let alpha = image.pixels.iter().map(|p| p.a()).collect();
    VIEWS.with_borrow_mut(|v| drop(v.masks.insert(texture, (image.size, alpha))));
}

/// How opaque the covering primitives are on each pixel of `area` (pixels, [x, y, width, height]): the triangles as egui
/// draws them (vertex alpha, antialiased edges, the alpha of a registered picture), each cut to its clip rect.
/// ponytail: glyphs (font texture away from its white texel) are left out: text over a page sits on a backing that
/// covers it; free text over a page stays under the page. Sample the font atlas if that ever matters.
fn coverage(primitives: &[ClippedPrimitive], scale: f32, area: [i32; 4], masks: &HashMap<TextureId, ([usize; 2], Vec<u8>)>) -> Vec<f32> {
    let (aw, ah) = (area[2].max(0) as usize, area[3].max(0) as usize);
    let mut out = vec![0.0f32; aw * ah];
    for ClippedPrimitive { clip_rect, primitive } in primitives {
        let Primitive::Mesh(mesh) = primitive else { continue };
        let picture = masks.get(&mesh.texture_id);
        let clip = [(clip_rect.left() * scale).floor() as i32, (clip_rect.top() * scale).floor() as i32, (clip_rect.right() * scale).ceil() as i32, (clip_rect.bottom() * scale).ceil() as i32];
        for t in mesh.indices.chunks_exact(3) {
            let v = [mesh.vertices[t[0] as usize], mesh.vertices[t[1] as usize], mesh.vertices[t[2] as usize]];
            if mesh.texture_id == TextureId::default() && v.iter().any(|v| v.uv != egui::epaint::WHITE_UV) {
                continue; // a glyph
            }
            if v.iter().all(|v| v.color.a() == 0) {
                continue;
            }
            let p = v.map(|v| (v.pos.x * scale, v.pos.y * scale));
            let area2 = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area2.abs() < 1e-6 {
                continue;
            }
            let lo = |c: fn(&(f32, f32)) -> f32| p.iter().map(c).fold(f32::INFINITY, f32::min).floor() as i32;
            let hi = |c: fn(&(f32, f32)) -> f32| p.iter().map(c).fold(f32::NEG_INFINITY, f32::max).ceil() as i32;
            let x0 = lo(|q| q.0).max(clip[0]).max(area[0]);
            let y0 = lo(|q| q.1).max(clip[1]).max(area[1]);
            let x1 = hi(|q| q.0).min(clip[2]).min(area[0] + area[2]);
            let y1 = hi(|q| q.1).min(clip[3]).min(area[1] + area[3]);
            for y in y0..y1 {
                for x in x0..x1 {
                    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                    // Barycentric weights of the pixel centre.
                    let w1 = ((cx - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (cy - p[0].1)) / area2;
                    let w2 = ((p[1].0 - p[0].0) * (cy - p[0].1) - (cx - p[0].0) * (p[1].1 - p[0].1)) / area2;
                    let w0 = 1.0 - w1 - w2;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let mut a = (w0 * v[0].color.a() as f32 + w1 * v[1].color.a() as f32 + w2 * v[2].color.a() as f32) / 255.0;
                    if let Some(([tw, th], alpha)) = picture {
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                        let t = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let (tx, ty) = (((u * *tw as f32) as usize).min(tw - 1), ((t * *th as f32) as usize).min(th - 1));
                        a *= alpha[ty * tw + tx] as f32 / 255.0;
                    }
                    let m = &mut out[(y - area[1]) as usize * aw + (x - area[0]) as usize];
                    *m += a * (1.0 - *m);
                }
            }
        }
    }
    out
}

/// The inked pixels as rects [x0, y0, x1, y1): the runs of each row, a run repeated on the next rows grown downwards.
fn ink_runs(w: usize, h: usize, ink: impl Fn(usize, usize) -> bool) -> Vec<[usize; 4]> {
    let (mut done, mut open): (Vec<[usize; 4]>, Vec<[usize; 4]>) = (vec![], vec![]);
    for y in 0..=h {
        let mut next = vec![];
        let mut x = 0;
        while y < h && x < w {
            if !ink(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < w && ink(x, y) {
                x += 1;
            }
            next.push(match open.iter().position(|r| r[0] == start && r[2] == x) {
                Some(i) => open.swap_remove(i),
                None => [start, y, x, y],
            });
        }
        done.append(&mut open);
        open = next;
        for r in &mut open {
            r[3] = y + 1;
        }
    }
    done
}

/// While the frame is drawn, right before it is presented (the paint callback `frame` adds): each page goes where this
/// frame paints its card.
fn present() {
    VIEWS.with_borrow_mut(|views| views.live.values_mut().for_each(View::flush));
}

/// The paint callback of the wgpu renderer (no hardware acceleration): `finish_prepare` runs as the frame is encoded.
struct Present(fn());

impl eframe::egui_wgpu::CallbackTrait for Present {
    fn finish_prepare(&self, _: &eframe::egui_wgpu::wgpu::Device, _: &eframe::egui_wgpu::wgpu::Queue, _: &mut eframe::egui_wgpu::wgpu::CommandEncoder, _: &mut eframe::egui_wgpu::CallbackResources) -> Vec<eframe::egui_wgpu::wgpu::CommandBuffer> {
        (self.0)();
        vec![]
    }
    fn paint(&self, _: egui::PaintCallbackInfo, _: &mut eframe::egui_wgpu::wgpu::RenderPass<'static>, _: &eframe::egui_wgpu::CallbackResources) {}
}

// Own (owner request 2026-11-19, BUGS #69): shared with the app windows (native_window.rs).
/// `f` runs while this frame is drawn, after every other shape, right before it is presented (a paint callback last on
/// the top layer): what a native window does then reaches the screen with the frame. `id` names the callback's layer.
pub(crate) fn at_present(ctx: &egui::Context, id: &str, f: fn()) {
    let at = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
    // The renderer main.rs picked: glow with hardware acceleration, wgpu without.
    let callback = if GPU.load(std::sync::atomic::Ordering::Relaxed) {
        egui::PaintCallback { rect: at, callback: std::sync::Arc::new(eframe::egui_glow::CallbackFn::new(move |_, _| f())) }
    } else {
        eframe::egui_wgpu::Callback::new_paint_callback(at, Present(f))
    };
    ctx.layer_painter(LayerId::new(egui::Order::Debug, egui::Id::unique(id))).add(Shape::Callback(callback));
}

fn key(w: &Want) -> String {
    format!("{}|{}", w.partition, w.agent.as_deref().unwrap_or_default())
}

/// The card's page this frame (called from its paint).
pub fn want(w: Want) {
    VIEWS.with_borrow_mut(|v| v.wanted.push(w));
}

/// Whether a card asked for its page this frame.
pub fn wanted(node: &str) -> bool {
    VIEWS.with_borrow(|v| v.wanted.iter().any(|w| w.node == node))
}

pub(crate) fn webview_of(node: &str) -> Option<ICoreWebView2> {
    VIEWS.with_borrow(|v| v.live.get(node).and_then(|view| view.live.borrow().webview.clone()))
}

/// canGoBack, canGoForward of the card's page; both false while it has none.
pub fn history(node: &str) -> (bool, bool) {
    // Own (BUGS #537): a Servo portal's page is servo_view's.
    if crate::servo_view::is(node) {
        return crate::servo_view::history(node);
    }
    let Some(webview) = webview_of(node) else { return (false, false) };
    let (mut back, mut forward) = (BOOL(0), BOOL(0));
    unsafe {
        let _ = webview.CanGoBack(&mut back);
        let _ = webview.CanGoForward(&mut forward);
    }
    (back.as_bool(), forward.as_bool())
}

/// The address the page last navigated to, and whether it is new since the card last asked (it then stores it).
pub fn address(node: &str) -> Option<(String, bool)> {
    if crate::servo_view::is(node) {
        return crate::servo_view::address(node);
    }
    VIEWS.with_borrow(|v| {
        let mut live = v.live.get(node)?.live.borrow_mut();
        let unread = std::mem::take(&mut live.unread);
        live.address.clone().map(|a| (a, unread))
    })
}

/// goBack, goForward, reload, loadURL on the card's page; false while it has none.
pub fn act(node: &str, act: Act) -> bool {
    if crate::servo_view::is(node) {
        return crate::servo_view::act(node, act);
    }
    let Some(webview) = webview_of(node) else { return false };
    unsafe {
        let _ = match act {
            Act::Back => webview.GoBack(),
            Act::Forward => webview.GoForward(),
            Act::Reload => webview.Reload(),
            Act::Load(url) => {
                let url = local_page(&url);
                map_local_pages(&webview);
                webview.Navigate(&HSTRING::from(url))
            }
            Act::DevTools => webview.OpenDevToolsWindow(),
        };
    }
    true
}

/// Own (owner request 2026-11-24): the page's own zoom, when it changed since the card last asked (it then keeps it).
pub fn page_zoom(node: &str) -> Option<f64> {
    VIEWS.with_borrow(|v| v.live.get(node)?.live.borrow_mut().page_zoom.take())
}

/// The console lines the card's page kept, forgotten when `clear`; None while it has no page.
pub fn logs(node: &str, clear: bool) -> Option<Vec<String>> {
    VIEWS.with_borrow(|v| {
        let mut live = v.live.get(node)?.live.borrow_mut();
        live.webview.as_ref()?;
        Some(if clear { live.logs.drain(..).collect() } else { live.logs.iter().cloned().collect() })
    })
}

/// One DevTools console event as one short line: `log: a b`, `error: Uncaught TypeError: ... (url:line)`,
/// `warning: ...`; None for what is not worth an agent's tokens (the browser's verbose notes).
fn console_line(event: &str, p: &Value) -> Option<String> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let at = |url: &Value, line: &Value| match (url.as_str().filter(|u| !u.is_empty()), line.as_i64()) {
        (Some(u), Some(n)) => format!(" ({u}:{})", n + 1),
        (Some(u), None) => format!(" ({u})"),
        _ => String::new(),
    };
    let line = match event {
        "Runtime.consoleAPICalled" => {
            let arg = |a: &Value| match &a["value"] {
                Value::String(t) => t.clone(),
                Value::Null => ["unserializableValue", "description", "subtype", "type"].iter().find_map(|k| a[*k].as_str()).unwrap_or_default().to_string(),
                v => v.to_string(),
            };
            format!("{}: {}", s(&p["type"]), p["args"].as_array()?.iter().map(arg).collect::<Vec<_>>().join(" "))
        }
        "Runtime.exceptionThrown" => {
            let d = &p["exceptionDetails"];
            let what = d["exception"]["description"].as_str().and_then(|t| t.lines().next()).unwrap_or_default();
            format!("error: {} {what}{}", s(&d["text"]), at(&d["url"], &d["lineNumber"]))
        }
        _ => {
            let e = &p["entry"];
            if e["level"] == "verbose" { return None; }
            format!("{}: {}{}", s(&e["level"]), s(&e["text"]), at(&e["url"], &e["lineNumber"]))
        }
    };
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(if line.chars().count() > 300 { format!("{}...", line.chars().take(300).collect::<String>()) } else { line })
}

/// Own (owner item 76, 2026-11-19): this thread holds the pages (the window's thread), the only one that can picture them.
pub fn holds_pages() -> bool {
    VIEWS.try_with(|v| v.try_borrow().is_ok_and(|v| !v.live.is_empty())).unwrap_or(false)
}

/// getWebContentsId: the id the desktop's `capture` takes for this card's page.
pub fn contents_id(node: &str) -> Option<u64> {
    VIEWS.with_borrow(|v| v.live.get(node).filter(|view| view.live.borrow().webview.is_some()).map(|view| view.id))
}

pub type Picture = Result<(Vec<u8>, f64, f64), String>;

/// ork-desktop's `capture` option: (page id, area in points of the page's window from its top left, or None for the
/// visible page) -> (PNG, width, height), handed to `done` when the page answers. Only on the window's thread (the pages
/// live there); elsewhere every id is refused.
pub fn capture(contents_id: u64, area: Option<&Value>, done: impl FnOnce(Picture) + 'static) {
    let found = VIEWS.try_with(|v| {
        let views = v.try_borrow().ok()?;
        let view = views.live.values().find(|view| view.id == contents_id)?;
        let live = view.live.borrow();
        Some((view.live.clone(), live.webview.clone()?, live.controller.clone()?))
    });
    let Some((live, webview, controller)) = found.ok().flatten() else { return done(Err(format!("Orkestri portal: not-a-portal-page ({contents_id})"))) };
    let (slot, page) = (live.clone(), webview.clone());
    let shoot = move |params: Result<Value, String>| match params {
        Err(e) => done(Err(e)),
        Ok(params) => devtools(&slot, &page, "Page.captureScreenshot", params, move |shot| {
            done(shot.and_then(|shot| {
                use base64::Engine;
                let png = base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?;
                let size = |at: usize| png.get(at..at + 4).map_or(0.0, |b| u32::from_be_bytes(b.try_into().unwrap()) as f64);
                let (width, height) = (size(16), size(20)); // the IHDR chunk
                Ok((png, width, height))
            }))
        }),
    };
    let Some(area) = area.cloned() else { return shoot(Ok(json!({ "format": "png" }))) };
    let mut zoom = 1.0;
    if let Err(e) = unsafe { controller.ZoomFactor(&mut zoom) } {
        return shoot(Err(e.to_string()));
    }
    devtools(&live, &webview, "Page.getLayoutMetrics", json!({}), move |m| {
        let f = |v: &Value| v.as_f64().unwrap_or(0.0);
        shoot(m.map(|m| json!({ "format": "png", "clip": clip(&area, (f(&m["cssVisualViewport"]["pageX"]), f(&m["cssVisualViewport"]["pageY"])), zoom) })))
    });
}

/// The protocol's clip for `area` (points of the page's window) of a page scrolled to `scroll` (css px) at `zoom` (the
/// camera's, SetZoomFactor): it clips the document in device-independent pixels, a css px times the zoom, so the
/// scroll is zoomed and the area is not; `scale` gives the picture one pixel per css px, as the page is at 100%.
/// Own (owner report 106, 2026-11-20): the area went as css px, so out of 100% the picture held more than the page:
/// zoomed out, the page drawn small in its top left corner and the rest of the card the page's background.
fn clip(area: &Value, scroll: (f64, f64), zoom: f64) -> Value {
    let f = |k: &str| area[k].as_f64().unwrap_or(0.0);
    json!({ "x": scroll.0 * zoom + f("x"), "y": scroll.1 * zoom + f("y"), "width": f("width"), "height": f("height"), "scale": 1.0 / zoom })
}

/// Own (BUGS #131): a DevTools call on the page, answered to `done` on this thread whenever the page answers. Never
/// waited for: a page that hangs (a script that never ends, a dialog) held the window's thread here, and with it the
/// whole window and every other portal. Until answered it counts in `calls` (a page late by STALL shows as stopped).
fn devtools(live: &Rc<RefCell<Live>>, webview: &ICoreWebView2, method: &str, params: Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    let id = {
        let mut l = live.borrow_mut();
        l.next_call += 1;
        let id = l.next_call;
        l.calls.insert(id, std::time::Instant::now());
        id
    };
    let done: Rc<RefCell<Option<Box<dyn FnOnce(Result<Value, String>)>>>> = Rc::new(RefCell::new(Some(Box::new(done))));
    let (slot, answer) = (live.clone(), done.clone());
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
        if let Ok(mut l) = slot.try_borrow_mut() {
            l.calls.remove(&id);
        }
        if let Some(done) = answer.borrow_mut().take() {
            done(result.map_err(|e| e.to_string()).and_then(|_| serde_json::from_str(&json).map_err(|e| e.to_string())));
        }
        Ok(())
    }));
    if let Err(e) = unsafe { webview.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &handler) } {
        live.borrow_mut().calls.remove(&id);
        if let Some(done) = done.borrow_mut().take() {
            done(Err(e.to_string()));
        }
    }
}

/// A DevTools call on the page of portal card `node` (`devtools`); refused at once while it has no page.
pub(crate) fn call(node: &str, method: &str, params: Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    let found = VIEWS.with_borrow(|v| v.live.get(node).and_then(|view| Some((view.live.clone(), view.live.borrow().webview.clone()?))));
    match found {
        Some((live, webview)) => devtools(&live, &webview, method, params, done),
        None => done(Err(crate::portal_ops::GONE.into())),
    }
}

thread_local! {
    /// Own (BUGS #617): the colours each extension page was last given, and which web view took them.
    static THEMED: RefCell<HashMap<String, (usize, String)>> = RefCell::default();
}

/// Own (owner request 2026-12-17, BUGS #617): an extension's page takes the app's theme as CSS variables (`--ork-bg`,
/// `--ork-accent`, ...): put on the page now and on every page it loads after, again when the theme changes.
pub fn theme_page(node: &str, css: &str) {
    let Some(webview) = webview_of(node) else { return };
    let seen = (webview.as_raw() as usize, css.to_owned());
    if THEMED.with_borrow(|t| t.get(node) == Some(&seen)) {
        return;
    }
    THEMED.with_borrow_mut(|t| t.insert(node.to_owned(), seen));
    let js = format!(
        "(()=>{{const s=new CSSStyleSheet();s.replaceSync({});s.ork=1;document.adoptedStyleSheets=[...document.adoptedStyleSheets.filter(x=>!x.ork),s];dispatchEvent(new Event('orkestri-theme'))}})()",
        json!(css)
    );
    call(node, "Page.addScriptToEvaluateOnNewDocument", json!({ "source": js }), |_| {});
    call(node, "Runtime.evaluate", json!({ "expression": js }), |_| {});
}

/// Own (BUGS #131): what the card's page waits for the person to answer, if anything: a dialog, a permission, a sign-in,
/// or that it stopped (its process ended, or a call has waited STALL since the person last chose to wait).
pub fn asked(node: &str) -> Option<Asked> {
    if crate::servo_view::is(node) {
        return crate::servo_view::asked(node);
    }
    VIEWS.with_borrow(|v| {
        let live = v.live.get(node)?.live.borrow();
        if let Some((asked, _)) = live.asks.front() {
            return Some(asked.clone());
        }
        if let Some(kind) = live.failed {
            return Some(Asked::Stopped { crashed: kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE });
        }
        stalled(&live.calls, live.waited, std::time::Instant::now()).then_some(Asked::Stopped { crashed: false })
    })
}

/// The person's (or an agent's) answer to what the page asked: `yes` (OK, Permitir, Entrar, Recarregar) or not
/// (Cancelar, Negar, Aguardar), with what was typed. A page that stopped is made anew on yes, waited for on no.
pub fn answer(node: &str, yes: bool, first: String, second: String) {
    if crate::servo_view::is(node) {
        // A page whose program ended is opened again on yes.
        if yes && matches!(crate::servo_view::asked(node), Some(Asked::Stopped { .. })) {
            return crate::servo_view::restart(node);
        }
        return crate::servo_view::answer(node, yes, first);
    }
    let pending = VIEWS.with_borrow(|v| {
        let mut live = v.live.get(node)?.live.borrow_mut();
        let pending = live.asks.pop_front();
        if pending.is_none() && !yes {
            live.waited = Some(std::time::Instant::now());
            live.failed = None;
        }
        Some(pending)
    });
    match pending {
        Some(Some((_, answer))) => answer(yes, first, second),
        Some(None) if yes => remake(node),
        _ => {}
    }
}

/// The card's page closed; the next frame that paints the card makes it anew (a new page process).
fn remake(node: &str) {
    VIEWS.with_borrow_mut(|v| {
        if let Some(mut view) = v.live.remove(node) {
            view.close();
        }
    });
}

/// Own (BUGS #131): the page asks the person: what it waits on, kept on the page until answered, after what it asked
/// before.
fn ask(live: &Rc<RefCell<Live>>, ctx: &egui::Context, asked: Asked, answer: Answer) {
    match live.try_borrow_mut() {
        Ok(mut l) => l.asks.push_back((asked, answer)),
        Err(_) => answer(false, String::new(), String::new()),
    }
    ctx.request_repaint();
}

/// After the whole UI is painted: each wanted page is made, placed, clipped, zoomed and muted; the others are closed,
/// except those of `kept` (Own, BUGS #188: portals kept open in the background), hidden until their card shows again.
pub fn frame(ui: &egui::Ui, frame: &mut eframe::Frame, kept: &std::collections::HashSet<String>) {
    crate::crashlog::at("portal: pages");
        crate::crashlog::at("portal: frame");
    let parent = {
        let Ok(handle) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
        crate::bridge::WINDOW.store(win.hwnd.get(), std::sync::atomic::Ordering::Relaxed);
        HWND(win.hwnd.get() as _)
    };
    let ctx = ui.ctx().clone();
    let scale = ctx.pixels_per_point();
    let order = layers(&ctx);
    VIEWS.with_borrow_mut(|views| {
        let wanted = std::mem::take(&mut views.wanted);
        let held = std::mem::take(&mut views.held);
        // Own (BUGS #131): the pages' browser ended: every page and the environment are made anew.
        if views.live.values().any(|view| view.live.borrow().failed == Some(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED)) {
            views.live.drain().for_each(|(_, mut view)| view.close());
            *views.env.borrow_mut() = Env::Idle;
        }
        views.live.retain(|node, view| {
            let want = wanted.iter().find(|w| w.node == *node);
            let keep = match want {
                Some(w) => key(w) == view.key,
                None => kept.contains(node),
            };
            if !keep {
                view.close();
            } else if want.is_none() {
                view.park();
            }
            keep
        });
        for w in &wanted {
            let open = ctx.graphics(|g| uncovered(g, &order, w.layer, w.fill, w.page, w.clip)).map(|(visible, shapes)| (visible, ctx.tessellate(shapes, scale)));
            if !views.live.contains_key(&w.node) {
                // Nothing is made for a page that is not on screen.
                let Some(env) = (open.is_some() || w.behind).then(|| environment(views, &ctx)).flatten() else { continue };
                views.next += 1;
                match View::new(&env, parent, w, views.next, &ctx) {
                    Ok(view) => drop(views.live.insert(w.node.clone(), view)),
                    Err(e) => eprintln!("portal page not made: {e}"),
                }
            }
            if let Some(view) = views.live.get_mut(&w.node) {
                view.want(w, open, scale, w.input && !held, &views.masks, frame);
            }
        }
        if !views.live.is_empty() {
            at_present(&ctx, "ork-webview-present", present);
        }
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = wanted.iter().filter(|w| w.clip.is_positive()).map(|w| w.node.clone()).collect();
        // Own (owner item 128): while pages that keep their logins are open, their session cookies each minute.
        if views.live.values().any(|view| view.live.borrow().keep) {
            if views.kept.is_none_or(|at| at.elapsed() >= KEEP_EVERY) {
                views.kept = Some(std::time::Instant::now());
                for view in views.live.values() {
                    let live = view.live.borrow();
                    if let (true, Some(webview)) = (live.keep, live.webview.as_ref()) {
                        keep_sessions(webview);
                    }
                }
            }
            ctx.request_repaint_after(KEEP_EVERY.saturating_sub(views.kept.map_or_else(Default::default, |at| at.elapsed())));
        }
        // Own (BUGS #131): while a call waits for a page, its card looks again each second (late by STALL: stopped).
        if views.live.values().any(|view| !view.live.borrow().calls.is_empty()) {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        // A press in the egui UI takes the keyboard back from a page (presses on a page never reach egui).
        if ctx.input(|i| i.pointer.any_pressed()) && !views.live.values().any(|view| view.grab.took_press) {
            let focus = unsafe { GetFocus() };
            if views.live.values().any(|view| unsafe { IsChild(view.host, focus) }.as_bool()) {
                take_focus(parent);
            }
        }
    });
}

/// Own (owner report 2026-11-25, BUGS #303: "travou quando fui clicar na barra de URL" of a second portal, the ClickUp
/// one open): the keyboard back from a page to the app. SetFocus waits for the window that has the keyboard (the page's,
/// in the browser's process) to let it go; a page busy at that moment held the whole app (Windows closed it as hung).
/// The page's window is asked first, for at most 150 ms; one that does not answer keeps the keyboard this time (the next
/// press asks again) and the app goes on.
fn take_focus(to: HWND) {
    crate::crashlog::at("portal: keyboard back from a page");
    unsafe {
        let focus = GetFocus();
        if !focus.is_invalid() && focus != to {
            let mut out = 0usize;
            if SendMessageTimeoutW(focus, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 150, Some(&mut out)).0 == 0 {
                eprintln!("portal: a busy page kept the keyboard (not taken back, the app goes on)");
                return;
            }
        }
        let _ = SetFocus(Some(to));
    }
}

/// The layers back to front, then those painted without an area (menus paint on a layer of their own).
pub(crate) fn layers(ctx: &egui::Context) -> Vec<LayerId> {
    let mut order: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    let painted: Vec<LayerId> = ctx.viewport(|v| v.this_pass.widgets.layer_ids().collect());
    order.extend(painted.into_iter().filter(|l| !order.contains(l)).collect::<Vec<_>>());
    order
}

/// The visible part of a page (painted as the rect shape `fill` of `layer`, seen through `clip`) and the shapes painted
/// over it, or None when nothing of it shows. Also the place of an app's native window (native_window.rs).
pub(crate) fn uncovered(g: &egui::layers::GraphicLayers, order: &[LayerId], layer: LayerId, fill: ShapeIdx, page: Rect, clip: Rect) -> Option<(Rect, Vec<egui::epaint::ClippedShape>)> {
    let list = g.get(layer)?;
    // The page's paper must still be where the card painted it (the tilted canvas projects it elsewhere).
    if !list.all_entries().nth(fill.0).is_some_and(|s| matches!(&s.shape, Shape::Rect(r) if r.rect == page)) {
        return None;
    }
    let visible = page.intersect(clip);
    if !visible.is_positive() {
        return None;
    }
    let rank = |l: &LayerId| order.iter().position(|x| x == l);
    let above = |l: &LayerId| l.order > layer.order || (l.order == layer.order && rank(l).zip(rank(&layer)).is_some_and(|(a, b)| a > b));
    let over = |s: &&egui::epaint::ClippedShape| !matches!(s.shape, Shape::Callback(_)) && s.shape.visual_bounding_rect().intersect(s.clip_rect).intersects(visible);
    let mut shapes: Vec<egui::epaint::ClippedShape> = list.all_entries().skip(fill.0 + 1).filter(over).cloned().collect();
    for layer in order.iter().filter(|l| above(l)) {
        shapes.extend(g.get(*layer).into_iter().flat_map(|p| p.all_entries()).filter(over).cloned());
    }
    // An opaque box over all of it (a dialog's backdrop is not one: it is translucent) hides the page.
    if shapes.iter().any(|s| matches!(&s.shape, Shape::Rect(r) if r.fill.a() == 255 && r.corner_radius == egui::CornerRadius::ZERO && r.rect.intersect(s.clip_rect).contains_rect(visible))) {
        return None;
    }
    Some((visible, shapes))
}

/// The preference "hardwareAcceleration" as the app started with it (main.rs).
pub static GPU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Own (owner report 2026-11-27, BUGS #369): a WebView2 browser an earlier Orkestri left running (its Orkestri gone, the
/// browser not) keeps this profile's folder, and a new Orkestri's portals join it: on the owner's PC it had stopped
/// drawing (after "Memory Pressure: Critical"), so every portal stayed white across restarts. Before the first portal,
/// such a browser of this folder whose Orkestri is gone is ended with its children. Answers whether that check is done.
fn orphans_ended(folder: &std::path::Path, ctx: &egui::Context) -> bool {
    static STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0); // 0 not begun, 1 going, 2 done
    use std::sync::atomic::Ordering::SeqCst;
    if STATE.load(SeqCst) == 2 {
        return true;
    }
    if STATE.compare_exchange(0, 1, SeqCst, SeqCst).is_ok() {
        let (folder, ctx) = (folder.to_string_lossy().replace('\'', "''"), ctx.clone());
        std::thread::spawn(move || {
            let script = format!("Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object {{ $_.CommandLine -like '*--webview-exe-name=Orkestri.exe*' -and $_.CommandLine -notlike '*--type=*' -and $_.CommandLine -like '*{folder}*' -and -not (Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue) }} | ForEach-Object {{ taskkill /PID $_.ProcessId /T /F | Out-Null; \"ended $($_.ProcessId)\" }}");
            use ork_os::NoWindow;
            let out = std::process::Command::new(ork_os::system_tool("WindowsPowerShell\\v1.0\\powershell")).no_window().args(["-NoProfile", "-Command", &script]).output();
            if let Ok(out) = out && !out.stdout.is_empty() {
                eprintln!("portal browser left by an earlier Orkestri: {}", String::from_utf8_lossy(&out.stdout).trim());
            }
            STATE.store(2, SeqCst);
            ctx.request_repaint();
        });
    }
    false
}

fn environment(views: &mut Views, ctx: &egui::Context) -> Option<ICoreWebView2Environment> {
    if let Env::Ready(env) = &*views.env.borrow() {
        return Some(env.clone());
    }
    if !matches!(*views.env.borrow(), Env::Idle) {
        return None;
    }
    if !orphans_ended(&crate::bridge::webview_folder(), ctx) {
        return None;
    }
    *views.env.borrow_mut() = Env::Pending;
    let (slot, ctx) = (views.env.clone(), ctx.clone());
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
        *slot.borrow_mut() = match (result, env) {
            (Ok(()), Some(env)) => Env::Ready(env),
            (result, _) => {
                eprintln!("portal environment not made: {result:?}");
                Env::Failed
            }
        };
        ctx.request_repaint();
        Ok(())
    }));
    let folder = crate::bridge::webview_folder();
    // Own (owner request 2026-11-18): without hardware acceleration the pages draw without the GPU, as Electron's switch does.
    let options = webview2_com::CoreWebView2EnvironmentOptions::default();
    if !GPU.load(std::sync::atomic::Ordering::Relaxed) {
        unsafe { options.set_additional_browser_arguments("--disable-gpu".into()) };
    }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let made = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(folder.as_os_str()), &options, &handler) };
    if made.is_err() {
        *views.env.borrow_mut() = Env::Failed;
    }
    None
}

/// Own (owner request 2026-11-27, BUGS #368): a web page of this computer (an .html pasted on the canvas, `file:///…`)
/// is served to its portal from its folder under an https name of its own (WebView2's virtual host), so the portal
/// keeps http and https only and the page reaches nothing else of the disk. The names are kept in the profile
/// (`local-pages.json`), mapped again in every portal as it starts.
fn local_pages() -> std::path::PathBuf {
    crate::bridge::webview_folder().join("local-pages.json")
}

/// `url` as the portal loads it: a `file:///` page by its https name (its folder mapped for it); any other as it is.
pub fn local_page(url: &str) -> String {
    let Some(path) = url.strip_prefix("file:///") else { return url.to_owned() };
    // Own (BUGS #396): a query (a page app's `?card=`) goes along to the https name.
    let (path, query) = path.split_once('?').map_or((path, String::new()), |(p, q)| (p, format!("?{q}")));
    // Own (owner request 2026-11-29, BUGS #399): a page app's `files=file:///<folder>/`, the card's workspace folder, is
    // served by an https name of its own too, so the page reads the files an agent writes there (a model, a G-code).
    let query = match query.split_once("files=file:///") {
        Some((before, rest)) => {
            let (folder, after) = rest.split_once('&').map_or((rest, String::new()), |(f, a)| (f, format!("&{a}")));
            let folder = folder.replace("%20", " ").replace('/', "\\").trim_end_matches('\\').to_owned();
            format!("{before}files=https://{}/{after}", files_host(&folder))
        }
        None => query,
    };
    let path = path.replace("%20", " ");
    let file = std::path::Path::new(&path);
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else { return url.to_owned() };
    let host = host_of(&folder.to_string_lossy().replace('/', "\\"));
    format!("https://{host}/{}{query}", name.to_string_lossy().replace(' ', "%20"))
}

/// Own (BUGS #415): `https://<name>/` of a page app of an installed extension (a page under `<profile>\extensions`), the
/// one kind of page that may talk to Orkestri.
fn package_origin(url: &str) -> Option<String> {
    let root = std::path::PathBuf::from(std::env::var_os("ORKESTRI_PROFILE")?).join("extensions").to_string_lossy().to_lowercase();
    // The card keeps the page's https name (`local_page`): its folder is the one local-pages.json maps it to.
    let host = local_page(url).strip_prefix("https://")?.split(['/', '?']).next()?.to_owned();
    let known: serde_json::Map<String, Value> = std::fs::read(local_pages()).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
    let folder = known.get(&host)?.as_str()?.to_lowercase();
    (folder.starts_with(&format!("{}\\", root.trim_end_matches('\\'))) && !folder.contains("..")).then(|| format!("https://{host}/"))
}

/// Own (BUGS #399): the https name a page app reads the workspace's folder by. The page is another origin, so this one
/// name allows cross-origin reads (`files:` in `local-pages.json`); it is random, kept per folder, so no page on the web
/// can guess it.
fn files_host(folder: &str) -> String {
    let mut known: serde_json::Map<String, Value> = std::fs::read(local_pages()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let tagged = format!("files:{folder}");
    if let Some((host, _)) = known.iter().find(|(_, v)| v.as_str().is_some_and(|v| v.eq_ignore_ascii_case(&tagged))) {
        return host.clone();
    }
    let host = format!("f{}.local-page.orkestri", &ork_core::random_uuid().replace('-', "")[..24]);
    if !crate::bridge::webview_folder().as_os_str().is_empty() {
        known.insert(host.clone(), json!(tagged));
        let _ = std::fs::write(local_pages(), Value::Object(known).to_string());
    }
    host
}

/// The https name of a folder of this computer, kept in `local-pages.json` so every portal maps it (map_local_pages).
fn host_of(folder: &str) -> String {
    let host = format!("p{}.local-page.orkestri", &ork_ext::sha256_hex(folder.to_lowercase().as_bytes())[..12]);
    let mut known: serde_json::Map<String, Value> = std::fs::read(local_pages()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if known.get(&host).and_then(Value::as_str) != Some(folder) && !crate::bridge::webview_folder().as_os_str().is_empty() {
        known.insert(host.clone(), json!(folder));
        let _ = std::fs::write(local_pages(), Value::Object(known).to_string());
    }
    host
}

/// Every local page's folder mapped in `webview` (before it loads one of them).
fn map_local_pages(webview: &ICoreWebView2) {
    let Ok(three) = webview.cast::<ICoreWebView2_3>() else { return };
    let known: serde_json::Map<String, Value> = std::fs::read(local_pages()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for (host, folder) in known {
        if let Some(folder) = folder.as_str() {
            // Own (BUGS #399): a page app's files folder is read cross-origin; any other page is its own only.
            let (folder, kind) = match folder.strip_prefix("files:") {
                Some(f) => (f, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW),
                None => (folder, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS),
            };
            unsafe { let _ = three.SetVirtualHostNameToFolderMapping(&HSTRING::from(host), &HSTRING::from(folder), kind); }
        }
    }
}

/// portal-host.cjs `allowedUrl`: http and https only.
fn web(url: &str) -> bool {
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

// Own (owner request 2026-11-24): a captured page. A page's window is composed by Windows apart from the app's frame, so
// on a zoom the two never change in the same frame (a tremble of one frame). A captured page draws into a composition
// visual no window shows; Windows.Graphics.Capture hands its frames over, each copied into a texture the card paints as
// its paper, in the same frame as the card. The page keeps its size at zoom 1 (css px as the window's page has them) and
// is never told the camera's zoom: the texture is scaled, as Electron scales a <webview> under a CSS transform. The host
// window stays (the page's keyboard focus lives in it) with an empty region; the pointer reaches the page from the card.
// Own (BUGS #187): with hardware acceleration each frame stays on the GPU: copied into a Direct3D texture the glow
// renderer shares (WGL_NV_DX_interop2), its mipmaps made there. Read back through the CPU (a staging texture, mapped,
// uploaded to egui) only without it (the wgpu renderer, or a driver without the extension): ~25 ms a frame.
// Zoomed in past 1 the page is the scaled-up raster (blurred).

use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat};
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use eframe::glow::{self, HasContext};

/// WGL_NV_DX_interop2 on the window's GL context, opened on the capture's Direct3D device (one per thread).
struct Interop {
    device: windows::Win32::Foundation::HANDLE,
    register: unsafe extern "system" fn(windows::Win32::Foundation::HANDLE, *mut core::ffi::c_void, u32, u32, u32) -> windows::Win32::Foundation::HANDLE,
    unregister: unsafe extern "system" fn(windows::Win32::Foundation::HANDLE, windows::Win32::Foundation::HANDLE) -> BOOL,
    lock: unsafe extern "system" fn(windows::Win32::Foundation::HANDLE, i32, *mut windows::Win32::Foundation::HANDLE) -> BOOL,
    unlock: unsafe extern "system" fn(windows::Win32::Foundation::HANDLE, i32, *mut windows::Win32::Foundation::HANDLE) -> BOOL,
}

thread_local! {
    /// Looked up once: None inside when the driver has no interop (the frames then go through the CPU).
    static INTEROP: RefCell<Option<Option<Rc<Interop>>>> = RefCell::default();
}

fn interop() -> Option<Rc<Interop>> {
    INTEROP.with_borrow_mut(|slot| {
        slot.get_or_insert_with(|| unsafe {
            use windows::Win32::Graphics::OpenGL::wglGetProcAddress;
            // Own (owner report 2026-11-26, BUGS #329): on Intel graphics (seen on a UHD 630) the shared texture comes
            // out black, every portal a black page; their frames go through the CPU there, the app stays on the GPU.
            // ponytail: by vendor, every Intel; a check of the first shared frame would keep the GPU path where it works.
            let dxgi: windows::Win32::Graphics::Dxgi::IDXGIDevice = grabber().ok()?.d3d.cast().ok()?;
            if dxgi.GetAdapter().and_then(|a| a.GetDesc()).is_ok_and(|d| d.VendorId == 0x8086) {
                eprintln!("portal frames through the CPU: Intel graphics");
                return None;
            }
            let f = |name: &[u8]| wglGetProcAddress(windows::core::PCSTR(name.as_ptr()));
            let (open, register, unregister, lock, unlock) =
                (f(b"wglDXOpenDeviceNV\0")?, f(b"wglDXRegisterObjectNV\0")?, f(b"wglDXUnregisterObjectNV\0")?, f(b"wglDXLockObjectsNV\0")?, f(b"wglDXUnlockObjectsNV\0")?);
            let open: unsafe extern "system" fn(*mut core::ffi::c_void) -> windows::Win32::Foundation::HANDLE = std::mem::transmute(open);
            let device = open(grabber().ok()?.d3d.as_raw());
            if device.is_invalid() || device.0.is_null() {
                eprintln!("portal frames through the CPU: wglDXOpenDeviceNV failed");
                return None;
            }
            Some(Rc::new(Interop { device, register: std::mem::transmute(register), unregister: std::mem::transmute(unregister), lock: std::mem::transmute(lock), unlock: std::mem::transmute(unlock) }))
        })
        .clone()
    })
}

/// A page's texture on the GPU: the Direct3D texture its frames are copied into and the GL texture egui paints, the
/// same memory; locked by GL except while a frame is copied in.
struct Shared {
    interop: Rc<Interop>,
    gl: std::sync::Arc<glow::Context>,
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    gl_texture: glow::Texture,
    handle: windows::Win32::Foundation::HANDLE,
    id: TextureId,
    size: [u32; 2],
}

impl Shared {
    fn new(app: &mut eframe::Frame, interop: Rc<Interop>, size: [u32; 2]) -> windows::core::Result<Shared> {
        let fail = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
        let gl = app.gl().ok_or_else(fail)?.clone();
        let g = grabber()?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size[0],
            Height: size[1],
            MipLevels: 0,
            ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let (mut texture, mut view) = (None, None);
        unsafe {
            g.d3d.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.ok_or_else(fail)?;
            g.d3d.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let gl_texture = gl.create_texture().map_err(|_| fail())?;
            const ACCESS_READ_ONLY: u32 = 0;
            let handle = (interop.register)(interop.device, texture.as_raw(), gl_texture.0.get(), glow::TEXTURE_2D, ACCESS_READ_ONLY);
            if handle.0.is_null() {
                gl.delete_texture(gl_texture);
                return Err(fail());
            }
            let shared = Shared { interop, gl: gl.clone(), texture, view: view.ok_or_else(fail)?, gl_texture, handle, id: app.register_native_glow_texture(gl_texture), size };
            shared.lock();
            gl.bind_texture(glow::TEXTURE_2D, Some(gl_texture));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            Ok(shared)
        }
    }

    fn lock(&self) {
        let mut h = self.handle;
        let _ = unsafe { (self.interop.lock)(self.interop.device, 1, &mut h) };
    }

    fn unlock(&self) {
        let mut h = self.handle;
        let _ = unsafe { (self.interop.unlock)(self.interop.device, 1, &mut h) };
    }

    /// The `w` × `h` top left of `source` copied in (GL lets go of it meanwhile), its mipmaps made.
    fn copy(&self, source: &ID3D11Texture2D, w: u32, h: u32) -> windows::core::Result<()> {
        let g = grabber()?;
        self.unlock();
        unsafe {
            g.context.CopySubresourceRegion(&self.texture, 0, 0, 0, 0, source, 0, Some(&D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 }));
            g.context.GenerateMips(&self.view);
        }
        self.lock();
        Ok(())
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // ponytail: egui_glow keeps the id of a native texture it was handed (no way to free one); the GL name is deleted here.
        self.unlock();
        unsafe {
            let _ = (self.interop.unregister)(self.interop.device, self.handle);
            self.gl.delete_texture(self.gl_texture);
        }
    }
}

/// What every captured page of the window's thread shares: the dispatcher queue a compositor needs, the compositor, and
/// the Direct3D device the frames come on.
struct Grabber {
    _queue: windows::System::DispatcherQueueController,
    compositor: Compositor,
    d3d: ID3D11Device,
    context: ID3D11DeviceContext,
    device: IDirect3DDevice,
}

thread_local! {
    static GRABBER: RefCell<Option<Rc<Grabber>>> = RefCell::default();
}

fn grabber() -> windows::core::Result<Rc<Grabber>> {
    GRABBER.with_borrow_mut(|slot| {
        if let Some(g) = slot {
            return Ok(g.clone());
        }
        use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions};
        let queue = unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })? };
        let compositor = Compositor::new()?;
        let (mut d3d, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(None, windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE, windows::Win32::Foundation::HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, Some(&mut context))?;
        }
        let (d3d, context): (ID3D11Device, ID3D11DeviceContext) = (d3d.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?, context.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?);
        let dxgi: windows::Win32::Graphics::Dxgi::IDXGIDevice = d3d.cast()?;
        let device: IDirect3DDevice = unsafe { windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        let g = Rc::new(Grabber { _queue: queue, compositor, d3d, context, device });
        *slot = Some(g.clone());
        Ok(g)
    })
}

/// A captured page: the visual it draws in, the capture of it at the size it was given, the staging copy its frames are
/// read through, the texture the card paints, and the pointer as the page last heard it.
struct Grab {
    root: ContainerVisual,
    capture: Option<(Direct3D11CaptureFramePool, GraphicsCaptureSession)>,
    staging: Option<(ID3D11Texture2D, [u32; 2])>,
    texture: Option<egui::TextureHandle>,
    /// Own (BUGS #187): the page's texture on the GPU, shared with the glow renderer (`texture` is then unused).
    shared: Option<Shared>,
    /// A button is held since a press on the page (its moves and release still reach it); the pointer is over the page.
    pressing: bool,
    inside: bool,
    /// The last press on the page (when, where, which button), for a double click.
    last_press: Option<(f64, egui::Pos2, egui::PointerButton)>,
    /// The page took a press this frame (the app keeps its keyboard away from the page otherwise).
    took_press: bool,
    /// Own (BUGS #207): where the page takes the pointer this frame (visible and its card selected), if it does.
    taking: Option<Rect>,
}

impl Grab {
    fn new() -> windows::core::Result<Grab> {
        Ok(Grab { root: grabber()?.compositor.CreateContainerVisual()?, capture: None, staging: None, texture: None, shared: None, pressing: false, inside: false, last_press: None, took_press: false, taking: None })
    }

    /// The page given `size` px: its visual and a new capture of it at that size (each new frame asks for a repaint).
    fn resize(&mut self, size: [i32; 2], ctx: &egui::Context) -> windows::core::Result<()> {
        self.stop();
        self.root.SetSize(windows_numerics::Vector2 { X: size[0] as f32, Y: size[1] as f32 })?;
        let g = grabber()?;
        let item = GraphicsCaptureItem::CreateFromVisual(&self.root)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&g.device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, windows::Graphics::SizeInt32 { Width: size[0], Height: size[1] })?;
        let repaint = ctx.clone();
        pool.FrameArrived(&windows::Foundation::TypedEventHandler::new(move |_, _| {
            repaint.request_repaint();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        self.capture = Some((pool, session));
        Ok(())
    }

    fn stop(&mut self) {
        if let Some((pool, session)) = self.capture.take() {
            let _ = session.Close();
            let _ = pool.Close();
        }
    }

    /// The texture the card paints and its size.
    fn shown(&self) -> Option<(TextureId, [usize; 2])> {
        match (&self.shared, &self.texture) {
            (Some(s), _) => Some((s.id, [s.size[0] as usize, s.size[1] as usize])),
            (None, Some(t)) => Some((t.id(), t.size())),
            _ => None,
        }
    }

    /// The newest frame on the GPU (the glow renderer with the interop): false when it has to go through the CPU.
    fn on_gpu(&mut self, frame: &windows::Graphics::Capture::Direct3D11CaptureFrame, app: &mut eframe::Frame) -> windows::core::Result<bool> {
        let Some(interop) = app.gl().and_then(|_| interop()) else { return Ok(false) };
        let access: windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut desc) };
        let content = frame.ContentSize()?;
        let size = [(content.Width.max(1) as u32).min(desc.Width), (content.Height.max(1) as u32).min(desc.Height)];
        if self.shared.as_ref().is_none_or(|s| s.size != size) {
            self.shared = None;
            self.shared = Some(Shared::new(app, interop, size)?);
        }
        self.shared.as_ref().map_or(Ok(()), |s| s.copy(&source, size[0], size[1]))?;
        Ok(true)
    }

    /// The newest frame of the page, if one came since the last, copied into its texture.
    fn pull(&mut self, ctx: &egui::Context, app: &mut eframe::Frame) {
    crate::crashlog::at("portal: page picture");
        crate::crashlog::at("portal: pull");
        let Some((pool, _)) = &self.capture else { return };
        let mut newest = None;
        while let Ok(frame) = pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return };
        match self.on_gpu(&frame, app) {
            Ok(true) => {
                let _ = frame.Close();
                return;
            }
            Ok(false) => {}
            Err(e) => {
                eprintln!("portal frame not shared: {e}");
                self.shared = None;
            }
        }
        if let Ok(image) = self.read(&frame) {
            let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            match &mut self.texture {
                Some(t) if t.size() == image.size => t.set(image, options),
                _ => self.texture = Some(ctx.load_texture("ork-captured-page", image, options)),
            }
        }
        let _ = frame.Close();
    }

    fn read(&mut self, frame: &windows::Graphics::Capture::Direct3D11CaptureFrame) -> windows::core::Result<egui::ColorImage> {
        crate::crashlog::at("portal: read");
        let g = grabber()?;
        let access: windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut desc) };
        if self.staging.as_ref().is_none_or(|(_, s)| *s != [desc.Width, desc.Height]) {
            let staging = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..desc };
            let mut texture = None;
            unsafe { g.d3d.CreateTexture2D(&staging, None, Some(&mut texture))? };
            self.staging = texture.map(|t| (t, [desc.Width, desc.Height]));
        }
        let Some((staging, _)) = &self.staging else { return Err(windows::Win32::Foundation::E_FAIL.into()) };
        let content = frame.ContentSize()?;
        let (w, h) = ((content.Width.max(0) as u32).min(desc.Width) as usize, (content.Height.max(0) as u32).min(desc.Height) as usize);
        unsafe {
            g.context.CopyResource(staging, &source);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            g.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let mut pixels = Vec::with_capacity(w * h);
            for y in 0..h {
                let row = std::slice::from_raw_parts((mapped.pData as *const u8).add(y * mapped.RowPitch as usize), w * 4);
                pixels.extend(row.chunks_exact(4).map(|p| egui::Color32::from_rgba_premultiplied(p[2], p[1], p[0], p[3])));
            }
            g.context.Unmap(staging, 0);
            Ok(egui::ColorImage { size: [w, h], source_size: egui::vec2(w as f32, h as f32), pixels })
        }
    }
}

/// The page's cursor as egui names it (egui sets the window's cursor every frame).
fn cursor_icon(cursor: HCURSOR) -> egui::CursorIcon {
    use egui::CursorIcon as C;
    let named = [(IDC_HAND, C::PointingHand), (IDC_IBEAM, C::Text), (IDC_SIZEWE, C::ResizeHorizontal), (IDC_SIZENS, C::ResizeVertical), (IDC_SIZEALL, C::Move),
        (IDC_WAIT, C::Wait), (IDC_APPSTARTING, C::Progress), (IDC_NO, C::NotAllowed), (IDC_CROSS, C::Crosshair), (IDC_SIZENWSE, C::ResizeNwSe), (IDC_SIZENESW, C::ResizeNeSw)];
    named.into_iter().find(|(id, _)| unsafe { LoadCursorW(None, *id) }.is_ok_and(|c| c == cursor)).map_or(C::Default, |(_, icon)| icon)
}

/// The mouse message kinds and virtual keys WebView2 takes (the window messages' own numbers).
const WM_MOUSELEAVE_KIND: i32 = 0x02A3;

/// The pointer events of this frame handed to a captured page shown in `visible` of `page` (points) at `zoom`: moves and
/// presses over it, a press's moves and release wherever they go, the wheel over it; the page's points are its pixels.
#[allow(clippy::too_many_arguments)]
fn hand_pointer(grab: &mut Grab, page_input: &ICoreWebView2CompositionController, controller: &ICoreWebView2Controller, ctx: &egui::Context, page: Rect, visible: Rect, zoom: f32, ppp: f32, layer: egui::LayerId) {
    // Own (owner report 2026-11-24, BUGS #228: "editar portal... não consigo clicar em nada"): a point of the page under a
    // window of the app (a dialog, a menu, the edit box) is the app's: nothing goes to the page there.
    let visible_at = |p: egui::Pos2| visible.contains(p) && ctx.layer_id_at(p).is_none_or(|l| l == layer || l.order < layer.order);
    let (events, modifiers, now, latest, held) = ctx.input(|i| {
        use egui::PointerButton as B;
        let held = [(B::Primary, 0x1), (B::Secondary, 0x2), (B::Middle, 0x10), (B::Extra1, 0x20), (B::Extra2, 0x40)].iter().filter(|(b, _)| i.pointer.button_down(*b)).fold(0, |k, (_, v)| k | v);
        (i.events.clone(), i.modifiers, i.time, i.pointer.latest_pos(), held)
    });
    let keys = |extra: i32| COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(held | extra | if modifiers.shift { 0x4 } else { 0 } | if modifiers.ctrl { 0x8 } else { 0 });
    let at = |p: egui::Pos2| POINT { x: ((p.x - page.min.x) / zoom * ppp).round() as i32, y: ((p.y - page.min.y) / zoom * ppp).round() as i32 };
    let send = |kind: i32, keys: COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS, data: u32, point: POINT| unsafe { let _ = page_input.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND(kind), keys, data, point); };
    grab.took_press = false;
    for event in events {
        match event {
            egui::Event::PointerMoved(p) => {
                if visible_at(p) || grab.pressing {
                    grab.inside = visible_at(p);
                    send(0x0200, keys(0), 0, at(p));
                } else if std::mem::take(&mut grab.inside) {
                    send(WM_MOUSELEAVE_KIND, keys(0), 0, POINT::default());
                }
            }
            egui::Event::PointerButton { pos, button, pressed, .. } => {
                let base = match button {
                    egui::PointerButton::Primary => 0x0201,
                    egui::PointerButton::Secondary => 0x0204,
                    egui::PointerButton::Middle => 0x0207,
                    _ => 0x020B,
                };
                let x = match button {
                    egui::PointerButton::Extra1 => 1,
                    egui::PointerButton::Extra2 => 2,
                    _ => 0,
                };
                if pressed && visible_at(pos) {
                    // A second press of the same button, soon and near, is a double click (the window's own timing).
                    let double = grab.last_press.is_some_and(|(t, p, b)| b == button && now - t <= unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() } as f64 / 1000.0 && p.distance(pos) <= 4.0);
                    grab.last_press = if double { None } else { Some((now, pos, button)) };
                    grab.pressing = true;
                    grab.took_press = true;
                    crate::crashlog::at("portal: focus on press");
                    crate::crashlog::at("portal: focus into the page");
                    let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
                    crate::crashlog::at("portal: press into the page");
                    crate::crashlog::at("portal: press sent");
                    send(base + if double { 2 } else { 0 }, keys(0), x, at(pos));
                    crate::crashlog::at("portal: after press");
                } else if !pressed && grab.pressing {
                    grab.pressing = held != 0;
                    send(base + 1, keys(0), x, at(pos));
                }
            }
            egui::Event::MouseWheel { unit, delta, .. } => {
                let Some(p) = latest.filter(|p| visible_at(*p)) else { continue };
                let per = match unit {
                    egui::MouseWheelUnit::Line => 120.0,
                    egui::MouseWheelUnit::Point => 1.2,
                    egui::MouseWheelUnit::Page => 360.0,
                };
                if delta.y != 0.0 {
                    send(0x020A, keys(0), (delta.y * per).round() as i32 as u32, at(p));
                }
                if delta.x != 0.0 {
                    send(0x020E, keys(0), (-delta.x * per).round() as i32 as u32, at(p));
                }
            }
            egui::Event::PointerGone if std::mem::take(&mut grab.inside) => send(WM_MOUSELEAVE_KIND, keys(0), 0, POINT::default()),
            _ => {}
        }
    }
}

/// What the page hands the app: the page itself and the cursor it asks for.
struct Host {
    page: Option<(ICoreWebView2CompositionController, ICoreWebView2Controller)>,
    cursor: HCURSOR,
}

/// The window class of the pages' host windows (never seen: their region is empty).
fn host_class() -> PCWSTR {
    static MADE: std::sync::Once = std::sync::Once::new();
    MADE.call_once(|| unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(host_proc), lpszClassName: w!("OrkestriPortalHost"), ..Default::default() };
        RegisterClassW(&class);
    });
    w!("OrkestriPortalHost")
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl View {
    fn new(env: &ICoreWebView2Environment, parent: HWND, w: &Want, id: u64, ctx: &egui::Context) -> windows::core::Result<View> {
        // A child window of its own is the page's parent (its keyboard focus and popups live in it); it shows nothing.
        let host = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), host_class(), PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 1, 1, Some(parent), None, None, None)? };
        let _ = unsafe { SetWindowRgn(host, Some(CreateRectRgn(0, 0, 0, 0)), false) }; // BUGS #273: cut from its birth
        let input = Rc::new(RefCell::new(Host { page: None, cursor: unsafe { LoadCursorW(None, IDC_ARROW)? } }));
        let live = Rc::new(RefCell::new(Live { keep: w.keep, ..Live::default() }));
        let env10 = env.cast::<ICoreWebView2Environment10>()?;
        let options = unsafe { env10.CreateCoreWebView2ControllerOptions()? };
        unsafe { options.SetProfileName(&HSTRING::from(profile_name(&w.partition)))? };
        let grab = Grab::new()?;
        let root = grab.root.clone();
        let (slot, mouse, url, agent, repaint, page_zoom) = (live.clone(), input.clone(), w.url.clone(), w.agent.clone(), ctx.clone(), w.page_zoom);
        let node_key = w.node.clone();
        let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |result, page| {
            result?;
            let Some(page) = page else { return Ok(()) };
            let controller = page.cast::<ICoreWebView2Controller>()?;
            if slot.borrow().closed {
                return unsafe { controller.Close() };
            }
            // The page draws in its own visual, shown by no window (`Grab`).
            unsafe { page.SetRootVisualTarget(&root.cast::<windows::core::IUnknown>()?)? };
            let (cursor, zoomed) = (mouse.clone(), slot.clone());
            let mut token = 0i64;
            unsafe {
                page.add_CursorChanged(
                    &CursorChangedEventHandler::create(Box::new(move |sender, _| {
                        let Some(sender) = sender else { return Ok(()) };
                        let mut c = HCURSOR::default();
                        sender.Cursor(&mut c)?;
                        if let Ok(mut h) = cursor.try_borrow_mut() {
                            h.cursor = c;
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
                // Own (owner request 2026-11-24): the page's own zoom (Ctrl+wheel, Ctrl+plus and minus on it), kept by its card.
                let _ = controller.SetZoomFactor(page_zoom);
                controller.add_ZoomFactorChanged(
                    &webview2_com::ZoomFactorChangedEventHandler::create(Box::new(move |sender, _| {
                        let Some(sender) = sender else { return Ok(()) };
                        let mut z = 1.0;
                        sender.ZoomFactor(&mut z)?;
                        if let Ok(mut l) = zoomed.try_borrow_mut() {
                            l.page_zoom = Some(z);
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
            let webview = unsafe { controller.CoreWebView2()? };
            harden(&webview, agent.as_deref(), &slot, &repaint)?;
            // Own (BUGS #207): the page's default context menu is the card's (the page's own menus, preventDefault, stay).
            if let Ok(w11) = webview.cast::<ICoreWebView2_11>() {
                let (asker, wake) = (node_key.clone(), repaint.clone());
                let mut t = 0i64;
                unsafe {
                    let _ = w11.add_ContextMenuRequested(&webview2_com::ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        MENU_ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(asker.clone());
                        wake.request_repaint();
                        Ok(())
                    })), &mut t);
                }
            }
            // Own (BUGS #230): the right click a page blocks without a menu of its own (MENU_JS) asks for the card's.
            unsafe {
                let _ = webview.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(MENU_JS), None);
                let (asker, wake) = (node_key.clone(), repaint.clone());
                // Own (BUGS #415): an extension's page app may talk to Orkestri (its chat); every other page has no
                // messages (harden), and a message is taken only from the package's own address.
                let package = package_origin(&url);
                if package.is_some() {
                    webview.Settings()?.SetIsWebMessageEnabled(true)?;
                }
                let mut t = 0i64;
                let _ = webview.add_WebMessageReceived(&webview2_com::WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut text = PWSTR::null();
                        let mut source = PWSTR::null();
                        let ours = args.Source(&mut source).is_ok() && package.as_ref().is_some_and(|p| take_pwstr(source).starts_with(p.as_str()));
                        if args.TryGetWebMessageAsString(&mut text).is_ok() {
                            let text = take_pwstr(text);
                            if text == "orkestri:card-menu" {
                                MENU_ASKED.lock().unwrap_or_else(|e| e.into_inner()).push(asker.clone());
                            } else if let Some(said) = text.strip_prefix("orkestri:say:").filter(|_| ours) {
                                crate::extensions::heard(&asker, said);
                            }
                            wake.request_repaint();
                        }
                    }
                    Ok(())
                })), &mut t);
            }
            let url = local_page(&url);
            map_local_pages(&webview);
            unsafe { webview.Navigate(&HSTRING::from(url))? };
            mouse.borrow_mut().page = Some((page, controller.clone()));
            let mut live = slot.borrow_mut();
            live.controller = Some(controller);
            live.webview = Some(webview);
            repaint.request_repaint();
            Ok(())
        }));
        unsafe { env10.CreateCoreWebView2CompositionControllerWithOptions(host, &options, &handler)? };
        Ok(View { id, key: key(w), host, live, applied: None, pending: None, input, ctx: ctx.clone(), size: [0, 0], grab })
    }

    fn want(&mut self, w: &Want, open: Option<(Rect, Vec<ClippedPrimitive>)>, scale: f32, input: bool, masks: &HashMap<TextureId, ([usize; 2], Vec<u8>)>, app: &mut eframe::Frame) {
        crate::crashlog::at("portal: want");
        if self.live.borrow().controller.is_none() {
            return;
        }
        let shown = open.is_some() || w.behind;
        let at = place(w.page, None, scale, masks).0;
        // The page is laid out at zoom 1 whatever the camera's: its size in px is the card's at zoom 1 (rounded to 1/64 px
        // first, so that a float's error never changes it).
        let px = |v: f32| ((v / w.zoom * scale * 64.0).round() / 64.0).round() as i32;
        let natural = [px(w.page.width()), px(w.page.height())];
        self.pending = Some(Applied { at, scale, shown, muted: w.muted, input: input && shown, keep: w.keep, natural });
        self.grab.took_press = false;
        self.grab.taking = None;
        let Some((visible, _)) = open else { return };
        self.paint(w, scale, app);
        let page = self.input.borrow().page.clone();
        self.grab.taking = input.then_some(visible);
        if let (true, Some((page, controller))) = (input, page) {
            hand_pointer(&mut self.grab, &page, &controller, &self.ctx, w.page, visible, w.zoom, scale, w.layer);
            if self.grab.inside || self.grab.pressing {
                self.ctx.set_cursor_icon(cursor_icon(self.input.borrow().cursor));
            }
        }
    }

    /// The newest frame of the page painted as the card's paper, at its own size (its px at zoom 1, scaled by the
    /// camera's zoom) from the page's top left, cut to the page.
    fn paint(&mut self, w: &Want, scale: f32, app: &mut eframe::Frame) {
        crate::crashlog::at("portal: paint");
        self.grab.pull(&self.ctx, app);
        let Some((id, [tw, th])) = self.grab.shown() else { return };
        let size = egui::vec2(tw as f32, th as f32) / scale * w.zoom;
        let shown = Rect::from_min_size(w.page.min, size).intersect(w.page);
        if !shown.is_positive() {
            return;
        }
        let uv = Rect::from_min_max(egui::Pos2::ZERO, ((shown.max - w.page.min) / size).to_pos2());
        self.ctx.graphics_mut(|g| {
            let list = g.entry(w.layer);
            let Some(paper) = list.all_entries().nth(w.fill.0).cloned() else { return };
            let Shape::Rect(r) = &paper.shape else { return };
            let page = egui::epaint::RectShape::filled(shown, r.corner_radius, egui::Color32::WHITE).with_texture(id, uv);
            list.set(w.fill, paper.clip_rect, Shape::Vec(vec![paper.shape.clone(), page.into()]));
        });
    }

    fn flush(&mut self) {
    crate::crashlog::at("portal: page place");
        crate::crashlog::at("portal: flush");
        let Some(next) = self.pending.take() else { return };
        let Some(controller) = self.live.borrow().controller.clone() else { return };
        let at = next.at;
        let last = self.applied.take();
        let changed = |f: &dyn Fn(&Applied) -> bool| last.as_ref().is_none_or(f);
        unsafe {
            if changed(&|l| l.scale != next.scale) {
                // One page pixel per css px of the card at zoom 1: the page draws at the UI's scale, not the monitor's.
                if let Ok(c3) = controller.cast::<ICoreWebView2Controller3>() {
                    let _ = c3.SetShouldDetectMonitorScaleChanges(false);
                    let _ = c3.SetRasterizationScale(next.scale as f64);
                }
            }
            if next.shown {
                // The host window at the page's place (the browser places its popups by it), at the page's size at zoom 1,
                // cut out whole: nothing of it shows, the card paints the page.
                if changed(&|l| l.at[..2] != next.at[..2] || l.natural != next.natural) {
                    let _ = SetWindowPos(self.host, None, at[0], at[1], next.natural[0], next.natural[1], SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS);
                    let _ = controller.NotifyParentWindowPositionChanged();
                }
                // Own (owner report 2026-11-25, BUGS #273): cut each time it shows, not only at its first apply: a page
                // first applied hidden (another workspace, kept in background) showed later uncut, its empty window as
                // big as the page at zoom 1 left the old frames on the screen until the portal was opened again.
                if last.as_ref().is_none_or(|l| !l.shown) {
                    let _ = SetWindowRgn(self.host, Some(CreateRectRgn(0, 0, 0, 0)), false);
                }
                if self.size != next.natural {
                    let _ = controller.SetBounds(RECT { left: 0, top: 0, right: next.natural[0], bottom: next.natural[1] });
                    if let Err(e) = self.grab.resize(next.natural, &self.ctx) {
                        eprintln!("portal page not captured: {e}");
                    }
                    self.size = next.natural;
                }
            }
            if changed(&|l| l.input != next.input) {
                // A page that takes no pointer has no keyboard either.
                if !next.input && IsChild(self.host, GetFocus()).as_bool()
                    && let Ok(p) = GetParent(self.host) { take_focus(p); }
                let _ = EnableWindow(self.host, next.input);
            }
            if changed(&|l| l.shown != next.shown) {
                let _ = ShowWindow(self.host, if next.shown { SW_SHOWNA } else { SW_HIDE });
                let _ = controller.SetIsVisible(next.shown);
            }
            if changed(&|l| l.muted != next.muted)
                && let Some(w8) = self.live.borrow().webview.as_ref().and_then(|v| v.cast::<ICoreWebView2_8>().ok()) {
                    let _ = w8.SetIsMuted(next.muted);
                }
            if changed(&|l| l.keep != next.keep) {
                let mut live = self.live.borrow_mut();
                live.keep = next.keep;
                if let Some(webview) = live.webview.as_ref() {
                    let _ = passwords(webview, next.keep);
                }
            }
        }
        self.applied = Some(next);
    }

    /// Own (BUGS #188): a page kept while its card is not drawn (another workspace) is hidden, still alive.
    fn park(&mut self) {
        // Own (owner report 2026-12-23, BUGS #654): it takes the pointer no more: the place it last had kept the right
        // click from the cards of the workspace shown there.
        self.grab.taking = None;
        self.grab.took_press = false;
        self.grab.inside = false;
        self.grab.pressing = false;
        if let Some(last) = self.applied.as_ref().filter(|a| a.shown) {
            self.pending = Some(Applied { shown: false, input: false, ..last.clone() });
        }
    }

    fn close(&mut self) {
        self.grab.stop();
        self.grab.shared = None;
        let mut live = self.live.borrow_mut();
        live.closed = true;
        self.input.borrow_mut().page = None;
        if let Some(controller) = live.controller.take() {
            let _ = unsafe { controller.Close() };
        }
        live.webview = None;
        let _ = unsafe { DestroyWindow(self.host) };
    }
}

/// Where a page goes in pixels of the app window ([x, y, width, height]) and its region in pixels of the page: the
/// visible part first, then the pixels the shapes over it cover (a quarter opaque or more); empty when it is not shown.
pub(crate) fn place(page: Rect, open: Option<&(Rect, Vec<ClippedPrimitive>)>, scale: f32, masks: &HashMap<TextureId, ([usize; 2], Vec<u8>)>) -> ([i32; 4], Vec<[i32; 4]>) {
    let px = |v: f32| (v * scale).round() as i32;
    let at = [px(page.left()), px(page.top()), px(page.right()) - px(page.left()), px(page.bottom()) - px(page.top())];
    let region = open.map(|(visible, primitives)| {
        let v = [px(visible.left()), px(visible.top()), px(visible.right()) - px(visible.left()), px(visible.bottom()) - px(visible.top())];
        let covered = coverage(primitives, scale, v, masks);
        let runs = ink_runs(v[2].max(0) as usize, v[3].max(0) as usize, |x, y| covered[y * v[2] as usize + x] >= 0.25);
        let off = |r: [usize; 4]| [r[0] as i32 + v[0] - at[0], r[1] as i32 + v[1] - at[1], r[2] as i32 + v[0] - at[0], r[3] as i32 + v[1] - at[1]];
        std::iter::once([v[0] - at[0], v[1] - at[1], v[0] + v[2] - at[0], v[1] + v[3] - at[1]]).chain(runs.into_iter().map(off)).collect()
    }).unwrap_or_default();
    (at, region)
}

/// `place` with the drawings' pictures this frame registered (`mask`), for a window that is not a page.
pub(crate) fn place_now(page: Rect, open: Option<&(Rect, Vec<ClippedPrimitive>)>, scale: f32) -> ([i32; 4], Vec<[i32; 4]>) {
    VIEWS.with_borrow(|v| place(page, open, scale, &v.masks))
}

/// The page with its bottom corners rounded, cut to the visible rect (`region[0]`) less every cover after it.
pub(crate) unsafe fn clip_region(width: i32, height: i32, radius: i32, region: &[[i32; 4]]) -> windows::Win32::Graphics::Gdi::HRGN {
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, width + 1, height + 1, 2 * radius, 2 * radius);
        let cut = |r: [i32; 4], mode| {
            let other = CreateRectRgn(r[0], r[1], r[2], r[3]);
            CombineRgn(Some(rgn), Some(rgn), Some(other), mode);
            let _ = DeleteObject(other.into());
        };
        cut([0, 0, width, height - radius], RGN_OR);
        for (i, r) in region.iter().enumerate() {
            cut(*r, if i == 0 { RGN_AND } else { RGN_DIFF });
        }
        rgn
    }
}

/// Own (owner item 128): the browser offers to save a password signed in with and fills it next time (WebView2's
/// default is off), and fills forms; for every page of the profile.
fn passwords(webview: &ICoreWebView2, on: bool) -> windows::core::Result<()> {
    let settings = unsafe { webview.Settings()? }.cast::<ICoreWebView2Settings4>()?;
    unsafe {
        settings.SetIsPasswordAutosaveEnabled(on)?;
        settings.SetIsGeneralAutofillEnabled(true)
    }
}

/// portal-host.cjs `harden` and `guardGuest` for a WebView2 page: no bridge into the page, http and https only, no
/// window, no permission, and the user agent only when it is one plain line. Its navigations are told to the card.
fn harden(webview: &ICoreWebView2, agent: Option<&str>, live: &Rc<RefCell<Live>>, ctx: &egui::Context) -> windows::core::Result<()> {
    passwords(webview, live.borrow().keep)?;
    unsafe {
        let settings = webview.Settings()?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(true)?; // Own (owner request 2026-11-24): Ctrl+wheel, Ctrl+plus and minus zoom the page
        if let Some(agent) = agent.filter(|a| (1..=512).contains(&a.len()) && a.bytes().all(|b| (0x20..=0x7e).contains(&b))) {
            settings.cast::<ICoreWebView2Settings2>()?.SetUserAgent(&HSTRING::from(agent))?;
        }
        let mut token = 0i64;
        webview.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    if !web(&take_pwstr(uri)) {
                        args.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Own (BUGS #131): no window of its own: a web address it opens goes to this same portal.
        webview.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                let mut sized = windows::core::BOOL::default();
                args.WindowFeatures()?.HasSize(&mut sized)?;
                if own_window(&uri, sized.as_bool()) {
                    if let Some(sender) = &sender {
                        let mut pid = 0u32;
                        sender.BrowserProcessId(&mut pid)?;
                        bring_up(pid);
                    }
                    return Ok(()); // not handled: WebView2 opens it in a window of its own, with its opener
                }
                args.SetHandled(true)?;
                if let (Some(sender), Some(target)) = (sender, popup_target(&uri)) {
                    sender.Navigate(&HSTRING::from(target))?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Own (BUGS #131): a permission is the person's to give, on the card (denied when they say no, or ask again).
        let (slot, repaint) = (live.clone(), ctx.clone());
        webview.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut kind, mut uri) = (COREWEBVIEW2_PERMISSION_KIND::default(), PWSTR::null());
                args.PermissionKind(&mut kind)?;
                args.Uri(&mut uri)?;
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                let deferral = args.GetDeferral()?;
                let asked = Asked::Permission { what: permission_name(kind), origin: origin(&take_pwstr(uri)) };
                ask(&slot, &repaint, asked, Box::new(move |yes, _, _| {
                    if yes {
                        let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                    }
                    let _ = deferral.Complete();
                }));
                Ok(())
            })),
            &mut token,
        )?;
        // Own (BUGS #131): alert, confirm and prompt wait on the card; a page about to leave just leaves.
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        let (slot, repaint) = (live.clone(), ctx.clone());
        webview.add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                args.Kind(&mut kind)?;
                let Some(kind) = dialog_kind(kind) else { return args.Accept() };
                let (mut text, mut default) = (PWSTR::null(), PWSTR::null());
                args.Message(&mut text)?;
                args.DefaultText(&mut default)?;
                let deferral = args.GetDeferral()?;
                let asked = Asked::Dialog { kind, text: take_pwstr(text), default: take_pwstr(default) };
                ask(&slot, &repaint, asked, Box::new(move |yes, typed, _| {
                    if yes {
                        let _ = args.SetResultText(&HSTRING::from(typed));
                        let _ = args.Accept();
                    }
                    let _ = deferral.Complete();
                }));
                Ok(())
            })),
            &mut token,
        )?;
        // Own (BUGS #131): an HTTP sign-in is asked on the card (WebView2's own box would stand off it).
        let (slot, repaint) = (live.clone(), ctx.clone());
        webview.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(
            &BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let deferral = args.GetDeferral()?;
                ask(&slot, &repaint, Asked::Login { origin: origin(&take_pwstr(uri)) }, Box::new(move |yes, user, password| {
                    let given = yes && args.Response().and_then(|r| { r.SetUserName(&HSTRING::from(user))?; r.SetPassword(&HSTRING::from(password)) }).is_ok();
                    if !given {
                        let _ = args.SetCancel(true);
                    }
                    let _ = deferral.Complete();
                }));
                Ok(())
            })),
            &mut token,
        )?;
        // Own (BUGS #131): the page's process ended or stopped answering: the card says so (Recarregar makes it anew).
        let (slot, repaint) = (live.clone(), ctx.clone());
        webview.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                if [COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED].contains(&kind) {
                    if let Ok(mut l) = slot.try_borrow_mut() {
                        l.failed = Some(kind);
                    }
                    repaint.request_repaint();
                }
                Ok(())
            })),
            &mut token,
        )?;
        // did-navigate: the address of the main frame. Own (owner report 2026-11-24, BUGS #227: ClickUp always opened on
        // its sign-in page): a move inside a page (history.pushState, what an app like ClickUp does after signing in)
        // counts too, so the card keeps the page the person is on, not the one it was opened at.
        let (slot, repaint) = (live.clone(), ctx.clone());
        webview.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(_)) = (sender, args) else { return Ok(()) };
                let mut uri = PWSTR::null();
                sender.Source(&mut uri)?;
                let address = take_pwstr(uri);
                if let Ok(mut live) = slot.try_borrow_mut() && live.address.as_deref() != Some(address.as_str()) {
                    live.address = Some(address);
                    live.unread = true;
                }
                repaint.request_repaint();
                Ok(())
            })),
            &mut token,
        )?;
        let repaint = ctx.clone();
        webview.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |_, _| Ok(repaint.request_repaint()))), &mut token)?;
        // Own (owner item 128): a page loaded (a sign-in posted, the way back from a sign-in page): its session cookies kept.
        // Own (BUGS #131): a page that loaded answers: what an earlier document left unanswered no longer counts.
        let slot = live.clone();
        webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |sender, _| {
                let keep = slot.try_borrow_mut().map(|mut l| {
                    l.calls.clear();
                    l.failed = None;
                    l.keep
                });
                if let (Some(sender), Ok(true)) = (sender, keep) {
                    keep_sessions(&sender);
                }
                Ok(())
            })),
            &mut token,
        )?;
        // Own (owner item 54, 2026-11-19): the console from the page's first load on: its console calls, the errors it
        // throws and the browser's own messages about it (a load that failed, ...).
        for event in ["Runtime.consoleAPICalled", "Runtime.exceptionThrown", "Log.entryAdded"] {
            let slot = live.clone();
            webview.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))?.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut json = PWSTR::null();
                    args.ParameterObjectAsJson(&mut json)?;
                    let line = serde_json::from_str(&take_pwstr(json)).ok().and_then(|p| console_line(event, &p));
                    if let (Some(line), Ok(mut live)) = (line, slot.try_borrow_mut()) {
                        if live.logs.len() == LOGS {
                            live.logs.pop_front();
                        }
                        live.logs.push_back(line);
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        for domain in ["Runtime.enable", "Log.enable"] {
            webview.CallDevToolsProtocolMethod(&HSTRING::from(domain), w!("{}"), &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_covers_a_page_only_where_it_is_inked() {
        // A 2x2 block at (1,1) and one pixel at (4,3) in a 6x5 picture.
        let ink = |x: usize, y: usize| ((1..3).contains(&x) && (1..3).contains(&y)) || (x, y) == (4, 3);
        let mut runs = ink_runs(6, 5, ink);
        runs.sort();
        assert_eq!(runs, vec![[1, 1, 3, 3], [4, 3, 5, 4]]);
        assert!(ink_runs(3, 3, |_, _| false).is_empty());
        assert_eq!(ink_runs(3, 2, |_, _| true), vec![[0, 0, 3, 2]]);
    }

    #[test]
    fn shapes_over_a_page_cover_it_with_their_real_outline() {
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        let area = [0, 0, 100, 40];
        let covered = |shape: Shape| {
            let shapes = vec![egui::epaint::ClippedShape::new(Rect::EVERYTHING, shape)];
            let c = coverage(&ctx.tessellate(shapes, 1.0), 1.0, area, &HashMap::new());
            move |x: usize, y: usize| c[y * 100 + x] >= 0.25
        };
        // A round pill (the canvas controls): its middle is cut, its corners are not.
        let pill = covered(Shape::rect_filled(Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(60.0, 20.0)), 10.0, egui::Color32::from_rgba_unmultiplied(44, 44, 46, 110)));
        assert!(pill(40, 20) && pill(12, 20) && !pill(10, 10) && !pill(69, 29) && !pill(5, 5));
        // The marquee: its 8% tint stays under the page, its border is cut.
        let tint = egui::Color32::from_rgba_unmultiplied(0, 122, 255, 20);
        let marquee = covered(Shape::Rect(egui::epaint::RectShape::new(Rect::from_min_size(egui::pos2(20.5, 5.5), egui::vec2(50.0, 30.0)), 0.0, tint, egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(0, 122, 255, 204)), egui::StrokeKind::Inside)));
        assert!(marquee(21, 20) && marquee(40, 6) && !marquee(40, 20));
        // A shadow (faint) covers nothing.
        let shadow = covered(Shape::rect_filled(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 40.0)), 0.0, egui::Color32::from_black_alpha(26)));
        assert!(!shadow(50, 20));
    }

    // Item 54 (owner, 2026-11-19): console events become one short line each.
    #[test]
    fn console_events_are_one_short_line_each() {
        let call = json!({ "type": "warning", "args": [{ "type": "string", "value": "low\n disk" }, { "type": "number", "value": 3 }, { "type": "undefined" }, { "type": "object", "subtype": "null", "value": null }, { "type": "object", "description": "Array(2)" }] });
        assert_eq!(console_line("Runtime.consoleAPICalled", &call).unwrap(), "warning: low disk 3 undefined null Array(2)");
        let thrown = json!({ "exceptionDetails": { "text": "Uncaught", "url": "http://a/app.js", "lineNumber": 11, "exception": { "description": "TypeError: x is not a function\n    at http://a/app.js:12:3" } } });
        assert_eq!(console_line("Runtime.exceptionThrown", &thrown).unwrap(), "error: Uncaught TypeError: x is not a function (http://a/app.js:12)");
        let failed = json!({ "entry": { "level": "error", "source": "network", "text": "Failed to load resource: 404", "url": "http://a/x.png" } });
        assert_eq!(console_line("Log.entryAdded", &failed).unwrap(), "error: Failed to load resource: 404 (http://a/x.png)");
        assert_eq!(console_line("Log.entryAdded", &json!({ "entry": { "level": "verbose", "text": "[Violation] slow" } })), None);
        assert_eq!(console_line("Runtime.consoleAPICalled", &json!({ "type": "log", "args": [{ "type": "string", "value": "y".repeat(400) }] })).unwrap().len(), 303);
    }

    // Owner report 106: zoomed out to 50%, a page of 800 x 600 points is 1600 x 1200 css px; its picture is those 800 x 600
    // device-independent pixels (the page as shown), at one pixel per css px; the scroll (css px) is zoomed with it.
    #[test]
    fn a_picture_of_a_zoomed_page_clips_what_the_card_shows() {
        let area = json!({ "x": 0, "y": 0, "width": 800, "height": 600 });
        assert_eq!(clip(&area, (0.0, 0.0), 0.5), json!({ "x": 0.0, "y": 0.0, "width": 800.0, "height": 600.0, "scale": 2.0 }));
        assert_eq!(clip(&json!({ "x": 40, "y": 10, "width": 100, "height": 50 }), (20.0, 300.0), 0.5), json!({ "x": 50.0, "y": 160.0, "width": 100.0, "height": 50.0, "scale": 2.0 }));
        // At 100% points and css px are one.
        assert_eq!(clip(&area, (0.0, 150.0), 1.0), json!({ "x": 0.0, "y": 150.0, "width": 800.0, "height": 600.0, "scale": 1.0 }));
    }

    // Owner item 128: a session cookie (no expiry) is saved again to last 400 days; a cookie with its own expiry is left.
    #[test]
    fn a_session_cookie_is_kept_and_a_cookie_with_an_expiry_keeps_its_own() {
        assert_eq!(kept_until(true, 1_800_000_000.0), Some(1_800_000_000.0 + 400.0 * 86400.0));
        assert_eq!(kept_until(false, 1_800_000_000.0), None);
    }

    // Owner item 128: a partition is one WebView2 profile whose folder WebView2 names `WV2Profile_<name>` (the app removed
    // `EBWebView\<name>`, so the storage of a deleted portal and "Limpar dados dos portais" were never cleared); nothing
    // of the run or of the app's folder is in it, so a copied profile or a new version finds the same logins.
    #[test]
    fn a_partition_is_a_profile_folder_named_only_by_the_partition() {
        let root = std::path::Path::new(r"D:\any\profiles\orkestri-next\WebView2");
        let folder = |p: &str| profile_folder(root, p).strip_prefix(root).unwrap().to_string_lossy().into_owned();
        assert_eq!(folder("persist:portal-global"), r"EBWebView\WV2Profile_portal-global");
        assert_eq!(folder("persist:portal-ws-12800000-0000-4000-8000-000000000001"), r"EBWebView\WV2Profile_portal-ws-12800000-0000-4000-8000-000000000001");
        assert_eq!(profile_name("persist:portal-12800000-0000-4000-8000-000000000101"), "portal-12800000-0000-4000-8000-000000000101");
        // WebView2 takes a profile name of 64 characters at most: a workspace's, the longest, with a uuid fits.
        assert!(profile_name("persist:portal-ws-12800000-0000-4000-8000-000000000001").len() <= 64);
        assert_eq!(partition_of_key("persist:portal-ws-W|Mozilla/5.0 (X)"), "persist:portal-ws-W");
        assert_eq!(partition_of_key("persist:portal-global|"), "persist:portal-global");
    }

    // Owner item 128: a deleted portal's folder goes; while a page holds it (always, as the card is deleted with its page
    // open) it goes at the next start; another partition's folder and anything outside the folder are never touched.
    #[test]
    fn a_forgotten_partitions_folder_goes_now_or_at_the_next_start_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("ork-webview-forget-{}", std::process::id()));
        let folder = |p: &str| profile_folder(&root, p);
        for p in ["persist:portal-A", "persist:portal-B", "persist:portal-ws-W"] {
            std::fs::create_dir_all(folder(p).join("Default")).unwrap();
            std::fs::write(folder(p).join("Cookies"), "x").unwrap();
        }
        assert!(forget_folder(&root, "persist:portal-A").is_ok());
        assert!(!folder("persist:portal-A").exists() && folder("persist:portal-ws-W").exists());
        // A page holds a file of B (no share): refused now, written down, removed at the next start.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(folder("persist:portal-B").join("Cookies")).unwrap();
        assert!(forget_folder(&root, "persist:portal-B").is_err());
        drop(held);
        assert_eq!(std::fs::read_to_string(root.join(PENDING)).unwrap(), "persist:portal-B\n");
        forget_pending(&root);
        assert!(!folder("persist:portal-B").exists() && !root.join(PENDING).exists() && folder("persist:portal-ws-W").exists());
        for bad in ["persist:portal-../../x", "persist:", "persist:portal-a b", "persist:portal-a\\b"] {
            assert!(forget_folder(&root, bad).is_err(), "{bad}");
        }
        assert!(root.join("EBWebView").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    // BUGS #131: a page leaving asks nothing; alert, confirm and prompt wait for the person; a new window is a web address
    // opened in the same portal or nothing; permissions are named for the card.
    /// BUGS #368: a page of this computer gets an https name of its folder; any other address stays.
    #[test]
    fn a_local_page_is_served_by_a_name_of_its_folder() {
        let a = local_page("file:///C:/site/index.html");
        assert!(a.starts_with("https://p") && a.ends_with(".local-page.orkestri/index.html") && web(&a), "{a}");
        assert_eq!(local_page("file:///C:/site/other page.html").split('/').nth(2), a.split('/').nth(2), "the same folder, the same name");
        assert_eq!(local_page("https://example.com/"), "https://example.com/");
    }

    #[test]
    fn dialogs_new_windows_and_permissions_follow_the_portal_policy() {
        assert_eq!(dialog_kind(COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD), None);
        assert_eq!(dialog_kind(COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT), Some("alert"));
        assert_eq!(dialog_kind(COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM), Some("confirm"));
        assert_eq!(dialog_kind(COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT), Some("prompt"));
        assert_eq!(popup_target("https://accounts.example/auth?x=1"), Some("https://accounts.example/auth?x=1"));
        for refused in ["about:blank", "", "javascript:alert(1)", "file:///C:/a", "chrome://crash"] {
            assert_eq!(popup_target(refused), None, "{refused}");
        }
        // BUGS #165: a sized popup (a sign-in: Google's for ClickUp) is a window of its own, so it keeps its opener.
        assert!(own_window("https://accounts.google.com/o/oauth2/auth?x=1", true));
        assert!(own_window("about:blank", true), "a sign-in popup opened blank, its address set after");
        assert!(!own_window("https://accounts.example/auth", false), "a link to a new tab stays in the portal");
        for refused in ["javascript:alert(1)", "file:///C:/a", "chrome://crash"] {
            assert!(!own_window(refused, true), "{refused}");
        }
        assert_eq!(permission_name(COREWEBVIEW2_PERMISSION_KIND_CAMERA), "camera");
        assert_eq!(permission_name(COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS), "notifications");
        assert_eq!(permission_name(COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES), "other");
        assert_eq!(origin("https://user@console.example.com:8443/enable-mfa?x#y"), "https://console.example.com:8443");
        assert_eq!(origin("http://127.0.0.1:8771"), "http://127.0.0.1:8771");
    }

    // BUGS #131: a page is not responding once a call has waited STALL; "Aguardar" counts only the calls after it.
    #[test]
    fn a_page_is_not_responding_once_a_call_waits_its_limit_and_waiting_forgives_the_earlier_ones() {
        let now = std::time::Instant::now();
        let ago = |s: u64| now - std::time::Duration::from_secs(s);
        let calls = |at: &[u64]| at.iter().enumerate().map(|(i, s)| (i as u64, ago(*s))).collect::<HashMap<_, _>>();
        assert!(!stalled(&calls(&[]), None, now));
        assert!(!stalled(&calls(&[9]), None, now));
        assert!(stalled(&calls(&[1, 10]), None, now));
        assert!(!stalled(&calls(&[30]), Some(ago(20)), now));
        assert!(stalled(&calls(&[30, 12]), Some(ago(20)), now));
    }

    #[test]
    fn only_http_and_https_pages_are_navigated_to() {
        for ok in ["http://127.0.0.1:5748/", "HTTPS://example.com/a"] {
            assert!(web(ok), "{ok}");
        }
        for refused in ["file:///C:/a", "about:blank", "data:text/html,x", "javascript:alert(1)", "edge://settings", "http:"] {
            assert!(!web(refused), "{refused}");
        }
    }
}
