//! Own reader and writer of the data root: atomic file replacement, the versioned envelopes of the
//! current data, read-only on anything unreadable, and one running instance per root.
use crate::{js_absolute, owned_path, pretty, record, Result, StoreError};
use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(test)]
thread_local! {
    /// Test-only fault of `write_atomic`: "rename", "flush" or "partial".
    pub(crate) static FAULT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

#[cfg(test)]
fn interrupted() -> StoreError {
    StoreError::new("Error", "", Some("power lost".into()))
}

/// The file is replaced only by a rename of a fully written and flushed temporary file, so a
/// failure at any step leaves the last committed bytes.
pub fn write_atomic(file: &Path, text: &[u8]) -> Result<()> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = file.with_file_name(format!(".{name}.{}.tmp", crate::uuid()));
    let result = (|| -> Result<()> {
        {
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
            #[cfg(test)]
            if FAULT.get() == "partial" {
                f.write_all(&text[..12.min(text.len())])?;
                return Err(interrupted());
            }
            f.write_all(text)?;
            #[cfg(test)]
            if FAULT.get() == "flush" {
                return Err(interrupted());
            }
            f.sync_all()?;
        }
        #[cfg(test)]
        if FAULT.get() == "rename" {
            return Err(interrupted());
        }
        std::fs::rename(&temporary, file)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&temporary);
    result
}

/// One JSON document under the data root. `kind` None is the bare document (manifest); otherwise
/// the fields live under `payload` and `type` must match. Every call starts from the bytes on disk:
/// nothing is cached, so no later write can build on a write that failed. The file is checked as an
/// owned path before every read and every write.
#[derive(Clone, Debug)]
pub struct Envelope {
    pub root: PathBuf,
    pub name: String,
    pub kind: Option<&'static str>,
    pub version: u32,
}

pub fn envelope(root: &Path, name: &str, kind: Option<&'static str>, version: u32) -> Envelope {
    Envelope { root: root.to_path_buf(), name: name.into(), kind, version }
}

enum Loaded {
    Missing,
    Doc(Map<String, Value>),
    ReadOnly(&'static str),
}

impl Envelope {

    fn load(&self) -> Result<Loaded> {
        let bytes = match std::fs::read(owned_path(&self.root, &[&self.name])?) {
            Ok(b) => b,
            Err(e) if crate::is_enoent(&e) => return Ok(Loaded::Missing),
            Err(e) => return Err(e.into()),
        };
        let Ok(Value::Object(doc)) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else {
            return Ok(Loaded::ReadOnly("corrupt"));
        };
        let known = doc.get("schemaVersion").and_then(Value::as_f64) == Some(self.version as f64)
            && self.kind.is_none_or(|k| doc.get("type").and_then(Value::as_str) == Some(k) && record(doc.get("payload")));
        Ok(if known { Loaded::Doc(doc) } else { Loaded::ReadOnly("unsupported") })
    }

    fn fields(&self, doc: Option<&Map<String, Value>>) -> Map<String, Value> {
        match (doc, self.kind) {
            (None, _) => Map::new(),
            (Some(d), None) => d.clone(),
            (Some(d), Some(_)) => d["payload"].as_object().cloned().unwrap_or_default(),
        }
    }

    /// The read-only reason ("corrupt" or "unsupported"), or None.
    pub fn state(&self) -> Result<Option<&'static str>> {
        Ok(match self.load()? {
            Loaded::ReadOnly(r) => Some(r),
            _ => None,
        })
    }

    pub fn get(&self) -> Result<Map<String, Value>> {
        Ok(match self.load()? {
            Loaded::Doc(d) => self.fields(Some(&d)),
            _ => Map::new(),
        })
    }

    fn writable(&self, patch: &Value) -> Result<Option<Map<String, Value>>> {
        if !patch.is_object() {
            return Err(StoreError::store("invalid-patch", None));
        }
        match self.load()? {
            Loaded::ReadOnly(r) => Err(StoreError::store("read-only", Some(r.to_string()))),
            Loaded::Doc(d) => Ok(Some(d)),
            Loaded::Missing => Ok(None),
        }
    }

    fn write(&self, next: Map<String, Value>) -> Result<Map<String, Value>> {
        let next = Value::Object(next);
        write_atomic(&owned_path(&self.root, &[&self.name])?, format!("{}\n", pretty(&next)).as_bytes())?;
        Ok(self.fields(next.as_object()))
    }

    /// Shallow merge of the given fields; every other field, known or not, is written back as it was.
    pub fn set(&self, patch: Value) -> Result<Map<String, Value>> {
        let document = self.writable(&patch)?;
        let Value::Object(patch) = patch else { unreachable!() };
        let mut next = document.unwrap_or_else(|| match self.kind {
            None => Map::new(),
            Some(k) => json!({ "type": k, "payload": {} }).as_object().unwrap().clone(),
        });
        match self.kind {
            None => {
                next.extend(patch);
                next.insert("schemaVersion".into(), self.version.into());
            }
            Some(_) => {
                next.insert("schemaVersion".into(), self.version.into());
                let mut payload = next.get("payload").and_then(Value::as_object).cloned().unwrap_or_default();
                payload.extend(patch);
                next.insert("payload".into(), Value::Object(payload));
            }
        }
        self.write(next)
    }

    /// The whole content at once: a field `content` does not hold is gone from the file. What stands
    /// beside the content in the file (a field of another version of the app) is written back as it was.
    pub fn replace(&self, content: Value) -> Result<Map<String, Value>> {
        let document = self.writable(&content)?;
        let Value::Object(content) = content else { unreachable!() };
        let next = match self.kind {
            None => {
                let mut next = content;
                next.insert("schemaVersion".into(), self.version.into());
                next
            }
            Some(k) => {
                let mut next = document.unwrap_or_else(|| json!({ "type": k }).as_object().unwrap().clone());
                next.insert("schemaVersion".into(), self.version.into());
                next.insert("payload".into(), Value::Object(content));
                next
            }
        };
        self.write(next)
    }
}

// ---- process identity ----


#[cfg(windows)]
fn filetime_ms(t: windows_sys::Win32::Foundation::FILETIME) -> i64 {
    let ticks = ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64;
    ticks / 10_000 - 11_644_473_600_000
}

/// Creation time of a running process in epoch milliseconds, or None when it cannot be read.
#[cfg(windows)]
pub fn os_started_at(pid: u32) -> Option<i64> {
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let ok = GetProcessTimes(h, &mut t[0], &mut t[1], &mut t[2], &mut t[3]) != 0;
        CloseHandle(h);
        ok.then(|| filetime_ms(t[0]))
    }
}

