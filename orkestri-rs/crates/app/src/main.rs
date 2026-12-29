// Orkestri: the window (desktop/main.cjs) and what it shows (ui/src/App.jsx).
// A window app in every build: a debug build too would open a console window on each start.
#![windows_subsystem = "windows"]
mod archive; // Own (BUGS #486)
mod bridge;
mod canvas;
mod coop;
mod cards;
mod crashlog; // Own (BUGS #220)
mod desktop_host;
mod dialog;
mod draw;
mod drawing;
mod floors;
mod editor;
mod emoji;
mod glyph;
mod menu;
mod recruits; // Own (owner request 2026-12-28, BUGS #669): what a terminal in manual mode asks to open
mod rest; // Own (owner request 2026-12-17, BUGS #591): what rests: its dark screen and the TV that switches it off and on
mod mod_view; // Own (owner request 2026-12-16, BUGS #579): the view library of the agents' panels
mod partituras;
mod routines;
mod settings;
mod shell;
#[cfg(windows)]
mod soft;
mod store;
mod terminal_view;
mod texts;
mod theme;
mod brand; // Own (owner request 2026-11-20, BUGS #123): the logo's colours (the introduction, the Orkestri theme)
mod ui;
mod usage;
mod tasks; // Own (owner request 2026-12-01, BUGS #468): what an agent left running, beside its card
mod meter; // Own (owner request 2026-11-29, BUGS #395): tokens, cost and context over each terminal
mod notifications;
#[cfg(windows)]
mod webview;
// Own (BUGS #353): Linux's portals and app windows.
#[cfg(unix)]
#[path = "webview_unix.rs"]
mod webview;
#[cfg(unix)]
#[path = "pinch_unix.rs"]
mod pinch;
mod gateway;
mod google; // Own (BUGS #242) // Own (owner request 2026-11-24, BUGS #203): chat bots
mod voice; // Own (owner request 2026-11-24, BUGS #192): dictation and spoken replies
pub(crate) mod simple; // simple: the view without the canvas
mod extensions;
mod portal_ops;
mod servo_view; // Own (owner request 2026-12-09, BUGS #537): portals drawn by Servo (extension orkestri.servo)
mod modules; // Own (owner request 2026-11-19): the optional modules
mod music; // Own (owner request 2026-11-27, BUGS #370): music players and their pill
mod spotify; // Own (owner request 2026-11-27, BUGS #377): Spotify's Web API for the music card
mod ytmusic; // Own (owner request 2026-11-28, BUGS #386): YouTube Music played by Orkestri itself
mod sysmedia; // Own (BUGS #386): what plays in any app, through the system's media controls
mod whats_new; // Own (owner request 2026-11-19): the "what's new" panel of updates
#[cfg(windows)]
mod native_window;
#[cfg(unix)]
#[path = "native_window_unix.rs"]
mod native_window; // Own (owner request 2026-11-19, item 59): an app extension's program window in its card
mod app_bridge; // Own (owner request 2026-11-19, BUGS #66/#67): Orkestri's side of a window app's bridge (VSCodium)
mod themes; // Own (owner request 2026-11-19, BUGS #71): the theme center
mod note_doc; // Own (owner request 2026-12-22, BUGS #629): the text of a note as blocks
mod note_view; // the same: the blocks on the screen
mod notebook; // Own (owner request 2026-11-19, BUGS #75): the Jupyter kernels of the notebook cells
mod blocks; // Own (owner request 2026-11-20, BUGS #110): the blocks of an extension's service (n8n's nodes)
mod lead; // Own (owner request 2026-11-25, BUGS #302): the Lead bar, a message to every Maestro
mod wire; // Own (owner request 2026-11-26, BUGS #314): Orkestri from the phone, through Tailscale or NetBird
mod lead_agent; // Own (owner request 2026-12-29, BUGS #674): the Lead that stays on, over every connected computer
mod lead_desk;
mod lead_ai; // Own (owner request 2026-11-26, BUGS #310): the Lead's own AI, one answer out of the Maestros'
mod focus; // Own (owner request 2026-11-19, BUGS #84): focus mode, one card over the whole window
mod backdrop; // Own (owner request 2026-11-20, BUGS #118): pictures, animations and videos behind the canvas and the terminals

