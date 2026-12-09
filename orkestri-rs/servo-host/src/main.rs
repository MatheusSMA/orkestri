//! Orkestri's Servo engine for portals (extension orkestri.servo, owner request 2026-12-09, BUGS #537). One Servo, one
//! view per portal card. A view is drawn by software into a frame file the app maps: 16 bytes (the frame's number, u64;
//! its width and height, u32 each, little endian) and its RGBA pixels. Driven by JSON lines on stdin, `{ id, op, ... }`,
//! each answered `{ id, ok, value }` or `{ id, error }`; what happens is told as `{ event, view, ... }` lines on stdout.
//! A view may hold a stack of pages: one a page opens (a popup, a sign-in window) is shown over it until it closes.
//! Arguments: `--profile <folder>` (cookies and logins kept there), `--user-agent <text>`.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use dpi::PhysicalSize;
use euclid::Scale;
use serde_json::{Value, json};
use servo::{
    Code, ConsoleLogLevel, CreateNewWebViewRequest, Cursor, DeviceIntRect, DeviceIntSize, DevicePoint,
    EmbedderControl, EventLoopWaker, InputEvent, JSValue, Key, KeyState, LoadStatus, Modifiers, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, Opts, Preferences, RenderingContext, ServoBuilder, SimpleDialog, SoftwareRenderingContext,
    WebView, WebViewBuilder, WebViewDelegate, WebViewPoint, WheelDelta, WheelEvent, WheelMode,
};
use url::Url;

enum Msg {
    Command(Value),
    Wake,
    Closed,
}

#[derive(Clone)]
struct Waker(Sender<Msg>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send(Msg::Wake);
    }
}

/// One line to the app.
fn say(v: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// What a view's pages tell, kept for the app's questions (console lines, the dialog waiting) and told as events.
struct Watch {
    view: String,
    dirty: Cell<bool>,
    logs: RefCell<Vec<String>>,
    dialog: RefCell<Option<SimpleDialog>>,
    /// A page a page opened, waiting to be stacked over it (it needs the view's context, which the delegate lacks).
    opened: RefCell<Vec<CreateNewWebViewRequest>>,
    closed: Cell<bool>,
}

impl WebViewDelegate for Watch {
    fn notify_url_changed(&self, _: WebView, url: Url) {
        say(json!({ "event": "url", "view": self.view, "url": url.as_str() }));
    }
    fn notify_history_changed(&self, _: WebView, entries: Vec<Url>, current: usize) {
        say(json!({ "event": "history", "view": self.view, "back": current > 0, "forward": current + 1 < entries.len() }));
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        say(json!({ "event": "title", "view": self.view, "title": title.unwrap_or_default() }));
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        say(json!({ "event": "loading", "view": self.view, "on": status != LoadStatus::Complete }));
    }
    fn notify_cursor_changed(&self, _: WebView, cursor: Cursor) {
        let name = match cursor {
            Cursor::Pointer => "pointer",
            Cursor::Text | Cursor::VerticalText => "text",
            Cursor::Wait | Cursor::Progress => "wait",
            Cursor::Move | Cursor::AllScroll => "move",
            Cursor::Grab | Cursor::Grabbing => "grab",
            Cursor::NotAllowed | Cursor::NoDrop => "not-allowed",
            Cursor::EResize | Cursor::WResize | Cursor::EwResize | Cursor::ColResize => "ew-resize",
            Cursor::NResize | Cursor::SResize | Cursor::NsResize | Cursor::RowResize => "ns-resize",
            Cursor::Crosshair => "crosshair",
            Cursor::None => "none",
            _ => "default",
        };
        say(json!({ "event": "cursor", "view": self.view, "cursor": name }));
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.dirty.set(true);
    }
    fn notify_closed(&self, _: WebView) {
        self.closed.set(true);
    }
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        say(json!({ "event": "crashed", "view": self.view, "reason": reason }));
    }
    fn request_create_new(&self, _: WebView, request: CreateNewWebViewRequest) {
        self.opened.borrow_mut().push(request);
    }
    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        if let EmbedderControl::SimpleDialog(dialog) = control {
            let (kind, text, default) = match &dialog {
                SimpleDialog::Alert(d) => ("alert", d.message().to_owned(), String::new()),
                SimpleDialog::Confirm(d) => ("confirm", d.message().to_owned(), String::new()),
                SimpleDialog::Prompt(d) => ("prompt", d.message().to_owned(), d.current_value().to_owned()),
            };
            say(json!({ "event": "dialog", "view": self.view, "kind": kind, "text": text, "default": default }));
            *self.dialog.borrow_mut() = Some(dialog);
        }
    }
    fn show_console_message(&self, _: WebView, level: ConsoleLogLevel, message: String) {
        let level = match level {
            ConsoleLogLevel::Error => "error",
            ConsoleLogLevel::Warn => "warning",
            ConsoleLogLevel::Info => "info",
            _ => "log",
        };
        let mut logs = self.logs.borrow_mut();
        logs.push(format!("{level}: {message}"));
        let excess = logs.len().saturating_sub(200);
        logs.drain(..excess);
    }
}

