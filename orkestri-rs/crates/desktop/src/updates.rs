//! Port of desktop/updates/*: the release feed (update-release.cjs: pack, check, stage, apply), the update state the
//! Updates tab reads (update-ipc.cjs, index.cjs) and the restart ticket of the launcher (update-restart.cjs).
//! Trust: latest.json carries the manifest as a string plus an Ed25519 signature of that exact string; the archive is
//! bound by size and sha256 inside the signed manifest.
use ork_os::NoWindow;
use crate::*;
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};
use std::io::Read;

pub const MARKER: &str = "orkestri-release.json";
pub const INSTALL_NAME: &str = "orkestri-next"; // the only folder a release may replace
pub const CONFIG: &str = "update-config.json"; // { feedUrl, publicKey } beside the install; absent: the public releases
/// Own (owner request 2026-11-19): the feed and key of the public releases, used when no update-config.json is beside
/// the install. The feed is the latest release of the public repository: GitHub answers `latest/download/<asset>` with a
/// redirect to that release's asset, which `curl` follows. The private half stays off every repository (tools/release.ps1).
pub const FEED_URL: &str = "https://github.com/MatheusSMA/orkestri-releases/releases/latest/download/";
pub const PUBLIC_KEY: &str = include_str!("../release-public.pem");
/// Own (owner request 2026-11-27, BUGS #353): the signed manifest of this system's release: the Windows install's
/// archive (latest.json), or the Linux AppImage (latest-linux.json).
pub const FEED_FILE: &str = if cfg!(windows) { "latest.json" } else { "latest-linux.json" };
const PRODUCT: &str = "Orkestri";
const SPKI: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
const PKCS8: [u8; 16] = [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];

/// Why one GET of the feed gave no body (a network error, or `HTTP <status>`).
pub type FetchError = String;

/// An error of the engine: its message, and whether the feed could not be reached at all.
#[derive(Debug)]
pub struct UpdateError {
    pub message: String,
    pub unreachable: bool,
}
type U<T> = Result<T, UpdateError>;
fn err<T>(message: impl Into<String>) -> U<T> {
    Err(UpdateError { message: message.into(), unreachable: false })
}
fn unreachable(message: impl std::fmt::Display) -> UpdateError {
    UpdateError { message: format!("Update feed unreachable: {message}"), unreachable: true }
}
impl From<std::io::Error> for UpdateError {
    fn from(e: std::io::Error) -> Self {
        UpdateError { message: e.to_string(), unreachable: false }
    }
}

