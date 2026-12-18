// Own (owner request 2026-11-19, BUGS #75): the Jupyter kernels behind the notebook cells (cards/notebook_cell.rs).
// The cells of one pipeline (ork_core::cells::chains) share one session: one kernel. Own (owner request 2026-11-19,
// BUGS #94): the kernel talk is the Jupyter extension's, its controller (`kernel.py`, jupyter_client on the Python it
// brings): Orkestri starts it once per session through `ork_ext::controller` + `keep` (no console window, its whole
// tree in a job object, so it ends with its session or with Orkestri in any way) and speaks JSON lines to it: `start`,
// `execute` (the kernel's messages come back as they come), `interrupt`, `stop`. No Jupyter server, no browser. Its
// cells deleted, the extension disabled or uninstalled, a restart or another Python chosen stop it (`follow`, `restart`,
// `choose`). Runs go on threads, one at a time per session; what a cell prints shows as it comes (`live`), and its
// outputs are kept in its card when it ends (`persist_with`, set by desktop_host.rs).
use ork_core::cells;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// What `cell run` answers when the cells have nothing to run on: the Jupyter extension is not there.
pub const NO_KERNEL: &str = "Jupyter is not ready: install or enable the Jupyter extension in the store (Loja)";
/// What a run waits on while the extension prepares its Python (its first install: download, then ipykernel).
const PREPARING: &str = "preparing";

// ---- the Python of the kernels ------------------------------------------------------------------------------------

/// Own (owner decision 2026-11-19, BUGS #86): the Pythons the kernels run on. The Jupyter extension (orkestri.jupyter)
/// brings its own, a portable CPython with ipykernel prepared when it is installed (extensions.rs: `preparing`, then
/// `prepared`), the default; a Python of the computer that already has ipykernel can be chosen instead in a cell's menu
/// (`choose`, kept in the extension's data folder as `python.txt`).
#[derive(Default)]
struct Pythons {
    private: Option<PathBuf>,
    data: Option<PathBuf>,
    preparing: bool,
    failed: Option<String>,
    /// Own (BUGS #94): the extension's controller of the cells: its folder and its `contributes.cards` entry.
    controller: Option<(PathBuf, Value)>,
}

fn pythons() -> MutexGuard<'static, Pythons> {
    static P: OnceLock<Mutex<Pythons>> = OnceLock::new();
    P.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The extension started preparing its Python; `data` is its own folder (where the choice is kept).
pub fn preparing(data: PathBuf) {
    let mut p = pythons();
    (p.preparing, p.data) = (true, Some(data));
}

/// The extension's preparation ended: the folder of its python.exe (`${appPath}`), or why it failed; `controller` is the
/// extension's folder and its card entry, whose `controller` the kernels are spoken to through.
pub fn prepared(result: Result<PathBuf, String>, controller: (PathBuf, Value)) {
    let mut p = pythons();
    p.preparing = false;
    p.controller = Some(controller);
    match result {
        Ok(dir) => (p.private, p.failed) = (Some(dir.join("python.exe")), None),
        Err(e) => p.failed = Some(e),
    }
}

/// Whether the extension is still preparing its Python (a run waits for it).
pub fn is_preparing() -> bool {
    pythons().preparing
}

/// The Pythons of the computer that already have ipykernel: each python.exe on PATH whose environment (its folder, or
/// the one over a venv's Scripts) holds `ipykernel_launcher.py`. The Store's python.exe stubs are not Pythons.
pub fn machine_pythons() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let exe = dir.join("python.exe");
        if !exe.is_file() || dir.to_string_lossy().contains("WindowsApps") || out.contains(&exe) {
            continue;
        }
        let prefix = if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Scripts")) { dir.parent().map_or(dir.clone(), Path::to_path_buf) } else { dir.clone() };
        if prefix.join("Lib\\site-packages\\ipykernel_launcher.py").is_file() {
            out.push(exe);
        }
    }
    out
}

/// The computer's Python chosen in a cell's menu, while it is still there.
fn chosen(data: Option<&Path>) -> Option<PathBuf> {
    let text = std::fs::read_to_string(data?.join("python.txt")).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| p.is_file())
}

/// The Python the next kernel starts on: the computer's one chosen in a cell's menu (false), else the extension's own
/// (true); else why there is none (`PREPARING` while the extension prepares it).
pub fn python() -> Result<(PathBuf, bool), String> {
    let p = pythons();
    if let Some(machine) = chosen(p.data.as_deref()) {
        return Ok((machine, false));
    }
    match (&p.private, p.preparing, &p.failed) {
        (Some(own), _, _) if own.is_file() => Ok((own.clone(), true)),
        (_, true, _) => Err(PREPARING.into()),
        (_, _, Some(why)) => Err(format!("the Jupyter extension could not prepare its Python: {why}")),
        _ => Err(NO_KERNEL.into()),
    }
}

