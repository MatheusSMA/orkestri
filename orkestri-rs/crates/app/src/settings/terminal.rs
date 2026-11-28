// ui/src/settings/TerminalTab.jsx: what a new terminal can run (quick start), how every terminal looks, and the shell,
// the memory limit and copy on select. A control writes its preference at once.
use super::controls::{self, Ctl, Face, Flow, Out, Step, row, section};
use super::{Form, set, t, texts};
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Stroke, Vec2};
use serde_json::{Value, json};

const MAX_ACTIVE: usize = 10;
/// ponytail: the three shells Windows machines usually have, at their usual places (TerminalTab.jsx SHELLS).
const SHELLS: [(&str, &str); 3] = [
    ("C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", "Windows PowerShell"),
    ("C:\\Program Files\\Git\\bin\\bash.exe", "Git Bash"),
    ("C:\\Windows\\System32\\cmd.exe", "Prompt de Comando"),
];
/// The width of an `<input type=text>` without a width (size 20) in Geist 13 px, measured: 203.
pub const INPUT_W: f32 = 203.0;

/// TerminalTab.jsx `agentOf`: the kind of agent a command starts, by its program; anything else is a shell command.
pub fn agent_of(command: &str) -> &'static str {
    let program = command.split_whitespace().next().unwrap_or_default();
    let name = program.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    let name = name.strip_suffix(".exe").or_else(|| name.strip_suffix(".cmd")).unwrap_or(&name);
    match name {
        "claude" => "claudeCode",
        "codex" => "codex",
        "agy" => "antigravityCLI",
        "opencode" => "openCode",
        "gemini" => "geminiCLI",
        _ => "genericShell",
    }
}