/// This process's own start time, the `startedAt` it writes into a lock.
pub fn own_started_at() -> i64 {
    os_started_at(std::process::id()).unwrap_or(0)
}

/// `process.kill(pid, 0)` failing with ESRCH: no such process, or one that has exited.
#[cfg(windows)]
fn proven_dead(pid: u32) -> bool {
    use windows_sys::Win32::{Foundation::*, System::Threading::*};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return GetLastError() == ERROR_INVALID_PARAMETER;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code != STILL_ACTIVE as u32
    }
}

// Own (owner request 2026-11-27, BUGS #353): Linux: a process' start from /proc (its start time in clock ticks after
// boot, plus the boot time of /proc/stat), dead when /proc has no such process or only its zombie.
#[cfg(unix)]
pub fn os_started_at(pid: u32) -> Option<i64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let ticks: i64 = stat[stat.rfind(')')? + 2..].split_whitespace().nth(19)?.parse().ok()?;
    let boot: i64 = std::fs::read_to_string("/proc/stat").ok()?.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok()?;
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as i64;
    Some(boot * 1000 + ticks * 1000 / hz)
}

#[cfg(unix)]
fn proven_dead(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(stat) => stat.rfind(')').and_then(|at| stat[at + 2..].chars().next()) == Some('Z'),
    }
}

// ---- lock ----

pub const LOCK: &str = ".orkestri.lock";
pub const TAKEOVER: &str = ".orkestri.lock.takeover";
const SAME_PROCESS_MS: f64 = 5000.0; // own start time may come from another clock than the holder's

/// Who takes a lock: pid, its start time, and how the start time of a holder is read.
pub struct LockAs<'a> {
    pub pid: u32,
    pub started_at: i64,
    pub started_at_of: &'a dyn Fn(u32) -> Option<i64>,
}

impl LockAs<'static> {
    pub fn me() -> Self {
        LockAs { pid: std::process::id(), started_at: own_started_at(), started_at_of: &os_started_at }
    }
}

