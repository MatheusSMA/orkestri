// ui/src/settings/SettingsFrame.jsx: the settings window, one row of tabs and the panel of the selected one, over a
// backdrop; Ctrl+comma opens it (AppShell.jsx). Also what App.jsx makes follow the preferences: the theme
// (`appearance`), the language (`appLanguage`) and the hand cursor over buttons (`pointerCursors`).
// A function this version does not have is drawn disabled, with the visible word "Indisponível"; nothing answers in its place.
pub mod about;
mod agents;
pub mod controls;
mod customize;
mod data;
pub(crate) mod general;
pub mod shortcuts;
mod terminal;
mod updates;

use crate::store::Status;
use crate::{App, draw, theme};
use controls::{Ctl, Flow, Out};
use eframe::egui::{self, Align2, Color32, ColorImage, CursorIcon, Id, Key, Order, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2};
use resvg::{tiny_skia, usvg};
use serde_json::Value;
use std::collections::HashMap;

/// [id, icon] of the tabs, in their order.
/// Each tab with its Lucide glyph, as the original shows them (owner capture 45-terminal-presets-original.png).
/// Own (owner request 2026-11-19, BUGS #73): no Módulos tab; the store's Orkestri Essentials switches the modules.
const TABS: [(&str, &str); 8] = [("general", "sliders-horizontal"), ("terminal", "square-terminal"), ("agents", "bot"),
    ("shortcuts", "keyboard"), ("remote", "waypoints"), ("updates", "refresh-cw"), ("data", "hard-drive"), ("about", "info")];

/// The own line icons of icons.jsx `Icon` (16 by 16 grid, stroke 1.3) that the settings draw.
const PATHS: [(&str, &str); 12] = [
    ("plus", "M8 3v10M3 8h10"),
    ("minus", "M3 8h10"),
    ("search", "M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10Zm4-1 3 3"),
    ("terminal", "M2.5 3h11v10h-11zM5 6.5 7 8 5 9.5M8.5 10H11"),
    ("sliders", "M2 4.5h7M12 4.5h2M2 8h2M7 8h7M2 11.5h6M11 11.5h3M10.5 3v3M5.5 6.5v3M9.5 10v3"),
    ("agent", "M4 6.5h8v6H4zM8 6.5V4M6.5 9.5h.01M9.5 9.5h.01M2.5 9v2M13.5 9v2"),
    ("keyboard", "M2 4.5h12v7H2zM4.5 7h.01M7 7h.01M9.5 7h.01M11.5 7h.01M5 9.5h6"),
    ("wire", "M3 8c1.5-3 3.5-3 5 0s3.5 3 5 0M3 5.5c1.5-2 3.5-2 5 0M8 10.5c1.5 2 3.5 2 5 0"),
    ("refresh", "M13 8a5 5 0 0 1-9 3M3 8a5 5 0 0 1 9-3M12 2.5V5H9.5M4 13.5V11h2.5"),
    ("drive", "M2.5 9.5 4.5 4h7l2 5.5v3h-11zM2.5 9.5h11M11 11.2h.01"),
    ("info", "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12ZM8 7.5V11M8 5.2h.01"),
    ("x", "M4 4l8 8M12 4l-8 8"),
];

/// What the settings window keeps between frames: the panel's state is dropped when another tab is shown, as the
/// JS remounts the panel (`key={tab}`); a part's state when another part of the second row is shown.
#[derive(Default)]
pub struct State {
    shown: Option<&'static str>,
    pub panel: Panel,
    /// The select whose list of options is open.
    pub open: Option<Id>,
    icons: HashMap<(String, u32, u32, u32), Option<(TextureHandle, [usize; 2])>>,
    artwork: Option<TextureHandle>,
    /// The avatars of the thanks, by GitHub user.
    avatars: HashMap<&'static str, Option<TextureHandle>>,
    /// The usage state as last asked for, with the value of `agentUsageEnabled` it was asked under.
    pub usage: Option<(bool, Value)>,
    /// The height of the panel's content last frame.
    content_h: f32,
    /// How many times a panel was opened: a panel opened again starts at the top, as a new element does.
    opened: u32,
}

#[derive(Default)]
pub struct Panel {
    pub sub: Option<&'static str>,
    pub part: Part,
}

