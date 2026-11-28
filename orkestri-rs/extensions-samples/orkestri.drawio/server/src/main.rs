//! draw.io in an Orkestri card (the package README): one small program with two roles, no dependency.
//!
//! `drawio serve <port> <token> <draw.io> <data> <page>`, the app Orkestri starts while a draw.io card exists, on
//! 127.0.0.1 only: draw.io's own files (the official `draw.war`, unpacked by Orkestri at install) under `/drawio/`, the
//! card's page (`page/`) at `/`, each card's diagram file (`/orkestri/doc`, `/orkestri/save`), and the agents' ops handed
//! to the card's page, which waits for them (`/orkestri/next`, `/orkestri/answer`).
//!
//! `drawio op <op> [args]`, Orkestri's controller, run once per `orkestri code "<card>" <op>` with the card in ORKESTRI_*
//! variables: it reads and writes the agent's files (relative to ORKESTRI_CWD) and asks the card's page the rest.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.first().map(String::as_str) {
        Some("serve") if args.len() == 6 => serve(&args[1..]).map(|_| vec![]),
        Some("op") if args.len() > 1 => control(&args[1], &args[2..]),
        _ => Err("Usage: drawio serve <port> <token> <draw.io folder> <data folder> <page folder> | drawio op <op> [args]".into()),
    };
    match done {
        Ok(out) => drop(std::io::stdout().write_all(&out)),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

// ---- the controller ------------------------------------------------------------------------------------------------

const KINDS: [&str; 5] = [".drawio", ".dio", ".xml", ".png", ".svg"];

fn var(name: &str) -> R<String> {
    std::env::var(name).map_err(|_| format!("{name} is not set: this runs through `orkestri code`"))
}

fn control(op: &str, args: &[String]) -> R<Vec<u8>> {
    let (card, cwd, data) = (var("ORKESTRI_CARD")?, std::env::var("ORKESTRI_CWD").unwrap_or_default(), var("ORKESTRI_DATA")?);
    let path = |p: &str| if Path::new(p).is_absolute() { PathBuf::from(p) } else { Path::new(&cwd).join(p) };
    match (op, args) {
        // The card's file becomes this one (`open` shows it, `save` writes the diagram there): a page knows no paths.
        ("open" | "save", [file]) => {
            let f = path(file);
            if !KINDS.iter().any(|k| f.to_string_lossy().to_lowercase().ends_with(k)) {
                return Err(format!("{file}: a diagram is a .drawio, .dio, .xml, .png or .svg file"));
            }
            // What the card holds goes to its own file first (a change not saved yet would land in the new one).
            ask("save", &[])?;
            assign(Path::new(&data), &card, &f)?;
            ask(op, &[f.to_string_lossy().into_owned()])
        }
        ("open", _) => Err("Usage: open <file>".into()),
        ("export", [format, file]) if ["png", "svg", "pdf"].contains(&format.as_str()) => {
            let bytes = ask("export", &[format.clone()])?;
            let f = path(file);
            std::fs::write(&f, &bytes).map_err(|e| format!("{}: {e}", f.display()))?;
            Ok(format!("exported {} ({} bytes)", f.display(), bytes.len()).into_bytes())
        }
        ("export", _) => Err("Usage: export png|svg|pdf <file>".into()),
        // An argument that names a file is that file (a command line holds 32 K characters at most; a PNG is binary).
        ("load" | "add" | "mermaid" | "csv", [arg]) if !arg.contains('\n') && path(arg).is_file() => {
            let f = path(arg);
            let bytes = std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?;
            let text = if bytes.starts_with(b"\x89PNG") { format!("data:image/png;base64,{}", base64(&bytes)) } else { String::from_utf8_lossy(&bytes).into_owned() };
            ask(op, &[text])
        }
        ("load", [arg]) if !arg.trim_start().starts_with('<') => Err(format!("{arg}: no such file (load takes a file or diagram XML)")),
        _ => ask(op, args),
    }
}

/// Card `card`'s diagram is `file` from now on (`<data>/cards/<card>.txt`).
fn assign(data: &Path, card: &str, file: &Path) -> R<()> {
    if !valid(card) {
        return Err(format!("invalid card {card:?}"));
    }
    std::fs::create_dir_all(data.join("cards")).map_err(|e| e.to_string())?;
    std::fs::write(data.join("cards").join(format!("{card}.txt")), file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())
}

/// Op `op` asked of the card's page through the server (`/orkestri/op`): its answer, or why it failed.
fn ask(op: &str, args: &[String]) -> R<Vec<u8>> {
    let (port, token, card) = (var("ORKESTRI_PORT")?, var("ORKESTRI_TOKEN")?, var("ORKESTRI_CARD")?);
    let body = std::iter::once(op).chain(args.iter().map(String::as_str)).collect::<Vec<_>>().join("\0");
    let mut s = TcpStream::connect(("127.0.0.1", port.parse::<u16>().map_err(|e| e.to_string())?)).map_err(|e| format!("draw.io is not running: {e}"))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(29)));
    write!(s, "POST /orkestri/op?card={} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Orkestri-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", pct(&card), body.len())
        .and_then(|_| s.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
    let mut all = vec![];
    s.read_to_end(&mut all).map_err(|e| e.to_string())?;
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").ok_or("draw.io answered nothing")?;
    let ok = all.starts_with(b"HTTP/1.1 200 ");
    let answer = all.split_off(at + 4);
    if ok { Ok(answer) } else { Err(String::from_utf8_lossy(&answer).into_owned()) }
}

