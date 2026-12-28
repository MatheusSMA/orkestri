// ui/src/settings/CustomizeDialog.jsx: the defaults of new items (notes, terminals, portals, the file editor), one tab
// each. A control writes its preference at once; beside it a button puts back the app's own value
// (desktop/preference-defaults.cjs), disabled while that value is in effect.
use super::controls::{self, Ctl, Face, Flow, Out, Step};
use super::{set, t, texts};
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Map, Value, json};

const NOTE_COLORS: [&str; 10] = ["yellow", "pink", "blue", "green", "orange", "purple", "white", "charcoal", "slate", "midnight"];
/// ponytail: a fixed list of families that Windows has (CustomizeDialog.jsx FONTS).
const FONTS: [&str; 8] = ["Arial", "Cascadia Mono", "Consolas", "Courier New", "Georgia", "Segoe UI", "Times New Roman", "Verdana"];
const SIZE_STEP: f64 = 20.0;
const TABS: [&str; 4] = ["notes", "terminals", "portals", "fileEditor"];
/// One `.ork-default` row: at least 30 tall, 4 below.
const FIELD: f32 = 34.0;

fn factory() -> Map<String, Value> {
    ork_store::preference_defaults::preference_defaults()
}

/// The height of a tab's panel: its rows, and for the editor the preview (padding 8, border, 8 below).
fn panel_height(tab: &str) -> f32 {
    // The last row's 4 below collapses with the 4 above the actions.
    -4.0 + match tab {
        "notes" => 6.0 * FIELD,
        "terminals" => 4.0 * FIELD,
        "portals" => 2.0 * FIELD,
        // The preview's `.ork-dialog p` margin of 12 below (it wins over .ork-font-preview's 8).
        _ => 5.0 * FIELD + 16.25 + 18.0 + 12.0,
    }
}

/// A default: its name, the reset button, its control(s). `keys` are the preferences it holds.
fn field(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, keys: &[&str], ctls: Vec<Ctl>) -> Vec<Out> {
    let th = app.theme;
    let p = app.store.state.preferences.clone();
    let factory = factory();
    let top = f.y;
    f.y += FIELD;
    let mid = top + 15.0;
    draw::text(ui, f.left, mid - 8.125, 16.25, label, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, None);
    // `.ork-dialog select` is 28 tall (padding 0 8, the plain border).
    let sizes: Vec<Vec2> = ctls.iter().map(|c| match c { Ctl::Select { .. } => Vec2::new(controls::size(ui, c).x, 28.0), _ => controls::size(ui, c) }).collect();
    let controls_w = sizes.iter().map(|s| s.x).sum::<f32>() + 8.0 * (sizes.len() as f32 - 1.0).max(0.0);
    let reset = Rect::from_min_size(Pos2::new(f.right - controls_w - 12.0 - 22.0, mid - 11.0), Vec2::splat(22.0));
    let unchanged = keys.iter().all(|k| p.get(*k) == factory.get(*k));
    if controls::icon_button(app, ui, reset, Face::Icon("refresh", 12.0), unchanged, t(app, "defaults.reset"), Id::unique(("default-reset", label))) {
        set(app, Value::Object(keys.iter().map(|k| (k.to_string(), factory.get(*k).cloned().unwrap_or(Value::Null))).collect()));
    }
    let mut x = reset.right() + 12.0;
    let mut outs = vec![];
    for (i, (ctl, s)) in ctls.into_iter().zip(sizes).enumerate() {
        let rect = Rect::from_min_size(Pos2::new(x, mid - s.y / 2.0), s);
        outs.push(controls::paint(app, ui, rect, ctl, Id::unique(("default", label, i))));
        x += s.x + 8.0;
    }
    outs
}

fn choice(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, key: &str, options: Vec<(String, String)>, value: String) -> Option<String> {
    match field(app, ui, f, label, &[key], vec![Ctl::Select { value: &value, options, disabled: false }]).pop() {
        Some(Out::Pick(v)) => Some(v),
        _ => None,
    }
}

fn size(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, key: &str) {
    let label = texts(app, "defaults")("size");
    sized(app, ui, f, label, key, key);
}

