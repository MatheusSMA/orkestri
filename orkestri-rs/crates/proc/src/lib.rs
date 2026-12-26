//! Port of orkestri/core/process-helper.cs (direct Win32 calls, no helper process) and of the parts of
//! orkestri/core/process-provider.cjs that say what the helper answers.
//! Process trees of given roots only; the full process table is read for parent links and never returned.
//! The shell (root) is never stopped.
use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

const MAX_TREE: usize = 4096;
const MAX_DEPTH: usize = 64;
const MAX_ROOTS: usize = 256;

/// One process of a tree. `creation_time` is the FILETIME as a decimal string; `memory_bytes` the private bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Process { pub pid: u32, pub ppid: u32, pub creation_time: String, pub exe: String, pub memory_bytes: u64 }

impl Process {
    pub fn json(&self) -> Value {
        json!({ "pid": self.pid, "ppid": self.ppid, "creationTime": self.creation_time, "exe": self.exe, "memoryBytes": self.memory_bytes })
    }
}

/// `partial` holds the roots with an unreadable descendant: the caller must not act on those trees.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot { pub processes: Vec<Process>, pub partial: HashSet<u32> }

#[derive(Clone, Debug, PartialEq)]
pub struct Identity { pub pid: u32, pub creation_time: String, pub exe: String }

#[derive(Clone, Debug, PartialEq)]
pub struct Root { pub pid: u32, pub creation_time: String }

/// What the pty manager, the resume harvest and the core's memory limit ask. `Helper` is the system;
/// tests give stand-ins.
pub trait Provider: Send + Sync {
    fn snapshot(&self, roots: &[u32]) -> Result<Snapshot, String>;
    /// True only when identity and ancestry were re-checked on one handle and that process was stopped.
    fn terminate(&self, identity: &Identity, root: &Root) -> bool;
}

pub struct Helper;

/// The name process `pid` goes by, where the system keeps one apart from its file's (Linux): the link it was started by
/// (`claude`), or what a program running on `node` calls itself.
pub fn called(pid: u32) -> Option<String> {
    if cfg!(windows) { return None; }
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|name| name.trim_end().to_owned())
}

const fn pid_ok(pid: u32) -> bool { pid > 4 }
fn digits(value: &str) -> bool { (1..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit()) }

impl Provider for Helper {
    fn snapshot(&self, roots: &[u32]) -> Result<Snapshot, String> {
        if roots.is_empty() || roots.len() > MAX_ROOTS || !roots.iter().all(|&pid| pid_ok(pid)) { return Err("Invalid roots".into()); }
        let trees = trees(roots).ok_or("Process helper refused the snapshot")?;
        let mut snapshot = Snapshot::default();
        for (pid, partial, processes) in trees {
            if partial { snapshot.partial.insert(pid); }
            snapshot.processes.extend(processes);
        }
        Ok(snapshot)
    }

    fn terminate(&self, identity: &Identity, root: &Root) -> bool {
        if !pid_ok(identity.pid) || !digits(&identity.creation_time) || identity.exe.is_empty() || identity.exe.contains(['\r', '\n'])
            || !pid_ok(root.pid) || !digits(&root.creation_time) || identity.pid == root.pid { return false; }
        // An unparsable time is the helper's `failed` reply: not stopped.
        let (Ok(root_creation), Ok(creation)) = (root.creation_time.parse::<i64>(), identity.creation_time.parse::<i64>()) else { return false };
        stop(root.pid, root_creation, identity.pid, creation, &identity.exe).is_ok()
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    pub(super) use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
    pub(super) use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    pub(super) use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    pub(super) use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        PROCESS_VM_READ, QueryFullProcessImageNameW, TerminateProcess,
    };

