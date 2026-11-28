//! `orkestri`: the command a terminal runs (launcher.cs + entry.cjs). `orkestri --serve <token>` also runs the
//! core standalone with the old NDJSON stdio host link, for tests and tools; the app runs it in-process.
use std::io::{BufRead, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The status line Claude Code runs (statusline.rs), installed by the app in the profile's Claude settings.
    if args.first().map(String::as_str) == Some("usage-statusline") {
        std::process::exit(ork_core::statusline::run(args.get(1).map_or("", String::as_str)));
    }
    if args.first().map(String::as_str) != Some("--serve") {
        std::process::exit(ork_core::cli::run(&args, &|k| std::env::var(k).ok()));
    }
    let env: ork_core::daemon::Env = std::env::vars().collect();
    let (core, rx) = match ork_core::Core::serve(args.get(1).map_or("", String::as_str), &env, None) {
        Ok(c) => c,
        Err(e) => { eprintln!("{e}"); std::process::exit(1) }
    };
    let writer = std::thread::spawn(move || {
        let mut out = std::io::stdout().lock();
        for frame in rx { if writeln!(out, "{frame}").and_then(|_| out.flush()).is_err() { break; } }
    });
    // Same framing as the JS reader: one JSON object per LF, 1 MiB at most; a bad or truncated line stops with 2.
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) => { core.stop(0); break; }
            Ok(_) => {
                let complete = line.last() == Some(&b'\n');
                let body = if complete { &line[..line.len() - 1] } else { &line[..] };
                if body.len() > ork_core::daemon::MAX_FRAME || !complete { eprintln!("Orkestri invalid input frame"); core.stop(2); break; }
                if body.is_empty() { continue; }
                let Ok(frame) = serde_json::from_slice(body) else { eprintln!("Orkestri invalid input frame"); core.stop(2); break };
                if core.send(frame).is_err() { break; }
            }
            Err(_) => { core.stop(0); break; }
        }
    }
    let _ = writer.join();
    std::process::exit(core.exit_code().unwrap_or(0));
}
