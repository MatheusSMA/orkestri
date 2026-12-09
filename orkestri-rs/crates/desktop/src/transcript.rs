//! Own (owner request 2026-11-20, BUGS #103): the chat of a terminal reads what its agent says from the agent's own
//! session transcript, so the agent needs no skill and no `orkestri say`.
//! Claude Code: `<config>/sessions/<pid>.json` of a running Claude (the fields `claude agents --json` documents: pid,
//! sessionId, cwd; `procStart` is the process's creation time) names its session, whose transcript is
//! `<config>/projects/<cwd, each non-alphanumeric as '-'>/<sessionId>.jsonl`. Codex: a rollout
//! `<CODEX_HOME>/sessions/YYYY/MM/DD/rollout-*.jsonl`, first line `session_meta`. A transcript is read from where the
//! last read stopped, one line at a time; only what the chat shows is kept.
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Agent { Claude, Codex }

/// What a transcript line says, as the chat shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// The person's words (typed in the terminal, or the chat's own message coming back).
    Person(String),
    /// The agent's words.
    Agent(String),
    /// A short line of what the agent is doing: the tool it runs.
    Doing(String),
    /// Own (owner request 2026-11-27, BUGS #356): a tool call, `Bash(cargo test)`, by its call id.
    Tool { id: String, title: String },
    /// What a tool call gave back (its last lines).
    Output { id: String, text: String },
    /// Its turn ended.
    Done,
    /// Own (owner request 2026-11-24): the agent began another conversation (/clear, /new, a session resumed): the
    /// chat starts over from what follows. Own (owner report 2026-12-08, BUGS #517): the transcript read (its path), so
    /// the chat tells another conversation from the same one read again.
    Cleared(String),
    /// Own (owner request 2026-11-29, BUGS #395): the tokens of one answer (or, `total`, the conversation's so far).
    Tokens(Tokens),
    /// Own (owner request 2026-12-01, BUGS #468): a sub-agent ("agent"), a shell left running ("shell") or a monitor
    /// ("monitor") began, by its call id: its description, whether it runs in the background (it ends with a
    /// `Finished`, else with its `Output`) and when it began (ms since 1970, 0 unknown). Own (BUGS #530): its command's
    /// first line ("" for a sub-agent), the name Claude Code's `/tasks` gives a shell.
    Task { id: String, kind: &'static str, title: String, background: bool, at: i64, command: String },
    /// Own (BUGS #468): a task in the background ended (Claude Code's `<task-notification>`): its call id and status.
    Finished { id: String, status: String },
}

/// Own (BUGS #395): tokens as the transcript records them. Claude Code: each answer's `message.usage` (one answer may be
/// written on several lines with the same `id`: counted once); Codex: `token_count` events carry the running totals.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tokens {
    pub id: String,
    pub model: String,
    /// The reasoning effort the answer was given with (Claude Code's `effort`, Codex's turn's), when said.
    pub effort: String,
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
    /// What the last request held (the context in use).
    pub context: u64,
    /// The model's context window, when the transcript says it (Codex).
    pub window: u64,
    pub total: bool,
}

/// The agent a process of a terminal is: Codex by its program, Claude Code by its session file in `claude_dirs`.
pub fn agent_of(exe: &str, pid: u32, claude_dirs: &[PathBuf]) -> Option<Agent> {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    if name.starts_with("codex") && name.ends_with(".exe") { return Some(Agent::Codex); }
    claude_dirs.iter().any(|d| d.join("sessions").join(format!("{pid}.json")).is_file()).then_some(Agent::Claude)
}

/// The transcript of the Claude Code process `pid` created at `created` (Windows file time, as ork_proc gives it).
pub fn claude_transcript(dirs: &[PathBuf], pid: u32, created: &str) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| {
        let s: Value = serde_json::from_slice(&std::fs::read(dir.join("sessions").join(format!("{pid}.json"))).ok()?).ok()?;
        // A session file of an ended process whose pid was given again is not this one's.
        if s["pid"] != pid || s["procStart"].as_str().is_some_and(|p| p != created) { return None; }
        let (id, cwd) = (s["sessionId"].as_str()?, s["cwd"].as_str()?);
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None; }
        let name: String = cwd.encode_utf16().map(|u| if u < 128 && (u as u8).is_ascii_alphanumeric() { u as u8 as char } else { '-' }).collect();
        let (projects, file) = (dir.join("projects"), format!("{id}.jsonl"));
        let direct = projects.join(&name).join(&file);
        if name.len() <= 200 || direct.is_file() { return Some(direct); }
        // A longer name is cut to 200 characters and given a hash.
        std::fs::read_dir(&projects).ok()?.flatten().map(|e| e.path().join(&file)).find(|p| p.is_file())
    })
}

