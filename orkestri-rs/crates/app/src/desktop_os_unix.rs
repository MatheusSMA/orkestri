// Own (owner request 2026-11-27, BUGS #353): the system's side on Linux, the twin of desktop_host's Windows `os`: the
// desktop's own tools (zenity or kdialog for the file boxes and the question, gio for the trash, notify-send for the
// notifications, xclip or wl-clipboard for the clipboard, import or grim for a picture of the screen). A tool that is
// not installed fails with its name, the app goes on.
#![allow(dead_code)]
use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(program: &str, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { format!("{program} is not installed") } else { e.to_string() }
    })
}

fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// shell.trashItem: one entry to the desktop's trash.
pub fn trash(path: &Path) -> Result<(), String> {
    let out = run("gio", &["trash", "--", &path.to_string_lossy()])?;
    if out.status.success() { Ok(()) } else { Err(format!("Failed to move item to trash: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

/// Electron's showSaveDialog / showOpenDialog with the same options, in zenity's (else kdialog's) box.
fn dialog(options: &Value, save: bool) -> Result<Vec<String>, String> {
    if let Ok(answer) = std::env::var("ORK_DIALOG_ANSWER") {
        return Ok(answer.split('|').filter(|p| !p.is_empty()).map(str::to_owned).collect());
    }
    let properties: Vec<&str> = options["properties"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let (folder, many) = (properties.contains(&"openDirectory"), properties.contains(&"multiSelections"));
    let mut args: Vec<String> = vec!["--file-selection".into(), "--separator=\n".into()];
    if save { args.extend(["--save".into(), "--confirm-overwrite".into()]); }
    if folder { args.push("--directory".into()); }
    if many { args.push("--multiple".into()); }
    if let Some(title) = options["title"].as_str() { args.push(format!("--title={title}")); }
    if let Some(start) = options["defaultPath"].as_str().filter(|p| !p.is_empty()) { args.push(format!("--filename={start}")); }
    for f in options["filters"].as_array().into_iter().flatten() {
        let spec = f["extensions"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|e| if e == "*" { "*".to_owned() } else { format!("*.{e}") }).collect::<Vec<_>>().join(" ");
        args.push(format!("--file-filter={} | {spec}", f["name"].as_str().unwrap_or("")));
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = match run("zenity", &refs) {
        Ok(out) => out,
        Err(_) => {
            let start = options["defaultPath"].as_str().filter(|p| !p.is_empty()).unwrap_or(".");
            let kind = if folder { "--getexistingdirectory" } else if save { "--getsavefilename" } else { "--getopenfilename" };
            let mut k = vec![kind, start];
            if many && !folder && !save { k.extend(["--multiple", "--separate-output"]); }
            run("kdialog", &k).map_err(|_| "no file box: install zenity (sudo apt install zenity)".to_string())?
        }
    };
    // Cancelled: nothing chosen.
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

/// Windows opens the box in a run of its own; never asked on Linux.
pub fn child(_args: &[String]) -> ! {
    std::process::exit(2)
}

pub fn save_dialog(options: &Value) -> Result<Option<String>, String> {
    dialog(options, true).map(|paths| paths.into_iter().next())
}

pub fn open_dialog(options: &Value) -> Result<Vec<String>, String> {
    dialog(options, false)
}

/// What the clipboard holds as `kind` (a MIME type), from wl-paste or xclip.
fn clipboard_read(kind: &str) -> Option<Vec<u8>> {
    let out = if wayland() { run("wl-paste", &["--no-newline", "--type", kind]) } else { run("xclip", &["-selection", "clipboard", "-t", kind, "-o"]) };
    out.ok().filter(|o| o.status.success()).map(|o| o.stdout)
}

fn clipboard_write(kind: &str, bytes: &[u8]) -> Result<(), String> {
    let mut child = if wayland() {
        Command::new("wl-copy").args(["--type", kind]).stdin(Stdio::piped()).spawn()
    } else {
        Command::new("xclip").args(["-selection", "clipboard", "-t", kind, "-i"]).stdin(Stdio::piped()).spawn()
    }.map_err(|_| "no clipboard tool: install xclip or wl-clipboard".to_string())?;
    child.stdin.take().unwrap().write_all(bytes).map_err(|e| e.to_string())?;
    child.wait().map_err(|e| e.to_string())?;
    Ok(())
}

/// The files copied in the file manager (text/uri-list), as paths.
pub fn clipboard_files() -> Vec<String> {
    let Some(list) = clipboard_read("text/uri-list") else { return vec![] };
    String::from_utf8_lossy(&list).lines().filter_map(|l| l.trim().strip_prefix("file://")).map(decode_uri).collect()
}

fn decode_uri(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn paste_keys_down() -> bool {
    false
}

pub fn clipboard_text() -> Result<String, String> {
    clipboard_read("text/plain;charset=utf-8").or_else(|| clipboard_read("UTF8_STRING")).or_else(|| clipboard_read("text/plain"))
        .map(|b| String::from_utf8_lossy(&b).into_owned()).ok_or_else(|| "clipboard empty".into())
}

pub fn clipboard_png(png: &[u8]) -> Result<(), String> {
    clipboard_write("image/png", png)
}

pub fn clipboard_picture(png: &[u8], _width: u32, _height: u32, _rgba: &[u8]) -> Result<(), String> {
    clipboard_write("image/png", png)
}

/// The whole desktop as a PNG.
pub fn screen_png(path: &Path) -> Result<(), String> {
    let file = path.to_string_lossy();
    let tries: [(&str, Vec<&str>); 3] = [("import", vec!["-window", "root", &file]), ("grim", vec![&file]), ("gnome-screenshot", vec!["-f", &file])];
    for (program, args) in tries {
        if run(program, &args).is_ok_and(|o| o.status.success()) && path.is_file() {
            return Ok(());
        }
    }
    Err("no screenshot tool: install imagemagick (or grim on Wayland)".into())
}

pub const APP_ID: &str = "br.matheus.orkestri.next";
pub fn app_id() {}

pub static SYSTEM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static TURN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// A notification of the desktop: the title, then subtitle and body joined by " · ".
pub fn notify(note: &Value) -> Result<(), String> {
    if std::env::var_os("ORK_OFFSCREEN").is_some() || !SYSTEM.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let body = [&note["subtitle"], &note["body"]].iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let title = note["title"].as_str().unwrap_or("Orkestri");
    run("notify-send", &["--app-name=Orkestri", "--icon=orkestri", title, &body]).map(drop)
}

pub static CLICKED: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);

/// The window to the front: asked of egui by the caller on Linux; nothing to do by handle.
pub fn raise(_window: isize) {
    crate::bridge::repaint();
}

/// The quit question in zenity's box. It has no check box: "don't ask again" is a third button, which ends the app too
/// (Own, BUGS #632).
pub fn confirm(question: &Value, _owner: isize) -> (bool, bool) {
    let text = |key: &str| question[key].as_str().unwrap_or_default().to_owned();
    let buttons: Vec<String> = question["buttons"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_owned)).collect();
    let cancel = question["cancelId"].as_i64().unwrap_or(1) as usize;
    let yes = (0..buttons.len()).find(|&i| i != cancel).and_then(|i| buttons.get(i)).cloned().unwrap_or_else(|| "OK".into());
    let no = buttons.get(cancel).cloned().unwrap_or_else(|| "Cancel".into());
    let message = [text("message"), text("detail")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n");
    let again = format!("{yes} ({})", text("checkboxLabel").to_lowercase());
    match run("zenity", &["--question", &format!("--extra-button={again}"), &format!("--title={}", text("title")), &format!("--text={message}"), &format!("--ok-label={yes}"), &format!("--cancel-label={no}")]) {
        // An extra button answers its own text, with the code of a cancel.
        Ok(out) if String::from_utf8_lossy(&out.stdout).trim() == again => (true, true),
        Ok(out) => (out.status.success(), false),
        // No box to ask in: the app ends as asked.
        Err(_) => (true, false),
    }
}

/// No tray icon on Linux yet: the window stays (the close action falls back to ending the app, desktop_host).
pub fn hide_to_tray(_window: isize, _texts: &Value, _on_quit: impl Fn() + Send + Sync + 'static) {}

pub fn show_window(_window: isize) {}

pub fn remove_tray() {}