/// Runs the kernels on the computer's `machine` Python (None: the extension's own): kept, and every kernel stops so the
/// next run starts on it.
pub fn choose(machine: Option<&Path>) {
    let data = pythons().data.clone();
    if let Some(data) = data {
        let file = data.join("python.txt");
        let _ = match machine {
            Some(m) => std::fs::create_dir_all(&data).and_then(|_| std::fs::write(&file, m.to_string_lossy().as_bytes())),
            None => std::fs::remove_file(&file),
        };
    }
    let mut a = all();
    for s in std::mem::take(&mut a.sessions) {
        stop(s);
    }
    repaint(&a);
}

// ---- a kernel, through the extension's controller -------------------------------------------------------------------

type Waiters = Arc<Mutex<HashMap<u64, mpsc::Sender<Value>>>>;

/// A pipeline's kernel: the extension's controller kept for it (its tree ends when this is dropped) and the lines it
/// answers, by request.
pub struct Kernel {
    kept: Mutex<ork_ext::Kept>,
    stdin: Mutex<std::process::ChildStdin>,
    waiters: Waiters,
    next: AtomicU64,
    alive: Arc<AtomicBool>,
    /// Its own folder (connection file, logs), removed with it.
    folder: PathBuf,
    pub name: String,
}

impl Drop for Kernel {
    fn drop(&mut self) {
        self.kept.lock().unwrap().end();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Kernel {
    /// Starts the controller and its kernel on `python` (None: the extension's own) in `cwd`, for the pipeline starting
    /// at `card`; waits until the kernel answers (60 s at most).
    fn start(python: Option<&Path>, cwd: &Path, card: &str) -> Result<Kernel, String> {
        let (data, app, controller) = {
            let p = pythons();
            (p.data.clone().unwrap_or_default(), p.private.as_ref().and_then(|x| x.parent()).map(Path::to_path_buf).unwrap_or_default(), p.controller.clone())
        };
        let (dir, spec) = controller.ok_or(NO_KERNEL)?;
        if spec.get("controller").is_none() {
            return Err("this version of the Jupyter extension has no kernel controller: update it in the store (Loja)".into());
        }
        let folder = std::env::temp_dir().join("orkestri-kernels").join(ork_core::random_uuid());
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let vars = [("${extensionPath}", text(&dir)), ("${dataPath}", text(&data)), ("${appPath}", text(&app))];
        let fill = |t: &str| vars.iter().fold(t.to_owned(), |t, (k, v)| t.replace(k, v));
        let env = [("ORKESTRI_CARD", card.to_owned()), ("ORKESTRI_INSTANCE", text(&folder)), ("ORKESTRI_FOLDER", text(cwd)), ("ORKESTRI_EXTENSION", text(&dir)),
            ("ORKESTRI_DATA", text(&data)), ("ORKESTRI_APP", text(&app))].map(|(k, v)| (k.to_owned(), v));
        let log = folder.join("controller.log");
        let mut kept = ork_ext::keep(ork_ext::controller(&dir, &spec, &fill, &env)?, &log)?;
        let (stdin, stdout) = (kept.child.stdin.take().ok_or("no stdin")?, kept.child.stdout.take().ok_or("no stdout")?);
        let mut kernel = Kernel { kept: Mutex::new(kept), stdin: Mutex::new(stdin), waiters: Waiters::default(), next: AtomicU64::new(1), alive: Arc::new(AtomicBool::new(true)), folder, name: String::new() };
        let (waiters, alive) = (kernel.waiters.clone(), kernel.alive.clone());
        std::thread::Builder::new().name("orkestri-kernel".into()).spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(v) = serde_json::from_str::<Value>(&line.unwrap_or_default()) else { continue };
                let to = v["id"].as_u64().and_then(|id| waiters.lock().unwrap().get(&id).cloned());
                if let Some(tx) = to {
                    let _ = tx.send(v);
                }
            }
            alive.store(false, Ordering::SeqCst);
            waiters.lock().unwrap().clear(); // whoever waits sees the kernel gone
        }).map_err(|e| e.to_string())?;
        let started = kernel.ask("start", &[json!(python.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default())], Duration::from_secs(75));
        let why = |e: String| match std::fs::read_to_string(&log).ok().map(|t| t.trim().lines().last().unwrap_or_default().to_owned()).filter(|l| !l.is_empty()) {
            Some(last) if e == "the kernel stopped" => last,
            _ => e,
        };
        kernel.name = started.map_err(why)?;
        Ok(kernel)
    }

    /// Sends `op` to the controller; its lines about it come on the receiver (events, then the answer).
    fn send(&self, op: &str, args: &[Value]) -> Result<(u64, mpsc::Receiver<Value>), String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        self.waiters.lock().unwrap().insert(id, tx);
        writeln!(self.stdin.lock().unwrap(), "{}", json!({ "id": id, "op": op, "args": args })).map_err(|e| e.to_string())?;
        Ok((id, rx))
    }

    /// `op`'s answer (its text), within `wait`.
    fn ask(&self, op: &str, args: &[Value], wait: Duration) -> Result<String, String> {
        let (id, rx) = self.send(op, args)?;
        let answer = (|| loop {
            match rx.recv_timeout(wait) {
                Ok(v) if v.get("event").is_some() => continue,
                Ok(v) if v["ok"] == true => return Ok(v["text"].as_str().unwrap_or_default().to_owned()),
                Ok(v) => return Err(v["error"].as_str().unwrap_or("refused").to_owned()),
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(format!("the kernel did not answer {op} in time")),
                Err(_) => return Err("the kernel stopped".to_owned()),
            }
        })();
        self.forget(id);
        answer
    }

    fn forget(&self, id: u64) {
        self.waiters.lock().unwrap().remove(&id);
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst) && self.kept.lock().unwrap().alive()
    }

    fn interrupt(&self) {
        let _ = self.send("interrupt", &[]).map(|(id, _)| self.forget(id));
    }

    /// Asks it to shut the kernel down, gives it a second, then ends its tree.
    fn stop(&self) {
        let _ = self.ask("stop", &[], Duration::from_secs(1));
        self.kept.lock().unwrap().end();
    }
}

