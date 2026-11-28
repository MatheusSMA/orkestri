//! manager.test.cjs: when a terminal is stopped, only processes of this app's own run are ended, and only after their
//! identity is confirmed. Everything else stays and is reported. Then the rendered screen.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ork_proc::{Helper, Identity, Process, Provider, Root, Snapshot};
use serde_json::json;

use crate::manager::*;
use crate::testkit::{Fake, Table, core_resume, fake_spawn};

const T1: &str = "11111111-1111-4111-8111-111111111111";
const T2: &str = "22222222-2222-4222-8222-222222222222";
const START: u64 = 1794800000000; // the manager's clock when a terminal is registered
fn filetime(ms: u64) -> String { (ms as u128 * 10000 + 116444736000000000).to_string() }
fn shell_spec() -> StartSpec { StartSpec { command: "powershell.exe".into(), args: vec!["-NoLogo".into()], cwd: std::env::temp_dir().to_string_lossy().into(), ..StartSpec::default() } }

type ProcessTable = Arc<Mutex<BTreeMap<u32, Process>>>;
// A stand-in pseudo-terminal and process table. `leaves` says whether the shell goes when its terminal is closed.
struct World {
    table: ProcessTable,
    spawned: Arc<Mutex<Vec<Arc<Fake>>>>,
    terminated: Arc<Mutex<Vec<(Identity, Root)>>>,
    provider: Option<Arc<dyn Provider>>,
    spawn: Option<SpawnFn>,
    // As the real helper would while the object of an ended shell is still held: it ends what it is given.
    ends_anything: Arc<AtomicBool>,
    next: Arc<Mutex<u32>>,
}
#[derive(Clone, Copy)]
struct Opts { shell_created: u64, leaves: bool, helper: &'static str, partial: bool }
impl Default for Opts { fn default() -> Self { Opts { shell_created: START - 1000, leaves: true, helper: "ok", partial: false } } }

fn add_to(table: &ProcessTable, next: &Mutex<u32>, ppid: u32, created: u64, exe: &str) -> Process {
    let mut n = next.lock().unwrap();
    *n += 1;
    let item = Process { pid: *n, ppid, creation_time: filetime(created), exe: exe.into(), memory_bytes: 1 };
    table.lock().unwrap().insert(item.pid, item.clone());
    item
}

fn world(o: Opts) -> World {
    let (table, next): (ProcessTable, Arc<Mutex<u32>>) = (Arc::default(), Arc::new(Mutex::new(4000)));
    let (t, n) = (table.clone(), next.clone());
    let (spawn, spawned) = fake_spawn(move |_| {
        let shell = add_to(&t, &n, 1, o.shell_created, "C:\\shell.exe");
        let t = t.clone();
        (shell.pid, Box::new(|_, _| {}), Box::new(move || { if o.leaves { t.lock().unwrap().remove(&shell.pid); } }))
    });
    let terminated: Arc<Mutex<Vec<(Identity, Root)>>> = Arc::default();
    let ends_anything = Arc::new(AtomicBool::new(false));
    let provider: Option<Arc<dyn Provider>> = (o.helper != "none").then(|| {
        let (t1, t2, record, any) = (table.clone(), table.clone(), terminated.clone(), ends_anything.clone());
        Arc::new(Table {
            snapshot: Box::new(move |roots| {
                if o.helper == "missing" { return Err("Process helper missing".into()); }
                let table = t1.lock().unwrap();
                let mut snapshot = Snapshot::default();
                fn walk(pid: u32, table: &BTreeMap<u32, Process>, out: &mut Vec<Process>) {
                    let Some(item) = table.get(&pid) else { return };
                    if out.iter().any(|p| p.pid == pid) { return; }
                    out.push(item.clone());
                    for other in table.values() { if other.ppid == pid { walk(other.pid, table, out); } }
                }
                for &root in roots { walk(root, &table, &mut snapshot.processes); }
                if o.partial { snapshot.partial.extend(roots); }
                Ok(snapshot)
            }),
            // As the real helper: only while the root is there with the stated creation time, and never the root.
            terminate: Box::new(move |identity, root| {
                record.lock().unwrap().push((identity.clone(), root.clone()));
                let mut table = t2.lock().unwrap();
                if any.load(Ordering::SeqCst) { table.remove(&identity.pid); return true; }
                let top = table.get(&root.pid).map(|p| p.creation_time.clone());
                if !table.contains_key(&identity.pid) || top.as_deref() != Some(root.creation_time.as_str()) || identity.pid == root.pid { return false; }
                table.remove(&identity.pid);
                true
            }),
        }) as Arc<dyn Provider>
    });
    World { table, spawned, terminated, provider, spawn: Some(spawn), ends_anything, next }
}
impl World {
    fn add(&self, ppid: u32, created: u64, exe: &str) -> Process { add_to(&self.table, &self.next, ppid, created, exe) }
    fn pty(&self, index: usize) -> Arc<Fake> { self.spawned.lock().unwrap()[index].clone() }
    fn has(&self, pid: u32) -> bool { self.table.lock().unwrap().contains_key(&pid) }
    fn manager(&mut self, options: ManagerOptions) -> Manager {
        Manager::new(ManagerOptions {
            provider: self.provider.clone(), spawn: self.spawn.take(), now: Box::new(|| START), wait_ms: 60,
            base_env: Some(options.base_env.unwrap_or(vec![("PATH".into(), "C:\\bin".into())])), ..options
        })
    }
}
fn report(closed: bool, shell_left: Option<bool>, ended: Vec<u32>, left: Vec<u32>, unconfirmed: Option<&'static str>) -> KillReport {
    KillReport { terminal_id: T1.into(), closed, shell_left, ended, left: left.into_iter().map(|pid| Left { pid, reason: "not-confirmed" }).collect(), unconfirmed }
}

#[test]
fn a_process_on_a_reused_id_created_after_the_terminal_was_registered_is_never_ended() {
    let mut w = world(Opts { shell_created: START + 5000, ..Opts::default() });
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let stranger = w.add(w.pty(0).pid, START + 6000, "C:\\node.exe");
    assert_eq!(terminals.kill(T1), report(true, None, vec![], vec![], Some("reused-pid")));
    assert!(w.terminated.lock().unwrap().is_empty());
    assert!(w.has(stranger.pid));
    assert_eq!(w.pty(0).killed.load(Ordering::SeqCst), 1, "its own pseudo-terminal is still closed");
}

#[test]
fn without_the_helper_nothing_is_force_ended_and_the_state_says_why() {
    for helper in ["none", "missing"] {
        let mut w = world(Opts { helper, leaves: false, ..Opts::default() });
        let terminals = w.manager(ManagerOptions::default());
        terminals.start(T1, shell_spec()).unwrap();
        let child = w.add(w.pty(0).pid, START + 10, "C:\\node.exe");
        assert_eq!(terminals.kill(T1), report(true, None, vec![], vec![], Some("no-helper")), "{helper}");
        assert!(w.terminated.lock().unwrap().is_empty(), "{helper}");
        assert!(w.has(child.pid), "{helper}");
        assert!(!terminals.is_running(T1), "{helper}");
    }
}

#[test]
fn a_tree_that_cannot_be_read_whole_is_not_acted_on() {
    let mut w = world(Opts { partial: true, leaves: false, ..Opts::default() });
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    w.add(w.pty(0).pid, START + 10, "C:\\node.exe");
    assert_eq!(terminals.kill(T1).unconfirmed, Some("unreadable-tree"));
    assert!(w.terminated.lock().unwrap().is_empty());
}

#[test]
fn while_the_shell_stays_its_confirmed_descendants_are_ended_leaves_first_and_the_shell_never() {
    let mut w = world(Opts { leaves: false, ..Opts::default() });
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let shell = w.table.lock().unwrap()[&w.pty(0).pid].clone();
    let child = w.add(shell.pid, START + 10, "C:\\node.exe");
    let grandchild = w.add(child.pid, START + 20, "C:\\node.exe");
    let older = w.add(shell.pid, START - 5000, "C:\\node.exe"); // older than the shell: its parent id was reused
    assert_eq!(terminals.kill(T1), report(true, Some(false), vec![grandchild.pid, child.pid], vec![], None));
    let root = Root { pid: shell.pid, creation_time: shell.creation_time.clone() };
    let id = |p: &Process| Identity { pid: p.pid, creation_time: p.creation_time.clone(), exe: p.exe.clone() };
    assert_eq!(*w.terminated.lock().unwrap(), vec![(id(&grandchild), root.clone()), (id(&child), root)]);
    assert!(w.has(shell.pid));
    assert!(w.has(older.pid));
}

#[test]
fn once_the_shell_is_gone_a_descendant_cannot_be_confirmed_it_stays_and_is_reported() {
    let mut w = world(Opts { leaves: true, ..Opts::default() });
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let shell = w.pty(0).pid;
    let (stays, leaves_alone) = (w.add(shell, START + 10, "C:\\node.exe"), w.add(shell, START + 20, "C:\\node.exe"));
    let table = w.table.clone();
    *w.pty(0).on_kill.lock().unwrap() = Box::new(move || { let mut t = table.lock().unwrap(); t.remove(&shell); t.remove(&leaves_alone.pid); });
    assert_eq!(terminals.kill(T1), report(true, Some(true), vec![], vec![stays.pid], None));
    assert!(w.has(stays.pid));
    assert!(w.terminated.lock().unwrap().is_empty(), "with the shell gone nothing is offered to the helper");
}

// The system keeps the object of an ended process while anything still holds it, and the helper then still reads the
// identity of the shell from it. Whether the helper would confirm must not decide what happens below a shell that is gone.
#[test]
fn a_helper_that_would_still_confirm_against_a_shell_that_is_gone_is_not_asked() {
    let mut w = world(Opts { leaves: true, ..Opts::default() });
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let shell = w.pty(0).pid;
    let (host, child) = (w.add(shell, START + 5, "C:\\Windows\\System32\\conhost.exe"), w.add(shell, START + 10, "C:\\node.exe"));
    w.ends_anything.store(true, Ordering::SeqCst);
    assert_eq!(terminals.kill(T1), report(true, Some(true), vec![], vec![host.pid, child.pid], None));
    assert!(w.terminated.lock().unwrap().is_empty());
    assert!(w.has(host.pid) && w.has(child.pid));
}

#[test]
fn start_checks_its_arguments_gives_a_clean_environment_and_reports_each_exit_once() {
    let events: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut w = world(Opts::default());
    let (e1, e2) = (events.clone(), events.clone());
    let old = format!("{}p_profile", ork_store::old_name());
    let base = [("PATH", "C:\\bin"), ("ORKESTRI_PIPE", "foreign"), ("ORKESTRI_TERMINAL_ID", "foreign"), ("orkestri_profile", "foreign"), (old.as_str(), "foreign"), ("CODEX_HOME", "C:\\home\\.codex")];
    let terminals = w.manager(ManagerOptions {
        on_data: Box::new(move |id, data| e1.lock().unwrap().push(format!("data {id} {data}"))),
        on_exit: Box::new(move |id, code| e2.lock().unwrap().push(format!("exit {id} {code:?}"))),
        base_env: Some(base.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()),
        ..ManagerOptions::default()
    });
    let pid = terminals.start(T1, StartSpec { cols: 120, rows: 30, env: vec![("ORKESTRI_TERMINAL_ID".into(), T1.into())], ..shell_spec() }).unwrap();
    let pty = w.pty(0);
    assert_eq!((pty.spec.program.as_str(), pty.spec.args.clone(), pid), ("powershell.exe", vec!["-NoLogo".to_string()], pty.pid));
    let pairs = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
    assert_eq!(pty.spec.env, pairs(&[("PATH", "C:\\bin"), ("CODEX_HOME", "C:\\home\\.codex"), ("TERM", "xterm-256color"), ("ORKESTRI_TERMINAL_ID", T1)]));
    assert_eq!((pty.spec.cols, pty.spec.rows, pty.spec.cwd.clone()), (120, 30, shell_spec().cwd));
    assert_eq!(terminals.start(T1, shell_spec()).unwrap_err().code, "already-running");
    let file = std::env::current_exe().unwrap().to_string_lossy().into_owned();
    let missing = std::env::temp_dir().join("ork-no-such-folder").to_string_lossy().into_owned();
    for (bad, code) in [
        (StartSpec { command: " ".into(), ..shell_spec() }, "invalid-command"),
        (StartSpec { args: vec!["x".repeat(2001)], ..shell_spec() }, "invalid-arguments"),
        (StartSpec { cols: 1, ..shell_spec() }, "invalid-dimensions"),
        (StartSpec { rows: 201, ..shell_spec() }, "invalid-dimensions"),
        (StartSpec { cwd: missing, ..shell_spec() }, "invalid-working-directory"),
        (StartSpec { cwd: file, ..shell_spec() }, "invalid-working-directory"),
    ] { assert_eq!(terminals.start(T2, bad).unwrap_err().code, code, "{code}"); }
    assert_eq!(w.spawned.lock().unwrap().len(), 1);

    pty.data("hello ");
    pty.data("world");
    assert_eq!(terminals.scrollback(T1), "hello world");
    terminals.write(T1, "dir\r").unwrap();
    terminals.resize(T1, 100, 40).unwrap();
    assert_eq!((pty.written(), *pty.size.lock().unwrap()), (vec!["dir\r".to_string()], Some((100, 40))));
    assert_eq!(terminals.write(T1, &"x".repeat(100001)).unwrap_err().code, "invalid-data");
    pty.exit(Some(3));
    pty.exit(Some(3));
    assert_eq!(*events.lock().unwrap(), [format!("data {T1} hello "), format!("data {T1} world"), format!("exit {T1} Some(3)")]);
    assert!(!terminals.is_running(T1));
    assert_eq!(terminals.write(T1, "x").unwrap_err().code, "not-running");
    // What it wrote last stays readable while it is ended, and belongs to it alone; a new start begins empty.
    assert_eq!(terminals.scrollback(T1), "hello world");
    assert_eq!(terminals.scrollback(T2), "");
    terminals.start(T1, shell_spec()).unwrap();
    assert_eq!(terminals.scrollback(T1), "");
    w.pty(1).data("second run");
    w.pty(1).exit(Some(0));
    assert_eq!(terminals.scrollback(T1), "second run");
}

#[test]
fn a_shell_given_by_name_is_found_in_every_folder_of_the_search_path_the_last_one_included() {
    let base = std::env::temp_dir().join(format!("ork-path-{}", std::process::id()));
    let (first, last) = (base.join("a"), base.join("b"));
    std::fs::create_dir_all(first.join("folder-shell.exe")).unwrap(); // a folder of that name is not a program
    std::fs::create_dir_all(&last).unwrap();
    std::fs::write(last.join("fake-shell.exe"), "").unwrap();
    let mut w = world(Opts::default());
    // The last entry has no separator after it: the terminal library's own lookup would not look there.
    let terminals = w.manager(ManagerOptions { base_env: Some(vec![("Path".into(), format!("{};{}", first.display(), last.display()))]), ..ManagerOptions::default() });
    for (id, command) in [(T1, "fake-shell.exe"), (T2, "folder-shell.exe"), ("third", "not-anywhere.exe"), ("fourth", "C:\\somewhere\\given.exe")] {
        terminals.start(id, StartSpec { command: command.into(), ..shell_spec() }).unwrap();
    }
    let programs: Vec<String> = w.spawned.lock().unwrap().iter().map(|f| f.spec.program.clone()).collect();
    std::fs::remove_dir_all(&base).unwrap();
    assert_eq!(programs, [last.join("fake-shell.exe").to_string_lossy().into_owned(), "folder-shell.exe".into(), "not-anywhere.exe".into(), "C:\\somewhere\\given.exe".into()]);
}

#[test]
fn the_module_starts_no_process_of_its_own_and_contains_no_kill_by_name_or_tree() {
    for source in [include_str!("manager.rs"), include_str!("conpty.rs")] {
        for word in ["taskkill", "std::process", "TerminateProcess", "TerminateJobObject", "Command::new"] { assert!(!source.contains(word), "{word}"); }
    }
}

// Real processes and the real process helper. Every process here is started by this test, has a lifetime that ends by
// itself, and is only ever ended by its own handle or by the helper after its identity and ancestry were confirmed.
#[test]
fn with_real_processes_only_confirmed_descendants_of_its_own_shells_are_ended_and_a_process_started_before_survives() {
    use std::io::BufRead;
    use std::process::{Child, Command, Stdio};
    let alive = |pid: u32| Helper.snapshot(&[pid]).is_ok_and(|s| s.processes.iter().any(|p| p.pid == pid));
    let control = Arc::new(Mutex::new(Command::new("cmd.exe").args(["/c", "ping", "-n", "31", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap()));
    // A stand-in shell: a real process that starts one child (its own console program), prints the child's id and waits.
    let real_shell = || -> (Arc<Mutex<Child>>, u32, u32) {
        let mut shell = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command",
            "$c = Start-Process ping -ArgumentList '-n','9','127.0.0.1' -PassThru -WindowStyle Hidden; [Console]::Out.WriteLine($c.Id); Start-Sleep -Seconds 20"])
            .stdout(Stdio::piped()).stdin(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(shell.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let pid = shell.id();
        (Arc::new(Mutex::new(shell)), pid, line.trim().parse().unwrap())
    };
    let (hung, leaving, second) = (real_shell(), real_shell(), real_shell());
    let own: Vec<Arc<Mutex<Child>>> = vec![control.clone(), hung.0.clone(), leaving.0.clone(), second.0.clone()];
    let tree_of = |shell: u32| Helper.snapshot(&[shell]).unwrap().processes.into_iter().filter(|p| p.pid != shell).map(|p| p.pid).collect::<Vec<_>>();
    let before = [tree_of(hung.1), tree_of(leaving.1), tree_of(second.1)];
    let control_pid = control.lock().unwrap().id();
    let never = [control_pid, std::process::id(), hung.1, leaving.1, second.1];

    // The pseudo-terminal of each session is a stand-in around one real shell; closing it either does nothing or ends it.
    let shells = [(T1, hung.1, None), (T2, leaving.1, Some(leaving.0.clone())), ("third", second.1, None)];
    let (spawn, _) = fake_spawn(move |spec| {
        let session = spec.env.iter().find(|(k, _)| k == "TEST_SESSION").unwrap().1.clone();
        let (_, pid, closes) = shells.iter().find(|(id, _, _)| *id == session).unwrap().clone();
        (pid, Box::new(|_, _| {}), Box::new(move || { if let Some(child) = &closes { child.lock().unwrap().kill().ok(); } }))
    });
    let terminals = Manager::new(ManagerOptions { provider: Some(Arc::new(Helper)), spawn: Some(spawn), wait_ms: 400, ..ManagerOptions::default() });
    for id in [T1, T2, "third"] { terminals.start(id, StartSpec { env: vec![("TEST_SESSION".into(), id.into())], ..shell_spec() }).unwrap(); }
    for (name, item, tree) in [("hung", &hung, &before[0]), ("leaving", &leaving, &before[1]), ("second", &second, &before[2])] {
        assert!(alive(item.2), "{name}");
        assert!(tree.contains(&item.2), "{name}: the helper sees the child under its shell");
    }

    // The shell stays after its terminal is closed: its child is confirmed and ended; the shell is not.
    let first = terminals.kill(T1);
    assert_eq!(KillReport { ended: vec![], ..first.clone() }, report(true, Some(false), vec![], vec![], None));
    assert!(first.ended.contains(&hung.2));
    assert!(first.ended.iter().all(|pid| before[0].contains(pid) && !never.contains(pid)), "only processes of that shell's own tree were ended");
    assert!(!alive(hung.2));
    assert!(alive(hung.1));

    // The shell goes with its terminal: its child can no longer be confirmed, so it stays and is reported.
    let gone = terminals.kill(T2);
    assert_eq!(KillReport { left: vec![], ..gone.clone() }, KillReport { terminal_id: T2.into(), ..report(true, Some(true), vec![], vec![], None) });
    assert!(gone.left.iter().any(|l| l.pid == leaving.2 && l.reason == "not-confirmed"));
    assert!(gone.left.iter().all(|l| before[1].contains(&l.pid)));
    assert!(alive(leaving.2), "left running; it ends by itself within seconds");

    let all = terminals.kill_all();
    assert_eq!(all.len(), 1);
    assert_eq!(KillReport { ended: vec![], ..all[0].clone() }, KillReport { terminal_id: "third".into(), ..report(true, Some(false), vec![], vec![], None) });
    assert!(all[0].ended.contains(&second.2) && all[0].ended.iter().all(|pid| before[2].contains(pid) && !never.contains(pid)));
    assert!(terminals.list().is_empty());
    // Nothing outside the three trees was touched.
    for pid in [control_pid, std::process::id(), hung.1, second.1] { assert!(alive(pid), "{pid}"); }
    for child in own { child.lock().unwrap().kill().ok(); }
}

// --- the rendered screen. A line that names a conversation is read from logical lines: rows the screen itself joined
// at a recorded wrap. A row that ends at the last column without a recorded continuation is left open.
const ID: &str = "0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab";
fn hint() -> String { format!("To continue this session, run codex resume {ID}") } // 79 characters; the id starts at column 43
fn accepted(lines: &[Line]) -> Option<String> {
    let whole: Vec<&str> = lines.iter().filter(|l| !l.open).map(|l| l.text.as_str()).collect();
    core_resume::harvest(&json!({ "originalCommand": "codex --no-daemon", "tailLines": whole }))["command"].as_str().map(String::from)
}
fn accepted_from_rows(lines: &[Line]) -> Option<String> {
    let all: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    core_resume::harvest(&json!({ "originalCommand": "codex --no-daemon", "tailLines": all }))["command"].as_str().map(String::from)
}
fn line(text: &str, rows: usize, open: bool) -> Line { Line { text: text.into(), rows, open } }
fn screen_of(cols: i64) -> (Manager, Arc<Fake>) {
    let mut w = world(Opts::default());
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, StartSpec { cols, rows: 24, ..shell_spec() }).unwrap();
    (terminals, w.pty(0))
}

#[test]
fn a_line_wrapped_by_the_screen_is_one_logical_line_with_the_whole_id_narrow_and_wide() {
    for (cols, rows) in [(40, 2), (30, 3), (120, 1), (200, 1)] {
        let (terminals, pty) = screen_of(cols);
        pty.data(&format!("working\r\n{}\r\nPS C:\\work> ", hint()));
        let lines = terminals.logical_lines(T1, 200).unwrap();
        assert_eq!(lines, [line("working", 1, false), line(&hint(), rows, false), line("PS C:\\work>", 1, true)], "{cols} columns");
        assert_eq!(accepted(&lines), Some(format!("codex resume {ID}")), "{cols} columns");
        // The raw output is what it was: the bytes as they came, with no row joined or broken.
        assert_eq!(terminals.scrollback(T1), format!("working\r\n{}\r\nPS C:\\work> ", hint()));
    }
}

#[test]
fn a_row_broken_at_the_edge_without_a_recorded_wrap_is_open_no_shorter_id_is_accepted() {
    let h = hint();
    // 35 of the 36 characters of the id on the first row (78 columns), then 6 of them (49 columns).
    for cols in [78usize, 49] {
        let (terminals, pty) = screen_of(cols as i64);
        pty.data(&format!("working\r\n{}\r\n{}\r\nPS C:\\work> ", &h[..cols], &h[cols..]));
        let lines = terminals.logical_lines(T1, 200).unwrap();
        assert_eq!(lines, [line("working", 1, false), line(&h[..cols], 1, true), line(&h[cols..], 1, false), line("PS C:\\work>", 1, true)], "{cols} columns");
        assert_eq!(accepted(&lines), None, "{cols} columns");
    }
    // The same rows read as they are give the core a shorter id: this is what the open mark prevents.
    let (terminals, pty) = screen_of(78);
    pty.data(&format!("{}\r\n{}\r\n", &h[..78], &h[78..]));
    assert_eq!(accepted_from_rows(&terminals.logical_lines(T1, 200).unwrap()), Some(format!("codex resume {}", &ID[..35])));
    // A whole line exactly as wide as the terminal cannot be told from a broken one: it is open too.
    let (terminals, pty) = screen_of(79);
    pty.data(&format!("{h}\r\nnext\r\n"));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap(), [line(&h, 1, true), line("next", 1, false)]);
}

#[test]
fn a_line_the_cursor_is_still_on_is_open_until_the_terminal_moves_on() {
    let h = hint();
    let (terminals, pty) = screen_of(120);
    pty.data(&format!("working\r\n{}", &h[..60])); // the output so far ends in the middle of the id
    let lines = terminals.logical_lines(T1, 200).unwrap();
    assert_eq!(lines, [line("working", 1, false), line(&h[..60], 1, true)]);
    assert_eq!(accepted(&lines), None);
    assert_eq!(accepted_from_rows(&lines), Some(format!("codex resume {}", &ID[..17])), "read as it is, the half id would be accepted");
    // The rest arrives one character per chunk and is read at once: nothing written before the call is missing.
    for c in h[60..].chars() { pty.data(&c.to_string()); }
    pty.data("\r\n");
    let lines = terminals.logical_lines(T1, 200).unwrap();
    assert_eq!(lines, [line("working", 1, false), line(&h, 1, false)]);
    assert_eq!(accepted(&lines), Some(format!("codex resume {ID}")));
}

#[test]
fn a_resize_reaches_the_pseudo_terminal_and_the_rendered_screen_together() {
    let h = hint();
    let (terminals, pty) = screen_of(40);
    pty.data(&format!("{h}\r\n"));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap(), [line(&h, 2, false)]);
    terminals.resize(T1, 120, 30).unwrap();
    assert_eq!(*pty.size.lock().unwrap(), Some((120, 30)));
    pty.data(&format!("second {h}\r\n")); // 86 characters: one row only if the screen is 120 wide too
    assert_eq!(terminals.logical_lines(T1, 200).unwrap().last().unwrap(), &line(&format!("second {h}"), 1, false));
    terminals.resize(T1, 30, 10).unwrap();
    assert_eq!(*pty.size.lock().unwrap(), Some((30, 10)));
    pty.data(&format!("third {h}\r\n")); // 85 characters in 30 columns: three rows
    let lines = terminals.logical_lines(T1, 200).unwrap();
    assert_eq!(lines.last().unwrap(), &line(&format!("third {h}"), 3, false));
    assert_eq!(accepted(&lines), Some(format!("codex resume {ID}")));
    // A size that is refused changes neither.
    assert_eq!(terminals.resize(T1, 1, 10).unwrap_err().code, "invalid-dimensions");
    assert_eq!(terminals.resize(T1, 30, 201).unwrap_err().code, "invalid-dimensions");
    assert_eq!(*pty.size.lock().unwrap(), Some((30, 10)));
    pty.data(&format!("fourth {h}\r\n"));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap().last().unwrap(), &line(&format!("fourth {h}"), 3, false));
    terminals.resize(T2, 100, 40).unwrap(); // a terminal that is not running: nothing happens
}

