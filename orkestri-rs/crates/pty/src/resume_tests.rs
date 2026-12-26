//! resume/index.test.cjs and resume/session-resume-source.test.cjs: on reopening, a terminal resumes the same
//! conversation it had, and never a new one in its place. The stores are the stand-in disk of testkit.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ork_proc::{Process, Provider, Snapshot};
use serde_json::{Value, json};

use crate::Error;
use crate::resume::*;
use crate::service::Host;
use crate::testkit::{Disk, Run, Table, core_resume, disk, process};

const ID: &str = "0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab";
const PRESET: &str = "11111111-1111-4111-8111-111111111111";
const SHELL: &str = "22222222-2222-4222-8222-222222222222";
const OTHER: &str = "33333333-3333-4333-8333-333333333333";
const PLAIN: &str = "44444444-4444-4444-8444-444444444444";

fn seeded() -> Arc<Mutex<Disk>> {
    disk(vec![
        (PRESET, json!({ "command": "codex --no-daemon -s read-only", "resumeCommand": format!("codex resume {ID}") })), // an agent preset with a stored conversation
        (SHELL, json!({ "command": "", "resumeCommand": format!("codex resume {ID}") })), // a plain shell in which the agent was started by hand
        (OTHER, json!({ "command": "codex --no-daemon", "resumeCommand": format!("claude --resume {ID}") })), // a stored conversation of another program
        (PLAIN, json!({ "command": "codex --no-daemon" })), // nothing stored
    ])
}
// One run of the app on that data root. `resume_on` is the preference.
fn run(d: &Arc<Mutex<Disk>>, resume_on: bool) -> (Arc<Run>, Resume) {
    d.lock().unwrap().resume_on = resume_on;
    let app = Run::open(d, "ready");
    let resume = Resume::new(app.clone(), None);
    (app, resume)
}
fn decided(command: Option<&str>, not_resumed: bool) -> Decided { Decided { command: command.map(String::from), not_resumed } }
fn command_for(app: &Run, resume: &Resume, id: &str, ready: bool) -> Decided { resume.command_for(&app.workspace_id(), &app.stored(id), ready).unwrap() }

#[test]
fn a_preset_terminal_and_a_plain_shell_resume_the_same_stored_conversation_once() {
    let d = seeded();
    let (app, resume) = run(&d, true);
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(Some(&format!("codex resume {ID} --no-daemon -s read-only")), false));
    assert_eq!(command_for(&app, &resume, SHELL, true), decided(Some(&format!("codex resume {ID} --no-daemon")), false));
    // The stored hint is used up, and what is running is kept for a crash.
    assert_eq!(app.stored(PRESET)["resumeCommand"], Value::Null);
    assert_eq!(app.stored(PRESET)["runningResumeCommand"], json!(format!("codex resume {ID}")));
    // A second start in the same run has nothing stored: the preset runs as it is, the shell stays a shell.
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(Some("codex --no-daemon -s read-only"), false));
    assert_eq!(command_for(&app, &resume, SHELL, true), decided(None, false));
}

#[test]
fn a_stored_conversation_that_cannot_be_merged_starts_no_agent_and_is_reported_as_not_resumed() {
    let d = seeded();
    let (app, resume) = run(&d, true);
    assert_eq!(command_for(&app, &resume, OTHER, true), decided(None, true));
    assert_eq!(*app.merges.lock().unwrap(), [("codex --no-daemon".to_string(), format!("claude --resume {ID}"))], "the core was asked and refused");
    assert_eq!(app.stored(OTHER)["runningResumeCommand"], Value::Null);
    assert_eq!(resume.reason_for(OTHER).as_deref(), Some("unmergeable"));
    // A hint that is not a resume command of a known program is treated the same way, for a preset and for a shell.
    app.set_terminal_resume_command(&app.workspace_id(), PRESET, Some("codex delete everything-12345678")).unwrap();
    app.set_terminal_resume_command(&app.workspace_id(), SHELL, Some("rm -rf 12345678-abcd")).unwrap();
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(None, true));
    assert_eq!(command_for(&app, &resume, SHELL, true), decided(None, true));
}

