//! terminal-service.test.cjs: reopening resumes the same conversation id and never starts another conversation in its
//! place. The stand-in disk, the real service, manager with its rendered screen, resume module and glue; the core's
//! resume routes are testkit's copy. The pseudo-terminals are stand-ins that record what is typed; the agent is a
//! stand-in inside them. No program is started.
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ork_proc::{Provider, Snapshot};
use serde_json::{Value, json};

use crate::manager::StartSpec;
use crate::resume::Harvested;
use crate::service::*;
use crate::testkit::{Disk, Fake, Run, Table, core_resume, disk, fake_spawn, process};

const ID: &str = "0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab";
const NEW: &str = "99999999-8888-4777-8666-555555555555";
const PRESET: &str = "11111111-1111-4111-8111-111111111111";
const SHELL: &str = "22222222-2222-4222-8222-222222222222";
const ORIGINAL: &str = "codex --no-daemon -s read-only";
fn hint(id: &str) -> String { format!("To continue this session, run codex resume {id}") } // 79 characters
fn resumed(id: &str) -> String { format!("codex resume {id} --no-daemon -s read-only\r") }

// A data root with the given terminal cards, closed cleanly.
fn seeded(cards: Vec<(&str, Value)>) -> Arc<Mutex<Disk>> {
    let dir = std::env::temp_dir().to_string_lossy().into_owned();
    disk(cards.into_iter().map(|(id, mut f)| { f["workingDirectory"] = json!(dir); (id, f) }).collect())
}

type Interrupt = Arc<dyn Fn(&Fake, &dyn Fn()) + Send + Sync>;
// What a stand-in agent prints when it is interrupted, and then it leaves.
fn says(rows: Vec<String>) -> Interrupt { Arc::new(move |pty, leave| { pty.data(&format!("\r\n{}\r\nPS C:\\work> ", rows.join("\r\n"))); leave(); }) }
fn silent() -> Interrupt { Arc::new(|_, _| {}) }
fn leaves() -> Interrupt { Arc::new(|pty, leave| { pty.data("\r\nbye\r\nPS C:\\work> "); leave(); }) }

struct App { service: Arc<TerminalService>, run: Arc<Run>, ptys: Arc<Mutex<Vec<Arc<Fake>>>> }
impl App {
    fn pty(&self, id: &str) -> Option<Arc<Fake>> {
        self.ptys.lock().unwrap().iter().rev().find(|p| p.spec.env.iter().any(|(k, v)| k == "ORKESTRI_TERMINAL_ID" && v == id)).cloned()
    }
    /// What was typed, without the option every Codex is opened with (its own test reads it).
    fn typed(&self, id: &str) -> Vec<String> { self.raw(id).into_iter().map(|t| t.replace(" -c check_for_update_on_startup=false", "")).collect() }
    fn raw(&self, id: &str) -> Vec<String> { self.pty(id).map(|p| p.written()).unwrap_or_default() }
    fn stored(&self, id: &str) -> Value { self.run.stored(id) }
    // The app's own quit: harvest, end the terminals, record a clean shutdown.
    fn quit(&self) -> Vec<Harvested> { let (harvested, _) = self.service.quit(); self.run.mark_clean_shutdown(); harvested }
}

