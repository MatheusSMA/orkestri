//! Stand-ins for the tests: a recording pseudo-terminal and a process table. The stores (ork-store, on a data root in
//! the temp folder that outlives a run) and the core's session-resume rules (ork-core) are the real ones.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ork_proc::{Identity, Process, Provider, Root, Snapshot};
use ork_store::Workspaces;
use serde_json::{Value, json};

use crate::manager::{Pty, Sink, Spawn, SpawnFn};
use crate::service::{Host, TerminalResume};
use crate::Error;

/// The core's session-resume rules (ork-core resume.rs), in the shapes the tests use.
pub mod core_resume {
    pub use ork_core::resume::{harvest, policy};
    pub fn merge(original: &str, harvested: &str) -> Option<String> {
        ork_core::resume::merge(original, harvested)["command"].as_str().map(String::from)
    }
}

/// A stand-in pseudo-terminal: records what is typed, the size and the closes; reports through its sink.
pub struct Fake {
    pub pid: u32,
    pub spec: Spawn,
    pub sink: Sink,
    pub written: Mutex<Vec<String>>,
    pub size: Mutex<Option<(u16, u16)>>,
    pub killed: AtomicUsize,
    pub on_write: Box<dyn Fn(&Fake, &str) + Send + Sync>,
    pub on_kill: Mutex<Box<dyn FnMut() + Send>>,
}
impl Fake {
    pub fn data(&self, data: &str) { self.sink.data(data); }
    pub fn exit(&self, code: Option<i64>) { self.sink.exit(code); }
    pub fn written(&self) -> Vec<String> { self.written.lock().unwrap().clone() }
}
impl Pty for Fake {
    fn write(&self, data: &str) { self.written.lock().unwrap().push(data.into()); (self.on_write)(self, data); }
    fn resize(&self, cols: u16, rows: u16) { *self.size.lock().unwrap() = Some((cols, rows)); }
    fn kill(&self) { self.killed.fetch_add(1, Ordering::SeqCst); (self.on_kill.lock().unwrap())(); }
}

/// A spawn that makes `Fake`s; `make(spec)` gives (pid, on_write, on_kill) and all are kept in the returned list.
#[allow(clippy::type_complexity)]
pub fn fake_spawn(make: impl Fn(&Spawn) -> (u32, Box<dyn Fn(&Fake, &str) + Send + Sync>, Box<dyn FnMut() + Send>) + Send + Sync + 'static) -> (SpawnFn, Arc<Mutex<Vec<Arc<Fake>>>>) {
    let spawned: Arc<Mutex<Vec<Arc<Fake>>>> = Arc::default();
    let list = spawned.clone();
    let spawn: SpawnFn = Box::new(move |spec, sink| {
        let (pid, on_write, on_kill) = make(spec);
        let fake = Arc::new(Fake { pid, spec: spec.clone(), sink, written: Mutex::default(), size: Mutex::default(), killed: AtomicUsize::new(0), on_write, on_kill: Mutex::new(on_kill) });
        list.lock().unwrap().push(fake.clone());
        Ok((pid, fake as Arc<dyn Pty>))
    });
    (spawn, spawned)
}

/// A process table answering as the helper does, from closures.
pub struct Table {
    pub snapshot: Box<dyn Fn(&[u32]) -> Result<Snapshot, String> + Send + Sync>,
    pub terminate: Box<dyn Fn(&Identity, &Root) -> bool + Send + Sync>,
}
impl Provider for Table {
    fn snapshot(&self, roots: &[u32]) -> Result<Snapshot, String> { (self.snapshot)(roots) }
    fn terminate(&self, identity: &Identity, root: &Root) -> bool { (self.terminate)(identity, root) }
}
pub fn process(pid: u32, ppid: u32, exe: &str) -> Process { Process { pid, ppid, creation_time: "1".into(), exe: exe.into(), memory_bytes: 1 } }

