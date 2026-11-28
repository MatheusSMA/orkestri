//! Zed's controller (Orkestri's `controller`, docs: the package README): `controller.exe <op> [args]`, run by Orkestri
//! once per `orkestri code "<card>" <op>` of a linked terminal, with the card in ORKESTRI_* variables. Its output is the
//! answer, an exit code of 1 the error. A stateless Zed offers nothing from outside (no pipe, no CLI to it), so `open`
//! types into its file finder: the key the package's defaults bind to `file_finder::Toggle` (F24), the path, Enter,
//! posted to the card's window. gpui takes keys only while it thinks its window is active, so an inactive window is
//! told it is (a posted WM_ACTIVATE, nothing is activated) and then that it is not.
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

#[link(name = "user32")]
unsafe extern "system" {
    fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
    fn GetForegroundWindow() -> isize;
    fn InternalGetWindowText(window: isize, text: *mut u16, size: i32) -> i32;
}

const WM_ACTIVATE: u32 = 0x0006;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const VK_RETURN: u16 = 0x0D;
const VK_F24: u16 = 0x87;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let answer = match args.first().map(String::as_str).unwrap_or_default() {
        // The package's last setup step, not an agent's op (the manual does not offer it; it only makes folders).
        "prepare" => prepare(),
        "open" if args.len() == 2 => open(&args[1]),
        "open" => Err("Usage: open path[:line[:column]]".into()),
        op => Err(format!("{op} is not offered by this program: only open path[:line[:column]]")),
    };
    match answer {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

/// Zed 1.29 panics at start ("failed to determine LocalAppData directory") when `%USERPROFILE%\AppData\Local` is
/// missing: it asks Windows for that known folder (its temp folder, whatever `--user-data-dir` says), which Windows
/// gives only when it exists, and Orkestri points USERPROFILE at its profile's home, which starts without it. Run as
/// a setup step (each install, update or enable), with Orkestri's environment.
fn prepare() -> Result<String, String> {
    let home = std::env::var_os("USERPROFILE").filter(|h| !h.is_empty()).ok_or("USERPROFILE is not set")?;
    for folder in ["AppData\\Local", "AppData\\Roaming"] {
        let path = Path::new(&home).join(folder);
        std::fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok("ready".into())
}

/// Opens `target` (`path[:line[:column]]`, a relative path from the folder the agent asked from) through Zed's file
/// finder; answers once the window's title names the file (about a second).
fn open(target: &str) -> Result<String, String> {
    let window: isize = std::env::var("ORKESTRI_WINDOW").ok().and_then(|w| w.parse().ok()).unwrap_or(0);
    if window == 0 {
        return Err("its program is still starting".into());
    }
    // Zed's finder finds no file by a path with `/` in it on Windows (measured: `outra-pasta/NOTA.md` did not open).
    let path = Path::new(&std::env::var("ORKESTRI_CWD").unwrap_or_default()).join(target).to_string_lossy().replace('/', "\\");
    let name = Path::new(path.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':')).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        let key = |vk: u16| {
            PostMessageW(window, WM_KEYDOWN, vk as usize, 1);
            PostMessageW(window, WM_KEYUP, vk as usize, 0xC000_0001u32 as isize);
        };
        let active = GetForegroundWindow() == window;
        if !active {
            PostMessageW(window, WM_ACTIVATE, 1, 0);
        }
        key(VK_F24);
        sleep(Duration::from_millis(200));
        for unit in path.encode_utf16() {
            PostMessageW(window, WM_CHAR, unit as usize, 1);
        }
        // The finder finds the path before Enter takes it (measured: 0.6 s is enough).
        sleep(Duration::from_millis(600));
        key(VK_RETURN);
        let mut title = [0u16; 512];
        let mut shown = false;
        for _ in 0..20 {
            sleep(Duration::from_millis(100));
            let n = InternalGetWindowText(window, title.as_mut_ptr(), title.len() as i32);
            if !name.is_empty() && String::from_utf16_lossy(&title[..n.max(0) as usize]).contains(&name) {
                shown = true;
                break;
            }
        }
        if !active {
            PostMessageW(window, WM_ACTIVATE, 0, 0);
        }
        if shown { Ok(format!("opened {path}")) } else { Err(format!("{path} was typed into its go-to-file prompt but did not open")) }
    }
}