#[test]
fn the_rendered_screen_is_bounded_and_it_is_dropped_when_its_terminal_ends() {
    let (terminals, pty) = screen_of(80);
    for i in 0..3000 { pty.data(&format!("line {i}\r\n")); }
    let all = terminals.logical_lines(T1, 100000).unwrap();
    assert!((1000..=1000 + 24).contains(&all.len()), "rows kept: {}", all.len());
    assert_eq!(all.last().unwrap(), &line("line 2999", 1, false));
    assert_eq!(terminals.logical_lines(T1, 3).unwrap().iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["line 2997", "line 2998", "line 2999"]);
    assert_eq!(terminals.logical_lines(T1, 200).unwrap().len(), 200, "the last 200 lines unless asked otherwise");
    assert_eq!(terminals.logical_lines(T2, 200), None, "a terminal that is not running has no screen");
    pty.exit(Some(0));
    assert_eq!(terminals.logical_lines(T1, 200), None);
    // The rendered screen is gone. Of the raw output only a bounded tail stays, for the card of the ended terminal.
    let kept = terminals.scrollback(T1);
    assert!(!kept.is_empty() && kept.len() <= ENDED_BYTES && kept.ends_with("line 2999\r\n"), "{}", kept.len());
    // The same when the terminal is stopped, and a new terminal under the same id starts with an empty screen.
    let (again, pty) = screen_of(80);
    pty.data(&format!("{}\r\n", hint()));
    again.kill(T1);
    assert_eq!(again.logical_lines(T1, 200), None);
    again.start(T1, StartSpec { cols: 80, rows: 24, ..shell_spec() }).unwrap();
    assert_eq!(again.logical_lines(T1, 200), Some(vec![]));
}

