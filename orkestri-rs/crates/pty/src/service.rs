//! Port of desktop/pty/terminal-service.cjs, plus terminal.unload / terminal.reload of desktop/main.cjs.
//! Each terminal card gets a real pseudo-terminal; its output goes to the core and to the scrollback, and the core is
//! told which process belongs to which terminal. A terminal that had a conversation resumes it when it starts again;
//! at quit the conversations of the running agents are harvested. Stopping goes through the manager's checked path only.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use base64::Engine;
use ork_proc::Provider;
use serde_json::{Value, json};

use crate::manager::{KillReport, Manager, ManagerOptions, SpawnFn, StartSpec};
use crate::resume::{Harvested, Resume, Terminals};
use crate::Error;

const PASTE_ON: &str = "\x1b[?2004h";
const PASTE_OFF: &str = "\x1b[?2004l";

/// What is known about the conversation of a terminal (workspace store `terminalResume`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerminalResume { pub command: Option<String>, pub running: Option<String>, pub unresolved: bool }

/// What the desktop gives the terminals: the core's supervisor, the stores and the bridge events.
pub trait Host: Send + Sync {
    /// The supervisor's state: 'ready', 'starting', 'stopped', ...
    fn core_state(&self) -> String;
    fn core_address(&self) -> Option<String>;
    fn core_send(&self, kind: &str, payload: Value) -> Result<(), String>;
    fn core_request(&self, kind: &str, payload: Value) -> Result<Value, Error>;
    /// The preferences, as preferences.get answers.
    fn preferences(&self) -> Value;
    /// workspaces.list(): [{ workspace: { id, nodes }, generation } | { id, name, readOnly: true }].
    fn workspaces(&self) -> Vec<Value>;
    /// workspaces.get(id): { workspace: { id, nodes, ... }, generation }.
    fn workspace(&self, id: &str) -> Result<Value, Error>;
    fn note_terminal_launch(&self, terminal_id: &str) -> bool;
    fn terminal_resume(&self, workspace_id: &str, terminal_id: &str) -> Result<TerminalResume, Error>;
    fn consume_terminal_resume_command(&self, workspace_id: &str, terminal_id: &str) -> Result<Option<String>, Error>;
    fn crash_resume_command(&self, workspace_id: &str, terminal_id: &str, first: bool) -> Result<Option<String>, Error>;
    fn set_terminal_running_resume_command(&self, workspace_id: &str, terminal_id: &str, running: Option<&str>) -> Result<(), Error>;
    fn set_terminal_resume_command(&self, workspace_id: &str, terminal_id: &str, command: Option<&str>) -> Result<bool, Error>;
    fn set_terminal_resume_unresolved(&self, workspace_id: &str, terminal_id: &str, unresolved: bool) -> Result<bool, Error>;
    /// The folder a terminal starts in when it is not its own working folder (a floor, a role), or None.
    fn cwd_of(&self, workspace_id: &str, terminal: &Value) -> Option<String>;
    /// The folder of the terminal's role (`<project>/.orkestri/roles/<id>`, its CLAUDE.md and AGENTS.md), or None.
    fn role_dir(&self, _workspace_id: &str, _terminal: &Value) -> Option<String> { None }
    fn emit(&self, event: &str, payload: Value);
    fn log(&self, line: &str);
    /// Own (BUGS #138): before a terminal starts in WSL distro `distro`, its `orkestri` command is put there
    /// (`wsl::install_shim`); nothing in tests.
    fn prepare_wsl(&self, _distro: &str) {}
    /// Own (owner report 2026-11-24): the command that resumes the conversation of agent `program` (codex, claude, agy)
    /// running as one of `pids` (the processes below a terminal), read from the agent's own files; None when they do
    /// not say, and the quit then asks the agent itself (interrupts and its exit line).
    fn agent_session(&self, _workspace_id: &str, _terminal_id: &str, _program: &str, _pids: &[u32]) -> Option<String> { None }
    /// Own (BUGS #621): the agent `program` runs as one of `pids` with nothing said to it yet: there is no conversation
    /// to bring back, and none is missed.
    fn agent_unused(&self, _program: &str, _pids: &[u32]) -> bool { false }
    /// Own (BUGS #621): Windows is shutting down or signing out: it ends the agents itself, so one that is gone was not
    /// left by the person.
    fn session_ending(&self) -> bool { false }
}

