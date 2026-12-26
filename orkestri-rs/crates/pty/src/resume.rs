//! Port of desktop/resume/index.cjs and the glue it uses (desktop/resume/session-resume-source.cjs).
//! A conversation this app knows of is either resumed with its own id or left alone. No agent is started in its
//! place, and what is known about it is never used up by a start that did not resume it, nor dropped by a quit that
//! could not harvest it. The decisions (merge, harvest, policy) are the core's, asked through `Host::core_request`.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ork_proc::{Process, Provider};
use serde::Serialize;
use serde_json::{Value, json};

use crate::Error;
use crate::service::Host;

/// What a terminal runs when it starts. `command`: the line to type into the shell, None for a plain shell.
/// `not_resumed`: the terminal has a conversation that was not resumed in this start.
#[derive(Clone, Debug, PartialEq)]
pub struct Decided { pub command: Option<String>, pub not_resumed: bool }

/// One entry per terminal the harvest looked at. `kept` says what was kept when nothing was harvested.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Harvested {
    pub terminal_id: String,
    pub command: Option<String>,
    pub interrupts: u32,
    pub outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
}

/// The terminals as the harvest sees them (the service's resume view; a stand-in in tests).
pub trait Terminals: Sync {
    /// (workspace id, terminal id, command) of each running terminal, in the order they started.
    fn running(&self) -> Vec<(String, String, String)>;
    /// The text the harvest reads, one whole logical line per line.
    fn output(&self, terminal_id: &str) -> Option<String>;
    fn quiet_ms(&self, terminal_id: &str) -> Option<u64>;
    fn pid(&self, terminal_id: &str) -> Result<Option<u32>, Error>;
    fn write(&self, terminal_id: &str, data: &str) -> Result<(), Error>;
}

/// The only programs whose conversations can be resumed, by the first word of a command.
pub fn known_agent(command: &str) -> bool {
    let first = command.trim().split(char::is_whitespace).next().unwrap_or("");
    let name = first.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    matches!(name.as_str(), "codex" | "claude" | "codex.exe" | "claude.exe" | "agy" | "agy.exe")
}

fn strip(text: &str, mut matched: impl FnMut(&[u8]) -> Option<usize>) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        match matched(&bytes[i..]) { Some(len) => i += len, None => { out.push(bytes[i]); i += 1; } }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The last lines a terminal wrote, without the control sequences of its screen.
pub fn tail_lines(text: &str, count: usize) -> Vec<String> {
    // \x1b][^\x07\x1b]*(?:\x07|\x1b\\)
    let text = strip(text, |b| {
        if !b.starts_with(b"\x1b]") { return None; }
        let end = b[2..].iter().position(|&c| c == 0x07 || c == 0x1b)? + 2;
        if b[end] == 0x07 { Some(end + 1) } else if b.get(end + 1) == Some(&b'\\') { Some(end + 2) } else { None }
    });
    // \x1b\[[0-?]*[ -/]*[@-~]
    let text = strip(&text, |b| {
        if !b.starts_with(b"\x1b[") { return None; }
        let mut i = 2;
        while b.get(i).is_some_and(|c| (0x30..=0x3f).contains(c)) { i += 1; }
        while b.get(i).is_some_and(|c| (0x20..=0x2f).contains(c)) { i += 1; }
        b.get(i).is_some_and(|c| (0x40..=0x7e).contains(c)).then_some(i + 1)
    });
    // \x1b[@-Z\\-_]
    let text = strip(&text, |b| (b[0] == 0x1b && b.get(1).is_some_and(|c| (b'@'..=b'Z').contains(c) || (b'\\'..=b'_').contains(c))).then_some(2));
    let lines: Vec<String> = text.split("\r\n").flat_map(|l| l.split(['\r', '\n'])).filter(|l| !l.trim().is_empty()).map(String::from).collect();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

/// /^(codex|claude) (?:resume|--resume) [A-Za-z0-9_][A-Za-z0-9_-]{7,1023}$/ -> the program.
fn canonical_hint(hint: &str) -> Option<&'static str> {
    let mut parts = hint.splitn(3, ' ');
    let program = match parts.next()? { "codex" => "codex", "claude" => "claude", _ => return None };
    if !matches!(parts.next()?, "resume" | "--resume") { return None; }
    let id = parts.next()?.as_bytes();
    let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
    ((8..=1024).contains(&id.len()) && word(&id[0]) && id[1..].iter().all(|c| word(c) || *c == b'-')).then_some(program)
}