// ---- the server ----------------------------------------------------------------------------------------------------

struct Op {
    id: u64,
    card: String,
    json: String,
}

/// Ops waiting for their card's page, the pages' answers, and when each card's page last asked for ops.
#[derive(Default)]
struct Waiting {
    ops: Vec<Op>,
    answers: HashMap<u64, (bool, Vec<u8>)>,
    seen: HashMap<String, Instant>,
    next: u64,
}

struct Server {
    port: u16,
    token: String,
    web: PathBuf,
    data: PathBuf,
    page: PathBuf,
    lang: String,
    wait: Mutex<Waiting>,
    signal: Condvar,
}

struct Req {
    method: String,
    path: String,
    query: HashMap<String, String>,
    raw_query: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

type Res = (&'static str, Vec<(&'static str, String)>, Vec<u8>);

/// draw.io reaches nothing outside this server (no font, no service, no telemetry): offline by rule, not by chance.
const CSP: &str = "default-src 'self' data: blob: 'unsafe-inline' 'unsafe-eval'";

fn serve(a: &[String]) -> R<()> {
    let port: u16 = a[0].parse().map_err(|_| "invalid port")?;
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let lang = std::env::var("ORKESTRI_LANG").unwrap_or_default();
    let s = Arc::new(Server { port, token: a[1].clone(), web: a[2].clone().into(), data: a[3].clone().into(), page: a[4].clone().into(), lang, wait: Default::default(), signal: Condvar::new() });
    for stream in listener.incoming().flatten() {
        let s = s.clone();
        std::thread::spawn(move || connection(&s, stream));
    }
    Ok(())
}

fn connection(s: &Server, stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let Ok(mut out) = stream.try_clone() else { return };
    let mut input = BufReader::new(stream);
    while let Some(req) = request(&mut input) {
        let (status, headers, body) = route(s, &req);
        let close = req.headers.get("connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));
        let mut head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len());
        headers.iter().for_each(|(k, v)| head.push_str(&format!("{k}: {v}\r\n")));
        head.push_str(if close { "Connection: close\r\n\r\n" } else { "\r\n" });
        let body = if req.method == "HEAD" { &[][..] } else { &body[..] };
        if out.write_all(head.as_bytes()).and_then(|_| out.write_all(body)).is_err() || close {
            return;
        }
    }
}

