//! The `orkestri` command a terminal runs (cli.cjs and the client half of daemon.cjs).
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

pub const HELP: &str = "Orkestri: app App [file] | say \"answer\" [--thread topic] [--progress] | say --file path | recall topic [--turns N] | recruit Name [--preset Preset] [--command line] [--dir path] | recruit [Name] --replace Old --preset Preset|--command line | preset list/show | connect A B | dismiss Name | role list/show/create/assign | list | note create \"text\" [--name Name] | portal create URL [--name Name] | portal ACTION \"Portal\" [args] | see \"Name\" | open path|URL [--name Name] | shot [--name Name] | cell new \"Cell\" [--after \"Cell\"] \"code\" | cell edit \"Cell\" \"code\" | cell run [--pipeline] \"Cell\" | cell read \"Cell\" | draw \"Board\" --svg file|- | mod JSON|--file path|off|help | prompt [\"new prompt\"|--file path] | card read \"Card\" | card write \"Card\" JSON|--file path | computer screenshot|windows|focus|move|click|drag|type|key|scroll | note read \"Name\" [first line] [line count] | note write \"Name\" \"text\" | note edit \"Name\" \"old\" \"new\" | note edit \"Name\" --lines 3-5 \"new\" | ask \"Name\" \"message\" [--async] | ask --batch JSON | ask \"Name\" --raw \"input\\n\" | check \"Name\" [lines] | reply ID \"text\" | wait ID | cancel ID | receive | capabilities";
/// `portal <op> "Portal" ...`: the actions on a linked portal's page (the app's portal_ops.rs carries them out).
pub const PORTAL_OPS: [&str; 27] = ["music", "upload", "navigate", "back", "forward", "reload", "info", "text", "snapshot", "click", "fill", "type", "key", "select", "check", "uncheck", "hover", "scroll", "wait", "screenshot", "eval", "html", "drag", "focus", "clear", "logs", "dialog"];
const MANAGED: [&str; 9] = ["recruit", "preset", "connect", "dismiss", "role", "noteCreate", "portalCreate", "chatSay", "chatRecall"];