/// `size` under its own name; while `key` is not set, the size of `other` shows.
fn sized(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, key: &str, other: &str) {
    let p = app.store.state.preferences.clone();
    let now = if p[key].is_object() { &p[key] } else { &p[other] };
    let (w, h) = (now["width"].as_f64().unwrap_or(0.0), now["height"].as_f64().unwrap_or(0.0));
    let outs = field(app, ui, f, label, &[key], vec![
        Ctl::Stepper(Step::new(w, "").limits(SIZE_STEP, 160.0, 4000.0)),
        Ctl::Stepper(Step::new(h, "").limits(SIZE_STEP, 100.0, 4000.0)),
    ]);
    match outs.as_slice() {
        [Out::Set(v), _] => set(app, json!({ key: { "width": v, "height": h } })),
        [_, Out::Set(v)] => set(app, json!({ key: { "width": w, "height": v } })),
        _ => {}
    }
}

fn placement(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, key: &str) {
    let d = texts(app, "defaults");
    let value = app.store.state.preferences[key].as_str().unwrap_or_default().to_owned();
    let options = vec![("stack".into(), d("placementStack").into()), ("freeSpace".into(), d("placementFree").into())];
    if let Some(v) = choice(app, ui, f, d("placement"), key, options, value) {
        set(app, json!({ key: v }));
    }
}

/// The font size stepper of a default: least 1, no most.
fn font_size(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, key: &str) {
    let v = app.store.state.preferences[key].as_f64().unwrap_or(0.0);
    if let Some(Out::Set(v)) = field(app, ui, f, t(app, "defaults.fontSize"), &[key], vec![Ctl::Stepper(Step::new(v, "").limits(1.0, 1.0, f64::INFINITY))]).pop() {
        set(app, json!({ key: v }));
    }
}

/// The family of a Windows font of the list, added to egui the first time it is drawn (each entry is drawn in its font).
fn family_of(ui: &egui::Ui, font: &str) -> egui::FontFamily {
    let family = egui::FontFamily::Name(format!("windows {font}").into());
    let known = ui.ctx().fonts(|f| f.families().contains(&family));
    let file = match font { "Arial" => "arial.ttf", "Cascadia Mono" => "CascadiaMono.ttf", "Consolas" => "consola.ttf", "Courier New" => "cour.ttf",
        "Georgia" => "georgia.ttf", "Segoe UI" => "segoeui.ttf", "Times New Roman" => "times.ttf", _ => "verdana.ttf" };
    if !known {
        if let Some(bytes) = crate::system_font(file) {
            ui.ctx().add_font(egui::epaint::text::FontInsert::new(&format!("windows {font}"), egui::FontData::from_owned(bytes),
                vec![egui::epaint::text::InsertFontFamily { family: family.clone(), priority: egui::epaint::text::FontPriority::Highest }]));
        }
        return egui::FontFamily::Proportional;
    }
    family
}

pub fn show(app: &mut App, ui: &mut egui::Ui, window: Rect) {
    let Some(tab) = app.settings_ui.panel.part.customize.as_ref().map(|c| c.tab) else { return };
    let d = texts(app, "defaults");
    let h = 16.25 + 10.0 + 25.9375 + 16.0 + panel_height(tab) + 4.0 + 28.25;
    let closed = super::dialog(app, ui, window, 520.0, h, d("title"), "defaults", |app, ui, content| body(app, ui, content, tab));
    if closed && app.settings_ui.open.is_none() && !app.settings_ui.panel.part.customize.as_ref().is_some_and(|c| c.picking) {
        app.settings_ui.panel.part.customize = None;
    }
}