// One run of the app on that disk. A terminal has an agent from the moment a line starting with an agent's name is typed.
fn run(d: &Arc<Mutex<Disk>>, core_state: &str, on_interrupt: Interrupt) -> App {
    let run = Run::open(d, core_state);
    let mut policy = core_resume::policy();
    for (k, v) in [("pollIntervalMs", 20), ("deadlineMs", 1500), ("firstNudgeDelayMs", 100), ("nudgeIntervalMs", 100)] { policy[k] = json!(v); }
    *run.policy.lock().unwrap() = policy;
    let agents: Arc<Mutex<HashSet<u32>>> = Arc::default();
    let count = Arc::new(Mutex::new(0u32));
    let a = agents.clone();
    let (spawn, ptys) = fake_spawn(move |_| {
        let mut n = count.lock().unwrap();
        let pid = 7000 + *n * 10;
        *n += 1;
        let (agents, on_interrupt) = (a.clone(), on_interrupt.clone());
        (pid, Box::new(move |pty: &Fake, data: &str| {
            let agent = ["codex", "claude"].iter().any(|name| data.strip_prefix(name).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')));
            if agent { agents.lock().unwrap().insert(pty.pid); pty.data(&format!("PS C:\\work> {data}\nworking\r\n")); }
            if data == "\x03" && agents.lock().unwrap().contains(&pty.pid) {
                let agents = agents.clone();
                on_interrupt(pty, &|| { agents.lock().unwrap().remove(&pty.pid); });
            }
        }), Box::new(|| {}))
    });
    let processes: Arc<dyn Provider> = Arc::new(Table {
        snapshot: Box::new(move |pids| Ok(Snapshot { partial: Default::default(), processes: pids.iter().flat_map(|&pid| {
            [Some(process(pid, 1, "C:\\Windows\\powershell.exe")), agents.lock().unwrap().contains(&pid).then(|| process(pid + 1, pid, "C:\\tools\\codex.exe"))].into_iter().flatten()
        }).collect() })),
        terminate: Box::new(|_, _| false),
    });
    let service = TerminalService::new(run.clone(), ServiceOptions { core_exe: "C:\\own\\core.exe".into(), ready_wait_ms: 200, provider: None, processes: Some(processes),
        spawn: Some(spawn), base_env: Some(vec![("PATH".into(), "C:\\bin".into())]) });
    App { service, run, ptys }
}

#[test]
fn f1_baseline_with_the_core_ready_a_stored_conversation_is_resumed_with_the_same_id() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") }))]);
    let app = run(&d, "ready", silent());
    app.service.start_stored();
    assert_eq!(app.typed(PRESET), [resumed(ID)]);
    assert_eq!(app.service.session_state(PRESET), "resumed");
    assert_eq!(app.stored(PRESET)["runningResumeCommand"], json!(format!("codex resume {ID}")));
    let events = app.run.events.lock().unwrap().clone();
    assert!(events.contains(&("terminal.onSessionState".into(), json!({ "terminalId": PRESET, "running": true, "state": "resumed", "reason": null }))));
    app.service.quit();
}

#[test]
fn f1_with_a_stored_conversation_and_a_core_that_is_stopped_no_agent_command_is_typed_and_the_hint_stays() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") })), (SHELL, json!({ "command": "", "resumeCommand": format!("codex resume {ID}") }))]);
    let app = run(&d, "stopped", silent());
    app.service.start_stored();
    assert!(app.pty(PRESET).is_some() && app.typed(PRESET).is_empty(), "the terminal exists and nothing was typed into it");
    assert!(app.typed(SHELL).is_empty());
    assert_eq!(app.service.session_state(PRESET), "not-resumed");
    assert_eq!(app.service.session_state(SHELL), "not-resumed");
    assert_eq!(app.service.info(PRESET)["reason"], json!("core-not-ready"));
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(SHELL)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert!(app.run.merges.lock().unwrap().is_empty(), "the core was not asked");
    app.service.quit();
}

#[test]
fn f1_a_core_that_becomes_ready_too_late_changes_nothing_the_quit_keeps_the_stored_id_and_the_next_opening_resumes_it() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") }))]);
    let late = run(&d, "starting", says(vec![hint(NEW)]));
    late.service.start_stored(); // waits its limit, the core is still starting
    *late.run.core_state.lock().unwrap() = "ready".into();
    std::thread::sleep(Duration::from_millis(100));
    assert!(late.typed(PRESET).is_empty());
    assert_eq!(late.service.session_state(PRESET), "not-resumed");
    assert!(late.run.merges.lock().unwrap().is_empty(), "a core that is still starting is not asked");
    assert_eq!(late.quit(), [], "no agent runs in that terminal: it is not interrupted");
    assert!(late.typed(PRESET).is_empty());
    let next = run(&d, "ready", silent());
    assert_eq!(next.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")), "the id on disk is still the one of the conversation");
    next.service.start_stored();
    assert_eq!(next.typed(PRESET), [resumed(ID)]);
    assert_eq!(next.service.session_state(PRESET), "resumed");
    next.service.quit();
}

