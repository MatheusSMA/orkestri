// Own (owner request 2026-11-20, BUGS #118): backdrops, a picture, an animation or a video behind the canvas's grid
// and behind a terminal's text (docs/themes.md "Backdrops"). Each place says which, the first that says something
// winning: for the canvas the workspace's own (preference `workspaceBackdrops`, by workspace id), the profile's
// default (`canvasBackdrop`), the theme's (`backdrop` of its entry); for a terminal its card's (`backdrop` of its
// content, kept in the workspace document), `terminalBackdrop`, the theme's `terminalBackdrop`. `false` is none; null
// follows the next. A backdrop is `{ template | file, fit, dim, blur, grid }`.
// Light by rule: a template is a few shapes drawn from the time (templates.rs), a file is read on a thread of its own
// into one capped texture (media.rs); nothing moves while the window is minimised, covered, unfocused (preference
// `pauseBackdropsUnfocused`) or drawn by the CPU; what is off screen is not drawn, so it does not play either; a file
// not drawn for a second is dropped with its decoder and texture. How hard they may work is the preference
// `backdropQuality` (owner, 2026-11-20: RAM first, then CPU): Econômico, the default, or Normal (`Quality`). The picker
// is picker.rs.
pub mod media;
pub mod picker;
pub mod smoke;
pub mod templates;

use crate::App;
use eframe::egui::{self, Color32, Rect};
use media::{Fit, Player};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// How hard backdrops may work: a template's frames a second and how fast its motion goes (slower when it has fewer
/// frames, so it stays smooth), smoke's and fog's frames a second (BUGS #134), and a moving file's most frames a second
/// and the longest side of its frames.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quality {
    pub template_fps: f64,
    pub pace: f64,
    pub smoke_fps: f64,
    pub media_fps: f64,
    pub cap: usize,
}

pub const ECONOMY: Quality = Quality { template_fps: 12.0, pace: 0.6, smoke_fps: 6.0, media_fps: 15.0, cap: 640 };
pub const NORMAL: Quality = Quality { template_fps: 24.0, pace: 1.0, smoke_fps: 15.0, media_fps: 24.0, cap: 960 };

impl Default for Quality {
    fn default() -> Self {
        ECONOMY
    }
}

/// The quality the preferences ask for: Normal by name, Econômico otherwise.
pub fn quality(p: &Value) -> Quality {
    if p["backdropQuality"] == "normal" { NORMAL } else { ECONOMY }
}
/// How much of the paper lies over a backdrop when it does not say: a little on the canvas, most behind a terminal's text.
pub const CANVAS_DIM: f32 = 0.3;
pub const TERMINAL_DIM: f32 = 0.75;
/// A file not drawn in the last frame nor for this long (seconds) is dropped.
const KEEP: f64 = 1.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    Template(&'static str),
    File(PathBuf),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Spec {
    pub source: Source,
    pub fit: Fit,
    /// 0 to 1: how much of the paper lies over it.
    pub dim: f32,
    /// Px, still pictures only.
    pub blur: f32,
    /// The canvas's grid stays over it (fainter).
    pub grid: bool,
}

impl Spec {
    /// A stored backdrop, `dim` when it does not say; None for none (`false`, null, an unknown template, no source).
    pub fn parse(v: &Value, dim: f32) -> Option<Spec> {
        let source = match (v["template"].as_str(), v["file"].as_str()) {
            (Some(id), _) => Source::Template(ork_ext::BACKDROP_TEMPLATES.iter().find(|t| **t == id)?),
            (None, Some(file)) if !file.trim().is_empty() => Source::File(PathBuf::from(file)),
            _ => return None,
        };
        let fit = match v["fit"].as_str() {
            Some("contain") => Fit::Contain,
            Some("stretch") => Fit::Stretch,
            _ => Fit::Cover,
        };
        let number = |key: &str, max: f64, or: f32| v[key].as_f64().map_or(or, |n| n.clamp(0.0, max) as f32);
        Some(Spec { source, fit, dim: number("dim", 1.0, dim), blur: number("blur", 40.0, 0.0), grid: v["grid"] != false })
    }

    pub fn json(&self) -> Value {
        let mut v = match &self.source {
            Source::Template(id) => json!({ "template": id }),
            Source::File(path) => json!({ "file": path.to_string_lossy() }),
        };
        v["fit"] = match self.fit { Fit::Cover => "cover", Fit::Contain => "contain", Fit::Stretch => "stretch" }.into();
        v["dim"] = json!((self.dim as f64 * 100.0).round() / 100.0);
        if self.blur > 0.0 {
            v["blur"] = json!(self.blur.round() as f64);
        }
        if !self.grid {
            v["grid"] = false.into();
        }
        v
    }

    /// A file that is a still picture (blur applies to it alone).
    pub fn still(&self) -> bool {
        matches!(&self.source, Source::File(p) if !matches!(p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref(),
            Some("gif" | "webp" | "mp4" | "m4v" | "mov" | "wmv" | "avi" | "mkv" | "webm")))
    }
}

static NULL: Value = Value::Null;

/// The first level that says something (null follows the next).
pub fn first<'a>(levels: &[&'a Value]) -> &'a Value {
    levels.iter().copied().find(|v| !v.is_null()).unwrap_or(&NULL)
}