pub struct ServiceOptions {
    /// The core's command line, given to each terminal.
    pub core_exe: String,
    pub ready_wait_ms: u64,
    /// The process helper of the stop path; None ends nothing by force.
    pub provider: Option<Arc<dyn Provider>>,
    /// The process helper the harvest reads agents from.
    pub processes: Option<Arc<dyn Provider>>,
    pub spawn: Option<SpawnFn>,
    pub base_env: Option<Vec<(String, String)>>,
}
impl Default for ServiceOptions {
    fn default() -> Self { ServiceOptions { core_exe: String::new(), ready_wait_ms: 5000, provider: None, processes: None, spawn: None, base_env: None } }
}

#[derive(Default)]
struct State {
    stopping: bool,
    bracketed: HashSet<String>,          // terminals whose program asked for bracketed paste
    owner: Vec<(String, String, String)>, // (terminal id, workspace id, command), for as long as the terminal runs; start order
    states: HashMap<String, &'static str>, // 'resumed' | 'not-resumed', for as long as the terminal runs
    reasons: HashMap<String, Option<String>>,
    launching: HashSet<String>,
}

pub struct TerminalService {
    host: Arc<dyn Host>,
    manager: Manager,
    resume: Resume,
    core_exe: String,
    ready_wait_ms: u64,
    state: Mutex<State>,
}

fn refuse(code: &str, detail: &str) -> Error { Error::terminal(code, detail) }
fn terminal_of(node: &Value) -> Option<&Value> { node.pointer("/content/terminal/_0") }

/// Own (owner report 2026-12-18, BUGS #624: "quando chama o devops-review ... e o codex atualiza acontece isso"): a Codex
/// that asks at its start whether to update takes the first Enter sent to it as a yes, updates and leaves: the terminal
/// stays at its shell and what it was sent is lost. One opened here does not ask; `codex update` updates it.
fn codex_without_update(command: String) -> String {
    const KEY: &str = "check_for_update_on_startup";
    match command.strip_prefix("codex") {
        Some(rest) if (rest.is_empty() || rest.starts_with(' ')) && !rest.contains(KEY) => format!("codex -c {KEY}=false{rest}"),
        _ => command,
    }
}

/// A terminal's folder: a relative one (".", "src") under the workspace's folder `base`, Linux or Windows.
fn under(dir: String, base: Option<&str>) -> String {
    let b = dir.as_bytes();
    let absolute = dir.starts_with(['/', '\\', '~']) || (b.len() >= 2 && b[1] == b':');
    let Some(base) = base.filter(|_| !absolute) else { return dir };
    let rest = dir.trim_start_matches("./").trim_start_matches(".\\");
    if rest.is_empty() || rest == "." { base.to_owned() }
    else if base.starts_with('/') { format!("{}/{}", base.trim_end_matches('/'), rest.replace('\\', "/")) }
    else { Path::new(base).join(rest).to_string_lossy().into_owned() }
}

#[test]
fn a_relative_folder_is_under_the_workspace() {
    assert_eq!(under(".".into(), Some("/home/x/p")), "/home/x/p");
    assert_eq!(under("src".into(), Some("/home/x/p/")), "/home/x/p/src");
    assert_eq!(under(".".into(), Some("C:\\work")), "C:\\work");
    assert_eq!(under("/opt".into(), Some("C:\\work")), "/opt");
    assert_eq!(under("D:\\x".into(), Some("C:\\work")), "D:\\x");
    assert_eq!(under(".".into(), None), ".");
}

impl TerminalService {
    pub fn new(host: Arc<dyn Host>, options: ServiceOptions) -> Arc<TerminalService> {
        Arc::new_cyclic(|me: &Weak<TerminalService>| {
            let (on_data, on_exit) = (me.clone(), me.clone());
            let manager = Manager::new(ManagerOptions {
                provider: options.provider,
                spawn: options.spawn,
                base_env: options.base_env,
                on_data: Box::new(move |id, data| if let Some(me) = on_data.upgrade() { me.on_data(id, data) }),
                on_exit: Box::new(move |id, code| if let Some(me) = on_exit.upgrade() { me.on_exit(id, code) }),
                ..ManagerOptions::default()
            });
            TerminalService { resume: Resume::new(host.clone(), options.processes), host, manager, core_exe: options.core_exe, ready_wait_ms: options.ready_wait_ms, state: Mutex::default() }
        })
    }