// ---- sessions and runs ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Off,
    Starting,
    Ready(String),
    /// Why it did not start (`NO_KERNEL` when the extension is not there).
    Failed(String),
}

/// A cell while (and since) it ran in this process: what it printed so far, its execution count.
#[derive(Clone, Default)]
pub struct Live {
    pub outputs: Vec<Value>,
    pub count: Option<i64>,
    pub running: bool,
    pub queued: bool,
    /// When it began to run (BUGS #607: the arrow carries the run for one trip, then the cell shows it).
    pub since: Option<std::time::Instant>,
}

struct Session {
    workspace: String,
    floor: Value,
    cells: Vec<String>,
    kernel: Option<Arc<Kernel>>,
    status: Status,
    gate: Arc<Mutex<()>>,
}

#[derive(Default)]
struct All {
    sessions: Vec<Session>,
    live: HashMap<String, Live>,
    ctx: Option<eframe::egui::Context>,
}

fn all() -> MutexGuard<'static, All> {
    static ALL: OnceLock<Mutex<All>> = OnceLock::new();
    ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

type Persist = Box<dyn Fn(&str, &str, Value) + Send + Sync>;
static PERSIST: OnceLock<Persist> = OnceLock::new();

/// What keeps a cell's fields (`outputs`, `executionCount`) in its card: (workspace, card, fields).
pub fn persist_with(f: Persist) {
    let _ = PERSIST.set(f);
}

/// The window's context, to repaint it as outputs come.
pub fn set_ctx(ctx: &eframe::egui::Context) {
    let mut a = all();
    if a.ctx.is_none() {
        a.ctx = Some(ctx.clone());
    }
}

fn repaint(a: &All) {
    if let Some(ctx) = &a.ctx {
        ctx.request_repaint();
    }
}

pub fn live(id: &str) -> Option<Live> {
    // Own (BUGS #627): a cell of another computer runs there.
    if let Some(l) = crate::coop::cell(id) {
        return Some(l);
    }
    all().live.get(id).cloned()
}

/// The kernel of the pipeline `chain`: Off when it has none (or it stopped).
pub fn status(chain: &[String]) -> Status {
    let a = all();
    match a.sessions.iter().find(|s| s.cells.iter().any(|c| chain.contains(c))) {
        None => Status::Off,
        Some(s) => match (&s.status, &s.kernel) {
            (Status::Ready(_), Some(k)) if !k.alive() => Status::Off,
            (status, _) => status.clone(),
        },
    }
}

/// The folder a workspace's kernel starts in: its working folder (`~` is the profile's home, as for its terminals),
/// else the profile's home.
pub fn cwd_of(workspace: &Value) -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let folder = workspace["workingDirectory"].as_str().map(|f| f.strip_prefix('~').map_or(f.to_owned(), |rest| format!("{home}{rest}")));
    folder.map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(|| PathBuf::from(home))
}

/// The run of cells `ids` (in that order) of pipeline `chain` of workspace `w` (either shape), their code as `code_of`
/// gives it.
pub fn run_of(w: &Value, chain: Vec<String>, ids: &[String], code_of: impl Fn(&str, &Value) -> String) -> Run {
    let names = cells::names(w);
    let nodes = w["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let cells = ids.iter().filter_map(|id| {
        let f = nodes.iter().find(|n| n["id"] == id.as_str()).and_then(cells::fields)?;
        Some((id.clone(), code_of(id, f), names.iter().find(|(c, _)| c == id).map(|(_, n)| n.clone()).unwrap_or_default()))
    }).collect();
    Run { workspace: w["id"].as_str().unwrap_or_default().to_owned(), floor: w["activeFloorId"].clone(), cwd: cwd_of(w), chain, cells }
}

