//! The system's pseudo-console. What node-pty does with `useConptyDll: true`: closing a terminal only closes its
//! input and the pseudo-console; nothing is ended by process id here.
#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::os::windows::io::FromRawHandle;
#[cfg(windows)]
use std::ptr::{null, null_mut};
#[cfg(windows)]
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::CreatePipe;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
    InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

#[cfg(windows)]
use crate::manager::{Pty, Sink, Spawn};
// Own (BUGS #353): Linux's pseudo-terminal.
#[cfg(unix)]
pub(crate) use crate::unixpty::spawn;

#[cfg(windows)]
struct ConPty { console: Mutex<Option<HPCON>>, input: Mutex<Option<File>> }

#[cfg(windows)]
impl ConPty {
    fn close_console(&self) {
        if let Some(console) = self.console.lock().unwrap().take() { unsafe { ClosePseudoConsole(console) }; }
    }
}

#[cfg(windows)]
impl Pty for ConPty {
    fn write(&self, data: &str) {
        if let Some(input) = self.input.lock().unwrap().as_mut() { let _ = input.write_all(data.as_bytes()); }
    }
    fn resize(&self, cols: u16, rows: u16) {
        if let Some(console) = *self.console.lock().unwrap() { unsafe { ResizePseudoConsole(console, COORD { X: cols as i16, Y: rows as i16 }) }; }
    }
    fn kill(&self) {
        self.input.lock().unwrap().take();
        // Closing may wait until the output is drained; the reader does that on its own thread.
        if let Some(console) = self.console.lock().unwrap().take() {
            std::thread::spawn(move || unsafe { ClosePseudoConsole(console) });
        }
    }
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

/// node-pty's argsToCommandLine (windowsPtyAgent.ts): the program and each argument, quoted where needed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn command_line(program: &str, args: &[String]) -> String {
    let mut result = String::new();
    for (index, arg) in std::iter::once(program).chain(args.iter().map(String::as_str)).enumerate() {
        if index > 0 { result.push(' '); }
        let (first, last) = (arg.starts_with('"'), arg.ends_with('"'));
        let lopsided = first != last;
        let unquoted = !first && !last;
        let quote = arg.is_empty() || (arg.contains([' ', '\t']) && arg.chars().count() > 1 && (lopsided || unquoted));
        if quote { result.push('"'); }
        let mut backslashes = 0;
        for c in arg.chars() {
            match c {
                '\\' => backslashes += 1,
                '"' => { result.push_str(&"\\".repeat(backslashes * 2 + 1)); result.push('"'); backslashes = 0; }
                _ => { result.push_str(&"\\".repeat(backslashes)); backslashes = 0; result.push(c); }
            }
        }
        if quote { result.push_str(&"\\".repeat(backslashes * 2)); result.push('"'); } else { result.push_str(&"\\".repeat(backslashes)); }
    }
    result
}

/// Bytes to text across chunk edges: an incomplete sequence at the end waits for the next chunk.
pub(crate) fn decode(carry: &mut Vec<u8>, chunk: &[u8]) -> String {
    carry.extend_from_slice(chunk);
    let mut out = String::new();
    let mut rest: &[u8] = carry;
    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => { out.push_str(text); rest = &[]; break; }
            Err(error) => {
                let (good, bad) = rest.split_at(error.valid_up_to());
                out.push_str(std::str::from_utf8(good).unwrap());
                match error.error_len() {
                    Some(len) => { out.push('\u{FFFD}'); rest = &bad[len..]; }
                    None => { rest = bad; break; }
                }
            }
        }
    }
    *carry = rest.to_vec();
    out
}