    pub(super) struct Handle(pub(super) HANDLE);
    impl Drop for Handle { fn drop(&mut self) { unsafe { CloseHandle(self.0) }; } }
    pub(super) fn open(access: u32, pid: u32) -> Option<Handle> {
        let handle = unsafe { OpenProcess(access, 0, pid) };
        (!handle.is_null()).then_some(Handle(handle))
    }

    /// pid -> parent pid for every live process. Internal only, never returned.
    pub(super) fn parents() -> Option<HashMap<u32, u32>> {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE { return None; }
        let snapshot = Handle(snapshot);
        let mut parents = HashMap::new();
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
        }
        Some(parents)
    }

    pub(super) fn creation(process: &Handle) -> i64 {
        let (mut created, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetProcessTimes(process.0, &mut created, &mut exit, &mut kernel, &mut user) } == 0 { return -1; }
        ((created.dwHighDateTime as i64) << 32) | created.dwLowDateTime as i64
    }
    pub(super) fn image(process: &Handle) -> Option<String> {
        let mut name = vec![0u16; 32768];
        let mut size = name.len() as u32;
        (unsafe { QueryFullProcessImageNameW(process.0, 0, name.as_mut_ptr(), &mut size) } != 0).then(|| String::from_utf16_lossy(&name[..size as usize]))
    }
    pub(super) fn alive(process: &Handle) -> bool {
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(process.0, &mut code) != 0 && code == STILL_ACTIVE as u32 }
    }

    /// Identity and private bytes read through one handle. None when any part is unreadable.
    pub(super) fn read(pid: u32, ppid: u32) -> Option<(Process, i64)> {
        let process = open(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, pid)?;
        let created = creation(&process);
        let exe = image(&process)?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if created < 0 || !alive(&process) || unsafe { K32GetProcessMemoryInfo(process.0, &mut counters as *mut _ as *mut _, size) } == 0 { return None; }
        Some((Process { pid, ppid, creation_time: created.to_string(), exe, memory_bytes: counters.PrivateUsage as u64 }, created))
    }

    pub(super) fn same_image(a: &str, b: &str) -> bool { a.chars().flat_map(char::to_uppercase).eq(b.chars().flat_map(char::to_uppercase)) }

    /// The helper's `T` command. Stops pid only when, on one handle held for the whole check: creation time and image
    /// match, it is not the root, and its parent chain reaches the root with the root's own creation time. While the
    /// handle is open Windows cannot reuse the PID, so the checked process is the one terminated.
    /// Err is the helper's reason: refused, openFailed, mismatch, notDescendant, terminateFailed.
    pub fn stop(root_pid: u32, root_creation: i64, pid: u32, created: i64, exe: &str) -> Result<(), &'static str> {
        if pid == root_pid || pid <= 4 || pid == unsafe { GetCurrentProcessId() } { return Err("refused"); }
        let process = open(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, pid).ok_or("openFailed")?;
        let image = image(&process);
        if creation(&process) != created || !image.is_some_and(|image| same_image(&image, exe)) || !alive(&process) { return Err("mismatch"); }
        if !descends(pid, created, root_pid, root_creation) { return Err("notDescendant"); }
        if unsafe { TerminateProcess(process.0, 1) } == 0 { return Err("terminateFailed"); }
        Ok(())
    }

    pub(super) fn descends(mut pid: u32, mut created: i64, root_pid: u32, root_creation: i64) -> bool {
        let Some(parents) = parents() else { return false };
        for _ in 0..MAX_DEPTH {
            let Some(&parent) = parents.get(&pid) else { return false };
            if parent == pid || parent <= 4 { return false; }
            let Some(handle) = open(PROCESS_QUERY_LIMITED_INFORMATION, parent) else { return false };
            // The identity of a parent counts only while that parent runs, asked on the same handle: the system keeps the
            // object of an ended process, with its creation time, for as long as anything still holds it.
            let (parent_created, parent_alive) = (creation(&handle), alive(&handle));
            drop(handle);
            if !parent_alive || parent_created < 0 || parent_created > created { return false; } // reused parent PID
            if parent == root_pid { return parent_created == root_creation; }
            (pid, created) = (parent, parent_created);
        }
        false
    }

    pub(super) fn current_pid() -> u32 { unsafe { GetCurrentProcessId() } }
}

