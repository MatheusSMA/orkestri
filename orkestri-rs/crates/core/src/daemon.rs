//! The core in-process (daemon.cjs `serve` + entry.cjs wiring). The host link that was NDJSON over stdio is
//! `Core::send(frame)` in and an mpsc `Receiver<Value>` of frames out, same shapes. The CLI pipe
//! `\\.\pipe\orkestri-<token>` keeps its wire: one NDJSON request per connection, one reply, then end.
use crate::interagent::Broker;
use crate::memory_limit::{MemoryLimit, Provider};
use crate::router::LocalCore;
use crate::usage::Usage;
use crate::{Emit, pipe};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAX_FRAME: usize = 1024 * 1024;
const QUERY_TIMEOUT: Duration = Duration::from_secs(10);
// The host types a message once its target takes input; a terminal still starting (shell, then its agent) is waited for
// up to the host's own limit (facade READY_LIMIT), so this query may take that long.
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(100);
// A portal action may wait for a page to load (portal `wait`, `navigate`).
const PORTAL_TIMEOUT: Duration = Duration::from_secs(40);
// Own (BUGS #75): `orkestri cell run` waits for a cell (or a pipeline) to finish.
const CELL_TIMEOUT: Duration = Duration::from_secs(300);
const IDLE_BEFORE_REQUEST: Duration = Duration::from_secs(10);
const IDLE_AFTER_REQUEST: Duration = Duration::from_secs(310);
// Own (owner request 2026-11-18): agents read this in `orkestri capabilities`; the JS named the old product there.
const IMPLEMENTATION: &str = "orkestri-local";

/// The environment the core reads (`ORKESTRI_DATA_DIR`, `ORKESTRI_PROFILE`, `USERPROFILE`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
pub type Env = HashMap<String, String>;

struct Inner {
    router: Mutex<LocalCore>,
    broker: Arc<Broker>,
    queries: Mutex<HashMap<String, Sender<Result<Value, String>>>>,
    next_query: AtomicU64,
    out: Arc<Mutex<Option<Sender<Value>>>>,
    data_dir: PathBuf,
    address: String,
    stopping: AtomicBool,
    exit: Mutex<Option<i32>>,
    usage: Arc<Usage>,
    memory: Arc<MemoryLimit>,
    status_stop: Mutex<Option<Sender<()>>>,
    accept: Mutex<Option<std::thread::JoinHandle<()>>>,
    live: AtomicUsize,
}

/// A running core. Cloning shares it.
#[derive(Clone)]
pub struct Core(Arc<Inner>);

fn valid_token(token: &str) -> bool { (8..=64).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_hexdigit()) }

