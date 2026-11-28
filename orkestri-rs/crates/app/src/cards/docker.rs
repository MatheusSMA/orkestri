// Own (owner request 2026-11-26: "não gosto que seja localhost"): the Docker card, drawn by Orkestri in its own look.
// Kind `docker` { name }, unlocked by the orkestri.docker extension (`contributes.cards`, modules::UNLOCKED), which brings
// what it talks to: its controller `docker-panel.exe stdio`, kept alive here (one for every Docker card and the agents,
// started at the first op, ended when the extension goes off) and spoken to in JSON lines `{ id, op, args }` →
// `{ id, ok, text | error }`. No server, no page. The card reads the engine and its tab (containers, images, disk) on a
// thread every 3 s while it is drawn; its buttons run the controller's actions on threads too. A linked terminal's
// `orkestri code "Docker" <op>` reaches the same controller (`agent`, from desktop_host.rs `code_op`).
use super::Card;
use super::tools::pick;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const HEADER: f32 = 28.0;
const TABS: f32 = 34.0;
/// How often a card drawn reads Docker again.
const EVERY: Duration = Duration::from_secs(3);
pub const NO_EXTENSION: &str = "The Docker card needs the Docker extension: install or enable it in the store (Loja)";
/// What `orkestri code "Docker"` may ask (removing is the person's, in the card).
const AGENT_OPS: [&str; 8] = ["ps", "logs", "start", "stop", "restart", "exec", "images", "stats"];

pub fn create() -> ((f64, f64), Value) {
    ((860.0, 560.0), json!({ "name": "Docker" }))
}

// ---- the controller ------------------------------------------------------------------------------------------------

type Waiters = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;

/// The extension's controller, kept: its tree ends when the last holder drops it.
struct Ctl {
    _kept: Mutex<ork_ext::Kept>,
    stdin: Mutex<std::process::ChildStdin>,
    waiters: Waiters,
    next: AtomicU64,
    alive: Arc<AtomicBool>,
}

/// The unlocking extension's folder and card entry (`modules::follow` keeps it), and the controller started from it.
static SPEC: Mutex<Option<(PathBuf, Value)>> = Mutex::new(None);
static CTL: Mutex<Option<Arc<Ctl>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Once a frame: the extension that unlocks the card now (None: not installed or off). Another one, or none, ends the
/// controller of the one before.
pub fn follow(spec: Option<(PathBuf, Value)>) {
    let mut s = lock(&SPEC);
    if *s != spec {
        *s = spec;
        *lock(&CTL) = None;
    }
}

fn controller() -> Result<Arc<Ctl>, String> {
    let mut c = lock(&CTL);
    if let Some(k) = c.as_ref().filter(|k| k.alive.load(Ordering::SeqCst)) {
        return Ok(k.clone());
    }
    let (dir, spec) = lock(&SPEC).clone().ok_or(NO_EXTENSION)?;
    let path = dir.to_string_lossy().into_owned();
    let fill = |t: &str| t.replace("${extensionPath}", &path);
    let log = std::env::temp_dir().join("orkestri-docker-controller.log");
    let mut kept = ork_ext::keep(ork_ext::controller(&dir, &spec, &fill, &[])?, &log)?;
    let (stdin, stdout) = (kept.child.stdin.take().ok_or("no stdin")?, kept.child.stdout.take().ok_or("no stdout")?);
    let k = Arc::new(Ctl { _kept: Mutex::new(kept), stdin: Mutex::new(stdin), waiters: Waiters::default(), next: AtomicU64::new(1), alive: Arc::new(AtomicBool::new(true)) });
    let (waiters, alive) = (k.waiters.clone(), k.alive.clone());
    std::thread::Builder::new().name("orkestri-docker".into()).spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            let Ok(v) = serde_json::from_str::<Value>(&line.unwrap_or_default()) else { continue };
            if let Some(tx) = v["id"].as_u64().and_then(|id| lock(&waiters).remove(&id)) {
                let _ = tx.send(v);
            }
        }
        alive.store(false, Ordering::SeqCst);
        lock(&waiters).clear(); // whoever waits sees it gone
    }).map_err(|e| e.to_string())?;
    *c = Some(k.clone());
    Ok(k)
}

/// Op `op` of the controller, its text answer within `wait`. Blocks: call it on a thread.
fn ask(op: &str, args: &[String], wait: Duration) -> Result<String, String> {
    let k = controller()?;
    let id = k.next.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel();
    lock(&k.waiters).insert(id, tx);
    writeln!(lock(&k.stdin), "{}", json!({ "id": id, "op": op, "args": args })).map_err(|e| e.to_string())?;
    let answer = match rx.recv_timeout(wait) {
        Ok(v) if v["ok"] == true => Ok(v["text"].as_str().unwrap_or_default().to_owned()),
        Ok(v) => Err(v["error"].as_str().unwrap_or("refused").to_owned()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(format!("Docker did not answer {op} in {} s", wait.as_secs())),
        Err(_) => Err("the Docker extension's controller stopped".to_owned()),
    };
    lock(&k.waiters).remove(&id);
    answer
}

/// `orkestri code "<Docker card>" <op> [args]`.
pub fn agent(op: &str, args: &[String]) -> Result<String, String> {
    if lock(&SPEC).is_none() {
        return Err(NO_EXTENSION.into());
    }
    if !AGENT_OPS.contains(&op) {
        return Err(format!("{op}: not an op of the Docker card; it offers ps, logs <container> [lines], start|stop|restart <container>, exec <container> <command…>, images, stats"));
    }
    ask(op, args, Duration::from_secs(30))
}

// ---- what a card saw -----------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Containers,
    Images,
    Disk,
}