// Own (owner request 2026-11-27, BUGS #353): the same answers on Linux, read from /proc: a process' start time (clock
// ticks since boot, field 22 of /proc/<pid>/stat) stands for its creation time, /proc/<pid>/exe for its image and the
// anonymous resident memory for its private bytes. ponytail: no handle pins the PID between the checks and the kill as
// on Windows; the start time is checked right before it.
#[cfg(unix)]
mod os {
    use super::*;

    /// (parent pid, start time, state) of a live process.
    fn stat(pid: u32) -> Option<(u32, i64, char)> {
        let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let rest: Vec<&str> = s[s.rfind(')')? + 2..].split_whitespace().collect();
        Some((rest.get(1)?.parse().ok()?, rest.get(19)?.parse().ok()?, rest.first()?.chars().next()?))
    }

    fn image(pid: u32) -> Option<String> {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok().map(|p| p.display().to_string())
    }

    fn private_bytes(pid: u32) -> Option<u64> {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let kb = |key: &str| status.lines().find_map(|l| l.strip_prefix(key)).and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok());
        Some(kb("RssAnon:").or_else(|| kb("VmRSS:"))? * 1024)
    }

    pub(super) fn parents() -> Option<HashMap<u32, u32>> {
        let mut parents = HashMap::new();
        for entry in std::fs::read_dir("/proc").ok()?.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            if let Some((ppid, _, _)) = stat(pid) { parents.insert(pid, ppid); }
        }
        Some(parents)
    }

    pub(super) fn read(pid: u32, ppid: u32) -> Option<(Process, i64)> {
        let (_, start, state) = stat(pid)?;
        if state == 'Z' { return None; }
        let exe = image(pid)?;
        Some((Process { pid, ppid, creation_time: start.to_string(), exe, memory_bytes: private_bytes(pid)? }, start))
    }

    pub(super) fn current_pid() -> u32 { std::process::id() }

    pub fn stop(root_pid: u32, root_creation: i64, pid: u32, created: i64, exe: &str) -> Result<(), &'static str> {
        if pid == root_pid || pid <= 4 || pid == current_pid() { return Err("refused"); }
        let (_, start, state) = stat(pid).ok_or("openFailed")?;
        if start != created || image(pid).as_deref() != Some(exe) || state == 'Z' { return Err("mismatch"); }
        if !descends(pid, created, root_pid, root_creation) { return Err("notDescendant"); }
        if stat(pid).map(|s| s.1) != Some(created) { return Err("mismatch"); }
        if unsafe { libc::kill(pid as i32, libc::SIGKILL) } != 0 { return Err("terminateFailed"); }
        Ok(())
    }

    fn descends(mut pid: u32, mut created: i64, root_pid: u32, root_creation: i64) -> bool {
        let Some(parents) = parents() else { return false };
        for _ in 0..MAX_DEPTH {
            let Some(&parent) = parents.get(&pid) else { return false };
            if parent == pid || parent <= 1 { return false; }
            let Some((_, parent_created, state)) = stat(parent) else { return false };
            if state == 'Z' || parent_created > created { return false; }
            if parent == root_pid { return parent_created == root_creation; }
            (pid, created) = (parent, parent_created);
        }
        false
    }
}

pub use os::stop;
use os::{parents, read};