fn ms(time: SystemTime) -> u64 { time.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

/// The rollout of the Codex started at `started_ms` in folder `cwd`: among the rollouts of `homes` written since then,
/// not a sub-agent's and not in `taken`, one of the same folder first, then one begun after that start (a resumed
/// session's began before), then the latest written. ponytail: two Codex of one folder started together can swap;
/// a rollout id from the process's command line would settle it.
pub fn codex_rollout(homes: &[PathBuf], started_ms: u64, cwd: Option<&str>, taken: &[PathBuf]) -> Option<PathBuf> {
    let same = |a: &str, b: &str| a.replace('/', "\\").trim_end_matches('\\').eq_ignore_ascii_case(b.replace('/', "\\").trim_end_matches('\\'));
    let dirs = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut best: Option<((bool, bool, u64), PathBuf)> = None;
    for home in homes {
        for day in dirs(&home.join("sessions")).iter().flat_map(|y| dirs(y)).flat_map(|m| dirs(&m)) {
            for entry in std::fs::read_dir(&day).into_iter().flatten().flatten() {
                let (path, Ok(meta)) = (entry.path(), entry.metadata()) else { continue };
                let written = meta.modified().map_or(0, ms);
                if path.extension().is_none_or(|e| e != "jsonl") || written + 2000 < started_ms || taken.contains(&path) { continue; }
                let Some(first) = first_line(&path) else { continue };
                let p = &first["payload"];
                if first["type"] != "session_meta" || !p["source"].is_string() || p["parent_thread_id"].as_str().is_some_and(|t| !t.is_empty()) { continue; }
                let key = (cwd.zip(p["cwd"].as_str()).is_some_and(|(a, b)| same(a, b)), meta.created().map_or(0, ms) + 2000 >= started_ms, written);
                if best.as_ref().is_none_or(|(k, _)| key > *k) { best = Some((key, path)); }
            }
        }
    }
    best.map(|(_, path)| path)
}

const MAX_LINE: u64 = 4 << 20;

fn first_line(path: &Path) -> Option<Value> {
    let mut line = Vec::new();
    BufReader::new(std::fs::File::open(path).ok()?).take(MAX_LINE).read_until(b'\n', &mut line).ok()?;
    serde_json::from_slice(&line).ok()
}

/// A transcript, read from where the last read stopped.
pub struct Tail { pub path: PathBuf, pub offset: u64, pub agent: Agent }

impl Tail {
    /// From the start when the file is missing or was made after `since` (a session that began while it is watched),
    /// else from its end (what was said before is not the chat's).
    pub fn new(path: PathBuf, agent: Agent, since: SystemTime) -> Tail {
        let offset = std::fs::metadata(&path).ok().filter(|m| m.created().is_ok_and(|c| c < since)).map_or(0, |m| m.len());
        Tail { path, offset, agent }
    }

    /// What the lines written since the last read say. A line still being written waits for the next read; a line
    /// longer than MAX_LINE is skipped unread; a file that got shorter is read on from its new end.
    pub fn read(&mut self) -> Vec<Heard> {
        let mut heard = vec![];
        let Ok(file) = std::fs::File::open(&self.path) else { return heard };
        self.offset = self.offset.min(file.metadata().map_or(0, |m| m.len()));
        let mut reader = BufReader::new(file);
        if reader.seek(SeekFrom::Start(self.offset)).is_err() { return heard; }
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut line) { Ok(0) | Err(_) => break, Ok(n) => n as u64 };
            if line.last() != Some(&b'\n') {
                if n < MAX_LINE { break; }
                let Ok(rest) = reader.skip_until(b'\n') else { break };
                self.offset += n + rest as u64;
                continue;
            }
            self.offset += n;
            if wanted(self.agent, &line) && let Ok(v) = serde_json::from_slice::<Value>(&line) {
                heard.extend(match self.agent { Agent::Claude => claude(&v), Agent::Codex => codex(&v) });
            }
        }
        heard
    }
}

// Lines that can say something to the chat, by their raw text: the rest (tool results, request copies) is not parsed.
// Own (owner report 2026-12-08, BUGS #528): a task's end that comes while the agent is busy is queued (a
// `queue-operation` line, then a `queued_command` attachment), never a `user` line: those are read too.
fn wanted(agent: Agent, line: &[u8]) -> bool {
    let has = |p: &str| line.windows(p.len()).any(|w| w == p.as_bytes());
    match agent {
        Agent::Claude => ["\"type\":\"user\"", "\"type\":\"assistant\"", "\"subtype\":\"turn_duration\"", "\"type\":\"queue-operation\"", "\"type\":\"queued_command\""].iter().any(|p| has(p)),
        Agent::Codex => ["\"type\":\"message\"", "\"type\":\"function_call\"", "\"type\":\"custom_tool_call\"", "\"type\":\"local_shell_call\"", "\"type\":\"task_complete\"",
            "\"type\":\"function_call_output\"", "\"type\":\"custom_tool_call_output\"",
            "\"type\":\"turn_complete\"", "\"type\":\"turn_aborted\""].iter().any(|p| has(p)),
    }
}

