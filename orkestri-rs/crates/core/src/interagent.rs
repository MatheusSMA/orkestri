//! Messages between terminals (interagent.cjs). A request is settled only by an explicit reply,
//! a timeout or a cancel; nothing is re-sent. Blocking calls run on the caller's thread.
use crate::{Emit, b64_encode};
use serde_json::{Map, Value, json};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// `query(method, params)` answered by the host, or its refusal message.
pub type Query = Arc<dyn Fn(&str, Value) -> Result<Value, String> + Send + Sync>;
pub type Registry = Arc<dyn Fn() -> Value + Send + Sync>;

/// Own (owner item 55, 2026-11-19): a note's lines as `note read` numbers them; a final newline ends the last line.
pub(crate) fn note_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") { lines.pop(); }
    lines
}

/// `limit` lines of a note from line `from`, each after its number; what is left is named, not sent.
fn numbered(text: &str, from: usize, limit: usize, name: &str) -> String {
    let (lines, from) = (note_lines(text), from.max(1));
    if lines.is_empty() { return "(empty note)".into(); }
    if from > lines.len() { return format!("(the note has {} lines)", lines.len()); }
    let end = (from - 1).saturating_add(limit.max(1)).min(lines.len());
    let mut out: Vec<String> = (from..=end).map(|n| format!("{n}\t{}", lines[n - 1].trim_end_matches('\r'))).collect();
    if end < lines.len() { out.push(format!("... {} more lines: note read {} {}", lines.len() - end, json!(name), end + 1)); }
    out.join("\n")
}

fn text(v: Option<&Value>, max: usize) -> Result<String, String> {
    match v.and_then(Value::as_str) {
        Some(s) if !crate::jtrim(s).is_empty() && s.len() <= max && !s.contains(['\0', '\x1b']) => Ok(s.to_string()),
        _ => Err("Invalid message text".into()),
    }
}
fn key(v: Option<&Value>) -> Result<String, String> {
    v.and_then(Value::as_str).filter(|s| crate::is_uuid(s)).map(str::to_lowercase).ok_or_else(|| "Invalid terminal id".into())
}

/// `waited`: asked with a wait (the asker's call blocks on its answer); an `--async` ask is not.
struct Req { id: String, from: String, to: String, target_name: Value, connection_id: String, status: &'static str, result: Value, waiters: Vec<Sender<Value>>, cancel: Option<Sender<()>>, expires: Option<Instant>, waited: bool }
struct Receiver_ { token: u64, tx: Sender<Result<Value, String>> }
#[derive(Default)]
struct State { requests: Vec<Req>, receivers: Vec<(String, Receiver_)>, next: u64 }

pub struct Broker { query: Query, emit: Emit, registry: Registry, timeout: Duration, st: Mutex<State>, me: Weak<Broker> }

impl Broker {
    pub fn new(query: Query, emit: Emit, registry: Registry, timeout: Duration) -> Arc<Broker> {
        Arc::new_cyclic(|me| Broker { query, emit, registry, timeout, st: Mutex::default(), me: me.clone() })
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        // A settled request is kept `timeout` long for a late `wait`, then dropped.
        let now = Instant::now();
        st.requests.retain(|r| r.expires.is_none_or(|e| e > now));
        st
    }
    pub fn receivers(&self) -> usize { self.lock().receivers.len() }
    pub fn pending(&self) -> usize { self.lock().requests.iter().filter(|r| r.status == "pending").count() }

    fn caller(&self, id: Option<&Value>) -> Result<Map<String, Value>, String> {
        let canonical = key(id)?;
        let registry = (self.registry)();
        for workspace in registry["workspaces"].as_array().into_iter().flatten() {
            for t in workspace["terminals"].as_array().into_iter().flatten() {
                if key(t.get("id"))? == canonical {
                    let mut out = t.as_object().cloned().unwrap_or_default();
                    out.insert("id".into(), json!(canonical));
                    out.insert("workspaceId".into(), workspace.get("id").cloned().unwrap_or(Value::Null));
                    return Ok(out);
                }
            }
        }
        Err("Caller is not a terminal of this Orkestri instance".into())
    }
    fn q(&self, method: &str, params: Value) -> Result<Value, String> { (self.query)(method, params) }

