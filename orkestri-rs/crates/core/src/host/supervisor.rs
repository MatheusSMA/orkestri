//! Runs the own core and speaks its frame protocol (core-host/supervisor.cjs). In-process the core is a
//! `Core` and its frames a channel; a request still gets its reply or a rejection, never a wait without end,
//! and a core that stops by itself is started again a fixed number of times, then stays stopped.
use crate::daemon::{Core, Env, MAX_FRAME};
use crate::memory_limit::Provider;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct CoreError { pub code: String, pub message: String, pub reason: Value, pub result: Value }
impl CoreError {
    pub fn new(code: &str, detail: &str) -> CoreError {
        let detail = if detail.is_empty() { String::new() } else { format!(" ({detail})") };
        CoreError { code: code.into(), message: format!("Orkestri core: {code}{detail}"), reason: Value::Null, result: Value::Null }
    }
}
impl std::fmt::Display for CoreError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.message) } }

pub type OnFrame = Arc<dyn Fn(Value) + Send + Sync>;
pub type OnState = Arc<dyn Fn(&str, Value) + Send + Sync>;
type Answer = Box<dyn Fn(&str, &Value) -> Result<Value, CoreError> + Send + Sync>;

#[derive(Default)]
struct State { state: String, address: Option<String>, core: Option<(u64, Core)>, boot: Vec<Value>, starts: usize, stopping: Option<Vec<Sender<Value>>> }
struct Sup {
    token: String,
    env: Env,
    provider: Box<dyn Fn() -> Option<Provider> + Send + Sync>,
    delays: Vec<u64>,
    timeout: Duration,
    st: Mutex<State>,
    pending: Mutex<HashMap<String, (String, Sender<Result<Value, CoreError>>)>>,
    next_id: AtomicU64,
    on_frame: Mutex<OnFrame>,
    on_state: Mutex<OnState>,
    log: Box<dyn Fn(&str) + Send + Sync>,
    /// Tests only: answers requests and records sends instead of a core.
    stand_in: Option<(Answer, Box<dyn Fn(Value) + Send + Sync>)>,
}

/// One supervisor: one token (the same after a restart), one core at a time.
#[derive(Clone)]
pub struct Supervisor(Arc<Sup>);