/// `--raw` escapes: `\xNN`, `\n`, `\r`, `\t`, `\e`, `\\` (letters case-insensitive); anything else is literal.
/// Own (benchmark 2026-11-20): `\n` is the Enter key (a carriage return), as in the old product: a line feed leaves the
/// text in the input box of Claude Code (it reads it as a new line), so `--raw "/clear\n"` never ran.
pub fn raw(value: &str) -> String {
    let (mut out, chars) = (String::new(), value.chars().collect::<Vec<_>>());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let e = chars[i + 1].to_ascii_lowercase();
            if e == 'x' && i + 3 < chars.len() && chars[i + 2].is_ascii_hexdigit() && chars[i + 3].is_ascii_hexdigit() {
                out.push(char::from_u32(u32::from_str_radix(&chars[i + 2..i + 4].iter().collect::<String>(), 16).unwrap()).unwrap());
                i += 4;
                continue;
            }
            if let Some(c) = match e { 'n' | 'r' => Some('\r'), 't' => Some('\t'), 'e' => Some('\x1b'), '\\' => Some('\\'), _ => None } { out.push(c); i += 2; continue; }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The request object the CLI sends, or the message it prints on refusal.
pub fn parse(args: &[String], terminal_id: Option<&str>) -> Result<Value, String> {
    let (method, rest) = args.split_first().map(|(m, r)| (m.as_str(), r)).unwrap_or(("", &[]));
    let mut request = Map::new();
    request.insert("method".into(), json!(method));
    if let Some(id) = terminal_id { request.insert("fromTerminalId".into(), json!(id)); }
    let done = |mut request: Map<String, Value>, pairs: Vec<(&str, Value)>| { for (k, v) in pairs { request.insert(k.into(), v); } Ok(Value::Object(request)) };
    if method == "capabilities" { return if rest.is_empty() { Ok(Value::Object(request)) } else { Err(HELP.into()) }; }
    // Own (BUGS #199): driven by `run` itself, in this process (never sent to the core).
    if method == "computer" { return if rest.is_empty() { Err(crate::computer::USAGE.into()) } else { done(request, vec![("args", json!(rest))]) }; }
    if terminal_id.is_none() { return Err("Run this command inside a Orkestri terminal".into()); }
    let a = |i: usize| json!(rest[i]);
    // Own (owner report 51/52, 2026-11-19): what an agent does with a linked portal's page, and one way to look at
    // anything linked to it. The page's side checks each action's arguments.
    if method == "portal" && rest.len() >= 2 && PORTAL_OPS.contains(&rest[0].as_str()) {
        // Own (owner request 2026-11-29, BUGS #396): `--file path` is that file's text (a long script for `eval`).
        let mut args = vec![];
        let mut given = rest[2..].iter();
        while let Some(x) = given.next() {
            args.push(if x == "--file" {
                let path = given.next().ok_or("Usage: portal <action> \"Portal\" [args] (an argument may be --file path)")?;
                std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?
            } else { x.clone() });
        }
        return done(request, vec![("op", a(0)), ("target", a(1)), ("args", json!(args))]);
    }
    if method == "see" && rest.len() == 1 { return done(request, vec![("target", a(0))]); }
    // Own (owner request 2026-11-20, BUGS #115): a file put on the canvas as a card linked to this terminal (its path made
    // absolute from the folder the command runs in), a web address as a portal, or a picture of the screen.
    if method == "open" || method == "shot" {
        let (args, name) = match rest { [a @ .., f, n] if f == "--name" => (a, Some(n)), _ => (rest, None) };
        let named = |mut pairs: Vec<(&'static str, Value)>| { pairs.extend(name.map(|n| ("name", json!(n)))); pairs };
        return match (method, args) {
            ("shot", []) => done(request, named(vec![])),
            ("open", [url]) if url.to_lowercase().starts_with("http://") || url.to_lowercase().starts_with("https://") => {
                let input = crate::management::parse("portalCreate", &[&["create".to_string()][..], rest].concat())?;
                done(request, vec![("method", json!("portalCreate")), ("input", Value::Object(input))])
            }
            ("open", [path]) => {
                let path = std::path::absolute(path).map_err(|e| format!("{path}: {e}"))?;
                done(request, named(vec![("target", json!(path.to_string_lossy()))]))
            }
            _ => Err("Usage: open <path|URL> [--name Name] | shot [--name Name]".into()),
        };
    }
    // Own (owner request 2026-11-29, BUGS #393): an installed app extension's window beside this terminal, on a file.
    if method == "app" {
        return match rest {
            [name] => done(request, vec![("target", json!(name))]),
            [name, file] => {
                let path = std::path::absolute(file).map_err(|e| format!("{file}: {e}"))?;
                done(request, vec![("target", json!(name)), ("file", json!(path.to_string_lossy()))])
            }
            _ => Err("Usage: app \"App\" [file] (an installed app extension: GridCraft, PhotoCraft, ...)".into()),
        };
    }
    // Own (owner request 2026-11-19, BUGS #66): the program of a linked app card. Own (BUGS #94): any op, answered by
    // the card's package (its controller or its program's bridge), which knows its ops and their arguments (its agents'
    // manual lists them); the folder the command runs from goes along, for a relative path.
    if method == "code" {
        let usage = "Usage: code \"Card\" <op> [args] (the ops are in the card's extension manual; any argument may be --file path)";
        let op = rest.get(1).filter(|o| !o.is_empty() && o.len() <= 64 && o.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).ok_or(usage)?;
        // Own (owner request 2026-11-19, BUGS #83): `--file path` is that file's text (JSON a shell would mangle).
        let mut args = vec![];
        let mut given = rest.iter().skip(2);
        while let Some(x) = given.next() {
            args.push(if x == "--file" {
                let path = given.next().ok_or(usage)?;
                std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?
            } else { x.clone() });
        }
        let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        return done(request, vec![("target", a(0)), ("op", json!(op)), ("args", json!(args)), ("cwd", json!(cwd))]);
    }
    // Own (owner request 2026-11-19, BUGS #75): the notebook cells linked to this terminal; code may come from a file.
    if method == "cell" {
        let usage = "Usage: cell new \"Cell\" [--after \"Cell\"] \"code\" | cell edit \"Cell\" \"code\" | cell run [--pipeline] \"Cell\" | cell read \"Cell\" (code may be --file path)";
        let code = |args: &[String]| match args {
            [c] => Ok(json!(c)),
            [f, path] if f == "--file" => std::fs::read_to_string(path).map(|c| json!(c)).map_err(|e| format!("{path}: {e}")),
            _ => Err(usage.to_string()),
        };
        let r = rest;
        return match (r.first().map(String::as_str), r.len()) {
            (Some("new"), 3..=6) => {
                let (after, tail) = if r[2] == "--after" && r.len() >= 5 { (Some(json!(r[3])), &r[4..]) } else { (None, &r[2..]) };
                let mut pairs = vec![("op", json!("new")), ("target", a(1)), ("code", code(tail)?)];
                pairs.extend(after.map(|x| ("after", x)));
                done(request, pairs)
            }
            (Some("edit"), 3..=4) => done(request, vec![("op", json!("edit")), ("target", a(1)), ("code", code(&r[2..])?)]),
            (Some("run"), 2) => done(request, vec![("op", json!("run")), ("target", a(1))]),
            (Some("run"), 3) if r[1] == "--pipeline" => done(request, vec![("op", json!("run")), ("target", a(2)), ("pipeline", json!(true))]),
            (Some("read"), 2) => done(request, vec![("op", json!("read")), ("target", a(1))]),
            _ => Err(usage.into()),
        };
    }
    // Own (owner request 2026-11-24, BUGS #194, #201): a linked list card (tasks, checklist, calendar): its JSON read, or
    // written whole (from a file when a shell would mangle it).
    if method == "card" {
        let usage = "Usage: card read \"Card\" | card write \"Card\" 'JSON' | card write \"Card\" --file path | card create checklist|tasks|calendar|apiClient|uptime|sketch|imageFlow \"Name\" | card rename \"Card\" \"New name\"";
        return match rest {
            // Own (owner request 2026-11-25, BUGS #275): a list card made beside this terminal and linked to it; a card renamed.
            [op, kind, name] if op == "create" => done(request, vec![("op", json!("create")), ("kind", json!(kind)), ("target", json!(name))]),
            [op, name, new] if op == "rename" => done(request, vec![("op", json!("rename")), ("target", json!(name)), ("name", json!(new))]),
            [op, name] if op == "read" => done(request, vec![("op", json!("read")), ("target", json!(name))]),
            [op, name, text] if op == "write" => done(request, vec![("op", json!("write")), ("target", json!(name)), ("json", json!(text))]),
            [op, name, flag, path] if op == "write" && flag == "--file" => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                done(request, vec![("op", json!("write")), ("target", json!(name)), ("json", json!(text))])
            }
            _ => Err(usage.into()),
        };
    }
    // Own (owner request 2026-11-20, BUGS #116): this terminal's drawing board; its SVG is read when it is sent (`svg`).
    if method == "draw" {
        let usage = "Usage: draw \"Board\" --svg file.svg (--svg - reads stdin)";
        let [_, flag, path] = rest else { return Err(usage.into()) };
        if flag != "--svg" { return Err(usage.into()); }
        return done(request, vec![("target", a(0)), ("svgFile", json!(path))]);
    }
    if method == "portal" && rest.first().is_some_and(|op| op != "create") { return Err(format!("Usage: portal <action> \"Portal\" [args]; actions: create {}", PORTAL_OPS.join(" "))); }
    if (method == "portal" && rest.first().map(String::as_str) == Some("create")) || (method == "note" && rest.first().map(String::as_str) == Some("create")) {
        let create = if method == "note" { "noteCreate" } else { "portalCreate" };
        let input = crate::management::parse(create, rest)?;
        return done(request, vec![("method", json!(create)), ("input", Value::Object(input))]);
    }
    if ["recruit", "preset", "connect", "dismiss", "role"].contains(&method) { return done(request, vec![("input", Value::Object(crate::management::parse(method, rest)?))]); }
    // The chat of this terminal: `say` answers the person, `recall` reads back a topic. A long answer may come from a file.
    if method == "say" || method == "recall" {
        let chat = if method == "say" { "chatSay" } else { "chatRecall" };
        let mut input = crate::management::parse(chat, rest)?;
        if let Some(file) = input.remove("file") {
            let text = std::fs::read(file.as_str().unwrap()).map_err(|e| e.to_string())?;
            input.insert("text".into(), json!(String::from_utf8_lossy(&text)));
        }
        return done(request, vec![("method", json!(chat)), ("input", Value::Object(input))]);
    }
    // Own (owner request 2026-12-16, BUGS #566): this terminal's panel (its "mod"), drawn by Orkestri over its screen.
    if method == "mod" {
        let usage = "Usage: mod 'JSON' | mod --file panel.json | mod off | mod help (the view library: rows, columns, icons, rings, charts, gradients, animations)  (simple JSON: {\"title\", \"tiles\": [{\"t\": \"Lint\", \"s\": \"pass|fail|warn|run|idle\", \"v\": \"detail\"}], \"progress\": 0.5, \"text\", \"items\": [{\"t\", \"s\"}]})";
        let text = match rest {
            [off] if off == "off" => return done(request, vec![("panel", Value::Null)]),
            [flag, path] if flag == "--file" => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
            [json] => json.clone(),
            _ => return Err(usage.into()),
        };
        let panel: Value = serde_json::from_str(&text).map_err(|e| format!("Not JSON ({e}). {usage}"))?;
        if !panel.is_object() || text.len() > 65536 { return Err(usage.into()); }
        return done(request, vec![("panel", panel)]);
    }
    // Own (owner request 2026-12-16, BUGS #581): the prompt of this terminal's role, read or rewritten by the agent itself.
    if method == "prompt" {
        let usage = "Usage: prompt  (prints your role's prompt) | prompt 'new prompt' | prompt --file prompt.md";
        let text = match rest {
            [] => return done(request, vec![]),
            [flag, path] if flag == "--file" => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
            [text] => text.clone(),
            _ => return Err(usage.into()),
        };
        if text.trim().is_empty() || text.len() > 262144 { return Err(usage.into()); }
        return done(request, vec![("prompt", json!(text))]);
    }
    if (method == "list" || method == "receive") && rest.is_empty() { return Ok(Value::Object(request)); }
    let op = rest.first().map(String::as_str);
    // Own (owner items 55/56, 2026-11-19): a part of a note, numbered; lines of it replaced by number; more of a screen.
    let count = |i: usize, usage: &str| rest[i].parse::<u64>().ok().filter(|n| *n > 0).map(|n| json!(n)).ok_or_else(|| format!("Usage: {usage}"));
    match (method, rest.len()) {
        ("note", 2..=4) if op == Some("read") => {
            let usage = "note read \"Note\" [first line] [line count]";
            let mut pairs = vec![("operation", a(0)), ("target", a(1))];
            if rest.len() > 2 { pairs.push(("offset", count(2, usage)?)); }
            if rest.len() > 3 { pairs.push(("limit", count(3, usage)?)); }
            return done(request, pairs);
        }
        ("note", 3) if op == Some("write") => return done(request, vec![("operation", a(0)), ("target", a(1)), ("content", a(2))]),
        ("note", 5) if op == Some("edit") && rest[2] == "--lines" => {
            let range: Vec<u64> = rest[3].split('-').map(|n| n.trim().parse().unwrap_or(0)).collect();
            let [from, to] = match range[..] { [n] => [n, n], [a, b] => [a, b], _ => [0, 0] };
            if from == 0 || to < from { return Err("Usage: note edit \"Note\" --lines 3-5 \"new text\" (lines as note read numbers them)".into()); }
            return done(request, vec![("operation", a(0)), ("target", a(1)), ("lines", json!([from, to])), ("replacement", a(4))]);
        }
        ("note", 4) if op == Some("edit") => return done(request, vec![("operation", a(0)), ("target", a(1)), ("content", a(2)), ("replacement", a(3))]),
        ("check", 1) => return done(request, vec![("target", a(0))]),
        ("check", 2) => return done(request, vec![("target", a(0)), ("lines", count(1, "check \"Name\" [lines]")?)]),
        ("wait" | "cancel", 1) => return done(request, vec![("requestId", a(0))]),
        ("reply", 2) => return done(request, vec![("requestId", a(0)), ("text", a(1))]),
        ("ask", 2) if op == Some("--batch") => {
            let messages: Value = serde_json::from_str(&rest[1]).map_err(|e| e.to_string())?;
            return done(request, vec![("method", json!("askBatch")), ("messages", messages)]);
        }
        ("ask", 3) if rest[1] == "--raw" => return done(request, vec![("target", a(0)), ("raw", json!(true)), ("text", json!(raw(&rest[2])))]),
        ("ask", 2) => return done(request, vec![("target", a(0)), ("text", a(1))]),
        ("ask", 3) if rest[2] == "--async" => return done(request, vec![("target", a(0)), ("text", a(1)), ("wait", json!(false))]),
        _ => {}
    }
    Err(HELP.into())
}

/// Own (BUGS #116): the SVG of `draw`, from file `path` or stdin (`-`), refused when a board would not keep it.
pub fn svg(path: &str) -> Result<String, String> {
    let svg = if path == "-" { let mut s = String::new(); std::io::stdin().read_to_string(&mut s).map(|_| s).map_err(|e| e.to_string())? } else { std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))? };
    if svg.len() > crate::board::MAX_SVG { return Err(format!("The SVG has {} bytes; a board keeps {} at most", svg.len(), crate::board::MAX_SVG)); }
    Ok(svg)
}