use eframe::egui::{self, Align2, FontData, FontDefinitions, FontFamily, Pos2, Rect, Sense, Vec2};
use std::sync::Arc;

/// What a sidebar row shows of a workspace snapshot.
#[derive(Clone)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub glyph: String,
    pub color: egui::Color32,
    pub terminals: usize,
    pub floors: usize,
    pub read_only: bool,
}

impl Workspace {
    pub fn of(w: &serde_json::Value) -> Self {
        let nodes = w["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        Workspace {
            id: w["id"].as_str().unwrap_or_default().to_owned(),
            name: w["name"].as_str().unwrap_or_default().to_owned(),
            glyph: shell::glyph_of_icon(w["icon"].as_str().unwrap_or_default()).unwrap_or("terminal-window").to_owned(),
            color: draw::css_color(w["color"].as_str().unwrap_or_default()).unwrap_or(egui::Color32::WHITE),
            terminals: nodes.iter().filter(|n| n["content"]["kind"] == "terminal").count(),
            floors: w["floors"].as_array().map_or(0, Vec::len),
            read_only: w["readOnly"] == true,
        }
    }
}

pub struct App {
    /// Own (BUGS #627): the boxes of coop and its last pointer.
    pub coop: coop::ui::State,
    pub theme: theme::Theme,
    pub texts: texts::Texts,
    pub glyphs: glyph::Glyphs,
    pub material: bool,
    pub store: store::Store,
    pub filter: String,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub creating: bool,
    pub grouping: bool,
    pub routines_open: bool,
    pub partituras_open: bool,
    pub settings: Option<&'static str>,
    pub shell: shell::State,
    pub editors: editor::Editors,
    pub settings_ui: settings::State,
    pub canvas: canvas::Canvas,
    pub terminals: cards::terminal::Terminals,
    pub usage: usage::Usage,
    pub notifications: notifications::Notifications,
    pub extensions: extensions::Extensions,
    pub modules: modules::Modules,
    pub whats_new: whats_new::WhatsNew,
    pub simple: simple::State, // simple: tabs and splits instead of the canvas
    pub themes: themes::Themes, // Own (BUGS #71): the theme center
    pub focus: focus::Focus, // Own (BUGS #84): focus mode
    pub backdrops: backdrop::Backdrops, // Own (BUGS #118): backdrops of the canvas and the terminals
}

impl App {
    pub fn workspaces(&self) -> Vec<Workspace> {
        // Own (BUGS #486): an archive (`archiveOf`) is listed in its workspace's box, not as a workspace.
        self.store.state.workspaces.iter().filter(|w| !w["archiveOf"].is_string()).map(Workspace::of).collect()
    }
    pub fn active_id(&self) -> Option<&str> {
        self.store.state.active_id.as_deref()
    }
    pub fn switch_to(&mut self, id: &str) {
        let _ = self.store.switch_workspace(id);
    }
}

/// Geist (ui/styles/base.css) as static instances of its variable font, overlaps removed as a browser fills them.
pub static GEIST: [(u32, &[u8]); 5] = [
    (100, include_bytes!("../assets/geist-100.ttf")),
    (400, include_bytes!("../assets/geist-400.ttf")),
    (500, include_bytes!("../assets/geist-500.ttf")),
    (600, include_bytes!("../assets/geist-600.ttf")),
    (700, include_bytes!("../assets/geist-700.ttf")),
];