/// The data root as it stays on disk between runs (one workspace), and the preference a run reads.
pub struct Disk { pub root: PathBuf, pub workspace: String, pub resume_on: bool }
impl Drop for Disk {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); }
}
pub fn node(id: &str, fields: Value) -> Value {
    let mut terminal = json!({ "id": id, "name": id });
    terminal.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    json!({ "id": id, "zIndex": 1, "content": { "terminal": { "_0": terminal } } })
}
fn open(root: &Path) -> Workspaces {
    let mut opened = ork_store::open_root(&root.to_string_lossy(), ork_store::preference_defaults::preference_defaults()).unwrap();
    let ws = Workspaces::open(&opened).unwrap();
    opened.release(); // runs of a test overlap on purpose (a crash is a run that never quit)
    ws
}
/// A data root with one workspace holding these terminal cards, closed cleanly.
pub fn disk(cards: Vec<(&str, Value)>) -> Arc<Mutex<Disk>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!("ork-pty-disk-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&root);
    let mut ws = open(&root);
    let created = ws.create(&json!({ "name": "w", "icon": "x", "color": "c", "workingDirectory": "", "locationType": "local" })).unwrap();
    let id = created["workspace"]["id"].as_str().unwrap().to_string();
    let nodes: Vec<Value> = cards.into_iter().map(|(id, f)| node(id, f)).collect();
    ws.mutate_raw(&id, created["generation"].as_str().unwrap(), |d| { d["nodes"] = json!(nodes); Ok(()) }).unwrap();
    ws.mark_clean_shutdown().unwrap();
    Arc::new(Mutex::new(Disk { root, workspace: id, resume_on: true }))
}

// The stores' clock and id closures are not declared Send; the defaults used here (iso_now, uuid) are plain functions.
struct Stores(Workspaces);
unsafe impl Send for Stores {}
impl std::ops::Deref for Stores { type Target = Workspaces; fn deref(&self) -> &Workspaces { &self.0 } }
impl std::ops::DerefMut for Stores { fn deref_mut(&mut self) -> &mut Workspaces { &mut self.0 } }

/// One run of the app on a disk: the stores of this run, the core and the events.
pub struct Run {
    pub disk: Arc<Mutex<Disk>>,
    ws: Mutex<Stores>,
    pub core_state: Mutex<String>,
    pub merges: Mutex<Vec<(String, String)>>,
    pub asked: Mutex<Vec<(String, Value)>>,
    pub events: Mutex<Vec<(String, Value)>>,
    pub policy: Mutex<Value>,
    /// Core request kinds that fail, with the message.
    pub failing: Mutex<HashMap<String, String>>,
    pub answer: Mutex<Value>,
    /// The terminal cards as they were stored each time a merge was asked.
    pub during_merge: Mutex<Vec<Vec<Value>>>,
    /// The folder of every terminal's role (the real host's cwd_of answers it too).
    pub role: Mutex<Option<String>>,
    /// The frames sent to the core.
    pub sent: Mutex<Vec<(String, Value)>>,
    /// What `agent_unused` and `session_ending` answer.
    pub unused: Mutex<bool>,
    pub ending: Mutex<bool>,
}
fn error(e: ork_store::StoreError) -> Error { Error { code: e.code.clone(), message: e.to_string() } }
impl Run {
    pub fn open(disk: &Arc<Mutex<Disk>>, core_state: &str) -> Arc<Run> {
        let ws = open(&disk.lock().unwrap().root);
        Arc::new(Run { disk: disk.clone(), ws: Mutex::new(Stores(ws)), core_state: Mutex::new(core_state.into()), merges: Mutex::default(), asked: Mutex::default(), events: Mutex::default(),
            policy: Mutex::new(core_resume::policy()), failing: Mutex::default(), answer: Mutex::new(Value::Null), during_merge: Mutex::default(), role: Mutex::default(), sent: Mutex::default(), unused: Mutex::default(), ending: Mutex::default() })
    }
    /// Own (BUGS #138): the workspace runs in a WSL distribution (`wslConfig`).
    pub fn set_wsl(&self, config: Value) {
        let id = self.workspace_id();
        let mut ws = self.ws.lock().unwrap();
        let generation = ws.get(&id).unwrap()["generation"].as_str().unwrap().to_string();
        ws.mutate_raw(&id, &generation, |d| { d["wslConfig"] = config; Ok(()) }).unwrap();
    }
    pub fn mark_clean_shutdown(&self) { self.ws.lock().unwrap().mark_clean_shutdown().unwrap(); }
    pub fn workspace_id(&self) -> String { self.disk.lock().unwrap().workspace.clone() }
    fn nodes(&self) -> Vec<Value> {
        let id = self.workspace_id();
        self.ws.lock().unwrap().get(&id).unwrap()["workspace"]["nodes"].as_array().cloned().unwrap_or_default()
    }
    /// The stored fields of a terminal card.
    pub fn stored(&self, id: &str) -> Value {
        self.nodes().into_iter().find(|n| n["id"] == json!(id)).map(|n| n["content"]["terminal"]["_0"].clone()).unwrap()
    }
}