/// The frame file a view is drawn into, mapped. A file the app maps cannot change its size on Windows, so each size
/// is a file of its own (`<base>-<n>.rgba`, named in every `frame` event); the one before is removed once the app let
/// it go.
struct Frame {
    base: String,
    n: u64,
    path: String,
    map: memmap2::MmapMut,
    seq: u64,
    old: Vec<String>,
}

impl Frame {
    fn create(path: &str, w: u32, h: u32) -> std::io::Result<memmap2::MmapMut> {
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        file.set_len(16 + w as u64 * h as u64 * 4)?;
        unsafe { memmap2::MmapMut::map_mut(&file) }
    }
    fn open(base: &str, w: u32, h: u32) -> std::io::Result<Frame> {
        // What an earlier run left of this view.
        let base_path = std::path::Path::new(base);
        if let (Some(dir), Some(name)) = (base_path.parent(), base_path.file_name().map(|n| format!("{}-", n.to_string_lossy()))) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(&name) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
        let path = format!("{base}-{n}.rgba");
        Ok(Frame { base: base.to_owned(), n, map: Self::create(&path, w, h)?, path, seq: 0, old: vec![] })
    }
    fn resize(&mut self, w: u32, h: u32) -> std::io::Result<()> {
        self.n += 1;
        let path = format!("{}-{}.rgba", self.base, self.n);
        self.map = Self::create(&path, w, h)?;
        self.old.push(std::mem::replace(&mut self.path, path));
        self.old.retain(|p| std::fs::remove_file(p).is_err() && std::path::Path::new(p).exists());
        Ok(())
    }
    /// The pixels in, then the header: a reader that sees the number sees the frame.
    fn write(&mut self, w: u32, h: u32, rgba: &[u8]) {
        let end = (16 + rgba.len()).min(self.map.len());
        self.map[16..end].copy_from_slice(&rgba[..end - 16]);
        self.seq += 1;
        self.map[8..12].copy_from_slice(&w.to_le_bytes());
        self.map[12..16].copy_from_slice(&h.to_le_bytes());
        self.map[0..8].copy_from_slice(&self.seq.to_le_bytes());
    }
}

struct View {
    pages: Vec<WebView>,
    context: Rc<SoftwareRenderingContext>,
    watch: Rc<Watch>,
    frame: Frame,
    size: (u32, u32),
}

impl View {
    fn page(&self) -> &WebView {
        self.pages.last().expect("a view has a page")
    }
}

fn js_to_json(v: JSValue) -> Value {
    match v {
        JSValue::Undefined | JSValue::Null => Value::Null,
        JSValue::Boolean(b) => json!(b),
        // A whole number as one (2, not 2.0): agents read these.
        JSValue::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => json!(n as i64),
        JSValue::Number(n) => json!(n),
        JSValue::String(s) => json!(s),
        JSValue::Element(_) | JSValue::ShadowRoot(_) | JSValue::Frame(_) | JSValue::Window(_) => json!({}),
        JSValue::Array(a) => Value::Array(a.into_iter().map(js_to_json).collect()),
        JSValue::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, js_to_json(v))).collect()),
    }
}

fn point(c: &Value) -> WebViewPoint {
    WebViewPoint::Device(DevicePoint::new(c["x"].as_f64().unwrap_or(0.0) as f32, c["y"].as_f64().unwrap_or(0.0) as f32))
}

fn modifiers(c: &Value) -> Modifiers {
    let mut m = Modifiers::empty();
    for (k, flag) in [("shift", Modifiers::SHIFT), ("ctrl", Modifiers::CONTROL), ("alt", Modifiers::ALT), ("meta", Modifiers::META)] {
        if c["mods"][k] == true {
            m |= flag;
        }
    }
    m
}

