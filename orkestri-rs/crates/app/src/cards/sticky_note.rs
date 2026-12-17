// ui/src/cards/NoteCard.jsx and the note rules of ui/styles/cards.css: the text of one note file, edited in place,
// stored 400 ms after the typing stops and at once when the card closes (editor.rs `frame`).
// Entry points: `paint` (the strip's contents and the text), `toolbar` (the tools of a selected note, in the pill the
// canvas draws: `paint: false` only measures; answers the width and what the canvas must do), `colors` (the paper and
// ink of a note: the canvas paints the paper of the frame and the strip with them), `title`, `header_height` (16).
// Also used by note_stack.rs: `body`, `toolbar_of`.
// ponytail: "Inserir Imagem" is drawn unavailable (the window has no file picker yet); "Renomear nota" opens the
// rename box only as a field in place of the name of the strip (the centred box of NoteCard.jsx belongs with the
// dialogs of the shell).
use super::tools::{self, At, Bar, pick};
use super::{Ask, Link};
use super::number_drag;
use super::Card;
use crate::{App, draw, editor};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Ui, Vec2};
use serde_json::{Value, json};

/// Own (owner request 2026-11-24, BUGS #193): OrkestraAI's note: a title bar of 28 with its tools, a Markdown bar.
pub const HEADER: f32 = 28.0;
/// The papers of a note and their ink: the first nine are the box's (OrkestraAI's), the rest are older notes' papers.
pub const COLORS: [(&str, u32, u32, &str, &str); 15] = [
    ("yellow", 0xefcd72, 0x2c230b, "Amarelo", "Yellow"), ("peach", 0xf2b089, 0x2c230b, "Pêssego", "Peach"), ("red", 0xf0a7b4, 0x2c230b, "Vermelho", "Red"),
    ("purple", 0xc7b6f6, 0x2c230b, "Roxo", "Purple"), ("blue", 0xa7d0f3, 0x2c230b, "Azul", "Blue"), ("green", 0xa9dfc0, 0x2c230b, "Verde", "Green"),
    ("lime", 0xd3e48f, 0x2c230b, "Lima", "Lime"), ("neutral", 0xe8e2d5, 0x2c230b, "Neutro", "Neutral"), ("glass", 0x1c1c20, 0xededf0, "Vidro", "Glass"),
    ("pink", 0xf8bbd0, 0x880e4f, "Rosa", "Pink"), ("orange", 0xffe0b2, 0xe65100, "Laranja", "Orange"), ("white", 0xffffff, 0x333333, "Branco", "White"),
    ("charcoal", 0x2d2d2d, 0xffffff, "Carvão", "Charcoal"), ("slate", 0x37474f, 0xffffff, "Ardósia", "Slate"), ("midnight", 0x1a237e, 0xffffff, "Meia-noite", "Midnight"),
];
/// The papers the style box offers.
const PAPERS: usize = 9;
/// The three faces of the style box (stored as `noteFont`), the font each draws with, and its sizes P, M, G in px.
const FACES: [(&str, &str, &str, &str, [f32; 3]); 3] = [
    ("hand", "Segoe Print", "À mão", "Hand", [17.0, 21.0, 27.0]),
    ("sans", editor::SANS, "Texto", "Text", [12.0, 13.5, 16.0]),
    ("mono", editor::NOTE_FONT, "Mono", "Mono", [11.5, 12.5, 14.5]),
];
/// The sizes of the style box (stored as `noteSize`).
const SIZES: [(&str, &str, &str); 3] = [("s", "P", "S"), ("m", "M", "M"), ("l", "G", "L")];

