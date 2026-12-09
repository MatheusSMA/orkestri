// Own (owner request 2026-11-20, BUGS #118): the backdrop picker, a panel at the right of the window as the theme
// center is, so the canvas or the terminal stays in view and changes at each press. Its head chooses the place (this
// workspace or terminal, or the default of all); its tiles: none, the next place's ("Padrão", or the theme's for a
// default), every template live, and a file of the computer (the system's box; the file is used where it is, never
// copied). Under them, the look of the chosen one: fit, dim, blur (still pictures), grid (canvas).
use super::{Source, Spec, Target, media::Fit, templates};
use crate::settings::controls::{self, Ctl, Face, Flow, Out, Step, row, section};
use crate::ui::{self, type_};
use crate::{App, draw};
use eframe::egui::{self, Align2, Id, Key, Modifiers, Order, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, emath::TSTransform};
use serde_json::{Value, json};
use std::sync::mpsc::channel;

const WIDTH: f32 = 360.0;
const MARGIN: f32 = 12.0;
const PICTURE_H: f32 = 88.0;
const CELL_H: f32 = PICTURE_H + 24.0;
/// What the file box offers first (any file can still be picked: the system's own "all files").
pub const FILES: [&str; 12] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "mp4", "m4v", "mov", "wmv", "avi", "mkv"];

pub struct Picker {
    /// This workspace or terminal (None when the settings opened it), and the default of its kind.
    own: Option<Target>,
    default: Target,
    on_default: bool,
}

impl Picker {
    fn target(&self) -> &Target {
        match &self.own {
            Some(own) if !self.on_default => own,
            _ => &self.default,
        }
    }
}

/// Opens the picker on `own` (or only on the default), showing the default first when `on_default`.
pub fn open(app: &mut App, own: Option<Target>, default: Target, on_default: bool) {
    app.settings = None;
    crate::themes::close(app);
    app.backdrops.picker = Some(Picker { own, default, on_default });
}

/// The menus' "Fundo…" rows: a terminal card's (`{ node }`) or the canvas's.
pub fn from_menu(app: &mut App, ws: &str, detail: &Value) {
    match detail["node"].as_str() {
        Some(node) => open(app, Some(Target::Terminal(ws.into(), node.into())), Target::Terminals, false),
        None => open(app, Some(Target::Workspace(ws.into())), Target::Canvas, false),
    }
}

/// Template `id` as a miniature in `rect`: drawn at twice the size and scaled down, so it looks as it does full size.
pub fn miniature(painter: &Painter, rect: Rect, id: &str, t: f64, ink: &templates::Ink) {
    let virtual_rect = Rect::from_min_size(Pos2::ZERO, rect.size() * 2.0);
    for mut shape in templates::shapes(id, virtual_rect, t, ink).unwrap_or_default() {
        shape.transform(TSTransform::new(rect.min.to_vec2(), 0.5));
        painter.add(shape);
    }
}

#[derive(Clone, PartialEq)]
enum Tile {
    None,
    Follow,
    Template(&'static str),
    File,
}

pub(super) fn show(app: &mut App, ui: &mut egui::Ui) {
    if app.backdrops.picker.is_none() {
        return;
    }
    if !ui.ctx().memory(|m| m.focused().is_some() || m.top_modal_layer().is_some()) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        app.backdrops.picker = None;
        return;
    }
    let ctx = ui.ctx().clone();
    let window = ctx.content_rect();
    let rect = Rect::from_min_max(Pos2::new(window.right() - MARGIN - WIDTH, window.top() + crate::theme::TITLEBAR_HEIGHT), Pos2::new(window.right() - MARGIN, window.bottom() - MARGIN));
    let t = app.theme;
    egui::Area::new(Id::unique("ork-backdrop-picker")).order(Order::Foreground).fixed_pos(rect.min).constrain(false).show(&ctx, |ui| {
        ui.set_min_size(rect.size());
        // Nothing under the panel takes a press on it.
        ui.interact(rect, Id::unique("ork-backdrop-paper"), Sense::click());
        ui::shadow(ui, rect, ui::radius::DIALOG, &ui::elevation::raised(&t));
        draw::rounded(ui, rect, ui::radius::DIALOG, t.bg, Stroke::new(1.0, t.border_strong));
        body(app, ui, rect);
    });
}

