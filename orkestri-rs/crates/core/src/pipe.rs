//! Windows named pipe server ends (a Unix socket on Linux, BUGS #353) over windows-sys, byte mode, one handle per connection.
//! Reads poll `PeekNamedPipe` so a connection thread can watch for data, disconnect and its own deadlines
//! without a blocking read (a blocked read on a synchronous handle would also block its write).
use std::io;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_BROKEN_PIPE, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe};

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
#[cfg(windows)]
fn instance(name: &[u16], first: bool) -> io::Result<usize> {
    let mode = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
    // Same buffers as libuv's pipe server (64 KiB each way).
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), mode, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, std::ptr::null()) };
    if h == INVALID_HANDLE_VALUE { Err(io::Error::last_os_error()) } else { Ok(h as usize) }
}

#[cfg(windows)]
pub struct Listener { name: Vec<u16>, next: usize }
#[cfg(windows)]
impl Listener {
    /// Binds the address; fails when another server already owns it.
    pub fn bind(address: &str) -> io::Result<Listener> {
        let name = wide(address);
        let next = instance(&name, true)?;
        Ok(Listener { name, next })
    }
    /// Blocks until a client connects; a fresh instance keeps the address listening.
    pub fn accept(&mut self) -> io::Result<Conn> {
        let h = self.next;
        if unsafe { ConnectNamedPipe(h as HANDLE, std::ptr::null_mut()) } == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            return Err(io::Error::last_os_error());
        }
        self.next = instance(&self.name, false)?;
        Ok(Conn(h))
    }
}
#[cfg(windows)]
impl Drop for Listener { fn drop(&mut self) { unsafe { CloseHandle(self.next as HANDLE) }; } }

/// One connected server end. Closing it keeps written data readable by the client.
#[cfg(windows)]
pub struct Conn(usize);
#[cfg(windows)]
impl Conn {
    /// Bytes waiting to be read; an error once the client is gone.
    pub fn available(&self) -> io::Result<u32> {
        let mut avail = 0u32;
        if unsafe { PeekNamedPipe(self.0 as HANDLE, std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut avail, std::ptr::null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(avail)
    }
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0u32;
        if unsafe { ReadFile(self.0 as HANDLE, buf.as_mut_ptr(), buf.len() as u32, &mut n, std::ptr::null_mut()) } == 0 { return Err(io::Error::last_os_error()); }
        Ok(n as usize)
    }
    pub fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let mut n = 0u32;
            if unsafe { WriteFile(self.0 as HANDLE, data.as_ptr(), data.len().min(65536) as u32, &mut n, std::ptr::null_mut()) } == 0 { return Err(io::Error::last_os_error()); }
            data = &data[n as usize..];
        }
        Ok(())
    }
}
#[cfg(windows)]
impl Drop for Conn { fn drop(&mut self) { unsafe { CloseHandle(self.0 as HANDLE) }; } }

/// Client end: opens the pipe, waiting while every instance is busy, up to `deadline`.
#[cfg(windows)]
pub fn connect(address: &str, deadline: std::time::Instant) -> io::Result<std::fs::File> {
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(address) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(10)),
            other => return other,
        }
    }
}
#[cfg(windows)]
pub fn broken(e: &io::Error) -> bool { e.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32) }

/// Own (BUGS #353): the endpoint named after a token: a named pipe on Windows, a socket in the user's runtime folder on
/// Linux (XDG_RUNTIME_DIR, else the temporary folder).
pub fn address_of(token: &str) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\orkestri-{token}")
    } else {
        let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| std::env::temp_dir().display().to_string());
        format!("{}/orkestri-{token}.sock", dir.trim_end_matches('/'))
    }
}

/// The token in an address `address_of` made, if it is one.
pub fn token_of(address: &str) -> Option<&str> {
    if cfg!(windows) {
        address.get(..18).filter(|p| p.eq_ignore_ascii_case("\\\\.\\pipe\\orkestri-")).map(|_| &address[18..])
    } else {
        address.rsplit('/').next()?.strip_prefix("orkestri-")?.strip_suffix(".sock")
    }
}

#[cfg(unix)]
pub struct Listener(std::os::unix::net::UnixListener, std::path::PathBuf);
#[cfg(unix)]
impl Listener {
    /// Binds the address; fails when another server already owns it (one still answering), a stale socket is replaced.
    pub fn bind(address: &str) -> io::Result<Listener> {
        let path = std::path::PathBuf::from(address);
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, "the address is in use"));
        }
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path)?;
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        Ok(Listener(listener, path))
    }
    pub fn accept(&mut self) -> io::Result<Conn> {
        Ok(Conn(self.0.accept()?.0))
    }
}
#[cfg(unix)]
impl Drop for Listener { fn drop(&mut self) { let _ = std::fs::remove_file(&self.1); } }

#[cfg(unix)]
pub struct Conn(std::os::unix::net::UnixStream);
#[cfg(unix)]
impl Conn {
    /// Bytes waiting to be read; an error once the client is gone.
    pub fn available(&self) -> io::Result<u32> {
        use std::os::fd::AsRawFd;
        let mut byte = 0u8;
        let n = unsafe { libc::recv(self.0.as_raw_fd(), &mut byte as *mut u8 as *mut _, 1, libc::MSG_PEEK | libc::MSG_DONTWAIT) };
        if n == 0 { return Err(io::Error::from(io::ErrorKind::BrokenPipe)); }
        if n < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::WouldBlock { Ok(0) } else { Err(e) };
        }
        let mut avail: libc::c_int = 0;
        unsafe { libc::ioctl(self.0.as_raw_fd(), libc::FIONREAD, &mut avail) };
        Ok(avail.max(1) as u32)
    }
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        use std::io::Read;
        (&self.0).read(buf)
    }
    pub fn write_all(&self, data: &[u8]) -> io::Result<()> {
        use std::io::Write;
        (&self.0).write_all(data)
    }
}

/// Client end on Linux: connects, retrying until `deadline` while the server is not yet listening.
#[cfg(unix)]
pub fn connect(address: &str, deadline: std::time::Instant) -> io::Result<std::fs::File> {
    use std::os::fd::{FromRawFd, IntoRawFd};
    loop {
        match std::os::unix::net::UnixStream::connect(address) {
            Ok(stream) => return Ok(unsafe { std::fs::File::from_raw_fd(stream.into_raw_fd()) }),
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused && std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(e) => return Err(e),
        }
    }
}
#[cfg(unix)]
pub fn broken(e: &io::Error) -> bool { e.kind() == io::ErrorKind::BrokenPipe || e.kind() == io::ErrorKind::ConnectionReset }