/// Own (owner report 2026-11-24, BUGS #208): the window has no system frame (its own caption), so nothing let it be
/// resized. Its window procedure answers the system's hit test: within 6 pixels of an edge or a corner it is that
/// border (Windows then resizes it, with its own cursor), unless the window is maximized. Installed once.
/// Own (owner request 2026-11-27, BUGS #353): Linux: the frameless window resized from its edges through winit (egui's
/// BeginResize), as Windows' hit test does: within 6 points of an edge or a corner, unless maximized.
#[cfg(unix)]
fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection as D, ViewportCommand};
    let rect = ctx.content_rect();
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    const E: f32 = 6.0;
    let (l, r, t, b) = (p.x - rect.left() < E, rect.right() - p.x <= E, p.y - rect.top() < E, rect.bottom() - p.y <= E);
    let (dir, cursor) = match (l, r, t, b) {
        (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (D::West, CursorIcon::ResizeWest),
        (_, true, ..) => (D::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (D::North, CursorIcon::ResizeNorth),
        (_, _, _, true) => (D::South, CursorIcon::ResizeSouth),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

#[cfg(windows)]
fn resize_edges(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::*;
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg == WM_NCHITTEST && unsafe { !IsZoomed(hwnd).as_bool() } {
            let (x, y) = ((lparam.0 & 0xffff) as i16 as i32, ((lparam.0 >> 16) & 0xffff) as i16 as i32);
            let mut r = RECT::default();
            let _ = unsafe { GetWindowRect(hwnd, &mut r) };
            const E: i32 = 6;
            let (l, rt, t, b) = (x - r.left < E, r.right - x <= E, y - r.top < E, r.bottom - y <= E);
            let hit = match (l, rt, t, b) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, ..) => HTLEFT,
                (_, true, ..) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => 0,
            };
            if hit != 0 {
                return LRESULT(hit as isize);
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }
    if unsafe { SetWindowSubclass(HWND(win.hwnd.get() as _), Some(proc), 208, 0) }.as_bool() {
        DONE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The first monospaced font found, in order: Cascadia Mono, Consolas, Lucida Console, Courier New.
/// A font file of the system by its file name: Windows' Fonts folder; Linux's font folders (any depth, the name's case
/// ignored, so the Microsoft core fonts' `Arial.ttf` answers `arial.ttf`).
pub fn system_font(file: &str) -> Option<Vec<u8>> {
    #[cfg(windows)]
    return std::fs::read(format!("C:/Windows/Fonts/{file}")).ok();
    #[cfg(unix)]
    {
        use std::collections::HashMap;
        use std::path::PathBuf;
        static FILES: std::sync::OnceLock<HashMap<String, PathBuf>> = std::sync::OnceLock::new();
        let files = FILES.get_or_init(|| {
            fn walk(dir: &std::path::Path, depth: u32, out: &mut HashMap<String, PathBuf>) {
                let Ok(entries) = std::fs::read_dir(dir) else { return };
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_dir() && depth < 6 {
                        walk(&path, depth + 1, out);
                    } else if let Some(name) = path.file_name() {
                        out.entry(name.to_string_lossy().to_lowercase()).or_insert(path);
                    }
                }
            }
            let mut out = HashMap::new();
            let home = PathBuf::from(crate::app_bridge::user_profile());
            for dir in [home.join(".local/share/fonts"), home.join(".fonts"), "/usr/local/share/fonts".into(), "/usr/share/fonts".into()] {
                walk(&dir, 0, &mut out);
            }
            out
        });
        std::fs::read(files.get(&file.to_lowercase())?).ok()
    }
}

fn first_mono(found: impl Fn(&str) -> Option<Vec<u8>>) -> Option<(&'static str, Vec<u8>)> {
    // Own (BUGS #353): then Linux's usual monospaced fonts.
    [("cascadia", "CascadiaMono.ttf"), ("consolas", "consola.ttf"), ("lucida", "lucon.ttf"), ("courier", "cour.ttf"),
        ("dejavu-mono", "DejaVuSansMono.ttf"), ("liberation-mono", "LiberationMono-Regular.ttf"), ("ubuntu-mono", "UbuntuMono-R.ttf"), ("noto-mono", "NotoSansMono-Regular.ttf")].into_iter().find_map(|(name, file)| found(file).map(|b| (name, b)))
}

/// Own (BUGS #284): the fonts the app's text can be drawn in: name, regular and bold files in Windows' Fonts.
pub const APP_FONTS: [(&str, &str, &str); 7] = [("Segoe UI", "segoeui.ttf", "segoeuib.ttf"), ("Arial", "arial.ttf", "arialbd.ttf"), ("Calibri", "calibri.ttf", "calibrib.ttf"),
    ("Verdana", "verdana.ttf", "verdanab.ttf"), ("Tahoma", "tahoma.ttf", "tahomabd.ttf"), ("Trebuchet MS", "trebuc.ttf", "trebucbd.ttf"), ("Georgia", "georgia.ttf", "georgiab.ttf")];
static APP_FONT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    let system = system_font;
    let weights = GEIST;
    for (weight, bytes) in weights {
        fonts.font_data.insert(format!("geist-{weight}"), Arc::new(FontData::from_static(bytes)));
    }
    let mut sans = vec![];
    let mut mono = vec![];
    // Own (BUGS #205): the terminals' monospaced font: Cascadia Mono where Windows has it (not every install does: a
    // friend's had none, the screen fell to Segoe UI, proportional, and every cell was off), else Consolas, which
    // every Windows has, else Lucida Console or Courier New. Never a proportional font first.
    let user_fonts = std::env::var_os("LOCALAPPDATA").map(|l| std::path::PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
    let found = |file: &str| system(file).or_else(|| user_fonts.as_ref().and_then(|d| std::fs::read(d.join(file)).ok()));
    if let Some((name, bytes)) = first_mono(found) {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        mono.push(name.into());
    }
    // Own (BUGS #353): on Linux DejaVu Sans draws the symbols Segoe UI Symbol would.
    for (name, file, is_mono) in [("segoe", "segoeui.ttf", false), ("symbols", "seguisym.ttf", false), ("emoji", "seguiemj.ttf", false), ("dejavu", "DejaVuSans.ttf", false)] {
        if let Some(bytes) = system(file) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            if is_mono { mono.push(name.into()) } else { sans.push(name.into()) }
        }
    }
    mono.extend(sans.iter().cloned());
    if let Some(bytes) = system("SegoeIcons.ttf") {
        fonts.font_data.insert("icons".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
    }
    // Own (BUGS #284): a Windows font chosen for the app goes before Geist (its bold file for 600 and up); Geist stays
    // behind it for what it lacks. ponytail: line metrics stay Geist's (editor::ascent_descent), a font much taller or
    // shorter sits a little off its line.
    let chosen = APP_FONT.lock().unwrap().clone().and_then(|name| APP_FONTS.iter().find(|(n, _, _)| *n == name)).and_then(|(_, regular, bold)| Some((system(regular)?, system(bold)?)));
    if let Some((regular, bold)) = chosen {
        fonts.font_data.insert("app-400".into(), Arc::new(FontData::from_owned(regular)));
        fonts.font_data.insert("app-700".into(), Arc::new(FontData::from_owned(bold)));
    }
    let first = |weight: u32| if fonts.font_data.contains_key("app-400") { vec![if weight >= 600 { "app-700" } else { "app-400" }.to_owned()] } else { vec![] };
    for (weight, _) in weights {
        let family = [first(weight), vec![format!("geist-{weight}")], sans.clone()].concat();
        fonts.families.insert(FontFamily::Name(format!("w{weight}").into()), family);
    }
    fonts.families.insert(FontFamily::Proportional, [first(400), vec!["geist-400".to_owned()], sans].concat());
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts
}

/// desktop/window-material.cjs: acrylic behind the window on Windows 11 22H2 and later; dark caption when dark.
#[cfg(unix)]
fn apply_material(_cc: &eframe::CreationContext, _dark: bool) -> bool {
    false
}

#[cfg(windows)]
fn apply_material(cc: &eframe::CreationContext, dark: bool) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let Ok(handle) = cc.window_handle() else { return false };
    let RawWindowHandle::Win32(win) = handle.as_raw() else { return false };
    let hwnd = win.hwnd.get() as *mut core::ffi::c_void;
    let set = |attr: u32, value: u32| unsafe { DwmSetWindowAttribute(hwnd, attr as _, &value as *const u32 as *const _, 4) == 0 };
    set(20, dark as u32); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE: round
    set(38, 3) // DWMWA_SYSTEMBACKDROP_TYPE: acrylic (fails before build 22621)
}

/// Drawing without the GPU: wgpu on WARP, Direct3D 12's software rasteriser (part of Windows), with the old FXC shader
/// compiler (also part of Windows) and a DirectComposition swap chain, the one that keeps the window transparent.
#[cfg(windows)]
fn warp() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew, wgpu};
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.instance_descriptor.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    setup.instance_descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    setup.native_adapter_selector = Some(Arc::new(|adapters, _| {
        adapters.iter().find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu).cloned().ok_or_else(|| "no WARP adapter".to_owned())
    }));
    WgpuSetup::CreateNew(setup)
}

