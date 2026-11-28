//! WezTerm's controller (Orkestri's `controller`, docs: the package README): `controller.exe <op> [args]`, run by
//! Orkestri once per `orkestri code "<card>" <op>` of a linked terminal, with the card in ORKESTRI_* variables and
//! WEZTERM_UNIX_SOCKET (the manifest's `env`: the socket of the card's own WezTerm). Its output is the answer, an exit
//! code of 1 the error. `run` and `read` are WezTerm's own command line, `wezterm cli send-text` and `get-text`.
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const OFFERED: &str = "only run <command line>, read";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = args.get(1..).unwrap_or_default().join(" ");
    let answer = match args.first().map(String::as_str).unwrap_or_default() {
        // The line and Enter, as typed; it does not wait for the command.
        "run" if !text.is_empty() => wezterm(&["send-text", "--no-paste", &format!("{text}\r")]).map(|_| format!("sent: {text}")),
        "run" => Err("Usage: run <command line>".into()),
        // The last 40 lines of its screen (the visible part, not the scrollback), blank ones at the end dropped.
        "read" if args.len() == 1 => wezterm(&["get-text"]).map(|screen| {
            let lines: Vec<&str> = screen.trim_end().lines().map(str::trim_end).collect();
            lines[lines.len().saturating_sub(40)..].join("\n")
        }),
        "read" => Err("Usage: read".into()),
        // Orkestri's own op for a terminal (BUGS #97): what the core types into it (a message, its Enter), as given.
        "write" if args.len() == 2 => wezterm(&["send-text", "--no-paste", &args[1]]).map(|_| String::new()),
        op => Err(format!("{op} is not offered by this program: {OFFERED}")),
    };
    match answer {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

/// `wezterm cli --no-auto-start <args>` of the card's WezTerm: its output, or why it failed; 10 s at most (a hung
/// WezTerm is not waited for).
fn wezterm(args: &[&str]) -> Result<String, String> {
    let program = std::path::Path::new(&std::env::var("ORKESTRI_APP").unwrap_or_default()).join("wezterm.exe");
    let mut child = Command::new(program).args(["cli", "--no-auto-start"]).args(args)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    for _ in 0..100 {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            return if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_owned()) };
        }
        sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    Err("its program did not answer in time".into())
}