/// The font and size a note is drawn with: its face and size of the style box, or (an older note) its own font and px.
fn face_of(note: &Value) -> (Option<&'static str>, Option<String>, f32) {
    match FACES.iter().find(|f| note["noteFont"] == f.0) {
        Some(f) => {
            let size = SIZES.iter().position(|s| note["noteSize"] == s.0).unwrap_or(1);
            (Some(f.1), None, note["noteFontSize"].as_f64().map_or(f.4[size], |s| s as f32))
        }
        None => (None, note["fontName"].as_str().map(str::to_owned), note["fontSize"].as_f64().unwrap_or(14.0) as f32),
    }
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The paper and ink of a note, and whether its strip is lighter than the paper (the three dark papers) instead of
/// darker. A colour of the person's own is the paper with the default ink.
pub fn colors(note: &Value) -> (Color32, Color32, bool) {
    if let Some(custom) = note["customColor"].as_str().and_then(draw::css_color) {
        return (custom, rgb(0x5d4037), false);
    }
    let name = note["color"].as_str().unwrap_or("yellow");
    let (_, paper, ink, _, _) = COLORS.iter().find(|c| c.0 == name).copied().unwrap_or(COLORS[0]);
    (rgb(paper), rgb(ink), matches!(name, "charcoal" | "slate" | "midnight" | "glass"))
}

/// The strip's colour: the paper under a tint of black at .03, or of white at .05 on the dark papers (OrkestraAI's
/// title bar is the paper, a dashed rule under it).
pub fn strip_color(note: &Value) -> Color32 {
    let (paper, _, dark) = colors(note);
    let (tint, a) = if dark { (255.0, 0.05) } else { (0.0, 0.03) };
    let m = |c: u8| (c as f32 * (1.0 - a) + tint * a).round() as u8;
    Color32::from_rgb(m(paper.r()), m(paper.g()), m(paper.b()))
}

fn external(note: &Value) -> bool {
    note["storageMode"]["kind"] == "external"
}

fn name_of(file: &str) -> &str {
    file.strip_suffix(".md").or_else(|| file.strip_suffix(".MD")).unwrap_or(file)
}

/// noteCard.title: a file moved out of the app shows its name, a note the person named its name; one not named shows
/// the first thing written in it (Own, owner request 2026-11-19: NoteCard.jsx shows nothing there), kept as `autoName`.
pub fn title(node: &Value) -> String {
    let note = &node["content"]["stickyNote"];
    if note["hasCustomName"] == true || external(note) { name_of(note["fileName"].as_str().unwrap_or_default()).to_owned() } else { note["autoName"].as_str().unwrap_or_default().to_owned() }
}

/// The name a note takes from its text: its first line with words, without the marks that start a line (heading,
/// quote, list, task) or the emphasis and code marks, at most 60 characters.
pub fn auto_name(text: &str) -> String {
    let Some(line) = text.lines().map(str::trim).find(|l| l.chars().any(char::is_alphanumeric)) else { return String::new() };
    let mut rest = line.trim_start_matches(['#', '>', ' ', '\t']);
    loop {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let next = if let Some(r) = rest.strip_prefix(['-', '*', '+']).filter(|r| r.starts_with(' ')) {
            r
        } else if let Some(r) = rest.strip_prefix("[ ]").or_else(|| rest.strip_prefix("[x]")).or_else(|| rest.strip_prefix("[X]")) {
            r
        } else if digits > 0 && rest[digits..].starts_with(['.', ')']) {
            &rest[digits + 1..]
        } else {
            break;
        };
        rest = next.trim_start();
    }
    rest.chars().filter(|c| !matches!(c, '*' | '_' | '~' | '`')).collect::<String>().trim().chars().take(60).collect()
}

/// noteCard.create: the fields of a stored note card, as the current data has them (the desktop gives the file name).
pub fn create(app: &App, fields: &Value) -> ((f64, f64), Value) {
    let p = &app.store.state.preferences;
    let size = &p["defaultNoteSize"];
    ((size["width"].as_f64().unwrap_or(260.0), size["height"].as_f64().unwrap_or(220.0)), json!({
        "id": fields["id"], "fileName": "", "text": "", "color": p["defaultStickyNoteColor"].as_str().unwrap_or("yellow"), "customColor": null,
        "fontSize": p["defaultNoteFontSize"].as_f64().unwrap_or(14.0), "fontName": p["defaultNoteFontFamily"], "isPreviewing": false,
        "noteFont": "sans", "noteSize": "m",
        "hasCustomName": false, "isContentLocked": false, "storageMode": { "kind": "managed" } }))
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let at = At::of(card.rect, card.zoom);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    match renaming(ui, &node) {
        None => {
            // A note not named shows the name its text gives as it is typed.
            let live = app.editors.open.get(&node).filter(|e| e.loaded && card.node["content"]["stickyNote"]["hasCustomName"] != true && !external(&card.node["content"]["stickyNote"]));
            let name = live.map(|e| auto_name(&e.text)).unwrap_or_else(|| title(card.node));
            header(app, ui, card.node, at, &name, card.rect.width() / card.zoom)
        }
        Some(mut name) => rename_field(app, ui, card, at, &node, &mut name),
    }
    header_tools(app, ui, card, at, &node);
    // The folded corner: a triangle of the paper 14 % darker, 12 in.
    let (paper, _, _) = colors(&card.node["content"]["stickyNote"]);
    let dark = |c: u8| (c as f32 * 0.86) as u8;
    let fold = Color32::from_rgb(dark(paper.r()), dark(paper.g()), dark(paper.b()));
    let corner = card.rect.right_top();
    ui.painter().add(egui::Shape::convex_polygon(vec![corner - Vec2::new(12.0 * at.z, 0.0), corner, corner + Vec2::new(0.0, 12.0 * at.z)], fold, egui::Stroke::NONE));
    let body_rect = Rect::from_min_max(at.p(0.0, HEADER), card.rect.max);
    body(app, ui, card.workspace_id, card.node, body_rect, card.zoom);
    // Own (owner request 2026-12-02, BUGS #494): a dynamic note takes the height its text needs.
    if super::grows(app, card, false) && let Some(over) = app.editors.open.get(&node).filter(|e| e.loaded).map(|e| e.over) {
        super::fit(app, card, over);
    }
    take_files(app, ui, &node);
}

/// The tools of the title bar, right to left: close, preview, export as PDF, attach, the paper's dot and the palette (the
/// style box: paper, face, size).
fn header_tools(app: &mut App, ui: &mut Ui, card: &Card, at: At, node: &str) {
    let note = &card.node["content"]["stickyNote"];
    let (paper, ink, _) = colors(note);
    let previewing = note["isPreviewing"] == true;
    let mut x = card.rect.width() / at.z - 8.0 - 22.0;
    let mut button = |app: &mut App, ui: &mut Ui, glyph: &str, tip: &str| {
        let r = at.r(x, 3.0, 22.0, 22.0);
        x -= 24.0;
        let response = ui.interact(r, Id::NULL.with(("note-tool", node, glyph.to_owned(), tip.to_owned())), Sense::click()).on_hover_text(tip);
        if response.hovered() {
            draw::fill(ui, r, 6.0 * at.z, ink.gamma_multiply(0.1));
        }
        if !glyph.is_empty() {
            app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(7.0 * at.z), 14.0 * at.z, 2.0, ink.gamma_multiply(0.75));
        }
        response
    };
    if super::shows_x(app) && button(app, ui, "x", pick(app, "Fechar", "Close")).clicked() {
        super::ask_delete(ui, node);
    }
    let eye = if previewing { pick(app, "Editar", "Edit") } else { pick(app, "Visualizar", "Preview") };
    if button(app, ui, if previewing { "eye-off" } else { "eye" }, eye).clicked() {
        patch(app, card.workspace_id, node, json!({ "isPreviewing": !previewing }));
    }
    if button(app, ui, "file-down", pick(app, "Exportar como PDF", "Export as PDF")).clicked() {
        export_pdf(app, node, &title(card.node));
    }
    if button(app, ui, "paperclip", pick(app, "Anexar imagem, PDF ou arquivo", "Attach an image, PDF or file")).clicked() {
        ui.data_mut(|d| d.insert_temp(Id::NULL.with("note-picking"), node.to_owned()));
        app.store.post("composer.pickFiles", vec![]);
    }
    let style = Id::NULL.with(("note-style", node));
    let tip = pick(app, "Papel, fonte e tamanho", "Paper, font and size");
    let dot = button(app, ui, "", tip);
    ui.painter().circle(dot.rect.center(), 7.0 * at.z, paper, egui::Stroke::new(1.5 * at.z, ink.gamma_multiply(0.45)));
    let palette = button(app, ui, "palette", tip);
    if dot.clicked() || palette.clicked() {
        tools::toggle(ui, style, palette.rect.union(dot.rect));
    }
    style_box(app, ui, card.workspace_id, node, note, style);
}

