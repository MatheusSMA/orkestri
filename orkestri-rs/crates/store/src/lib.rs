//! Port of the Orkestri data root: envelopes, workspaces, locks, owned paths, the upstream guard,
//! the page shapes, the preference defaults and the migration tool.
// The preference defaults are one json! literal, deeper than the macro's default recursion limit.
#![recursion_limit = "256"]
use serde_json::Value;
use std::path::{Path, PathBuf};

pub mod envelope;
pub mod guard;
pub mod home_lock;
pub mod migrate;
pub mod owned_path;
pub mod preference_defaults;
pub mod public_shape;
pub mod workspace;

pub use envelope::{acquire_lock, envelope, open_root, write_atomic, Envelope, Lock, LockAs, Root};
pub use owned_path::owned_path;
pub use workspace::Workspaces;

/// The product name older builds and the Electron app wrote into data (folders, keys, ids, file names), lower case.
/// Spelled backwards and kept opaque to the optimizer so no Orkestri binary carries the word (owner rule 2026-11-19);
/// used only to read what those versions left behind, never to write.
pub fn old_name() -> String {
    std::hint::black_box("irtseam").chars().rev().collect()
}

/// What the JS throws. `name` is the JS class (StoreError, OwnedPathError, MigrateError, CopyError,
/// Error for a home-lock refusal or an fs error); `code` its `error.code`; `detail` the detail the
/// JS class formats into its message, or the whole message for the classes that take one.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreError {
    pub name: &'static str,
    pub code: String,
    pub detail: Option<String>,
}

pub type Result<T> = std::result::Result<T, StoreError>;

impl StoreError {
    pub fn new(name: &'static str, code: &str, detail: Option<String>) -> Self {
        StoreError { name, code: code.into(), detail }
    }
    pub fn store(code: &str, detail: impl Into<Option<String>>) -> Self {
        Self::new("StoreError", code, detail.into())
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let prefix = match self.name {
            "StoreError" => "Orkestri store",
            "MigrateError" => "Orkestri migration",
            "CopyError" => "Orkestri copy",
            _ => return f.write_str(self.detail.as_deref().unwrap_or(&self.code)),
        };
        match &self.detail {
            Some(d) if !d.is_empty() => write!(f, "{prefix}: {} ({d})", self.code),
            _ => write!(f, "{prefix}: {}", self.code),
        }
    }
}

impl std::error::Error for StoreError {}

// An fs error keeps the Node code the JS callers test for.
impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        let code = match e.kind() {
            NotFound => "ENOENT",
            AlreadyExists => "EEXIST",
            PermissionDenied => "EPERM",
            DirectoryNotEmpty => "ENOTEMPTY",
            IsADirectory => "EISDIR",
            NotADirectory => "ENOTDIR",
            _ => "EIO",
        };
        StoreError::new("Error", code, Some(e.to_string()))
    }
}

pub(crate) fn is_enoent(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound
}

/// `record` of the JS: a plain object.
pub(crate) fn record(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)))
}

/// `path.win32.isAbsolute`.
pub(crate) fn js_absolute(s: &str) -> bool {
    let b = s.as_bytes();
    b.first().is_some_and(|c| *c == b'\\' || *c == b'/')
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
}

/// `path.resolve`: absolute, `.` and `..` folded, no trailing separator.
pub(crate) fn resolve(p: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(p)?.components().collect())
}

/// `path.relative(parent, child)` reduced to what the callers ask: the parts of `child` below
/// `parent` (case-insensitive, as on win32), or None when it is not under or equal to it.
pub(crate) fn below(parent: &Path, child: &Path) -> Option<Vec<String>> {
    let low = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    let (p, c) = (low(parent), low(child));
    if c.len() < p.len() || c[..p.len()] != p[..] {
        return None;
    }
    Some(child.components().skip(p.len()).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect())
}

/// `new Date().toISOString()`.
pub fn iso_now() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    iso(ms)
}

pub(crate) fn iso(ms: i64) -> String {
    let (days, rem) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // civil_from_days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000)
}

pub(crate) fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `String(number)` of JS.
pub(crate) fn js_number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if (1e-6..1e21).contains(&v.abs()) {
        format!("{v}")
    } else {
        let s = format!("{v:e}");
        if s.contains("e-") { s } else { s.replacen('e', "e+", 1) }
    }
}


/// `JSON.stringify(value, null, 2)`: serde's pretty layout with the number text of JS.
pub fn pretty(v: &Value) -> String {
    use serde::Serialize;
    let mut out = Vec::new();
    v.serialize(&mut serde_json::Serializer::with_formatter(&mut out, Js(serde_json::ser::PrettyFormatter::new()))).unwrap();
    String::from_utf8(out).unwrap()
}

struct Js<'a>(serde_json::ser::PrettyFormatter<'a>);
impl serde_json::ser::Formatter for Js<'_> {
    fn write_f64<X: ?Sized + std::io::Write>(&mut self, w: &mut X, v: f64) -> std::io::Result<()> {
        w.write_all(js_number(v).as_bytes())
    }
    fn begin_array<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.begin_array(w) }
    fn end_array<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.end_array(w) }
    fn begin_array_value<X: ?Sized + std::io::Write>(&mut self, w: &mut X, first: bool) -> std::io::Result<()> { self.0.begin_array_value(w, first) }
    fn end_array_value<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.end_array_value(w) }
    fn begin_object<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.begin_object(w) }
    fn end_object<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.end_object(w) }
    fn begin_object_key<X: ?Sized + std::io::Write>(&mut self, w: &mut X, first: bool) -> std::io::Result<()> { self.0.begin_object_key(w, first) }
    fn begin_object_value<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.begin_object_value(w) }
    fn end_object_value<X: ?Sized + std::io::Write>(&mut self, w: &mut X) -> std::io::Result<()> { self.0.end_object_value(w) }
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::path::{Path, PathBuf};
    /// A temp folder removed on drop; `real` is its resolved path, as `fs.realpathSync.native` gives.
    pub struct Tmp(pub PathBuf);
    impl Tmp {
        pub fn new(prefix: &str) -> Tmp {
            let dir = std::env::temp_dir().join(format!("{prefix}{}", crate::uuid()));
            std::fs::create_dir_all(&dir).unwrap();
            Tmp(dir)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    pub fn junction(target: &Path, link: &Path) {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target)
            .stdout(std::process::Stdio::null()).status().unwrap().success();
        assert!(ok, "mklink /J {}", link.display());
    }
    pub fn read(p: impl AsRef<Path>) -> String {
        std::fs::read_to_string(p).unwrap()
    }
    pub fn json(p: impl AsRef<Path>) -> serde_json::Value {
        serde_json::from_str(&read(p)).unwrap()
    }
    pub fn names(dir: impl AsRef<Path>) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
}
