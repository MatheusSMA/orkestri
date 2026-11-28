// Own (owner request 2026-11-19, BUGS #71): the theme center, a panel at the right of the window, so the app stays in
// view and is restyled as themes are chosen or edited (the settings box would cover it with its backdrop). Every theme
// there is (Orkestri, Claro, Escuro, the themes of the installed and enabled extensions, the person's own) is a picture
// of the app in it: a press uses it, ← → or the head's arrows go through them. Novo tema starts from the theme in use and
// edits its tokens live with colour pickers, grouped as DESIGN.md's. An own theme is `<data>/themes/<id>.json` (a
// `contributes.themes` entry), edited, deleted, or exported as an extension package (`ork_ext::pack`, the format of
// orkestri.sepia). The choice is the preference `appTheme` (`orkestri`, `light`, `dark`, `<extension>/<theme>`,
// `own:<id>`); without it the theme is `appearance` (Orkestri by default, BUGS #123). The store's "Usar tema" sets it too
// (`extensions::use_theme`). The guide is
// docs/themes.md, also shown here.
// Own (owner request 2026-11-20, BUGS #118): a theme may name backdrops (`backdrop` for the canvas, `terminalBackdrop`
// for the terminals; backdrop/mod.rs): kept here for the theme in use, a file of its package made a full path. The
// editor offers the templates for the canvas; the cards' pictures show it.
use crate::settings::controls::{self, Face, Out};
use crate::theme::{self, Theme};
use crate::ui::{self, Kind, type_};
use crate::{App, draw};
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const GUIDE: &str = include_str!("../../../docs/themes.md");
const WIDTH: f32 = 360.0;
const MARGIN: f32 = 12.0;
/// A card: the picture, its name and where it comes from.
const PICTURE_H: f32 = 92.0;
const CARD_H: f32 = PICTURE_H + 38.0;

/// The editor's groups of tokens, in DESIGN.md's order; together they are ork_ext::THEME_TOKENS.
const GROUPS: [(&str, &[&str]); 7] = [
    ("background", &["background", "canvas_bg", "grid_line", "paper"]),
    ("surfaces", &["bg", "bg_elevated", "bg_hover", "bg_active", "glass_rgb", "glass_highlight"]),
    ("text", &["fg", "fg_muted", "fg_subtle", "icon", "icon_soft", "icon_softer"]),
    ("accent", &["accent", "accent_soft", "accent_text", "destructive", "warning", "success"]),
    ("borders", &["border", "border_strong", "rope", "link_active"]),
    ("sidebar", &["sidebar_bg", "sidebar_fg", "sidebar_hover", "sidebar_active", "sidebar_border"]),
    ("cards", &["terminal_paper", "card_rim", "note_paper", "note_ink"]),
];

#[derive(Default)]
pub struct Themes {
    open: bool,
    guide: bool,
    /// Own (BUGS #142): the Tela page of the center is shown, not the cards.
    screen: bool,
    list: Vec<Entry>,
    /// The theme `appTheme` names, as found in the list when it was named (None: there is no such theme now).
    chosen: Option<(String, Option<Theme>)>,
    draft: Option<Draft>,
    /// The token whose colour picker is open, and the top of its row on the screen.
    picking: Option<(&'static str, f32)>,
    deleting: bool,
    /// The backdrops of the theme in use (canvas, terminals): null when it names none.
    pub(crate) backdrop: [Value; 3],
}

struct Entry {
    key: String,
    label: String,
    source: String,
    theme: Theme,
    backdrop: [Value; 3],
}

/// A theme being made (no id) or edited.
struct Draft {
    id: Option<String>,
    label: String,
    theme: Theme,
    backdrop: [Value; 3],
    focus: bool,
}

/// `<data>/themes`: the person's own themes.
fn data() -> PathBuf {
    PathBuf::from(std::env::var_os("ORKESTRI_DATA_DIR").unwrap_or_default()).join("themes")
}

/// The own themes in `dir`, (id, entry) by name.
fn own(dir: &Path) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let path = e.path();
        let id = path.file_stem()?.to_str()?.to_owned();
        let entry: Value = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
        (path.extension()? == "json" && entry["colors"].is_object()).then_some((id, entry))
    }).collect();
    out.sort_by_key(|(id, e)| (e["label"].as_str().unwrap_or_default().to_lowercase(), id.clone()));
    out
}