fn version_ok(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
/// Only a strictly higher version is an update.
pub fn newer(candidate: &str, current: &str) -> U<bool> {
    for v in [candidate, current] {
        if !version_ok(v) {
            return err(format!("Bad version: {v}"));
        }
    }
    let n = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    Ok(n(candidate) > n(current))
}
fn pem_der(pem: &str) -> Option<Vec<u8>> {
    let body: String = pem.lines().filter(|l| !l.starts_with("-----")).map(str::trim).collect();
    base64::engine::general_purpose::STANDARD.decode(body).ok().filter(|d| !d.is_empty())
}
fn public_key_of(pem: &Value) -> U<VerifyingKey> {
    let der = pem.as_str().and_then(pem_der).ok_or_else(|| UpdateError { message: "Invalid public key".into(), unreachable: false })?;
    if der.len() != 44 || der[..12] != SPKI {
        return err("Update key must be Ed25519");
    }
    VerifyingKey::from_bytes(der[12..].try_into().unwrap()).or_else(|_| err("Invalid public key"))
}
fn private_key_of(pem: &str) -> U<SigningKey> {
    match pem_der(pem) {
        Some(der) if der.len() == 48 && der[..16] == PKCS8 => Ok(SigningKey::from_bytes(der[16..].try_into().unwrap())),
        _ => err("Release key must be Ed25519"),
    }
}
/// The PEM forms of a key pair made from 32 bytes, as Node exports them (spki, pkcs8).
pub fn pem_pair(secret: [u8; 32]) -> (String, String) {
    let key = SigningKey::from_bytes(&secret);
    let pem = |label: &str, der: Vec<u8>| format!("-----BEGIN {label}-----\n{}\n-----END {label}-----\n", base64::engine::general_purpose::STANDARD.encode(der));
    (pem("PUBLIC KEY", [SPKI.as_slice(), key.verifying_key().as_bytes()].concat()), pem("PRIVATE KEY", [PKCS8.as_slice(), &secret].concat()))
}
fn feed_base(feed: &Value) -> U<url::Url> {
    let feed = feed.as_str().ok_or_else(|| UpdateError { message: "Update feed must be https".into(), unreachable: false })?;
    let url = url::Url::parse(&if feed.ends_with('/') { feed.to_string() } else { format!("{feed}/") }).or_else(|_| err("Invalid URL"))?;
    if url.scheme() == "https" || (url.scheme() == "http" && url.host_str() == Some("127.0.0.1")) { Ok(url) } else { err("Update feed must be https") }
}
fn sha_hex(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
// The system bsdtar by absolute path: a GNU tar earlier in PATH reads "C:" as a remote host.
fn tar(args: &[String]) -> U<()> {
    let out = std::process::Command::new(ork_os::system_tool("tar")).args(args).no_window().output()?;
    if out.status.success() { Ok(()) } else { err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// Absent file: updates are off. A present but wrong file is an error, never a silent "no updates".
pub fn load_config(file: &Path) -> U<Option<Value>> {
    if !file.exists() {
        return Ok(None);
    }
    let v: Value = serde_json::from_slice(&std::fs::read(file)?).or_else(|e| err(e.to_string()))?;
    feed_base(&v["feedUrl"])?;
    public_key_of(&v["publicKey"])?;
    Ok(Some(json!({ "feedUrl": v["feedUrl"], "publicKey": v["publicKey"] })))
}

/// Packs a release (the command-line part of the JS; the app never runs it). `entries`: what to take from the payload;
/// `exclude`: tar patterns left out; `notes`: the release notes (Markdown), signed with the rest (Own, owner request
/// 2026-11-19: the "what's new" panel shows them).
pub fn pack(payload: &Path, out_dir: &Path, version: &str, private_key: &str, entries: &[&str], exclude: &[&str], notes: &str, notes_pt: &str) -> U<Value> {
    if !version_ok(version) {
        return err(format!("Bad version: {version}"));
    }
    let key = private_key_of(private_key)?;
    if !is_dir(payload) || below(&resolve(payload), &resolve(out_dir)).is_some() {
        return err("Output folder must be outside the payload");
    }
    std::fs::create_dir_all(out_dir)?;
    let file = format!("orkestri-{version}.tgz");
    let archive = out_dir.join(&file);
    if archive.exists() {
        return err(format!("Release already packed: {}", archive.display()));
    }
    let mut args: Vec<String> = vec!["-czf".into(), archive.to_string_lossy().into()];
    args.extend(exclude.iter().map(|p| format!("--exclude={p}")));
    args.extend(["-C".to_string(), payload.to_string_lossy().into()]);
    args.extend(entries.iter().map(|e| e.to_string()));
    tar(&args)?;
    let bytes = std::fs::read(&archive)?;
    let manifest = json!({ "product": PRODUCT, "version": version, "file": file, "size": bytes.len(), "sha256": sha_hex(&bytes), "date": ork_store::iso_now(), "notes": notes, "notesPt": notes_pt }).to_string();
    let signature = base64::engine::general_purpose::STANDARD.encode(key.sign(manifest.as_bytes()).to_bytes());
    std::fs::write(out_dir.join("latest.json"), json!({ "manifest": manifest, "signature": signature }).to_string())?;
    Ok(serde_json::from_str(&manifest).unwrap())
}

/// Own (owner request 2026-11-27, BUGS #353): the Linux release: the AppImage as built, signed into latest-linux.json
/// beside it (the same manifest as `pack`'s, its `file` the AppImage).
pub fn pack_file(file: &Path, out_dir: &Path, version: &str, private_key: &str, notes: &str, notes_pt: &str) -> U<Value> {
    if !version_ok(version) {
        return err(format!("Bad version: {version}"));
    }
    let key = private_key_of(private_key)?;
    let name = file.file_name().and_then(|n| n.to_str()).ok_or_else(|| unreachable("no file name"))?.to_string();
    let bytes = std::fs::read(file)?;
    std::fs::create_dir_all(out_dir)?;
    let manifest = json!({ "product": PRODUCT, "version": version, "file": name, "size": bytes.len(), "sha256": sha_hex(&bytes), "date": ork_store::iso_now(), "notes": notes, "notesPt": notes_pt }).to_string();
    let signature = base64::engine::general_purpose::STANDARD.encode(key.sign(manifest.as_bytes()).to_bytes());
    std::fs::write(out_dir.join("latest-linux.json"), json!({ "manifest": manifest, "signature": signature }).to_string())?;
    Ok(serde_json::from_str(&manifest).unwrap())
}

pub fn read_manifest(envelope: &Value, public_key: &Value) -> U<Value> {
    let (Some(manifest), Some(signature)) = (envelope["manifest"].as_str(), envelope["signature"].as_str()) else { return err("Malformed update manifest") };
    let key = public_key_of(public_key)?;
    let signed = base64::engine::general_purpose::STANDARD.decode(signature).ok().and_then(|s| ed25519_dalek::Signature::from_slice(&s).ok()).is_some_and(|s| key.verify(manifest.as_bytes(), &s).is_ok());
    if !signed {
        return err("Update signature does not verify");
    }
    let m: Value = serde_json::from_str(manifest).or_else(|e| err(e.to_string()))?;
    let file_ok = m["file"].as_str().is_some_and(|f| f.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric) && f.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)));
    let sha_ok = m["sha256"].as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    let size_ok = m["size"].as_f64().is_some_and(|s| s.fract() == 0.0 && s > 0.0 && s <= 9007199254740991.0);
    if m["product"] != PRODUCT || !m["version"].as_str().is_some_and(version_ok) || !file_ok || !sha_ok || !size_ok {
        return err("Malformed update manifest");
    }
    Ok(m)
}

fn get(fetch: &crate::Fetch, url: &url::Url) -> U<Box<dyn Read + Send>> {
    fetch(url.as_str()).map_err(unreachable)
}

/// (status 'updateFound' | 'upToDate', manifest). Only a strictly higher version is an update.
pub fn check(config: &Value, current: &str, fetch: &crate::Fetch) -> U<(&'static str, Value)> {
    let base = feed_base(&config["feedUrl"])?;
    let mut body = Vec::new();
    get(fetch, &base.join(FEED_FILE).unwrap())?.read_to_end(&mut body).map_err(unreachable)?;
    let envelope: Value = serde_json::from_slice(&body).or_else(|e| err(e.to_string()))?;
    let manifest = read_manifest(&envelope, &config["publicKey"])?;
    Ok((if newer(st(&manifest["version"]), current)? { "updateFound" } else { "upToDate" }, manifest))
}

fn with_suffix(install: &Path, suffix: &str) -> PathBuf {
    PathBuf::from(format!("{}{suffix}", install.display()))
}

/// Own (BUGS #353): Linux: the install is the AppImage file; the release is the next AppImage, downloaded beside it as
/// `<appimage>.next` (executable) with its manifest in `<appimage>.next.json`, put in place at the next start.
#[cfg(unix)]
pub fn stage(feed: &Value, manifest: &Value, install: &Path, on_progress: &mut dyn FnMut(u64, u64), fetch: &crate::Fetch) -> U<String> {
    let (next, archive, marker) = (with_suffix(install, ".next"), with_suffix(install, ".download"), with_suffix(install, ".next.json"));
    for stale in [&next, &archive, &marker] {
        let _ = std::fs::remove_file(stale);
    }
    let size = f(&manifest["size"]) as u64;
    let result = (|| -> U<String> {
        let mut body = get(fetch, &feed_base(feed)?.join(st(&manifest["file"])).or_else(|_| err("Invalid URL"))?)?;
        let mut file = std::fs::File::create(&archive)?;
        let (mut hash, mut received, mut chunk) = (Sha256::new(), 0u64, vec![0u8; 65536]);
        loop {
            let n = body.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > size {
                return err("Update file is larger than the signed size");
            }
            hash.update(&chunk[..n]);
            on_progress(received, size);
            std::io::Write::write_all(&mut file, &chunk[..n])?;
        }
        drop(file);
        if received != size || hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != st(&manifest["sha256"]) {
            return err("Update file does not match the signed manifest");
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755))?;
        std::fs::write(&marker, manifest.to_string())?;
        std::fs::rename(&archive, &next)?;
        Ok(st(&manifest["version"]).to_string())
    })();
    let _ = std::fs::remove_file(&archive);
    result
}