    /// Own (owner report 2026-11-24): every 20 seconds, until the quit, the running agents' conversations are noted
    /// (`Resume::track`), so a crash loses none.
    pub fn track_sessions(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        std::thread::Builder::new().name("orkestri-sessions".into()).spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let Some(service) = me.upgrade() else { return };
            if service.state.lock().unwrap().stopping { return; }
            service.resume.track(&*service);
        }).ok();
    }

    /// The manager: the grid of each terminal for drawing, its pid, its scrollback.
    pub fn manager(&self) -> &Manager { &self.manager }

    fn to_core(&self, kind: &str, payload: Value) {
        if self.host.core_state() == "ready" && let Err(error) = self.host.core_send(kind, payload) { self.host.log(&format!("{kind} not sent: {error}")); }
    }

    /// What the page shows of a terminal: { terminalId, running, state, reason }.
    ///   state    'resumed' | 'not-resumed' | 'none' (a plain shell, or a card that starts its own command)
    ///   reason   for 'not-resumed' only: 'unidentified', 'core-not-ready', 'core-failed', 'unmergeable'
    pub fn info(&self, terminal_id: &str) -> Value {
        let running = self.manager.is_running(terminal_id);
        let state = self.state.lock().unwrap();
        json!({ "terminalId": terminal_id, "running": running, "state": state.states.get(terminal_id).copied().unwrap_or("none"),
            "reason": state.reasons.get(terminal_id).cloned().flatten() })
    }

    fn on_data(&self, terminal_id: &str, data: &str) {
        // The last of the two switches in the chunk decides; a program turns bracketed paste on and off itself.
        let (on, off) = (data.rfind(PASTE_ON), data.rfind(PASTE_OFF));
        {
            let mut state = self.state.lock().unwrap();
            if on > off { state.bracketed.insert(terminal_id.into()); } else if off > on { state.bracketed.remove(terminal_id); }
        }
        self.to_core("ptyOutput", json!({ "terminalId": terminal_id, "dataBase64": base64::engine::general_purpose::STANDARD.encode(data) }));
        self.host.emit("terminal.onData", json!({ "terminalId": terminal_id, "data": data }));
    }

    fn on_exit(&self, terminal_id: &str, exit_code: Option<i64>) {
        {
            let mut state = self.state.lock().unwrap();
            state.bracketed.remove(terminal_id);
            state.owner.retain(|(id, _, _)| id != terminal_id);
            state.states.remove(terminal_id);
            state.reasons.remove(terminal_id);
        }
        self.to_core("terminalProcess", json!({ "terminalId": terminal_id, "pid": null }));
        self.host.emit("terminal.onExit", json!({ "terminalId": terminal_id, "exitCode": exit_code }));
        self.host.emit("terminal.onSessionState", self.info(terminal_id));
    }

    /// Starts the pseudo-terminal of one terminal card. `terminal` holds the stored fields of the card.
    pub fn start(&self, workspace_id: &str, terminal: &Value) -> Result<u32, Error> {
        let id = terminal.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        {
            let mut state = self.state.lock().unwrap();
            if state.stopping { return Err(refuse("quitting", &id)); }
            if self.manager.is_running(&id) { return Err(refuse("already-running", &id)); }
            if !state.launching.insert(id.clone()) { return Err(refuse("already-starting", &id)); }
        }
        let result = self.launch(workspace_id, &id, terminal);
        self.state.lock().unwrap().launching.remove(&id);
        result
    }

    fn launch(&self, workspace_id: &str, id: &str, terminal: &Value) -> Result<u32, Error> {
        // The terminal's own command line of the core needs the core's address: wait for it, within a limit.
        let mut waited = 0;
        while !matches!(self.host.core_state().as_str(), "ready" | "stopped") && waited < self.ready_wait_ms {
            std::thread::sleep(Duration::from_millis(50));
            waited += 50;
        }
        let original = terminal.get("command").and_then(Value::as_str).filter(|c| !c.trim().is_empty()).map(String::from);
        // What the terminal runs is decided before it exists: its own command, the conversation it had, or nothing when
        // that conversation cannot be resumed. A core that is not ready resumes nothing, and then a terminal that had a
        // conversation is not given its own command either: that would start another conversation.
        let decided = self.resume.command_for(workspace_id, terminal, self.host.core_state() == "ready")?;
        if self.state.lock().unwrap().stopping { return Err(refuse("quitting", id)); }

        let preferences = self.host.preferences();
        let text = |value: Option<&Value>| value.and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
        let shell = text(terminal.get("shellPath")).or_else(|| text(preferences.get("preferredShellPath"))).unwrap_or_else(|| {
            // Own (BUGS #353): Linux: the person's login shell.
            if cfg!(unix) {
                return std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/bash".into());
            }
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe").to_string_lossy().into_owned()
        });
        let home = || std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
        // Own (BUGS #138): a terminal of a WSL distribution (its workspace's, or its own) runs there, unless WSL is off in
        // the settings.
        let workspace = self.host.workspace(workspace_id).ok();
        let wsl = workspace.as_ref().and_then(|w| crate::wsl::place(&w["workspace"], terminal))
            .filter(|_| preferences.get("wslEnabled") != Some(&Value::Bool(false)));
        // Own (a friend's report 2026-11-30, BUGS #418: a WSL terminal stayed black, and empty on the phone): a terminal's
        // folder "." (or another relative one) is under its workspace's folder; `wsl --cd .` refused it and closed.
        let base = workspace.as_ref().and_then(|w| text(w["workspace"].get("workingDirectory")));
        // Own (a friend's report 2026-11-29: the agent of a role opened in `.orkestri/roles/<id>`, not in the project):
        // Claude Code starts in the project and is given the role's CLAUDE.md as `--append-system-prompt-file`; other
        // agents still start in the role's folder, where their AGENTS.md is read.
        let role = self.host.role_dir(workspace_id, terminal)
            .filter(|_| decided.command.as_deref().is_some_and(|c| c.split_whitespace().next() == Some("claude")));
        let cwd = self.host.cwd_of(workspace_id, terminal)
            .map(|dir| match &role { Some(r) if *r == dir => Path::new(r).ancestors().nth(3).map_or(dir.clone(), |p| p.to_string_lossy().into_owned()), _ => dir })
            .or_else(|| text(terminal.get("workingDirectory")).map(|dir| under(dir, base.as_deref())).filter(|dir| wsl.is_some() || Path::new(dir).is_dir()));
        let address = self.host.core_address();
        if address.is_none() { self.host.log(&format!("terminal {id} starts without the core: its command line will not reach it")); }
        // The folder of the `orkestri` command leads the search path: the command a prompt names is found by name.
        let search_first = Path::new(&self.core_exe).parent().unwrap_or(Path::new("")).join("bin").to_string_lossy().into_owned();
        let mut env = vec![];
        if let Some(address) = address { env.push(("ORKESTRI_PIPE".into(), address)); }
        env.extend([("ORKESTRI_TERMINAL_ID".into(), id.into()), ("ORKESTRI_WORKSPACE_ID".into(), workspace_id.into()), ("ORKESTRI_CLI".into(), self.core_exe.clone())]);
        // Own (owner report 2026-11-25, BUGS #285): every terminal hands its variables to a WSL it starts, and a local one
        // that runs WSL itself (a Maestri terminal: its shell or its command is wsl) gets the command and skills there too;
        // without them the agent in it had no ORKESTRI_TERMINAL_ID and took Maestri's skills.
        env.push(("WSLENV".into(), crate::wsl::wslenv(std::env::var("WSLENV").ok().as_deref())));
        let (spec, place) = match &wsl {
            None => {
                if let Some(distro) = crate::wsl::runs_wsl(&shell, original.as_deref()) {
                    self.host.prepare_wsl(&distro);
                }
                (StartSpec { command: shell, cwd: cwd.unwrap_or_else(home), search_first: Some(search_first), env, ..StartSpec::default() }, json!({ "kind": "local" }))
            }
            Some((distro, user)) => {
                self.host.prepare_wsl(distro);
                let dir = cwd.map(|d| crate::wsl::linux_dir(&d, distro)).filter(|d| d.starts_with(['/', '~'])).unwrap_or_else(|| "~".into());
                (StartSpec { command: "wsl.exe".into(), args: crate::wsl::args(distro, user.as_deref(), &dir), cwd: home(), search_first: Some(search_first), env, ..StartSpec::default() },
                    json!({ "kind": "wsl", "distro": distro, "user": user }))
            }
        };
        let pid = self.manager.start(id, spec)?;
        {
            let mut state = self.state.lock().unwrap();
            let entry = (id.to_string(), workspace_id.to_string(), original.clone().unwrap_or_default());
            match state.owner.iter_mut().find(|(owned, _, _)| owned == id) { Some(slot) => *slot = entry, None => state.owner.push(entry) }
            if decided.not_resumed {
                state.states.insert(id.into(), "not-resumed");
                state.reasons.insert(id.into(), self.resume.reason_for(id));
            } else if decided.command != original {
                state.states.insert(id.into(), "resumed");
            }
        }
        self.host.emit("terminal.onSessionState", self.info(id));
        self.to_core("terminalStarted", json!({ "terminalId": id }));
        // `place` is what makes the core measure this terminal: only a local one is sampled.
        self.to_core("terminalProcess", json!({ "terminalId": id, "pid": pid, "place": place }));
        // The command is typed into the shell, as a person would.
        let prompt = role.map(|r| Path::new(&r).join("CLAUDE.md").to_string_lossy().into_owned())
            .map(|f| wsl.as_ref().map_or_else(|| f.clone(), |(distro, _)| crate::wsl::linux_dir(&f, distro).replace('\\', "/")));
        let command = decided.command.map(|c| prompt.map_or_else(|| c.clone(), |p| format!("{c} --append-system-prompt-file \"{p}\""))).map(codex_without_update);
        if let Some(command) = command { self.manager.write(id, &format!("{command}\r"))?; }
        Ok(pid)
    }

    /// Starts the terminal of every stored terminal card, as when the app is opened again.
    pub fn start_stored(&self) {
        for item in self.host.workspaces() {
            if item.get("readOnly") == Some(&Value::Bool(true)) { continue; }
            let workspace_id = item.pointer("/workspace/id").and_then(Value::as_str).unwrap_or("").to_string();
            for node in item.pointer("/workspace/nodes").and_then(Value::as_array).cloned().unwrap_or_default() {
                let Some(terminal) = terminal_of(&node) else { continue };
                let id = terminal.get("id").and_then(Value::as_str).unwrap_or("");
                let skip = { let state = self.state.lock().unwrap(); state.launching.contains(id) || state.stopping };
                if terminal.get("isUnloaded") == Some(&Value::Bool(true)) || self.manager.is_running(id) || skip { continue; }
                if let Err(error) = self.start(&workspace_id, terminal) { self.host.log(&format!("terminal {id} not started: {}", error.message)); }
            }
        }
    }

    /// Quit: no terminal starts any more; the conversations of the running agents are harvested; then every
    /// pseudo-terminal of this run is ended through the checked path. Reports both: { harvested, stopped }.
    pub fn quit(&self) -> (Vec<Harvested>, Vec<KillReport>) {
        self.state.lock().unwrap().stopping = true;
        while !self.state.lock().unwrap().launching.is_empty() { std::thread::sleep(Duration::from_millis(10)); }
        let harvested = self.resume.harvest_all(self);
        (harvested, self.manager.kill_all())
    }

    /// 'resumed' when the terminal runs the conversation it had, 'not-resumed' when it had one that could not be resumed.
    pub fn session_state(&self, terminal_id: &str) -> &'static str { self.state.lock().unwrap().states.get(terminal_id).copied().unwrap_or("none") }
    pub fn bracketed_paste(&self, terminal_id: &str) -> bool { self.state.lock().unwrap().bracketed.contains(terminal_id) }
    /// Its process is being made (start called, the pseudo-terminal not up yet).
    pub fn starting(&self, terminal_id: &str) -> bool { self.state.lock().unwrap().launching.contains(terminal_id) }
    /// What an agent reads of another terminal (`orkestri check`): the last `count` lines with text, as the screen shows
    /// them, without the escape sequences of the raw output (each one costs the reader tokens).
    pub fn screen_text(&self, terminal_id: &str, count: usize) -> String {
        self.manager.logical_lines(terminal_id, count).map(|lines| lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }

    fn running(&self, terminal_id: &str) -> Result<(), Error> {
        if self.manager.is_running(terminal_id) { Ok(()) } else { Err(refuse("not-running", terminal_id)) }
    }

    // --- bridge handlers -------------------------------------------------------------------------------------------
    /// terminal.write
    pub fn write(&self, terminal_id: &str, data: &str) -> Result<bool, Error> {
        self.running(terminal_id)?;
        self.manager.write(terminal_id, data)?;
        Ok(true)
    }
    /// terminal.getScrollback
    pub fn get_scrollback(&self, terminal_id: &str) -> String { self.manager.scrollback(terminal_id) }
    /// terminal.kill: what stopping did, as the manager reports it.
    pub fn kill(&self, terminal_id: &str) -> KillReport { self.manager.kill(terminal_id) }
    /// terminal.resize: the size of the card's screen in characters; the pseudo-terminal and its screen follow it.
    pub fn resize(&self, terminal_id: &str, cols: i64, rows: i64) -> Result<bool, Error> {
        if !self.manager.is_running(terminal_id) { return Ok(false); }
        self.manager.resize(terminal_id, cols, rows)?;
        Ok(true)
    }
    /// terminal.start: starts the terminal of a stored card again, after it ended. The card must be in that workspace.
    pub fn start_card(&self, workspace_id: &str, terminal_id: &str) -> Result<Value, Error> {
        let workspace = self.host.workspace(workspace_id)?;
        let terminal = workspace.pointer("/workspace/nodes").and_then(Value::as_array).into_iter().flatten()
            .filter_map(terminal_of).find(|t| t.get("id").and_then(Value::as_str) == Some(terminal_id)).cloned()
            .ok_or_else(|| refuse("unknown-terminal", terminal_id))?;
        self.start(workspace_id, &terminal)?;
        Ok(self.info(terminal_id))
    }
    /// terminal.processList
    pub fn process_list(&self, terminal_id: &str) -> Result<Value, Error> {
        self.running(terminal_id)?;
        self.host.core_request("terminalProcessList", json!({ "terminalId": terminal_id }))
    }
    /// terminal.processStop: the core looks the pair (pid, start time) up among the processes below the shell of that
    /// terminal at that moment; a pid alone, a reused pid, the shell itself or another terminal's process stops nothing.
    pub fn process_stop(&self, terminal_id: &str, pid: u32, start_time: &str) -> Result<Value, Error> {
        self.running(terminal_id)?;
        let answer = self.host.core_request("terminalProcessStop", json!({ "terminalId": terminal_id, "pid": pid, "startTime": start_time }))?;
        Ok(json!({ "stopped": answer.get("stopped") == Some(&Value::Bool(true)) }))
    }

}