impl Core {
    /// Starts the core: binds the pipe, then emits `ready` and `licenseState`. `provider` gives the memory limit its
    /// process facts (ork-proc); without one every memory route fails closed.
    pub fn serve(token: &str, env: &Env, provider: Option<Provider>) -> Result<(Core, Receiver<Value>), String> {
        if !valid_token(token) { return Err("Invalid serve token".into()); }
        let data_dir = env.get("ORKESTRI_DATA_DIR").map(PathBuf::from).filter(|d| d.is_absolute()).ok_or("ORKESTRI_DATA_DIR must be absolute")?;
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        let out: Arc<Mutex<Option<Sender<Value>>>> = Arc::new(Mutex::new(Some(tx)));
        let o = out.clone();
        let emit: Emit = Arc::new(move |frame| { if let Some(tx) = o.lock().unwrap_or_else(|e| e.into_inner()).as_ref() { let _ = tx.send(frame); } });
        let home = env.get("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        let codex_home = env.get("CODEX_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".codex"));
        let claude_dir = env.get("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".claude"));
        let antigravity = home.join(".gemini").join("antigravity-cli").join("orkestri-usage.json");
        let usage = Usage::new(codex_home, claude_dir.join("orkestri-usage.json"), antigravity, emit.clone(), Arc::new(crate::now_ms), Duration::from_secs(60));
        usage.set_probe(Some(Arc::new(crate::usage::codex_rate_limits)));
        // Own (BUGS #100): Claude Code's login may be kept apart from its settings (the person's own, shared by the app).
        let store = env.get("CLAUDE_SECURESTORAGE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
        usage.set_claude_probe(Some(Arc::new(move |dir: &Path| crate::usage::claude_usage(store.as_deref().unwrap_or(dir)))));
        let memory = MemoryLimit::new(provider, emit.clone(), Arc::new(crate::now_ms), Duration::from_secs(5));
        let router = LocalCore::new(Some(data_dir.clone()), Some(usage.clone()), Some(memory.clone()));
        let address = crate::pipe::address_of(&token);
        let core = Core(Arc::new_cyclic(|me: &std::sync::Weak<Inner>| {
            let (q, r) = (me.clone(), me.clone());
            let query = Arc::new(move |method: &str, params: Value| q.upgrade().map_or(Err("Core stopped".into()), |i| Core(i).query(method, params)));
            let registry = Arc::new(move || r.upgrade().map_or(json!({ "workspaces": [] }), |i| i.router.lock().unwrap_or_else(|e| e.into_inner()).registry.clone()));
            Inner { router: Mutex::new(router), broker: Broker::new(query, emit.clone(), registry, Duration::from_secs(300)), queries: Mutex::default(), next_query: AtomicU64::new(0),
                out, data_dir, address: address.clone(), stopping: AtomicBool::new(false), exit: Mutex::new(None), usage, memory, status_stop: Mutex::new(None), accept: Mutex::new(None), live: AtomicUsize::new(0) }
        }));
        let listener = match pipe::Listener::bind(&address) {
            Ok(l) => l,
            Err(_) => { eprintln!("Orkestri pipe startup failed"); core.stop(1); return Err("Orkestri pipe startup failed".into()); }
        };
        let accept = core.clone();
        *core.0.accept.lock().unwrap() = Some(std::thread::spawn(move || accept.accept_loop(listener)));
        let (stop_tx, stop_rx) = channel::<()>();
        *core.0.status_stop.lock().unwrap() = Some(stop_tx);
        let status = core.clone();
        std::thread::spawn(move || while stop_rx.recv_timeout(Duration::from_secs(1)).is_err_and(|e| e == std::sync::mpsc::RecvTimeoutError::Timeout) { status.write_status(); });
        core.0.router.lock().unwrap().listening = true;
        core.emit(json!({ "type": "ready", "payload": { "envVarName": "ORKESTRI_PIPE", "address": address } }));
        core.emit(LocalCore::local_capabilities());
        // Own skills go under <ORKESTRI_PROFILE>/home only. A refusal is reported and never stops the core.
        if let Err(e) = crate::skills::sync(env.get("ORKESTRI_PROFILE").map(Path::new), env.get("USERPROFILE").map(Path::new), None) { eprintln!("Orkestri skills not installed: {e}"); }
        Ok((core, rx))
    }

    pub fn address(&self) -> &str { &self.0.address }
    /// The exit code the JS process would have had, once stopped (0 EOF/stop, 1 startup, 2 unreadable frame).
    pub fn exit_code(&self) -> Option<i32> { *self.0.exit.lock().unwrap_or_else(|e| e.into_inner()) }
    fn emit(&self, frame: Value) { if let Some(tx) = self.0.out.lock().unwrap_or_else(|e| e.into_inner()).as_ref() { let _ = tx.send(frame); } }

    /// One frame from the host (what was one stdin line). A frame the core cannot read stops it with code 2.
    pub fn send(&self, frame: Value) -> Result<(), String> {
        if self.0.stopping.load(Ordering::SeqCst) { return Err("Core stopped".into()); }
        if frame["type"] == "queryResult" {
            let Some(pending) = frame["id"].as_str().and_then(|id| self.0.queries.lock().unwrap().remove(id)) else { return Ok(()) };
            let _ = pending.send(if frame["payload"]["ok"] == true { Ok(frame["payload"].get("result").cloned().unwrap_or(Value::Null)) } else { Err("Application refused the query".into()) });
            return Ok(());
        }
        let replies = self.0.router.lock().unwrap_or_else(|e| e.into_inner()).handle(&frame);
        match replies {
            Ok(replies) => { for r in replies { self.emit(r); } Ok(()) }
            Err(e) => { eprintln!("Orkestri invalid input frame"); self.stop(2); Err(e) }
        }
    }

    fn query(&self, method: &str, params: Value) -> Result<Value, String> {
        let id = format!("mpq-{}", self.0.next_query.fetch_add(1, Ordering::SeqCst) + 1);
        let (tx, rx) = channel();
        self.0.queries.lock().unwrap().insert(id.clone(), tx);
        // Own (BUGS #669): a recruit may wait for the person to say yes.
        let limit = match method { "deliverPrompt" => DELIVERY_TIMEOUT, "portalOp" | "see" | "codeOp" | "drawOp" => PORTAL_TIMEOUT, "cellOp" => CELL_TIMEOUT, "httpRoute" if params["path"] == "/team/recruit" => CELL_TIMEOUT, _ => QUERY_TIMEOUT };
        self.emit(json!({ "type": "query", "id": id, "payload": { "method": method, "params": params } }));
        match rx.recv_timeout(limit) {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => { self.0.queries.lock().unwrap().remove(&id); Err("Application query timed out".into()) }
            Err(_) => Err("Core stopped".into()),
        }
    }

    fn capabilities(&self) -> Value {
        let r = self.0.router.lock().unwrap_or_else(|e| e.into_inner());
        json!({ "implementation": IMPLEMENTATION, "upstreamFallback": false, "requests": r.requests, "unsupported": r.unsupported, "receivers": self.0.broker.receivers() })
    }
    fn write_status(&self) {
        let status = {
            let r = self.0.router.lock().unwrap_or_else(|e| e.into_inner());
            json!({ "implementation": IMPLEMENTATION, "pid": std::process::id(), "upstreamFallback": false, "requests": r.requests, "unsupported": r.unsupported,
                "receivers": self.0.broker.receivers(), "pendingMessages": self.0.broker.pending() })
        };
        let _ = std::fs::write(self.0.data_dir.join("orkestri-core-status.json"), serde_json::to_string_pretty(&status).unwrap());
    }

    /// Stops once: settles every message as cancelled, rejects host queries, writes the status, drops the pipe.
    pub fn stop(&self, code: i32) {
        if self.0.stopping.swap(true, Ordering::SeqCst) { return; }
        self.0.broker.close();
        self.0.queries.lock().unwrap().clear(); // waiting queries see "Core stopped"
        self.0.status_stop.lock().unwrap().take();
        self.0.usage.stop();
        self.0.memory.stop();
        self.write_status();
        *self.0.exit.lock().unwrap() = Some(code);
        // Wake the accept loop so it sees `stopping` and releases the address.
        let woke = std::fs::OpenOptions::new().read(true).write(true).open(&self.0.address).is_ok();
        // The address is free again once the listener and every connection are closed (a restart binds it anew).
        if let Some(accept) = self.0.accept.lock().unwrap().take().filter(|_| woke) { let _ = accept.join(); }
        let end = Instant::now() + Duration::from_secs(1);
        while self.0.live.load(Ordering::SeqCst) > 0 && Instant::now() < end { std::thread::sleep(Duration::from_millis(5)); }
        self.0.out.lock().unwrap().take();
    }

    fn accept_loop(&self, mut listener: pipe::Listener) {
        while let Ok(conn) = listener.accept() {
            if self.0.stopping.load(Ordering::SeqCst) { return; }
            let me = self.clone();
            self.0.live.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || { me.connection(conn); me.0.live.fetch_sub(1, Ordering::SeqCst); });
        }
    }