/// The style box under the palette: PAPEL (nine papers), FONTE (À mão, Texto, Mono), TAMANHO (P, M, G).
fn style_box(app: &mut App, ui: &mut Ui, workspace: &str, node: &str, note: &Value, id: Id) {
    let Some(anchor) = tools::opened(ui, id) else { return };
    let t = app.theme;
    // Under the palette, or over it when the window has no room below; inside the window across.
    let window = ui.ctx().content_rect();
    let size = Vec2::new(392.0, 346.0);
    let y = if anchor.bottom() + 6.0 + size.y > window.bottom() - 4.0 { anchor.top() - 6.0 - size.y } else { anchor.bottom() + 6.0 };
    let x = anchor.left().min(window.right() - 4.0 - size.x).max(window.left() + 4.0);
    let rect = Rect::from_min_size(Pos2::new(x, y.max(window.top() + 4.0)), size);
    let chosen = if note["customColor"].is_string() { "" } else { note["color"].as_str().unwrap_or("yellow") }.to_owned();
    let face = note["noteFont"].as_str().unwrap_or("").to_owned();
    let size = if note["noteFontSize"].is_number() { String::new() } else { note["noteSize"].as_str().unwrap_or("m").to_owned() };
    let exact = note["noteFontSize"].as_f64().map(|s| s as f32);
    let labels = [pick(app, "PAPEL", "PAPER"), pick(app, "FONTE", "FONT"), pick(app, "TAMANHO", "SIZE")];
    let english = pick(app, "pt", "en") == "en";
    let picked = tools::floating(app, ui, id, rect, anchor, |_app, ui, r| {
        let mut out = None;
        let label = |ui: &Ui, y: f32, text: &str| {
            tools::text(ui, r.left() + 18.0, r.top() + y, 16.0, text, sans(12.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
        };
        label(ui, 16.0, labels[0]);
        for (i, (name, paper, _, pt, en)) in COLORS.iter().take(PAPERS).enumerate() {
            let c = Pos2::new(r.left() + 34.0 + i as f32 * 40.0, r.top() + 60.0);
            if chosen == *name {
                ui.painter().circle_stroke(c, 16.0, egui::Stroke::new(2.0, t.accent));
            }
            ui.painter().circle(c, 13.0, rgb(*paper), egui::Stroke::new(1.0, Color32::from_black_alpha(0x33)));
            let tip = if english { *en } else { *pt };
            if ui.interact(Rect::from_center_size(c, Vec2::splat(30.0)), ui.scope_id().with(("paper", *name)), Sense::click()).on_hover_text(tip).clicked() {
                out = Some(json!({ "color": name, "customColor": null }));
            }
        }
        let segments = |ui: &mut Ui, y: f32, items: &[(&str, &str, &str)], on: &str, key: &str| {
            let row = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + y), Vec2::new(r.width() - 32.0, 46.0));
            draw::fill(ui, row, 10.0, t.fg.gamma_multiply(0.06));
            let w = (row.width() - 8.0) / items.len() as f32;
            let mut hit = None;
            for (i, (value, pt, en)) in items.iter().enumerate() {
                let cell = Rect::from_min_size(Pos2::new(row.left() + 4.0 + i as f32 * w, row.top() + 4.0), Vec2::new(w, 38.0));
                if on == *value {
                    draw::rounded(ui, cell, 8.0, t.bg, egui::Stroke::new(1.0, t.border));
                }
                let font = match *value {
                    "hand" => egui::FontId::new(16.0, editor::family(ui, "Segoe Print", 0).0),
                    "mono" => egui::FontId::monospace(14.0),
                    _ => egui::FontId::new(14.0, editor::family(ui, editor::SANS, 1).0),
                };
                ui.painter().text(cell.center(), Align2::CENTER_CENTER, if english { *en } else { *pt }, font, if on == *value { t.fg } else { t.fg_muted });
                if ui.interact(cell, ui.scope_id().with((key.to_owned(), i)), Sense::click()).clicked() {
                    hit = Some(json!({ key: value }));
                }
            }
            hit
        };
        label(ui, 100.0, labels[1]);
        let faces: Vec<(&str, &str, &str)> = FACES.iter().map(|f| (f.0, f.2, f.3)).collect();
        out = segments(ui, 128.0, &faces, &face, "noteFont").or(out);
        label(ui, 196.0, labels[2]);
        // A size picked on an older note gives it the Texto face too (the sizes belong to a face).
        // The exact sizes, a row of chips under the presets; a preset clears the exact size.
        let mut sized = segments(ui, 224.0, &SIZES, &size, "noteSize").map(|mut v| {
            v["noteFontSize"] = Value::Null;
            v
        });
        // Own (owner 2026-11-30, BUGS #434: "um menos o numero X e mais pra aumentar a fonte, e nao esses numeros pre
        // setados"): − the size + in place of the row of fixed sizes, a point a press, from what the note shows now.
        let shown = exact.unwrap_or_else(|| {
            let preset = FACES.iter().find(|f| f.0 == face).unwrap_or(&FACES[1]).4;
            preset[SIZES.iter().position(|s| s.0 == size).unwrap_or(1)]
        });
        let row = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + 282.0), Vec2::new(r.width() - 32.0, 30.0));
        draw::fill(ui, row, 7.0, t.fg.gamma_multiply(0.06));
        ui.painter().text(row.center(), Align2::CENTER_CENTER, format!("{} px", (shown * 2.0).round() / 2.0), egui::FontId::new(13.0, editor::family(ui, editor::SANS, 1).0), t.fg);
        for (sign, glyph, at) in [(-1.0f32, "−", row.left() + 24.0), (1.0, "+", row.right() - 24.0)] {
            let b = Rect::from_center_size(Pos2::new(at, row.center().y), Vec2::new(40.0, 26.0));
            let hit = ui.interact(b, ui.scope_id().with(("size-step", sign as i32)), Sense::click()).on_hover_text(if sign < 0.0 { pick(_app, "Diminuir a fonte", "Smaller") } else { pick(_app, "Aumentar a fonte", "Larger") });
            draw::fill(ui, b, 6.0, if hit.hovered() { t.bg_hover } else { t.fg.gamma_multiply(0.06) });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, glyph, egui::FontId::new(16.0, editor::family(ui, editor::SANS, 1).0), t.fg);
            if hit.clicked() {
                sized = Some(json!({ "noteFontSize": (shown.round() + sign).clamp(6.0, 96.0) }));
            }
        }
        let sized = sized.map(|mut v| {
            if face.is_empty() {
                v["noteFont"] = json!("sans");
            }
            v
        });
        sized.or(out)
    }).flatten();
    if let Some(fields) = picked {
        patch(app, workspace, node, fields);
    }
}

