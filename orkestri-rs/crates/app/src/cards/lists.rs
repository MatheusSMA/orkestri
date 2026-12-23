// Own (owner request 2026-11-24, BUGS #194, #201): OrkestraAI's list cards, each a module and linkable so an agent
// manages it (`orkestri card read|write "Card"`, crates/core host/facade.rs `card_op`):
//   tasks      a kanban: { name, columns: [{ id, title, color }], tasks: [{ id, title, description, column }] }
//   checklist  { name, items: [{ id, text, done }] }: "1 de 2" and a bar that grows as items are ticked
//   calendar   { name, events: [{ id, title, date "YYYY-MM-DD", time "HH:MM" | null, end, endDate, location, color, notes,
//              calendar }], calendars, view, focus }: day, week, month and year (calendar_view.rs, BUGS #392)
// Every change is a node.patch of the whole list (the card is small; an agent writes it whole too).
// Own (owner request 2026-11-24, BUGS #210): the calendar also shows a Google Calendar, read from its secret address in
// iCal format (Google Calendar > Settings > the calendar > "Secret address in iCal format"), kept in `googleIcs`; its
// events are fetched (curl) when the card shows and every 15 minutes, kept apart in `googleEvents`, read only.
// ponytail: repeating events (RRULE) show on their first day only; expand them when the owner misses one.
use ork_os::NoWindow;
use super::tools::{self, Bar, pick};
use super::{Ask, Card, Link};
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};
const HEADER: f32 = 28.0;
const COLUMNS: [(&str, &str, &str, &str); 3] = [("todo", "A fazer", "To do", "#7de5ff"), ("doing", "Fazendo", "Doing", "#ffc857"), ("done", "Feito", "Done", "#8ec98e")];
const EVENT_COLORS: [&str; 8] = ["#e8b84a", "#f0883e", "#e5646c", "#f29bc0", "#b6a2ff", "#7cbff0", "#5fd2c2", "#8fd18b"];

fn hex(s: &str) -> Color32 {
    draw::css_color(s).unwrap_or(Color32::GRAY)
}

/// Own (BUGS #246, #251): ink that reads on `c` (the theme's accent or a picked colour).
pub(super) fn ink_on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 150.0 { Color32::from_rgb(0x14, 0x14, 0x18) } else { Color32::WHITE }
}

/// Own (BUGS #246): the checklist's colour (`color`, else the theme's accent) and text size (`fontSize`, else 13).
fn check_style(app: &App, f: &Value) -> (Color32, f32) {
    let accent = f["color"].as_str().and_then(draw::css_color).unwrap_or(app.theme.accent);
    (accent, f["fontSize"].as_f64().map_or(13.0, |s| s.clamp(10.0, 32.0) as f32))
}


/// The size and fields of a new card of `kind`.
pub fn create(kind: &str, app: &App) -> ((f64, f64), Value) {
    match kind {
        "tasks" => ((760.0, 560.0), json!({ "name": pick(app, "Tarefas", "Tasks"),
            "columns": COLUMNS.iter().map(|(id, pt, en, color)| json!({ "id": id, "title": pick(app, pt, en), "color": color })).collect::<Vec<_>>(), "tasks": [] })),
        "checklist" => ((380.0, 420.0), json!({ "name": "Checklist", "items": [] })),
        "uptime" => ((440.0, 380.0), json!({ "name": "Uptime", "url": "", "status": null })), // Own (BUGS #398)
        _ => ((1100.0, 720.0), json!({ "name": pick(app, "Calendário", "Calendar"), "events": [] })),
    }
}

pub fn glyph(kind: &str) -> &'static str {
    match kind {
        "tasks" => "square-kanban",
        "checklist" => "list-checks",
        "uptime" => "radio-tower",
        _ => "calendar",
    }
}

fn patch(app: &mut App, workspace: &str, node: &Value, fields: Value) {
    let kind = node["content"]["kind"].as_str().unwrap_or_default();
    let _ = app.store.change("node.patch", workspace, vec![node["id"].clone(), json!({ "content": { "kind": kind, "patch": fields } })]);
}

/// BUGS #492: a kanban is dynamic unless set, a checklist fixed.
fn grows(app: &App, card: &Card) -> bool {
    super::grows(app, card, card.node["content"]["kind"] == "tasks")
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let kind = card.node["content"]["kind"].as_str().unwrap_or_default();
    let f = card.node["content"][kind].clone();
    // The title bar: the kind's glyph in its colour, the name, the close button at the right.
    let mid = r.top() + HEADER / 2.0 * z;
    let tint = if kind == "checklist" { check_style(app, &f).0 } else { t.accent }; // Own (BUGS #251): the theme's
    app.glyphs.paint(ui, glyph(kind), Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, tint);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, f["name"].as_str().unwrap_or_default(), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some((r.width() - 140.0 * z).max(0.0)));
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, card.node["id"].as_str().unwrap_or_default());
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + HEADER * z), r.max);
    match kind {
        "tasks" => tasks(app, ui, card, &f, body, z),
        "checklist" => checklist(app, ui, card, &f, body, z, close.left()),
        "uptime" => uptime(app, ui, card, &f, body, z),
        _ => calendar(app, ui, card, &f, body, z),
    }
}

/// A one-line field drawn at `rect`; Enter answers its text (and empties it), Escape empties it.
fn field(app: &App, ui: &mut Ui, id: Id, rect: Rect, hint: &str, z: f32) -> Option<String> {
    field_with(app, ui, id, rect, hint, z, &[]).0
}

/// `field` whose text may hold files (BUGS #292): `sizes` from `inline_sizes`; answers also its galley and where it is.
fn field_with(app: &App, ui: &mut Ui, id: Id, rect: Rect, hint: &str, z: f32, sizes: &[(char, f32)]) -> (Option<String>, std::sync::Arc<egui::Galley>, Pos2) {
    let t = app.theme;
    let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let font = egui::FontId::new(13.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0);
    let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, width: f32| ui.fonts_mut(|f| f.layout_job(inline_job(buffer.as_str(), sizes, &font, t.fg, width, z)));
    let edit = egui::TextEdit::singleline(&mut text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
        .font(font.clone()).text_color(t.fg).desired_width(rect.width()).char_limit(400).layouter(&mut layouter);
    let output = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| edit.show(ui)).inner;
    let (galley, at) = (output.galley.clone(), output.galley_pos);
    let response = output.response.response;
    if text.is_empty() {
        draw::text(ui, rect.left(), rect.top(), rect.height(), hint, sans(13.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(rect.width()));
    }
    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let answer = (enter && !text.trim().is_empty()).then(|| text.trim().to_owned());
    if enter || ui.input(|i| i.key_pressed(egui::Key::Escape)) && response.has_focus() {
        text.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, text));
    if enter {
        response.request_focus();
    }
    (answer, galley, at)
}

// ---- files in a checklist item's text (BUGS #292) -------------------------------------------------------------------
// Own (owner request 2026-11-25): a file sits in an item's text where it was pasted, as in the message bar: file n of the
// item's `files` is the character U+E000 + n there, laid out as wide as its thumbnail (a picture) or chip (another
// file), and drawn over. A file no character names shows at the text's end.

use crate::cards::terminal::composer::{mark, marked};

/// The height of a picture in the text.
const INLINE: f32 = 18.0;

/// The text with a character for every file it does not name yet, at its end.
fn with_marks(text: &str, files: usize) -> String {
    let mut out = text.to_owned();
    out.extend((0..files).map(mark).filter(|m| !text.contains(*m)));
    out
}

/// The files `text` still names, in their order there, and the text renumbered to them.
fn kept(text: &str, files: &[String]) -> (String, Vec<String>) {
    let (mut out, mut kept) = (String::new(), Vec::<String>::new());
    for c in text.chars() {
        match marked(c) {
            Some(n) if n < files.len() => {
                let i = kept.iter().position(|f| *f == files[n]).unwrap_or_else(|| { kept.push(files[n].clone()); kept.len() - 1 });
                out.push(mark(i));
            }
            Some(_) => {}
            None => out.push(c),
        }
    }
    (out, kept)
}

/// The width a file takes in the text (`k` the zoom).
fn inline_width(app: &mut App, ui: &Ui, path: &str, k: f32) -> f32 {
    match is_picture(path).then(|| crate::cards::terminal::composer::picture(app, ui, path)).flatten() {
        Some((_, size)) => (INLINE * (size.x / size.y.max(1.0)).clamp(0.5, 3.0) + 4.0) * k,
        None => draw::width(ui, path.rsplit(['\\', '/']).next().unwrap_or_default(), sans(11.0 * k, 600.0)).min(140.0 * k) + 39.0 * k,
    }
}

/// The font size that makes each file's character as wide as the file is drawn.
fn inline_sizes(app: &mut App, ui: &Ui, files: &[String], family: &egui::FontFamily, k: f32) -> Vec<(char, f32)> {
    files.iter().enumerate().map(|(n, path)| {
        let w = inline_width(app, ui, path, k);
        let unit = ui.fonts_mut(|f| f.glyph_width(&egui::FontId::new(100.0, family.clone()), mark(n))).max(1.0);
        (mark(n), 100.0 * w / unit)
    }).collect()
}

/// The text laid out with its files' characters at their sizes, not seen (`inline_files` draws the files over them).
fn inline_job(text: &str, sizes: &[(char, f32)], font: &egui::FontId, color: Color32, wrap: f32, k: f32) -> egui::text::LayoutJob {
    let format = egui::TextFormat { font_id: font.clone(), color, ..Default::default() };
    let mut job = egui::text::LayoutJob::default();
    let mut from = 0;
    for (b, c) in text.char_indices() {
        let Some((_, size)) = sizes.iter().find(|(m, _)| *m == c) else { continue };
        job.append(&text[from..b], 0.0, format.clone());
        let line_height = Some((font.size * 1.3).max((INLINE + 6.0) * k));
        job.append(&text[b..b + c.len_utf8()], 0.0, egui::TextFormat { font_id: egui::FontId::new(*size, font.family.clone()), color: Color32::TRANSPARENT, line_height, ..format.clone() });
        from = b + c.len_utf8();
    }
    job.append(&text[from..], 0.0, format);
    job.wrap.max_width = wrap;
    job
}

/// The files of `galley` (laid out by `inline_job`, at `origin`): a picture a thumbnail that grows in, another file a
/// chip with its name. A click shows a picture (`preview_id`) or opens the file; answers the file right-clicked (to take
/// it off) and whether one is under the pointer.
#[allow(clippy::too_many_arguments)]
fn inline_files(app: &mut App, ui: &Ui, galley: &egui::Galley, origin: Pos2, files: &[String], salt: Id, preview_id: Id, k: f32) -> (Option<usize>, bool) {
    let t = app.theme;
    let (mut dropped, mut over) = (None, false);
    let now = ui.input(|i| i.time);
    for placed in &galley.rows {
        let top = origin.y + placed.pos.y;
        for g in &placed.row.glyphs {
            let Some(n) = marked(g.chr).filter(|n| *n < files.len()) else { continue };
            let path = &files[n];
            let picture = is_picture(path).then(|| crate::cards::terminal::composer::picture(app, ui, path)).flatten();
            let h = if picture.is_some() { INLINE } else { 20.0 } * k;
            let full = Rect::from_min_size(Pos2::new(origin.x + placed.pos.x + g.pos.x + 2.0 * k, top + (placed.row.size.y - h) / 2.0), Vec2::new(g.advance_width - 4.0 * k, h));
            let born: f64 = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(salt.with(("born", path)), || now));
            let grow = crate::ui::motion::ease((((now - born) / 0.22) as f32).clamp(0.0, 1.0));
            if grow < 1.0 {
                ui.ctx().request_repaint();
            }
            let r = Rect::from_center_size(full.center(), full.size() * (0.4 + 0.6 * grow));
            match &picture {
                Some((tex, _)) => {
                    ui.painter().add(egui::epaint::RectShape::filled(r.expand(k), draw::radius_of(4.0 * k), t.fg.gamma_multiply(0.15 * grow)));
                    ui.painter().add(egui::epaint::RectShape::filled(r, draw::radius_of(3.0 * k), Color32::WHITE.gamma_multiply(grow)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
                }
                None => {
                    ui.painter().add(egui::epaint::RectShape::new(r, r.height() / 2.0, t.fg.gamma_multiply(0.1), Stroke::new(k, t.fg.gamma_multiply(0.27)), egui::StrokeKind::Inside));
                    if grow >= 1.0 {
                        app.glyphs.paint(ui, "file", Pos2::new(r.left() + 9.33 * k, r.center().y - 5.5 * k), 11.0 * k, 2.0, t.fg_muted);
                        draw::text(ui, r.left() + 24.0 * k, r.center().y - 7.15 * k, 14.3 * k, path.rsplit(['\\', '/']).next().unwrap_or_default(), sans(11.0 * k, 600.0), t.fg, Align2::LEFT_TOP, Some(r.width() - 31.0 * k));
                    }
                }
            }
            let hint = if picture.is_some() { pick(app, "Clique para ver; botão direito para tirar", "Click to see; right-click to remove") } else { pick(app, "Clique para abrir; botão direito para tirar", "Click to open; right-click to remove") };
            let hit = ui.interact(r.intersect(ui.clip_rect()), salt.with(("file", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(hint);
            over |= hit.hovered();
            if hit.clicked() {
                if picture.is_some() {
                    ui.data_mut(|d| d.insert_temp(preview_id, path.clone()));
                } else if !crate::coop::showing() {
                    // Own (BUGS #627): another person may have named it: what would run is shown in its folder, not run,
                    // and a file of another computer's checklist is there, not here.
                    let target = if ork_desktop::attachments::runs(path) { std::path::Path::new(path).parent().map(|p| p.to_string_lossy().into_owned()) } else { Some(path.clone()) };
                    if let Some(target) = target {
                        let _ = crate::desktop_host::open_as_person(&target);
                    }
                }
            }
            if hit.secondary_clicked() {
                dropped = Some(n);
            }
        }
    }
    (dropped, over)
}

/// The text and files without file `n` (its character gone, the others renumbered).
fn without(text: &str, files: &[String], n: usize) -> (String, Vec<String>) {
    let text: String = text.chars().filter(|c| marked(*c) != Some(n)).collect();
    kept(&text, files)
}

/// Puts the characters of files `from..to` into the text of field `field` at its cursor (at the end without one), and
/// the cursor after them; `text` is that field's text.
fn insert_marks(ctx: &egui::Context, field: Id, text: &mut String, from: usize, to: usize) {
    let marks: String = (from..to).map(mark).collect();
    let state = egui::TextEdit::load_state(ctx, field);
    let count = text.chars().count();
    let at = state.as_ref().and_then(|s| s.cursor.char_range()).map_or(count, |r| r.primary.index.0.min(count));
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    text.insert_str(byte, &marks);
    if let Some(mut s) = state {
        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + marks.chars().count()))));
        s.store(ctx, field);
    }
}

// ---- tasks ---------------------------------------------------------------------------------------------------------