fn text_of(content: &Value, kinds: &[&str]) -> String {
    match content {
        Value::String(s) => s.trim().to_owned(),
        Value::Array(blocks) => blocks.iter().filter(|b| b["type"].as_str().is_some_and(|t| kinds.contains(&t))).filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n").trim().to_owned(),
        _ => String::new(),
    }
}

/// Own (BUGS #356): a tool call as the chat lists it, `Name(hint)` (the hint as `doing` takes it), with its id.
fn tool(id: &Value, name: &str, input: &Value) -> Heard {
    let parsed = match input { Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| input.clone()), v => v.clone() };
    let command = match &parsed["command"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
        _ => None,
    };
    let Heard::Doing(line) = doing(name, &command.map_or(parsed, |c| serde_json::json!({ "command": c }))) else { unreachable!() };
    let hint = line.strip_prefix(name).unwrap_or("").trim();
    Heard::Tool { id: id.as_str().unwrap_or_default().to_owned(), title: if hint.is_empty() { name.to_owned() } else { format!("{name}({hint})") } }
}

/// What a tool gave back, its last 40 lines and 4000 characters at most.
fn output(id: &Value, content: &Value) -> Heard {
    let text = match content {
        Value::String(s) => serde_json::from_str::<Value>(s).ok().and_then(|v| v["output"].as_str().map(str::to_owned)).unwrap_or_else(|| s.clone()),
        Value::Array(_) => text_of(content, &["text"]),
        _ => String::new(),
    };
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let mut text = lines[lines.len().saturating_sub(40)..].join("\n");
    if text.chars().count() > 4000 {
        text = text.chars().rev().take(4000).collect::<Vec<_>>().into_iter().rev().collect();
    }
    Heard::Output { id: id.as_str().unwrap_or_default().to_owned(), text }
}

/// `tool hint`: the tool and the first line of its most telling argument, at most 80 characters.
fn doing(name: &str, input: &Value) -> Heard {
    let input = match input { Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| input.clone()), v => v.clone() };
    let hint = match &input {
        Value::String(s) => s.clone(),
        v => ["description", "command", "cmd", "file_path", "path", "pattern", "query", "url", "prompt"].iter().find_map(|k| match &v[*k] {
            Value::String(s) => Some(s.clone()),
            Value::Array(a) => Some(a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
            _ => None,
        }).unwrap_or_default(),
    };
    let line = format!("{name} {}", hint.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""));
    let line = line.trim();
    Heard::Doing(if line.chars().count() > 80 { format!("{}…", line.chars().take(79).collect::<String>()) } else { line.to_owned() })
}

/// Own (owner report 2026-11-27, BUGS #354): Claude Code records a long paste wrapped in `<pasted_content id="N">` …
/// `</pasted_content id="N">`; the chat showed it twice (the text sent, then the wrapped one). The tags are left out.
fn unwrapped(text: &str) -> String {
    let mut out = text.to_owned();
    for tag in ["<pasted_content", "</pasted_content"] {
        while let Some(start) = out.find(tag) {
            let Some(end) = out[start..].find('>') else { break };
            let mut end = start + end + 1;
            if out[end..].starts_with("\r\n") { end += 2 } else if out[end..].starts_with('\n') { end += 1 }
            out.replace_range(start..end, "");
        }
    }
    out.trim().to_owned()
}

// What Claude Code records as the person's but is its own: slash-command echoes, hook and task notices.
const CLAUDE_TAGS: [&str; 5] = ["<command-", "<local-command-", "<task-notification", "<system-reminder", "<bash-"];

/// Own (BUGS #468): the task a tool call starts, when it is a sub-agent, a shell left running or a monitor.
fn task(block: &Value, at: i64) -> Option<Heard> {
    let input = &block["input"];
    let background = input["run_in_background"] == true;
    let kind = match block["name"].as_str()? {
        "Agent" | "Task" => "agent",
        "Bash" | "PowerShell" if background => "shell",
        "Monitor" => "monitor",
        _ => return None,
    };
    let line = |k: &str| input[k].as_str().and_then(|s| s.lines().map(str::trim).find(|l| !l.is_empty()));
    let title = ["description", "command", "prompt"].iter().find_map(|k| line(k)).unwrap_or(kind);
    let title = if title.chars().count() > 80 { format!("{}…", title.chars().take(79).collect::<String>()) } else { title.to_owned() };
    let command = line("command").unwrap_or_default().to_owned();
    Some(Heard::Task { id: block["id"].as_str().unwrap_or_default().to_owned(), kind, title, background: background || kind == "monitor", at, command })
}

