// ui/src/store.js: the one store of the window. Screens read `Store::state` and never call the desktop themselves:
// every call goes through here, so a change always carries the generation of the snapshot it was made against.
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The desktop as the page sees it (desktop/preload.src.cjs): one method of the contract with its arguments and, for a
/// method that changes a workspace, the generation of the snapshot. Answers the value, or the error text. Callable from
/// any thread: a slow call runs on a thread of its own.
pub type Bridge = std::sync::Arc<dyn Fn(&str, Vec<Value>, Option<String>) -> Result<Value, String> + Send + Sync>;

/// Methods that can take seconds (a terminal's processes ended, a floor's terminals stopped, a save dialog of the system).
/// The page awaits them without stopping; here they leave the window's thread: the call answers `PENDING` at once and
/// what the desktop answers is applied by `poll` at a later frame, as the synchronous call would have applied it.
/// Every caller of these drops the answer; a caller that needs it uses `post` and `answer`.
const SLOW: [&str; 9] = ["terminal.kill", "terminal.start", "terminal.reload", "terminal.unload", "floor.switch", "floor.unload", "note.moveFile", "partitura.export", "workspace.setUnloaded"];
pub const PENDING: &str = "Orkestri store: pending";

/// A slow call under way: its method, for a change its workspace (and whether it is quiet), whether `answer` keeps it.
struct Running {
    name: String,
    change: Option<(bool, String)>,
    keep: bool,
    answer: Receiver<Result<Value, String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Loading,
    Ready,
    Error(&'static str),
}

pub struct Notice {
    pub code: &'static str,
    pub detail: String,
}

pub struct State {
    pub status: Status,
    pub detail: Option<String>,
    pub notice: Option<Notice>,
    /// The snapshots as the desktop returned them, each with its `generation`.
    pub workspaces: Vec<Value>,
    pub active_id: Option<String>,
    pub preferences: Value,
    pub onboarded: bool,
}

pub struct Store {
    bridge: Bridge,
    pub state: State,
    running: Vec<Running>,
    /// Slow changes asked while another change runs (store.js `last`): sent one at a time, each with the generation the
    /// one before left.
    queued: VecDeque<(bool, String, String, Vec<Value>)>,
    answers: HashMap<String, Result<Value, String>>,
}

const STALE: &str = "Orkestri store: stale";

impl Store {
    pub fn new(bridge: Bridge) -> Self {
        let state = State { status: Status::Loading, detail: None, notice: None, workspaces: vec![], active_id: None, preferences: json!({}), onboarded: true };
        Store { bridge, state, running: vec![], queued: VecDeque::new(), answers: HashMap::new() }
    }

    /// Any method of the contract. A slow one answers `PENDING` and runs on.
    pub fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        if SLOW.contains(&name) {
            self.spawn(name, args, None, None, false);
            return Err(PENDING.into());
        }
        (self.bridge)(name, args, None)
    }

    fn spawn(&mut self, name: &str, args: Vec<Value>, generation: Option<String>, change: Option<(bool, String)>, keep: bool) {
        let (tx, answer) = channel();
        let (bridge, method) = (self.bridge.clone(), name.to_owned());
        std::thread::spawn(move || drop(tx.send(bridge(&method, args, generation))));
        self.running.push(Running { name: name.to_owned(), change, keep, answer });
    }

    /// A call whose answer comes at a later frame (`answer`): one that opens a dialog of the system, which the window
    /// does not wait for. One at a time per method; a second ask while it runs is dropped.
    pub fn post(&mut self, name: &str, args: Vec<Value>) {
        if !self.running.iter().any(|r| r.name == name) {
            self.answers.remove(name);
            self.spawn(name, args, None, None, true);
        }
    }

    /// The answer of a `post`ed call, once, when it has come.
    pub fn answer(&mut self, name: &str) -> Option<Result<Value, String>> {
        self.answers.remove(name)
    }

    /// A slow call is under way (the window repaints until it has answered).
    pub fn busy(&self) -> bool {
        !self.running.is_empty() || !self.queued.is_empty()
    }

    fn changing(&self) -> bool {
        self.running.iter().any(|r| r.change.is_some())
    }

    /// Once per frame: what the slow calls answered is applied, and the next change waiting is sent.
    pub fn poll(&mut self) {
        let mut i = 0;
        while i < self.running.len() {
            match self.running[i].answer.try_recv() {
                Err(TryRecvError::Empty) => i += 1,
                got => {
                    let done = self.running.remove(i);
                    self.finish(done, got.unwrap_or_else(|e| Err(e.to_string())));
                }
            }
        }
        if !self.changing() && let Some((quiet, name, ws, args)) = self.queued.pop_front() {
            let _ = self.start(quiet, &name, &ws, args);
        }
    }