/// session-resume-source.cjs `launchResume`: the command a terminal starts with, and what is kept as running.
#[allow(clippy::too_many_arguments)]
pub(crate) fn launch_resume(
    resume_on: bool, first: bool, original: Option<&str>, consume: impl FnOnce() -> Option<String>, crash: impl FnOnce(bool) -> Option<String>,
    merge: impl FnOnce(&str, &str) -> Result<Option<String>, Error>, set_running: impl FnOnce(Option<&str>),
) -> Result<Option<String>, Error> {
    let (mut command, mut running) = (original.map(String::from), None);
    if resume_on && let Some(hint) = consume().or_else(|| crash(first)) {
        // A plain shell can resume only these known CLIs. Existing explicit commands retain their original merge.
        let base = match original.filter(|o| !o.trim().is_empty()) {
            Some(original) => Some(original),
            None => canonical_hint(&hint).map(|program| if program == "codex" { "codex --no-daemon" } else { "claude" }),
        };
        if let Some(base) = base && let Some(merged) = merge(base, &hint)? {
            command = Some(merged);
            running = Some(hint);
        }
    }
    set_running(running.as_deref());
    Ok(command)
}

fn text(value: &Value, key: &str) -> Option<String> { value.get(key).and_then(Value::as_str).map(String::from) }
fn nonblank(value: &Value, key: &str) -> Option<String> { text(value, key).filter(|s| !s.trim().is_empty()) }

struct Policy { tail_window: usize, poll: u64, deadline: u64, interrupt: char, first_nudge: u64, max_nudges: u32, nudge_interval: u64 }
fn policy(value: &Value) -> Result<Policy, Error> {
    let n = |key: &str| value.get(key).and_then(Value::as_u64).ok_or_else(|| Error { code: "malformed-policy".into(), message: format!("sessionResume.policy: no {key}") });
    Ok(Policy { tail_window: n("tailWindow")? as usize, poll: n("pollIntervalMs")?.max(1), deadline: n("deadlineMs")?, interrupt: char::from_u32(n("interruptByte")? as u32).unwrap_or('\x03'),
        first_nudge: n("firstNudgeDelayMs")?, max_nudges: n("maxNudges")? as u32, nudge_interval: n("nudgeIntervalMs")? })
}

pub struct Resume {
    host: Arc<dyn Host>,
    processes: Option<Arc<dyn Provider>>,
    // Why the conversation of a terminal was not resumed in its last start: 'unidentified', 'core-not-ready',
    // 'core-failed', 'unmergeable'. Absent when it was resumed or had none.
    reasons: Mutex<HashMap<String, String>>,
}

impl Resume {
    pub fn new(host: Arc<dyn Host>, processes: Option<Arc<dyn Provider>>) -> Resume { Resume { host, processes, reasons: Mutex::default() } }

    pub fn reason_for(&self, terminal_id: &str) -> Option<String> { self.reasons.lock().unwrap().get(terminal_id).cloned() }

    fn resume_on(&self) -> bool { self.host.preferences().get("resumeSessionsOnRelaunch") == Some(&Value::Bool(true)) }