/// Whether animated backdrops move: never in a minimised or covered window, nor in an unfocused one when the person
/// asked so, nor when the CPU draws the window (hardware acceleration off: each frame would be a whole software paint).
pub fn playing(minimized: bool, occluded: bool, focused: bool, pause_unfocused: bool, gpu: bool) -> bool {
    gpu && !minimized && !occluded && (focused || !pause_unfocused)
}

/// Where a backdrop is chosen.
#[derive(Clone, PartialEq, Debug)]
pub enum Target {
    /// The canvas of one workspace, and the profile's default for every canvas.
    Workspace(String),
    Canvas,
    /// One terminal card (workspace id, node id), and the default of every terminal.
    Terminal(String, String),
    Terminals,
}

impl Target {
    pub fn canvas(&self) -> bool {
        matches!(self, Target::Workspace(_) | Target::Canvas)
    }

    fn dim(&self) -> f32 {
        if self.canvas() { CANVAS_DIM } else { TERMINAL_DIM }
    }

    /// What this place holds itself (null: it follows the next).
    fn own(&self, app: &App) -> Value {
        let p = &app.store.state.preferences;
        match self {
            Target::Workspace(id) => p["workspaceBackdrops"][id].clone(),
            Target::Canvas => p["canvasBackdrop"].clone(),
            Target::Terminals => p["terminalBackdrop"].clone(),
            Target::Terminal(ws, node) => app.store.state.workspaces.iter().find(|w| w["id"] == ws.as_str())
                .and_then(|w| w["nodes"].as_array()?.iter().find(|n| n["id"] == node.as_str()).map(|n| n["content"]["terminal"]["backdrop"].clone()))
                .unwrap_or_default(),
        }
    }

    /// Stores `v` (a backdrop, `false` for none, null to follow the next) where it belongs.
    fn set(&self, app: &mut App, v: Value) {
        let _ = match self {
            Target::Workspace(id) => {
                let mut all = app.store.state.preferences["workspaceBackdrops"].as_object().cloned().unwrap_or_default();
                if v.is_null() {
                    all.remove(id);
                } else {
                    all.insert(id.clone(), v);
                }
                app.store.set_preferences(json!({ "workspaceBackdrops": all }))
            }
            Target::Canvas => app.store.set_preferences(json!({ "canvasBackdrop": v })),
            Target::Terminals => app.store.set_preferences(json!({ "terminalBackdrop": v })),
            Target::Terminal(ws, node) => app.store.change("node.patch", ws, vec![json!(node), json!({ "content": { "kind": "terminal", "patch": { "backdrop": v } } })]).map(drop),
        };
    }
}

struct Held {
    player: Player,
    /// The frame and the time it was last drawn.
    used: (u64, f64),
}