    fn finish(&mut self, done: Running, result: Result<Value, String>) {
        match done.change {
            Some((quiet, ws)) => drop(self.settled(quiet, &ws, result)),
            None if done.keep => drop(self.answers.insert(done.name, result)),
            None => {}
        }
    }

    /// Waits for the slow changes under way and those queued behind them: a change asked meanwhile goes after them, as
    /// it would on the desktop's one thread anyway.
    fn settle(&mut self) {
        while self.changing() || !self.queued.is_empty() {
            match self.running.iter().position(|r| r.change.is_some()) {
                Some(i) => {
                    let done = self.running.remove(i);
                    let result = done.answer.recv().unwrap_or_else(|e| Err(e.to_string()));
                    self.finish(done, result);
                }
                None => {
                    let (quiet, name, ws, args) = self.queued.pop_front().unwrap();
                    let _ = self.start(quiet, &name, &ws, args);
                }
            }
        }
    }

    fn put(&mut self, snapshot: Value) {
        match self.state.workspaces.iter_mut().find(|w| w["id"] == snapshot["id"]) {
            Some(known) => *known = snapshot,
            None => self.state.workspaces.push(snapshot),
        }
    }

    pub fn reload(&mut self) -> Result<(), String> {
        let workspaces = self.call("workspace.list", vec![])?;
        let active = self.call("workspace.getActiveId", vec![])?;
        self.state.workspaces = workspaces.as_array().cloned().unwrap_or_default();
        self.state.active_id = active.as_str().map(str::to_owned);
        Ok(())
    }

    /// A change of one workspace, with the generation of the last snapshot held of it. A refusal as stale means the
    /// workspace moved on without this window: it is loaded again and the change is given back as refused, never resent.
    pub fn change(&mut self, name: &str, workspace_id: &str, args: Vec<Value>) -> Result<Value, String> {
        self.send(false, name, workspace_id, args)
    }

    /// The same, for a caller that says a refusal in its own words: the app's notice is not raised for it.
    pub fn ask(&mut self, name: &str, workspace_id: &str, args: Vec<Value>) -> Result<Value, String> {
        self.send(true, name, workspace_id, args)
    }

    fn send(&mut self, quiet: bool, name: &str, workspace_id: &str, args: Vec<Value>) -> Result<Value, String> {
        // store.js `last`: changes leave one at a time, each with the generation the one before left.
        if self.changing() || !self.queued.is_empty() {
            if SLOW.contains(&name) {
                self.queued.push_back((quiet, name.to_owned(), workspace_id.to_owned(), args));
                return Err(PENDING.into());
            }
            self.settle();
        }
        self.start(quiet, name, workspace_id, args)
    }

    fn start(&mut self, quiet: bool, name: &str, workspace_id: &str, mut args: Vec<Value>) -> Result<Value, String> {
        let generation = self.state.workspaces.iter().find(|w| w["id"] == workspace_id).and_then(|w| w["generation"].as_str()).map(str::to_owned);
        let Some(generation) = generation else { return Err(format!("Orkestri interface: unknown-workspace ({workspace_id})")) };
        args.insert(0, Value::from(workspace_id));
        if SLOW.contains(&name) {
            self.spawn(name, args, Some(generation), Some((quiet, workspace_id.to_owned())), false);
            return Err(PENDING.into());
        }
        let result = (self.bridge)(name, args, Some(generation));
        self.settled(quiet, workspace_id, result)
    }

    /// What a change answered, applied: the snapshot kept, a stale refusal reloaded, any other refusal noticed.
    fn settled(&mut self, quiet: bool, workspace_id: &str, result: Result<Value, String>) -> Result<Value, String> {
        match result {
            Ok(result) => {
                if result.get("id").and_then(Value::as_str) == Some(workspace_id) {
                    self.put(result.clone());
                }
                Ok(result)
            }
            Err(error) if error.starts_with(STALE) => {
                self.state.notice = Some(Notice { code: "stale", detail: workspace_id.to_owned() });
                let _ = self.reload();
                Err(error)
            }
            Err(error) => {
                if !quiet {
                    self.state.notice = Some(Notice { code: "failed", detail: error.clone() });
                }
                Err(error)
            }
        }
    }