/// Own (BUGS #468): the `<task-notification>`s a line carries (the queue's, the person's turn, or the attachment of a
/// queued command): the call ids they end and their status. Own (owner report 2026-12-07, BUGS #513): one names its
/// task by its call id, or only by the task's own id (a sub-agent's end, a notice for several at once); a monitor's
/// event ends nothing, its expiry does.
fn finished(line: &Value) -> Vec<Heard> {
    let Some(text) = [line["content"].as_str(), line["message"]["content"].as_str(), line["attachment"]["prompt"].as_str()].into_iter().flatten()
        .find(|t| t.contains("<task-notification>")) else { return vec![] };
    let mut out = vec![];
    for block in text.split("<task-notification>").skip(1) {
        let block = block.split("</task-notification>").next().unwrap_or(block);
        let all = |tag: &str| -> Vec<String> {
            block.split(&format!("<{tag}>")).skip(1).filter_map(|r| r.split_once(&format!("</{tag}>"))).map(|(m, _)| m.trim().to_owned()).filter(|m| !m.is_empty()).collect()
        };
        let status = match (all("status").pop(), all("event").pop()) {
            (Some(s), _) => s,
            (None, Some(e)) if e.starts_with("[Monitor expired") => "expired".into(),
            (None, Some(_)) => continue,
            (None, None) => String::new(),
        };
        let calls = all("tool-use-id");
        for id in if calls.is_empty() { all("task-id") } else { calls } {
            out.push(Heard::Finished { id, status: status.clone() });
        }
    }
    out
}

/// Own (BUGS #513): the task a `TaskStop` answer says it stopped (`{"message":"Successfully stopped task: b2h1ely5s (…`).
fn stopped(content: &Value) -> Option<Heard> {
    let text = match content { Value::String(s) => s.clone(), _ => text_of(content, &["text"]) };
    let rest = &text[text.find("Successfully stopped task: ")? + "Successfully stopped task: ".len()..];
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!id.is_empty()).then(|| Heard::Finished { id, status: "killed".into() })
}