impl Tab {
    fn op(self) -> &'static str {
        match self {
            Tab::Containers => "containers",
            Tab::Images => "image-list",
            Tab::Disk => "df",
        }
    }
}

#[derive(Default, Clone)]
struct Seen {
    engine: Option<Result<Value, String>>,
    data: HashMap<&'static str, Result<Value, String>>,
    busy: bool,
    at: Option<Instant>,
    tab: Tab,
    folded: HashSet<String>,
    /// The containers whose logs are open, and what they read (None while reading).
    logs: HashMap<String, Option<Result<String, String>>>,
    /// What an action runs on now (`c:<name>`, `p:<project>`, `prune`, `desktop`).
    acting: HashSet<String>,
    /// The container a first press of remove asked about, and when.
    confirm: Option<(String, Instant)>,
    said: Option<(Result<String, String>, Instant)>,
}

static SEEN: Mutex<Option<HashMap<String, Seen>>> = Mutex::new(None);

fn seen<T>(node: &str, f: impl FnOnce(&mut Seen) -> T) -> T {
    f(lock(&SEEN).get_or_insert_with(HashMap::new).entry(node.to_owned()).or_default())
}

fn parse(text: Result<String, String>) -> Result<Value, String> {
    text.and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
}

/// Reads the engine, then (it running) the tab's data, on a thread.
fn refresh(ctx: &egui::Context, node: &str, tab: Tab) {
    seen(node, |s| s.busy = true);
    let (ctx, node) = (ctx.clone(), node.to_owned());
    std::thread::spawn(move || {
        let engine = parse(ask("engine", &[], Duration::from_secs(20)));
        let data = engine.as_ref().is_ok_and(|e| e["ok"] == true).then(|| parse(ask(tab.op(), &[], Duration::from_secs(70))));
        seen(&node, |s| {
            s.engine = Some(engine);
            if let Some(d) = data {
                s.data.insert(tab.op(), d);
            }
            (s.busy, s.at) = (false, Some(Instant::now()));
        });
        ctx.request_repaint();
    });
}

/// Runs action `op` on a thread (`key` marks what it runs on meanwhile); `done` (else the controller's answer) or its
/// error is shown, then Docker read again.
fn act(ctx: &egui::Context, node: &str, key: String, op: &'static str, args: Vec<String>, en: bool) {
    seen(node, |s| s.acting.insert(key.clone()));
    let (ctx, node) = (ctx.clone(), node.to_owned());
    let done = done_line(op, &args, en);
    std::thread::spawn(move || {
        let answer = ask(op, &args, Duration::from_secs(310)).map(|t| done.unwrap_or(t));
        seen(&node, |s| {
            s.acting.remove(&key);
            s.said = Some((answer, Instant::now()));
            s.at = None;
        });
        ctx.request_repaint();
    });
}

/// A container's last 200 lines, on a thread.
fn read_logs(ctx: &egui::Context, node: &str, name: &str) {
    seen(node, |s| s.logs.insert(name.to_owned(), None));
    let (ctx, node, name) = (ctx.clone(), node.to_owned(), name.to_owned());
    std::thread::spawn(move || {
        let text = ask("logs", &[name.clone(), "200".into()], Duration::from_secs(35));
        seen(&node, |s| {
            if s.logs.contains_key(&name) {
                s.logs.insert(name, Some(text));
            }
        });
        ctx.request_repaint();
    });
}

// ---- words ---------------------------------------------------------------------------------------------------------

/// A short duration: `5 min`, `3 h`, `2 d`.
fn ago(secs: i64, en: bool) -> String {
    match secs.max(0) {
        s if s < 60 => (if en { "under a minute" } else { "menos de 1 min" }).to_owned(),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86_400 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86_400),
    }
}