/// What backdrops keep between frames (App field `backdrops`).
#[derive(Default)]
pub struct Backdrops {
    /// By file, blur and frame size: another quality starts another player (the old one is dropped).
    media: HashMap<(PathBuf, u32, usize), Held>,
    frame: u64,
    /// The templates' time: it only goes on while they play, so a paused one goes on from where it stopped.
    clock: f64,
    last: Option<f64>,
    playing: bool,
    quality: Quality,
    /// Own (BUGS #134): the smoke and fog textures, by template and size, and when each was last drawn.
    smoke: HashMap<(&'static str, [usize; 2]), (smoke::Smoke, (u64, f64))>,
    pub picker: Option<picker::Picker>,
    /// Own (BUGS #142): the system's file box open for a place (the picker's or the theme center's Tela), and its answer.
    choosing: Option<(Target, std::sync::mpsc::Receiver<Vec<String>>)>,
}

/// Each frame, before anything is drawn: whether backdrops play, the files no longer drawn dropped, then the picker.
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let (now, minimized, occluded, focused) = ctx.input(|i| {
        let v = i.viewport();
        (i.time, v.minimized == Some(true), v.occluded == Some(true), v.focused != Some(false))
    });
    let pause = app.store.state.preferences["pauseBackdropsUnfocused"] != false;
    let q = quality(&app.store.state.preferences);
    let b = &mut app.backdrops;
    b.playing = playing(minimized, occluded, focused, pause, crate::webview::GPU.load(std::sync::atomic::Ordering::Relaxed));
    b.quality = q;
    if b.playing {
        b.clock += (now - b.last.unwrap_or(now)).clamp(0.0, 0.25) * q.pace;
    }
    b.last = Some(now);
    b.frame += 1;
    let frame = b.frame;
    let mut later = false;
    b.media.retain(|_, h| {
        let recent = h.used.0 + 1 >= frame;
        let keep = recent || now - h.used.1 < KEEP;
        later |= keep && !recent;
        keep
    });
    b.smoke.retain(|_, (_, used)| {
        let recent = used.0 + 1 >= frame;
        let keep = recent || now - used.1 < KEEP;
        later |= keep && !recent;
        keep
    });
    if later {
        ctx.request_repaint_after(Duration::from_secs_f64(KEEP));
    }
    picker::poll(app, &ctx);
    picker::show(app, ui);
}

/// The workspace's backdrop over the canvas's paper. None without one, else whether the grid stays over it.
pub fn canvas(app: &mut App, ui: &egui::Ui, rect: Rect, ws: &str) -> Option<bool> {
    let p = &app.store.state.preferences;
    let spec = Spec::parse(first(&[&p["workspaceBackdrops"][ws], &p["canvasBackdrop"], &app.themes.backdrop[0]]), CANVAS_DIM)?;
    paint(app, ui, rect, &spec, app.theme.canvas_bg);
    Some(spec.grid)
}

/// A terminal's backdrop over its screen in `paper`: whether it painted (the screen then leaves its paper out).
pub fn terminal(app: &mut App, ui: &egui::Ui, rect: Rect, terminal: &Value, paper: Color32) -> bool {
    let p = &app.store.state.preferences;
    let Some(spec) = Spec::parse(first(&[&terminal["backdrop"], &p["terminalBackdrop"], &app.themes.backdrop[1]]), TERMINAL_DIM) else { return false };
    paint(app, ui, rect, &spec, paper);
    true
}

/// The paper, the backdrop and the paper again at `dim`, clipped to what is on screen (nothing when none is).
fn paint(app: &mut App, ui: &egui::Ui, rect: Rect, spec: &Spec, paper: Color32) {
    let clip = rect.intersect(ui.clip_rect());
    if !clip.is_positive() {
        return;
    }
    let painter = ui.painter().with_clip_rect(clip);
    painter.rect_filled(rect, 0.0, paper);
    draw(app, ui.ctx(), &painter, rect, spec);
    painter.rect_filled(rect, 0.0, paper.gamma_multiply(spec.dim));
}

/// The backdrop alone over `rect` (no paper, no dim): also the picker's tiles. While it moves it asks for the next
/// frame at its quality's rate and no sooner (a template here, a file from its thread).
pub fn draw(app: &mut App, ctx: &egui::Context, painter: &egui::Painter, rect: Rect, spec: &Spec) {
    let (t, b) = (app.theme, &mut app.backdrops);
    let q = b.quality;
    match &spec.source {
        // Own (BUGS #134): smoke and fog, one small texture computed at most 6 times a second (15 in Normal), stretched.
        Source::Template(id) if smoke::TEXTURED.contains(id) => {
            let (size, now, fps) = (smoke::size_for(rect.size()), ctx.input(|i| i.time), q.smoke_fps);
            let (frame, clock) = (b.frame, b.clock);
            let (texture, used) = b.smoke.entry((*id, size)).or_insert_with(|| (smoke::Smoke::new(), (frame, now)));
            *used = (frame, now);
            let texture = texture.texture(ctx, id, size, clock, now, fps, t.accent, t.dark);
            let (dest, uv) = smoke::place(rect);
            painter.image(texture.id(), dest, uv, Color32::WHITE);
            if b.playing {
                ctx.request_repaint_after(Duration::from_secs_f64(1.0 / fps));
            }
        }
        Source::Template(id) => {
            painter.extend(templates::shapes(id, rect, b.clock, &templates::Ink::of(t.accent, t.fg)).unwrap_or_default());
            if b.playing && templates::moves(id) {
                ctx.request_repaint_after(Duration::from_secs_f64(1.0 / q.template_fps));
            }
        }
        Source::File(path) => {
            let used = (b.frame, ctx.input(|i| i.time));
            let blur = if spec.still() { spec.blur.round() } else { 0.0 };
            let key = (path.clone(), blur as u32, q.cap);
            let held = b.media.entry(key).or_insert_with(|| Held { player: Player::start(path.clone(), blur, Some(ctx.clone()), q.cap, q.media_fps), used });
            held.used = used;
            // Its thread asks for a repaint when a frame comes.
            if let Some((id, size)) = held.player.texture(ctx, b.playing) {
                let (dest, uv) = media::place(spec.fit, size, rect);
                painter.image(id, dest, uv, Color32::WHITE);
            }
        }
    }
}