/// A backdrop of nothing chosen yet: the place's own look.
fn fresh(target: &Target) -> Spec {
    Spec { source: Source::Template("drift"), fit: Fit::Cover, dim: target.dim(), blur: 0.0, grid: true }
}

fn body(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let (t, x) = (app.theme, app.texts);
    let Some(p) = app.backdrops.picker.as_ref() else { return };
    let target = p.target().clone();
    let (own, on_default) = (p.own.clone(), p.on_default);
    ui::glyph(app, ui, "image", Pos2::new(r.left() + 16.0, r.top() + 15.0), 14.0, t.fg_muted);
    let (font, line) = type_::TITLE;
    let title = x.get(if target.canvas() { "backdrop.canvasTitle" } else { "backdrop.terminalTitle" });
    draw::text(ui, r.left() + 38.0, r.top() + 12.0, line, title, font, t.fg, Align2::LEFT_TOP, Some(r.width() - 90.0));
    let close = Rect::from_min_size(Pos2::new(r.right() - 9.0 - 23.0, r.top() + 10.0), Vec2::splat(23.0));
    if controls::icon_button(app, ui, close, Face::Icon("x", 13.0), false, x.get("themes.close"), Id::unique("ork-backdrop-close")) {
        app.backdrops.picker = None;
        return;
    }
    let mut top = r.top() + 44.0;
    if let Some(own) = &own {
        let labels = if own.canvas() { [x.get("backdrop.thisWorkspace"), x.get("backdrop.allWorkspaces")] } else { [x.get("backdrop.thisTerminal"), x.get("backdrop.allTerminals")] };
        let tabs = Rect::from_min_size(Pos2::new(r.left() + 16.0, top), Vec2::new(r.width() - 32.0, 28.0));
        if let Some(i) = ui::tabs(app, ui, Id::unique("ork-backdrop-scope"), tabs, &labels, on_default as usize) {
            app.backdrops.picker.as_mut().unwrap().on_default = i == 1;
        }
        top += 28.0 + 12.0;
    }
    ui.painter().hline(r.x_range(), top - 0.5, Stroke::new(1.0, t.border));
    let default = own.is_none() || on_default;
    let (left, right) = (r.left() + 16.0, r.right() - 16.0);
    crate::themes::scrolled(ui, r, top, r.bottom() - 6.0, "ork-backdrop-list", |ui, y0| page(app, ui, left, right, y0, &target, default, true));
}