// DEVIATION: xterm's headless screen refuses data past 50 MB undrawn and the JS then gives no rendered lines. Here the
// screen is drawn synchronously with each chunk, so it never has a hole: the raw output and the lines both go on.
#[test]
fn large_output_does_not_break_the_terminal_the_raw_output_keeps_its_last_megabyte() {
    let chunks: Arc<Mutex<Vec<usize>>> = Arc::default();
    let c = chunks.clone();
    let mut w = world(Opts::default());
    let terminals = w.manager(ManagerOptions { on_data: Box::new(move |_, data| c.lock().unwrap().push(data.len())), ..ManagerOptions::default() });
    terminals.start(T1, StartSpec { cols: 80, rows: 24, ..shell_spec() }).unwrap();
    let pty = w.pty(0);
    let mut megabyte = format!("{}\r\n", hint()).repeat(12900);
    megabyte.push_str(&".".repeat(1024 * 1024 - megabyte.len()));
    for _ in 0..3 { pty.data(&megabyte); }
    assert_eq!(*chunks.lock().unwrap(), vec![1024 * 1024; 3], "every chunk still reached the page and the core");
    assert_eq!(terminals.scrollback(T1), megabyte, "the raw output keeps its last megabyte");
    pty.data(&format!("\r\n{}\r\n", hint()));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap().last().unwrap(), &line(&hint(), 1, false));
    assert!(terminals.scrollback(T1).ends_with(&format!("{}\r\n", hint())));
    pty.exit(Some(0));
}