#[test]
fn a_terminal_with_nothing_stored_starts_its_own_command_and_is_not_reported() {
    let d = seeded();
    let (app, resume) = run(&d, true);
    assert_eq!(command_for(&app, &resume, PLAIN, true), decided(Some("codex --no-daemon"), false));
    assert!(app.merges.lock().unwrap().is_empty());
}

// --- harvest at quit. Terminals and the process table are stand-ins; the time limits are shortened.
struct Item { ws: String, id: String, command: String, shell: u32, output: String, last_at: Instant, writes: Vec<String>, child: Option<String>,
    on_input: Option<fn(&mut Item, &str)> }
struct Stand { items: Mutex<Vec<Item>>, broken_pid: Option<&'static str> }
impl Terminals for Stand {
    fn running(&self) -> Vec<(String, String, String)> { self.items.lock().unwrap().iter().map(|i| (i.ws.clone(), i.id.clone(), i.command.clone())).collect() }
    fn output(&self, id: &str) -> Option<String> { self.items.lock().unwrap().iter().find(|i| i.id == id).map(|i| i.output.clone()) }
    fn quiet_ms(&self, id: &str) -> Option<u64> { self.items.lock().unwrap().iter().find(|i| i.id == id).map(|i| i.last_at.elapsed().as_millis() as u64) }
    fn pid(&self, id: &str) -> Result<Option<u32>, Error> {
        if self.broken_pid == Some(id) { return Err(Error { code: "x".into(), message: "process table unavailable".into() }); }
        Ok(self.items.lock().unwrap().iter().find(|i| i.id == id).map(|i| i.shell))
    }
    fn write(&self, id: &str, data: &str) -> Result<(), Error> {
        let mut items = self.items.lock().unwrap();
        let item = items.iter_mut().find(|i| i.id == id).unwrap();
        item.writes.push(data.into());
        if let Some(input) = item.on_input { input(item, data); }
        Ok(())
    }
}
fn quick() -> Value {
    let mut policy = core_resume::policy();
    for (k, v) in [("pollIntervalMs", 10), ("deadlineMs", 600), ("firstNudgeDelayMs", 40), ("nudgeIntervalMs", 30)] { policy[k] = json!(v); }
    policy
}
// One stand-in terminal per row: (id, command, child program, output, what it does when it receives input).
fn world(d: &Arc<Mutex<Disk>>, rows: Vec<(&str, &str, Option<&str>, &str, Option<fn(&mut Item, &str)>)>, resume_on: bool) -> (Arc<Run>, Resume, Arc<Stand>) {
    let (app, _) = run(d, resume_on);
    *app.policy.lock().unwrap() = quick();
    let ws = app.workspace_id();
    let stand = Arc::new(Stand { broken_pid: None, items: Mutex::new(rows.into_iter().enumerate().map(|(i, (id, command, child, output, on_input))| Item {
        ws: ws.clone(), id: id.into(), command: command.into(), shell: 5000 + i as u32 * 10, output: output.into(), last_at: Instant::now() - Duration::from_secs(5),
        writes: vec![], child: child.map(String::from), on_input }).collect()) });
    let table = stand.clone();
    let processes: Arc<dyn Provider> = Arc::new(Table {
        snapshot: Box::new(move |pids| Ok(Snapshot { partial: Default::default(), processes: table.items.lock().unwrap().iter().filter(|i| pids.contains(&i.shell))
            .flat_map(|i| [Some(process(i.shell, 1, "C:\\Windows\\powershell.exe")), i.child.as_ref().map(|c| process(i.shell + 1, i.shell, c))].into_iter().flatten()).collect::<Vec<Process>>() })),
        terminate: Box::new(|_, _| false),
    });
    let resume = Resume::new(app.clone(), Some(processes));
    (app, resume, stand)
}
fn says_codex(item: &mut Item, data: &str) { if data == "\x03" { item.output += &format!("\r\nTo continue this session, run codex resume {ID}\r\n"); item.last_at = Instant::now(); item.child = None; } }
fn says_claude(item: &mut Item, data: &str) { if data == "\x03" { item.output += &format!("\r\nclaude --resume {ID}\r\n"); item.last_at = Instant::now(); item.child = None; } }
fn harvested(id: &str, command: Option<&str>, interrupts: u32, outcome: &'static str, kept: Option<&str>) -> Harvested {
    Harvested { terminal_id: id.into(), command: command.map(String::from), interrupts, outcome, kept: kept.map(String::from) }
}
fn writes(stand: &Stand, id: &str) -> Vec<String> { stand.items.lock().unwrap().iter().find(|i| i.id == id).unwrap().writes.clone() }
fn judged(app: &Run) -> usize { app.asked.lock().unwrap().iter().filter(|(kind, _)| kind == "sessionResume.harvest").count() }

#[test]
fn at_quit_an_agent_is_interrupted_once_and_the_conversation_it_names_is_stored_for_its_terminal() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![
        (PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "PS C:\\work> codex --no-daemon\r\nworking\r\n", Some(says_codex)),
        (SHELL, "", Some("C:\\tools\\claude.exe"), "PS C:\\work> claude\r\nworking\r\n", Some(says_claude))], true);
    assert_eq!(resume.harvest_all(&*stand), [harvested(PLAIN, Some(&format!("codex resume {ID}")), 1, "harvested", None),
        harvested(SHELL, Some(&format!("claude --resume {ID}")), 1, "harvested", None)]);
    assert_eq!(writes(&stand, PLAIN), ["\x03"]);
    assert_eq!(app.stored(PLAIN)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(SHELL)["resumeCommand"], json!(format!("claude --resume {ID}")));
    assert_eq!(serde_json::to_value(harvested(PLAIN, None, 0, "failed", None)).unwrap(), json!({ "terminalId": PLAIN, "command": null, "interrupts": 0, "outcome": "failed" }));
}

