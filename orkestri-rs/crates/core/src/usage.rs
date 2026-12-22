//! Agent usage (usage.cjs). Real sources only: Codex session rate-limit events and the quota scalars
//! Claude Code's statusLine bridge and `/usage` cache leave, and what each agent's own service answers about its limits
//! (Codex's app-server, Claude's usage endpoint); the quota buckets the Antigravity CLI's status line gives the same
//! bridge (docs/usage.md). Only numbers, enums, bucket ids and model names leave.
use ork_os::NoWindow;
use crate::{Emit, iso, num, parse_date};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const TAIL_BYTES: u64 = 1 << 20;
const MAX_FILES: usize = 8;
// Own (owner request 2026-11-18): the colours of the original usage box (measured: Codex #47A180, Claude #CB7B51).
const DEFAULT_COLOR: &str = "#47A180";
fn finite(v: Option<&Value>) -> Option<f64> { v?.as_f64() }
fn rec(v: Option<&Value>) -> bool { v.is_some_and(Value::is_object) }
fn color(choice: &Value, default: &str) -> String {
    choice["colorHex"].as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or(default).to_string()
}
fn node_code(e: &std::io::Error) -> &'static str {
    match e.kind() { std::io::ErrorKind::NotFound => "ENOENT", std::io::ErrorKind::PermissionDenied => "EACCES", _ => "error" }
}

// Newest rollout files first, from the newest YYYY/MM/DD folders only (bounded, no profile walk).
fn newest_rollouts(sessions: &Path) -> std::io::Result<Vec<(PathBuf, f64, u64)>> {
    let desc = |dir: &Path| -> std::io::Result<Vec<String>> {
        let entries = match fs::read_dir(dir) { Ok(e) => e, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]), Err(e) => return Err(e) };
        let mut names: Vec<String> = entries.filter_map(|e| e.ok()).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).collect();
        names.sort();
        names.reverse();
        Ok(names)
    };
    let mut files = vec![];
    let done = |mut files: Vec<(PathBuf, f64, u64)>| { files.sort_by(|a, b| b.1.total_cmp(&a.1)); files.truncate(MAX_FILES); files };
    for y in desc(sessions)? {
        for m in desc(&sessions.join(&y))? {
            for d in desc(&sessions.join(&y).join(&m))? {
                let dir = sessions.join(&y).join(&m).join(&d);
                for e in fs::read_dir(&dir)? {
                    let name = e?.file_name().to_string_lossy().into_owned();
                    if name.starts_with("rollout-") && name.ends_with(".jsonl") {
                        let st = fs::metadata(dir.join(&name))?;
                        let mtime = st.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
                        files.push((dir.join(&name), mtime, st.len()));
                    }
                }
                if files.len() >= MAX_FILES { return Ok(done(files)); }
            }
        }
    }
    Ok(done(files))
}

// Last token_count event of one file that carries at least one rate-limit window.
fn last_rate_limits(file: &Path) -> std::io::Result<Option<(Value, Value)>> {
    let mut f = fs::File::open(file)?;
    let size = f.metadata()?.len();
    let length = size.min(TAIL_BYTES);
    f.seek(SeekFrom::Start(size - length))?;
    let mut buffer = vec![0; length as usize];
    f.read_exact(&mut buffer)?;
    let text = String::from_utf8_lossy(&buffer);
    for line in text.split('\n').rev() {
        if !line.contains("\"rate_limits\"") { continue; }
        let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
        let limits = if event["type"] == "event_msg" && event["payload"]["type"] == "token_count" { event["payload"].get("rate_limits") } else { None };
        if let Some(l) = limits.filter(|l| rec(Some(l)) && (rec(l.get("primary")) || rec(l.get("secondary")))) { return Ok(Some((event.get("timestamp").cloned().unwrap_or(Value::Null), l.clone()))); }
    }
    Ok(None)
}

fn window(id: &str, raw: Option<&Value>, event_ms: Option<f64>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let (minutes, used) = (finite(raw.get("window_minutes")), finite(raw.get("used_percent")));
    let mut reset = finite(raw.get("resets_at"));
    if let Some(r) = reset.filter(|r| *r < 1e12) { reset = Some(r * 1000.0); } // Codex writes Unix seconds
    if reset.is_none() && let (Some(s), Some(e)) = (finite(raw.get("resets_in_seconds")), event_ms) { reset = Some(e + s * 1000.0); }
    let duration = minutes.map(|m| m * 60.0);
    Some(json!({ "id": id, "title": match duration { None => json!({ "key": if id == "primary" { "session" } else { "weekly" } }), Some(d) => json!({ "durationSeconds": num(d) }) },
        "usedFraction": used.map(|u| num((u / 100.0).max(0.0))), "resetsAt": reset.and_then(iso), "durationSeconds": duration.map(num) }))
}

/// One rate_limits event to the host's snapshot shape. Missing numbers stay null.
pub fn codex_snapshot(at: &Value, limits: &Value, now_ms: f64, provider_id: &str) -> Value {
    let event_ms = at.as_str().map(parse_date).filter(|f| f.is_finite());
    let windows: Vec<Value> = [window("primary", limits.get("primary"), event_ms), window("secondary", limits.get("secondary"), event_ms)].into_iter().flatten().collect();
    let is_stale = windows.iter().any(|w| w["resetsAt"].as_str().is_some_and(|r| parse_date(r) <= now_ms));
    let reached = limits["rate_limit_reached_type"].as_str();
    let mut used: Vec<&str> = vec![];
    let rings: Vec<Value> = windows.iter().map(|w| {
        let mut slot = match w["durationSeconds"].as_f64() { None => if w["id"] == "primary" { "session" } else { "weekly" }, Some(d) => if d <= 86400.0 { "session" } else { "weekly" } };
        if used.contains(&slot) { slot = "special"; }
        used.push(slot);
        json!({ "slot": slot, "meterID": provider_id, "windowID": w["id"] })
    }).collect();
    json!({ "snapshot": { "availability": "available", "plan": limits["plan_type"].as_str(),
            // a past reset makes the old verdict unknown
            "ordinaryUsageAllowed": if is_stale { Value::Null } else { json!(reached.is_none()) },
            "meters": [{ "id": provider_id, "label": { "key": "plan" }, "plan": null, "limitReachedReason": reached, "windows": windows }], "diagnostics": [] },
        "rings": rings, "isStale": is_stale, "lastSuccessAt": event_ms.and_then(iso) })
}
fn merge(mut base: Value, extra: Value) -> Value { for (k, v) in extra.as_object().unwrap() { base[k] = v.clone(); } base }
// A provider with nothing read yet, "disabled" when its choice switched it off.
fn idle_provider(id: &str, name: &str, choices: &Value, default: &str) -> Value {
    let enabled = choices[id]["isEnabled"].as_bool().unwrap_or(true);
    json!({ "id": id, "name": name, "record": { "digest": null, "provenance": "bundled", "updateAvailable": false, "issue": null },
        "executablePath": null, "isEnabled": enabled, "colorHex": color(&choices[id], default), "accounts": null, "accountId": null, "sourceProviderID": null, "defaultEnabled": true,
        "phase": { "kind": if enabled { "waiting" } else { "disabled" } }, "snapshot": null, "lastSuccessAt": null, "isStale": false, "showsRing": enabled, "canRefresh": enabled, "rings": [] })
}
// A plain file of at most `max` bytes as JSON; none when it is missing.
fn read_json(file: &Path, max: u64, what: &str) -> Result<Option<Value>, String> {
    let Ok(m) = fs::symlink_metadata(file) else { return Ok(None) };
    if !m.is_file() || m.file_type().is_symlink() || m.len() > max { return Err(what.into()); }
    serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?).map(Some).map_err(|e| e.to_string())
}