/// A file of this computer as a note line: a picture as an image (drawn under its line, BUGS #231), the rest as a link.
fn file_line(path: &str) -> String {
    let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let url = format!("<{}>", path.replace('\\', "/"));
    let lower = path.to_ascii_lowercase();
    let image = ["png", "jpg", "jpeg", "gif", "webp", "svg"].iter().any(|e| lower.ends_with(&format!(".{e}")));
    if image { format!("![{name}]({url})") } else { format!("[{name}]({url})") }
}

/// Own (owner request 2026-11-25, BUGS #243): Ctrl+V in a note being typed in: a copied picture (a screenshot) is saved
/// in the workspace's media folder and put at the caret as an image line; files copied in the file manager as their
/// lines. A text goes on as typed (the field takes it).
fn paste_files(app: &mut App, ui: &mut Ui, workspace: &str, node: &str) {
    let field = Id::NULL.with(("editor", node));
    if !ui.memory(|m| m.has_focus(field)) {
        return;
    }
    let events = ui.input(|i| i.events.clone());
    let mut lines: Vec<String> = vec![];
    for e in &events {
        if let egui::Event::PasteImage(image) = e
            && let Some(path) = crate::canvas::save_png(app, workspace, image)
        {
            lines.push(file_line(&path));
        }
    }
    // A real Ctrl+V sends no key event (egui turns it into Paste/PasteImage, or nothing for copied files): its press is
    // read from the keyboard, as the composer does; a `Key` V with Ctrl (what a test injects) counts too.
    let down_id = Id::NULL.with(("note-paste-down", node));
    let down = ui.input(|i| i.focused) && crate::desktop_host::os::paste_keys_down();
    let was: bool = ui.data(|d| d.get_temp(down_id)).unwrap_or(false);
    ui.data_mut(|d| d.insert_temp(down_id, down));
    let ctrl_v = (down && !was) || events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } if modifiers.command));
    let pasted_text = events.iter().any(|e| matches!(e, egui::Event::Paste(t) if !t.is_empty()));
    if ctrl_v && lines.is_empty() && !pasted_text {
        lines.extend(crate::desktop_host::os::clipboard_files().iter().map(|p| file_line(p)));
    }
    if lines.is_empty() {
        return;
    }
    ui.ctx().input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::PasteImage(_))));
    editor::surround(app, ui, node, &format!("\n{}\n", lines.join("\n")), "");
}

