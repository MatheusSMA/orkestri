// Own (owner request 2026-11-26, BUGS #310, #331; 2026-12-29, #674): the AI behind the Lead (lead_agent.rs): an agent CLI
// of the person's (Claude Code, Codex, Hermes, Antigravity, OpenCode, Gemini CLI: those found on this computer), on their
// subscription or with an API key, or any server that speaks OpenAI's API (Ollama, LM Studio, OpenRouter, OpenAI),
// with the model and effort picked in the panel (preference `leadAi`). It is only asked for words: a CLI runs headless
// in the temp folder, its input on stdin, its own tools off where it can (what it reads are other programs' screens).
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};


pub struct Engine {
    pub key: &'static str,
    pub name: &'static str,
    models: &'static [&'static str],
    pub efforts: &'static [&'static str],
    /// Whether `<cli> models` lists its models.
    listed: bool,
}

/// The engine that is no CLI: a server at `Choice::url`.
pub const SERVER: &str = "api";
/// Where Ollama answers on this computer.
pub const LOCAL: &str = "http://localhost:11434/v1";

pub const ENGINES: [Engine; 6] = [
    Engine { key: "claude", name: "Claude Code", models: &["haiku", "sonnet", "opus", "fable"], efforts: &["low", "medium", "high", "xhigh", "max"], listed: false },
    Engine { key: "codex", name: "Codex", models: &[], efforts: &["low", "medium", "high", "xhigh"], listed: false },
    Engine { key: "hermes", name: "Hermes", models: &[], efforts: &[], listed: false },
    Engine { key: "agy", name: "Antigravity", models: &[], efforts: &["low", "medium", "high"], listed: true },
    Engine { key: "opencode", name: "OpenCode", models: &[], efforts: &[], listed: true },
    Engine { key: "gemini", name: "Gemini CLI", models: &[], efforts: &[], listed: false },
];

static FOUND: LazyLock<Mutex<HashMap<&'static str, (Option<PathBuf>, Instant)>>> = LazyLock::new(Default::default);
static LISTED: LazyLock<Mutex<HashMap<&'static str, Option<Vec<String>>>>> = LazyLock::new(Default::default);

/// Where engine `key`'s CLI is: on PATH (an .exe, .cmd or .bat), or in the folder its installer uses, which a PATH read
/// before it was installed does not have. One not found is looked for again after 20 s.
pub fn found(key: &'static str) -> Option<PathBuf> {
    let mut all = FOUND.lock().unwrap();
    if let Some((path, at)) = all.get(key) && (path.is_some() || at.elapsed() < Duration::from_secs(20)) {
        return path.clone();
    }
    let path = locate(key).or_else(|| {
        // The person's folders, not this process's own (`person_homes`).
        let home = |v: &str, rest: &str| crate::desktop_host::person_homes().into_iter().find(|h| h.0 == v).map(|h| PathBuf::from(h.1).join(rest));
        let own = if key == "hermes" { [home("LOCALAPPDATA", "hermes/bin/hermes.exe"), home("HOME", ".local/bin/hermes")] } else { [None, None] };
        own.into_iter().flatten().find(|p| p.is_file())
    });
    all.insert(key, (path.clone(), Instant::now()));
    path
}

/// The engines found on this computer.
pub fn available() -> Vec<&'static Engine> {
    ENGINES.iter().filter(|e| found(e.key).is_some()).collect()
}

pub fn engine(key: &str) -> Option<&'static Engine> {
    ENGINES.iter().find(|e| e.key == key)
}

