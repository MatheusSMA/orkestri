// Own (owner request 2026-11-24, BUGS #198): OrkestraAI's "Dispositivo móvel" card, kind `device` { name, platform,
// serial }: an Android phone or emulator seen through adb (Android SDK Platform Tools: PATH, ANDROID_SDK_ROOT,
// ANDROID_HOME, %LOCALAPPDATA%\Android\Sdk). Its screen is read by `adb exec-out screencap -p` on a thread of the card
// (as fast as the phone answers: a few frames a second); a click taps, a drag swipes, typed text and keys go by
// `adb shell input`; back, home and recents under the screen. An emulator not running is started from its name.
// iOS: the simulator exists only on macOS (OrkestraAI shows the same).
// ponytail: raw screencap polling (BUGS #274), not a video stream; scrcpy (h264) is the upgrade when a smooth screen matters.
use ork_os::NoWindow;
use super::tools::pick;
use super::{Ask, Card, Link, tools::{self, Bar}};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

const HEADER: f32 = 28.0;
const GUIDE: &str = "https://developer.android.com/studio/releases/platform-tools";

pub fn create() -> ((f64, f64), Value) {
    ((420.0, 860.0), json!({ "name": "Dispositivo móvel", "platform": "android", "serial": "" }))
}

/// The Android SDK folder that holds platform-tools (and emulator), if any.
fn sdk() -> Option<PathBuf> {
    let mut roots: Vec<PathBuf> = ["ANDROID_SDK_ROOT", "ANDROID_HOME"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    // The person's own Local AppData (the app's profile sets LOCALAPPDATA to its own folder), then adb on PATH.
    roots.extend(local_app_data().map(|l| l.join("Android").join("Sdk")));
    roots.extend(std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).filter_map(|d| d.parent().map(PathBuf::from)));
    if cfg!(unix) {
        roots.extend(person().map(|p| p.join("Android").join("Sdk")));
    }
    roots.into_iter().find(|r| r.join("platform-tools").join(ork_os::exe("adb")).is_file())
}

/// The person's own folders: the app's profile points the environment's (and the known folders') at its own.
fn person() -> Option<PathBuf> {
    Some(crate::app_bridge::user_profile()).filter(|p| !p.is_empty()).map(PathBuf::from)
}

fn local_app_data() -> Option<PathBuf> {
    person().map(|p| p.join("AppData").join("Local"))
}

fn adb() -> Option<PathBuf> {
    sdk().map(|s| s.join("platform-tools").join(ork_os::exe("adb")))
}

/// adb or the emulator, with the person's own folders (their keys and emulators live there, not in the app's profile).
fn command(program: &PathBuf) -> Command {
    let mut c = Command::new(program);
    c.no_window();
    if let Some(home) = person() {
        c.env("USERPROFILE", &home).env("HOME", &home).env("ANDROID_USER_HOME", home.join(".android"))
            .env("LOCALAPPDATA", home.join("AppData").join("Local")).env("APPDATA", home.join("AppData").join("Roaming"));
    }
    c
}

fn run(program: &PathBuf, args: &[&str]) -> Option<Vec<u8>> {
    command(program).args(args).output().ok().filter(|o| o.status.success()).map(|o| o.stdout)
}

/// What the card knows of the phones, found again on refresh: the devices adb sees (serial) and the emulators that can
/// be started (their names), and the screen of the chosen one.
#[derive(Default)]
struct Live {
    devices: Vec<String>,
    avds: Vec<String>,
    listed: bool,
    frame: Arc<Mutex<Option<(usize, usize, Vec<u8>)>>>,
    /// The device being read, its thread's stop flag, and when the card was last drawn (the thread stops 3 s after).
    watching: Option<(String, Arc<Mutex<bool>>, Arc<Mutex<std::time::Instant>>)>,
    texture: Option<egui::TextureHandle>,
    shown: Option<usize>,
    /// Own (BUGS #261): when adb was last asked while no device is chosen.
    polled: f64,
    /// Own (BUGS #277): where the pointer is held on an emulator's screen (its pixels), sent as a pressed mouse.
    pressed: Option<(i64, i64)>,
    /// Own (BUGS #303): the devices and emulators a thread of its own found (adb can take seconds, a starting server
    /// longer: asked on the window's thread it could hold the whole app), and whether one is asking.
    found: Arc<Mutex<Option<(Vec<String>, Vec<String>)>>>,
    asking: bool,
    /// Own (owner request 2026-11-25, BUGS #304): when its screen last changed or was touched (seconds of egui's clock),
    /// and the emulator put to rest after REST of neither (its AVD's name, set once it is down).
    active: f64,
    resting: Arc<Mutex<Option<String>>>,
    going: bool,
}