/// The files picked with the clip, written at the end of the text: a picture as an image, the rest as links.
fn take_files(app: &mut App, ui: &mut Ui, node: &str) {
    let key = Id::NULL.with("note-picking");
    if ui.data(|d| d.get_temp::<String>(key)).as_deref() != Some(node) {
        return;
    }
    let Some(answer) = app.store.answer("composer.pickFiles") else { return };
    ui.data_mut(|d| d.remove::<String>(key));
    let Ok(files) = answer else { return };
    let lines: Vec<String> = files.as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(file_line).collect();
    let Some(e) = app.editors.open.get_mut(node).filter(|_| !lines.is_empty()) else { return };
    if !e.text.is_empty() && !e.text.ends_with('\n') {
        e.text.push('\n');
    }
    e.text.push_str(&lines.join("\n"));
    e.unsaved = Some(ui.input(|i| i.time));
}

/// "Exportar como PDF": the note as a page (Markdown to HTML) opened in the browser, whose print box saves it as PDF
/// (OrkestraAI prints a hidden page the same way: the system's dialog makes the PDF).
fn export_pdf(app: &App, node: &str, title: &str) {
    let text = app.editors.open.get(node).map(|e| e.text.clone()).unwrap_or_default();
    let mut body = String::new();
    let options = pulldown_cmark::Options::ENABLE_TASKLISTS | pulldown_cmark::Options::ENABLE_STRIKETHROUGH | pulldown_cmark::Options::ENABLE_TABLES;
    pulldown_cmark::html::push_html(&mut body, pulldown_cmark::Parser::new_ext(&text, options));
    let title = if title.is_empty() { "Nota" } else { title };
    let escaped = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let style = "@page { margin: 18mm 16mm } body { font: 13px/1.55 'Segoe UI', sans-serif; color: #1d1d1f; max-width: 720px; margin: 0 auto; } \
        pre, code { font-family: Consolas, monospace; background: #f2f2f2; border-radius: 4px; } pre { padding: 10px; } img { max-width: 100%; }";
    let page = format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>{escaped}</title><style>{style}</style></head><body>{body}<script>window.onload = () => window.print();</script></body></html>");
    let path = std::env::temp_dir().join(format!("orkestri-nota-{node}.html"));
    if std::fs::write(&path, page).is_ok() {
        let _ = crate::desktop_host::open_as_person(&path.to_string_lossy()); // the person's browser (BUGS #216)
    }
}

/// NoteHeader: a lock when the content is locked, a link when the file was moved out, and the name when it has one,
/// 3.25 apart from 8.125 in, in the ink at .55, .6 and .6.
pub fn header(app: &mut App, ui: &mut Ui, node: &Value, at: At, title: &str, width: f32) {
    let note = &node["content"]["stickyNote"];
    let (_, ink, _) = colors(note);
    let mid = HEADER / 2.0;
    // A dashed rule under the title bar (OrkestraAI's).
    let y = at.p(0.0, HEADER).y;
    let dashes = egui::Shape::dashed_line(&[Pos2::new(at.o.x, y), Pos2::new(at.o.x + width * at.z, y)], egui::Stroke::new(at.z, ink.gamma_multiply(0.18)), 3.0 * at.z, 3.0 * at.z);
    ui.painter().extend(dashes);
    app.glyphs.paint(ui, "file", at.p(10.0, mid - 7.0), 14.0 * at.z, 2.0, ink.gamma_multiply(0.8));
    let mut x = 30.0;
    if note["isContentLocked"] == true {
        app.glyphs.paint(ui, "lock-keyhole", at.p(x, mid - 4.0), 8.0 * at.z, 2.0, ink.gamma_multiply(0.55));
        x += 8.0 + 3.25;
    }
    if external(note) {
        app.glyphs.paint(ui, "link", at.p(x, mid - 4.0), 8.0 * at.z, 2.0, ink.gamma_multiply(0.6));
        x += 8.0 + 3.25;
    }
    let title = if title.is_empty() { "Nota" } else { title };
    let p = at.p(x, mid - 9.0);
    // The tools take the right of the bar: the title stops before them (six of 24).
    tools::text(ui, p.x, p.y, 18.0 * at.z, title, sans(13.0 * at.z, 700.0), ink, Align2::LEFT_TOP, Some((width - 8.0 - 6.0 * 24.0 - x).max(0.0) * at.z));
}