/// A name as a theme id (ork_ext's rule: lower-case letters, digits and dashes), with room for a `-n` after it.
fn slug(label: &str) -> String {
    const FROM: &str = "áàâãäéèêëíìîïóòôõöúùûüçñ";
    const TO: &str = "aaaaaeeeeiiiiooooouuuucn";
    let mut s = String::new();
    for c in label.to_lowercase().chars() {
        let c = FROM.chars().position(|f| f == c).and_then(|i| TO.chars().nth(i)).unwrap_or(c);
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.truncate(36);
    let s = s.trim_matches('-');
    if s.is_empty() { "tema".into() } else { s.into() }
}

/// A theme entry's backdrops (canvas, terminals), a relative file made a path of `dir` (its package, or the folder of
/// the own themes).
fn backdrops(entry: &Value, dir: &Path) -> [Value; 3] {
    ["backdrop", "terminalBackdrop", "linkAnimation"].map(|key| {
        let mut v = entry[key].clone();
        if let Some(file) = v["file"].as_str().filter(|f| Path::new(f).is_relative()) {
            v["file"] = dir.join(file).to_string_lossy().into();
        }
        v
    })
}

/// Writes own theme `label` as `<dir>/<id>.json`: `id` when it is edited, else a new one from the name. Answers the id.
fn save(dir: &Path, id: Option<&str>, label: &str, t: &Theme, backdrop: &[Value; 3]) -> Result<String, String> {
    let id = id.map_or_else(|| {
        let base = slug(label);
        (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|c| !dir.join(format!("{c}.json")).exists()).unwrap()
    }, str::to_owned);
    let mut entry = json!({ "id": id, "label": label.trim(), "base": if t.dark { "dark" } else { "light" }, "colors": t.colors() });
    for (key, v) in ["backdrop", "terminalBackdrop", "linkAnimation"].into_iter().zip(backdrop) {
        if !v.is_null() {
            entry[key] = v.clone();
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".{id}.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(&entry).unwrap()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(format!("{id}.json"))).map_err(|e| e.to_string())?;
    Ok(id)
}

/// The manifest of an extension holding own theme `entry` alone, as orkestri.sepia's (publisher `local` until it is
/// published: docs/themes.md).
fn manifest(entry: &Value) -> Value {
    json!({ "id": format!("local.{}", entry["id"].as_str().unwrap_or_default()), "name": entry["label"], "version": "1.0.0", "publisher": "local",
        "description": "A theme made in Orkestri's theme center.", "minAppVersion": "0.1.0", "icon": "palette", "kinds": ["contributions"],
        "permissions": [], "agents": false, "contributes": { "themes": [entry] } })
}

/// Packs own theme `entry` as an extension package at `to` (checked by the store's rules), working in `work`.
fn export(entry: &Value, app_version: &str, to: &Path, work: &Path) -> Result<(), String> {
    let dir = work.join(format!(".export-{}", ork_ext::new_id()));
    let package = dir.join("package");
    let done = (|| {
        std::fs::create_dir_all(&package).map_err(|e| e.to_string())?;
        std::fs::write(package.join(ork_ext::MANIFEST), serde_json::to_string_pretty(&manifest(entry)).unwrap()).map_err(|e| e.to_string())?;
        let readme = format!("# {}\n\nA theme made in Orkestri's theme center. Install it with Loja › Instalar de arquivo…, then choose it in the theme center.\n", entry["label"].as_str().unwrap_or_default());
        std::fs::write(package.join("README.md"), readme).map_err(|e| e.to_string())?;
        let (zip, _) = ork_ext::pack(&package, &dir, app_version)?;
        std::fs::copy(&zip, to).map(drop).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    done
}

/// Own (owner request 2026-11-20, BUGS #132): Orkestri's canvas lies on the introduction's still light, undimmed.
fn orkestri_backdrop() -> [Value; 3] {
    [json!({ "template": "glow", "dim": 0 }), Value::Null, Value::Null]
}

/// Every theme there is: built in, of the enabled extensions, own. The store calls it when an extension comes or goes
/// (own, BUGS #70/#71: `extensions.rs` `contribute`).
pub(crate) fn refresh(app: &mut App) {
    let x = app.texts;
    let entry = |key: String, label: &str, source: &str, theme, backdrop| Entry { key, label: label.to_owned(), source: source.to_owned(), theme, backdrop };
    let mut list = vec![
        // Own (owner request 2026-11-20, BUGS #123): Orkestri, the default, first.
        entry("orkestri".into(), x.get("themes.orkestri"), x.get("themes.builtInDefault"), theme::ORKESTRI, orkestri_backdrop()),
        entry("light".into(), x.get("themes.light"), x.get("themes.builtIn"), theme::LIGHT, Default::default()),
        entry("dark".into(), x.get("themes.dark"), x.get("themes.builtIn"), theme::DARK, Default::default()),
    ];
    let root = PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("extensions");
    let off = ork_ext::state(&root)["disabled"].clone();
    for (id, m) in ork_ext::installed(&root, crate::settings::about::version()) {
        let Ok(m) = m else { continue };
        if off.as_array().is_some_and(|d| d.iter().any(|x| x == id.as_str())) {
            continue;
        }
        for th in m["contributes"]["themes"].as_array().into_iter().flatten() {
            let key = format!("{id}/{}", th["id"].as_str().unwrap_or_default());
            list.push(entry(key, th["label"].as_str().unwrap_or_default(), m["name"].as_str().unwrap_or_default(), Theme::from_entry(th), backdrops(th, &root.join(&id))));
        }
    }
    for (id, th) in own(&data()) {
        list.push(entry(format!("own:{id}"), th["label"].as_str().unwrap_or(&id), x.get("themes.own"), Theme::from_entry(&th), backdrops(&th, &data())));
    }
    app.themes.list = list;
    app.themes.chosen = None;
}

/// Own (owner request 2026-11-28, BUGS #383): every theme for the phone (`/api/themes`): its key, name, base and
/// colours, and the key the PC uses.
pub(crate) fn for_phone(app: &mut App) -> Value {
    if app.themes.list.is_empty() {
        refresh(app);
    }
    let list: Vec<Value> = app.themes.list.iter().map(|e| json!({ "key": e.key, "label": e.label, "dark": e.theme.dark, "colors": e.theme.colors() })).collect();
    json!({ "current": app.store.state.preferences["appTheme"].as_str().unwrap_or(if app.theme.dark { "orkestri" } else { "light" }), "list": list })
}

/// Opens the theme center over the app (Settings › Aparência; any other place may call it too).
pub fn open(app: &mut App) {
    app.settings = None;
    app.backdrops.picker = None;
    app.themes.open = true;
    app.themes.guide = false;
    refresh(app);
}

/// Closes the theme center (the backdrop picker opens in its place).
pub(crate) fn close(app: &mut App) {
    app.themes.open = false;
    (app.themes.draft, app.themes.picking) = (None, None);
}

/// Uses theme `key`; Orkestri, Claro and Escuro are also the `appearance` the settings show.
fn choose(app: &mut App, key: &str) {
    let mut patch = json!({ "appTheme": key });
    if ["orkestri", "light", "dark"].contains(&key) {
        patch["appearance"] = json!(key);
    }
    let _ = app.store.set_preferences(patch);
}

/// The card of the theme in use.
fn in_use(app: &App) -> Option<usize> {
    let key = app.store.state.preferences["appTheme"].as_str();
    let list = &app.themes.list;
    list.iter().position(|e| Some(e.key.as_str()) == key && e.theme == app.theme).or_else(|| list.iter().position(|e| e.theme == app.theme))
}

fn cycle(app: &mut App, step: isize) {
    let n = app.themes.list.len() as isize;
    if n == 0 {
        return;
    }
    let at = in_use(app).map_or(if step > 0 { -1 } else { 0 }, |i| i as isize);
    let key = app.themes.list[(at + step).rem_euclid(n) as usize].key.clone();
    choose(app, &key);
}

/// The theme being edited, else the one `appTheme` names, replaces what `appearance` and the store gave.
fn apply(app: &mut App) {
    if let Some(d) = &app.themes.draft {
        (app.theme, app.themes.backdrop) = (d.theme, d.backdrop.clone());
        return;
    }
    app.themes.backdrop = if app.theme == theme::ORKESTRI { orkestri_backdrop() } else { Default::default() };
    let Some(key) = app.store.state.preferences["appTheme"].as_str().map(str::to_owned) else { return };
    if app.themes.chosen.as_ref().is_none_or(|(k, _)| *k != key) {
        if app.themes.list.is_empty() {
            refresh(app);
        }
        let found = app.themes.list.iter().find(|e| e.key == key).map(|e| e.theme);
        app.themes.chosen = Some((key, found));
    }
    if let Some((key, Some(t))) = &app.themes.chosen {
        app.theme = *t;
        app.themes.backdrop = app.themes.list.iter().find(|e| e.key == *key).map(|e| e.backdrop.clone()).unwrap_or_default();
    }
}

/// Each frame, right after the extensions: the theme chosen here (or being edited), then the panel while it is open.
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    apply(app);
    if app.themes.open {
        panel(app, ui);
        apply(app);
    }
}

/// Escape closes what is on top (the picker, the editor, the guide, the panel); ← → go through the themes. Not while
/// a field, a terminal or a box has the keyboard.
fn keys(app: &mut App, ui: &egui::Ui) {
    if ui.ctx().memory(|m| m.focused().is_some() || m.top_modal_layer().is_some()) {
        return;
    }
    let s = &mut app.themes;
    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        if s.picking.is_some() {
            s.picking = None;
        } else if s.draft.is_some() {
            s.draft = None;
        } else if s.guide {
            s.guide = false;
        } else {
            s.open = false;
        }
    }
    if s.draft.is_none() && !s.guide && !s.screen {
        let step = ui.input_mut(|i| if i.consume_key(Modifiers::NONE, Key::ArrowRight) { 1 } else if i.consume_key(Modifiers::NONE, Key::ArrowLeft) { -1 } else { 0 });
        if step != 0 {
            cycle(app, step);
        }
    }
}

fn panel(app: &mut App, ui: &mut egui::Ui) {
    keys(app, ui);
    if !app.themes.open {
        return;
    }
    let ctx = ui.ctx().clone();
    let window = ctx.content_rect();
    let rect = Rect::from_min_max(Pos2::new(window.right() - MARGIN - WIDTH, window.top() + theme::TITLEBAR_HEIGHT), Pos2::new(window.right() - MARGIN, window.bottom() - MARGIN));
    let t = app.theme;
    let area = egui::Area::new(Id::unique("ork-themes")).order(Order::Foreground).fixed_pos(rect.min).constrain(false);
    area.show(&ctx, |ui| {
        ui.set_min_size(rect.size());
        // Nothing under the panel takes a press on it.
        ui.interact(rect, Id::unique("ork-themes-paper"), Sense::click());
        ui::shadow(ui, rect, ui::radius::DIALOG, &ui::elevation::raised(&t));
        draw::rounded(ui, rect, ui::radius::DIALOG, t.bg, Stroke::new(1.0, t.border_strong));
        if app.themes.draft.is_some() {
            editor(app, ui, rect);
        } else if app.themes.guide {
            guide(app, ui, rect);
        } else {
            browse(app, ui, rect);
        }
    });
    picker(app, ui, rect);
    if app.themes.deleting {
        delete(app, ui);
    }
}

/// A scrolled column inside the panel from `top` to `bottom`; `body` paints from the column's top and answers its height.
pub(crate) fn scrolled(ui: &mut egui::Ui, r: Rect, top: f32, bottom: f32, salt: &str, body: impl FnOnce(&mut egui::Ui, f32) -> f32) {
    let column = Rect::from_min_max(Pos2::new(r.left() + 1.0, top), Pos2::new(r.right() - 1.0, bottom));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(column).id_salt(salt));
    egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(&mut child, |ui| {
        let origin = ui.cursor().min;
        let h = body(ui, origin.y);
        ui.advance_cursor_after_rect(Rect::from_min_size(origin, Vec2::new(column.width(), h)));
    });
}

/// The head of the browse and guide pages: an optional back arrow, the title, the buttons at the right, the close cross.
fn head(app: &mut App, ui: &egui::Ui, r: Rect, title: &str, back: bool) -> bool {
    let t = app.theme;
    let x = app.texts;
    let mut left = r.left() + 16.0;
    let mut went_back = false;
    if back {
        let rect = Rect::from_min_size(Pos2::new(r.left() + 8.0, r.top() + 10.0), Vec2::splat(23.0));
        went_back = controls::icon_button(app, ui, rect, Face::Glyph("chevron-left", 13.0), false, x.get("themes.back"), Id::unique("ork-themes-back"));
        left = rect.right() + 4.0;
    } else {
        ui::glyph(app, ui, "palette", Pos2::new(left, r.top() + 15.0), 14.0, t.fg_muted);
        left += 22.0;
    }
    let (font, line) = type_::TITLE;
    draw::text(ui, left, r.top() + 12.0, line, title, font, t.fg, Align2::LEFT_TOP, Some(r.right() - 120.0 - left));
    let close = Rect::from_min_size(Pos2::new(r.right() - 9.0 - 23.0, r.top() + 10.0), Vec2::splat(23.0));
    if controls::icon_button(app, ui, close, Face::Icon("x", 13.0), false, x.get("themes.close"), Id::unique("ork-themes-close")) {
        app.themes.open = false;
    }
    if !back {
        let w = controls::button_width(ui, x.get("themes.guide"));
        let rect = Rect::from_min_size(Pos2::new(close.left() - 8.0 - w, r.top() + 10.0), Vec2::new(w, 23.0));
        if controls::button(app, ui, rect, x.get("themes.guide"), false, Id::unique("ork-themes-guide")) {
            app.themes.guide = true;
        }
    }
    went_back
}

/// The cards, the theme in use between the arrows, and what can be done with it.
fn browse(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let (t, x) = (app.theme, app.texts);
    head(app, ui, r, x.get("themes.center"), false);
    let (left, right) = (r.left() + 16.0, r.right() - 16.0);
    // Own (BUGS #142): the cards, or Tela: the look of the canvas and the connections in one place.
    let pages = Rect::from_min_size(Pos2::new(left, r.top() + 44.0), Vec2::new(right - left, 28.0));
    if let Some(i) = ui::tabs(app, ui, Id::unique("ork-themes-page"), pages, &[x.get("themes.tabThemes"), x.get("themes.tabScreen")], app.themes.screen as usize) {
        app.themes.screen = i == 1;
    }
    if app.themes.screen {
        return screen(app, ui, r, pages.bottom() + 8.0);
    }
    let at = in_use(app);
    let n = app.themes.list.len();
    let row = pages.bottom() + 8.0;
    let prev = Rect::from_min_size(Pos2::new(left - 4.0, row + 2.0), Vec2::splat(28.0));
    let next = Rect::from_min_size(Pos2::new(right - 24.0, row + 2.0), Vec2::splat(28.0));
    if controls::icon_button(app, ui, prev, Face::Glyph("chevron-left", 15.0), n == 0, x.get("themes.previous"), Id::unique("ork-themes-prev")) {
        cycle(app, -1);
    }
    if controls::icon_button(app, ui, next, Face::Glyph("chevron-right", 15.0), n == 0, x.get("themes.next"), Id::unique("ork-themes-next")) {
        cycle(app, 1);
    }
    let name = at.map_or(String::new(), |i| app.themes.list[i].label.clone());
    let (font, line) = type_::BODY_STRONG;
    draw::text(ui, r.center().x, row, line, &name, font, t.fg, Align2::CENTER_TOP, Some(right - left - 72.0));
    let place = at.map_or(String::new(), |i| format!("{} · ", x.call("themes.position", &[&(i + 1).to_string(), &n.to_string()])));
    let (font, small) = type_::SMALL;
    draw::text(ui, r.center().x, row + line, small, &format!("{place}{}", x.get("themes.cycleHint")), font, t.fg_muted, Align2::CENTER_TOP, Some(right - left - 72.0));
    let (top, footer) = (row + 42.0, r.bottom() - 50.0);
    ui.painter().hline(r.x_range(), top - 0.5, Stroke::new(1.0, t.border));
    ui.painter().hline(r.x_range(), footer + 0.5, Stroke::new(1.0, t.border));
    let mut picked = None;
    let dots = app.store.state.preferences["canvasBackground"] == "dots";
    scrolled(ui, r, top, footer, "ork-themes-cards", |ui, y0| {
        let w = (right - left - 12.0) / 2.0;
        for (i, e) in app.themes.list.iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(left + (i % 2) as f32 * (w + 12.0), y0 + 14.0 + (i / 2) as f32 * (CARD_H + 12.0)), Vec2::new(w, CARD_H));
            let response = ui.interact(cell.expand(4.0), Id::unique(("ork-themes-card", &e.key)), Sense::click());
            if Some(i) == at {
                draw::rounded(ui, controls::px(cell.expand(4.0)), 10.0, t.accent.gamma_multiply(0.15), Stroke::new(2.0, t.accent));
            } else if response.hovered() {
                draw::fill(ui, cell.expand(4.0), 10.0, t.bg_hover);
            }
            let picture = Rect::from_min_size(cell.min, Vec2::new(w, PICTURE_H));
            preview(ui, picture, &e.theme, &e.backdrop[0], dots);
            ui.painter().rect_stroke(picture, 6, Stroke::new(1.0, t.border), StrokeKind::Inside);
            let (font, line) = type_::LABEL_MEDIUM;
            draw::text(ui, cell.left() + 2.0, picture.bottom() + 5.0, line, &e.label, font, t.fg, Align2::LEFT_TOP, Some(w - 4.0));
            let (font, small) = type_::SMALL;
            draw::text(ui, cell.left() + 2.0, picture.bottom() + 5.0 + line, small, &e.source, font, t.fg_muted, Align2::LEFT_TOP, Some(w - 4.0));
            if response.clicked() {
                picked = Some(e.key.clone());
            }
        }
        14.0 + n.div_ceil(2) as f32 * (CARD_H + 12.0) + 4.0
    });
    if let Some(key) = picked {
        choose(app, &key);
    }
    // Novo tema starts from the theme in use; an own theme in use is also edited, exported or deleted.
    let own_id = at.and_then(|i| app.themes.list[i].key.strip_prefix("own:").map(str::to_owned));
    let mut x0 = left;
    let mut button = |app: &mut App, label: &str, kind: Kind| {
        let size = ui::button_size(ui, label, kind);
        let rect = Rect::from_min_size(Pos2::new(x0, footer + (50.0 - size.y) / 2.0), size);
        x0 += size.x + 8.0;
        ui::button(app, ui, Id::unique(("ork-themes-action", label)), rect, label, kind, true).clicked()
    };
    if button(app, x.get("themes.new"), Kind::Primary) {
        start(app, None);
    }
    if let Some(id) = own_id {
        if button(app, x.get("themes.edit"), Kind::Secondary) {
            start(app, Some(id.clone()));
        }
        if button(app, x.get("themes.export"), Kind::Secondary) {
            export_own(app, ui, &id);
        }
        if button(app, x.get("themes.delete"), Kind::Danger) {
            app.themes.deleting = true;
        }
    }
}