/// A script whose value is a promise, waited for: it leaves its outcome in a global (`key`), read back until it is
/// there (Servo's evaluation answers with the promise itself).
struct Pending {
    id: Value,
    key: String,
    view: String,
    deadline: std::time::Instant,
    asking: Rc<Cell<bool>>,
    done: Rc<Cell<bool>>,
}

fn main() {
    #[allow(deprecated)] // ring builds with the system's compiler alone; aws-lc needs CMake and NASM
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (tx, rx) = channel();
    let reader = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<Value>(&line) {
                Ok(v) => drop(reader.send(Msg::Command(v))),
                Err(e) => say(json!({ "event": "refused", "error": e.to_string() })),
            }
        }
        let _ = reader.send(Msg::Closed);
    });
    let mut opts = Opts::default();
    opts.config_dir = arg("--profile").map(Into::into);
    let mut preferences = Preferences::default();
    if let Some(ua) = arg("--user-agent").filter(|u| !u.is_empty()) {
        preferences.user_agent = ua;
    }
    let servo = ServoBuilder::default().opts(opts).preferences(preferences).event_loop_waker(Box::new(Waker(tx))).build();
    let mut views: HashMap<String, View> = HashMap::new();
    // Answers that come later (a script's result, a page's picture): (request id) -> filled by the callback.
    let later: Rc<RefCell<Vec<Value>>> = Rc::default();
    let pending: Rc<RefCell<Vec<Pending>>> = Rc::default();
    say(json!({ "event": "ready" }));
    loop {
        let wait = if pending.borrow().is_empty() { 250 } else { 20 };
        let first = match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(m) => Some(m),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        let mut quit = false;
        for m in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            match m {
                Msg::Command(c) => {
                    let id = c["id"].clone();
                    match command(&servo, &mut views, &c, &later, &pending) {
                        Ok(Some(value)) => say(json!({ "id": id, "ok": true, "value": value })),
                        Ok(None) => {}
                        Err(e) => say(json!({ "id": id, "error": e })),
                    }
                }
                Msg::Wake => {}
                Msg::Closed => quit = true,
            }
        }
        servo.spin_event_loop();
        // The promises waited for: each asked for its outcome, one question at a time.
        pending.borrow_mut().retain(|p| !p.done.get());
        for p in pending.borrow().iter() {
            if p.asking.get() {
                continue;
            }
            let Some(view) = views.get(&p.view) else {
                later.borrow_mut().push(json!({ "id": p.id, "error": "the page closed" }));
                p.done.set(true);
                continue;
            };
            if std::time::Instant::now() > p.deadline {
                later.borrow_mut().push(json!({ "id": p.id, "error": "the page did not answer in 30 s" }));
                p.done.set(true);
                continue;
            }
            p.asking.set(true);
            let (id, out, asking, done) = (p.id.clone(), later.clone(), p.asking.clone(), p.done.clone());
            // The global is read and dropped in one script: a script started from another's answer is refused by Servo.
            let key = &p.key;
            view.page().evaluate_javascript(format!("(()=>{{const r=globalThis.{key};if(r)delete globalThis.{key};return r}})()"), move |r| {
                asking.set(false);
                if let Ok(JSValue::Object(o)) = r {
                    let o = js_to_json(JSValue::Object(o));
                    out.borrow_mut().push(if o["ok"] == true { json!({ "id": id, "ok": true, "value": o["v"] }) } else { json!({ "id": id, "error": o["e"] }) });
                    done.set(true);
                }
            });
        }
        servo.spin_event_loop();
        for line in later.borrow_mut().drain(..) {
            say(line);
        }
        for (name, view) in views.iter_mut() {
            // A page a page opened goes over it; one that closed itself goes away.
            let opened: Vec<CreateNewWebViewRequest> = view.watch.opened.borrow_mut().drain(..).collect();
            for request in opened {
                let page = request.builder(view.context.clone()).delegate(view.watch.clone()).build();
                view.pages.push(page);
                view.watch.dirty.set(true);
                say(json!({ "event": "popup", "view": name, "open": true }));
            }
            if view.watch.closed.replace(false) && view.pages.len() > 1 {
                view.pages.pop();
                view.watch.dirty.set(true);
                say(json!({ "event": "popup", "view": name, "open": view.pages.len() > 1 }));
            }
            if view.watch.dirty.replace(false) {
                let (w, h) = view.size;
                view.page().paint();
                if let Some(image) = view.context.read_to_image(DeviceIntRect::from_size(DeviceIntSize::new(w as i32, h as i32))) {
                    view.frame.write(image.width(), image.height(), image.as_raw());
                    say(json!({ "event": "frame", "view": name, "seq": view.frame.seq, "w": image.width(), "h": image.height(), "file": view.frame.path }));
                }
            }
        }
        if quit {
            break;
        }
    }
    // Dropping the views and Servo writes the cookies to the profile.
    views.clear();
    drop(servo);
}