/// A container's state in a line: "Rodando há 3 h · saudável", "Parado há 10 min (código 137)".
fn state_line(c: &Value, en: bool) -> String {
    let w = |pt: &'static str, e: &'static str| if en { e } else { pt };
    let since = c["since"].as_i64().map(|s| ago(s, en));
    let exit = c["exit"].as_i64().unwrap_or(0);
    match c["state"].as_str().unwrap_or_default() {
        "running" => {
            let up = since.map_or_else(|| w("Rodando", "Running").to_owned(), |d| format!("{} {d}", w("Rodando há", "Up")));
            let health = match c["health"].as_str() {
                Some("healthy") => w(" · saudável", " · healthy"),
                Some("unhealthy") => w(" · com problema", " · unhealthy"),
                Some("starting") => w(" · verificando", " · checking"),
                _ => "",
            };
            up + health
        }
        "restarting" => format!("{} {exit})", w("Reiniciando (código", "Restarting (exit")),
        "paused" => w("Pausado", "Paused").to_owned(),
        "created" => w("Criado, nunca iniciado", "Created, never started").to_owned(),
        "removing" => w("Removendo", "Removing").to_owned(),
        _ => {
            let when = since.map(|d| if en { format!(" {d} ago") } else { format!(" há {d}") }).unwrap_or_default();
            format!("{}{when} ({} {exit})", w("Parado", "Stopped"), w("código", "exit"))
        }
    }
}

/// What a card's action says when it worked; None: the controller's own answer (prune's reclaimed space).
fn done_line(op: &str, args: &[String], en: bool) -> Option<String> {
    let did = |op: &str| match (op, en) {
        ("start", false) => "iniciado",
        ("stop", false) => "parado",
        ("restart", false) => "reiniciado",
        ("remove", false) => "removido",
        ("start", true) => "started",
        ("stop", true) => "stopped",
        ("restart", true) => "restarted",
        _ => "removed",
    };
    let first = args.first().cloned().unwrap_or_default();
    match op {
        "start" | "stop" | "restart" | "remove" => Some(format!("{first} {}", did(op))),
        "project" => Some(format!("{} {}: {}", if en { "Project" } else { "Projeto" }, args.get(1).cloned().unwrap_or_default(), did(&first))),
        "desktop" => Some((if en { "Starting Docker Desktop…" } else { "Iniciando o Docker Desktop…" }).to_owned()),
        _ => None,
    }
}

/// Docker's "2 weeks ago", in Portuguese when the app is ("há 2 semanas").
fn age(since: &str, en: bool) -> String {
    if en || !since.ends_with(" ago") {
        return since.to_owned();
    }
    let words = [("Less than a second", "menos de 1 segundo"), ("About a minute", "cerca de 1 minuto"), ("About an hour", "cerca de 1 hora"), ("An hour", "1 hora"),
        ("seconds", "segundos"), ("minutes", "minutos"), ("hours", "horas"), ("days", "dias"), ("weeks", "semanas"), ("months", "meses"), ("years", "anos"),
        ("second", "segundo"), ("minute", "minuto"), ("hour", "hora"), ("day", "dia"), ("week", "semana"), ("month", "mês"), ("year", "ano")];
    let mut t = since.trim_end_matches(" ago").to_owned();
    if let Some((e, p)) = words.iter().find(|(e, _)| t.contains(e)) {
        t = t.replacen(e, p, 1);
    }
    format!("há {t}")
}

fn running(c: &Value) -> bool {
    matches!(c["state"].as_str(), Some("running" | "restarting" | "paused"))
}

/// The containers by compose project, in their order (the controller sorts them by project).
fn groups(list: &[Value]) -> Vec<(String, Vec<&Value>)> {
    let mut out: Vec<(String, Vec<&Value>)> = vec![];
    for c in list {
        let p = c["project"].as_str().unwrap_or_default();
        match out.last_mut() {
            Some((last, items)) if last == p => items.push(c),
            _ => out.push((p.to_owned(), vec![c])),
        }
    }
    out
}

// ---- the card ------------------------------------------------------------------------------------------------------