#[test]
fn f1_the_id_kept_for_a_crash_is_not_lost_when_the_core_is_not_ready_after_the_crash() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") }))]);
    let first = run(&d, "ready", silent());
    first.service.start_stored(); // resumed: the stored hint is used up, the running id is kept
    assert_eq!(first.stored(PRESET)["resumeCommand"], Value::Null);
    assert_eq!(first.stored(PRESET)["runningResumeCommand"], json!(format!("codex resume {ID}")));
    // A run that ends without its quit: nothing is harvested and no clean shutdown is recorded.
    let crashed = run(&d, "stopped", silent());
    crashed.service.start_stored();
    assert!(crashed.typed(PRESET).is_empty());
    assert_eq!(crashed.service.session_state(PRESET), "not-resumed");
    crashed.quit(); // a clean shutdown this time
    let next = run(&d, "ready", silent());
    next.service.start_stored();
    assert_eq!(next.typed(PRESET), [resumed(ID)], "the same conversation, one clean reopening later");
    next.service.quit();
}

#[test]
fn with_nothing_stored_a_core_that_is_not_ready_does_not_stop_the_card_from_running_its_own_command() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL })), (SHELL, json!({ "command": "" }))]);
    let app = run(&d, "stopped", silent());
    app.service.start_stored();
    assert_eq!(app.typed(PRESET), [format!("{ORIGINAL}\r")]);
    assert!(app.typed(SHELL).is_empty());
    assert_eq!(app.service.session_state(PRESET), "none");
    app.service.quit();
}

#[test]
fn f3_baseline_a_hint_in_one_row_and_a_hint_the_screen_wrapped_are_harvested_whole_and_resumed_with_the_exact_id() {
    // 79 characters in the 80 columns of the terminal; then 100 characters, which the screen wraps by itself.
    for line in [hint(NEW), format!("To continue this session at any later time you like, run codex resume {NEW}")] {
        let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL }))]);
        let first = run(&d, "ready", says(vec![line.clone()]));
        first.service.start_stored();
        assert_eq!(first.typed(PRESET), [format!("{ORIGINAL}\r")]);
        assert_eq!(first.quit(), [Harvested { terminal_id: PRESET.into(), command: Some(format!("codex resume {NEW}")), interrupts: 1, outcome: "harvested", kept: None }], "{line}");
        let second = run(&d, "ready", silent());
        assert_eq!(second.stored(PRESET)["resumeCommand"], json!(format!("codex resume {NEW}")));
        second.service.start_stored();
        assert_eq!(second.typed(PRESET), [resumed(NEW)], "{line}");
        second.service.quit();
    }
}

#[test]
fn f3_a_hint_broken_at_the_edge_stores_no_shortened_id_and_the_card_opens_its_own_command() {
    // The row ends at column 80 with 35 of the 36 characters of the id, then with 6 of them.
    for (lead, name) in [(2, "35+1"), (31, "6+rest")] {
        let line = format!("{}{}", " ".repeat(lead), hint(NEW));
        let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL }))]);
        let first = run(&d, "ready", says(vec![line[..80].to_string(), line[80..].to_string()]));
        first.service.start_stored();
        assert_eq!(first.typed(PRESET), [format!("{ORIGINAL}\r")], "a card with nothing stored starts its own conversation");
        assert_eq!(first.quit().iter().map(|h| (h.command.clone(), h.outcome)).collect::<Vec<_>>(), [(None, "no-hint")], "{name}");
        for opening in [1, 2] {
            let again = run(&d, "ready", leaves());
            let kept = again.stored(PRESET);
            assert_eq!(kept["resumeCommand"], Value::Null, "{name}, reopening {opening}: no id, whole or shortened, was stored");
            again.service.start_stored();
            assert_eq!(again.typed(PRESET), [format!("{ORIGINAL}\r")], "{name}, reopening {opening}");
            assert_eq!(again.service.session_state(PRESET), "none", "{name}, reopening {opening}");
            again.quit();
        }
    }
}