/// A run: the cells to run in order (id, code, name) of pipeline `chain` of `workspace` (its floor when it was asked,
/// the folder its kernel starts in).
pub struct Run {
    pub workspace: String,
    pub floor: Value,
    pub cwd: PathBuf,
    pub chain: Vec<String>,
    pub cells: Vec<(String, String, String)>,
}

/// Runs the cells on their pipeline's kernel (started if needed), on a thread; the answer is their outputs as text
/// (`cell run`), or why nothing ran.
pub fn run(r: Run) -> mpsc::Receiver<Result<String, String>> {
    // Own (BUGS #627): never here what another computer's notebook holds: it is asked to run it (its code was kept first).
    if let Some((host, first)) = crate::coop::of(&r.workspace).zip(r.cells.first()) {
        host.act(&r.workspace, &first.0, json!({ "run": r.cells.iter().map(|c| c.0.as_str()).collect::<Vec<_>>() }));
        return mpsc::channel().1;
    }
    {
        let mut a = all();
        for (id, _, _) in &r.cells {
            a.live.entry(id.clone()).or_default().queued = true;
        }
        repaint(&a);
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("orkestri-cell-run".into()).spawn(move || {
        let ids: Vec<String> = r.cells.iter().map(|c| c.0.clone()).collect();
        let out = run_now(r);
        let mut a = all();
        for id in ids {
            if let Some(l) = a.live.get_mut(&id) {
                l.queued = false;
                l.running = false;
            }
        }
        repaint(&a);
        drop(a);
        let _ = tx.send(out);
    }).ok();
    rx
}

/// The session of `chain` in `workspace`: the first one holding any of its cells (others holding some are stopped: the
/// pipeline now has one kernel), else a new one.
fn session_for<'a>(a: &'a mut All, workspace: &str, floor: &Value, chain: &[String]) -> &'a mut Session {
    let mut holding = a.sessions.iter().enumerate().filter(|(_, s)| s.workspace == workspace && s.cells.iter().any(|c| chain.contains(c))).map(|(i, _)| i);
    let first = holding.next();
    let others: Vec<usize> = holding.collect();
    for i in others.into_iter().rev() {
        stop(a.sessions.remove(i));
    }
    let i = first.unwrap_or_else(|| {
        a.sessions.push(Session { workspace: workspace.to_owned(), floor: floor.clone(), cells: vec![], kernel: None, status: Status::Off, gate: Arc::default() });
        a.sessions.len() - 1
    });
    let s = &mut a.sessions[i];
    s.cells = chain.to_vec();
    s.floor = floor.clone();
    s
}

fn stop(s: Session) {
    if let Some(k) = s.kernel {
        std::thread::spawn(move || k.stop());
    }
}

fn run_now(r: Run) -> Result<String, String> {
    let gate = session_for(&mut all(), &r.workspace, &r.floor, &r.chain).gate.clone();
    let _one_at_a_time = gate.lock().unwrap_or_else(|e| e.into_inner());
    let kernel = kernel_of(&r, &gate)?;
    let texts = run_cells(&r, &kernel);
    if kernel.alive() {
        save(&kernel, &r.chain);
    }
    Ok(texts)
}

fn run_cells(r: &Run, kernel: &Kernel) -> String {
    let mut texts = vec![];
    for (id, code, name) in &r.cells {
        {
            let mut a = all();
            let l = a.live.entry(id.clone()).or_default();
            *l = Live { running: true, since: Some(std::time::Instant::now()), ..Default::default() };
            repaint(&a);
        }
        let (outputs, count, ok) = execute(kernel, id, code);
        if let Some(p) = PERSIST.get() {
            p(&r.workspace, id, json!({ "outputs": cells::kept(&outputs), "executionCount": count }));
        }
        let text = cells::outputs_text(&outputs, Some((&std::env::temp_dir().join("orkestri-shots"), id)));
        let text = if text.is_empty() { "(no output)".to_owned() } else { cells::clip(&text, 4000) };
        texts.push(if r.cells.len() > 1 { format!("cell {} [{}]:\n{text}", json!(name), count.map_or(" ".into(), |n| n.to_string())) } else { text });
        if !ok {
            if r.cells.len() > 1 {
                texts.push(format!("stopped at {}", json!(name)));
            }
            break;
        }
    }
    texts.join("\n")
}

// ---- the variables kept between runs of Orkestri -------------------------------------------------------------------

