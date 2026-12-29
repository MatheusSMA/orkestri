// Own (owner request 2026-11-26, BUGS #310, #331): the Lead's own AI, the one the person talks to in the Lead's panel:
// an agent CLI of the person's (Claude Code, Codex, Antigravity, OpenCode, Gemini CLI: those found on PATH) answers
// each message, shown what the Lead sees of the terminals and the conversation so far, with the model and effort
// picked in the panel (preference `leadAi`). It sends to a terminal only when the person asks (`SEND` lines). The CLI
// runs headless in the temp folder, its input on stdin, on a thread of its own.
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};


pub struct Engine {
    pub key: &'static str,
    pub name: &'static str,
    models: &'static [&'static str],
    pub efforts: &'static [&'static str],
    /// Whether `<cli> models` lists its models.
    listed: bool,
}

pub const ENGINES: [Engine; 5] = [
    Engine { key: "claude", name: "Claude Code", models: &["haiku", "sonnet", "opus", "fable"], efforts: &["low", "medium", "high", "xhigh", "max"], listed: false },
    Engine { key: "codex", name: "Codex", models: &[], efforts: &["low", "medium", "high", "xhigh"], listed: false },
    Engine { key: "agy", name: "Antigravity", models: &[], efforts: &["low", "medium", "high"], listed: true },
    Engine { key: "opencode", name: "OpenCode", models: &[], efforts: &[], listed: true },
    Engine { key: "gemini", name: "Gemini CLI", models: &[], efforts: &[], listed: false },
];

static FOUND: LazyLock<Mutex<HashMap<&'static str, Option<PathBuf>>>> = LazyLock::new(Default::default);
static LISTED: LazyLock<Mutex<HashMap<&'static str, Option<Vec<String>>>>> = LazyLock::new(Default::default);

/// Where engine `key`'s CLI is on PATH (an .exe, .cmd or .bat), looked up once per run.
pub fn found(key: &'static str) -> Option<PathBuf> {
    FOUND.lock().unwrap().entry(key).or_insert_with(|| {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path).flat_map(|dir| ["exe", "cmd", "bat"].map(|ext| dir.join(format!("{key}.{ext}")))).find(|p| p.is_file())
    }).clone()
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
}

impl Choice {
    pub fn of(preferences: &Value) -> Self {
        let p = &preferences["leadAi"];
        let get = |k: &str| p[k].as_str().unwrap_or_default().to_owned();
        let mut c = Choice { engine: get("engine"), model: get("model"), effort: get("effort"), command: get("command") };
        if c.engine.is_empty() {
            c.engine = available().first().map_or("off", |e| e.key).to_owned();
        }
        c
    }
}

