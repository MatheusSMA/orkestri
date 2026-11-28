// Own (owner verdict 2026-11-26 on SSH 1.0.0: "n faz sentido extensoes que abrem localhost ... ssh tinha q ter como
// colocar um endereço algo pra conectar em um pc externo"): the SSH card, kind `ssh`, which the SSH extension
// (orkestri.ssh 2.0.0) unlocks (modules::UNLOCKED, docs/store.md "SSH"). One remote computer per card, drawn here:
// new, a form (Endereço, Usuário, Porta, Chave, or a host of ~/.ssh/config) and Conectar; connected, its state (system,
// uptime, load, memory, disk), Abrir terminal (a terminal card beside it running ssh, linked to it), Testar, Editar.
// Fields { name, alias, host, user, port, key }: a config host by its name (`alias`) or an address; never a password
// (key login only). Everything that runs ssh is the extension's controller (`ssh-panel stdio`), kept alive here while
// the extension is on and spoken to in JSON lines (`ask`); its ops never run on the frame: they go on threads, and a
// state is read again only while its card is painted, 15 s after the last. Linked terminals reach the computer with
// `orkestri code "<card>" run | put | get | info` (`agent`, from desktop_host.rs).
use super::tools::pick;
use super::Card;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Stroke, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::time::{Duration, Instant};

const HEADER: f32 = 28.0;
/// How long a state is shown before it is read again (while the card is painted).
const FRESH: Duration = Duration::from_secs(15);
const OFF: &str = "SSH cards need the SSH extension: install or enable it in the store (Loja)";

pub fn create() -> ((f64, f64), Value) {
    ((420.0, 420.0), json!({ "name": "", "alias": "", "host": "", "user": "", "port": 22, "key": "" }))
}

// ---- the controller ------------------------------------------------------------------------------------------------

type Waiters = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;

/// The extension's controller, kept alive: its tree in a job, ended when this is dropped.
struct Ctl {
    kept: Mutex<ork_ext::Kept>,
    stdin: Mutex<std::process::ChildStdin>,
    waiters: Waiters,
    next: AtomicU64,
    alive: Arc<AtomicBool>,
}

impl Drop for Ctl {
    fn drop(&mut self) {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).end();
    }
}

#[derive(Default)]
struct Shared {
    on: bool,
    /// The extension's folder, its card's folder (`${appPath}`) and its `contributes.cards` entry.
    spec: Option<(PathBuf, PathBuf, Value)>,
    failed: Option<String>,
    ctl: Option<Arc<Ctl>>,
}

fn shared() -> MutexGuard<'static, Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The extension was prepared (extensions::prepare_apps): its card's folder, or why not; `controller` is the
/// extension's folder and its card entry.
pub fn prepared(result: Result<PathBuf, String>, controller: (PathBuf, Value)) {
    let mut s = shared();
    s.ctl = None;
    match result {
        Ok(app) => (s.spec, s.failed) = (Some((controller.0, app, controller.1)), None),
        Err(e) => s.failed = Some(e),
    }
}

/// The extension of folder `dir` stops (disabled, updated, uninstalled): its controller ends.
pub fn stop(dir: &Path) {
    let mut s = shared();
    if s.spec.as_ref().is_some_and(|(d, ..)| d == dir) {
        (s.spec, s.ctl) = (None, None);
    }
}

/// Once a frame (modules::follow): whether an installed, enabled extension unlocks the card; off, its controller ends.
pub fn follow(on: bool) {
    let mut s = shared();
    s.on = on;
    if !on {
        s.ctl = None;
    }
}