// Own (owner request 2026-12-17, BUGS #619: "os resultados do jupyter notebook tbm precisam ficar salvos, sem perder, os já
// processados" / "orkestri salva, mas nao pra sempre se vc fechar apaga junto pra n acumular lixo"): after every run a
// pipeline's kernel pickles its variables to `<the extension's data>/variables/<first cell>.pkl`; a kernel started for the
// pipeline loads them back. What cannot be pickled (modules, connections, functions and classes of the cells, which
// load only by name) is left out: their cells run again. The file goes when the kernel is restarted or the cells are
// deleted. ponytail: a run cut by a quit keeps what the previous run saved; files of cells deleted while no kernel ran
// stay (a sweep on start would need every floor's nodes).

/// The files of a pipeline's variables: one per cell id, the first cell's written.
fn variables_files(chain: &[String]) -> Vec<PathBuf> {
    let Some(data) = pythons().data.clone() else { return vec![] };
    chain.iter().filter(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')).map(|c| data.join("variables").join(format!("{c}.pkl"))).collect()
}

/// Runs Python `body` (a function of `path`) on the kernel without a trace: no output, no execution count used.
fn quietly(kernel: &Kernel, body: &str, path: &Path) -> Result<(), String> {
    let code = format!("def _ork(path):\n    ip = get_ipython()\n    ip.execution_count -= 1\n{body}\ntry:\n    _ork({})\nfinally:\n    del _ork\n", json!(path.to_string_lossy()));
    match kernel.ask("execute", &[json!(code)], Duration::from_secs(600))?.as_str() {
        "ok" => Ok(()),
        other => Err(other.to_owned()),
    }
}

const SAVE: &str = "    import os, pickle, types
    kept = {}
    for k, v in list(ip.user_ns.items()):
        if k.startswith('_') or k in ip.user_ns_hidden or isinstance(v, types.ModuleType):
            continue
        try:
            kept[k] = pickle.dumps(v, protocol=pickle.HIGHEST_PROTOCOL)
        except Exception:
            pass
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + '.tmp', 'wb') as f:
        pickle.dump(kept, f, protocol=pickle.HIGHEST_PROTOCOL)
    os.replace(path + '.tmp', path)";

const LOAD: &str = "    import pickle
    with open(path, 'rb') as f:
        kept = pickle.load(f)
    for k, b in kept.items():
        try:
            ip.user_ns[k] = pickle.loads(b)
        except Exception:
            pass";

/// The pipeline's variables kept, in its first cell's file (the others' go: the first cell may have changed).
fn save(kernel: &Kernel, chain: &[String]) {
    let files = variables_files(chain);
    let Some(first) = files.first() else { return };
    match quietly(kernel, SAVE, first) {
        Ok(()) => files.iter().skip(1).for_each(|f| { let _ = std::fs::remove_file(f); }),
        Err(e) => eprintln!("notebook variables not kept: {e}"),
    }
}

/// The variables kept for the pipeline, loaded into its new kernel.
fn restore(kernel: &Kernel, chain: &[String]) {
    if let Some(file) = variables_files(chain).into_iter().find(|f| f.is_file()) && let Err(e) = quietly(kernel, LOAD, &file) {
        eprintln!("notebook variables not restored: {e}");
    }
}

/// Some cells of a pipeline deleted: its kept variables go with the last of them, and move to the new first cell's file
/// while cells remain.
fn keep_variables_after(deleted: &[String], kept: &[String]) {
    if kept.is_empty() {
        return forget_variables(deleted);
    }
    let held = variables_files(deleted).into_iter().find(|f| f.is_file());
    if let (Some(held), Some(first)) = (held, variables_files(&kept[..1]).first()) && !first.is_file() {
        let _ = std::fs::rename(held, first);
    }
}

/// The variables kept for these cells, gone.
fn forget_variables(cells: &[String]) {
    for f in variables_files(cells) {
        let _ = std::fs::remove_file(f);
    }
}

/// What completes the code: the kernel's matches and the chars `start..end` of the code they replace.
pub type Completion = Result<(Vec<String>, usize, usize), String>;

/// Own (owner request 2026-12-17, BUGS #601: "autocomplete"): what the kernel of pipeline `chain` of `w` offers to
/// complete `code` at char `cursor` (IPython's completer, with the variables the cells made), asked on a thread; the
/// kernel is started when the pipeline has none. An extension without the `complete` op answers an error.
pub fn complete(w: &Value, chain: Vec<String>, code: String, cursor: usize) -> mpsc::Receiver<Completion> {
    if crate::coop::remote(w).is_some() {
        return mpsc::channel().1; // its kernel is on the other computer
    }
    let r = run_of(w, chain, &[], |_, _| String::new());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let got = (|| {
            let gate = session_for(&mut all(), &r.workspace, &r.floor, &r.chain).gate.clone();
            let alive = all().sessions.iter().find(|s| Arc::ptr_eq(&s.gate, &gate)).and_then(|s| s.kernel.clone()).filter(|k| k.alive());
            let kernel = match alive {
                Some(k) => k,
                None => {
                    let _one_at_a_time = gate.lock().unwrap_or_else(|e| e.into_inner());
                    kernel_of(&r, &gate)?
                }
            };
            let v: Value = serde_json::from_str(&kernel.ask("complete", &[json!(code), json!(cursor)], Duration::from_secs(3))?).map_err(|e| e.to_string())?;
            let at = |k: &str| v[k].as_u64().map_or(cursor, |n| n as usize);
            Ok((v["matches"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(), at("start"), at("end")))
        })();
        let _ = tx.send(got);
        repaint(&all());
    });
    rx
}