#[test]
fn a_plain_shell_with_no_known_agent_and_any_terminal_when_the_preference_is_off_is_never_written_to() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(SHELL, "", Some("C:\\Windows\\node.exe"), &format!("PS> echo codex resume {ID}\r\ncodex resume {ID}\r\n"), None)], true);
    assert_eq!(resume.harvest_all(&*stand), []);
    assert!(writes(&stand, SHELL).is_empty());
    assert_eq!(app.stored(SHELL)["resumeCommand"], json!(format!("codex resume {ID}")), "what was stored before is not touched");

    let second = seeded();
    let (off, resume, stand) = world(&second, vec![(PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "", Some(says_codex))], false);
    assert_eq!(resume.harvest_all(&*stand), []);
    assert!(writes(&stand, PLAIN).is_empty());
    assert_eq!(judged(&off), 0);
    assert_eq!(off.stored(PLAIN)["resumeCommand"], Value::Null);
}

#[test]
fn an_agent_that_names_no_conversation_or_does_not_react_stores_nothing_and_the_wait_ends() {
    let d = seeded();
    // The first leaves without a hint; the second ignores every interrupt and keeps printing.
    fn leaves(item: &mut Item, _: &str) { item.child = None; item.output += "\r\nbye\r\n"; item.last_at = Instant::now() - Duration::from_secs(5); }
    fn ignores(item: &mut Item, _: &str) { item.last_at = Instant::now() - Duration::from_secs(1); }
    let (app, resume, stand) = world(&d, vec![
        (PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "working\r\n", Some(leaves)),
        (OTHER, "claude", Some("C:\\tools\\claude.exe"), "working\r\n", Some(ignores))], true);
    let started = Instant::now();
    let results = resume.harvest_all(&*stand);
    assert_eq!(results.iter().map(|r| (r.terminal_id.as_str(), r.command.clone(), r.outcome)).collect::<Vec<_>>(), [(PLAIN, None, "no-hint"), (OTHER, None, "deadline")]);
    assert_eq!(results[0].interrupts, 1);
    assert!(results[1].interrupts > 1 && results[1].interrupts <= 4, "interrupted again a limited number of times: {}", results[1].interrupts);
    assert!(started.elapsed() < Duration::from_millis(600 + 500), "within the deadline");
    assert_eq!(app.stored(PLAIN)["resumeCommand"], Value::Null);
    assert_eq!(app.stored(OTHER)["resumeCommand"], json!(format!("claude --resume {ID}")), "an earlier stored command is not replaced by nothing");
}