fn start(s: &Shared) -> Result<Ctl, String> {
    let (dir, app, spec) = s.spec.clone().ok_or_else(|| s.failed.clone().map_or_else(|| "the SSH extension is not ready yet".to_owned(), |e| format!("the SSH extension is not ready: {e}")))?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let vars = [("${extensionPath}", text(&dir)), ("${appPath}", text(&app))];
    let fill = |t: &str| vars.iter().fold(t.to_owned(), |t, (k, v)| t.replace(k, v));
    // ponytail: one log for every run of it, its last start's.
    let log = std::env::temp_dir().join("orkestri-ssh-controller.log");
    let mut kept = ork_ext::keep(ork_ext::controller(&dir, &spec, &fill, &[])?, &log)?;
    let (stdin, stdout) = (kept.child.stdin.take().ok_or("no stdin")?, kept.child.stdout.take().ok_or("no stdout")?);
    let ctl = Ctl { kept: Mutex::new(kept), stdin: Mutex::new(stdin), waiters: Waiters::default(), next: AtomicU64::new(1), alive: Arc::new(AtomicBool::new(true)) };
    let (waiters, alive) = (ctl.waiters.clone(), ctl.alive.clone());
    std::thread::Builder::new().name("orkestri-ssh".into()).spawn(move || {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(tx) = v["id"].as_u64().and_then(|id| waiters.lock().unwrap().remove(&id)) {
                let _ = tx.send(v);
            }
        }
        alive.store(false, Ordering::SeqCst);
        waiters.lock().unwrap().clear(); // whoever waits sees it gone
    }).map_err(|e| e.to_string())?;
    Ok(ctl)
}

/// Op `op` of the controller (started when none runs), its answer's text or error. Blocks: never on the frame.
fn ask(op: &str, args: Vec<Value>, wait: Duration) -> Result<String, String> {
    let ctl = {
        let mut s = shared();
        if !s.on {
            return Err(OFF.into());
        }
        match &s.ctl {
            Some(c) if c.alive.load(Ordering::SeqCst) => c.clone(),
            _ => {
                let c = Arc::new(start(&s)?);
                s.ctl = Some(c.clone());
                c
            }
        }
    };
    let id = ctl.next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    ctl.waiters.lock().unwrap().insert(id, tx);
    writeln!(ctl.stdin.lock().unwrap(), "{}", json!({ "id": id, "op": op, "args": args })).map_err(|e| format!("the SSH controller stopped: {e}"))?;
    let v = rx.recv_timeout(wait).map_err(|_| {
        ctl.waiters.lock().unwrap().remove(&id);
        "the SSH controller did not answer in time".to_owned()
    })?;
    if v["ok"] == true { Ok(v["text"].as_str().unwrap_or_default().to_owned()) } else { Err(v["error"].as_str().unwrap_or("failed").to_owned()) }
}

// ---- the card's connection -----------------------------------------------------------------------------------------

/// The connection the card keeps, as the controller takes it.
fn conn(f: &Value) -> Value {
    json!({ "alias": f["alias"], "host": f["host"], "user": f["user"], "port": f["port"], "key": f["key"] })
}

fn connected(f: &Value) -> bool {
    ["alias", "host"].iter().any(|k| f[k].as_str().is_some_and(|v| !v.is_empty()))
}

/// Windows' own ssh.exe, as the controller runs it: a terminal's PATH may find another first (Git's, measured), which
/// reads ~/.ssh in the profile Orkestri gives its programs and so knows neither the config nor the host keys. Its
/// folder has no space, so a shell runs it bare; else `ssh`.
fn ssh_exe() -> String {
    if cfg!(unix) {
        return "ssh".into();
    }
    let own = Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32\\OpenSSH\\ssh.exe");
    let text = own.to_string_lossy().into_owned();
    if own.is_file() && !text.contains(' ') { text } else { "ssh".into() }
}

/// What the card's terminal runs with `ssh` (`ssh_exe`): an interactive ssh (`-t`) to it, the config host by its name.
fn terminal_command(f: &Value, ssh: &str) -> String {
    let s = |k: &str| f[k].as_str().unwrap_or_default();
    if !s("alias").is_empty() {
        return format!("{ssh} -t {}", s("alias"));
    }
    let mut c = format!("{ssh} -t -p {}", f["port"].as_u64().unwrap_or(22));
    if !s("key").is_empty() {
        c += &format!(" -i \"{}\"", s("key"));
    }
    let dest = if s("user").is_empty() { s("host").to_owned() } else { format!("{}@{}", s("user"), s("host")) };
    format!("{c} {dest}")
}