/// The height of the picture of a Tela tile; a tile is the picture and its name under it.
const PIC: f32 = 56.0;
const TILE: f32 = PIC + 24.0;

/// Own (owner request 2026-11-22, BUGS #142): Tela, what the canvas looks like and how a message moves along a connection,
/// chosen by looking, not by rows of a settings page: tiles with a picture each, as the backdrop picker's. The grid, the
/// backdrop (the picker's own tiles and look: none, the theme's, an animation, a picture or a video from the computer) and
/// the animation of a connection with its curve and time, each tile moving as it will. A press is stored and seen at once
/// behind the panel; what the person chooses here wins over the theme's.
fn screen(app: &mut App, ui: &mut egui::Ui, r: Rect, top: f32) {
    let (left, right) = (r.left() + 16.0, r.right() - 16.0);
    scrolled(ui, r, top, r.bottom() - 6.0, "ork-themes-screen", |ui, y0| {
        let x = app.texts;
        let mut y = heading(app, ui, left, y0 + 12.0, x.get("themes.screenGrid"));
        y = grids(app, ui, left, right, y) + 6.0;
        y = heading(app, ui, left, y, x.get("themes.screenBackdrop"));
        // The picker's tiles start 14 under the y they are given.
        y = y - 14.0 + crate::backdrop::picker::page(app, ui, left, right, y - 14.0, &crate::backdrop::Target::Canvas, true, false);
        y = heading(app, ui, left, y + 6.0, x.get("themes.screenLinks"));
        y = links(app, ui, left, right, y);
        y + 12.0 - y0
    });
}