#[test]
fn the_last_lines_of_a_terminal_are_read_without_the_control_sequences_of_its_screen() {
    assert_eq!(tail_lines("\x1b[2J\x1b[Hone\r\n\x1b[32mtwo\x1b[0m\r\n\r\n\x1b]0;title\x07three\n", 2), ["two", "three"]);
}

#[test]
fn f2_a_stored_conversation_that_cannot_be_merged_or_is_not_a_resume_command_is_still_there_after_two_clean_reopenings() {
    let d = seeded();
    let (seed, _) = run(&d, true);
    seed.set_terminal_resume_command(&seed.workspace_id(), PRESET, Some("codex delete everything-12345678")).unwrap();
    seed.mark_clean_shutdown();
    for opening in 1..=3 {
        let (app, resume) = run(&d, true);
        for (id, hint) in [(OTHER, format!("claude --resume {ID}")), (PRESET, "codex delete everything-12345678".into())] {
            assert_eq!(command_for(&app, &resume, id, true), decided(None, true), "opening {opening}");
            assert_eq!(app.stored(id)["resumeCommand"], json!(hint), "opening {opening}: not used up");
            assert_eq!(command_for(&app, &resume, id, true), decided(None, true), "opening {opening}, second start");
        }
        app.mark_clean_shutdown();
    }
}

#[test]
fn f1_while_the_core_is_not_ready_a_known_conversation_is_neither_resumed_nor_replaced() {
    let d = seeded();
    let (app, resume) = run(&d, true);
    assert_eq!(command_for(&app, &resume, PRESET, false), decided(None, true));
    assert_eq!(command_for(&app, &resume, SHELL, false), decided(None, true));
    assert!(app.merges.lock().unwrap().is_empty(), "the core is not asked while it is not ready");
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(SHELL)["resumeCommand"], json!(format!("codex resume {ID}")));
    // A card with nothing stored runs its own command as before.
    assert_eq!(command_for(&app, &resume, PLAIN, false), decided(Some("codex --no-daemon"), false));
    assert_eq!(app.stored(PLAIN)["runningResumeCommand"], Value::Null);
    // Once the core is ready the same conversation is resumed, in the same run.
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(Some(&format!("codex resume {ID} --no-daemon -s read-only")), false));
}

#[test]
fn f1_a_core_that_fails_while_it_is_asked_leaves_the_terminal_without_an_agent_and_the_conversation_stored() {
    let d = seeded();
    let (app, resume) = run(&d, true);
    app.failing.lock().unwrap().insert("sessionResume.merge".into(), "Orkestri core: core-exited (sessionResume.merge)".into());
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(None, true));
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    let during = app.during_merge.lock().unwrap().iter().map(|nodes| nodes[0]["content"]["terminal"]["_0"]["resumeCommand"].clone()).collect::<Vec<_>>();
    assert_eq!(during, [json!(format!("codex resume {ID}"))], "the conversation is on disk the whole time the core is asked");
    assert_eq!(resume.reason_for(PRESET).as_deref(), Some("core-failed"));
    // With nothing stored the core is not asked, so its failure does not matter.
    assert_eq!(command_for(&app, &resume, PLAIN, true), decided(Some("codex --no-daemon"), false));
}