// Own (owner request 2026-11-18): Codex writes its limits into a session log only after a turn; at its limit (the
// owner's case: 100 %) no turn runs and no log is written. Its own `codex app-server` answers `account/rateLimits/read`
// without a turn, as its TUI asks it: (fetched at ms, the event's limits in the session log's shape).
/// Asks the Codex of `codex_home` for its account's rate limits: the `account/rateLimits/read` result, or None.
pub type Probe = Arc<dyn Fn(&Path) -> Option<Value> + Send + Sync>;
const PROBE_EVERY_MS: f64 = 5.0 * 60000.0;

/// The app-server's answer in the shape of a session log's `rate_limits` (snake case, minutes, Unix seconds).
pub fn limits_of_app_server(result: &Value) -> Option<Value> {
    let r = if result["rateLimitsByLimitId"]["codex"].is_object() { &result["rateLimitsByLimitId"]["codex"] } else { &result["rateLimits"] };
    let w = |x: &Value| if x.is_object() { json!({ "used_percent": x["usedPercent"], "window_minutes": x["windowDurationMins"], "resets_at": x["resetsAt"] }) } else { Value::Null };
    let limits = json!({ "primary": w(&r["primary"]), "secondary": w(&r["secondary"]), "plan_type": r["planType"], "rate_limit_reached_type": r["rateLimitReachedType"] });
    (limits["primary"].is_object() || limits["secondary"].is_object()).then_some(limits)
}