fn request(input: &mut BufReader<TcpStream>) -> Option<Req> {
    let mut line = String::new();
    if input.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut words = line.split_whitespace();
    let (method, target) = (words.next()?.to_owned(), words.next()?.to_owned());
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if input.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let Some((k, v)) = h.trim_end().split_once(':') else { break };
        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
    }
    let len: usize = headers.get("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
    if len > 256 << 20 {
        return None;
    }
    let mut body = vec![0; len];
    input.read_exact(&mut body).ok()?;
    let (path, raw_query) = target.split_once('?').unwrap_or((&target, ""));
    let query = raw_query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (unpct(k, true), unpct(v, true))).collect();
    Some(Req { method, path: unpct(path, false), query, raw_query: raw_query.to_owned(), headers, body })
}

fn text(status: &'static str, t: impl Into<String>) -> Res {
    (status, vec![("Content-Type", "text/plain; charset=utf-8".into())], t.into().into_bytes())
}

fn route(s: &Server, r: &Req) -> Res {
    if r.path == "/orkestri/health" {
        return text("200 OK", "ok");
    }
    // Only this address: a page of another site renamed to 127.0.0.1, or posting here, is refused.
    let me = [format!("127.0.0.1:{}", s.port), format!("localhost:{}", s.port)];
    let host = r.headers.get("host").is_some_and(|h| me.contains(h));
    if !host || !r.headers.get("origin").is_none_or(|o| me.iter().any(|m| *o == format!("http://{m}"))) {
        return text("403 Forbidden", "forbidden");
    }
    let get = r.method == "GET" || r.method == "HEAD";
    match (get, r.path.as_str()) {
        // The card's first address carries the token: kept as a cookie (a year, the token outlives restarts), then the
        // page without it.
        (true, "/orkestri/open") if r.query.get("t") == Some(&s.token) => {
            let rest: Vec<&str> = r.raw_query.split('&').filter(|p| !p.starts_with("t=")).collect();
            let cookie = format!("orkestri-drawio={}; Path=/; Max-Age=31536000; HttpOnly; SameSite=Strict", s.token);
            ("302 Found", vec![("Location", format!("/?{}", rest.join("&"))), ("Set-Cookie", cookie)], vec![])
        }
        (true, "/") => file(&s.page.join("index.html"), r),
        (true, "/favicon.ico") => file(&s.web.join("favicon.ico"), r),
        (true, "/orkestri/page.js") => file(&s.page.join("page.js"), r),
        // draw.io's own PostConfig.js, plus the editor handed to the card's page.
        (true, "/drawio/js/PostConfig.js") => file(&s.page.join("PostConfig.js"), r),
        (true, p) if p.starts_with("/drawio/") => match inside(&s.web, &p[8..]) {
            Some(f) => file(&f, r),
            None => text("404 Not Found", "not found"),
        },
        _ if !signed(s, r) => text("403 Forbidden", "forbidden"),
        (_, p) => api(s, r, p, get).unwrap_or_else(|e| text("500 Internal Server Error", e)),
    }
}

fn signed(s: &Server, r: &Req) -> bool {
    r.headers.get("x-orkestri-token") == Some(&s.token)
        || r.headers.get("cookie").is_some_and(|c| c.split(';').any(|c| c.trim() == format!("orkestri-drawio={}", s.token)))
}