#[test]
fn f2_a_terminal_marked_as_unresolved_runs_its_own_command_once_reported_and_a_stored_conversation_replaces_the_mark() {
    let d = seeded();
    let (seed, _) = run(&d, true);
    seed.set_terminal_resume_unresolved(&seed.workspace_id(), PLAIN, true).unwrap();
    seed.mark_clean_shutdown();
    for opening in 1..=2 {
        let (app, resume) = run(&d, true);
        assert_eq!(command_for(&app, &resume, PLAIN, true), decided(Some("codex --no-daemon"), opening == 1), "opening {opening}");
        assert_eq!(app.stored(PLAIN)["resumeUnresolved"], Value::Null);
        assert!(app.merges.lock().unwrap().is_empty());
        app.set_terminal_resume_unresolved(&app.workspace_id(), PLAIN, opening == 2).unwrap();
        app.mark_clean_shutdown();
    }
    // With the preference off the mark is neither used nor removed: the card runs its own command.
    let (off, resume) = run(&d, false);
    assert_eq!(command_for(&off, &resume, PLAIN, true), decided(Some("codex --no-daemon"), false));
    assert_eq!(off.stored(PLAIN)["resumeUnresolved"], json!(true));
    off.mark_clean_shutdown();
    // A conversation stored for it replaces the mark, and is resumed.
    let (stored, resume) = run(&d, true);
    stored.set_terminal_resume_command(&stored.workspace_id(), PLAIN, Some(&format!("codex resume {ID}"))).unwrap();
    assert_eq!(stored.stored(PLAIN)["resumeUnresolved"], Value::Null);
    assert_eq!(command_for(&stored, &resume, PLAIN, true), decided(Some(&format!("codex resume {ID} --no-daemon")), false));
}

#[test]
fn f2_when_the_harvest_of_a_running_agent_fails_its_last_id_is_stored_again_or_the_terminal_is_marked() {
    let d = seeded();
    // PRESET was resumed in this run; PLAIN started a first conversation; OTHER has a stored hint that was never used;
    // SHELL runs a program that is not a known agent.
    let (app, resume, stand) = world(&d, vec![
        (PRESET, "codex --no-daemon -s read-only", Some("C:\\tools\\codex.exe"), "working\r\n", None),
        (PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "working\r\n", None),
        (OTHER, "claude", Some("C:\\tools\\claude.exe"), "working\r\n", None),
        (SHELL, "npm run dev", Some("C:\\tools\\node.exe"), "working\r\n", None)], true);
    app.failing.lock().unwrap().insert("sessionResume.harvest".into(), "Orkestri core: core-exited (sessionResume.harvest)".into());
    let w = app.workspace_id();
    app.consume_terminal_resume_command(&w, PRESET).unwrap();
    app.set_terminal_running_resume_command(&w, PRESET, Some(&format!("codex resume {ID}"))).unwrap();
    app.consume_terminal_resume_command(&w, SHELL).unwrap();
    app.set_terminal_running_resume_command(&w, OTHER, Some("claude --resume 5ta1e000-0000")).unwrap(); // left from an older run
    assert_eq!(resume.harvest_all(&*stand), [
        harvested(PRESET, None, 1, "failed", Some(&format!("codex resume {ID}"))),
        harvested(PLAIN, None, 1, "failed", Some("unresolved")),
        harvested(OTHER, None, 1, "failed", Some(&format!("claude --resume {ID}"))),
        harvested(SHELL, None, 1, "failed", None)]);
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")), "the id the terminal was resumed with");
    assert_eq!((app.stored(PLAIN)["resumeCommand"].clone(), app.stored(PLAIN)["resumeUnresolved"].clone()), (Value::Null, json!(true)));
    assert_eq!((app.stored(OTHER)["resumeCommand"].clone(), app.stored(OTHER)["resumeUnresolved"].clone()), (json!(format!("claude --resume {ID}")), Value::Null));
    assert_eq!((app.stored(SHELL)["resumeCommand"].clone(), app.stored(SHELL)["resumeUnresolved"].clone()), (Value::Null, Value::Null));
}