pub fn format(method: &str, result: &Value) -> String {
    let s = |v: &Value| v.as_str().map(str::to_string).unwrap_or_else(|| if v.is_null() { "undefined".into() } else { v.to_string() });
    if MANAGED.contains(&method) { return s(&result["body"]); }
    // Own (owner report 51, 2026-11-19): every answer is the fewest words an agent needs; JSON only where a script reads it.
    if method == "list" {
        let rows = |k: &str, f: &dyn Fn(&Value) -> String| { let r: Vec<String> = result[k].as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default(); if r.is_empty() { "-".to_string() } else { r.join(", ") } };
        let you = result["you"]["name"].as_str().unwrap_or("?");
        let mut listed = format!("You: {you}\nAgents: {}\nNotes: {}", rows("agents", &|t| format!("{}{}", s(&t["name"]), if crate::truthy(t.get("running")) { "" } else { " (stopped)" })),
            rows("notes", &|t| s(if t["displayName"].is_null() { &t["name"] } else { &t["displayName"] })));
        // Own (owner request 2026-11-18): linked portals and other linked items are listed too, when there are any.
        if result["portals"].as_array().is_some_and(|p| !p.is_empty()) { listed += &format!("\nPortals: {}", rows("portals", &|p| format!("{} ({})", s(&p["name"]), s(&p["url"])))); }
        // Own (BUGS #61): a group with its cards, which answer to these names.
        let members = |p: &Value| p["members"].as_array().map_or(String::new(), |m| format!(": {}", m.iter().map(s).collect::<Vec<_>>().join(", ")));
        // Own (BUGS #115): a file with its path, an image named so.
        let kind = |p: &Value| if p["path"].as_str().is_some_and(crate::host::facade::is_picture) { "image".into() } else { s(&p["kind"]) };
        let path = |p: &Value| p["path"].as_str().map_or(String::new(), |x| format!(": {x}"));
        if result["links"].as_array().is_some_and(|p| !p.is_empty()) { listed += &format!("\nLinked: {}", rows("links", &|p| format!("{} ({}{}{})", s(&p["name"]), kind(p), members(p), path(p)))); }
        return listed;
    }
    if ["open", "shot", "app", "mod", "prompt"].contains(&method) && result["text"].is_string() { return s(&result["text"]); }
    if ["check", "note", "see", "portal", "code", "cell", "draw", "card"].contains(&method) && result["text"].is_string() { return s(&result["text"]); }
    // A settled request: its answer alone; otherwise one line with its status (and the id to `wait` on).
    let one = |r: &Value| match r["status"].as_str() {
        Some("answered") => s(&r["output"]),
        Some(st @ ("queued" | "replied")) => format!("{st} {}", s(&r["requestId"])).trim_end_matches(" undefined").to_string(),
        Some("saved") => "saved".into(),
        Some("sent") => "sent".into(),
        Some("done") => format!("done after {} s", s(&r["seconds"])),
        Some(st) => format!("{st}: {}", s(&r["error"])),
        None => r.to_string(),
    };
    // A batch, or an `ask` of a group (BUGS #61): one line per terminal.
    if (method == "askBatch" || method == "ask") && let Some(rows) = result.as_array() { return rows.iter().map(|r| format!("[{}] {}", s(&r["name"]), one(r))).collect::<Vec<_>>().join("\n"); }
    if result.is_object() && result["status"].is_string() { return one(result); }
    serde_json::to_string_pretty(result).unwrap_or_default()
}