/// Own (owner request 2026-11-22, BUGS #142): the tiles of a place's backdrop (none, the next place's, every template
/// live, a file of the computer) and under them the look of the chosen one, from `y0` in the column `left..right`. A press
/// is stored at once. Answers the height used. `default`: the place is a default, so the next one is the theme's;
/// `foot`: the quality of every backdrop under the look (the picker's own foot).
pub fn page(app: &mut App, ui: &mut egui::Ui, left: f32, right: f32, y0: f32, target: &Target, default: bool, foot: bool) -> f32 {
    let (t, x) = (app.theme, app.texts);
    let stored = target.own(app);
    let spec = Spec::parse(&stored, target.dim());
    let chosen = match (&stored, &spec) {
        (Value::Null, _) => Tile::Follow,
        (_, Some(Spec { source: Source::Template(id), .. })) => Tile::Template(id),
        (_, Some(_)) => Tile::File,
        _ => Tile::None,
    };
    let mut tiles = vec![(Tile::None, x.get("backdrop.none").to_owned()), (Tile::Follow, x.get(if default { "backdrop.fromTheme" } else { "backdrop.inherit" }).to_owned())];
    tiles.extend(ork_ext::BACKDROP_TEMPLATES.iter().map(|id| (Tile::Template(id), x.get(&format!("backdrop.templates.{id}")).to_owned())));
    let file_name = match &spec {
        Some(Spec { source: Source::File(path), .. }) => path.file_name().map(|n| n.to_string_lossy().into_owned()),
        _ => None,
    };
    tiles.push((Tile::File, file_name.unwrap_or_else(|| x.get("backdrop.file").to_owned())));
    let mut pressed = None;
    let w = (right - left - 12.0) / 2.0;
    let paper = if target.canvas() { t.canvas_bg } else { t.terminal_paper };
    let ink = templates::Ink::of(t.accent, t.fg);
    let ctx = ui.ctx().clone();
    for (i, (tile, label)) in tiles.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(left + (i % 2) as f32 * (w + 12.0), y0 + 14.0 + (i / 2) as f32 * (CELL_H + 10.0)), Vec2::new(w, CELL_H));
        let response = ui.interact(cell.expand(4.0), Id::unique(("ork-backdrop-tile", i)), Sense::click());
        if *tile == chosen {
            draw::rounded(ui, controls::px(cell.expand(4.0)), 10.0, t.accent.gamma_multiply(0.15), Stroke::new(2.0, t.accent));
        } else if response.hovered() {
            draw::fill(ui, cell.expand(4.0), 10.0, t.bg_hover);
        }
        let picture = Rect::from_min_size(cell.min, Vec2::new(w, PICTURE_H));
        let painter = ui.painter().with_clip_rect(picture.intersect(ui.clip_rect()));
        painter.rect_filled(picture, 6, paper);
        let dim = spec.as_ref().map_or(target.dim(), |s| s.dim) * 0.6;
        match tile {
            // Own (BUGS #134): smoke and fog are textures: drawn as they are on the canvas.
            Tile::Template(id) if super::smoke::TEXTURED.contains(id) => super::draw(app, &ctx, &painter, picture, &Spec { source: Source::Template(id), ..fresh(target) }),
            Tile::Template(id) => {
                miniature(&painter, picture, id, app.backdrops.clock, &ink);
                if app.backdrops.playing && templates::moves(id) {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(1.0 / app.backdrops.quality.template_fps));
                }
            }
            Tile::File if chosen == Tile::File => super::draw(app, &ctx, &painter, picture, &Spec { fit: Fit::Cover, ..spec.clone().unwrap() }),
            Tile::File => ui::glyph(app, ui, "image-plus", picture.center() - Vec2::splat(9.0), 18.0, t.fg_muted),
            Tile::Follow => ui::glyph(app, ui, "rotate-ccw", picture.center() - Vec2::splat(8.0), 16.0, t.fg_subtle),
            Tile::None => {}
        }
        if matches!(tile, Tile::Template(_) | Tile::File) {
            painter.rect_filled(picture, 6, paper.gamma_multiply(dim));
        }
        ui.painter().rect_stroke(picture, 6, Stroke::new(1.0, t.border), StrokeKind::Inside);
        let (font, line) = type_::LABEL_MEDIUM;
        draw::text(ui, cell.left() + 2.0, picture.bottom() + 5.0, line, label, font, t.fg, Align2::LEFT_TOP, Some(w - 4.0));
        if response.clicked() {
            pressed = Some(tile.clone());
        }
    }
    let mut f = Flow::new(left, right, y0 + 14.0 + tiles.len().div_ceil(2) as f32 * (CELL_H + 10.0) + 8.0);
    if let Some(spec) = &spec {
        look(app, ui, &mut f, target, spec);
        f.end();
    }
    // The quality of every backdrop (Settings › Geral › Tela too).
    if foot {
        quality(app, ui, &mut f);
    }
    match pressed {
        Some(Tile::None) => target.set(app, json!(false)),
        Some(Tile::Follow) => target.set(app, Value::Null),
        Some(Tile::Template(id)) => {
            let mut s = spec.unwrap_or_else(|| fresh(target));
            s.source = Source::Template(id);
            target.set(app, s.json());
        }
        Some(Tile::File) => choose_file(app, target.clone()),
        None => {}
    }
    f.y + 12.0 - y0
}