#[test]
fn f2_when_the_terminals_cannot_be_listed_before_the_harvest_nobody_is_interrupted_and_what_is_known_is_kept() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![
        (PRESET, "codex --no-daemon -s read-only", Some("C:\\tools\\codex.exe"), "working\r\n", None),
        (PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "working\r\n", None),
        (SHELL, "", None, "PS C:\\work> \r\n", None)], true);
    let w = app.workspace_id();
    app.consume_terminal_resume_command(&w, PRESET).unwrap();
    app.set_terminal_running_resume_command(&w, PRESET, Some(&format!("codex resume {ID}"))).unwrap();
    app.consume_terminal_resume_command(&w, SHELL).unwrap();
    // The process id of one terminal cannot be read: the step that lists what runs in the terminals fails.
    let stand = Stand { items: Mutex::new(std::mem::take(&mut *stand.items.lock().unwrap())), broken_pid: Some(PLAIN) };
    assert_eq!(resume.harvest_all(&stand), [harvested(PRESET, None, 0, "failed", Some(&format!("codex resume {ID}"))), harvested(PLAIN, None, 0, "failed", Some("unresolved"))]);
    assert!(stand.items.lock().unwrap().iter().all(|i| i.writes.is_empty()), "nothing was written to a terminal");
    assert_eq!(judged(&app), 0, "the core was not asked to judge");
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(PLAIN)["resumeUnresolved"], json!(true));
    assert_eq!((app.stored(SHELL)["resumeCommand"].clone(), app.stored(SHELL)["resumeUnresolved"].clone()), (Value::Null, Value::Null));
}

#[test]
fn f2_an_id_harvested_at_quit_replaces_an_unresolved_mark() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(PLAIN, "codex --no-daemon", Some("C:\\tools\\codex.exe"), "working\r\n", Some(says_codex))], true);
    app.set_terminal_resume_unresolved(&app.workspace_id(), PLAIN, true).unwrap();
    assert_eq!(resume.harvest_all(&*stand), [harvested(PLAIN, Some(&format!("codex resume {ID}")), 1, "harvested", None)]);
    assert_eq!((app.stored(PLAIN)["resumeCommand"].clone(), app.stored(PLAIN)["resumeUnresolved"].clone()), (json!(format!("codex resume {ID}")), Value::Null));
}

#[test]
fn with_the_preference_off_nothing_is_resumed_and_the_stored_conversation_is_left_as_it_is() {
    let d = seeded();
    let (app, resume) = run(&d, false);
    assert_eq!(command_for(&app, &resume, PRESET, true), decided(Some("codex --no-daemon -s read-only"), false));
    assert_eq!(command_for(&app, &resume, SHELL, true), decided(None, false));
    assert!(app.merges.lock().unwrap().is_empty());
    assert_eq!(app.stored(PRESET)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(SHELL)["resumeCommand"], json!(format!("codex resume {ID}")));
    assert_eq!(app.stored(PRESET)["runningResumeCommand"], Value::Null);
}