/// The pipeline's kernel (its session is the one of `gate`), started if it has none (or it stopped).
fn kernel_of(r: &Run, gate: &Arc<Mutex<()>>) -> Result<Arc<Kernel>, String> {
    {
        let mut a = all();
        let s = session_for(&mut a, &r.workspace, &r.floor, &r.chain);
        if let Some(k) = s.kernel.clone().filter(|k| k.alive()) {
            return Ok(k);
        }
        s.kernel = None;
        s.status = Status::Starting;
        repaint(&a);
    }
    // Own (BUGS #86): the extension's Python, waited for while it is prepared (its first install: a few minutes).
    let deadline = Instant::now() + Duration::from_secs(20 * 60);
    let python = loop {
        match python() {
            Err(e) if e == PREPARING && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(300)),
            Err(e) if e == PREPARING => break Err("the Jupyter extension is still preparing its Python".to_owned()),
            other => break other,
        }
    };
    let first = r.chain.first().cloned().unwrap_or_default();
    let started = python.and_then(|(exe, own)| Kernel::start((!own).then_some(exe.as_path()), &r.cwd, &first).map(Arc::new));
    let mut a = all();
    let held = a.sessions.iter_mut().find(|s| Arc::ptr_eq(&s.gate, gate));
    match (started, held) {
        (Ok(k), Some(s)) => {
            restore(&k, &r.chain);
            s.status = Status::Ready(k.name.clone());
            s.kernel = Some(k.clone());
            repaint(&a);
            Ok(k)
        }
        // The session went while the kernel started (its cells deleted, the module off): the kernel goes too.
        (Ok(k), None) => {
            std::thread::spawn(move || k.stop());
            Err("the cells' kernel was stopped".into())
        }
        (Err(e), held) => {
            if let Some(s) = held {
                s.status = Status::Failed(e.clone());
            }
            repaint(&a);
            Err(if e == NO_KERNEL { e } else { format!("The kernel did not start: {e}") })
        }
    }
}

/// The data of a result or a display kept: its text and its PNG picture.
fn data_of(content: &Value) -> Value {
    Value::Object(content["data"].as_object().into_iter().flatten().filter(|(k, _)| matches!(k.as_str(), "text/plain" | "image/png")).map(|(k, v)| (k.clone(), json!(cells::joined(v)))).collect())
}

/// Characters of one stream a running cell shows (and keeps) at most.
const STREAM_MAX: usize = 100_000;

/// The outputs of `msg` added to `outputs` (nbformat's shapes); false when it was an error.
fn take(outputs: &mut Vec<Value>, kind: &str, c: &Value) -> bool {
    match kind {
        "stream" => {
            let name = c["name"].as_str().unwrap_or("stdout");
            let text = cells::joined(&c["text"]);
            match outputs.last_mut().filter(|o| o["output_type"] == "stream" && o["name"] == name) {
                Some(last) => {
                    let mut all = last["text"].as_str().unwrap_or("").to_owned();
                    if all.len() < STREAM_MAX {
                        all.push_str(&text);
                        last["text"] = json!(all);
                    }
                }
                None => outputs.push(json!({ "output_type": "stream", "name": name, "text": text })),
            }
        }
        "execute_result" => outputs.push(json!({ "output_type": kind, "execution_count": c["execution_count"], "data": data_of(c), "metadata": {} })),
        "display_data" => outputs.push(json!({ "output_type": kind, "data": data_of(c), "metadata": {} })),
        "clear_output" => outputs.clear(),
        "error" => {
            outputs.push(json!({ "output_type": "error", "ename": c["ename"], "evalue": c["evalue"], "traceback": c["traceback"] }));
            return false;
        }
        _ => {}
    }
    true
}