/// `orkestri code "<card>" <op> …` from a linked terminal: the computer of the card, through the controller.
pub fn agent(f: &Value, op: &str, words: &[String], cwd: &str) -> Result<String, String> {
    if !shared().on {
        return Err(OFF.into());
    }
    if !connected(f) {
        return Err("This SSH card has no computer yet: type its address in the card and Conectar".into());
    }
    let c = conn(f);
    match op {
        "run" => ask("run", vec![c, json!(words.join(" "))], Duration::from_secs(30)),
        "put" | "get" => ask(op, [c, json!(cwd)].into_iter().chain(words.iter().map(|w| json!(w))).collect(), Duration::from_secs(30)),
        "info" => ask("info", vec![c], Duration::from_secs(20)),
        _ => Err(format!("{op} is not offered: run <command>, put <local> <remote>, get <remote> <local>, info")),
    }
}

// ---- answers kept between frames -----------------------------------------------------------------------------------

#[derive(Default)]
struct Seen {
    at: Option<Instant>,
    busy: bool,
    answer: Option<Result<Value, String>>,
}

fn seen() -> MutexGuard<'static, HashMap<String, Seen>> {
    static S: OnceLock<Mutex<HashMap<String, Seen>>> = OnceLock::new();
    S.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks the controller `op` on a thread unless one is going for `key`; its answer (JSON text) kept under `key`.
fn fetch(ctx: &egui::Context, key: String, op: &'static str, args: Vec<Value>) {
    {
        let mut all = seen();
        let s = all.entry(key.clone()).or_default();
        if s.busy {
            return;
        }
        s.busy = true;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let answer = ask(op, args, Duration::from_secs(20)).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
        let mut all = seen();
        let s = all.entry(key).or_default();
        // The extension still preparing (Orkestri just started): asked again on the next frame, not 15 s later.
        let again = matches!(&answer, Err(e) if e.contains("not ready yet"));
        (s.busy, s.at, s.answer) = (false, (!again).then(Instant::now), Some(answer));
        drop(all);
        ctx.request_repaint();
    });
}

/// The last answer under `key`, whether one is going, and its age.
fn kept(key: &str) -> (Option<Result<Value, String>>, bool, Option<Duration>) {
    seen().get(key).map_or((None, false, None), |s| (s.answer.clone(), s.busy, s.at.map(|a| a.elapsed())))
}

// ---- the card ------------------------------------------------------------------------------------------------------

/// What the form holds while the person types.
#[derive(Clone, Default)]
struct Draft {
    address: String,
    user: String,
    port: String,
    key: String,
    /// The key was filled (the default key, or the card's), so the config's answer does not overwrite it.
    keyed: bool,
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "ssh", "patch": fields } })]);
}

fn lang(app: &App) -> &'static str {
    if app.texts.english { "en" } else { "pt" }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["ssh"].clone();
    let clip = r.intersect(ui.clip_rect());
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(r));
    ui.set_clip_rect(clip);
    let edit_id = Id::NULL.with(("ssh-edit", &node));
    let editing = !connected(&f) || ui.data(|d| d.get_temp::<bool>(edit_id)).unwrap_or(false);
    let key = format!("{node}|{}", conn(&f));
    let (answer, busy, age) = kept(&key);
    if !editing && !busy && age.is_none_or(|a| a >= FRESH) {
        fetch(ui.ctx(), key.clone(), "probe", vec![conn(&f), json!(lang(app))]);
    }
    if !editing {
        ui.ctx().request_repaint_after(FRESH);
    }
    let state = answer.as_ref().and_then(|a| a.as_ref().ok()).map(|a| a["state"].as_str().unwrap_or_default().to_owned());
    // The header: the glyph, the computer's name and (connected) its dot.
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "server", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    let title = f["name"].as_str().filter(|n| !n.is_empty() && !editing).unwrap_or("SSH");
    let font = sans(13.0 * z, 700.0);
    let w = draw::width(ui, title, font).min(r.width() - 90.0 * z);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, title, font, t.fg, Align2::LEFT_TOP, Some(r.width() - 90.0 * z));
    if !editing {
        let ink = match (state.as_deref(), &answer) {
            (Some("online"), _) => t.success,
            (Some("refused"), _) => t.warning,
            (None, None) => t.fg_subtle,
            _ => t.destructive,
        };
        ui.painter().circle_filled(Pos2::new(r.left() + 39.0 * z + w, mid), 4.0 * z, ink);
    }
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, &node);
    if editing {
        form(app, ui, card, &node, &f);
    } else {
        status(app, ui, card, &node, &f, &key, answer, busy);
    }
}