// session-resume-source.test.cjs: only owned known-agent descendants enable shell harvesting; explicit commands preserved.
#[test]
fn only_owned_known_agent_descendants_enable_shell_harvesting_explicit_commands_preserved() {
    let d = seeded();
    let observed: Arc<Mutex<Vec<Process>>> = Arc::default();
    let (app, _) = run(&d, true);
    let o = observed.clone();
    let processes: Arc<dyn Provider> = Arc::new(Table {
        snapshot: Box::new(move |_| Ok(Snapshot { partial: Default::default(), processes: [vec![process(10, 1, "C:\\shell.exe")], o.lock().unwrap().clone()].concat() })),
        terminate: Box::new(|_, _| false),
    });
    let resume = Resume::new(app, Some(processes));
    let stand = Stand { broken_pid: None, items: Mutex::new(vec![
        Item { ws: "w".into(), id: "t".into(), command: "".into(), shell: 10, output: String::new(), last_at: Instant::now(), writes: vec![], child: None, on_input: None },
        Item { ws: "w".into(), id: "explicit".into(), command: "custom-cli".into(), shell: 30, output: String::new(), last_at: Instant::now(), writes: vec![], child: None, on_input: None }]) };
    let listed = |stand: &Stand| resume_agents(&resume, stand);
    *observed.lock().unwrap() = vec![process(11, 10, "C:\\x\\codex.exe")];
    assert_eq!(listed(&stand)[0], ("w".into(), "t".into(), "codex".into()));
    *observed.lock().unwrap() = vec![];
    assert_eq!(listed(&stand).len(), 1);
    *observed.lock().unwrap() = vec![process(99, 1, "C:\\x\\codex.exe")]; // not below the shell
    assert_eq!(listed(&stand).len(), 1);
    *observed.lock().unwrap() = vec![process(11, 10, "C:\\x\\powershell.exe")];
    assert_eq!(listed(&stand).len(), 1);
    *observed.lock().unwrap() = vec![process(11, 10, "C:\\x\\codex.exe"), process(11, 10, "C:\\x\\claude.exe")]; // mixed: never guessed
    assert_eq!(listed(&stand).len(), 1);
    *observed.lock().unwrap() = vec![process(11, 10, "C:\\x\\codex.exe")];
    stand.items.lock().unwrap().clear(); // nothing runs any more
    assert!(listed(&stand).is_empty());
}
fn resume_agents(resume: &Resume, stand: &Stand) -> Vec<(String, String, String)> { resume.agents(stand).unwrap().0 }

#[test]
fn plain_shell_resume_accepts_canonical_known_cli_only_and_honors_disabled_setting() {
    let launch = |enabled: bool, hint: &str, original: Option<&str>| {
        let mut running = Some("unset".to_string());
        let command = launch_resume(enabled, true, original, || Some(hint.to_string()), |_| None,
            |base, harvested| Ok(core_resume::merge(base, harvested)), |value| running = value.map(String::from)).unwrap();
        (command, running)
    };
    assert_eq!(launch(true, "codex resume 12345678-abcd", None), (Some("codex resume 12345678-abcd --no-daemon".into()), Some("codex resume 12345678-abcd".into())));
    assert_eq!(launch(true, "evil resume 12345678", None).0, None);
    assert_eq!(launch(true, "codex resume 12345678 & calc", None).0, None);
    assert_eq!(launch(true, "codex resume 12345678", Some("codex --no-daemon")).0, Some("codex resume 12345678 --no-daemon".into()));
    assert_eq!(launch(false, "codex resume 12345678-abcd", None), (None, None));
}

// Own (owner request 2026-11-24, BUGS #233): an agent that was left (/clear, Ctrl+C twice, cls: the terminal back at its
// shell, the agent's process gone) keeps nothing to bring back: nothing pressed, what was kept forgotten.
#[test]
fn an_agent_that_was_left_keeps_no_conversation() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(OTHER, "claude", Some("C:/tools/cmd.exe"), "PS C:/work>", None)], true);
    let w = app.workspace_id();
    app.set_terminal_running_resume_command(&w, OTHER, Some("claude --resume 5ta1e000-0000")).unwrap();
    assert_eq!(resume.harvest_all(&*stand), [harvested(OTHER, None, 0, "agent-left", None)]);
    assert!(writes(&stand, OTHER).is_empty(), "no Ctrl+C typed into the shell");
    let t = app.stored(OTHER);
    assert_eq!((t["runningResumeCommand"].clone(), t["resumeCommand"].clone(), t["resumeUnresolved"].clone()), (Value::Null, Value::Null, Value::Null));
}

