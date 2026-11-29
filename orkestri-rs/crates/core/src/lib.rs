//! Orkestri's own core (port of `orkestri/core/*` and `orkestri/desktop/core-host/*`).
//! Every message keeps the JS shape as a `serde_json::Value`.
pub mod board; // Own (owner request 2026-11-20, BUGS #116): an agent's drawing board
pub mod cells; // Own (owner request 2026-11-19, BUGS #75): notebook cells and their pipelines
pub mod cli;
pub mod computer; // Own (owner request 2026-11-24, BUGS #199): `orkestri computer`
pub mod daemon;
pub mod delivery;
pub mod geometry;
pub mod git_hosts;
pub mod host;
pub mod identity;
pub mod interagent;
pub mod management;
pub mod memory_limit;
pub mod pipe;
pub mod process_provider;
pub mod profiles;
pub mod prompts;
pub mod recruitment;
pub mod resume;
pub mod router;
pub mod serialize;
pub mod skills;
pub mod statusline;
pub mod team;
pub mod usage;

use serde_json::{Map, Value};
use std::sync::Arc;

pub use daemon::Core;
pub use host::supervisor::{CoreError, Supervisor};

/// The product name older builds and the Electron app wrote into data (folders, keys, ids, file names), lower case.
/// Spelled backwards and kept opaque to the optimizer so no Orkestri binary carries the word (owner rule 2026-11-19);
/// used only to read what those versions left behind, never to write.
pub fn old_name() -> String {
    std::hint::black_box("irtseam").chars().rev().collect()
}

/// Where a core frame goes (the JS `emit`/stdout).
pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

/// A JS number as JSON: integral values print without a fraction, as JSON.stringify does.
pub fn num(f: f64) -> Value {
    if f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 { Value::from(f as i64) } else { serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null) }
}
/// `Number.isSafeInteger`.
pub fn safe_int(v: &Value) -> Option<i64> {
    let f = v.as_f64()?;
    (f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_991.0).then_some(f as i64)
}
/// `x == null` in JS: absent or null.
pub fn nullish(v: Option<&Value>) -> bool { matches!(v, None | Some(Value::Null)) }
/// JS truthiness of an optional value.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}
pub fn obj(v: Value) -> Map<String, Value> { match v { Value::Object(m) => m, _ => Map::new() } }
/// `{ ok, result }`.
pub fn reply(ok: bool, result: Value) -> Value { serde_json::json!({ "ok": ok, "result": result }) }

/// JS `\s` and `String.prototype.trim` whitespace.
pub fn js_ws(c: char) -> bool { (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}' }
pub fn jtrim(s: &str) -> &str { s.trim_matches(js_ws) }
/// `.length` of a JS string.
pub fn utf16_len(s: &str) -> usize { s.encode_utf16().count() }

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("system random source");
    b
}
pub fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }
pub fn random_uuid() -> String {
    let mut b = random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(bytes))
}
/// `/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i`
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..4 { out.push(if i <= chunk.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    out
}
/// Node's lenient `Buffer.from(text, 'base64')`: url-safe letters accepted, other characters skipped, stops at `=`.
pub fn b64_decode(text: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => break, _ => continue };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    out
}

pub fn now_ms() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0) }
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// `new Date(ms).toISOString()`, or None for an invalid date.
pub fn iso(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms.abs() > 8.64e15 { return None; }
    let ms = ms.trunc() as i64;
    let (days, rem) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    Some(format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000))
}
/// `Date.parse` for the ISO forms the core meets (`YYYY-MM-DD[THH:mm[:ss[.sss]]][Z|±HH:mm]`). NaN otherwise.
pub fn parse_date(s: &str) -> f64 {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^(\d{4})(?:-(\d{2})(?:-(\d{2}))?)?(?:T(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?)?(Z|[+-]\d{2}:\d{2})?$").unwrap());
    let Some(c) = RE.captures(s) else { return f64::NAN };
    let n = |i: usize, d: i64| c.get(i).map_or(d, |m| m.as_str().parse().unwrap_or(d));
    let (mo, d, h, mi, se) = (n(2, 1), n(3, 1), n(4, 0), n(5, 0), n(6, 0));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 24 || mi > 59 || se > 59 { return f64::NAN; }
    let frac = c.get(7).map_or(0, |m| format!("{:0<3}", m.as_str())[..3].parse::<i64>().unwrap_or(0));
    let offset = match c.get(8).map(|m| m.as_str()) {
        Some("Z") | None => 0,
        Some(z) => { let sign = if z.starts_with('-') { -1 } else { 1 }; sign * (z[1..3].parse::<i64>().unwrap() * 60 + z[4..6].parse::<i64>().unwrap()) }
    };
    ((days_from_civil(n(1, 0), mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset * 60) * 1000 + frac) as f64
}

/// `encodeURIComponent`.
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { out.push(b as char) } else { out.push_str(&format!("%{b:02X}")) }
    }
    out
}

