//! UISEP-10: one app at a time on an existing home. The new launcher takes
//! `<home>/.orkestri-home.lock` and refuses while the old app runs; the old launcher refuses while
//! that lock is held. The lock file and its short-lived takeover marker are the only things ever
//! written under the home. This is a check at start, not a sandbox.
#[cfg(windows)]
use ork_os::NoWindow;
use crate::envelope::{acquire_lock, held, Lock, LockAs};
use crate::{js_absolute, Result, StoreError};
use std::path::Path;

pub const LOCK: &str = ".orkestri-home.lock";
pub const CODE: &str = "ORK_HOME_REFUSED";

fn refuse(message: String) -> StoreError {
    StoreError::new("Error", CODE, Some(message))
}

/// The guard of the old launcher. Reads only; a lock that cannot be proven stale counts as held.
pub fn refuse_if_held(home: &Path, started_at_of: &dyn Fn(u32) -> Option<i64>) -> Result<()> {
    let text = match std::fs::read(home.join(LOCK)) {
        Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if crate::is_enoent(&e) => None,
        Err(e) => return Err(e.into()),
    };
    if home.join(format!("{LOCK}.takeover")).exists() || text.is_some_and(|t| held(&t, started_at_of)) {
        return Err(refuse(format!("This home is in use by the new Orkestri: {}", home.display())));
    }
    Ok(())
}

/// The new launcher enables the flag only while the old launcher carries that guard: a line that
/// starts with it. Own (benchmark 2026-11-20): where there is no old launcher at all (a packaged
/// app, whose folder holds none), nothing can start on the same home, so the flag is enabled; an
/// old launcher that cannot be read still keeps it refused.
pub fn old_guard_present(repo: &Path, read: &dyn Fn(&Path) -> std::io::Result<String>) -> bool {
    const GUARD: &str = "require('../orkestri/desktop/home-lock.cjs').refuseIfHeld(paths.home);";
    // The old launcher's folder is named after the old product (`<old name>p`).
    match read(&repo.join(format!("{}p", crate::old_name())).join("launch.cjs")) {
        Ok(s) => s.lines().any(|l| l.starts_with(GUARD)),
        Err(e) => crate::is_enoent(&e),
    }
}

pub fn read_file(p: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(p)
}

/// Image path of every running process named like the old app; '?' when a path cannot be read.
/// Fails when the list itself cannot be read, which the caller treats as a refusal.
#[cfg(windows)]
pub fn orkestri_images() -> Result<Vec<String>> {
    // The last line proves the list was read to its end: with no such process PowerShell prints nothing else.
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command",
            "foreach ($p in @(Get-Process -Name Orkestri -ErrorAction SilentlyContinue)) { if ($p.Path) { $p.Path } else { '?' } }; 'ork-end'"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .no_window() // CREATE_NO_WINDOW
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if !out.status.success() || lines.pop().as_deref() != Some("ork-end") {
        return Err(StoreError::new("Error", "", Some("The running processes could not be listed".into())));
    }
    Ok(lines)
}

/// Own (BUGS #353): Linux: the image of every process whose program is named Orkestri, from /proc.
#[cfg(unix)]
pub fn orkestri_images() -> Result<Vec<String>> {
    let list = std::fs::read_dir("/proc").map_err(|_| StoreError::new("Error", "", Some("The running processes could not be listed".into())))?;
    Ok(list.flatten().filter(|e| e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
        .filter(|e| std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim().eq_ignore_ascii_case("orkestri")))
        .map(|e| std::fs::read_link(e.path().join("exe")).map_or("?".into(), |p| p.display().to_string())).collect())
}

pub fn old_app_running(repo: &Path, images: &dyn Fn() -> Result<Vec<String>>) -> Result<bool> {
    let old = repo.join("dist").join("orkestri").join("Orkestri.exe").to_string_lossy().to_lowercase();
    Ok(images()?.iter().any(|i| i == "?" || crate::resolve(Path::new(i)).is_ok_and(|p| p.to_string_lossy().to_lowercase() == old)))
}