/// What a press asks, done after the frame's drawing.
enum Press {
    Act(String, &'static str, Vec<String>),
    Logs(String),
    LogsAgain(String),
    Fold(String),
    Confirm(String),
}

/// A glyph button at `r`; pressed (and `on`).
fn icon(app: &mut App, ui: &Ui, id: Id, r: Rect, glyph: &str, tip: &str, ink: Color32, on: bool) -> bool {
    let t = app.theme;
    let hit = ui.interact(r, id, if on { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
    if on && hit.hovered() {
        draw::fill(ui, r, r.height() * 0.25, t.bg_hover);
    }
    let s = r.height() * 0.62;
    app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(s / 2.0), s, 2.0, if on { ink } else { ink.gamma_multiply(0.35) });
    on && hit.clicked()
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let en = app.texts.english;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let s = seen(&node, |s| s.clone());
    if !s.busy && s.at.is_none_or(|a| a.elapsed() >= EVERY) {
        refresh(ui.ctx(), &node, s.tab);
    }
    ui.ctx().request_repaint_after(EVERY);
    let id = |what: &str| Id::NULL.with(("ork-docker", node.as_str(), what.to_owned()));
    let mut presses: Vec<Press> = vec![];

    // The header: the name, the engine; refresh and close at the right.
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "box", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    let name = card.node["content"]["docker"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Docker");
    let nw = draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, name, sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(r.width() * 0.4));
    let (engine, ink) = match &s.engine {
        None => (pick(app, "lendo…", "reading…").to_owned(), t.fg_muted),
        Some(Ok(e)) if e["ok"] == true => (format!("Engine {}", e["version"].as_str().unwrap_or_default()), t.fg_muted),
        Some(_) => (pick(app, "não está rodando", "not running").to_owned(), t.destructive),
    };
    let ex = r.left() + 39.0 * z + nw;
    draw::fill(ui, Rect::from_center_size(Pos2::new(ex + 3.0 * z, mid), Vec2::splat(6.0 * z)), 3.0 * z, if ink == t.destructive { ink } else if s.engine.is_some() { t.success } else { t.fg_subtle });
    draw::text(ui, ex + 12.0 * z, mid - 8.0 * z, 16.0 * z, &engine, sans(11.5 * z, 400.0), ink, Align2::LEFT_TOP, Some(r.width() * 0.3));
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, &node);
    let again = Rect::from_min_size(Pos2::new(close.left() - 26.0 * z, close.top()), close.size());
    if icon(app, ui, id("refresh"), again, "rotate-cw", pick(app, "Atualizar", "Refresh"), if s.busy { t.accent } else { t.fg_muted }, !s.busy) {
        refresh(ui.ctx(), &node, s.tab);
    }

    // The tabs; at their right, the tab's own action or its count.
    let bar = Rect::from_min_size(Pos2::new(r.left(), r.top() + HEADER * z), Vec2::new(r.width(), TABS * z));
    let mut x = bar.left() + 10.0 * z;
    for (tab, label) in [(Tab::Containers, pick(app, "Contêineres", "Containers")), (Tab::Images, pick(app, "Imagens", "Images")), (Tab::Disk, pick(app, "Disco", "Disk"))] {
        let w = draw::width(ui, label, sans(12.0 * z, 600.0)) + 20.0 * z;
        let tr = Rect::from_min_size(Pos2::new(x, bar.top() + 4.0 * z), Vec2::new(w, TABS * z - 8.0 * z));
        let hit = ui.interact(tr, id(label), Sense::click());
        let on = s.tab == tab;
        if hit.hovered() && !on {
            draw::fill(ui, tr, 6.0 * z, t.bg_hover);
        }
        draw::text(ui, tr.center().x, tr.top() + 5.0 * z, 16.0 * z, label, sans(12.0 * z, 600.0), if on { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if on {
            ui.painter().hline(tr.x_range(), bar.bottom() - 1.5 * z, Stroke::new(2.0 * z, t.accent));
        }
        if hit.clicked() && !on {
            seen(&node, |s| (s.tab, s.at) = (tab, None));
        }
        x = tr.right() + 2.0 * z;
    }
    ui.painter().hline(r.x_range(), bar.bottom(), Stroke::new(z, t.border));
    let data = s.data.get(s.tab.op()).cloned();
    let right = bar.right() - 12.0 * z;
    match (s.tab, &data) {
        (Tab::Images, _) => {
            let label = pick(app, "Limpar imagens soltas", "Remove dangling images");
            let font = sans(11.0 * z, 500.0);
            let w = draw::width(ui, label, font) + 20.0 * z;
            let b = Rect::from_min_size(Pos2::new(right - w, bar.top() + 6.0 * z), Vec2::new(w, 22.0 * z));
            let on = !s.acting.contains("prune") && s.engine.as_ref().is_some_and(|e| e.as_ref().is_ok_and(|e| e["ok"] == true));
            if crate::ui::plain_button(ui, id("prune"), b, 6.0 * z, t.bg_elevated, Some(t.border_strong), label, font, t.fg, on).on_hover_text("docker image prune -f").clicked() {
                presses.push(Press::Act("prune".into(), "prune-images", vec![]));
            }
        }
        (Tab::Containers, Some(Ok(list))) => {
            let all = list.as_array().map_or(0, Vec::len);
            let up = list.as_array().into_iter().flatten().filter(|c| c["state"] == "running").count();
            let text = if en { format!("{all} containers · {up} running") } else { format!("{all} contêineres · {up} rodando") };
            draw::text(ui, right, bar.top() + 10.0 * z, 16.0 * z, &text, sans(11.0 * z, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
        }
        _ => {}
    }

    // The last action's answer, for 10 s, at the foot.
    let said = s.said.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(10));
    let foot = if said.is_some() { 26.0 * z } else { 0.0 };
    let body = Rect::from_min_max(Pos2::new(r.left(), bar.bottom()), Pos2::new(r.right(), r.bottom() - foot));
    if let Some((answer, _)) = said {
        let (text, ink) = match answer { Ok(t2) => (t2.lines().last().unwrap_or_default().to_owned(), t.fg_muted), Err(e) => (e.lines().next().unwrap_or_default().to_owned(), t.destructive) };
        ui.painter().hline(r.x_range(), body.bottom(), Stroke::new(z, t.border));
        draw::text(ui, r.left() + 14.0 * z, body.bottom() + 5.0 * z, 16.0 * z, &text, mono(11.0 * z), ink, Align2::LEFT_TOP, Some(r.width() - 28.0 * z));
        ui.ctx().request_repaint_after(Duration::from_secs(10));
    }

    let center = |ui: &Ui, dy: f32, text: &str, font: draw::Font, ink: Color32| {
        draw::text(ui, body.center().x, body.top() + dy, 18.0 * z, text, font, ink, Align2::CENTER_TOP, Some(body.width() - 28.0 * z));
    };
    match &s.engine {
        None => return center(ui, 40.0 * z, pick(app, "Lendo o Docker…", "Reading Docker…"), sans(12.0 * z, 400.0), t.fg_muted),
        Some(Err(e)) => return center(ui, 40.0 * z, e, sans(12.0 * z, 400.0), t.destructive),
        Some(Ok(e)) if e["ok"] != true => {
            center(ui, 40.0 * z, pick(app, "O Docker não está rodando.", "Docker is not running."), sans(13.0 * z, 600.0), t.fg);
            center(ui, 64.0 * z, e["error"].as_str().unwrap_or_default(), mono(10.5 * z), t.fg_muted);
            if e["desktop"] == true {
                let label = pick(app, "Iniciar o Docker Desktop", "Start Docker Desktop");
                let font = sans(11.0 * z, 500.0);
                let w = draw::width(ui, label, font) + 20.0 * z;
                let b = Rect::from_min_size(Pos2::new(body.center().x - w / 2.0, body.top() + 96.0 * z), Vec2::new(w, 23.0 * z));
                if crate::ui::plain_button(ui, id("desktop"), b, 6.0 * z, t.accent, None, label, font, Color32::WHITE, !s.acting.contains("desktop")).clicked() {
                    act(ui.ctx(), &node, "desktop".into(), "desktop", vec![], en);
                }
            }
            return;
        }
        _ => {}
    }
    let list = match data {
        None => return center(ui, 40.0 * z, pick(app, "Lendo…", "Reading…"), sans(12.0 * z, 400.0), t.fg_muted),
        Some(Err(e)) => return center(ui, 40.0 * z, &e, sans(12.0 * z, 400.0), t.destructive),
        Some(Ok(v)) => v.as_array().cloned().unwrap_or_default(),
    };

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt(("docker-body", &node, s.tab.op())).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let w = body.width();
        match s.tab {
            Tab::Containers => containers(app, ui, &s, &list, w, z, &id, &mut presses),
            Tab::Images => images(app, ui, &list, w, z),
            Tab::Disk => disk(app, ui, &list, w, z),
        }
    });

    for p in presses {
        match p {
            Press::Act(key, op, args) => act(ui.ctx(), &node, key, op, args, en),
            Press::Logs(name) => {
                if seen(&node, |s| s.logs.remove(&name).is_none()) {
                    read_logs(ui.ctx(), &node, &name);
                }
            }
            Press::LogsAgain(name) => read_logs(ui.ctx(), &node, &name),
            Press::Fold(p) => seen(&node, |s| {
                if !s.folded.remove(&p) {
                    s.folded.insert(p);
                }
            }),
            Press::Confirm(name) => seen(&node, |s| s.confirm = Some((name, Instant::now()))),
        }
    }
}

fn containers(app: &mut App, ui: &mut Ui, s: &Seen, list: &[Value], w: f32, z: f32, id: &dyn Fn(&str) -> Id, presses: &mut Vec<Press>) {
    let t = app.theme;
    let en = app.texts.english;
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 60.0 * z), Sense::hover());
        draw::text(ui, r.center().x, r.top() + 24.0 * z, 18.0 * z, pick(app, "Nenhum contêiner.", "No containers."), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
        return;
    }
    let confirm = s.confirm.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(4)).map(|(n, _)| n.as_str());
    for (project, items) in groups(list) {
        // The project's header: fold, its name and how many run; start, stop and restart all of it.
        let (row, hit) = ui.allocate_exact_size(Vec2::new(w, 32.0 * z), Sense::click());
        let folded = s.folded.contains(&project);
        if hit.hovered() {
            draw::fill(ui, row.shrink2(Vec2::new(4.0 * z, 1.0 * z)), 5.0 * z, t.bg_hover);
        }
        app.glyphs.paint(ui, if folded { "chevron-right" } else { "chevron-down" }, Pos2::new(row.left() + 10.0 * z, row.center().y - 6.5 * z), 13.0 * z, 2.0, t.fg_muted);
        let label = if project.is_empty() { pick(app, "Sem projeto", "No project") } else { project.as_str() };
        let lw = draw::text(ui, row.left() + 28.0 * z, row.top() + 8.0 * z, 16.0 * z, label, sans(12.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(w * 0.5));
        let up = items.iter().filter(|c| c["state"] == "running").count();
        let count = if en { format!("{up} / {} running", items.len()) } else { format!("{up} / {} rodando", items.len()) };
        draw::text(ui, row.left() + 36.0 * z + lw, row.top() + 9.0 * z, 16.0 * z, &count, sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        if hit.clicked() {
            presses.push(Press::Fold(project.clone()));
        }
        if !project.is_empty() {
            let key = format!("p:{project}");
            let on = !s.acting.contains(&key);
            let mut x = row.right() - 12.0 * z;
            for (op, glyph, pt, e) in [("restart", "rotate-cw", "Reiniciar o projeto", "Restart the project"), ("stop", "square", "Parar o projeto", "Stop the project"), ("start", "play", "Iniciar o projeto", "Start the project")] {
                let b = Rect::from_min_size(Pos2::new(x - 24.0 * z, row.top() + 5.0 * z), Vec2::splat(22.0 * z));
                if icon(app, ui, id(&format!("{key}/{op}")), b, glyph, pick(app, pt, e), t.fg_muted, on) {
                    presses.push(Press::Act(key.clone(), "project", vec![op.into(), project.clone()]));
                }
                x = b.left() - 2.0 * z;
            }
        }
        if folded {
            continue;
        }
        for c in items {
            let name = c["name"].as_str().unwrap_or_default().to_owned();
            let (row, _) = ui.allocate_exact_size(Vec2::new(w, 46.0 * z), Sense::hover());
            let key = format!("c:{name}");
            let on = !s.acting.contains(&key);
            let x0 = row.left() + 28.0 * z;
            let health = c["health"].as_str().unwrap_or_default();
            let dot = match c["state"].as_str().unwrap_or_default() {
                "running" if health == "unhealthy" => t.destructive,
                "running" if health == "starting" => t.warning,
                "running" => t.success,
                "restarting" | "paused" | "removing" => t.warning,
                _ if c["exit"].as_i64().unwrap_or(0) != 0 => t.destructive,
                _ => t.fg_subtle,
            };
            draw::fill(ui, Rect::from_center_size(Pos2::new(x0 - 10.0 * z, row.top() + 14.0 * z), Vec2::splat(8.0 * z)), 4.0 * z, dot);
            // The actions at the right, right to left: remove (a stopped one, pressed twice), logs, restart, start / stop.
            let mut x = row.right() - 12.0 * z;
            let mut button = |app: &mut App, glyph: &str, tip: &str, ink: Color32, on: bool| {
                let b = Rect::from_min_size(Pos2::new(x - 24.0 * z, row.top() + 3.0 * z), Vec2::splat(22.0 * z));
                x = b.left() - 2.0 * z;
                icon(app, ui, id(&format!("{key}/{glyph}")), b, glyph, tip, ink, on)
            };
            if !running(c) {
                let asked = confirm == Some(name.as_str());
                let tip = if asked { pick(app, "Clique de novo para remover", "Press again to remove") } else { pick(app, "Remover", "Remove") };
                if button(app, "trash-2", tip, if asked { t.destructive } else { t.fg_muted }, on) {
                    presses.push(if asked { Press::Act(key.clone(), "remove", vec![name.clone()]) } else { Press::Confirm(name.clone()) });
                }
            }
            let open = s.logs.contains_key(&name);
            if button(app, "file-text", pick(app, "Logs (últimas 200 linhas)", "Logs (last 200 lines)"), if open { t.accent } else { t.fg_muted }, true) {
                presses.push(Press::Logs(name.clone()));
            }
            if button(app, "rotate-cw", pick(app, "Reiniciar", "Restart"), t.fg_muted, on) {
                presses.push(Press::Act(key.clone(), "restart", vec![name.clone()]));
            }
            let (op, glyph, tip) = if running(c) { ("stop", "square", pick(app, "Parar", "Stop")) } else { ("start", "play", pick(app, "Iniciar", "Start")) };
            if button(app, glyph, tip, if op == "start" { t.success } else { t.fg_muted }, on) {
                presses.push(Press::Act(key.clone(), op, vec![name.clone()]));
            }
            let room = x - x0 - 8.0 * z;
            // First line: the name, its image; CPU and memory at the right of it.
            let usage = c["cpu"].as_str().filter(|u| !u.is_empty() && running(c)).map(|cpu| {
                let mem = c["mem"].as_str().unwrap_or_default().split(" / ").next().unwrap_or_default();
                format!("CPU {cpu} · {mem}")
            });
            let uw = usage.as_ref().map_or(0.0, |u| draw::width(ui, u, mono(10.5 * z)) + 10.0 * z).min(room * 0.4);
            if let Some(u) = &usage {
                draw::text(ui, x - 8.0 * z, row.top() + 7.0 * z, 16.0 * z, u, mono(10.5 * z), t.fg_muted, Align2::RIGHT_TOP, Some(uw));
            }
            let nw = draw::text(ui, x0, row.top() + 6.0 * z, 16.0 * z, &name, sans(12.5 * z, 600.0), t.fg, Align2::LEFT_TOP, Some((room - uw) * 0.6));
            draw::text(ui, x0 + nw + 8.0 * z, row.top() + 7.0 * z, 16.0 * z, c["image"].as_str().unwrap_or_default(), mono(10.5 * z), t.fg_muted, Align2::LEFT_TOP, Some((room - uw - nw - 8.0 * z).max(0.0)));
            // Second line: the state, then the ports (each opens http://localhost:<port>).
            let mut px = x0 + draw::text(ui, x0, row.top() + 25.0 * z, 16.0 * z, &state_line(c, en), sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(room * 0.6)) + 10.0 * z;
            for p in c["ports"].as_array().into_iter().flatten() {
                let host = p["host"].as_str().unwrap_or_default();
                let text = format!("{host}→{}", p["to"].as_str().unwrap_or_default());
                let pw = draw::width(ui, &text, mono(10.5 * z)) + 12.0 * z;
                if px + pw > x {
                    break;
                }
                let chip = Rect::from_min_size(Pos2::new(px, row.top() + 25.0 * z), Vec2::new(pw, 17.0 * z));
                let link = format!("http://localhost:{host}");
                let hit = ui.interact(chip, id(&format!("{key}/port/{text}")), Sense::click()).on_hover_text(&link);
                draw::fill(ui, chip, 8.0 * z, if hit.hovered() { t.accent.gamma_multiply(0.3) } else { t.accent.gamma_multiply(0.14) });
                ui.painter().text(chip.center(), Align2::CENTER_CENTER, &text, egui::FontId::monospace(10.5 * z), t.fg);
                if hit.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                }
                px = chip.right() + 6.0 * z;
            }
            // Its logs, open under it.
            if let Some(logs) = s.logs.get(&name) {
                let (r, _) = ui.allocate_exact_size(Vec2::new(w, 210.0 * z), Sense::hover());
                let view = Rect::from_min_max(Pos2::new(r.left() + 28.0 * z, r.top()), Pos2::new(r.right() - 12.0 * z, r.bottom() - 10.0 * z));
                draw::rounded(ui, view, 6.0 * z, t.fg.gamma_multiply(0.04), Stroke::new(z, t.border));
                let again = Rect::from_min_size(Pos2::new(view.right() - 26.0 * z, view.top() + 4.0 * z), Vec2::splat(22.0 * z));
                let (text, ink) = match logs {
                    None => (pick(app, "Lendo os logs…", "Reading the logs…").to_owned(), t.fg_muted),
                    Some(Ok(l)) if l.trim().is_empty() => (pick(app, "Sem logs.", "No logs.").to_owned(), t.fg_muted),
                    Some(Ok(l)) => (l.clone(), t.fg),
                    Some(Err(e)) => (e.clone(), t.destructive),
                };
                let inner = Rect::from_min_max(view.min + Vec2::new(10.0 * z, 6.0 * z), Pos2::new(again.left() - 4.0 * z, view.bottom() - 6.0 * z));
                let mut box_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                box_ui.set_clip_rect(inner.intersect(ui.clip_rect()));
                egui::ScrollArea::both().id_salt(("docker-logs", &key)).stick_to_bottom(true).auto_shrink([false, false]).show(&mut box_ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(text).font(egui::FontId::monospace(10.5 * z)).color(ink)).extend());
                });
                if icon(app, ui, id(&format!("{key}/logs-again")), again, "refresh-cw", pick(app, "Ler de novo", "Read again"), t.fg_muted, logs.is_some()) {
                    presses.push(Press::LogsAgain(name.clone()));
                }
            }
        }
    }
}