/// The state of one part (the `useState`s of its component).
#[derive(Default)]
pub struct Part {
    /// Answers of the calls made when the part opens, by method.
    pub answers: HashMap<&'static str, Result<Value, String>>,
    pub form: Option<Form>,
    pub query: String,
    pub scope: Option<&'static str>,
    pub problem: Option<String>,
    pub message: Option<String>,
    pub asking: Option<Asking>,
    pub recording: Option<&'static str>,
    pub filter: String,
    pub thanks: bool,
    pub busy: bool,
    pub customize: Option<Customize>,
    pub name: String,
    pub renaming: Option<(String, String)>,
    pub checks: HashMap<String, Result<Value, String>>,
    pub deleted: Option<(String, String)>,
    pub sending: Option<Prompter>,
    /// The open form has been shown (its name field took the keyboard once, `autoFocus`).
    pub form_seen: bool,
    /// Own (BUGS #673): the other computer whose responsibilities are listed.
    pub computer: Option<String>,
}

/// A form of a list: a preset (name, command), a role (name, prompt in `text`) or a prompt (name, description, text).
#[derive(Default, Clone)]
pub struct Form {
    pub id: Option<String>,
    pub name: String,
    pub second: String,
    pub text: String,
    pub scope: &'static str,
    pub original: Option<Value>,
}

pub struct Asking {
    pub title: String,
    pub body: String,
    pub confirm: String,
    pub then: data::Then,
}

pub struct Customize {
    pub tab: &'static str,
    pub picking: bool,
    pub family: Option<String>,
}

pub struct Prompter {
    pub text: String,
    pub target: String,
    pub error: Option<String>,
}

/// A text of the settings (`settings.<key>`).
pub fn t(app: &App, key: &str) -> &'static str {
    app.texts.get(&format!("settings.{key}"))
}

pub fn tc(app: &App, key: &str, args: &[&str]) -> String {
    app.texts.call(&format!("settings.{key}"), args)
}