/// One command: its answer now (`Some`), later (`None`, pushed to `later` by a callback), or why it failed.
fn command(servo: &servo::Servo, views: &mut HashMap<String, View>, c: &Value, later: &Rc<RefCell<Vec<Value>>>, pending: &Rc<RefCell<Vec<Pending>>>) -> Result<Option<Value>, String> {
    let op = c["op"].as_str().unwrap_or_default();
    let name = c["view"].as_str().unwrap_or_default().to_owned();
    if op == "open" {
        let (w, h) = (c["w"].as_u64().unwrap_or(800).max(1) as u32, c["h"].as_u64().unwrap_or(600).max(1) as u32);
        let url = Url::parse(c["url"].as_str().unwrap_or("about:blank")).map_err(|e| e.to_string())?;
        let frame = Frame::open(c["frame"].as_str().ok_or("open needs its frame file")?, w, h).map_err(|e| e.to_string())?;
        let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(w, h)).map_err(|e| format!("{e:?}"))?);
        let _ = context.make_current();
        let watch = Rc::new(Watch { view: name.clone(), dirty: Cell::new(true), logs: RefCell::default(), dialog: RefCell::default(), opened: RefCell::default(), closed: Cell::new(false) });
        let scale = c["scale"].as_f64().unwrap_or(1.0) as f32;
        let page = WebViewBuilder::new(servo, context.clone()).url(url).hidpi_scale_factor(Scale::new(scale)).delegate(watch.clone()).build();
        views.insert(name, View { pages: vec![page], context, watch, frame, size: (w, h) });
        return Ok(Some(Value::Null));
    }
    let view = views.get_mut(&name).ok_or_else(|| format!("no view {name}"))?;
    let page = view.page().clone();
    match op {
        "close" => {
            views.remove(&name);
        }
        "resize" => {
            let (w, h) = (c["w"].as_u64().unwrap_or(800).max(1) as u32, c["h"].as_u64().unwrap_or(600).max(1) as u32);
            if (w, h) != view.size {
                view.size = (w, h);
                view.frame.resize(w, h).map_err(|e| e.to_string())?;
                // The page resizes its context and every page on it; a context resized first made Servo see no change
                // (its viewport stayed, measured).
                view.page().resize(PhysicalSize::new(w, h));
            }
            if let Some(s) = c["scale"].as_f64() {
                for p in &view.pages {
                    p.set_hidpi_scale_factor(Scale::new(s as f32));
                }
            }
            view.watch.dirty.set(true);
        }
        "load" => page.load(Url::parse(c["url"].as_str().unwrap_or_default()).map_err(|e| e.to_string())?),
        "back" => drop(page.go_back(1)),
        "forward" => drop(page.go_forward(1)),
        "reload" => page.reload(),
        "focus" => page.set_focused(c["on"] != false),
        "mouse" => {
            let at = point(c);
            let button = MouseButton::from(c["button"].as_i64().unwrap_or(0));
            let event = match c["kind"].as_str().unwrap_or("move") {
                "down" => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Down, button, at)),
                "up" => InputEvent::MouseButton(MouseButtonEvent::new(MouseButtonAction::Up, button, at)),
                _ => InputEvent::MouseMove(MouseMoveEvent::new(at)),
            };
            page.notify_input_event(event);
        }
        "wheel" => {
            // dx, dy as the web has them (down and right positive); Servo's are the wheel's (up positive), measured.
            let delta = WheelDelta { x: -c["dx"].as_f64().unwrap_or(0.0), y: -c["dy"].as_f64().unwrap_or(0.0), z: 0.0, mode: WheelMode::DeltaPixel };
            page.notify_input_event(InputEvent::Wheel(WheelEvent::new(delta, point(c))));
        }
        "key" => {
            let key = Key::from_str(c["key"].as_str().unwrap_or_default()).map_err(|_| "unknown key")?;
            let code = Code::from_str(c["code"].as_str().unwrap_or_default()).unwrap_or(Code::Unidentified);
            let state = if c["down"] == false { KeyState::Up } else { KeyState::Down };
            let event = servo::KeyboardEvent::new_without_event(state, key, code, Default::default(), modifiers(c), false, false);
            page.notify_input_event(InputEvent::Keyboard(event));
        }
        // Text as the keys that type it, one character each (a composition's end alone typed nothing, measured).
        "text" => {
            for ch in c["text"].as_str().unwrap_or_default().chars() {
                let key = if ch == '\n' { Key::Named(servo::NamedKey::Enter) } else { Key::Character(ch.to_string()) };
                for state in [KeyState::Down, KeyState::Up] {
                    page.notify_input_event(InputEvent::Keyboard(servo::KeyboardEvent::from_state_and_key(state, key.clone())));
                }
            }
        }
        // `async`: the script is an expression whose value may be a promise; its outcome is waited for (`Pending`).
        "eval" if c["async"] == true => {
            let key = format!("__ork{}", c["id"].as_u64().unwrap_or(0));
            let script = format!("globalThis.{key}=null;Promise.resolve(({})).then(v=>globalThis.{key}={{ok:true,v:v===undefined?null:v}},e=>globalThis.{key}={{ok:false,e:String(e&&e.message||e)}});0", c["script"].as_str().unwrap_or("undefined"));
            let (id, out) = (c["id"].clone(), later.clone());
            let asking = Rc::new(Cell::new(true));
            let done = Rc::new(Cell::new(false));
            let (a, d) = (asking.clone(), done.clone());
            page.evaluate_javascript(script, move |r| {
                a.set(false);
                if let Err(e) = r {
                    out.borrow_mut().push(json!({ "id": id, "error": format!("{e:?}") }));
                    d.set(true);
                }
            });
            pending.borrow_mut().push(Pending { id: c["id"].clone(), key, view: name, deadline: std::time::Instant::now() + Duration::from_secs(30), asking, done });
            return Ok(None);
        }
        "eval" => {
            let (id, out) = (c["id"].clone(), later.clone());
            page.evaluate_javascript(c["script"].as_str().unwrap_or_default(), move |r| {
                out.borrow_mut().push(match r {
                    Ok(v) => json!({ "id": id, "ok": true, "value": js_to_json(v) }),
                    Err(e) => json!({ "id": id, "error": format!("{e:?}") }),
                });
            });
            return Ok(None);
        }
        "shot" => {
            let path = c["path"].as_str().ok_or("shot needs a path")?.to_owned();
            let (w, h) = view.size;
            page.paint();
            let image = view.context.read_to_image(DeviceIntRect::from_size(DeviceIntSize::new(w as i32, h as i32))).ok_or("no picture yet")?;
            image.save(&path).map_err(|e| e.to_string())?;
            return Ok(Some(json!([w, h])));
        }
        "logs" => {
            let lines = view.watch.logs.borrow().clone();
            if c["clear"] == true {
                view.watch.logs.borrow_mut().clear();
            }
            return Ok(Some(json!(lines)));
        }
        "dialog" => {
            let answer = c.get("answer");
            let mut held = view.watch.dialog.borrow_mut();
            let Some(answer) = answer else {
                return Ok(Some(match held.as_ref() {
                    Some(SimpleDialog::Alert(d)) => json!({ "kind": "alert", "text": d.message() }),
                    Some(SimpleDialog::Confirm(d)) => json!({ "kind": "confirm", "text": d.message() }),
                    Some(SimpleDialog::Prompt(d)) => json!({ "kind": "prompt", "text": d.message(), "default": d.current_value() }),
                    None => Value::Null,
                }));
            };
            let dialog = held.take().ok_or("the page shows no dialog")?;
            let accept = answer["accept"] != false;
            match dialog {
                SimpleDialog::Alert(d) => d.confirm(),
                SimpleDialog::Confirm(d) => if accept { d.confirm() } else { d.dismiss() },
                SimpleDialog::Prompt(mut d) => {
                    if !accept {
                        d.dismiss();
                    } else {
                        if let Some(t) = answer["text"].as_str().filter(|t| !t.is_empty()) {
                            d.set_current_value(t);
                        }
                        d.confirm();
                    }
                }
            }
        }
        other => return Err(format!("unknown op {other}")),
    }
    Ok(Some(Value::Null))
}