/// The glyph the original shows for a preset's icon (owner capture 45-terminal-presets-original.png).
fn preset_glyph(icon: &str) -> &str {
    match icon {
        "seal" => "badge-check",
        "brain" => "brain",
        "sparkle" => "sparkle",
        "rectangle.portrait" => "rectangle-vertical",
        _ => "square-terminal",
    }
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let tabs: Vec<(&'static str, &str)> = ["quickStart", "appearance", "advanced"].map(|id| (id, t(app, &format!("terminal.tabs.{id}")))).into();
    let part = super::sub(app, ui, f, &tabs, "preferences-terminal");
    let p = app.store.state.preferences.clone();
    match part {
        "quickStart" => quick_start(app, ui, f, &p),
        "appearance" => appearance(app, ui, f, &p),
        _ => advanced(app, ui, f, &p),
    }
}

/// `.ork-preset-form label`: the 11 px name over the field, 10 below.
pub fn label(app: &App, ui: &egui::Ui, f: &mut Flow, text: &str) -> f32 {
    draw::text(ui, f.left, f.y, 16.25, text, sans(11.0, 400.0), app.theme.fg_muted, Align2::LEFT_TOP, None);
    f.y += 16.25 + 4.0;
    f.y
}

/// `.ork-dialog-actions` of a form: Cancel and the primary button at the right. Answers (cancelled, saved).
pub fn actions(app: &App, ui: &egui::Ui, f: &mut Flow, cancel: &str, save: &str, can_save: bool, base: &str) -> (bool, bool) {
    let t = app.theme;
    // Its 4 above collapses into the 10 under the last label.
    let top = f.y;
    let font = sans(11.5, 400.0);
    let save_w = draw::width(ui, save, sans(11.5, 500.0)) + 20.0;
    let cancel_w = draw::width(ui, cancel, font) + 22.0;
    let save_rect = Rect::from_min_size(Pos2::new(f.right - save_w, top), Vec2::new(save_w, 28.25));
    let cancel_rect = Rect::from_min_size(Pos2::new(save_rect.left() - 8.0 - cancel_w, top), Vec2::new(cancel_w, 28.25));
    draw::rounded(ui, cancel_rect, 8.0, t.bg_elevated, Stroke::new(1.0, t.border));
    draw::text(ui, cancel_rect.center().x, top + 6.0, 16.25, cancel, font, t.fg, Align2::CENTER_TOP, None);
    draw::fill(ui, save_rect, 8.0, t.accent);
    draw::text(ui, save_rect.center().x, top + 6.0, 16.25, save, sans(11.5, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
    f.y = top + 28.25;
    let cancelled = ui.interact(cancel_rect, Id::unique((base, "cancel")), egui::Sense::click()).clicked();
    let saved = can_save && ui.interact(save_rect, Id::unique((base, "save")), egui::Sense::click()).clicked();
    (cancelled, saved)
}

/// A form field that submits on Enter.
fn submitted(response: &egui::Response, ui: &egui::Ui) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

fn quick_start(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let q = texts(app, "terminal");
    let presets = p["agentPresets"].as_array().cloned().unwrap_or_default();
    let active = presets.iter().filter(|preset| preset["isActive"] != false).count();
    let store = |app: &mut App, next: Vec<Value>| set(app, json!({ "agentPresets": next }));
    if let Some(mut form) = app.settings_ui.panel.part.form.take() {
        let first = !std::mem::replace(&mut app.settings_ui.panel.part.form_seen, true);
        label(app, ui, f, q("presetName"));
        let name = controls::input(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0)), &mut form.name, "", Id::unique("preset-name"), 200);
        if first {
            name.request_focus();
        }
        f.y += 26.0 + 10.0;
        label(app, ui, f, q("presetCommand"));
        let command = controls::input(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0)), &mut form.second, q("presetCommandHint"), Id::unique("preset-command"), 2000);
        f.y += 26.0 + 10.0;
        let can = !form.name.trim().is_empty();
        let (cancelled, saved) = actions(app, ui, f, q("cancel"), q("save"), can, "preset");
        if cancelled {
            return;
        }
        if saved || (can && (submitted(&name, ui) || submitted(&command, ui))) {
            let (name, command) = (form.name.trim().to_owned(), form.second.trim().to_owned());
            let next = match &form.id {
                None => [presets, vec![json!({ "id": ork_core::random_uuid(), "name": name, "command": command, "icon": "terminal", "agentType": agent_of(&command),
                    "isActive": active < MAX_ACTIVE, "maestroMode": false, "startInChatMode": false, "codexDaemonMigration": "untouched" })]].concat(),
                Some(id) => presets.into_iter().map(|mut preset| {
                    if preset["id"] == id.as_str() {
                        if preset["command"] != command.as_str() {
                            preset["agentType"] = json!(agent_of(&command));
                        }
                        preset["name"] = json!(name);
                        preset["command"] = json!(command);
                    }
                    preset
                }).collect(),
            };
            store(app, next);
            return;
        }
        app.settings_ui.panel.part.form = Some(form);
        return;
    }
    app.settings_ui.panel.part.form_seen = false;
    section(app, ui, f, Some(q("presets")));
    controls::note(app, ui, f, q("presetsHint"), false, false);
    // The list of the original (owner capture 45-terminal-presets-original.png, measured at 1x): one bordered box, a
    // rule between rows 48 tall (36.67 without a command); the check circle, the agent's glyph, name over command, and
    // up, down, edit, remove at the right.
    let th = app.theme;
    let heights: Vec<f32> = presets.iter().map(|preset| if preset["command"].as_str().unwrap_or_default().is_empty() { 36.67 } else { 48.0 }).collect();
    let list = Rect::from_min_size(Pos2::new(f.left, f.open()), Vec2::new(f.width(), heights.iter().sum()));
    let mut next = None;
    let mut y = list.top();
    for (index, (preset, h)) in presets.iter().zip(&heights).enumerate() {
        let r = Rect::from_min_size(Pos2::new(list.left(), y), Vec2::new(list.width(), *h));
        y += h;
        if index > 0 {
            ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, th.bg_hover));
        }
        let mid = r.center().y;
        let on = preset["isActive"] != false;
        let name = preset["name"].as_str().unwrap_or_default();
        let command = preset["command"].as_str().unwrap_or_default();
        let id = Id::unique(("preset", index));
        let check = Rect::from_center_size(Pos2::new(r.left() + 20.3, mid), Vec2::splat(22.0));
        if controls::pressed(ui, check, id.with("on"), !on && active >= MAX_ACTIVE) {
            next = Some(presets.iter().map(|item| if item == preset { let mut item = item.clone(); item["isActive"] = json!(!on); item } else { item.clone() }).collect());
        }
        let faded = controls::faded(ui, !on && active >= MAX_ACTIVE);
        let (glyph, ink) = if on { ("circle-check", th.accent) } else { ("circle", th.fg_muted) };
        app.glyphs.paint(&faded, glyph, check.center() - Vec2::splat(9.0), 18.0, 2.0, ink);
        app.glyphs.paint(ui, preset_glyph(preset["icon"].as_str().unwrap_or_default()), Pos2::new(r.left() + 38.0, mid - 8.0), 16.0, 2.0, th.fg.gamma_multiply(0.8));
        let text_left = r.left() + 62.7;
        let text_w = r.right() - 125.0 - text_left;
        // Placed by baseline: a line box as tall as the font's ascent and descent.
        let at_baseline = |baseline: f32, text: &str, size: f32, color: Color32| {
            draw::text(ui, text_left, baseline - 1.005 * size, 1.3 * size, text, sans(size, 400.0), color, Align2::LEFT_TOP, Some(text_w));
        };
        if command.is_empty() {
            at_baseline(mid + 4.67, name, 13.0, th.fg);
        } else {
            at_baseline(r.top() + 20.3, name, 13.0, th.fg);
            at_baseline(r.top() + 35.8, command, 11.0, th.fg_muted);
        }
        let at = |right: f32| Rect::from_center_size(Pos2::new(r.right() - right, mid), Vec2::splat(22.0));
        let moved = |by: isize| {
            let mut list = presets.clone();
            list.swap(index, (index as isize + by) as usize);
            list
        };
        if controls::icon_button(app, ui, at(105.7), Face::Glyph("chevron-up", 14.0), index == 0, &super::tc(app, "terminal.moveUp", &[name]), id.with("up")) {
            next = Some(moved(-1));
        }
        if controls::icon_button(app, ui, at(83.0), Face::Glyph("chevron-down", 14.0), index + 1 == presets.len(), &super::tc(app, "terminal.moveDown", &[name]), id.with("down")) {
            next = Some(moved(1));
        }
        if controls::icon_button(app, ui, at(51.3), Face::Glyph("square-pen", 14.0), false, &super::tc(app, "terminal.edit", &[name]), id.with("edit")) {
            app.settings_ui.panel.part.form = Some(Form { id: preset["id"].as_str().map(str::to_owned), name: name.to_owned(), second: command.to_owned(), ..Default::default() });
        }
        if controls::icon_button(app, ui, at(21.3), Face::Glyph("trash-2", 14.0), false, &super::tc(app, "terminal.remove", &[name]), id.with("remove")) {
            next = Some(presets.iter().filter(|item| *item != preset).cloned().collect());
        }
    }
    if !presets.is_empty() {
        draw::rounded(ui, controls::px(list), 8.0, Color32::TRANSPARENT, Stroke::new(1.0, th.bg_active));
    }
    // + Adicionar Preset (bordered) and Redefinir para Padrão (bare, at the right), 10 under the list.
    f.y = list.bottom() + 10.0;
    // Measured: 10.25 px 500 text; the plus 11 px, 8.8 in; the reset text 8 from the right, its glyph 15.5 before it.
    let font = sans(10.25, 500.0);
    let (add, reset) = (q("addPreset"), q("resetPresets"));
    let add_rect = Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(23.0 + draw::width(ui, add, font) + 7.0, 22.0));
    let response = ui.interact(add_rect, Id::unique("preset-add"), egui::Sense::click());
    draw::rounded(ui, controls::px(add_rect), 6.0, if response.hovered() { th.bg_hover } else { th.bg_hover.gamma_multiply(0.5) }, Stroke::new(1.0, controls::FIELD_BORDER));
    app.glyphs.paint(ui, "plus", Pos2::new(add_rect.left() + 8.8, add_rect.center().y - 5.5), 11.0, 2.0, th.fg);
    draw::text(ui, add_rect.left() + 23.0, add_rect.center().y - 8.125, 16.25, add, font, th.fg, Align2::LEFT_TOP, None);
    if response.clicked() {
        app.settings_ui.panel.part.form = Some(Form::default());
    }
    let reset_w = 6.0 + 15.5 + draw::width(ui, reset, font) + 9.3;
    let reset_rect = Rect::from_min_size(Pos2::new(f.right - reset_w, f.y), Vec2::new(reset_w, 22.0));
    let response = ui.interact(reset_rect, Id::unique("preset-reset"), egui::Sense::click());
    if response.hovered() {
        draw::fill(ui, controls::px(reset_rect), 6.0, th.bg_hover);
    }
    app.glyphs.paint(ui, "rotate-ccw", Pos2::new(reset_rect.left() + 6.0, reset_rect.center().y - 6.0), 12.0, 2.0, th.fg);
    draw::text(ui, reset_rect.left() + 21.5, reset_rect.center().y - 8.125, 16.25, reset, font, th.fg, Align2::LEFT_TOP, None);
    if response.clicked() {
        next = ork_store::preference_defaults::preference_defaults()["agentPresets"].as_array().cloned();
    }
    f.y += 22.0;
    f.end();
    if let Some(next) = next {
        store(app, next);
    }
}