/// The models of `e` to pick from: its own, or the ones its CLI lists (asked once, on a thread; empty until it answers).
pub fn models(e: &'static Engine) -> Vec<String> {
    let mut out: Vec<String> = e.models.iter().map(|m| m.to_string()).collect();
    if e.listed {
        let mut all = LISTED.lock().unwrap();
        match all.get(e.key) {
            Some(Some(list)) => out.extend(list.iter().cloned()),
            Some(None) => {}
            None => {
                all.insert(e.key, None);
                let key = e.key;
                std::thread::spawn(move || {
                    let list = found(key).and_then(|exe| command(&exe).arg("models").stdin(std::process::Stdio::null()).output().ok())
                        .map(|o| first_words(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
                    LISTED.lock().unwrap().insert(key, Some(list));
                });
            }
        }
    }
    out
}

/// The first word of each line of a `models` listing (the model's id), at most 60.
fn first_words(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.split_whitespace().next()).filter(|w| w.chars().next().is_some_and(|c| c.is_alphanumeric())).take(60).map(str::to_owned).collect()
}

fn command(exe: &std::path::Path) -> std::process::Command {
    let mut c = std::process::Command::new(exe);
    #[cfg(windows)]
    ork_os::NoWindow::no_window(&mut c); // no console window
    c
}

/// The person's pick (preference `leadAi`): the engine (empty: the first found; "off": none), its model and effort
/// (empty: the CLI's own).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Choice {
    pub engine: String,
    pub model: String,
    pub effort: String,
    /// Own (BUGS #312): engine "custom": the person's own command line (its input on stdin).
    pub command: String,
    /// Own (BUGS #674): engine "api": the server's address, up to `/v1`.
    pub url: String,
    /// The engines that use an API key and not their CLI's own sign-in, by name; each engine's key, sealed for this user.
    pub by_key: Vec<String>,
    pub keys: serde_json::Map<String, Value>,
    /// The Lead stays on (lead_agent.rs): it follows what it was asked to.
    pub always: bool,
}

