// Own (owner request 2026-12-09, BUGS #537: "vamos botar o servo então como extensão ... site e agente usando"): portals
// drawn by Servo, the engine the extension orkestri.servo brings (its program is servo-host, orkestri-rs/servo-host).
// One program for all of them, started at the first Servo portal shown and spoken to in JSON lines (servo-host's
// main.rs); each page is drawn into a frame file mapped here and shown as a texture in its card, the card forwarding
// the pointer and the keyboard. The card's bar (address, history, reload) and the strip of what the page asks are the
// portal's own (portal.rs, through webview.rs, which asks here first); the agents' steps (portal_ops::serve) come here
// for a Servo portal. ponytail: one Servo profile for every Servo portal (their logins are shared); a scope of its own
// per portal needs a program per profile.
use crate::webview::{Act, Asked, Want};
use eframe::egui::{self, ColorImage, CursorIcon, Event, Id, Key, Pos2, Rect, Sense, TextureHandle, TextureOptions};
use ork_os::NoWindow;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The program, once the extension has it ready: its command line.
static PROGRAM: Mutex<Option<(PathBuf, Vec<String>)>> = Mutex::new(None);
/// The window, woken by each line the program says.
static CTX: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();
/// A page not shown for this long is closed (its card off screen, deleted, its engine changed).
const IDLE: Duration = Duration::from_secs(300);

type Done = Box<dyn FnOnce(Result<Value, String>)>;

struct Host {
    _child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: Receiver<Value>,
    next: u64,
    waiting: HashMap<u64, Done>,
}

#[derive(Default)]
struct Page {
    open: bool,
    url: Option<String>,
    unread: bool,
    history: (bool, bool),
    cursor: Option<CursorIcon>,
    /// The program's frame files: their name's start, the file its last frame went to, the file mapped.
    file: PathBuf,
    frames: Option<PathBuf>,
    mapped: Option<PathBuf>,
    map: Option<memmap2::Mmap>,
    shown: u64,
    texture: Option<TextureHandle>,
    /// The size asked for (device pixels) and the scale (device pixels a css pixel), and when it was last sent.
    size: (u32, u32),
    scale: f32,
    resized: Option<Instant>,
    dialog: Option<(&'static str, String, String)>,
    crashed: bool,
    wanted: Option<Instant>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static PAGES: RefCell<HashMap<String, Page>> = RefCell::new(HashMap::new());
}

/// The extension's preparation ended (extensions::prepare_apps): the folder of its program and its `contributes.cards`
/// entry, whose `controller` names the program (`${appPath}` that folder).
pub fn prepared(folder: Option<PathBuf>, controller: (PathBuf, Value)) {
    let (dir, spec) = controller;
    let program = folder.map(|app| {
        let fill = |t: &str| t.replace("${appPath}", &app.to_string_lossy()).replace("${extensionPath}", &dir.to_string_lossy());
        let command = fill(spec["controller"]["command"].as_str().unwrap_or("${appPath}/servo-host.exe"));
        let args = spec["controller"]["args"].as_array().into_iter().flatten().filter_map(Value::as_str).map(fill).collect();
        (PathBuf::from(command), args)
    });
    *PROGRAM.lock().unwrap() = program;
}

/// Whether the extension's program is ready.
pub fn ready() -> bool {
    PROGRAM.lock().unwrap().is_some()
}

/// Whether card `node`'s Servo page was shown on the canvas in the last second (webview::shown).
pub fn shown(node: &str) -> bool {
    PAGES.with_borrow(|p| p.get(node).and_then(|page| page.wanted).is_some_and(|at| at.elapsed() < Duration::from_secs(1)))
}

/// Whether card `node`'s page is a Servo page (it was shown here).
pub fn is(node: &str) -> bool {
    PAGES.with_borrow(|p| p.contains_key(node))
}

fn folder() -> PathBuf {
    crate::bridge::webview_folder().parent().map(|p| p.join("servo")).unwrap_or_else(|| std::env::temp_dir().join("orkestri-servo"))
}

/// The program, started when it is not running.
fn start() -> Result<(), String> {
    if HOST.with_borrow(|h| h.is_some()) {
        return Ok(());
    }
    let (exe, args) = PROGRAM.lock().unwrap().clone().ok_or("the Servo extension is not ready")?;
    let profile = folder().join("profile");
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(&exe).args(args).arg("--profile").arg(&profile)
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .no_window().spawn().map_err(|e| format!("Servo did not start: {e}"))?;
    let stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let (tx, lines) = channel();
    std::thread::Builder::new().name("orkestri-servo".into()).spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if tx.send(v).is_err() {
                    break;
                }
                if let Some(ctx) = CTX.get() {
                    ctx.request_repaint();
                }
            }
        }
        if let Some(ctx) = CTX.get() {
            ctx.request_repaint();
        }
    }).map_err(|e| e.to_string())?;
    HOST.with_borrow_mut(|h| *h = Some(Host { _child: child, stdin, lines, next: 0, waiting: HashMap::new() }));
    Ok(())
}

