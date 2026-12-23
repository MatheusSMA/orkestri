// Own (owner request 2026-11-27, BUGS #353, #372): the portals' pages on Linux, inside Orkestri: WebKitGTK through wry,
// each page a child window of Orkestri's (X11: Orkestri asks for X11, XWayland under a Wayland desktop) placed over its
// card every frame, hidden while it is cut by the canvas's edge or covered by a menu. GTK runs on the window's thread,
// its events served each frame. Each partition keeps its own data folder (logins stay). Scripts (the music pill, the
// agents' `orkestri portal`) answer through the page's IPC, so a promise is awaited too. Windows: webview.rs.
#![allow(dead_code)]
use eframe::egui::{self, LayerId, Rect, TextureId, layers::ShapeIdx};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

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
    pub input: bool,
    pub keep: bool,
    pub page_zoom: f64,
    pub behind: bool,
}

pub enum Act {
    Back,
    Forward,
    Reload,
    Load(String),
    DevTools,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Dialog { kind: &'static str, text: String, default: String },
    Permission { what: &'static str, origin: String },
    Login { origin: String },
    Stopped { crashed: bool },
}

pub const STALL: std::time::Duration = std::time::Duration::from_secs(10);
pub static GPU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub type Picture = Result<(Vec<u8>, f64, f64), String>;

type Done = Box<dyn FnOnce(Result<Value, String>)>;

struct Page {
    view: wry::WebView,
    /// The address the card asked for last (a new one is loaded).
    asked: String,
    /// Where the page is now (its navigations).
    address: Rc<RefCell<Option<String>>>,
    shown: bool,
    zoom: f64,
}

thread_local! {
    static PAGES: RefCell<HashMap<String, Page>> = RefCell::new(HashMap::new());
    static WANTED: RefCell<Vec<Want>> = const { RefCell::new(Vec::new()) };
    static CONTEXTS: RefCell<HashMap<String, Box<wry::WebContext>>> = RefCell::new(HashMap::new());
    static CALLS: RefCell<HashMap<u64, Done>> = RefCell::new(HashMap::new());
    static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static GTK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Before the window exists (main.rs): pages are X11 child windows, so Orkestri itself asks for X11 (XWayland on a
/// Wayland desktop), and GTK too.
pub fn prefer_x11() {
    if std::env::var_os("DISPLAY").is_some() {
        // SAFETY: at start, one thread.
        unsafe {
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
}

pub fn pick(_node: &str) {}
pub fn theme_page(_node: &str, _css: &str) {}
pub fn picked(_node: &str) -> Option<String> {
    None
}
pub fn take_menu_asked() -> Option<String> {
    None
}
pub fn page_has_pointer(_p: egui::Pos2) -> bool {
    false
}
pub fn shown(node: &str) -> bool {
    PAGES.with_borrow(|p| p.get(node).is_some_and(|p| p.shown))
}
pub fn keep_logins() {}

fn profile_name(partition: &str) -> &str {
    partition.trim_start_matches("persist:")
}

pub fn profile_folder(root: &std::path::Path, partition: &str) -> std::path::PathBuf {
    root.join("WebKit").join(profile_name(partition))
}

pub fn forget_folder(root: &std::path::Path, partition: &str) -> Result<(), String> {
    let name = profile_name(partition);
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("not a portal partition: {partition}"));
    }
    match std::fs::remove_dir_all(profile_folder(root, partition)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

pub fn forget_pending(_root: &std::path::Path) {}
pub fn forget(node: &str) -> bool {
    PAGES.with_borrow_mut(|p| p.remove(node)).is_some()
}
pub fn hold(_on: bool) {}
pub fn mask(_texture: TextureId, _image: &egui::ColorImage) {}
/// ponytail: a page behind (BUGS #630) is a child window here, so it opens only with its card on the screen; an off-screen
/// GTK window when a Linux host needs it.
pub fn want(w: Want) {
    if !w.behind { WANTED.with_borrow_mut(|list| list.push(w)); }
}
pub fn wanted(node: &str) -> bool {
    WANTED.with_borrow(|list| list.iter().any(|w| w.node == node))
}
pub fn history(node: &str) -> (bool, bool) {
    (PAGES.with_borrow(|p| p.contains_key(node)), false)
}
pub fn address(node: &str) -> Option<(String, bool)> {
    PAGES.with_borrow(|p| p.get(node).and_then(|p| p.address.borrow().clone()).map(|a| (a, false)))
}

/// Own (BUGS #386): the music card's Google sign-in reads its page's cookies on Windows only.
/// ponytail: WebKitGTK's cookie manager (wry `cookies_for_url`) when a Linux user asks for YouTube Music sign-in.
pub fn cookies_of(_node: &str, _url: &str, _done: impl FnOnce(Vec<(String, String)>) + 'static) -> bool {
    false
}

/// The address a card keeps for a local page: here the `file:///` one itself (Windows serves it by an https name).
pub fn local_page(url: &str) -> String {
    url.to_owned()
}

pub fn act(node: &str, act: Act) -> bool {
    PAGES.with_borrow(|p| {
        let Some(page) = p.get(node) else { return false };
        match act {
            Act::Back => page.view.evaluate_script("history.back()").is_ok(),
            Act::Forward => page.view.evaluate_script("history.forward()").is_ok(),
            Act::Reload => page.view.reload().is_ok(),
            Act::Load(url) => page.view.load_url(&url).is_ok(),
            Act::DevTools => {
                page.view.open_devtools();
                true
            }
        }
    })
}

pub fn page_zoom(node: &str) -> Option<f64> {
    PAGES.with_borrow(|p| p.get(node).map(|p| p.zoom))
}
pub fn logs(node: &str, _clear: bool) -> Option<Vec<String>> {
    PAGES.with_borrow(|p| p.contains_key(node)).then(Vec::new)
}
pub fn holds_pages() -> bool {
    PAGES.with_borrow(|p| !p.is_empty())
}
pub fn contents_id(_node: &str) -> Option<u64> {
    None
}
pub fn capture(_contents_id: u64, _area: Option<&Value>, done: impl FnOnce(Picture) + 'static) {
    done(Err("a portal's picture is not taken on Linux yet".into()))
}

/// The DevTools calls the app makes, as far as WebKit has them: `Runtime.evaluate` (its expression run, a promise awaited,
/// answered as DevTools answers: `{ result: { value } }` or `{ exceptionDetails }`).
pub(crate) fn call(node: &str, method: &str, params: Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    if method != "Runtime.evaluate" {
        return done(Err(format!("{method} is not available on Linux")));
    }
    let id = NEXT.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let expression = params["expression"].as_str().unwrap_or_default();
    let script = format!("Promise.resolve().then(()=>({expression})).then(v=>window.ipc.postMessage(JSON.stringify({{id:{id},v:v===undefined?null:v}})),e=>window.ipc.postMessage(JSON.stringify({{id:{id},e:String(e&&e.message||e)}})))");
    let ran = PAGES.with_borrow(|p| p.get(node).map(|p| p.view.evaluate_script(&script)));
    match ran {
        Some(Ok(())) => CALLS.with_borrow_mut(|c| drop(c.insert(id, Box::new(done)))),
        Some(Err(e)) => done(Err(e.to_string())),
        None => done(Err("the portal's page is not open".into())),
    }
}

/// An answer of a script (`call`) through the page's IPC.
fn answered(body: &str) {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return };
    let Some(id) = v["id"].as_u64() else { return };
    if let Some(done) = CALLS.with_borrow_mut(|c| c.remove(&id)) {
        done(Ok(match v.get("e") {
            Some(e) => json!({ "exceptionDetails": { "text": e } }),
            None => json!({ "result": { "value": v["v"] } }),
        }));
    }
}

pub fn asked(_node: &str) -> Option<Asked> {
    None
}
pub fn answer(_node: &str, _yes: bool, _first: String, _second: String) {}

fn context(partition: &str) -> *mut wry::WebContext {
    CONTEXTS.with_borrow_mut(|c| {
        let ctx = c.entry(partition.to_owned()).or_insert_with(|| {
            let folder = profile_folder(&crate::bridge::webview_folder(), partition);
            let _ = std::fs::create_dir_all(&folder);
            Box::new(wry::WebContext::new(Some(folder)))
        });
        &mut **ctx as *mut wry::WebContext
    })
}

fn bounds(r: Rect, ppp: f32) -> wry::Rect {
    wry::Rect {
        position: wry::dpi::PhysicalPosition::new((r.left() * ppp).round() as i32, (r.top() * ppp).round() as i32).into(),
        size: wry::dpi::PhysicalSize::new((r.width() * ppp).round().max(1.0) as u32, (r.height() * ppp).round().max(1.0) as u32).into(),
    }
}

/// After the whole UI is painted: GTK's events served, each wanted page made and placed over its card (hidden while it
/// is cut by the canvas's edge or a menu covers it); the others closed, except `kept` ones, hidden.
pub fn frame(ui: &egui::Ui, frame: &mut eframe::Frame, kept: &std::collections::HashSet<String>) {
    crate::pinch::listen(ui.ctx(), frame);
    if !GTK.get() {
        if let Err(e) = gtk::init() {
            eprintln!("portal pages: GTK not started: {e}");
            return;
        }
        GTK.set(true);
    }
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();
    let wanted = WANTED.with_borrow_mut(std::mem::take);
    // The menus and boxes over the canvas: a page under one is hidden (a child window would cover it).
    let covers: Vec<Rect> = ctx.memory(|m| {
        m.areas().visible_layer_ids().into_iter().filter(|l| matches!(l.order, egui::Order::Foreground | egui::Order::Tooltip)).filter_map(|l| m.area_rect(l.id)).collect()
    });
    PAGES.with_borrow_mut(|pages| {
        pages.retain(|node, page| {
            if wanted.iter().any(|w| w.node == *node) {
                return true;
            }
            if kept.contains(node) {
                if page.shown {
                    let _ = page.view.set_visible(false);
                    page.shown = false;
                }
                return true;
            }
            false
        });
        for w in &wanted {
            if !pages.contains_key(&w.node) {
                if w.url.is_empty() {
                    continue;
                }
                let address = Rc::new(RefCell::new(Some(w.url.clone())));
                let loaded = address.clone();
                // SAFETY: the context lives in CONTEXTS for the whole run (never removed).
                let web = unsafe { &mut *context(&w.partition) };
                let mut builder = wry::WebViewBuilder::new_with_web_context(web)
                    .with_url(&w.url)
                    .with_bounds(bounds(w.page, ppp))
                    .with_visible(false)
                    .with_ipc_handler({
                        let node = w.node.clone();
                        // Own (BUGS #415): only a page app of an installed extension (under <profile>/extensions) talks.
                        let root = std::env::var_os("ORKESTRI_PROFILE").map(|p| format!("file://{}/", std::path::Path::new(&p).join("extensions").display()));
                        move |req| match req.body().strip_prefix("orkestri:say:") {
                            Some(said) => {
                                let page = req.uri().to_string();
                                if root.as_ref().is_some_and(|r| page.starts_with(r.as_str()) && !page.contains("..")) {
                                    crate::extensions::heard(&node, said);
                                }
                            }
                            None => answered(req.body()),
                        }
                    })
                    // The address the main page settled on (its frames' navigations are not the card's address).
                    .with_on_page_load_handler(move |event, url| {
                        if matches!(event, wry::PageLoadEvent::Finished) && url != "about:blank" {
                            if std::env::var_os("ORK_PORTAL_LOG").is_some() {
                                eprintln!("portal page loaded: {url}");
                            }
                            *loaded.borrow_mut() = Some(url);
                        }
                    });
                if let Some(agent) = &w.agent {
                    builder = builder.with_user_agent(agent);
                }
                match builder.build_as_child(&*frame) {
                    Ok(view) => drop(pages.insert(w.node.clone(), Page { view, asked: w.url.clone(), address, shown: false, zoom: 1.0 })),
                    Err(e) => eprintln!("portal page not made: {e}"),
                }
            }
            let Some(page) = pages.get_mut(&w.node) else { continue };
            if w.url != page.asked && !w.url.is_empty() {
                page.asked = w.url.clone();
                if page.address.borrow().as_deref() != Some(w.url.as_str()) {
                    let _ = page.view.load_url(&w.url);
                }
            }
            if (w.page_zoom - page.zoom).abs() > 1e-3 {
                let _ = page.view.zoom(w.page_zoom);
                page.zoom = w.page_zoom;
            }
            let inside = w.clip.contains_rect(w.page.shrink(1.0));
            let covered = covers.iter().any(|c| c.intersects(w.page));
            let show = inside && !covered && w.page.width() > 8.0 && w.page.height() > 8.0;
            if show {
                let _ = page.view.set_bounds(bounds(w.page, ppp));
            }
            if show != page.shown {
                let _ = page.view.set_visible(show);
                page.shown = show;
            }
        }
    });
    if holds_pages() {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
}