/// One request to the core at `address` and its answer's bytes, within `limit`.
fn exchange(address: &str, request: &Value, limit: Duration) -> Option<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (address, line) = (address.to_owned(), format!("{request}\n"));
    std::thread::spawn(move || {
        let bytes = (|| {
            let mut pipe = crate::pipe::connect(&address, Instant::now() + limit).ok()?;
            pipe.write_all(line.as_bytes()).ok()?;
            let mut bytes = vec![];
            pipe.read_to_end(&mut bytes).or_else(|e| if crate::pipe::broken(&e) { Ok(0) } else { Err(e) }).ok()?;
            Some(bytes)
        })();
        let _ = tx.send(bytes);
    });
    rx.recv_timeout(limit).ok().flatten()
}

fn foreign(address: &str) -> bool {
    let Some(hex) = crate::pipe::token_of(address) else { return true };
    !((8..=64).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Own (BUGS #138): a path given to the command in a WSL distro, as Windows names it (`wslpath -w`): `/mnt/c/x` is
/// `C:\x`, any other Linux path is in the distro's share `\\wsl.localhost\<distro>\...`; anything else stays (a relative
/// path is read from the folder the command runs in, which WSL gives it in Windows form).
pub fn windows_path(path: &str, distro: &str) -> String {
    let Some(rest) = path.strip_prefix('/') else { return path.to_owned() };
    let mut parts = rest.splitn(3, '/');
    if let (Some("mnt"), Some(drive)) = (parts.next(), parts.next()) && drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() {
        return format!("{}:\\{}", drive.to_ascii_uppercase(), parts.next().unwrap_or("").replace('/', "\\"));
    }
    format!("\\\\wsl.localhost\\{distro}\\{}", rest.replace('/', "\\"))
}

/// The arguments of a command run in WSL distro `distro`, with the paths among them as Windows names them: what `open`
/// opens, `draw`'s `--svg` and every `--file`.
fn from_wsl(args: &[String], distro: &str) -> Vec<String> {
    args.iter().enumerate().map(|(i, a)| {
        let path = (i == 1 && args[0] == "open") || (i > 0 && ["--svg", "--file"].contains(&args[i - 1].as_str()));
        if path { windows_path(a, distro) } else { a.clone() }
    }).collect()
}

/// Runs the command with the terminal's environment; prints like the JS CLI and returns its exit code.
pub fn run(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> i32 {
    // A terminal in WSL names its distro (WSLENV carries it to this Windows program).
    let args = &match env("WSL_DISTRO_NAME").filter(|d| !d.is_empty()) { Some(d) => from_wsl(args, &d), None => args.to_vec() };
    let method = args.first().map(String::as_str).unwrap_or("");
    if ["", "help", "--help", "-h"].contains(&method) { println!("{HELP}"); return 0; }
    // Own (owner request 2026-12-16, BUGS #579): the view library of the panels, for the agent to read.
    if method == "mod" && args.get(1).is_some_and(|a| a == "help") { println!("{}", include_str!("mod_reference.md")); return 0; }
    let fail = |m: &str| { eprintln!("{m}"); 1 };
    // Own (owner request 2026-11-24, BUGS #199): the computer is driven here, in the agent's own session.
    if method == "computer" {
        // Own (BUGS #239): the core says first whether the owner allows it (a core that cannot be reached does not stop it).
        if let (Some(address), Some(id)) = (env("ORKESTRI_PIPE").filter(|a| !a.is_empty() && !foreign(a)), env("ORKESTRI_TERMINAL_ID")) {
            let refused = exchange(&address, &json!({ "method": "computer", "fromTerminalId": id, "args": &args[1..] }), Duration::from_secs(5))
                .and_then(|bytes| serde_json::from_slice::<Value>(bytes.split(|b| *b == b'\n').next()?).ok())
                .filter(|r| r["ok"] == false);
            if let Some(r) = refused {
                return fail(&format!("error: {}", r["error"].as_str().unwrap_or("not allowed")));
            }
        }
        return match crate::computer::run(&args[1..]) { Ok(text) => { println!("{text}"); 0 } Err(e) => fail(&e) };
    }
    let mut request = match parse(args, env("ORKESTRI_TERMINAL_ID").as_deref()) { Ok(r) => r, Err(e) => return fail(&e) };
    if let Some(path) = request.as_object_mut().and_then(|r| r.remove("svgFile")) {
        match svg(path.as_str().unwrap_or("")) { Ok(text) => request["svg"] = json!(text), Err(e) => return fail(&e) }
    }
    let Some(address) = env("ORKESTRI_PIPE").filter(|a| !a.is_empty()) else { return fail("Run this command inside a Orkestri terminal") };
    if foreign(&address) { return fail("Refusing a foreign core endpoint"); }
    let method = request["method"].as_str().unwrap().to_string();
    let limit = Duration::from_millis(match method.as_str() { "ask" | "askBatch" | "wait" | "receive" | "cell" | "recruit" => 310_000, "portal" | "see" | "code" | "draw" => 60_000, _ => 15_000 });
    let (tx, rx) = std::sync::mpsc::channel();
    let line = format!("{request}\n");
    std::thread::spawn(move || {
        let outcome = (|| -> std::io::Result<Vec<u8>> {
            let mut pipe = crate::pipe::connect(&address, Instant::now() + limit)?;
            pipe.write_all(line.as_bytes())?;
            let mut bytes = vec![];
            pipe.read_to_end(&mut bytes).or_else(|e| if crate::pipe::broken(&e) { Ok(0) } else { Err(e) })?;
            Ok(bytes)
        })();
        let _ = tx.send(outcome);
    });
    let bytes = match rx.recv_timeout(limit) {
        Err(_) => return 1,
        Ok(Err(_)) => return fail("Orkestri core unavailable"),
        Ok(Ok(bytes)) => bytes,
    };
    // Exactly one well-formed reply frame; a reply-less, partial or second frame is a failure.
    let mut code = 1;
    let mut replies = 0;
    let (lines, partial) = match bytes.iter().rposition(|b| *b == b'\n') { Some(end) => (&bytes[..end], &bytes[end + 1..]), None => (&bytes[..0], &bytes[..]) };
    for frame in lines.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        replies += 1;
        let reply: Option<Value> = serde_json::from_slice(frame).ok();
        let ok = reply.as_ref().and_then(|r| r.get("ok")).and_then(Value::as_bool);
        let Some(reply) = reply.filter(|r| ok.is_some() && (ok == Some(false) || r.get("result").is_some())).filter(|_| replies == 1) else { return 1 };
        // A refusal prints its reason alone (the exit code says it failed).
        println!("{}", if ok == Some(true) { format(&method, &reply["result"]) } else { reply["error"].as_str().map_or_else(|| reply.to_string(), |e| format!("error: {e}")) });
        let failed = |v: &Value| ["timedOut", "cancelled", "failed"].contains(&v["status"].as_str().unwrap_or(""));
        code = if ok == Some(true) && !failed(&reply["result"]) && !reply["result"].as_array().is_some_and(|a| a.iter().any(failed)) { 0 } else { 1 };
    }
    if !partial.is_empty() || replies == 0 { return 1; }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "00000000-0000-4000-8000-000000000001";
    fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }
    fn p(a: &[&str], id: Option<&str>) -> Result<Value, String> { parse(&v(a), id) }

    #[test]
    fn note_and_portal_creation_parse_with_bounded_flags() {
        assert_eq!(p(&["note", "create", "hello", "--name", "N"], Some(A)).unwrap(), json!({ "method": "noteCreate", "fromTerminalId": A, "input": { "content": "hello", "name": "N" } }));
        assert_eq!(p(&["portal", "create", "http://127.0.0.1/", "--name", "P"], Some(A)).unwrap()["input"], json!({ "url": "http://127.0.0.1/", "name": "P" }));
        for args in [&["note", "create"][..], &["note", "create", "x", "--name", "A", "--name", "B"], &["portal", "delete", "x"], &["portal", "create", "x", "--path", "/arbitrary"]] {
            assert!(p(args, Some(A)).is_err(), "{args:?}");
        }
    }

    #[test]
    fn mod_parses_a_panel_or_off() {
        assert_eq!(p(&["mod", r#"{"tiles":[{"t":"Lint","s":"fail"}]}"#], Some(A)).unwrap(), json!({ "method": "mod", "fromTerminalId": A, "panel": { "tiles": [{ "t": "Lint", "s": "fail" }] } }));
        assert_eq!(p(&["mod", "off"], Some(A)).unwrap()["panel"], Value::Null);
        // BUGS #581: read with no argument, rewritten with one.
        assert_eq!(p(&["prompt"], Some(A)).unwrap(), json!({ "method": "prompt", "fromTerminalId": A }));
        assert_eq!(p(&["prompt", "Review only"], Some(A)).unwrap()["prompt"], "Review only");
        for bad in [&["prompt", " "][..], &["prompt", "a", "b"]] { assert!(p(bad, Some(A)).is_err(), "{bad:?}"); }
        for bad in [&["mod"][..], &["mod", "not json"], &["mod", "[1]"], &["mod", "a", "b"]] { assert!(p(bad, Some(A)).is_err(), "{bad:?}"); }
    }

    #[test]
    fn say_and_recall_parse_into_chat_routes() {
        let t = Some("T");
        assert_eq!(p(&["say", "Oi! Em que posso ajudar?"], t).unwrap(), json!({ "method": "chatSay", "fromTerminalId": "T", "input": { "text": "Oi! Em que posso ajudar?" } }));
        assert_eq!(p(&["say", "lendo", "--progress"], t).unwrap()["input"], json!({ "text": "lendo", "progress": "1" }));
        assert_eq!(p(&["say", "--progress", "lendo", "--thread", "green"], t).unwrap()["input"], json!({ "progress": "1", "text": "lendo", "thread": "green" }));
        assert_eq!(p(&["recall", "blue", "--turns", "5"], t).unwrap(), json!({ "method": "chatRecall", "fromTerminalId": "T", "input": { "thread": "blue", "turns": "5" } }));
        for bad in [&["say"][..], &["say", "--thread", "blue"], &["say", "a", "--colour", "x"], &["recall"], &["recall", "--turns", "3"]] { assert!(p(bad, t).is_err(), "{bad:?}"); }
        assert!(p(&["say", "oi"], None).unwrap_err().contains("inside a Orkestri terminal"));
    }

    #[test]
    fn help_and_refusals_name_the_own_product() {
        let e = p(&["nonsense"], Some(A)).unwrap_err();
        assert!(e.starts_with("Orkestri: ") && !e.to_lowercase().contains(&crate::old_name()));
        let e = p(&["list"], None).unwrap_err();
        assert!(e.contains("Orkestri terminal") && !e.to_lowercase().contains(&crate::old_name()));
        assert_eq!(p(&["receive"], Some(A)).unwrap(), json!({ "method": "receive", "fromTerminalId": A }));
        assert_eq!(p(&["capabilities"], None).unwrap(), json!({ "method": "capabilities" }));
    }

    // Bugs 51/52 (owner, 2026-11-19): a portal's page and anything linked are reached by name; a wrong action gets a
    // short usage, not the whole help.
    #[test]
    fn portal_actions_and_see_parse() {
        assert_eq!(p(&["portal", "fill", "Docs", "e2", "a@b.c"], Some(A)).unwrap(), json!({ "method": "portal", "fromTerminalId": A, "op": "fill", "target": "Docs", "args": ["e2", "a@b.c"] }));
        assert_eq!(p(&["portal", "snapshot", "Docs"], Some(A)).unwrap()["args"], json!([]));
        assert_eq!(p(&["see", "Área 1"], Some(A)).unwrap(), json!({ "method": "see", "fromTerminalId": A, "target": "Área 1" }));
        let e = p(&["portal", "delete", "Docs"], Some(A)).unwrap_err();
        assert!(e.starts_with("Usage: portal <action>") && e.contains("snapshot") && e.len() < 250, "{e}");
        assert!(p(&["portal", "snapshot"], Some(A)).is_err());
        assert_eq!(p(&["portal", "create", "http://127.0.0.1/"], Some(A)).unwrap()["method"], "portalCreate");
    }

    // BUGS #115 (owner, 2026-11-20): a file opened on the canvas by its absolute path, a web address as a portal, a picture
    // of the screen; a wrong form is refused before anything is sent.
    #[test]
    fn open_and_shot_parse() {
        let dir = crate::temp_dir("open-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shot.png");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_string_lossy().to_string();
        assert_eq!(p(&["open", &path], Some(A)).unwrap(), json!({ "method": "open", "fromTerminalId": A, "target": path }));
        assert_eq!(p(&["open", &path, "--name", "Tela"], Some(A)).unwrap()["name"], "Tela");
        let relative = p(&["open", "Cargo.toml"], Some(A)).unwrap()["target"].as_str().unwrap().to_string();
        assert_eq!(relative, std::env::current_dir().unwrap().join("Cargo.toml").to_string_lossy());
        assert_eq!(p(&["open", "https://example.com/a", "--name", "Docs"], Some(A)).unwrap(), json!({ "method": "portalCreate", "fromTerminalId": A, "input": { "url": "https://example.com/a", "name": "Docs" } }));
        assert_eq!(p(&["shot"], Some(A)).unwrap(), json!({ "method": "shot", "fromTerminalId": A }));
        assert_eq!(p(&["shot", "--name", "Tela"], Some(A)).unwrap()["name"], "Tela");
        for bad in [&["open"][..], &["open", &path, "--name"], &["open", &path, "extra"], &["shot", "x"], &["shot", "--name"]] {
            assert!(p(bad, Some(A)).unwrap_err().starts_with("Usage: open"), "{bad:?}");
        }
        assert_eq!(format("open", &json!({ "text": "opened \"shot.png\"" })), "opened \"shot.png\"");
    }

    // Item 66 (owner, 2026-11-19): a linked VSCodium card driven by name. Item 94: any op word, the arguments as given
    // (the card's package checks them) and the folder the command runs from.
    #[test]
    fn code_actions_parse() {
        let opened = p(&["code", "VSCodium", "open", "src/main.rs:42"], Some(A)).unwrap();
        assert_eq!((opened["method"].clone(), opened["target"].clone(), opened["op"].clone()), (json!("code"), json!("VSCodium"), json!("open")));
        assert_eq!((opened["args"].clone(), opened["cwd"].clone()), (json!(["src/main.rs:42"]), json!(std::env::current_dir().unwrap().to_string_lossy())));
        assert_eq!(p(&["code", "V", "open", "C:\\x\\a.rs:3:4"], Some(A)).unwrap()["args"], json!(["C:\\x\\a.rs:3:4"]));
        assert_eq!(p(&["code", "V", "run", "editor.action.formatDocument", "{\"a\":1}"], Some(A)).unwrap()["args"], json!(["editor.action.formatDocument", "{\"a\":1}"]));
        assert_eq!(p(&["code", "V", "problems"], Some(A)).unwrap()["args"], json!([]));
        assert_eq!(p(&["code", "V", "my-op_2", "x"], Some(A)).unwrap()["op"], "my-op_2");
        for bad in [&["code", "V"][..], &["code"], &["code", "V", "two words"], &["code", "V", ""], &["code", "V", "run", "--file"]] {
            assert!(p(bad, Some(A)).unwrap_err().starts_with("Usage: code"), "{bad:?}");
        }
        // Item 83: n8n's card; `--file path` is the file's text.
        let file = crate::temp_dir("code-cli").join("wf.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{\"name\":\"Olá\"}").unwrap();
        let path = file.to_string_lossy().to_string();
        assert_eq!(p(&["code", "n8n", "create", "--file", &path], Some(A)).unwrap()["args"], json!(["{\"name\":\"Olá\"}"]));
        assert_eq!(p(&["code", "n8n", "run", "Soma", "--file", &path], Some(A)).unwrap()["args"], json!(["Soma", "{\"name\":\"Olá\"}"]));
        assert_eq!(p(&["code", "n8n", "workflows"], Some(A)).unwrap()["op"], "workflows");
        assert_eq!(p(&["code", "n8n", "executions", "12"], Some(A)).unwrap()["args"], json!(["12"]));
        assert!(p(&["code", "n8n", "create", "--file", "C:\\nowhere\\wf.json"], Some(A)).unwrap_err().contains("wf.json"));
    }

    // BUGS #75 (owner, 2026-11-19): notebook cells made, edited, run (alone or as a pipeline) and read by name.
    #[test]
    fn cell_actions_parse() {
        assert_eq!(p(&["cell", "new", "Load", "x = 1"], Some(A)).unwrap(), json!({ "method": "cell", "fromTerminalId": A, "op": "new", "target": "Load", "code": "x = 1" }));
        assert_eq!(p(&["cell", "new", "Show", "--after", "Load", "print(x)"], Some(A)).unwrap()["after"], "Load");
        let file = crate::temp_dir("cell-cli").join("c.py");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "a = 1\nb = 2\n").unwrap();
        let path = file.to_string_lossy().to_string();
        assert_eq!(p(&["cell", "new", "F", "--after", "Load", "--file", &path], Some(A)).unwrap()["code"], "a = 1\nb = 2\n");
        assert_eq!(p(&["cell", "edit", "F", "--file", &path], Some(A)).unwrap()["code"], "a = 1\nb = 2\n");
        assert_eq!(p(&["cell", "edit", "Load", "y"], Some(A)).unwrap()["op"], "edit");
        assert_eq!(p(&["cell", "run", "Load"], Some(A)).unwrap(), json!({ "method": "cell", "fromTerminalId": A, "op": "run", "target": "Load" }));
        assert_eq!(p(&["cell", "run", "--pipeline", "Load"], Some(A)).unwrap()["pipeline"], true);
        assert_eq!(p(&["cell", "read", "Load"], Some(A)).unwrap()["op"], "read");
        for bad in [&["cell"][..], &["cell", "new", "N"], &["cell", "new", "N", "--after", "L"], &["cell", "run"], &["cell", "run", "--x", "N"], &["cell", "edit", "N"], &["cell", "delete", "N"]] {
            assert!(p(bad, Some(A)).unwrap_err().starts_with("Usage: cell"), "{bad:?}");
        }
        assert!(p(&["cell", "new", "N", "--file", "C:\\nowhere\\x.py"], Some(A)).unwrap_err().contains("x.py"));
        assert_eq!(format("cell", &json!({ "text": "created cell \"Load\"" })), "created cell \"Load\"");
    }

    // BUGS #116 (owner, 2026-11-20): a board drawn from an SVG file; a wrong form, a missing file or an SVG a board would
    // not keep is refused before anything is sent.
    #[test]
    fn draw_parses_an_svg_file() {
        let dir = crate::temp_dir("draw-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("b.svg");
        std::fs::write(&file, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>").unwrap();
        let path = file.to_string_lossy().to_string();
        assert_eq!(p(&["draw", "Fluxo", "--svg", &path], Some(A)).unwrap(), json!({ "method": "draw", "fromTerminalId": A, "target": "Fluxo", "svgFile": path }));
        assert_eq!(svg(&path).unwrap(), "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>");
        for bad in [&["draw", "Fluxo"][..], &["draw", "Fluxo", "--png", &path], &["draw", "--svg", &path], &["draw", "Fluxo", "--svg", &path, "x"]] {
            assert!(p(bad, Some(A)).unwrap_err().starts_with("Usage: draw"), "{bad:?}");
        }
        assert!(svg("C:\\nowhere\\b.svg").unwrap_err().contains("b.svg"));
        std::fs::write(&file, "x".repeat(crate::board::MAX_SVG + 1)).unwrap();
        assert!(svg(&path).unwrap_err().contains("at most"));
        assert_eq!(format("draw", &json!({ "text": "created board \"Fluxo\"" })), "created board \"Fluxo\"");
    }

    // Own (BUGS #138): in a WSL terminal the paths the command is given are Linux paths; the app reads Windows ones.
    #[test]
    fn paths_from_a_wsl_terminal_are_named_as_windows_names_them() {
        assert_eq!(windows_path("/mnt/c/work/a b/x.png", "Ubuntu"), r"C:\work\a b\x.png");
        assert_eq!(windows_path("/mnt/d", "Ubuntu"), r"D:\");
        assert_eq!(windows_path("/home/a/b.svg", "Ubuntu"), r"\\wsl.localhost\Ubuntu\home\a\b.svg");
        assert_eq!(windows_path("/mnt/wsl/x", "Ubuntu"), r"\\wsl.localhost\Ubuntu\mnt\wsl\x");
        for kept in ["x.png", "sub/x.png", "-", "https://example.com/a", r"C:\x"] { assert_eq!(windows_path(kept, "Ubuntu"), kept); }
        let args = v(&["draw", "B", "--svg", "/tmp/b.svg"]);
        assert_eq!(from_wsl(&args, "U"), v(&["draw", "B", "--svg", r"\\wsl.localhost\U\tmp\b.svg"]));
        assert_eq!(from_wsl(&v(&["open", "/mnt/c/x.png", "--name", "/x"]), "U"), v(&["open", r"C:\x.png", "--name", "/x"]));
        assert_eq!(from_wsl(&v(&["cell", "new", "C", "--file", "/mnt/c/c.py"]), "U"), v(&["cell", "new", "C", "--file", r"C:\c.py"]));
        assert_eq!(from_wsl(&v(&["note", "write", "N", "/mnt/c/x"]), "U"), v(&["note", "write", "N", "/mnt/c/x"]), "text is not a path");
    }

    // Items 55/56 (owner, 2026-11-19): a numbered part of a note, an edit by line number, more lines of a screen.
    #[test]
    fn note_parts_line_edits_and_check_lines_parse() {
        assert_eq!(p(&["note", "read", "N", "40", "20"], Some(A)).unwrap(), json!({ "method": "note", "fromTerminalId": A, "operation": "read", "target": "N", "offset": 40, "limit": 20 }));
        assert_eq!(p(&["note", "read", "N", "7"], Some(A)).unwrap()["offset"], 7);
        assert!(p(&["note", "read", "N"], Some(A)).unwrap().get("offset").is_none());
        assert_eq!(p(&["note", "edit", "N", "--lines", "3-5", "x"], Some(A)).unwrap(), json!({ "method": "note", "fromTerminalId": A, "operation": "edit", "target": "N", "lines": [3, 5], "replacement": "x" }));
        assert_eq!(p(&["note", "edit", "N", "--lines", "4", ""], Some(A)).unwrap()["lines"], json!([4, 4]));
        assert_eq!(p(&["note", "edit", "N", "old", "new"], Some(A)).unwrap()["content"], "old");
        assert_eq!(p(&["check", "B", "120"], Some(A)).unwrap(), json!({ "method": "check", "fromTerminalId": A, "target": "B", "lines": 120 }));
        for bad in [&["note", "read", "N", "x"][..], &["note", "read", "N", "0"], &["note", "edit", "N", "--lines", "5-3", "x"], &["note", "edit", "N", "--lines", "a", "x"], &["check", "B", "-1"]] {
            assert!(p(bad, Some(A)).unwrap_err().starts_with("Usage: "), "{bad:?}");
        }
    }

    #[test]
    fn ask_forms_and_raw_escapes() {
        assert_eq!(p(&["ask", "B", "--raw", "2\\n\\x41\\E\\q"], Some(A)).unwrap()["text"], "2\rA\x1b\\q");
        assert_eq!(p(&["ask", "B", "--raw", "/clear\\n"], Some(A)).unwrap()["text"], "/clear\r", "\\n is Enter");
        assert_eq!(p(&["ask", "B", "hi", "--async"], Some(A)).unwrap()["wait"], false);
        assert_eq!(p(&["ask", "--batch", "{\"B\":\"m\"}"], Some(A)).unwrap()["method"], "askBatch");
        assert!(p(&["ask", "--batch", "{"], Some(A)).is_err());
        assert_eq!(p(&["reply", "id", "text"], Some(A)).unwrap(), json!({ "method": "reply", "fromTerminalId": A, "requestId": "id", "text": "text" }));
    }

    #[test]
    fn format_outputs() {
        assert_eq!(format("list", &json!({ "you": { "name": "Me" }, "agents": [{ "name": "B", "running": true }, { "name": "C" }], "notes": [] })), "You: Me\nAgents: B, C (stopped)\nNotes: -");
        assert_eq!(format("list", &json!({ "you": { "name": "Me" }, "agents": [], "notes": [{ "name": "plano" }], "portals": [{ "name": "Docs", "url": "https://d.invalid/" }], "links": [{ "name": "Area 1", "kind": "region" }] })),
            "You: Me\nAgents: -\nNotes: plano\nPortals: Docs (https://d.invalid/)\nLinked: Area 1 (region)");
        // BUGS #61: a linked group with the names of its cards.
        assert_eq!(format("list", &json!({ "you": { "name": "Me" }, "agents": [], "notes": [], "links": [{ "name": "Equipe", "kind": "group", "members": ["Beta", "plano"] }] })),
            "You: Me\nAgents: -\nNotes: -\nLinked: Equipe (group: Beta, plano)");
        // BUGS #115: a file with its path, an image named so, a missing file without one.
        assert_eq!(format("list", &json!({ "you": { "name": "Me" }, "agents": [], "notes": [], "links": [{ "name": "shot.png", "kind": "file", "path": "C:\\a\\shot.PNG" },
            { "name": "r.pdf", "kind": "file", "path": "C:\\a\\r.pdf" }, { "name": "gone.txt", "kind": "file", "path": null }] })),
            "You: Me\nAgents: -\nNotes: -\nLinked: shot.png (image: C:\\a\\shot.PNG), r.pdf (file: C:\\a\\r.pdf), gone.txt (file)");
        assert_eq!(format("recruit", &json!({ "status": 200, "body": "created" })), "created");
        // Bug 51 (owner, 2026-11-19): short answers, one line each.
        assert_eq!(format("ask", &json!({ "status": "queued", "requestId": "x" })), "queued x");
        assert_eq!(format("ask", &json!({ "status": "answered", "output": "yes", "requestId": "x" })), "yes");
        assert_eq!(format("ask", &json!({ "status": "failed", "error": "Not delivered: the terminal is not running" })), "failed: Not delivered: the terminal is not running");
        assert_eq!(format("reply", &json!({ "status": "replied", "requestId": "x" })), "replied x");
        assert_eq!(format("note", &json!({ "status": "saved" })), "saved");
        assert_eq!(format("askBatch", &json!([{ "name": "B", "status": "answered", "output": "ok" }, { "name": "C", "status": "timedOut", "error": "no reply" }])), "[B] ok\n[C] timedOut: no reply");
    }

    // transport.test.cjs (second case): a reply-less, partial or malformed reply never reports success.
    #[test]
    fn cli_refuses_empty_partial_and_malformed_replies() {
        for reply in ["", "{\"ok\":true", "{}\n", "{\"ok\":true}\n"] {
            let address = crate::pipe::address_of(&crate::hex(&crate::random_bytes(6)));
            let mut listener = crate::pipe::Listener::bind(&address).unwrap();
            let reply = reply.to_string();
            let server = std::thread::spawn(move || {
                let conn = listener.accept().unwrap();
                while conn.available().unwrap_or(0) == 0 { std::thread::sleep(Duration::from_millis(5)); }
                conn.write_all(reply.as_bytes()).unwrap();
            });
            let addr = address.clone();
            assert_eq!(run(&v(&["capabilities"]), &move |k| (k == "ORKESTRI_PIPE").then(|| addr.clone())), 1);
            server.join().unwrap();
        }
    }
}