/// NoteCard.jsx: a terminal connected to a note may write its file (note.onChanged { workspaceId, fileName }): the text
/// of each open note of that file is read again, unless the person is typing in it.
pub fn on_event(app: &mut App, name: &str, payload: &Value) {
    if name != "note.onChanged" {
        return;
    }
    let workspace = payload["workspaceId"].as_str().unwrap_or_default().to_owned();
    let Some(w) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace.as_str()) else { return };
    let ids: Vec<String> = w["nodes"].as_array().into_iter().flatten()
        .filter(|n| n["content"]["stickyNote"]["fileName"] == payload["fileName"] && payload["fileName"].is_string())
        .filter_map(|n| n["id"].as_str().map(str::to_owned)).collect();
    crate::wire::forget(&ids);
    for id in ids {
        if !app.editors.open.get(&id).is_some_and(|e| e.unsaved.is_none()) {
            continue;
        }
        if let Ok(text) = app.store.call("note.read", vec![workspace.clone().into(), id.clone().into()]) {
            let editor = editor::open(app, &id);
            editor.text = text.as_str().unwrap_or_default().to_owned();
            editor.loaded = true;
        }
    }
}

/// The text of the note `node` in `rect` (the card without its strip).
pub fn body(app: &mut App, ui: &mut Ui, workspace: &str, node: &Value, rect: Rect, zoom: f32) {
    let id = node["id"].as_str().unwrap_or_default().to_owned();
    let note = &node["content"]["stickyNote"];
    if !app.editors.open.contains_key(&id) {
        let text = app.store.call("note.read", vec![workspace.into(), id.clone().into()]);
        let editor = editor::open(app, &id);
        editor.closing = Some((workspace.to_owned(), id.clone()));
        if let Ok(text) = text {
            editor.text = text.as_str().unwrap_or_default().to_owned();
            editor.loaded = true;
        }
    }
    let (_, ink, _) = colors(note);
    let (face, own, size) = face_of(note);
    let previewing = note["isPreviewing"] == true;
    let locked = note["isContentLocked"] == true;
    // Own (BUGS #193): the Markdown bar while the note is edited: B, I, H2 | list, tasks | link, code.
    let rect = if previewing || locked { rect } else { markdown_bar(app, ui, &id, rect, zoom, ink) };
    let look = editor::Look {
        font: face.or(own.as_deref()),
        size,
        wrap: true,
        markdown: previewing,
        read_only: locked,
        ink,
        padding: 10.0,
        line: 1.4,
        base: Default::default(),
        // BUGS #567: edited, its Markdown styled and its marks shown only on the cursor's line.
        live: (!previewing && !locked).then(|| app.editors.open.get(&id).filter(|e| e.focused).and_then(|e| e.kept.as_ref().map(|r| e.text.chars().take(r.start).filter(|c| *c == '\n').count())).unwrap_or(usize::MAX)),
        code: None,
    };
    if !locked {
        paste_files(app, ui, workspace, &id);
    }
    editor::show(app, ui, &id, rect, zoom, &look);
    if app.editors.open.get(&id).is_some_and(|e| e.loaded && e.text.is_empty()) && !locked {
        let p = rect.min + Vec2::splat(10.0 * zoom);
        tools::text(ui, p.x, p.y, size * 1.4 * zoom, pick(app, "Escreva em Markdown...", "Write in Markdown..."), sans(size * zoom, 400.0), ink.gamma_multiply(0.45), Align2::LEFT_TOP, None);
    }
    // The name it takes from its text is kept with the note once the text is stored (the strip shows it as it is typed).
    if note["hasCustomName"] != true
        && let Some(e) = app.editors.open.get(&id).filter(|e| e.loaded && e.unsaved.is_none())
    {
        let name = auto_name(&e.text);
        if note["autoName"].as_str().unwrap_or_default() != name {
            patch(app, workspace, &id, json!({ "autoName": name }));
        }
    }
}