/// One command to the program for page `view`; `done` gets its answer (none: nobody waits for it).
fn send(view: &str, op: &str, mut fields: Value, done: Option<Done>) {
    if let Err(e) = start() {
        if let Some(done) = done {
            done(Err(e));
        }
        return;
    }
    HOST.with_borrow_mut(|h| {
        let Some(h) = h.as_mut() else { return };
        h.next += 1;
        fields["id"] = json!(h.next);
        fields["op"] = json!(op);
        fields["view"] = json!(view);
        if writeln!(h.stdin, "{fields}").and_then(|_| h.stdin.flush()).is_err() {
            if let Some(done) = done {
                done(Err("Servo stopped".into()));
            }
            return;
        }
        if let Some(done) = done {
            h.waiting.insert(h.next, done);
        }
    });
}

/// Each frame, from the window's loop: the program's answers to whoever waits, its events to the pages; a page not
/// shown for a while is closed; a program that ended is forgotten (the next page shown starts it again).
pub fn pump(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
    let mut answers: Vec<(Done, Result<Value, String>)> = vec![];
    let ended = HOST.with_borrow_mut(|h| {
        let Some(host) = h.as_mut() else { return false };
        loop {
            match host.lines.try_recv() {
                Ok(line) => {
                    if let Some(id) = line["id"].as_u64() {
                        if let Some(done) = host.waiting.remove(&id) {
                            let answer = if line["ok"] == true { Ok(line["value"].clone()) } else { Err(line["error"].as_str().unwrap_or("Servo failed").to_owned()) };
                            answers.push((done, answer));
                        }
                    } else {
                        event(&line);
                    }
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    answers.extend(host.waiting.drain().map(|(_, d)| (d, Err("Servo stopped".to_owned()))));
                    return true;
                }
            }
        }
    });
    if ended {
        HOST.with_borrow_mut(|h| *h = None);
        PAGES.with_borrow_mut(|p| p.values_mut().for_each(|page| {
            page.open = false;
            page.crashed = true;
        }));
    }
    for (done, answer) in answers {
        done(answer);
    }
    let idle: Vec<String> = PAGES.with_borrow(|p| p.iter().filter(|(_, page)| page.wanted.is_some_and(|at| at.elapsed() > IDLE)).map(|(n, _)| n.clone()).collect());
    for node in idle {
        close(&node);
    }
}

fn event(line: &Value) {
    let view = line["view"].as_str().unwrap_or_default();
    PAGES.with_borrow_mut(|pages| {
        let Some(page) = pages.get_mut(view) else { return };
        match line["event"].as_str().unwrap_or_default() {
            "url" => {
                page.url = line["url"].as_str().map(str::to_owned);
                page.unread = true;
            }
            "history" => page.history = (line["back"] == true, line["forward"] == true),
            "frame" => page.frames = line["file"].as_str().map(PathBuf::from),
            "cursor" => {
                page.cursor = Some(match line["cursor"].as_str().unwrap_or_default() {
                    "pointer" => CursorIcon::PointingHand,
                    "text" => CursorIcon::Text,
                    "wait" => CursorIcon::Progress,
                    "move" => CursorIcon::Move,
                    "grab" => CursorIcon::Grab,
                    "not-allowed" => CursorIcon::NotAllowed,
                    "ew-resize" => CursorIcon::ResizeHorizontal,
                    "ns-resize" => CursorIcon::ResizeVertical,
                    "crosshair" => CursorIcon::Crosshair,
                    "none" => CursorIcon::None,
                    _ => CursorIcon::Default,
                })
            }
            "dialog" => {
                let kind = match line["kind"].as_str().unwrap_or_default() { "confirm" => "confirm", "prompt" => "prompt", _ => "alert" };
                page.dialog = Some((kind, line["text"].as_str().unwrap_or_default().to_owned(), line["default"].as_str().unwrap_or_default().to_owned()));
            }
            "crashed" => page.crashed = true,
            _ => {}
        }
    });
}