fn tasks(app: &mut App, ui: &mut Ui, card: &Card, f: &Value, body: Rect, z: f32) {
    let t = app.theme;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let mut columns: Vec<Value> = f["columns"].as_array().cloned().unwrap_or_default();
    let mut list: Vec<Value> = f["tasks"].as_array().cloned().unwrap_or_default();
    let mut changed = false;
    let mut columns_changed = false;
    // Own (owner request 2026-11-25, BUGS #238): "+ Coluna" in the title bar, left of the close button; the new column
    // opens with its name to type.
    let renaming = Id::NULL.with(("tasks-col-rename", &node));
    let plus = Rect::from_min_size(Pos2::new(body.right() - 58.0 * z, body.top() - HEADER * z + 3.0 * z), Vec2::splat(22.0 * z));
    let plus_hit = ui.interact(plus, Id::NULL.with(("tasks-col-add", &node)), Sense::click()).on_hover_text(pick(app, "Adicionar coluna", "Add column"));
    if plus_hit.hovered() {
        draw::fill(ui, plus, 6.0 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, "plus", plus.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, t.fg_muted);
    if plus_hit.clicked() {
        let cid = ork_core::random_uuid();
        let color = EVENT_COLORS[(columns.len() + 4) % EVENT_COLORS.len()];
        columns.push(json!({ "id": cid, "title": pick(app, "Nova coluna", "New column"), "color": color }));
        columns_changed = true;
        let fid = Id::NULL.with(("tasks-col-name", &node));
        ui.data_mut(|d| { d.insert_temp(renaming, cid); d.insert_temp(fid, String::new()); d.insert_temp(renaming.with("focus"), true); });
    }
    // "+ Adicionar tarefa": into the first column.
    let add = Rect::from_min_size(body.min + Vec2::new(14.0, 10.0) * z, Vec2::new(body.width() - 28.0 * z, 40.0 * z));
    app.glyphs.paint(ui, "plus", Pos2::new(add.left() + 6.0 * z, add.center().y - 8.0 * z), 16.0 * z, 2.0, t.fg_muted);
    let text = Rect::from_min_max(Pos2::new(add.left() + 32.0 * z, add.center().y - 10.0 * z), Pos2::new(add.right(), add.center().y + 10.0 * z));
    if let Some(title) = field(app, ui, Id::NULL.with(("tasks-add", &node)), text, pick(app, "Adicionar tarefa", "Add task"), z) {
        let column = columns.first().map_or(json!("todo"), |c| c["id"].clone());
        list.push(json!({ "id": ork_core::random_uuid(), "title": title, "description": "", "column": column }));
        changed = true;
    }
    ui.painter().hline(body.x_range(), add.bottom() + 8.0 * z, Stroke::new(z, t.border));
    // The columns side by side, a task dragged from one to another.
    let n = columns.len().max(1) as f32;
    let top = add.bottom() + 18.0 * z;
    let gap = 12.0 * z;
    let width = (body.width() - 2.0 * 16.0 * z - gap * (n - 1.0)) / n;
    let drag = Id::NULL.with(("tasks-drag", &node));
    let dragging: Option<String> = ui.data(|d| d.get_temp(drag));
    let pointer = ui.ctx().pointer_latest_pos();
    let mut dropped = None;
    let mut removed = None;
    let mut removed_column: Option<String> = None;
    let mut ghost = None;
    // Own (owner request 2026-12-02, BUGS #477): a task that changes column or row glides there in 0.7 s, tilting on
    // the way, as on the site's kanban video; where each one was drawn is kept per card.
    let now = ui.input(|i| i.time);
    let glide_id = Id::NULL.with(("tasks-glide", &node));
    let mut was: std::collections::HashMap<String, Glide> = ui.data(|d| d.get_temp(glide_id)).unwrap_or_default();
    let mut glides = std::collections::HashMap::new();
    let mut need = top;
    // BUGS #492: fixed (or not on the canvas), each column's tasks scroll under its head, by the wheel over it.
    let scrolls = !grows(app, card) || !super::on_canvas(card);
    // Own (owner request 2026-12-04, BUGS #506): a column's head drags it to another place, dropped on the column the
    // pointer is over; its dot opens the colours.
    let col_drag = Id::NULL.with(("tasks-col-drag", &node));
    let moving: Option<String> = ui.data(|d| d.get_temp(col_drag));
    let last = (columns.len() as isize - 1).max(0);
    let target = moving.as_ref().and(pointer).map(|p| (((p.x - body.left() - 16.0 * z + gap / 2.0) / (width + gap)).floor() as isize).clamp(0, last) as usize);
    let mut moved = None;
    let painting = Id::NULL.with(("tasks-col-color", &node));
    let mut palette = None;
    for (i, column) in columns.clone().iter().enumerate() {
        let c = Rect::from_min_size(Pos2::new(body.left() + 16.0 * z + i as f32 * (width + gap), top), Vec2::new(width, body.bottom() - top - 12.0 * z));
        let over = dragging.is_some() && pointer.is_some_and(|p| c.contains(p));
        draw::fill(ui, c, 12.0 * z, if over { t.accent.gamma_multiply(0.12) } else { t.fg.gamma_multiply(0.035) });
        let id = column["id"].clone();
        let cid = column["id"].as_str().unwrap_or_default().to_owned();
        if target == Some(i) && moving.as_deref() != Some(cid.as_str()) {
            draw::rounded(ui, c, 12.0 * z, Color32::TRANSPARENT, Stroke::new(1.5 * z, t.accent));
        }
        let head = Rect::from_min_size(c.min, Vec2::new(c.width(), 44.0 * z));
        let grip = ui.interact(head, Id::NULL.with(("tasks-col-head", &cid)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        if grip.drag_started() {
            ui.data_mut(|d| d.insert_temp(col_drag, cid.clone()));
        }
        if grip.drag_stopped() {
            moved = target.filter(|&to| to != i).map(|to| (i, to));
        }
        let color = hex(column["color"].as_str().unwrap_or("#999"));
        let mine: Vec<&Value> = list.iter().filter(|x| x["column"] == id).collect();
        let dot = Pos2::new(c.left() + 20.0 * z, c.top() + 26.0 * z);
        ui.painter().circle_filled(dot, 5.0 * z, color);
        let dot_hit = ui.interact(Rect::from_center_size(dot, Vec2::splat(16.0 * z)), Id::NULL.with(("tasks-col-dot", &cid)), Sense::click()).on_hover_text(pick(app, "Mudar a cor", "Change the colour"));
        if dot_hit.hovered() {
            ui.painter().circle_stroke(dot, 7.5 * z, Stroke::new(z, t.fg_muted));
        }
        if dot_hit.clicked() {
            let open = ui.data(|d| d.get_temp::<String>(painting)).as_deref() == Some(cid.as_str());
            ui.data_mut(|d| if open { d.remove::<String>(painting); } else { d.insert_temp(painting, cid.clone()); });
        }
        if ui.data(|d| d.get_temp::<String>(painting)).as_deref() == Some(cid.as_str()) {
            palette = Some((i, dot));
        }
        // Lifted, its head goes with the pointer.
        if moving.as_deref() == Some(cid.as_str()) && let Some(p) = pointer {
            let at = Rect::from_min_size(Pos2::new(p.x - c.width() / 2.0, c.top()), head.size());
            let painter = tools::page_painter(ui, Id::NULL.with(("tasks-col-ghost", &node)));
            tools::shadow(&painter, at, 12.0 * z, 6.0 * z, 18.0 * z, 0.0, Color32::from_black_alpha(90));
            painter.rect(at, 12.0 * z, t.bg_elevated, Stroke::new(1.5 * z, t.accent), egui::StrokeKind::Inside);
            painter.circle_filled(at.min + Vec2::new(20.0, 26.0) * z, 5.0 * z, color);
            let label = column["title"].as_str().unwrap_or_default().to_uppercase();
            let galley = draw::galley(ui, &label, sans(12.0 * z, 700.0), t.fg, Some(c.width() - 100.0 * z));
            painter.galley(at.min + Vec2::new(32.0, 17.0) * z, galley, t.fg);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        // The column's name: a double click renames it (Enter keeps, Escape leaves); its X (while hovered, two or more
        // columns) removes it, its tasks going to the first column left.
        let name_rect = Rect::from_min_size(Pos2::new(c.left() + 32.0 * z, c.top() + 15.0 * z), Vec2::new((c.width() - 100.0 * z).max(10.0), 22.0 * z));
        if ui.data(|d| d.get_temp::<String>(renaming)).as_deref() == Some(cid.as_str()) {
            let fid = Id::NULL.with(("tasks-col-name", &node));
            draw::rounded(ui, name_rect.expand(2.0 * z), 5.0 * z, t.bg, Stroke::new(z, t.accent));
            if ui.data_mut(|d| d.remove_temp::<bool>(renaming.with("focus"))).is_some() {
                ui.memory_mut(|m| m.request_focus(fid));
            }
            if let Some(title) = field(app, ui, fid, name_rect.shrink2(Vec2::new(4.0 * z, 1.0 * z)), column["title"].as_str().unwrap_or_default(), z) {
                columns[i]["title"] = json!(title);
                columns_changed = true;
                ui.data_mut(|d| d.remove::<String>(renaming));
            }
            if ui.input(|inp| inp.key_pressed(egui::Key::Escape)) || ui.memory(|m| !m.has_focus(fid)) && ui.input(|inp| inp.pointer.any_pressed()) && !pointer.is_some_and(|p| name_rect.contains(p)) {
                ui.data_mut(|d| d.remove::<String>(renaming));
            }
        } else {
            let label = column["title"].as_str().unwrap_or_default().to_uppercase();
            draw::text(ui, c.left() + 32.0 * z, c.top() + 17.0 * z, 18.0 * z, &label, sans(12.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(c.width() - 100.0 * z));
            let name_hit = ui.interact(name_rect, Id::NULL.with(("tasks-col-label", &cid)), Sense::click()).on_hover_text(pick(app, "Clique duas vezes para renomear", "Double-click to rename"));
            if name_hit.double_clicked() {
                let fid = Id::NULL.with(("tasks-col-name", &node));
                let before = column["title"].as_str().unwrap_or_default().to_owned();
                ui.data_mut(|d| { d.insert_temp(renaming, cid.clone()); d.insert_temp(fid, before); d.insert_temp(renaming.with("focus"), true); });
            }
        }
        if columns.len() > 1 && dragging.is_none() && moving.is_none() && pointer.is_some_and(|p| head.contains(p)) {
            let x = Rect::from_min_size(Pos2::new(c.right() - 64.0 * z, c.top() + 16.0 * z), Vec2::splat(20.0 * z));
            let hit = ui.interact(x, Id::NULL.with(("tasks-col-x", &cid)), Sense::click()).on_hover_text(pick(app, "Excluir coluna (as tarefas vão para a primeira)", "Delete column (its tasks go to the first)"));
            app.glyphs.paint(ui, "x", x.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if hit.hovered() { t.destructive } else { t.fg_muted });
            if hit.clicked() {
                removed_column = Some(cid.clone());
            }
        }
        let count = Rect::from_min_size(Pos2::new(c.right() - 40.0 * z, c.top() + 14.0 * z), Vec2::new(28.0 * z, 24.0 * z));
        draw::fill(ui, count, 8.0 * z, t.fg.gamma_multiply(0.08));
        ui.painter().text(count.center(), Align2::CENTER_CENTER, mine.len().to_string(), egui::FontId::monospace(11.0 * z), t.fg_muted);
        let lane = Rect::from_min_max(Pos2::new(c.left(), c.top() + 44.0 * z), c.max);
        let scroll_id = Id::NULL.with(("tasks-scroll", &node, &cid));
        let mut offset = if scrolls { ui.data(|d| d.get_temp::<f32>(scroll_id)).unwrap_or(0.0) } else { 0.0 };
        if scrolls && pointer.is_some_and(|p| lane.contains(p)) {
            offset -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let first = c.top() + 52.0 * z;
        let mut y = first - offset;
        let mut lane_ui = ui.new_child(egui::UiBuilder::new().max_rect(lane));
        lane_ui.set_clip_rect(if scrolls { lane.intersect(ui.clip_rect()) } else { ui.clip_rect() });
        let ui = &mut lane_ui;
        if mine.is_empty() {
            let empty = Rect::from_min_size(Pos2::new(c.left() + 14.0 * z, y), Vec2::new(c.width() - 28.0 * z, 96.0 * z));
            ui.painter().extend(egui::Shape::dashed_line(&[empty.left_top(), empty.right_top(), empty.right_bottom(), empty.left_bottom(), empty.left_top()], Stroke::new(z, t.border), 3.0 * z, 3.0 * z));
            draw::text(ui, empty.center().x, empty.center().y - 9.0 * z, 18.0 * z, pick(app, "Arraste cartões para cá", "Drag cards here"), sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
            need = need.max(empty.bottom());
        }
        for (row, task) in mine.into_iter().enumerate() {
            let tid = task["id"].as_str().unwrap_or_default().to_owned();
            let title = task["title"].as_str().unwrap_or_default();
            let wrap = c.width() - 28.0 * z - 36.0 * z;
            let galley = ui.fonts_mut(|fo| fo.layout(title.to_owned(), egui::FontId::new(13.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0), t.fg, wrap.max(10.0)));
            let item = Rect::from_min_size(Pos2::new(c.left() + 12.0 * z, y), Vec2::new(c.width() - 24.0 * z, galley.size().y + 20.0 * z));
            y = item.bottom() + 8.0 * z;
            need = need.max(item.bottom());
            let at = (item.min - body.min) / z;
            let mut g = was.remove(&tid).unwrap_or(Glide { column: cid.clone(), row, at, from: None });
            if g.column != cid || g.row != row {
                (g.column, g.row, g.from) = (cid.clone(), row, Some((g.at, now)));
            }
            let u = g.from.map_or(1.0, |(_, start)| ((now - start) / 0.7) as f32).clamp(0.0, 1.0);
            g.at = match g.from { Some((from, _)) if u < 1.0 => from + (at - from) * crate::ui::motion::ease(u), _ => at };
            if u >= 1.0 { g.from = None; }
            let gliding = g.from.is_some();
            let shown = Rect::from_min_size(body.min + g.at * z, item.size());
            glides.insert(tid.clone(), g);
            let response = ui.interact(item, Id::NULL.with(("task", &tid)), Sense::click_and_drag());
            let lifted = dragging.as_deref() == Some(tid.as_str());
            if gliding && !lifted {
                let bend = (u * std::f32::consts::PI).sin();
                let painter = tools::page_painter(ui, Id::NULL.with(("tasks-glide", &node)));
                tilted(&painter, shown, (4.0 * bend).to_radians(), 1.0 + 0.05 * bend, 9.0 * z, t.bg_elevated, Stroke::new(1.5 * z, t.accent), galley.clone(), Vec2::new(12.0, 10.0) * z, t.fg);
                ui.ctx().request_repaint();
            } else if lifted {
                // Own (owner request 2026-11-25, BUGS #238): the card goes with the pointer; its place stays dashed.
                ui.painter().extend(egui::Shape::dashed_line(&[item.left_top(), item.right_top(), item.right_bottom(), item.left_bottom(), item.left_top()], Stroke::new(z, t.accent.gamma_multiply(0.6)), 3.0 * z, 3.0 * z));
                ghost = Some((item, galley.clone(), response.interact_pointer_pos().or(pointer).map(|p| p - item.min)));
            } else {
                draw::rounded(ui, item, 9.0 * z, t.bg, Stroke::new(z, if response.hovered() { t.accent.gamma_multiply(0.6) } else { t.border }));
                ui.painter().galley(item.min + Vec2::new(12.0, 10.0) * z, galley, t.fg);
            }
            if response.drag_started() {
                ui.data_mut(|d| d.insert_temp(drag, tid.clone()));
            }
            if response.hovered() || lifted {
                let x = Rect::from_min_size(Pos2::new(item.right() - 26.0 * z, item.top() + 6.0 * z), Vec2::splat(20.0 * z));
                let hit = ui.interact(x, Id::NULL.with(("task-x", &tid)), Sense::click()).on_hover_text(pick(app, "Excluir tarefa", "Delete task"));
                app.glyphs.paint(ui, "x", x.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if hit.hovered() { t.destructive } else { t.fg_muted });
                if hit.clicked() {
                    removed = Some(tid.clone());
                }
            }
            // Alt+arrows move the hovered task to the column beside it (OrkestraAI's).
            if response.hovered() {
                let (left, right) = ui.input(|i| (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft), i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight)));
                let to = if left && i > 0 { Some(i - 1) } else if right && i + 1 < columns.len() { Some(i + 1) } else { None };
                if let Some(to) = to {
                    dropped = Some((tid.clone(), columns[to]["id"].clone()));
                }
            }
        }
        if scrolls {
            // Kept within what the tasks take, a thin bar at the right while some are out of sight.
            let (content, room) = (y + offset - first, lane.bottom() - 8.0 * z - first);
            let most = (content - room).max(0.0);
            let offset = offset.clamp(0.0, most);
            ui.data_mut(|d| d.insert_temp(scroll_id, offset));
            if most > 0.0 {
                let h = (lane.height() * room / content).max(24.0 * z);
                let thumb = Rect::from_min_size(Pos2::new(c.right() - 6.0 * z, lane.top() + (lane.height() - h) * offset / most), Vec2::new(3.0 * z, h));
                draw::fill(ui, thumb, 2.0 * z, t.fg.gamma_multiply(0.25));
            }
        }
        if over && ui.input(|i| i.pointer.any_released()) {
            dropped = dragging.clone().map(|d| (d, id.clone()));
        }
    }
    // The colours of a column: the eight of the events, two rows; the one it has ringed. A click outside or Escape closes.
    if let Some((i, dot)) = palette {
        let boxr = near(dot + Vec2::new(-10.0, 12.0) * z, Vec2::new(4.0 * 26.0 + 10.0, 2.0 * 26.0 + 10.0) * z, body.shrink(6.0 * z));
        tools::shadow(ui.painter(), boxr, 10.0 * z, 6.0 * z, 18.0 * z, 0.0, Color32::from_black_alpha(80));
        draw::rounded(ui, boxr, 10.0 * z, t.bg_elevated, Stroke::new(z, t.border));
        let _ = ui.interact(boxr, Id::NULL.with(("tasks-col-palette", &node)), Sense::click_and_drag());
        let current = columns[i]["color"].as_str().unwrap_or_default().to_owned();
        for (k, color) in EVENT_COLORS.iter().enumerate() {
            let r = Rect::from_min_size(boxr.min + Vec2::new(5.0 + (k % 4) as f32 * 26.0, 5.0 + (k / 4) as f32 * 26.0) * z, Vec2::splat(26.0 * z));
            let hit = ui.interact(r, Id::NULL.with(("tasks-col-swatch", &node, k)), Sense::click());
            ui.painter().circle_filled(r.center(), 7.0 * z, hex(color));
            if hit.hovered() || current.eq_ignore_ascii_case(color) {
                ui.painter().circle_stroke(r.center(), 10.0 * z, Stroke::new(1.5 * z, if hit.hovered() { t.fg } else { t.fg_muted }));
            }
            if hit.clicked() {
                columns[i]["color"] = json!(color);
                columns_changed = true;
                ui.data_mut(|d| d.remove::<String>(painting));
            }
        }
        let outside = ui.input(|inp| inp.pointer.any_pressed() && inp.pointer.press_origin().is_some_and(|p| !boxr.contains(p) && p.distance(dot) > 8.0 * z));
        if outside || ui.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            ui.data_mut(|d| d.remove::<String>(painting));
        }
    }
    if let Some((from, to)) = moved {
        let column = columns.remove(from);
        columns.insert(to, column);
        columns_changed = true;
    }
    // The lifted card over everything, where the pointer holds it (the grab point kept for the whole drag).
    if let (Some((item, galley, grab)), Some(p)) = (ghost, pointer) {
        let grab_id = drag.with("grab");
        let grab = ui.data(|d| d.get_temp::<Vec2>(grab_id)).or(grab).unwrap_or(item.size() / 2.0);
        ui.data_mut(|d| d.insert_temp(grab_id, grab));
        let at = Rect::from_min_size(p - grab, item.size());
        let painter = tools::page_painter(ui, Id::NULL.with(("tasks-ghost", &node)));
        tools::shadow(&painter, at, 9.0 * z, 6.0 * z, 18.0 * z, 0.0, Color32::from_black_alpha(90));
        painter.rect(at, 9.0 * z, t.bg_elevated, Stroke::new(1.5 * z, t.accent), egui::StrokeKind::Inside);
        painter.galley(at.min + Vec2::new(12.0, 10.0) * z, galley, t.fg);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        // Dropped, it glides from where the pointer left it.
        if let Some(g) = dragging.as_ref().and_then(|d| glides.get_mut(d)) { g.at = (at.min - body.min) / z; }
    }
    ui.data_mut(|d| d.insert_temp(glide_id, glides));
    // Own (owner report 2026-12-02, BUGS #476): the card grows with its tasks, so the columns' background stays under
    // them; BUGS #492: in the dynamic mode only (the default), and it shrinks too.
    if !scrolls {
        super::fit(app, card, need + 24.0 * z - body.bottom());
    }
    if ui.input(|i| i.pointer.any_released()) {
        ui.data_mut(|d| { d.remove::<String>(drag); d.remove::<Vec2>(drag.with("grab")); d.remove::<String>(col_drag); });
    }
    if let Some(cid) = removed_column {
        columns.retain(|c| c["id"] != cid.as_str());
        let first = columns[0]["id"].clone();
        for task in list.iter_mut().filter(|x| x["column"] == cid.as_str()) {
            task["column"] = first.clone();
        }
        changed = true;
        columns_changed = true;
    }
    if columns_changed {
        patch(app, card.workspace_id, card.node, json!({ "columns": columns, "tasks": list }));
        return;
    }
    if let Some((tid, column)) = dropped
        && let Some(x) = list.iter_mut().find(|x| x["id"] == tid.as_str()).filter(|x| x["column"] != column) {
            x["column"] = column;
            changed = true;
        }
    if let Some(tid) = removed {
        list.retain(|x| x["id"] != tid.as_str());
        changed = true;
    }
    if changed {
        patch(app, card.workspace_id, card.node, json!({ "tasks": list }));
    }
}

/// Where a task of a kanban was last drawn (offset from the body, in card px), in which column and row, and the glide
/// under way (from, start time).
#[derive(Clone)]
struct Glide { column: String, row: usize, at: Vec2, from: Option<(Vec2, f64)> }

/// A task card at `r` turned by `angle` and grown by `scale` about its middle, its text at `text` from its corner.
#[allow(clippy::too_many_arguments)]
fn tilted(painter: &egui::Painter, r: Rect, angle: f32, scale: f32, radius: f32, fill: Color32, stroke: Stroke, galley: std::sync::Arc<egui::Galley>, text: Vec2, ink: Color32) {
    use std::f32::consts::FRAC_PI_2;
    let (c, rot) = (r.center(), egui::emath::Rot2::from_angle(angle));
    let place = |p: Pos2| c + rot * ((p - c) * scale);
    let k = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let corners = [(r.right_bottom() + Vec2::new(-k, -k), 0.0), (r.left_bottom() + Vec2::new(k, -k), FRAC_PI_2), (r.left_top() + Vec2::new(k, k), 2.0 * FRAC_PI_2), (r.right_top() + Vec2::new(-k, k), 3.0 * FRAC_PI_2)];
    let points = corners.iter().flat_map(|&(o, a0)| (0..=6).map(move |j| { let a = a0 + j as f32 / 6.0 * FRAC_PI_2; o + Vec2::new(a.cos(), a.sin()) * k })).map(place).collect();
    painter.add(egui::Shape::convex_polygon(points, fill, stroke));
    painter.add(egui::epaint::TextShape::new(place(r.min + text), galley, ink).with_angle(angle));
}

// ---- checklist -----------------------------------------------------------------------------------------------------

fn is_picture(path: &str) -> bool {
    path.rsplit('.').next().is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&e.to_lowercase().as_str()))
}

fn checklist(app: &mut App, ui: &mut Ui, card: &Card, f: &Value, body: Rect, z: f32, close_left: f32) {
    let t = app.theme;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let mut items: Vec<Value> = f["items"].as_array().cloned().unwrap_or_default();
    let done = items.iter().filter(|i| i["done"] == true).count();
    let (accent, size) = check_style(app, f);
    let mut changed = false;
    // "1 de 2" left of the close button, a bar that grows with the ticked items.
    let count = format!("{done} {} {}", pick(app, "de", "of"), items.len());
    draw::text(ui, close_left - 8.0 * z, body.top() - HEADER * z / 2.0 - 8.0 * z, 16.0 * z, &count, draw::mono(11.0 * z), t.fg_muted, Align2::RIGHT_TOP, None);
    let bar = Rect::from_min_size(body.min + Vec2::new(14.0, 12.0) * z, Vec2::new(body.width() - 28.0 * z, 4.0 * z));
    draw::fill(ui, bar, 2.0 * z, t.fg.gamma_multiply(0.1));
    // Own (owner request 2026-11-25, BUGS #258): the bar grows (and shrinks) to its share in a moment, not at once.
    let share = if items.is_empty() { 0.0 } else { done as f32 / items.len() as f32 };
    let shown = ui.ctx().animate_value_with_time(Id::NULL.with(("check-bar", &node)), share, 0.35);
    if shown > 0.001 {
        let filled = Rect::from_min_size(bar.min, Vec2::new(bar.width() * shown, bar.height()));
        draw::fill(ui, filled, 2.0 * z, accent);
    }
    // Own (owner request 2026-11-25, BUGS #252-#254): the items wrap to the card's width and scroll; a double click on an
    // item's text edits it (Enter keeps, Escape leaves); the X shows while the pointer is anywhere on the row (it used to
    // take the hover from the row, vanish, and come back: it blinked and could not be clicked).
    // Own (owner checklist 2026-11-26): the new item's box grows with what is typed (its last height, up to 6 lines); the
    // list above gives it the room.
    let grow_id = Id::NULL.with(("check-add", &node)).with("height");
    // Kept in card px (BUGS #515): measured in screen px it was the last frame's zoom while the canvas zoomed.
    let grow = (ui.data(|d| d.get_temp::<f32>(grow_id)).unwrap_or(0.0) * z - 20.0 * z).clamp(0.0, 100.0 * z);
    let list = Rect::from_min_max(Pos2::new(body.left() + 14.0 * z, bar.bottom() + 12.0 * z), Pos2::new(body.right() - 8.0 * z, body.bottom() - 90.0 * z - grow));
    let editing_id = Id::NULL.with(("check-editing", &node));
    let editing: Option<String> = ui.data(|d| d.get_temp(editing_id));
    let pointer = ui.ctx().pointer_latest_pos();
    let mut removed = None;
    let mut edited: Option<(String, String, Vec<String>)> = None;
    let mut stop_editing = false;
    let font = egui::FontId::new(size * z, crate::editor::family(ui, crate::editor::SANS, 1).0);
    // Own (owner request 2026-11-25, BUGS #282): an item's pictures, small under its text as in the message bar; a click
    // shows one, a right click takes it off. A picture dropped or pasted (Ctrl+V) on an item goes to it, elsewhere on the
    // card to a new item.
    let preview_id = Id::NULL.with(("check-preview", &node));
    let mut target: Option<String> = editing.clone();
    let mut unpinned: Option<(String, usize)> = None;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    let scrolled = egui::ScrollArea::vertical().id_salt(("check-list", &node)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let width = list.width() - 6.0 * z;
        for item in items.iter_mut() {
            let iid = item["id"].as_str().unwrap_or_default().to_owned();
            let ticked = item["done"] == true;
            let ink = if ticked { t.fg_muted } else { t.fg };
            let side = 20.0 * z * (size / 14.0).max(1.0);
            let text_w = (width - side - 10.0 * z - 26.0 * z).max(20.0);
            // Its files sit in its text (BUGS #292).
            let pics: Vec<String> = item["files"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
            let sizes = inline_sizes(app, ui, &pics, &font.family, z);
            let shown_text = with_marks(item["text"].as_str().unwrap_or_default(), pics.len());
            let fid = Id::NULL.with(("check-edit-field", &iid));
            let typed = editing.as_deref().filter(|e| *e == iid).and_then(|_| ui.data(|d| d.get_temp::<String>(fid)));
            let galley = ui.fonts_mut(|fo| fo.layout_job(inline_job(typed.as_deref().unwrap_or(&shown_text), &sizes, &font, ink, text_w, z)));
            let h = (galley.size().y + 10.0 * z).max(28.0 * z);
            let (row, response) = ui.allocate_exact_size(Vec2::new(width, h + 4.0 * z), Sense::click());
            let row = Rect::from_min_size(row.min, Vec2::new(width, h));
            // Own (owner report 2026-11-25, BUGS #287): the box grows with a big text and sits on its first line's middle
            // (it stayed small at the top: "fonte maior fica desalinhado").
            let line = galley.rows.first().map_or(size * z * 1.2, |r| r.rect().height());
            let mid = (row.top() + 5.0 * z + line / 2.0).max(row.top() + 14.0 * z);
            let tick = Rect::from_center_size(Pos2::new(row.left() + side / 2.0, mid), Vec2::splat(side));
            if ticked {
                draw::rounded(ui, tick, 5.0 * z, accent, Stroke::new(1.5 * z, accent));
                app.glyphs.paint(ui, "check", tick.center() - Vec2::splat(side * 0.35), side * 0.7, 2.5, ink_on(accent));
            } else {
                draw::rounded(ui, tick, 5.0 * z, Color32::TRANSPARENT, Stroke::new(1.5 * z, accent.gamma_multiply(0.55)));
            }
            let text_at = Pos2::new(tick.right() + 10.0 * z, row.top() + 5.0 * z);
            if editing.as_deref() == Some(iid.as_str()) {
                let mut text: String = ui.data(|d| d.get_temp(fid)).unwrap_or_else(|| shown_text.clone());
                // Files pasted while editing go where the cursor is (BUGS #292).
                if let Some(more) = ui.data_mut(|d| d.remove_temp::<Vec<String>>(fid.with("pasted"))) {
                    insert_marks(ui.ctx(), fid.with("edit"), &mut text, pics.len(), pics.len() + more.len());
                    let mut all = pics.clone();
                    all.extend(more);
                    item["files"] = json!(all);
                    changed = true;
                }
                let r = Rect::from_min_size(text_at - Vec2::new(3.0, 3.0) * z, Vec2::new(text_w + 6.0 * z, galley.size().y.max(size * z * 1.3) + 6.0 * z));
                draw::rounded(ui, r, 5.0 * z, t.bg, Stroke::new(z, accent));
                let files: Vec<String> = item["files"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
                let sizes = inline_sizes(app, ui, &files, &font.family, z);
                let (fg, font2) = (t.fg, font.clone());
                let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, width: f32| ui.fonts_mut(|f| f.layout_job(inline_job(buffer.as_str(), &sizes, &font2, fg, width, z)));
                let edit = egui::TextEdit::multiline(&mut text).id(fid.with("edit")).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(font.clone()).text_color(t.fg).desired_width(text_w).desired_rows(1).layouter(&mut layouter);
                let shown = ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(3.0 * z)), |ui| edit.show(ui)).inner;
                let _ = inline_files(app, ui, &shown.galley, shown.galley_pos, &files, fid, preview_id, z);
                let out = shown.response.response;
                // Enter keeps: the field takes it as a new line, which an item never has.
                let enter = text.contains('\n');
                if ui.data_mut(|d| d.remove_temp::<bool>(fid.with("focus"))).unwrap_or(true) {
                    out.request_focus();
                }
                if enter || out.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    let (left, files) = kept(text.trim().replace('\n', " ").as_str(), &files);
                    if !left.trim().is_empty() {
                        edited = Some((iid.clone(), left, files));
                    }
                    stop_editing = true;
                } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    stop_editing = true;
                }
                ui.data_mut(|d| { d.insert_temp(fid, text); d.insert_temp(fid.with("focus"), false); });
                if stop_editing {
                    ui.data_mut(|d| d.remove::<String>(fid));
                }
                continue;
            }
            ui.painter().galley(text_at, galley.clone(), ink);
            let over = pointer.is_some_and(|p| row.contains(p) && list.contains(p));
            if over {
                target = Some(iid.clone());
            }
            let (dropped, on_pic) = inline_files(app, ui, &galley, text_at, &pics, Id::NULL.with(("check-pic", &iid)), preview_id, z);
            if let Some(k) = dropped {
                unpinned = Some((iid.clone(), k));
            }
            if on_pic {
                continue;
            }
            if over {
                let x = Rect::from_min_size(Pos2::new(row.right() - 22.0 * z, tick.center().y - 10.0 * z), Vec2::splat(20.0 * z));
                let on_x = pointer.is_some_and(|p| x.contains(p));
                app.glyphs.paint(ui, "x", x.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if on_x { t.destructive } else { t.fg_muted });
                if on_x {
                    if response.clicked() {
                        removed = Some(iid.clone());
                    }
                    continue;
                }
            }
            if response.double_clicked() {
                // The first click of the two ticked it: the second puts it back as it was.
                ui.data_mut(|d| d.insert_temp(editing_id, iid.clone()));
                item["done"] = json!(!ticked);
                changed = true;
            } else if response.clicked() {
                item["done"] = json!(!ticked);
                changed = true;
            }
        }
    });
    if grows(app, card) {
        // Own (owner report 2026-12-07, BUGS #514): measured against the list's own room, which the new item's box
        // takes as it grows: with few items it went below nothing and the box climbed over the header.
        super::fit(app, card, scrolled.content_size.y - list.height());
    }
    if stop_editing {
        ui.data_mut(|d| d.remove::<String>(editing_id));
    }
    if let Some((iid, k)) = unpinned && let Some(item) = items.iter_mut().find(|i| i["id"] == iid.as_str()) {
        let files: Vec<String> = item["files"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        let (text, files) = without(&with_marks(item["text"].as_str().unwrap_or_default(), files.len()), &files, k);
        item["text"] = json!(text);
        item["files"] = json!(files);
        changed = true;
    }
    // Files dropped or pasted on the card (BUGS #282; any file, owner 2026-11-25): pasted ones (a picture, or files copied
    // in Explorer) only while nothing else has the keyboard.
    let paste_down_id = Id::NULL.with(("check-paste-down", &node));
    // Own (owner report 2026-11-25, BUGS #287): pasted while typing a new item, the files wait for its Enter.
    let add_id = Id::NULL.with(("check-add", &node));
    let pending_id = add_id.with("files");
    let typing_new = ui.memory(|m| m.has_focus(add_id));
    // Own (owner request 2026-11-25, BUGS #290): a text of several lines pasted there is an item a line (only its own line
    // breaks, not where it wraps), the files waiting (a picture pasted with it) on the first.
    let lines: Vec<String> = if typing_new {
        let pasted: Vec<String> = ui.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::Paste(s) if s.contains('\n') => Some(s.clone()), _ => None }).collect());
        if !pasted.is_empty() {
            ui.ctx().input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(s) if s.contains('\n'))));
        }
        pasted.iter().flat_map(|s| s.lines().map(|l| l.trim().to_owned()).collect::<Vec<_>>()).filter(|l| !l.is_empty()).collect()
    } else { vec![] };
    let over = pointer.is_some_and(|p| body.contains(p));
    let mut added = crate::desktop_host::dropped_in(ui.ctx(), body);
    // Own (BUGS #640): the files of a list of another computer go there first, and are its once they have a place there.
    let came: Vec<String> = crate::coop::landed(&node).into_iter().map(|l| l.path).collect();
    if over || typing_new || !added.is_empty() || !came.is_empty() {
        if ui.memory(|m| m.focused().is_none()) || editing.is_some() || typing_new {
            let pasted: Vec<egui::ColorImage> = ui.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::PasteImage(img) => Some((**img).clone()), _ => None }).collect());
            if !pasted.is_empty() {
                ui.ctx().input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::PasteImage(_))));
                added.extend(pasted.iter().filter_map(|img| crate::cards::terminal::composer::save_picture(app, card.workspace_id, img)));
            }
            // Copied files send no event (egui reads only text and pictures): Ctrl+V is read from the keyboard.
            let down = ui.input(|i| i.focused) && crate::desktop_host::os::paste_keys_down();
            if down && !ui.data(|d| d.get_temp::<bool>(paste_down_id).unwrap_or(false)) && pasted.is_empty() {
                added.extend(crate::desktop_host::os::clipboard_files());
            }
            ui.data_mut(|d| d.insert_temp(paste_down_id, down));
        }
        if !added.is_empty() && crate::coop::of(&node).is_some() { crate::coop::hand_to(&node, true, std::mem::take(&mut added), (0.0, 0.0)); }
        added.extend(came);
        if !added.is_empty() && typing_new {
            // In the new item's text where its cursor is (BUGS #292).
            let mut pending: Vec<String> = ui.data(|d| d.get_temp(pending_id)).unwrap_or_default();
            let mut text: String = ui.data(|d| d.get_temp(add_id)).unwrap_or_default();
            insert_marks(ui.ctx(), add_id, &mut text, pending.len(), pending.len() + added.len());
            pending.extend(added);
            ui.data_mut(|d| { d.insert_temp(pending_id, pending); d.insert_temp(add_id, text); });
        } else if let Some(iid) = editing.as_ref().filter(|_| !added.is_empty()) {
            // In the item being edited, where its cursor is (the field takes them next frame).
            let key = Id::NULL.with(("check-edit-field", iid)).with("pasted");
            ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(key).extend(added));
        } else if !added.is_empty() {
            match target.as_ref().and_then(|iid| items.iter_mut().find(|i| i["id"] == iid.as_str())) {
                Some(item) => {
                    if !item["files"].is_array() {
                        item["files"] = json!([]);
                    }
                    item["files"].as_array_mut().unwrap().extend(added.into_iter().map(Value::from));
                }
                None => items.push(json!({ "id": ork_core::random_uuid(), "text": "", "done": false, "files": added })),
            }
            changed = true;
        }
    }
    // The picture clicked, over the card: at most 420 by 300 (the message bar's preview); a click or Esc closes it.
    if let Some(path) = ui.data(|d| d.get_temp::<String>(preview_id)) {
        match crate::cards::terminal::composer::picture(app, ui, &path) {
            Some((tex, size)) => {
                let s = (420.0 / size.x).min(300.0 / size.y);
                let rect = Rect::from_center_size(body.center(), size * s + Vec2::splat(10.66));
                egui::Area::new(preview_id).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
                    ui.set_min_size(rect.size());
                    ui.painter().rect(rect, draw::radius_of(12.0), t.bg, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
                    ui.painter().add(egui::epaint::RectShape::filled(rect.shrink(5.33), draw::radius_of(8.0), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
                });
                // Not the press that opened it: that one is this frame's click.
                let opened_now = ui.input(|i| i.pointer.any_released());
                if !opened_now && ui.input(|i| i.pointer.any_pressed()) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    ui.data_mut(|d| d.remove::<String>(preview_id));
                }
            }
            None => ui.data_mut(|d| d.remove::<String>(preview_id)),
        }
    }
    if let Some((iid, text, files)) = edited
        && let Some(item) = items.iter_mut().find(|i| i["id"] == iid.as_str()) {
            item["text"] = json!(text);
            item["files"] = json!(files);
            changed = true;
        }
    if let Some(iid) = removed {
        items.retain(|i| i["id"] != iid.as_str());
        changed = true;
    }
    // "+ Adicionar um objetivo" in a dashed box at the foot; "Limpar concluídos" under it while something is done.
    let add = Rect::from_min_size(Pos2::new(body.left() + 14.0 * z, body.bottom() - 82.0 * z - grow), Vec2::new(body.width() - 28.0 * z, 38.0 * z + grow));
    ui.painter().extend(egui::Shape::dashed_line(&[add.left_top(), add.right_top(), add.right_bottom(), add.left_bottom(), add.left_top()], Stroke::new(z, t.border), 3.0 * z, 3.0 * z));
    app.glyphs.paint(ui, "plus", Pos2::new(add.left() + 12.0 * z, add.top() + 12.0 * z), 14.0 * z, 2.0, t.fg_muted);
    if !lines.is_empty() {
        let mut files: Vec<String> = ui.data_mut(|d| d.remove_temp(pending_id)).unwrap_or_default();
        for line in lines {
            let mut item = json!({ "id": ork_core::random_uuid(), "text": line, "done": false });
            if !files.is_empty() {
                item["files"] = json!(std::mem::take(&mut files));
            }
            items.push(item);
        }
        changed = true;
    }
    let pending: Vec<String> = ui.data(|d| d.get_temp(pending_id)).unwrap_or_default();
    // The files waiting for the new item sit in its text where they were pasted, as in the message bar (BUGS #292).
    let sizes = inline_sizes(app, ui, &pending, &crate::editor::family(ui, crate::editor::SANS, 0).0, z);
    let text = Rect::from_min_max(Pos2::new(add.left() + 34.0 * z, add.top() + 9.0 * z), Pos2::new(add.right() - 8.0 * z, add.bottom() - 9.0 * z));
    let (typed, galley, at) = field_with(app, ui, add_id, text, pick(app, "Adicionar um objetivo", "Add a goal"), z, &sizes);
    let height = galley.size().y / z;
    if (height - ui.data(|d| d.get_temp::<f32>(grow_id)).unwrap_or(0.0)).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(grow_id, height));
        ui.ctx().request_repaint();
    }
    let (dropped, _) = inline_files(app, ui, &galley, at, &pending, add_id, preview_id, z);
    if let Some(n) = dropped {
        let (text, left) = without(&ui.data(|d| d.get_temp::<String>(add_id)).unwrap_or_default(), &pending, n);
        ui.data_mut(|d| { d.insert_temp(pending_id, left); d.insert_temp(add_id, text); });
    }
    if let Some(typed) = typed {
        let (text, files) = kept(&typed, &pending);
        let mut item = json!({ "id": ork_core::random_uuid(), "text": text, "done": false });
        if !files.is_empty() {
            item["files"] = json!(files);
        }
        ui.data_mut(|d| d.remove::<Vec<String>>(pending_id));
        items.push(item);
        changed = true;
    }
    if items.iter().any(|i| i["done"] == true) {
        let label = pick(app, "Limpar concluídos", "Clear done");
        let w = draw::width(ui, label, sans(12.0 * z, 400.0));
        let clear = Rect::from_min_size(Pos2::new(body.right() - 18.0 * z - w, body.bottom() - 30.0 * z), Vec2::new(w, 18.0 * z));
        let hit = ui.interact(clear, Id::NULL.with(("check-clear", &node)), Sense::click());
        draw::text(ui, clear.left(), clear.top(), 18.0 * z, label, sans(12.0 * z, 400.0), if hit.hovered() { t.fg } else { t.fg_muted }, Align2::LEFT_TOP, None);
        if hit.clicked() {
            items.retain(|i| i["done"] != true);
            changed = true;
        }
    }
    if changed {
        patch(app, card.workspace_id, card.node, json!({ "items": items }));
    }
}