/// Runs `code` as cell `id` and waits for the kernel to be done with it (the controller's answer): its outputs,
/// execution count, and whether it ran without an error.
fn execute(kernel: &Kernel, id: &str, code: &str) -> (Vec<Value>, Option<i64>, bool) {
    let (mut outputs, mut count, mut ok) = (vec![], None, true);
    let died = |outputs: &mut Vec<Value>, why: &str| outputs.push(json!({ "output_type": "error", "ename": "KernelDied", "evalue": why, "traceback": [] }));
    let Ok((msg, rx)) = kernel.send("execute", &[json!(code)]) else {
        died(&mut outputs, "the kernel stopped while running this cell");
        return (outputs, count, false);
    };
    loop {
        let Ok(line) = rx.recv() else {
            died(&mut outputs, "the kernel stopped while running this cell");
            ok = false;
            break;
        };
        let (kind, content) = (line["event"]["msg_type"].as_str().unwrap_or_default(), &line["event"]["content"]);
        match kind {
            "" if line["ok"] == true => {
                count = count.or(line["count"].as_i64());
                ok &= line["text"] == "ok";
                break;
            }
            "" => {
                died(&mut outputs, line["error"].as_str().unwrap_or("the kernel stopped while running this cell"));
                ok = false;
                break;
            }
            "execute_input" => count = content["execution_count"].as_i64(),
            kind => ok &= take(&mut outputs, kind, content),
        }
        let mut a = all();
        let l = a.live.entry(id.to_owned()).or_default();
        (l.outputs, l.count) = (outputs.clone(), count);
        repaint(&a);
    }
    kernel.forget(msg);
    let mut a = all();
    let l = a.live.entry(id.to_owned()).or_default();
    (l.outputs, l.count, l.running) = (outputs.clone(), count, false);
    (outputs, count, ok)
}

/// Own (BUGS #627): `what` asked of the computer the notebook `chain` is on, when it is not this one.
fn act_there(chain: &[String], what: &str) -> bool {
    let Some((host, (id, card))) = chain.first().and_then(|c| Some((crate::coop::of(c)?, crate::coop::place(c)?))) else { return false };
    host.act(&id, &card, json!({ what: true }));
    true
}

/// Interrupts what the pipeline's kernel runs (KeyboardInterrupt in the cell).
pub fn interrupt(chain: &[String]) {
    if act_there(chain, "interrupt") {
        return;
    }
    let k = all().sessions.iter().find(|s| s.cells.iter().any(|c| chain.contains(c))).and_then(|s| s.kernel.clone());
    if let Some(k) = k {
        k.interrupt();
    }
}

/// Stops the pipeline's kernel: the next run starts a new one (its variables are gone, the kept ones too).
pub fn restart(chain: &[String]) {
    if act_there(chain, "restart") {
        return;
    }
    let mut a = all();
    if let Some(s) = a.sessions.iter_mut().find(|s| s.cells.iter().any(|c| chain.contains(c))) {
        s.status = Status::Off;
        if let Some(k) = s.kernel.take() {
            std::thread::spawn(move || k.stop());
        }
        forget_variables(&s.cells);
    }
    repaint(&a);
}

static ON: AtomicBool = AtomicBool::new(false);