/// `path.win32.normalize` of an absolute path, enough for the core's folders.
fn win_normalize(p: &str) -> String {
    let p = p.replace('/', "\\");
    let (prefix, rest) = if let Some(unc) = p.strip_prefix("\\\\") {
        let parts: Vec<&str> = unc.splitn(3, '\\').collect();
        (format!("\\\\{}\\{}", parts.first().unwrap_or(&""), parts.get(1).unwrap_or(&"")), parts.get(2).copied().unwrap_or("").to_string())
    } else if p.len() >= 2 && p.as_bytes()[1] == b':' { (p[..2].to_string(), p[2..].to_string()) } else { (String::new(), p.clone()) };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part { "" | "." => {} ".." => { parts.pop(); } x => parts.push(x) }
    }
    format!("{prefix}\\{}", parts.join("\\"))
}
fn win_absolute(p: &str) -> bool { p.starts_with('\\') || p.starts_with('/') || (p.len() >= 3 && p.as_bytes()[1] == b':' && matches!(p.as_bytes()[2], b'\\' | b'/')) }
/// `path.win32.resolve(base, p)`.
pub fn win_resolve(base: &str, p: &str) -> String {
    if win_absolute(p) && !(p.starts_with('\\') || p.starts_with('/')) || p.starts_with("\\\\") || p.starts_with("//") { return win_normalize(p); }
    let base = if win_absolute(base) { base.to_string() } else { format!("{}\\{base}", std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default()) };
    if p.starts_with('\\') || p.starts_with('/') { return win_normalize(&format!("{}{p}", &win_normalize(&base)[..2])); }
    win_normalize(&format!("{base}\\{p}"))
}
/// Own (friend's report 2026-11-29, BUGS #416): a terminal's folder. A Linux one (`/home/x`, or relative to a Linux base)
/// stays Linux, for a workspace in WSL: `win_resolve` made `/home/x` from a base `/home/y` into `\h\home\x`, and the
/// terminal never started. Any other goes as `win_resolve`.
pub fn dir_resolve(base: &str, p: &str) -> String {
    let linux = |s: &str| s.starts_with('/') && !s.starts_with("//");
    let joined = if linux(p) { p.to_string() } else if linux(base) && !win_absolute(p) && !p.starts_with('~') { format!("{base}/{}", p.replace('\\', "/")) } else { return win_resolve(base, p) };
    let mut parts: Vec<&str> = vec![];
    for part in joined.split('/') {
        match part { "" | "." => {} ".." => { parts.pop(); } x => parts.push(x) }
    }
    format!("/{}", parts.join("/"))
}
/// `path.win32.basename`.
pub fn win_basename(p: &str) -> &str {
    let p = p.trim_end_matches(['\\', '/']);
    let p = if p.len() >= 2 && p.as_bytes()[1] == b':' { &p[2..] } else { p };
    p.rsplit(['\\', '/']).next().unwrap_or("")
}

/// Hard link count of a regular file (`fs.lstatSync(...).nlink`).
#[cfg(unix)]
pub fn nlink(path: &std::path::Path) -> std::io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::symlink_metadata(path)?.nlink() as u32)
}

/// Hard link count of a regular file (`fs.lstatSync(...).nlink`).
#[cfg(windows)]
pub fn nlink(path: &std::path::Path) -> std::io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let file = std::fs::File::open(path)?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 { return Err(std::io::Error::last_os_error()); }
    Ok(info.nNumberOfLinks)
}

#[cfg(test)]
pub(crate) fn temp_dir(prefix: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("{prefix}{}", hex(&random_bytes(6))));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers() {
        assert_eq!(b64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(b64_decode("aGVsbG8="), b"hello");
        assert_eq!(iso(parse_date("2026-11-15T12:00:00Z")).unwrap(), "2026-11-15T12:00:00.000Z");
        assert_eq!(parse_date("1970-01-01T00:00:01.5Z"), 1500.0);
        assert_eq!(win_resolve("C:\\work", "src"), "C:\\work\\src");
        assert_eq!(win_resolve("C:\\work", "..\\x\\.\\y"), "C:\\x\\y");
        // BUGS #416: Linux folders (a workspace in WSL) stay Linux.
        assert_eq!(dir_resolve("/home/y/ws", "/home/x/proj/"), "/home/x/proj");
        assert_eq!(dir_resolve("/home/y/ws", "sub/../app"), "/home/y/ws/app");
        assert_eq!(dir_resolve("\\\\wsl.localhost\\Ubuntu\\home\\y", "/home/x"), "/home/x");
        assert_eq!(dir_resolve("C:\\work", "src"), "C:\\work\\src");
        assert_eq!(dir_resolve("/home/y", "C:\\work"), "C:\\work");
        assert_eq!(win_basename("C:\\Tools\\codex.exe"), "codex.exe");
        assert_eq!(encode_uri_component("a b"), "a%20b");
        assert!(is_uuid(&random_uuid()));
        assert_eq!(num(380.0), serde_json::json!(380));
    }
}
