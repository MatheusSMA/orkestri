//! The Craft apps' controller (owner request 2026-11-29, BUGS #393): `controller.exe --auth <mode> <op> [args]`, run by
//! Orkestri once per `orkestri code "<card>" <op>` of a linked terminal, the card's program in ORKESTRI_PORT (its
//! `--control` port) and ORKESTRI_TOKEN (the token the package gave it). It speaks the apps' JSON-lines control
//! protocol on 127.0.0.1 (one request, one reply line); its output is the reply's result, exit code 1 the error.
//!
//! `--auth`: how the app checks the token: `none` (VectorCraft, SoundCraft, DeckCraft), `line` (a first
//! `auth` line: GridCraft, WordCraft, PhotoCraft), `field` (a `token` in each request: FilmCraft, FigCraft), `tools` (AniCraft:
//! `token` in each request, and everything through `tools.call`).
//!
//! Ops: `run <command> [json]` (an engine command), `call <method> [json]` (a control method), `commands [search]`,
//! `shot [file]` (a picture of the app's window). Relative paths in a file argument are from the agent's folder.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut auth = "none".to_owned();
    if args.first().is_some_and(|a| a == "--auth") && args.len() > 1 {
        auth = args.remove(1);
        args.remove(0);
    }
    match answer(&auth, &args) {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

fn params(text: Option<&String>) -> Result<Value, String> {
    match text.map(|t| t.trim()).filter(|t| !t.is_empty()) {
        None => Ok(json!({})),
        Some(t) => serde_json::from_str(t).map_err(|e| format!("the parameters are not JSON ({e}); put them in a file: --file params.json")),
    }
}

/// A file argument made absolute from the agent's folder, with `/` (PhotoCraft refuses `\`; Windows takes both).
fn path(p: &str) -> String {
    let p = PathBuf::from(p);
    if p.is_absolute() { p } else { PathBuf::from(std::env::var("ORKESTRI_CWD").unwrap_or_default()).join(p) }.to_string_lossy().replace('\\', "/")
}

fn answer(auth: &str, args: &[String]) -> Result<String, String> {
    let usage = "ops: run <command> [json] | call <method> [json] | commands [search] | shot [file]";
    let (op, rest) = args.split_first().ok_or(usage)?;
    let tools = auth == "tools";
    let folder = std::env::var("ORKESTRI_CWD").unwrap_or_default();
    // AniCraft: every file the command reads or writes inside the agent's folder.
    let roots = json!({ "read": [folder], "write": folder });
    let (method, p) = match op.as_str() {
        "run" if tools => ("tools.call", json!({ "name": "anicraft_run", "arguments": { "command": rest.first().ok_or(usage)?, "params": params(rest.get(1))? }, "roots": roots })),
        "run" => ("engine.execute", json!({ "command": rest.first().ok_or(usage)?, "params": params(rest.get(1))? })),
        "call" if tools => ("tools.call", json!({ "name": rest.first().ok_or(usage)?, "arguments": params(rest.get(1))?, "roots": roots })),
        "call" => (rest.first().ok_or(usage)?.as_str(), params(rest.get(1))?),
        "commands" if tools => ("tools.list", json!({})),
        "commands" => ("engine.commands", rest.first().map_or(json!({}), |s| json!({ "search": s }))),
        "shot" if tools => return Err("AniCraft has no window picture: `run file.export` a frame (png) and open it".into()),
        "shot" => {
            let file = path(rest.first().map_or("craft-shot.png", String::as_str));
            ("ui.screenshot", json!({ "path": file }))
        }
        _ => return Err(usage.into()),
    };
    let reply = request(auth, method, p)?;
    if reply["ok"] == false {
        return Err(reply["error"].as_str().map_or_else(|| reply["error"].to_string(), str::to_owned));
    }
    let result = reply.get("result").cloned().unwrap_or(Value::Null);
    Ok(match &result {
        Value::String(s) => s.clone(),
        Value::Null => "ok".into(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    })
}

/// The key a Craft app wrote for control port `port`: `%APPDATA%\<App>\control-key.local-<port>` (the newest, should a
/// crashed one have left its own).
fn key_file(port: u16) -> Option<String> {
    let name = format!("control-key.local-{port}");
    std::fs::read_dir(std::env::var_os("APPDATA")?).ok()?.flatten()
        .filter_map(|d| { let f = d.path().join(&name); Some((std::fs::metadata(&f).ok()?.modified().ok()?, f)) })
        .max_by_key(|(t, _)| *t)
        .and_then(|(_, f)| std::fs::read_to_string(f).ok()).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
}

/// One request to the card's program; its reply. The program may still be starting: the connection is tried for 20 s.
fn request(auth: &str, method: &str, params: Value) -> Result<Value, String> {
    let port: u16 = std::env::var("ORKESTRI_PORT").ok().and_then(|p| p.parse().ok()).filter(|p| *p > 0).ok_or("the app has no control port (open its card first: orkestri app \"Name\")")?;
    let token = std::env::var("ORKESTRI_TOKEN").unwrap_or_default();
    let start = Instant::now();
    let stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(s) => break s,
            Err(_) if start.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(300)),
            Err(e) => return Err(format!("the app does not answer on its control port yet ({e}); is its card open?")),
        }
    };
    stream.set_read_timeout(Some(Duration::from_secs(25))).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    let mut send = |v: &Value| writer.write_all(format!("{v}\n").as_bytes()).map_err(|e| e.to_string());
    let mut read = |id: i64| -> Result<Value, String> {
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).map_err(|e| format!("no answer: {e}"))? == 0 {
                return Err("the app closed the connection".into());
            }
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
            // An event or another request's reply is passed over.
            if v["id"] == id || v["id"].is_null() && v["ok"] == false {
                return Ok(v);
            }
        }
    };
    if auth == "line" {
        // Own (owner report 2026-11-30, BUGS #424): the released builds (WordCraft 0.19.1 and the like) ignore the
        // token given at start and write a key of their own to `<settings>/control-key.local-<port>`, read at top level
        // `key`; the newer ones read `params.token`. Both are sent: the key file's when there is one.
        let key = key_file(port).unwrap_or_else(|| token.clone());
        send(&json!({ "id": 0, "method": "auth", "key": key, "params": { "token": token } }))?;
        let ok = read(0)?;
        if ok["ok"] != true {
            return Err(format!("the app refused the token: {}", ok["error"]));
        }
    }
    let mut req = json!({ "id": 1, "method": method, "params": params });
    if auth == "field" || auth == "tools" {
        req["token"] = json!(token);
    }
    send(&req)?;
    read(1)
}