/// A table: a header row of `heads`, then one row per entry, each cell's text and font; the first column the widest.
fn table(app: &App, ui: &mut Ui, w: f32, z: f32, heads: &[&str], rows: Vec<Vec<(String, draw::Font)>>) {
    let t = app.theme;
    let cols = heads.len() as f32;
    let first = (w - 28.0 * z) * 0.4;
    let other = (w - 28.0 * z - first) / (cols - 1.0);
    let at = |i: usize| if i == 0 { 14.0 * z } else { 14.0 * z + first + other * (i - 1) as f32 };
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 30.0 * z), Sense::hover());
    for (i, h) in heads.iter().enumerate() {
        draw::text(ui, r.left() + at(i), r.top() + 10.0 * z, 16.0 * z, &h.to_uppercase(), sans(10.5 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, Some(if i == 0 { first } else { other } - 8.0 * z));
    }
    for row in rows {
        let (r, hit) = ui.allocate_exact_size(Vec2::new(w, 30.0 * z), Sense::hover());
        if hit.hovered() {
            draw::fill(ui, r.shrink2(Vec2::new(4.0 * z, 1.0 * z)), 5.0 * z, t.bg_hover);
        }
        for (i, (text, font)) in row.iter().enumerate() {
            draw::text(ui, r.left() + at(i), r.top() + 7.0 * z, 16.0 * z, text, *font, if i == 0 { t.fg } else { t.fg_muted }, Align2::LEFT_TOP, Some(if i == 0 { first } else { other } - 8.0 * z));
        }
    }
}