/// Downloads beside the install folder, never into it. The final rename is the "staged" mark.
#[cfg(windows)]
pub fn stage(feed: &Value, manifest: &Value, install: &Path, on_progress: &mut dyn FnMut(u64, u64), fetch: &crate::Fetch) -> U<String> {
    let (next, work, archive) = (with_suffix(install, ".next"), with_suffix(install, ".next.tmp"), with_suffix(install, ".download"));
    for stale in [&next, &work, &archive] {
        let _ = std::fs::remove_dir_all(stale).or_else(|_| std::fs::remove_file(stale));
    }
    let size = f(&manifest["size"]) as u64;
    let result = (|| -> U<String> {
        let mut body = get(fetch, &feed_base(feed)?.join(st(&manifest["file"])).or_else(|_| err("Invalid URL"))?)?;
        let mut file = std::fs::File::create(&archive)?;
        let (mut hash, mut received, mut chunk) = (Sha256::new(), 0u64, vec![0u8; 65536]);
        loop {
            let n = body.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > size {
                return err("Update archive is larger than the signed size");
            }
            hash.update(&chunk[..n]);
            on_progress(received, size);
            std::io::Write::write_all(&mut file, &chunk[..n])?;
        }
        drop(file);
        if received != size || hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != st(&manifest["sha256"]) {
            return err("Update archive does not match the signed manifest");
        }
        std::fs::create_dir(&work)?;
        tar(&["-xzf".into(), archive.to_string_lossy().into(), "-C".into(), work.to_string_lossy().into()])?;
        // A release packed for another layout must never replace this one.
        let lost: Vec<String> = std::fs::read_dir(install)?.filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !work.join(e.file_name()).exists())
            .map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        if !lost.is_empty() {
            return err(format!("Release layout does not match this install: no {}", lost.join(", ")));
        }
        // Own (owner request 2026-11-19): the install's own feed outlives the release that replaces the folder.
        if install.join(CONFIG).is_file() && !work.join(CONFIG).exists() {
            std::fs::copy(install.join(CONFIG), work.join(CONFIG))?;
        }
        std::fs::write(work.join(MARKER), manifest.to_string())?;
        std::fs::rename(&work, &next)?;
        Ok(st(&manifest["version"]).to_string())
    })();
    for leftover in [&work, &archive] {
        let _ = std::fs::remove_dir_all(leftover).or_else(|_| std::fs::remove_file(leftover));
    }
    result
}

pub fn staged_version(install: &Path) -> Option<String> {
    let marker = if cfg!(windows) { with_suffix(install, ".next").join(MARKER) } else { with_suffix(install, ".next.json") };
    if cfg!(unix) && !with_suffix(install, ".next").is_file() {
        return None;
    }
    let v: Value = serde_json::from_slice(&std::fs::read(marker).ok()?).ok()?;
    v["version"].as_str().map(str::to_string)
}

/// Applies a staged release before the app uses the install: the applied version, or None. The previous folder stays
/// as <install>.prev. `wait_ms`: how long to wait for a closing app to release the folder.
pub fn apply_staged_raw(install: &Path, wait_ms: u64) -> U<Option<String>> {
    let Some(version) = staged_version(install) else { return Ok(None) };
    let (next, prev) = (with_suffix(install, ".next"), room_for_the_previous(install));
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
    while std::fs::rename(install, &prev).is_err() {
        if std::time::Instant::now() >= deadline {
            // Own (owner report 2026-12-16, BUGS #573): a process whose working folder is the install (one Orkestri had
            // started) keeps the folder from being renamed, but not what is in it: its entries are moved instead.
            return Ok(swap_entries(install, &next, &prev).then_some(version));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    if let Err(e) = std::fs::rename(&next, install) {
        std::fs::rename(&prev, install)?;
        return Err(e.into());
    }
    Ok(Some(version))
}

/// The folder the install goes to: <install>.prev, or the next number when it cannot be emptied (BUGS #644: a program of
/// the release before still runs from it, and no update went in until the computer restarted). Those let go are deleted.
fn room_for_the_previous(install: &Path) -> PathBuf {
    let all: Vec<PathBuf> = std::iter::once(".prev".to_owned()).chain((2..10).map(|n| format!(".prev{n}"))).map(|s| with_suffix(install, &s)).collect();
    for dir in &all { let _ = std::fs::remove_dir_all(dir); }
    all.iter().find(|dir| !dir.exists()).unwrap_or(&all[0]).clone()
}

/// BUGS #573: the install's entries moved into `prev` and `next`'s into the install; false (all put back) when one is
/// in use.
fn swap_entries(install: &Path, next: &Path, prev: &Path) -> bool {
    let entries = |dir: &Path| -> Vec<std::ffi::OsString> { std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name()).collect() };
    if std::fs::create_dir_all(prev).is_err() {
        return false;
    }
    let mut moved = vec![];
    for name in entries(install) {
        if std::fs::rename(install.join(&name), prev.join(&name)).is_err() {
            for name in moved.iter().rev() {
                let _ = std::fs::rename(prev.join(name), install.join(name));
            }
            return false;
        }
        moved.push(name);
    }
    let fresh = entries(next);
    for (i, name) in fresh.iter().enumerate() {
        if std::fs::rename(next.join(name), install.join(name)).is_err() {
            for name in fresh[..i].iter().rev() {
                let _ = std::fs::rename(install.join(name), next.join(name));
            }
            for name in &moved {
                let _ = std::fs::rename(prev.join(name), install.join(name));
            }
            return false;
        }
    }
    let _ = std::fs::remove_dir(next);
    true
}

fn check_install(install: &Path) -> R<()> {
    // Own (BUGS #353): on Linux the install is the AppImage file.
    let named = if cfg!(windows) { install.file_name().is_some_and(|n| n == INSTALL_NAME) } else { install.extension().is_some_and(|e| e.eq_ignore_ascii_case("AppImage")) };
    if !absolute(&install.to_string_lossy()) || !named {
        return Err(StoreError::new("Error", "update-install-refused", Some(format!("Orkestri updates only replace an {INSTALL_NAME} folder: {}", install.display()))));
    }
    Ok(())
}
/// index.cjs applyStaged: only an orkestri-next folder.
pub fn apply_staged(install: &Path, wait_ms: u64) -> R<Option<String>> {
    check_install(install)?;
    apply_staged_raw(install, wait_ms).map_err(|e| StoreError::new("Error", "", Some(e.message)))
}
/// The version running: this package's, or that of the last release applied to the install when it is higher.
pub fn current_version(install: &Path, packaged: &str) -> String {
    let applied = std::fs::read(install.join(MARKER)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["version"].as_str().map(str::to_string));
    match applied {
        Some(a) if newer(&a, packaged).unwrap_or(false) => a,
        _ => packaged.into(),
    }
}

/// Own (owner request 2026-11-19), apply-update.cjs and launch.cjs handOver for the Rust app: Orkestri.exe cannot rename
/// the folder it runs from, so a staged release is applied by a copy of it beside the install,
/// `<install>.updater\Orkestri.exe --apply-update <install> [arguments of the app]`, which then starts the app again.
pub const APPLY: &str = "--apply-update";
/// The start after an apply: never handed over again (a release that could not be applied waits for the next start).
pub const TRIED: &str = "--update-tried";
/// The start after a release was applied: the app shows its notes once.
pub const UPDATED: &str = "--updated";

/// First thing in Orkestri.exe. The updater applies, starts the app and ends; the app of an install with a release
/// staged hands over to the updater and ends; anything else goes on.
#[cfg(unix)]
pub fn at_start() {
    // Own (BUGS #353): a staged AppImage takes the running one's place (the running copy stays mounted until it ends),
    // then starts with the flags of an applied update.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(install) = std::env::var_os("APPIMAGE").map(PathBuf::from) else { return };
    if args.iter().any(|a| a == TRIED) || staged_version(&install).is_none() {
        return;
    }
    let applied = std::fs::rename(with_suffix(&install, ".next"), &install).is_ok();
    let _ = std::fs::remove_file(with_suffix(&install, ".next.json"));
    let flags = if applied { vec![TRIED, UPDATED] } else { vec![TRIED] };
    use std::os::unix::process::CommandExt;
    let e = std::process::Command::new(&install).args(flags).args(&args).exec();
    eprintln!("update not started: {e}");
}

#[cfg(windows)]
pub fn at_start() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(APPLY) {
        let install = PathBuf::from(args.get(1).cloned().unwrap_or_default());
        // Own (owner request 2026-11-20, BUGS #119): a small Orkestri window (crates/setup) shows the update going in
        // and stays until the new version's window is up.
        use ork_setup::t;
        let staged = staged_version(&install).unwrap_or_default();
        ork_setup::run(ork_setup::UPDATE, |ui| {
            let step = format!("{} {staged}…", t("Instalando a versão", "Installing version"));
            ui.show(ork_setup::Screen { title: t("Atualizando o Orkestri", "Updating Orkestri").into(), progress: Some(-1.0), step, ..Default::default() });
            let result = match apply_staged(&install, 60000) {
                Ok(Some(v)) => format!("update applied: {v}"),
                Ok(None) => "update not applied: the install stayed in use".into(),
                Err(e) => format!("update not applied: {e}"),
            };
            if let Some(log) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("apply.log"))) {
                let line = format!("{} {result}\n", ork_store::iso_now());
                let _ = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
            }
            let applied = result.starts_with("update applied");
            ui.progress(1.0, if applied { t("Abrindo o Orkestri…", "Opening Orkestri…") } else { t("A atualização fica para a próxima vez. Abrindo o Orkestri…", "The update waits for the next start. Opening Orkestri…") });
            let flags = if applied { vec![TRIED, UPDATED] } else { vec![TRIED] };
            if let Ok(mut app) = std::process::Command::new(install.join("Orkestri.exe")).args(flags).args(&args[2.min(args.len())..]).current_dir(install.parent().unwrap_or(&install)).spawn() {
                ork_setup::wait_window(&mut app, 20000);
            }
            0
        });
        std::process::exit(0);
    }
    let Some(install) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    if install.file_name().is_none_or(|n| n != INSTALL_NAME) || args.iter().any(|a| a == TRIED) || staged_version(&install).is_none() {
        return;
    }
    let updater = with_suffix(&install, ".updater");
    let handed = std::fs::create_dir_all(&updater).and_then(|_| std::fs::copy(install.join("Orkestri.exe"), updater.join("Orkestri.exe"))).and_then(|_| {
        std::process::Command::new(updater.join("Orkestri.exe")).arg(APPLY).arg(&install).args(&args).current_dir(install.parent().unwrap()).spawn()
    });
    match handed {
        Ok(_) => std::process::exit(0),
        Err(e) => eprintln!("update not handed over: {e}"),
    }
}