/// The texts of one group, as a copyable getter (`t.general` of the JS).
pub fn texts(app: &App, group: &'static str) -> impl Fn(&str) -> &'static str + Copy + use<> {
    let tx = app.texts;
    move |key| tx.get(&format!("settings.{group}.{key}"))
}

/// `store.setPreferences(patch).catch(() => {})`: a refused change is shown by the shell's notice, and the control
/// shows the stored value again.
pub fn set(app: &mut App, patch: Value) {
    let _ = app.store.set_preferences(patch);
}

/// A call made once when the part opens; its answer is kept until the part is closed or the call is forgotten.
pub fn answer(app: &mut App, method: &'static str, args: Vec<Value>) -> Result<Value, String> {
    if let Some(known) = app.settings_ui.panel.part.answers.get(method) {
        return known.clone();
    }
    let got = app.store.call(method, args);
    app.settings_ui.panel.part.answers.insert(method, got.clone());
    got
}

pub use agents::edit_role;

/// Opens the settings on `tab` with its second row on `sub`. Own (owner request 2026-11-18): the usage box's link.
pub fn open_at(app: &mut App, tab: &'static str, sub: &'static str) {
    app.settings = Some(tab);
    app.settings_ui.shown = Some(tab);
    app.settings_ui.opened += 1;
    app.settings_ui.panel = Panel { sub: Some(sub), part: Part::default() };
    app.settings_ui.open = None;
}

/// The second row of tabs of a tab; answers the part shown.
fn sub(app: &mut App, ui: &egui::Ui, f: &mut Flow, tabs: &[(&'static str, &str)], base: &str) -> &'static str {
    let selected = app.settings_ui.panel.sub.unwrap_or(tabs[0].0);
    match controls::subtabs(app, ui, f, tabs, selected, base) {
        Some(id) if id != selected => {
            app.settings_ui.panel = Panel { sub: Some(id), part: Part::default() };
            app.settings_ui.open = None;
            id
        }
        _ => selected,
    }
}

/// Paints an own icon (icons.jsx `Icon`) of `size` css px with its top-left at `at`, at its sub-pixel place.
pub fn icon(app: &mut App, ui: &egui::Ui, name: &str, at: Pos2, size: f32, color: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    // Chromium puts an svg box on whole device pixels (measured on the tab icons: ink at the rounded place).
    let (x, y) = ((at.x * ppp).round(), (at.y * ppp).round());
    let (fx, fy) = (0.0, 0.0);
    let px = size * ppp;
    let key = (name.to_owned(), (px * 100.0) as u32, (fx * 8.0) as u32, (fy * 8.0) as u32);
    let texture = app.settings_ui.icons.entry(key).or_insert_with(|| {
        let path = PATHS.iter().find(|(n, _)| *n == name)?.1;
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#fff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"##);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
        let (w, h) = ((px + fx).ceil() as u32 + 1, (px + fy).ceil() as u32 + 1);
        let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
        let scale = px / 16.0;
        resvg::render(&tree, tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, fx, fy), &mut pixmap.as_mut());
        let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data());
        Some((ui.ctx().load_texture(format!("icon-{name}"), image, TextureOptions::NEAREST), [w as usize, h as usize]))
    });
    if let Some((texture, [w, h])) = texture {
        let min = Pos2::new(x.floor() / ppp, y.floor() / ppp);
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter().image(texture.id(), Rect::from_min_size(min, Vec2::new(*w as f32, *h as f32) / ppp), uv, color);
    }
}

/// The three-window artwork (ui/assets/orkestri-artwork.png), mipmapped so that it shrinks as the browser shrinks it.
pub fn artwork(app: &mut App, ui: &egui::Ui) -> Option<TextureHandle> {
    if app.settings_ui.artwork.is_none() {
        let pixmap = tiny_skia::Pixmap::decode_png(include_bytes!("../../assets/orkestri-artwork.png")).ok()?;
        let image = ColorImage::from_rgba_premultiplied([pixmap.width() as usize, pixmap.height() as usize], pixmap.data());
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        app.settings_ui.artwork = Some(ui.ctx().load_texture("orkestri-artwork", image, options));
    }
    app.settings_ui.artwork.clone()
}

/// `<Dialog className="ork-dialog">` over the settings: the backdrop, the box (padding 16, radius 10, `--shadow-node-selected`)
/// and the h2. Answers the content box and whether a press on the backdrop asks to close it.
pub fn dialog(app: &mut App, ui: &egui::Ui, window: Rect, width: f32, height: f32, title: &str, base: &str, content: impl FnOnce(&mut App, &mut egui::Ui, Rect)) -> bool {
    let th = app.theme;
    let ctx = ui.ctx().clone();
    // A modal layer of its own over the settings, as shell/Dialog.jsx boxes are (dialog.rs `modal`).
    let area = egui::Area::new(Id::unique((base, "dialog"))).order(Order::Foreground).fixed_pos(window.min).constrain(false);
    let layer = area.layer();
    ctx.move_to_top(layer);
    ctx.memory_mut(|m| m.set_modal_layer(layer));
    let outer = Rect::from_center_size(window.center(), Vec2::new(width + 34.0, height + 34.0));
    area.show(&ctx, |ui| {
        ui.set_min_size(window.size());
        draw::fill(ui, window, 0.0, Color32::from_black_alpha(0x8c));
        ui.interact(window, Id::unique((base, "backdrop")), Sense::click());
        crate::shell::window_bar(ui, window, th.fg); // Own (BUGS #124): the window moves under the box too
        let shadow = if th.dark { 0x75 } else { 0x3d };
        ui.painter().add(egui::epaint::Shadow { offset: [0, 8], blur: 36, spread: 0, color: Color32::from_black_alpha(shadow) }.as_shape(outer, 10));
        draw::rounded(ui, controls::px(outer), 10.0, th.bg, Stroke::new(1.0, th.border_strong));
        let inner = outer.shrink(17.0);
        draw::text(ui, inner.left(), inner.top(), 16.25, title, draw::sans(14.0, 600.0), th.fg, Align2::LEFT_TOP, None);
        content(app, ui, inner);
    });
    ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !outer.contains(p) && p.y >= window.top() + theme::TITLEBAR_HEIGHT))
}

/// Whether the computer's language is English (navigator.language for `appLanguage: 'system'`).
fn system_english() -> bool {
    static ENGLISH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENGLISH.get_or_init(|| {
        // Own (BUGS #353): Linux: the locale's language (LC_ALL, LC_MESSAGES, LANG).
        #[cfg(unix)]
        return ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).is_some_and(|v| v.starts_with("en"));
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // The primary language of the LANGID; LANG_ENGLISH is 9.
            (unsafe { GetUserDefaultUILanguage() } & 0x3ff) == 0x09
        }
    })
}