    /// What a terminal runs when it starts. `terminal` holds the stored fields of the card. `core_ready` is false when
    /// the core cannot be asked. A known conversation is a stored resume command or, in the first start of a run, the
    /// command that was running in the previous one. When it is not resumed nothing is typed, and what is known stays
    /// stored for the next start. Own (owner decision 2026-12-18, BUGS #621): a terminal only marked (its conversation
    /// could not be identified) opens its own command, reported as not resumed, and the mark is used up: kept without
    /// an agent, it never had a conversation again and stayed a bare shell on every start.
    pub fn command_for(&self, workspace_id: &str, terminal: &Value, core_ready: bool) -> Result<Decided, Error> {
        let host = &self.host;
        let id = text(terminal, "id").unwrap_or_default();
        let original = nonblank(terminal, "command");
        let first = host.note_terminal_launch(&id);
        let on = self.resume_on();
        let stored = if on { host.terminal_resume(workspace_id, &id)? } else { Default::default() };
        let known = if on { match stored.command.clone() { Some(c) => Some(c), None => host.crash_resume_command(workspace_id, &id, first)? } } else { None };
        self.reasons.lock().unwrap().remove(&id);
        let not_resumed = |reason: &str, code: &str| -> Result<Decided, Error> {
            self.reasons.lock().unwrap().insert(id.clone(), code.into());
            // Kept where every later start looks first; the running copy is read only in the first start of a run.
            if let Some(known) = &known { host.set_terminal_resume_command(workspace_id, &id, Some(known))?; }
            host.log(&format!("terminal {id}: session not resumed ({reason})"));
            Ok(Decided { command: None, not_resumed: true })
        };
        if known.is_none() && stored.unresolved {
            not_resumed("its last conversation was not identified", "unidentified")?;
            host.set_terminal_resume_unresolved(workspace_id, &id, false)?;
            host.set_terminal_running_resume_command(workspace_id, &id, None)?;
            return Ok(Decided { command: original, not_resumed: true });
        }
        if !core_ready {
            if known.is_some() { return not_resumed("the core is not ready", "core-not-ready"); }
            // Nothing to resume: the card runs its own command, and nothing is kept for a crash.
            host.set_terminal_running_resume_command(workspace_id, &id, None)?;
            return Ok(Decided { command: original, not_resumed: false });
        }
        // The glue is given the stores; what it decides is observed here. The stored command is only looked at;
        // it is used up below, once it has been resumed.
        let mut running = None;
        let mut store_error = None;
        let launched = launch_resume(on, first, original.as_deref(), || stored.command.clone(),
            |is_first| host.crash_resume_command(workspace_id, &id, is_first).unwrap_or(None),
            |base, harvested| self.merge(base, harvested),
            |value| { running = value.map(String::from); if let Err(e) = host.set_terminal_running_resume_command(workspace_id, &id, value) { store_error = Some(e); } });
        let command = match launched {
            Ok(command) => command,
            Err(error) => {
                if known.is_none() { return Err(error); }
                return not_resumed(&format!("the core failed: {}", error.message), "core-failed");
            }
        };
        if let Some(error) = store_error { return Err(error); }
        // A conversation is known and the glue did not resume it: its answer is the card's own command, which would
        // start another conversation.
        if known.is_some() && running.is_none() { return not_resumed("it cannot be merged into the command of the card", "unmergeable"); }
        if known.is_some() { host.consume_terminal_resume_command(workspace_id, &id)?; }
        Ok(Decided { command, not_resumed: false })
    }

    fn merge(&self, original: &str, harvested: &str) -> Result<Option<String>, Error> {
        Ok(text(&self.host.core_request("sessionResume.merge", json!({ "original": original, "harvested": harvested }))?, "command"))
    }

    // The process tree of every running terminal, read once; it also names the programs, so no other tool is asked.
    fn table(&self, terminals: &dyn Terminals) -> Result<Vec<Process>, Error> {
        let mut pids = Vec::new();
        for (_, id, _) in terminals.running() { pids.extend(terminals.pid(&id)?); }
        Ok(match &self.processes {
            Some(processes) if !pids.is_empty() => processes.snapshot(&pids).map(|s| s.processes).unwrap_or_default(),
            _ => vec![],
        })
    }