// A real pseudo-terminal and a real PowerShell, started and ended through the manager. It shows how the system's own
// pseudo-console reports a line longer than the terminal, which no stand-in can say.
#[test]
fn with_a_real_pseudo_terminal_a_line_longer_than_the_terminal_is_one_logical_line_narrow_wide_and_after_a_resize() {
    let system = std::env::var("SystemRoot").unwrap();
    let temp = std::env::temp_dir().to_string_lossy().into_owned();
    let shell = format!("{system}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    let base = vec![("SystemRoot".into(), system.clone()), ("windir".into(), system.clone()), ("Path".into(), format!("{system}\\System32;{system}")),
        ("TEMP".into(), temp.clone()), ("TMP".into(), temp.clone()), ("USERPROFILE".into(), temp.clone())];
    let terminals = Manager::new(ManagerOptions { base_env: Some(base), ..ManagerOptions::default() });
    let lines = || terminals.logical_lines(T1, 200).unwrap_or_default();
    let until = |found: &dyn Fn() -> Option<Line>| { let end = Instant::now() + Duration::from_secs(30); loop { if let Some(l) = found() { return Some(l); } else if Instant::now() > end { return None; } std::thread::sleep(Duration::from_millis(100)); } };
    let whole = |text: &str| until(&|| lines().into_iter().find(|l| !l.open && l.text == text));
    // The id is put together by the shell, so the typed line is never the line that is looked for.
    let say = |words: &str, id: &str| { terminals.write(T1, &format!("Write-Output ('{words} this session, run codex resume ' + '{id}')\r")).unwrap(); format!("{words} this session, run codex resume {id}") };
    let ids = [ID.to_string(), ID.replacen("0b7f", "1c8a", 1), ID.replacen("0b7f", "2d9b", 1)];

    terminals.start(T1, StartSpec { command: shell, args: vec!["-NoLogo".into(), "-NoProfile".into()], cwd: temp, cols: 40, rows: 24, ..StartSpec::default() }).unwrap();
    let prompt = until(&|| lines().into_iter().find(|l| l.text.starts_with("PS ")));
    let narrow = say("To continue", &ids[0]); // 79 characters in 40 columns
    let narrow_line = whole(&narrow);
    let narrow_lines = lines();
    let raw_kept = terminals.scrollback(T1).contains("To continue");
    terminals.resize(T1, 120, 30).unwrap();
    let wide = say("To proceed with", &ids[1]); // 83 characters in 120 columns
    let wide_line = whole(&wide);
    terminals.resize(T1, 30, 24).unwrap();
    let narrower = say("To go on with", &ids[2]); // 81 characters in 30 columns
    let narrower_line = whole(&narrower);
    let narrower_lines = lines();
    let stopped = terminals.kill(T1);
    let after = terminals.logical_lines(T1, 200);

    assert!(prompt.is_some(), "the shell shows its prompt: {narrow_lines:?}");
    assert_eq!(narrow, hint());
    assert_eq!(narrow_line, Some(line(&hint(), 2, false)), "79 characters in 40 columns: {narrow_lines:?}");
    assert_eq!(accepted(&narrow_lines), Some(format!("codex resume {}", ids[0])));
    assert!(raw_kept, "the raw output is still kept");
    assert_eq!(wide_line, Some(line(&wide, 1, false)), "83 characters in 120 columns");
    assert_eq!(narrower_line, Some(line(&narrower, 3, false)), "81 characters in 30 columns: {narrower_lines:?}");
    assert_eq!(accepted(&narrower_lines), Some(format!("codex resume {}", ids[2])));
    assert_eq!(stopped, report(true, None, vec![], vec![], Some("no-helper")));
    assert_eq!(after, None);
}