/// The state the Updates tab reads (update-ipc.cjs).
pub struct Engine {
    pub config: Option<Value>,
    install: PathBuf,
    version: String,
    checking: bool,
    download: Value,
}

impl Engine {
    pub fn new(install: &Path, version: &str) -> R<Engine> {
        check_install(install)?;
        let config = load_config(&install.join(CONFIG)).map_err(|e| StoreError::new("Error", "", Some(e.message)))?;
        Ok(Engine::with_config(install, version, Some(config.unwrap_or_else(|| json!({ "feedUrl": FEED_URL, "publicKey": PUBLIC_KEY })))))
    }
    pub fn with_config(install: &Path, version: &str, config: Option<Value>) -> Engine {
        let download = match staged_version(install) {
            Some(v) => json!({ "kind": "staged", "version": v, "restartAction": "restart" }),
            None => json!({ "kind": "idle" }),
        };
        Engine { config, install: install.to_path_buf(), version: version.into(), checking: false, download }
    }
    fn current(&self) -> String {
        current_version(&self.install, &self.version)
    }
}

impl Inner {
    fn report(&mut self, next: Value) {
        if let Some(e) = self.updates.as_mut() {
            e.download = next.clone();
        }
        self.emit("updates.onProgress", next);
    }

    pub(crate) fn updates_call(&mut self, method: &str) -> R<Value> {
        let engine = self.updates.as_mut().unwrap();
        let now = engine.current();
        match method {
            "updates.state" => Ok(json!({ "supported": engine.config.is_some(), "canCheck": engine.config.is_some() && !engine.checking, "checking": engine.checking, "current": now, "download": engine.download })),
            "updates.restartAndInstall" => {
                if engine.download["kind"] != "staged" {
                    return Ok(json!(false));
                }
                (self.o.quit)().map_err(foreign)?;
                Ok(json!(true))
            }
            // Own (owner request 2026-11-19): the check of the "what's new" panel, without the download, on a thread of
            // its own (the network never holds the desktop's); an update found comes as onProgress { kind: "available" }.
            "updates.peek" => {
                let Some(config) = engine.config.clone() else { return Ok(json!({ "status": "unavailable", "current": now })) };
                let open = |e: &Engine| matches!(st(&e.download["kind"]), "idle" | "failed" | "available");
                if !open(&*engine) {
                    return Ok(json!({ "status": engine.download["kind"], "current": now, "version": engine.download["version"] }));
                }
                let (fetch, jobs, current) = (self.o.fetch.clone(), self.jobs.clone(), now.clone());
                let run = move |inner: Option<&mut Inner>| {
                    let Ok(("updateFound", m)) = check(&config, &current, &fetch) else { return };
                    let found = move |i: &mut Inner| {
                        if i.updates.as_ref().is_some_and(open) {
                            i.report(json!({ "kind": "available", "version": m["version"], "notes": m["notes"], "notesPt": m["notesPt"], "date": m["date"] }));
                        }
                    };
                    match (jobs, inner) {
                        (Some(jobs), _) => drop(jobs.send(Box::new(found))),
                        (None, Some(i)) => found(i),
                        (None, None) => {}
                    }
                };
                if self.jobs.is_some() {
                    std::thread::spawn(move || run(None));
                } else {
                    run(Some(self));
                }
                Ok(json!({ "status": "checking", "current": now }))
            }
            _ => {
                let Some(config) = engine.config.clone() else { return Ok(json!({ "status": "unavailable", "current": now })) };
                let kind = st(&engine.download["kind"]).to_string();
                if kind == "staged" || kind == "downloading" {
                    return Ok(json!({ "status": kind, "current": now, "version": engine.download["version"] }));
                }
                if engine.checking {
                    return Ok(json!({ "status": "busy", "current": now }));
                }
                engine.checking = true;
                let found = check(&config, &now, &self.o.fetch);
                self.updates.as_mut().unwrap().checking = false;
                match found {
                    Err(e) if e.unreachable => Ok(json!({ "status": "unreachable", "current": now })),
                    Err(e) => Ok(json!({ "status": "failed", "current": now, "message": e.message.lines().next().unwrap_or("").chars().take(160).collect::<String>() })),
                    Ok(("upToDate", _)) => {
                        if kind == "failed" || kind == "available" {
                            self.report(json!({ "kind": "idle" }));
                        }
                        Ok(json!({ "status": "upToDate", "current": now }))
                    }
                    Ok((status, manifest)) => {
                        self.fetch_and_stage(config, manifest.clone());
                        Ok(json!({ "status": status, "current": now, "version": manifest["version"] }))
                    }
                }
            }
        }
    }

