// Own (owner report 2026-11-24, BUGS #220: "o orkestri só fechou do nada... tem algum log pra gente ficar de olho?"): the
// app writes what it says (its standard error, which a window app without a console loses) to a file of its own per
// start, `<profile>\logs\orkestri-<date>-<time>-<pid>.log`; a panic writes its message and backtrace there; a crash of
// the process (an exception nobody handles) writes a minidump beside it (`crash-<date>-<time>-<pid>.dmp`) and its code;
// a quit writes "closed normally" last. A log that ends without that line is a start that died without a word.
// The last 10 logs and 5 dumps are kept.
#[cfg(windows)]
use std::os::windows::io::IntoRawHandle;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

fn stamp() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let local = now + crate::cards::terminal::local_offset_minutes() * 60;
    let (y, m, d) = crate::cards::terminal::civil_from_days(local.div_euclid(86400));
    let s = local.rem_euclid(86400);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Keeps the newest `keep` files of `dir` whose names start with `prefix`.
fn prune(dir: &Path, prefix: &str, keep: usize) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix))).collect();
    files.sort();
    for old in files.iter().rev().skip(keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// From here on, the app's standard error goes to this start's log under `profile`.
pub fn start(profile: &Path) {
    let dir = profile.join("logs");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    prune(&dir, "orkestri-", 9);
    prune(&dir, "crash-", 5);
    let path = dir.join(format!("orkestri-{}-{}.log", stamp(), std::process::id()));
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    #[cfg(windows)]
    {
        let handle = file.into_raw_handle();
        unsafe {
            use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
            SetStdHandle(STD_ERROR_HANDLE, handle as _);
            SetStdHandle(STD_OUTPUT_HANDLE, handle as _);
        }
    }
    // Own (BUGS #353): Linux: the log takes the place of the standard output and error.
    #[cfg(unix)]
    {
        use std::os::fd::IntoRawFd;
        let fd = file.into_raw_fd();
        unsafe {
            libc::dup2(fd, 1);
            libc::dup2(fd, 2);
        }
    }
    let _ = DIR.set(dir);
    let version = include_str!("../../../version.json").split("\"version\"").nth(1).and_then(|r| r.split('"').nth(1)).unwrap_or("?");
    eprintln!("[{}] Orkestri {version} started, pid {}", stamp(), std::process::id());
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("[{}] PANIC on thread {:?}: {info}\n{}", stamp(), std::thread::current().name().unwrap_or("?"), std::backtrace::Backtrace::force_capture());
        default(info);
    }));
    #[cfg(windows)]
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(crashed)) };
    // The guard's word on the start before this one, when it opened this one after it ended badly.
    if let Ok(last) = std::env::var(LAST) {
        eprintln!("[{}] opened again by the guard: the start before (pid and exit code) {last}", stamp());
    }
    #[cfg(windows)]
    std::thread::spawn(watch);
}

// ---- hangs ----------------------------------------------------------------------------------------------------------
// Own (owner report 2026-11-25, BUGS #271: "travou agora o orkestri... até crashou"): a hang left no word (the log just
// stopped). A thread asks the window every 2 s whether it answers (WM_NULL, 4 s at most); one that does not is logged with
// the part of the frame it was in (`at`, marked by the frame as it goes), and again with how long when it answers again.

static AT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The part of the frame running now (a hang names the last one).
pub fn at(what: &str) {
    if let Ok(mut at) = AT.lock() {
        at.clear();
        at.push_str(what);
    }
    if let Ok(mut marks) = MARKS.lock() {
        marks.push((what.to_owned(), std::time::Instant::now()));
    }
}