// xterm.js answers a program that asks for its colours (OSC 4, 10, 11, 12) from its palette and theme; so does the screen.
#[test]
fn a_program_asking_for_the_colours_is_told_the_palette_and_the_screens_ink_and_paper() {
    let mut w = world(Opts::default());
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let pty = w.pty(0);
    // Before its screen is drawn: the pool's dark paper.
    pty.data("\x1b]11;?\x07");
    terminals.set_theme(T1, [0x1d, 0x1d, 0x1f], [0xff, 0xff, 0xff]);
    pty.data("\x1b]10;?\x1b\\\x1b]11;?\x07\x1b]4;1;?\x07\x1b]4;196;?\x07\x1b]12;?\x07");
    // A colour the program set itself is the one it is told.
    pty.data("\x1b]11;rgb:12/34/56\x07\x1b]11;?\x07");
    assert_eq!(pty.written(), [
        "\x1b]11;rgb:1a1a/1a1a/1e1e\x07",
        "\x1b]10;rgb:1d1d/1d1d/1f1f\x1b\\\x1b]11;rgb:ffff/ffff/ffff\x07\x1b]4;1;rgb:cccc/0000/0000\x07\x1b]4;196;rgb:ffff/0000/0000\x07\x1b]12;rgb:ffff/ffff/ffff\x07",
        "\x1b]11;rgb:1212/3434/5656\x07",
    ]);
}