fn images(app: &mut App, ui: &mut Ui, list: &[Value], w: f32, z: f32) {
    let en = app.texts.english;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    // Newest first, then by name: docker's own order of images made at once changes from one read to the next.
    let mut list = list.to_vec();
    list.sort_by(|a, b| s(b, "CreatedAt").cmp(&s(a, "CreatedAt")).then_with(|| (s(a, "Repository"), s(a, "Tag")).cmp(&(s(b, "Repository"), s(b, "Tag")))));
    let rows = list.iter().map(|i| vec![(format!("{}:{}", s(i, "Repository"), s(i, "Tag")), sans(12.0 * z, 600.0)), (s(i, "ID").chars().take(12).collect(), mono(10.5 * z)),
        (s(i, "Size"), mono(10.5 * z)), (age(&s(i, "CreatedSince"), en), sans(11.0 * z, 400.0))]).collect();
    let heads = [pick(app, "Imagem", "Image"), "ID", pick(app, "Tamanho", "Size"), pick(app, "Criada", "Created")];
    table(app, ui, w, z, &heads, rows);
}

fn disk(app: &mut App, ui: &mut Ui, list: &[Value], w: f32, z: f32) {
    let en = app.texts.english;
    let s = |v: &Value, k: &str| v[k].as_str().map_or_else(|| v[k].to_string(), str::to_owned);
    let kind = |k: &str| match (k, en) {
        ("Images", false) => "Imagens".to_owned(),
        ("Containers", false) => "Contêineres".to_owned(),
        ("Local Volumes", false) => "Volumes locais".to_owned(),
        ("Build Cache", false) => "Cache de build".to_owned(),
        (k, _) => k.to_owned(),
    };
    let rows = list.iter().map(|d| vec![(kind(&s(d, "Type")), sans(12.0 * z, 600.0)), (s(d, "TotalCount"), mono(10.5 * z)), (s(d, "Active"), mono(10.5 * z)),
        (s(d, "Size"), mono(10.5 * z)), (s(d, "Reclaimable"), mono(10.5 * z))]).collect();
    let heads = [pick(app, "Tipo", "Type"), "Total", pick(app, "Ativos", "Active"), pick(app, "Tamanho", "Size"), pick(app, "Recuperável", "Reclaimable")];
    table(app, ui, w, z, &heads, rows);
}