    pub fn list(&self, from: Option<&Value>) -> Result<Value, String> {
        self.caller(from)?;
        let list = self.q("listReachable", json!({ "fromTerminalId": from }))?;
        if list["outcome"] != "ok" || !list["terminals"].is_array() { return Err("Cannot list connected agents".into()); }
        // Deliberately omit accountRoster and sandboxSecrets from the answer.
        let pick = |t: &Value, keys: &[&str]| Value::Object(keys.iter().filter_map(|k| t.get(*k).map(|v| (k.to_string(), v.clone()))).collect());
        let or_empty = |k: &str| if list[k].is_null() { json!([]) } else { list[k].clone() };
        let mut out = Map::new();
        if let Some(me) = list.get("self") { out.insert("you".into(), me.clone()); }
        out.insert("agents".into(), list["terminals"].as_array().unwrap().iter().map(|t| pick(t, &["id", "name", "agentType", "running", "role"])).collect());
        out.insert("notes".into(), or_empty("notes"));
        out.insert("portals".into(), or_empty("portals"));
        out.insert("links".into(), or_empty("links"));
        out.insert("farPeers".into(), list["farPeers"].as_array().map(|a| a.iter().map(|t| pick(t, &["id", "name", "address", "running"])).collect()).unwrap_or(json!([])));
        Ok(Value::Object(out))
    }
    fn resolve(&self, from: Option<&Value>, name: Option<&Value>) -> Result<Map<String, Value>, String> {
        self.caller(from)?;
        let name = text(name, 1024)?;
        let result = self.q("resolveTarget", json!({ "fromTerminalId": from, "name": name }))?;
        // Own (owner request 2026-11-19, BUGS #61): a linked group answers with the names of its terminals.
        if result["outcome"] == "group" { return Ok(Map::from_iter([("members".into(), result["members"].clone())])); }
        if result["outcome"] != "ok" || !result["connectionId"].is_string() {
            return Err(format!("Target unavailable: {}", result["outcome"].as_str().map_or_else(|| if result["outcome"].is_null() { "invalid".to_string() } else { result["outcome"].to_string() }, str::to_string)));
        }
        let mut terminal = self.caller(result.get("terminalId"))?;
        if Some(terminal["id"].as_str().unwrap().to_string()) == key(from).ok() { return Err("Cannot message the same terminal".into()); }
        terminal.insert("connectionId".into(), result["connectionId"].clone());
        terminal.insert("agentType".into(), result["agentType"].clone());
        Ok(terminal)
    }
    pub fn check(&self, from: Option<&Value>, name: Option<&Value>, lines: Option<&Value>) -> Result<Value, String> {
        let target = self.resolve(from, name)?;
        if target.contains_key("members") { return Err(format!("{} is a group: see shows its cards", name.map_or(Value::Null, Value::clone))); }
        let result = self.q("visibleContent", json!({ "terminalId": target["id"], "lines": lines }))?;
        if !result["text"].is_string() { return Err("Target output is unavailable".into()); }
        self.pulse(self.caller(from)?["id"].as_str().unwrap_or_default(), target.get("connectionId"));
        Ok(json!({ "name": target.get("name"), "text": result["text"], "running": result["processRunning"] == true, "completed": false }))
    }
    pub fn note(&self, from: Option<&Value>, request: &Value) -> Result<Value, String> {
        self.caller(from)?;
        let target_name = text(request.get("target"), 1024)?;
        let op = request["operation"].as_str().filter(|o| ["read", "write", "edit"].contains(o)).ok_or("Unsupported note operation")?;
        let target = self.q("resolveNote", json!({ "fromTerminalId": from, "name": target_name }))?;
        if target["outcome"] != "ok" || !target["workspaceId"].is_string() || !target["fileName"].is_string() { return Err("Note unavailable or not connected".into()); }
        let mut params = json!({ "workspaceId": target["workspaceId"], "fileName": target["fileName"] });
        if op != "read" {
            if crate::truthy(target.get("isContentLocked")) { return Err("Note is locked".into()); }
            let by_line = op == "edit" && request["lines"].is_array();
            let values: Vec<&Value> = if by_line { vec![&request["replacement"]] } else if op == "edit" { vec![&request["content"], &request["replacement"]] } else { vec![&request["content"]] };
            for v in values { if !v.as_str().is_some_and(|s| s.len() <= 262144 && !s.contains('\0')) { return Err("Invalid note text".into()); } }
            if by_line {
                // Own (owner item 55, 2026-11-19): lines as `note read` numbers them, replaced by the new text ("" removes them).
                let range: Vec<u64> = request["lines"].as_array().unwrap().iter().filter_map(Value::as_u64).collect();
                if !matches!(range[..], [a, b] if a >= 1 && b >= a) { return Err("Invalid line range".into()); }
                params["lines"] = json!(range);
                params["new"] = request["replacement"].clone();
            } else if op == "write" { params["content"] = request["content"].clone(); } else {
                if request["content"].as_str().unwrap().is_empty() { return Err("Empty search text".into()); }
                params["old"] = request["content"].clone();
                params["new"] = request["replacement"].clone();
            }
        }
        let result = self.q(match op { "read" => "noteRead", "write" => "noteWrite", _ => "noteEdit" }, params)?;
        if op == "read" {
            let text = result["text"].as_str().ok_or("Note read failed")?;
            return Ok(json!({ "text": numbered(text, request["offset"].as_u64().unwrap_or(1) as usize, request["limit"].as_u64().map_or(2000, |n| n as usize), &target_name) }));
        }
        if result["outcome"] != "ok" {
            let why = match result["outcome"].as_str() {
                Some("ambiguous") => format!("the text is on lines {}; include more of it or use --lines", result["lines"].as_array().map(|l| l.iter().map(Value::to_string).collect::<Vec<_>>().join(", ")).unwrap_or_default()),
                Some("notFound") => "the text is not in the note (note read shows it)".into(),
                Some("outOfRange") => format!("the note has {} lines", result["lineCount"]),
                other => other.unwrap_or("invalid").into(),
            };
            return Err(format!("Note change refused: {why}"));
        }
        Ok(json!({ "status": "saved" }))
    }