/// Why a file cannot be shown, once its thread has said.
pub fn failure(app: &App, path: &std::path::Path) -> Option<String> {
    app.backdrops.media.iter().find(|((p, ..), _)| p == path).and_then(|(_, h)| h.player.failed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_backdrop_is_read_and_written_back() {
        let v = json!({ "template": "aurora", "dim": 0.5 });
        let s = Spec::parse(&v, CANVAS_DIM).unwrap();
        // Written as the person sees it (0.4, not 0.4000000059604645).
        assert_eq!(Spec { dim: 0.4, ..s.clone() }.json()["dim"], json!(0.4));
        assert_eq!(s, Spec { source: Source::Template("aurora"), fit: Fit::Cover, dim: 0.5, blur: 0.0, grid: true });
        assert_eq!(s.json(), json!({ "template": "aurora", "fit": "cover", "dim": 0.5 }));
        // A file, its fit and blur; out-of-range numbers are brought in; what it does not say is the place's own.
        let f = Spec::parse(&json!({ "file": "C:\\media\\sea.mp4", "fit": "contain", "blur": 99, "dim": -1, "grid": false }), TERMINAL_DIM).unwrap();
        assert_eq!((f.fit, f.blur, f.dim, f.grid, f.still()), (Fit::Contain, 40.0, 0.0, false, false));
        assert_eq!(Spec::parse(&f.json(), 0.9), Some(f));
        assert_eq!(Spec::parse(&json!({ "file": "a.png" }), TERMINAL_DIM).unwrap().dim, TERMINAL_DIM);
        assert!(Spec::parse(&json!({ "file": "a.PNG" }), 0.0).unwrap().still());
        // None: false, null, an unknown template, nothing to show.
        for none in [json!(false), Value::Null, json!({ "template": "sunset" }), json!({ "fit": "cover" }), json!({ "file": " " })] {
            assert_eq!(Spec::parse(&none, 0.3), None, "{none}");
        }
    }

    #[test]
    fn the_first_place_that_says_something_wins() {
        let (own, default, theme) = (json!({ "template": "rain" }), json!({ "template": "stars" }), json!({ "template": "waves" }));
        assert_eq!(first(&[&own, &default, &theme]), &own);
        assert_eq!(first(&[&Value::Null, &default, &theme]), &default);
        assert_eq!(first(&[&Value::Null, &Value::Null, &theme]), &theme);
        // `false` is a choice: none, over the default and the theme.
        assert_eq!(Spec::parse(first(&[&json!(false), &default, &theme]), 0.3), None);
        assert_eq!(first(&[&Value::Null, &Value::Null]), &Value::Null);
    }

    #[test]
    fn economy_is_the_default_and_works_less() {
        assert_eq!((quality(&json!({})), quality(&json!({ "backdropQuality": "economy" })), quality(&json!({ "backdropQuality": "normal" }))), (ECONOMY, ECONOMY, NORMAL));
        assert_eq!(Quality::default(), ECONOMY);
        // Owner, 2026-11-20: a video at most 640 px and 15 frames a second, a template 12, its motion slowed to match.
        assert_eq!((ECONOMY.cap, ECONOMY.media_fps, ECONOMY.template_fps, ECONOMY.smoke_fps), (640, 15.0, 12.0, 6.0));
        assert!(ECONOMY.pace < NORMAL.pace && ECONOMY.cap < NORMAL.cap && ECONOMY.media_fps < NORMAL.media_fps);
    }

    #[test]
    fn backdrops_move_only_in_a_window_in_view() {
        // (minimised, covered, focused, pause when unfocused, gpu)
        assert!(playing(false, false, true, true, true));
        assert!(!playing(true, false, true, true, true), "minimised");
        assert!(!playing(false, true, true, true, true), "covered");
        assert!(!playing(false, false, false, true, true), "unfocused, the person asked for pauses");
        assert!(playing(false, false, false, false, true), "unfocused, the person did not");
        assert!(!playing(false, false, true, true, false), "drawn by the CPU");
    }
}