fn label(ui: &Ui, x: f32, y: f32, z: f32, text: &str, ink: Color32) {
    draw::text(ui, x, y, 14.0 * z, text, sans(10.5 * z, 600.0).spacing(0.4 * z), ink, Align2::LEFT_TOP, None);
}

/// A one-line field at `rect`: the paper, the hint while it is empty, the text; answers its response.
fn field(app: &App, ui: &mut Ui, rect: Rect, z: f32, id: Id, value: &mut String, hint: &str) -> egui::Response {
    let t = app.theme;
    draw::rounded(ui, rect, 7.0 * z, t.bg, Stroke::new(z, t.border));
    if value.is_empty() {
        draw::text(ui, rect.left() + 8.0 * z, rect.top() + 6.0 * z, 16.0 * z, hint, mono(11.5 * z), t.fg_subtle, Align2::LEFT_TOP, Some(rect.width() - 16.0 * z));
    }
    let edit = egui::TextEdit::singleline(value).id(id).frame(egui::Frame::NONE).font(egui::FontId::monospace(11.5 * z)).text_color(t.fg).desired_width(rect.width() - 16.0 * z);
    ui.put(rect.shrink2(Vec2::new(8.0 * z, 6.0 * z)), edit)
}

/// A button at (`x`, `y`) of its label's width: the accent one (`primary`) or the plain one; answers it and its rect.
#[allow(clippy::too_many_arguments)]
fn button(app: &App, ui: &Ui, x: f32, y: f32, z: f32, id: Id, text: &str, primary: bool, on: bool) -> (egui::Response, Rect) {
    let t = app.theme;
    let font = sans(12.0 * z, 600.0);
    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(draw::width(ui, text, font) + 24.0 * z, 28.0 * z));
    let (fill, border, ink) = if primary { (t.accent, None, Color32::WHITE) } else { (t.bg_elevated, Some(t.border_strong), t.fg) };
    (crate::ui::plain_button(ui, id, rect, 7.0 * z, fill, border, text, font, ink, on), rect)
}

