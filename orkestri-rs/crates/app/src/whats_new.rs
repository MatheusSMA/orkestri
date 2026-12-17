// Own (owner request 2026-11-19): the "O que há de novo" panel. When the feed has a newer release (asked at start and
// every 6 h, `updates.peek`) it shows the version and its notes with "Baixar e instalar", then the download's progress,
// then "Reiniciar e instalar"; after the restart that installed it, once, the notes of the version now running.
// Own (owner request 2026-11-20, BUGS #120): in Orkestri's look whatever the theme: a dark plum card with a neon rim,
// the mascot in a soft glow, the version in a neon pill with its date, and the notes split into New, Fixes and New
// extensions (RELEASE_NOTES.md says how a section is written; `parse`), each extension a row that opens it in the store.
// Settings › Atualizações opens it at will; the chevrons beside the pill go through the notes of earlier versions,
// which the app carries (RELEASE_NOTES.md is built in), so nothing is kept in the profile. Built only while open.
use crate::App;
use crate::draw;
use crate::editor;
use crate::ui;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use serde_json::Value;
use std::time::{Duration, Instant};

const WIDTH: f32 = 520.0;
const PAD: f32 = 20.0;
const PEEK_EVERY: Duration = Duration::from_secs(6 * 3600);
const ID: &str = "whats-new";
const NOTES: &str = include_str!("../../../RELEASE_NOTES.md");
/// Own (owner request 2026-11-23, BUGS #158): the same notes in Portuguese, shown while the app is in Portuguese; a
/// version it lacks shows the English ones.
const NOTES_PT: &str = include_str!("../../../RELEASE_NOTES.pt-BR.md");

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
// The brand palette (brand.rs, measured from orkestri-artwork.png), and the card's own: its plum ground, its text, and
// the crimson and violet lightened so that a small heading on the card keeps 4.5:1.
use crate::brand::{CRIMSON, LAVENDER, MAGENTA, PILL_END, PINK, RIM, VIOLET};
const CARD: Color32 = rgb(0x1d0218);
const INK: Color32 = rgb(0xf1ecfb);
const FIX: Color32 = rgb(0xb48cff);
const EXT: Color32 = rgb(0xff5c8d);
/// The three parts of a release's notes: heading (pt, en), glyph and colour.
const PARTS: [([&str; 2], &str, Color32); 3] =
    [(["Novidades", "New"], "sparkles", MAGENTA), (["Correções", "Fixes"], "wrench", FIX), (["Novas extensões", "New extensions"], "blocks", EXT)];

#[derive(Default)]
pub struct WhatsNew {
    started: bool,
    peeked: Option<Instant>,
    pub open: bool,
    /// Says what was installed (the start after an update), not what is offered.
    installed: bool,
    version: String,
    notes: String,
    /// The same in Portuguese (the signed manifest's `notesPt`; empty from a release made before it).
    notes_pt: String,
    /// Its release date (the signed manifest's).
    date: String,
    /// The last `updates.onProgress`: kind available, downloading, staged or failed.
    download: Value,
    /// "Baixar e instalar" was pressed and its check has not answered yet.
    checking: bool,
    /// Why the last check did not start a download.
    message: Option<String>,
    /// The version the person closed: not offered again by itself in this run.
    dismissed: String,
    /// While open: the releases it can show, newest first, and the one shown.
    list: Option<Vec<Release>>,
    at: usize,
    pill: Option<(TextureHandle, TextureHandle)>,
}