// Bug 126 (owner, 2026-11-20): "Limite de memória por terminal" on a real pseudo-terminal and real processes, through
// the core's policy wired to the process helper as the app wires it: switched off nothing is measured; the measure is
// the shell's whole tree; past 80 % of a limit it warns, a changed limit counts from its next round, and past the limit
// what the shell started is ended while the shell goes on; switched off again the warning is cleared. Every process
// here is this test's own.
#[test]
fn with_a_real_pseudo_terminal_the_memory_limit_warns_then_ends_what_the_shell_started() {
    use ork_core::memory_limit::MemoryLimit;
    use serde_json::Value;
    let system = std::env::var("SystemRoot").unwrap();
    let temp = std::env::temp_dir().to_string_lossy().into_owned();
    let shell = format!("{system}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    // This process's own environment: a PowerShell started from a shell of a bare one prints nothing and ends.
    let terminals = Manager::new(ManagerOptions::default());
    let until = |found: &dyn Fn(&str) -> bool| { let end = Instant::now() + Duration::from_secs(30); loop {
        if terminals.logical_lines(T1, 200).unwrap_or_default().iter().any(|l| found(&l.text)) { return true; } else if Instant::now() > end { return false; }
        std::thread::sleep(Duration::from_millis(100));
    } };
    // A program of the shell that holds 120 MB, waits for a key, then holds 240 MB more.
    let script = std::env::temp_dir().join(format!("orkestri-memory-{}.ps1", std::process::id()));
    std::fs::write(&script, "$a = [byte[]]::new(120MB)\r\nWrite-Output ('STEP' + '1')\r\n$null = Read-Host\r\n$b = [byte[]]::new(240MB)\r\nWrite-Output ('STEP' + '2')\r\nStart-Sleep 120\r\n").unwrap();
    let pid = terminals.start(T1, StartSpec { command: shell.clone(), args: vec!["-NoLogo".into(), "-NoProfile".into()], cwd: temp, cols: 120, rows: 30, ..StartSpec::default() }).unwrap();
    let tree = || ork_proc::trees(&[pid]).map_or(0, |t| t[0].2.len());

    let frames: Arc<Mutex<Vec<Value>>> = Arc::default();
    let f = frames.clone();
    let provider = ork_core::process_provider::create(
        |roots| {
            let roots: Vec<u32> = roots.iter().map(|r| *r as u32).collect();
            let trees = ork_proc::trees(&roots).ok_or("no snapshot")?;
            Ok(json!({ "ok": true, "roots": trees.into_iter().map(|(pid, partial, list)| json!({ "pid": pid, "partial": partial, "processes": list.iter().map(Process::json).collect::<Vec<_>>() })).collect::<Vec<_>>() }))
        },
        |root, root_time, pid, time, exe| Ok(json!({ "ok": true, "stopped": ork_proc::stop(root as u32, root_time.parse().unwrap(), pid as u32, time.parse().unwrap(), exe).is_ok() })),
    );
    let limit = MemoryLimit::new(Some(provider), Arc::new(move |v| f.lock().unwrap().push(v)), Arc::new(ork_core::now_ms), Duration::ZERO);
    limit.observe("terminalProcess", &json!({ "terminalId": T1, "pid": pid, "place": { "kind": "local" } }));
    let configure = |on: bool, mb: f64| limit.observe("config", &json!({ "memoryLimitEnabled": on, "memoryLimitMB": mb }));
    let memory = || frames.lock().unwrap().iter().filter(|f| f["type"] == "terminalMemory").map(|f| (f["payload"]["memoryMB"].as_f64(), f["payload"]["state"].as_str().unwrap().to_owned())).collect::<Vec<_>>();

    let prompt = until(&|l| l.starts_with("PS "));
    terminals.write(T1, &format!("& '{shell}' -NoProfile -ExecutionPolicy Bypass -File '{}'\r", script.display())).unwrap();
    let step1 = until(&|l| l == "STEP1");
    configure(false, 1.0);
    limit.tick();
    let off = memory();
    configure(true, 1e6);
    limit.tick();
    let measured = memory().last().cloned();
    let total = measured.as_ref().and_then(|m| m.0).unwrap_or(0.0);
    let warn_at = (total / 0.9).ceil();
    configure(true, warn_at);
    limit.tick();
    let warned = memory().last().cloned();
    let kept = tree();
    terminals.write(T1, "\r").unwrap();
    let step2 = until(&|l| l == "STEP2");
    limit.tick();
    let over = memory().last().cloned();
    let end = Instant::now() + Duration::from_secs(10);
    while tree() > 1 && Instant::now() < end { std::thread::sleep(Duration::from_millis(100)); }
    let left = tree();
    terminals.write(T1, "Write-Output ('SURV' + 'IVED')\r").unwrap();
    let survived = until(&|l| l == "SURVIVED");
    configure(false, warn_at);
    let cleared = memory().last().cloned();
    let before = frames.lock().unwrap().len();
    limit.tick();
    let after = frames.lock().unwrap().len();
    let screen: Vec<String> = terminals.logical_lines(T1, 200).unwrap_or_default().into_iter().map(|l| l.text).collect();
    terminals.kill(T1);
    let _ = std::fs::remove_file(&script);

    assert!(prompt && step1 && step2, "the shell and its program ran: {prompt} {step1} {step2} {screen:?}");
    assert!(off.is_empty(), "switched off, nothing is measured: {off:?}");
    assert!(total >= 120.0 && measured.as_ref().is_some_and(|m| m.1 == "normal"), "the shell's whole tree with its program's 120 MB: {measured:?}");
    assert_eq!(warned.map(|w| w.1), Some("warning".to_owned()), "past 80 % of {warn_at} MB");
    assert!(kept >= 2, "a warning ends nothing: {kept} processes");
    assert!(over.as_ref().is_some_and(|o| o.1 == "critical" && o.0.unwrap_or(0.0) >= warn_at), "past the limit: {over:?}");
    assert_eq!(left, 1, "the program the shell started was ended, the shell was not");
    assert!(survived, "the shell goes on");
    assert_eq!(cleared, Some((None, "normal".to_owned())), "switched off, the warning is cleared");
    assert_eq!(before, after, "switched off, nothing is measured");
}

// Own (owner report 2026-11-22, BUGS #140): an agent waiting at its prompt that paints the same screen again is still;
// new text on the screen is a change.
#[test]
fn a_repaint_of_the_same_screen_is_no_change_new_text_is() {
    let mut w = world(Opts::default());
    let terminals = w.manager(ManagerOptions::default());
    terminals.start(T1, shell_spec()).unwrap();
    let pty = w.pty(0);
    pty.data("> ready");
    std::thread::sleep(Duration::from_millis(60));
    pty.data("\x1b[H> ready"); // the cursor home and the same text again
    pty.data("\x1b[?25l\x1b[?25h"); // the cursor hidden and shown
    assert!(terminals.still_ms(T1).unwrap() >= 50, "a repaint keeps it still");
    assert!(terminals.quiet_ms(T1).unwrap() < 50, "though it wrote");
    pty.data("\r\nthinking");
    assert!(terminals.still_ms(T1).unwrap() < 50);
    assert_eq!(terminals.still_ms(T2), None);
}

#[test]
fn a_row_padded_to_the_edge_or_a_rule_across_it_is_not_joined_to_the_next() {
    // BUGS #345: Codex fills its rows with spaces up to the edge and Claude Code draws its input box with rules across
    // the screen; the terminal records a wrap at the edge for both, but neither is text that went on.
    let (terminals, pty) = screen_of(40);
    pty.data(&format!("{}{}next\r\n", "answer", " ".repeat(34)));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap(), [line("answer", 1, false), line("next", 1, false)]);
    let (terminals, pty) = screen_of(40);
    pty.data(&format!("{}\u{276f} hi\r\n", "\u{2500}".repeat(40)));
    assert_eq!(terminals.logical_lines(T1, 200).unwrap(), [line(&"\u{2500}".repeat(40), 1, true), line("\u{276f} hi", 1, false)]);
}