fn api(s: &Server, r: &Req, path: &str, get: bool) -> R<Res> {
    let card = r.query.get("card").filter(|c| valid(c)).ok_or("no valid card")?;
    let map = s.data.join("cards").join(format!("{card}.txt"));
    let mapped = || std::fs::read_to_string(&map).ok().map(|p| PathBuf::from(p.trim())).filter(|p| !p.as_os_str().is_empty());
    match (get, path) {
        // The card's file (a new card gets a free name in its folder, made at its first change) and what it holds.
        (true, "/orkestri/doc") => {
            let file = match mapped() {
                Some(f) => f,
                None => {
                    let f = fresh(s, Path::new(r.query.get("folder").map_or("", String::as_str)))?;
                    assign(&s.data, card, &f)?;
                    f
                }
            };
            let bytes = std::fs::read(&file).unwrap_or_default();
            Ok(("200 OK", vec![("X-File", pct(&file.to_string_lossy())), ("X-Lang", s.lang.clone()), ("Cache-Control", "no-store".into())], bytes))
        }
        (false, "/orkestri/save") => {
            let file = mapped().ok_or("this card has no file")?;
            let part = PathBuf::from(format!("{}.orkestri-part", file.display()));
            if std::fs::write(&part, &r.body).and_then(|_| std::fs::rename(&part, &file)).is_err() {
                let _ = std::fs::remove_file(&part);
                std::fs::write(&file, &r.body).map_err(|e| format!("{}: {e}", file.display()))?;
            }
            Ok(text("200 OK", "saved"))
        }
        (true, "/orkestri/next") => Ok(next(s, card)),
        (false, "/orkestri/answer") => {
            let id = r.query.get("id").and_then(|i| i.parse().ok()).ok_or("no id")?;
            s.wait.lock().unwrap().answers.insert(id, (r.query.get("ok").is_some_and(|o| o == "1"), r.body.clone()));
            s.signal.notify_all();
            Ok(text("200 OK", "ok"))
        }
        (false, "/orkestri/op") => Ok(op(s, card, &r.body)),
        _ => Ok(text("404 Not Found", "not found")),
    }
}

/// The next op for `card`'s page, waited for 20 s at most (then 204: the page asks again).
fn next(s: &Server, card: &str) -> Res {
    let until = Instant::now() + Duration::from_secs(20);
    let mut w = s.wait.lock().unwrap();
    loop {
        w.seen.insert(card.to_owned(), Instant::now());
        if let Some(at) = w.ops.iter().position(|o| o.card == card) {
            return ("200 OK", vec![("Content-Type", "application/json".into())], w.ops.remove(at).json.into_bytes());
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return ("204 No Content", vec![], vec![]);
        }
        w = s.signal.wait_timeout(w, left).unwrap().0;
    }
}

/// An op of the controller (`op\0arg\0arg…`) given to `card`'s page; its answer, 27 s at most (Orkestri waits 30).
fn op(s: &Server, card: &str, body: &[u8]) -> Res {
    let body = String::from_utf8_lossy(body);
    let mut parts = body.split('\0');
    let name = parts.next().unwrap_or_default();
    let mut w = s.wait.lock().unwrap();
    // A page asks again at least every 20 s while its card is shown.
    if w.seen.get(card).is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
        return text("503 Service Unavailable", "the draw.io card is not shown: bring its card into view on the canvas");
    }
    w.next += 1;
    let id = w.next;
    let args: Vec<String> = parts.map(json).collect();
    w.ops.push(Op { id, card: card.to_owned(), json: format!("{{\"id\":{id},\"op\":{},\"args\":[{}]}}", json(name), args.join(",")) });
    s.signal.notify_all();
    let until = Instant::now() + Duration::from_secs(27);
    loop {
        if let Some((ok, answer)) = w.answers.remove(&id) {
            return (if ok { "200 OK" } else { "500 Internal Server Error" }, vec![], answer);
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            w.ops.retain(|o| o.id != id);
            return text("504 Gateway Timeout", "draw.io did not answer in time");
        }
        w = s.signal.wait_timeout(w, left).unwrap().0;
    }
}