fn heading(app: &App, ui: &egui::Ui, left: f32, y: f32, text: &str) -> f32 {
    let (font, line) = type_::SECTION;
    draw::text(ui, left, y, line, &text.to_uppercase(), font, app.theme.fg_muted, Align2::LEFT_TOP, None);
    y + line + 8.0
}

/// A tile at `cell`: `picture` paints its picture, the name under it, a ring when `chosen`. True when pressed.
fn tile(app: &App, ui: &egui::Ui, cell: Rect, label: &str, chosen: bool, key: impl std::hash::Hash + std::fmt::Debug, picture: impl FnOnce(&egui::Painter, Rect)) -> bool {
    let t = app.theme;
    let response = ui.interact(cell.expand(4.0), Id::unique(("ork-themes-tile", key)), Sense::click());
    if chosen {
        draw::rounded(ui, controls::px(cell.expand(4.0)), 10.0, t.accent.gamma_multiply(0.15), Stroke::new(2.0, t.accent));
    } else if response.hovered() {
        draw::fill(ui, cell.expand(4.0), 10.0, t.bg_hover);
    }
    let pic = Rect::from_min_size(cell.min, Vec2::new(cell.width(), PIC));
    picture(&ui.painter().with_clip_rect(pic.intersect(ui.clip_rect())), pic);
    ui.painter().rect_stroke(pic, 6, Stroke::new(1.0, t.border), StrokeKind::Inside);
    let (font, line) = type_::LABEL_MEDIUM;
    draw::text(ui, cell.left() + 2.0, pic.bottom() + 5.0, line, label, font, t.fg, Align2::LEFT_TOP, Some(cell.width() - 4.0));
    response.clicked()
}

/// `n` tiles in a row of `cols`, from `y`: the cell of tile `i`.
fn cell(left: f32, right: f32, y: f32, cols: usize, i: usize) -> Rect {
    let gap = 12.0;
    let w = (right - left - gap * (cols as f32 - 1.0)) / cols as f32;
    Rect::from_min_size(Pos2::new(left + (i % cols) as f32 * (w + gap), y + (i / cols) as f32 * (TILE + 10.0)), Vec2::new(w, TILE))
}

/// The canvas's grid, one tile for each style: the lines, the dots, the plain paper, the window showing through.
fn grids(app: &mut App, ui: &mut egui::Ui, left: f32, right: f32, y: f32) -> f32 {
    let (t, x) = (app.theme, app.texts);
    let now = app.store.state.preferences["canvasBackground"].as_str().unwrap_or("grid").to_owned();
    for (i, kind) in ["grid", "dots", "plain", "transparent"].into_iter().enumerate() {
        let label = x.get(&format!("settings.general.backgrounds.{kind}"));
        if tile(app, ui, cell(left, right, y, 2, i), label, now == kind, ("grid", kind), |p, r| grid_picture(p, r, kind, &t)) {
            let _ = app.store.set_preferences(json!({ "canvasBackground": kind }));
        }
    }
    y + 2.0 * (TILE + 10.0)
}