    /// A call that answers with one workspace snapshot (create, switch): the snapshot is kept.
    fn take(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        let snapshot = self.call(name, args)?;
        self.put(snapshot.clone());
        Ok(snapshot)
    }

    /// An action of the person that is refused becomes the notice the shell shows.
    fn noted<T>(&mut self, result: Result<T, String>) -> Result<T, String> {
        if let Err(error) = &result {
            self.state.notice = Some(Notice { code: "failed", detail: error.clone() });
        }
        result
    }

    pub fn boot(&mut self) {
        let loaded = (|| {
            let preferences = self.call("preferences.get", vec![])?;
            let app = self.call("appState.get", vec![])?;
            self.reload()?;
            Ok::<_, String>((preferences, app))
        })();
        match loaded {
            Ok((preferences, app)) => {
                self.state.preferences = preferences;
                self.state.onboarded = app["hasCompletedOnboarding"] == true;
                self.state.status = Status::Ready;
            }
            Err(error) => {
                self.state.status = Status::Error("load-failed");
                self.state.detail = Some(error);
            }
        }
    }

    /// The desktop's events that the store itself follows (workspace.onChanged, preferences.onChanged).
    pub fn on_event(&mut self, name: &str, payload: &Value) {
        match name {
            "workspace.onChanged" => {
                let known = self.state.workspaces.iter().find(|w| w["id"] == payload["workspaceId"]).map(|w| w["generation"].clone());
                if payload["generation"].is_string() && known.as_ref() == Some(&payload["generation"]) {
                    return;
                }
                if let Err(error) = self.reload() {
                    self.state.notice = Some(Notice { code: "failed", detail: error });
                }
            }
            "preferences.onChanged" => self.state.preferences = payload.clone(),
            _ => {}
        }
    }

    pub fn create_workspace(&mut self, name: &str, working_directory: &str) -> Result<Value, String> {
        let result = (|| {
            let created = self.take("workspace.create", vec![json!({ "name": name, "icon": "terminal", "color": "purple", "workingDirectory": working_directory, "locationType": "local", "localTmux": false })])?;
            let id = created["id"].as_str().unwrap_or_default().to_owned();
            self.take("workspace.switch", vec![Value::from(id.clone())])?;
            self.state.active_id = Some(id);
            Ok(created)
        })();
        self.noted(result)
    }

    pub fn switch_workspace(&mut self, id: &str) -> Result<(), String> {
        let result = self.take("workspace.switch", vec![Value::from(id)]).map(|_| self.state.active_id = Some(id.to_owned()));
        self.noted(result)
    }

    pub fn rename_workspace(&mut self, id: &str, name: &str) -> Result<Value, String> {
        self.change("workspace.rename", id, vec![Value::from(name)])
    }

    pub fn delete_workspace(&mut self, id: &str) -> Result<(), String> {
        let result = self.call("workspace.delete", vec![Value::from(id)]).and_then(|_| self.reload());
        self.noted(result)
    }

    pub fn set_preferences(&mut self, patch: Value) -> Result<(), String> {
        let result = self.call("preferences.set", vec![patch]).map(|p| self.state.preferences = p);
        self.noted(result)
    }

    pub fn complete_onboarding(&mut self, done: bool) -> Result<(), String> {
        let result = self.call("appState.setOnboardingCompleted", vec![Value::from(done)]).map(|_| self.state.onboarded = done);
        self.noted(result)
    }