    // One connection: a single request frame, then one reply and the end. Polls so it can watch the deadlines,
    // a second frame and a client that leaves (which cancels its `receive`).
    fn connection(&self, conn: pipe::Conn) {
        let (mut pending, mut started_at, mut task) = (Vec::<u8>::new(), None::<Instant>, None::<(Receiver<Value>, Value)>);
        let opened = Instant::now();
        let mut buf = vec![0u8; 65536];
        loop {
            if self.0.stopping.load(Ordering::SeqCst) { break; }
            let deadline = started_at.map_or(opened + IDLE_BEFORE_REQUEST, |s| s + IDLE_AFTER_REQUEST);
            if Instant::now() >= deadline { break; }
            if let Some((rx, _)) = &task {
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(reply) => { if !self.0.stopping.load(Ordering::SeqCst) { let _ = conn.write_all(format!("{reply}\n").as_bytes()); } return; }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            }
            let available = match conn.available() { Ok(n) => n, Err(_) => break };
            if available == 0 { if task.is_none() { std::thread::sleep(Duration::from_millis(5)); } continue; }
            let n = match conn.read(&mut buf[..(available as usize).min(65536)]) { Ok(n) => n, Err(_) => break };
            pending.extend_from_slice(&buf[..n]);
            let mut destroy = false;
            while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                if end > MAX_FRAME { destroy = true; break; }
                let line: Vec<u8> = pending.drain(..=end).collect();
                if line.len() == 1 { continue; }
                let Ok(request) = serde_json::from_slice::<Value>(&line[..line.len() - 1]) else { destroy = true; break };
                if task.is_some() { destroy = true; break; }
                started_at = Some(Instant::now());
                task = Some((self.run(request.clone()), request));
            }
            if destroy || pending.len() > MAX_FRAME { break; }
        }
        // The connection closes without a reply; a waiting `receive` of this terminal is cancelled.
        if let Some((_, request)) = task && request["method"] == "receive" { self.0.broker.cancel_receive(request["fromTerminalId"].as_str()); }
    }
    fn run(&self, request: Value) -> Receiver<Value> {
        let (tx, rx) = channel();
        let me = self.clone();
        std::thread::spawn(move || {
            let result = if request["method"] == "capabilities" { Ok(me.capabilities()) } else { me.0.broker.handle(&request) };
            let _ = tx.send(match result { Ok(r) => json!({ "ok": true, "result": r }), Err(e) => json!({ "ok": false, "error": e }) });
        });
        rx
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn env(dir: &Path) -> Env { HashMap::from([("ORKESTRI_DATA_DIR".to_string(), dir.to_string_lossy().into_owned())]) }
    pub fn token() -> String { crate::hex(&crate::random_bytes(4)) }
    pub fn next(rx: &Receiver<Value>, pred: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        loop { let f = rx.recv_timeout(end - Instant::now()).expect("frame"); if pred(&f) { return f; } }
    }

    // transport.test.cjs (first case), in-process: a live request is answered, the pipe answers capabilities,
    // and stopping ends the event stream.
    #[test]
    fn live_request_and_pipe_capabilities() {
        let dir = crate::temp_dir("orkestri-wire-");
        let (core, rx) = Core::serve(&token(), &env(&dir), None).unwrap();
        let ready = next(&rx, |f| f["type"] == "ready");
        assert_eq!(ready["payload"]["envVarName"], "ORKESTRI_PIPE");
        assert_eq!(next(&rx, |_| true)["type"], "licenseState");
        core.send(json!({ "type": "sessionResume.policy", "id": "live", "payload": {} })).unwrap();
        assert_eq!(next(&rx, |f| f["id"] == "live")["payload"]["result"]["tailWindow"], 40);
        let address = ready["payload"]["address"].as_str().unwrap().to_string();
        let mut pipe = pipe::connect(&address, Instant::now() + Duration::from_secs(5)).unwrap();
        use std::io::{Read, Write};
        pipe.write_all(b"{\"method\":\"capabilities\"}\n").unwrap();
        let mut reply = String::new();
        let _ = pipe.read_to_string(&mut reply);
        assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["result"]["upstreamFallback"], false);
        core.stop(0);
        assert_eq!(core.exit_code(), Some(0));
        while rx.recv_timeout(Duration::from_secs(5)).is_ok() {}
        let status: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("orkestri-core-status.json")).unwrap()).unwrap();
        assert_eq!(status["implementation"], "orkestri-local");
        assert!(Core::serve("nothex!", &env(&dir), None).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    // skills.test.cjs (entry --serve): the core installs the skills into the profile home and serves them.
    #[test]
    fn serve_installs_the_skills_into_the_profile_home() {
        let profile = crate::temp_dir("orkestri-skills-");
        let home = profile.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let mut env = env(&profile.join("elsewhere").join("data")); // data moved away from the profile
        env.insert("ORKESTRI_PROFILE".into(), profile.to_string_lossy().into_owned());
        env.insert("USERPROFILE".into(), home.to_string_lossy().into_owned());
        let (core, rx) = Core::serve(&token(), &env, None).unwrap();
        core.send(json!({ "type": "skillContent", "id": "skill0", "payload": { "name": "orkestri-manager" } })).unwrap();
        assert_eq!(next(&rx, |f| f["id"] == "skill0")["payload"]["result"]["name"], "orkestri-manager");
        for base in crate::skills::BASES {
            assert_eq!(std::fs::read_to_string(home.join(base).join("orkestri").join("SKILL.md")).unwrap(), crate::skills::skills("orkestri").unwrap()[0].1);
        }
        core.stop(0);
        let _ = std::fs::remove_dir_all(profile);
    }

    // The CLI end to end over the real pipe: list goes through a host query answered on the frame stream.
    #[test]
    fn cli_round_trip_through_a_host_query() {
        let dir = crate::temp_dir("orkestri-cli-");
        let (core, rx) = Core::serve(&token(), &env(&dir), None).unwrap();
        let address = next(&rx, |f| f["type"] == "ready")["payload"]["address"].as_str().unwrap().to_string();
        let a = "00000000-0000-4000-8000-000000000001";
        core.send(json!({ "type": "registryUpdate", "payload": { "workspaces": [{ "id": "w", "terminals": [{ "id": a, "name": "Me" }] }], "notes": [], "portals": [] } })).unwrap();
        let host = core.clone();
        std::thread::spawn(move || while let Ok(f) = rx.recv() {
            if f["type"] == "query" { host.send(json!({ "type": "queryResult", "id": f["id"], "payload": { "ok": true, "result": { "outcome": "ok", "self": { "name": "Me" }, "terminals": [], "notes": [] } } })).unwrap(); }
        });
        let env = move |k: &str| match k { "ORKESTRI_PIPE" => Some(address.clone()), "ORKESTRI_TERMINAL_ID" => Some(a.to_string()), _ => None };
        assert_eq!(crate::cli::run(&["list".into()], &env), 0);
        assert_eq!(crate::cli::run(&["check".into(), "Nobody".into()], &env), 1);
        core.stop(0);
        let _ = std::fs::remove_dir_all(dir);
    }
}