fn body(app: &mut App, ui: &mut egui::Ui, content: Rect, tab: &'static str) {
    let d = texts(app, "defaults");
    let th = app.theme;
    let mut f = Flow::new(content.left(), content.right(), content.top() + 16.25 + 10.0);
    let tabs: Vec<(&'static str, &str)> = TABS.iter().map(|id| (*id, d(&format!("tabs.{id}")))).collect();
    if let Some(id) = controls::subtabs(app, ui, &mut f, &tabs, tab, "preferences-defaults") {
        app.settings_ui.panel.part.customize = Some(super::Customize { tab: id, picking: false, family: None });
        app.settings_ui.open = None;
    }
    let tab = app.settings_ui.panel.part.customize.as_ref().map_or(tab, |c| c.tab);
    let p = app.store.state.preferences.clone();
    match tab {
        "notes" => {
            let colors: Vec<(String, String)> = NOTE_COLORS.iter().map(|c| (c.to_string(), d(&format!("colors.{c}")).to_owned())).collect();
            if let Some(v) = choice(app, ui, &mut f, d("color"), "defaultStickyNoteColor", colors, p["defaultStickyNoteColor"].as_str().unwrap_or_default().to_owned()) {
                set(app, json!({ "defaultStickyNoteColor": v }));
            }
            let render = if p["defaultNoteIsPreviewing"] == false { "raw" } else { "markdown" };
            let options = vec![("markdown".into(), "Markdown".into()), ("raw".into(), d("raw").into())];
            if let Some(v) = choice(app, ui, &mut f, d("renderAs"), "defaultNoteIsPreviewing", options, render.into()) {
                set(app, json!({ "defaultNoteIsPreviewing": v == "markdown" }));
            }
            size(app, ui, &mut f, "defaultNoteSize");
            let family = p["defaultNoteFontFamily"].as_str();
            let text = family.unwrap_or(d("fontDefault")).to_owned();
            if let Some(Out::Click) = field(app, ui, &mut f, d("font"), &["defaultNoteFontFamily"], vec![Ctl::Button { text: &text, disabled: false }]).pop()
                && let Some(c) = app.settings_ui.panel.part.customize.as_mut() {
                    c.picking = !c.picking;
                }
            // The list of fonts under its button: 200 wide, right-aligned, the hovered or chosen one in the accent.
            if app.settings_ui.panel.part.customize.as_ref().is_some_and(|c| c.picking) {
                // `.ork-font-picker ul`: 26 under the picker's top, its right on the picker's; 200 + padding 4 + border (measured).
                let button_top = f.y - FIELD + 15.0 - 11.5;
                let list = Rect::from_min_size(Pos2::new(f.right - 210.0, button_top + 26.0), Vec2::new(210.0, FONTS.len() as f32 * 24.25 + 10.0));
                let mut pick = None;
                egui::Area::new(Id::unique("note-fonts")).order(Order::Tooltip).fixed_pos(list.min).show(ui.ctx(), |ui| {
                    ui.painter().add(egui::epaint::Shadow { offset: [0, 8], blur: 36, spread: 0, color: Color32::from_black_alpha(if th.dark { 0x75 } else { 0x3d }) }.as_shape(list, 8));
                    draw::rounded(ui, controls::px(list), 8.0, th.bg, Stroke::new(1.0, th.border_strong));
                    for (i, font) in FONTS.iter().enumerate() {
                        let li = Rect::from_min_size(list.min + Vec2::new(5.0, 5.0 + i as f32 * 24.25), Vec2::new(200.0, 24.25));
                        let response = ui.interact(li, Id::unique(("note-font", i)), Sense::click());
                        let on = response.hovered() || family == Some(*font);
                        if on {
                            draw::fill(ui, li, 5.0, th.accent);
                        }
                        let ink = if on { Color32::WHITE } else { th.fg };
                        ui.painter().text(Pos2::new(li.left() + 8.0, li.center().y), Align2::LEFT_CENTER, font, egui::FontId::new(13.0, family_of(ui, font)), ink);
                        if response.clicked() {
                            pick = Some(*font);
                        }
                    }
                });
                if let Some(font) = pick {
                    app.settings_ui.panel.part.customize.as_mut().unwrap().picking = false;
                    set(app, json!({ "defaultNoteFontFamily": font }));
                }
            }
            font_size(app, ui, &mut f, "defaultNoteFontSize");
            placement(app, ui, &mut f, "agentNotePlacement");
        }
        "terminals" => {
            size(app, ui, &mut f, "defaultTerminalSize");
            // Own (owner request 2026-12-23, BUGS #653): the size of the terminals that show a panel (a mod).
            sized(app, ui, &mut f, crate::cards::tools::pick(app, "Tamanho dos mods", "Mods' size"), "defaultModSize", "defaultTerminalSize");
            // Own (owner request 2026-11-29, BUGS #394): where a Maestro's recruits go (core recruitment.rs `placement`).
            let d = texts(app, "defaults");
            let value = app.store.state.preferences["terminalPlacement"].as_str().unwrap_or("freeSpace").to_owned();
            let options = [("freeSpace", "placementNear"), ("stack", "placementOver"), ("row", "placementRow"), ("column", "placementColumn"), ("grid", "placementGrid"), ("circle", "placementCircle")]
                .iter().map(|(k, label)| (k.to_string(), d(label).to_string())).collect();
            if let Some(v) = choice(app, ui, &mut f, d("terminalPlacement"), "terminalPlacement", options, value) {
                set(app, json!({ "terminalPlacement": v }));
            }
            // Own (owner request 2026-12-28, BUGS #664): and their size (core management.rs `recruit_size`).
            let value = app.store.state.preferences["recruitSize"].as_str().unwrap_or("maestro").to_owned();
            let options = [("maestro", "recruitSizeMaestro"), ("default", "recruitSizeDefault")].iter().map(|(k, label)| (k.to_string(), d(label).to_string())).collect();
            if let Some(v) = choice(app, ui, &mut f, d("recruitSize"), "recruitSize", options, value) {
                set(app, json!({ "recruitSize": v }));
            }
        }
        "portals" => {
            size(app, ui, &mut f, "defaultPortalSize");
            placement(app, ui, &mut f, "agentPortalPlacement");
        }
        _ => {
            // The editor's font: typed, committed on Enter or when the field is left.
            field(app, ui, &mut f, d("font"), &["fileEditorFontFamily"], vec![Ctl::Space(Vec2::new(super::terminal::INPUT_W, 26.0))]);
            let stored = p["fileEditorFontFamily"].as_str().unwrap_or_default().to_owned();
            let mut family = app.settings_ui.panel.part.customize.as_ref().and_then(|c| c.family.clone()).unwrap_or(stored);
            let rect = Rect::from_min_size(Pos2::new(f.right - super::terminal::INPUT_W, f.y - FIELD + 15.0 - 13.0), Vec2::new(super::terminal::INPUT_W, 26.0));
            let response = controls::input(app, ui, rect, &mut family, "", Id::unique("editor-font"), usize::MAX);
            if response.changed() {
                app.settings_ui.panel.part.customize.as_mut().unwrap().family = Some(family);
            }
            if response.lost_focus()
                && let Some(typed) = app.settings_ui.panel.part.customize.as_mut().unwrap().family.take()
                    && !typed.trim().is_empty() {
                        set(app, json!({ "fileEditorFontFamily": typed.trim() }));
                    }
            // .ork-font-preview: the editor's look, white-space pre, the tab as wide as the tab width.
            let size = p["fileEditorFontSize"].as_f64().unwrap_or(13.0) as f32;
            let tab_width = p["fileEditorTabWidth"].as_u64().unwrap_or(4) as usize;
            let preview = d("preview");
            let (before, after) = preview.split_once('\t').unwrap_or((preview, ""));
            let text = format!("{before}{}{after}", " ".repeat(tab_width - before.chars().count() % tab_width));
            let rect = Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 16.25 + 18.0));
            draw::rounded(ui, rect, 6.0, Color32::TRANSPARENT, Stroke::new(1.0, th.border));
            // `.ork-dialog p` makes it muted.
            draw::text(ui, rect.left() + 9.0, rect.top() + 9.0, 16.25, &text, mono(size), th.fg_muted, Align2::LEFT_TOP, None);
            f.y += rect.height() + 12.0;
            font_size(app, ui, &mut f, "fileEditorFontSize");
            let options = ["2", "4", "8"].map(|w| (w.to_string(), w.to_string())).to_vec();
            if let Some(v) = choice(app, ui, &mut f, d("tabWidth"), "fileEditorTabWidth", options, tab_width.to_string()) {
                set(app, json!({ "fileEditorTabWidth": v.parse::<u64>().unwrap_or(4) }));
            }
            if let Some(Out::Toggle(on)) = field(app, ui, &mut f, d("renderMarkdown"), &["fileEditorRendersMarkdown"], vec![Ctl::Switch { on: p["fileEditorRendersMarkdown"] == true, disabled: false }]).pop() {
                set(app, json!({ "fileEditorRendersMarkdown": on }));
            }
            // Own (owner request 2026-11-20, BUGS #114): the text of the Jupyter cells, code and outputs.
            let v = p["notebookFontSize"].as_f64().unwrap_or(14.0);
            if let Some(Out::Set(v)) = field(app, ui, &mut f, d("notebookFontSize"), &["notebookFontSize"], vec![Ctl::Stepper(Step::new(v, "").limits(1.0, 8.0, 32.0))]).pop() {
                set(app, json!({ "notebookFontSize": v }));
            }
        }
    }
    // .ork-dialog-actions: the one button that closes the dialog.
    let close = t(app, "close");
    let w = draw::width(ui, close, sans(11.5, 400.0)) + 22.0;
    let rect = Rect::from_min_size(Pos2::new(content.right() - w, content.bottom() - 28.25), Vec2::new(w, 28.25));
    draw::rounded(ui, rect, 8.0, th.bg_elevated, Stroke::new(1.0, th.border));
    draw::text(ui, rect.center().x, rect.top() + 6.0, 16.25, close, sans(11.5, 400.0), th.fg, Align2::CENTER_TOP, None);
    if ui.interact(rect, Id::unique("defaults-close"), Sense::click()).clicked() {
        app.settings_ui.panel.part.customize = None;
    }
}