#[test]
fn f2_an_agent_that_does_not_react_keeps_its_last_id_through_two_clean_reopenings() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") }))]);
    for opening in 0..3 {
        let app = run(&d, "ready", silent());
        app.service.start_stored();
        assert_eq!(app.typed(PRESET)[..1], [resumed(ID)], "opening {opening}: the same conversation");
        assert_eq!(app.service.session_state(PRESET), "resumed");
        let quit = app.quit();
        assert_eq!(quit.iter().map(|h| (h.command.clone(), h.outcome, h.kept.clone())).collect::<Vec<_>>(), [(None, "deadline", Some(format!("codex resume {ID}")))], "opening {opening}");
        assert!((1..=4).contains(&quit[0].interrupts));
    }
    let last = run(&d, "ready", silent());
    assert_eq!(last.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
}

#[test]
fn f2_an_agent_that_leaves_without_naming_its_conversation_is_resumed_with_its_last_id_or_opens_anew_when_it_had_none() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") })), (SHELL, json!({ "command": "codex --no-daemon" }))]);
    let first = run(&d, "ready", leaves());
    first.service.start_stored();
    assert_eq!(first.typed(SHELL)[..1], ["codex --no-daemon\r".to_string()], "nothing stored: its own command, a first conversation");
    assert_eq!(first.quit().iter().map(|h| (h.terminal_id.clone(), h.command.clone(), h.outcome, h.kept.clone())).collect::<Vec<_>>(),
        [(PRESET.to_string(), None, "no-hint", Some(format!("codex resume {ID}"))), (SHELL.to_string(), None, "no-hint", None)]);
    for opening in [1, 2] {
        let again = run(&d, "ready", leaves());
        again.service.start_stored();
        assert_eq!(again.typed(PRESET)[..1], [resumed(ID)], "reopening {opening}");
        assert_eq!(again.typed(SHELL)[..1], ["codex --no-daemon\r".to_string()], "reopening {opening}: it named no conversation, so none is missed");
        assert_eq!(again.service.session_state(SHELL), "none");
        again.quit();
    }
}

// The core is gone when the app quits. Nothing can be harvested, and nobody is interrupted, but what is known is kept.
#[test]
fn f2_d_when_the_core_is_not_ready_at_quit_a_resumed_conversation_keeps_its_id_and_the_next_opening_resumes_it() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") })), (SHELL, json!({ "command": "" }))]);
    let first = run(&d, "ready", says(vec![hint(NEW)]));
    first.service.start_stored();
    assert_eq!(first.typed(PRESET), [resumed(ID)]);
    assert_eq!(first.stored(PRESET)["resumeCommand"], Value::Null, "the stored hint was used up by the resume");
    *first.run.core_state.lock().unwrap() = "stopped".into();
    assert_eq!(first.quit(), [Harvested { terminal_id: PRESET.into(), command: None, interrupts: 0, outcome: "failed", kept: Some(format!("codex resume {ID}")) }]);
    assert_eq!(first.typed(PRESET), [resumed(ID)], "no interrupt was sent");
    assert!(first.typed(SHELL).is_empty(), "a plain shell is not written to");
    let second = run(&d, "ready", silent());
    assert_eq!(second.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!((second.stored(SHELL)["resumeCommand"].clone(), second.stored(SHELL)["resumeUnresolved"].clone()), (Value::Null, Value::Null), "a plain shell has nothing to keep");
    second.service.start_stored();
    assert_eq!(second.typed(PRESET), [resumed(ID)]);
    assert_eq!(second.service.session_state(PRESET), "resumed");
    assert!(second.typed(SHELL).is_empty());
    second.service.quit();
}

#[test]
fn f2_d2_when_the_core_is_not_ready_at_quit_an_agent_with_no_id_is_marked_and_the_next_opening_says_so_once() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL }))]);
    let first = run(&d, "ready", says(vec![hint(NEW)]));
    first.service.start_stored();
    assert_eq!(first.typed(PRESET), [format!("{ORIGINAL}\r")], "nothing stored: its own command, a first conversation");
    *first.run.core_state.lock().unwrap() = "stopped".into();
    assert_eq!(first.quit(), [Harvested { terminal_id: PRESET.into(), command: None, interrupts: 0, outcome: "failed", kept: Some("unresolved".into()) }]);
    assert_eq!(first.typed(PRESET), [format!("{ORIGINAL}\r")], "no interrupt was sent");
    for (opening, state) in [(1, "not-resumed"), (2, "none")] {
        let again = run(&d, "ready", leaves());
        assert_eq!(again.stored(PRESET)["resumeCommand"], Value::Null, "reopening {opening}");
        assert_eq!(again.stored(PRESET)["resumeUnresolved"] == json!(true), opening == 1, "reopening {opening}");
        again.service.start_stored();
        assert_eq!(again.typed(PRESET), [format!("{ORIGINAL}\r")], "reopening {opening}");
        assert_eq!(again.service.session_state(PRESET), state, "reopening {opening}");
        again.quit();
    }
}