/// The families the font select offers (the terminal dialog's list).
const FAMILIES: [&str; 5] = ["Cascadia Code", "Cascadia Mono", "Consolas", "Courier New", "Lucida Console"];

/// A terminal theme as its card and the sample show it: paper, text, the eight ANSI colours (black, red, green, yellow,
/// blue, magenta, cyan, white) and the cursor. Measured on the owner capture 45-terminal-appearance-original.png.
struct Look {
    paper: Color32,
    fg: Color32,
    ansi: [Color32; 8],
    cursor: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const DARK_LOOK: Look = Look {
    paper: rgb(26, 26, 30),
    fg: rgb(229, 229, 235),
    ansi: [rgb(26, 26, 30), rgb(237, 84, 44), rgb(103, 212, 72), rgb(249, 215, 0), rgb(56, 130, 255), rgb(179, 95, 244), rgb(127, 208, 255), rgb(229, 229, 234)],
    cursor: rgb(103, 212, 72),
};

const LIGHT_LOOK: Look = Look {
    paper: rgb(255, 255, 255),
    fg: rgb(29, 29, 31),
    ansi: [rgb(29, 29, 31), rgb(181, 46, 0), rgb(47, 114, 0), rgb(127, 108, 34), rgb(32, 80, 167), rgb(156, 58, 197), rgb(53, 121, 142), rgb(229, 229, 234)],
    cursor: rgb(50, 120, 255),
};

/// Own (owner request 2026-11-18, BUGS #45): the Appearance of the original (45-terminal-appearance-original.png,
/// measured at 1x from the cap top of TEMA): the theme as four preview cards, a live sample, the family select and the
/// size stepper over a preview line, the two paddings side by side.
fn appearance(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let q = texts(app, "terminal");
    let th = app.theme;
    let theme = p["defaultTerminalTheme"].as_str().unwrap_or("system").to_owned();
    let padding = (p["terminalPadding"]["horizontal"].as_f64().unwrap_or(0.0), p["terminalPadding"]["vertical"].as_f64().unwrap_or(0.0));
    let (left, right, w) = (f.left, f.right, f.width());
    // The cap top of the section heading: 4.5 under its 16.25 line box.
    let c = f.y + 4.5;
    let heading = |y: f32, title: &str| {
        draw::text(ui, left, y - 4.5, 16.25, &title.to_uppercase(), sans(11.0, 500.0).spacing(0.275), th.fg_muted, Align2::LEFT_TOP, None);
    };
    let rule = |y: f32| ui.painter().hline(left..=right, y + 0.5, Stroke::new(1.0, th.border));
    // A 13 px label on its baseline.
    let label = |baseline: f32, x: f32, text: &str| {
        draw::text(ui, x, baseline - 13.065, 16.9, text, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, None);
    };
    heading(c, q("theme"));
    let cell_w = (w - 3.0 * 7.33) / 4.0;
    for (i, id) in ["system", "dark", "light", "custom"].into_iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(left + i as f32 * (cell_w + 7.33), c + 18.67), Vec2::new(cell_w, 73.33));
        let preview = Rect::from_min_size(cell.min + Vec2::new(3.0, 3.33), Vec2::new(cell_w - 6.0, 50.0));
        let custom = id == "custom";
        if theme == id {
            draw::rounded(ui, controls::px(cell.expand(1.0)), 9.0, th.accent.gamma_multiply(0.15), Stroke::new(2.0, th.accent));
        }
        if custom {
            dashed(ui, controls::px(preview), th.fg_muted.gamma_multiply(0.4));
            app.glyphs.paint(ui, "plus", preview.center() - Vec2::splat(5.0), 10.0, 2.0, th.fg.gamma_multiply(0.8));
        } else {
            let look = if id == "light" || (id == "system" && !th.dark) { &LIGHT_LOOK } else { &DARK_LOOK };
            draw::fill(ui, controls::px(preview), 5.0, look.paper);
            for (k, color) in look.ansi.iter().enumerate() {
                draw::fill(ui, Rect::from_min_size(preview.min + Vec2::new(5.33 + k as f32 * 5.89, 12.0), Vec2::new(4.67, 3.33)), 0.5, *color);
            }
            draw::text(ui, preview.left() + 5.33, preview.top() + 24.3 - 7.4, 9.0, "~/dev", mono(8.0), look.fg, Align2::LEFT_TOP, None);
            draw::text(ui, preview.left() + 5.33, preview.top() + 36.3 - 7.4, 9.0, "$", mono(8.0), look.fg, Align2::LEFT_TOP, None);
            draw::fill(ui, Rect::from_min_size(preview.min + Vec2::new(11.33, 30.0), Vec2::new(3.0, 7.33)), 0.0, look.cursor);
        }
        let name = if custom { q("themeCustom") } else { q(&format!("themes.{id}")) };
        draw::text(ui, cell.center().x, cell.top() + 67.0 - 11.055, 14.3, name, sans(11.0, 400.0), th.fg, Align2::CENTER_TOP, None);
        let response = ui.interact(cell, Id::unique(("terminal-theme", id)), egui::Sense::click());
        if custom {
            response.on_hover_text(t(app, "unavailable"));
        } else if response.clicked() {
            set(app, json!({ "defaultTerminalTheme": id }));
        }
    }
    // The sample: a git status in the theme the terminals get.
    let look = if theme == "light" || (theme != "dark" && !th.dark) { &LIGHT_LOOK } else { &DARK_LOOK };
    let sample = Rect::from_min_size(Pos2::new(left, c + 99.33), Vec2::new(w, 123.33));
    draw::rounded(ui, controls::px(sample), 6.0, look.paper, Stroke::new(1.0, th.border));
    let [_, red, green, yellow, blue, _, cyan, _] = look.ansi;
    let lines: [&[(&str, Color32)]; 5] = [
        &[("ev@orkestri", green), (":", green), ("~/dev", blue), ("$ git status", look.fg)],
        &[("On branch dev", yellow)],
        &[("modified:", red), (" Theme/ThemePicker.rs", look.fg)],
        &[("added:", green), (" Theme/terminal_themes.rs", cyan)],
        &[("$", look.fg)],
    ];
    let mut x = 0.0;
    for (n, parts) in lines.iter().enumerate() {
        let baseline = sample.top() + 22.33 + n as f32 * 20.67;
        x = sample.left() + 10.67;
        for (text, color) in parts.iter() {
            draw::text(ui, x, baseline - 10.2, 13.0, text, mono(11.0), *color, Align2::LEFT_TOP, None);
            x += draw::width(ui, text, mono(11.0));
        }
    }
    draw::fill(ui, Rect::from_min_size(Pos2::new(x + 1.0, sample.top() + 22.33 + 4.0 * 20.67 - 9.0), Vec2::new(5.0, 11.0)), 0.0, look.cursor);
    rule(c + 242.0);
    heading(c + 265.33, q("font"));
    // The family: a select of the terminal dialog's families, the inherited one when none is stored.
    label(c + 304.33, left, q("fontFamily"));
    let stored = p["defaultTerminalFontFamily"].as_str().filter(|family| !family.is_empty()).unwrap_or("Cascadia Mono").to_owned();
    let select = Rect::from_min_size(Pos2::new(right - 142.67, c + 287.33), Vec2::new(142.67, 25.33));
    let options: Vec<(String, String)> = FAMILIES.iter().map(|family| (family.to_string(), family.to_string())).collect();
    let select_id = Id::unique("terminal-font-family");
    let open = app.settings_ui.open == Some(select_id);
    draw::rounded(ui, controls::px(select), 6.0, Color32::TRANSPARENT, Stroke::new(1.0, if open { th.accent } else { controls::FIELD_BORDER }));
    draw::text(ui, select.left() + 7.33, select.center().y - 8.45, 16.9, &stored, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, Some(select.width() - 7.33 - 24.0));
    app.glyphs.paint(ui, "chevron-down", Pos2::new(select.right() - 12.67 - 5.0, select.center().y - 5.0), 10.0, 2.0, th.fg_muted);
    if let Out::Pick(family) = controls::options_list(app, ui, select, &stored, &options, false, select_id) {
        set(app, json!({ "defaultTerminalFontFamily": family }));
    }
    label(c + 340.33, left, q("fontSize"));
    let size = p["defaultTerminalFontSize"].as_f64().unwrap_or(13.0);
    let stepper = Rect::from_min_size(Pos2::new(right - 84.0, c + 324.67), Vec2::new(84.0, 22.67));
    if let Out::Set(v) = controls::stepper(app, ui, stepper, &Step::new(size, "pt").limits(1.0, 1.0, f64::INFINITY).flat(), Id::unique("terminal-font-size")) {
        set(app, json!({ "defaultTerminalFontSize": v }));
    }
    // ponytail: the preview is drawn in the app's monospace font whatever family is named (as the terminal dialog's).
    let line = 23.67f32.max(size as f32 * 1.4);
    let preview = Rect::from_min_size(Pos2::new(left, c + 356.0), Vec2::new(w, line + 15.0));
    draw::rounded(ui, controls::px(preview), 6.0, th.bg, Stroke::new(1.0, th.border));
    draw::text(ui, left + 10.67, preview.top() + 7.5, line, "abc 012 →│←", mono(size as f32), th.fg, Align2::LEFT_TOP, None);
    // What follows moves down with a preview taller than the measured 38.67.
    let c = preview.bottom() - 356.0 - 38.67;
    rule(c + 414.0);
    heading(c + 437.33, q("spacing"));
    let column = (w - 16.0) / 2.0;
    let pads = [
        (q("horizontal"), q("resetHorizontal"), padding.0, p["usesSystemHorizontalTerminalPadding"] == false),
        (q("vertical"), q("resetVertical"), padding.1, padding.1 != 0.0),
    ];
    for (i, (name, reset_label, value, modified)) in pads.into_iter().enumerate() {
        let x = left + i as f32 * (column + 16.0);
        label(c + 476.33, x, name);
        let stepper = Rect::from_min_size(Pos2::new(x + column - 84.0, c + 461.33), Vec2::new(84.0, 22.67));
        let reset = Rect::from_center_size(Pos2::new(stepper.left() - 18.33, stepper.center().y), Vec2::splat(20.0));
        let reset = controls::icon_button(app, ui, reset, Face::Glyph("rotate-ccw", 10.0), !modified, reset_label, Id::unique(("terminal-padding-reset", i)));
        let changed = controls::stepper(app, ui, stepper, &Step::new(value, "px").limits(2.0, 0.0, 40.0).flat(), Id::unique(("terminal-padding", i)));
        match (i, reset, changed) {
            (0, true, _) => set(app, json!({ "terminalPadding": { "horizontal": 0, "vertical": padding.1 }, "usesSystemHorizontalTerminalPadding": true })),
            (0, _, Out::Set(v)) => set(app, json!({ "terminalPadding": { "horizontal": v, "vertical": padding.1 }, "usesSystemHorizontalTerminalPadding": false })),
            (_, true, _) => set(app, json!({ "terminalPadding": { "horizontal": padding.0, "vertical": 0 } })),
            (_, _, Out::Set(v)) => set(app, json!({ "terminalPadding": { "horizontal": padding.0, "vertical": v } })),
            _ => {}
        }
    }
    f.y = c + 484.0;
    f.end();
    // Own (owner request 2026-11-20, BUGS #118): the backdrop of the terminals that have none of their own.
    let x = app.texts;
    f.first = false;
    section(app, ui, f, Some(x.get("backdrop.setting")));
    if let Some(Out::Click) = row(app, ui, f, x.get("backdrop.terminalSetting"), Some(x.get("backdrop.terminalHint")), false, vec![Ctl::Button { text: x.get("backdrop.choose"), disabled: false }]).pop() {
        crate::backdrop::picker::open(app, None, crate::backdrop::Target::Terminals, true);
    }
    f.end();
}