/// Whether the cells exist now (an installed, enabled extension unlocks them): `orkestri cell` refuses otherwise.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Once a frame (modules::follow): every kernel stops when the cells are off (the Jupyter extension gone, BUGS #86); a session stops when its cells are gone
/// from its workspace (deleted; a floor not shown is not looked at), or its workspace is.
pub fn follow(on: bool, workspaces: &[Value]) {
    ON.store(on, Ordering::Relaxed);
    let mut a = all();
    if a.sessions.is_empty() {
        return;
    }
    let mut gone = vec![];
    for (i, s) in a.sessions.iter_mut().enumerate() {
        let Some(w) = workspaces.iter().find(|w| w["id"] == s.workspace.as_str()) else {
            gone.push(i);
            continue;
        };
        if !on {
            gone.push(i);
        } else if w["activeFloorId"] == s.floor {
            let nodes = w["nodes"].as_array().map_or(&[][..], Vec::as_slice);
            let (kept, deleted): (Vec<String>, Vec<String>) = std::mem::take(&mut s.cells).into_iter().partition(|c| nodes.iter().any(|n| n["id"] == c.as_str()));
            if !deleted.is_empty() {
                keep_variables_after(&deleted, &kept);
            }
            s.cells = kept;
            if s.cells.is_empty() {
                gone.push(i);
            }
        }
    }
    for i in gone.into_iter().rev() {
        stop(a.sessions.remove(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_gather_as_nbformat_streams_join_and_an_error_says_so() {
        let mut out = vec![];
        assert!(take(&mut out, "stream", &json!({ "name": "stdout", "text": "a\n" })));
        assert!(take(&mut out, "stream", &json!({ "name": "stdout", "text": "b\n" })));
        assert!(take(&mut out, "stream", &json!({ "name": "stderr", "text": "w\n" })));
        assert!(take(&mut out, "execute_result", &json!({ "execution_count": 4, "data": { "text/plain": "42", "text/html": "<b>42</b>" } })));
        assert!(take(&mut out, "display_data", &json!({ "data": { "image/png": "iVBOR", "text/plain": "<Figure>" } })));
        assert!(!take(&mut out, "error", &json!({ "ename": "E", "evalue": "v", "traceback": ["t"] })));
        assert_eq!(out, [json!({ "output_type": "stream", "name": "stdout", "text": "a\nb\n" }), json!({ "output_type": "stream", "name": "stderr", "text": "w\n" }),
            json!({ "output_type": "execute_result", "execution_count": 4, "data": { "text/plain": "42" }, "metadata": {} }),
            json!({ "output_type": "display_data", "data": { "image/png": "iVBOR", "text/plain": "<Figure>" }, "metadata": {} }),
            json!({ "output_type": "error", "ename": "E", "evalue": "v", "traceback": ["t"] })]);
        take(&mut out, "clear_output", &json!({}));
        assert!(out.is_empty());
    }

    /// With a real kernel, through the Jupyter extension's controller (extensions-samples/orkestri.jupyter/kernel.py):
    /// ORK_TEST_KERNEL=<folder of a python.exe with ipykernel and jupyter_client> (the extension's `python/`, a venv).
    #[test]
    fn a_real_kernel_runs_cells_keeps_variables_interrupts_and_ends_with_its_tree() {
        let Ok(scripts) = std::env::var("ORK_TEST_KERNEL") else { return };
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions-samples/orkestri.jupyter");
        let manifest: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("orkestri-extension.json")).unwrap()).unwrap();
        let data = std::env::temp_dir().join(format!("ork-kernel-data-{}", ork_core::random_uuid()));
        preparing(data.clone());
        prepared(Ok(PathBuf::from(&scripts)), (dir, manifest["contributes"]["cards"][0].clone()));
        let k = Kernel::start(None, &std::env::temp_dir(), "t").unwrap();
        assert_eq!(k.name, "Python (Jupyter)");
        let (out, count, ok) = execute(&k, "t1", "x = 6\nprint('hi')\nx * 7");
        assert!(ok && count == Some(1), "{out:?}");
        assert_eq!(cells::outputs_text(&out, None), "hi\n42");
        let (out, _, ok) = execute(&k, "t2", "1 / 0");
        assert!(!ok && out[0]["ename"] == "ZeroDivisionError", "{out:?}");
        let (out, _, ok) = execute(&k, "t3", "x + 1");
        assert!(ok && cells::outputs_text(&out, None) == "7", "variables stay: {out:?}");
        let k = Arc::new(k);
        let k2 = k.clone();
        let interrupter = std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); k2.interrupt(); });
        let started = Instant::now();
        // Python code stops at once; a `time.sleep` only when it returns (interrupt_main on Windows, as in Jupyter).
        let (out, _, ok) = execute(&k, "t4", "import time\nend = time.time() + 30\nwhile time.time() < end: pass");
        interrupter.join().unwrap();
        assert!(!ok && out[0]["ename"] == "KeyboardInterrupt" && started.elapsed() < Duration::from_secs(15), "{out:?}");
        let png = "import base64\nfrom IPython.display import Image, display\ndisplay(Image(data=base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==')))";
        let (out, _, ok) = execute(&k, "t5", png);
        assert!(ok && out[0]["data"]["image/png"].as_str().is_some_and(|p| p.starts_with("iVBOR")), "{out:?}");
        // Own (BUGS #619): the variables kept for the next kernel of the pipeline, without a trace in this one.
        let chain = vec!["c1".to_owned(), "c2".to_owned()];
        let (_, _, ok) = execute(&k, "t6", "import os\nRESULTS = {'a': [1, 2]}\ndef f(): pass");
        assert!(ok);
        save(&k, &chain);
        let (_, count, _) = execute(&k, "t7", "RESULTS['a']");
        assert_eq!(count, Some(7), "saving used no execution count");
        let k2 = Kernel::start(None, &std::env::temp_dir(), "t").unwrap();
        restore(&k2, &chain);
        let (out, count, ok) = execute(&k2, "t8", "print(RESULTS, 'os' in dir(), 'f' in dir())");
        assert!(ok && count == Some(1) && cells::outputs_text(&out, None) == "{'a': [1, 2]} False False", "{out:?} {count:?}");
        keep_variables_after(&["c1".to_owned()], &["c2".to_owned()]);
        assert!(variables_files(&chain)[1].is_file(), "moved to the new first cell");
        keep_variables_after(&["c2".to_owned()], &[]);
        assert!(variables_files(&chain).iter().all(|f| !f.exists()), "gone with the last cell");
        k2.stop();
        let pid = k.kept.lock().unwrap().child.id();
        k.stop();
        let end = Instant::now() + Duration::from_secs(5);
        while k.alive() && Instant::now() < end { std::thread::sleep(Duration::from_millis(50)); }
        assert!(!k.alive(), "kernel {pid} ended");
        let _ = std::fs::remove_dir_all(data);
    }
}