fn grid_picture(p: &egui::Painter, r: Rect, kind: &str, t: &Theme) {
    p.rect_filled(r, 6, if kind == "transparent" { t.background } else { t.canvas_bg });
    let first = Pos2::new(r.left() + 5.5, r.top() + 5.5);
    match kind {
        "grid" => {
            let line = Stroke::new(1.0, t.grid_line);
            for i in 0..(r.width() / 10.0) as i32 {
                p.vline(first.x + i as f32 * 10.0, r.y_range(), line);
            }
            for i in 0..(r.height() / 10.0) as i32 {
                p.hline(r.x_range(), first.y + i as f32 * 10.0, line);
            }
        }
        "dots" => draw::dots(p, r, first, 10.0, 1.0, draw::dot_ink(t.grid_line, t.canvas_bg)),
        // The window shows through: the checker that stands for it.
        "transparent" => {
            for (row, y) in (0..).zip((r.top() as i32..r.bottom().ceil() as i32).step_by(8)) {
                for (col, x) in (0..).zip((r.left() as i32..r.right().ceil() as i32).step_by(8)) {
                    if (row + col) % 2 == 0 {
                        p.rect_filled(Rect::from_min_size(Pos2::new(x as f32, y as f32), Vec2::splat(8.0)), 0, t.fg.gamma_multiply(0.06));
                    }
                }
            }
        }
        _ => {}
    }
}

/// How a message shows on a connection (canvas/flight.rs), one tile for each way: pulse, dot, glow, normal. Each is a
/// picture of two cards and the rope between them with the way running in it, over and over, as the app runs it. The
/// curve and the time come with the way (or with the theme): the person chooses the way and nothing else.
fn links(app: &mut App, ui: &mut egui::Ui, left: f32, right: f32, y: f32) -> f32 {
    use crate::canvas::flight::{self, Style};
    let (t, x) = (app.theme, app.texts);
    let now = flight::setting(&app.store.state.preferences, &app.themes.backdrop[2]);
    let clock = ui.input(|i| i.time) as f32 * 1000.0;
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    for (i, style) in Style::ALL.into_iter().enumerate() {
        let label = x.get(&format!("settings.general.linkAnimations.{}", style.id()));
        // The way as it runs here: with the curve and time the theme gives it, else its own.
        let anim = flight::setting(&json!({ "linkAnimation": style.id() }), &app.themes.backdrop[2]);
        if tile(app, ui, cell(left, right, y, 2, i), label, now.style == style, ("link", style.id()), |p, r| connection_picture(p, r, &t, anim, clock)) {
            let _ = app.store.set_preferences(json!({ "linkAnimation": style.id() }));
        }
    }
    y + 2.0 * (TILE + 10.0)
}

/// Two cards joined by a rope, a message running along it (when the way has one): `clock` ms, the trip taking `anim.ms`,
/// then a short rest before it leaves again. Normal shows the rope as the app draws it while it is in use.
fn connection_picture(p: &egui::Painter, r: Rect, t: &Theme, anim: crate::canvas::flight::Anim, clock: f32) {
    let card = |x: f32| Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(16.0, 20.0));
    let (a, b) = (card(r.left() + 16.0), card(r.right() - 16.0));
    p.rect_filled(r, 6, t.canvas_bg);
    let (from, to) = (a.right_center(), b.left_center());
    if anim.moves() {
        p.line_segment([from, to], Stroke::new(1.5, t.rope));
        crate::canvas::flight::paint(p, &[from, to], true, anim, (clock % (anim.ms + 600.0)) / anim.ms, t.link_active(), 0.8);
    } else {
        p.line_segment([from, to], Stroke::new(2.0, t.link_active()));
    }
    for c in [a, b] {
        p.rect_filled(c, 3, t.terminal_paper);
        p.rect_stroke(c, 3, Stroke::new(1.0, t.border_strong), StrokeKind::Inside);
    }
}

/// Opens the editor on own theme `id`, or on a new theme made from the one in use.
fn start(app: &mut App, id: Option<String>) {
    let at = in_use(app);
    let label = match (&id, at) {
        (Some(_), Some(i)) => app.themes.list[i].label.clone(),
        (None, Some(i)) => app.texts.call("themes.copyOf", &[&app.themes.list[i].label]),
        _ => app.texts.get("themes.own").to_owned(),
    };
    app.themes.draft = Some(Draft { id, label, theme: app.theme, backdrop: app.themes.backdrop.clone(), focus: true });
    app.themes.picking = None;
}

/// Salvar: the draft becomes (or replaces) an own theme file, then the theme in use.
fn finish(app: &mut App, ui: &egui::Ui) {
    let Some(d) = app.themes.draft.take() else { return };
    app.themes.picking = None;
    match save(&data(), d.id.as_deref(), &d.label, &d.theme, &d.backdrop) {
        Ok(id) => {
            refresh(app);
            choose(app, &format!("own:{id}"));
            let text = app.texts.call("themes.saved", &[d.label.trim()]);
            ui::toast(app, ui, &text);
        }
        Err(e) => {
            let text = app.texts.call("themes.failed", &[&e]);
            app.themes.draft = Some(d);
            ui::toast(app, ui, &text);
        }
    }
}

fn export_own(app: &mut App, ui: &egui::Ui, id: &str) {
    let x = app.texts;
    let Some((_, entry)) = own(&data()).into_iter().find(|(i, _)| i == id) else { return };
    let name = format!("{}-1.0.0.zip", manifest(&entry)["id"].as_str().unwrap_or_default());
    let options = json!({ "title": x.get("themes.exportTitle"), "defaultPath": name, "filters": [{ "name": "Orkestri", "extensions": ["zip"] }] });
    let Ok(Some(to)) = crate::desktop_host::os::save_dialog(&options) else { return };
    let text = match export(&entry, crate::settings::about::version(), Path::new(&to), &data()) {
        Ok(()) => x.call("themes.exported", &[&to]),
        Err(e) => x.call("themes.failed", &[&e]),
    };
    ui::toast(app, ui, &text);
}

fn delete(app: &mut App, ui: &egui::Ui) {
    let x = app.texts;
    let Some((id, label)) = in_use(app).and_then(|i| {
        let e = &app.themes.list[i];
        Some((e.key.strip_prefix("own:")?.to_owned(), e.label.clone()))
    }) else {
        app.themes.deleting = false;
        return;
    };
    let title = x.call("themes.deleteTitle", &[&label]);
    match ui::confirm(app, ui, Id::unique("ork-themes-delete"), &title, x.get("themes.deleteBody"), x.get("themes.delete"), x.get("themes.cancel")) {
        Some(true) => {
            app.themes.deleting = false;
            if let Err(e) = std::fs::remove_file(data().join(format!("{id}.json"))) {
                let text = x.call("themes.failed", &[&e.to_string()]);
                ui::toast(app, ui, &text);
            }
            let _ = app.store.set_preferences(json!({ "appTheme": null }));
            refresh(app);
        }
        Some(false) => app.themes.deleting = false,
        None => {}
    }
}