/// The Markdown bar over the text of note `id`: its tools put their marks around the selection or before its lines; the
/// text goes under it.
fn markdown_bar(app: &mut App, ui: &mut Ui, id: &str, rect: Rect, zoom: f32, ink: Color32) -> Rect {
    let bar = Rect::from_min_size(rect.min + Vec2::new(10.0, 8.0) * zoom, Vec2::new(214.0, 30.0) * zoom);
    draw::fill(ui, bar, 9.0 * zoom, ink.gamma_multiply(0.07));
    let mut x = bar.left() + 4.0 * zoom;
    let tools = [("bold", "Negrito", "Bold"), ("italic", "Itálico", "Italic"), ("heading-2", "Título", "Heading"), ("list", "Lista", "List"),
        ("list-checks", "Lista de tarefas", "Task list"), ("link", "Link", "Link"), ("code", "Código", "Code")];
    for (i, (glyph, pt, en)) in tools.into_iter().enumerate() {
        if i == 3 || i == 5 {
            ui.painter().vline(x + 2.0 * zoom, bar.y_range().shrink(8.0 * zoom), egui::Stroke::new(zoom, ink.gamma_multiply(0.2)));
            x += 5.0 * zoom;
        }
        let b = Rect::from_min_size(Pos2::new(x, bar.top() + 3.0 * zoom), Vec2::splat(24.0 * zoom));
        x += 27.0 * zoom;
        let response = ui.interact(b, Id::NULL.with(("note-md", id, i)), Sense::click()).on_hover_text(pick(app, pt, en));
        if response.hovered() {
            draw::fill(ui, b, 6.0 * zoom, ink.gamma_multiply(0.1));
        }
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(7.0 * zoom), 14.0 * zoom, 2.0, ink.gamma_multiply(0.75));
        if response.clicked() {
            match i {
                0 => editor::surround(app, ui, id, "**", "**"),
                1 => editor::surround(app, ui, id, "_", "_"),
                2 => editor::start_lines(app, ui, id, "## "),
                3 => editor::start_lines(app, ui, id, "- "),
                4 => editor::start_lines(app, ui, id, "- [ ] "),
                5 => editor::surround(app, ui, id, "[", "](https://)"),
                _ => editor::surround(app, ui, id, "`", "`"),
            }
        }
    }
    Rect::from_min_max(Pos2::new(rect.left(), bar.bottom()), rect.max)
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "stickyNote", "patch": fields } })]);
}

/// Stores what was typed before the file of the note is renamed or moved. False when it could not be stored.
fn flush(app: &mut App, workspace: &str, node: &str) -> bool {
    let Some(editor) = app.editors.open.get_mut(node) else { return true };
    if editor.unsaved.take().is_none() {
        return true;
    }
    let text = editor.text.clone();
    let ok = app.store.change("note.write", workspace, vec![node.into(), text.into()]).is_ok();
    if !ok
        && let Some(editor) = app.editors.open.get_mut(node) { editor.unsaved = Some(f64::INFINITY) }
    ok
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| toolbar_of(app, ui, card.workspace_id, card.node, &links, connecting, bar));
    slot.links = links;
}