/// App.jsx: the theme follows `appearance` ('light', 'dark' or the system's; dark until the app is ready), the language
/// `appLanguage`, and with `pointerCursors` a clickable control under the pointer shows the hand. Call it first.
pub fn follow(app: &mut App, ui: &egui::Ui) {
    let ctx = ui.ctx();
    let p = &app.store.state.preferences;
    // Own (owner request 2026-11-20, BUGS #123): Orkestri (the default, and until the app is ready) unless Claro,
    // Escuro or the system's was chosen.
    let appearance = if app.store.state.status == Status::Ready { p["appearance"].as_str().unwrap_or("orkestri") } else { "orkestri" };
    let system = || if ctx.system_theme() == Some(egui::Theme::Light) { theme::LIGHT } else { theme::DARK };
    app.theme = match appearance { "light" => theme::LIGHT, "dark" => theme::DARK, "system" => system(), _ => theme::ORKESTRI };
    app.texts.english = p["appLanguage"] == "en" || (p["appLanguage"] == "system" && system_english());
    // The caret of the fields in the text colour of the theme.
    if ctx.global_style().visuals.text_cursor.stroke.color != app.theme.fg {
        let fg = app.theme.fg;
        // Chromium's caret is 1 px.
        ctx.global_style_mut(|s| { s.visuals.text_cursor.stroke.color = fg; s.visuals.text_cursor.stroke.width = 1.0; });
    }
    // ponytail: "a button" is any widget that senses clicks and not drags (the canvas and the title strip drag).
    if p["pointerCursors"] == true {
        let hovered: Vec<Id> = ctx.interaction_snapshot(|s| s.hovered.iter().copied().collect());
        if hovered.into_iter().any(|id| ctx.read_response(id).is_some_and(|r| r.sense.senses_click() && !r.sense.senses_drag())) {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}

/// The settings window, when `app.settings` names a tab. Call it after everything but the introduction.
pub fn show(app: &mut App, ui: &mut egui::Ui, window: Rect) {
    let comma = ui.input(|i| i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.shift && i.key_pressed(Key::Comma));
    if comma && app.settings_ui.panel.part.recording.is_none() {
        app.settings.get_or_insert("general");
    }
    // The app under the introduction takes no key and keeps nothing open (App.jsx remounts it).
    if !app.store.state.onboarded || app.store.state.status != Status::Ready {
        app.settings = None;
    }
    let Some(tab) = app.settings else {
        app.settings_ui.shown = None;
        return;
    };
    if app.settings_ui.shown != Some(tab) {
        app.settings_ui.shown = Some(tab);
        app.settings_ui.opened += 1;
        app.settings_ui.panel = Panel::default();
        app.settings_ui.open = None;
    }
    // Escape closes what is on top: an open list, a dialog over the settings, then the settings. While a shortcut is
    // recorded the keys belong to its button.
    let popup_open = app.settings_ui.open.is_some();
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        let part = &mut app.settings_ui.panel.part;
        if app.settings_ui.open.is_some() {
            app.settings_ui.open = None;
        } else if part.recording.is_some() {
        } else if part.asking.is_some() {
            part.asking = None;
        } else if part.customize.is_some() {
            part.customize = None;
        } else if part.sending.is_some() {
            part.sending = None;
        } else {
            app.settings = None;
            return;
        }
    }
    let ctx = ui.ctx().clone();
    let area = egui::Area::new(Id::unique("ork-settings")).order(Order::Foreground).fixed_pos(window.min).constrain(false);
    // Not a modal layer: the title strip under it keeps moving the window, as a drag region does in Electron.
    let open = area.show(&ctx, |ui| {
        ui.set_min_size(window.size());
        frame(app, ui, window, tab, popup_open)
    }).inner;
    if !open {
        return;
    }
    customize::show(app, ui, window);
    data::confirm(app, ui, window);
    agents::prompter(app, ui, window);
}

const SCROLLBAR: f32 = 15.0;

/// Chromium's scrollbar of the panel on Windows, as measured on settings-general-system: a 15 px track, an arrow of 9
/// by 6.5 in each 15 px end, the thumb 9 wide with round ends, 3 in from each side of its place.
fn scrollbar(app: &App, ui: &egui::Ui, panel: Rect, offset: f32, content: f32) {
    let dark = app.theme.dark;
    let (track, thumb) = if dark { (Color32::from_rgb(0x2c, 0x2c, 0x2c), Color32::from_rgb(0x9f, 0x9f, 0x9f)) } else { (Color32::from_rgb(0xfc, 0xfc, 0xfc), Color32::from_rgb(0x8b, 0x8b, 0x8b)) };
    let bar = Rect::from_min_max(Pos2::new(panel.right() - SCROLLBAR, panel.top()), panel.max);
    draw::fill(ui, bar, 0.0, track);
    let c = bar.center().x;
    let arrow = |apex: f32, base: f32| egui::Shape::convex_polygon(vec![Pos2::new(c, apex), Pos2::new(c + 4.5, base), Pos2::new(c - 4.5, base)], thumb, Stroke::NONE);
    ui.painter().add(arrow(bar.top() + 5.0, bar.top() + 11.5));
    ui.painter().add(arrow(bar.bottom() - 4.5, bar.bottom() - 11.0));
    let length = bar.height() - 2.0 * SCROLLBAR;
    let top = bar.top() + SCROLLBAR + length * offset / content;
    let rect = Rect::from_min_max(Pos2::new(c - 4.5, top + 3.0), Pos2::new(c + 4.5, top + length * bar.height() / content - 3.0));
    draw::fill(ui, rect, 4.5, thumb);
}

fn t_tab(app: &App, id: &str) -> &'static str {
    t(app, &format!("tabs.{id}"))
}