#[cfg(test)]
mod tests {
    use super::*;

    // The controller's rows read as the card shows them: the state in words, grouped by project in their order.
    #[test]
    fn containers_read_as_words_and_groups() {
        let c = |v: Value| v;
        assert_eq!(state_line(&c(json!({ "state": "running", "health": "healthy", "since": 3 * 3600 })), false), "Rodando há 3 h · saudável");
        assert_eq!(state_line(&c(json!({ "state": "running", "health": "", "since": 30 })), true), "Up under a minute");
        assert_eq!(state_line(&c(json!({ "state": "exited", "exit": 137, "since": 600 })), false), "Parado há 10 min (código 137)");
        assert_eq!(state_line(&c(json!({ "state": "exited", "exit": 0, "since": null })), true), "Stopped (exit 0)");
        assert_eq!(state_line(&c(json!({ "state": "restarting", "exit": 1 })), false), "Reiniciando (código 1)");
        assert_eq!(ago(2 * 86_400 + 5, true), "2 d");
        let list = vec![json!({ "name": "a", "project": "" }), json!({ "name": "b", "project": "site" }), json!({ "name": "c", "project": "site" })];
        let g = groups(&list);
        assert_eq!(g.iter().map(|(p, i)| (p.as_str(), i.len())).collect::<Vec<_>>(), [("", 1), ("site", 2)]);
        assert!(running(&json!({ "state": "paused" })) && !running(&json!({ "state": "exited" })));
        assert_eq!(age("2 weeks ago", false), "há 2 semanas");
        assert_eq!(age("About an hour ago", false), "há cerca de 1 hora");
        assert_eq!(age("3 days ago", true), "3 days ago");
        assert_eq!(done_line("stop", &["web-1".into()], false).as_deref(), Some("web-1 parado"));
        assert_eq!(done_line("project", &["restart".into(), "site".into()], true).as_deref(), Some("Project site: restarted"));
        assert_eq!(done_line("prune-images", &[], false), None);
    }

    // An agent reaches only its ops, and none while the extension is off.
    #[test]
    fn agents_reach_their_ops_only_with_the_extension() {
        follow(None);
        assert_eq!(agent("ps", &[]).unwrap_err(), NO_EXTENSION);
        follow(Some((PathBuf::from("."), json!({ "kind": "docker" }))));
        assert!(agent("remove", &["web-1".into()]).unwrap_err().contains("it offers"));
        follow(None);
    }
}