/// The editor: the name, the base, and every token by group; a press on one opens its colour picker.
fn editor(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let t = app.theme;
    let x = app.texts;
    let Some(d) = &app.themes.draft else { return };
    let title = if d.id.is_some() { x.get("themes.editTitle") } else { x.get("themes.newTitle") };
    let h = ui::Head { cancel: Some(x.get("themes.cancel")), title, save: Some(x.get("themes.save")), save_on: !d.label.trim().is_empty(), danger: false, small_cancel: true, lit: (false, false) };
    let (cancel, save) = ui::head(app, ui, Id::unique("ork-themes-head"), r, &h);
    if cancel {
        (app.themes.draft, app.themes.picking) = (None, None);
        return;
    }
    if save {
        return finish(app, ui);
    }
    let (left, right) = (r.left() + 16.0, r.right() - 24.0);
    let mut picked = None;
    scrolled(ui, r, r.top() + 44.0, r.bottom() - 6.0, "ork-themes-editor", |ui, y0| {
        let mut y = y0 + 14.0;
        let (font, line) = type_::LABEL;
        draw::text(ui, left, y, line, x.get("themes.name"), font, t.fg_muted, Align2::LEFT_TOP, None);
        y += line + 4.0;
        let d = app.themes.draft.as_mut().unwrap();
        let (focus, mut label) = (std::mem::take(&mut d.focus), std::mem::take(&mut d.label));
        ui::field(app, ui, Id::unique("ork-themes-name"), Rect::from_min_size(Pos2::new(left, y), Vec2::new(right - left, 28.0)), ui::radius::FIELD, 8.0, &mut label, type_::BODY.0, "", 60, focus);
        let d = app.themes.draft.as_mut().unwrap();
        d.label = label;
        y += 28.0 + 12.0;
        // The base: what the app treats as light or dark (shadows, the terminals that follow the app).
        let dark = d.theme.dark;
        let base = Rect::from_min_size(Pos2::new(left, y), Vec2::new(right - left, 28.0));
        if let Some(i) = ui::tabs(app, ui, Id::unique("ork-themes-base"), base, &[x.get("themes.light"), x.get("themes.dark")], dark as usize) {
            app.themes.draft.as_mut().unwrap().theme.dark = i == 1;
        }
        y += 28.0 + 12.0;
        // Own (BUGS #118): the canvas's backdrop of the theme, one of the templates (a file is named by hand: the guide).
        let (font, line) = type_::LABEL;
        draw::text(ui, left, y + (28.0 - line) / 2.0, line, x.get("themes.backdrop"), font, t.fg, Align2::LEFT_TOP, None);
        let now = app.themes.draft.as_ref().unwrap().backdrop[0]["template"].as_str().unwrap_or("none").to_owned();
        let options: Vec<(String, String)> = std::iter::once(("none".to_owned(), x.get("backdrop.none").to_owned()))
            .chain(ork_ext::BACKDROP_TEMPLATES.iter().map(|id| (id.to_string(), x.get(&format!("backdrop.templates.{id}")).to_owned()))).collect();
        let select = Rect::from_min_size(Pos2::new(right - 160.0, y), Vec2::new(160.0, 28.0));
        if let Out::Pick(v) = controls::select(app, ui, select, &now, &options, false, Id::unique("ork-themes-backdrop")) {
            app.themes.draft.as_mut().unwrap().backdrop[0] = if v == "none" { Value::Null } else { json!({ "template": v }) };
        }
        y += 28.0;
        let theme = app.themes.draft.as_ref().unwrap().theme;
        for (group, tokens) in GROUPS {
            y += 18.0;
            let (font, line) = type_::SECTION;
            draw::text(ui, left, y, line, &x.get(&format!("themes.group.{group}")).to_uppercase(), font, t.fg_muted, Align2::LEFT_TOP, None);
            y += line + 4.0;
            for name in tokens {
                let row = Rect::from_min_size(Pos2::new(left - 6.0, y), Vec2::new(right - left + 12.0, 26.0));
                let response = ui.interact(row, Id::unique(("ork-themes-token", *name)), Sense::click()).on_hover_text(*name);
                if response.hovered() || app.themes.picking.is_some_and(|(p, _)| p == *name) {
                    draw::fill(ui, row, ui::radius::FIELD, t.bg_hover);
                }
                let c = theme.token(name).unwrap_or_default();
                let swatch = Rect::from_min_size(Pos2::new(left, y + 4.0), Vec2::splat(18.0));
                draw::rounded(ui, swatch, 4.0, c, Stroke::new(1.0, t.border_strong));
                let (font, line) = type_::LABEL;
                draw::text(ui, left + 28.0, y + (26.0 - line) / 2.0, line, x.get(&format!("themes.token.{name}")), font, t.fg, Align2::LEFT_TOP, Some(right - left - 120.0));
                let (font, line) = type_::MONO;
                draw::text(ui, right, y + (26.0 - line) / 2.0, line, &theme::to_hex(c), font, t.fg_muted, Align2::RIGHT_TOP, None);
                if response.clicked() {
                    picked = Some((*name, y));
                }
                y += 26.0;
            }
        }
        y + 16.0 - y0
    });
    if let Some((name, top)) = picked {
        app.themes.picking = if app.themes.picking.is_some_and(|(p, _)| p == name) { None } else { Some((name, top)) };
    }
}

/// The colour picker of the token being edited, at the left of the panel beside its row; the app follows it.
fn picker(app: &mut App, ui: &egui::Ui, panel: Rect) {
    let Some((name, top)) = app.themes.picking else { return };
    let Some(d) = app.themes.draft.as_mut() else {
        app.themes.picking = None;
        return;
    };
    let mut c = d.theme.token(name).unwrap_or_default();
    let alpha = if name == "glass_rgb" { egui::color_picker::Alpha::Opaque } else { egui::color_picker::Alpha::OnlyBlend };
    let area = egui::Area::new(Id::unique("ork-themes-picker")).order(Order::Foreground).pivot(Align2::RIGHT_TOP).fixed_pos(Pos2::new(panel.left() - 8.0, top)).constrain(true);
    let (dark, fg) = (d.theme.dark, d.theme.fg);
    let shown = area.show(ui.ctx(), |ui| {
        // egui's own picker, in the light or dark look of the theme (keeping the app's text weight).
        let keep = ui.visuals().text_options;
        *ui.visuals_mut() = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        ui.visuals_mut().text_options = keep;
        ui.visuals_mut().override_text_color = Some(fg);
        egui::Frame::popup(ui.style()).show(ui, |ui| egui::color_picker::color_picker_color32(ui, &mut c, alpha)).inner
    });
    if shown.inner {
        d.theme.set_token(name, c);
    }
    let outside = |p: Pos2| !shown.response.rect.contains(p) && !panel.contains(p);
    if ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(outside)) {
        app.themes.picking = None;
    }
}