// Own (owner report 2026-11-26, BUGS #305: "escrever no claude ainda é lento e trava às vezes", the app at a core even
// idle): a frame over SLOW_MS is logged with its slowest parts (the time from each `at` mark to the next), once every 10 s
// at most, so a slow typing names where the frame went.
static MARKS: std::sync::Mutex<Vec<(String, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
static LAST_SLOW: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const SLOW_MS: u128 = 80;

/// A frame begins.
pub fn frame_start() {
    if let Ok(mut marks) = MARKS.lock() {
        marks.clear();
        marks.push(("frame start".to_owned(), std::time::Instant::now()));
    }
}

/// A frame ended: logged when it was slow.
pub fn frame_end() {
    let now = std::time::Instant::now();
    let Ok(marks) = MARKS.lock() else { return };
    let Some((_, first)) = marks.first() else { return };
    let total = now.duration_since(*first).as_millis();
    // ORK_SLOW_MS: a lower bar, every slow frame logged (measuring).
    static BAR: std::sync::LazyLock<Option<u128>> = std::sync::LazyLock::new(|| std::env::var("ORK_SLOW_MS").ok().and_then(|v| v.parse().ok()));
    if total < BAR.unwrap_or(SLOW_MS) || (BAR.is_none() && LAST_SLOW.lock().is_ok_and(|l| l.is_some_and(|t| t.elapsed().as_secs() < 10))) {
        return;
    }
    let mut parts: std::collections::HashMap<&str, u128> = Default::default();
    for (i, (name, at)) in marks.iter().enumerate() {
        let next = marks.get(i + 1).map_or(now, |m| m.1);
        *parts.entry(name.as_str()).or_default() += next.duration_since(*at).as_millis();
    }
    let mut parts: Vec<(&str, u128)> = parts.into_iter().filter(|p| p.1 > 0).collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.1));
    let named: Vec<String> = parts.iter().take(5).map(|(n, ms)| format!("{n} {ms} ms")).collect();
    eprintln!("[{}] SLOW FRAME {total} ms: {}", stamp(), named.join(", "));
    if let Ok(mut l) = LAST_SLOW.lock() {
        *l = Some(now);
    }
}

#[cfg(windows)]
fn watch() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL};
    let mut since: Option<std::time::Instant> = None;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let hwnd = crate::bridge::WINDOW.load(std::sync::atomic::Ordering::Relaxed);
        if hwnd == 0 {
            continue;
        }
        let mut out = 0usize;
        let answered = unsafe { SendMessageTimeoutW(hwnd as _, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 4000, &mut out) } != 0;
        match (answered, since) {
            (false, None) => {
                since = Some(std::time::Instant::now());
                let at = AT.lock().map(|a| a.clone()).unwrap_or_default();
                eprintln!("[{}] HANG: the window has not answered for 4 s; the frame was in: {at}", stamp());
            }
            (true, Some(from)) => {
                eprintln!("[{}] the window answers again after {:.0} s", stamp(), from.elapsed().as_secs_f64() + 4.0);
                since = None;
            }
            _ => {}
        }
    }
}

/// The end of a start that quit as asked.
pub fn closed(how: &str) {
    if DIR.get().is_some() {
        eprintln!("[{}] Orkestri closed normally ({how})", stamp());
    }
}

/// An exception nobody handled: its code and a minidump, then Windows goes on as before (its error report).
#[cfg(windows)]
unsafe extern "system" fn crashed(info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Diagnostics::Debug::{MINIDUMP_EXCEPTION_INFORMATION, MiniDumpWithThreadInfo, MiniDumpWriteDump};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId};
    let record = unsafe { info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) };
    let (code, at) = record.map_or((0, 0), |r| (r.ExceptionCode as u32, r.ExceptionAddress as usize));
    let Some(dir) = DIR.get() else { return 0 };
    let dump = dir.join(format!("crash-{}-{}.dmp", stamp(), std::process::id()));
    eprintln!("[{}] CRASH: exception 0x{code:08x} at 0x{at:x}; minidump {}", stamp(), dump.display());
    let wide: Vec<u16> = dump.as_os_str().encode_wide_z();
    unsafe {
        let file = CreateFileW(wide.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
        if file != INVALID_HANDLE_VALUE {
            let exception = MINIDUMP_EXCEPTION_INFORMATION { ThreadId: GetCurrentThreadId(), ExceptionPointers: info as *mut _, ClientPointers: 0 };
            MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), file, MiniDumpWithThreadInfo, &exception, std::ptr::null(), std::ptr::null());
            CloseHandle(file);
        }
    }
    0 // EXCEPTION_CONTINUE_SEARCH
}

#[cfg(windows)]
trait Wide {
    fn encode_wide_z(&self) -> Vec<u16>;
}

#[cfg(windows)]
impl Wide for std::ffi::OsStr {
    fn encode_wide_z(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(Some(0)).collect()
    }
}