// Own (frame-time measurement 2026-11-19): ORK_PERF=<file> writes a line per frame: ms since start, ms since the last
// frame, the last frame's cost (ui + paint, eframe's cpu_usage) and the calls that asked for this frame.
fn perf_log(ctx: &egui::Context, frame: &eframe::Frame) {
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    static LOG: OnceLock<Option<Mutex<(std::fs::File, std::time::Instant, f64)>>> = OnceLock::new();
    let Some(log) = LOG.get_or_init(|| {
        let file = std::fs::File::create(std::env::var_os("ORK_PERF")?).ok()?;
        Some(Mutex::new((file, std::time::Instant::now(), 0.0)))
    }) else { return };
    let mut log = log.lock().unwrap();
    let now = log.1.elapsed().as_secs_f64() * 1000.0;
    let causes: Vec<String> = ctx.repaint_causes().iter().map(|c| format!("{}:{}", c.file.rsplit(['/', '\\']).next().unwrap_or(c.file), c.line)).collect();
    let cost = frame.info().cpu_usage.unwrap_or(0.0) * 1000.0;
    let line = format!("{now:.2}\t{:.2}\t{cost:.2}\t{}\n", now - log.2, causes.join(" "));
    log.2 = now;
    let _ = log.0.write_all(line.as_bytes());
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let paper = if self.material { [0.0; 4] } else { self.theme.paper.to_normalized_gamma_f32() };
        // Own (owner request 2026-11-19): drawn on the CPU (soft.rs), wgpu's frame stays empty and the paper is soft's.
        #[cfg(windows)]
        if !webview::GPU.load(std::sync::atomic::Ordering::Relaxed) {
            let [r, g, b, a] = paper.map(|c| (c * 255.0).round() as u8);
            soft::PAPER.store(u32::from_le_bytes([b, g, r, a]), std::sync::atomic::Ordering::Relaxed);
            return [0.0; 4];
        }
        paper
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        perf_log(ctx, frame);
        bridge::serve_window(); // Own (owner report 51): agents' portal steps also when no frame is painted
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crashlog::frame_start(); // Own (BUGS #305): a slow frame is logged with its parts
        // Own (owner request 2026-11-25, BUGS #284): the app's font, preference `appFontFamily` (Geist when none).
        let wanted = self.store.state.preferences["appFontFamily"].as_str().filter(|f| APP_FONTS.iter().any(|(n, _, _)| n == f)).map(str::to_owned);
        if *APP_FONT.lock().unwrap() != wanted {
            *APP_FONT.lock().unwrap() = wanted;
            ui.ctx().set_fonts(fonts());
        }
        // Own (BUGS #300): whether Windows shows the app's notifications.
        let prefs = &self.store.state.preferences;
        desktop_host::os::SYSTEM.store(prefs["systemNotifications"] != false, std::sync::atomic::Ordering::Relaxed);
        desktop_host::os::TURN.store(prefs["notifyTurn"] != false, std::sync::atomic::Ordering::Relaxed);
        // Own (owner request 2026-11-25, BUGS #286): the size of the whole app, preference `appZoom` (1 = 100 %).
        let zoom = self.store.state.preferences["appZoom"].as_f64().unwrap_or(1.0).clamp(0.8, 2.0) as f32;
        if (ui.ctx().zoom_factor() - zoom).abs() > 0.001 {
            ui.ctx().set_zoom_factor(zoom);
        }
        crashlog::at("shell::frame");
        shell::frame(self, ui);
        crashlog::at("bridge::pump");
        bridge::pump(self, ui);
        crashlog::at("gateway::frame");
        gateway::frame(self, ui.ctx()); // Own (BUGS #203)
        crashlog::at("cards::lists::remind");
        cards::lists::remind(self); // Own (BUGS #267): the calendars' reminders
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(20));
        crashlog::at("cards::terminal::read_aloud");
        cards::terminal::read_aloud(self, ui.ctx()); // Own (BUGS #224)
        #[cfg(windows)]
        resize_edges(_frame); // Own (BUGS #208)
        #[cfg(unix)]
        resize_edges(ui.ctx());
        // Own (owner report 2026-11-24, BUGS #216): egui's links (a terminal's) open with the person's folders, not
        // eframe's own way, which starts the browser with this process's (the profile's).
        // BUGS #283: Space held over the canvas: an open hand (closed while it moves the view) in place of the pointer;
        // Windows has no such cursor (egui's grab ones show as four arrows), so it is drawn over everything.
        if let (Some(closed), Some(p)) = (self.canvas.hand.take(), ui.ctx().pointer_latest_pos()) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            let glyph = if closed { "hand-grab" } else { "hand" };
            egui::Area::new(egui::Id::new("ork-space-hand")).order(egui::Order::Tooltip).interactable(false).fixed_pos(p - egui::vec2(10.0, 8.0)).show(ui.ctx(), |ui| {
                let at = ui.min_rect().min;
                self.glyphs.paint(ui, glyph, at, 20.0, 4.5, egui::Color32::BLACK);
                self.glyphs.paint(ui, glyph, at, 20.0, 2.0, egui::Color32::WHITE);
            });
        }
        crashlog::at("settings::follow");
        settings::follow(self, ui);
        crashlog::at("extensions::frame");
        extensions::frame(self, ui);
        crashlog::at("blocks::frame");
        blocks::frame(self, ui);
        crashlog::at("themes::frame");
        themes::frame(self, ui); // Own (BUGS #71): the theme chosen or edited in the theme center, and its panel
        crashlog::at("backdrop::frame");
        backdrop::frame(self, ui); // Own (BUGS #118): whether backdrops play, files no longer shown dropped, the picker
        theme::follow(ui.ctx(), &self.theme); // Own (BUGS #133): egui's hover hints in the theme
        modules::follow(self);
        // Own (owner request 2026-11-18): ORK_GALLERY shows the design system (ui/gallery.rs) instead of the app.
        if ui::gallery::on() {
            return ui::gallery::show(self, ui);
        }
        let window = ui.max_rect();
        let t = self.theme;
        let sidebar_width = if self.sidebar_open { self.sidebar_width } else { 0.0 };
        let main = Rect::from_min_max(Pos2::new(window.left() + sidebar_width, window.top()), window.max);
        if !self.material {
            draw::fill(ui, main, 0.0, t.background);
        }
        shell::title_strip(ui, window);
        if self.store.state.workspaces.is_empty() {
            // .ork-empty: title, text and the primary button, 12 apart, centred in the main area.
            let c = main.center();
            let top = c.y - (25.2 + 12.0 + 18.2 + 12.0 + 26.0) / 2.0;
            draw::text(ui, c.x, top, 25.2, self.texts.get("welcomeTitle"), draw::sans(18.0, 600.0), t.fg, Align2::CENTER_TOP, None);
            draw::text(ui, c.x, top + 37.2, 18.2, self.texts.get("firstWorkspaceBody"), draw::sans(13.0, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
            let label = self.texts.get("firstWorkspace");
            let w = draw::width(ui, label, draw::sans(11.5, 500.0)) + 20.0;
            let button = Rect::from_center_size(Pos2::new(c.x, top + 67.4 + 13.0), Vec2::new(w, 26.1));
            draw::fill(ui, button, 8.0, t.accent);
            draw::text(ui, c.x, button.top() + 5.0, 16.1, label, draw::sans(11.5, 500.0), egui::Color32::WHITE, Align2::CENTER_TOP, None);
            if ui.interact(button, ui.scope_id().with("first"), Sense::click()).clicked() {
                self.creating = true;
            }
        }
        crashlog::at("cards::terminal::scene");
        cards::terminal::scene(self, ui);
        // Own (owner request 2026-11-20, BUGS #105): the `@` picker of an extension's terminal reads its keys first.
        cards::terminal::mention::window_keys(self, ui.ctx());
        // Own (owner request 2026-11-19, BUGS #84): in focus mode one card takes the window, with its bars (focus.rs).
        let focused = focus::ui(self, ui, window);
        // simple: a workspace shown simple takes the main area instead of the canvas.
        crashlog::at("canvas");
        // Own (owner request 2026-12-01, BUGS #447): a resting workspace rests whole, its canvas too: one rest screen
        // in its place, no card drawn, until Acordar.
        let resting = self.active_id().and_then(|id| self.store.state.workspaces.iter().find(|w| w["id"] == id))
            .filter(|w| w["isUnloaded"] == true).map(|w| (w["id"].as_str().unwrap_or_default().to_owned(), w["name"].as_str().unwrap_or_default().to_owned()));
        // Own (owner request 2026-12-17, BUGS #591): its own ground darker (no longer the window's see-through), the words in
        // the accent, and a TV switching off and on as it rests and wakes.
        let tv_key = egui::Id::NULL.with(("workspace-tv", self.active_id().unwrap_or_default().to_owned()));
        if let Some((id, name)) = resting {
            let en = self.texts.english;
            canvas::ground(self, ui, main, &id);
            let label = if en { "Wake workspace" } else { "Acordar espaço" };
            if rest::screen(self, ui, main, 1.0, None, Some(&name), label, ui.scope_id().with("wake")) {
                let _ = self.store.change("workspace.setUnloaded", &id, vec![serde_json::json!(false)]);
            }
            rest::tv(ui, main, tv_key, true);
        } else if !focused && !simple::ui(self, ui, main) {
            canvas::ui(self, ui, main);
            rest::tv(ui, main, tv_key, false);
        }
        if !focused {
            shell::main_controls(self, ui, main, window);
            if self.sidebar_open {
                shell::sidebar(self, ui, Rect::from_min_size(window.min, Vec2::new(sidebar_width, window.height())));
            }
            shell::caption_buttons(self, ui, window);
        }
        crashlog::at("editor::frame");
        editor::frame(self, ui);
        crashlog::at("notifications::show");
        notifications::show(self, ui);
        crashlog::at("settings::show");
        settings::show(self, ui, window);
        whats_new::show(self, ui);
        // Own (BUGS #188): the portals of every workspace kept open in the background.
        let kept = self.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
            .filter(|n| n["content"]["portal"]["keepInBackground"] == true).filter_map(|n| n["id"].as_str().map(str::to_owned)).collect();
        cards::portal::behind(self, ui);
        crashlog::at("webview::frame");
        webview::frame(ui, _frame, &kept);
        crashlog::at("servo_view::pump");
        servo_view::pump(ui.ctx());
        crashlog::at("native_window::frame");
        native_window::frame(self, ui);
        crashlog::at("coop::frame");
        coop::ui::frame(self, ui);
        crashlog::at("wire::frame");
        wire::frame(self, ui);
        spotify::frame(self);
        notifications::clicked(self);
        // BUGS #216's links, taken last (BUGS #507): eframe is built without its `links` feature, so a link asked for
        // after this point (the canvas, the settings) was dropped at the frame's end and opened nothing.
        let links: Vec<String> = ui.ctx().output_mut(|o| {
            let mut links = vec![];
            o.commands.retain(|c| match c { egui::OutputCommand::OpenUrl(u) => { links.push(u.url.clone()); false } _ => true });
            links
        });
        for link in links {
            let _ = desktop_host::open_as_person(&link);
        }
        crashlog::frame_end();
    }
}