// Own (owner checklist 2026-11-26, BUGS #322): an agent in WSL is out of Windows' sight (only `wsl.exe` below the shell):
// that is no agent left: it is interrupted and the conversation its screen names is stored.
#[test]
fn an_agent_in_wsl_is_harvested_from_its_screen_not_taken_for_gone() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(OTHER, "claude", Some("C:/Windows/System32/wsl.exe"), "dev@pc:~$ claude", Some(says_claude))], true);
    assert_eq!(resume.harvest_all(&*stand), [harvested(OTHER, Some(&format!("claude --resume {ID}")), 1, "harvested", None)]);
    assert_eq!(app.stored(OTHER)["resumeCommand"], format!("claude --resume {ID}"));
}

// Own (owner report 2026-12-17, BUGS #618): Claude Code updating itself while it runs renames its own file to
// `claude.exe.old.<n>`; the agent still runs under that name and its conversation is harvested, not forgotten.
#[test]
fn an_agent_whose_file_was_renamed_by_its_update_is_not_taken_for_gone() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(OTHER, "claude", Some("C:/npm/bin/claude.exe.old.1797543769634"), "PS C:/work> claude", Some(says_claude))], true);
    assert_eq!(resume.harvest_all(&*stand), [harvested(OTHER, Some(&format!("claude --resume {ID}")), 1, "harvested", None)]);
    assert_eq!(app.stored(OTHER)["resumeCommand"], format!("claude --resume {ID}"));
}

// Own (BUGS #621): Windows shutting down ends the agent under a shell that still stands: nobody left it, so neither the
// quit nor a tracking pass forgets its conversation, and nothing is pressed into the shell.
#[test]
fn an_agent_ended_by_windows_shutting_down_keeps_its_conversation() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(PLAIN, "codex --no-daemon", None, "PS C:/work>", None)], true);
    let noted = format!("codex resume {ID}");
    app.set_terminal_running_resume_command(&app.workspace_id(), PLAIN, Some(&noted)).unwrap();
    *app.ending.lock().unwrap() = true;
    resume.track(&*stand);
    assert_eq!(app.stored(PLAIN)["runningResumeCommand"], json!(noted));
    assert_eq!(resume.harvest_all(&*stand), [harvested(PLAIN, None, 0, "session-ending", Some(&noted))]);
    assert!(writes(&stand, PLAIN).is_empty());
    assert_eq!(app.stored(PLAIN)["resumeCommand"], json!(noted));
}

// Own (BUGS #621): Claude Code with nothing said does not leave on the interrupts: it is not asked, waited for or marked.
#[test]
fn an_agent_with_nothing_said_is_neither_interrupted_nor_marked() {
    let d = seeded();
    let (app, resume, stand) = world(&d, vec![(PLAIN, "claude", Some("C:/npm/claude.exe"), "welcome", None)], true);
    *app.unused.lock().unwrap() = true;
    assert_eq!(resume.harvest_all(&*stand), [harvested(PLAIN, None, 0, "unused", None)]);
    assert!(writes(&stand, PLAIN).is_empty());
    assert_eq!(app.stored(PLAIN)["resumeUnresolved"], Value::Null);
}

// Own (owner report 2026-12-26, BUGS #660: "o linux n ta recuperando as conversas"): on Linux Claude Code's file is named by
// its version, as a clean Ubuntu shows (`claude` is a link to it); the agent was taken for gone and its conversation dropped.
#[test]
fn claude_code_of_linux_named_by_its_version_is_not_taken_for_gone() {
    for exe in ["/home/ana/.local/share/claude/versions/2.1.358", "/home/ana/.local/share/claude/versions/2.1.358 (deleted)"] {
        let d = seeded();
        let (app, resume, stand) = world(&d, vec![(OTHER, "claude", Some(exe), "ana@pc:~$ claude", Some(says_claude))], true);
        assert_eq!(resume.harvest_all(&*stand), [harvested(OTHER, Some(&format!("claude --resume {ID}")), 1, "harvested", None)], "{exe}");
        assert_eq!(app.stored(OTHER)["resumeCommand"], format!("claude --resume {ID}"));
    }
}