// ---- calendar ------------------------------------------------------------------------------------------------------

use super::calendar_view::{MONTHS_EN, MONTHS_PT};

/// Today in the local time zone: (year, month, day).
fn today() -> (i64, i64, i64) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let local = now + crate::cards::terminal::local_offset_minutes() * 60;
    crate::cards::terminal::civil_from_days(local.div_euclid(86400))
}

static FETCHED: std::sync::Mutex<Vec<(String, Vec<Value>)>> = std::sync::Mutex::new(Vec::new());
/// Own (BUGS #242): a sign-in with Google that came back: (the card, its refresh token or why not).
static SIGNED: std::sync::Mutex<Vec<(String, Result<String, String>)>> = std::sync::Mutex::new(Vec::new());

/// Own (owner request 2026-11-29: "calendário tem tags mas não dá pra dar tags em nada"): a calendar as a chip, its
/// colour's dot and its name, filled when `on`; true when clicked.
fn cal_chip(app: &App, ui: &mut Ui, cal: &Value, on: bool, z: f32) -> bool {
    let t = app.theme;
    let name = cal["name"].as_str().unwrap_or_default();
    let font = sans(11.0 * z, 500.0);
    let (r, hit) = ui.allocate_exact_size(Vec2::new(draw::width(ui, name, font) + 26.0 * z, 20.0 * z), Sense::click());
    let color = cal["color"].as_str().and_then(draw::css_color).unwrap_or(t.accent);
    let fill = if on { color.gamma_multiply(0.3) } else { Color32::TRANSPARENT };
    draw::rounded(ui, r, 10.0 * z, fill, Stroke::new(z, if on || hit.hovered() { color } else { t.border }));
    ui.painter().circle_filled(Pos2::new(r.left() + 10.0 * z, r.center().y), 4.0 * z, color);
    draw::text(ui, r.left() + 18.0 * z, r.top() + 3.0 * z, 14.0 * z, name, font, t.fg, Align2::LEFT_TOP, None);
    hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Own (owner request 2026-11-25, BUGS #266): a box of `size` opened at `at` (what was clicked: its top left under it,
/// or its right edge for a button at the right), kept inside `bounds`.
fn near(at: Pos2, size: Vec2, bounds: Rect) -> Rect {
    let x = at.x.min(bounds.right() - size.x).max(bounds.left());
    let below = at.y + size.y <= bounds.bottom();
    let y = if below { at.y } else { (at.y - size.y - 24.0).max(bounds.top()) };
    Rect::from_min_size(Pos2::new(x, y.min(bounds.bottom() - size.y).max(bounds.top())), size)
}

/// Own (BUGS #263): events of the card made in Google: (the card, the event's id here, its Google id or why not).
static PUSHED: std::sync::Mutex<Vec<(String, String, Result<String, String>)>> = std::sync::Mutex::new(Vec::new());

/// Own (BUGS #242): the OAuth client of the person's Google Cloud project, from the preferences.
fn google_client(app: &App) -> Option<(String, String)> {
    let p = &app.store.state.preferences;
    let own = p["googleClientId"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_owned)
        .and_then(|id| Some((id, p["googleClientSecret"].as_str().and_then(crate::gateway::open)?)));
    // Own (BUGS #264): else Orkestri's own client, built in: the person only signs in.
    own.or_else(|| Some((option_env!("ORK_GOOGLE_CLIENT_ID")?.to_owned(), option_env!("ORK_GOOGLE_CLIENT_SECRET")?.to_owned())))
}

/// The events of an iCal text (Google's secret address): { id, title, date, time | null, color, google: true }.
fn ical_events(text: &str) -> Vec<Value> {
    // Lines go on in the next ones that start with a space or a tab (RFC 5545 folding).
    let mut lines: Vec<String> = vec![];
    for raw in text.lines() {
        match raw.strip_prefix([' ', '\t']) {
            Some(rest) if !lines.is_empty() => lines.last_mut().unwrap().push_str(rest),
            _ => lines.push(raw.trim_end_matches('\r').to_owned()),
        }
    }
    let offset = crate::cards::terminal::local_offset_minutes();
    let mut out = vec![];
    let (mut inside, mut title, mut start, mut uid) = (false, String::new(), String::new(), String::new());
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let key = name.split(';').next().unwrap_or_default();
        match key {
            "BEGIN" if value == "VEVENT" => { inside = true; title.clear(); start.clear(); uid.clear(); }
            "SUMMARY" if inside => title = value.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\\\", "\\"),
            "UID" if inside => uid = value.to_owned(),
            "DTSTART" if inside => start = value.to_owned(),
            "END" if value == "VEVENT" && inside => {
                inside = false;
                let digits: String = start.chars().filter(char::is_ascii_digit).collect();
                if digits.len() < 8 { continue; }
                let n = |a: usize, b: usize| digits.get(a..b).and_then(|d| d.parse::<i64>().ok()).unwrap_or(0);
                let (mut day, mut minutes) = (crate::cards::terminal::days_from_civil(n(0, 4), n(4, 6), n(6, 8)), None);
                if digits.len() >= 12 {
                    let mut m = n(8, 10) * 60 + n(10, 12);
                    if start.ends_with('Z') { m += offset; } // UTC: to this computer's time
                    day += m.div_euclid(1440);
                    minutes = Some(m.rem_euclid(1440));
                }
                let (y, mo, d) = crate::cards::terminal::civil_from_days(day);
                out.push(json!({ "id": format!("g-{uid}"), "title": title, "date": format!("{y:04}-{mo:02}-{d:02}"),
                    "time": minutes.map(|m| format!("{:02}:{:02}", m / 60, m % 60)), "color": "#7cbff0", "google": true }));
            }
            _ => {}
        }
    }
    out
}

/// Own (owner request 2026-11-25, BUGS #278): "Entrar na reunião" opens the meeting in a portal card beside the calendar
/// (the camera and microphone asked on the card); a portal already on that meeting is shown instead.
fn meeting_portal(app: &mut App, card: &Card, url: &str) {
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id) else { return };
    let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
    if let Some(id) = nodes.iter().find(|n| n["content"]["portal"]["url"] == url).and_then(|n| n["id"].as_str()) {
        app.canvas.reveal = Some(id.to_owned());
        return;
    }
    let id = ork_core::random_uuid();
    let ((w, h), fields) = super::portal::create(&app.store.state.preferences, &json!({ "id": id, "name": "Meet", "url": url }));
    let f = &card.node["frame"];
    let (x, y) = (f["x"].as_f64().unwrap_or(0.0) + f["width"].as_f64().unwrap_or(0.0) + 40.0, f["y"].as_f64().unwrap_or(0.0));
    let z = nodes.iter().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let at = ork_store::iso_now();
    let node = json!({ "id": id, "frame": { "x": x.round(), "y": y.round(), "width": w, "height": h }, "zIndex": z, "isLocked": false, "isRedacted": false,
        "groupId": null, "createdAt": at, "lastModifiedAt": at, "content": { "kind": "portal", "portal": fields } });
    if app.store.change("node.create", card.workspace_id, vec![node]).is_ok() {
        app.canvas.reveal = Some(id);
    }
}