impl Choice {
    pub fn of(preferences: &Value) -> Self {
        let p = &preferences["leadAi"];
        let get = |k: &str| p[k].as_str().unwrap_or_default().to_owned();
        let mut c = Choice { engine: get("engine"), model: get("model"), effort: get("effort"), command: get("command"), url: get("url"), always: p["always"] == true,
            by_key: p["byKey"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect(), keys: p["keys"].as_object().cloned().unwrap_or_default() };
        if c.engine.is_empty() {
            c.engine = available().first().map_or("off", |e| e.key).to_owned();
        }
        c
    }
    pub fn json(&self) -> Value {
        json!({ "engine": self.engine, "model": self.model, "effort": self.effort, "command": self.command, "url": self.url, "always": self.always, "byKey": self.by_key, "keys": self.keys })
    }
    /// The same with another engine: its model and effort are not the last one's.
    pub fn with(&self, engine: &str) -> Choice { Choice { engine: engine.into(), model: String::new(), effort: String::new(), ..self.clone() } }
    pub fn uses_key(&self) -> bool { self.engine == SERVER || self.by_key.contains(&self.engine) }
    pub fn key(&self) -> Option<String> { crate::gateway::open(self.keys.get(&self.engine)?.as_str()?) }
    pub fn server(&self) -> &str { let u = self.url.trim().trim_end_matches('/'); if u.is_empty() { LOCAL } else { u } }
    /// How the answer is signed in the conversation.
    pub fn by(&self) -> String {
        let name = match self.engine.as_str() { "custom" => self.command.as_str(), SERVER => self.server(), key => engine(key).map_or("", |e| e.name) };
        [name, &self.model, &self.effort].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")
    }
}

/// Whether engine `key` takes an API key here in place of its sign-in.
/// (Hermes keeps its own, a key or a subscription: `hermes model`; its background process would not see one given here.)
pub fn takes_key(key: &str) -> bool { matches!(key, "claude" | "codex" | SERVER) }

/// The arguments of a headless run: the input comes on stdin (a prompt with lines does not survive a .cmd's arguments).
pub fn args(engine: &str, model: &str, effort: &str) -> Vec<String> {
    let mut a: Vec<String> = match engine {
        "codex" => ["exec", "--skip-git-repo-check", "--ephemeral", "--ignore-user-config", "-s", "read-only"].map(String::from).to_vec(),
        // No tools, and none of the person's hooks, plugins and MCP servers (they are of the "user" settings).
        "claude" => ["--setting-sources", "project", "--tools", "", "--strict-mcp-config", "--no-session-persistence"].map(String::from).to_vec(),
        // Its own memory and nothing else: `-t ""` leaves every tool on, its terminal too (tried on 1.1.2).
        "hermes" => ["chat", "-Q", "--query-file", "-", "-t", "memory"].map(String::from).to_vec(),
        "opencode" => vec!["run".into()],
        _ => vec![],
    };
    if !model.is_empty() {
        a.push(if engine == "codex" || engine == "gemini" { "-m".into() } else { "--model".into() });
        a.push(model.into());
    }
    if !effort.is_empty() {
        match engine {
            "codex" => a.extend(["-c".into(), format!("model_reasoning_effort={effort}")]),
            "claude" | "agy" => a.extend(["--effort".into(), effort.into()]),
            _ => {}
        }
    }
    let ask = "Follow the instructions given on standard input.".to_owned();
    match engine {
        "codex" => a.push("-".into()), // the whole prompt from stdin
        "hermes" => {}
        "opencode" => a.push(ask),
        _ => a.extend(["-p".into(), ask]),
    }
    a
}

/// Own (BUGS #312): where program `name` is: a path as it is, else on PATH (an .exe, .cmd or .bat, or the name as is).
fn locate(name: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(name);
    if direct.is_file() {
        return Some(direct);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).flat_map(|dir| ["exe", "cmd", "bat"].map(|ext| dir.join(format!("{name}.{ext}"))).into_iter().chain([dir.join(name)])).find(|p| p.is_file())
}

/// Whether the AI picked can run.
pub fn ready(choice: &Choice) -> bool {
    match choice.engine.as_str() {
        "custom" => choice.command.split_whitespace().next().and_then(locate).is_some(),
        SERVER => !choice.model.is_empty(),
        key => engine(key).is_some_and(|e| found(e.key).is_some()) && (!choice.uses_key() || choice.keys.contains_key(key)),
    }
}

/// An answer takes this long at most: the Lead goes on without one that hangs.
const LIMIT: Duration = Duration::from_secs(300);

/// The answer to `input`. Waits for it: never on the window's thread.
pub fn run(choice: &Choice, input: &str) -> Result<String, String> {
    if choice.engine == SERVER { return served(choice, input); }
    // ponytail: the custom command is split at spaces (no quotes); a path with spaces goes in PATH instead.
    let (exe, args) = if choice.engine == "custom" {
        let mut words = choice.command.split_whitespace();
        let first = words.next().ok_or("no command")?;
        (locate(first).ok_or_else(|| format!("{first} not found"))?, words.map(str::to_owned).collect())
    } else {
        let key = engine(&choice.engine).map(|e| e.key).ok_or("no engine")?;
        (found(key).ok_or_else(|| format!("{key} not found on PATH"))?, args(key, &choice.model, &choice.effort))
    };
    let mut c = command(&exe);
    c.args(args).current_dir(std::env::temp_dir());
    if choice.engine == "hermes" { c.envs(crate::desktop_host::person_homes()); } // its settings and sign-in are there
    // The person's choice between subscription and key is what is billed, whatever this computer's environment has.
    let names: &[&str] = match choice.engine.as_str() { "claude" => &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"], "codex" => &["CODEX_API_KEY", "OPENAI_API_KEY"], _ => &[] };
    for name in names { c.env_remove(name); }
    if choice.uses_key() {
        let key = choice.key().ok_or("no API key")?;
        if let Some(name) = names.first() { c.env(name, key); }
    }
    let (mut ok, mut out, mut err) = finished(&mut c, input, LIMIT)?;
    // Hermes' background process was still coming up: it says the message was not sent.
    if choice.engine == "hermes" && !ok && format!("{out}{err}").contains("Gateway starting") { (ok, out, err) = finished(&mut c, input, LIMIT)?; }
    if ok && !out.is_empty() { return Ok(out); }
    let err = if err.is_empty() { out } else { err };
    Err(err.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect())
}

/// Runs `c` with `input` on its stdin: whether it went well, what it printed and its errors. Ended with what it started
/// after `limit`.
fn finished(c: &mut std::process::Command, input: &str, limit: Duration) -> Result<(bool, String, String), String> {
    use std::process::Stdio;
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_owned();
        std::thread::spawn(move || stdin.write_all(input.as_bytes())); // dropped there: the program sees the end of its input
    }
    let pid = child.id();
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || tell.send(child.wait_with_output()));
    let Ok(out) = told.recv_timeout(limit) else {
        end(pid);
        return Err(format!("no answer after {} s", limit.as_secs()));
    };
    let out = out.map_err(|e| e.to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
    Ok((out.status.success(), text(&out.stdout), text(&out.stderr)))
}

/// Ends process `pid` and what it started (a .cmd's program is its child).
fn end(pid: u32) {
    let mut c = if cfg!(windows) { let mut c = command(std::path::Path::new("taskkill")); c.args(["/T", "/F", "/PID", &pid.to_string()]); c } else { let mut c = command(std::path::Path::new("kill")); c.arg(pid.to_string()); c };
    let _ = c.output();
}

/// `path` of the server, a POST of `body` or a GET. The key goes in curl's config on its stdin, never on a command line.
fn asked(choice: &Choice, path: &str, body: Option<&Value>, limit: Duration) -> Result<Value, String> {
    let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "");
    let mut config = format!("url = \"{}{path}\"\n", quoted(choice.server()));
    if let Some(key) = choice.key() { config += &format!("header = \"Authorization: Bearer {}\"\n", quoted(key.trim())); }
    if let Some(b) = body { config += &format!("header = \"Content-Type: application/json\"\ndata-raw = \"{}\"\n", quoted(&b.to_string())); }
    let mut c = command(&ork_os::system_tool("curl"));
    c.args(["-sS", "--max-time", &limit.as_secs().to_string(), "-K", "-"]);
    let (_, out, err) = finished(&mut c, &config, limit + Duration::from_secs(5))?;
    let v: Value = serde_json::from_str(&out).map_err(|_| if err.is_empty() { out.chars().take(300).collect::<String>() } else { err })?;
    match &v["error"] { Value::Null => Ok(v), e => Err(e["message"].as_str().or(e.as_str()).unwrap_or("error").to_owned()) }
}