/// Closes card `node`'s page (its frame file stays for the next).
pub fn close(node: &str) {
    if PAGES.with_borrow_mut(|p| p.remove(node)).is_some_and(|p| p.open) {
        send(node, "close", json!({}), None);
    }
}

/// The card's page this frame: opened, sized, its frame shown over `w.page`, the pointer and keys given to it while the
/// card takes input (`w.input`).
pub fn show(ui: &egui::Ui, w: &Want) {
    let node = w.node.clone();
    let ppp = ui.ctx().pixels_per_point();
    let size = ((w.page.width() * ppp).round().max(1.0) as u32, (w.page.height() * ppp).round().max(1.0) as u32);
    let scale = w.zoom * ppp;
    let opening = PAGES.with_borrow_mut(|pages| {
        let page = pages.entry(node.clone()).or_default();
        page.wanted = Some(Instant::now());
        if page.open {
            return false;
        }
        page.open = true;
        page.crashed = false;
        page.file = folder().join("frames").join(node.as_str());
        (page.size, page.scale, page.shown, page.map, page.frames, page.mapped) = (size, scale, 0, None, None, None);
        true
    });
    if opening {
        let file = PAGES.with_borrow(|p| p[&node].file.clone());
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(&folder()));
        send(&node, "open", json!({ "url": w.url, "w": size.0, "h": size.1, "scale": scale, "frame": file }), None);
    }
    // A new size or zoom, sent at most every 120 ms while it changes (a zoom animating, a card resized).
    let resize = PAGES.with_borrow_mut(|pages| {
        let page = pages.get_mut(&node)?;
        let changed = page.size != size || (page.scale - scale).abs() > 1e-3;
        if !changed || page.resized.is_some_and(|at| at.elapsed() < Duration::from_millis(120)) {
            return None;
        }
        (page.size, page.scale, page.resized) = (size, scale, Some(Instant::now()));
        Some(())
    });
    if resize.is_some() {
        send(&node, "resize", json!({ "w": size.0, "h": size.1, "scale": scale }), None);
        ui.ctx().request_repaint_after(Duration::from_millis(130));
    }
    let texture = PAGES.with_borrow_mut(|pages| {
        let page = pages.get_mut(&node)?;
        refresh(ui.ctx(), &node, page);
        page.texture.clone()
    });
    let painter = ui.painter().with_clip_rect(w.clip);
    match texture {
        Some(t) => {
            painter.image(t.id(), w.page, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(w.page, 0.0, egui::Color32::WHITE);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }
    if w.input {
        input(ui, &node, w.page.intersect(w.clip), ppp);
    }
}

/// The page's latest frame into its texture, when the program drew a new one.
fn refresh(ctx: &egui::Context, node: &str, page: &mut Page) {
    let Some(frames) = page.frames.clone() else { return };
    if page.mapped.as_ref() != Some(&frames) || page.map.as_ref().is_none_or(|m| m.len() < 16) {
        page.map = None;
        let Ok(file) = std::fs::File::open(&frames) else { return };
        page.map = unsafe { memmap2::Mmap::map(&file) }.ok();
        page.mapped = Some(frames);
    }
    let Some(map) = page.map.as_ref() else { return };
    let number = |a: usize, n: usize| map.get(a..a + n).map_or(0, |b| b.iter().rev().fold(0u64, |v, x| v << 8 | *x as u64));
    let (seq, fw, fh) = (number(0, 8), number(8, 4) as usize, number(12, 4) as usize);
    if seq == 0 || seq == page.shown {
        return;
    }
    let need = 16 + fw * fh * 4;
    if map.len() < need {
        return;
    }
    let image = ColorImage::from_rgba_unmultiplied([fw, fh], &map[16..need]);
    page.shown = seq;
    match page.texture.as_mut() {
        Some(t) => t.set(image, TextureOptions::LINEAR),
        None => page.texture = Some(ctx.load_texture(format!("servo-{node}"), image, TextureOptions::LINEAR)),
    }
}

fn dom_key(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Escape => "Escape",
        Key::Delete => "Delete",
        Key::Insert => "Insert",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowDown => "ArrowDown",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::F5 => "F5",
        _ => return None,
    })
}