impl Host for Run {
    fn core_state(&self) -> String { self.core_state.lock().unwrap().clone() }
    fn core_address(&self) -> Option<String> { (self.core_state() == "ready").then(|| r"\\.\pipe\orkestri-0000test".into()) }
    fn core_send(&self, kind: &str, payload: Value) -> Result<(), String> { self.sent.lock().unwrap().push((kind.into(), payload)); Ok(()) }
    fn core_request(&self, kind: &str, payload: Value) -> Result<Value, Error> {
        self.asked.lock().unwrap().push((kind.into(), payload.clone()));
        if kind == "sessionResume.merge" {
            self.during_merge.lock().unwrap().push(self.nodes());
            self.merges.lock().unwrap().push((payload["original"].as_str().unwrap().into(), payload["harvested"].as_str().unwrap().into()));
        }
        if let Some(message) = self.failing.lock().unwrap().get(kind) { return Err(Error { code: "core".into(), message: message.clone() }); }
        // The core answers only while it is ready, as over its frames.
        if kind.starts_with("sessionResume.") && self.core_state() != "ready" { return Err(Error { code: "not-ready".into(), message: format!("Orkestri core: not-ready ({kind})") }); }
        Ok(match kind {
            "sessionResume.policy" => self.policy.lock().unwrap().clone(),
            "sessionResume.harvest" => core_resume::harvest(&payload),
            "sessionResume.merge" => ork_core::resume::merge(payload["original"].as_str().unwrap(), payload["harvested"].as_str().unwrap()),
            _ => self.answer.lock().unwrap().clone(),
        })
    }
    fn preferences(&self) -> Value { json!({ "resumeSessionsOnRelaunch": self.disk.lock().unwrap().resume_on }) }
    fn workspaces(&self) -> Vec<Value> { self.ws.lock().unwrap().list().unwrap() }
    fn workspace(&self, id: &str) -> Result<Value, Error> { self.ws.lock().unwrap().get(id).map_err(error) }
    fn note_terminal_launch(&self, terminal_id: &str) -> bool { self.ws.lock().unwrap().note_terminal_launch(terminal_id) }
    fn terminal_resume(&self, ws: &str, id: &str) -> Result<TerminalResume, Error> {
        let v = self.ws.lock().unwrap().terminal_resume(ws, id).map_err(error)?;
        Ok(TerminalResume { command: v["command"].as_str().map(String::from), running: v["running"].as_str().map(String::from), unresolved: v["unresolved"] == json!(true) })
    }
    fn consume_terminal_resume_command(&self, ws: &str, id: &str) -> Result<Option<String>, Error> { self.ws.lock().unwrap().consume_terminal_resume_command(ws, id).map_err(error) }
    fn crash_resume_command(&self, ws: &str, id: &str, first: bool) -> Result<Option<String>, Error> { self.ws.lock().unwrap().crash_resume_command(ws, id, first).map_err(error) }
    fn set_terminal_running_resume_command(&self, ws: &str, id: &str, running: Option<&str>) -> Result<(), Error> { self.ws.lock().unwrap().set_terminal_running_resume_command(ws, id, running).map_err(error) }
    fn set_terminal_resume_command(&self, ws: &str, id: &str, command: Option<&str>) -> Result<bool, Error> { self.ws.lock().unwrap().set_terminal_resume_command(ws, id, command).map_err(error) }
    fn set_terminal_resume_unresolved(&self, ws: &str, id: &str, unresolved: bool) -> Result<bool, Error> { self.ws.lock().unwrap().set_terminal_resume_unresolved(ws, id, unresolved).map_err(error) }
    fn cwd_of(&self, _ws: &str, _terminal: &Value) -> Option<String> { self.role.lock().unwrap().clone() }
    fn role_dir(&self, _ws: &str, _terminal: &Value) -> Option<String> { self.role.lock().unwrap().clone() }
    fn emit(&self, event: &str, payload: Value) { self.events.lock().unwrap().push((event.into(), payload)); }
    fn log(&self, _line: &str) {}
    fn agent_unused(&self, _program: &str, _pids: &[u32]) -> bool { *self.unused.lock().unwrap() }
    fn session_ending(&self) -> bool { *self.ending.lock().unwrap() }
}