    // Downloads on a thread of its own when the desktop runs on its worker (each push posted back to it), in place otherwise.
    fn fetch_and_stage(&mut self, config: Value, manifest: Value) {
        let (version, size) = (manifest["version"].clone(), manifest["size"].clone());
        // Own (owner request 2026-11-19): the first push carries the release notes and date, for the "what's new" panel.
        self.report(json!({ "kind": "downloading", "version": version, "percent": 0, "transferred": 0, "total": size, "notes": manifest["notes"], "notesPt": manifest["notesPt"], "date": manifest["date"] }));
        let install = self.updates.as_ref().unwrap().install.clone();
        let fetch = self.o.fetch.clone();
        let jobs = self.jobs.clone();
        let post = move |inner: Option<&mut Inner>, next: Value| match (&jobs, inner) {
            (Some(jobs), _) => drop(jobs.send(Box::new(move |i: &mut Inner| i.report(next)))),
            (None, Some(i)) => i.report(next),
            (None, None) => {}
        };
        let run = move |mut inner: Option<&mut Inner>| {
            let mut shown = 0u64;
            let mut progress = |transferred: u64, total: u64| {
                let percent = 100 * transferred / total.max(1);
                if percent != shown {
                    shown = percent; // one push per percent, not one per chunk
                    post(inner.as_deref_mut(), json!({ "kind": "downloading", "version": version, "percent": percent, "transferred": transferred, "total": total }));
                }
            };
            let done = stage(&config["feedUrl"], &manifest, &install, &mut progress, &fetch);
            let next = match done {
                Ok(_) => json!({ "kind": "staged", "version": version, "restartAction": "restart" }),
                Err(e) => {
                    eprintln!("[orkestri-update] {}", e.message);
                    json!({ "kind": "failed" })
                }
            };
            post(inner, next);
        };
        if self.jobs.is_some() {
            std::thread::spawn(move || run(None));
        } else {
            run(Some(self));
        }
    }
}