/// One line of a Claude Code transcript. A sub-agent's lines (`isSidechain`) are not the conversation.
pub fn claude(line: &Value) -> Vec<Heard> {
    let message = &line["message"];
    if line["isSidechain"] == true { return vec![]; }
    let done = finished(line);
    if !done.is_empty() { return done; }
    match line["type"].as_str() {
        Some("user") => {
            let content = &message["content"];
            if let Some(results) = content.as_array().filter(|b| b.iter().any(|b| b["type"] == "tool_result")) {
                return results.iter().filter(|b| b["type"] == "tool_result").flat_map(|b| [Some(output(&b["tool_use_id"], &b["content"])), stopped(&b["content"])]).flatten().collect();
            }
            if line["isMeta"] == true || line["isCompactSummary"] == true || line["promptSource"] == "system" { return vec![]; }
            let text = text_of(content, &["text"]);
            if text.starts_with("[Request interrupted") { return vec![Heard::Done]; }
            if text.is_empty() || CLAUDE_TAGS.iter().any(|t| text.starts_with(t)) { return vec![]; }
            vec![Heard::Person(unwrapped(&text))]
        }
        Some("assistant") => {
            let mut heard: Vec<Heard> = message["content"].as_array().into_iter().flatten().filter_map(|b| match b["type"].as_str() {
                Some("text") => b["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(|t| Heard::Agent(t.to_owned())),
                Some("tool_use") => Some(doing(b["name"].as_str().unwrap_or(""), &b["input"])),
                _ => None,
            }).collect();
            heard.extend(message["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use").map(|b| tool(&b["id"], b["name"].as_str().unwrap_or(""), &b["input"])));
            let at = line["timestamp"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map_or(0, |t| t.timestamp_millis());
            heard.extend(message["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_use").filter_map(|b| task(b, at)));
            if message["stop_reason"] == "end_turn" { heard.push(Heard::Done); }
            let u = &message["usage"];
            if u.is_object() {
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                heard.push(Heard::Tokens(Tokens { id: message["id"].as_str().unwrap_or("").to_owned(), model: message["model"].as_str().unwrap_or("").to_owned(),
                    effort: line["effort"].as_str().unwrap_or("").to_owned(), input: n("input_tokens"), cache_write: n("cache_creation_input_tokens"), cache_read: n("cache_read_input_tokens"), output: n("output_tokens"),
                    context: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"), window: 0, total: false }));
            }
            heard
        }
        Some("system") if line["subtype"] == "turn_duration" => vec![Heard::Done],
        _ => vec![],
    }
}

/// One line of a Codex rollout. What Codex sends as the person's but is its own (AGENTS.md, `<environment_context>`)
/// is left out; Orkestri's own tags (`<orkestri-...>`) are the person's.
pub fn codex(line: &Value) -> Vec<Heard> {
    let p = &line["payload"];
    let name = p["name"].as_str().unwrap_or("");
    match (line["type"].as_str(), p["type"].as_str()) {
        (Some("response_item"), Some("message")) => {
            let text = text_of(&p["content"], &["input_text", "output_text"]);
            match p["role"].as_str() {
                _ if text.is_empty() => vec![],
                Some("assistant") => vec![Heard::Agent(text)],
                Some("user") if !(text.starts_with('<') && !text.starts_with("<orkestri-")) && !text.starts_with("# AGENTS.md") => vec![Heard::Person(text)],
                _ => vec![],
            }
        }
        (Some("response_item"), Some("function_call")) => vec![doing(name, &p["arguments"]), tool(&p["call_id"], name, &p["arguments"])],
        (Some("response_item"), Some("custom_tool_call")) => vec![doing(name, &p["input"]), tool(&p["call_id"], name, &p["input"])],
        (Some("response_item"), Some("local_shell_call")) => vec![doing("shell", &p["action"]), tool(&p["call_id"], "shell", &p["action"])],
        (Some("response_item"), Some("function_call_output" | "custom_tool_call_output")) => vec![output(&p["call_id"], &p["output"])],
        (Some("event_msg"), Some("task_complete" | "turn_complete" | "turn_aborted")) => vec![Heard::Done],
        // Own (BUGS #395): Codex's running totals, and the model of the turn.
        (Some("event_msg"), Some("token_count")) if p["info"].is_object() => {
            let (t, last) = (&p["info"]["total_token_usage"], &p["info"]["last_token_usage"]);
            let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
            vec![Heard::Tokens(Tokens { input: n(t, "input_tokens").saturating_sub(n(t, "cached_input_tokens")), cache_read: n(t, "cached_input_tokens"), output: n(t, "output_tokens"),
                context: n(last, "input_tokens"), window: p["info"]["model_context_window"].as_u64().unwrap_or(0), total: true, ..Default::default() })]
        }
        (Some("turn_context"), _) if line["payload"]["model"].is_string() => vec![Heard::Tokens(Tokens { model: line["payload"]["model"].as_str().unwrap_or("").to_owned(), effort: line["payload"]["effort"].as_str().unwrap_or("").to_owned(), ..Default::default() })],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use serde_json::json;
    use std::io::Write;

    // Synthetic lines in the shape of Claude Code 2.1 transcripts (record types and field names only).
    fn user(content: Value, extra: Value) -> Value {
        let mut v = json!({ "type": "user", "isSidechain": false, "sessionId": "S", "message": { "role": "user", "content": content } });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v
    }
    fn assistant(blocks: Value, stop: Value) -> Value {
        json!({ "type": "assistant", "isSidechain": false, "message": { "role": "assistant", "content": blocks, "stop_reason": stop } })
    }

    /// BUGS #468: sub-agents, shells left running and monitors begin with their call and end with their notice.
    #[test]
    fn claude_lines_give_the_tasks_an_agent_leaves_running() {
        let mut line = assistant(json!([{ "type": "tool_use", "id": "a1", "name": "Agent", "input": { "description": "Find the bug", "prompt": "..." } },
            { "type": "tool_use", "id": "b1", "name": "Bash", "input": { "command": "cargo build", "description": "Build it", "run_in_background": true } },
            { "type": "tool_use", "id": "b2", "name": "Bash", "input": { "command": "ls" } },
            { "type": "tool_use", "id": "m1", "name": "Monitor", "input": { "command": "until x; do sleep 2; done" } }]), Value::Null);
        line["timestamp"] = json!("2026-12-01T10:00:00.000Z");
        let tasks: Vec<Heard> = claude(&line).into_iter().filter(|h| matches!(h, Heard::Task { .. })).collect();
        let at = 1796119200000;
        assert_eq!(tasks, [Heard::Task { id: "a1".into(), kind: "agent", title: "Find the bug".into(), background: false, at, command: "".into() },
            Heard::Task { id: "b1".into(), kind: "shell", title: "Build it".into(), background: true, at, command: "cargo build".into() },
            Heard::Task { id: "m1".into(), kind: "monitor", title: "until x; do sleep 2; done".into(), background: true, at, command: "until x; do sleep 2; done".into() }]);
        let notice = "<task-notification>
<task-id>x</task-id>
<tool-use-id>b1</tool-use-id>
<status>completed</status>
</task-notification>";
        let done = Heard::Finished { id: "b1".into(), status: "completed".into() };
        assert_eq!(claude(&json!({ "type": "queue-operation", "operation": "enqueue", "content": notice })), [done.clone()]);
        assert_eq!(claude(&user(json!(notice), json!({}))), [done]);
        // BUGS #513: an end named only by the tasks' own ids, a monitor's expiry (its events end nothing), a TaskStop.
        let finished = |id: &str, status: &str| Heard::Finished { id: id.into(), status: status.into() };
        let both = "<task-notification>\n<task-id>a1</task-id>\n<task-id>a2</task-id>\n<status>stopped</status>\n</task-notification>";
        assert_eq!(claude(&json!({ "type": "queue-operation", "content": both })), [finished("a1", "stopped"), finished("a2", "stopped")]);
        let event = "<task-notification> <task-id>m9</task-id> <summary>Monitor event</summary> <event>pass 4</event></task-notification>";
        assert_eq!(claude(&json!({ "type": "queue-operation", "content": event })), []);
        let expired = "<task-notification> <task-id>m9</task-id> <event>[Monitor expired after 5m with no events delivered.]</event></task-notification>";
        assert_eq!(claude(&json!({ "type": "queue-operation", "content": expired })), [finished("m9", "expired")]);
        let stop = user(json!([{ "type": "tool_result", "tool_use_id": "s1", "content": "{\"message\":\"Successfully stopped task: b2h1ely5s (cargo build)\"}" }]), json!({}));
        assert_eq!(claude(&stop)[1], finished("b2h1ely5s", "killed"));
    }

    #[test]
    fn claude_lines_give_the_persons_words_the_agents_words_its_tools_and_the_end_of_its_turn() {
        assert_eq!(claude(&user(json!("fix the build"), json!({ "promptSource": "typed" }))), [Heard::Person("fix the build".into())]);
        assert_eq!(claude(&user(json!([{ "type": "text", "text": "look" }, { "type": "image", "source": {} }]), json!({}))), [Heard::Person("look".into())]);
        for own in [user(json!("x"), json!({ "isMeta": true })), user(json!("<command-name>/clear</command-name>"), json!({})), user(json!("<task-notification>t</task-notification>"), json!({})),
            user(json!("summary"), json!({ "isCompactSummary": true })), user(json!("y"), json!({ "promptSource": "system" })),
            user(json!("from a sub-agent"), json!({ "isSidechain": true })), json!({ "type": "api-request-blob", "message": { "role": "user", "content": "z" } })] {
            assert_eq!(claude(&own), [], "{own}");
        }
        assert_eq!(claude(&user(json!([{ "type": "text", "text": "[Request interrupted by user]" }]), json!({}))), [Heard::Done]);
        // BUGS #354: a long paste, as Claude Code records it, is the text inside its tags.
        let pasted = "<pasted_content id=\"6466\">\nKaren quer um share link.\nE seguro.\n</pasted_content id=\"6466\">";
        assert_eq!(claude(&user(json!(pasted), json!({}))), [Heard::Person("Karen quer um share link.\nE seguro.".into())]);
        assert_eq!(claude(&assistant(json!([{ "type": "thinking", "thinking": "hm" }]), json!("tool_use"))), []);
        assert_eq!(claude(&assistant(json!([{ "type": "text", "text": "Reading it.\n" }]), json!("tool_use"))), [Heard::Agent("Reading it.".into())]);
        // BUGS #356: each tool call is also kept by its id with its command, and its result comes back to it.
        let tool = |id: &str, title: &str| Heard::Tool { id: id.into(), title: title.into() };
        assert_eq!(claude(&assistant(json!([{ "type": "tool_use", "id": "tu1", "name": "Bash", "input": { "command": "cargo test\n--all", "description": "Run the tests" } }]), json!("tool_use"))),
            [Heard::Doing("Bash Run the tests".into()), tool("tu1", "Bash(cargo test)")]);
        assert_eq!(claude(&assistant(json!([{ "type": "tool_use", "id": "tu2", "name": "Read", "input": { "file_path": "src/a.rs" } }]), Value::Null)), [Heard::Doing("Read src/a.rs".into()), tool("tu2", "Read(src/a.rs)")]);
        assert_eq!(claude(&user(json!([{ "type": "tool_result", "tool_use_id": "tu1", "content": "ok\n" }]), json!({}))), [Heard::Output { id: "tu1".into(), text: "ok".into() }]);
        let many: String = (1..=50).map(|n| format!("{n}\n")).collect();
        let Heard::Output { text, .. } = output(&json!("x"), &json!([{ "type": "text", "text": many }])) else { panic!() };
        assert_eq!((text.lines().count(), text.lines().next()), (40, Some("11")));
        assert_eq!(claude(&assistant(json!([{ "type": "text", "text": "Done." }]), json!("end_turn"))), [Heard::Agent("Done.".into()), Heard::Done]);
        assert_eq!(claude(&json!({ "type": "system", "subtype": "turn_duration" })), [Heard::Done]);
        assert_eq!(claude(&json!({ "type": "system", "subtype": "stop_hook_summary" })), []);
        let Heard::Doing(long) = doing("Grep", &json!({ "pattern": "x".repeat(200) })) else { panic!() };
        assert_eq!(long.chars().count(), 80);
    }

    #[test]
    fn the_tokens_of_each_answer_are_read() {
        let mut line = assistant(json!([{ "type": "text", "text": "ok" }]), json!(null));
        line["message"]["id"] = json!("msg_1");
        line["message"]["model"] = json!("claude-opus-5-5");
        line["effort"] = json!("xhigh");
        line["message"]["usage"] = json!({ "input_tokens": 10, "cache_creation_input_tokens": 100, "cache_read_input_tokens": 1000, "output_tokens": 50 });
        assert_eq!(claude(&line).last(), Some(&Heard::Tokens(Tokens { id: "msg_1".into(), model: "claude-opus-5-5".into(), effort: "xhigh".into(), input: 10, cache_write: 100, cache_read: 1000, output: 50, context: 1110, window: 0, total: false })));
        let count = json!({ "type": "event_msg", "payload": { "type": "token_count", "info": { "total_token_usage": { "input_tokens": 900, "cached_input_tokens": 400, "output_tokens": 70 },
            "last_token_usage": { "input_tokens": 300 }, "model_context_window": 272000 } } });
        assert_eq!(codex(&count), [Heard::Tokens(Tokens { input: 500, cache_read: 400, output: 70, context: 300, window: 272000, total: true, ..Default::default() })]);
        assert_eq!(codex(&json!({ "type": "turn_context", "payload": { "model": "gpt-5-codex", "effort": "high" } })), [Heard::Tokens(Tokens { model: "gpt-5-codex".into(), effort: "high".into(), ..Default::default() })]);
    }

    #[test]
    fn codex_lines_give_the_persons_words_the_agents_words_its_tools_and_the_end_of_its_turn() {
        let message = |role: &str, kind: &str, text: &str| json!({ "type": "response_item", "payload": { "type": "message", "role": role, "content": [{ "type": kind, "text": text }] } });
        assert_eq!(codex(&message("user", "input_text", "fix the build")), [Heard::Person("fix the build".into())]);
        assert_eq!(codex(&message("user", "input_text", "<orkestri-canvas-note name=\"N\" /> read it")), [Heard::Person("<orkestri-canvas-note name=\"N\" /> read it".into())]);
        for own in [message("user", "input_text", "<environment_context>\n</environment_context>"), message("user", "input_text", "# AGENTS.md instructions for C:\\w"),
            message("developer", "input_text", "rules"), json!({ "type": "response_item", "payload": { "type": "reasoning", "summary": [] } }),
            json!({ "type": "event_msg", "payload": { "type": "token_count" } })] {
            assert_eq!(codex(&own), [], "{own}");
        }
        assert_eq!(codex(&message("assistant", "output_text", "It builds now.")), [Heard::Agent("It builds now.".into())]);
        assert_eq!(codex(&json!({ "type": "response_item", "payload": { "type": "function_call", "name": "shell_command", "call_id": "c1", "arguments": "{\"command\":\"git status\",\"workdir\":\"C:\\\\w\"}" } })),
            [Heard::Doing("shell_command git status".into()), Heard::Tool { id: "c1".into(), title: "shell_command(git status)".into() }]);
        assert_eq!(codex(&json!({ "type": "response_item", "payload": { "type": "function_call", "name": "shell", "arguments": "{\"command\":[\"powershell\",\"-Command\",\"ls\"]}" } }))[0], Heard::Doing("shell powershell -Command ls".into()));
        assert_eq!(codex(&json!({ "type": "response_item", "payload": { "type": "function_call_output", "call_id": "c1", "output": "{\"output\":\"clean\",\"metadata\":{}}" } })), [Heard::Output { id: "c1".into(), text: "clean".into() }]);
        assert_eq!(codex(&json!({ "type": "response_item", "payload": { "type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n*** Update File: a.rs" } }))[0], Heard::Doing("apply_patch *** Begin Patch".into()));
        assert_eq!(codex(&json!({ "type": "event_msg", "payload": { "type": "task_complete", "last_agent_message": "x" } })), [Heard::Done]);
        assert_eq!(codex(&json!({ "type": "event_msg", "payload": { "type": "turn_aborted" } })), [Heard::Done]);
    }

    #[test]
    fn a_transcript_is_read_on_from_the_last_offset_and_a_line_still_being_written_waits() {
        let tmp = Tmp::new("ork-transcript-");
        let path = tmp.join("s.jsonl");
        write(&path, format!("{}\n", user(json!("before"), json!({}))));
        let mut tail = Tail::new(path.clone(), Agent::Claude, SystemTime::now() + std::time::Duration::from_secs(60));
        assert_eq!(tail.offset, std::fs::metadata(&path).unwrap().len(), "a file made before the watch is read from its end");
        assert_eq!(tail.read(), []);
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        let answer = assistant(json!([{ "type": "text", "text": "hi" }]), json!("end_turn")).to_string();
        write!(file, "{}\n{}", user(json!("oi"), json!({})), &answer[..10]).unwrap();
        assert_eq!(tail.read(), [Heard::Person("oi".into())]);
        writeln!(file, "{}", &answer[10..]).unwrap();
        assert_eq!(tail.read(), [Heard::Agent("hi".into()), Heard::Done]);
        assert_eq!(tail.offset, std::fs::metadata(&path).unwrap().len());
        assert_eq!(tail.read(), [], "nothing new");
        write(&path, "{}\n");
        assert_eq!(tail.read(), [], "a shorter file is read on from its end");
        assert_eq!(Tail::new(tmp.join("new.jsonl"), Agent::Codex, SystemTime::now()).offset, 0, "a session not on disk yet is read from its start");
    }

    // BUGS #528: an end queued while the agent was busy (Claude Code 2.1.337's lines, shortened) reaches the tasks.
    #[test]
    fn a_task_end_queued_while_the_agent_works_is_read() {
        let tmp = Tmp::new("ork-transcript-queue-");
        let path = tmp.join("s.jsonl");
        let notice = "<task-notification> <task-id>b5</task-id> <tool-use-id>t5</tool-use-id> <status>failed</status> </task-notification>";
        write(&path, format!("{}\n{}\n", json!({ "type": "queue-operation", "operation": "enqueue", "content": notice }),
            json!({ "type": "attachment", "isSidechain": false, "attachment": { "type": "queued_command", "prompt": notice } })));
        let end = Heard::Finished { id: "t5".into(), status: "failed".into() };
        assert_eq!(Tail::new(path, Agent::Claude, SystemTime::UNIX_EPOCH).read(), [end.clone(), end]);
    }

    #[test]
    fn a_claude_process_is_mapped_to_its_session_transcript_and_a_codex_one_to_its_rollout() {
        let tmp = Tmp::new("ork-transcript-map-");
        let (other, config) = (tmp.join("other"), tmp.join("config"));
        write(config.join("sessions/4242.json"), json!({ "pid": 4242, "sessionId": "0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab", "cwd": "C:\\work\\my app", "procStart": "134000000000000000", "status": "idle" }).to_string());
        let dirs = [other.clone(), config.clone()];
        assert_eq!(agent_of("C:\\x\\claude.exe", 4242, &dirs), Some(Agent::Claude));
        assert_eq!(agent_of("C:\\x\\node.exe", 4242, &dirs), Some(Agent::Claude), "an npm Claude is node");
        assert_eq!(agent_of("C:\\x\\node.exe", 7, &dirs), None);
        assert_eq!(agent_of("C:\\x\\codex-x86_64-pc-windows-msvc.exe", 7, &dirs), Some(Agent::Codex));
        assert_eq!(claude_transcript(&dirs, 4242, "134000000000000000"), Some(config.join("projects/C--work-my-app/0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab.jsonl")));
        assert_eq!(claude_transcript(&dirs, 4242, "134000000000000001"), None, "another process that got the pid again");
        assert_eq!(claude_transcript(&dirs, 99, "1"), None);

        let home = tmp.join("codex");
        let meta = |cwd: &str, source: Value, parent: Value| format!("{}\n", json!({ "type": "session_meta", "payload": { "id": "x", "cwd": cwd, "source": source, "parent_thread_id": parent } }));
        let day = home.join("sessions/2026/11/20");
        write(day.join("rollout-a.jsonl"), meta("C:\\work\\a", json!("cli"), Value::Null));
        write(day.join("rollout-b.jsonl"), meta("C:\\work\\b", json!("cli"), Value::Null));
        write(day.join("rollout-sub.jsonl"), meta("C:\\work\\b", json!({ "subagent": {} }), json!("p")));
        let started = ms(SystemTime::now()) - 1000;
        let homes = [home.clone()];
        assert_eq!(codex_rollout(&homes, started, Some("c:/work/b/"), &[]), Some(day.join("rollout-b.jsonl")), "the same folder first, never a sub-agent's");
        assert_eq!(codex_rollout(&homes, started, Some("C:\\work\\a"), &[]), Some(day.join("rollout-a.jsonl")));
        assert_eq!(codex_rollout(&homes, started, Some("C:\\work\\b"), &[day.join("rollout-b.jsonl")]), Some(day.join("rollout-a.jsonl")), "one taken by another terminal is not this one's");
        assert_eq!(codex_rollout(&homes, started + 60_000, Some("C:\\work\\b"), &[]), None, "nothing written since that Codex started");
    }
}