impl Supervisor {
    /// `env` is the complete environment of the core; it is never taken from this process.
    /// `provider` gives each started core its process facts (ork-proc).
    pub fn new(env: Env, provider: impl Fn() -> Option<Provider> + Send + Sync + 'static, log: impl Fn(&str) + Send + Sync + 'static) -> Result<Supervisor, CoreError> {
        Self::with(env, Box::new(provider), Box::new(log), vec![1000, 5000], Duration::from_secs(10), None)
    }
    fn with(env: Env, provider: Box<dyn Fn() -> Option<Provider> + Send + Sync>, log: Box<dyn Fn(&str) + Send + Sync>, delays: Vec<u64>, timeout: Duration, stand_in: Option<(Answer, Box<dyn Fn(Value) + Send + Sync>)>) -> Result<Supervisor, CoreError> {
        for name in ["ORKESTRI_DATA_DIR", "ORKESTRI_PROFILE"] {
            if !env.get(name).is_some_and(|v| Path::new(v).is_absolute()) { return Err(CoreError::new("environment-required", name)); }
        }
        let ready = stand_in.is_some();
        let sup = Sup { token: crate::hex(&crate::random_bytes(4)), env, provider, delays, timeout, st: Mutex::new(State { state: if ready { "ready" } else { "idle" }.into(), ..State::default() }),
            pending: Mutex::default(), next_id: AtomicU64::new(0), on_frame: Mutex::new(Arc::new(|_| {})), on_state: Mutex::new(Arc::new(|_, _| {})), log, stand_in };
        Ok(Supervisor(Arc::new(sup)))
    }
    /// A supervisor without a core whose requests `answer` and whose sends `sent` (facade and management tests).
    pub fn stand_in(answer: impl Fn(&str, &Value) -> Result<Value, CoreError> + Send + Sync + 'static, sent: impl Fn(Value) + Send + Sync + 'static) -> Supervisor {
        let env = Env::from([("ORKESTRI_DATA_DIR".into(), "C:\\data".into()), ("ORKESTRI_PROFILE".into(), "C:\\profile".into())]);
        Self::with(env, Box::new(|| None), Box::new(|_| {}), vec![], Duration::from_secs(10), Some((Box::new(answer), Box::new(sent)))).unwrap()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> { self.0.st.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn token(&self) -> &str { &self.0.token }
    pub fn state(&self) -> String { self.lock().state.clone() }
    /// `\\.\pipe\orkestri-<token>` once ready: the `ORKESTRI_PIPE` value every terminal gets.
    pub fn address(&self) -> Option<String> { self.lock().address.clone() }
    /// Frames written again, in order, each time the core becomes ready.
    /// Answers the frames it replaces.
    pub fn set_boot(&self, frames: Vec<Value>) -> Vec<Value> { std::mem::replace(&mut self.lock().boot, frames) }

    fn move_to(&self, next: &str, detail: Value) {
        self.lock().state = next.into();
        let on_state = self.0.on_state.lock().unwrap().clone();
        on_state(next, detail);
    }
    fn fail_pending(&self, code: &str) {
        for (_, (ty, tx)) in self.0.pending.lock().unwrap().drain() { let _ = tx.send(Err(CoreError::new(code, &ty))); }
    }

    pub fn start(&self, on_frame: OnFrame, on_state: OnState) -> Result<(), CoreError> {
        if self.lock().state != "idle" { return Err(CoreError::new("already-started", "")); }
        *self.0.on_frame.lock().unwrap() = on_frame;
        *self.0.on_state.lock().unwrap() = on_state;
        self.move_to("starting", Value::Null);
        self.launch();
        Ok(())
    }
    fn launch(&self) {
        let generation = { let mut st = self.lock(); st.starts += 1; st.address = None; st.starts as u64 };
        match Core::serve(&self.0.token, &self.0.env, (self.0.provider)()) {
            Err(e) => self.exited(generation, Some(1), Some(e)),
            Ok((core, rx)) => {
                self.lock().core = Some((generation, core.clone()));
                let me = self.clone();
                std::thread::spawn(move || {
                    for frame in rx { me.receive(generation, &core, frame); }
                    me.exited(generation, core.exit_code(), None);
                });
            }
        }
    }
    fn current(&self, generation: u64) -> bool { self.lock().core.as_ref().is_some_and(|c| c.0 == generation) }
    // A frame this side cannot read ends that core; its stop then decides whether it is started again.
    fn bad(&self, generation: u64, core: &Core, reason: &str) {
        if !self.current(generation) || self.state() == "failing" { return; }
        (self.0.log)(&format!("Core sent an unreadable frame: {reason}"));
        self.fail_pending("core-bad-frame");
        if self.lock().stopping.is_none() { self.move_to("failing", json!({ "reason": reason })); }
        core.stop(0);
    }
    fn receive(&self, generation: u64, core: &Core, frame: Value) {
        if !self.current(generation) { return; }
        let Some(ty) = frame["type"].as_str().filter(|_| frame.is_object()) else { return self.bad(generation, core, "no type") };
        if ty == "ready" {
            // Only the endpoint named after this supervisor's own token is accepted.
            let owned = crate::pipe::address_of(&self.0.token);
            if frame["payload"]["envVarName"] != "ORKESTRI_PIPE" || frame["payload"]["address"] != owned.as_str() { return self.bad(generation, core, "ready names an endpoint that is not ours"); }
            let boot = { let mut st = self.lock(); st.address = Some(owned.clone()); st.boot.clone() };
            for item in boot { let _ = core.send(item); }
            self.move_to("ready", json!({ "address": owned, "pid": std::process::id() }));
            return;
        }
        let entry = frame["id"].as_str().and_then(|id| { let mut p = self.0.pending.lock().unwrap(); if p.get(id).is_some_and(|e| ty == format!("{}Result", e.0)) { p.remove(id) } else { None } });
        if let Some((ty, tx)) = entry {
            let payload = &frame["payload"];
            let _ = tx.send(if payload["ok"] == true { Ok(payload.get("result").cloned().unwrap_or(Value::Null)) } else {
                // `result` is what the core answered with its refusal: some routes say there why and with which status.
                let result = payload.get("result").cloned().unwrap_or(Value::Null);
                let mut e = CoreError::new("refused", result["error"].as_str().unwrap_or(&ty));
                e.reason = result.get("reason").cloned().unwrap_or(Value::Null);
                e.result = result;
                Err(e)
            });
            return;
        }
        let on_frame = self.0.on_frame.lock().unwrap().clone();
        on_frame(frame);
    }
    fn exited(&self, generation: u64, code: Option<i32>, error: Option<String>) {
        let (stopping, starts) = {
            let mut st = self.lock();
            if st.core.as_ref().is_some_and(|c| c.0 != generation) { return; }
            st.core = None;
            st.address = None;
            (st.stopping.take(), st.starts)
        };
        self.fail_pending("core-exited"); // nothing waits for a core that is gone
        let code = code.map_or(Value::Null, Value::from);
        if let Some(waiters) = stopping {
            let result = json!({ "code": code, "forced": false });
            self.move_to("stopped", result.clone());
            for w in waiters { let _ = w.send(result.clone()); }
            self.lock().stopping = Some(vec![]);
            return;
        }
        (self.0.log)(&match error { Some(e) => format!("Core exited: {e}"), None => format!("Core exited with code {code}") });
        let Some(delay) = self.0.delays.get(starts - 1).copied() else { return self.move_to("stopped", json!({ "code": code, "reason": "restart limit reached" })) };
        self.move_to("restarting", json!({ "code": code, "inMs": delay }));
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay));
            if me.lock().stopping.is_none() { me.launch(); }
        });
    }

    fn write(&self, frame: &Value) -> Result<(), CoreError> {
        // A frame the core would refuse to read is refused here, before it can stop the core.
        if frame.to_string().len() + 1 > MAX_FRAME { return Err(CoreError::new("frame-too-large", frame["type"].as_str().unwrap_or(""))); }
        if let Some((_, sent)) = &self.0.stand_in { sent(frame.clone()); return Ok(()); }
        let core = self.lock().core.as_ref().map(|c| c.1.clone());
        if let Some(core) = core { let _ = core.send(frame.clone()); }
        Ok(())
    }
    /// A frame no reply is expected for: a state push, or with `id` the answer to a query of the core.
    pub fn send(&self, ty: &str, payload: Value, id: Option<&str>) -> Result<(), CoreError> {
        if self.state() != "ready" { return Err(CoreError::new("not-ready", ty)); }
        self.write(&match id { None => json!({ "type": ty, "payload": payload }), Some(id) => json!({ "type": ty, "id": id, "payload": payload }) })
    }
    /// The core's answer to one request, or its refusal / a timeout. Blocks the calling thread.
    pub fn request(&self, ty: &str, payload: Value) -> Result<Value, CoreError> {
        if let Some((answer, _)) = &self.0.stand_in { return answer(ty, &payload); }
        if self.state() != "ready" { return Err(CoreError::new("not-ready", ty)); }
        let id = format!("ork-{}", self.0.next_id.fetch_add(1, Ordering::SeqCst) + 1);
        let frame = json!({ "type": ty, "id": id, "payload": payload });
        if frame.to_string().len() + 1 > MAX_FRAME { return Err(CoreError::new("frame-too-large", ty)); }
        let (tx, rx) = channel();
        self.0.pending.lock().unwrap().insert(id.clone(), (ty.into(), tx));
        self.write(&frame)?;
        rx.recv_timeout(self.0.timeout).unwrap_or_else(|_| { self.0.pending.lock().unwrap().remove(&id); Err(CoreError::new("timeout", ty)) })
    }
    /// `{code, forced}` once the core this supervisor started is gone. In-process nothing is ever forced.
    pub fn stop(&self) -> Value {
        let (tx, rx) = channel();
        let core = {
            let mut st = self.lock();
            match &mut st.stopping { Some(w) => w.push(tx.clone()), None => st.stopping = Some(vec![tx.clone()]) }
            st.core.as_ref().map(|c| c.1.clone())
        };
        match core {
            Some(core) => core.stop(0),
            None if self.state() != "stopped" => {
                self.fail_pending("core-exited");
                let result = json!({ "code": null, "forced": false });
                self.move_to("stopped", result.clone());
                return result;
            }
            None => return json!({ "code": null, "forced": false }),
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or(json!({ "code": null, "forced": false }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    struct Rig { sup: Supervisor, dir: std::path::PathBuf, states: Arc<Mutex<Vec<(String, Value)>>> }
    impl Drop for Rig { fn drop(&mut self) { self.sup.stop(); let _ = std::fs::remove_dir_all(&self.dir); } }
    fn rig(provider: impl Fn() -> Option<Provider> + Send + Sync + 'static) -> Rig {
        let dir = crate::temp_dir("ork-core-host-");
        let env = Env::from([("ORKESTRI_DATA_DIR".into(), dir.join("data").to_string_lossy().into_owned()), ("ORKESTRI_PROFILE".into(), dir.to_string_lossy().into_owned())]);
        let sup = Supervisor::with(env, Box::new(provider), Box::new(|_| {}), vec![10, 20], Duration::from_millis(60), None).unwrap();
        let states: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let s = states.clone();
        sup.start(Arc::new(|_| {}), Arc::new(move |state, detail| s.lock().unwrap().push((state.into(), detail)))).unwrap();
        until(|| sup.state() == "ready");
        Rig { sup, dir, states }
    }
    fn until(cond: impl Fn() -> bool) { let end = Instant::now() + Duration::from_secs(5); while !cond() { assert!(Instant::now() < end, "condition not reached"); std::thread::sleep(Duration::from_millis(5)); } }

    #[test]
    fn requests_are_answered_each_by_its_own_reply() {
        let r = rig(|| None);
        assert!(r.sup.token().len() == 8 && r.sup.token().bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(r.sup.address().unwrap(), format!(r"\\.\pipe\orkestri-{}", r.sup.token()));
        let (a, b) = (r.sup.clone(), r.sup.clone());
        let first = std::thread::spawn(move || a.request("bridgeHealth", json!({})));
        let second = std::thread::spawn(move || b.request("agentUsageGetState", json!({})));
        assert_eq!(first.join().unwrap().unwrap(), json!({ "reason": null, "repair": "notApplicable" }));
        assert!(second.join().unwrap().unwrap()["state"].is_object());
    }

    #[test]
    fn a_frame_too_large_is_refused_before_it_is_written() {
        let r = rig(|| None);
        assert_eq!(r.sup.request("savedPrompts", json!({ "text": "x".repeat(1024 * 1024) })).unwrap_err().code, "frame-too-large");
        assert_eq!(r.sup.send("ptyOutput", json!({ "dataBase64": "x".repeat(1024 * 1024) }), None).unwrap_err().code, "frame-too-large");
        assert_eq!(r.sup.state(), "ready");
        r.sup.send("config", json!({ "memoryLimitEnabled": false }), None).unwrap();
        r.sup.send("queryResult", json!({ "ok": true, "result": { "outcome": "noWorkspace" } }), Some("mpq-7")).unwrap();
        assert_eq!(r.sup.state(), "ready");
    }

    #[test]
    fn a_request_without_a_reply_is_rejected_after_the_timeout() {
        // A memory-limit request answers later; facts that take longer than the timeout leave it unanswered.
        let r = rig(|| Some(Provider { snapshot: Box::new(|_| { std::thread::sleep(Duration::from_millis(300)); Err("slow".into()) }), terminate: Box::new(|_, _| Ok(false)) }));
        r.sup.send("terminalProcess", json!({ "terminalId": "t1", "pid": 100, "place": { "kind": "local" } }), None).unwrap();
        let started = Instant::now();
        assert_eq!(r.sup.request("terminalProcessList", json!({ "terminalId": "t1" })).unwrap_err(), CoreError::new("timeout", "terminalProcessList"));
        assert!(started.elapsed() >= Duration::from_millis(55));
        // The late reply belongs to nothing any more and must not break the next request.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(r.sup.request("bridgeHealth", json!({})).unwrap()["reason"], Value::Null);
    }

    #[test]
    fn a_refusal_carries_its_reason_and_answer() {
        let r = rig(|| None);
        let e = r.sup.request("licenseCommandLike", json!({})).unwrap_err();
        assert_eq!((e.code.as_str(), e.reason.clone()), ("refused", json!("unsupported")));
        assert!(e.message.contains("not implemented"));
        let e = r.sup.request("resolveRecruit", json!({ "manager": { "isManager": false } })).unwrap_err();
        assert_eq!((e.code.as_str(), e.reason.clone(), e.result.clone()), ("refused", Value::Null, json!({ "status": 403, "body": "Only a Maestro can recruit." })));
    }

    #[test]
    fn a_core_that_stops_is_started_again_with_its_token_and_boot_frames_then_stays_stopped() {
        let r = rig(|| None);
        r.sup.set_boot(vec![json!({ "type": "registryUpdate", "payload": { "workspaces": [], "notes": [], "portals": [] } }), json!({ "type": "agentUsageConfigure", "payload": { "enabled": true, "providers": { "codex": { "isEnabled": false }, "claude": { "isEnabled": false } } } })]);
        let address = r.sup.address().unwrap();
        for _ in 0..2 {
            // An unreadable frame stops the core (exit code 2), as a bad stdin line did.
            r.sup.send("terminalProcess", json!({ "terminalId": "t", "pid": -1 }), None).unwrap();
            until(|| r.states.lock().unwrap().iter().any(|s| s.0 == "restarting"));
            r.states.lock().unwrap().clear();
            until(|| r.sup.state() == "ready");
            assert_eq!(r.sup.address().unwrap(), address);
            assert_eq!(r.sup.request("agentUsageGetState", json!({})).unwrap()["state"]["isEnabled"], true, "boot frames sent again");
        }
        r.sup.send("terminalProcess", json!({ "terminalId": "t", "pid": -1 }), None).unwrap();
        until(|| r.sup.state() == "stopped");
        assert_eq!(r.states.lock().unwrap().last().unwrap().1, json!({ "code": 2, "reason": "restart limit reached" }));
        assert_eq!(r.sup.request("bridgeHealth", json!({})).unwrap_err().code, "not-ready");
        assert_eq!(r.sup.send("config", json!({}), None).unwrap_err().code, "not-ready");
    }

    #[test]
    fn the_core_is_never_started_without_its_own_environment() {
        let abs = std::env::temp_dir().to_string_lossy().into_owned();
        for env in [Env::new(), Env::from([("ORKESTRI_DATA_DIR".into(), "relative/data".into()), ("ORKESTRI_PROFILE".into(), abs.clone())]), Env::from([("ORKESTRI_DATA_DIR".into(), abs.clone())])] {
            assert_eq!(Supervisor::new(env, || None, |_| {}).err().unwrap().code, "environment-required");
        }
    }

    #[test]
    fn stop_ends_the_core_and_it_is_not_started_again() {
        let r = rig(|| None);
        assert_eq!(r.sup.stop(), json!({ "code": 0, "forced": false }));
        assert_eq!(r.sup.state(), "stopped");
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(r.sup.state(), "stopped", "a stopped core is not started again");
        let status: Value = serde_json::from_str(&std::fs::read_to_string(r.dir.join("data").join("orkestri-core-status.json")).unwrap()).unwrap();
        assert_eq!(status["implementation"], "orkestri-local");
    }
}