/// The arguments of a headless run: the input comes on stdin (a prompt with lines does not survive a .cmd's arguments).
pub fn args(engine: &str, model: &str, effort: &str) -> Vec<String> {
    let mut a: Vec<String> = match engine {
        "codex" => vec!["exec".into(), "--skip-git-repo-check".into(), "--ephemeral".into()],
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
    if choice.engine == "custom" {
        return choice.command.split_whitespace().next().and_then(locate).is_some();
    }
    engine(&choice.engine).is_some_and(|e| found(e.key).is_some())
}

fn run(choice: &Choice, input: &str) -> Result<String, String> {
    // ponytail: the custom command is split at spaces (no quotes); a path with spaces goes in PATH instead.
    let (exe, args) = if choice.engine == "custom" {
        let mut words = choice.command.split_whitespace();
        let first = words.next().ok_or("no command")?;
        (locate(first).ok_or_else(|| format!("{first} not found"))?, words.map(str::to_owned).collect())
    } else {
        let key = engine(&choice.engine).map(|e| e.key).ok_or("no engine")?;
        (found(key).ok_or_else(|| format!("{key} not found on PATH"))?, args(key, &choice.model, &choice.effort))
    };
    let mut child = command(&exe).args(args).current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes()); // dropped here: the CLI sees the end of its input
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.status.success() && !text.is_empty() {
        return Ok(text);
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    let err = if err.is_empty() { text } else { err };
    Err(err.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect())
}

/// Where a message's answer is.
#[derive(Clone)]
pub enum Phase {
    /// No AI picked: nobody answers.
    Off,
    Thinking,
    Done(String),
    Failed(String),
}

/// Own (owner report 2026-11-26, BUGS #331): a message to the Lead and its AI's answer. The Lead talks with the person
/// and sends nothing on its own: the terminals marked (`names`) are only what it looks at; it sends a message to a
/// terminal only when the person says so, through the `SEND` lines of its answer (`outbox`, delivered by
/// `lead::flush` on the window's thread; `delivered` names who got it).
pub struct Round {
    pub asked: String,
    /// The terminals marked, whose screens the AI was shown ("" for none: it saw every terminal).
    pub names: String,
    pub by: String,
    pub phase: Arc<Mutex<Phase>>,
    pub outbox: Arc<Mutex<Vec<(String, String)>>>,
    pub delivered: Vec<String>,
}

pub static ROUNDS: LazyLock<Mutex<Vec<Round>>> = LazyLock::new(Default::default);

/// A message to the Lead: its AI is asked at once, on a thread, with `context` (what it sees of the terminals), the
/// terminals it may send to, and the last rounds of the conversation.
pub fn sent(asked: &str, names: String, choice: Choice, context: String, terminals: &[String], portuguese: bool) {
    let on = ready(&choice);
    let by = if choice.engine == "custom" { choice.command.clone() } else {
        engine(&choice.engine).map(|e| [e.name, &choice.model, &choice.effort].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ")).unwrap_or_default()
    };
    let mut rounds = ROUNDS.lock().unwrap();
    let history: Vec<(String, String)> = rounds.iter().rev().take(4).rev().filter_map(|r| match &*r.phase.lock().unwrap() {
        Phase::Done(a) => Some((r.asked.clone(), a.clone())),
        _ => None,
    }).collect();
    let phase = Arc::new(Mutex::new(if on { Phase::Thinking } else { Phase::Off }));
    let outbox = Arc::new(Mutex::new(vec![]));
    rounds.push(Round { asked: asked.to_owned(), names, by, phase: phase.clone(), outbox: outbox.clone(), delivered: vec![] });
    if !on {
        return;
    }
    let input = prompt(asked, &context, terminals, &history, portuguese);
    std::thread::spawn(move || {
        let answer = run(&choice, &input);
        *phase.lock().unwrap() = match answer {
            Ok(text) => {
                let (said, sends) = split(&text);
                *outbox.lock().unwrap() = sends;
                Phase::Done(said)
            }
            Err(e) => Phase::Failed(e),
        };
    });
}

/// An answer's text apart from its `SEND <terminal>: <message>` lines (a terminal's name, or `@allMaestro` / `@all`).
pub fn split(text: &str) -> (String, Vec<(String, String)>) {
    let mut said = vec![];
    let mut sends = vec![];
    for line in text.lines() {
        let send = line.trim().strip_prefix("SEND ").and_then(|rest| rest.split_once(':'))
            .map(|(to, body)| (to.trim().trim_start_matches('@').to_owned(), body.trim().to_owned()))
            .filter(|(to, body)| !to.is_empty() && !body.is_empty());
        match send {
            Some(s) => sends.push(s),
            None => said.push(line),
        }
    }
    (said.join("\n").trim().to_owned(), sends)
}

/// What the AI is given: who it is, what it sees, the conversation so far, the rule for sending, and the message.
fn prompt(asked: &str, context: &str, terminals: &[String], history: &[(String, String)], portuguese: bool) -> String {
    let language = if portuguese { "Brazilian Portuguese" } else { "English" };
    let mut out = format!("You are the Lead: the person's assistant over their coding agents, each in a terminal (some in automatic mode: they open terminals of their own). \
        You talk with the person and look at the terminals; you never act on your own and never run anything. Answer in {language}, short and direct.\n\n\
        Sending: only when the person explicitly tells you to send, forward, tell or ask something to one or more terminals (\"envie para X\", \"manda pro X\", \
        \"pergunta pro X\", \"diga ao X\"), end your answer with one line per terminal: SEND <exact terminal name>: <the message for it> \
        (SEND allAuto: … for every terminal in automatic mode, SEND all: … for every terminal), and say in your answer that you sent it. A terminal mentioned or marked \
        with @ is only for you to look at, never a reason to send. When unsure whether they want something sent, ask instead.\n\n\
        Terminals: {}\n\nWhat you see:\n{context}\n", terminals.join(", "));
    if !history.is_empty() {
        out.push_str("\nThe conversation so far:\n");
        for (q, a) in history {
            out.push_str(&format!("Person: {q}\nLead: {a}\n"));
        }
    }
    out.push_str(&format!("\nThe person says: {asked}\n"));
    out
}

#[cfg(test)]
mod tests {
    // BUGS #310: each CLI runs headless with the model and effort picked, its prompt on stdin.
    #[test]
    fn each_engine_runs_headless_with_the_pick() {
        assert_eq!(super::args("claude", "sonnet", "high"), ["--model", "sonnet", "--effort", "high", "-p", "Follow the instructions given on standard input."]);
        assert_eq!(super::args("codex", "", "low"), ["exec", "--skip-git-repo-check", "--ephemeral", "-c", "model_reasoning_effort=low", "-"]);
        assert_eq!(super::args("agy", "gemini-3.1-pro-high", ""), ["--model", "gemini-3.1-pro-high", "-p", "Follow the instructions given on standard input."]);
        assert_eq!(super::args("opencode", "openai/gpt-5", "high"), ["run", "--model", "openai/gpt-5", "Follow the instructions given on standard input."]);
        assert_eq!(super::args("gemini", "", ""), ["-p", "Follow the instructions given on standard input."]);
        assert_eq!(super::first_words("gemini-3.8-flash-high   Gemini 3.8 Flash (High)\n\n--- more\nopenai/gpt-5\n"), ["gemini-3.8-flash-high", "openai/gpt-5"]);
        let p = super::prompt("e o deploy?", "- Infra: ok, no ar", &["Infra".into()], &[("oi".into(), "olá".into())], true);
        assert!(p.contains("Brazilian Portuguese") && p.contains("e o deploy?") && p.contains("- Infra: ok, no ar") && p.contains("Person: oi\nLead: olá") && p.contains("SEND <exact terminal name>"));
        // BUGS #331: the SEND lines are taken out of what the person reads.
        assert_eq!(super::split("Mandei.\nSEND Codex #2: roda os testes\nSEND @allMaestro: parem\nSEND : nada"),
            ("Mandei.\nSEND : nada".to_owned(), vec![("Codex #2".to_owned(), "roda os testes".to_owned()), ("allMaestro".to_owned(), "parem".to_owned())]));
    }
}
