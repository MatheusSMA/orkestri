//! Terminal > Advanced memory limit, policy only (memory-limit.cjs). It decides which processes belong to a
//! registered terminal, their total, and which may be stopped. Facts and termination come from the provider
//! (ork-proc, through process_provider.rs). Without a provider, or when it fails, nothing is measured or enforced.
use crate::{Emit, num, safe_int};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const FILETIME_EPOCH: u128 = 116_444_736_000_000_000;
const MB: f64 = 1_048_576.0;
const WARNING: f64 = 0.8;
const MAX_LISTED: usize = 200;

/// Trees of the given roots only: processes `{pid, ppid, creationTime (FILETIME decimal string), exe, memoryBytes}`;
/// a root in `partial` had an unreadable descendant.
pub struct Snapshot { pub processes: Vec<Value>, pub partial: HashSet<i64> }
/// `snapshot(rootPids)` and `terminate({pid, creationTime, exe}, {pid, creationTime})`: the latter re-checks identity
/// and ancestry to that root on one handle, then terminates it. Never the root.
pub struct Provider {
    pub snapshot: Box<dyn Fn(&[i64]) -> Result<Snapshot, String> + Send + Sync>,
    pub terminate: Box<dyn Fn(&Value, &Value) -> Result<bool, String> + Send + Sync>,
}

fn filetime(v: &Value) -> Option<u128> { v.as_str().filter(|s| (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))?.parse().ok() }
fn ms_of(ft: u128) -> f64 { ((ft as i128 - FILETIME_EPOCH as i128) / 10000) as f64 }
fn complete(e: &Value) -> bool {
    safe_int(&e["pid"]).is_some_and(|p| p > 0) && safe_int(&e["ppid"]).is_some() && filetime(&e["creationTime"]).is_some()
        && e["exe"].as_str().is_some_and(|x| !x.is_empty()) && e["memoryBytes"].as_f64().is_some_and(|m| m >= 0.0)
}
// Windows image paths compare case-insensitively.
fn same_exe(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }
fn megabytes(bytes: f64) -> f64 { (bytes / MB + 0.5).floor() }

#[derive(Clone)]
struct Term { pid: i64, registered_at: f64, local: bool, shell: Option<(String, String)>, broken: bool, generation: u64 }
struct Found { generation: u64, root: Value, children: Vec<Value>, total_mb: f64 }
#[derive(Default)]
struct State { enabled: bool, limit_mb: f64, timer: Option<Sender<()>>, ticking: bool, terminals: Vec<(String, Term)>, reported: HashMap<String, String>, refused: HashSet<String>, generation: u64 }

pub struct MemoryLimit { provider: Option<Arc<Provider>>, emit: Emit, now: Arc<dyn Fn() -> f64 + Send + Sync>, interval: Duration, st: Mutex<State>, me: Weak<MemoryLimit> }

impl MemoryLimit {
    pub fn new(provider: Option<Provider>, emit: Emit, now: Arc<dyn Fn() -> f64 + Send + Sync>, interval: Duration) -> Arc<MemoryLimit> {
        Arc::new_cyclic(|me| MemoryLimit { provider: provider.map(Arc::new), emit, now, interval, st: Mutex::default(), me: me.clone() })
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, State> { self.st.lock().unwrap_or_else(|e| e.into_inner()) }
    fn term<'a>(st: &'a mut State, id: &str) -> Option<&'a mut Term> { st.terminals.iter_mut().find(|t| t.0 == id).map(|t| &mut t.1) }

    fn report(&self, st: &mut State, id: &str, mb: Option<f64>, state: &str) {
        let text = format!("{}|{state}", mb.map_or("null".into(), |m| num(m).to_string()));
        let clear = mb.is_none() && state == "normal";
        if st.reported.get(id) == Some(&text) || (clear && !st.reported.contains_key(id)) { return; }
        if clear { st.reported.remove(id); } else { st.reported.insert(id.into(), text); }
        (self.emit)(json!({ "type": "terminalMemory", "payload": { "terminalId": id, "memoryMB": mb.map(num), "state": state } }));
    }