/// curl.exe of the system: one GET, the body as it arrives; a status of 400 or more is an error at its end.
pub fn curl(url: &str) -> Result<Box<dyn Read + Send>, FetchError> {
    struct Body(std::process::Child);
    impl Read for Body {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.stdout.as_mut().unwrap().read(buf)?;
            if n == 0 {
                let status = self.0.wait()?;
                if !status.success() {
                    let mut why = String::new();
                    let _ = self.0.stderr.as_mut().map(|e| e.read_to_string(&mut why));
                    return Err(std::io::Error::other(if why.trim().is_empty() { format!("curl {status}") } else { why.trim().to_string() }));
                }
            }
            Ok(n)
        }
    }
    let exe = ork_os::system_tool("curl");
    let child = std::process::Command::new(exe).args(["--silent", "--show-error", "--fail", "--location", "--proto", "=http,https", "--"]).arg(url)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).no_window().spawn().map_err(|e| e.to_string())?;
    Ok(Box::new(Body(child)))
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    fn keys() -> (String, String) {
        pem_pair([7u8; 32])
    }
    // A feed served from a folder, as the loopback server of the JS tests serves it.
    fn feed_of(dir: &Path) -> crate::Fetch {
        let dir = dir.to_path_buf();
        Arc::new(move |u: &str| {
            let name = url::Url::parse(u).unwrap().path().trim_start_matches('/').to_string();
            match std::fs::read(dir.join(&name)) {
                Ok(b) if !name.contains('/') => Ok(Box::new(std::io::Cursor::new(b)) as Box<dyn Read + Send>),
                _ => Err("HTTP 404".into()),
            }
        })
    }
    const FEED: &str = "http://127.0.0.1:1/";
    struct World {
        tmp: Tmp,
        payload: PathBuf,
        feed: PathBuf,
        install: PathBuf,
        manifest: Value,
    }
    fn world(version: &str) -> World {
        let tmp = Tmp::new("orkestri-update-");
        let (payload, feed, install) = (tmp.join("payload"), tmp.join("feed"), tmp.join("install"));
        write(payload.join("resources/app/main.cjs"), "new");
        write(install.join("old.txt"), "old");
        let manifest = pack(&payload, &feed, version, &keys().1, &["."], &[], "- Novo", "").unwrap();
        World { tmp, payload, feed, install, manifest }
    }
    fn config(public: &str) -> Value {
        json!({ "feedUrl": FEED, "publicKey": public })
    }
    fn msg<T: std::fmt::Debug>(r: U<T>) -> String {
        r.unwrap_err().message
    }

    #[test]
    fn pack_check_stage_apply_the_install_folder_changes_only_at_apply() {
        let w = world("0.2.0");
        let fetch = feed_of(&w.feed);
        let (status, manifest) = check(&config(&keys().0), "0.1.0", &fetch).unwrap();
        assert_eq!((status, &manifest), ("updateFound", &w.manifest));
        let mut seen = Vec::new();
        assert_eq!(stage(&json!(FEED), &manifest, &w.install, &mut |got, total| seen.push((got, total)), &fetch).unwrap(), "0.2.0");
        let size = f(&w.manifest["size"]) as u64;
        assert_eq!(seen.last(), Some(&(size, size)));
        assert_eq!(names(&w.install), ["old.txt"]);
        assert_eq!(names(w.tmp.path()), ["feed", "install", "install.next", "payload"], "no download or work leftovers");
        assert_eq!(staged_version(&w.install).as_deref(), Some("0.2.0"));
        assert_eq!(apply_staged_raw(&w.install, 0).unwrap().as_deref(), Some("0.2.0"));
        assert_eq!(read(w.install.join("resources/app/main.cjs")), "new");
        assert_eq!(json_of(w.install.join(MARKER))["version"], "0.2.0");
        assert_eq!(read(w.tmp.join("install.prev/old.txt")), "old");
        assert_eq!(apply_staged_raw(&w.install, 0).unwrap(), None);
    }

    #[test]
    fn the_notes_are_signed_and_an_install_keeps_its_own_feed_across_a_release() {
        let w = world("0.2.0");
        write(w.install.join(CONFIG), "{}");
        let (_, manifest) = check(&config(&keys().0), "0.1.0", &feed_of(&w.feed)).unwrap();
        assert_eq!(manifest["notes"], "- Novo");
        stage(&json!(FEED), &manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed)).unwrap();
        apply_staged_raw(&w.install, 0).unwrap();
        assert_eq!(read(w.install.join(CONFIG)), "{}");
        assert_eq!(json_of(w.install.join(MARKER))["notes"], "- Novo", "the panel after the restart reads them here");
    }

    #[test]
    fn without_a_config_file_an_install_checks_the_public_releases_with_the_built_in_key() {
        let tmp = Tmp::new("ork-updates-");
        let install = tmp.join("orkestri-next");
        std::fs::create_dir_all(&install).unwrap();
        let built_in = Engine::new(&install, "0.1.0").unwrap().config.unwrap();
        assert_eq!(built_in["feedUrl"], FEED_URL);
        assert!(feed_base(&built_in["feedUrl"]).is_ok() && public_key_of(&built_in["publicKey"]).is_ok());
        write(install.join(CONFIG), json!({ "feedUrl": "http://127.0.0.1:1/", "publicKey": keys().0 }).to_string());
        assert_eq!(Engine::new(&install, "0.1.0").unwrap().config.unwrap()["feedUrl"], "http://127.0.0.1:1/", "the file wins");
    }

    #[test]
    fn same_or_older_version_is_not_an_update() {
        let w = world("0.2.0");
        for current in ["0.2.0", "0.3.0", "1.0.0"] {
            assert_eq!(check(&config(&keys().0), current, &feed_of(&w.feed)).unwrap().0, "upToDate");
        }
        assert!(newer("0.10.0", "0.9.9").unwrap(), "numeric, not text order");
    }

    #[test]
    fn a_manifest_that_is_not_signed_by_the_configured_key_is_refused() {
        let w = world("0.2.0");
        let other = pem_pair([9u8; 32]).0;
        assert!(msg(check(&config(&other), "0.1.0", &feed_of(&w.feed))).contains("signature does not verify"));
        let latest = w.feed.join("latest.json");
        let mut envelope = json_of(&latest);
        envelope["manifest"] = st(&envelope["manifest"]).replace("0.2.0", "9.9.9").into();
        std::fs::write(&latest, envelope.to_string()).unwrap();
        assert!(msg(check(&config(&keys().0), "0.1.0", &feed_of(&w.feed))).contains("signature does not verify"));
        // An RSA key: a DER of another algorithm.
        let rsa = "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAu1SU1LfVLPHCozMxH2Mo\n-----END PUBLIC KEY-----\n";
        assert!(msg(check(&config(rsa), "0.1.0", &feed_of(&w.feed))).contains("must be Ed25519"));
    }

    #[test]
    fn a_changed_archive_is_refused_and_nothing_is_staged() {
        let w = world("0.2.0");
        let archive = w.feed.join(st(&w.manifest["file"]));
        let mut bytes = std::fs::read(&archive).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(&archive, &bytes).unwrap();
        assert!(msg(stage(&json!(FEED), &w.manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed))).contains("does not match the signed manifest"));
        assert_eq!(names(w.tmp.path()), ["feed", "install", "payload"], "a refused download is gone when stage answers");
        bytes.push(0);
        std::fs::write(&archive, &bytes).unwrap();
        assert!(msg(stage(&json!(FEED), &w.manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed))).contains("larger than the signed size"));
        assert_eq!(names(w.tmp.path()), ["feed", "install", "payload"]);
        assert_eq!(apply_staged_raw(&w.install, 0).unwrap(), None);
        assert_eq!(names(&w.install), ["old.txt"]);
    }

    #[test]
    fn signed_but_malformed_manifests_are_refused() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let sign = |fields: Value| {
            let mut m = json!({ "product": "Orkestri", "version": "0.2.0", "file": "a.tgz", "size": 1, "sha256": "a".repeat(64) });
            m.as_object_mut().unwrap().extend(obj(fields));
            let manifest = m.to_string();
            json!({ "manifest": manifest, "signature": base64::engine::general_purpose::STANDARD.encode(key.sign(manifest.as_bytes()).to_bytes()) })
        };
        let public = json!(keys().0);
        assert_eq!(read_manifest(&sign(json!({})), &public).unwrap()["file"], "a.tgz");
        for fields in [json!({ "file": "../a.tgz" }), json!({ "file": "sub/a.tgz" }), json!({ "file": "https://other.example/a.tgz" }), json!({ "file": 7 }), json!({ "product": "Other" }),
            json!({ "version": "1.2" }), json!({ "size": 0 }), json!({ "sha256": "xyz" })] {
            assert!(msg(read_manifest(&sign(fields.clone()), &public)).contains("Malformed update manifest"), "{fields}");
        }
        assert!(msg(read_manifest(&Value::Null, &public)).contains("Malformed update manifest"));
    }

    #[test]
    fn feed_rules_https_only_missing_feed_is_unreachable_a_version_is_packed_once() {
        let w = world("0.2.0");
        let fetch = feed_of(&w.feed);
        assert!(msg(check(&json!({ "feedUrl": "http://example.invalid/", "publicKey": keys().0 }), "0.1.0", &fetch)).contains("must be https"));
        assert!(check(&json!({ "feedUrl": format!("{FEED}missing/"), "publicKey": keys().0 }), "0.1.0", &fetch).unwrap_err().unreachable);
        let real: crate::Fetch = Arc::new(curl);
        assert!(check(&json!({ "feedUrl": "http://127.0.0.1:9/", "publicKey": keys().0 }), "0.1.0", &real).unwrap_err().unreachable);
        assert!(msg(pack(&w.payload, &w.feed, "0.2.0", &keys().1, &["."], &[], "", "")).contains("already packed"));
        assert!(msg(pack(&w.payload, &w.payload.join("out"), "0.2.1", &keys().1, &["."], &[], "", "")).contains("outside the payload"));
    }

    #[test]
    fn bundle_of_two_folders_machine_files_are_left_out_and_a_release_of_another_layout_is_refused() {
        let tmp = Tmp::new("orkestri-update-");
        let (dist, feed) = (tmp.join("dist"), tmp.join("feed"));
        for file in ["orkestri/Orkestri.exe", "orkestri-core-v2/daemon.cjs", "orkestri-core-v2/codex", "orkestri-core-v2/codex.cmd", "stale/x"] {
            write(dist.join(file), file);
        }
        let manifest = pack(&dist, &feed, "0.2.0", &keys().1, &["orkestri", "orkestri-core-v2"], &["orkestri-core-v2/codex", "orkestri-core-v2/codex.cmd"], "", "").unwrap();
        let (bundle, app) = (tmp.join("friend/dist"), tmp.join("friend-app/orkestri"));
        for dir in [bundle.join("orkestri"), bundle.join("orkestri-core-v2"), app.join("resources")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        stage(&json!("https://feed.invalid/"), &manifest, &bundle, &mut |_, _| {}, &feed_of(&feed)).unwrap();
        assert_eq!(apply_staged_raw(&bundle, 0).unwrap().as_deref(), Some("0.2.0"));
        let mut expected = vec!["orkestri".to_string(), "orkestri-core-v2".into(), MARKER.into()];
        expected.sort();
        assert_eq!(names(&bundle), expected, "no stale");
        assert_eq!(names(bundle.join("orkestri-core-v2")), ["daemon.cjs"], "no codex shims");
        assert!(msg(stage(&json!("https://feed.invalid/"), &manifest, &app, &mut |_, _| {}, &feed_of(&feed))).contains("layout does not match this install: no resources"));
        assert_eq!(staged_version(&app), None);
    }

    #[test]
    fn apply_waits_for_a_folder_that_is_still_in_use_and_gives_up_harmlessly_without_a_wait() {
        let w = world("0.2.0");
        stage(&json!(FEED), &w.manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed)).unwrap();
        // Another process keeps the folder as its working directory for a moment, like an app that is still closing.
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(w.install.join("old.txt")).unwrap();
        let holder = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(700)); drop(held); });
        assert_eq!(apply_staged_raw(&w.install, 0).unwrap(), None);
        assert_eq!(names(&w.install), ["old.txt"]);
        assert_eq!(staged_version(&w.install).as_deref(), Some("0.2.0"), "still staged");
        assert_eq!(apply_staged_raw(&w.install, 10000).unwrap().as_deref(), Some("0.2.0"));
        assert_eq!(read(w.install.join("resources/app/main.cjs")), "new");
        holder.join().unwrap();
    }

    #[test]
    fn apply_goes_in_while_a_process_keeps_the_install_as_its_working_folder() {
        // BUGS #573: Handy, started by Orkestri, had the install as its working folder; the folder could not be renamed.
        let w = world("0.2.0");
        stage(&json!(FEED), &w.manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed)).unwrap();
        let mut holder = std::process::Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).current_dir(&w.install)
            .stdout(std::process::Stdio::null()).spawn().unwrap();
        let applied = apply_staged_raw(&w.install, 300);
        holder.kill().unwrap();
        let _ = holder.wait();
        assert_eq!(applied.unwrap().as_deref(), Some("0.2.0"));
        assert_eq!(read(w.install.join("resources/app/main.cjs")), "new");
        assert_eq!(staged_version(&w.install), None);
    }

    #[test]
    fn apply_goes_in_while_a_program_of_the_release_before_still_runs() {
        // BUGS #644: it runs from <install>.prev, which cannot be emptied, so nothing could take its place.
        let w = world("0.2.0");
        stage(&json!(FEED), &w.manifest, &w.install, &mut |_, _| {}, &feed_of(&w.feed)).unwrap();
        let old = w.tmp.join("install.prev/bin");
        std::fs::create_dir_all(&old).unwrap();
        write(w.install.join("bin/cli.txt"), "cli");
        std::fs::copy(r"C:\Windows\System32\PING.EXE", old.join("orkestri.exe")).unwrap();
        let mut holder = std::process::Command::new(old.join("orkestri.exe")).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let applied = apply_staged_raw(&w.install, 300);
        holder.kill().unwrap();
        let _ = holder.wait();
        assert_eq!(applied.unwrap().as_deref(), Some("0.2.0"));
        assert_eq!(read(w.install.join("resources/app/main.cjs")), "new");
        assert_eq!(staged_version(&w.install), None);
    }

    #[test]
    fn config_absent_file_means_off_a_wrong_file_is_an_error() {
        let tmp = Tmp::new("orkestri-update-");
        let file = tmp.join("update-config.json");
        assert_eq!(load_config(&file).unwrap(), None);
        write(&file, json!({ "feedUrl": "https://feed.invalid/orkestri", "publicKey": keys().0 }).to_string());
        assert_eq!(load_config(&file).unwrap(), Some(json!({ "feedUrl": "https://feed.invalid/orkestri", "publicKey": keys().0 })));
        write(&file, json!({ "feedUrl": "http://feed.invalid/", "publicKey": keys().0 }).to_string());
        assert!(msg(load_config(&file)).contains("must be https"));
        write(&file, json!({ "feedUrl": "https://feed.invalid/", "publicKey": "not a key" }).to_string());
        assert!(load_config(&file).is_err());
    }

    // ---- index.test.cjs and update-ipc.test.cjs, through the desktop ----

    struct Desk {
        _tmp: Tmp,
        i: Inner,
        rx: Receiver<(String, Value)>,
        install: PathBuf,
        quits: Arc<Mutex<usize>>,
    }
    fn desk(config: Option<Value>, fetch: crate::Fetch) -> Desk {
        let tmp = Tmp::new("ork-updates-");
        let install = tmp.join("dist/orkestri-next");
        write(install.join("resources/app/page.txt"), "old");
        let (mut i, rx) = open(&tmp, options("a"));
        i.updates = Some(Engine::with_config(&install, "0.1.0", config));
        i.o.fetch = fetch;
        let quits: Arc<Mutex<usize>> = Default::default();
        let q = quits.clone();
        i.o.quit = Box::new(move || { *q.lock().unwrap() += 1; Ok(()) });
        Desk { _tmp: tmp, i, rx, install, quits }
    }
    fn released(dir: &Path) -> crate::Fetch {
        let payload = dir.join("payload");
        write(payload.join("resources/app/page.txt"), "new");
        pack(&payload, &dir.join("feed"), "0.1.1", &keys().1, &["."], &[], "## 0.1.1\n- Novo", "- Novidade").unwrap();
        let inner = feed_of(&dir.join("feed"));
        // One byte at a time, so the download is seen moving.
        Arc::new(move |u: &str| inner(u).map(|mut r| { let mut all = Vec::new(); r.read_to_end(&mut all).unwrap(); Box::new(OneByOne(all, 0)) as Box<dyn Read + Send> }))
    }
    struct OneByOne(Vec<u8>, usize);
    impl Read for OneByOne {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.1 >= self.0.len() || buf.is_empty() {
                return Ok(0);
            }
            buf[0] = self.0[self.1];
            self.1 += 1;
            Ok(1)
        }
    }

    #[test]
    fn state_check_progress_restart_and_the_next_start_move_the_install_to_the_new_version() {
        let feed = Tmp::new("ork-updates-feed-");
        let mut d = desk(Some(config(&keys().0)), released(feed.path()));
        assert_eq!(ok(&mut d.i, "updates.state", json!([])), json!({ "supported": true, "canCheck": true, "checking": false, "current": "0.1.0", "download": { "kind": "idle" } }));
        assert_eq!(ok(&mut d.i, "updates.restartAndInstall", json!([])), json!(false), "nothing staged yet");
        assert_eq!(ok(&mut d.i, "updates.check", json!([])), json!({ "status": "updateFound", "current": "0.1.0", "version": "0.1.1" }));
        let events: Vec<(String, Value)> = d.rx.try_iter().collect();
        assert!(events.iter().all(|(n, _)| n == "updates.onProgress"));
        let kinds: Vec<Value> = events.iter().map(|(_, p)| if p["kind"] == "downloading" { p["percent"].clone() } else { p["kind"].clone() }).collect();
        assert_eq!(kinds.first(), Some(&json!(0)));
        assert_eq!(kinds.last(), Some(&json!("staged")));
        let percents: Vec<i64> = kinds.iter().filter_map(Value::as_i64).collect();
        assert!(percents.windows(2).all(|w| w[0] < w[1]) && percents.len() > 2, "one push per percent: {percents:?}");
        assert_eq!(ok(&mut d.i, "updates.state", json!([]))["download"], json!({ "kind": "staged", "version": "0.1.1", "restartAction": "restart" }));
        assert_eq!(read(d.install.join("resources/app/page.txt")), "old", "the running install is untouched");
        assert_eq!(ok(&mut d.i, "updates.check", json!([])), json!({ "status": "staged", "current": "0.1.0", "version": "0.1.1" }), "not downloaded twice");
        assert_eq!(ok(&mut d.i, "updates.restartAndInstall", json!([])), json!(true));
        assert_eq!(*d.quits.lock().unwrap(), 1);
        assert_eq!(apply_staged(&d.install, 0).unwrap().as_deref(), Some("0.1.1"));
        assert_eq!(read(d.install.join("resources/app/page.txt")), "new");
        assert_eq!(current_version(&d.install, "0.1.0"), "0.1.1");
        d.i.updates = Some(Engine::with_config(&d.install, "0.1.0", Some(config(&keys().0))));
        assert_eq!(ok(&mut d.i, "updates.check", json!([])), json!({ "status": "upToDate", "current": "0.1.1" }));
    }

    #[test]
    fn peek_offers_an_update_with_its_notes_and_downloads_nothing() {
        let feed = Tmp::new("ork-updates-feed-");
        let mut d = desk(Some(config(&keys().0)), released(feed.path()));
        assert_eq!(ok(&mut d.i, "updates.peek", json!([])), json!({ "status": "checking", "current": "0.1.0" }));
        let events: Vec<(String, Value)> = d.rx.try_iter().collect();
        let date = events[0].1["date"].clone();
        assert!(date.as_str().is_some_and(|d| d.starts_with("20")), "the release date, for the panel: {date}");
        assert_eq!(events, [("updates.onProgress".to_string(), json!({ "kind": "available", "version": "0.1.1", "notes": "## 0.1.1\n- Novo", "notesPt": "- Novidade", "date": date }))]);
        assert_eq!(staged_version(&d.install), None);
        assert_eq!(ok(&mut d.i, "updates.state", json!([]))["download"]["kind"], "available");
        // "Baixar e instalar" is the check: it downloads, its first push with the notes.
        ok(&mut d.i, "updates.check", json!([]));
        assert_eq!(d.rx.try_iter().next().unwrap().1["notes"], "## 0.1.1\n- Novo");
        assert_eq!(ok(&mut d.i, "updates.peek", json!([])), json!({ "status": "staged", "current": "0.1.0", "version": "0.1.1" }));
        let mut off = desk(None, Arc::new(|_: &str| panic!("nothing is asked")));
        assert_eq!(ok(&mut off.i, "updates.peek", json!([]))["status"], "unavailable");
    }

    #[test]
    fn results_map_to_the_upstream_statuses() {
        let feeds: Vec<Tmp> = (0..3).map(|_| Tmp::new("ork-updates-feed-")).collect();
        let mut up = desk(Some(config(&keys().0)), released(feeds[0].path()));
        up.i.updates.as_mut().unwrap().version = "0.1.1".into();
        assert_eq!(ok(&mut up.i, "updates.check", json!([])), json!({ "status": "upToDate", "current": "0.1.1" }));
        let mut down = desk(Some(config(&keys().0)), Arc::new(|_: &str| Err("connect ECONNREFUSED".to_string())));
        assert_eq!(ok(&mut down.i, "updates.check", json!([])), json!({ "status": "unreachable", "current": "0.1.0" }));
        let mut forged = desk(Some(config(&pem_pair([9u8; 32]).0)), released(feeds[1].path()));
        assert_eq!(ok(&mut forged.i, "updates.check", json!([])), json!({ "status": "failed", "current": "0.1.0", "message": "Update signature does not verify" }));
        // A download that fails: the state says so and nothing is offered for a restart.
        let good = released(feeds[2].path());
        let failing: crate::Fetch = Arc::new(move |u: &str| if u.ends_with("latest.json") { good(u) } else { Err("disk".to_string()) });
        let mut broken = desk(Some(config(&keys().0)), failing);
        ok(&mut broken.i, "updates.check", json!([]));
        assert_eq!(broken.rx.try_iter().last().unwrap().1, json!({ "kind": "failed" }));
        assert_eq!(ok(&mut broken.i, "updates.restartAndInstall", json!([])), json!(false));
        assert_eq!(*broken.quits.lock().unwrap(), 0);
    }

    #[test]
    fn without_a_config_next_to_the_install_updates_are_off_and_a_folder_staged_earlier_is_offered_at_start() {
        let mut off = desk(None, Arc::new(|_: &str| panic!("nothing is asked")));
        assert_eq!(ok(&mut off.i, "updates.state", json!([])), json!({ "supported": false, "canCheck": false, "checking": false, "current": "0.1.0", "download": { "kind": "idle" } }));
        assert_eq!(ok(&mut off.i, "updates.check", json!([])), json!({ "status": "unavailable", "current": "0.1.0" }));
        assert_eq!(ok(&mut off.i, "updates.restartAndInstall", json!([])), json!(false));
        write(with_suffix(&off.install, ".next").join(MARKER), json!({ "version": "0.2.0" }).to_string());
        assert_eq!(Engine::with_config(&off.install, "0.1.0", None).download, json!({ "kind": "staged", "version": "0.2.0", "restartAction": "restart" }));
    }

    #[test]
    fn an_update_never_targets_dist_orkestri_or_any_folder_other_than_orkestri_next() {
        for install in ["C:\\repo\\dist\\orkestri", "C:\\repo\\dist", "dist/orkestri-next"] {
            assert_eq!(Engine::new(Path::new(install), "0.1.0").err().unwrap().code, "update-install-refused", "{install}");
            assert_eq!(apply_staged(Path::new(install), 0).unwrap_err().code, "update-install-refused");
        }
        let tmp = Tmp::new("ork-updates-");
        let (mut i, _) = open(&tmp, options("a"));
        assert_eq!(i.call("updates.state", vec![], None).unwrap_err(), "Orkestri bridge: not-implemented (updates.state)", "no install: no update method");
    }

}