/// The form of a new card (or of Editar): the address, or a host of the config, then Conectar.
fn form(app: &mut App, ui: &mut Ui, card: &Card, node: &str, f: &Value) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let (left, width) = (r.left() + 14.0 * z, r.width() - 28.0 * z);
    // The hosts of ~/.ssh/config and the default key, read by the controller (the person's own folder), now and then.
    let config_key = "config".to_owned();
    let (config, busy, age) = kept(&config_key);
    if !busy && age.is_none_or(|a| a >= Duration::from_secs(30)) {
        fetch(ui.ctx(), config_key, "config", vec![]);
    }
    let config = config.and_then(Result::ok).unwrap_or_default();
    let draft_id = Id::NULL.with(("ssh-draft", node));
    let mut d: Draft = ui.data(|m| m.get_temp(draft_id)).unwrap_or_else(|| {
        let s = |k: &str| f[k].as_str().unwrap_or_default().to_owned();
        let address = if s("alias").is_empty() { s("host") } else { s("alias") };
        Draft { address, user: s("user"), port: f["port"].as_u64().unwrap_or(22).to_string(), keyed: !s("key").is_empty(), key: s("key") }
    });
    if !d.keyed && let Some(k) = config["key"].as_str().filter(|k| !k.is_empty()) {
        (d.key, d.keyed) = (k.to_owned(), true);
    }
    let hosts: Vec<Value> = config["hosts"].as_array().cloned().unwrap_or_default();
    let mut y = r.top() + (HEADER + 12.0) * z;
    label(ui, left, y, z, pick(app, "ENDEREÇO", "ADDRESS"), t.fg_muted);
    y += 17.0 * z;
    let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 28.0 * z));
    let typed = field(app, ui, row, z, draft_id.with("address"), &mut d.address, pick(app, "usuário@servidor, IP ou host:porta", "user@server, IP or host:port"));
    let mut go = typed.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    y += 38.0 * z;
    let from_config = hosts.iter().find(|h| h["name"] == d.address.trim());
    if let Some(h) = from_config {
        let note = format!("{} {}", pick(app, "Do ~/.ssh/config:", "From ~/.ssh/config:"), h["address"].as_str().unwrap_or_default());
        draw::text(ui, left, y, 16.0 * z, &note, sans(11.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
        y += 28.0 * z;
    } else {
        let port_w = 80.0 * z;
        label(ui, left, y, z, pick(app, "USUÁRIO", "USER"), t.fg_muted);
        label(ui, left + width - port_w, y, z, pick(app, "PORTA", "PORT"), t.fg_muted);
        y += 17.0 * z;
        field(app, ui, Rect::from_min_size(Pos2::new(left, y), Vec2::new(width - port_w - 8.0 * z, 28.0 * z)), z, draft_id.with("user"), &mut d.user, pick(app, "o do endereço", "the address's"));
        field(app, ui, Rect::from_min_size(Pos2::new(left + width - port_w, y), Vec2::new(port_w, 28.0 * z)), z, draft_id.with("port"), &mut d.port, "22");
        y += 38.0 * z;
        label(ui, left, y, z, pick(app, "CHAVE (ARQUIVO)", "KEY (FILE)"), t.fg_muted);
        y += 17.0 * z;
        let browse = pick(app, "Procurar…", "Browse…");
        let bw = draw::width(ui, browse, sans(12.0 * z, 600.0)) + 24.0 * z;
        field(app, ui, Rect::from_min_size(Pos2::new(left, y), Vec2::new(width - bw - 8.0 * z, 28.0 * z)), z, draft_id.with("key"), &mut d.key, pick(app, "nenhuma: a do ssh", "none: ssh's own"));
        if button(app, ui, left + width - bw, y, z, draft_id.with("browse"), browse, false, true).0.clicked() {
            let start = if d.key.is_empty() { config["key"].as_str().unwrap_or_default().to_owned() } else { d.key.clone() };
            let options = json!({ "properties": ["openFile"], "title": pick(app, "Chave privada do SSH", "SSH private key"), "defaultPath": start });
            if let Some(path) = crate::desktop_host::os::open_dialog(&options).ok().and_then(|p| p.into_iter().next()) {
                (d.key, d.keyed) = (path.trim_end_matches(".pub").to_owned(), true);
            }
        }
        y += 40.0 * z;
    }
    // Or a host of ~/.ssh/config, one press away.
    if !hosts.is_empty() {
        label(ui, left, y, z, pick(app, "OU UM HOST DO ~/.ssh/config", "OR A HOST OF ~/.ssh/config"), t.fg_muted);
        y += 18.0 * z;
        let mut x = left;
        for (i, h) in hosts.iter().enumerate() {
            let name = h["name"].as_str().unwrap_or_default();
            let font = sans(11.5 * z, 500.0);
            let chip = Rect::from_min_size(Pos2::new(x, y), Vec2::new(draw::width(ui, name, font) + 18.0 * z, 24.0 * z));
            if chip.right() > left + width && x > left {
                (x, y) = (left, y + 30.0 * z);
                continue;
            }
            let on = d.address.trim() == name;
            let hit = crate::ui::plain_button(ui, draft_id.with(("host", i)), chip, 12.0 * z, if on { t.accent_soft } else { t.bg_elevated }, Some(if on { t.accent } else { t.border }), name, font, if on { t.accent } else { t.fg }, true)
                .on_hover_text(h["address"].as_str().unwrap_or_default());
            if hit.clicked() {
                d.address = name.to_owned();
            }
            x = chip.right() + 6.0 * z;
        }
        y += 36.0 * z;
    }
    // What the last Conectar said, when it did not connect.
    let try_key = format!("{node}|try");
    let (tried, trying, _) = kept(&try_key);
    match &tried {
        Some(Err(e)) => y = said(app, ui, left, y, width, z, e, t.destructive),
        Some(Ok(a)) if a["state"] != "online" => {
            y = said(app, ui, left, y, width, z, a["head"].as_str().unwrap_or_default(), t.destructive);
            if let Some(h) = a["hint"].as_str().filter(|h| !h.is_empty()) {
                y = hint(app, ui, left, y, width, z, node, h);
            }
        }
        _ => {}
    }
    let label_go = if trying { pick(app, "Conectando…", "Connecting…") } else { pick(app, "Conectar", "Connect") };
    let (pressed, at) = button(app, ui, left, y + 4.0 * z, z, draft_id.with("go"), label_go, true, !trying && !d.address.trim().is_empty());
    go |= pressed.clicked();
    if trying {
        crate::ui::spinner(ui, Pos2::new(at.right() + 14.0 * z, at.center().y), 16.0 * z, t.fg_muted);
    }
    if connected(f) && button(app, ui, at.right() + 8.0 * z + if trying { 24.0 * z } else { 0.0 }, y + 4.0 * z, z, draft_id.with("cancel"), pick(app, "Cancelar", "Cancel"), false, true).0.clicked() {
        ui.data_mut(|m| {
            m.remove::<Draft>(draft_id);
            m.insert_temp(Id::NULL.with(("ssh-edit", node)), false);
        });
        seen().remove(&try_key);
        return;
    }
    if go && !trying && !d.address.trim().is_empty() {
        let draft = json!({ "address": d.address.trim(), "user": d.user.trim(), "port": d.port.trim(), "key": d.key.trim() });
        seen().remove(&try_key);
        fetch(ui.ctx(), try_key.clone(), "probe", vec![draft, json!(lang(app))]);
    }
    // Connected (or it answered, refusing the key or with another host key: the card shows how to fix it): kept.
    if let Some(Ok(a)) = &tried
        && matches!(a["state"].as_str(), Some("online" | "refused" | "hostkey"))
    {
        let c = &a["conn"];
        let fields = json!({ "name": a["name"], "alias": c["alias"], "host": c["host"], "user": c["user"], "port": c["port"], "key": c["key"] });
        let key = format!("{node}|{}", conn(&fields));
        seen().remove(&try_key);
        seen().insert(key, Seen { at: Some(Instant::now()), busy: false, answer: tried.clone() });
        ui.data_mut(|m| {
            m.remove::<Draft>(draft_id);
            m.insert_temp(Id::NULL.with(("ssh-edit", node)), false);
        });
        patch(app, card.workspace_id, node, fields);
        return;
    }
    ui.data_mut(|m| m.insert_temp(draft_id, d));
}

/// `text` wrapped at `y`; answers the y under it.
#[allow(clippy::too_many_arguments)]
fn said(app: &App, ui: &Ui, left: f32, y: f32, width: f32, z: f32, text: &str, ink: Color32) -> f32 {
    let _ = app;
    y + crate::ui::lines(ui, left, y, width, 16.0 * z, text, sans(11.5 * z, 500.0), ink) + 8.0 * z
}

/// The lines of a hint, wrapped at `width` from `y` (its commands in mono); painted when `paint`. Answers its height.
#[allow(clippy::too_many_arguments)]
fn hint_lines(ui: &Ui, left: f32, y: f32, width: f32, z: f32, text: &str, ink: Color32, paint: bool) -> f32 {
    let mut h = 0.0;
    for line in text.lines() {
        let (font, step) = if line.starts_with("ssh") || line.starts_with("type ") { (mono(10.5 * z), 15.0 * z) } else { (sans(11.5 * z, 400.0), 16.0 * z) };
        h += match (line.is_empty(), paint) {
            (true, _) => 6.0 * z,
            (false, true) => crate::ui::lines(ui, left, y + h, width, step, line, font, ink),
            (false, false) => crate::ui::wrap(ui, line, font, width).len() as f32 * step,
        };
    }
    h
}

/// The hint of a refused key login or a changed host key: its words and commands in a box, Copiar comandos under it.
#[allow(clippy::too_many_arguments)]
fn hint(app: &App, ui: &Ui, left: f32, y: f32, width: f32, z: f32, node: &str, text: &str) -> f32 {
    let t = app.theme;
    let inner = width - 20.0 * z;
    let boxr = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, hint_lines(ui, 0.0, 0.0, inner, z, text, t.fg, false) + 20.0 * z));
    draw::rounded(ui, boxr, 8.0 * z, t.warning.gamma_multiply(0.08), Stroke::new(z, t.warning.gamma_multiply(0.5)));
    hint_lines(ui, left + 10.0 * z, y + 10.0 * z, inner, z, text, t.fg, true);
    let copy = pick(app, "Copiar comandos", "Copy commands");
    if button(app, ui, left, boxr.bottom() + 8.0 * z, z, Id::NULL.with(("ssh-copy", node)), copy, false, true).0.clicked() {
        let commands: Vec<&str> = text.lines().filter(|l| l.starts_with("ssh") || l.starts_with("type ")).collect();
        ui.ctx().copy_text(commands.join("\n"));
    }
    boxr.bottom() + 44.0 * z
}