    /// Own (owner request 2026-11-20, BUGS #113): something crossed link `connection` and settled at once (a `/command`,
    /// `--raw`, `check`): the canvas lights it for a moment, as it does a pending request.
    /// Own (BUGS #141): `from` is the terminal it left, so the canvas runs the animation from that end.
    fn pulse(&self, from: &str, connection: Option<&Value>) {
        if let Some(c) = connection.filter(|c| c.is_string()) {
            (self.emit)(json!({ "type": "transferActive", "payload": { "connectionId": c, "active": true, "pulse": true, "from": from } }));
        }
    }
    fn publish(&self, st: &State) {
        let asks: Map<String, Value> = st.requests.iter().filter(|r| r.status == "pending").map(|r| (r.id.clone(), json!({ "fromTerminalId": r.from, "toTerminalId": r.to }))).collect();
        (self.emit)(json!({ "type": "asksInFlight", "payload": { "asks": asks } }));
    }
    fn finish(&self, st: &mut State, at: usize, status: &'static str, output: &str) -> Result<Value, String> {
        if st.requests[at].status != "pending" { return Err("Request already settled".into()); }
        let r = &mut st.requests[at];
        r.cancel = None;
        r.status = status;
        let mut result = json!({ "requestId": r.id, "status": status, "from": r.target_name });
        result[if status == "answered" { "output" } else { "error" }] = json!(output);
        r.result = result.clone();
        // Own (owner report 2026-12-08, BUGS #533: a DevOps review never came back): the answer to an `--async` ask that no
        // `wait` takes is typed into the asker's terminal, as a message is; it was kept where nobody read it.
        if status == "answered" && !r.waited && r.waiters.is_empty() {
            let text = format!("{}:
{output}", r.target_name.as_str().unwrap_or("undefined"));
            let (me, to) = (self.me.clone(), r.from.clone());
            std::thread::spawn(move || if let Some(me) = me.upgrade() { let _ = me.q("deliverPrompt", json!({ "terminalId": to, "text": text })); });
        }
        for w in r.waiters.drain(..) { let _ = w.send(result.clone()); }
        r.expires = Some(Instant::now() + self.timeout);
        let (connection, asker, replier) = (r.connection_id.clone(), r.from.clone(), r.to.clone());
        self.publish(st);
        let pending = st.requests.iter().any(|r| r.status == "pending" && r.connection_id == connection);
        // Own (BUGS #141): an answer travels back, from the one that answered to the one that asked.
        if status == "answered" {
            (self.emit)(json!({ "type": "transferActive", "payload": { "connectionId": connection, "active": pending, "from": replier, "to": asker, "reply": true } }));
        } else if !pending {
            (self.emit)(json!({ "type": "transferActive", "payload": { "connectionId": connection, "active": false } }));
        }
        Ok(result)
    }
    fn find(st: &State, id: Option<&Value>) -> Option<usize> { let id = id?.as_str()?; st.requests.iter().position(|r| r.id == id) }

    pub fn ask(&self, from: Option<&Value>, name: Option<&Value>, message: Option<&Value>, wait: bool, raw: bool) -> Result<Value, String> {
        let message = if raw {
            message.and_then(Value::as_str).filter(|m| !m.is_empty() && m.len() <= 65536 && !m.contains('\0')).ok_or("Invalid raw input")?.to_string()
        } else { text(message, 65536)? };
        let caller = self.caller(from)?;
        let target = self.resolve(from, name)?;
        // Own (BUGS #61): a group gets the message in each of its terminals, each a message of its own; one row each.
        if let Some(members) = target.get("members").and_then(Value::as_array) {
            if members.is_empty() { return Err(format!("No terminal in the group {}", name.map_or(Value::Null, Value::clone))); }
            return self.fan_out(from, members.iter().map(|m| (m.as_str().unwrap_or("").to_string(), json!(message))).collect(), wait, raw);
        }
        let (caller_id, target_id) = (caller["id"].as_str().unwrap().to_string(), target["id"].as_str().unwrap().to_string());
        if !raw {
            let mut st = self.lock();
            let reverse: Vec<usize> = (0..st.requests.len()).filter(|i| { let r = &st.requests[*i]; r.status == "pending" && r.from == target_id && r.to == caller_id }).collect();
            if reverse.len() == 1 {
                let id = st.requests[reverse[0]].id.clone();
                self.finish(&mut st, reverse[0], "answered", &message)?;
                return Ok(json!({ "status": "replied", "requestId": id }));
            }
            if reverse.len() > 1 { return Err("Several requests are pending: use reply <requestId> <text>".into()); }
        }
        let content = self.q("visibleContent", json!({ "terminalId": target_id }))?;
        if content["isUnloaded"] == true { return Err("Target terminal is unloaded (the person must load it)".into()); }
        if content["processRunning"] != true { return Err("Target terminal is not running".into()); }
        if raw {
            (self.emit)(json!({ "type": "ptyWrite", "payload": { "terminalId": target_id, "dataBase64": b64_encode(message.as_bytes()) } }));
            self.pulse(&caller_id, target.get("connectionId"));
            return Ok(json!({ "status": "sent", "acknowledgement": false }));
        }
        let has_receiver = self.lock().receivers.iter().any(|r| r.0 == target_id);
        // The target's program as the host resolved it (a terminal of a linked group is in no listing of the caller).
        if !has_receiver && target.get("agentType").is_none_or(|t| t.is_null() || t == "genericShell") {
            return Err("Shell targets must run orkestri receive; use --raw only for intentional terminal input".into());
        }
        // Own (benchmark 2026-11-20): a message that starts with `/` is a command for the agent's program (`/clear`,
        // `/pickup @task`): typed as it is, alone, once the program takes input, with no sender line and no reply line,
        // which would make it a prompt. A command has no reply to wait for; own (owner request 2026-11-20): the call
        // returns when the turn it starts ends (`turn_end`), as Maestri's does, so the sender need not poll `check`.
        if !has_receiver && message.starts_with('/') {
            let typed = self.q("deliverPrompt", json!({ "terminalId": target_id, "text": message }))?;
            if typed["delivered"] != true { return Err(format!("Not delivered: {}", typed["error"].as_str().unwrap_or("refused"))); }
            self.pulse(&caller_id, target.get("connectionId"));
            return Ok(if wait { self.turn_end(&target_id) } else { json!({ "status": "sent", "acknowledgement": false }) });
        }
        let mut st = self.lock();
        if st.requests.len() >= 256 { return Err("Too many pending or recent messages".into()); }
        // A short id: the receiving agent types it in its reply, so every character costs tokens.
        let id = loop { let id = crate::hex(&crate::random_bytes(4)); if Self::find(&st, Some(&json!(id))).is_none() { break id } };
        let (cancel, cancelled) = channel::<()>();
        let connection_id = target["connectionId"].as_str().unwrap().to_string();
        st.requests.push(Req { id: id.clone(), from: caller_id.clone(), to: target_id.clone(), target_name: target.get("name").cloned().unwrap_or(Value::Null), connection_id: connection_id.clone(),
            status: "pending", result: Value::Null, waiters: vec![], cancel: Some(cancel), expires: None, waited: wait });
        let (me, timer_id, timeout) = (self.me.clone(), id.clone(), self.timeout);
        std::thread::spawn(move || {
            if cancelled.recv_timeout(timeout) != Err(RecvTimeoutError::Timeout) { return; }
            let Some(me) = me.upgrade() else { return };
            let mut st = me.lock();
            if let Some(at) = st.requests.iter().position(|r| r.id == timer_id) { let _ = me.finish(&mut st, at, "timedOut", "No explicit reply received; use check to inspect output"); }
        });
        self.publish(&st);
        (self.emit)(json!({ "type": "transferActive", "payload": { "connectionId": connection_id, "active": true, "from": caller_id, "to": target_id } }));
        let envelope = json!({ "requestId": id, "from": caller.get("name"), "fromTerminalId": caller_id, "text": message });
        // The receiver seen before the check of the target's program is the one served, as in the JS.
        match st.receivers.iter().position(|r| r.0 == target_id).filter(|_| has_receiver) {
            Some(at) => { let (_, receiver) = st.receivers.remove(at); let _ = receiver.tx.send(Ok(envelope)); }
            // Own (owner report 51, 2026-11-19): typed into the target by the host once its program takes input (a terminal
            // still starting is waited for). A message that cannot be typed settles the request as failed at once: the JS
            // only logged it, and the sender waited the whole timeout for a message nobody got.
            None => {
                let text = format!("{}:\n{message}\n\nResponda: orkestri reply {id} \"...\"", caller.get("name").and_then(Value::as_str).unwrap_or("undefined"));
                let (me, rid, to) = (self.me.clone(), id.clone(), target_id.clone());
                std::thread::spawn(move || {
                    let Some(me) = me.upgrade() else { return };
                    let refused = match me.q("deliverPrompt", json!({ "terminalId": to, "text": text })) {
                        Ok(r) if r["delivered"] == true => return,
                        Ok(r) => r["error"].as_str().unwrap_or("refused").to_string(),
                        Err(e) => e,
                    };
                    let mut st = me.lock();
                    if let Some(at) = st.requests.iter().position(|r| r.id == rid) { let _ = me.finish(&mut st, at, "failed", &format!("Not delivered: {refused}")); }
                });
            }
        }
        drop(st);
        if wait { self.wait(Some(&json!(caller_id)), Some(&json!(id))) } else { Ok(json!({ "status": "queued", "requestId": id, "acknowledgement": false })) }
    }
    /// Waits for the turn a typed command started: the agent is done once its terminal has written nothing for `SETTLE_MS`
    /// (while it works its spinner keeps moving), and never before that long after the typing. A command with no turn
    /// (`/clear`) settles the same way. `sent` when the host cannot tell; `timedOut` after `self.timeout`.
    /// ponytail: silence is the sign, so a permission prompt reads as ended; the agent's own Stop hook would be exact.
    fn turn_end(&self, target_id: &str) -> Value {
        const SETTLE_MS: u64 = 3000;
        let start = Instant::now();
        loop {
            let quiet = self.q("visibleContent", json!({ "terminalId": target_id, "lines": 1 })).ok().and_then(|c| c["quietMs"].as_u64());
            let Some(quiet) = quiet else { return json!({ "status": "sent", "acknowledgement": false }) };
            let waited = start.elapsed();
            if quiet >= SETTLE_MS && waited >= Duration::from_millis(SETTLE_MS) { return json!({ "status": "done", "seconds": waited.as_secs() }); }
            if waited >= self.timeout { return json!({ "status": "timedOut", "error": format!("still working after {} s: check it, or read its note", self.timeout.as_secs()) }); }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    /// Asks every (name, message) at once, each as one `ask`: one row `{ name, status, ... }` per target in order, the rows
    /// of a group (BUGS #61) in its place.
    fn fan_out(&self, from: Option<&Value>, entries: Vec<(String, Value)>, wait: bool, raw: bool) -> Result<Value, String> {
        let me = self.me.upgrade().ok_or("Core stopped")?;
        let handles: Vec<_> = entries.into_iter().map(|(name, message)| {
            let (me, from) = (me.clone(), from.cloned());
            std::thread::spawn(move || {
                let mut out = json!({ "name": name });
                match me.ask(from.as_ref(), Some(&json!(name)), Some(&message), wait, raw) {
                    Ok(Value::Object(r)) => out.as_object_mut().unwrap().extend(r),
                    Ok(Value::Array(rows)) => return rows,
                    Ok(_) => {}
                    Err(e) => { out["status"] = json!("failed"); out["error"] = json!(e); }
                }
                vec![out]
            })
        }).collect();
        Ok(Value::Array(handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()))
    }
    pub fn wait(&self, from: Option<&Value>, id: Option<&Value>) -> Result<Value, String> {
        let caller = self.caller(from)?;
        let mut st = self.lock();
        let at = Self::find(&st, id).filter(|at| st.requests[*at].from == caller["id"]).ok_or("Request not owned by this caller")?;
        if st.requests[at].status != "pending" { return Ok(st.requests[at].result.clone()); }
        let (tx, rx) = channel();
        st.requests[at].waiters.push(tx);
        drop(st);
        rx.recv().map_err(|_| "Core stopped".into())
    }
    pub fn reply(&self, from: Option<&Value>, id: Option<&Value>, message: Option<&Value>) -> Result<Value, String> {
        let message = text(message, 65536)?;
        let caller = self.caller(from)?;
        let mut st = self.lock();
        let at = Self::find(&st, id).filter(|at| st.requests[*at].to == caller["id"]).ok_or("Reply does not belong to this terminal")?;
        self.finish(&mut st, at, "answered", &message)?;
        Ok(json!({ "status": "replied", "requestId": id }))
    }
    pub fn receive(&self, from: Option<&Value>) -> Result<Value, String> {
        let caller = self.caller(from)?;
        let id = caller["id"].as_str().unwrap().to_string();
        let (tx, rx): (Sender<Result<Value, String>>, Receiver<_>) = channel();
        let token = {
            let mut st = self.lock();
            if st.receivers.iter().any(|r| r.0 == id) { return Err("This terminal already has a receiver".into()); }
            st.next += 1;
            let token = st.next;
            st.receivers.push((id.clone(), Receiver_ { token, tx }));
            token
        };
        match rx.recv_timeout(self.timeout) {
            Ok(r) => r,
            Err(_) => {
                let mut st = self.lock();
                match st.receivers.iter().position(|r| r.0 == id && r.1.token == token) {
                    Some(at) => { st.receivers.remove(at); Err("No message received".into()) }
                    None => rx.try_recv().unwrap_or(Err("No message received".into())),
                }
            }
        }
    }
    pub fn cancel_receive(&self, from: Option<&str>) {
        let Some(from) = from.map(str::to_lowercase) else { return };
        let mut st = self.lock();
        if let Some(at) = st.receivers.iter().position(|r| r.0 == from) { let (_, r) = st.receivers.remove(at); let _ = r.tx.send(Err("Receiver disconnected".into())); }
    }
    pub fn cancel(&self, from: Option<&Value>, id: Option<&Value>) -> Result<Value, String> {
        let caller = self.caller(from)?;
        let mut st = self.lock();
        let at = Self::find(&st, id).filter(|at| st.requests[*at].from == caller["id"]).ok_or("Request not owned by this caller")?;
        self.finish(&mut st, at, "cancelled", "Cancelled by sender")
    }

    /// One pipe request (`interagent.handle`).
    pub fn handle(&self, request: &Value) -> Result<Value, String> {
        let from = request.get("fromTerminalId");
        let method = request["method"].as_str().unwrap_or("");
        if ["recruit", "preset", "connect", "dismiss", "role", "noteCreate", "portalCreate", "chatSay", "chatRecall"].contains(&method) {
            self.caller(from)?;
            let route = crate::management::route(method, request.get("input").unwrap_or(&Value::Null))?;
            let body = route.get("body").map_or(String::new(), Value::to_string);
            let result = self.q("httpRoute", json!({ "method": route["method"], "path": route["path"], "headers": { "x-terminal-id": from, "content-type": "application/json" }, "bodyBase64": b64_encode(body.as_bytes()) }))?;
            let status = crate::safe_int(&result["status"]).ok_or("Invalid management response")?;
            let body = result["body"].as_str().ok_or("Invalid management response")?;
            if !(200..300).contains(&status) { return Err(body.into()); }
            return Ok(result);
        }
        match method {
            "list" => self.list(from),
            "check" => self.check(from, request.get("target"), request.get("lines")),
            "note" => self.note(from, request),
            "ask" => self.ask(from, request.get("target"), request.get("text"), request.get("wait") != Some(&json!(false)), request.get("raw") == Some(&json!(true))),
            "askBatch" => {
                let entries = request.get("messages").and_then(Value::as_object).ok_or("Expected a target-to-message object")?;
                if entries.is_empty() || entries.len() > 16 { return Err("Batch must contain 1–16 targets".into()); }
                for (name, message) in entries { text(Some(&json!(name)), 1024)?; text(Some(message), 65536)?; }
                self.fan_out(from, entries.iter().map(|(n, m)| (n.clone(), m.clone())).collect(), true, false)
            }
            "reply" => self.reply(from, request.get("requestId"), request.get("text")),
            "wait" => self.wait(from, request.get("requestId")),
            "receive" => self.receive(from),
            // Own (BUGS #115): a file (`open`, its path in `target`) or a picture of the screen (`shot`) put on the canvas.
            // Own (BUGS #393): an installed app's window card beside the caller (`app`, its name in `target`).
            "app" => {
                self.caller(from)?;
                text(request.get("target"), 120)?;
                if request.get("file").is_some_and(|f| !f.is_null()) { text(request.get("file"), 1024)?; }
                let r = self.q("appOp", request.clone())?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None if r["text"].is_string() => Ok(r), None => Err("Invalid answer".into()) }
            }
            // Own (BUGS #581): the prompt of the caller's role; the host keeps it in the preferences and the role's files.
            "prompt" => {
                self.caller(from)?;
                let r = self.q("promptOp", request.clone())?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None if r["text"].is_string() => Ok(r), None => Err("Invalid answer".into()) }
            }
            // Own (BUGS #566): the caller's own panel; the host keeps it on its terminal.
            "mod" => {
                self.caller(from)?;
                let r = self.q("modOp", request.clone())?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None if r["text"].is_string() => Ok(r), None => Err("Invalid answer".into()) }
            }
            "open" | "shot" => {
                self.caller(from)?;
                if method == "open" { text(request.get("target"), 1024)?; }
                let r = self.q("openOp", request.clone())?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None if r["text"].is_string() => Ok(r), None => Err("Invalid answer".into()) }
            }
            // Own (owner report 51/52): the host resolves the name among what is linked to the caller and answers `{ text }`.
            // Own (BUGS #66): `code` the same way, to a linked app card's program.
            // Own (BUGS #75): `cell` the same way, to the notebook cells linked to the caller.
            // Own (BUGS #116): `draw` the same way, to the caller's drawing board.
            // Own (BUGS #194, #201): `card` the same way, to a linked list card (tasks, checklist, calendar).
            "portal" | "see" | "code" | "cell" | "draw" | "card" => {
                self.caller(from)?;
                text(request.get("target"), 1024)?;
                let r = self.q(match method { "see" => "see", "code" => "codeOp", "cell" => "cellOp", "draw" => "drawOp", "card" => "cardOp", _ => "portalOp" }, request.clone())?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None if r["text"].is_string() => Ok(r), None => Err("Invalid answer".into()) }
            }
            // Own (BUGS #239): whether the owner lets agents use the computer (the command itself runs in the agent's process).
            "computer" => {
                self.caller(from)?;
                let r = self.q("computerOp", json!({}))?;
                match r["error"].as_str() { Some(e) => Err(e.into()), None => Ok(r) }
            }
            "cancel" => self.cancel(from, request.get("requestId")),
            _ => Err("Unsupported inter-agent command".into()),
        }
    }

    pub fn close(&self) {
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        for (_, r) in st.receivers.drain(..) { let _ = r.tx.send(Err("Core stopped".into())); }
        for at in 0..st.requests.len() { if st.requests[at].status == "pending" { let _ = self.finish(&mut st, at, "cancelled", "Core stopped"); } }
        st.requests.clear();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub const A: &str = "00000000-0000-4000-8000-000000000001";
    pub const B: &str = "00000000-0000-4000-8000-000000000002";
    const C: &str = "00000000-0000-4000-8000-000000000003";
    pub type Frames = Arc<Mutex<Vec<Value>>>;

    pub fn broker_with(timeout_ms: u64, terminals: Value, query: impl Fn(&str, &Value) -> Value + Send + Sync + 'static) -> (Arc<Broker>, Frames) {
        let frames: Frames = Arc::default();
        let f = frames.clone();
        let registry = json!({ "workspaces": [{ "id": "w", "terminals": terminals }] });
        let typed = frames.clone();
        // The host's typing of a message is recorded as a `deliverPrompt` frame and succeeds unless `query` answers it.
        let ask = move |m: &str, p: Value| {
            if m != "deliverPrompt" { return Ok(query(m, &p)); }
            typed.lock().unwrap().push(json!({ "type": "deliverPrompt", "payload": p }));
            Ok(Some(query(m, &p)).filter(|r| !r.is_null()).unwrap_or(json!({ "delivered": true })))
        };
        let b = Broker::new(Arc::new(ask), Arc::new(move |frame| f.lock().unwrap().push(frame)), Arc::new(move || registry.clone()), Duration::from_millis(timeout_ms));
        (b, frames)
    }
    /// The text typed into the target for the last message (the host types it on a thread of its own).
    pub fn typed(frames: &Frames) -> Value {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(f) = frames.lock().unwrap().iter().rev().find(|f| f["type"] == "deliverPrompt") { return f["payload"].clone(); }
            assert!(Instant::now() < end, "nothing typed");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn fixture(timeout_ms: u64) -> (Arc<Broker>, Frames) {
        broker_with(timeout_ms, json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Receiver" }, { "id": C, "name": "Unconnected" }]), |m, p| match m {
            "resolveTarget" if p["name"] == "Receiver" && p["fromTerminalId"] == A => json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": "codex" }),
            "resolveTarget" if p["name"] == "Sender" && p["fromTerminalId"] == B => json!({ "outcome": "ok", "terminalId": A, "connectionId": "link", "agentType": "codex" }),
            "resolveTarget" => json!({ "outcome": "unreachable" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "live output" }),
            "listReachable" => json!({ "outcome": "ok", "self": { "name": "Sender" }, "terminals": [{ "id": B, "name": "Receiver", "agentType": "codex", "running": true }], "notes": [], "accountRoster": "SECRET", "sandboxSecrets": "SECRET" }),
            _ => Value::Null,
        })
    }
    pub fn s(v: &str) -> Value { json!(v) }

    #[test]
    fn explicit_reply_settles_once_and_stranger_cannot_answer() {
        let (b, frames) = fixture(30000);
        let queued = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("question")), false, false).unwrap();
        assert_eq!(queued["status"], "queued");
        let id = queued["requestId"].as_str().unwrap().to_string();
        let prompt = typed(&frames);
        assert_eq!(prompt["terminalId"], B);
        let text = prompt["text"].as_str().unwrap();
        assert_eq!(text.matches(&id).count(), 1);
        assert_eq!(id.len(), 8, "a short id: the agent types it");
        assert_eq!(text, format!("Sender:\nquestion\n\nResponda: orkestri reply {id} \"...\""));
        let b2 = b.clone();
        let idv = s(&id);
        let waiting = std::thread::spawn(move || b2.wait(Some(&s(A)), Some(&idv)));
        assert!(b.reply(Some(&s(C)), Some(&s(&id)), Some(&s("wrong"))).unwrap_err().contains("does not belong"));
        std::thread::sleep(Duration::from_millis(20));
        b.reply(Some(&s(B)), Some(&s(&id)), Some(&s("answer"))).unwrap();
        assert_eq!(waiting.join().unwrap().unwrap(), json!({ "requestId": id, "status": "answered", "from": "Receiver", "output": "answer" }));
        assert!(b.reply(Some(&s(B)), Some(&s(&id)), Some(&s("duplicate"))).unwrap_err().contains("settled"));
        assert_eq!(frames.lock().unwrap().last().unwrap()["payload"]["active"], false);
        // BUGS #141: the message names the end it left; its answer comes back from the one that answered; a pulse names its sender.
        let ways = || frames.lock().unwrap().iter().filter(|f| f["type"] == "transferActive").map(|f| (f["payload"]["from"].clone(), f["payload"]["to"].clone())).collect::<Vec<_>>();
        assert_eq!(ways(), [(s(A), s(B)), (s(B), s(A))]);
        assert_eq!(b.check(Some(&s(A)), Some(&s("Receiver")), None).unwrap()["completed"], false);
        assert_eq!(ways().last(), Some(&(s(A), Value::Null)));
        assert!(!b.list(Some(&s(A))).unwrap().to_string().contains("SECRET"));
        b.close();
    }

    #[test]
    fn receive_inbox_and_reverse_ask_return_real_messages() {
        let (b, frames) = fixture(30000);
        let b1 = b.clone();
        let receive = std::thread::spawn(move || b1.receive(Some(&s(B))));
        while b.receivers() == 0 { std::thread::sleep(Duration::from_millis(2)); }
        let b2 = b.clone();
        let answer = std::thread::spawn(move || b2.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("hello")), true, false));
        assert_eq!(receive.join().unwrap().unwrap()["text"], "hello");
        assert!(!frames.lock().unwrap().iter().any(|f| f["type"] == "deliverPrompt"));
        assert_eq!(b.ask(Some(&s(B)), Some(&s("Sender")), Some(&s("world")), true, false).unwrap()["status"], "replied");
        assert_eq!(answer.join().unwrap().unwrap()["output"], "world");
        // BUGS #533: the answer to an `--async` ask, by a reply or by an ask back, is typed into the asker.
        let queued = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("review this")), false, false).unwrap();
        while frames.lock().unwrap().iter().filter(|f| f["type"] == "deliverPrompt").count() < 1 { std::thread::sleep(Duration::from_millis(2)); }
        assert_eq!(b.ask(Some(&s(B)), Some(&s("Sender")), Some(&s("APROVADO")), false, false).unwrap(), json!({ "status": "replied", "requestId": queued["requestId"] }));
        let end = Instant::now() + Duration::from_secs(5);
        while frames.lock().unwrap().iter().filter(|f| f["type"] == "deliverPrompt").count() < 2 { assert!(Instant::now() < end, "the answer was not typed"); std::thread::sleep(Duration::from_millis(2)); }
        assert_eq!(typed(&frames), json!({ "terminalId": A, "text": "Receiver:
APROVADO" }));
        assert!(b.ask(Some(&s(A)), Some(&s("Unconnected")), Some(&s("denied")), true, false).unwrap_err().contains("unreachable"));
        assert!(b.ask(Some(&s("missing")), Some(&s("Receiver")), Some(&s("denied")), true, false).unwrap_err().contains("terminal id"));
        b.close();
    }

    #[test]
    fn timeout_and_cancel_never_invent_an_answer() {
        let (b, frames) = fixture(20);
        let result = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("question")), true, false).unwrap();
        assert_eq!(result["status"], "timedOut");
        assert!(result.get("output").is_none());
        typed(&frames);
        assert_eq!(frames.lock().unwrap().iter().filter(|f| f["type"] == "deliverPrompt").count(), 1);
        let next = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("next")), false, false).unwrap();
        assert_eq!(b.cancel(Some(&s(A)), Some(&next["requestId"])).unwrap()["status"], "cancelled");
        b.close();
    }

    // Bug 51 (owner, 2026-11-19): a message the host could not type (the target stopped while it started) is reported to
    // the waiting sender at once, with the reason, instead of after the whole timeout.
    #[test]
    fn a_message_that_cannot_be_typed_fails_at_once_with_its_reason() {
        let (b, _) = broker_with(30000, json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Receiver" }]), |m, _| match m {
            "resolveTarget" => json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": "claude" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "" }),
            "listReachable" => json!({ "outcome": "ok", "terminals": [{ "id": B, "name": "Receiver", "agentType": "claude" }] }),
            "deliverPrompt" => json!({ "delivered": false, "error": "the terminal stopped" }),
            _ => Value::Null,
        });
        let started = Instant::now();
        let r = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("hi")), true, false).unwrap();
        assert_eq!((r["status"].clone(), r["error"].clone()), (json!("failed"), json!("Not delivered: the terminal stopped")));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(b.pending(), 0);
        b.close();
    }

    // BUGS #61 (owner, 2026-11-19): an ask of a linked group is typed into every terminal of it, each a message of its own
    // with its own reply; the sender gets one line per terminal. `check` of a group points to `see`.
    #[test]
    fn an_ask_of_a_group_reaches_each_of_its_terminals() {
        let (b, frames) = broker_with(30000, json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Beta" }, { "id": C, "name": "Gama" }]), |m, p| match m {
            "resolveTarget" if p["name"] == "Equipe" => json!({ "outcome": "group", "name": "Equipe", "members": ["Beta", "Gama"] }),
            "resolveTarget" => json!({ "outcome": "ok", "terminalId": if p["name"] == "Beta" { B } else { C }, "connectionId": "lg", "agentType": "claude" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "" }),
            _ => Value::Null,
        });
        let rows = b.ask(Some(&s(A)), Some(&s("Equipe")), Some(&s("oi")), false, false).unwrap();
        assert_eq!(rows.as_array().unwrap().iter().map(|r| (r["name"].clone(), r["status"].clone())).collect::<Vec<_>>(), [(s("Beta"), s("queued")), (s("Gama"), s("queued"))]);
        let end = Instant::now() + Duration::from_secs(5);
        while frames.lock().unwrap().iter().filter(|f| f["type"] == "deliverPrompt").count() < 2 { assert!(Instant::now() < end); std::thread::sleep(Duration::from_millis(2)); }
        let typed: Vec<Value> = frames.lock().unwrap().iter().filter(|f| f["type"] == "deliverPrompt").map(|f| f["payload"]["terminalId"].clone()).collect();
        assert!(typed.contains(&s(B)) && typed.contains(&s(C)));
        for (r, who) in rows.as_array().unwrap().iter().zip([B, C]) { b.reply(Some(&s(who)), Some(&r["requestId"]), Some(&s(&format!("ok {who}")))).unwrap(); }
        let answered: Vec<Value> = rows.as_array().unwrap().iter().map(|r| b.wait(Some(&s(A)), Some(&r["requestId"])).unwrap()["output"].clone()).collect();
        assert_eq!(answered, [s(&format!("ok {B}")), s(&format!("ok {C}"))]);
        assert_eq!(crate::cli::format("ask", &json!([{ "name": "Beta", "status": "answered", "output": "sim" }, { "name": "Gama", "status": "answered", "output": "não" }])), "[Beta] sim\n[Gama] não");
        assert!(b.check(Some(&s(A)), Some(&s("Equipe")), None).unwrap_err().contains("is a group"));
        b.close();
    }

    // Own (benchmark 2026-11-20): a slash command reaches the agent's program as typed, alone, and settles once typed.
    #[test]
    fn a_slash_command_is_typed_as_it_is_and_settles_once_typed() {
        let (b, frames) = fixture(30000);
        let sent = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/pickup @bench-o-x")), true, false).unwrap();
        assert_eq!(sent, json!({ "status": "sent", "acknowledgement": false }));
        assert_eq!(typed(&frames), json!({ "terminalId": B, "text": "/pickup @bench-o-x" }));
        assert_eq!(b.pending(), 0, "no request waits for an answer");
        assert_eq!(crate::cli::format("ask", &sent), "sent");
        let rows = b.handle(&json!({ "method": "askBatch", "fromTerminalId": A, "messages": { "Receiver": "/clear" } })).unwrap();
        assert_eq!(rows, json!([{ "name": "Receiver", "status": "sent", "acknowledgement": false }]));
        b.close();
        let (b, _) = broker_with(30000, json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Receiver" }]), |m, _| match m {
            "resolveTarget" => json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": "claudeCode" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "" }),
            "deliverPrompt" => json!({ "delivered": false, "error": "the terminal stopped" }),
            _ => Value::Null,
        });
        assert_eq!(b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/clear")), true, false).unwrap_err(), "Not delivered: the terminal stopped");
        b.close();
    }

    // BUGS #113 (owner, 2026-11-20): what crosses a link and settles at once (a `/command`, `--raw`, `check`) tells the
    // canvas so (a pulse of transferActive), as a pending request does; a refused one tells nothing.
    #[test]
    fn what_crosses_a_link_at_once_pulses_it() {
        let (b, frames) = fixture(30000);
        let pulses = || frames.lock().unwrap().iter().filter(|f| f["type"] == "transferActive" && f["payload"]["pulse"] == true).map(|f| f["payload"]["connectionId"].clone()).collect::<Vec<_>>();
        b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/clear")), false, false).unwrap();
        b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("y\r")), false, true).unwrap();
        b.check(Some(&s(A)), Some(&s("Receiver")), None).unwrap();
        assert_eq!(pulses(), [s("link"), s("link"), s("link")]);
        assert!(b.ask(Some(&s(A)), Some(&s("Unconnected")), Some(&s("/clear")), false, false).is_err());
        assert_eq!(pulses().len(), 3);
        b.close();
    }

    // Own (owner request 2026-11-20): a typed command returns when the agent's turn ends: its terminal silent for 3 s.
    #[test]
    fn a_slash_command_returns_when_the_turn_ends() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let quiet = Arc::new(AtomicU64::new(0));
        let q = quiet.clone();
        let terminals = json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Receiver" }]);
        let (b, _) = broker_with(30000, terminals.clone(), move |m, _| match m {
            "resolveTarget" => json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": "claudeCode" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "", "quietMs": q.load(Ordering::SeqCst) }),
            _ => Value::Null,
        });
        let (b2, started) = (b.clone(), Instant::now());
        let call = std::thread::spawn(move || b2.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/handoff @x")), true, false));
        // Working: the spinner writes all the time, so quiet stays small however long it takes.
        std::thread::sleep(Duration::from_millis(3600));
        assert!(!call.is_finished(), "still working");
        quiet.store(3500, Ordering::SeqCst);
        let done = call.join().unwrap().unwrap();
        assert_eq!(done["status"], "done");
        assert!(started.elapsed() >= Duration::from_millis(3000));
        assert_eq!(crate::cli::format("ask", &done), format!("done after {} s", done["seconds"]));
        assert_eq!(b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/clear")), false, false).unwrap()["status"], "sent", "--async returns once typed");
        b.close();
        // A long turn gives up at the timeout and says so.
        let (b, _) = broker_with(200, terminals, |m, _| match m {
            "resolveTarget" => json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": "claudeCode" }),
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "", "quietMs": 5 }),
            _ => Value::Null,
        });
        let r = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("/handoff @x")), true, false).unwrap();
        assert_eq!(r["status"], "timedOut");
        b.close();
    }

    // names.test.cjs: the reply command of a delivered message, parsed by the CLI, settles that very request.
    #[test]
    fn delivered_reply_command_settles_the_request_and_shell_is_refused() {
        let terminals = json!([{ "id": A, "name": "Sender" }, { "id": B, "name": "Receiver" }]);
        let make = |agent: &'static str| broker_with(30000, terminals.clone(), move |m, p| match m {
            "resolveTarget" => if p["fromTerminalId"] == A { json!({ "outcome": "ok", "terminalId": B, "connectionId": "link", "agentType": agent }) } else { json!({ "outcome": "ok", "terminalId": A, "connectionId": "link", "agentType": "codex" }) },
            "visibleContent" => json!({ "processRunning": true, "isUnloaded": false, "text": "" }),
            "listReachable" => json!({ "outcome": "ok", "self": { "name": "Sender" }, "terminals": [{ "id": B, "name": "Receiver", "agentType": agent, "running": true }], "notes": [] }),
            _ => Value::Null,
        });
        let (b, frames) = make("codex");
        let queued = b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("question")), false, false).unwrap();
        let prompt = typed(&frames)["text"].as_str().unwrap().to_string();
        let id = queued["requestId"].as_str().unwrap();
        assert!(!prompt.to_lowercase().contains(&crate::old_name()));
        let caps = regex::Regex::new(r#"orkestri reply (\S+) "([^"]*)"$"#).unwrap().captures(&prompt).unwrap();
        let request = crate::cli::parse(&["reply".into(), caps[1].into(), caps[2].into()], Some(B)).unwrap();
        assert_eq!(request, json!({ "method": "reply", "fromTerminalId": B, "requestId": id, "text": "..." }));
        b.handle(&request).unwrap();
        assert_eq!(b.wait(Some(&s(A)), Some(&s(id))).unwrap(), json!({ "requestId": id, "status": "answered", "from": "Receiver", "output": "..." }));
        b.close();
        let (b, frames) = make("genericShell");
        assert_eq!(b.ask(Some(&s(A)), Some(&s("Receiver")), Some(&s("question")), false, false).unwrap_err(), "Shell targets must run orkestri receive; use --raw only for intentional terminal input");
        assert!(!frames.lock().unwrap().iter().any(|f| f["type"] == "deliverPrompt"));
        b.close();
    }

    // notes.test.cjs
    #[test]
    fn note_cli_resolves_the_connected_note_first() {
        let state = Arc::new(Mutex::new((String::from("ok"), false, String::from("Teste"), Vec::<String>::new())));
        let st = state.clone();
        let (b, _) = broker_with(30000, json!([{ "id": A }]), move |m, p| {
            let mut st = st.lock().unwrap();
            st.3.push(m.to_string());
            match m {
                "resolveNote" => json!({ "outcome": st.0, "workspaceId": "w", "fileName": "owned.md", "isContentLocked": st.1 }),
                "noteRead" => { assert_eq!(p["fileName"], "owned.md"); json!({ "text": st.2 }) }
                "noteWrite" => { st.2 = p["content"].as_str().unwrap().into(); json!({ "outcome": "ok" }) }
                "noteEdit" => { st.2 = st.2.replacen(p["old"].as_str().unwrap(), p["new"].as_str().unwrap(), 1); json!({ "outcome": "ok" }) }
                _ => panic!("unexpected"),
            }
        });
        let run = |args: &[&str]| { let mut a = vec!["note".to_string()]; a.extend(args.iter().map(|s| s.to_string())); b.handle(&crate::cli::parse(&a, Some(A)).unwrap()) };
        assert_eq!(crate::cli::format("note", &run(&["read", "teste"]).unwrap()), "1\tTeste");
        run(&["write", "teste", "changed"]).unwrap();
        run(&["edit", "teste", "changed", "final"]).unwrap();
        assert_eq!(run(&["read", "teste"]).unwrap()["text"], "1\tfinal");
        // Item 55 (owner, 2026-11-19): a part of a long note, numbered; the rest is named, not sent.
        run(&["write", "teste", "a\nb\r\nc\nd\n"]).unwrap();
        assert_eq!(run(&["read", "teste", "2", "2"]).unwrap()["text"], "2\tb\n3\tc\n... 1 more lines: note read \"teste\" 4");
        assert_eq!(run(&["read", "teste", "4"]).unwrap()["text"], "4\td");
        assert_eq!(run(&["read", "teste", "9"]).unwrap()["text"], "(the note has 4 lines)");
        { let mut st = state.lock().unwrap(); st.1 = true; st.3.clear(); }
        assert!(run(&["write", "teste", "bad"]).unwrap_err().contains("locked"));
        assert_eq!(state.lock().unwrap().3, ["resolveNote"]);
        { let mut st = state.lock().unwrap(); st.0 = "unreachable".into(); st.3.clear(); }
        assert!(run(&["read", "teste"]).unwrap_err().contains("not connected"));
        assert_eq!(state.lock().unwrap().3, ["resolveNote"]);
        b.close();
    }

    // management.test.cjs (core): fixed caller-bound routes; the refusal body is passed on, never a fake success.
    #[test]
    fn management_uses_caller_bound_routes_and_keeps_refusals() {
        let calls = Arc::new(Mutex::new(Vec::<Value>::new()));
        let status = Arc::new(Mutex::new(200));
        let (c, st) = (calls.clone(), status.clone());
        let (b, _) = broker_with(30000, json!([{ "id": A }]), move |m, p| {
            assert_eq!(m, "httpRoute");
            assert_eq!(p["headers"]["x-terminal-id"], A);
            c.lock().unwrap().push(p.clone());
            let s = *st.lock().unwrap();
            json!({ "status": s, "body": if s == 200 { "created" } else { "Maestro required" } })
        });
        let other = "00000000-0000-4000-8000-000000000002";
        for args in [&["note", "create", "hello", "--name", "N"][..], &["portal", "create", "http://127.0.0.1/", "--name", "P"]] {
            let request = crate::cli::parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(A)).unwrap();
            assert_eq!(crate::cli::format(request["method"].as_str().unwrap(), &b.handle(&request).unwrap()), "created");
            let mut foreign = request.clone();
            foreign["fromTerminalId"] = json!(other);
            assert!(b.handle(&foreign).unwrap_err().contains("not a terminal"));
        }
        assert!(["/note/create", "/portal/create"].iter().all(|p| calls.lock().unwrap().iter().any(|c| c["path"] == *p)));
        calls.lock().unwrap().clear();
        let request = crate::cli::parse(&["recruit".into(), "Pipa".into(), "--preset".into(), "Shell".into()], Some(A)).unwrap();
        assert_eq!(b.handle(&request).unwrap()["body"], "created");
        let body = crate::b64_decode(calls.lock().unwrap()[0]["bodyBase64"].as_str().unwrap());
        assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({ "name": "Pipa", "preset": "Shell" }));
        *status.lock().unwrap() = 403;
        assert!(b.handle(&request).unwrap_err().contains("Maestro required"));
        b.close();
    }
}