    // The shell's identity is learned once, from the first snapshot after registration, and only if that process
    // already existed when the host registered it (a later creation time means a reused PID). Any later change of
    // creation time or image breaks the terminal until the host registers it again.
    fn shell_of(t: &mut Term, by_pid: &HashMap<i64, &Value>) -> Option<Value> {
        if t.broken { return None; }
        let e = by_pid.get(&t.pid)?; // exited or unreadable: nothing is measured or stopped
        let (ct, exe) = (e["creationTime"].as_str().unwrap(), e["exe"].as_str().unwrap());
        match &t.shell {
            None => { if ms_of(filetime(&e["creationTime"]).unwrap()) > t.registered_at { t.broken = true; return None; } t.shell = Some((ct.into(), exe.into())); }
            Some((c, x)) => if c != ct || !same_exe(x, exe) { t.broken = true; return None; },
        }
        Some((*e).clone())
    }
    // Descendants in post-order (leaves first). A child created before its parent points at a reused parent PID and
    // is skipped with its subtree, as are registered shells.
    fn descendants(shell: &Value, by_parent: &HashMap<i64, Vec<&Value>>, shells: &HashSet<i64>) -> Vec<Value> {
        fn walk(parent: &Value, by_parent: &HashMap<i64, Vec<&Value>>, shells: &HashSet<i64>, seen: &mut HashSet<i64>, out: &mut Vec<Value>) {
            for child in by_parent.get(&parent["pid"].as_i64().unwrap()).into_iter().flatten() {
                let pid = child["pid"].as_i64().unwrap();
                if seen.contains(&pid) || shells.contains(&pid) || filetime(&child["creationTime"]) < filetime(&parent["creationTime"]) { continue; }
                seen.insert(pid);
                walk(child, by_parent, shells, seen, out);
                out.push((*child).clone());
            }
        }
        let (mut out, mut seen) = (vec![], HashSet::from([shell["pid"].as_i64().unwrap()]));
        walk(shell, by_parent, shells, &mut seen, &mut out);
        out
    }

    // id -> found tree, or None (unavailable, partial or unbound).
    fn sample(&self, ids: &[String]) -> HashMap<String, Found> {
        let asked: Vec<(String, Term)> = { let st = self.lock(); ids.iter().filter_map(|id| st.terminals.iter().find(|t| &t.0 == id && t.1.local && !t.1.broken).cloned()).collect() };
        let mut trees = HashMap::new();
        let Some(provider) = &self.provider else { return trees };
        if asked.is_empty() { return trees; }
        let mut roots: Vec<i64> = vec![];
        for (_, t) in &asked { if !roots.contains(&t.pid) { roots.push(t.pid); } }
        let Ok(facts) = (provider.snapshot)(&roots) else { return trees };
        let (mut by_pid, mut by_parent) = (HashMap::new(), HashMap::<i64, Vec<&Value>>::new());
        for e in facts.processes.iter().filter(|e| complete(e)) {
            by_pid.insert(e["pid"].as_i64().unwrap(), e);
            by_parent.entry(e["ppid"].as_i64().unwrap()).or_default().push(e);
        }
        let mut st = self.lock();
        let shells: HashSet<i64> = st.terminals.iter().map(|t| t.1.pid).collect();
        for (id, t) in asked {
            // re-registered meanwhile, or an unreadable part
            let Some(current) = Self::term(&mut st, &id).filter(|c| c.generation == t.generation) else { continue };
            if facts.partial.contains(&current.pid) { continue; }
            let Some(shell) = Self::shell_of(current, &by_pid) else { continue };
            let children = Self::descendants(&shell, &by_parent, &shells);
            let total = shell["memoryBytes"].as_f64().unwrap() + children.iter().map(|c| c["memoryBytes"].as_f64().unwrap()).sum::<f64>();
            let root = json!({ "pid": current.pid, "creationTime": current.shell.as_ref().unwrap().0 });
            trees.insert(id, Found { generation: t.generation, root, children, total_mb: megabytes(total) });
        }
        trees
    }
    fn terminate(&self, e: &Value, found: &Found) -> bool {
        let Some(provider) = &self.provider else { return false };
        (provider.terminate)(&json!({ "pid": e["pid"], "creationTime": e["creationTime"], "exe": e["exe"] }), &found.root) == Ok(true)
    }
    fn current(&self, id: &str, generation: u64) -> bool { self.lock().terminals.iter().any(|t| t.0 == id && t.1.generation == generation) }

