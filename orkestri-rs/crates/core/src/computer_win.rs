//! Own (owner request 2026-11-24, BUGS #199): `orkestri computer`: an agent drives this computer, with no options to
//! set (the owner's wish): a screenshot (the whole desktop or one window) saved as a PNG whose path it reads, the
//! visible windows, a window brought to the front, the pointer moved, clicked or dragged, text typed, keys pressed,
//! the wheel turned. It runs in the `orkestri` command itself (the person's own session, the agent's terminal), so it
//! needs nothing started or allowed first. Coordinates are the desktop's pixels, as the screenshot shows them (with a
//! window's screenshot: from that window's top left, which `windows` lists).
use std::mem::size_of;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const USAGE: &str = "Usage: computer screenshot [\"Window\"] | windows | focus \"Window\" | move X Y | click X Y [right|double] | drag X1 Y1 X2 Y2 | type \"text\" | key ctrl+c | scroll DY";

pub fn run(args: &[String]) -> Result<String, String> {
    unsafe { windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let n = |i: usize| args.get(i).and_then(|v| v.parse::<i32>().ok()).ok_or_else(|| USAGE.to_string());
    // Own (owner request 2026-11-24, BUGS #212): while the agent moves, clicks, drags or types, a pointer named
    // "Orkestri" in its colour goes with the mouse, gliding to each place, so the person sees who is driving.
    let shown = matches!(args.first().map(String::as_str), Some("move" | "click" | "drag" | "type" | "key" | "scroll")).then(Badge::new).flatten();
    let pointer = |x: i32, y: i32| match &shown { Some(b) => b.glide(x, y), None => pointer(x, y) };
    let result = act(args, &n, &pointer);
    if let Some(b) = &shown {
        b.hold(std::time::Duration::from_millis(450));
    }
    result
}

fn act(args: &[String], n: &dyn Fn(usize) -> Result<i32, String>, pointer: &dyn Fn(i32, i32)) -> Result<String, String> {
    match args.first().map(String::as_str) {
        Some("screenshot") => screenshot(args.get(1).map(String::as_str)),
        Some("windows") => Ok(windows().into_iter().map(|(_, t, r)| format!("{t}  [{} {} {}x{}]", r.left, r.top, r.right - r.left, r.bottom - r.top)).collect::<Vec<_>>().join("\n")),
        Some("focus") => {
            let (h, t, _) = find(args.get(1).ok_or(USAGE)?)?;
            unsafe {
                if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
                // A foreground change is allowed after a key the system saw from this process (Alt), as Windows asks.
                key_event(VK_MENU, false);
                key_event(VK_MENU, true);
                SetForegroundWindow(h);
            }
            Ok(format!("focused {t}"))
        }
        Some("move") => { pointer(n(1)?, n(2)?); Ok("moved".into()) }
        Some("click") => {
            pointer(n(1)?, n(2)?);
            let (down, up) = if args.get(3).map(String::as_str) == Some("right") { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) } else { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) };
            let times = if args.get(3).map(String::as_str) == Some("double") { 2 } else { 1 };
            for _ in 0..times { mouse(down, 0); mouse(up, 0); }
            Ok("clicked".into())
        }
        Some("drag") => {
            pointer(n(1)?, n(2)?);
            mouse(MOUSEEVENTF_LEFTDOWN, 0);
            pointer(n(3)?, n(4)?); // the glide carries what is held
            mouse(MOUSEEVENTF_LEFTUP, 0);
            Ok("dragged".into())
        }
        Some("scroll") => { mouse(MOUSEEVENTF_WHEEL, -n(1)? * 120 / 100); Ok("scrolled".into()) }
        Some("type") => {
            let text = args.get(1).ok_or(USAGE)?;
            for u in text.encode_utf16() {
                unicode(u, false);
                unicode(u, true);
            }
            Ok(format!("typed {} characters", text.chars().count()))
        }
        Some("key") => {
            let combo = args.get(1).ok_or(USAGE)?;
            let keys: Vec<u16> = combo.split('+').map(|k| vk(k.trim()).ok_or_else(|| format!("unknown key {k}"))).collect::<Result<_, _>>()?;
            for k in &keys { key_event(*k, false); }
            for k in keys.iter().rev() { key_event(*k, true); }
            Ok(format!("pressed {combo}"))
        }
        _ => Err(USAGE.into()),
    }
}