impl WhatsNew {
    /// The version the panel opens on: the one offered, downloading or ready, or the one just installed.
    pub fn version(&self) -> Option<&str> {
        (!self.version.is_empty()).then_some(self.version.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub notes: String,
}

/// The sections `## <version> (<yyyy-mm-dd>)` of RELEASE_NOTES.md, as written.
pub fn releases(all: &str) -> Vec<Release> {
    all.split("\n## ").skip(1).filter_map(|chunk| {
        let (head, body) = chunk.split_once('\n').unwrap_or((chunk, ""));
        let version = head.split_whitespace().next()?.to_owned();
        let date = head.split(|c: char| !(c.is_ascii_digit() || c == '-')).find(|w| w.len() == 10 && w.as_bytes()[4] == b'-' && w.as_bytes()[7] == b'-').unwrap_or_default();
        Some(Release { version, date: date.to_owned(), notes: body.trim().to_owned() })
    }).collect()
}

/// A bullet's text (drawn after a dot), or a line of its own (a paragraph, a heading).
#[derive(Debug, PartialEq)]
pub struct Item {
    pub bullet: bool,
    pub text: String,
}

/// A release's notes split for the panel.
#[derive(Debug, Default, PartialEq)]
pub struct Notes {
    pub new: Vec<Item>,
    pub fixes: Vec<Item>,
    /// The `- <id>: <one line>` bullets of `### Extensions`.
    pub extensions: Vec<(String, String)>,
}

/// The parts `### New`, `### Fixes` and `### Extensions` of a release's notes. Text before any of them (all of an older
/// flat list) is New, and so is a part under another `###` heading, its heading kept; a line indented under a bullet
/// goes on it; an extension bullet without its id stays readable under New.
pub fn parse(text: &str) -> Notes {
    let mut parts: [Vec<Item>; 3] = Default::default();
    let mut part = 0;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("### ") {
            part = ["New", "Fixes", "Extensions"].iter().position(|p| p.eq_ignore_ascii_case(heading.trim())).unwrap_or_else(|| {
                parts[0].push(Item { bullet: false, text: trimmed.to_owned() });
                0
            });
            continue;
        }
        let items = &mut parts[part];
        match trimmed.strip_prefix(['-', '*', '+']).filter(|rest| rest.starts_with(' ')) {
            Some(rest) => items.push(Item { bullet: true, text: rest.trim().to_owned() }),
            None => match items.last_mut() {
                Some(last) if last.bullet && line.starts_with([' ', '\t']) => {
                    last.text.push(' ');
                    last.text.push_str(trimmed);
                }
                _ => items.push(Item { bullet: false, text: trimmed.to_owned() }),
            },
        }
    }
    let [new, fixes, extensions] = parts;
    let mut notes = Notes { new, fixes, extensions: vec![] };
    for item in extensions {
        match item.text.split_once(':').filter(|_| item.bullet).map(|(id, line)| (id.trim().trim_matches('`'), line.trim())) {
            Some((id, line)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) => notes.extensions.push((id.to_owned(), line.to_owned())),
            _ => notes.new.push(item),
        }
    }
    notes
}

/// `2026-11-20` as people read it.
fn day(date: &str, english: bool) -> String {
    const MONTHS: [[&str; 12]; 2] = [
        ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ];
    let p: Vec<usize> = date.split('-').filter_map(|s| s.parse().ok()).collect();
    match p[..] {
        [y, m @ 1..=12, d] if english => format!("{} {d}, {y}", MONTHS[1][m - 1]),
        [y, m @ 1..=12, d] => format!("{d} de {} de {y}", MONTHS[0][m - 1]),
        _ => date.to_owned(),
    }
}

fn numbers(version: &str) -> Vec<u64> {
    version.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// The releases the panel can show, newest first: those this build carries and the one offered or installed by an
/// update; and where the one to open on is (that one, or the version running).
fn build(w: &WhatsNew, english: bool) -> (Vec<Release>, usize) {
    let mut list = releases(&NOTES.replace("\r\n", "\n"));
    if !english {
        for pt in releases(&NOTES_PT.replace("\r\n", "\n")) {
            if let Some(r) = list.iter_mut().find(|r| r.version == pt.version) && !pt.notes.is_empty() {
                r.notes = pt.notes;
            }
        }
    }
    let running = crate::settings::about::version();
    let target = if w.version.is_empty() { running } else { w.version.as_str() };
    let offered = if !english && !w.notes_pt.is_empty() { &w.notes_pt } else { &w.notes };
    match list.iter_mut().find(|r| r.version == target) {
        Some(r) if r.date.is_empty() => r.date = w.date.clone(),
        Some(_) => {}
        None => list.push(Release { version: target.to_owned(), date: w.date.clone(), notes: if w.version.is_empty() { String::new() } else { offered.clone() } }),
    }
    list.sort_by_key(|r| std::cmp::Reverse(numbers(&r.version)));
    let at = list.iter().position(|r| r.version == target).unwrap_or(0);
    (list, at)
}

/// The desktop's `updates.onProgress`, kept for the panel (bridge.rs pump).
pub fn on_event(app: &mut App, name: &str, payload: &Value) {
    if name != "updates.onProgress" {
        return;
    }
    let w = &mut app.whats_new;
    if let Some(version) = payload["version"].as_str() {
        if version != w.version {
            (w.notes, w.notes_pt, w.date, w.list) = (String::new(), String::new(), String::new(), None);
        }
        w.version = version.to_owned();
        w.installed = false;
    }
    if let Some(notes) = payload["notes"].as_str() {
        w.notes = notes.to_owned();
    }
    if let Some(notes) = payload["notesPt"].as_str() {
        w.notes_pt = notes.to_owned();
    }
    if let Some(date) = payload["date"].as_str() {
        w.date = date.chars().take(10).collect();
    }
    if payload["kind"] == "available" && w.dismissed != w.version {
        w.open = true;
    }
    w.download = payload.clone();
}

/// Settings › Atualizações: "Ver".
pub fn open(app: &mut App) {
    let w = &mut app.whats_new;
    (w.open, w.message, w.list) = (true, None, None);
}

/// Once per frame (main.rs App::ui).
pub fn show(app: &mut App, ui: &egui::Ui) {
    let w = &mut app.whats_new;
    if !w.started {
        w.started = true;
        // The start after an update (updates.rs at_start): the release now installed, read from its marker.
        if std::env::args().any(|a| a == ork_desktop::updates::UPDATED) {
            let marker = std::env::current_exe().ok().and_then(|e| std::fs::read(e.with_file_name(ork_desktop::updates::MARKER)).ok());
            if let Some(m) = marker.and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                (w.installed, w.open) = (true, true);
                w.version = m["version"].as_str().unwrap_or_default().to_owned();
                w.notes = m["notes"].as_str().unwrap_or_default().to_owned();
                w.notes_pt = m["notesPt"].as_str().unwrap_or_default().to_owned();
                w.date = m["date"].as_str().unwrap_or_default().chars().take(10).collect();
            }
        }
    }
    if w.peeked.is_none_or(|at| at.elapsed() > PEEK_EVERY) {
        w.peeked = Some(Instant::now());
        let _ = app.store.call("updates.peek", vec![]); // without an install to update: refused, and nothing is offered
    }
    if let Some(reply) = app.store.answer("updates.check") {
        app.whats_new.checking = false;
        let status = reply.as_ref().ok().and_then(|r| r["status"].as_str()).unwrap_or("failed").to_owned();
        app.whats_new.message = match (&reply, status.as_str()) {
            (Ok(_), "updateFound" | "downloading" | "staged") => None,
            (Ok(r), _) => Some(app.texts.call(&format!("settings.updates.status.{status}"), &[r["message"].as_str().unwrap_or_default()])),
            (Err(e), _) => Some(e.clone()),
        };
    }
    let w = &mut app.whats_new;
    if !w.open {
        (w.list, w.pill) = (None, None);
        return;
    }
    if w.list.is_none() {
        let (list, at) = build(w, app.texts.english);
        (w.list, w.at) = (Some(list), at);
    }
    // Above the settings (also a Foreground area) when "Ver" opens it there.
    ui.ctx().move_to_top(egui::LayerId::new(egui::Order::Foreground, Id::NULL.with(ID)));
    match panel(app, ui) {
        Some(Press::Close) => {
            let w = &mut app.whats_new;
            (w.open, w.dismissed) = (false, w.version.clone());
        }
        Some(Press::Download) => {
            app.whats_new.checking = true;
            app.whats_new.message = None;
            app.store.post("updates.check", vec![]);
        }
        Some(Press::Restart) => drop(app.store.call("updates.restartAndInstall", vec![])),
        Some(Press::Browse(at)) => app.whats_new.at = at,
        Some(Press::Store(id)) => {
            let w = &mut app.whats_new;
            (w.open, w.dismissed) = (false, w.version.clone());
            app.settings = None;
            crate::extensions::reveal(app, ui, &id);
        }
        None => {}
    }
}

enum Press {
    Close,
    Download,
    Restart,
    Browse(usize),
    Store(String),
}

/// A soft glow (a shadow of a colour) of `blur` around `rect`.
fn halo(ui: &egui::Ui, rect: Rect, radius: f32, blur: u8, color: Color32) {
    ui.painter().add(egui::epaint::Shadow { offset: [0, 0], blur, spread: 0, color }.as_shape(rect, draw::radius_of(radius)));
}

/// The neon pill of the introduction's button: crimson to magenta, glowing more under the pointer.
fn neon(ui: &egui::Ui, rect: Rect, pill: &TextureHandle, hover: f32) {
    halo(ui, rect, rect.height() / 2.0, (12.0 + 12.0 * hover) as u8, MAGENTA.gamma_multiply(0.3 + 0.3 * hover));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().add(egui::epaint::RectShape::filled(rect, draw::radius_of(rect.height() / 2.0), Color32::WHITE).with_texture(pill.id(), uv));
}

fn panel(app: &mut App, ui: &egui::Ui) -> Option<Press> {
    let x = app.texts;
    let en = x.english;
    let w = &app.whats_new;
    let list = w.list.clone().unwrap_or_default();
    let at = w.at.min(list.len().saturating_sub(1));
    let release = list.get(at).cloned()?;
    let offered = !w.installed && release.version == w.version;
    let kind = match (offered, w.checking, w.download["kind"].as_str().unwrap_or("available")) {
        (false, ..) => "notes",
        (true, true, _) | (true, false, "downloading") => "downloading",
        (true, false, "staged") => "staged",
        (true, false, "failed") => "failed",
        _ => "available",
    };
    let percent = w.download["percent"].as_u64().filter(|_| kind == "downloading" && !w.checking).unwrap_or(0);
    let running = release.version == crate::settings::about::version();
    let label = x.call(if running { "whatsNew.installed" } else { "whatsNew.version" }, &[release.version.as_str()]);
    let notes = parse(&release.notes);
    let message = w.message.clone();
    // The pill's gradient, and a round glow (the introduction's gaussian) tinted when drawn; made once per opening.
    let (pill, glow) = app.whats_new.pill.get_or_insert_with(|| {
        let texture = |name: &str, size: [usize; 2], pixels: Vec<Color32>| ui.ctx().load_texture(name, egui::ColorImage::new(size, pixels), egui::TextureOptions::LINEAR);
        let falloff = |i: usize| {
            let d = Vec2::new((i % 64) as f32 - 31.5, (i / 64) as f32 - 31.5).length() / 32.0;
            Color32::from_white_alpha(if d >= 1.0 { 0 } else { ((-4.5 * d * d).exp() * (1.0 - d * d) * 255.0) as u8 })
        };
        (texture("ork-whats-new-pill", [64, 1], (0..64).map(|i| CRIMSON.lerp_to_gamma(PILL_END, i as f32 / 63.0)).collect()), texture("ork-whats-new-glow", [64, 64], (0..64 * 64).map(falloff).collect()))
    }).clone();
    let mut press = None;
    let id = Id::NULL.with(ID);
    let window = ui.ctx().content_rect();
    let width = WIDTH.min(window.width() - 32.0);
    // On a short window the mascot is smaller and the notes scroll sooner.
    let art = if window.height() < 600.0 { 40.0 } else { 64.0 };
    let closed = ui::modal(ui, id, width, ui::BACKDROP, |ui, rect| {
        let card = rect;
        halo(ui, card.translate(Vec2::new(0.0, 10.0)), 14.0, 40, Color32::from_black_alpha(0x80));
        halo(ui, card, 14.0, 28, MAGENTA.gamma_multiply(0.22));
        draw::rounded(ui, card, 14.0, CARD, Stroke::NONE);
        // A touch of the logo's colours at the top: crimson and violet glows behind a pink one around the mascot.
        let top = ui.painter().with_clip_rect(card.shrink(2.0));
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let mid = Pos2::new(card.center().x, card.top() + PAD + art / 2.0);
        for (at, r, color) in [(Pos2::new(card.left() + width * 0.2, card.top()), width * 0.42, CRIMSON.gamma_multiply(0.55)),
            (Pos2::new(card.right() - width * 0.2, card.top()), width * 0.42, VIOLET.gamma_multiply(0.6)), (mid, art * 1.1, PINK.gamma_multiply(0.55))] {
            top.image(glow.id(), Rect::from_center_size(at, Vec2::splat(2.0 * r)), uv, color);
        }
        ui.painter().rect_stroke(card, draw::radius_of(14.0), Stroke::new(1.0, MAGENTA.gamma_multiply(0.55)), egui::StrokeKind::Inside);
        let (left, right, inner) = (card.left() + PAD, card.right() - PAD, width - 2.0 * PAD);
        let mut y = card.top() + PAD;
        if let Some(texture) = crate::settings::artwork(app, ui) {
            let [tw, th] = texture.size();
            let r = Rect::from_center_size(mid, Vec2::new(art, art * th as f32 / tw as f32));
            ui.painter().image(texture.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        y += art + 10.0;
        draw::text(ui, card.center().x, y, 28.0, x.get("whatsNew.title"), draw::sans(20.0, 600.0), Color32::WHITE, Align2::CENTER_TOP, None);
        y += 28.0 + 8.0;
        // The version in its pill, the chevrons beside it going to an older (left) or newer (right) release.
        let font = draw::sans(11.5, 600.0);
        let pw = draw::width(ui, &label, font) + 28.0;
        let p = Rect::from_center_size(Pos2::new(card.center().x, y + 12.0), Vec2::new(pw, 24.0));
        neon(ui, p, &pill, 0.0);
        draw::text(ui, p.center().x, p.top() + 4.0, 16.1, &label, font, Color32::WHITE, Align2::CENTER_TOP, None);
        for (side, to, glyph) in [(-1.0, at + 1, "chevron-left"), (1.0, at.wrapping_sub(1), "chevron-right")] {
            let b = Rect::from_center_size(Pos2::new(p.center().x + side * (pw / 2.0 + 18.0), p.center().y), Vec2::splat(26.0));
            let on = to < list.len();
            let r = ui.interact(b, id.with(glyph), if on { Sense::click() } else { Sense::hover() });
            if on && r.hovered() {
                ui.painter().circle_filled(b.center(), 13.0, Color32::WHITE.gamma_multiply(0.1));
            }
            app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(8.0), 16.0, 2.0, LAVENDER.gamma_multiply(if on { 1.0 } else { 0.3 }));
            if on && r.clicked() {
                press = Some(Press::Browse(to));
            }
        }
        y += 24.0 + 6.0;
        if !release.date.is_empty() {
            draw::text(ui, card.center().x, y, 15.4, &day(&release.date, en), ui::type_::SMALL.0, LAVENDER, Align2::CENTER_TOP, None);
            y += 15.4;
        }
        y += 14.0;
        let rule = |ui: &egui::Ui, y: f32| ui.painter().hline(card.x_range(), y + 0.5, Stroke::new(1.0, RIM.gamma_multiply(0.35)));
        rule(ui, y);
        y += 1.0;
        // The notes scroll in what the window leaves: its height less the head above and the foot (about 70).
        let room = (window.height() - 32.0 - (y - card.top()) - 70.0).max(80.0);
        let body = Rect::from_min_size(Pos2::new(card.left(), y), Vec2::new(width, room));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt(("whats-new-body", &release.version)));
        child.set_clip_rect(body.intersect(ui.clip_rect()));
        let shown = egui::ScrollArea::vertical().id_salt(("whats-new-scroll", &release.version)).max_height(room).auto_shrink([false, true]).show(&mut child, |ui| {
            let origin = ui.cursor().min;
            let mut y = origin.y + 16.0;
            let look = editor::Look { font: Some(editor::SANS), size: 13.0, wrap: true, markdown: true, read_only: true, ink: INK, padding: 0.0, line: 1.45, base: Default::default(), live: None, code: None };
            let empty = notes.new.is_empty() && notes.fixes.is_empty() && notes.extensions.is_empty();
            if empty {
                y += ui::lines(ui, left, y, inner, ui::type_::BODY.1, x.get("whatsNew.empty"), ui::type_::BODY.0, LAVENDER) + 16.0;
            }
            for (k, ((names, glyph, ink), items)) in PARTS.iter().zip([&notes.new, &notes.fixes, &Vec::new()]).enumerate() {
                if items.is_empty() && (k < 2 || notes.extensions.is_empty()) {
                    continue;
                }
                // The part's heading: its glyph and its name, small, in its colour.
                app.glyphs.paint(ui, glyph, Pos2::new(left, y + 1.0), 14.0, 2.0, *ink);
                draw::text(ui, left + 20.0, y, 16.0, &names[en as usize].to_uppercase(), draw::sans(11.0, 600.0).spacing(0.6), *ink, Align2::LEFT_TOP, None);
                y += 16.0 + 8.0;
                for item in items.iter() {
                    let indent = if item.bullet { 14.0 } else { 0.0 };
                    let galley = editor::galley(ui, &item.text, &look, 1.0, inner - indent);
                    if item.bullet {
                        ui.painter().circle_filled(Pos2::new(left + 3.0, y + 13.0 * 1.45 / 2.0), 2.5, *ink);
                    }
                    let h = galley.size().y;
                    ui.painter().galley(Pos2::new(left + indent, y), galley, INK);
                    y += h + 6.0;
                }
                if k == 2 {
                    // Each new extension: its icon, the store's name over the line (a package the store has not read
                    // yet: the line over its id); a press opens it in the store.
                    for (ext, line) in &notes.extensions {
                        let text_w = inner - 42.0 - 24.0;
                        let paper = ui.painter().add(egui::Shape::Noop);
                        let icon = Rect::from_min_size(Pos2::new(left, y), Vec2::splat(32.0));
                        let (title, sub) = match crate::extensions::known(app, ui, ext, icon) {
                            Some(name) => (name, line.clone()),
                            None => {
                                draw::rounded(ui, icon, 8.0, EXT.gamma_multiply(0.14), Stroke::new(1.0, EXT.gamma_multiply(0.5)));
                                app.glyphs.paint(ui, "box", icon.center() - Vec2::splat(8.0), 16.0, 2.0, EXT);
                                (line.clone(), ext.clone())
                            }
                        };
                        let (font, nl) = ui::type_::BODY_MEDIUM;
                        let th = ui::lines(ui, left + 42.0, y, text_w, nl, &title, font, Color32::WHITE);
                        let h = (th + 2.0 + ui::lines(ui, left + 42.0, y + th + 2.0, text_w, 15.4, &sub, ui::type_::SMALL.0, LAVENDER)).max(32.0);
                        let row = Rect::from_min_size(Pos2::new(left - 8.0, y - 6.0), Vec2::new(inner + 16.0, h + 12.0));
                        let r = ui.interact(row, id.with(("ext", ext)), Sense::click());
                        let hover = ui.ctx().animate_bool_with_time(r.id, r.hovered(), ui::motion::DURATION);
                        ui.painter().set(paper, egui::epaint::RectShape::filled(row, draw::radius_of(8.0), Color32::WHITE.gamma_multiply(0.04 + 0.06 * hover)));
                        app.glyphs.paint(ui, "chevron-right", Pos2::new(right - 16.0, row.center().y - 8.0), 16.0, 2.0, LAVENDER.gamma_multiply(0.5 + 0.5 * hover));
                        if r.clicked() {
                            press = Some(Press::Store(ext.clone()));
                        }
                        y = row.bottom() + 4.0 + 6.0;
                    }
                }
                y += 12.0;
            }
            // 16 under the last part, as above the first.
            ui.advance_cursor_after_rect(Rect::from_min_max(origin, Pos2::new(origin.x + width, y + 4.0 - 6.0)));
        });
        // ScrollAreaOutput::inner_rect is the room it had; it shrank to the notes when they are shorter.
        let seen = shown.inner_rect.height().min(shown.content_size.y);
        y = shown.inner_rect.top() + seen;
        if shown.state.clamped_offset().y + seen < shown.content_size.y - 1.0 {
            // More notes below: their end fades into the card.
            let mut mesh = egui::Mesh::default();
            for (at, color) in [(Pos2::new(card.left() + 1.0, y - 32.0), Color32::TRANSPARENT), (Pos2::new(card.right() - 1.0, y - 32.0), Color32::TRANSPARENT), (Pos2::new(card.right() - 1.0, y), CARD), (Pos2::new(card.left() + 1.0, y), CARD)] {
                mesh.colored_vertex(at, color);
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
        rule(ui, y);
        y += 1.0 + 14.0;
        // The foot: what is going on at the left, the buttons at the right (the main one, a neon pill, last).
        let buttons: Vec<(&str, bool, Press)> = match kind {
            "available" => vec![(x.get("whatsNew.later"), false, Press::Close), (x.get("whatsNew.download"), true, Press::Download)],
            "downloading" => vec![(x.get("whatsNew.hide"), false, Press::Close)],
            "staged" => vec![(x.get("whatsNew.later"), false, Press::Close), (x.get("settings.updates.restart"), true, Press::Restart)],
            "failed" => vec![(x.get("whatsNew.later"), false, Press::Close), (x.get("whatsNew.retry"), true, Press::Download)],
            _ => vec![(x.get("close"), false, Press::Close)],
        };
        let foot = 30.0;
        let mut at_x = right;
        for (label, main, what) in buttons.into_iter().rev() {
            let (font, line) = if main { ui::type_::BUTTON } else { ui::type_::BUTTON_PLAIN };
            let size = Vec2::new(draw::width(ui, label, font) + if main { 32.0 } else { 24.0 }, foot);
            let b = Rect::from_min_size(Pos2::new(at_x - size.x, y), size);
            let r = if main {
                let r = ui.interact(b, id.with(label), Sense::click());
                neon(ui, b, &pill, ui.ctx().animate_bool_with_time(r.id, r.hovered(), 0.15));
                draw::text(ui, b.center().x, b.center().y - line / 2.0, line, label, font, Color32::WHITE, Align2::CENTER_TOP, None);
                r
            } else {
                ui::plain_button(ui, id.with(label), b, foot / 2.0, Color32::WHITE.gamma_multiply(0.06), Some(RIM.gamma_multiply(0.6)), label, font, Color32::WHITE, true)
            };
            if r.clicked() {
                press = Some(what);
            }
            at_x = b.left() - 8.0;
        }
        let room = at_x - 12.0 - left;
        let (small, small_line) = ui::type_::SMALL;
        let (status, ink) = match (kind, &message) {
            (_, Some(m)) => (m.clone(), EXT),
            ("downloading", _) => (x.call("whatsNew.downloading", &[percent.to_string().as_str()]), LAVENDER),
            ("staged", _) => (x.get("settings.updates.readyHint").to_owned(), LAVENDER),
            ("failed", _) => (x.call("settings.updates.download.failed", &[]), EXT),
            _ => (String::new(), LAVENDER),
        };
        let mut used = foot;
        if kind == "downloading" && message.is_none() {
            // A 4 px bar under the percentage, in the pill's colours.
            let top = y + (foot - small_line - 8.0) / 2.0;
            draw::text(ui, left, top, small_line, &status, small, ink, Align2::LEFT_TOP, None);
            let track = Rect::from_min_size(Pos2::new(left, top + small_line + 4.0), Vec2::new(room, 4.0));
            draw::fill(ui, track, 2.0, Color32::WHITE.gamma_multiply(0.1));
            draw::fill(ui, Rect::from_min_size(track.min, Vec2::new(room * percent as f32 / 100.0, 4.0)), 2.0, MAGENTA);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        } else if !status.is_empty() {
            let height = ui::wrap(ui, &status, small, room).len() as f32 * small_line;
            used = used.max(height);
            ui::lines(ui, left, y + ((foot - height) / 2.0).max(0.0), room, small_line, &status, small, ink);
        }
        y + used + PAD - card.top()
    });
    if closed { Some(Press::Close) } else { press }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(bullet: bool, text: &str) -> Item {
        Item { bullet, text: text.to_owned() }
    }
    fn row(id: &str, line: &str) -> (String, String) {
        (id.to_owned(), line.to_owned())
    }

    #[test]
    fn a_flat_list_is_all_new_and_an_indented_line_goes_on_its_bullet() {
        let notes = parse("- One\n- Two that goes\n  on here.\n");
        assert_eq!(notes, Notes { new: vec![item(true, "One"), item(true, "Two that goes on here.")], ..Default::default() });
    }

    #[test]
    fn the_three_parts_are_split_and_an_empty_one_is_left_out() {
        let notes = parse("### New\n\n- A store\n\n### Fixes\n\n### Extensions\n\n- orkestri.zed: Zed, in a card.\n* `orkestri.n8n`: blocks of `n8n`: workflows\n");
        assert_eq!(notes.new, [item(true, "A store")]);
        assert!(notes.fixes.is_empty());
        assert_eq!(notes.extensions, [row("orkestri.zed", "Zed, in a card."), row("orkestri.n8n", "blocks of `n8n`: workflows")]);
        let fixes = parse("### fixes\n- Terminals open in the folder.");
        assert_eq!((fixes.new.len(), fixes.fixes.len()), (0, 1), "headings in any case");
        assert_eq!(parse("\n\n"), Notes::default());
    }

    #[test]
    fn an_unknown_heading_and_an_extension_without_its_id_stay_readable_under_new() {
        let notes = parse("### Fixes\n- Fixed\n### Thanks\n- To all\n### Extensions\n- More themes in the store\nA paragraph");
        assert_eq!(notes.fixes, [item(true, "Fixed")]);
        assert_eq!(notes.new, [item(false, "### Thanks"), item(true, "To all"), item(true, "More themes in the store"), item(false, "A paragraph")]);
        assert!(notes.extensions.is_empty());
    }

    #[test]
    fn bullets_with_inline_code_keep_it_and_only_extension_bullets_are_rows() {
        let notes = parse("- `orkestri ask` of a `/command`: waits\n- `--raw \"\\n\"` presses Enter\n### Extensions\n- orkestri.jupyter: cells on `ipykernel`");
        assert_eq!(notes.new, [item(true, "`orkestri ask` of a `/command`: waits"), item(true, "`--raw \"\\n\"` presses Enter")]);
        assert_eq!(notes.extensions, [row("orkestri.jupyter", "cells on `ipykernel`")]);
    }

    // BUGS #158: every version has its Portuguese notes, with the same parts, and the app in Portuguese shows them; an
    // update offered by a release made before them shows the English ones.
    #[test]
    fn the_notes_follow_the_apps_language() {
        let (en, pt) = (releases(NOTES), releases(NOTES_PT));
        assert_eq!(en.iter().map(|r| &r.version).collect::<Vec<_>>(), pt.iter().map(|r| &r.version).collect::<Vec<_>>());
        for (e, p) in en.iter().zip(&pt) {
            let (e, p) = (parse(&e.notes), parse(&p.notes));
            assert_eq!((e.new.len(), e.fixes.len(), e.extensions.len()), (p.new.len(), p.fixes.len(), p.extensions.len()));
        }
        let shown = |w: &WhatsNew, english| build(w, english).0.into_iter().find(|r| r.version == "0.1.17").unwrap().notes;
        assert!(shown(&WhatsNew::default(), false).contains("A loja tem duas abas"));
        assert!(shown(&WhatsNew::default(), true).contains("The store has two tabs"));
        let offered = |pt: &str| WhatsNew { version: "9.0.0".into(), notes: "- New".into(), notes_pt: pt.into(), ..Default::default() };
        let notes = |w: &WhatsNew, english| build(w, english).0.into_iter().find(|r| r.version == "9.0.0").unwrap().notes;
        assert_eq!(notes(&offered("- Novo"), false), "- Novo");
        assert_eq!(notes(&offered("- Novo"), true), "- New");
        assert_eq!(notes(&offered(""), false), "- New");
    }

    // RELEASE_NOTES.md is built in: each section is found with its date, and 0.1.11's parts are all there.
    #[test]
    fn the_notes_the_app_carries_are_split_by_version() {
        let all = releases(NOTES);
        let versions: Vec<&str> = all.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(&versions[versions.len() - 3..], ["0.1.11", "0.1.1", "0.1.0"]);
        let r = all.iter().find(|r| r.version == "0.1.11").unwrap();
        assert_eq!(r.date, "2026-11-20");
        let notes = parse(&r.notes);
        assert!(!notes.new.is_empty() && !notes.fixes.is_empty());
        assert!(notes.extensions.iter().any(|(id, _)| id == "orkestri.duck-mode"));
        assert!(notes.new.iter().chain(&notes.fixes).all(|i| i.bullet), "{notes:?}");
        let old = parse(&all.iter().find(|r| r.version == "0.1.0").unwrap().notes);
        assert_eq!(old.new.len(), 2);
        assert!(old.new[1].text.ends_with("Your data stays where it is."));
    }

    #[test]
    fn dates_read_as_people_write_them() {
        assert_eq!(day("2026-11-20", false), "20 de novembro de 2026");
        assert_eq!(day("2026-11-20", true), "November 20, 2026");
        assert_eq!(day("soon", true), "soon");
    }

    // The card is the same in both themes: its text and each part's heading read on it (AA, 4.5:1).
    #[test]
    fn the_card_text_reads() {
        fn luminance(c: Color32) -> f32 {
            let l = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
        }
        let contrast = |a: Color32| (luminance(a) + 0.05) / (luminance(CARD) + 0.05);
        for ink in [INK, LAVENDER, MAGENTA, FIX, EXT] {
            assert!(contrast(ink) >= 4.5, "{ink:?}: {}", contrast(ink));
        }
    }
}
