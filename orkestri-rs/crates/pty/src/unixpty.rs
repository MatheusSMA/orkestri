//! Own (owner request 2026-11-27, BUGS #353): the pseudo-terminal on Linux, the twin of conpty.rs: `openpty`, the
//! program started in a session of its own with the terminal as its controlling one. Closing a terminal hangs it up
//! (SIGHUP to the session it leads), as closing a terminal window does.
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::manager::{Pty, Sink, Spawn};

struct UnixPty { master: i32, input: Mutex<Option<File>>, pid: i32 }

impl Pty for UnixPty {
    fn write(&self, data: &str) {
        if let Some(input) = self.input.lock().unwrap().as_mut() { let _ = input.write_all(data.as_bytes()); }
    }
    fn resize(&self, cols: u16, rows: u16) {
        let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        unsafe { libc::ioctl(self.master, libc::TIOCSWINSZ, &size) };
    }
    fn kill(&self) {
        if self.input.lock().unwrap().take().is_some() {
            unsafe { libc::kill(-self.pid, libc::SIGHUP) };
        }
    }
}

pub(crate) fn spawn(spec: &Spawn, sink: Sink) -> io::Result<(u32, Arc<dyn Pty>)> {
    let (mut master, mut slave) = (-1, -1);
    let size = libc::winsize { ws_row: spec.rows, ws_col: spec.cols, ws_xpixel: 0, ws_ypixel: 0 };
    if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &size) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let (master_file, slave_file) = unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) };
    let mut command = Command::new(&spec.program);
    command.args(&spec.args).env_clear().envs(spec.env.iter().map(|(k, v)| (k, v)));
    if !spec.env.iter().any(|(k, _)| k == "TERM") { command.env("TERM", "xterm-256color"); }
    if !spec.cwd.is_empty() && std::path::Path::new(&spec.cwd).is_dir() { command.current_dir(&spec.cwd); }
    command.stdin(Stdio::from(slave_file.try_clone()?)).stdout(Stdio::from(slave_file.try_clone()?)).stderr(Stdio::from(slave_file));
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 { return Err(io::Error::last_os_error()); }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 { return Err(io::Error::last_os_error()); }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    drop(command); // the parent's copies of the terminal's end
    let pid = child.id();
    let input = master_file.try_clone()?;
    let pty = Arc::new(UnixPty { master: master_file.as_raw_fd(), input: Mutex::new(Some(input)), pid: pid as i32 });
    let keep = pty.clone();
    std::thread::spawn(move || {
        let _keep = keep; // the master stays open while its output is read
        let (mut output, mut carry, mut buffer) = (master_file, Vec::new(), vec![0u8; 65536]);
        // Ends with EIO once every program on the terminal is gone.
        while let Ok(read) = output.read(&mut buffer) {
            if read == 0 { break; }
            let text = crate::conpty::decode(&mut carry, &buffer[..read]);
            if !text.is_empty() { sink.data(&text); }
        }
        if !carry.is_empty() { sink.data(&String::from_utf8_lossy(&carry)); }
        let code = child.wait().ok().map(|s| s.code().map_or(-1, i64::from));
        sink.exit(code);
    });
    Ok((pid, pty))
}