/// The pointer over the page and, while it has the keyboard (a press on it gives it), the keys.
fn input(ui: &egui::Ui, node: &str, page: Rect, ppp: f32) {
    let id = Id::new(("servo-page", node));
    let response = ui.interact(page, id, Sense::click_and_drag());
    let at = |p: Pos2| json!({ "x": (p.x - page.left()) * ppp, "y": (p.y - page.top()) * ppp });
    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
    }
    if response.hovered()
        && let Some(cursor) = PAGES.with_borrow(|p| p.get(node).and_then(|page| page.cursor)) {
            ui.ctx().set_cursor_icon(cursor);
        }
    let events = ui.input(|i| i.events.clone());
    let mut took_focus = false;
    for e in events {
        match e {
            Event::PointerMoved(p) if page.contains(p) => send(node, "mouse", json!({ "kind": "move" }).merged(at(p)), None),
            Event::PointerButton { pos, button, pressed, .. } if page.contains(pos) || (!pressed && response.dragged()) => {
                let button = match button { egui::PointerButton::Secondary => 2, egui::PointerButton::Middle => 1, _ => 0 };
                send(node, "mouse", json!({ "kind": if pressed { "down" } else { "up" }, "button": button }).merged(at(pos)), None);
                if pressed && !focused {
                    took_focus = true;
                }
            }
            Event::MouseWheel { unit, delta, .. } if response.hovered() => {
                let k = match unit { egui::MouseWheelUnit::Point => ppp, egui::MouseWheelUnit::Line => 40.0 * ppp, egui::MouseWheelUnit::Page => page.height() * ppp };
                let p = ui.input(|i| i.pointer.hover_pos()).unwrap_or(page.center());
                send(node, "wheel", json!({ "dx": -delta.x * k, "dy": -delta.y * k }).merged(at(p)), None);
            }
            Event::Text(t) if focused => send(node, "text", json!({ "text": t }), None),
            Event::Paste(t) if focused => send(node, "text", json!({ "text": t }), None),
            Event::Copy | Event::Cut if focused => {
                // The page's selection to the system's clipboard (Servo's own is not it).
                let ctx = ui.ctx().clone();
                send(node, "eval", json!({ "script": "String(getSelection())" }), Some(Box::new(move |r| {
                    if let Ok(Value::String(s)) = r && !s.is_empty() {
                        ctx.copy_text(s);
                    }
                })));
            }
            Event::Key { key, pressed, modifiers, repeat, .. } if focused => {
                let mods = json!({ "shift": modifiers.shift, "ctrl": modifiers.ctrl, "alt": modifiers.alt, "meta": modifiers.mac_cmd });
                // Text keys come as Text; with Ctrl or Alt (Ctrl+A, Ctrl+Z) they go as keys.
                let name = dom_key(key).map(str::to_owned).or_else(|| (modifiers.ctrl || modifiers.alt).then(|| key.name().to_lowercase()).filter(|n| n.chars().count() == 1));
                if let Some(name) = name {
                    if pressed || !repeat {
                        send(node, "key", json!({ "key": name, "code": "", "down": pressed, "mods": mods }), None);
                    }
                }
            }
            _ => {}
        }
    }
    if took_focus {
        ui.memory_mut(|m| m.request_focus(id));
        send(node, "focus", json!({ "on": true }), None);
    } else if focused && ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !page.contains(p))) {
        ui.memory_mut(|m| m.surrender_focus(id));
        send(node, "focus", json!({ "on": false }), None);
    }
}

trait Merged {
    fn merged(self, other: Value) -> Value;
}

impl Merged for Value {
    fn merged(mut self, other: Value) -> Value {
        if let (Some(a), Value::Object(b)) = (self.as_object_mut(), other) {
            a.extend(b);
        }
        self
    }
}

// ---- what webview.rs asks here first for a Servo page ----

pub fn history(node: &str) -> (bool, bool) {
    PAGES.with_borrow(|p| p.get(node).map_or((false, false), |page| page.history))
}

pub fn address(node: &str) -> Option<(String, bool)> {
    PAGES.with_borrow_mut(|p| {
        let page = p.get_mut(node)?;
        let unread = std::mem::take(&mut page.unread);
        page.url.clone().map(|u| (u, unread))
    })
}

pub fn act(node: &str, act: Act) -> bool {
    if !PAGES.with_borrow(|p| p.get(node).is_some_and(|page| page.open)) {
        return false;
    }
    match act {
        Act::Back => send(node, "back", json!({}), None),
        Act::Forward => send(node, "forward", json!({}), None),
        Act::Reload => send(node, "reload", json!({}), None),
        Act::Load(url) => send(node, "load", json!({ "url": url }), None),
        Act::DevTools => return false,
    }
    true
}