// ---- the guard ------------------------------------------------------------------------------------------------------
// Own (owner request 2026-11-24, BUGS #226: "he can never close... any way to avoid this?"): a start of the app (not a
// test run) leaves a small process of its own, `Orkestri.exe --guard <pid>`, that waits for it. When the app ends with
// any code but 0 (a crash, Windows short of memory), the guard opens it again, with the launch's own environment; the
// new start resumes the agents' conversations (noted every 20 s, pty resume `track`). At most 3 reopenings in 10 minutes:
// a start that keeps failing is left alone.

const RESTARTS: &str = "ORK_GUARD_RESTARTS";
/// The start the guard reopened after: "pid <pid>, code 0x<code>" (BUGS #271).
const LAST: &str = "ORK_GUARD_LAST";

/// Leaves the guard of this start; call first thing in main, before the profile's environment replaces the launch's.
pub fn guard_this_start() {
    if cfg!(unix) {
        return;
    }
    if std::env::var_os("ORK_DATA").is_some() || std::env::var_os("ORK_NO_GUARD").is_some() || std::env::args().skip(1).any(|a| a != "--updated" && a != "--update-tried") {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let spawn = |_flags: u32| {
        let mut c = std::process::Command::new(&exe);
        c.arg("--guard").arg(std::process::id().to_string()).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, _flags);
        #[cfg(unix)]
        ork_os::NoWindow::detached(&mut c);
        c.spawn()
    };
    // Detached, out of any job the app runs in (else it would end with it).
    if spawn(0x0000_0008 | 0x0100_0000).is_err() {
        let _ = spawn(0x0000_0008);
    }
}

/// `Orkestri.exe --guard <pid>`: waits for the app, opens it again after a crash. Never returns.
/// Own (BUGS #353): Linux: no guard yet (the app's exit code cannot be read from outside its parent).
#[cfg(unix)]
pub fn guard(_pid: &str) -> ! {
    std::process::exit(0)
}

#[cfg(windows)]
pub fn guard(pid: &str) -> ! {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let Ok(pid) = pid.parse::<u32>() else { std::process::exit(0) };
    let code = unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            std::process::exit(0);
        }
        WaitForSingleObject(h, INFINITE);
        let mut code = 0u32;
        GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        code
    };
    if code == 0 {
        std::process::exit(0);
    }
    // The reopenings so far: "<count>:<first, unix seconds>".
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (count, since) = std::env::var(RESTARTS).ok().and_then(|v| { let (c, s) = v.split_once(':')?; Some((c.parse::<u32>().ok()?, s.parse::<u64>().ok()?)) })
        .filter(|(_, since)| now.saturating_sub(*since) < 600).unwrap_or((0, now));
    if count >= 3 {
        std::process::exit(0);
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).env(RESTARTS, format!("{}:{since}", count + 1)).env(LAST, format!("pid {pid}, code 0x{code:08x}")).spawn();
    }
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    /// Own (owner report 2026-11-26, BUGS #308): a click on a portal's address froze the app for good, the time read
    /// (`ui.input`) inside `ui.data_mut`: egui's context is one lock, taken again inside its own closure it never comes
    /// back. No closure of a context lock may lock the context again.
    #[test]
    fn no_context_lock_is_taken_inside_another() {
        const LOCKS: [&str; 6] = [".data_mut(", ".data(", ".input(", ".input_mut(", ".memory(", ".memory_mut("];
        const AGAIN: [&str; 6] = ["ui.input(", "ui.data(", "ui.memory(", "ctx.input(", "ctx().input(", "ui.ctx()."];
        let mut found = vec![];
        let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") || path.ends_with("crashlog.rs") {
                    continue;
                }
                let s = std::fs::read_to_string(&path).unwrap();
                for lock in LOCKS {
                    for (at, _) in s.match_indices(lock) {
                        let open = at + lock.len();
                        if !s[open..].trim_start().starts_with('|') {
                            continue; // not a closure
                        }
                        let (mut depth, mut end) = (1, open);
                        for (i, c) in s[open..].char_indices() {
                            depth += match c { '(' => 1, ')' => -1, _ => 0 };
                            if depth == 0 {
                                end = open + i;
                                break;
                            }
                        }
                        let body = &s[open..end];
                        if AGAIN.iter().any(|a| body.contains(a)) {
                            found.push(format!("{}:{}", path.display(), s[..at].lines().count()));
                        }
                    }
                }
            }
        }
        assert!(found.is_empty(), "a context lock taken inside another (a freeze): {found:?}");
    }
}