/// The window itself, on its modal layer. Answers false when it was closed.
fn frame(app: &mut App, ui: &mut egui::Ui, window: Rect, tab: &'static str, popup_open: bool) -> bool {
    let th = app.theme;
    let dialog_open = { let p = &app.settings_ui.panel.part; p.asking.is_some() || p.customize.is_some() || p.sending.is_some() };

    // .ork-backdrop over the window. The title strip keeps moving the window (it is a drag region in Electron).
    draw::fill(ui, window, 0.0, Color32::from_black_alpha(0x8c));
    let backdrop = Rect::from_min_max(Pos2::new(window.left(), window.top() + theme::TITLEBAR_HEIGHT), window.max);
    ui.interact(backdrop, Id::unique("settings-backdrop"), Sense::click());
    // The window's own buttons are drawn by the system over the page, backdrop included.
    crate::shell::caption_buttons(app, ui, window);
    let size = Vec2::new(760.0f32.min(window.width() - 40.0), 640.0f32.min(window.height() - 40.0));
    let b = Rect::from_center_size(window.center(), size);
    let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| backdrop.contains(p) && !b.contains(p)));
    if pressed_out && !popup_open && !dialog_open {
        app.settings = None;
        return false;
    }
    // .ork-settings: 12 px corners, background, 0 25px 50px #00000040 and a .5 px ring.
    ui.painter().add(egui::epaint::Shadow { offset: [0, 25], blur: 50, spread: 0, color: Color32::from_black_alpha(0x40) }.as_shape(b, 12));
    draw::fill(ui, b, 12.0, th.background);
    ui.painter().rect_stroke(b, 12, Stroke::new(0.5, th.border_strong), egui::StrokeKind::Outside);

    // .ork-settings-tabs: margin 10 30 0, centred, 1.6 apart, a rule under them; each 34 tall, padding 6.5, the 13 px icon,
    // 3.25, the 13 px 500 name; the selected one has a 2 px accent line at its foot.
    let font = draw::sans(13.0, 500.0);
    let widths: Vec<f32> = TABS.iter().map(|(id, _)| 6.5 + 13.0 + 3.25 + draw::width(ui, t_tab(app, id), font) + 6.5).collect();
    let total = widths.iter().sum::<f32>() + 1.59375 * (TABS.len() as f32 - 1.0);
    let row_top = b.top() + 10.0;
    ui.painter().hline((b.left() + 30.0)..=(b.right() - 30.0), row_top + 34.5, Stroke::new(1.0, th.border));
    let mut x = b.left() + 30.0 + (b.width() - 60.0 - total) / 2.0;
    for ((id, glyph), w) in TABS.iter().zip(widths) {
        let rect = Rect::from_min_size(Pos2::new(x, row_top), Vec2::new(w, 34.0));
        let response = ui.interact(rect, Id::unique(("preferences-tab", *id)), Sense::click());
        let selected = tab == *id;
        let ink = if selected || response.hovered() { th.fg } else { th.fg_muted };
        if selected {
            draw::fill(ui, Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0), rect.max), 0.0, th.accent);
        }
        let glyph_ink = if selected || response.hovered() { th.fg } else { th.fg.gamma_multiply(0.8) };
        app.glyphs.paint(ui, glyph, Pos2::new(x + 6.5, row_top + 9.5), 13.0, 2.0, glyph_ink);
        draw::text(ui, x + 6.5 + 13.0 + 3.25, row_top + 7.875, 16.25, t_tab(app, id), font, ink, Align2::LEFT_TOP, None);
        if response.clicked() && !selected {
            app.settings = Some(id);
        }
        x += w + 1.59375;
    }
    // .ork-settings-close: 23 px at top 10, right 9.
    let close = Rect::from_min_size(Pos2::new(b.right() - 9.0 - 23.0, b.top() + 10.0), Vec2::splat(23.0));
    let response = ui.interact(close, Id::unique("settings-close"), Sense::click()).on_hover_text(t(app, "close"));
    if response.hovered() {
        draw::fill(ui, close, 6.0, th.bg_hover);
    }
    icon(app, ui, "x", close.center() - Vec2::splat(6.5), 13.0, th.fg);
    if response.clicked() {
        app.settings = None;
        return false;
    }
    if app.settings != Some(tab) {
        return false;
    }

    // .ork-settings-panel: margin 0 30, padding 16.25, scrolled.
    let panel = Rect::from_min_max(Pos2::new(b.left() + 30.0, row_top + 35.0), Pos2::new(b.right() - 30.0, b.bottom()));
    // A content taller than the panel brings Chromium's 15 px scrollbar, which takes its width from the content
    // (measured: the subpanel is 652.5 wide instead of 667.5). The height is the one laid out last frame.
    let overflow = app.settings_ui.content_h > panel.height() + 0.5;
    let width = panel.width() - if overflow { SCROLLBAR } else { 0.0 };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(panel).id_salt(("settings-panel", tab)));
    let scrolled = egui::ScrollArea::vertical().id_salt(("settings-scroll", tab, app.settings_ui.opened)).auto_shrink(false)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut child, |ui| {
        let origin = ui.cursor().min;
        let mut f = Flow::new(origin.x + 16.25, origin.x + width - 16.25, origin.y + 16.25);
        crate::crashlog::at(&format!("settings: {tab}"));
        match tab {
            "general" => general::tab(app, ui, &mut f),
            "terminal" => terminal::tab(app, ui, &mut f),
            "agents" => agents::tab(app, ui, &mut f),
            "shortcuts" => shortcuts::tab(app, ui, &mut f),
            "updates" => updates::tab(app, ui, &mut f),
            "data" => data::tab(app, ui, &mut f),
            "about" => about::tab(app, ui, &mut f),
            _ => {
                // Own (owner request 2026-11-26, BUGS #314): Wire, Orkestri from the phone through a private overlay
                // network (Tailscale, NetBird): the switch, where the phone goes, the access code and a new one.
                let pick = crate::cards::tools::pick;
                controls::section(app, ui, &mut f, None);
                let on = app.store.state.preferences["wireEnabled"] == true;
                if let Some(Out::Toggle(next)) = controls::row(app, ui, &mut f, t(app, "remote.wire"), Some(pick(app, "O Orkestri no celular: aponte a câmera para o QR code abaixo. Terminais, Lead e o canvas.", "Orkestri on your phone: point the camera at the QR code below. Terminals, the Lead and the canvas.")), false, vec![Ctl::Switch { on, disabled: false }]).pop() {
                    let code = app.store.state.preferences["wireCode"].as_str().filter(|c| !c.is_empty()).map_or_else(crate::wire::new_code, str::to_owned);
                    set(app, serde_json::json!({ "wireEnabled": next, "wireCode": code }));
                }
                // Own (owner request 2026-11-29, BUGS #417): Orkestri opens with the computer, so Wire answers again after a
                // restart (the phone finds the tunnel's new address by itself). Read from the system once a second at most.
                let id = egui::Id::new("wire-starts-with-computer");
                let now = ui.input(|i| i.time);
                let known: Option<(f64, bool)> = ui.ctx().data(|d| d.get_temp(id));
                let starts = match known { Some((at, v)) if now - at < 1.0 => v, _ => { let v = crate::wire::starts_with_computer(); ui.ctx().data_mut(|d| d.insert_temp(id, (now, v))); v } };
                if let Some(Out::Toggle(next)) = controls::row(app, ui, &mut f, pick(app, "Abrir com o computador", "Open with the computer"), Some(pick(app, "O Orkestri abre quando você entra no computador: depois de reiniciar, o celular volta a achá-lo, em casa ou fora.", "Orkestri opens when you sign in to the computer: after a restart the phone finds it again, at home or away.")), false, vec![Ctl::Switch { on: starts, disabled: false }]).pop() {
                    if let Err(e) = crate::wire::start_with_computer(next) {
                        eprintln!("start with the computer: {e}");
                    }
                    ui.ctx().data_mut(|d| d.remove_temp::<(f64, bool)>(id));
                }
                if on {
                    // Own (owner request 2026-11-26, BUGS #315, #332): at home and away through a tunnel, always (no switch:
                    // a phone that scanned the QR code works anywhere); the code inside the QR code.
                    let code = app.store.state.preferences["wireCode"].as_str().unwrap_or_default().to_owned();
                    if let Some(e) = crate::wire::start_error() {
                        let why = format!("{} ({e})", pick(app, "O Wire não conseguiu abrir a porta: outro Orkestri aberto com o Wire ligado?", "Wire could not open its port: another Orkestri open with Wire on?"));
                        controls::row(app, ui, &mut f, pick(app, "Wire parado", "Wire stopped"), Some(&why), false, vec![]);
                    }
                    // Own (owner request 2026-11-26, BUGS #316): one QR code for home and away: the public address (it
                    // works on the home Wi-Fi too) with the home address inside it for the phone app; the home address
                    // alone while away-from-home access is off or still connecting.
                    let lan = crate::wire::local_address().map(|ip| format!("{ip}:{}", crate::wire::port()));
                    let external = crate::wire::external();
                    let (url, note) = match (&external, &lan) {
                        (Ok(Some(public)), _) => (Some(crate::wire::pairing(public, lan.as_deref(), &code)), pick(app, "Funciona em casa e fora.", "Works at home and away.").to_owned()),
                        (Ok(None), Some(lan)) => (Some(format!("http://{lan}/?k={code}")), pick(app, "Só na rede de casa por enquanto: conectando o acesso de fora…", "Home network only for now: connecting the access from away…").to_owned()),
                        (Err(e), Some(lan)) => (Some(format!("http://{lan}/?k={code}")), match e.as_str() {
                            "cloudflared" => pick(app, "Só na rede de casa: instale o cloudflared abaixo para funcionar fora.", "Home network only: install cloudflared below to work away.").to_owned(),
                            "cloudflared-failed" => pick(app, "Só em casa: o cloudflared não baixou; confira a internet e tente de novo.", "Home only: cloudflared did not download; check the internet and try again.").to_owned(),
                            _ => format!("{} {e}", pick(app, "Só na rede de casa: o acesso de fora falhou:", "Home network only: the access from away failed:")),
                        }),
                        (_, None) => (None, pick(app, "Este computador não está em nenhuma rede.", "This computer is on no network.").to_owned()),
                    };
                    if matches!(external, Ok(None)) {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    }
                    let side = 196.0;
                    let top = f.item(side + 26.0);
                    let square = Rect::from_min_size(Pos2::new(f.left, top), Vec2::splat(side));
                    match &url {
                        Some(url) => crate::wire::qr(ui, square, url),
                        None => { ui.painter().rect_stroke(square, 6.0, Stroke::new(1.0, app.theme.border), egui::StrokeKind::Inside); }
                    }
                    let x = square.right() + 20.0;
                    let width = f.left + f.width() - x;
                    draw::text(ui, x, top + 4.0, 18.0, pick(app, "Aponte a câmera do celular", "Point the phone's camera here"), crate::draw::sans(13.0, 600.0), app.theme.fg, Align2::LEFT_TOP, Some(width));
                    draw::text(ui, x, top + 28.0, 16.0, &note, crate::draw::sans(11.4, 400.0), app.theme.fg_muted, Align2::LEFT_TOP, Some(width));
                    if let Some(url) = &url {
                        let shown = url.split("/?").next().unwrap_or_default();
                        draw::text(ui, x, square.bottom() - 18.0, 16.0, shown, crate::draw::sans(10.0, 400.0), app.theme.fg_muted, Align2::LEFT_TOP, Some(width));
                    }
                    // Own (BUGS #598): away-from-home access needs cloudflared; it is installed only once the person allows it.
                    if matches!(&external, Err(e) if e.starts_with("cloudflared"))
                        && let Some(Out::Click) = controls::row(app, ui, &mut f, pick(app, "Instalar o cloudflared", "Install cloudflared"), Some(pick(app, "Programa gratuito da Cloudflare (cerca de 50 MB) que dá ao celular o acesso de fora de casa. Fica na pasta do Orkestri.", "Cloudflare's free program (about 50 MB) that lets the phone in from away. Kept in Orkestri's folder.")), false, vec![Ctl::Button { text: pick(app, "Instalar", "Install"), disabled: false }]).pop() {
                        crate::wire::install_cloudflared();
                    }
                    // Own (BUGS #340): the QR code's link, for the Android app's "Colar link".
                    if let Some(url) = &url
                        && let Some(Out::Click) = controls::row(app, ui, &mut f, pick(app, "Link do QR code", "QR code link"), Some(pick(app, "Para colar no app do celular, se a câmera não ler o QR.", "To paste into the phone app if its camera cannot read the QR code.")), false, vec![Ctl::Button { text: pick(app, "Copiar", "Copy"), disabled: false }]).pop() {
                        ui.ctx().copy_text(url.clone());
                    }
                    if let Some(Out::Click) = controls::row(app, ui, &mut f, pick(app, "Código de acesso", "Access code"), Some(pick(app, "Já vai dentro do QR code; só conecta aparelhos novos. Um novo código não desconecta os que já estão.", "It is inside the QR code; it only pairs new devices. A new code keeps the ones in.")), false, vec![Ctl::Text(&code), Ctl::Button { text: pick(app, "Novo código", "New code"), disabled: false }]).pop() {
                        set(app, serde_json::json!({ "wireCode": crate::wire::new_code() }));
                    }
                    // Own (owner request 2026-11-27, BUGS #366): the devices in (four at most since BUGS #550), each one let go here.
                    let devices = app.store.state.preferences["wireDevices"].as_array().cloned().unwrap_or_default();
                    if devices.is_empty() {
                        controls::row(app, ui, &mut f, pick(app, "Aparelhos conectados", "Connected devices"), Some(pick(app, "Nenhum ainda (até 4).", "None yet (up to 4).")), false, vec![]);
                    }
                    for d in &devices {
                        let since = d["at"].as_str().and_then(|at| at.get(..16)).map(|at| at.replace('T', " ")).unwrap_or_default();
                        let note = format!("{} {since} UTC · {}", pick(app, "Conectado em", "Connected on"), pick(app, "até 4 aparelhos", "up to 4 devices"));
                        if let Some(Out::Click) = controls::row(app, ui, &mut f, d["name"].as_str().unwrap_or("Aparelho"), Some(&note), false, vec![Ctl::Button { text: pick(app, "Desconectar", "Disconnect"), disabled: false }]).pop() {
                            let left: Vec<serde_json::Value> = devices.iter().filter(|x| x["id"] != d["id"]).cloned().collect();
                            // Own (owner request 2026-11-27, BUGS #375): a new code too, or the phone app (which opens
                            // `/?k=CODE` each start) pairs itself again at once.
                            set(app, serde_json::json!({ "wireDevices": left, "wireCode": crate::wire::new_code() }));
                        }
                    }
                }
                crate::coop::ui::settings(app, ui, &mut f); // Own (BUGS #627)
                f.end();
            }
        }
        // Chromium's scroll height is whole pixels (measured: the system part scrolls by 6 for a content of 600.55).
        let height = (f.y + 16.25 - origin.y).round();
        ui.advance_cursor_after_rect(Rect::from_min_max(origin, Pos2::new(origin.x + width, origin.y + height)));
        height
    });
    app.settings_ui.content_h = scrolled.inner;
    if overflow {
        scrollbar(app, ui, panel, scrolled.state.clamped_offset().y, scrolled.inner);
    }
    true
}
