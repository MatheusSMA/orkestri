//! transport.test.cjs: the built `orkestri --serve` answers a live request before stdin closes, its pipe answers
//! capabilities, and closing stdin ends it with code 0. The CLI refuses empty or malformed replies.
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

fn hex(n: usize) -> String { ork_core::hex(&ork_core::random_bytes(n / 2)) }

#[test]
fn compiled_core_answers_live_requests_and_exits_on_eof() {
    let dir = std::env::temp_dir().join(format!("orkestri-wire-{}", hex(8)));
    let mut child = Command::new(env!("CARGO_BIN_EXE_orkestri")).args(["--serve", &hex(8)]).env("ORKESTRI_DATA_DIR", &dir)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut frame = || { let mut line = String::new(); out.read_line(&mut line).unwrap(); serde_json::from_str::<Value>(&line).unwrap() };
    let ready = frame();
    assert_eq!(ready["type"], "ready");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"{\"type\":\"sessionResume.policy\",\"id\":\"live\",\"payload\":{}}\n").unwrap();
    let live = loop { let f = frame(); if f["id"] == "live" { break f; } };
    assert_eq!(live["payload"]["result"]["tailWindow"], 40);
    let mut pipe = std::fs::OpenOptions::new().read(true).write(true).open(ready["payload"]["address"].as_str().unwrap()).unwrap();
    pipe.write_all(b"{\"method\":\"capabilities\"}\n").unwrap();
    let mut reply = String::new();
    let _ = pipe.read_to_string(&mut reply);
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap()["result"]["upstreamFallback"], false);
    drop(stdin);
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn compiled_core_stops_with_2_on_an_unreadable_frame_and_cli_needs_an_endpoint() {
    let dir = std::env::temp_dir().join(format!("orkestri-wire-{}", hex(8)));
    let mut child = Command::new(env!("CARGO_BIN_EXE_orkestri")).args(["--serve", &hex(8)]).env("ORKESTRI_DATA_DIR", &dir)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    child.stdin.as_mut().unwrap().write_all(b"{not json}\n").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(2));
    let refused = Command::new(env!("CARGO_BIN_EXE_orkestri")).arg("capabilities").env_remove("ORKESTRI_PIPE").output().unwrap();
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&refused.stderr).trim(), "Run this command inside a Orkestri terminal");
    let foreign = Command::new(env!("CARGO_BIN_EXE_orkestri")).arg("capabilities").env("ORKESTRI_PIPE", r"\\.\pipe\other").output().unwrap();
    assert_eq!(String::from_utf8_lossy(&foreign.stderr).trim(), "Refusing a foreign core endpoint");
    let help = Command::new(env!("CARGO_BIN_EXE_orkestri")).output().unwrap();
    assert!(help.status.success() && String::from_utf8_lossy(&help.stdout).starts_with("Orkestri: "));
    let _ = std::fs::remove_dir_all(dir);
}
