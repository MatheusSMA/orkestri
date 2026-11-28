//! Own (owner request 2026-11-27, BUGS #353): `orkestri computer` on Linux, the same commands through the desktop's
//! own tools: `xdotool` (pointer, keys, typing, windows), `wmctrl` (the window list) and ImageMagick's `import` (or
//! `grim` on Wayland) for the screenshot. A missing tool is named in the error. No "Orkestri" pointer badge here.
use std::process::Command;

pub const USAGE: &str = "Usage: computer screenshot [\"Window\"] | windows | focus \"Window\" | move X Y | click X Y [right|double] | drag X1 Y1 X2 Y2 | type \"text\" | key ctrl+c | scroll DY";

fn tool(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).stdin(std::process::Stdio::null()).output()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("{program} is not installed (sudo apt install {})", package(program)) } else { e.to_string() })?;
    if !out.status.success() {
        return Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn package(program: &str) -> &str {
    match program {
        "import" => "imagemagick",
        other => other,
    }
}

pub fn run(args: &[String]) -> Result<String, String> {
    let n = |i: usize| args.get(i).and_then(|v| v.parse::<i32>().ok()).ok_or_else(|| USAGE.to_string());
    let at = |x: i32, y: i32| tool("xdotool", &["mousemove", &x.to_string(), &y.to_string()]).map(drop);
    match args.first().map(String::as_str) {
        Some("screenshot") => screenshot(args.get(1).map(String::as_str)),
        Some("windows") => Ok(windows()?.into_iter().map(|(_, t, x, y, w, h)| format!("{t}  [{x} {y} {w}x{h}]")).collect::<Vec<_>>().join("\n")),
        Some("focus") => {
            let (id, t, ..) = find(args.get(1).ok_or(USAGE)?)?;
            tool("xdotool", &["windowactivate", &id])?;
            Ok(format!("focused {t}"))
        }
        Some("move") => { at(n(1)?, n(2)?)?; Ok("moved".into()) }
        Some("click") => {
            at(n(1)?, n(2)?)?;
            let button = if args.get(3).map(String::as_str) == Some("right") { "3" } else { "1" };
            let times = if args.get(3).map(String::as_str) == Some("double") { "2" } else { "1" };
            tool("xdotool", &["click", "--repeat", times, button])?;
            Ok("clicked".into())
        }
        Some("drag") => {
            at(n(1)?, n(2)?)?;
            tool("xdotool", &["mousedown", "1"])?;
            at(n(3)?, n(4)?)?;
            tool("xdotool", &["mouseup", "1"])?;
            Ok("dragged".into())
        }
        Some("scroll") => {
            let dy = n(1)?;
            let (button, times) = if dy > 0 { ("5", dy / 100) } else { ("4", -dy / 100) };
            tool("xdotool", &["click", "--repeat", &times.max(1).to_string(), button])?;
            Ok("scrolled".into())
        }
        Some("type") => {
            let text = args.get(1).ok_or(USAGE)?;
            tool("xdotool", &["type", "--", text])?;
            Ok(format!("typed {} characters", text.chars().count()))
        }
        Some("key") => {
            let combo = args.get(1).ok_or(USAGE)?;
            let keys: Vec<String> = combo.split('+').map(|k| keysym(k.trim())).collect();
            tool("xdotool", &["key", &keys.join("+")])?;
            Ok(format!("pressed {combo}"))
        }
        _ => Err(USAGE.into()),
    }
}

/// A key as people write it, as X names it.
fn keysym(name: &str) -> String {
    match name.to_lowercase().as_str() {
        "ctrl" | "control" => "ctrl".into(),
        "alt" => "alt".into(),
        "shift" => "shift".into(),
        "win" | "super" | "cmd" | "meta" => "super".into(),
        "enter" | "return" => "Return".into(),
        "esc" | "escape" => "Escape".into(),
        "tab" => "Tab".into(),
        "space" => "space".into(),
        "backspace" => "BackSpace".into(),
        "delete" | "del" => "Delete".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "Prior".into(),
        "pagedown" => "Next".into(),
        k if k.len() > 1 && k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase(),
        k => k.into(),
    }
}

/// The windows with a title: (id, title, x, y, width, height), from `wmctrl -lG`.
fn windows() -> Result<Vec<(String, String, i32, i32, i32, i32)>, String> {
    Ok(tool("wmctrl", &["-lG"])?.lines().filter_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 8 { return None; }
        let num = |i: usize| f[i].parse::<i32>().ok();
        let title = f[7..].join(" ");
        (num(4)? > 40 && num(5)? > 40 && !title.is_empty()).then(|| (f[0].to_owned(), title, num(2).unwrap_or(0), num(3).unwrap_or(0), num(4).unwrap_or(0), num(5).unwrap_or(0)))
    }).collect())
}

fn find(name: &str) -> Result<(String, String, i32, i32, i32, i32), String> {
    let key = name.to_lowercase();
    let mut all: Vec<_> = windows()?.into_iter().filter(|w| w.1.to_lowercase().contains(&key)).collect();
    all.sort_by_key(|w| (w.1.to_lowercase() != key, w.1.len()));
    all.into_iter().next().ok_or_else(|| format!("No visible window named like {name:?}; `orkestri computer windows` lists them"))
}

fn screenshot(window: Option<&str>) -> Result<String, String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = std::env::temp_dir().join(format!("orkestri-screen-{stamp}.png"));
    let file = path.display().to_string();
    let (what, x, y) = match window {
        Some(name) => {
            let (id, t, x, y, ..) = find(name)?;
            tool("import", &["-window", &id, &file])?;
            (t, x, y)
        }
        None => {
            if tool("import", &["-window", "root", &file]).is_err() {
                tool("grim", &[&file])?;
            }
            ("desktop".to_string(), 0, 0)
        }
    };
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).map_err(|e| e.to_string())?));
    let info = decoder.read_info().map_err(|e| e.to_string())?;
    let (w, h) = (info.info().width, info.info().height);
    Ok(format!("{file} ({what}, {w}x{h}, origin {x},{y})"))
}