/// The real probe: `codex app-server` (the `codex` on the search path) with this CODEX_HOME, one JSON-RPC exchange over
/// stdio (initialize, initialized, account/rateLimits/read), 20 s at most; the process is ended after it.
pub fn codex_rate_limits(codex_home: &Path) -> Option<Value> {
    use std::io::{BufRead, BufReader, Write};
    // Windows: through cmd, which finds npm's codex.cmd.
    let (program, args): (&str, &[&str]) = if cfg!(windows) { ("cmd", &["/C", "codex", "app-server"]) } else { ("codex", &["app-server"]) };
    let mut child = std::process::Command::new(program).args(args).env("CODEX_HOME", codex_home)
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .no_window().spawn().ok()?; // CREATE_NO_WINDOW
    let (tx, rx) = channel::<Value>();
    let out = child.stdout.take()?;
    std::thread::spawn(move || for line in BufReader::new(out).lines().map_while(Result::ok) { if let Ok(v) = serde_json::from_str::<Value>(&line) && tx.send(v).is_err() { break; } });
    let mut stdin = child.stdin.take()?;
    let mut send = |v: Value| writeln!(stdin, "{v}").and_then(|_| stdin.flush()).ok();
    let end = std::time::Instant::now() + Duration::from_secs(20);
    let wait = |id: i64| loop {
        let left = end.checked_duration_since(std::time::Instant::now())?;
        match rx.recv_timeout(left) { Ok(v) if v["id"] == id => return Some(v), Ok(_) => {}, Err(_) => return None }
    };
    let answer = (|| {
        send(json!({ "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "orkestri", "title": "Orkestri", "version": env!("CARGO_PKG_VERSION") } } }))?;
        wait(1)?;
        send(json!({ "method": "initialized" }))?;
        send(json!({ "id": 2, "method": "account/rateLimits/read" }))?;
        wait(2)?.get("result").cloned()
    })();
    let _ = child.kill();
    let _ = child.wait();
    answer
}

// Own (owner request 2026-11-19, BUGS #91): Claude Code keeps its per-model limits (Fable) only in its `/usage` cache,
// written when someone opens `/usage`; its status line carries none. Its usage endpoint answers what `/usage` shows.
/// Asks the usage endpoint of the Claude Code signed in at `claude_dir`: the `utilization` object of its `/usage` cache,
/// or None. The profile's own token goes only to that endpoint, through the system's curl, as a header on stdin (never
/// on a command line); an expired token is not sent.
pub fn claude_usage(claude_dir: &Path) -> Option<Value> {
    use std::io::Write;
    let credentials: Value = serde_json::from_slice(&fs::read(claude_dir.join(".credentials.json")).ok()?).ok()?;
    let oauth = &credentials["claudeAiOauth"];
    let token = oauth["accessToken"].as_str().filter(|t| !t.is_empty() && !t.contains(['\r', '\n']))?;
    if finite(oauth.get("expiresAt")).is_some_and(|e| e <= crate::now_ms()) { return None; }
    let mut child = std::process::Command::new(ork_os::system_tool("curl")).args(["-s", "-f", "--max-time", "20", "-H", "@-", "https://api.anthropic.com/api/oauth/usage"])
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
        .no_window().spawn().ok()?; // CREATE_NO_WINDOW
    let mut stdin = child.stdin.take()?;
    let sent = write!(stdin, "Authorization: Bearer {token}\nanthropic-beta: oauth-2025-04-20\n");
    drop(stdin);
    let out = child.wait_with_output().ok()?;
    if sent.is_err() || !out.status.success() { return None; }
    serde_json::from_slice::<Value>(&out.stdout).ok().filter(Value::is_object)
}

const CODEX: usize = 0;
const CLAUDE: usize = 1;

/// The provider of one agent: (its agentType, its provider id).
const AGENTS: [(&str, &str); 3] = [("codex", "codex"), ("claudeCode", "claude"), ("antigravityCLI", "antigravity")];

#[derive(Default)]
struct State { enabled: bool, choices: Value, agents: Vec<String>, timer: Option<Sender<()>>, cache_key: Option<String>, found: Option<(Value, Value)>, last_sent: Option<String>,
    // per probe (CODEX, CLAUDE): when it was last asked, whether it is running, its last answer and when it came
    asked_at: [Option<f64>; 2], asking: [bool; 2], server: [Option<(f64, Value)>; 2] }
pub struct Usage { codex_home: PathBuf, claude_usage_file: PathBuf, claude_config_file: PathBuf, antigravity_usage_file: PathBuf, emit: Emit, now: Arc<dyn Fn() -> f64 + Send + Sync>, interval: Duration, st: Mutex<State>, me: Weak<Usage>, probes: Mutex<[Option<Probe>; 2]> }

impl Usage {
    /// `codex_home`/`claude_dir` default from `CODEX_HOME`/`CLAUDE_CONFIG_DIR` of the core's environment; the Antigravity
    /// file is the bridge's in `<home>/.gemini/antigravity-cli`.
    pub fn new(codex_home: PathBuf, claude_usage_file: PathBuf, antigravity_usage_file: PathBuf, emit: Emit, now: Arc<dyn Fn() -> f64 + Send + Sync>, interval: Duration) -> Arc<Usage> {
        let claude_config_file = claude_usage_file.parent().unwrap_or(Path::new("")).join(".claude.json");
        Arc::new_cyclic(|me| Usage { codex_home, claude_usage_file, claude_config_file, antigravity_usage_file, emit, now, interval, st: Mutex::default(), me: me.clone(), probes: Mutex::default() })
    }
    // Own (owner request 2026-11-20, BUGS #125): an agent's limits are read, and its service asked, only while the agent is
    // in this profile: a terminal of its type (the host's `agents`), or what its CLI leaves here once it ran.
    fn present(&self, st: &State, agent: &str) -> bool {
        st.agents.iter().any(|a| a == agent) || match agent {
            "codex" => self.codex_home.join("sessions").is_dir(),
            "claudeCode" => self.claude_config_file.is_file() || self.claude_usage_file.is_file(),
            _ => self.antigravity_usage_file.is_file(),
        }
    }
    /// The Codex app-server probe used when no session log holds limits (none: the logs only).
    pub fn set_probe(&self, probe: Option<Probe>) { self.probes.lock().unwrap_or_else(|e| e.into_inner())[CODEX] = probe; }
    /// The Claude usage probe (`claude_usage`), asked with the Claude config folder (none: the local files only).
    pub fn set_claude_probe(&self, probe: Option<Probe>) { self.probes.lock().unwrap_or_else(|e| e.into_inner())[CLAUDE] = probe; }
    // Starts one probe on its own thread when none ran in the last minutes; its answer is published when it comes.
    fn ask_server(&self, which: usize, st: &mut State) {
        let Some(probe) = self.probes.lock().unwrap_or_else(|e| e.into_inner())[which].clone() else { return };
        let now = (self.now)();
        if st.asking[which] || st.asked_at[which].is_some_and(|a| now - a < PROBE_EVERY_MS) { return; }
        (st.asking[which], st.asked_at[which]) = (true, Some(now));
        let home = if which == CODEX { self.codex_home.clone() } else { self.claude_usage_file.parent().unwrap_or(Path::new("")).to_path_buf() };
        let me = self.me.clone();
        std::thread::spawn(move || {
            let found = probe(&home).filter(Value::is_object);
            let found = if which == CODEX { found.as_ref().and_then(limits_of_app_server) } else { found };
            let Some(me) = me.upgrade() else { return };
            let mut st = me.st.lock().unwrap_or_else(|e| e.into_inner());
            st.asking[which] = false;
            if let Some(v) = found { st.server[which] = Some(((me.now)(), v)); }
            me.publish(&mut st);
        });
    }
    // Re-reads only when the candidate files changed (path, mtime, size).
    fn read(&self, st: &mut State) -> Result<Option<(Value, Value)>, String> {
        let r = (|| -> std::io::Result<()> {
            let files = newest_rollouts(&self.codex_home.join("sessions"))?;
            let key = json!(files.iter().map(|f| json!({ "file": f.0, "mtimeMs": num(f.1), "size": f.2 })).collect::<Vec<_>>()).to_string();
            if st.cache_key.as_ref() != Some(&key) {
                let mut found = None;
                for f in &files { if let Some(x) = last_rate_limits(&f.0)? { found = Some(x); break; } }
                st.cache_key = Some(key);
                st.found = found;
            }
            Ok(())
        })();
        match r {
            Ok(()) => Ok(st.found.clone()),
            Err(e) => { st.cache_key = None; st.found = None; Err(format!("Could not read the Codex session log ({})", node_code(&e))) }
        }
    }
    fn codex_provider(&self, st: &mut State) -> Value {
        let choice = if st.choices["codex"].is_object() { st.choices["codex"].clone() } else { json!({}) };
        let enabled = choice["isEnabled"].as_bool().unwrap_or(true);
        let base = json!({ "id": "codex", "name": "Codex", "record": { "digest": null, "provenance": "bundled", "updateAvailable": false, "issue": null },
            "executablePath": null, "isEnabled": enabled, "colorHex": color(&choice, DEFAULT_COLOR), "accounts": null, "accountId": null, "sourceProviderID": null, "defaultEnabled": true });
        let idle = |phase: Value, rings: bool| json!({ "phase": phase, "snapshot": null, "lastSuccessAt": null, "isStale": false, "showsRing": rings, "canRefresh": rings, "rings": [] });
        if !enabled { return merge(base, idle(json!({ "kind": "disabled" }), false)); }
        let logged = self.read(st);
        // The newer of the session log and the app-server's answer; the app-server is asked while no log holds limits.
        let log_ms = logged.as_ref().ok().and_then(|f| f.as_ref()).and_then(|(at, _)| at.as_str()).map_or(f64::NEG_INFINITY, parse_date);
        if !matches!(logged, Ok(Some(_))) { self.ask_server(CODEX, st); }
        let server = st.server[CODEX].clone().filter(|(at, _)| *at > log_ms).map(|(at, l)| (json!(iso(at)), l));
        match (logged, server) {
            (_, Some((at, limits))) | (Ok(Some((at, limits))), None) => merge(merge(merge(base, json!({ "phase": { "kind": "ready" } })), codex_snapshot(&at, &limits, (self.now)(), "codex")), json!({ "showsRing": true, "canRefresh": true })),
            (Err(e), None) => merge(base, idle(json!({ "kind": "failed", "error": { "kind": "providerError", "message": e } }), true)),
            (Ok(None), None) => merge(base, idle(json!({ "kind": if st.asking[CODEX] { "loading" } else { "waiting" } }), true)),
        }
    }
    fn claude_provider(&self, st: &mut State) -> Value {
        let base = idle_provider("claude", "Claude Code", &st.choices, "#CB7B51");
        if base["isEnabled"] == false { return base; }
        self.ask_server(CLAUDE, st);
        let now = (self.now)();
        let probed = st.server[CLAUDE].clone();
        let r = (|| -> Result<Value, String> {
            let mut reports = vec![];
            // Each model with a weekly limit of its own: its name and that window in a session log's shape.
            let mut models: Vec<(String, Value)> = vec![];
            let mut plan: Option<String> = None;
            if let Some(r) = read_json(&self.claude_usage_file, 16384, "Invalid Claude usage file")? { reports.push(r); }
            // The newer of the endpoint's answer and Claude's /usage cache: (fetched at ms, its `utilization`).
            let mut usage = probed;
            // Claude's /usage cache: only quota scalars; account identifiers and the rest never leave this function.
            if let Some(config) = read_json(&self.claude_config_file, TAIL_BYTES, "Invalid Claude cache file")? {
                // Own (owner request 2026-11-18): the plan the account shows ("Max", "Ultra"), as the original names it.
                plan = config["oauthAccount"]["planDisplayName"].as_str().filter(|p| !p.is_empty() && p.len() <= 40).map(str::to_owned);
                let cached = &config["cachedUsageUtilization"];
                if let Some(fetched) = finite(cached.get("fetchedAtMs")).filter(|f| iso(*f).is_some()).filter(|_| rec(cached.get("utilization")))
                    && usage.as_ref().is_none_or(|(at, _)| *at < fetched) { usage = Some((fetched, cached["utilization"].clone())); }
            }
            let fetched = usage.as_ref().map(|(at, _)| *at);
            if let Some((fetched, utilization)) = &usage {
                let reset_of = |v: &Value| v["resets_at"].as_str().map(parse_date).filter(|r| r.is_finite());
                let mut limits = Map::new();
                for (source, target, minutes) in [("five_hour", "primary", 300), ("seven_day", "secondary", 10080)] {
                    let value = &utilization[source];
                    let Some(u) = finite(value.get("utilization")).filter(|u| *u >= 0.0) else { continue };
                    let mut l = json!({ "used_percent": num(u), "window_minutes": minutes });
                    if let Some(r) = reset_of(value) { l["resets_at"] = num(r / 1000.0); }
                    limits.insert(target.into(), l);
                }
                if !limits.is_empty() { reports.push(json!({ "format": 1, "at": iso(*fetched), "limits": limits })); }
                // Own (owner request 2026-11-19, BUGS #91): every model the source gives a weekly limit of its own, by the
                // name it gives (the older Opus and Sonnet fields, then the list), so a new model shows without a change here.
                let older = [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")].map(|(k, name)| (name.to_owned(), finite(utilization[k].get("utilization")), &utilization[k]));
                let listed = utilization["limits"].as_array().into_iter().flatten().filter(|v| v["kind"] == "weekly_scoped")
                    .filter_map(|v| Some((v["scope"]["model"]["display_name"].as_str().map(str::trim).filter(|n| !n.is_empty() && n.len() <= 40)?.to_owned(), finite(v.get("percent")), v)));
                for (name, percent, value) in older.into_iter().chain(listed) {
                    let Some(percent) = percent.filter(|p| *p >= 0.0) else { continue };
                    if models.iter().any(|(n, _)| *n == name) { continue; }
                    let mut w = json!({ "used_percent": num(percent), "window_minutes": 10080 });
                    if let Some(r) = reset_of(value) { w["resets_at"] = num(r / 1000.0); }
                    models.push((name, w));
                }
            }
            if reports.is_empty() && models.is_empty() { return Ok(base.clone()); }
            let mut data = json!({ "snapshot": { "availability": "available", "plan": null, "ordinaryUsageAllowed": null, "meters": [], "diagnostics": [] },
                "rings": [], "isStale": false, "lastSuccessAt": if models.is_empty() { Value::Null } else { json!(fetched.and_then(iso)) } });
            if !reports.is_empty() {
                reports.sort_by(|a, b| { let (x, y) = (parse_date(a["at"].as_str().unwrap_or("")), parse_date(b["at"].as_str().unwrap_or(""))); y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal) });
                let found = &reports[0];
                if found["format"] != 1 || !found["at"].as_str().is_some_and(|a| parse_date(a).is_finite()) || !found["limits"].is_object() { return Err("Invalid Claude usage data".into()); }
                let mut limits = Map::new();
                for (k, minutes) in [("primary", 300), ("secondary", 10080)] {
                    let v = &found["limits"][k];
                    if v.is_object() && finite(v.get("used_percent")).is_some_and(|u| u >= 0.0) && v["window_minutes"] == minutes { limits.insert(k.into(), v.clone()); }
                }
                if limits.is_empty() { return Err("No Claude quota windows".into()); }
                data = codex_snapshot(&found["at"], &Value::Object(limits), now, "claude");
                data["snapshot"]["meters"][0]["label"] = json!({ "text": "Todos os modelos" });
            }
            if let (Some(fetched), false) = (fetched, models.is_empty()) {
                for (name, raw) in models {
                    let weekly = window("weekly", Some(&raw), Some(fetched)).unwrap();
                    let id = format!("claude-{}", name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>());
                    if weekly["resetsAt"].as_str().is_some_and(|r| parse_date(r) <= now) { data["isStale"] = json!(true); data["snapshot"]["ordinaryUsageAllowed"] = Value::Null; }
                    data["snapshot"]["meters"].as_array_mut().unwrap().push(json!({ "id": id, "label": { "text": name }, "plan": null, "limitReachedReason": null, "windows": [weekly] }));
                    data["rings"].as_array_mut().unwrap().push(json!({ "slot": "special", "meterID": id, "windowID": "weekly" }));
                }
                let last = data["lastSuccessAt"].as_str().map_or(f64::NAN, parse_date);
                data["lastSuccessAt"] = json!(iso(last.min(fetched)).filter(|_| !last.is_nan()));
            }
            if let Some(plan) = plan { data["snapshot"]["plan"] = json!(plan); }
            Ok(merge(merge(base.clone(), json!({ "phase": { "kind": "ready" } })), data))
        })();
        r.unwrap_or_else(|_| merge(base, json!({ "phase": { "kind": "failed", "error": { "kind": "providerError", "message": "Não foi possível ler os dados de uso do Claude Code" } } })))
    }
    // Own (owner request 2026-11-20, BUGS #125): the quota buckets the Antigravity CLI's status line last gave the bridge
    // (statusline.rs), one meter per family of buckets ("gemini-weekly" and "gemini-5h" are Gemini's), a window each.
    fn antigravity_provider(&self, st: &State) -> Value {
        let base = idle_provider("antigravity", "Antigravity", &st.choices, "#4285F4");
        if base["isEnabled"] == false { return base; }
        let failed = || merge(base.clone(), json!({ "phase": { "kind": "failed", "error": { "kind": "providerError", "message": "Não foi possível ler os dados de uso do Antigravity" } } }));
        let report = match read_json(&self.antigravity_usage_file, 16384, "Invalid Antigravity usage file") { Ok(Some(r)) => r, Ok(None) => return base, Err(_) => return failed() };
        let (Some(at), Some(quota)) = (report["at"].as_str().map(parse_date).filter(|a| a.is_finite()), report["quota"].as_object()) else { return failed() };
        const SPANS: [(&str, f64); 6] = [("weekly", 604800.0), ("week", 604800.0), ("7d", 604800.0), ("five-hour", 18000.0), ("five_hour", 18000.0), ("5h", 18000.0)];
        let now = (self.now)();
        let (mut meters, mut rings, mut slots): (Vec<Value>, Vec<Value>, Vec<&str>) = (vec![], vec![], vec![]);
        let (mut stale, mut out) = (false, false);
        for (bucket, q) in quota {
            let Some(left) = finite(q.get("remaining_fraction")).filter(|f| (0.0..=1.0).contains(f)) else { continue };
            let span = SPANS.iter().find(|(s, _)| bucket.ends_with(s)).map(|(s, d)| (*s, *d));
            let family = span.map(|(s, _)| bucket[..bucket.len() - s.len()].trim_end_matches(['-', '_'])).filter(|f| !f.is_empty()).unwrap_or(bucket).to_owned();
            let label: String = family.chars().take(1).flat_map(char::to_uppercase).chain(family.chars().skip(1)).collect();
            let reset = q["reset_time"].as_str().map(parse_date).filter(|r| r.is_finite());
            stale |= reset.is_some_and(|r| r <= now);
            out |= left <= 0.0;
            let window = json!({ "id": bucket, "title": span.map_or(json!({ "text": bucket }), |(_, d)| json!({ "durationSeconds": num(d) })),
                "usedFraction": num(((1.0 - left) * 1e4).round() / 1e4), "resetsAt": reset.and_then(iso), "durationSeconds": span.map(|(_, d)| num(d)) });
            let id = format!("antigravity-{}", family.to_lowercase());
            match meters.iter_mut().find(|m| m["id"] == id.as_str()) {
                Some(m) => m["windows"].as_array_mut().unwrap().push(window),
                None => meters.push(json!({ "id": id, "label": { "text": label }, "plan": null, "limitReachedReason": null, "windows": [window] })),
            }
            let mut slot = match span { Some((_, d)) if d <= 86400.0 => "session", Some(_) => "weekly", None => "special" };
            if slots.contains(&slot) { slot = "special"; }
            slots.push(slot);
            rings.push(json!({ "slot": slot, "meterID": id, "windowID": bucket }));
        }
        if meters.is_empty() { return base; }
        let plan = report["plan"].as_str().filter(|p| !p.is_empty() && p.len() <= 40);
        merge(base, json!({ "phase": { "kind": "ready" }, "rings": rings, "isStale": stale, "lastSuccessAt": iso(at),
            "snapshot": { "availability": "available", "plan": plan, "ordinaryUsageAllowed": if stale { Value::Null } else { json!(!out) }, "meters": meters, "diagnostics": [] } }))
    }
    fn state(&self, st: &mut State) -> Value {
        let mut providers = vec![];
        for (agent, id) in AGENTS {
            if !st.enabled || !self.present(st, agent) { continue; }
            providers.push(match id { "codex" => self.codex_provider(st), "claude" => self.claude_provider(st), _ => self.antigravity_provider(st) });
        }
        let loaded: Vec<Value> = providers.iter().filter(|p| p["isEnabled"] == true).map(|p| p["id"].clone()).collect();
        let can_refresh = providers.iter().any(|p| p["canRefresh"] == true);
        json!({ "isEnabled": st.enabled, "providersDirectory": null, "providers": providers, "loadedProviderIDs": loaded,
            "missingBuiltInProviderIDs": [], "hasUserProviderFiles": false, "canRefreshAny": can_refresh })
    }
    // The host repaints usage only from agentUsageState events, so every change is pushed.
    fn publish(&self, st: &mut State) -> Value {
        let current = self.state(st);
        let text = current.to_string();
        if st.last_sent.as_ref() != Some(&text) { st.last_sent = Some(text); (self.emit)(json!({ "type": "agentUsageState", "payload": current })); }
        current
    }
    fn schedule(&self, st: &mut State) {
        if st.enabled && !self.interval.is_zero() && st.timer.is_none() {
            let (tx, rx) = channel::<()>();
            st.timer = Some(tx);
            let (me, interval) = (self.me.clone(), self.interval);
            std::thread::spawn(move || {
                while rx.recv_timeout(interval) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    let Some(me) = me.upgrade() else { return };
                    let mut st = me.st.lock().unwrap_or_else(|e| e.into_inner());
                    me.publish(&mut st);
                }
            });
        }
        if !st.enabled { st.timer = None; }
    }
    /// `None`: not a usage route. `Err`: the JS TypeError (an invalid request).
    pub fn handle(&self, ty: &str, p: &Value) -> Option<Result<Value, String>> {
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        Some(Ok(crate::reply(true, match ty {
            "agentUsageConfigure" => {
                let Some(enabled) = p["enabled"].as_bool() else { return Some(Err("Invalid usage configuration".into())) };
                st.enabled = enabled;
                st.choices = if p["providers"].is_object() { p["providers"].clone() } else { json!({}) };
                st.agents = p["agents"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
                self.schedule(&mut st);
                json!({ "state": self.publish(&mut st) })
            }
            "agentUsageGetState" => json!({ "state": self.publish(&mut st) }),
            "agentUsageRefresh" => {
                if !AGENTS.iter().any(|(_, id)| p["providerID"] == *id) { return Some(Err("Unknown usage provider".into())); }
                st.cache_key = None;
                st.asked_at = [None; 2];
                self.publish(&mut st);
                json!({})
            }
            "agentUsageRefreshAll" => { st.cache_key = None; st.asked_at = [None; 2]; self.publish(&mut st); json!({}) }
            // no editable provider files exist to restore
            "agentUsageRestoreDefaults" => if p["targets"].is_array() { json!({ "restored": false }) } else { return Some(Err("Invalid restore targets".into())) },
            "agentUsageShutdown" => { st.enabled = false; self.schedule(&mut st); json!({}) }
            _ => return None,
        })))
    }
    pub fn stop(&self) { let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner()); st.enabled = false; self.schedule(&mut st); }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SECRET: &str = "sk-test-SECRET-never-leaves";
    fn now() -> f64 { parse_date("2026-11-15T12:00:00Z") }
    fn future() -> f64 { now() / 1000.0 + 3600.0 }
    fn past() -> f64 { now() / 1000.0 - 60.0 }
    fn event(at: &str, limits: Value) -> String { json!({ "timestamp": at, "type": "event_msg", "payload": { "type": "token_count", "info": { "note": SECRET }, "rate_limits": limits } }).to_string() }

    // Port of the host's usage state reader: false means the host would reject the state.
    fn decode_state(v: &Value) -> bool {
        let nullable = |v: &Value, f: &dyn Fn(&Value) -> bool| v.is_null() || f(v);
        let list = |v: &Value, f: &dyn Fn(&Value) -> bool| v.as_array().is_some_and(|a| a.iter().all(f));
        let one = |v: &Value, options: &[&str]| v.as_str().is_some_and(|s| options.contains(&s));
        let label = |e: &Value| e.is_object() && (e["text"].is_string() || one(&e["key"], &["plan", "session", "weekly", "monthly"]));
        let title = |e: &Value| e["durationSeconds"].is_number() || label(e);
        let win = |e: &Value| e.is_object() && e["id"].is_string() && title(&e["title"]) && nullable(&e["usedFraction"], &Value::is_number) && nullable(&e["resetsAt"], &Value::is_string) && nullable(&e["durationSeconds"], &Value::is_number);
        let meter = |e: &Value| e.is_object() && e["id"].is_string() && label(&e["label"]) && nullable(&e["plan"], &Value::is_string) && nullable(&e["limitReachedReason"], &Value::is_string) && list(&e["windows"], &win);
        let snapshot = |e: &Value| e.is_object() && one(&e["availability"], &["available", "unavailable"]) && nullable(&e["plan"], &Value::is_string) && nullable(&e["ordinaryUsageAllowed"], &Value::is_boolean) && list(&e["meters"], &meter) && list(&e["diagnostics"], &Value::is_string);
        let error = |e: &Value| e.is_object() && (if e["kind"] == "processExited" { e["code"].is_number() } else { one(&e["kind"], &["executableMissing", "timeout", "cancelled", "outputTooLarge", "notSignedIn"]) || (one(&e["kind"], &["launchFailed", "malformedOutput", "providerError", "unsupportedProtocol", "invalidResponse"]) && e["message"].is_string()) });
        let phase = |e: &Value| e.is_object() && if e["kind"] == "failed" { error(&e["error"]) } else { one(&e["kind"], &["disabled", "invalidDefinition", "unsupportedSchema", "executableMissing", "waiting", "loading", "ready"]) };
        let rec_ = |e: &Value| e.is_object() && nullable(&e["digest"], &Value::is_string) && one(&e["provenance"], &["bundled", "modifiedDefault", "custom", "account"]) && e["updateAvailable"].is_boolean() && (e.get("issue").is_some() && nullable(&e["issue"], &Value::is_object));
        let ring = |e: &Value| e.is_object() && one(&e["slot"], &["session", "weekly", "special"]) && e["meterID"].is_string() && e["windowID"].is_string();
        let present = |e: &Value, k: &str| e.get(k).is_some();
        let provider = |e: &Value| e.is_object() && e["id"].is_string() && e["name"].is_string() && rec_(&e["record"]) && phase(&e["phase"]) && present(e, "snapshot") && nullable(&e["snapshot"], &snapshot)
            && present(e, "executablePath") && nullable(&e["executablePath"], &Value::is_string) && present(e, "lastSuccessAt") && nullable(&e["lastSuccessAt"], &Value::is_string) && e["isStale"].is_boolean()
            && e["isEnabled"].is_boolean() && e["colorHex"].is_string() && e["showsRing"].is_boolean() && e["canRefresh"].is_boolean() && list(&e["rings"], &ring)
            && present(e, "accounts") && present(e, "accountId") && present(e, "sourceProviderID") && e["defaultEnabled"].is_boolean();
        v.is_object() && v["isEnabled"].is_boolean() && present(v, "providersDirectory") && list(&v["providers"], &provider) && list(&v["loadedProviderIDs"], &Value::is_string)
            && list(&v["missingBuiltInProviderIDs"], &Value::is_string) && v["hasUserProviderFiles"].is_boolean() && v["canRefreshAny"].is_boolean()
    }

    struct Fx { home: PathBuf, usage: Arc<Usage>, frames: Arc<Mutex<Vec<Value>>> }
    impl Drop for Fx { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.home); } }
    fn fixture(lines: Option<Vec<String>>) -> Fx {
        let home = crate::temp_dir("orkestri-usage-");
        fs::write(home.join("auth.json"), json!({ "tokens": { "access_token": SECRET } }).to_string()).unwrap();
        if let Some(lines) = lines { let day = home.join("sessions\\2026\\11\\15"); fs::create_dir_all(&day).unwrap(); fs::write(day.join("rollout-a.jsonl"), lines.join("\n")).unwrap(); }
        let frames: Arc<Mutex<Vec<Value>>> = Arc::default();
        let f = frames.clone();
        let usage = Usage::new(home.clone(), home.join("claude-usage.json"), home.join("agy-usage.json"), Arc::new(move |v| f.lock().unwrap().push(v)), Arc::new(now), Duration::ZERO);
        Fx { home, usage, frames }
    }
    impl Fx { fn ask(&self, ty: &str, p: Value) -> Value { self.usage.handle(ty, &p).unwrap().unwrap()["result"].clone() } }
    fn find<'a>(state: &'a Value, id: &str) -> &'a Value { state["providers"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap() }

    fn ids(state: &Value) -> Vec<String> { state["providers"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_owned()).collect() }

    // Bug 125 (owner, 2026-11-20): only the agents present in the profile (a terminal of their type, or their CLI's files
    // here) are listed, read and asked; a present one has no invented numbers.
    #[test]
    fn only_the_agents_present_are_listed_and_asked() {
        let fx = fixture(None);
        let asked: Arc<Mutex<usize>> = Arc::default();
        let (a, b) = (asked.clone(), asked.clone());
        fx.usage.set_probe(Some(Arc::new(move |_: &Path| { *a.lock().unwrap() += 1; None })));
        fx.usage.set_claude_probe(Some(Arc::new(move |_: &Path| { *b.lock().unwrap() += 1; None })));
        let none = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        assert!(decode_state(&none));
        assert_eq!(ids(&none), Vec::<String>::new(), "no terminal of an agent and no CLI files: nothing");
        assert_eq!(none["canRefreshAny"], false);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(*asked.lock().unwrap(), 0, "the services of absent agents are not asked");
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {}, "agents": ["codex", "claudeCode", "genericShell"] }))["state"].clone();
        assert!(decode_state(&state));
        assert_eq!(ids(&state), ["codex", "claude"]);
        assert_eq!(find(&state, "codex")["colorHex"], "#47A180");
        let claude = find(&state, "claude");
        assert_eq!((claude["name"].clone(), claude["colorHex"].clone(), claude["phase"]["kind"].clone(), claude["snapshot"].clone()), (json!("Claude Code"), json!("#CB7B51"), json!("waiting"), Value::Null));
        // A CLI that ran in this profile is present with no terminal of its type.
        fs::write(fx.home.join(".claude.json"), "{}").unwrap();
        fs::write(fx.home.join("agy-usage.json"), json!({ "format": 1, "at": iso(now()), "quota": {} }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        assert_eq!(ids(&state), ["claude", "antigravity"]);
        assert_eq!(find(&state, "antigravity")["snapshot"], Value::Null, "no bucket: no data");
        assert!(decode_state(&state));
    }

    // Bug 125: the quota buckets of the Antigravity CLI (its status line's `quota`, kept by the bridge) are its meters.
    #[test]
    fn antigravity_quota_buckets_become_a_meter_per_family() {
        let fx = fixture(None);
        let reset = iso(future() * 1000.0);
        fs::write(fx.home.join("agy-usage.json"), json!({ "format": 1, "at": iso(now() - 1000.0), "plan": "Pro", "quota": {
            "gemini-5h": { "remaining_fraction": 0.25, "reset_time": reset }, "gemini-weekly": { "remaining_fraction": 0.9378, "reset_time": reset },
            "claude-gpt-weekly": { "remaining_fraction": 0, "reset_time": reset }, "credits": { "remaining_fraction": 0.5 }, "bad": { "remaining_fraction": "0.5" } } }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        assert!(decode_state(&state));
        let agy = find(&state, "antigravity");
        assert_eq!((agy["phase"]["kind"].clone(), agy["colorHex"].clone(), agy["snapshot"]["plan"].clone()), (json!("ready"), json!("#4285F4"), json!("Pro")));
        assert_eq!(agy["snapshot"]["ordinaryUsageAllowed"], false, "a bucket used up");
        let meters: Vec<(String, String, Vec<(f64, Value)>)> = agy["snapshot"]["meters"].as_array().unwrap().iter().map(|m| (m["id"].as_str().unwrap().to_owned(), m["label"]["text"].as_str().unwrap().to_owned(),
            m["windows"].as_array().unwrap().iter().map(|w| (w["usedFraction"].as_f64().unwrap(), w["durationSeconds"].clone())).collect())).collect();
        assert_eq!(meters, [("antigravity-gemini".into(), "Gemini".into(), vec![(0.75, json!(18000)), (0.0622, json!(604800))]),
            ("antigravity-claude-gpt".into(), "Claude-gpt".into(), vec![(1.0, json!(604800))]), ("antigravity-credits".into(), "Credits".into(), vec![(0.5, Value::Null)])]);
        assert_eq!(agy["snapshot"]["meters"][2]["windows"][0]["title"], json!({ "text": "credits" }), "a bucket of no known span is named as given");
        assert_eq!(agy["snapshot"]["meters"][0]["windows"][1]["resetsAt"], json!(reset));
        assert_eq!(agy["rings"].as_array().unwrap().iter().map(|r| r["slot"].as_str().unwrap()).collect::<Vec<_>>(), ["session", "weekly", "special", "special"]);
        assert_eq!(agy["lastSuccessAt"].as_str(), iso(now() - 1000.0).as_deref());
        fs::write(fx.home.join("agy-usage.json"), "{").unwrap();
        assert_eq!(find(&fx.ask("agentUsageGetState", json!({}))["state"], "antigravity")["phase"]["kind"], "failed");
        assert_eq!(fx.ask("agentUsageRefresh", json!({ "providerID": "antigravity" })), json!({}));
    }

    #[test]
    fn real_codex_rate_limits_become_a_valid_snapshot() {
        let fx = fixture(Some(vec![
            event("2026-11-15T10:00:00Z", json!({ "primary": { "used_percent": 5, "window_minutes": 300, "resets_at": future() } })),
            json!({ "type": "response_item", "payload": { "text": format!("user typed \"rate_limits\" {SECRET}") } }).to_string(),
            event("2026-11-15T11:00:00Z", json!({ "primary": { "used_percent": 42.5, "window_minutes": 300, "resets_at": future() }, "secondary": { "used_percent": 10, "window_minutes": 10080, "resets_at": future() + 86400.0 }, "plan_type": "plus", "rate_limit_reached_type": null })),
            event("2026-11-15T11:30:00Z", json!({ "primary": null, "secondary": null })),
            "{\"partial".into()]));
        assert_eq!(fx.ask("agentUsageGetState", json!({}))["state"]["providers"], json!([]));
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": { "codex": { "colorHex": "#112233" } } }))["state"].clone();
        assert!(decode_state(&state));
        let codex = &state["providers"][0];
        assert_eq!(state["loadedProviderIDs"], json!(["codex"]), "Claude Code never ran in this profile");
        assert_eq!(codex["phase"]["kind"], "ready");
        assert_eq!(codex["colorHex"], "#112233");
        assert_eq!(codex["isStale"], false);
        assert_eq!(codex["lastSuccessAt"], "2026-11-15T11:00:00.000Z");
        assert_eq!(codex["snapshot"]["plan"], "plus");
        assert_eq!(codex["snapshot"]["ordinaryUsageAllowed"], true);
        let windows: Vec<(f64, f64)> = codex["snapshot"]["meters"][0]["windows"].as_array().unwrap().iter().map(|w| (w["usedFraction"].as_f64().unwrap(), w["durationSeconds"].as_f64().unwrap())).collect();
        assert_eq!(windows, [(0.425, 18000.0), (0.1, 604800.0)]);
        assert_eq!(codex["rings"].as_array().unwrap().iter().map(|r| r["slot"].as_str().unwrap()).collect::<Vec<_>>(), ["session", "weekly"]);
        assert_eq!(codex["snapshot"]["meters"][0]["windows"][0]["resetsAt"].as_str(), iso(future() * 1000.0).as_deref());
        let frames = fx.frames.lock().unwrap().clone();
        let text = json!([state, frames]).to_string();
        assert!(!text.contains(SECRET) && !text.contains(&fx.home.to_string_lossy().replace('\\', "\\\\")));
        assert_eq!(frames.iter().map(|f| f["type"].as_str().unwrap()).collect::<Vec<_>>(), ["agentUsageState", "agentUsageState"]);
        assert_eq!(frames[1]["payload"], state);
        assert!(decode_state(&frames[0]["payload"]));
    }

    #[test]
    fn past_reset_is_stale_and_reached_limit_reported() {
        let fx = fixture(Some(vec![event("2026-11-15T09:00:00Z", json!({ "primary": { "used_percent": 100, "window_minutes": 300, "resets_at": past() }, "rate_limit_reached_type": "primary" }))]));
        let stale = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"]["providers"][0].clone();
        assert_eq!(stale["isStale"], true);
        assert_eq!(stale["snapshot"]["ordinaryUsageAllowed"], Value::Null);
        fs::write(fx.home.join("sessions\\2026\\11\\15\\rollout-a.jsonl"), event("2026-11-15T11:59:00Z", json!({ "primary": { "used_percent": 100, "window_minutes": 300, "resets_at": future() }, "rate_limit_reached_type": "primary" }))).unwrap();
        let fresh = Usage::new(fx.home.clone(), fx.home.join("claude-usage.json"), fx.home.join("agy-usage.json"), Arc::new(|_| {}), Arc::new(now), Duration::ZERO);
        let reached = fresh.handle("agentUsageConfigure", &json!({ "enabled": true, "providers": {} })).unwrap().unwrap()["result"]["state"]["providers"][0].clone();
        assert_eq!(reached["snapshot"]["ordinaryUsageAllowed"], false);
        assert_eq!(reached["snapshot"]["meters"][0]["limitReachedReason"], "primary");
    }

    #[test]
    fn waiting_disabled_and_refresh_pushes_only_changes() {
        let fx = fixture(None);
        let waiting = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {}, "agents": ["codex"] }))["state"].clone();
        assert!(decode_state(&waiting));
        assert_eq!(waiting["providers"][0]["phase"]["kind"], "waiting");
        assert_eq!(waiting["providers"][0]["snapshot"], Value::Null);
        assert_eq!(fx.ask("agentUsageRefreshAll", json!({})), json!({}));
        assert_eq!(fx.frames.lock().unwrap().len(), 1, "unchanged state is not pushed again");
        let day = fx.home.join("sessions\\2026\\11\\15");
        fs::create_dir_all(&day).unwrap();
        fs::write(day.join("rollout-b.jsonl"), event("2026-11-15T11:00:00Z", json!({ "primary": { "used_percent": 7, "window_minutes": 300, "resets_at": future() } }))).unwrap();
        fx.ask("agentUsageRefresh", json!({ "providerID": "codex" }));
        assert_eq!(fx.frames.lock().unwrap().len(), 2);
        assert_eq!(fx.frames.lock().unwrap()[1]["payload"]["providers"][0]["phase"]["kind"], "ready");
        let off = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": { "codex": { "isEnabled": false, "colorHex": null }, "claude": { "isEnabled": false } } }))["state"].clone();
        assert!(decode_state(&off));
        assert_eq!(off["providers"][0]["phase"]["kind"], "disabled");
        assert_eq!(off["loadedProviderIDs"], json!([]));
        assert_eq!(off["canRefreshAny"], false);
        assert!(fx.usage.handle("agentUsageConfigure", &json!({})).unwrap().is_err());
        assert!(fx.usage.handle("agentUsageRefresh", &json!({ "providerID": "other" })).unwrap().is_err());
        assert_eq!(fx.ask("agentUsageRestoreDefaults", json!({ "targets": [] })), json!({ "restored": false }));
        assert!(fx.usage.handle("agentUsageRemoteUsage", &json!({})).is_none(), "unsupported routes fall through to the router refusal");
        let disabled = fx.ask("agentUsageConfigure", json!({ "enabled": false, "providers": {} }))["state"].clone();
        assert!(decode_state(&disabled));
        assert_eq!(disabled["providers"], json!([]));
    }

    // The status-line bridge itself (claude-usage-bridge.cjs) is desktop code; here its sidecar file is written directly.
    #[test]
    fn claude_status_line_sidecar_feeds_the_same_reader() {
        let fx = fixture(None);
        let file = fx.home.join("claude-usage.json");
        fs::write(&file, json!({ "format": 1, "at": iso(now()), "limits": { "primary": { "used_percent": 12.5, "window_minutes": 300, "resets_at": future() }, "secondary": { "used_percent": 37, "window_minutes": 10080, "resets_at": future() + 86400.0 } } }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        let claude = find(&state, "claude");
        assert!(decode_state(&state));
        assert_eq!(claude["phase"]["kind"], "ready");
        assert_eq!(claude["snapshot"]["meters"][0]["windows"].as_array().unwrap().iter().map(|w| w["usedFraction"].as_f64().unwrap()).collect::<Vec<_>>(), [0.125, 0.37]);
        assert_eq!(claude["rings"].as_array().unwrap().iter().map(|r| r["meterID"].as_str().unwrap()).collect::<Vec<_>>(), ["claude", "claude"]);
        assert_eq!(fx.ask("agentUsageRefresh", json!({ "providerID": "claude" })), json!({}));
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": { "claude": { "colorHex": "#123456", "isEnabled": false } } }))["state"].clone();
        assert_eq!(find(&state, "claude")["colorHex"], "#123456");
        assert_eq!(find(&state, "claude")["snapshot"], Value::Null);
        fs::write(&file, json!({ "format": 1, "at": iso(now()), "limits": { "primary": { "used_percent": "99", "window_minutes": 300 } } }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        assert_eq!(find(&state, "claude")["phase"]["kind"], "failed");
        assert_eq!(find(&state, "claude")["snapshot"], Value::Null);
    }

    #[test]
    fn claude_usage_cache_newest_source_wins_and_config_stays_private() {
        let fx = fixture(None);
        let (cache, sidecar) = (fx.home.join(".claude.json"), fx.home.join("claude-usage.json"));
        fs::write(&cache, json!({ "oauthAccount": { "email": SECRET }, "cachedUsageUtilization": { "fetchedAtMs": now() - 1000.0, "accountUuid": SECRET,
            "utilization": { "five_hour": null, "seven_day": { "utilization": 80, "resets_at": iso(future() * 1000.0) } } } }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        let claude = find(&state, "claude");
        assert!(decode_state(&state));
        assert_eq!(claude["phase"]["kind"], "ready");
        assert_eq!(claude["snapshot"]["meters"][0]["windows"].as_array().unwrap().iter().map(|w| w["usedFraction"].as_f64().unwrap()).collect::<Vec<_>>(), [0.8]);
        assert_eq!(claude["rings"].as_array().unwrap().iter().map(|r| r["slot"].as_str().unwrap()).collect::<Vec<_>>(), ["weekly"]);
        assert!(!state.to_string().contains(SECRET));
        fs::write(&sidecar, json!({ "format": 1, "at": iso(now()), "limits": { "secondary": { "used_percent": 81, "window_minutes": 10080, "resets_at": future() } } }).to_string()).unwrap();
        assert_eq!(find(&fx.ask("agentUsageGetState", json!({}))["state"], "claude")["snapshot"]["meters"][0]["windows"][0]["usedFraction"], 0.81);
        fs::remove_file(&sidecar).unwrap();
        fs::write(&cache, json!({ "cachedUsageUtilization": { "fetchedAtMs": now(), "utilization": { "seven_day": { "utilization": "80" } } } }).to_string()).unwrap();
        assert_eq!(find(&fx.ask("agentUsageGetState", json!({}))["state"], "claude")["snapshot"], Value::Null, "strings are not quota facts");
    }

    // The `utilization` of Claude Code's /usage cache and of its usage endpoint, in the shape Claude Code 2.1.329 keeps
    // (sample of a real one, identifiers replaced): the weekly limit of all models, then one per model.
    fn utilization(fable: Value) -> Value {
        let reset = iso(future() * 1000.0);
        json!({ "five_hour": null, "seven_day": { "utilization": 80, "resets_at": reset, "limit_dollars": null }, "seven_day_opus": null, "seven_day_sonnet": { "utilization": 12, "resets_at": null },
            "limits": [{ "kind": "weekly_all", "group": "weekly", "percent": 80, "severity": "normal", "resets_at": reset, "scope": null, "is_active": true },
                { "kind": "weekly_scoped", "group": "weekly", "percent": fable, "severity": "normal", "resets_at": reset, "scope": { "model": { "id": SECRET, "display_name": "Fable" }, "surface": null }, "is_active": false },
                { "kind": "weekly_scoped", "percent": 95, "scope": { "model": { "display_name": "Nova 6" } } },
                { "kind": "weekly_scoped", "percent": 5, "scope": { "model": { "display_name": "Sonnet" } } }],
            "seven_day_breakdown": { "rows": [{ "key": SECRET, "display_name": "Claude Code", "percent": 97 }] } })
    }
    fn meters(claude: &Value) -> Vec<(String, f64)> {
        claude["snapshot"]["meters"].as_array().unwrap().iter().map(|m| (m["id"].as_str().unwrap().to_owned(), m["windows"][0]["usedFraction"].as_f64().unwrap())).collect()
    }

    // Bug 91 (owner, 2026-11-19): every model with a weekly limit shows as its own meter, by the name the source gives.
    #[test]
    fn each_model_with_a_limit_has_its_own_weekly_meter() {
        let fx = fixture(None);
        let cache = fx.home.join(".claude.json");
        fs::write(&cache, json!({ "cachedUsageUtilization": { "fetchedAtMs": now() - 1000.0, "accountUuid": SECRET, "utilization": utilization(json!(62)) } }).to_string()).unwrap();
        fs::write(fx.home.join("claude-usage.json"), json!({ "format": 1, "at": iso(now()), "limits": { "secondary": { "used_percent": 79, "window_minutes": 10080, "resets_at": future() } } }).to_string()).unwrap();
        let state = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }))["state"].clone();
        let claude = find(&state, "claude");
        assert!(decode_state(&state));
        assert_eq!(meters(claude), [("claude".into(), 0.79), ("claude-sonnet".into(), 0.12), ("claude-fable".into(), 0.62), ("claude-nova-6".into(), 0.95)]);
        let fable = &claude["snapshot"]["meters"][2];
        assert_eq!((fable["label"]["text"].clone(), fable["windows"][0]["durationSeconds"].clone()), (json!("Fable"), json!(604800)));
        assert_eq!(fable["windows"][0]["resetsAt"].as_str(), iso(future() * 1000.0).as_deref());
        assert_eq!(claude["lastSuccessAt"].as_str(), iso(now() - 1000.0).as_deref(), "aggregate age includes the older per-model observation");
        assert_eq!(claude["rings"].as_array().unwrap().iter().map(|r| r["slot"].as_str().unwrap()).collect::<Vec<_>>(), ["weekly", "special", "special", "special"]);
        assert!(!state.to_string().contains(SECRET));
        let mut doc: Value = serde_json::from_str(&fs::read_to_string(&cache).unwrap()).unwrap();
        doc["cachedUsageUtilization"]["utilization"]["limits"][1]["percent"] = json!("62");
        fs::write(&cache, doc.to_string()).unwrap();
        assert!(!meters(find(&fx.ask("agentUsageGetState", json!({}))["state"], "claude")).iter().any(|(id, _)| id == "claude-fable"), "invalid Fable percentage is not invented");
    }

    // Bug 91: Claude Code writes its /usage cache only when /usage is opened (the owner's profile had none), and its status
    // line carries no per-model limit; its usage endpoint gives them.
    #[test]
    fn without_a_usage_cache_the_claude_endpoint_gives_every_model() {
        let fx = fixture(None);
        fs::write(fx.home.join(".claude.json"), json!({ "oauthAccount": { "emailAddress": SECRET, "planDisplayName": "Max" } }).to_string()).unwrap();
        let asked: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let a = asked.clone();
        fx.usage.set_claude_probe(Some(Arc::new(move |dir: &Path| { a.lock().unwrap().push(dir.to_path_buf()); Some(utilization(json!(75))) })));
        fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {} }));
        let end = std::time::Instant::now() + Duration::from_secs(5);
        let claude = loop {
            let last = fx.frames.lock().unwrap().last().cloned().unwrap();
            if find(&last["payload"], "claude")["phase"]["kind"] == "ready" { break find(&last["payload"], "claude").clone(); }
            assert!(std::time::Instant::now() < end, "the endpoint's answer was published");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(meters(&claude), [("claude".into(), 0.8), ("claude-sonnet".into(), 0.12), ("claude-fable".into(), 0.75), ("claude-nova-6".into(), 0.95)]);
        assert_eq!(claude["snapshot"]["plan"], "Max");
        assert_eq!(*asked.lock().unwrap(), [fx.home.clone()], "asked once, with the Claude config folder");
        let state = fx.ask("agentUsageGetState", json!({}))["state"].clone();
        assert!(decode_state(&state) && !state.to_string().contains(SECRET));
        assert_eq!(asked.lock().unwrap().len(), 1, "not asked again within minutes");
    }

    // Bug 34 (owner, 2026-11-18): a Codex at its limit runs no turn and writes no session log; its app-server answers.
    #[test]
    fn without_a_session_log_the_codex_app_server_gives_the_limits() {
        let fx = fixture(None);
        // The answer of `account/rateLimits/read` as Codex 0.169 gives it (account id left out).
        let answer = json!({ "ordinaryUsageAllowed": false, "rateLimits": { "limitId": "codex", "primary": { "usedPercent": 100, "windowDurationMins": 10080, "resetsAt": future() as i64 },
            "secondary": null, "planType": "prolite", "rateLimitReachedType": "rate_limit_reached" }, "rateLimitsByLimitId": null });
        fx.usage.set_probe(Some(Arc::new(move |_: &Path| Some(answer.clone()))));
        let first = fx.ask("agentUsageConfigure", json!({ "enabled": true, "providers": {}, "agents": ["codex"] }))["state"].clone();
        assert!(["loading", "ready"].contains(&find(&first, "codex")["phase"]["kind"].as_str().unwrap()));
        let end = std::time::Instant::now() + Duration::from_secs(5);
        let codex = loop {
            let last = fx.frames.lock().unwrap().last().cloned().unwrap();
            if find(&last["payload"], "codex")["phase"]["kind"] == "ready" { break find(&last["payload"], "codex").clone(); }
            assert!(std::time::Instant::now() < end, "the probe's answer was published");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!((codex["snapshot"]["plan"].clone(), codex["snapshot"]["ordinaryUsageAllowed"].clone(), codex["snapshot"]["meters"][0]["windows"][0]["usedFraction"].clone()), (json!("prolite"), json!(false), json!(1)));
        assert!(decode_state(&fx.ask("agentUsageGetState", json!({}))["state"]));
    }
}