/// The system's box, on a thread (the window does not wait for it): the file chosen becomes `target`'s backdrop (`poll`).
/// Also the terminal box's "Foto…" (BUGS #536).
pub fn choose_file(app: &mut App, target: Target) {
    let x = app.texts;
    let (tx, rx) = channel();
    let options = json!({ "title": x.get("backdrop.fileTitle"), "properties": ["openFile"],
        "filters": [{ "name": x.get("backdrop.fileFilter"), "extensions": FILES }, { "name": x.get("backdrop.allFiles"), "extensions": ["*"] }] });
    std::thread::spawn(move || drop(tx.send(crate::desktop_host::os::open_dialog(&options).unwrap_or_default())));
    app.backdrops.choosing = Some((target, rx));
}

/// The file the system's box answered becomes the backdrop of the place it was asked for, with the look it had. Each
/// frame (backdrop::frame), so the picker and the theme center's Tela share the box.
pub(super) fn poll(app: &mut App, ctx: &egui::Context) {
    let Some((target, rx)) = app.backdrops.choosing.as_ref() else { return };
    match rx.try_recv() {
        Ok(paths) => {
            let target = target.clone();
            app.backdrops.choosing = None;
            if let Some(path) = paths.into_iter().next() {
                let mut spec = Spec::parse(&target.own(app), target.dim()).unwrap_or_else(|| fresh(&target));
                spec.source = Source::File(path.into());
                target.set(app, spec.json());
            }
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        Err(std::sync::mpsc::TryRecvError::Disconnected) => app.backdrops.choosing = None,
    }
}

/// The look of the chosen backdrop: its file (and why it cannot be shown), fit, dim, blur, grid. Each change is stored.
/// Econômico or Normal (preference `backdropQuality`), for every backdrop.
pub fn quality(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let x = app.texts;
    let value = if app.store.state.preferences["backdropQuality"] == "normal" { "normal" } else { "economy" };
    let options: Vec<(String, String)> = ["economy", "normal"].iter().map(|k| (k.to_string(), x.get(&format!("backdrop.qualities.{k}")).to_owned())).collect();
    if let Some(Out::Pick(v)) = row(app, ui, f, x.get("backdrop.quality"), Some(x.get("backdrop.qualityHint")), false, vec![Ctl::Select { value, options, disabled: false }]).pop() {
        let _ = app.store.set_preferences(json!({ "backdropQuality": v }));
    }
}

fn look(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, target: &Target, spec: &Spec) {
    let x = app.texts;
    section(app, ui, f, Some(x.get("backdrop.look")));
    let mut next = spec.clone();
    if let Source::File(path) = &spec.source {
        let failed = super::failure(app, path);
        let text = failed.as_ref().map_or_else(|| path.to_string_lossy().into_owned(), |e| format!("{} {e}", x.get("backdrop.failed")));
        controls::note(app, ui, f, &text, failed.is_some(), false);
        let fits: Vec<(String, String)> = ["cover", "contain", "stretch"].iter().map(|k| (k.to_string(), x.get(&format!("backdrop.fits.{k}")).to_owned())).collect();
        let value = match spec.fit { Fit::Cover => "cover", Fit::Contain => "contain", Fit::Stretch => "stretch" };
        if let Some(Out::Pick(v)) = row(app, ui, f, x.get("backdrop.fit"), None, false, vec![Ctl::Select { value, options: fits, disabled: false }]).pop() {
            next.fit = match v.as_str() { "contain" => Fit::Contain, "stretch" => Fit::Stretch, _ => Fit::Cover };
        }
    }
    if let Some(Out::Set(v)) = row(app, ui, f, x.get("backdrop.dim"), Some(x.get("backdrop.dimHint")), false, vec![Ctl::Stepper(Step::new((spec.dim * 100.0).round() as f64, "%").limits(10.0, 0.0, 95.0))]).pop() {
        next.dim = v as f32 / 100.0;
    }
    if spec.still() && let Some(Out::Set(v)) = row(app, ui, f, x.get("backdrop.blur"), None, false, vec![Ctl::Stepper(Step::new(spec.blur as f64, "px").limits(2.0, 0.0, 40.0))]).pop() {
        next.blur = v as f32;
    }
    if target.canvas() && let Some(Out::Toggle(on)) = row(app, ui, f, x.get("backdrop.grid"), None, false, vec![Ctl::Switch { on: spec.grid, disabled: false }]).pop() {
        next.grid = on;
    }
    if next != *spec {
        target.set(app, next.json());
    }
}