pub fn asked(node: &str) -> Option<Asked> {
    PAGES.with_borrow(|p| {
        let page = p.get(node)?;
        if page.crashed {
            return Some(Asked::Stopped { crashed: true });
        }
        page.dialog.as_ref().map(|(kind, text, default)| Asked::Dialog { kind, text: text.clone(), default: default.clone() })
    })
}

pub fn answer(node: &str, yes: bool, first: String) {
    let had = PAGES.with_borrow_mut(|p| p.get_mut(node).and_then(|page| page.dialog.take()));
    if had.is_some() {
        send(node, "dialog", json!({ "answer": { "accept": yes, "text": first } }), None);
    }
}

/// Reload of a page whose program ended: it is opened again at once.
pub fn restart(node: &str) {
    PAGES.with_borrow_mut(|p| {
        if let Some(page) = p.get_mut(node) {
            page.open = false;
        }
    });
}

// ---- the agents' steps (portal_ops::serve) ----

/// One agent step on a Servo page, answered to `done`. Coordinates of the page's protocol are css pixels; the
/// program's are the page's device pixels.
pub fn serve(node: &str, step: crate::portal_ops::Step, done: impl FnOnce(Result<Value, String>) + 'static) {
    use crate::portal_ops::Step;
    let scale = PAGES.with_borrow(|p| p.get(node).map_or(1.0, |page| page.scale)) as f64;
    let done: Done = Box::new(done);
    match step {
        Step::Act(a) => done(if act(node, a) { Ok(Value::Null) } else { Err(crate::portal_ops::GONE.into()) }),
        Step::Logs(clear) => send(node, "logs", json!({ "clear": clear }), Some(done)),
        Step::Dialog(None) => done(Ok(match asked(node) {
            Some(Asked::Dialog { kind, text, default }) => json!({ "kind": kind, "text": text, "default": default }),
            Some(Asked::Stopped { .. }) => json!({ "stopped": true }),
            _ => Value::Null,
        })),
        Step::Dialog(Some((yes, text))) => {
            if PAGES.with_borrow(|p| p.get(node).is_some_and(|page| page.dialog.is_some())) {
                answer(node, yes, text);
                done(Ok(Value::Null));
            } else {
                done(Err("the page shows no dialog".into()));
            }
        }
        Step::Shot(path) => send(node, "shot", json!({ "path": path }), Some(done)),
        // The ops' scripts are `await (async()=>{...})()` (top-level await, as DevTools' console takes them): here the
        // expression after the await, its promise waited for by the program.
        Step::Eval(js) => {
            let expr = match js.strip_prefix("await ") {
                Some(e) => e.to_owned(),
                None => format!("(0,eval)({})", json!(js)),
            };
            send(node, "eval", json!({ "script": expr, "async": true }), Some(done));
        }
        Step::Cdp(method, p) => match method {
            "Input.dispatchMouseEvent" => {
                let (x, y) = (p["x"].as_f64().unwrap_or(0.0) * scale, p["y"].as_f64().unwrap_or(0.0) * scale);
                match p["type"].as_str().unwrap_or_default() {
                    "mouseWheel" => send(node, "wheel", json!({ "x": x, "y": y, "dx": p["deltaX"].as_f64().unwrap_or(0.0) * scale, "dy": p["deltaY"].as_f64().unwrap_or(0.0) * scale }), Some(done)),
                    kind => {
                        let button = match p["button"].as_str().unwrap_or("left") { "right" => 2, "middle" => 1, _ => 0 };
                        let kind = match kind { "mousePressed" => "down", "mouseReleased" => "up", _ => "move" };
                        send(node, "mouse", json!({ "kind": kind, "x": x, "y": y, "button": button }), Some(done));
                    }
                }
            }
            "Input.insertText" => send(node, "text", json!({ "text": p["text"] }), Some(done)),
            "Input.dispatchKeyEvent" => {
                let m = p["modifiers"].as_i64().unwrap_or(0);
                let mods = json!({ "alt": m & 1 != 0, "ctrl": m & 2 != 0, "meta": m & 4 != 0, "shift": m & 8 != 0 });
                let down = p["type"] != "keyUp";
                send(node, "key", json!({ "key": p["key"], "code": p["code"], "down": down, "mods": mods }), Some(done));
            }
            other => done(Err(format!("a Servo portal cannot do {other} (it is Chromium's): open the portal with Chromium for it"))),
        },
    }
}