/// docs/themes.md inside the panel: headings, paragraphs, tables and code, plain.
fn guide(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let (t, title) = (app.theme, app.texts.get("themes.guideTitle"));
    if head(app, ui, r, title, true) {
        app.themes.guide = false;
    }
    let (left, width) = (r.left() + 16.0, r.width() - 40.0);
    ui.painter().hline(r.x_range(), r.top() + 43.5, Stroke::new(1.0, t.border));
    scrolled(ui, r, r.top() + 44.0, r.bottom() - 6.0, "ork-themes-guide", |ui, y0| {
        // Blocks: (text, style, space above); a line that starts no block of its own goes on with the paragraph above.
        let mut blocks: Vec<(String, (draw::Font, f32), Color32, f32)> = vec![];
        let (mut code, mut gap) = (false, 0.0);
        for raw in GUIDE.lines() {
            let item = raw.starts_with("- ") || raw.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if raw.starts_with("```") {
                (code, gap) = (!code, 4.0);
            } else if code {
                blocks.push((raw.to_owned(), type_::MONO, t.fg_muted, std::mem::take(&mut gap)));
            } else if let Some(h) = raw.strip_prefix("# ") {
                blocks.push((h.to_owned(), type_::TITLE, t.fg, std::mem::take(&mut gap)));
            } else if let Some(h) = raw.strip_prefix("## ").or(raw.strip_prefix("### ")) {
                blocks.push((h.to_owned(), type_::BODY_STRONG, t.fg, std::mem::take(&mut gap) + 8.0));
            } else if raw.starts_with('|') {
                if !raw.contains("---") {
                    let cells: Vec<&str> = raw.trim_matches('|').split('|').map(str::trim).collect();
                    blocks.push((cells.join("  ·  ").replace('`', ""), type_::SMALL, t.fg, std::mem::take(&mut gap)));
                }
            } else if raw.trim().is_empty() {
                gap = 8.0;
            } else if let Some(last) = blocks.last_mut().filter(|b| !item && gap == 0.0 && b.1.1 == type_::LABEL.1) {
                // (A paragraph is the only block in LABEL's line height.)
                last.0 += &format!(" {}", raw.trim().replace('`', ""));
            } else {
                blocks.push((raw.trim().replace('`', ""), type_::LABEL, t.fg, std::mem::take(&mut gap)));
            }
        }
        let mut y = y0 + 12.0;
        for (text, (font, line), ink, above) in blocks {
            y += above + ui::lines(ui, left, y + above, width, line, &text, font, ink);
        }
        y + 12.0 - y0
    });
}