    pub fn dismiss_notice(&mut self) {
        self.state.notice = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn store_with(reply: impl Fn(&str, Vec<Value>, Option<String>) -> Result<Value, String> + Send + Sync + 'static) -> Store {
        Store::new(Arc::new(reply))
    }

    #[test]
    fn a_change_carries_the_generation_and_keeps_the_snapshot() {
        let seen = Arc::new(Mutex::new(None));
        let log = seen.clone();
        let mut store = store_with(move |name, args, generation| {
            *log.lock().unwrap() = Some((name.to_owned(), args.clone(), generation));
            Ok(json!({ "id": "w", "generation": "w@2", "name": args[1] }))
        });
        store.state.workspaces = vec![json!({ "id": "w", "generation": "w@1" })];
        store.rename_workspace("w", "B").unwrap();
        assert_eq!(*seen.lock().unwrap(), Some(("workspace.rename".into(), vec![json!("w"), json!("B")], Some("w@1".into()))));
        assert_eq!(store.state.workspaces[0]["generation"], "w@2");
    }

    #[test]
    fn a_stale_refusal_reloads_and_is_not_resent() {
        let calls = Arc::new(Mutex::new(vec![]));
        let log = calls.clone();
        let mut store = store_with(move |name, _, _| {
            log.lock().unwrap().push(name.to_owned());
            match name {
                "workspace.rename" => Err("Orkestri store: stale generation".into()),
                "workspace.list" => Ok(json!([{ "id": "w", "generation": "w@3" }])),
                _ => Ok(json!("w")),
            }
        });
        store.state.workspaces = vec![json!({ "id": "w", "generation": "w@1" })];
        assert!(store.rename_workspace("w", "B").is_err());
        assert_eq!(*calls.lock().unwrap(), ["workspace.rename", "workspace.list", "workspace.getActiveId"]);
        assert_eq!(store.state.notice.as_ref().unwrap().code, "stale");
        assert_eq!(store.state.workspaces[0]["generation"], "w@3");
    }

    /// A desktop whose terminal.reload takes 2 s (a kill that waits for its processes); every change answers the next
    /// generation of `w`, and the log keeps (method, generation sent).
    fn slow_desktop() -> (Store, Arc<Mutex<Vec<(String, Option<String>)>>>) {
        let log = Arc::new(Mutex::new(vec![]));
        let (seen, n) = (log.clone(), Arc::new(Mutex::new(1)));
        let mut store = store_with(move |name, _, generation| {
            seen.lock().unwrap().push((name.to_owned(), generation));
            if name == "terminal.reload" {
                std::thread::sleep(Duration::from_secs(2));
            }
            let mut n = n.lock().unwrap();
            *n += 1;
            Ok(json!({ "id": "w", "generation": format!("w@{n}") }))
        });
        store.state.workspaces = vec![json!({ "id": "w", "generation": "w@1" })];
        (store, log)
    }

    #[test]
    fn a_two_second_kill_leaves_the_frames_going_and_its_snapshot_comes_at_a_later_frame() {
        let (mut store, _) = slow_desktop();
        let asked = Instant::now();
        assert_eq!(store.change("terminal.reload", "w", vec![json!("t")]), Err(PENDING.into()));
        assert!(asked.elapsed() < Duration::from_millis(100), "the change waited {:?}", asked.elapsed());
        // Frames go on while it runs (a poll never waits) and nothing is applied before it has answered.
        let (mut frames, mut longest) = (0, Duration::ZERO);
        while store.busy() {
            assert_eq!(store.state.workspaces[0]["generation"], "w@1");
            let poll = Instant::now();
            store.poll();
            longest = longest.max(poll.elapsed());
            frames += 1;
            std::thread::sleep(Duration::from_millis(16));
        }
        assert!(asked.elapsed() >= Duration::from_secs(2) && frames > 20 && longest < Duration::from_millis(5), "{frames} frames, longest poll {longest:?}");
        assert_eq!(store.state.workspaces[0]["generation"], "w@2");
    }

    #[test]
    fn changes_still_leave_one_at_a_time_each_with_the_generation_the_one_before_left() {
        let (mut store, log) = slow_desktop();
        let _ = store.change("terminal.reload", "w", vec![json!("t")]);
        // A slow change asked meanwhile waits its turn without stopping the window.
        assert_eq!(store.change("terminal.unload", "w", vec![json!("t")]), Err(PENDING.into()));
        // A quick one waits for both, as on the desktop's one thread, and is sent with what they left.
        store.change("node.patch", "w", vec![json!("n"), json!({})]).unwrap();
        let sent: Vec<_> = log.lock().unwrap().clone();
        assert_eq!(sent, [("terminal.reload".into(), Some("w@1".into())), ("terminal.unload".into(), Some("w@2".into())), ("node.patch".into(), Some("w@3".into()))]);
        assert_eq!(store.state.workspaces[0]["generation"], "w@4");
        assert!(!store.busy());
    }

    #[test]
    fn a_posted_dialog_answers_once_at_a_later_frame() {
        let mut store = store_with(|_, _, _| {
            std::thread::sleep(Duration::from_millis(50));
            Ok(json!("C:\\picked"))
        });
        store.post("dialog.pickFolder", vec![json!("")]);
        store.post("dialog.pickFolder", vec![json!("")]); // asked again while open: dropped
        assert_eq!(store.answer("dialog.pickFolder"), None);
        while store.busy() {
            store.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(store.answer("dialog.pickFolder"), Some(Ok(json!("C:\\picked"))));
        assert_eq!(store.answer("dialog.pickFolder"), None);
    }
}