/// Own (BUGS #304): seconds without a change of its screen (an agent's work shows there too) or a touch after which an
/// emulator rests: it is shut down keeping its state (the emulator saves it on the way out) and the card keeps its last
/// picture; a click starts it again from that state in a few seconds.
const REST: f64 = 10.0 * 60.0;

/// Shuts emulator `serial` down keeping its state; its AVD's name goes into `resting` once it is down.
fn rest(serial: &str, resting: Arc<Mutex<Option<String>>>) {
    let Some(adb) = adb() else { return };
    let serial = serial.to_owned();
    std::thread::spawn(move || {
        let name = run(&adb, &["-s", &serial, "emu", "avd", "name"]).map(|o| String::from_utf8_lossy(&o).lines().next().unwrap_or("").trim().to_owned()).filter(|n| !n.is_empty() && n != "OK");
        let Some(name) = name else { return };
        if run(&adb, &["-s", &serial, "emu", "kill"]).is_some() {
            *resting.lock().unwrap() = Some(name);
        }
    });
}

/// Starts AVD `name` headless on the computer's GPU (as the device menu does).
fn start(name: &str) {
    if let Some(e) = sdk().map(|s| s.join("emulator").join(ork_os::exe("emulator"))) {
        let _ = command(&e).args(["-avd", name, "-no-window", "-no-audio", "-no-boot-anim", "-gpu", "host"]).spawn();
    }
}

thread_local! {
    static LIVE: std::cell::RefCell<HashMap<String, Live>> = Default::default();
}

/// Asks adb and the emulator, on a thread of its own, for the devices and the emulators (`found`).
fn list(live: &mut Live, ctx: &egui::Context) {
    live.listed = true;
    if live.asking {
        return;
    }
    let Some(adb) = adb() else { return };
    live.asking = true;
    let (found, ctx) = (live.found.clone(), ctx.clone());
    std::thread::spawn(move || {
        let out = run(&adb, &["devices"]).map(|o| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
        let devices = out.lines().skip(1).filter_map(|l| l.split_once('\t')).filter(|(_, s)| s.trim() == "device").map(|(d, _)| d.to_owned()).collect();
        let emulator = sdk().map(|s| s.join("emulator").join(ork_os::exe("emulator"))).filter(|e| e.is_file());
        let avds = emulator.and_then(|e| run(&e, &["-list-avds"])).map(|o| String::from_utf8_lossy(&o).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("INFO")).map(str::to_owned).collect()).unwrap_or_default();
        *found.lock().unwrap() = Some((devices, avds));
        ctx.request_repaint();
    });
}

/// What the last asking found, into the card.
fn take_found(live: &mut Live) {
    if let Some((devices, avds)) = live.found.lock().unwrap().take() {
        (live.devices, live.avds, live.asking) = (devices, avds, false);
    }
}