/// A free name for a new diagram in `folder` (`Diagrama.drawio`, `Diagrama 2.drawio`…): no file there, no other card's.
fn fresh(s: &Server, folder: &Path) -> R<PathBuf> {
    // A workspace's `~/x` comes as `C:\…\home/x`.
    let folder = PathBuf::from(folder.to_string_lossy().replace('/', "\\"));
    if !folder.is_dir() {
        return Err(format!("{}: no such folder", folder.display()));
    }
    let taken: Vec<String> = std::fs::read_dir(s.data.join("cards")).into_iter().flatten().flatten()
        .filter_map(|e| std::fs::read_to_string(e.path()).ok()).map(|p| p.trim().to_lowercase()).collect();
    let base = if s.lang.starts_with("pt") { "Diagrama" } else { "Diagram" };
    (1..1000).map(|n| folder.join(if n == 1 { format!("{base}.drawio") } else { format!("{base} {n}.drawio") }))
        .find(|f| !f.exists() && !taken.contains(&f.to_string_lossy().to_lowercase())).ok_or_else(|| "no free name".into())
}

/// A file of draw.io's folder by its path in the address, never outside it.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains([':', '\\'])) {
        return None;
    }
    let f = parts.iter().fold(root.to_path_buf(), |f, p| f.join(p));
    f.is_file().then_some(f)
}

fn file(f: &Path, r: &Req) -> Res {
    let Ok(meta) = std::fs::metadata(f) else { return text("404 Not Found", "not found") };
    let stamp = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    let tag = format!("\"{stamp}-{}\"", meta.len());
    let kind = kind(f);
    let mut headers = vec![("Content-Type", kind.to_owned()), ("Cache-Control", "no-cache".into()), ("ETag", tag.clone())];
    if kind.starts_with("text/html") {
        headers.push(("Content-Security-Policy", CSP.into()));
    }
    if r.headers.get("if-none-match") == Some(&tag) {
        return ("304 Not Modified", headers, vec![]);
    }
    match std::fs::read(f) {
        Ok(b) => ("200 OK", headers, b),
        Err(_) => text("404 Not Found", "not found"),
    }
}

fn kind(f: &Path) -> &'static str {
    match f.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

// ---- small helpers -------------------------------------------------------------------------------------------------

fn valid(card: &str) -> bool {
    (1..=64).contains(&card.len()) && card.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn unpct(s: &str, plus: bool) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (b[i], hex) {
            (b'%', Some(h)) => (out.push(h), i += 3),
            (b'+', _) if plus => (out.push(b' '), i += 1),
            (c, _) => (out.push(c), i += 1),
        };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..4).for_each(|i| out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // What crosses the page, the address and the command line arrives whole: JSON strings, percent-encoding both ways,
    // base64 of a PNG; nothing outside draw.io's folder is served; a card id is a file name.
    #[test]
    fn what_crosses_arrives_whole_and_nothing_outside_is_served() {
        assert_eq!(json("a\"b\\c\n<x/>"), r#""a\"b\\c\u000a<x/>""#);
        let path = "C:\\Meus projetos\\ação+1.drawio";
        assert_eq!(unpct(&pct(path), true), path);
        assert_eq!(unpct("a+b%20c%zz", true), "a b c%zz");
        assert_eq!(unpct("/drawio/a+b.js", false), "/drawio/a+b.js");
        assert_eq!([base64(b"M"), base64(b"Ma"), base64(b"Man"), base64(b"\x89PNG")], ["TQ==", "TWE=", "TWFu", "iVBORw=="]);
        let root = std::env::temp_dir().join(format!("drawio-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("js")).unwrap();
        std::fs::write(root.join("js").join("app.js"), "x").unwrap();
        assert_eq!(inside(&root, "js/app.js"), Some(root.join("js").join("app.js")));
        for bad in ["../secret", "js/../../x", "js//app.js", "C:/Windows/win.ini", "js\\app.js", "js", ""] {
            assert_eq!(inside(&root, bad), None, "{bad}");
        }
        assert!(valid("1b2c-3d") && !valid("../x") && !valid("") && !valid(&"a".repeat(65)));
        let _ = std::fs::remove_dir_all(root);
    }
}