/// A 1 px dashed rounded outline (the custom theme card): dashes 3 on, 2 off along the straight edges.
fn dashed(ui: &egui::Ui, rect: Rect, color: Color32) {
    let r = rect.shrink(0.5);
    let corner = 5.0;
    let stroke = Stroke::new(1.0, color);
    let painter = ui.painter();
    for (a, b) in [(r.left_top(), r.right_top()), (r.left_bottom(), r.right_bottom()), (r.left_top(), r.left_bottom()), (r.right_top(), r.right_bottom())] {
        let along = (b - a).normalized();
        painter.extend(egui::Shape::dashed_line(&[a + along * corner, b - along * corner], stroke, 3.0, 2.0));
    }
    let arcs = [(r.left_top() + Vec2::splat(corner), 180.0f32), (r.right_top() + Vec2::new(-corner, corner), 270.0), (r.right_bottom() - Vec2::splat(corner), 0.0), (r.left_bottom() + Vec2::new(corner, -corner), 90.0)];
    for (center, from) in arcs {
        let points = (0..=6).map(|k| center + Vec2::angled((from + k as f32 * 15.0).to_radians()) * corner).collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

fn advanced(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let q = texts(app, "terminal");
    section(app, ui, f, Some(q("shell")));
    let shell = p["preferredShellPath"].as_str().unwrap_or_default().to_owned();
    let mut options = vec![(String::new(), q("shellDefault").to_owned())];
    options.extend(SHELLS.iter().map(|(path, name)| (path.to_string(), name.to_string())));
    if let Some(Out::Pick(v)) = row(app, ui, f, q("shell"), Some(q("shellHint")), false, vec![Ctl::Select { value: &shell, options, disabled: false }]).pop() {
        set(app, json!({ "preferredShellPath": if v.is_empty() { Value::Null } else { json!(v) } }));
    }
    f.end();
    section(app, ui, f, Some(q("performance")));
    let limited = p["memoryLimitEnabled"] == true;
    let mut ctls = vec![];
    if limited {
        ctls.push(Ctl::Stepper(Step::new(p["memoryLimitMB"].as_f64().unwrap_or(2048.0), " MB").limits(256.0, 256.0, 65536.0)));
    }
    ctls.push(Ctl::Switch { on: limited, disabled: false });
    for out in row(app, ui, f, q("memoryLimit"), Some(q("memoryLimitHint")), false, ctls) {
        match out {
            Out::Set(v) => set(app, json!({ "memoryLimitMB": v })),
            Out::Toggle(on) => set(app, json!({ "memoryLimitEnabled": on })),
            _ => {}
        }
    }
    f.end();
    section(app, ui, f, Some(q("input")));
    if let Some(Out::Toggle(on)) = row(app, ui, f, q("copyOnSelect"), None, false, vec![Ctl::Switch { on: p["copyOnSelect"] == true, disabled: false }]).pop() {
        set(app, json!({ "copyOnSelect": on }));
    }
    f.end();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_program_names_the_agent() {
        assert_eq!(agent_of("claude --resume"), "claudeCode");
        assert_eq!(agent_of("C:\\tools\\Codex.EXE exec"), "codex");
        assert_eq!(agent_of("/usr/bin/gemini"), "geminiCLI");
        assert_eq!(agent_of("  opencode.cmd"), "openCode");
        assert_eq!(agent_of("agy"), "antigravityCLI");
        assert_eq!(agent_of(""), "genericShell");
        assert_eq!(agent_of("npm run dev"), "genericShell");
    }
    #[test]
    fn ids_are_version_4() {
        let id = ork_core::random_uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert_ne!(id, ork_core::random_uuid());
    }
}