/// A connected card: where it goes, its state, its table, the hint when it refuses, and its buttons.
#[allow(clippy::too_many_arguments)]
fn status(app: &mut App, ui: &mut Ui, card: &Card, node: &str, f: &Value, key: &str, answer: Option<Result<Value, String>>, busy: bool) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let (left, width) = (r.left() + 14.0 * z, r.width() - 28.0 * z);
    let mut y = r.top() + (HEADER + 12.0) * z;
    let a = answer.as_ref().and_then(|a| a.as_ref().ok());
    let mut place = a.and_then(|a| a["address"].as_str()).map_or_else(|| terminal_command(f, "ssh").rsplit(' ').next().unwrap_or_default().to_owned(), str::to_owned);
    if f["alias"].as_str().is_some_and(|a| !a.is_empty()) {
        place += pick(app, " · do ~/.ssh/config", " · from ~/.ssh/config");
    }
    draw::text(ui, left, y, 16.0 * z, &place, mono(11.5 * z), t.fg_muted, Align2::LEFT_TOP, Some(width));
    y += 22.0 * z;
    match (&answer, a) {
        (None, _) => {
            crate::ui::spinner(ui, Pos2::new(left + 7.0 * z, y + 8.0 * z), 14.0 * z, t.fg_muted);
            draw::text(ui, left + 20.0 * z, y, 16.0 * z, pick(app, "Conectando…", "Connecting…"), sans(12.0 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
        }
        (Some(Err(e)), _) => {
            said(app, ui, left, y, width, z, e, t.destructive);
        }
        (_, Some(a)) => {
            let ink = if a["state"] == "online" { t.fg } else if a["state"] == "refused" { t.warning } else { t.destructive };
            let head = a["head"].as_str().unwrap_or_default();
            let w = draw::text(ui, left, y, 16.0 * z, head, sans(12.0 * z, 600.0), ink, Align2::LEFT_TOP, Some(width - 24.0 * z));
            if busy {
                crate::ui::spinner(ui, Pos2::new(left + w + 14.0 * z, y + 8.0 * z), 12.0 * z, t.fg_subtle);
            }
            y += 26.0 * z;
            let value_x = left + 96.0 * z;
            for row in a["rows"].as_array().into_iter().flatten() {
                if y > r.bottom() - 80.0 * z {
                    break;
                }
                draw::text(ui, left, y, 16.0 * z, row["label"].as_str().unwrap_or_default(), sans(11.5 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
                draw::text(ui, value_x, y, 16.0 * z, row["value"].as_str().unwrap_or_default(), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(left + width - value_x));
                y += 20.0 * z;
                if let Some(frac) = row["frac"].as_f64() {
                    let bar = Rect::from_min_size(Pos2::new(value_x, y), Vec2::new(left + width - value_x, 4.0 * z));
                    draw::fill(ui, bar, 2.0 * z, t.fg.gamma_multiply(0.08));
                    let ink = if frac > 0.9 { t.destructive } else if frac > 0.75 { t.warning } else { t.accent };
                    draw::fill(ui, Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac.clamp(0.0, 1.0) as f32, bar.height())), 2.0 * z, ink);
                    y += 10.0 * z;
                }
                y += 4.0 * z;
            }
            if let Some(h) = a["hint"].as_str().filter(|h| !h.is_empty()) {
                hint(app, ui, left, y + 4.0 * z, width, z, node, h);
            }
        }
        _ => {}
    }
    // The buttons, at the foot.
    let foot = r.bottom() - 42.0 * z;
    ui.painter().hline(r.x_range(), foot - 6.0 * z, Stroke::new(z, t.border));
    let id = Id::NULL.with(("ssh", node));
    let (open, at) = button(app, ui, left, foot + 2.0 * z, z, id.with("open"), pick(app, "Abrir terminal", "Open terminal"), true, true);
    let (test, at) = button(app, ui, at.right() + 8.0 * z, foot + 2.0 * z, z, id.with("test"), pick(app, "Testar", "Test"), false, !busy);
    let (edit, _) = button(app, ui, at.right() + 8.0 * z, foot + 2.0 * z, z, id.with("edit"), pick(app, "Editar", "Edit"), false, true);
    if test.clicked() {
        seen().remove(key);
        fetch(ui.ctx(), key.to_owned(), "probe", vec![conn(f), json!(lang(app))]);
    }
    if edit.clicked() {
        ui.data_mut(|m| m.insert_temp(Id::NULL.with(("ssh-edit", node)), true));
    }
    if open.clicked() {
        let name = f["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("SSH");
        let fields = json!({ "name": format!("ssh {name}"), "command": terminal_command(f, &ssh_exe()), "agentType": "genericShell" });
        if crate::cards::create_beside(app, card.workspace_id, node, "terminal", &fields).is_none() {
            let said = pick(app, "Não foi possível abrir o terminal", "Could not open the terminal");
            crate::ui::toast(app, ui, said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The card's terminal runs ssh to the card's computer: a config host by its name, an address with its port and key.
    #[test]
    fn the_ssh_card_opens_its_terminal_on_its_computer() {
        let typed = json!({ "name": "root@127.0.0.1:2222", "alias": "", "host": "127.0.0.1", "user": "root", "port": 2222, "key": "C:\\Users\\me\\.ssh\\docker_wsl" });
        assert_eq!(terminal_command(&typed, "ssh"), "ssh -t -p 2222 -i \"C:\\Users\\me\\.ssh\\docker_wsl\" root@127.0.0.1");
        assert_eq!(terminal_command(&json!({ "alias": "docker-wsl", "host": "", "port": 22 }), "ssh"), "ssh -t docker-wsl");
        assert_eq!(terminal_command(&json!({ "alias": "", "host": "pi.lan", "user": "", "port": 22, "key": "" }), "ssh"), "ssh -t -p 22 pi.lan");
        assert!(connected(&typed) && !connected(&create().1));
        assert_eq!(conn(&typed), json!({ "alias": "", "host": "127.0.0.1", "user": "root", "port": 2222, "key": "C:\\Users\\me\\.ssh\\docker_wsl" }));
    }

    // Off (no extension), the agents are told so in one line; a card with no computer says how to give it one.
    #[test]
    fn the_ssh_card_answers_agents_only_with_its_extension() {
        follow(false);
        assert_eq!(agent(&json!({ "host": "x" }), "run", &["id".into()], ""), Err(OFF.to_owned()));
        follow(true);
        assert!(agent(&create().1, "run", &["id".into()], "").unwrap_err().contains("no computer yet"));
        assert!(agent(&json!({ "host": "x" }), "nope", &[], "").unwrap_err().contains("not offered"));
        assert!(agent(&json!({ "host": "x" }), "info", &[], "").unwrap_err().contains("not ready"), "no extension prepared: no controller");
        follow(false);
    }
}
