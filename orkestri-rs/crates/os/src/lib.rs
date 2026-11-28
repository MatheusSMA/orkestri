//! Own (owner request 2026-11-27, BUGS #353): what differs between Windows and Linux in starting programs, in one
//! place, so the rest of the code says what it means (`no_window`, `detached`, `open`) instead of Windows' flags.
use std::process::Command;

pub trait NoWindow {
    /// A program that gets no console window of its own (Windows' CREATE_NO_WINDOW: Orkestri is a windowed program, and
    /// each console program it starts would flash one). Nothing to do on Linux.
    fn no_window(&mut self) -> &mut Self;
    /// A program that goes on alone, not tied to Orkestri: no console window and detached on Windows, a session of its
    /// own on Linux.
    fn detached(&mut self) -> &mut Self;
}

impl NoWindow for Command {
    fn no_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(self, 0x0800_0000);
        self
    }
    fn detached(&mut self) -> &mut Self {
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(self, 0x0800_0000 | 0x0000_0008);
        #[cfg(unix)]
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(self, || {
                libc::setsid();
                Ok(())
            });
        }
        self
    }
}

/// Opens an address or a file with what the system uses for it (Windows' `start`, Linux's `xdg-open`).
pub fn open(target: &str) -> std::io::Result<()> {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/c", "start", "", target]);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        c
    };
    command.no_window().stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(drop)
}

/// A program of the system by its name: Windows' own copy in System32 (`curl`, `tar`, by absolute path, as a copy
/// earlier on PATH may differ), else the one on PATH.
pub fn system_tool(name: &str) -> std::path::PathBuf {
    if cfg!(windows) {
        std::path::Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join(format!("{name}.exe"))
    } else {
        std::path::PathBuf::from(name)
    }
}

/// A program's file name as the system names programs: `name.exe` on Windows, `name` on Linux.
pub fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() }
}