/// A lock is held while the process that wrote it, identified by pid and creation time, is alive.
/// Anything that cannot be proven stale counts as held.
pub fn held(text: &str, started_at_of: &dyn Fn(u32) -> Option<i64>) -> bool {
    let Ok(holder) = serde_json::from_str::<Value>(text) else { return true };
    let pid = holder.get("pid").and_then(Value::as_f64).filter(|p| p.fract() == 0.0 && *p > 0.0 && *p <= 9007199254740991.0);
    let (Some(pid), Some(started_at)) = (pid, holder.get("startedAt").and_then(Value::as_f64)) else { return true };
    let Ok(pid) = u32::try_from(pid as u64) else { return true };
    if proven_dead(pid) {
        return false;
    }
    // another start time: the pid was reused
    started_at_of(pid).is_none_or(|actual| (actual as f64 - started_at).abs() <= SAME_PROCESS_MS)
}

fn text_of(file: &Path) -> Result<Option<String>> {
    match std::fs::read(file) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(e) if crate::is_enoent(&e) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// A taken lock. `release` (or drop) removes the file only while it still holds this acquisition's text.
#[derive(Debug)]
pub struct Lock {
    root: PathBuf,
    name: String,
    mine: String,
    released: bool,
}

impl Lock {
    pub fn release(&mut self) {
        if std::mem::replace(&mut self.released, true) {
            return;
        }
        if let Ok(file) = owned_path(&self.root, &[&self.name])
            && std::fs::read_to_string(&file).is_ok_and(|t| t == self.mine) {
                let _ = std::fs::remove_file(file);
            }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        self.release();
    }
}

/// The lock text carries a nonce, so it names this one acquisition and not just this process.
/// `name` is the lock file: LOCK for the data root, another one for the home lock.
pub fn acquire_lock(root: &Path, name: &str, who: &LockAs) -> Result<Lock> {
    let file = owned_path(root, &[name])?;
    let marker = owned_path(root, &[&format!("{name}.takeover")])?;
    let mine = serde_json::to_string(&json!({ "pid": who.pid, "startedAt": who.started_at, "nonce": crate::uuid() })).unwrap();
    let create = |target: &Path| -> Result<bool> {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(target) {
            Ok(mut f) => {
                f.write_all(mine.as_bytes())?;
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e.into()),
        }
    };
    let refuse = |at: &Path| StoreError::store("locked", Some(at.display().to_string()));
    if !create(&file)? {
        match text_of(&file)? {
            None => {
                // released in between
                if !create(&file)? {
                    return Err(refuse(&file));
                }
            }
            Some(seen) => {
                if held(&seen, who.started_at_of) {
                    return Err(refuse(&file));
                }
                // Judging took time, so the lock is replaced only by whoever holds the takeover marker,
                // and only if it is still the lock that was judged. A marker left by a crash refuses
                // every takeover until it is removed by hand.
                if !create(&marker)? {
                    return Err(refuse(&marker));
                }
                let taken = (|| -> Result<()> {
                    if text_of(&file)?.as_deref() != Some(seen.as_str()) {
                        return Err(refuse(&file));
                    }
                    std::fs::remove_file(&file)?;
                    if !create(&file)? {
                        return Err(refuse(&file));
                    }
                    Ok(())
                })();
                let _ = std::fs::remove_file(&marker);
                taken?;
            }
        }
    }
    Ok(Lock { root: root.to_path_buf(), name: name.into(), mine, released: false })
}

// ---- root ----

/// A data root opened by this process. `preference_defaults` are the app's own defaults: merged on
/// read and never written, because the persisted preferences are sparse.
#[derive(Debug)]
pub struct Root {
    pub root: PathBuf,
    pub lock: Lock,
    pub manifest: Envelope,
    pub app_state: Envelope,
    /// The groups and folders of the sidebar: type sidebarLayout, schema version 2.
    pub sidebar_layout: Envelope,
    /// The persisted (sparse) preferences; `preferences_get`/`preferences_set` merge the defaults.
    pub preferences: Envelope,
    pub preference_defaults: Map<String, Value>,
}

pub fn open_root(root: &str, preference_defaults: Map<String, Value>) -> Result<Root> {
    if !js_absolute(root) {
        return Err(StoreError::store("absolute-root-required", None));
    }
    let root = Path::new(root);
    std::fs::create_dir_all(owned_path(root, &[])?)?;
    let lock = acquire_lock(root, LOCK, &LockAs::me())?;
    let root = crate::resolve(root)?;
    Ok(Root {
        lock,
        manifest: envelope(&root, "manifest.json", None, 1),
        app_state: envelope(&root, "app-state.json", Some("appState"), 1),
        sidebar_layout: envelope(&root, "sidebar-layout.json", Some("sidebarLayout"), 2),
        preferences: envelope(&root, "preferences.json", Some("preferences"), 1),
        preference_defaults,
        root,
    })
}

impl Root {
    pub fn release(&mut self) {
        self.lock.release();
    }
    pub fn preferences_get(&self) -> Result<Map<String, Value>> {
        let mut all = self.preference_defaults.clone();
        all.extend(self.preferences.get()?);
        crate::preference_defaults::name_plain(&mut all);
        Ok(all)
    }
    pub fn preferences_set(&self, patch: Value) -> Result<Map<String, Value>> {
        let mut all = self.preference_defaults.clone();
        all.extend(self.preferences.set(patch)?);
        crate::preference_defaults::name_plain(&mut all);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }
    fn seed(root: &Path, name: &str, value: &Value) {
        let text = match value {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        std::fs::write(root.join(name), text).unwrap();
    }
    fn open(root: &Path) -> Result<Root> {
        open_root(root.to_str().unwrap(), Map::new())
    }
    fn defaults() -> Map<String, Value> {
        obj(json!({ "copyOnSelect": false, "autosaveIntervalSeconds": 30 }))
    }
    fn code<T: std::fmt::Debug>(r: Result<T>) -> (&'static str, String) {
        let e = r.unwrap_err();
        (e.name, e.code)
    }
    fn locked() -> (&'static str, String) {
        ("StoreError", "locked".into())
    }
    fn linked() -> (&'static str, String) {
        ("OwnedPathError", crate::owned_path::LINKED.into())
    }

    #[test]
    fn setting_one_preference_keeps_unmodified_and_unknown_keys_and_never_writes_defaults() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        seed(root, "preferences.json", &json!({ "schemaVersion": 1, "type": "preferences", "writtenBy": "earlier build",
            "payload": { "agentUsageEnabled": true, "futureOption": { "level": 3 } } }));
        let mut first = open_root(root.to_str().unwrap(), defaults()).unwrap();
        first.preferences.set(json!({ "copyOnSelect": true })).unwrap();
        assert_eq!(json(root.join("preferences.json")), json!({ "schemaVersion": 1, "type": "preferences", "writtenBy": "earlier build",
            "payload": { "agentUsageEnabled": true, "futureOption": { "level": 3 }, "copyOnSelect": true } }));
        let merged = json!({ "copyOnSelect": true, "autosaveIntervalSeconds": 30, "agentUsageEnabled": true, "futureOption": { "level": 3 } });
        assert_eq!(Value::Object(first.preferences_get().unwrap()), merged);
        first.release();
        let second = open_root(root.to_str().unwrap(), defaults()).unwrap();
        assert_eq!(Value::Object(second.preferences_get().unwrap()), merged);
        assert_eq!(Value::Object(second.preferences.get().unwrap()), json!({ "agentUsageEnabled": true, "futureOption": { "level": 3 }, "copyOnSelect": true }));
    }

    #[test]
    fn a_new_root_gets_the_observed_envelopes_payload_for_preferences_and_app_state_none_for_the_manifest() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let store = open_root(root.to_str().unwrap(), defaults()).unwrap();
        store.preferences.set(json!({ "resumeSessionsOnRelaunch": true })).unwrap();
        store.app_state.set(json!({ "hasCompletedOnboarding": true })).unwrap();
        store.manifest.set(json!({ "workspaces": [{ "id": "w1", "name": "Principal", "path": "workspaces/w1" }] })).unwrap();
        // Byte-for-byte: key order and the layout of JSON.stringify(_, null, 2) plus a newline.
        assert_eq!(read(root.join("preferences.json")), "{\n  \"type\": \"preferences\",\n  \"payload\": {\n    \"resumeSessionsOnRelaunch\": true\n  },\n  \"schemaVersion\": 1\n}\n");
        assert_eq!(json(root.join("app-state.json")), json!({ "type": "appState", "payload": { "hasCompletedOnboarding": true }, "schemaVersion": 1 }));
        assert_eq!(read(root.join("manifest.json")), format!("{}\n", pretty(&json!({ "workspaces": [{ "id": "w1", "name": "Principal", "path": "workspaces/w1" }], "schemaVersion": 1 }))));
        store.manifest.set(json!({ "appVersion": "0.1.0" })).unwrap();
        let got = Value::Object(store.manifest.get().unwrap());
        assert_eq!(got, json!({ "workspaces": [{ "id": "w1", "name": "Principal", "path": "workspaces/w1" }], "schemaVersion": 1, "appVersion": "0.1.0" }));
        assert_eq!(got.as_object().unwrap().keys().collect::<Vec<_>>(), ["workspaces", "schemaVersion", "appVersion"]);
    }

    #[test]
    fn a_write_interrupted_at_any_step_leaves_the_last_committed_bytes_and_state() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let file = root.join("preferences.json");
        seed(root, "preferences.json", &json!({ "schemaVersion": 1, "type": "preferences", "payload": { "appLanguage": "en" } }));
        let committed = std::fs::read(&file).unwrap();
        for step in ["rename", "flush", "partial"] {
            let mut store = open(root).unwrap();
            FAULT.set(step);
            let e = store.preferences.set(json!({ "appLanguage": "pt-BR" })).unwrap_err();
            FAULT.set("");
            assert_eq!(e.detail.as_deref(), Some("power lost"), "{step}");
            assert_eq!(std::fs::read(&file).unwrap(), committed, "{step}");
            assert_eq!(Value::Object(store.preferences_get().unwrap()), json!({ "appLanguage": "en" }), "{step}");
            assert_eq!(names(root), [".orkestri.lock", "preferences.json"], "{step}");
            store.release();
        }
        // What a killed process leaves behind: a half-written temporary file next to the committed one.
        std::fs::write(root.join(".preferences.json.dead.tmp"), r#"{"schemaVersion":1,"type":"prefer"#).unwrap();
        let store = open(root).unwrap();
        assert_eq!(Value::Object(store.preferences_get().unwrap()), json!({ "appLanguage": "en" }));
        // The next write builds on the committed state, not on the write that failed.
        assert_eq!(Value::Object(store.preferences.set(json!({ "copyOnSelect": true })).unwrap()), json!({ "appLanguage": "en", "copyOnSelect": true }));
        assert_eq!(json(&file)["payload"], json!({ "appLanguage": "en", "copyOnSelect": true }));
    }

    #[test]
    fn an_unreadable_or_unsupported_file_makes_only_that_store_read_only_and_is_never_overwritten() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let cases = [
            ("corrupt", r#"{"schemaVersion":1,"type":"preferences","payload":{"appLang"#.to_string()),
            ("unsupported", json!({ "schemaVersion": 2, "type": "preferences", "payload": { "appLanguage": "en" } }).to_string()),
        ];
        for (reason, bytes) in cases {
            std::fs::write(root.join("preferences.json"), &bytes).unwrap();
            let mut store = open_root(root.to_str().unwrap(), defaults()).unwrap();
            assert_eq!(store.preferences.state().unwrap(), Some(reason));
            assert_eq!(code(store.preferences.set(json!({ "appLanguage": "pt-BR" }))), ("StoreError", "read-only".into()));
            assert_eq!(read(root.join("preferences.json")), bytes);
            assert_eq!(store.app_state.state().unwrap(), None);
            assert_eq!(Value::Object(store.app_state.set(json!({ "cleanShutdown": false })).unwrap()), json!({ "cleanShutdown": false }));
            store.release();
        }
        seed(root, "preferences.json", &json!({ "schemaVersion": 1, "type": "appState", "payload": {} }));
        let store = open(root).unwrap();
        assert_eq!(store.preferences.state().unwrap(), Some("unsupported"));
    }

    // A separate process that opens the root and keeps it until killed: this test binary run again
    // on the `holder` test with ORK_HOLDER_ROOT set.
    // Straight to the pipe: libtest captures print! output.
    fn say(line: &str) {
        let mut out = std::io::stdout();
        writeln!(out, "{line}").unwrap();
        out.flush().unwrap();
    }
    #[test]
    fn holder() {
        let Ok(root) = std::env::var("ORK_HOLDER_ROOT") else { return };
        match open(Path::new(&root)) {
            Ok(r) => {
                say("held");
                let mut line = String::new();
                let _ = std::io::stdin().read_line(&mut line);
                std::mem::forget(r);
            }
            Err(e) => say(&e.code),
        }
    }
    fn spawn_holder(root: &Path) -> (std::process::Child, String) {
        use std::io::BufRead;
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "envelope::tests::holder", "--nocapture", "--test-threads=1"])
            .env("ORK_HOLDER_ROOT", root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null()) // its "ok" line hits the closed pipe after the answer is read
            .spawn()
            .unwrap();
        let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let answer = lines.find_map(|l| ["held", "locked"].into_iter().find(|a| l.as_ref().is_ok_and(|l| l.ends_with(a)))).unwrap_or_default().to_string();
        (child, answer)
    }
    fn lock_json(root: &Path) -> Value {
        json(root.join(LOCK))
    }

    #[test]
    fn a_second_instance_on_the_same_root_is_refused_while_the_first_one_lives() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let (mut first, answer) = spawn_holder(root);
        assert_eq!(answer, "held");
        assert_eq!(code(open(root)), locked());
        let (mut second, answer) = spawn_holder(root);
        assert_eq!(answer, "locked");
        let _ = second.kill();
        assert_eq!(lock_json(root)["pid"], json!(first.id()));
        let _ = first.kill();
        let _ = first.wait();
    }

    #[test]
    fn a_lock_left_by_a_dead_process_or_by_a_pid_now_used_by_another_process_is_taken_over() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let (mut first, answer) = spawn_holder(root);
        assert_eq!(answer, "held");
        first.kill().unwrap();
        first.wait().unwrap();
        let mut after_crash = open(root).unwrap();
        assert_eq!(lock_json(root)["pid"], json!(std::process::id()));
        after_crash.release();
        assert!(!root.join(LOCK).exists());
        // This test process is alive, but it did not start a minute before it actually did.
        std::fs::write(root.join(LOCK), json!({ "pid": std::process::id(), "startedAt": own_started_at() - 60000 }).to_string()).unwrap();
        let _after_reuse = open(root).unwrap();
        assert_eq!(lock_json(root)["startedAt"], json!(own_started_at()));
    }

    const OS_TIME: i64 = 1_000_000_000;
    fn stale_lock() -> String {
        json!({ "pid": std::process::id(), "startedAt": 1 }).to_string() // live pid, another start time
    }
    fn lock_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(LOCK)).unwrap_or_else(|_| "ENOENT".into())
    }

    #[test]
    fn two_instances_taking_over_the_same_stale_lock_leave_exactly_one_holder() {
        // Baseline: alone, an instance does take that stale lock over.
        let alone = Tmp::new("ork-store-");
        std::fs::write(alone.path().join(LOCK), stale_lock()).unwrap();
        let os = |_| Some(OS_TIME);
        let mut single = acquire_lock(alone.path(), LOCK, &LockAs { pid: 2222, started_at: 2, started_at_of: &os }).unwrap();
        assert_eq!(json(alone.path().join(LOCK))["pid"], 2222);
        single.release();

        // B reads the stale lock; while B is still asking for the holder's start time, A acquires.
        let t = Tmp::new("ork-store-");
        let root = t.path();
        std::fs::write(root.join(LOCK), stale_lock()).unwrap();
        let a: std::cell::RefCell<Option<(Lock, String)>> = Default::default();
        let during = |_| {
            if a.borrow().is_none() {
                let lock = acquire_lock(root, LOCK, &LockAs { pid: 1111, started_at: 1, started_at_of: &os }).unwrap();
                *a.borrow_mut() = Some((lock, lock_text(root)));
            }
            Some(OS_TIME)
        };
        assert_eq!(code(acquire_lock(root, LOCK, &LockAs { pid: 2222, started_at: 2, started_at_of: &during })), locked());
        let (mut lock_a, after_a) = a.into_inner().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&after_a).unwrap()["pid"], 1111);
        assert_eq!(lock_text(root), after_a);
        assert!(!root.join(TAKEOVER).exists());
        lock_a.release();
        assert_eq!(lock_text(root), "ENOENT");
    }

    #[test]
    fn a_takeover_marker_left_behind_refuses_every_takeover_and_nothing_is_replaced() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        std::fs::write(root.join(LOCK), stale_lock()).unwrap();
        std::fs::write(root.join(TAKEOVER), "left by a crash").unwrap();
        let os = |_| Some(OS_TIME);
        let attempt = || acquire_lock(root, LOCK, &LockAs { pid: 2222, started_at: 2, started_at_of: &os });
        assert_eq!(code(attempt()), locked());
        assert_eq!(lock_text(root), stale_lock());
        assert_eq!(read(root.join(TAKEOVER)), "left by a crash");
        // Baseline: the marker is what refused it. Once removed by hand the same call takes over.
        std::fs::remove_file(root.join(TAKEOVER)).unwrap();
        let mut release = attempt().unwrap();
        assert_eq!(json(root.join(LOCK))["pid"], 2222);
        release.release();
    }

    #[test]
    fn releasing_an_old_handle_again_does_not_delete_a_later_lock_of_the_same_process() {
        let t = Tmp::new("ork-store-");
        let root = t.path();
        let same_of = |_| Some(42);
        let same = LockAs { pid: std::process::id(), started_at: 42, started_at_of: &same_of };
        let mut first = acquire_lock(root, LOCK, &same).unwrap();
        let first_text = lock_text(root);
        first.release();
        assert_eq!(lock_text(root), "ENOENT"); // baseline: a release does remove its own lock
        let mut second = acquire_lock(root, LOCK, &same).unwrap();
        let second_text = lock_text(root);
        assert_ne!(second_text, first_text); // same process and start time, another acquisition
        first.release(); // e.g. two quit hooks
        assert_eq!(lock_text(root), second_text);
        let four = |_| Some(4);
        assert_eq!(code(acquire_lock(root, LOCK, &LockAs { pid: 4444, started_at: 4, started_at_of: &four })), locked());
        second.release();
        second.release();
        assert_eq!(lock_text(root), "ENOENT");
    }

    #[test]
    fn a_data_root_that_is_a_junction_is_not_opened_and_nothing_is_created_behind_it() {
        let t = Tmp::new("ork-store-");
        let (elsewhere, root) = (t.path().join("elsewhere"), t.path().join("root"));
        std::fs::create_dir(&elsewhere).unwrap();
        junction(&elsewhere, &root);
        assert_eq!(code(open(&root)), linked());
        assert_eq!(code(acquire_lock(&root, LOCK, &LockAs::me())), linked());
        assert!(names(&elsewhere).is_empty());
        // Baseline: the folder it points to is itself an ordinary root.
        let _real = open(&elsewhere).unwrap();
        assert_eq!(names(&elsewhere), [LOCK]);
    }

    #[test]
    fn a_junction_in_place_of_preferences_json_or_of_the_lock_is_neither_read_written_nor_removed() {
        let t = Tmp::new("ork-store-");
        let (root, elsewhere) = (t.path().join("root"), t.path().join("elsewhere"));
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("kept.txt"), "kept").unwrap();
        let mut store = open(&root).unwrap();
        // Baseline: the real file works.
        assert_eq!(Value::Object(store.preferences.set(json!({ "appLanguage": "en" })).unwrap()), json!({ "appLanguage": "en" }));
        std::fs::remove_file(root.join("preferences.json")).unwrap();
        junction(&elsewhere, &root.join("preferences.json"));
        assert_eq!(code(store.preferences.get()), linked());
        assert_eq!(code(store.preferences.set(json!({ "appLanguage": "pt-BR" }))), linked());
        assert_eq!(code(store.preferences.state()), linked());
        assert_eq!(Value::Object(store.app_state.set(json!({ "cleanShutdown": false })).unwrap()), json!({ "cleanShutdown": false }));
        store.release();
        assert!(!root.join(LOCK).exists());

        junction(&elsewhere, &root.join(LOCK));
        assert_eq!(code(open(&root)), linked());
        assert_eq!(names(&elsewhere), ["kept.txt"]);
    }

    #[test]
    fn json_text_is_the_text_of_json_stringify() {
        // Integral floats lose their fraction, exponents carry a sign, as JS prints numbers.
        let v: Value = serde_json::from_str(r#"{"a":1.0,"b":-0.0,"c":1e21,"d":1.5e-7,"e":0.000001,"f":[],"g":{},"h":"\u0001é"}"#).unwrap();
        assert_eq!(pretty(&v), "{\n  \"a\": 1,\n  \"b\": 0,\n  \"c\": 1e+21,\n  \"d\": 1.5e-7,\n  \"e\": 0.000001,\n  \"f\": [],\n  \"g\": {},\n  \"h\": \"\\u0001é\"\n}");
        assert_eq!(crate::iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(crate::iso(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
    }
}