/// The thread that reads the screen of `serial` until told to stop.
fn watch(serial: &str, frame: Arc<Mutex<Option<(usize, usize, Vec<u8>)>>>, ctx: egui::Context, seen: Arc<Mutex<std::time::Instant>>) -> Arc<Mutex<bool>> {
    let stop = Arc::new(Mutex::new(false));
    let (serial, stopped) = (serial.to_owned(), stop.clone());
    std::thread::spawn(move || {
        let Some(adb) = adb() else { return };
        // A card not drawn for 3 s (another workspace, deleted) stops reading; drawn again, it starts anew.
        let alive = || !*stopped.lock().unwrap() && seen.lock().unwrap().elapsed() < std::time::Duration::from_secs(3);
        let temps: Vec<PathBuf> = local_app_data().map(|l| l.join("Temp")).into_iter().chain([std::env::temp_dir()]).collect();
        while alive() {
            // Own (BUGS #277): an emulator streams its screen by its own gRPC, as in Android Studio; adb is the fallback.
            if serial.starts_with("emulator-") && super::emulator::stream(&serial, &temps, frame.clone(), ctx.clone(), &alive) {
                std::thread::sleep(std::time::Duration::from_millis(300));
                continue;
            }
            // Own (owner report 2026-11-25, BUGS #274: "o emulador do celular é mega travado"): the raw screen, not a PNG
            // (the phone took most of a second to encode one of a big screen).
            match run(&adb, &["-s", &serial, "exec-out", "screencap"]).and_then(|raw| raw_frame(&raw)) {
                Some(f) => {
                    *frame.lock().unwrap() = Some(f);
                    ctx.request_repaint();
                }
                None => std::thread::sleep(std::time::Duration::from_millis(800)),
            }
        }
        *stopped.lock().unwrap() = true;
    });
    stop
}

/// `screencap` without -p: width, height and format (and, on newer Androids, a colour space) as 32-bit words, then the
/// RGBA pixels. Answers (width, height, pixels).
fn raw_frame(raw: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let word = |i: usize| raw.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let (w, h) = (word(0)?, word(4)?);
    let n = w.checked_mul(h)?.checked_mul(4)?;
    (w > 0 && h > 0 && raw.len() >= n + 12).then(|| (w, h, raw[raw.len() - n..].to_vec()))
}