/// The helper's `S` command: per root, (root pid, partial, processes breadth first). None when the process table cannot be read.
pub fn trees(roots: &[u32]) -> Option<Vec<(u32, bool, Vec<Process>)>> {
    let parents = parents()?;
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&pid, &ppid) in &parents { children.entry(ppid).or_default().push(pid); }
    let root_set: HashSet<u32> = roots.iter().copied().collect();
    Some(roots.iter().map(|&root_pid| {
        let mut tree: Vec<(Process, i64)> = Vec::new();
        let mut partial = false;
        if let Some(root) = parents.get(&root_pid).and_then(|&ppid| read(root_pid, ppid)) {
            let mut seen = HashSet::from([root_pid]);
            tree.push(root);
            let mut next = 0;
            'walk: while next < tree.len() { // tree doubles as the breadth-first queue
                let (parent, parent_created) = (tree[next].0.pid, tree[next].1);
                next += 1;
                for &kid in children.get(&parent).map(Vec::as_slice).unwrap_or(&[]) {
                    if kid == parent || seen.contains(&kid) || root_set.contains(&kid) { continue; }
                    let Some(child) = read(kid, parent) else { partial = true; continue }; // unreadable: the caller must not act on this tree
                    if child.1 < parent_created { continue; } // older than its recorded parent: reused parent PID
                    if tree.len() >= MAX_TREE { partial = true; break 'walk; }
                    seen.insert(kid);
                    tree.push(child);
                }
            }
        }
        (root_pid, partial, tree.into_iter().map(|(process, _)| process).collect())
    }).collect())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use super::os::*;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    fn alive_pid(pid: u32) -> bool { open(PROCESS_QUERY_LIMITED_INFORMATION, pid).is_some_and(|h| alive(&h)) }
    fn until(mut f: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end { if f() { return true; } std::thread::sleep(Duration::from_millis(100)); }
        false
    }
    // A parent of this test with one child (ping) that lives `seconds`.
    fn family(seconds: u32) -> Child {
        Command::new("cmd.exe").args(["/c", "ping", "-n", &seconds.to_string(), "127.0.0.1"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
    }
    fn ping_of(parent: u32) -> Process {
        let mut found = None;
        assert!(until(|| { found = Helper.snapshot(&[parent]).unwrap().processes.into_iter().find(|p| p.exe.to_lowercase().ends_with("ping.exe")); found.is_some() }));
        found.unwrap()
    }
    // Ends a process this test started, by its own identity.
    fn end_own(process: &Process) {
        if let Some(h) = open(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, process.pid) && creation(&h).to_string() == process.creation_time {
            unsafe { TerminateProcess(h.0, 1) };
        }
    }
    fn ids(root: &Process, child: &Process) -> (Root, Identity) {
        (Root { pid: root.pid, creation_time: root.creation_time.clone() }, Identity { pid: child.pid, creation_time: child.creation_time.clone(), exe: child.exe.clone() })
    }

    #[test]
    fn snapshot_lists_the_tree_of_a_root_and_nothing_else() {
        let mut parent = family(6);
        let child = ping_of(parent.id());
        let facts = Helper.snapshot(&[parent.id()]).unwrap();
        assert!(facts.partial.is_empty());
        let root = facts.processes.iter().find(|p| p.pid == parent.id()).unwrap();
        assert!(root.exe.to_lowercase().ends_with("cmd.exe") && root.memory_bytes > 0 && digits(&root.creation_time));
        assert!(child.ppid == parent.id() && child.creation_time.parse::<i64>().unwrap() >= root.creation_time.parse::<i64>().unwrap());
        assert!(facts.processes.iter().all(|p| p.pid == parent.id() || p.ppid != 0), "only the requested tree");
        assert_eq!(facts.processes[0].json()["creationTime"], json!(root.creation_time));
        end_own(&child);
        parent.kill().ok();
        parent.wait().ok();
    }

    // process-provider.test.cjs: what is refused before the system is asked.
    #[test]
    fn invalid_roots_and_identities_are_refused_locally() {
        for roots in [vec![], vec![4], vec![1200; 257]] { assert_eq!(Helper.snapshot(&roots), Err("Invalid roots".to_string())); }
        let identity = Identity { pid: 1201, creation_time: "133000000000000001".into(), exe: "C:\\Program Files\\x y\\tool.exe".into() };
        let root = Root { pid: 1200, creation_time: "133000000000000000".into() };
        assert!(!Helper.terminate(&Identity { pid: 1200, ..identity.clone() }, &root), "root is refused locally");
        assert!(!Helper.terminate(&Identity { exe: "a\nT p9 1 2 3 4 x".into(), ..identity.clone() }, &Root { pid: 1200, creation_time: "1".into() }), "no line injection");
        assert!(!Helper.terminate(&Identity { creation_time: "12a".into(), ..identity.clone() }, &root));
        assert_eq!(stop(1200, 1, 1200, 1, "x"), Err("refused"));
        assert_eq!(stop(1200, 1, 4, 1, "x"), Err("refused"));
        assert_eq!(stop(1200, 1, std::process::id(), 1, "x"), Err("refused"));
    }

    // manager.test.cjs: the helper refuses the child of a parent that has ended while its object is still held,
    // and ends the child of a running parent. Every process here is this test's own.
    #[test]
    fn refuses_the_child_of_an_ended_parent_whose_object_is_held_and_ends_the_child_of_a_running_one() {
        let (mut running, mut ended) = (family(16), family(16));
        let running_root = Helper.snapshot(&[running.id()]).unwrap().processes.into_iter().find(|p| p.pid == running.id()).unwrap();
        let ended_root = Helper.snapshot(&[ended.id()]).unwrap().processes.into_iter().find(|p| p.pid == ended.id()).unwrap();
        let (running_child, ended_child) = (ping_of(running.id()), ping_of(ended.id()));
        // `ended` keeps its handle: the parent's object is held after it ends.
        ended.kill().unwrap();
        ended.wait().unwrap();
        assert!(!alive_pid(ended.id()), "the parent has ended");
        assert!(alive_pid(ended_child.pid), "its child still runs");
        let (root, child) = ids(&ended_root, &ended_child);
        assert!(!Helper.terminate(&child, &root));
        assert_eq!(stop(root.pid, root.creation_time.parse().unwrap(), child.pid, child.creation_time.parse().unwrap(), &child.exe), Err("notDescendant"));
        assert!(alive_pid(ended_child.pid), "left running");
        let (root, child) = ids(&running_root, &running_child);
        let wrong = Root { creation_time: (root.creation_time.parse::<i64>().unwrap() + 1).to_string(), ..root.clone() };
        assert!(!Helper.terminate(&child, &wrong));
        assert!(!Helper.terminate(&Identity { exe: "C:\\other.exe".into(), ..child.clone() }, &root), "another image");
        assert!(alive_pid(running_child.pid));
        assert!(Helper.terminate(&child, &root));
        assert!(until(|| !alive_pid(running_child.pid)));
        assert!(alive_pid(running.id()), "the parent itself is never ended by this");
        end_own(&ended_child);
        running.kill().ok();
        running.wait().ok();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    /// BUGS #660: as Claude Code's installer leaves it: `claude`, a link to a file named by the version.
    #[test]
    fn a_program_started_by_a_link_goes_by_the_links_name() {
        let dir = std::env::temp_dir().join(format!("ork-called-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(std::fs::canonicalize("/bin/sleep").unwrap(), dir.join("2.1.358")).unwrap();
        std::os::unix::fs::symlink(dir.join("2.1.358"), dir.join("claude")).unwrap();
        let mut child = std::process::Command::new(dir.join("claude")).arg("5").spawn().unwrap();
        let (exe, name) = (super::read(child.id(), 1).unwrap().0.exe, super::called(child.id()));
        let _ = (child.kill(), child.wait(), std::fs::remove_dir_all(&dir));
        assert!(exe.ends_with("/2.1.358"), "{exe}");
        assert_eq!(name.as_deref(), Some("claude"));
    }
}