/// Called by the new launcher for `--use-existing-home`. Returns the lock, or the reason. The lock
/// is taken before the old app is looked for, because the old launcher looks at the lock first.
/// Production: `take(home, repo, false, &|r| old_guard_present(r, &read_file), &|r| old_app_running(r, &orkestri_images), &LockAs::me())`.
pub fn take(home: &str, repo: &Path, smoke: bool, guard_present: &dyn Fn(&Path) -> bool, running: &dyn Fn(&Path) -> Result<bool>, lock: &LockAs) -> Result<Lock> {
    if !guard_present(repo) {
        return Err(refuse("--use-existing-home stays disabled until the old launcher checks the home lock".into()));
    }
    if smoke {
        return Err(refuse("--use-existing-home is not available in a smoke run".into()));
    }
    if !js_absolute(home) || !std::fs::metadata(home).is_ok_and(|m| m.is_dir()) {
        return Err(refuse(format!("--use-existing-home needs the absolute path of an existing folder, got: {home}")));
    }
    crate::guard::assert_allowed(home, Path::new(home))?;
    let mut release = match acquire_lock(Path::new(home), LOCK, lock) {
        Ok(l) => l,
        Err(e) if e.code == "locked" => return Err(refuse(format!("this home is already in use by another Orkestri: {home}"))),
        Err(e) => return Err(e),
    };
    match running(repo) {
        Ok(false) => Ok(release),
        Ok(true) => {
            release.release();
            Err(refuse("the current Orkestri app is running; close it before using its home".into()))
        }
        Err(e) => {
            release.release();
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::own_started_at;
    use crate::testutil::*;
    use std::path::PathBuf;

    fn repo() -> PathBuf {
        crate::resolve(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
    }
    fn mine(_: u32) -> Option<i64> {
        Some(own_started_at()) // this process, for any pid
    }
    fn me() -> LockAs<'static> {
        LockAs { pid: std::process::id(), started_at: own_started_at(), started_at_of: &mine }
    }
    fn free(home: &str) -> Result<Lock> {
        take(home, &repo(), false, &|_| true, &|_| Ok(false), &me())
    }
    fn temp_home() -> Tmp {
        let t = Tmp::new("ork-home-lock-");
        std::fs::create_dir(t.path().join(".codex")).unwrap();
        std::fs::write(t.path().join(".codex").join("auth.json"), r#"{"synthetic":true}"#).unwrap();
        t
    }
    // Every entry under the home with its bytes and modification time.
    fn contents(home: &Path) -> Vec<(String, Option<String>, std::time::SystemTime)> {
        let mut out = Vec::new();
        let mut stack = vec![home.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let m = std::fs::metadata(&p).unwrap();
                let name = p.strip_prefix(home).unwrap().to_string_lossy().into_owned();
                out.push((name, m.is_file().then(|| read(&p)), m.modified().unwrap()));
                if m.is_dir() {
                    stack.push(p);
                }
            }
        }
        out.sort();
        out
    }
    fn refused_with(r: Result<Lock>, text: &str) {
        let e = r.unwrap_err();
        assert_eq!(e.code, CODE);
        assert!(e.to_string().contains(text), "{e}");
    }
    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn the_new_app_holds_the_home_the_old_launcher_is_refused_and_starts_again_once_it_is_released() {
        let t = temp_home();
        let home = t.path();
        let before = contents(home);
        assert!(refuse_if_held(home, &mine).is_ok()); // no lock: the old launcher is not affected
        assert_eq!(contents(home), before);
        let mut release = free(&s(home)).unwrap();
        assert_eq!(json(home.join(LOCK))["pid"], std::process::id());
        assert_eq!(refuse_if_held(home, &mine).unwrap_err().code, CODE);
        // The lock file is the only thing added; nothing of the home was copied, moved or rewritten.
        assert_eq!(contents(home).into_iter().filter(|(n, ..)| n != LOCK).collect::<Vec<_>>(), before);
        release.release();
        assert!(refuse_if_held(home, &mine).is_ok());
        assert_eq!(contents(home), before);
    }

    #[test]
    fn the_old_app_is_running_the_new_launcher_is_refused_and_leaves_no_lock_behind() {
        let t = temp_home();
        let (home, repo) = (t.path(), repo());
        let before = contents(home);
        let old = s(&repo.join("dist").join("orkestri").join("Orkestri.exe"));
        let next = s(&repo.join("dist").join("orkestri-next").join("Orkestri.exe"));
        assert!(old_app_running(&repo, &|| Ok(vec![old.to_uppercase()])).unwrap());
        assert!(old_app_running(&repo, &|| Ok(vec!["?".into()])).unwrap()); // a process of that name with an unreadable image
        assert!(!old_app_running(&repo, &|| Ok(vec![next.clone()])).unwrap());
        assert!(!old_app_running(&repo, &|| Ok(vec![])).unwrap());
        let running = |r: &Path| old_app_running(r, &|| Ok(vec![old.clone()]));
        refused_with(take(&s(home), &repo, false, &|_| true, &running, &me()), "current Orkestri app is running");
        assert_eq!(contents(home), before);
        // A process list that cannot be read is a refusal too.
        let broken = |_: &Path| Err(StoreError::new("Error", "", Some("no process list".into())));
        let e = take(&s(home), &repo, false, &|_| true, &broken, &me()).unwrap_err();
        assert!(e.to_string().contains("no process list"));
        assert_eq!(contents(home), before);
    }

    #[test]
    fn a_second_new_app_on_the_same_home_is_refused_and_the_first_keeps_its_lock() {
        let t = temp_home();
        let home = t.path();
        let mut release = free(&s(home)).unwrap();
        let first = read(home.join(LOCK));
        refused_with(free(&s(home)), "already in use by another Orkestri");
        assert_eq!(read(home.join(LOCK)), first);
        release.release();
        assert!(!home.join(LOCK).exists());
    }

    #[test]
    fn without_the_guard_in_the_old_launcher_the_flag_stays_refused() {
        let t = temp_home();
        let (home, repo) = (t.path(), repo());
        let before = contents(home);
        let guard = "require('../orkestri/desktop/home-lock.cjs').refuseIfHeld(paths.home);";
        let with = format!("const paths = {{}};\n{guard}\nfs.mkdirSync(paths.home);\n");
        assert!(old_guard_present(&repo, &|_| Ok(with.clone())));
        assert!(!old_guard_present(&repo, &|_| Ok("const paths = {};\nfs.mkdirSync(paths.home);\n".into())));
        let commented = format!("// {guard}\n");
        assert!(!old_guard_present(&repo, &|_| Ok(commented.clone())));
        assert!(!old_guard_present(&repo, &|_| Err(std::io::Error::other("unreadable"))));
        // No old launcher at all (a packaged app): nothing to guard against.
        assert!(old_guard_present(&repo, &|_| Err(std::io::Error::from(std::io::ErrorKind::NotFound))));
        refused_with(take(&s(home), &repo, false, &|_| false, &|_| Ok(false), &me()), "stays disabled");
        assert_eq!(contents(home), before);
        // The old launcher left the repository with the Electron app: nothing to guard against.
        assert!(old_guard_present(&repo, &read_file));
    }

    #[test]
    fn a_smoke_run_and_anything_that_is_not_an_existing_absolute_folder_is_refused() {
        let t = temp_home();
        let home = t.path();
        let before = contents(home);
        refused_with(take(&s(home), &repo(), true, &|_| true, &|_| Ok(false), &me()), "smoke run");
        for bad in [String::new(), "relative/home".into(), s(&home.join("absent")), s(&home.join(".codex").join("auth.json"))] {
            refused_with(free(&bad), "existing folder");
        }
        assert_eq!(contents(home), before);
    }

    #[test]
    fn a_lock_left_by_a_process_that_ended_does_not_hold_the_home_an_unreadable_one_does() {
        let t = temp_home();
        let home = t.path();
        let file = home.join(LOCK);
        let mut child = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        let ended = child.id();
        child.wait().unwrap();
        drop(child);
        let stale = serde_json::json!({ "pid": ended, "startedAt": 1, "nonce": "x" }).to_string();
        std::fs::write(&file, &stale).unwrap();
        assert!(refuse_if_held(home, &|_| None).is_ok());
        assert_eq!(read(&file), stale); // the old launcher only reads
        let mut release = free(&s(home)).unwrap();
        assert_eq!(json(&file)["pid"], std::process::id());
        release.release();
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(refuse_if_held(home, &mine).unwrap_err().code, CODE);
        assert_eq!(free(&s(home)).unwrap_err().code, CODE);
        std::fs::remove_file(&file).unwrap();
        std::fs::write(home.join(format!("{LOCK}.takeover")), "x").unwrap(); // a takeover that never finished
        assert_eq!(refuse_if_held(home, &mine).unwrap_err().code, CODE);
    }
}