#[test]
fn f2_the_conversation_of_the_agent_opened_in_an_unresolved_terminal_is_harvested() {
    let d = seeded(vec![(SHELL, json!({ "command": "codex --no-daemon", "resumeUnresolved": true }))]);
    let first = run(&d, "ready", says(vec![hint(NEW)]));
    first.service.start_stored();
    assert_eq!(first.typed(SHELL), ["codex --no-daemon\r".to_string()]);
    assert_eq!(first.quit(), [Harvested { terminal_id: SHELL.into(), command: Some(format!("codex resume {NEW}")), interrupts: 1, outcome: "harvested", kept: None }]);
    let second = run(&d, "ready", silent());
    assert_eq!(second.stored(SHELL)["resumeUnresolved"], Value::Null);
    second.service.start_stored();
    assert_eq!(second.typed(SHELL), [format!("codex resume {NEW} --no-daemon\r")]);
    assert_eq!(second.service.session_state(SHELL), "resumed");
    second.service.quit();
}

// The prompts name the command `orkestri`: a terminal must find it by name, and nothing else of the core folder with it.
#[test]
fn a_terminal_finds_the_orkestri_command_by_name_its_folder_leads_the_search_path() {
    let d = seeded(vec![(SHELL, json!({ "command": "" }))]);
    let app = run(&d, "ready", silent());
    app.service.start_stored();
    let env = app.pty(SHELL).unwrap().spec.env.clone();
    let get = |key: &str| env.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    assert_eq!(get("PATH").as_deref(), Some("C:\\own\\bin;C:\\bin"));
    assert_eq!(get("ORKESTRI_CLI").as_deref(), Some("C:\\own\\core.exe"));
    assert_eq!(get("ORKESTRI_PIPE").as_deref(), Some("\\\\.\\pipe\\orkestri-0000test"));
    assert_eq!(env.iter().filter(|(k, _)| k.eq_ignore_ascii_case("path")).count(), 1);
    app.service.quit();
}

// A listed process is ended by the core, which owns the check that it belongs to that terminal: the service passes the
// terminal with the pid and its start time, and answers nothing but { stopped }.
#[test]
fn terminal_process_stop_asks_the_core_for_that_terminal_pid_and_start_time_and_refuses_a_terminal_that_does_not_run() {
    let d = seeded(vec![]);
    let app = run(&d, "ready", silent());
    app.service.manager().start(SHELL, StartSpec { command: "x.exe".into(), cwd: std::env::temp_dir().to_string_lossy().into(), ..StartSpec::default() }).unwrap();
    *app.run.answer.lock().unwrap() = json!({ "stopped": true });
    assert_eq!(app.service.process_stop(SHELL, 4321, "134000000000000000").unwrap(), json!({ "stopped": true }));
    let asked = || app.run.asked.lock().unwrap().iter().filter(|(k, _)| k == "terminalProcessStop").cloned().collect::<Vec<_>>();
    assert_eq!(asked(), [("terminalProcessStop".to_string(), json!({ "terminalId": SHELL, "pid": 4321, "startTime": "134000000000000000" }))]);
    // What the core answers for a pid of another terminal, a reused pid or the shell itself.
    for answer in [json!({ "stopped": false }), json!({}), Value::Null, json!({ "stopped": "yes" })] {
        *app.run.answer.lock().unwrap() = answer;
        assert_eq!(app.service.process_stop(SHELL, 4321, "other").unwrap(), json!({ "stopped": false }));
    }
    assert_eq!(app.service.process_stop(PRESET, 4321, "134000000000000000").unwrap_err().code, "not-running");
    assert_eq!(asked().len(), 5, "a terminal that does not run is never asked of the core");
    app.service.quit();
}