fn main() -> eframe::Result {
    // Own (BUGS #372): Linux's portal pages are X11 child windows: Orkestri asks for X11 before anything starts.
    #[cfg(unix)]
    webview::prefer_x11();
    // desktop/launch.cjs + main.cjs up to the window: the profile and its environment (before any thread), the stores, the
    // core and the terminals. ORK_DATA names a data root to open (a copy of a profile's `data`; never a profile in use).
    // Before that, a staged update is applied (updates.rs at_start: this exe may be the updater, or hand over to it).
    // `--serve` and the bare commands (`capabilities`, `ask`…) are the core's (`orkestri.exe`, same name but for case): in
    // a shared cargo target the core's tests may start this exe instead, which must not open a window. The app's own
    // arguments all start with `--`.
    if std::env::args().nth(1).is_some_and(|a| a == "--serve" || !a.starts_with("--")) { std::process::exit(2) }
    if std::env::args().nth(1).is_some_and(|a| a == "--dialog") { desktop_host::os::child(&std::env::args().skip(2).collect::<Vec<_>>()) }
    // Own (BUGS #226): the guard that opens the app again after a crash; and, run as the app, its guard is left.
    if std::env::args().nth(1).is_some_and(|a| a == "--guard") { crashlog::guard(&std::env::args().nth(2).unwrap_or_default()) }
    ork_desktop::updates::at_start();
    crashlog::guard_this_start();
    let bridge = bridge::open();
    // Own (owner request 2026-11-18): the preference "hardwareAcceleration", read once before the window is made.
    // Own (BUGS #353): Linux always draws with OpenGL (Mesa draws it on the CPU where there is no GPU).
    let gpu = cfg!(unix) || bridge("preferences.get", vec![], None).map_or(true, |p| p["hardwareAcceleration"] != false);
    webview::GPU.store(gpu, std::sync::atomic::Ordering::Relaxed);
    let mut viewport = egui::ViewportBuilder::default();
    // ORK_OFFSCREEN: a test run opens its window far outside the screens and inactive, so it takes nobody's focus.
    if std::env::var_os("ORK_OFFSCREEN").is_some() {
        viewport = viewport.with_position([20000.0, 20000.0]).with_active(false);
    }
    let mut options = eframe::NativeOptions {
        renderer: if gpu { eframe::Renderer::Glow } else { eframe::Renderer::Wgpu },
        viewport: viewport
            .with_title("Orkestri")
            // main.cjs ICON: the window and taskbar icon.
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/orkestri-taskbar.png")).unwrap())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0])
            .with_decorations(false)
            .with_transparent(true),
        ..Default::default()
    };
    #[cfg(windows)]
    {
        options.wgpu_options.wgpu_setup = warp();
    }
    let result = eframe::run_native(
        "Orkestri",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            if let Some(emoji) = emoji::rasterizer() {
                cc.egui_ctx.add_glyph_rasterizer(emoji);
            }
            // Colours and text weight as Chromium shows them (theme.rs `Managed`).
            cc.egui_ctx.add_plugin(theme::Managed::of_display());
            #[cfg(windows)]
            if !gpu {
                cc.egui_ctx.add_plugin(soft::Soft::new());
            }
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            // ORK_PPP=1 draws at one pixel per css px, as the reference captures (scale 1) are; tools/compare.py diffs them.
            if let (Some(ppp), Some(native)) = (std::env::var("ORK_PPP").ok().and_then(|v| v.parse::<f32>().ok()), cc.egui_ctx.native_pixels_per_point()) {
                cc.egui_ctx.set_zoom_factor(ppp / native);
            }
            let material = std::env::var_os("ORK_NO_MATERIAL").is_none() && apply_material(cc, true);
            Ok(Box::new(App {
                theme: theme::ORKESTRI,
                texts: texts::Texts::default(),
                glyphs: Default::default(),
                material,
                store: {
                    let mut store = store::Store::new(bridge);
                    store.boot();
                    store
                },
                filter: String::new(),
                sidebar_open: true,
                sidebar_width: theme::SIDEBAR_MIN,
                creating: false,
                grouping: false,
                routines_open: false,
                partituras_open: false,
                settings: None,
                shell: Default::default(),
                editors: Default::default(),
                settings_ui: Default::default(),
                canvas: Default::default(),
                terminals: Default::default(),
                usage: Default::default(),
                notifications: Default::default(),
                extensions: Default::default(),
                modules: Default::default(),
                whats_new: Default::default(),
                simple: Default::default(), // simple
                themes: Default::default(),
                focus: Default::default(),
                backdrops: Default::default(),
                coop: Default::default(),
            }))
        }),
    );
    native_window::release_all(); // Own (BUGS #311): the windows taken into cards go back as they were
    coop::stop();
    wire::stop(); // Own (BUGS #315): the tunnel ends with Orkestri
    bridge::after_exit();
    crashlog::closed(if result.is_ok() { "the window closed" } else { "the window failed" });
    result
}

#[cfg(test)]
mod font_tests {
    // BUGS #205: without Cascadia Mono the terminals take Consolas (a monospaced font), never Segoe UI.
    #[test]
    fn the_terminal_font_falls_back_to_a_monospaced_one() {
        let has = |files: &'static [&'static str]| move |f: &str| files.contains(&f).then(|| vec![1u8]);
        assert_eq!(super::first_mono(has(&["CascadiaMono.ttf", "consola.ttf"])).map(|m| m.0), Some("cascadia"));
        assert_eq!(super::first_mono(has(&["segoeui.ttf", "consola.ttf"])).map(|m| m.0), Some("consolas"));
        assert_eq!(super::first_mono(has(&["segoeui.ttf"])).map(|m| m.0), None);
    }
}