fn vk(name: &str) -> Option<u16> {
    let lower = name.to_lowercase();
    Some(match lower.as_str() {
        "ctrl" | "control" => VK_CONTROL, "shift" => VK_SHIFT, "alt" => VK_MENU, "win" | "meta" | "super" => VK_LWIN,
        "enter" | "return" => VK_RETURN, "tab" => VK_TAB, "esc" | "escape" => VK_ESCAPE, "space" => VK_SPACE, "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE, "home" => VK_HOME, "end" => VK_END, "pageup" => VK_PRIOR, "pagedown" => VK_NEXT,
        "up" => VK_UP, "down" => VK_DOWN, "left" => VK_LEFT, "right" => VK_RIGHT,
        f if f.len() >= 2 && f.starts_with('f') && f[1..].parse::<u16>().is_ok_and(|n| (1..=24).contains(&n)) => VK_F1 + f[1..].parse::<u16>().unwrap() - 1,
        c if c.len() == 1 && c.as_bytes()[0].is_ascii_alphanumeric() => c.to_ascii_uppercase().as_bytes()[0] as u16,
        _ => return None,
    })
}

fn send(input: INPUT) {
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn key_event(vk: u16, up: bool) {
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    send(input);
}

fn unicode(unit: u16, up: bool) {
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT { wVk: 0, wScan: unit, dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
    send(input);
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) {
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_MOUSE;
    input.Anonymous.mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    send(input);
}

/// The "Orkestri" pointer: a window of its own over everything, that takes no click and no focus (layered, its
/// magenta see-through), drawn with GDI: an arrow and a label in the app's colour.
struct Badge(HWND);

const BADGE_INK: u32 = 0x7B45E0; // #E0457B as GDI's 0x00BBGGRR
const SEE_THROUGH: u32 = 0xFF00FF;

impl Badge {
    fn new() -> Option<Badge> {
        unsafe {
            let class: Vec<u16> = "OrkestriComputerBadge\0".encode_utf16().collect();
            let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: module, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let mut at = std::mem::zeroed();
            GetCursorPos(&mut at);
            let h = CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, at.x, at.y, 96, 44, std::ptr::null_mut(), std::ptr::null_mut(), module, std::ptr::null());
            if h.is_null() {
                return None;
            }
            SetLayeredWindowAttributes(h, SEE_THROUGH, 0, LWA_COLORKEY);
            ShowWindow(h, SW_SHOWNOACTIVATE);
            let badge = Badge(h);
            badge.place(at.x, at.y);
            Some(badge)
        }
    }

    /// The badge at the pointer's tip `(x, y)`, drawn again.
    fn place(&self, x: i32, y: i32) {
        unsafe {
            SetWindowPos(self.0, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            let dc = GetDC(self.0);
            let all = RECT { left: 0, top: 0, right: 96, bottom: 44 };
            let clear = CreateSolidBrush(SEE_THROUGH);
            FillRect(dc, &all, clear);
            DeleteObject(clear);
            let ink = CreateSolidBrush(BADGE_INK);
            let edge = CreatePen(PS_SOLID, 1, 0xFFFFFF);
            let (old_brush, old_pen) = (SelectObject(dc, ink), SelectObject(dc, edge));
            let arrow = [POINT { x: 1, y: 1 }, POINT { x: 1, y: 17 }, POINT { x: 5, y: 13 }, POINT { x: 8, y: 20 }, POINT { x: 11, y: 19 }, POINT { x: 8, y: 12 }, POINT { x: 13, y: 12 }];
            Polygon(dc, arrow.as_ptr(), arrow.len() as i32);
            RoundRect(dc, 12, 20, 76, 40, 12, 12);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0xFFFFFF);
            let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let font = CreateFontW(-12, 0, 0, 0, 600, 0, 0, 0, 0, 0, 0, 0, 0, face.as_ptr());
            let old_font = SelectObject(dc, font);
            let mut label = RECT { left: 12, top: 20, right: 76, bottom: 40 };
            let mut text: Vec<u16> = "Orkestri".encode_utf16().collect();
            DrawTextW(dc, text.as_mut_ptr(), text.len() as i32, &mut label, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, old_font);
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            DeleteObject(font);
            DeleteObject(ink);
            DeleteObject(edge);
            ReleaseDC(self.0, dc);
            self.pump();
        }
    }

    fn pump(&self) {
        unsafe {
            let mut msg = std::mem::zeroed();
            while PeekMessageW(&mut msg, self.0, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
    }

    /// The mouse goes to `(x, y)` in a quick glide (a quarter of a second), the badge with it.
    fn glide(&self, x: i32, y: i32) {
        let mut from: POINT = unsafe { std::mem::zeroed() };
        unsafe { GetCursorPos(&mut from) };
        const STEPS: i32 = 16;
        for k in 1..=STEPS {
            // Ease out: fast first, settling on the place.
            let t = k as f32 / STEPS as f32;
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            let (px, py) = (from.x + ((x - from.x) as f32 * e).round() as i32, from.y + ((y - from.y) as f32 * e).round() as i32);
            unsafe { SetCursorPos(px, py) };
            self.place(px, py);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        pointer(x, y);
    }

    /// The badge stays where the mouse is for `time`, then goes (on drop).
    fn hold(&self, time: std::time::Duration) {
        let mut at: POINT = unsafe { std::mem::zeroed() };
        unsafe { GetCursorPos(&mut at) };
        self.place(at.x, at.y);
        let end = std::time::Instant::now() + time;
        while std::time::Instant::now() < end {
            self.pump();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}

impl Drop for Badge {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

fn pointer(x: i32, y: i32) {
    unsafe { SetCursorPos(x, y) };
    std::thread::sleep(std::time::Duration::from_millis(10));
}

/// The visible top windows with a title: (handle, title, rect on the desktop).
fn windows() -> Vec<(HWND, String, RECT)> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> i32 {
        unsafe {
            let list = &mut *(out as *mut Vec<(HWND, String, RECT)>);
            if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() { return 1; }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(h, buf.as_mut_ptr(), 256);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if len > 0 && r.right - r.left > 40 && r.bottom - r.top > 40 {
                list.push((h, String::from_utf16_lossy(&buf[..len as usize]), r));
            }
            1
        }
    }
    let mut list: Vec<(HWND, String, RECT)> = vec![];
    unsafe { EnumWindows(Some(each), &mut list as *mut _ as LPARAM) };
    list
}

/// The window whose title holds `name` (any case), the most exact first.
fn find(name: &str) -> Result<(HWND, String, RECT), String> {
    let key = name.to_lowercase();
    let mut all: Vec<_> = windows().into_iter().filter(|(_, t, _)| t.to_lowercase().contains(&key)).collect();
    all.sort_by_key(|(_, t, _)| (t.to_lowercase() != key, t.len()));
    all.into_iter().next().ok_or_else(|| format!("No visible window named like {name:?}; `orkestri computer windows` lists them"))
}

/// The desktop (every monitor) or one window, as a PNG in the temp folder: its path and size.
fn screenshot(window: Option<&str>) -> Result<String, String> {
    let (x, y, w, h, what, handle) = match window {
        Some(name) => {
            let (h, t, r) = find(name)?;
            (r.left, r.top, r.right - r.left, r.bottom - r.top, t, Some(h))
        }
        None => unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN), "desktop".to_string(), None) },
    };
    if w <= 0 || h <= 0 { return Err("Nothing to capture".into()); }
    let pixels = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap);
        // A window draws itself (even under others); the desktop, or a window that will not, is copied from the screen.
        const PW_RENDERFULLCONTENT: u32 = 2;
        let drawn = handle.is_some_and(|h| windows_sys::Win32::Storage::Xps::PrintWindow(h, memory, PW_RENDERFULLCONTENT) != 0);
        if !drawn {
            BitBlt(memory, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT);
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        GetDIBits(memory, bitmap, 0, h as u32, bgra.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        bgra
    };
    let rgb: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = std::env::temp_dir().join(format!("orkestri-screen-{stamp}.png"));
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().and_then(|mut wr| wr.write_image_data(&rgb)).map_err(|e| e.to_string())?;
    Ok(format!("{} ({what}, {w}x{h}, origin {x},{y})", path.display()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_are_named_as_people_write_them() {
        assert_eq!(super::vk("Ctrl"), Some(super::VK_CONTROL));
        assert_eq!(super::vk("enter"), Some(super::VK_RETURN));
        assert_eq!(super::vk("f5"), Some(super::VK_F1 + 4));
        assert_eq!(super::vk("c"), Some(b'C' as u16));
        assert_eq!(super::vk("nope"), None);
        assert!(super::run(&["fly".into()]).unwrap_err().starts_with("Usage: computer"));
    }
}