/// Own (BUGS #274): one `adb shell` kept open per device, the taps and keys written to it: no new adb a touch.
fn input(serial: &str, args: Vec<String>) {
    use std::io::Write;
    static SHELLS: std::sync::LazyLock<Mutex<std::collections::HashMap<String, std::process::Child>>> = std::sync::LazyLock::new(Default::default);
    let line = format!("input {}\n", args.join(" "));
    let mut shells = SHELLS.lock().unwrap();
    for _ in 0..2 {
        if !shells.get_mut(serial).is_some_and(|c| c.try_wait().ok().flatten().is_none()) {
            let Some(child) = adb().and_then(|adb| command(&adb).args(["-s", serial, "shell"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok()) else { return };
            shells.insert(serial.to_owned(), child);
        }
        let ok = shells.get_mut(serial).and_then(|c| c.stdin.as_mut()).is_some_and(|i| i.write_all(line.as_bytes()).and_then(|_| i.flush()).is_ok());
        if ok {
            return;
        }
        shells.remove(serial);
    }
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "device", "patch": fields } })]);
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["device"].clone();
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "smartphone", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, pick(app, "Dispositivo móvel", "Mobile device"), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, &node);
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    // The row: iOS | Android, the device, refresh.
    let row = Rect::from_min_size(Pos2::new(r.left() + 10.0 * z, r.top() + (HEADER + 8.0) * z), Vec2::new(r.width() - 20.0 * z, 30.0 * z));
    let platform = f["platform"].as_str().unwrap_or("android").to_owned();
    let seg = Rect::from_min_size(row.min, Vec2::new(120.0 * z, row.height()));
    draw::fill(ui, seg, 8.0 * z, t.fg.gamma_multiply(0.06));
    for (i, (value, label)) in [("ios", "iOS"), ("android", "Android")].into_iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(seg.left() + 3.0 * z + i as f32 * 57.0 * z, seg.top() + 3.0 * z), Vec2::new(57.0 * z, row.height() - 6.0 * z));
        if platform == value {
            draw::rounded(ui, cell, 6.0 * z, t.bg, Stroke::new(z, t.border));
        }
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, label, egui::FontId::new(12.0 * z, crate::editor::family(ui, crate::editor::SANS, 1).0), if platform == value { t.fg } else { t.fg_muted });
        if ui.interact(cell, Id::NULL.with(("device-platform", &node, i)), Sense::click()).clicked() {
            patch(app, card.workspace_id, &node, json!({ "platform": value }));
        }
    }
    let body = Rect::from_min_max(Pos2::new(r.left() + 10.0 * z, row.bottom() + 10.0 * z), Pos2::new(r.right() - 10.0 * z, r.bottom() - 10.0 * z));
    let notice = |app: &mut App, ui: &mut Ui, title: &str, line: &str, link: Option<&str>| {
        let c = body.center();
        let icon = Rect::from_center_size(c - Vec2::new(0.0, 50.0 * z), Vec2::splat(40.0 * z));
        draw::fill(ui, icon, 9.0 * z, t.accent.gamma_multiply(0.2));
        app.glyphs.paint(ui, "smartphone", icon.center() - Vec2::splat(9.0 * z), 18.0 * z, 2.0, t.accent);
        draw::text(ui, c.x, c.y - 18.0 * z, 18.0 * z, title, sans(13.0 * z, 700.0), t.fg, Align2::CENTER_TOP, Some(body.width()));
        draw::text(ui, c.x, c.y + 4.0 * z, 18.0 * z, line, sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(body.width()));
        if let Some(url) = link {
            let label = pick(app, "Abrir guia de configuração", "Open the setup guide");
            let w = draw::width(ui, label, sans(12.0, 600.0)) + 28.0;
            let b = Rect::from_center_size(c + Vec2::new(0.0, 46.0 * z), Vec2::new(w * z, 30.0 * z));
            let hit = ui.interact(b, Id::NULL.with(("device-guide", url)), Sense::click());
            draw::rounded(ui, b, 7.0 * z, if hit.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
            draw::text(ui, b.center().x, b.top() + 6.0 * z, 18.0 * z, label, sans(12.0 * z, 600.0), t.fg, Align2::CENTER_TOP, None);
            if hit.clicked() {
                let _ = Command::new("cmd").args(["/c", "start", "", url]).no_window().spawn();
            }
        }
    };
    if platform == "ios" {
        notice(app, ui, pick(app, "O simulador de iOS só existe no macOS.", "The iOS simulator exists only on macOS."), pick(app, "Use um aparelho ou emulador Android aqui.", "Use an Android device or emulator here."), None);
        return;
    }
    if adb().is_none() {
        notice(app, ui, pick(app, "O Android SDK Platform Tools não foi encontrado.", "Android SDK Platform Tools was not found."), pick(app, "Conclua a configuração ausente da plataforma e atualize este painel.", "Finish the missing setup and refresh this panel."), Some(GUIDE));
        return;
    }
    let serial = f["serial"].as_str().unwrap_or_default().to_owned();
    let ctx = ui.ctx().clone();
    LIVE.with_borrow_mut(|all| {
        let live = all.entry(node.clone()).or_default();
        take_found(live);
        if !live.listed {
            list(live, &ctx);
        }
        // Refresh, the device list.
        let refresh = Rect::from_min_size(Pos2::new(row.right() - 30.0 * z, row.top()), Vec2::new(30.0 * z, row.height()));
        let hit = ui.interact(refresh, Id::NULL.with(("device-refresh", &node)), Sense::click()).on_hover_text(pick(app, "Atualizar", "Refresh"));
        app.glyphs.paint(ui, "rotate-cw", refresh.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, if hit.hovered() { t.fg } else { t.fg_muted });
        if hit.clicked() {
            list(live, &ctx);
        }
        let pill = Rect::from_min_max(Pos2::new(seg.right() + 8.0 * z, row.top()), Pos2::new(refresh.left() - 6.0 * z, row.bottom()));
        let shown = if serial.is_empty() { pick(app, "Escolha um aparelho", "Pick a device").to_owned() } else { serial.clone() };
        let ph = ui.interact(pill, Id::NULL.with(("device-pick", &node)), Sense::click());
        draw::rounded(ui, pill, 7.0 * z, if ph.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
        draw::text(ui, pill.left() + 10.0 * z, pill.top() + 6.0 * z, 18.0 * z, &shown, sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(pill.width() - 30.0 * z));
        app.glyphs.paint(ui, "chevron-down", Pos2::new(pill.right() - 20.0 * z, pill.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
        let key = format!("device-menu:{node}");
        if ph.clicked() {
            tools::open_menu(app, &key, Pos2::new(pill.left(), pill.bottom() + 4.0));
        }
        let mut items: Vec<crate::menu::Item<String>> = live.devices.iter().map(|d| crate::menu::Item::row(d.clone(), format!("d:{d}"))).collect();
        let running_avds: Vec<String> = live.avds.iter().filter(|_| !live.devices.iter().any(|d| d.starts_with("emulator-"))).cloned().collect();
        items.extend(running_avds.iter().map(|a| crate::menu::Item::row(format!("{a}   ({})", pick(app, "iniciar emulador", "start emulator")), format!("a:{a}"))));
        if items.is_empty() {
            items.push(crate::menu::Item::row(pick(app, "Nenhum aparelho: conecte um com depuração USB", "No device: connect one with USB debugging").to_owned(), String::new()));
        }
        if let Some(choice) = tools::menu(app, ui, &key, &items) {
            if let Some(d) = choice.strip_prefix("d:") {
                patch(app, card.workspace_id, &node, json!({ "serial": d }));
            } else if let Some(a) = choice.strip_prefix("a:")
                && let Some(e) = sdk().map(|s| s.join("emulator").join(ork_os::exe("emulator"))) {
                    // Headless: its screen is the card's. On the computer's GPU (BUGS #274): headless, the emulator otherwise
                    // draws on the CPU (SwiftShader), slow for any app and more for a game.
                    let _ = command(&e).args(["-avd", a, "-no-window", "-no-audio", "-no-boot-anim", "-gpu", "host"]).spawn();
                }
        }
        // Own (owner report 2026-11-25, BUGS #261): while none is chosen, adb is asked every 3 s and a lone device (a phone
        // plugged in, an emulator an agent or this menu started) is taken: an agent can start one and the card follows.
        if serial.is_empty() {
            let now = ui.input(|i| i.time);
            if now - live.polled > 3.0 {
                live.polled = now;
                list(live, &ctx);
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
            if let [only] = live.devices.as_slice() {
                patch(app, card.workspace_id, &node, json!({ "serial": only }));
            }
        }
        // The screen of the chosen device, read on its own thread while the card is drawn.
        if serial.is_empty() {
            notice_line(ui, body, pick(app, "Escolha um aparelho acima (um emulador parado é iniciado).", "Pick a device above (a stopped emulator is started)."), t, z);
            return;
        }
        if live.watching.as_ref().is_none_or(|(s, stop, _)| *s != serial || *stop.lock().unwrap()) {
            if let Some((_, stop, _)) = live.watching.take() {
                *stop.lock().unwrap() = true;
            }
            let seen = Arc::new(Mutex::new(std::time::Instant::now()));
            live.watching = Some((serial.clone(), watch(&serial, live.frame.clone(), ctx.clone(), seen.clone()), seen));
        }
        if let Some((_, _, seen)) = &live.watching {
            *seen.lock().unwrap() = std::time::Instant::now();
        }
        let now = ui.input(|i| i.time);
        if live.active == 0.0 {
            live.active = now;
        }
        // Own (BUGS #304): resting, the last picture stays, dimmed, and a click wakes the emulator.
        let resting = live.resting.lock().unwrap().clone();
        if let Some(name) = resting {
            if let Some((_, stop, _)) = live.watching.take() {
                *stop.lock().unwrap() = true;
            }
            let area = Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - 40.0 * z));
            if let Some(tex) = &live.texture {
                let [tw, th] = tex.size();
                let fit = (area.width() / tw as f32).min(area.height() / th as f32);
                let shot = Rect::from_center_size(area.center(), Vec2::new(tw as f32, th as f32) * fit);
                ui.painter().add(egui::epaint::RectShape::filled(shot, 10.0 * z, Color32::from_gray(110)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
            }
            let hit = ui.interact(body, Id::NULL.with(("device-wake", &node)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let label = Rect::from_center_size(area.center(), Vec2::new(240.0 * z, 64.0 * z));
            draw::rounded(ui, label, 12.0 * z, t.bg_elevated, Stroke::new(z, t.border));
            draw::text(ui, label.center().x, label.top() + 12.0 * z, 18.0 * z, pick(app, "Em descanso", "Resting"), sans(13.0 * z, 700.0), t.fg, Align2::CENTER_TOP, None);
            draw::text(ui, label.center().x, label.top() + 34.0 * z, 16.0 * z, pick(app, "Clique para acordar", "Click to wake it"), sans(11.5 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
            if hit.clicked() {
                start(&name);
                *live.resting.lock().unwrap() = None;
                (live.going, live.active) = (false, now);
            }
            return;
        }
        if serial.starts_with("emulator-") && !live.going && now - live.active > REST {
            live.going = true;
            rest(&serial, live.resting.clone());
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(30));
        let frame = live.frame.lock().unwrap().take();
        if frame.is_some() {
            live.active = now;
        }
        if let Some((w, h, rgba)) = frame {
            let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            match &mut live.texture {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => live.texture = Some(ctx.load_texture(format!("device-{node}"), image, egui::TextureOptions::LINEAR)),
            }
            live.shown = Some(w);
        }
        // Back, home and recents under the screen.
        let keys = Rect::from_min_max(Pos2::new(body.left(), body.bottom() - 34.0 * z), body.max);
        let screen_area = Rect::from_min_max(body.min, Pos2::new(body.right(), keys.top() - 6.0 * z));
        let Some(tex) = &live.texture else {
            notice_line(ui, body, pick(app, "Lendo a tela do aparelho…", "Reading the device's screen…"), t, z);
            return;
        };
        let [tw, th] = tex.size();
        let fit = (screen_area.width() / tw as f32).min(screen_area.height() / th as f32);
        let screen = Rect::from_center_size(screen_area.center(), Vec2::new(tw as f32, th as f32) * fit);
        ui.painter().add(egui::epaint::RectShape::filled(screen, 10.0 * z, Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
        let to_device = |p: Pos2| (((p.x - screen.left()) / fit).round() as i64, ((p.y - screen.top()) / fit).round() as i64);
        let response = ui.interact(screen, Id::NULL.with(("device-screen", &node)), Sense::click_and_drag());
        if response.is_pointer_button_down_on() || response.has_focus() && ui.input(|i| !i.events.is_empty()) {
            live.active = now;
        }
        if super::emulator::active(&serial) {
            // Own (BUGS #277): the emulator's own touch as the pointer moves: a drag scrolls live, a press holds.
            let pos = ui.input(|i| i.pointer.latest_pos()).map(to_device);
            if response.is_pointer_button_down_on() {
                if let Some(p) = pos.filter(|p| live.pressed != Some(*p)) {
                    super::emulator::mouse(&serial, p.0, p.1, 1);
                    live.pressed = Some(p);
                }
            } else if let Some(p) = live.pressed.take() {
                let p = pos.unwrap_or(p);
                super::emulator::mouse(&serial, p.0, p.1, 0);
            }
            if response.clicked() {
                response.request_focus();
            }
        } else if response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let (x, y) = to_device(p);
                input(&serial, vec!["tap".into(), x.to_string(), y.to_string()]);
            }
            response.request_focus();
        }
        if response.drag_stopped() && !super::emulator::active(&serial)
            && let (Some(end), Some(start)) = (response.interact_pointer_pos(), ui.input(|i| i.pointer.press_origin())) {
                let ((x0, y0), (x1, y1)) = (to_device(start), to_device(end));
                input(&serial, vec!["swipe".into(), x0.to_string(), y0.to_string(), x1.to_string(), y1.to_string(), "250".into()]);
            }
        if response.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
            let events = ui.input(|i| i.events.clone());
            for e in events {
                match e {
                    egui::Event::Text(text) => input(&serial, vec!["text".into(), text.replace(' ', "%s")]),
                    egui::Event::Key { key, pressed: true, .. } => {
                        let code = match key { egui::Key::Enter => 66, egui::Key::Backspace => 67, egui::Key::Tab => 61, egui::Key::ArrowUp => 19, egui::Key::ArrowDown => 20, egui::Key::ArrowLeft => 21, egui::Key::ArrowRight => 22, _ => 0 };
                        if code > 0 {
                            input(&serial, vec!["keyevent".into(), code.to_string()]);
                        }
                    }
                    _ => {}
                }
            }
        }
        let w = keys.width() / 3.0;
        for (i, (glyph, code, pt, en)) in [("arrow-left", 4, "Voltar", "Back"), ("circle", 3, "Início", "Home"), ("square", 187, "Recentes", "Recents")].into_iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(keys.left() + i as f32 * w, keys.top()), Vec2::new(w, keys.height()));
            let hit = ui.interact(b, Id::NULL.with(("device-key", &node, i)), Sense::click()).on_hover_text(pick(app, pt, en));
            app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(8.0 * z), 16.0 * z, 2.0, if hit.hovered() { t.fg } else { t.fg_muted });
            if hit.clicked() {
                input(&serial, vec!["keyevent".into(), code.to_string()]);
            }
        }
    });
}

fn notice_line(ui: &Ui, body: Rect, line: &str, t: crate::theme::Theme, z: f32) {
    draw::text(ui, body.center().x, body.center().y - 9.0 * z, 18.0 * z, line, sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(body.width()));
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    // Own (owner request 2026-12-08, BUGS #525): a picture card pinned takes the new pictures of the agents linked to it.
    let pinned = (card.node["content"]["file"].is_object() && super::file::is_picture(&card.node)).then(|| card.node["content"]["file"]["fixed"] == true);
    let ws = card.workspace_id.to_owned();
    tools::pill(app, ui, slot, |app, ui, bar: &mut Bar| {
        if let Some(on) = pinned {
            let label = if on { pick(app, "Fixa: as imagens novas dos agentes ligados entram nesta (clique para soltar)", "Pinned: the new pictures of the linked agents replace this one (click to unpin)") }
                else { pick(app, "Fixar: as imagens novas dos agentes ligados entram nesta, sem criar outras", "Pin: the new pictures of the linked agents replace this one, no new cards") };
            if bar.tool(app, ui, "pin", label, on, false).is_some_and(|r| r.clicked()) {
                let _ = app.store.change("node.patch", &ws, vec![node.clone().into(), json!({ "content": { "kind": "file", "patch": { "fixed": !on } } })]);
            }
        }
        tools_of(app, ui, &node, &links, connecting, bar)
    });
    slot.links = links;
}

fn tools_of(app: &mut App, ui: &mut Ui, node: &str, links: &[Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let mut ask = bar.link_tools(app, ui, node, links, connecting);
    bar.separator(app, ui);
    if bar.trash(app, ui, pick(app, "Excluir", "Delete")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    ask
}

#[cfg(test)]
mod tests {
    // BUGS #274: a raw screencap of 2x1 with the 16-byte header of newer Androids and the 12-byte one of older.
    #[test]
    fn raw_screens_are_read() {
        let px = [1u8, 2, 3, 255, 4, 5, 6, 255];
        let mut new = vec![2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        new.extend(px);
        assert_eq!(super::raw_frame(&new), Some((2, 1, px.to_vec())));
        let mut old = vec![2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
        old.extend(px);
        assert_eq!(super::raw_frame(&old), Some((2, 1, px.to_vec())));
        assert_eq!(super::raw_frame(&[2, 0, 0, 0]), None);
    }
}