/// A picture of the app in theme `t`: the sidebar and its rows, the canvas and its grid (over the template of its
/// backdrop), a terminal and a note joined by a rope, a button in the accent, a glass pill.
fn preview(ui: &egui::Ui, r: Rect, t: &Theme, backdrop: &Value, dots: bool) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let corners = |w: u8, e: u8| egui::CornerRadius { nw: w, sw: w, ne: e, se: e };
    let side = Rect::from_min_max(r.min, Pos2::new(r.left() + (r.width() * 0.3).round(), r.bottom()));
    let canvas = Rect::from_min_max(Pos2::new(side.right(), r.top()), r.max);
    p.rect_filled(r, 6, t.background);
    p.rect_filled(canvas, corners(0, 6), t.canvas_bg);
    if let Some(id) = backdrop["template"].as_str() {
        crate::backdrop::picker::miniature(&p.with_clip_rect(canvas.intersect(p.clip_rect())), canvas, id, 12.0, &crate::backdrop::templates::Ink::of(t.accent, t.fg));
        p.rect_filled(canvas, corners(0, 6), t.canvas_bg.gamma_multiply(backdrop["dim"].as_f64().map_or(crate::backdrop::CANVAS_DIM, |d| d as f32)));
    }
    let grid = Stroke::new(1.0, t.grid_line);
    if dots {
        // Own (BUGS #135): the canvas's dots style.
        draw::dots(&p, canvas, Pos2::new(canvas.left() + 8.5, canvas.top() + 8.5), 12.0, 1.0, draw::dot_ink(t.grid_line, t.canvas_bg));
    } else {
        for i in 0..((canvas.width() / 12.0) as i32) {
            p.vline(canvas.left() + 8.5 + i as f32 * 12.0, canvas.y_range(), grid);
        }
        for i in 0..((canvas.height() / 12.0) as i32) {
            p.hline(canvas.x_range(), canvas.top() + 8.5 + i as f32 * 12.0, grid);
        }
    }
    p.rect_filled(side, corners(6, 0), t.sidebar_bg);
    p.vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0, t.sidebar_border));
    let bar = |x: f32, y: f32, w: f32, c: Color32| p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 3.0)), 1.5, c);
    for i in 0..5 {
        let y = r.top() + 12.0 + i as f32 * 13.0;
        if i == 1 {
            p.rect_filled(Rect::from_min_size(Pos2::new(side.left() + 4.0, y - 4.0), Vec2::new(side.width() - 8.0, 11.0)), 3, t.sidebar_active);
        }
        bar(side.left() + 8.0, y, side.width() * if i == 0 { 0.3 } else { 0.5 + 0.08 * (i % 2) as f32 }, if i == 0 { t.fg_subtle } else { t.sidebar_fg });
    }
    let term = Rect::from_min_size(Pos2::new(canvas.left() + 9.0, canvas.top() + 12.0), Vec2::new((canvas.width() * 0.46).round(), 42.0));
    let note = Rect::from_min_size(Pos2::new(canvas.right() - 9.0 - (canvas.width() * 0.3).round(), canvas.top() + 38.0), Vec2::new((canvas.width() * 0.3).round(), 30.0));
    p.line_segment([term.right_center(), note.left_center()], Stroke::new(1.5, t.rope));
    p.rect_filled(term, 4, t.terminal_paper);
    p.rect_stroke(term, 4, Stroke::new(1.0, t.border), StrokeKind::Inside);
    bar(term.left() + 5.0, term.top() + 4.5, term.width() * 0.4, t.fg_muted);
    p.hline(term.x_range(), term.top() + 11.5, Stroke::new(1.0, t.border));
    bar(term.left() + 5.0, term.top() + 17.0, term.width() * 0.7, t.fg);
    bar(term.left() + 5.0, term.top() + 24.0, term.width() * 0.5, t.success);
    bar(term.left() + 5.0, term.top() + 31.0, term.width() * 0.3, t.fg);
    p.rect_filled(note, 3, t.note_paper);
    for i in 0..3 {
        bar(note.left() + 4.0, note.top() + 6.0 + i as f32 * 7.0, note.width() * [0.7, 0.55, 0.4][i], t.note_ink);
    }
    let accent = Rect::from_min_size(Pos2::new(canvas.left() + 9.0, canvas.bottom() - 17.0), Vec2::new(30.0, 10.0));
    p.rect_filled(accent, 5, t.accent);
    let [gr, gg, gb] = t.glass_rgb;
    let glass = Rect::from_min_size(Pos2::new(canvas.right() - 9.0 - 34.0, canvas.bottom() - 18.0), Vec2::new(34.0, 12.0));
    p.rect_filled(glass, 6, Color32::from_rgb(gr, gg, gb));
    p.rect_stroke(glass, 6, Stroke::new(1.0, t.border), StrokeKind::Outside);
    for i in 0..3 {
        p.circle_filled(Pos2::new(glass.left() + 9.0 + i as f32 * 8.0, glass.center().y), 2.0, t.icon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ork-themes-{name}-{}", ork_ext::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_editor_groups_every_token_once() {
        let mut all: Vec<&str> = GROUPS.iter().flat_map(|(_, tokens)| tokens.iter().copied()).collect();
        all.sort();
        let mut known = ork_ext::THEME_TOKENS.to_vec();
        known.sort();
        assert_eq!(all, known);
    }

    #[test]
    fn tokens_are_read_set_and_written_back() {
        for name in ork_ext::THEME_TOKENS {
            let mut t = theme::LIGHT;
            assert!(t.set_token(name, Color32::from_rgb(1, 2, 3)), "{name}");
            assert_eq!(t.token(name), Some(Color32::from_rgb(1, 2, 3)), "{name}");
        }
        assert!(!theme::LIGHT.clone().set_token("font", Color32::RED) && theme::LIGHT.token("font").is_none());
        // Written as hex and read back: the same theme (see-through colours within a level of rounding).
        for t in [theme::LIGHT, theme::DARK, theme::ORKESTRI] {
            let back = Theme::from_entry(&json!({ "base": if t.dark { "dark" } else { "light" }, "colors": t.colors() }));
            assert_eq!(back.dark, t.dark);
            for name in ork_ext::THEME_TOKENS {
                let (a, b) = (t.token(name).unwrap().to_srgba_unmultiplied(), back.token(name).unwrap().to_srgba_unmultiplied());
                assert!((0..4).all(|i| a[i].abs_diff(b[i]) <= 1), "{name}: {a:?} {b:?}");
            }
        }
        assert_eq!(t_hex("#0a84ff"), "#0a84ff");
        assert_eq!(t_hex("#ffffff0f"), "#ffffff0f");
        // A manifest's entry: its base, its tokens over it, an unknown token skipped.
        let sepia = Theme::from_entry(&json!({ "base": "light", "colors": { "background": "#f4ecd8", "glass_rgb": "#102030", "font": "#fff" } }));
        assert_eq!((sepia.background, sepia.glass_rgb, sepia.fg, sepia.dark), (Color32::from_rgb(0xf4, 0xec, 0xd8), [0x10, 0x20, 0x30], theme::LIGHT.fg, false));
    }

    // Own (BUGS #107): a link in use is in the theme's accent (a selected card's mark) unless the theme sets
    // link_active; written back only when set, so a theme saved without it keeps following its accent.
    #[test]
    fn a_link_in_use_follows_the_accent_unless_the_theme_sets_it() {
        assert_eq!((theme::DARK.link_active(), theme::LIGHT.link_active()), (theme::DARK.accent, theme::LIGHT.accent));
        let teal = Theme::from_entry(&json!({ "base": "dark", "colors": { "accent": "#2bb3a3" } }));
        assert_eq!(teal.link_active(), Color32::from_rgb(0x2b, 0xb3, 0xa3));
        assert!(teal.colors()["link_active"].is_null());
        let gold = Theme::from_entry(&json!({ "base": "dark", "colors": { "accent": "#2bb3a3", "link_active": "#ffbe41" } }));
        assert_eq!((gold.link_active(), gold.accent), (Color32::from_rgb(0xff, 0xbe, 0x41), teal.accent));
        assert_eq!(gold.colors()["link_active"], "#ffbe41");
    }

    fn t_hex(text: &str) -> String {
        theme::to_hex(draw::css_color(text).unwrap())
    }

    #[test]
    fn a_name_becomes_an_id() {
        assert_eq!(slug("Mar à Noite!"), "mar-a-noite");
        assert_eq!(slug("  Sépia  Ção "), "sepia-cao");
        assert_eq!(slug("***"), "tema");
        assert!(slug(&"a".repeat(80)).len() <= 36);
    }

    #[test]
    fn own_themes_are_saved_listed_edited_and_deleted() {
        let dir = temp("own");
        let mut t = theme::DARK;
        t.accent = Color32::from_rgb(0x2b, 0xb3, 0xa3);
        let id = save(&dir, None, " Mar à noite ", &t, &Default::default()).unwrap();
        assert_eq!(id, "mar-a-noite");
        // The same name again: a new file, never over the first.
        assert_eq!(save(&dir, None, "Mar à noite", &theme::LIGHT, &Default::default()).unwrap(), "mar-a-noite-2");
        let listed = own(&dir);
        assert_eq!(listed.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["mar-a-noite", "mar-a-noite-2"]);
        let (_, entry) = &listed[0];
        assert_eq!((entry["id"].as_str(), entry["label"].as_str(), entry["base"].as_str()), (Some("mar-a-noite"), Some("Mar à noite"), Some("dark")));
        assert_eq!(entry["colors"]["accent"], "#2bb3a3");
        // Every token but link_active and accent_text, which follow the accent while the theme does not set them.
        assert_eq!(entry["colors"].as_object().unwrap().len(), ork_ext::THEME_TOKENS.len() - 2);
        assert!(entry["colors"]["link_active"].is_null());
        assert_eq!(Theme::from_entry(entry).accent, t.accent);
        // Edited: the same file, a new name and colour.
        t.accent = Color32::from_rgb(1, 2, 3);
        assert_eq!(save(&dir, Some("mar-a-noite"), "Mar", &t, &Default::default()).unwrap(), "mar-a-noite");
        let listed = own(&dir);
        assert_eq!(listed.len(), 2);
        let edited = listed.iter().find(|(id, _)| id == "mar-a-noite").unwrap();
        assert_eq!((edited.1["label"].as_str(), edited.1["colors"]["accent"].as_str()), (Some("Mar"), Some("#010203")));
        std::fs::remove_file(dir.join("mar-a-noite.json")).unwrap();
        assert_eq!(own(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_own_theme_exports_as_a_package_the_store_installs() {
        let dir = temp("export");
        let mut t = theme::LIGHT;
        t.note_paper = Color32::from_rgb(0xee, 0xdd, 0xcc);
        let id = save(&dir, None, "Papel", &t, &[json!({ "template": "stars" }), Value::Null, json!({ "style": "glow", "ms": 1800 })]).unwrap();
        let (_, entry) = own(&dir).remove(0);
        let m = manifest(&entry);
        assert_eq!((m["id"].as_str(), m["kinds"][0].as_str(), &m["agents"]), (Some("local.papel"), Some("contributions"), &json!(false)));
        let zip = dir.join("papel.zip");
        export(&entry, "0.1.2", &zip, &dir).unwrap();
        // No work folder left behind; the package stages as the store installs it, and gives back the same theme.
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".export-")));
        let staged = ork_ext::stage(&dir, &zip, "0.1.2").unwrap();
        let th = &staged.manifest["contributes"]["themes"][0];
        assert_eq!(th["id"].as_str(), Some(id.as_str()));
        assert_eq!(Theme::from_entry(th), Theme::from_entry(&entry));
        // BUGS #118: its backdrop goes with it (a template: no file to carry).
        assert_eq!((th["backdrop"].clone(), th.get("terminalBackdrop")), (json!({ "template": "stars" }), None));
        // Own (BUGS #144): so does how its connections move.
        assert_eq!(backdrops(th, &dir)[2], json!({ "style": "glow", "ms": 1800 }));
        assert_eq!(backdrops(th, &dir)[0], json!({ "template": "stars" }));
        assert_eq!(backdrops(&json!({ "terminalBackdrop": { "file": "media/a.gif" } }), &dir)[1]["file"], dir.join("media/a.gif").to_string_lossy().as_ref());
        assert!(staged.dir.join("README.md").is_file());
        drop(staged);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