    pub fn tick(&self) {
        let ids: Vec<String> = {
            let mut st = self.lock();
            let ids: Vec<String> = st.terminals.iter().filter(|t| t.1.local).map(|t| t.0.clone()).collect();
            if st.ticking || !st.enabled || self.provider.is_none() || ids.is_empty() { return; }
            st.ticking = true;
            ids
        };
        let trees = self.sample(&ids);
        for id in &ids {
            let found = trees.get(id);
            let (enabled, limit) = { let st = self.lock(); (st.enabled, st.limit_mb) };
            if !enabled { break; }
            let Some(found) = found.filter(|f| self.current(id, f.generation)) else { let mut st = self.lock(); self.report(&mut st, id, None, "normal"); continue };
            let over = found.total_mb >= limit;
            { let mut st = self.lock(); self.report(&mut st, id, Some(found.total_mb), if over { "critical" } else if found.total_mb >= limit * WARNING { "warning" } else { "normal" }); }
            if !over { continue; }
            // only descendants: the shell is never a candidate
            for child in &found.children {
                let key = format!("{}:{}", child["pid"], child["creationTime"].as_str().unwrap());
                if !self.lock().enabled || !self.current(id, found.generation) { break; }
                if self.lock().refused.contains(&key) { continue; }
                if !self.terminate(child, found) { let mut st = self.lock(); if st.refused.len() >= 1000 { st.refused.clear(); } st.refused.insert(key); }
            }
        }
        self.lock().ticking = false;
    }