    // Stores what was harvested for a terminal, or keeps what is known about its conversation.
    fn settle(&self, (workspace_id, terminal_id, command): &(String, String, String), mut result: Harvested) -> Harvested {
        let host = &self.host;
        let stored = (|| -> Result<(), Error> {
            if let Some(found) = &result.command { host.set_terminal_resume_command(workspace_id, terminal_id, Some(found))?; return Ok(()); }
            let known = host.terminal_resume(workspace_id, terminal_id)?;
            // A stored command that no start used up is the newest that is known: it stays as it is.
            if let Some(command) = known.command { result.kept = Some(command); }
            else if let Some(running) = known.running { host.set_terminal_resume_command(workspace_id, terminal_id, Some(&running))?; result.kept = Some(running); }
            // Own (BUGS #621): only an agent that did not answer leaves something unidentified; one that left naming no
            // conversation, or with nothing said to it, had none.
            else if known_agent(command) && matches!(result.outcome, "failed" | "deadline") { host.set_terminal_resume_unresolved(workspace_id, terminal_id, true)?; result.kept = Some("unresolved".into()); }
            Ok(())
        })();
        if let Err(error) = stored { host.log(&format!("conversation of {terminal_id} not stored: {}", error.message)); }
        result
    }

    /// The harvest at quit. SPEC_DEVIATION (of the JS itself): no own source describes it; this loop follows the names and
    /// values of the core's policy. For each running terminal with a known agent: interrupt it, then watch what it prints
    /// until the core finds the command that resumes its conversation, says the agent is done, or the deadline passes.
    /// When the harvest cannot even begin, nobody is interrupted and what is known is kept for every running terminal.
    pub fn harvest_all(&self, terminals: &dyn Terminals) -> Vec<Harvested> {
        if !self.resume_on() { return vec![]; }
        let roster = terminals.running();
        let not_started = |error: Error| {
            self.host.log(&format!("harvest not started: {}", error.message));
            roster.iter().map(|row| self.settle(row, Harvested { terminal_id: row.1.clone(), command: None, interrupts: 0, outcome: "failed", kept: None }))
                .filter(|result| result.kept.is_some()).collect()
        };
        let limits = match self.host.core_request("sessionResume.policy", Value::Null).and_then(|value| policy(&value)) { Ok(l) => l, Err(e) => return not_started(e) };
        let (agents, watched) = match self.agents(terminals) { Ok(found) => found, Err(e) => return not_started(e) };
        let polls = limits.deadline.div_ceil(limits.poll).max(1); // a fixed number of looks: the loop ends whatever happens
        std::thread::scope(|scope| {
            let limits = &limits;
            let watched = &watched;
            let handles: Vec<_> = agents.into_iter().map(|row| scope.spawn(move || {
                let mut result = Harvested { terminal_id: row.1.clone(), command: None, interrupts: 0, outcome: "deadline", kept: None };
                let started = Instant::now();
                let mut pressed = Instant::now();
                let interrupt = limits.interrupt.to_string();
                // Own (owner report 2026-11-24): the agent's own files name its conversation (Claude Code's
                // sessions/<pid>.json, the thread a Codex process holds); then nothing is pressed. Its exit line, when
                // an interrupt makes it leave, is only the way left for the others: Claude Code does not leave on them.
                let pids = watched.get(&row.1).and_then(|w| w.clone()).unwrap_or_default();
                // Own (owner request 2026-11-24, BUGS #233): an agent that was left (/clear, Ctrl+C twice, cls: the terminal
                // back at its shell) has no conversation to bring back: nothing is kept, nothing is pressed.
                if known_agent(&row.2) && self.agent_left(terminals, &row.1, &pids) {
                    if self.host.session_ending() {
                        result.outcome = "session-ending"; // BUGS #621: Windows ended it, nobody left it
                        return self.settle(&row, result);
                    }
                    self.forget(&row);
                    result.outcome = "agent-left";
                    return result;
                }
                if let Some(command) = self.host.agent_session(&row.0, &row.1, &program_of(&row.2), &pids) {
                    result.command = Some(command);
                    result.outcome = "found";
                    return self.settle(&row, result);
                }
                if self.host.agent_unused(&program_of(&row.2), &pids) {
                    result.outcome = "unused";
                    return self.settle(&row, result);
                }
                let outcome = (|| -> Result<(), Error> {
                    terminals.write(&row.1, &interrupt)?;
                    result.interrupts += 1;
                    let mut look = 0;
                    // Two limits: the number of looks, and the real time since the first interrupt.
                    while look < polls && started.elapsed() < Duration::from_millis(limits.deadline) {
                        look += 1;
                        std::thread::sleep(Duration::from_millis(limits.poll));
                        let rows = self.table(terminals)?;
                        let alive = watched.get(&row.1).and_then(|w| w.as_ref()).map(|pids| pids.iter().map(|pid| rows.iter().any(|item| item.pid == *pid)).collect::<Vec<_>>());
                        let verdict = self.host.core_request("sessionResume.harvest", json!({
                            "originalCommand": row.2, "tailLines": tail_lines(&terminals.output(&row.1).unwrap_or_default(), limits.tail_window),
                            "exitObservation": { "quietMs": terminals.quiet_ms(&row.1), "watchedAlive": alive } }))?;
                        if let Some(command) = text(&verdict, "command") { result.command = Some(command); result.outcome = "harvested"; break; }
                        if verdict.get("concluded") == Some(&Value::Bool(true)) { result.outcome = "no-hint"; break; }
                        if verdict.get("mayPressAgain") == Some(&Value::Bool(true)) && result.interrupts <= limits.max_nudges
                            && started.elapsed() >= Duration::from_millis(limits.first_nudge) && pressed.elapsed() >= Duration::from_millis(limits.nudge_interval) {
                            terminals.write(&row.1, &interrupt)?;
                            result.interrupts += 1;
                            pressed = Instant::now();
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = outcome { result.outcome = "failed"; self.host.log(&format!("harvest of {} failed: {}", row.1, error.message)); }
                self.settle(&row, result)
            })).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        })
    }

    /// Own (owner report 2026-11-24: the app closed by itself and no conversation came back): while they run, each
    /// agent's conversation (named by its own files) is kept as the terminal's running one, so the next run's first start
    /// resumes it (`crash_resume_command`) when no quit harvested it: a crash, or Windows shutting down.
    pub fn track(&self, terminals: &dyn Terminals) {
        // BUGS #621: the agents Windows ends while it shuts down were not left by the person.
        if !self.resume_on() || self.host.session_ending() { return; }
        let Ok((agents, watched)) = self.agents(terminals) else { return };
        for row in agents {
            let pids = watched.get(&row.1).and_then(|w| w.clone()).unwrap_or_default();
            if known_agent(&row.2) && self.agent_left(terminals, &row.1, &pids) {
                self.forget(&row); // BUGS #233: back at the shell: a crash now brings back nothing
                continue;
            }
            if let Some(command) = self.host.agent_session(&row.0, &row.1, &program_of(&row.2), &pids) {
                let _ = self.host.set_terminal_running_resume_command(&row.0, &row.1, Some(&command));
            }
        }
    }

    /// Own (BUGS #233): no agent runs below the terminal's shell any more (its processes are known and none is Claude
    /// Code, Codex or Antigravity). False when the processes cannot be read: what is known is then kept. False too for a
    /// terminal in WSL (its shell or a process below it is `wsl.exe`, BUGS #322): its agent runs in Linux, where
    /// Windows' process table does not reach, so its screen says what it left.
    fn agent_left(&self, terminals: &dyn Terminals, id: &str, pids: &[u32]) -> bool {
        let Ok(table) = self.table(terminals) else { return false };
        if table.is_empty() { return false; }
        let shell = terminals.pid(id).ok().flatten();
        let mine: Vec<&Process> = table.iter().filter(|p| pids.contains(&p.pid) || Some(p.pid) == shell).collect();
        if mine.iter().any(|p| program(p) == "wsl") { return false; }
        !mine.iter().filter(|p| pids.contains(&p.pid)).any(|p| matches!(program(p).as_str(), "claude" | "codex" | "agy" | "antigravity"))
    }

    /// What is known of a terminal's conversation, forgotten (its agent was left).
    fn forget(&self, (workspace_id, terminal_id, _): &(String, String, String)) {
        let host = &self.host;
        let _ = host.set_terminal_running_resume_command(workspace_id, terminal_id, None);
        let _ = host.set_terminal_resume_command(workspace_id, terminal_id, None);
        let _ = host.set_terminal_resume_unresolved(workspace_id, terminal_id, false);
    }

    /// The glue's listTerminals and watchedProcesses: only terminals with a known agent, a plain shell only when exactly
    /// one known agent runs below it. Unknown or mixed agents are never guessed; output text cannot select an executable.
    #[allow(clippy::type_complexity)]
    pub(crate) fn agents(&self, terminals: &dyn Terminals) -> Result<(Vec<(String, String, String)>, HashMap<String, Option<Vec<u32>>>), Error> {
        let rows = terminals.running();
        let blank: Vec<_> = rows.iter().filter(|row| row.2.trim().is_empty()).collect();
        let table = if blank.is_empty() { vec![] } else { self.table(terminals)? };
        let mut candidates = Vec::new();
        for row in &blank {
            let pid = terminals.pid(&row.1)?;
            candidates.push((row, pid, pid.filter(|&p| p > 0).map(|p| below(&table, p)).unwrap_or_default()));
        }
        let union: HashSet<u32> = candidates.iter().flat_map(|c| c.2.iter().copied()).collect();
        let observed: Vec<Process> = if !union.is_empty() && union.len() <= 512 { self.table(terminals)?.into_iter().filter(|p| union.contains(&p.pid)).collect() } else { vec![] };
        let mut inferred = HashMap::new();
        for (row, pid, ids) in candidates {
            if !terminals.running().iter().any(|r| r.1 == row.1) || terminals.pid(&row.1)? != pid { continue; }
            let kinds: HashSet<&str> = observed.iter().filter(|p| ids.contains(&p.pid))
                .filter_map(|p| match program(p).as_str() { "codex" => Some("codex"), "claude" => Some("claude"), _ => None }).collect();
            if kinds.len() == 1 { inferred.insert(row.1.clone(), (pid, kinds.into_iter().next().unwrap().to_string())); }
        }
        let mut agents = Vec::new();
        for row in rows {
            if !row.2.trim().is_empty() { agents.push(row); continue; }
            if let Some((pid, command)) = inferred.get(&row.1) && *pid == terminals.pid(&row.1)? { agents.push((row.0, row.1, command.clone())); }
        }
        let table = if agents.is_empty() { vec![] } else { self.table(terminals)? };
        let mut watched = HashMap::new();
        for row in &agents { watched.insert(row.1.clone(), terminals.pid(&row.1)?.map(|pid| below(&table, pid))); }
        Ok((agents, watched))
    }
}

/// The program a command runs, by its first word: `codex`, `claude`, `agy`...
fn program_of(command: &str) -> String {
    let first = command.split_whitespace().next().unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    first.trim_end_matches(".exe").to_owned()
}

/// The program process `p` is. Own (BUGS #660): Claude Code's file on Linux is named by its version
/// (`~/.local/share/claude/versions/2.1.358`), and an agent installed by npm is `node`: there the name the process goes by
/// says it.
fn program(p: &Process) -> String {
    let file = image_program(&p.exe);
    if p.exe.contains("/claude/versions/") { return "claude".into(); }
    if known_agent(&file) { return file; }
    ork_proc::called(p.pid).filter(|name| known_agent(name)).unwrap_or(file)
}

/// The program a process image is, by its file name: `C:\x\claude.exe` is `claude`. Own (BUGS #618): Claude Code updating
/// itself renames its running file to `claude.exe.old.<n>`, which is still `claude`.
fn image_program(exe: &str) -> String {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    name.split(".exe").next().unwrap_or("").to_owned()
}

/// Every process below `pid` in the table.
fn below(rows: &[Process], pid: u32) -> Vec<u32> {
    fn walk(rows: &[Process], parent: u32, found: &mut Vec<u32>) {
        for row in rows { if row.ppid == parent && !found.contains(&row.pid) { found.push(row.pid); walk(rows, row.pid, found); } }
    }
    let mut found = Vec::new();
    walk(rows, pid, &mut found);
    found
}