fn served(choice: &Choice, input: &str) -> Result<String, String> {
    let v = asked(choice, "/chat/completions", Some(&json!({ "model": choice.model, "messages": [{ "role": "user", "content": input }], "stream": false })), LIMIT)?;
    let text = v["choices"][0]["message"]["content"].as_str().unwrap_or_default();
    // A local model that thinks aloud says it first.
    let text = text.rsplit("</think>").next().unwrap_or_default().trim();
    if text.is_empty() { Err("empty answer".into()) } else { Ok(text.to_owned()) }
}

/// The models of the server, asked once for each address (empty until it answers, and asked again after 20 s if it did not).
pub fn served_models(choice: &Choice) -> Vec<String> {
    static ASKED: LazyLock<Mutex<HashMap<String, (Vec<String>, Instant)>>> = LazyLock::new(Default::default);
    let mut all = ASKED.lock().unwrap();
    let id = choice.server().to_owned();
    if let Some((list, at)) = all.get(&id) && (!list.is_empty() || at.elapsed() < Duration::from_secs(20)) { return list.clone(); }
    all.insert(id.clone(), (vec![], Instant::now()));
    let choice = choice.clone();
    std::thread::spawn(move || {
        let list = asked(&choice, "/models", None, Duration::from_secs(10)).map(|v| v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_owned)).take(80).collect()).unwrap_or_default();
        ASKED.lock().unwrap().insert(id, (list, Instant::now()));
    });
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #310, #674: each CLI runs headless with the model and effort picked, its prompt on stdin, its tools off.
    #[test]
    fn each_engine_runs_headless_with_the_pick() {
        let all = |e, m, f| super::args(e, m, f).join(" ");
        assert_eq!(all("claude", "sonnet", "high"), "--setting-sources project --tools  --strict-mcp-config --no-session-persistence --model sonnet --effort high -p Follow the instructions given on standard input.");
        assert_eq!(all("codex", "", "low"), "exec --skip-git-repo-check --ephemeral --ignore-user-config -s read-only -c model_reasoning_effort=low -");
        assert_eq!(all("hermes", "x/y", ""), "chat -Q --query-file - -t memory --model x/y");
        assert_eq!(super::args("agy", "gemini-3.1-pro-high", ""), ["--model", "gemini-3.1-pro-high", "-p", "Follow the instructions given on standard input."]);
        assert_eq!(super::args("opencode", "openai/gpt-5", "high"), ["run", "--model", "openai/gpt-5", "Follow the instructions given on standard input."]);
        assert_eq!(super::args("gemini", "", ""), ["-p", "Follow the instructions given on standard input."]);
        assert_eq!(super::first_words("gemini-3.8-flash-high   Gemini 3.8 Flash (High)\n\n--- more\nopenai/gpt-5\n"), ["gemini-3.8-flash-high", "openai/gpt-5"]);
    }

    // BUGS #674: the pick is kept whole, each engine with its own way in; a program that hangs is ended.
    #[test]
    fn the_pick_is_kept_and_a_hanging_program_ends() {
        let c = Choice { engine: "codex".into(), model: "m".into(), by_key: vec!["claude".into()], always: true, ..Default::default() };
        assert_eq!(Choice::of(&json!({ "leadAi": c.json() })), c);
        assert!(!c.uses_key() && c.with("claude").uses_key() && c.with("claude").model.is_empty() && c.with(SERVER).uses_key() && !ready(&c.with(SERVER)));
        assert_eq!((c.with(SERVER).server(), Choice { url: "http://x/v1/ ".into(), ..Default::default() }.server()), (LOCAL, "http://x/v1"));
        let mut slow = command(std::path::Path::new(if cfg!(windows) { "ping" } else { "sleep" }));
        slow.args(if cfg!(windows) { vec!["-n", "30", "127.0.0.1"] } else { vec!["30"] });
        let at = Instant::now();
        assert!(finished(&mut slow, "", Duration::from_millis(400)).is_err() && at.elapsed() < Duration::from_secs(10));
    }

    // BUGS #674: a server gets the question whole and its key in the header, and its answer is read.
    #[test]
    fn a_server_is_asked_and_its_answer_read() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let (mut got, mut part) = (vec![], [0; 4096]);
            while !String::from_utf8_lossy(&got).contains("fim da pergunta") { let n = s.read(&mut part).unwrap(); if n == 0 { break; } got.extend(&part[..n]); }
            let body = r#"{"choices":[{"message":{"content":"<think>hm</think>\nolá"}}]}"#;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&got).into_owned()
        });
        let choice = Choice { engine: SERVER.into(), model: "m".into(), url, ..Default::default() };
        assert_eq!(run(&choice, "aspas \" barra \\ linha\nç fim da pergunta"), Ok("olá".into()));
        let got = served.join().unwrap();
        let body: Value = serde_json::from_str(got.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(got.starts_with("POST /v1/chat/completions") && body["messages"][0]["content"] == "aspas \" barra \\ linha\nç fim da pergunta");
    }
}