/// NoteToolbar into `bar`: the tools of the note `node`, in the order of the reference.
pub fn toolbar_of(app: &mut App, ui: &mut Ui, workspace: &str, node: &Value, links: &[Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let note = node["content"]["stickyNote"].clone();
    let node_id = node["id"].as_str().unwrap_or_default().to_owned();
    let pop = |what: &str| Id::NULL.with(("note-popover", node_id.as_str(), what.to_owned()));
    // Own (BUGS #193): the paper, font, size and Markdown tools live in the card now (its title bar and its bar).
    if let Some(r) = bar.tool(app, ui, "ellipsis", pick(app, "Mais", "More"), false, false).filter(|r| r.clicked()) {
        tools::toggle(ui, pop("more"), r.rect);
    }
    bar.separator(app, ui);
    // Own (owner request 2026-11-25, BUGS #270): the note's text size, "− 14px +", the number dragged or typed.
    let limits = number_drag::Limits { step: 1, min: 8, max: 200 };
    // Own (BUGS #452): the size the note is drawn with; a note of the style box (`noteFont`) reads `noteFontSize`, an
    // older one `fontSize`: both are written.
    if let Some(v) = bar.size(app, ui, pop("size-inline"), face_of(&note).2.round() as i64, limits) {
        patch(app, workspace, &node_id, json!({ "fontSize": v, "noteFontSize": v }));
    }
    bar.separator(app, ui);
    let mut ask = bar.link_tools(app, ui, &node_id, links, connecting);
    bar.separator(app, ui);
    // Own (owner request 2026-12-02, BUGS #494): dynamic (grows with its text) or fixed (scrolls).
    let on = app.store.state.preferences["growsByKind"]["stickyNote"].as_bool().or_else(|| note["grow"].as_bool()).unwrap_or(false);
    if bar.grow(app, ui, on) {
        super::set_grows(app, workspace, node, !on);
    }
    bar.separator(app, ui);
    if bar.trash(app, ui, pick(app, "Excluir nota", "Delete note")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    if !bar.paint {
        return ask;
    }
    popovers(app, ui, workspace, &node_id, &note, pop);
    ask
}

fn below_start(anchor: Rect) -> Pos2 {
    Pos2::new(anchor.left().round(), (anchor.bottom() + 4.0).round())
}

fn popovers(app: &mut App, ui: &mut Ui, workspace: &str, node: &str, note: &Value, pop: impl Fn(&str) -> Id) {
    if let Some(anchor) = tools::opened(ui, pop("more")) {
        // "Mais": four rows of 23.25, 1.625 apart, 5.85 in, 180 wide, 11.375 px.
        let locked = note["isContentLocked"] == true;
        let rows = [
            pick(app, "Renomear nota", "Rename note"),
            pick(app, "Copiar Conteúdo", "Copy Content"),
            if external(note) { pick(app, "Salvar no Orkestri", "Save to Orkestri") } else { pick(app, "Mover Arquivo para…", "Move File to…") },
            if locked { pick(app, "Desbloquear Conteúdo", "Unlock Content") } else { pick(app, "Bloquear Conteúdo", "Lock Content") },
        ];
        let rect = Rect::from_min_size(below_start(anchor), Vec2::new(180.0, 2.0 + 11.7 + 4.0 * 23.25 + 3.0 * 1.625));
        let picked = tools::floating(app, ui, pop("more"), rect, anchor, |app, ui, r| {
            let mut picked = None;
            for (i, label) in rows.iter().enumerate() {
                let row = Rect::from_min_size(r.min + Vec2::new(1.0 + 5.85, 1.0 + 5.85 + i as f32 * 24.875), Vec2::new(r.width() - 2.0 - 11.7, 23.25));
                let response = ui.interact(row, ui.scope_id().with(("more", i)), Sense::click());
                if response.hovered() {
                    draw::fill(ui, row, 4.125, app.theme.bg_hover);
                }
                tools::text(ui, row.left() + 6.5, row.top() + 3.5, 16.25, label, sans(11.375, 400.0), app.theme.fg, Align2::LEFT_TOP, None);
                if response.clicked() {
                    picked = Some(i);
                }
            }
            picked
        }).flatten();
        if let Some(i) = picked {
            tools::close(ui, pop("more"));
            match i {
                0 => ui.data_mut(|d| { d.insert_temp(Id::NULL.with(("note-rename", node)), Some(name_of(note["fileName"].as_str().unwrap_or_default()).to_owned())); }),
                1 => if let Some(editor) = app.editors.open.get(node) { ui.ctx().copy_text(editor.text.clone()) },
                2 => {
                    let method = if external(note) { "note.saveInApp" } else { "note.moveFile" };
                    if flush(app, workspace, node) {
                        let _ = app.store.change(method, workspace, vec![node.into()]);
                    }
                }
                _ => patch(app, workspace, node, json!({ "isContentLocked": !locked })),
            }
        }
    }
}

/// "Renomear nota" as a field in the strip: Enter stores what was typed first, then renames the file (a name the
/// desktop refuses leaves the field open); Escape or a press elsewhere leaves the name as it was.
fn rename_field(app: &mut App, ui: &mut Ui, card: &Card, at: At, node: &str, name: &mut String) {
    let (_, ink, _) = colors(&card.node["content"]["stickyNote"]);
    let key = Id::NULL.with(("note-rename", node));
    let field = key.with("field");
    let first = !ui.ctx().memory(|m| m.has_focus(field));
    let rect = at.r(8.125, 1.0, card.rect.width() / at.z - 16.25, 14.0);
    let response = crate::dialog::input(ui, field, rect, 0.0, name, sans(10.0 * at.z, 500.0), 14.0 * at.z, ink, pick(app, "Nome", "Name"), ink.gamma_multiply(0.6), 200, first);
    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let keep = |ui: &Ui, v: Option<String>| ui.data_mut(|d| d.insert_temp(key, v));
    if enter && !name.trim().is_empty() {
        if flush(app, card.workspace_id, node) && app.store.change("note.rename", card.workspace_id, vec![node.into(), name.trim().into()]).is_ok() {
            keep(ui, None);
        } else {
            keep(ui, Some(name.clone()));
        }
    } else if response.lost_focus() || (!first && !response.has_focus()) {
        keep(ui, None);
    } else {
        keep(ui, Some(name.clone()));
    }
}

/// The name being typed for the note `node` while it is renamed (the strip shows a field in its place).
pub fn renaming(ui: &Ui, node: &str) -> Option<String> {
    ui.data(|d| d.get_temp::<Option<String>>(Id::NULL.with(("note-rename", node))).flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_not_named_takes_the_first_line_with_words_without_its_marks() {
        assert_eq!(auto_name(""), "");
        assert_eq!(auto_name("  \n# Compras da semana\nleite"), "Compras da semana");
        assert_eq!(auto_name("- [ ] **ligar** pro banco"), "ligar pro banco");
        assert_eq!(auto_name("[x] feito"), "feito");
        assert_eq!(auto_name("1. primeiro"), "primeiro");
        assert_eq!(auto_name("---\n> citação `x`"), "citação x");
        assert_eq!(auto_name(&"a".repeat(80)).chars().count(), 60);
    }
}