fn calendar(app: &mut App, ui: &mut Ui, card: &Card, f: &Value, body: Rect, z: f32) {
    let t = app.theme;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let english = pick(app, "pt", "en") == "en";
    let (ty, tm, td) = today();
    let mut events: Vec<Value> = f["events"].as_array().cloned().unwrap_or_default();
    let mut changed = false;
    // Google's events: fetched now and then on a thread of their own, kept in the card when they arrive.
    let ics = f["googleIcs"].as_str().unwrap_or_default().to_owned();
    let arrived = { let mut all = FETCHED.lock().unwrap(); all.iter().position(|(n, _)| *n == node).map(|i| all.remove(i).1) };
    if let Some(got) = arrived {
        patch(app, card.workspace_id, card.node, json!({ "googleEvents": got }));
    }
    let now = ui.input(|i| i.time);
    let last_id = Id::NULL.with(("cal-google-at", &node));
    let last: f64 = ui.data(|d| d.get_temp(last_id)).unwrap_or(f64::NEG_INFINITY);
    let note_id = Id::NULL.with(("cal-google-note", &node));
    // Own (BUGS #242): a sign-in that came back keeps its token (sealed) and reads the events at once.
    let signed = { let mut all = SIGNED.lock().unwrap(); all.iter().position(|(n, _)| *n == node).map(|i| all.remove(i).1) };
    match signed {
        Some(Ok(refresh)) => {
            if let Some(sealed) = crate::gateway::seal(&refresh) {
                // Own (owner report 2026-11-25, BUGS #280: "não salva o login feito, zera depois que fecha"): the sign-in is
                // the profile's too, so a calendar closed and made again (or another one) is still signed in.
                let _ = app.store.call("preferences.set", vec![json!({ "googleRefresh": sealed })]);
                patch(app, card.workspace_id, card.node, json!({ "googleRefresh": sealed, "googleIcs": null }));
                ui.data_mut(|d| { d.remove::<f64>(last_id); d.remove::<String>(note_id); });
            }
        }
        Some(Err(e)) => ui.data_mut(|d| { d.insert_temp(note_id, e); }),
        None => {}
    }
    // A card without its own sign-in (and not linked by iCal) takes the profile's (BUGS #280).
    if let Some(own) = f["googleRefresh"].as_str().filter(|_| app.store.state.preferences["googleRefresh"].is_null()) {
        let _ = app.store.call("preferences.set", vec![json!({ "googleRefresh": own })]); // a sign-in from before #280
    }
    let profile = app.store.state.preferences["googleRefresh"].as_str().filter(|_| ics.is_empty());
    let refresh = f["googleRefresh"].as_str().or(profile).and_then(crate::gateway::open);
    if now - last > 900.0 && let (Some(refresh), Some((client, secret))) = (refresh.clone(), google_client(app)) {
        ui.data_mut(|d| d.insert_temp(last_id, now));
        let day = |k: i64| { let (y, m, d) = crate::cards::terminal::civil_from_days(crate::cards::terminal::days_from_civil(ty, tm, td) + k); format!("{y:04}-{m:02}-{d:02}") };
        let (node, from, to, ctx) = (node.clone(), day(-62), day(370), ui.ctx().clone());
        std::thread::spawn(move || {
            match crate::google::events(&client, &secret, &refresh, &from, &to) {
                Ok(got) => FETCHED.lock().unwrap().push((node, got)),
                Err(e) => SIGNED.lock().unwrap().push((node, Err(e))),
            }
            ctx.request_repaint();
        });
    } else if refresh.is_none() && ics.starts_with("https://") && now - last > 900.0 {
        ui.data_mut(|d| d.insert_temp(last_id, now));
        let (node, ics) = (node.clone(), ics.clone());
        std::thread::spawn(move || {
            let out = std::process::Command::new(ork_os::system_tool("curl")).args(["-sSL", "--max-time", "20", &ics]).no_window().output();
            if let Some(o) = out.ok().filter(|o| o.status.success()) {
                FETCHED.lock().unwrap().push((node, ical_events(&String::from_utf8_lossy(&o.stdout))));
            }
        });
    }
    // Own (owner request 2026-11-25, BUGS #263): signed in, an event made on the card (by the person or a linked agent with
    // `orkestri card write`) is made in Google too; it keeps its Google id (`gid`), and Google's copy is not shown twice.
    let pushed: Vec<(String, Result<String, String>)> = { let mut all = PUSHED.lock().unwrap(); let mine: Vec<_> = all.iter().filter(|(n, _, _)| *n == node).map(|(_, e, r)| (e.clone(), r.clone())).collect(); all.retain(|(n, _, _)| *n != node); mine };
    for (eid, result) in pushed {
        match result {
            Ok(gid) => if let Some(e) = events.iter_mut().find(|e| e["id"] == eid.as_str()) { e["gid"] = json!(gid); changed = true; },
            Err(e) => ui.data_mut(|d| { d.insert_temp(note_id, if e.contains("insufficient") || e.contains("scope") { pick(app, "Entre com Google de novo para gravar eventos na agenda", "Sign in with Google again to write events").to_owned() } else { e }); }),
        }
    }
    if let (Some(refresh), Some((client, secret))) = (refresh.clone(), google_client(app)) {
        let sending = Id::NULL.with(("cal-pushing", &node));
        let mut asked: Vec<String> = ui.data(|d| d.get_temp(sending)).unwrap_or_default();
        let fresh: Vec<Value> = events.iter().filter(|e| e["gid"].is_null() && e["google"] != true && !asked.contains(&e["id"].as_str().unwrap_or_default().to_owned())).cloned().collect();
        for e in &fresh {
            let eid = e["id"].as_str().unwrap_or_default().to_owned();
            asked.push(eid.clone());
            let (event, node, client, secret, refresh, ctx) = (e.clone(), node.clone(), client.clone(), secret.clone(), refresh.clone(), ui.ctx().clone());
            let offset = crate::cards::terminal::local_offset_minutes();
            std::thread::spawn(move || {
                let got = crate::google::insert(&client, &secret, &refresh, &event, offset);
                PUSHED.lock().unwrap().push((node, eid, got));
                ctx.request_repaint();
            });
        }
        ui.data_mut(|d| d.insert_temp(sending, asked));
    }
    crate::crashlog::at("calendar: head");
    let gids: Vec<String> = events.iter().filter_map(|e| e["gid"].as_str().map(|g| format!("g-{g}"))).collect();
    let google: Vec<Value> = f["googleEvents"].as_array().cloned().unwrap_or_default().into_iter().filter(|e| !gids.iter().any(|g| e["id"] == g.as_str())).collect();
    // Own (owner request 2026-11-29, BUGS #392): the reference's layout. Top: + Novo and the Google link at the left, the
    // views (Dia, Semana, Mês, Ano) in the middle, the search at the right; under them the title and ‹ Hoje ›; the
    // calendars and a small month at the left, the search's results at the right.
    use super::calendar_view as cv;
    let today_n = crate::cards::terminal::days_from_civil(ty, tm, td);
    // The view and the day shown (not stored); an agent's `card write` of `view` or `focus` shows that.
    let state_id = Id::NULL.with(("cal-state", &node));
    let by_card = (f["view"].as_str().unwrap_or("month").to_owned(), f["focus"].as_str().unwrap_or_default().to_owned());
    let (mut view, mut focus, seen): (String, i64, (String, String)) = ui.data(|d| d.get_temp(state_id)).unwrap_or(("month".into(), today_n, (String::new(), String::new())));
    if seen != by_card {
        if cv::VIEWS.contains(&by_card.0.as_str()) {
            view = by_card.0.clone();
        }
        if let Some(d) = cv::day_of(&by_card.1) {
            focus = d;
        }
    }
    let linked = !ics.is_empty() || refresh.is_some();
    let mut cals = cv::calendars(app, f);
    if linked || !google.is_empty() {
        cals.push(json!({ "id": "google", "name": "Google", "color": "#7cbff0", "hidden": f["googleHidden"] == true }));
    }
    let evs = cv::shown(&events, &google, &cals);
    let zs = z * (f["fontSize"].as_f64().unwrap_or(11.0) as f32 / 11.0);
    let c = cv::Cal { node: &node, z, zs, english, today: today_n };
    let mut asked = cv::Asked::default();
    // Row 1: + Novo, the Google link.
    let row = body.top() + 8.0 * z;
    let new_label = pick(app, "Novo", "New");
    let new_r = Rect::from_min_size(Pos2::new(body.left() + 14.0 * z, row), Vec2::new(draw::width(ui, new_label, sans(12.0, 600.0)) * z + 40.0 * z, 26.0 * z));
    let new_hit = ui.interact(new_r, Id::NULL.with(("cal", &node, "new")), Sense::click());
    draw::fill(ui, new_r, 13.0 * z, t.accent);
    app.glyphs.paint(ui, "plus", Pos2::new(new_r.left() + 9.0 * z, new_r.center().y - 6.5 * z), 13.0 * z, 2.0, ink_on(t.accent));
    draw::text(ui, new_r.left() + 26.0 * z, new_r.top() + 4.0 * z, 18.0 * z, new_label, sans(12.0 * z, 600.0), ink_on(t.accent), Align2::LEFT_TOP, None);
    let g_r = Rect::from_min_size(Pos2::new(new_r.right() + 6.0 * z, row), Vec2::splat(26.0 * z));
    let g_hit = ui.interact(g_r, Id::NULL.with(("cal", &node, "google")), Sense::click());
    if g_hit.hovered() {
        draw::fill(ui, g_r, 6.0 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, if linked { "refresh-cw" } else { "link" }, g_r.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, if linked { t.accent } else { t.fg_muted });
    let g_hit = g_hit.on_hover_text(pick(app, "Google Agenda: entrar com Google ou colar o endereço iCal", "Google Calendar: sign in with Google or paste the iCal address"));
    let linking = Id::NULL.with(("cal-linking", &node));
    let setup = Id::NULL.with(("cal-google-setup", &node));
    // Own (owner request 2026-11-25, BUGS #242): the link button's menu: sign in with Google, the iCal address, sign out.
    let menu_key = format!("cal-google:{node}");
    if g_hit.clicked() {
        tools::open_menu(app, &menu_key, Pos2::new(g_r.left(), g_r.bottom() + 4.0));
    }
    let mut rows = vec![crate::menu::Item::row(pick(app, "Entrar com Google", "Sign in with Google").to_owned(), "signin").icon("globe"),
        crate::menu::Item::row(pick(app, "Colar endereço iCal secreto", "Paste the secret iCal address").to_owned(), "ics").icon("link")];
    if linked {
        rows.push(crate::menu::Item::row(pick(app, "Atualizar agora", "Refresh now").to_owned(), "refresh").icon("refresh-cw"));
        rows.push(crate::menu::Item::row(pick(app, "Desconectar Google", "Disconnect Google").to_owned(), "out").danger());
    }
    if option_env!("ORK_GOOGLE_CLIENT_ID").is_none() {
        rows.push(crate::menu::Item::row(pick(app, "Configurar app do Google…", "Set up the Google app…").to_owned(), "setup").icon("settings"));
    }
    match tools::menu(app, ui, &menu_key, &rows) {
        Some("signin") => match google_client(app) {
            Some((client, secret)) => {
                ui.data_mut(|d| d.insert_temp(note_id, pick(app, "Entre no navegador que abriu…", "Sign in in the browser that opened…").to_owned()));
                let (node, ctx) = (node.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let got = crate::google::sign_in(&client, &secret);
                    SIGNED.lock().unwrap().push((node, got));
                    ctx.request_repaint();
                });
            }
            None => ui.data_mut(|d| { d.insert_temp(setup, true); }),
        },
        Some("ics") => ui.data_mut(|d| { d.insert_temp(linking, true); }),
        Some("refresh") => ui.data_mut(|d| { d.remove::<f64>(last_id); }),
        Some("out") => {
            let _ = app.store.call("preferences.set", vec![json!({ "googleRefresh": null })]);
            patch(app, card.workspace_id, card.node, json!({ "googleRefresh": null, "googleIcs": null, "googleEvents": [] }));
            ui.data_mut(|d| d.remove::<String>(note_id));
        }
        Some("setup") => ui.data_mut(|d| { d.insert_temp(setup, true); }),
        _ => {}
    }
    // The views, in the middle.
    let labels = [pick(app, "Dia", "Day"), pick(app, "Semana", "Week"), pick(app, "Mês", "Month"), pick(app, "Ano", "Year")];
    let seg_w = 66.0 * z;
    let seg = Rect::from_center_size(Pos2::new(body.center().x, row + 13.0 * z), Vec2::new(seg_w * 4.0 + 6.0 * z, 28.0 * z));
    draw::fill(ui, seg, 8.0 * z, t.fg.gamma_multiply(0.07));
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(seg.left() + 3.0 * z + i as f32 * seg_w, seg.top() + 3.0 * z), Vec2::new(seg_w, 22.0 * z));
        let on = view == cv::VIEWS[i];
        let hit = ui.interact(r, Id::NULL.with(("cal-view", &node, i)), Sense::click());
        if on {
            draw::fill(ui, r, 6.0 * z, t.fg.gamma_multiply(0.14));
        } else if hit.hovered() {
            draw::fill(ui, r, 6.0 * z, t.fg.gamma_multiply(0.06));
        }
        draw::text(ui, r.center().x, r.top() + 2.0 * z, 18.0 * z, label, sans(13.0 * z, if on { 600.0 } else { 500.0 }), t.fg, Align2::CENTER_TOP, None);
        if hit.clicked() {
            view = cv::VIEWS[i].to_owned();
        }
    }
    // The search, at the right.
    let q_id = Id::NULL.with(("cal-q", &node));
    let search_r = Rect::from_min_max(Pos2::new((body.right() - 14.0 * z - 230.0 * z).max(seg.right() + 10.0 * z), row), Pos2::new(body.right() - 14.0 * z, row + 26.0 * z));
    let mut q: String = ui.data(|d| d.get_temp(q_id)).unwrap_or_default();
    if search_r.width() > 60.0 * z {
        draw::fill(ui, search_r, 7.0 * z, t.fg.gamma_multiply(0.07));
        app.glyphs.paint(ui, "search", Pos2::new(search_r.left() + 9.0 * z, search_r.center().y - 6.5 * z), 13.0 * z, 2.0, t.fg_muted);
        let text_r = Rect::from_min_max(Pos2::new(search_r.left() + 30.0 * z, search_r.top() + 5.0 * z), Pos2::new(search_r.right() - 8.0 * z, search_r.bottom() - 4.0 * z));
        let fid = Id::NULL.with(("cal-q-field", &node));
        let edit = egui::TextEdit::singleline(&mut q).id(fid).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
            .font(egui::FontId::new(13.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0)).text_color(t.fg).desired_width(text_r.width());
        let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(text_r), |ui| ui.add(edit)).inner;
        if q.is_empty() {
            draw::text(ui, text_r.left(), text_r.top() - 1.0 * z, 17.0 * z, pick(app, "Buscar", "Search"), sans(13.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        }
        if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            q.clear();
        }
        ui.data_mut(|d| d.insert_temp(q_id, q.clone()));
    }
    // Row 2: the title, then ‹ Hoje › at the right.
    let row2 = body.top() + 42.0 * z;
    let months = if english { MONTHS_EN } else { MONTHS_PT };
    let (fy, fm, fd) = crate::cards::terminal::civil_from_days(focus);
    let (bold, rest) = match view.as_str() {
        "year" => (fy.to_string(), String::new()),
        "day" if english => (format!("{} {fd}", months[(fm - 1) as usize]), format!(" {fy}")),
        "day" => (format!("{fd} de {}", months[(fm - 1) as usize]), format!(" {fy}")),
        _ => (months[(fm - 1) as usize].to_owned(), format!(" {fy}")),
    };
    let bw = draw::text(ui, body.left() + 16.0 * z, row2, 30.0 * z, &bold, sans(24.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    draw::text(ui, body.left() + 16.0 * z + bw, row2, 30.0 * z, &rest, sans(24.0 * z, 400.0), t.fg, Align2::LEFT_TOP, None);
    let today_label = pick(app, "Hoje", "Today");
    let nav_w = draw::width(ui, today_label, sans(13.0, 500.0)) * z + 20.0 * z;
    let next_r = Rect::from_min_size(Pos2::new(body.right() - 14.0 * z - 28.0 * z, row2 + 2.0 * z), Vec2::new(28.0 * z, 26.0 * z));
    let today_r = Rect::from_min_size(Pos2::new(next_r.left() - nav_w, next_r.top()), Vec2::new(nav_w, 26.0 * z));
    let prev_r = Rect::from_min_size(Pos2::new(today_r.left() - 28.0 * z, next_r.top()), Vec2::new(28.0 * z, 26.0 * z));
    draw::fill(ui, Rect::from_min_max(prev_r.min, next_r.max), 7.0 * z, t.fg.gamma_multiply(0.07));
    let mut moved = 0;
    for (r, key, glyph) in [(prev_r, "prev", Some("chevron-left")), (today_r, "today", None), (next_r, "next", Some("chevron-right"))] {
        let hit = ui.interact(r, Id::NULL.with(("cal", &node, key)), Sense::click());
        if hit.hovered() {
            draw::fill(ui, r, 7.0 * z, t.fg.gamma_multiply(0.07));
        }
        match glyph {
            Some(g) => app.glyphs.paint(ui, g, r.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, t.fg),
            None => { draw::text(ui, r.center().x, r.top() + 4.0 * z, 18.0 * z, today_label, sans(13.0 * z, 500.0), t.fg, Align2::CENTER_TOP, None); }
        }
        if hit.clicked() {
            match key { "prev" => moved = -1, "next" => moved = 1, _ => focus = today_n }
        }
    }
    if moved != 0 {
        let by_months = |by: i64| { let k = fy * 12 + fm - 1 + by; crate::cards::terminal::days_from_civil(k.div_euclid(12), k.rem_euclid(12) + 1, 1) };
        focus = match view.as_str() { "day" => focus + moved, "week" => focus + 7 * moved, "year" => by_months(12 * moved), _ => by_months(moved) };
    }
    // The left column (wide enough): the calendars, the small month at its foot.
    let main_top = body.top() + 80.0 * z;
    let line = Stroke::new(z.max(0.5), t.border);
    ui.painter().hline(body.x_range(), main_top, line);
    let mut content = Rect::from_min_max(Pos2::new(body.left(), main_top + 1.0), body.max);
    if body.width() > 760.0 * z {
        let side = Rect::from_min_max(Pos2::new(body.left(), main_top), Pos2::new(body.left() + 200.0 * z, body.bottom()));
        ui.painter().vline(side.right(), side.y_range(), line);
        let list = Rect::from_min_max(side.min + Vec2::new(16.0, 14.0) * z, side.max - Vec2::new(12.0, 230.0) * z);
        if let Some(id) = cv::calendars_list(app, ui, &c, list, &cals) {
            if id == "google" {
                patch(app, card.workspace_id, card.node, json!({ "googleHidden": f["googleHidden"] != true }));
            } else {
                let own: Vec<Value> = cals.iter().filter(|c| c["id"] != "google").map(|c| { let mut c = c.clone(); if c["id"] == id.as_str() { c["hidden"] = json!(c["hidden"] != true); } c }).collect();
                patch(app, card.workspace_id, card.node, json!({ "calendars": own }));
            }
        }
        let small = Rect::from_min_max(Pos2::new(side.left() + 12.0 * z, side.bottom() - 222.0 * z), Pos2::new(side.right() - 12.0 * z, side.bottom() - 10.0 * z));
        if let (Some(d), _) = cv::mini(app, ui, &c, small, fy, fm, &evs, true, "side") {
            focus = d;
        }
        content.min.x = side.right() + 1.0;
    }
    // The search's results, at the right.
    let found = cv::search(&evs, &q);
    if !q.trim().is_empty() && content.width() > 420.0 * z {
        let res = Rect::from_min_max(Pos2::new(content.right() - (300.0 * z).min(content.width() * 0.4), content.top()), content.max);
        cv::results(app, ui, &c, res, &q, &found, &mut asked);
        content.max.x = res.left();
    }
    let grid = content.shrink2(Vec2::new(2.0 * z, 4.0 * z));
    crate::crashlog::at("calendar: grid");
    match view.as_str() {
        "day" => cv::days(app, ui, &c, grid, focus, 1, &evs, &mut asked),
        "week" => cv::days(app, ui, &c, grid, focus - cv::weekday(focus), 7, &evs, &mut asked),
        "year" => cv::year(app, ui, &c, grid, focus, &evs, &mut asked),
        _ => cv::month(app, ui, &c, grid, focus, &evs, &mut asked),
    }
    let pick_id = Id::NULL.with(("cal-pick", &node));
    let open_id = Id::NULL.with(("cal-open", &node));
    let anchor_id = Id::NULL.with(("cal-anchor", &node));
    let anchor = |ui: &Ui| ui.data(|d| d.get_temp::<Vec2>(anchor_id)).map_or(grid.center(), |v| body.min + v * z);
    let keep_anchor = |ui: &Ui, at: Pos2| ui.data_mut(|d| d.insert_temp(anchor_id, (at - body.min) / z));
    // The day a new event goes to: today with + Novo, or a day (and hour) double-clicked.
    let adding = Id::NULL.with(("cal-adding", &node));
    let just_opened = new_hit.clicked() || asked.add.is_some();
    if new_hit.clicked() {
        keep_anchor(ui, Pos2::new(new_r.left(), new_r.bottom() + 6.0 * z));
        ui.data_mut(|d| d.insert_temp(adding, format!("{ty:04}-{tm:02}-{td:02}")));
    }
    if let Some((day, at, p)) = asked.add {
        keep_anchor(ui, p);
        ui.data_mut(|d| d.insert_temp(adding, cv::ymd(day)));
        if let Some(m) = at {
            ui.data_mut(|d| d.insert_temp(Id::NULL.with(("cal-add", &node)), format!("{:02}:{:02} ", m / 60, m % 60)));
        }
    }
    if let Some((what, p)) = asked.open {
        keep_anchor(ui, p);
        ui.data_mut(|d| d.insert_temp(open_id, what));
    }
    if let Some(id) = asked.delete {
        ui.data_mut(|d| d.insert_temp(pick_id, id));
    }
    if let Some((d, v)) = asked.focus {
        focus = d;
        if let Some(v) = v {
            view = v.to_owned();
        }
    }
    ui.data_mut(|d| d.insert_temp(state_id, (view, focus, by_card)));
    // The calendar a new event goes in: the one picked in its box, else the first one shown.
    let own_cals: Vec<Value> = cals.iter().filter(|c| c["id"] != "google").cloned().collect();
    let picked_cal = Id::NULL.with(("cal-add-cal", &node));
    let new_cal = ui.data(|d| d.get_temp::<String>(picked_cal)).and_then(|id| own_cals.iter().find(|c| c["id"] == id.as_str()).cloned())
        .or_else(|| own_cals.iter().find(|c| c["hidden"] != true).cloned());
    if let Some(eid) = ui.data_mut(|d| d.remove_temp::<String>(pick_id)) {
        events.retain(|e| e["id"] != eid.as_str());
        changed = true;
    }
    // Own (BUGS #265): the event opened (its title, day and time, place, notes, the links to Google and to its meeting;
    // Excluir for the card's own), or a day's whole list. A click outside or Escape closes it.
    if let Some(open) = ui.data(|d| d.get_temp::<String>(open_id)) {
        let all: Vec<Value> = events.iter().chain(google.iter()).cloned().collect();
        let shown: Vec<Value> = match open.split_once(':') {
            Some(("e", id)) => all.iter().filter(|e| e["id"] == id).cloned().collect(),
            Some(("d", day)) => all.iter().filter(|e| e["date"] == day).cloned().collect(),
            _ => vec![],
        };
        if shown.is_empty() {
            ui.data_mut(|d| d.remove::<String>(open_id));
        } else {
            let w = (grid.width() - 24.0 * z).min(360.0 * z);
            let boxr = near(anchor(ui), Vec2::new(w, (grid.height() - 10.0 * z).min(if shown.len() == 1 { 200.0 } else { 300.0 } * z)), body.shrink(6.0 * z));
            tools::shadow(ui.painter(), boxr, 10.0 * z, 6.0 * z, 18.0 * z, 0.0, Color32::from_black_alpha(80));
            draw::rounded(ui, boxr, 10.0 * z, t.bg_elevated, Stroke::new(z, t.border));
            let _ = ui.interact(boxr, Id::NULL.with(("cal-open-box", &node)), Sense::click());
            let close = Rect::from_min_size(Pos2::new(boxr.right() - 28.0 * z, boxr.top() + 6.0 * z), Vec2::splat(22.0 * z));
            let ch = ui.interact(close, Id::NULL.with(("cal-open-x", &node)), Sense::click());
            app.glyphs.paint(ui, "x", close.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, if ch.hovered() { t.fg } else { t.fg_muted });
            let inner = Rect::from_min_max(boxr.min + Vec2::new(14.0, 12.0) * z, boxr.max - Vec2::new(14.0, 10.0) * z);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            child.set_clip_rect(inner.intersect(ui.clip_rect()));
            let (mut delete, mut join, mut retag) = (None, None, None);
            egui::ScrollArea::vertical().id_salt(("cal-open-scroll", &node)).auto_shrink([false, false]).show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0 * z);
                let text = |ui: &mut Ui, s: &str, size: f32, weight: f32, ink: Color32| {
                    ui.add(egui::Label::new(egui::RichText::new(s).font(egui::FontId::new(size * zs, crate::editor::family(ui, crate::editor::SANS, if weight > 500.0 { 1 } else { 0 }).0)).color(ink)).wrap().selectable(true));
                };
                for (i, e) in shown.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(6.0 * z);
                        ui.separator();
                    }
                    let mark = hex(e["color"].as_str().unwrap_or("#e8b84a"));
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0 * z), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 5.0 * z, mark);
                        ui.add_space(6.0 * z);
                        text(ui, e["title"].as_str().unwrap_or_default(), 14.0, 700.0, t.fg);
                    });
                    let when = match (e["time"].as_str(), e["end"].as_str()) {
                        (Some(a), Some(b)) => format!("{} · {a}–{b}", e["date"].as_str().unwrap_or_default()),
                        (Some(a), None) => format!("{} · {a}", e["date"].as_str().unwrap_or_default()),
                        _ => format!("{} · {}", e["date"].as_str().unwrap_or_default(), pick(app, "dia inteiro", "all day")),
                    };
                    text(ui, &when, 11.5, 400.0, t.fg_muted);
                    if let Some(place) = e["location"].as_str().filter(|s| !s.is_empty()) {
                        text(ui, &format!("{} {place}", pick(app, "Local:", "Place:")), 11.5, 400.0, t.fg);
                    }
                    if let Some(notes) = e["notes"].as_str().filter(|s| !s.trim().is_empty()) {
                        let plain: String = notes.replace("<br>", "\n").split('<').map(|p| p.split_once('>').map_or(p, |(_, r)| r)).collect();
                        text(ui, plain.trim(), 11.5, 400.0, t.fg);
                    }
                    // The card's own event goes in another calendar by its chip.
                    if e["google"] != true {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(4.0 * z);
                            for cal in own_cals.iter() {
                                if cal_chip(app, ui, cal, e["calendar"] == cal["id"], z) {
                                    retag = Some((e["id"].clone(), cal.clone()));
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        if let Some(meet) = e["meet"].as_str() {
                            if ui.link(egui::RichText::new(pick(app, "Entrar na reunião", "Join meeting")).size(11.5 * zs).color(t.accent)).clicked() {
                                join = Some(meet.to_owned());
                            }
                            ui.add_space(12.0 * z);
                        }
                        if let Some(link) = e["link"].as_str()
                            && ui.link(egui::RichText::new(pick(app, "Abrir no Google Agenda", "Open in Google Calendar")).size(11.5 * zs).color(t.accent)).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                            }
                        if e["google"] != true && ui.link(egui::RichText::new(pick(app, "Excluir", "Delete")).size(11.5 * zs).color(t.destructive)).clicked() {
                            delete = e["id"].as_str().map(str::to_owned);
                        }
                    });
                }
            });
            if let Some((eid, cal)) = retag
                && let Some(e) = events.iter_mut().find(|e| e["id"] == eid) {
                    e["calendar"] = cal["id"].clone();
                    e["color"] = cal["color"].clone();
                    changed = true;
                }
            if let Some(eid) = delete {
                events.retain(|e| e["id"] != eid.as_str());
                changed = true;
                ui.data_mut(|d| d.remove::<String>(open_id));
            }
            if let Some(url) = join {
                meeting_portal(app, card, &url);
                ui.data_mut(|d| d.remove::<String>(open_id));
            }
            let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.press_origin().is_some_and(|p| !boxr.contains(p)));
            if ch.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) || outside && !ui.ctx().is_being_dragged(Id::NULL) {
                ui.data_mut(|d| d.remove::<String>(open_id));
            }
        }
    }
    // The new event's field over the grid: "HH:MM title" or a title; Enter adds it, Escape leaves.
    if let Some(date) = ui.data(|d| d.get_temp::<String>(adding)) {
        let boxr = near(anchor(ui), Vec2::new(320.0 * z, 104.0 * z), body.shrink(6.0 * z));
        draw::rounded(ui, boxr, 10.0 * z, t.bg, Stroke::new(z, t.accent));
        draw::text(ui, boxr.left() + 14.0 * z, boxr.top() + 10.0 * z, 16.0 * z, &format!("{} {date}", pick(app, "Novo evento em", "New event on")), sans(11.0 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
        let text = Rect::from_min_size(Pos2::new(boxr.left() + 14.0 * z, boxr.top() + 36.0 * z), Vec2::new(boxr.width() - 28.0 * z, 22.0 * z));
        let fid = Id::NULL.with(("cal-add", &node));
        if ui.memory(|mm| mm.focused().is_none()) {
            ui.memory_mut(|mm| mm.request_focus(fid));
        }
        if let Some(title) = field(app, ui, fid, text, pick(app, "09:30 Reunião (Enter)", "09:30 Meeting (Enter)"), z) {
            // "09:30 Title" or "09:30-10:30 Title" (BUGS #392: the end too).
            let clock = |h: &str| h.len() == 5 && h.as_bytes()[2] == b':' && h.replace(':', "").chars().all(|c| c.is_ascii_digit());
            let (time, end, title) = match title.split_once(' ') {
                Some((h, rest)) if clock(h) => (json!(h), Value::Null, rest.to_owned()),
                Some((h, rest)) if h.split_once('-').is_some_and(|(a, b)| clock(a) && clock(b)) => { let (a, b) = h.split_once('-').unwrap(); (json!(a), json!(b), rest.to_owned()) }
                _ => (Value::Null, Value::Null, title),
            };
            let color = new_cal.as_ref().and_then(|c| c["color"].as_str()).unwrap_or(EVENT_COLORS[events.len() % EVENT_COLORS.len()]);
            events.push(json!({ "id": ork_core::random_uuid(), "title": title, "date": date, "time": time, "end": end, "color": color, "calendar": new_cal.as_ref().map(|c| c["id"].clone()), "notes": "" }));
            changed = true;
            ui.data_mut(|d| d.remove::<String>(adding));
        }
        // Its calendar (tag), by chip.
        let row = Rect::from_min_size(Pos2::new(boxr.left() + 14.0 * z, boxr.top() + 68.0 * z), Vec2::new(boxr.width() - 28.0 * z, 24.0 * z));
        let mut chips = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        chips.set_clip_rect(row.intersect(ui.clip_rect()));
        chips.spacing_mut().item_spacing = Vec2::splat(4.0 * z);
        for cal in &own_cals {
            if cal_chip(app, &mut chips, cal, new_cal.as_ref().is_some_and(|c| c["id"] == cal["id"]), z) {
                let id = cal["id"].as_str().unwrap_or_default().to_owned();
                ui.data_mut(|d| d.insert_temp(picked_cal, id));
                ui.memory_mut(|mm| mm.request_focus(fid));
            }
        }
        // Escape or a click outside leaves it (owner request 2026-11-29).
        let outside = !just_opened && ui.input(|i| i.pointer.any_pressed() && i.pointer.latest_pos().is_some_and(|p| !boxr.contains(p)));
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) || outside {
            ui.data_mut(|d| d.remove::<String>(adding));
        }
    }
    // Own (BUGS #242): the OAuth client, once: the Client ID and the Client secret of a "Desktop app" client of the person's
    // Google Cloud project (Calendar API on), each pasted; then the sign-in starts.
    if ui.data(|d| d.get_temp::<bool>(setup)).unwrap_or(false) {
        let boxr = Rect::from_center_size(grid.center(), Vec2::new((grid.width() - 20.0 * z).min(520.0 * z), 196.0 * z));
        draw::rounded(ui, boxr, 10.0 * z, t.bg, Stroke::new(z, t.accent));
        let how = pick(app, "Uma vez: no Google Cloud Console crie um projeto, ative a Google Calendar API, configure a tela de consentimento (você como usuário de teste) e crie uma credencial OAuth do tipo \"App para computador\". Cole aqui o ID e a chave secreta dela.",
            "Once: in the Google Cloud Console make a project, enable the Google Calendar API, set up the consent screen (you as a test user) and make an OAuth client of type \"Desktop app\". Paste its ID and secret here.");
        let galley = ui.fonts_mut(|fo| fo.layout(how.to_owned(), egui::FontId::new(11.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0), t.fg_muted, boxr.width() - 28.0 * z));
        let gh = galley.size().y;
        ui.painter().galley(boxr.min + Vec2::splat(14.0 * z), galley, t.fg_muted);
        let p = app.store.state.preferences.clone();
        let mut y = boxr.top() + 22.0 * z + gh;
        for (key, label, secret) in [("googleClientId", "Client ID", false), ("googleClientSecret", "Client secret", true)] {
            let saved = if secret { p[key].as_str().and_then(crate::gateway::open).is_some() } else { p[key].as_str().is_some_and(|s| !s.is_empty()) };
            draw::text(ui, boxr.left() + 14.0 * z, y + 4.0 * z, 16.0 * z, label, sans(11.0 * z, 600.0), t.fg, Align2::LEFT_TOP, None);
            let shown = if saved { if secret { "••••".to_owned() } else { p[key].as_str().unwrap_or_default().chars().take(28).collect::<String>() + "…" } } else { pick(app, "não definido", "not set").to_owned() };
            draw::text(ui, boxr.left() + 110.0 * z, y + 4.0 * z, 16.0 * z, &shown, draw::mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, Some(boxr.width() - 210.0 * z));
            let b = Rect::from_min_size(Pos2::new(boxr.right() - 84.0 * z, y), Vec2::new(70.0 * z, 24.0 * z));
            let bh = ui.interact(b, Id::NULL.with(("cal-google-paste", &node, key)), Sense::click());
            draw::rounded(ui, b, 6.0 * z, if bh.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
            draw::text(ui, b.center().x, b.top() + 4.0 * z, 16.0 * z, pick(app, "Colar", "Paste"), sans(11.5 * z, 600.0), t.fg, Align2::CENTER_TOP, None);
            if bh.clicked() {
                let text = app.store.call("clipboard.readText", vec![]).ok().and_then(|v| v.as_str().map(|s| s.trim().to_owned())).unwrap_or_default();
                let fits = if secret { text.len() >= 10 && text.len() <= 200 && !text.contains(char::is_whitespace) } else { text.ends_with(".apps.googleusercontent.com") };
                if fits {
                    let value = if secret { crate::gateway::seal(&text) } else { Some(text) };
                    if let Some(v) = value {
                        let _ = app.store.call("preferences.set", vec![json!({ key: v })]);
                    }
                } else {
                    ui.data_mut(|d| d.insert_temp(note_id, if secret { pick(app, "Isso não parece a chave secreta do cliente", "That does not look like the client secret") } else { pick(app, "O Client ID termina com .apps.googleusercontent.com", "The Client ID ends with .apps.googleusercontent.com") }.to_owned()));
                }
            }
            y += 30.0 * z;
        }
        let ready = google_client(app).is_some();
        let go = Rect::from_min_size(Pos2::new(boxr.right() - 170.0 * z, boxr.bottom() - 36.0 * z), Vec2::new(156.0 * z, 26.0 * z));
        let gh = ui.interact(go, Id::NULL.with(("cal-google-go", &node)), Sense::click());
        draw::fill(ui, go, 7.0 * z, if ready { t.accent } else { t.fg.gamma_multiply(0.1) });
        draw::text(ui, go.center().x, go.top() + 5.0 * z, 16.0 * z, pick(app, "Entrar com Google", "Sign in with Google"), sans(12.0 * z, 700.0), if ready { ink_on(t.accent) } else { t.fg_muted }, Align2::CENTER_TOP, None);
        let close = Rect::from_min_size(Pos2::new(go.left() - 80.0 * z, go.top()), Vec2::new(70.0 * z, 26.0 * z));
        let ch = ui.interact(close, Id::NULL.with(("cal-google-close", &node)), Sense::click());
        draw::text(ui, close.center().x, close.top() + 5.0 * z, 16.0 * z, pick(app, "Fechar", "Close"), sans(12.0 * z, 500.0), if ch.hovered() { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if ch.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            ui.data_mut(|d| d.remove::<bool>(setup));
        }
        if gh.clicked() && let Some((client, secret)) = google_client(app) {
            ui.data_mut(|d| { d.remove::<bool>(setup); d.insert_temp(note_id, pick(app, "Entre no navegador que abriu…", "Sign in in the browser that opened…").to_owned()); });
            let (node, ctx) = (node.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let got = crate::google::sign_in(&client, &secret);
                SIGNED.lock().unwrap().push((node, got));
                ctx.request_repaint();
            });
        }
    }
    if let Some(note) = ui.data(|d| d.get_temp::<String>(note_id)) {
        draw::text(ui, body.left() + 14.0 * z, body.bottom() - 18.0 * z, 14.0 * z, &note, sans(10.5 * z, 500.0), t.warning, Align2::LEFT_TOP, Some(body.width() - 28.0 * z));
    }
    // The Google address's field: paste it, Enter keeps it (empty: unlinks), Escape leaves.
    if ui.data(|d| d.get_temp::<bool>(linking)).unwrap_or(false) {
        let boxr = Rect::from_center_size(grid.center(), Vec2::new(380.0 * z, 74.0 * z));
        draw::rounded(ui, boxr, 10.0 * z, t.bg, Stroke::new(z, t.accent));
        draw::text(ui, boxr.left() + 14.0 * z, boxr.top() + 10.0 * z, 16.0 * z, pick(app, "Endereço secreto da Google Agenda (formato iCal)", "Google Calendar secret address (iCal format)"), sans(11.0 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
        let text = Rect::from_min_size(Pos2::new(boxr.left() + 14.0 * z, boxr.top() + 36.0 * z), Vec2::new(boxr.width() - 28.0 * z, 22.0 * z));
        let fid = Id::NULL.with(("cal-ics", &node));
        if ui.memory(|mm| mm.focused().is_none()) {
            ui.memory_mut(|mm| mm.request_focus(fid));
        }
        if let Some(url) = field(app, ui, fid, text, "https://calendar.google.com/calendar/ical/.../basic.ics", z) {
            let url = url.trim().to_owned();
            ui.data_mut(|d| { d.remove::<bool>(linking); d.remove::<f64>(last_id); });
            patch(app, card.workspace_id, card.node, if url.is_empty() { json!({ "googleIcs": null, "googleEvents": [] }) } else { json!({ "googleIcs": url }) });
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            ui.data_mut(|d| d.remove::<bool>(linking));
        }
    }
    if changed {
        patch(app, card.workspace_id, card.node, json!({ "events": events }));
    }
}

#[cfg(test)]
mod inline_tests {
    use super::{kept, mark, with_marks, without};

    // BUGS #292: files sit in an item's text by their characters; a gone character drops its file and the rest renumber.
    #[test]
    fn files_follow_their_characters_in_the_text() {
        let files = vec!["a.png".to_string(), "b.pdf".to_string(), "c.png".to_string()];
        let text = format!("ver {} e {}", mark(2), mark(0));
        assert_eq!(kept(&text, &files), (format!("ver {} e {}", mark(0), mark(1)), vec!["c.png".to_string(), "a.png".to_string()]));
        assert_eq!(with_marks("oi", 2), format!("oi{}{}", mark(0), mark(1)));
        assert_eq!(without(&format!("{}x{}", mark(0), mark(1)), &files[..2], 0), (format!("x{}", mark(0)), vec!["b.pdf".to_string()]));
    }
}

#[cfg(test)]
mod calendar_tests {
    // BUGS #210: Google's iCal: folded lines, a whole day, a time in UTC moved to this computer's time.
    #[test]
    fn google_events_are_read_from_its_ical() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261125\r\nSUMMARY:Feriado\\, longo\r\nUID:a1\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261126T130000Z\r\nSUMMARY:Reuni\r\n \u{e3}o\r\nUID:b2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = super::ical_events(text);
        assert_eq!(events.len(), 2);
        assert_eq!((events[0]["title"].as_str(), events[0]["date"].as_str(), events[0]["time"].is_null()), (Some("Feriado, longo"), Some("2026-11-25"), true));
        assert_eq!(events[1]["title"], "Reunião");
        let minutes = 13 * 60 + super::super::terminal::local_offset_minutes();
        assert_eq!(events[1]["time"], format!("{:02}:{:02}", minutes.rem_euclid(1440) / 60, minutes.rem_euclid(1440) % 60));
    }
}


// ---- uptime ---------------------------------------------------------------------------------------------------------
// Own (owner request 2026-11-29, BUGS #398): "Uptime Kuma ... pra ver o site, a IA se ela tá funcionando", "pode ser só
// um GET do card": the card reads an Uptime Kuma status page from outside (the Kuma installed on the server):
// `<base>/api/status-page/<slug>` (its monitors) and `<base>/api/status-page/heartbeat/<slug>` (their beats and 24 h
// uptime), every minute, on a thread. Fields: { name, url (the status page, `https://…/status/<slug>`), status:
// { monitors: [{ id, name, status (1 up, 0 down, 2 pending, 3 maintenance), ping, uptime24, msg, beats: [status…] }],
// checkedAt, error } }. A monitor that goes down is told (a notification). Linked agents read it (`card read`).

static UPTIME: std::sync::Mutex<Vec<(String, Value)>> = std::sync::Mutex::new(Vec::new());

/// The status page at `url`, read now: its monitors, or why not.
fn uptime_fetch(url: &str) -> Value {
    let Some((base, slug)) = url.trim().trim_end_matches('/').rsplit_once("/status/") else {
        return json!({ "error": "O endereço é o da página de status: https://…/status/<nome>" });
    };
    let get = |path: String| -> Result<Value, String> {
        let out = std::process::Command::new(ork_os::system_tool("curl")).args(["-sSL", "--max-time", "15", &format!("{base}{path}")]).no_window().output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        serde_json::from_slice(&out.stdout).map_err(|_| "a resposta não é a de um Uptime Kuma".to_owned())
    };
    let (page, beats) = match (get(format!("/api/status-page/{slug}")), get(format!("/api/status-page/heartbeat/{slug}"))) {
        (Ok(p), Ok(b)) => (p, b),
        (Err(e), _) | (_, Err(e)) => return json!({ "error": e, "checkedAt": ork_store::iso_now() }),
    };
    let monitors: Vec<Value> = page["publicGroupList"].as_array().into_iter().flatten().flat_map(|g| g["monitorList"].as_array().cloned().unwrap_or_default()).map(|m| {
        let id = m["id"].as_i64().unwrap_or_default();
        let list: Vec<Value> = beats["heartbeatList"][id.to_string()].as_array().cloned().unwrap_or_default();
        let last = list.last().cloned().unwrap_or(Value::Null);
        json!({ "id": id, "name": m["name"], "status": last["status"], "ping": last["ping"], "msg": last["msg"],
            "uptime24": beats["uptimeList"][format!("{id}_24")], "beats": list.iter().rev().take(40).rev().map(|b| b["status"].clone()).collect::<Vec<_>>() })
    }).collect();
    json!({ "monitors": monitors, "checkedAt": ork_store::iso_now() })
}

fn uptime(app: &mut App, ui: &mut Ui, card: &Card, f: &Value, body: Rect, z: f32) {
    let t = app.theme;
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let url = f["url"].as_str().unwrap_or_default().trim().to_owned();
    // What arrived: kept in the card; a monitor that was up and is now down is told.
    let arrived = { let mut all = UPTIME.lock().unwrap(); all.iter().position(|(n, _)| *n == node).map(|i| all.remove(i).1) };
    if let Some(got) = arrived {
        for m in got["monitors"].as_array().into_iter().flatten().filter(|m| m["status"] == 0) {
            let before = f["status"]["monitors"].as_array().and_then(|l| l.iter().find(|o| o["id"] == m["id"]).cloned());
            if before.is_some_and(|b| b["status"] == 1) {
                let note = json!({ "title": format!("{} caiu", m["name"].as_str().unwrap_or("Monitor")), "subtitle": f["name"].as_str().unwrap_or("Uptime"),
                    "body": m["msg"].as_str().unwrap_or_default(), "workspaceId": card.workspace_id });
                let _ = crate::desktop_host::os::notify(&note);
                crate::notifications::posted(app, &note);
            }
        }
        patch(app, card.workspace_id, card.node, json!({ "status": got }));
    }
    let editing_id = Id::NULL.with(("uptime-editing", &node));
    let editing = url.is_empty() || ui.data(|d| d.get_temp::<bool>(editing_id)).unwrap_or(false);
    if editing {
        draw::text(ui, body.left() + 14.0 * z, body.top() + 14.0 * z, 18.0 * z, pick(app, "Página de status do Uptime Kuma", "Uptime Kuma status page"), sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, None);
        let r = Rect::from_min_size(Pos2::new(body.left() + 14.0 * z, body.top() + 40.0 * z), Vec2::new(body.width() - 28.0 * z, 22.0 * z));
        draw::rounded(ui, r.expand(5.0 * z), 6.0 * z, t.bg, Stroke::new(z, t.border));
        if let Some(text) = field(app, ui, Id::NULL.with(("uptime-url", &node)), r, "https://monitor.seusite.com/status/formify", z) {
            patch(app, card.workspace_id, card.node, json!({ "url": text.trim(), "status": null }));
            ui.data_mut(|d| { d.remove::<bool>(editing_id); d.remove::<f64>(Id::NULL.with(("uptime-at", &node))); });
        }
        draw::text(ui, body.left() + 14.0 * z, body.top() + 74.0 * z, 16.0 * z, pick(app, "Cole o endereço e tecle Enter. O card lê de fora: nada é instalado aqui.", "Paste the address and press Enter. The card reads from outside: nothing is installed here."), sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(body.width() - 28.0 * z));
        return;
    }
    // Read every minute (and at once when the address changed).
    let now = ui.input(|i| i.time);
    let at_id = Id::NULL.with(("uptime-at", &node));
    if now - ui.data(|d| d.get_temp::<f64>(at_id)).unwrap_or(f64::NEG_INFINITY) > 60.0 {
        ui.data_mut(|d| d.insert_temp(at_id, now));
        let (node, url, ctx) = (node.clone(), url.clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            let got = uptime_fetch(&url);
            UPTIME.lock().unwrap().push((node, got));
            ctx.request_repaint();
        });
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(5));
    // The head: the page's address, refresh and change.
    let row = body.top() + 10.0 * z;
    let short = url.split("://").nth(1).unwrap_or(&url).to_owned();
    draw::text(ui, body.left() + 14.0 * z, row + 3.0 * z, 18.0 * z, &short, sans(11.0 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(body.width() - 90.0 * z));
    for (i, (glyph, key)) in [("refresh-cw", "refresh"), ("pencil", "edit")].iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(body.right() - (34.0 + 28.0 * i as f32) * z, row), Vec2::splat(24.0 * z));
        let hit = ui.interact(r, Id::NULL.with(("uptime-btn", &node, *key)), Sense::click());
        if hit.hovered() {
            draw::fill(ui, r, 6.0 * z, t.bg_hover);
        }
        app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(6.5 * z), 13.0 * z, 2.0, t.fg_muted);
        if hit.clicked() {
            match *key { "refresh" => ui.data_mut(|d| { d.remove::<f64>(at_id); }), _ => ui.data_mut(|d| { d.insert_temp(editing_id, true); }) }
        }
    }
    let status = &f["status"];
    if let Some(e) = status["error"].as_str() {
        draw::text(ui, body.left() + 14.0 * z, row + 34.0 * z, 16.0 * z, e, sans(11.5 * z, 500.0), t.destructive, Align2::LEFT_TOP, Some(body.width() - 28.0 * z));
        return;
    }
    let monitors = status["monitors"].as_array().cloned().unwrap_or_default();
    if monitors.is_empty() {
        draw::text(ui, body.left() + 14.0 * z, row + 34.0 * z, 16.0 * z, pick(app, "Lendo a página de status…", "Reading the status page…"), sans(11.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        return;
    }
    let ink = |s: &Value| match s.as_i64() { Some(1) => Color32::from_rgb(0x4c, 0xc3, 0x8a), Some(0) => t.destructive, Some(2) => t.warning, Some(3) => Color32::from_rgb(0x5b, 0x8d, 0xef), _ => t.fg_muted };
    let down = monitors.iter().filter(|m| m["status"] == 0).count();
    let summary = if down == 0 { pick(app, "Tudo no ar", "All up").to_owned() } else { format!("{down} {}", pick(app, "fora do ar", "down")) };
    draw::text(ui, body.left() + 14.0 * z, row + 26.0 * z, 22.0 * z, &summary, sans(15.0 * z, 700.0), if down == 0 { Color32::from_rgb(0x4c, 0xc3, 0x8a) } else { t.destructive }, Align2::LEFT_TOP, None);
    let mut y = row + 58.0 * z;
    for m in &monitors {
        if y + 40.0 * z > body.bottom() {
            break;
        }
        ui.painter().circle_filled(Pos2::new(body.left() + 20.0 * z, y + 9.0 * z), 5.0 * z, ink(&m["status"]));
        draw::text(ui, body.left() + 32.0 * z, y, 18.0 * z, m["name"].as_str().unwrap_or_default(), sans(12.5 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(body.width() * 0.5));
        let mut facts = vec![];
        if let Some(u) = m["uptime24"].as_f64() { facts.push(format!("{:.1}% 24h", u * 100.0)); }
        if let Some(p) = m["ping"].as_f64() { facts.push(format!("{p:.0} ms")); }
        draw::text(ui, body.right() - 14.0 * z, y, 18.0 * z, &facts.join(" · "), sans(11.0 * z, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
        // The last beats, oldest at the left.
        let beats = m["beats"].as_array().cloned().unwrap_or_default();
        let w = (body.width() - 46.0 * z) / 40.0;
        for (i, b) in beats.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(body.left() + 32.0 * z + i as f32 * w, y + 21.0 * z), Vec2::new((w - 1.5 * z).max(1.0), 9.0 * z));
            draw::fill(ui, r, 2.0 * z, ink(b));
        }
        if m["status"] == 0 && let Some(msg) = m["msg"].as_str().filter(|s| !s.is_empty()) {
            ui.interact(Rect::from_min_size(Pos2::new(body.left() + 14.0 * z, y), Vec2::new(body.width() - 28.0 * z, 32.0 * z)), Id::NULL.with(("uptime-msg", &node, m["id"].as_i64())), Sense::hover()).on_hover_text(msg);
        }
        y += 40.0 * z;
    }
}

// ---- reminders -----------------------------------------------------------------------------------------------------

/// Minutes before a timed event its reminder comes.
const REMIND_MIN: i64 = 10;

/// The reminders due now among `events` (the card's and Google's): (its key, title, "HH:MM"), for the events that start
/// in the next REMIND_MIN minutes, `now` being this computer's minutes since 1970 in its own time.
pub fn due(events: &[Value], now: i64) -> Vec<(String, String, String)> {
    events.iter().filter_map(|e| {
        let (date, time) = (e["date"].as_str()?, e["time"].as_str()?);
        let n = |s: &str, a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
        let start = crate::cards::terminal::days_from_civil(n(date, 0, 4)?, n(date, 5, 7)?, n(date, 8, 10)?) * 1440 + n(time, 0, 2)? * 60 + n(time, 3, 5)?;
        (start >= now && start - now <= REMIND_MIN).then(|| (format!("{}|{date}|{time}", e["id"].as_str().unwrap_or_default()), e["title"].as_str().unwrap_or_default().to_owned(), time.to_owned()))
    }).collect()
}

/// Own (owner request 2026-11-25, BUGS #267): every calendar card of every workspace reminds of its timed events
/// REMIND_MIN minutes before they start, once each: a notification of Windows and one in Orkestri's list. Checked every
/// 20 s from the frame.
pub fn remind(app: &mut App) {
    static LAST: std::sync::Mutex<(f64, Vec<String>)> = std::sync::Mutex::new((0.0, Vec::new()));
    let now_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    {
        let mut last = LAST.lock().unwrap();
        if now_s - last.0 < 20.0 {
            return;
        }
        last.0 = now_s;
    }
    let now = (now_s as i64) / 60 + crate::cards::terminal::local_offset_minutes();
    let mut due_now = vec![];
    for w in &app.store.state.workspaces {
        for n in w["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "calendar") {
            let f = &n["content"]["calendar"];
            let all: Vec<Value> = f["events"].as_array().into_iter().flatten().chain(f["googleEvents"].as_array().into_iter().flatten()).cloned().collect();
            due_now.extend(due(&all, now).into_iter().map(|d| (d, w["id"].as_str().unwrap_or_default().to_owned(), f["name"].as_str().unwrap_or("Calendário").to_owned())));
        }
    }
    let mut last = LAST.lock().unwrap();
    for ((key, title, time), workspace, card) in due_now {
        if last.1.contains(&key) {
            continue;
        }
        last.1.push(key);
        let note = json!({ "title": title, "subtitle": format!("{} {time}", pick(app, "Às", "At")), "body": card, "workspaceId": workspace });
        let _ = crate::desktop_host::os::notify(&note);
        crate::notifications::posted(app, &note);
    }
    let keep = last.1.len().saturating_sub(500);
    last.1.drain(..keep);
}

#[cfg(test)]
mod remind_tests {
    // BUGS #267: an event 10 minutes away (or less) is due; one later, one past and a whole-day one are not.
    #[test]
    fn events_starting_soon_are_due() {
        let day = super::super::terminal::days_from_civil(2026, 11, 26) * 1440;
        let now = day + 9 * 60 + 52; // 09:52
        let events = vec![serde_json::json!({ "id": "a", "title": "Daily", "date": "2026-11-26", "time": "10:00" }),
            serde_json::json!({ "id": "b", "title": "Depois", "date": "2026-11-26", "time": "10:30" }),
            serde_json::json!({ "id": "c", "title": "Antes", "date": "2026-11-26", "time": "09:00" }),
            serde_json::json!({ "id": "d", "title": "Feriado", "date": "2026-11-26", "time": null })];
        let due = super::due(&events, now);
        assert_eq!(due, vec![("a|2026-11-26|10:00".to_string(), "Daily".to_string(), "10:00".to_string())]);
    }
}

// ---- tool bar ------------------------------------------------------------------------------------------------------

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let styled = card.node["content"]["kind"] == "checklist";
    let f = card.node["content"]["checklist"].clone();
    // Own (BUGS #281): the calendar's text size in its bar too.
    let calendar = (card.node["content"]["kind"] == "calendar").then(|| card.node["content"]["calendar"]["fontSize"].as_i64().unwrap_or(11));
    let mut change = None;
    let grow = matches!(card.node["content"]["kind"].as_str(), Some("tasks" | "checklist")).then(|| grows(app, card));
    tools::pill(app, ui, slot, |app, ui, bar: &mut Bar| tools_of(app, ui, &node, &links, connecting, styled.then_some(&f), calendar, grow, &mut change, bar));

    slot.links = links;
    // Own (owner request 2026-11-25, BUGS #246, #270): the checklist's text size and colour are in its bar itself.
    if let Some(f) = change {
        patch(app, card.workspace_id, card.node, f);
    }
}

#[allow(clippy::too_many_arguments)]
fn tools_of(app: &mut App, ui: &mut Ui, node: &str, links: &[Link], connecting: bool, styled: Option<&Value>, calendar: Option<i64>, grow: Option<bool>, change: &mut Option<Value>, bar: &mut Bar) -> Option<Ask> {
    let mut ask = bar.link_tools(app, ui, node, links, connecting);
    bar.separator(app, ui);
    // Own (owner request 2026-12-02, BUGS #492): dynamic (grows with what it holds) or fixed (scrolls).
    if let Some(on) = grow {
        if bar.grow(app, ui, on) {
            *change = Some(json!({ "grow": !on }));
        }
        bar.separator(app, ui);
    }
    if let Some(size) = calendar {
        let limits = crate::cards::number_drag::Limits { step: 1, min: 9, max: 24 };
        if let Some(size) = bar.size(app, ui, Id::NULL.with(("calendar-size", node)), size, limits) {
            *change = Some(json!({ "fontSize": size }));
        }
        bar.separator(app, ui);
    }
    if let Some(f) = styled {
        let (_, size) = check_style(app, f);
        let limits = crate::cards::number_drag::Limits { step: 1, min: 10, max: 32 };
        if let Some(size) = bar.size(app, ui, Id::NULL.with(("check-size", node)), size as i64, limits) {
            *change = Some(json!({ "fontSize": size }));
        }
        bar.separator(app, ui);
        let own = f["color"].as_str();
        if bar.swatch(app, ui, app.theme.accent, own.is_none(), pick(app, "Cor do tema", "Theme colour")) {
            *change = Some(json!({ "color": null }));
        }
        let names = [("Âmbar", "Amber"), ("Laranja", "Orange"), ("Vermelho", "Red"), ("Rosa", "Pink"), ("Roxo", "Purple"), ("Azul", "Blue"), ("Turquesa", "Teal"), ("Verde", "Green")];
        for (c, (pt, en)) in EVENT_COLORS.iter().zip(names) {
            if bar.swatch(app, ui, hex(c), own == Some(*c), pick(app, pt, en)) {
                *change = Some(json!({ "color": c }));
            }
        }
        bar.separator(app, ui);
    }
    if bar.trash(app, ui, pick(app, "Excluir", "Delete")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    ask
}