#[cfg(windows)]
pub(crate) fn spawn(spec: &Spawn, sink: Sink) -> io::Result<(u32, Arc<dyn Pty>)> {
    let fail = || io::Error::last_os_error();
    let (mut in_read, mut in_write, mut out_read, mut out_write): (HANDLE, HANDLE, HANDLE, HANDLE) = (null_mut(), null_mut(), null_mut(), null_mut());
    unsafe {
        if CreatePipe(&mut in_read, &mut in_write, null(), 0) == 0 { return Err(fail()); }
        let input = File::from_raw_handle(in_write as _);
        if CreatePipe(&mut out_read, &mut out_write, null(), 0) == 0 { CloseHandle(in_read); return Err(fail()); }
        let output = File::from_raw_handle(out_read as _);
        let mut console: HPCON = 0;
        let result = CreatePseudoConsole(COORD { X: spec.cols as i16, Y: spec.rows as i16 }, in_read, out_write, 0, &mut console);
        // The console host holds its own copies of these two ends.
        CloseHandle(in_read);
        CloseHandle(out_write);
        if result != 0 { return Err(io::Error::from_raw_os_error(result)); }
        let pty = Arc::new(ConPty { console: Mutex::new(Some(console)), input: Mutex::new(Some(input)) });

        let mut size = 0usize;
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
        let mut attributes = vec![0u8; size];
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // No inherited standard handles: the program talks to the pseudo-console only.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.lpAttributeList = attributes.as_mut_ptr() as _;
        if InitializeProcThreadAttributeList(startup.lpAttributeList, 1, 0, &mut size) == 0
            || UpdateProcThreadAttribute(startup.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, console as _, size_of::<HPCON>(), null_mut(), null())
                == 0
        {
            let error = fail();
            pty.close_console();
            return Err(error);
        }
        let mut line = wide(&command_line(&spec.program, &spec.args));
        let mut env: Vec<u16> = spec.env.iter().flat_map(|(key, value)| format!("{key}={value}\0").encode_utf16().collect::<Vec<_>>()).collect();
        env.push(0);
        let cwd = wide(&spec.cwd);
        let mut info = PROCESS_INFORMATION::default();
        let created = CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 0, EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            env.as_ptr() as _, cwd.as_ptr(), &startup.StartupInfo, &mut info);
        DeleteProcThreadAttributeList(startup.lpAttributeList);
        if created == 0 {
            let error = fail();
            pty.close_console();
            return Err(error);
        }
        CloseHandle(info.hThread);

        let exit_code = Arc::new(Mutex::new(None::<i64>));
        // The process ends: its code is kept and the console closed, which ends the output once it is drained.
        let (waiter, code) = (pty.clone(), exit_code.clone());
        let process = info.hProcess as isize;
        std::thread::spawn(move || {
            let process = process as HANDLE;
            WaitForSingleObject(process, INFINITE);
            let mut value = 0u32;
            if GetExitCodeProcess(process, &mut value) != 0 { *code.lock().unwrap() = Some(value as i64); }
            CloseHandle(process);
            waiter.close_console();
        });
        std::thread::spawn(move || {
            let (mut output, mut carry, mut buffer) = (output, Vec::new(), vec![0u8; 65536]);
            while let Ok(read) = output.read(&mut buffer) {
                if read == 0 { break; }
                let text = decode(&mut carry, &buffer[..read]);
                if !text.is_empty() { sink.data(&text); }
            }
            if !carry.is_empty() { sink.data(&String::from_utf8_lossy(&carry)); }
            sink.exit(*exit_code.lock().unwrap());
        });
        Ok((info.dwProcessId, pty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_as_node_pty() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(command_line("C:\\Windows\\cmd.exe", &args(&["/c", "echo hi"])), "C:\\Windows\\cmd.exe /c \"echo hi\"");
        assert_eq!(command_line("C:\\Program Files\\x.exe", &args(&["", "a\"b", "c\\"])), "\"C:\\Program Files\\x.exe\" \"\" a\\\"b c\\");
        // An argument that is already quoted is not quoted again; its quotes are escaped, as node-pty does.
        assert_eq!(command_line("x", &args(&["\"already quoted\"", "dir with\\"])), "x \\\"already quoted\\\" \"dir with\\\\\"");
    }

    #[test]
    fn decode_keeps_a_split_character_for_the_next_chunk() {
        let mut carry = Vec::new();
        let bytes = "aé€".as_bytes();
        assert_eq!(decode(&mut carry, &bytes[..2]), "a");
        assert_eq!(decode(&mut carry, &bytes[2..4]), "é");
        assert_eq!(decode(&mut carry, &bytes[4..]), "€");
        assert_eq!(decode(&mut carry, b"\xffz"), "\u{FFFD}z");
        assert!(carry.is_empty());
    }
}