    fn schedule(&self, st: &mut State) {
        let run = st.enabled && self.provider.is_some() && !self.interval.is_zero();
        if run && st.timer.is_none() {
            let (tx, rx) = channel::<()>();
            st.timer = Some(tx);
            let (me, interval) = (self.me.clone(), self.interval);
            std::thread::spawn(move || while rx.recv_timeout(interval) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) { match me.upgrade() { Some(me) => me.tick(), None => return } });
        }
        if !run { st.timer = None; }
    }

    /// Frames the router has already validated and stored: `config` and `terminalProcess`.
    pub fn observe(&self, ty: &str, p: &Value) {
        let mut st = self.lock();
        if ty == "config" {
            let limit = p["memoryLimitMB"].as_f64().filter(|m| *m > 0.0);
            st.enabled = p["memoryLimitEnabled"] == true && limit.is_some();
            st.limit_mb = if st.enabled { limit.unwrap() } else { 0.0 };
            if !st.enabled { for id in st.reported.keys().cloned().collect::<Vec<_>>() { self.report(&mut st, &id, None, "normal"); } }
            self.schedule(&mut st);
        } else if let (Some(id), "terminalProcess") = (p["terminalId"].as_str(), ty) {
            if p["pid"].is_null() { st.terminals.retain(|t| t.0 != id); self.report(&mut st, id, None, "normal"); return; }
            let pid = p["pid"].as_i64().unwrap_or(0);
            // a resend of the same registration keeps the binding
            if Self::term(&mut st, id).is_some_and(|t| t.pid == pid) { return; }
            st.generation += 1;
            let t = Term { pid, registered_at: (self.now)(), local: p["place"]["kind"] == "local", shell: None, broken: false, generation: st.generation };
            match Self::term(&mut st, id) { Some(old) => *old = t, None => st.terminals.push((id.into(), t)) }
            self.report(&mut st, id, None, "normal");
        }
    }

    fn answer(&self, ty: &str, p: &Value) -> Value {
        let id = p["terminalId"].as_str().unwrap().to_string();
        let trees = self.sample(std::slice::from_ref(&id));
        let found = trees.get(&id);
        if ty == "terminalProcessList" {
            let Some(found) = found else { return json!({ "available": false, "count": 0, "totalMB": 0, "processes": [], "truncated": false }) };
            let mut processes: Vec<Value> = found.children.iter().map(|c| json!({ "pid": c["pid"], "startTime": c["creationTime"], "name": crate::win_basename(c["exe"].as_str().unwrap()), "memoryMB": num(megabytes(c["memoryBytes"].as_f64().unwrap())) })).collect();
            processes.sort_by(|a, b| b["memoryMB"].as_f64().unwrap().total_cmp(&a["memoryMB"].as_f64().unwrap()));
            let count = processes.len();
            processes.truncate(MAX_LISTED);
            return json!({ "available": true, "count": count, "totalMB": num(found.total_mb), "processes": processes, "truncated": count > MAX_LISTED });
        }
        let target = found.and_then(|f| f.children.iter().find(|c| c["pid"] == p["pid"] && c["creationTime"] == p["startTime"]));
        json!({ "stopped": target.is_some_and(|t| self.terminate(t, found.unwrap())) })
    }

    /// Owns terminalProcessList/terminalProcessStop: answers later through `emit`, so the router returns no frame.
    pub fn request(&self, ty: &str, id: &Value, p: &Value) -> bool {
        if ty != "terminalProcessList" && ty != "terminalProcessStop" { return false; }
        let reply = { let (emit, ty, id) = (self.emit.clone(), format!("{ty}Result"), id.clone()); move |payload: Value| emit(json!({ "type": ty, "id": id, "payload": payload })) };
        if !p["terminalId"].is_string() || (ty == "terminalProcessStop" && (safe_int(&p["pid"]).is_none() || !p["startTime"].is_string())) {
            reply(json!({ "ok": false, "result": { "error": "Invalid process request", "reason": "invalidInput" } }));
            return true;
        }
        let (Some(me), ty, p) = (self.me.upgrade(), ty.to_string(), p.clone()) else { return true };
        std::thread::spawn(move || reply(json!({ "ok": true, "result": me.answer(&ty, &p) })));
        true
    }
    pub fn stop(&self) { let mut st = self.lock(); st.enabled = false; self.schedule(&mut st); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> f64 { crate::parse_date("2026-11-15T12:00:00Z") }
    fn ft(ms: f64) -> String { (ms as u128 * 10000 + FILETIME_EPOCH).to_string() }
    fn p(pid: i64, ppid: i64, age_s: f64, exe: &str, mb: f64) -> Value { json!({ "pid": pid, "ppid": ppid, "creationTime": ft(now() - age_s * 1000.0), "exe": exe, "memoryBytes": num(mb * MB) }) }
    fn shell() -> Value { p(100, 4, 60.0, "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", 50.0) }
    fn base() -> Vec<Value> {
        let mut hidden = p(700, 100, 5.0, "C:\\x\\hidden.exe", 9000.0);
        hidden["exe"] = Value::Null; // incomplete identity
        vec![shell(), p(200, 100, 30.0, "C:\\node\\node.exe", 1500.0), p(300, 200, 20.0, "C:\\node\\node.exe", 700.0), // grandchild
            p(500, 100, 120.0, "C:\\old\\stale.exe", 9000.0), // older than the shell: reused parent PID
            p(600, 100, 5.0, "C:\\Windows\\System32\\cmd.exe", 9000.0), hidden] // another terminal's shell; incomplete
    }
    type Entries = Arc<Mutex<Result<Vec<Value>, String>>>;
    struct Rig { limit: Arc<MemoryLimit>, snapshots: Arc<Mutex<Vec<Vec<i64>>>>, terminates: Arc<Mutex<Vec<(Value, Value)>>>, frames: Arc<Mutex<Vec<Value>>>, entries: Entries, gate: Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>> }
    fn setup(entries: Result<Vec<Value>, String>, with_provider: bool, partial: Vec<i64>) -> Rig {
        let (snapshots, terminates, frames): (Arc<Mutex<Vec<Vec<i64>>>>, Arc<Mutex<Vec<(Value, Value)>>>, Arc<Mutex<Vec<Value>>>) = Default::default();
        let entries: Entries = Arc::new(Mutex::new(entries));
        let gate: Arc<Mutex<Option<std::sync::mpsc::Receiver<()>>>> = Arc::default();
        let (s, t, e, g) = (snapshots.clone(), terminates.clone(), entries.clone(), gate.clone());
        let provider = with_provider.then(|| Provider {
            snapshot: Box::new(move |roots| {
                s.lock().unwrap().push(roots.to_vec());
                if let Some(rx) = g.lock().unwrap().take() { let _ = rx.recv(); }
                e.lock().unwrap().clone().map(|processes| Snapshot { processes, partial: partial.iter().copied().collect() })
            }),
            terminate: Box::new(move |identity, root| { t.lock().unwrap().push((identity.clone(), root.clone())); Ok(identity["pid"] != 404) }),
        });
        let f = frames.clone();
        let limit = MemoryLimit::new(provider, Arc::new(move |v| f.lock().unwrap().push(v)), Arc::new(now), Duration::ZERO);
        limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": 100, "place": { "kind": "local" } }));
        limit.observe("terminalProcess", &json!({ "terminalId": "t2", "pid": 600, "place": { "kind": "local" } }));
        Rig { limit, snapshots, terminates, frames, entries, gate }
    }
    impl Rig {
        fn ask(&self, ty: &str, payload: Value) -> Value {
            let before = self.frames.lock().unwrap().len();
            assert!(self.limit.request(ty, &json!("r1"), &payload));
            loop {
                if let Some(f) = self.frames.lock().unwrap()[before..].iter().find(|f| f["id"] == "r1") { return f.clone(); }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        fn memory(&self) -> Vec<(Value, Value)> { self.frames.lock().unwrap().iter().filter(|f| f["type"] == "terminalMemory" && f["payload"]["terminalId"] == "t1").map(|f| (f["payload"]["memoryMB"].clone(), f["payload"]["state"].clone())).collect() }
        fn configure(&self, mb: f64) { self.limit.observe("config", &json!({ "memoryLimitEnabled": true, "memoryLimitMB": num(mb), "showNonMaestroAttentionBadges": true })); }
    }

    #[test]
    fn over_the_limit_stops_only_descendants_leaves_first() {
        let r = setup(Ok(base()), true, vec![]);
        r.configure(2048.0);
        r.limit.tick();
        assert_eq!(*r.snapshots.lock().unwrap(), vec![vec![100, 600]], "only registered roots are asked");
        assert_eq!(r.memory(), [(json!(2250), json!("critical"))]);
        let root = json!({ "pid": 100, "creationTime": shell()["creationTime"] });
        assert_eq!(*r.terminates.lock().unwrap(), vec![(json!({ "pid": 300, "creationTime": ft(now() - 20000.0), "exe": "C:\\node\\node.exe" }), root.clone()),
            (json!({ "pid": 200, "creationTime": ft(now() - 30000.0), "exe": "C:\\node\\node.exe" }), root)]);
        let list = r.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"].clone();
        assert_eq!(list["ok"], true);
        let rows: Vec<(Value, Value, Value)> = list["result"]["processes"].as_array().unwrap().iter().map(|x| (x["pid"].clone(), x["name"].clone(), x["memoryMB"].clone())).collect();
        assert_eq!((list["result"]["available"].clone(), list["result"]["count"].clone(), list["result"]["totalMB"].clone()), (json!(true), json!(2), json!(2250)));
        assert_eq!(rows, [(json!(200), json!("node.exe"), json!(1500)), (json!(300), json!("node.exe"), json!(700))]);
    }

    #[test]
    fn warning_band_refusal_partial_and_unavailable_fail_closed() {
        let near = setup(Ok(base()), true, vec![]);
        near.configure(2800.0);
        near.limit.tick();
        assert_eq!(near.memory(), [(json!(2250), json!("warning"))]);
        assert!(near.terminates.lock().unwrap().is_empty());
        near.limit.observe("config", &json!({ "memoryLimitEnabled": false, "memoryLimitMB": 2800 }));
        assert_eq!(near.memory().last().unwrap(), &(Value::Null, json!("normal")), "disabling clears the badge");
        near.limit.tick();
        assert_eq!(near.snapshots.lock().unwrap().len(), 1, "disabled: no sampling");

        let refuse = setup(Ok(vec![shell(), p(404, 100, 10.0, "C:\\x\\stuck.exe", 4000.0)]), true, vec![]);
        refuse.configure(2048.0);
        refuse.limit.tick();
        refuse.limit.tick();
        assert_eq!(refuse.terminates.lock().unwrap().len(), 1);

        let partial = setup(Ok(base()), true, vec![100]);
        partial.configure(128.0);
        partial.limit.tick();
        assert!(partial.terminates.lock().unwrap().is_empty());
        assert!(partial.memory().is_empty(), "an unreadable descendant means no measured total");
        assert_eq!(partial.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], false);

        let none = setup(Ok(base()), false, vec![]);
        none.configure(128.0);
        none.limit.tick();
        assert!(none.frames.lock().unwrap().is_empty());
        assert_eq!(none.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], false);
        assert_eq!(none.ask("terminalProcessStop", json!({ "terminalId": "t1", "pid": 200, "startTime": ft(now() - 30000.0) }))["payload"]["result"], json!({ "stopped": false }));

        let wsl = setup(Ok(base()), true, vec![]);
        wsl.limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": 101, "place": { "kind": "wsl", "distro": "d", "user": "u" } }));
        assert_eq!(wsl.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], false);

        let broken = setup(Err("helper down".into()), true, vec![]);
        broken.configure(128.0);
        broken.limit.tick();
        assert!(broken.terminates.lock().unwrap().is_empty());
        assert_eq!(broken.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], false);
    }

    #[test]
    fn reused_or_changed_shell_or_reregistration_mid_sample_fails_closed() {
        let mut reused_shell = shell();
        reused_shell["creationTime"] = json!(ft(now() + 5000.0));
        let reused = setup(Ok(vec![reused_shell, p(200, 100, -6.0, "C:\\node\\node.exe", 9000.0)]), true, vec![]);
        reused.configure(128.0);
        reused.limit.tick();
        assert!(reused.terminates.lock().unwrap().is_empty());
        assert!(reused.memory().is_empty());

        let changed = setup(Ok(base()), true, vec![]);
        changed.configure(99999.0);
        changed.limit.tick();
        changed.entries.lock().unwrap().as_mut().unwrap()[0]["exe"] = json!("C:\\evil\\powershell.exe");
        changed.configure(128.0);
        changed.limit.tick();
        assert!(changed.terminates.lock().unwrap().is_empty());
        assert_eq!(changed.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], false);
        changed.limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": null }));
        changed.limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": 100, "place": { "kind": "local" } }));
        assert_eq!(changed.ask("terminalProcessList", json!({ "terminalId": "t1" }))["payload"]["result"]["available"], true, "re-registration rebinds");

        let race = setup(Ok(base()), true, vec![]);
        race.configure(128.0);
        let (open, gate) = channel();
        *race.gate.lock().unwrap() = Some(gate);
        let limit = race.limit.clone();
        let pending = std::thread::spawn(move || limit.tick());
        while race.snapshots.lock().unwrap().is_empty() { std::thread::sleep(Duration::from_millis(1)); }
        race.limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": 101, "place": { "kind": "local" } })); // new shell while sampling
        open.send(()).unwrap();
        pending.join().unwrap();
        assert!(race.terminates.lock().unwrap().is_empty(), "facts for the old registration are discarded");
    }

    #[test]
    fn user_stop_needs_the_exact_listed_identity() {
        let r = setup(Ok(base()), true, vec![]);
        let stop = |pid: i64, start: &Value| r.ask("terminalProcessStop", json!({ "terminalId": "t1", "pid": pid, "startTime": start }))["payload"]["result"]["stopped"].clone();
        assert_eq!(stop(200, &json!(ft(now() - 1.0))), false);
        assert_eq!(stop(100, &shell()["creationTime"]), false);
        assert_eq!(stop(500, &json!(ft(now() - 120000.0))), false);
        assert!(r.terminates.lock().unwrap().is_empty());
        assert_eq!(stop(200, &json!(ft(now() - 30000.0))), true);
        assert_eq!(r.terminates.lock().unwrap().iter().map(|t| t.0["pid"].clone()).collect::<Vec<_>>(), [json!(200)]);
        let bad = r.ask("terminalProcessStop", json!({ "terminalId": "t1", "pid": "200" }));
        assert_eq!((bad["type"].clone(), bad["payload"]["ok"].clone(), bad["payload"]["result"]["reason"].clone()), (json!("terminalProcessStopResult"), json!(false), json!("invalidInput")));
        assert!(!r.limit.request("other", &json!("x"), &json!({})), "other routes stay with the router");

        let race = setup(Ok(base()), true, vec![]);
        let (open, gate) = channel();
        *race.gate.lock().unwrap() = Some(gate);
        let before = race.frames.lock().unwrap().len();
        assert!(race.limit.request("terminalProcessStop", &json!("r1"), &json!({ "terminalId": "t1", "pid": 200, "startTime": ft(now() - 30000.0) })));
        while race.snapshots.lock().unwrap().is_empty() { std::thread::sleep(Duration::from_millis(1)); }
        race.limit.observe("terminalProcess", &json!({ "terminalId": "t1", "pid": 101, "place": { "kind": "local" } })); // shell replaced mid-request
        open.send(()).unwrap();
        let answer = loop { if let Some(f) = race.frames.lock().unwrap()[before..].iter().find(|f| f["id"] == "r1") { break f.clone(); } std::thread::sleep(Duration::from_millis(2)); };
        assert_eq!(answer["payload"]["result"]["stopped"], false);
        assert!(race.terminates.lock().unwrap().is_empty());
    }
}