// main.cjs: Descarregar and Recarregar. The mark is stored first, then the checked stop, reported as terminal.onStopped.

// Own (a friend's report 2026-11-29): Claude Code of a role starts in the project, the role's CLAUDE.md appended to its
// system prompt; another command still starts in the role's folder.
#[test]
fn claude_of_a_role_starts_in_the_project_with_the_role_prompt() {
    let project = std::env::temp_dir().join("ork-role-project");
    let role = project.join(".orkestri").join("roles").join("r1");
    std::fs::create_dir_all(&role).unwrap();
    let d = seeded(vec![(PRESET, json!({ "command": "claude" })), (SHELL, json!({ "command": "codex" }))]);
    let app = run(&d, "ready", silent());
    *app.run.role.lock().unwrap() = Some(role.to_string_lossy().into_owned());
    app.service.start_stored();
    let claude = app.pty(PRESET).unwrap();
    assert_eq!(claude.spec.cwd, project.to_string_lossy());
    assert_eq!(claude.written(), [format!("claude --append-system-prompt-file \"{}\"\r", role.join("CLAUDE.md").display())]);
    let codex = app.pty(SHELL).unwrap();
    assert_eq!(codex.spec.cwd, role.to_string_lossy());
    assert_eq!(codex.written(), ["codex -c check_for_update_on_startup=false\r"]);
    app.service.quit();
}

// Own (BUGS #138): a workspace of a WSL distribution runs its terminals there: `wsl.exe` in the distro, in the card's
// folder as Linux names it, the orkestri command's variables carried by WSLENV, the place told to the core, and the
// card's agent typed into the distro's shell. Without a folder it starts in the distro's home. A card set to Local runs
// here, as before.
#[test]
fn a_terminal_of_a_wsl_workspace_runs_in_its_distro() {
    let d = seeded(vec![(PRESET, json!({ "command": "claude" })), (SHELL, json!({ "command": "", "inheritsWorkspaceEnvironment": false, "wslConfig": null }))]);
    let app = run(&d, "ready", silent());
    app.run.set_wsl(json!({ "distribution": "Ubuntu" }));
    app.service.start_stored();
    let pty = app.pty(PRESET).unwrap();
    let folder = std::env::temp_dir().to_string_lossy().into_owned();
    assert_eq!(pty.spec.program, "wsl.exe");
    assert_eq!(pty.spec.args, crate::wsl::args("Ubuntu", None, &crate::wsl::linux_dir(&folder, "Ubuntu")));
    assert!(pty.spec.args[3].starts_with("/mnt/"), "{:?}", pty.spec.args);
    let wslenv = pty.spec.env.iter().find(|(k, _)| k == "WSLENV").map(|(_, v)| v.clone()).unwrap();
    assert!(wslenv.ends_with(&crate::wsl::wslenv(None)), "{wslenv}");
    assert_eq!(pty.written(), ["claude\r"]);
    let place = app.run.sent.lock().unwrap().iter().find(|(k, p)| k == "terminalProcess" && p["pid"].is_number()).map(|(_, p)| p["place"].clone());
    assert_eq!(place, Some(json!({ "kind": "wsl", "distro": "Ubuntu", "user": null })));
    let local = app.pty(SHELL).unwrap();
    assert!(local.spec.program.to_ascii_lowercase().ends_with("powershell.exe") && local.spec.args.is_empty(), "{}", local.spec.program);
    // BUGS #285: a local terminal hands its variables to a WSL it may start too.
    assert!(local.spec.env.iter().any(|(k, v)| k == "WSLENV" && v.ends_with(&crate::wsl::wslenv(None))));
    app.service.quit();

    let d = disk(vec![(SHELL, json!({ "command": "" }))]);
    let app = run(&d, "ready", silent());
    app.run.set_wsl(json!({ "distribution": "Debian", "user": "dev" }));
    app.service.start_stored();
    assert_eq!(app.pty(SHELL).unwrap().spec.args, ["-d", "Debian", "-u", "dev", "--cd", "~"]);
    app.service.quit();
}