/// What the resume module reads and writes when it harvests at quit.
impl Terminals for TerminalService {
    // A terminal whose conversation was not resumed runs no agent of its card: it is shown as a plain shell, so the
    // harvest interrupts it only if a known agent is really running in it.
    fn running(&self) -> Vec<(String, String, String)> {
        let state = self.state.lock().unwrap();
        state.owner.iter().filter(|(id, _, _)| self.manager.is_running(id))
            .map(|(id, ws, command)| (ws.clone(), id.clone(), if state.states.get(id) == Some(&"not-resumed") { String::new() } else { command.clone() })).collect()
    }
    // The rendered screen as whole logical lines. A line that may not be whole is left out, so nothing at its end can
    // be taken for the id of a conversation.
    fn output(&self, terminal_id: &str) -> Option<String> {
        self.manager.logical_lines(terminal_id, 200).map(|lines| lines.into_iter().filter(|l| !l.open).map(|l| l.text).collect::<Vec<_>>().join("\n"))
    }
    fn quiet_ms(&self, terminal_id: &str) -> Option<u64> { self.manager.quiet_ms(terminal_id) }
    fn pid(&self, terminal_id: &str) -> Result<Option<u32>, Error> { Ok(self.manager.pid(terminal_id)) }
    fn write(&self, terminal_id: &str, data: &str) -> Result<(), Error> { self.manager.write(terminal_id, data) }
}