// Own (owner report 2026-12-18, BUGS #621): Windows shutting down ends the terminals before the quit can ask them: the
// quit is a clean one that harvested nothing, and the conversation noted while the agent ran is the one resumed.
#[test]
fn a_conversation_noted_while_it_ran_is_resumed_after_a_clean_quit_that_found_its_terminal_gone() {
    for (own, noted, typed) in [(ORIGINAL, format!("codex resume {NEW}"), resumed(NEW)),
        ("claude --dangerously-skip-permissions", format!("claude --resume {NEW}"), format!("claude --resume {NEW} --dangerously-skip-permissions\r"))] {
        let d = seeded(vec![(PRESET, json!({ "command": own }))]);
        let first = run(&d, "ready", silent());
        first.service.start_stored();
        first.run.set_terminal_running_resume_command(&first.run.workspace_id(), PRESET, Some(&noted)).unwrap(); // as `track` does
        first.pty(PRESET).unwrap().exit(None);
        assert_eq!(first.quit(), []);
        let next = run(&d, "ready", silent());
        next.service.start_stored();
        assert_eq!(next.typed(PRESET), [typed]);
        assert_eq!(next.service.session_state(PRESET), "resumed");
        next.service.quit();
    }
}

// Own (BUGS #621): an agent opened and closed with nothing said had no conversation: it opens again as it did.
#[test]
fn an_agent_closed_with_nothing_said_opens_again_with_its_own_command() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL }))]);
    let first = run(&d, "ready", leaves());
    first.service.start_stored();
    assert_eq!(first.quit(), [Harvested { terminal_id: PRESET.into(), command: None, interrupts: 1, outcome: "no-hint", kept: None }]);
    let next = run(&d, "ready", silent());
    next.service.start_stored();
    assert_eq!(next.typed(PRESET), [format!("{ORIGINAL}\r")]);
    assert_eq!(next.service.session_state(PRESET), "none");
    next.service.quit();
}

// Own (BUGS #621): a conversation no quit could identify: the agent opens in a new one and the card says so, once.
#[test]
fn a_terminal_marked_as_unresolved_opens_its_agent_and_says_so_once() {
    let d = seeded(vec![(PRESET, json!({ "command": ORIGINAL, "resumeUnresolved": true }))]);
    let first = run(&d, "ready", leaves());
    first.service.start_stored();
    assert_eq!(first.typed(PRESET), [format!("{ORIGINAL}\r")]);
    assert_eq!((first.service.session_state(PRESET), first.service.info(PRESET)["reason"].clone()), ("not-resumed", json!("unidentified")));
    assert_eq!(first.stored(PRESET)["resumeUnresolved"], Value::Null);
    first.quit();
    let next = run(&d, "ready", silent());
    next.service.start_stored();
    assert_eq!(next.typed(PRESET), [format!("{ORIGINAL}\r")]);
    assert_eq!(next.service.session_state(PRESET), "none");
    next.service.quit();
}

// Own (owner report 2026-12-18, BUGS #624): Codex asked at its start whether to update, updated and left: the terminal
// stayed at its shell. One opened here does not ask; another program's command, or one that says it itself, is as it is.
#[test]
fn codex_is_opened_without_its_update_at_the_start() {
    let off = "-c check_for_update_on_startup=false";
    for (fields, typed) in [(json!({ "command": ORIGINAL }), format!("codex {off} --no-daemon -s read-only\r")),
        (json!({ "command": ORIGINAL, "resumeCommand": format!("codex resume {ID}") }), format!("codex {off} resume {ID} --no-daemon -s read-only\r")),
        (json!({ "command": "codex" }), format!("codex {off}\r")),
        (json!({ "command": "codex -c check_for_update_on_startup=true" }), "codex -c check_for_update_on_startup=true\r".into()),
        (json!({ "command": "claude --model codex" }), "claude --model codex\r".into())] {
        let app = run(&seeded(vec![(PRESET, fields)]), "ready", silent());
        app.service.start_stored();
        assert_eq!(app.raw(PRESET), [typed]);
    }
}
