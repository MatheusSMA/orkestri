// Own (owner request 2026-11-19, BUGS #75): a Jupyter notebook cell on the canvas, kind `notebookCell`
// { name, code, outputs, executionCount } (ork_core::cells). The header: its glyph, execution count ([*] while it runs),
// name, place in its pipeline and a Run button; the body: its code (the app's monospace font; Shift+Enter runs it) over
// its outputs (streams, results, errors with their traceback, PNG pictures; scrolled inside the card). Linking cells
// (the canvas's Conectar) makes a pipeline: its cells share one kernel (notebook.rs) and run in link order. Tools: Run,
// Run pipeline, Interrupt, Restart kernel, Export pipeline (.ipynb), the link tools, Delete. A `.ipynb` is imported as a
// chain of cells from the canvas's Adicionar menu (`import`). The cells exist while the Jupyter extension is installed
// and enabled (BUGS #86); the header's glyph opens the menu of the Python its kernel runs on: the extension's own, or a
// Python of the computer that already has ipykernel (`notebook::choose`).
// Own (owner request 2026-11-19, BUGS #90): a "+" on the bottom edge while the pointer is over a cell, the header
// menu's first row and Alt+Enter (which runs the cell first, as in Jupyter) add the next cell: under it, linked after
// it, in the middle of a pipeline between it and the next one (`add_after`), its code field focused.
use super::tools::{self, Bar};
use super::{Ask, Card, Link};
use crate::draw::{self, sans};
use crate::notebook::{self, Status};
use crate::{App, editor};
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Ui, Vec2, text::LayoutJob};
use ork_core::cells::{self, KIND};
use serde_json::{Value, json};

const HEADER: f32 = 28.0;
const PAD: f32 = 8.0;
const CODE_LINE: f32 = 1.45;
/// Characters of one output a card shows (the end of it).
const SHOWN: usize = 20_000;

pub fn create(app: &App, fields: &Value) -> ((f64, f64), Value) {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"].as_str() == app.active_id());
    let name = fields["name"].as_str().map_or_else(|| free_name(app, ws), str::to_owned);
    ((520.0, 320.0), json!({ "name": name, "code": fields["code"].as_str().unwrap_or(""), "outputs": [] }))
}

/// "Célula N" (Cell N) with the first N no cell of `ws` goes by.
fn free_name(app: &App, ws: Option<&Value>) -> String {
    let taken: Vec<String> = ws.map(cells::names).unwrap_or_default().into_iter().map(|(_, n)| n.to_lowercase()).collect();
    let base = app.texts.get("notebook.cellName");
    (1..).map(|n| format!("{base} {n}")).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or_default()
}

/// Own (owner request 2026-11-20, BUGS #114): the size of the cells' text, code and outputs (the preference
/// `notebookFontSize`, the profile's; at zoom 1).
fn font_size(app: &App) -> f32 {
    app.store.state.preferences["notebookFontSize"].as_f64().unwrap_or(14.0) as f32
}

/// `size` moved `by` steps of a point, kept readable.
fn stepped(size: f32, by: f32) -> f32 {
    (size + by).clamp(8.0, 32.0)
}

fn set_font_size(app: &mut App, size: f32) {
    let _ = app.store.set_preferences(json!({ "notebookFontSize": size }));
}

/// The height of the code (at zoom 1): as tall as its `lines` at text size `size`, at most 60 % of a body `body` tall.
fn code_height(lines: f32, size: f32, body: f32) -> f32 {
    (lines * size * CODE_LINE + 2.0 * PAD).clamp(44.0, (body * 0.6).max(44.0))
}

fn key(id: &str) -> String {
    format!("cell:{id}")
}

fn workspace(app: &App, id: &str) -> Value {
    app.store.state.workspaces.iter().find(|w| w["id"] == id).cloned().unwrap_or_default()
}

fn stored_code(ws: &Value, id: &str) -> String {
    ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == id).and_then(cells::fields).and_then(|f| f["code"].as_str()).unwrap_or("").to_owned()
}

/// The code typed in a cell's editor is kept in its card.
fn save(app: &mut App, workspace: &str, id: &str, code: &str) {
    if app.store.change("node.patch", workspace, vec![json!(id), json!({ "content": { "kind": KIND, "patch": { "code": code } } })]).is_ok()
        && let Some(e) = app.editors.open.get_mut(&key(id))
    {
        e.unsaved = None;
    }
}

/// Runs cell `id` (or its whole pipeline) on its pipeline's kernel, with the code its editor holds (kept first).
pub(crate) fn run(app: &mut App, workspace_id: &str, id: &str, pipeline: bool) {
    let ws = self::workspace(app, workspace_id);
    let chain = cells::chain_of(&ws, id);
    let ids = if pipeline { chain.clone() } else { vec![id.to_owned()] };
    for c in &ids {
        let typed = app.editors.open.get(&key(c)).filter(|e| e.loaded).map(|e| e.text.clone());
        if let Some(code) = typed.filter(|t| *t != stored_code(&ws, c)) {
            save(app, workspace_id, c, &code);
        }
    }
    let editors = &app.editors.open;
    let r = notebook::run_of(&ws, chain, &ids, |c, f| editors.get(&key(c)).filter(|e| e.loaded).map_or_else(|| f["code"].as_str().unwrap_or("").to_owned(), |e| e.text.clone()));
    let _ = notebook::run(r);
}

/// Space between two cells of one notebook (an arrow goes in it). Own (owner request 2026-12-17, BUGS #592): 56, room to
/// see the arrows (28 hid them under their heads).
pub const STACKED: f64 = 56.0;
/// Own (owner request 2026-12-17, BUGS #593): between two rows, room for the arrow that goes back to the next row's start.
pub const ROW_GAP: f64 = 120.0;

thread_local! {
    /// BUGS #587: a card of the canvas is being moved or resized: its notebooks are laid out live there (paint.rs
    /// `notebooks`), and nothing is written here meanwhile (two writers made cells cross each other).
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Own (owner request 2026-12-17, BUGS #609): "clicar nas fotos pra mostrar ela maior ou dar foco em células": the cell
    /// open over the canvas, the picture of a cell's outputs shown big (its texture's key), and whether the cell being
    /// painted is the one over the canvas.
    static BIG: std::cell::RefCell<(Option<String>, Option<String>)> = const { std::cell::RefCell::new((None, None)) };
    static IN_BIG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// BUGS #613: the big picture's zoom, where it was moved to, and the frame it was last drawn in.
    static VIEW: std::cell::Cell<(f32, Vec2, u64)> = const { std::cell::Cell::new((1.0, Vec2::ZERO, u64::MAX)) };
    /// BUGS #615: what is drawn over the big pictures (by their key; kept while the app runs), the tool and the colour.
    static INK: std::cell::RefCell<Ink> = std::cell::RefCell::new(Ink::default());
}

/// BUGS #615: the pen and the laser over the big picture: the tool (0 moves the picture, 1 pen, 2 laser), the colour,
/// and the strokes of each picture (tool, colour, points as parts of the picture's width and height, when last drawn).
#[derive(Default)]
struct Ink {
    tool: u8,
    color: usize,
    strokes: std::collections::HashMap<String, Vec<(u8, Color32, Vec<Pos2>, f64)>>,
}

/// BUGS #609: cell `id` of a card over the canvas, larger: a dimmed backdrop, the cell painted at 80 % of the window; Esc,
/// its minimise button or a press on the backdrop puts it back.
fn big(app: &mut App, ui: &mut Ui, card: &Card, id: &str) {
    let screen = ui.ctx().content_rect();
    let area = Id::NULL.with(("cell-big", id));
    let t = app.theme;
    egui::Area::new(area).order(egui::Order::Foreground).fixed_pos(screen.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(screen.size());
        let back = ui.interact(screen, area.with("back"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        let rect = Rect::from_center_size(screen.center(), screen.size() * Vec2::new(0.8, 0.86));
        crate::ui::shadow(ui, rect, 12.0, &crate::ui::elevation::FLOATING);
        draw::rounded(ui, rect, 10.0, t.bg, egui::Stroke::new(1.0, t.border));
        let _ = ui.interact(rect, area.with("paper"), Sense::click());
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        inside.set_clip_rect(rect);
        IN_BIG.set(true);
        paint(app, &mut inside, &Card { workspace_id: card.workspace_id, node: card.node, rect, zoom: 1.35, selected: true });
        IN_BIG.set(false);
        if back.clicked() || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            BIG.with_borrow_mut(|b| b.0 = None);
        }
    });
}

/// BUGS #613: the pictures of the outputs of the cells of `chain`, in order: (key of its texture, cell, output, PNG).
fn pictures_of(ws: &Value, chain: &[String]) -> Vec<(String, String, usize, String)> {
    let mut out = vec![];
    for c in chain {
        let live = notebook::live(c).filter(|l| l.running || l.count.is_some() || !l.outputs.is_empty()).map(|l| l.outputs);
        let outputs = live.unwrap_or_else(|| ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == c.as_str()).and_then(|n| n["content"][KIND]["outputs"].as_array().cloned()).unwrap_or_default());
        for (n, o) in outputs.iter().enumerate() {
            if let Some(png) = o["data"]["image/png"].as_str() {
                out.push((format!("cell:{c}:{n}:{}", png.len()), c.clone(), n, png.to_owned()));
            }
        }
    }
    out
}

/// BUGS #609: the picture `key` of a cell's outputs over everything, as large as the window allows; a press beside it or
/// Esc closes it. Own (owner request 2026-12-17, BUGS #613): "scroll na imagem dá zoom e dá pra apertar pro lado pra ir
/// indo nas outras do notebook": the wheel zooms at the pointer (a drag moves it, a double click fits it again); ← and →,
/// or the arrows at its sides, go through the pictures of every cell of its notebook.
fn big_picture(app: &mut App, ui: &Ui, ws: &Value, chain: &[String], key: &str) {
    let list = pictures_of(ws, chain);
    let close = || BIG.with_borrow_mut(|b| b.1 = None);
    let Some(at) = list.iter().position(|p| p.0 == key) else { return close() };
    // Once a frame, whichever of its cells is painted first.
    let pass = ui.ctx().cumulative_pass_nr();
    let (mut zoom, mut pan, drawn) = VIEW.get();
    if drawn == pass {
        return;
    }
    let Some(texture) = texture_of(app, ui.ctx(), &list[at].1, list[at].2, &list[at].3) else { return close() };
    let screen = ui.ctx().content_rect();
    let area = Id::NULL.with("cell-picture");
    let t = app.theme;
    let mut go: Option<usize> = None;
    egui::Area::new(area).order(egui::Order::Foreground).fixed_pos(screen.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(screen.size());
        let back = ui.interact(screen, area.with("back"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(190));
        let size = texture.size_vec2();
        // Room for the tools above it and the count under it.
        let room = Vec2::new(screen.width() * 0.92, screen.height() - 150.0);
        let fit = size * (room.x / size.x).min(room.y / size.y).min(3.0);
        let shown = |zoom: f32, pan: Vec2| Rect::from_center_size(screen.center() + pan, fit * zoom);
        let hit = ui.interact(shown(zoom, pan), area.with(("picture", at)), Sense::click_and_drag());
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            let p = ui.input(|i| i.pointer.hover_pos()).unwrap_or(screen.center()) - screen.center();
            let next = (zoom * (wheel * 0.004).exp()).clamp(1.0, 12.0);
            pan = p - (p - pan) * (next / zoom);
            zoom = next;
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        // Own (owner request 2026-12-17, BUGS #615): "caneta de marcador e desenho nas imagens, algo simples".
        let colors = [t.accent, Color32::from_rgb(0xff, 0x3b, 0x30), Color32::from_rgb(0xff, 0xd6, 0x0a), Color32::from_rgb(0x34, 0xc7, 0x59)];
        let (tool, color) = INK.with_borrow(|i| (i.tool, i.color));
        let now = ui.input(|i| i.time);
        if tool == 0 && hit.dragged() {
            pan += hit.drag_delta();
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if tool > 0 && let Some(p) = hit.interact_pointer_pos().filter(|_| hit.dragged() || hit.drag_started()) {
            let r = shown(zoom, pan);
            let uv = Pos2::new((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
            INK.with_borrow_mut(|i| {
                let list = i.strokes.entry(key.to_owned()).or_default();
                if hit.drag_started() || list.is_empty() {
                    list.push((tool, colors[color.min(3)], vec![], now));
                }
                if let Some(last) = list.last_mut() {
                    last.2.push(uv);
                    last.3 = now;
                }
            });
        }
        if tool > 0 && hit.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if hit.double_clicked() || zoom <= 1.0 {
            (zoom, pan) = (1.0, Vec2::ZERO);
        }
        let at_rect = shown(zoom, pan);
        let painter = ui.painter().with_clip_rect(screen);
        painter.rect_filled(at_rect.expand(4.0), draw::radius_of(8.0), Color32::WHITE);
        painter.image(texture.id(), at_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        let ink = painter.with_clip_rect(at_rect.intersect(screen));
        // Owner 2026-12-17: "pode ser só caneta e laser, laser você desenha e some": a laser stroke glows, then fades out
        // a moment after it was last drawn.
        const LASER: f64 = 1.4;
        let drawing = hit.dragged();
        INK.with_borrow_mut(|i| {
            if let Some(list) = i.strokes.get_mut(key) {
                let last = list.len().saturating_sub(1);
                let mut k = 0;
                list.retain(|s| { k += 1; s.0 != 2 || now - s.3 < LASER || (drawing && k - 1 == last) });
            }
        });
        let mut glowing = false;
        INK.with_borrow(|i| for (tool, color, points, when) in i.strokes.get(key).into_iter().flatten() {
            let line: Vec<Pos2> = points.iter().map(|uv| at_rect.min + Vec2::new(uv.x * at_rect.width(), uv.y * at_rect.height())).collect();
            let fade = if *tool == 2 { (1.0 - ((now - when - 0.5) / (LASER - 0.5)).max(0.0)) as f32 } else { 1.0 };
            let looks: &[(f32, Color32)] = if *tool == 2 {
                glowing = true;
                &[(14.0, color.gamma_multiply(0.22 * fade)), (4.0, color.lerp_to_gamma(Color32::WHITE, 0.45).gamma_multiply(fade))]
            } else {
                &[(3.0, *color)]
            };
            for (width, ink_color) in looks {
                if line.len() == 1 {
                    ink.circle_filled(line[0], width * zoom.sqrt() / 2.0, *ink_color);
                } else {
                    ink.add(egui::Shape::line(line.clone(), egui::Stroke::new(width * zoom.sqrt(), *ink_color)));
                }
            }
        });
        if glowing {
            ui.ctx().request_repaint();
        }
        // The tools over it: move, pen, laser, the colours, undo, clear.
        let bar = Rect::from_center_size(Pos2::new(screen.center().x, screen.top() + 34.0), Vec2::new(9.0 * 36.0 + 16.0, 44.0));
        painter.rect_filled(bar, draw::radius_of(22.0), Color32::from_black_alpha(200));
        let _ = ui.interact(bar, area.with("bar"), Sense::click());
        let mut x = bar.left() + 8.0;
        let mut tool_button = |ui: &Ui, glyph: &str, lit: bool, swatch: Option<Color32>| -> bool {
            let r = Rect::from_min_size(Pos2::new(x, bar.top() + 4.0), Vec2::splat(36.0));
            x += 36.0;
            let press = ui.interact(r, area.with(("ink", glyph)), Sense::click());
            if lit || press.hovered() {
                painter.circle_filled(r.center(), 16.0, if lit { t.accent.gamma_multiply(0.45) } else { Color32::from_white_alpha(30) });
            }
            match swatch {
                Some(c) => { painter.circle(r.center(), 9.0, c, egui::Stroke::new(if lit { 2.5 } else { 1.0 }, Color32::WHITE)); }
                None => app.glyphs.paint(ui, glyph, r.center() - Vec2::splat(9.0), 18.0, 2.0, Color32::WHITE),
            }
            press.clicked()
        };
        for (n, glyph) in [(0u8, "hand"), (1, "pencil"), (2, "wand-sparkles")] {
            if tool_button(ui, glyph, tool == n, None) {
                INK.with_borrow_mut(|i| i.tool = n);
            }
        }
        for (n, c) in colors.iter().enumerate() {
            if tool_button(ui, ["c0", "c1", "c2", "c3"][n], color == n, Some(*c)) {
                INK.with_borrow_mut(|i| (i.color, i.tool) = (n, if i.tool == 0 { 1 } else { i.tool }));
            }
        }
        let undo = tool_button(ui, "undo-2", false, None) || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if undo {
            INK.with_borrow_mut(|i| { i.strokes.get_mut(key).map(Vec::pop); });
        }
        if tool_button(ui, "trash-2", false, None) {
            INK.with_borrow_mut(|i| { i.strokes.remove(key); });
        }
        // The arrows at its sides and where it is among them.
        for (k, glyph, x) in [(at.checked_sub(1), "chevron-left", screen.left() + 36.0), ((at + 1 < list.len()).then_some(at + 1), "chevron-right", screen.right() - 36.0)] {
            let Some(k) = k else { continue };
            let button = Rect::from_center_size(Pos2::new(x, screen.center().y), Vec2::splat(44.0));
            let press = ui.interact(button, area.with(("side", glyph)), Sense::click());
            painter.circle_filled(button.center(), 22.0, if press.hovered() { t.accent } else { Color32::from_black_alpha(170) });
            app.glyphs.paint(ui, glyph, button.center() - Vec2::splat(10.0), 20.0, 2.0, Color32::WHITE);
            if press.clicked() {
                go = Some(k);
            }
        }
        if list.len() > 1 {
            draw::text(ui, screen.center().x, screen.bottom() - 30.0, 18.0, &format!("{} / {}", at + 1, list.len()), sans(13.0, 600.0), Color32::WHITE, Align2::CENTER_TOP, None);
        }
        let (left, right) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowLeft), i.consume_key(Modifiers::NONE, Key::ArrowRight)));
        if left && at > 0 {
            go = Some(at - 1);
        }
        if right && at + 1 < list.len() {
            go = Some(at + 1);
        }
        if (back.clicked() && go.is_none()) || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            close();
        }
    });
    if let Some(k) = go {
        BIG.with_borrow_mut(|b| b.1 = Some(list[k].0.clone()));
        (zoom, pan) = (1.0, Vec2::ZERO);
        ui.ctx().request_repaint();
    }
    VIEW.set((zoom, pan, pass));
}

/// Answers what it was: the frame that lets go has to be followed by one more, where the cells take their places.
pub fn set_held(on: bool) -> bool {
    HELD.replace(on)
}

/// Own (owner request 2026-12-16, BUGS #571): "uma view organizada", "nem sei a ordem correta", "escolher como mostrar
/// na grid, quantas linhas e colunas", "uma setinha entre eles, em vez de usar o grupo". The cells of a pipeline are one
/// notebook: a grid of the first cell's `columns` (1, a column, by default), in pipeline order, row by row, each as wide
/// as the first; so moving or resizing the first one lays them all out again (a frame each). The notebook's own frame,
/// its bar (columns, run all, moving it, widening it) and the arrows between its cells are the canvas's (paint.rs
/// `notebooks`); their links are not drawn.
fn stack(app: &mut App, card: &Card, ws: &Value, chain: &[String]) {
    if HELD.get() {
        return;
    }
    let id = card.node["id"].as_str().unwrap_or_default();
    let Some(i) = chain.iter().position(|c| c == id) else { return };
    // Own (owner request 2026-12-17, BUGS #608): "no modo custom eu também posso livremente mexer": only the perfect grid
    // keeps its cells in their places; custom ones stay where they are put (the columns lay them out once, `set_columns`).
    if !is_notebook(ws, chain) || !super::on_canvas(card) || !layout_of(ws, chain).0 {
        return;
    }
    let node = |c: &str| ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == c);
    if i == 0 {
        return;
    }
    let frame = |c: &str| node(c).map(frame_of);
    let frames: Vec<(f64, f64, f64, f64)> = chain.iter().filter_map(|c| frame(c)).collect();
    if frames.len() != chain.len() {
        return;
    }
    let fallback = app.store.state.preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
    // BUGS #590: in the perfect grid every cell takes the first one's size.
    let uniform = layout_of(ws, chain).0;
    let sizes: Vec<(f64, f64)> = frames.iter().map(|f| if uniform { (frames[0].2, frames[0].3) } else { (f.2, f.3) }).collect();
    let placed = grid((frames[0].0, frames[0].1), &sizes, columns_of(ws, chain, fallback));
    let (x, y, width, height) = super::stored_frame(app, card).unwrap_or_else(|| super::frame(card));
    let (w, h) = if uniform { sizes[i] } else { (width, height) };
    // BUGS #585: only its place; its size is its own (but in the grid).
    if (x - placed[i].0).abs() >= 1.0 || (y - placed[i].1).abs() >= 1.0 || (width - w).abs() >= 1.0 || (height - h).abs() >= 1.0 {
        let _ = app.store.change("node.setFrame", card.workspace_id, vec![json!(id), json!({ "x": placed[i].0, "y": placed[i].1, "width": w, "height": h })]);
    }
}

/// Own (owner request 2026-12-17, BUGS #590): how a notebook lays its cells out (on its first cell): "grade perfeita",
/// every cell the size of the first (`layout: "grid"`), or each its own size ("custom", the default); and its padlock
/// (`layoutLock`): locked, a cell resized resizes them all; open, a cell resized turns the grid into custom.
pub fn layout_of(ws: &Value, chain: &[String]) -> (bool, bool) {
    let head = head_of(ws, chain);
    let grid = head.is_some_and(|h| h["content"][KIND]["layout"] == "grid");
    (grid, grid && head.is_some_and(|h| h["content"][KIND]["layoutLock"] == true))
}

/// BUGS #586: whether cell `node`'s code is hidden: its own eye, else its notebook's (only the results shown).
fn code_hidden(ws: &Value, chain: &[String], node: &Value) -> bool {
    node["content"][KIND]["codeHidden"].as_bool().unwrap_or_else(|| is_notebook(ws, chain) && head_of(ws, chain).is_some_and(|h| h["content"][KIND]["hideCode"] == true))
}

fn head_of<'a>(ws: &'a Value, chain: &[String]) -> Option<&'a Value> {
    ws["nodes"].as_array().into_iter().flatten().find(|n| chain.first().is_some_and(|c| n["id"] == c.as_str()))
}

/// The columns of the notebook of `chain` (its first cell's `columns`, 1 to 6); `fallback` (the last chosen, preference
/// `notebookColumns`) until it has its own.
pub fn columns_of(ws: &Value, chain: &[String], fallback: usize) -> usize {
    head_of(ws, chain).and_then(|n| n["content"][KIND]["columns"].as_u64()).map_or(fallback, |n| n as usize).clamp(1, 6)
}

/// Whether the pipeline `chain` is shown as a notebook: two cells or more, not set loose (its first cell's `notebook`).
pub fn is_notebook(ws: &Value, chain: &[String]) -> bool {
    chain.len() > 1 && head_of(ws, chain).is_none_or(|n| n["content"][KIND]["notebook"] != false)
}

/// BUGS #571: the notebook's columns, kept on its first cell and as the next notebooks' (owner: "a última é a que fica").
pub fn set_columns(app: &mut App, workspace_id: &str, head: &str, n: usize) {
    let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "columns": n } } })]);
    let _ = app.store.set_preferences(json!({ "notebookColumns": n }));
    // BUGS #608: a custom notebook (its cells where they were put) is laid out in the columns once.
    let ws = workspace(app, workspace_id);
    let chain = cells::chain_of(&ws, head);
    if layout_of(&ws, &chain).0 {
        return;
    }
    let frames: Vec<(f64, f64, f64, f64)> = chain.iter().filter_map(|c| ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == c.as_str())).map(frame_of).collect();
    if frames.len() != chain.len() || frames.is_empty() {
        return;
    }
    let sizes: Vec<(f64, f64)> = frames.iter().map(|f| (f.2, f.3)).collect();
    for ((c, (x, y)), (w, h)) in chain.iter().zip(grid((frames[0].0, frames[0].1), &sizes, n)).zip(&sizes) {
        let _ = app.store.change("node.setFrame", workspace_id, vec![json!(c), json!({ "x": x, "y": y, "width": w, "height": h })]);
    }
}

/// BUGS #610: the first `<table>` of `html` as rows of cells (text, whether a heading), at most 500 rows.
fn html_table(html: &str) -> Option<Vec<Vec<(String, bool)>>> {
    let start = html.find("<table")?;
    let body = &html[start..html[start..].find("</table>").map_or(html.len(), |e| start + e)];
    let text = |s: &str| {
        let (mut out, mut tag) = (String::new(), false);
        for c in s.chars() {
            match c { '<' => tag = true, '>' => tag = false, _ if !tag => out.push(c), _ => {} }
        }
        out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().to_owned()
    };
    let rows: Vec<Vec<(String, bool)>> = body.split("<tr").skip(1).take(500).map(|row| {
        let mut cells = vec![];
        let mut rest = row;
        while let Some(at) = [rest.find("<th"), rest.find("<td")].into_iter().flatten().min() {
            let head = rest[at..].starts_with("<th");
            let Some(open) = rest[at..].find('>').map(|o| at + o + 1) else { break };
            let close = rest[open..].find(if head { "</th>" } else { "</td>" }).map_or(rest.len(), |c| open + c);
            cells.push((text(&rest[open..close]), head));
            rest = &rest[close..];
        }
        cells
    }).filter(|r: &Vec<(String, bool)>| !r.is_empty()).collect();
    (!rows.is_empty()).then_some(rows)
}

/// A part of what a cell printed: text as it is, or a table (its rows, as `html_table` gives them).
#[derive(Debug, PartialEq)]
enum Printed { Text(String), Table(Vec<Vec<(String, bool)>>) }

/// Own (owner report 2026-12-18, BUGS #626: "tabelas ainda não aparecem"): printed `text` in its parts: a block of lines
/// (between empty ones) aligned in columns is a table, the rest stays text.
fn printed(text: &str) -> Vec<Printed> {
    // ponytail: read again every frame; a longer print stays text.
    if text.len() > 64 << 10 || !text.contains("  ") {
        return vec![Printed::Text(text.to_owned())];
    }
    let lines: Vec<&str> = text.lines().collect();
    let (mut out, mut words, mut tables) = (vec![], Vec::<&str>::new(), 0);
    for block in lines.chunk_by(|a, b| a.trim().is_empty() == b.trim().is_empty()) {
        match aligned(block) {
            Some(rows) => {
                let before = std::mem::take(&mut words).join("\n");
                if !before.trim().is_empty() {
                    out.push(Printed::Text(before.trim_matches('\n').to_owned()));
                }
                out.push(Printed::Table(rows));
                tables += 1;
            }
            None => words.extend(block),
        }
    }
    if tables == 0 {
        return vec![Printed::Text(text.to_owned())];
    }
    let after = words.join("\n");
    if !after.trim().is_empty() {
        out.push(Printed::Text(after.trim_matches('\n').to_owned()));
    }
    out
}

/// BUGS #626: `lines` as a table's rows, when every one of them is blank at the same places, two characters wide or
/// more, between its columns: three columns, or pandas' index (no heading) and one. The first line is the heading: each
/// column but the index has a name in it, not a number. At most 500 rows.
fn aligned(lines: &[&str]) -> Option<Vec<Vec<(String, bool)>>> {
    let rule = |l: &str| l.contains(['-', '=', '\u{2500}']) && l.chars().all(|c| matches!(c, '-' | '=' | '\u{2500}' | ' '));
    let lines: Vec<Vec<char>> = lines.iter().enumerate().filter(|(i, l)| *i == 0 || !rule(l)).take(501).map(|(_, l)| l.trim_end().chars().collect()).collect();
    if lines.len() < 2 {
        return None;
    }
    let width = lines.iter().map(Vec::len).max()?;
    let blank = |x: usize| lines.iter().all(|l| l.get(x).is_none_or(|c| *c == ' '));
    let (mut columns, mut from, mut gap): (Vec<(usize, usize)>, Option<usize>, usize) = (vec![], None, 0);
    for x in 0..width {
        if blank(x) {
            gap += 1;
            continue;
        }
        if gap >= 2 && let Some(start) = from.take() {
            columns.push((start, x - gap));
        }
        from.get_or_insert(x);
        gap = 0;
    }
    columns.push((from?, width));
    let rows: Vec<Vec<String>> = lines.iter().map(|l| columns.iter().map(|(a, b)| l[(*a).min(l.len())..(*b).min(l.len())].iter().collect::<String>().trim().to_owned()).collect()).collect();
    let index = rows[0][0].is_empty();
    let named = rows[0].iter().skip(index as usize).all(|c| c.starts_with(|c: char| !c.is_ascii_digit() && !matches!(c, '-' | '+' | '.')));
    if columns.len() < if index { 2 } else { 3 } || !named {
        return None;
    }
    Some(rows.into_iter().enumerate().map(|(r, row)| row.into_iter().enumerate().map(|(c, text)| (text, r == 0 || (index && c == 0))).collect()).collect())
}

/// BUGS #610: `rows` as a table: headings bold on a band, lines between rows; wider than the cell, it scrolls sideways.
fn table(ui: &mut Ui, rows: &[Vec<(String, bool)>], key: (&str, usize), size: f32, z: f32, t: crate::theme::Theme) {
    egui::ScrollArea::horizontal().id_salt(("cell-table", key.0, key.1)).auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(PAD * z);
            egui::Frame::new().stroke(egui::Stroke::new(z, t.border)).corner_radius(draw::radius_of(4.0 * z)).inner_margin((6.0 * z).round()).show(ui, |ui| {
                ui.style_mut().visuals.faint_bg_color = t.fg.gamma_multiply(0.04);
                egui::Grid::new(("cell-grid", key.0, key.1)).striped(true).min_col_width(0.0).spacing(Vec2::new(18.0 * z, 5.0 * z)).show(ui, |ui| {
                    for row in rows {
                        for (text, head) in row {
                            let rich = egui::RichText::new(text).font(egui::FontId::monospace(size)).color(if *head { t.fg } else { t.fg_muted });
                            ui.label(if *head { rich.strong() } else { rich });
                        }
                        ui.end_row();
                    }
                });
            });
        });
    });
}

/// A node's stored frame: x, y, width, height.
fn frame_of(n: &Value) -> (f64, f64, f64, f64) {
    let f = &n["frame"];
    let v = |v: &Value| v.as_f64().unwrap_or(0.0);
    if f.is_array() { (v(&f[0][0]), v(&f[0][1]), v(&f[1][0]), v(&f[1][1])) } else { (v(&f["x"]), v(&f["y"]), v(&f["width"]), v(&f["height"])) }
}

/// Where each cell of a notebook goes (BUGS #571): the first at `head` (x, y), the others row by row in `columns`
/// (`sizes`, width and height, in order). BUGS #585/#587: each keeps its size; a cell sits right after the one before it
/// in its row (a wider cell moves only the ones after it in its row), and a row starts under the tallest of the row
/// before it.
pub fn grid(head: (f64, f64), sizes: &[(f64, f64)], columns: usize) -> Vec<(f64, f64)> {
    let columns = columns.max(1);
    let (mut top, mut x) = (head.1, head.0);
    let mut out = vec![];
    for i in 0..sizes.len() {
        if i > 0 && i % columns == 0 {
            top += sizes[i - columns..i].iter().map(|s| s.1).fold(0.0, f64::max) + ROW_GAP;
            x = head.0;
        }
        out.push((x, top));
        x += sizes[i].0 + STACKED;
    }
    out
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, x) = (app.theme, app.texts);
    let (z, r) = (card.zoom, card.rect);
    notebook::set_ctx(ui.ctx());
    let id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"][KIND].clone();
    let ws = workspace(app, card.workspace_id);
    let chain = cells::chain_of(&ws, &id);
    let in_big = IN_BIG.get();
    if let Some(key) = BIG.with_borrow(|b| b.1.clone()).filter(|k| !in_big && chain.iter().chain([&id]).any(|c| k.starts_with(&format!("cell:{c}:")))) {
        big_picture(app, ui, &ws, &chain, &key);
    }
    if !in_big && BIG.with_borrow(|b| b.0.as_deref() == Some(id.as_str())) {
        // The cell is over the canvas: its card here is left empty.
        return big(app, ui, card, &id);
    }
    if !in_big {
        stack(app, card, &ws, &chain);
    }
    let live = notebook::live(&id);
    let ran = live.as_ref().filter(|l| l.running || l.count.is_some() || !l.outputs.is_empty());
    let running = live.as_ref().is_some_and(|l| l.running);
    let count = if running { "*".to_owned() } else { ran.and_then(|l| l.count).or(f["executionCount"].as_i64()).map_or(" ".into(), |n| n.to_string()) };

    // The header: glyph, [count], name; at the right its place in the pipeline and Run.
    let mid = r.top() + 14.0 * z;
    let menu = Rect::from_min_size(Pos2::new(r.left() + 4.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z));
    let pick = ui.interact(menu, Id::NULL.with(("cell-menu", id.as_str())), Sense::click()).on_hover_text(x.get("notebook.menu"));
    if pick.hovered() {
        draw::fill(ui, menu, 6.0 * z, t.bg_hover);
    }
    if pick.clicked() {
        super::tools::open_menu(app, &format!("cell-menu:{id}"), Pos2::new(menu.left().round(), (menu.bottom() + 4.0).round()));
    }
    header_menu(app, ui, card.workspace_id, &id);
    crate::ui::glyph(app, ui, "notebook-tabs", Pos2::new(r.left() + 8.0 * z, mid - 6.5 * z), 13.0 * z, if pick.hovered() { t.fg } else { t.fg_muted });
    let mut left = r.left() + (8.0 + 13.0 + 6.0) * z;
    left += draw::text(ui, left, mid - 7.7 * z, 15.4 * z, &format!("[{count}]"), draw::mono(11.0 * z), if running { t.accent_text() } else { t.fg_muted }, Align2::LEFT_TOP, None) + 6.0 * z;
    // Own (owner request 2026-11-24, BUGS #214): the X at the right end, Run left of it.
    let x_room = if super::shows_x(app) { 22.0 * z } else { 0.0 };
    // BUGS #609: over the canvas the X puts it back (it never deletes the cell there).
    let x_room = if in_big { 22.0 * z } else { x_room };
    if !in_big {
        super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 24.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, card.node["id"].as_str().unwrap_or_default());
    }
    let button = Rect::from_min_size(Pos2::new(r.right() - 24.0 * z - x_room, r.top() + 4.0 * z), Vec2::splat(20.0 * z));
    // Own (owner request 2026-12-17, BUGS #586): "em cada um pode ter um olhinho se quiser mostrar individualmente": the
    // eye shows or hides this cell's code, over what its notebook says.
    let hidden = code_hidden(&ws, &chain, card.node);
    let eye = button.translate(Vec2::new(-22.0 * z, 0.0));
    let look_at = ui.interact(eye, Id::NULL.with(("cell-eye", id.as_str())), Sense::click())
        .on_hover_text(if hidden { crate::cards::tools::pick(app, "Mostrar o código", "Show the code") } else { crate::cards::tools::pick(app, "Esconder o código (só o resultado)", "Hide the code (the result only)") });
    if look_at.hovered() {
        draw::fill(ui, eye, 6.0 * z, t.bg_hover);
    }
    crate::ui::glyph(app, ui, if hidden { "eye-off" } else { "eye" }, eye.center() - Vec2::splat(6.0 * z), 12.0 * z, if look_at.hovered() { t.fg } else { t.fg_muted });
    if look_at.clicked() {
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(id), json!({ "content": { "kind": KIND, "patch": { "codeHidden": !hidden } } })]);
    }
    // BUGS #609: open over the canvas, larger (in it: put back).
    let wide = if in_big { button.translate(Vec2::new(x_room, 0.0)) } else { eye.translate(Vec2::new(-22.0 * z, 0.0)) };
    let widen = ui.interact(wide, Id::NULL.with(("cell-big-button", id.as_str(), in_big)), Sense::click())
        .on_hover_text(if in_big { crate::cards::tools::pick(app, "Voltar ao canvas (Esc)", "Back to the canvas (Esc)") } else { crate::cards::tools::pick(app, "Abrir grande", "Open large") });
    if widen.hovered() {
        draw::fill(ui, wide, 6.0 * z, t.bg_hover);
    }
    crate::ui::glyph(app, ui, if in_big { "minimize-2" } else { "maximize-2" }, wide.center() - Vec2::splat(6.0 * z), 12.0 * z, if widen.hovered() { t.fg } else { t.fg_muted });
    if widen.clicked() {
        BIG.with_borrow_mut(|b| b.0 = (!in_big).then(|| id.clone()));
        ui.ctx().request_repaint();
    }
    let mut right = if in_big { eye.left() } else { wide.left() } - 6.0 * z;
    if chain.len() > 1 {
        let at = chain.iter().position(|c| *c == id).map_or(0, |i| i + 1);
        right -= draw::text(ui, right, mid - 7.7 * z, 15.4 * z, &x.call("notebook.place", &[&at.to_string(), &chain.len().to_string()]), sans(11.0 * z, 400.0), t.fg_muted, Align2::RIGHT_TOP, None) + 6.0 * z;
    }
    let name = cells::names(&ws).into_iter().find(|(c, _)| *c == id).map(|(_, n)| n).unwrap_or_default();
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, &name, sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some((right - left).max(0.0)));
    let press = ui.interact(button, Id::NULL.with(("cell-run", id.as_str())), Sense::click()).on_hover_text(x.get("notebook.run"));
    if press.hovered() {
        draw::fill(ui, button, 6.0 * z, t.bg_hover);
    }
    crate::ui::glyph(app, ui, "play", button.center() - Vec2::splat(6.0 * z), 12.0 * z, if press.hovered() { t.fg } else { t.fg_muted });
    let mut go = press.clicked();

    // The code, in the app's monospace font: as tall as its lines, at most 60 % of the body.
    let k = key(&id);
    let stored = f["code"].as_str().unwrap_or("").to_owned();
    let field = Id::NULL.with(("editor", k.as_str()));
    // Own (BUGS #90): a cell just added takes the keyboard.
    if ui.ctx().data(|d| d.get_temp::<String>(Id::NULL.with(FOCUS))).as_deref() == Some(id.as_str()) {
        ui.ctx().data_mut(|d| d.remove::<String>(Id::NULL.with(FOCUS)));
        ui.ctx().memory_mut(|m| m.request_focus(field));
    }
    let focused = ui.ctx().memory(|m| m.has_focus(field));
    let e = editor::open(app, &k);
    if !e.loaded || (e.unsaved.is_none() && !focused && e.text != stored) {
        // Its first paint, or the code changed elsewhere (`orkestri cell edit`).
        e.text = stored.clone();
        e.loaded = true;
    }
    let lines = e.text.split('\n').count().max(1) as f32;
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + HEADER * z), r.max);
    // Own (BUGS #114): Ctrl+wheel over the body changes the text size (the canvas leaves a card's body its wheel).
    // ponytail: a step per wheel event; a touchpad's many small ones go fast.
    let mut size = font_size(app);
    let notches: f32 = ui.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::MouseWheel { delta, modifiers, .. } if modifiers.ctrl => Some(delta.y.signum()), _ => None }).sum());
    if notches != 0.0 && ui.rect_contains_pointer(body) {
        size = stepped(size, notches);
        set_font_size(app, size);
    }
    // Own (owner request 2026-12-02, BUGS #494): a dynamic cell shows all its code and all its outputs, the card taking
    // the height they need; a fixed one gives its code up to 60 % and scrolls.
    // BUGS #590: in a perfect grid the cells keep the grid's size (a dynamic one would break it).
    let grow = !in_big && super::grows(app, card, false) && !(is_notebook(&ws, &chain) && layout_of(&ws, &chain).0);
    let code_h = if hidden { 0.0 } else { code_height(lines, size, if grow { f32::INFINITY } else { body.height() / z }) * z };
    let code = Rect::from_min_size(body.min, Vec2::new(body.width(), code_h.min(body.height())));
    if !hidden {
        ui.painter().with_clip_rect(ui.clip_rect()).rect_filled(code, 0.0, t.bg_elevated);
    }
    if focused && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Enter)) {
        go = true;
    }
    // Own (BUGS #90): Alt+Enter runs it and adds the next cell, as in Jupyter.
    let add = focused && ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::Enter));
    let look = editor::Look { font: Some("Cascadia Mono"), size, wrap: false, markdown: false, read_only: card.node["isLocked"] == true, ink: t.fg, padding: PAD, line: CODE_LINE, base: Default::default(), live: None, code: Some(("python", [t.accent_text(), t.success, t.fg_muted, t.warning])) };
    let typed_before = app.editors.open.get(&k).map(|e| e.text.clone());
    if !hidden && focused && !look.read_only {
        complete_keys(app, ui, &ws, &chain, &id, &k);
    }
    if !hidden {
        editor::show(app, ui, &k, code, z, &look);
    }
    if !hidden && focused && !look.read_only {
        complete_list(app, ui, &ws, &chain, &id, &k, typed_before, size * z);
    }
    // Typed code is kept 400 ms after the last key, as a note's text.
    let now = ui.input(|i| i.time);
    if let Some(at) = app.editors.open.get(&k).and_then(|e| e.unsaved) {
        if now - at >= 0.4 {
            let text = app.editors.open[&k].text.clone();
            save(app, card.workspace_id, &id, &text);
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.4 - (now - at)));
        }
    }
    if go || add {
        run(app, card.workspace_id, &id, false);
    }
    if add {
        add_after(app, ui, card.workspace_id, &id);
    }

    // The outputs, under a rule; what the kernel says when there is nothing else to show.
    let out = Rect::from_min_max(Pos2::new(r.left(), code.bottom()), r.max);
    if out.height() < 2.0 * z {
        if grow {
            super::fit(app, card, code_h + 40.0 * z - body.height());
        }
        return add_button(app, ui, card, &id);
    }
    ui.painter().with_clip_rect(ui.clip_rect()).hline(out.x_range(), out.top(), egui::Stroke::new(z, t.border));
    let outputs: Vec<Value> = ran.map_or_else(|| f["outputs"].as_array().cloned().unwrap_or_default(), |l| l.outputs.clone());
    let note = match notebook::status(&chain) {
        Status::Failed(why) if why == notebook::NO_KERNEL => Some((x.get("notebook.noKernel").to_owned(), t.warning)),
        Status::Failed(why) => Some((x.call("notebook.failed", &[&why]), t.destructive)),
        // Own (BUGS #86): the extension's first install prepares its Python (download, ipykernel) before a kernel starts.
        Status::Starting | Status::Off if notebook::is_preparing() && (running || outputs.is_empty() || live.as_ref().is_some_and(|l| l.queued)) => Some((x.get("notebook.preparing").to_owned(), t.fg_muted)),
        Status::Starting if running || live.as_ref().is_some_and(|l| l.queued) => Some((x.get("notebook.starting").to_owned(), t.fg_muted)),
        _ if live.as_ref().is_some_and(|l| l.queued && !l.running) => Some((x.get("notebook.queued").to_owned(), t.fg_muted)),
        _ => None,
    };
    let inner = Rect::from_min_max(out.min + Vec2::new(0.0, z), out.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt(("cell-out", id.as_str())));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    // Whole points throughout: egui marks a scrolled area whose edge falls between pixels (debug builds).
    child.style_mut().spacing.item_spacing = Vec2::new(0.0, (4.0 * z).round());
    child.style_mut().spacing.scroll.floating = true;
    let width = (inner.width() - 2.0 * PAD * z).max(10.0);
    // Own (owner report 2026-12-17, BUGS #612): "as imagens não estão dando fit... a imagem recortada": a fixed cell's
    // outputs stuck to their end cut the picture at their top. With a picture they stay at the top (a run still follows
    // its output to the end), and a picture fits the height shown as well as the width.
    // BUGS #626: what is printed, in its parts; a table stays at its top too, where its headings are.
    let prints: Vec<Vec<Printed>> = outputs.iter().map(|o| match o["output_type"].as_str() {
        Some("stream") if o["name"] != "stderr" => printed(cells::joined(&o["text"]).trim_end()),
        Some("stream" | "error") => vec![],
        _ => printed(&cells::joined(&o["data"]["text/plain"])),
    }).collect();
    let pictured = outputs.iter().any(|o| o["data"]["image/png"].is_string()) || prints.iter().flatten().any(|p| matches!(p, Printed::Table(_)));
    let tall = if grow { f32::INFINITY } else { (inner.height() - 2.0 * PAD * z).max(40.0 * z) };
    let scrolled = egui::ScrollArea::vertical().id_salt(("cell-out-scroll", id.as_str())).auto_shrink([false, false]).stick_to_bottom(running || !pictured).show(&mut child, |ui| {
        ui.add_space((PAD * z - 4.0 * z).round());
        let block = |ui: &mut Ui, text: &str, ink: Color32, paper: Option<Color32>| {
            let mut job = LayoutJob::simple(cells::clip(text, SHOWN), egui::FontId::monospace(size * z), ink, width);
            job.round_output_to_gui = false;
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let (rect, _) = ui.allocate_exact_size(Vec2::new(inner.width(), g.size().y.ceil()), Sense::hover());
            if let Some(p) = paper {
                ui.painter().rect_filled(rect.shrink2(Vec2::new(PAD * z - 3.0 * z, -z)), 3.0 * z, p);
            }
            ui.painter().galley(rect.min + Vec2::new(PAD * z, 0.0), g, ink);
        };
        if let Some((text, ink)) = &note {
            block(ui, text, *ink, None);
        }
        for (n, o) in outputs.iter().enumerate() {
            let data = &o["data"];
            match o["output_type"].as_str().unwrap_or_default() {
                "stream" if o["name"] == "stderr" => block(ui, cells::joined(&o["text"]).trim_end(), t.fg, Some(t.destructive.gamma_multiply(0.12))),
                "error" => {
                    let trace: Vec<String> = o["traceback"].as_array().into_iter().flatten().filter_map(Value::as_str).map(cells::plain).collect();
                    let text = if trace.iter().all(|l| l.trim().is_empty()) { format!("{}: {}", cells::joined(&o["ename"]), cells::joined(&o["evalue"])) } else { trace.join("\n") };
                    block(ui, &text, t.destructive, None);
                }
                kind if kind != "stream" && data["image/png"].is_string() => picture(app, ui, &id, n, data["image/png"].as_str().unwrap_or_default(), z, width, tall),
                // Own (owner request 2026-12-17, BUGS #610): "mostrar tabelas": an HTML table (a pandas DataFrame) as one.
                _ if let Some(rows) = html_table(&cells::joined(&data["text/html"])) => table(ui, &rows, (id.as_str(), n), size * z, z, t),
                _ => for (i, part) in prints[n].iter().enumerate() {
                    match part {
                        Printed::Text(text) => block(ui, text, t.fg, None),
                        Printed::Table(rows) => table(ui, rows, (id.as_str(), n * 1000 + i), size * z, z, t),
                    }
                },
            }
        }
        ui.add_space((PAD * z).round());
    });
    if grow {
        // Own (owner report 2026-12-16, BUGS #584): "quando uso o dinâmico ele volta a ficar piscando": a scrolled area is at
        // least 64 tall, so with a few px left for the outputs it said 64 were there; the card shrank too far, left no room
        // for them, grew back, every frame. What is there is the outputs' own rect.
        super::fit(app, card, code_h - code.height() + scrolled.content_size.y - inner.height());
    }
    // Own (owner request 2026-12-17, BUGS #607): "depois que passar pra uma célula ela fica com alguma animação da cor do
    // tema mostrando que tá carregando": once the run has come down the arrow (the first cell at once), energy runs
    // round the cell's edge until it is done.
    if let Some(since) = live.as_ref().filter(|l| l.running).and_then(|l| l.since)
        && (chain.first() == Some(&id) || since.elapsed().as_secs_f32() >= passage(app))
    {
        energy(ui, r, z, t.accent, ui.input(|i| i.time) as f32);
        ui.ctx().request_repaint();
    }
    add_button(app, ui, card, &id);
}

/// How long the run takes down the arrow into the next cell: one way of the connections' animation, else 0.9 s.
pub fn passage(app: &App) -> f32 {
    let anim = crate::canvas::flight::setting(&app.store.state.preferences, &app.themes.backdrop[2]);
    if anim.moves() { (anim.ms / 2000.0).max(0.3) } else { 0.9 }
}

/// A running cell: its edge breathes in `color` while a bright head with a fading tail goes round it.
fn energy(ui: &Ui, r: Rect, z: f32, color: Color32, now: f32) {
    let painter = ui.painter().with_clip_rect(r.expand(16.0 * z));
    let rad = 8.125 * z;
    let mut edge = vec![];
    for (c, from) in [(Pos2::new(r.right() - rad, r.top() + rad), -90.0f32), (Pos2::new(r.right() - rad, r.bottom() - rad), 0.0), (Pos2::new(r.left() + rad, r.bottom() - rad), 90.0), (Pos2::new(r.left() + rad, r.top() + rad), 180.0)] {
        for s in 0..=6 {
            let a = (from + 15.0 * s as f32).to_radians();
            edge.push(c + Vec2::new(a.cos(), a.sin()) * rad);
        }
    }
    edge.push(edge[0]);
    let breath = 0.5 + 0.5 * (now * 3.0).sin();
    painter.add(egui::Shape::closed_line(edge.clone(), egui::Stroke::new(6.0 * z, color.gamma_multiply(0.08 + 0.1 * breath))));
    painter.add(egui::Shape::closed_line(edge.clone(), egui::Stroke::new(1.5 * z, color.gamma_multiply(0.45 + 0.3 * breath))));
    let total = crate::canvas::flight::length(&edge);
    let twice: Vec<Pos2> = edge.iter().chain(&edge[1..]).copied().collect();
    let head = (now / 1.6).fract() * total + total;
    let tail = total * 0.3;
    for i in 0..32 {
        let fade = (i + 1) as f32 / 32.0;
        let part = crate::canvas::flight::slice(&twice, head - tail * (1.0 - i as f32 / 32.0), head - tail * (1.0 - fade));
        if part.len() > 1 {
            painter.add(egui::Shape::line(part.clone(), egui::Stroke::new((4.0 + 8.0 * fade) * z, color.gamma_multiply(0.12 * fade * fade))));
            painter.add(egui::Shape::line(part, egui::Stroke::new((1.5 + 2.0 * fade) * z, color.lerp_to_gamma(Color32::WHITE, 0.3 * fade).gamma_multiply(fade))));
        }
    }
    let at = crate::canvas::flight::slice(&twice, head, head + 1.0).first().copied().unwrap_or(edge[0]);
    painter.circle_filled(at, 7.0 * z, color.gamma_multiply(0.3));
    painter.circle_filled(at, 3.0 * z, Color32::WHITE.gamma_multiply(0.9));
}

/// Own (owner request 2026-12-17, BUGS #601): the completion list of the cell that has the keyboard: its asked answer,
/// the matches, the chars they replace and the one chosen.
struct Completing {
    cell: String,
    asked: Option<std::sync::mpsc::Receiver<notebook::Completion>>,
    /// Tab asked: a single match goes in at once.
    tab: bool,
    items: Vec<String>,
    range: std::ops::Range<usize>,
    chosen: usize,
}

thread_local! {
    static COMPLETING: std::cell::RefCell<Option<Completing>> = const { std::cell::RefCell::new(None) };
}

fn ask_completion(app: &App, ws: &Value, chain: &[String], id: &str, k: &str, tab: bool) {
    let Some(e) = app.editors.open.get(k) else { return };
    let at = e.kept.as_ref().map_or(e.text.chars().count(), |r| r.end);
    let asked = notebook::complete(ws, chain.to_vec(), e.text.clone(), at);
    COMPLETING.with_borrow_mut(|c| *c = Some(Completing { cell: id.to_owned(), asked: Some(asked), tab, items: vec![], range: at..at, chosen: 0 }));
}

/// The list's keys, taken before the editor sees them: Ctrl+Space (or Tab after a word or a dot) asks; with the list
/// open, the arrows choose, Enter or Tab takes, Escape closes.
fn complete_keys(app: &mut App, ui: &mut Ui, ws: &Value, chain: &[String], id: &str, k: &str) {
    let open = COMPLETING.with_borrow(|c| c.as_ref().is_some_and(|c| c.cell == id && !c.items.is_empty()));
    if open {
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            COMPLETING.with_borrow_mut(|c| *c = None);
            return;
        }
        let step = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown) as i32 - i.consume_key(Modifiers::NONE, Key::ArrowUp) as i32);
        COMPLETING.with_borrow_mut(|c| if let Some(c) = c.as_mut() {
            c.chosen = (c.chosen as i32 + step).rem_euclid(c.items.len() as i32) as usize;
        });
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab)) {
            take_completion(app, ui, k, None);
        }
        return;
    }
    let before = app.editors.open.get(k).and_then(|e| {
        let r = e.kept.clone()?;
        (r.start == r.end).then(|| e.text.chars().nth(r.end.checked_sub(1)?)).flatten()
    });
    let word = before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
    if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Space)) {
        ask_completion(app, ws, chain, id, k, false);
    } else if word && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
        ask_completion(app, ws, chain, id, k, true);
    }
}

/// The match chosen (or `pick`) in place of what it completes; the list closes.
fn take_completion(app: &mut App, ui: &Ui, k: &str, pick: Option<usize>) {
    let Some(c) = COMPLETING.with_borrow_mut(Option::take) else { return };
    let Some(with) = c.items.get(pick.unwrap_or(c.chosen)) else { return };
    if let Some(e) = app.editors.open.get_mut(k) {
        editor::put(ui, e, c.range.clone(), with);
    }
}

/// The kernel's answer taken in; the list under the caret; typing while it is open asks again (it narrows), a word
/// typed after a dot asks too.
#[allow(clippy::too_many_arguments)]
fn complete_list(app: &mut App, ui: &mut Ui, ws: &Value, chain: &[String], id: &str, k: &str, typed_before: Option<String>, text_size: f32) {
    let t = app.theme;
    let changed = app.editors.open.get(k).map(|e| &e.text) != typed_before.as_ref();
    let open = COMPLETING.with_borrow(|c| c.as_ref().is_some_and(|c| c.cell == id));
    let dot = changed && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(t) if t == ".")));
    if changed && (open || dot) {
        ask_completion(app, ws, chain, id, k, false);
    }
    let got = COMPLETING.with_borrow_mut(|c| {
        let c = c.as_mut().filter(|c| c.cell == id)?;
        match c.asked.as_ref()?.try_recv() {
            Ok(answer) => Some(answer.map(|(items, start, end)| (items, start..end, c.tab))),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(String::new())),
        }
    });
    match got {
        Some(Ok((items, range, tab))) if !items.is_empty() => {
            let single = tab && items.len() == 1;
            COMPLETING.with_borrow_mut(|c| if let Some(c) = c.as_mut() {
                (c.items, c.range, c.chosen, c.asked) = (items, range, 0, None);
            });
            if single {
                take_completion(app, ui, k, Some(0));
                return;
            }
        }
        // Nothing to offer (or the kernel could not answer): no list.
        Some(_) => COMPLETING.with_borrow_mut(|c| *c = None),
        None => {}
    }
    let Some(at) = app.editors.open.get(k).and_then(|e| e.caret_at) else { return };
    let shown = COMPLETING.with_borrow(|c| c.as_ref().filter(|c| c.cell == id && !c.items.is_empty()).map(|c| (c.items.clone(), c.chosen)));
    let Some((items, chosen)) = shown else { return };
    let row = (text_size * 1.6).round();
    let first = chosen.saturating_sub(7);
    let mut picked = None;
    egui::Area::new(Id::NULL.with(("cell-complete", id))).order(egui::Order::Foreground).fixed_pos(at + Vec2::new(0.0, 2.0)).show(ui.ctx(), |ui| {
        egui::Frame::NONE.fill(t.bg_elevated).stroke(egui::Stroke::new(1.0, t.border_strong)).corner_radius(6.0).inner_margin(4.0).show(ui, |ui| {
            for (n, item) in items.iter().enumerate().skip(first).take(8) {
                let width = (items.iter().map(|i| i.chars().count()).max().unwrap_or(4) as f32 * text_size * 0.62 + 16.0).clamp(120.0, 420.0);
                let (rect, press) = ui.allocate_exact_size(Vec2::new(width, row), Sense::click());
                if n == chosen || press.hovered() {
                    ui.painter().rect_filled(rect, 4.0, if n == chosen { t.accent.gamma_multiply(0.35) } else { t.bg_hover });
                }
                ui.painter().text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, item, egui::FontId::monospace(text_size), t.fg);
                if press.clicked() {
                    picked = Some(n);
                }
            }
        });
    });
    if let Some(n) = picked {
        take_completion(app, ui, k, Some(n));
    }
}

/// What tells a cell just added to take the keyboard (its id, in egui's temporary data).
const FOCUS: &str = "ork-cell-focus";

/// Own (owner request 2026-11-19, BUGS #90): the "+" on the bottom edge of cell `id` while the pointer is over it.
fn add_button(app: &mut App, ui: &mut Ui, card: &Card, id: &str) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    if card.node["isLocked"] == true || IN_BIG.get() || !ui.rect_contains_pointer(r) {
        return;
    }
    let plus = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 15.0 * z), Vec2::splat(22.0 * z));
    let b = ui.interact(plus, Id::NULL.with(("cell-add", id)), Sense::click()).on_hover_text(app.texts.get("notebook.addBelow"));
    draw::rounded(ui, plus, 11.0 * z, if b.hovered() { t.accent } else { t.bg_elevated }, egui::Stroke::new(z, if b.hovered() { t.accent } else { t.border_strong }));
    crate::ui::glyph(app, ui, "plus", plus.center() - Vec2::splat(6.5 * z), 13.0 * z, if b.hovered() { Color32::WHITE } else { t.fg });
    if b.clicked() {
        add_after(app, ui, card.workspace_id, id);
    }
}

/// Own (BUGS #90): a new cell after cell `id` (cells::insert_after): under it and as wide, linked after it; in the middle
/// of a pipeline between it and the next one, the cells under it moving down. It is brought to view (the canvas puts it
/// in the middle, the simple view shows it) with its code field focused.
pub(crate) fn add_after(app: &mut App, ui: &Ui, workspace_id: &str, id: &str) {
    let ws = self::workspace(app, workspace_id);
    let Some(at) = cells::insert_after(&ws, id, 320.0) else { return };
    let new = ork_core::random_uuid();
    let z = ws["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let stamp = ork_store::iso_now();
    let (x, y, w, h) = at.frame;
    let fields = json!({ "name": free_name(app, Some(&ws)), "code": "", "outputs": [] });
    let node = json!({ "id": new, "frame": { "x": x, "y": y, "width": w, "height": h }, "zIndex": z, "isLocked": false, "isRedacted": false,
        "groupId": null, "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": KIND, KIND: fields } });
    if app.store.change("node.create", workspace_id, vec![node]).is_err() {
        return;
    }
    for (m, (x, y, w, h)) in &at.moved {
        let _ = app.store.change("node.setFrame", workspace_id, vec![json!(m), json!({ "x": x, "y": y, "width": w, "height": h })]);
    }
    let links = ws[cells::LINKS].as_array().cloned().unwrap_or_default();
    for link in &at.rewired {
        let next = links.iter().find(|l| l["id"] == link.as_str()).and_then(|l| l["cellNodeIdB"].as_str());
        let _ = app.store.change("connection.delete", workspace_id, vec![json!(link)]);
        if let Some(next) = next {
            let _ = app.store.change("connection.createCellConnection", workspace_id, vec![json!(new), json!(next)]);
        }
    }
    let _ = app.store.change("connection.createCellConnection", workspace_id, vec![json!(id), json!(new)]);
    app.canvas.reveal = Some(new.clone());
    ui.ctx().data_mut(|d| d.insert_temp(Id::NULL.with(FOCUS), new));
}

/// A row of the header's menu.
#[derive(Clone)]
enum Pick {
    Add,
    Python(Option<std::path::PathBuf>),
    /// BUGS #571: the notebook's columns.
    Columns(u64),
    /// BUGS #571: the pipeline shown as a notebook, or as separate cards.
    Notebook(bool),
}

/// Own (owner request 2026-11-19, BUGS #86): the menu of the header's glyph, while open: "add a cell below" (BUGS #90),
/// then the Python the kernels run on, the one in use checked: the extension's own (the default), then each Python of
/// the computer that has ipykernel.
fn header_menu(app: &mut App, ui: &mut Ui, workspace_id: &str, id: &str) {
    let key = format!("cell-menu:{id}");
    if !app.editors.menus.contains_key(&key) {
        return;
    }
    let x = app.texts;
    let using = notebook::python().ok();
    let row = |label: String, p: Option<std::path::PathBuf>| {
        let on = match (&using, &p) {
            (Some((_, true)), None) => true,
            (Some((u, false)), Some(p)) => u == p,
            _ => false,
        };
        let row = crate::menu::Item::row(label, Pick::Python(p));
        if on { row.icon("check") } else { row }
    };
    let mut items = vec![crate::menu::Item::row(x.get("notebook.addBelow"), Pick::Add).icon("plus"), crate::menu::Item::separator()];
    // BUGS #571: how the notebook lays its cells out (kept on its first cell).
    let ws = workspace(app, workspace_id);
    let chain = cells::chain_of(&ws, id);
    if chain.len() > 1 {
        let shown = is_notebook(&ws, &chain);
        let row = crate::menu::Item::row(if x.english { "Show as a notebook" } else { "Mostrar como notebook" }, Pick::Notebook(!shown));
        items.push(if shown { row.icon("check") } else { row });
    }
    if is_notebook(&ws, &chain) {
        let fallback = app.store.state.preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
        let now = columns_of(&ws, &chain, fallback) as u64;
        items.push(crate::menu::Item::not(if x.english { "Notebook columns" } else { "Colunas do notebook" }));
        for n in 1..=4u64 {
            let row = crate::menu::Item::row(n.to_string(), Pick::Columns(n));
            items.push(if n == now { row.icon("check") } else { row });
        }
        items.push(crate::menu::Item::separator());
    }
    items.extend([crate::menu::Item::not(x.get("notebook.python")), row(x.get("notebook.ownPython").to_owned(), None)]);
    let machine = notebook::machine_pythons();
    items.push(crate::menu::Item::separator());
    if machine.is_empty() {
        items.push(crate::menu::Item::not(x.get("notebook.noMachinePython")));
    }
    for p in machine {
        items.push(row(x.call("notebook.machinePython", &[&p.to_string_lossy()]), Some(p)));
    }
    match super::tools::menu(app, ui, &key, &items) {
        Some(Pick::Add) => add_after(app, ui, workspace_id, id),
        Some(Pick::Python(p)) => notebook::choose(p.as_deref()),
        Some(Pick::Columns(n)) => {
            if let Some(head) = cells::chain_of(&workspace(app, workspace_id), id).first() {
                set_columns(app, workspace_id, head, n as usize);
            }
        }
        Some(Pick::Notebook(on)) => {
            if let Some(head) = cells::chain_of(&workspace(app, workspace_id), id).first() {
                let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "notebook": on } } })]);
            }
        }
        None => {}
    }
}

/// Output `n` of cell `id`, a PNG, as a texture, decoded once.
fn texture_of(app: &mut App, ctx: &egui::Context, id: &str, n: usize, png: &str) -> Option<egui::TextureHandle> {
    let cache = format!("cell:{id}:{n}:{}", png.len());
    app.editors.images.entry(cache.clone()).or_insert_with(|| {
        let bytes = ork_core::b64_decode(&png.replace(['\n', '\r'], ""));
        // BUGS #561: at most 4096 px a side (a texture's limit).
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
        let img = if img.width().max(img.height()) > 4096 { img.thumbnail(4096, 4096) } else { img }.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        Some(ctx.load_texture(cache, egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR))
    }).clone()
}

/// A PNG output at its own size (shrunk to the card's width), decoded once.
fn picture(app: &mut App, ui: &mut Ui, id: &str, n: usize, png: &str, z: f32, width: f32, tall: f32) {
    let Some(texture) = texture_of(app, ui.ctx(), id, n, png) else { return };
    let natural = texture.size_vec2() * z;
    let size = natural * (width / natural.x).min(tall / natural.y).min(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width + 2.0 * PAD * z, size.y.ceil()), Sense::hover());
    let at = Rect::from_min_size(rect.min + Vec2::new(PAD * z, 0.0), size);
    ui.painter().image(texture.id(), at, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    // BUGS #609: a press on it shows it big.
    let open = ui.interact(at, Id::NULL.with(("cell-picture-open", id, n)), Sense::click());
    if open.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
    }
    if open.clicked() {
        BIG.with_borrow_mut(|b| b.1 = Some(format!("cell:{id}:{n}:{}", png.len())));
        VIEW.set((1.0, Vec2::ZERO, u64::MAX));
        ui.ctx().request_repaint();
    }
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, &links, connecting, bar));
    slot.links = links;
}

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, links: &[Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let x = app.texts;
    let id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let ws = workspace(app, card.workspace_id);
    let chain = cells::chain_of(&ws, &id);
    let busy = chain.iter().any(|c| notebook::live(c).is_some_and(|l| l.running || l.queued));
    let kernel = matches!(notebook::status(&chain), Status::Ready(_) | Status::Starting);
    let clicked = |r: Option<egui::Response>| r.is_some_and(|r| r.clicked());
    if clicked(bar.tool(app, ui, "play", x.get("notebook.run"), false, false)) {
        run(app, card.workspace_id, &id, false);
    }
    if clicked(bar.tool(app, ui, "fast-forward", x.get("notebook.runPipeline"), false, false)) {
        run(app, card.workspace_id, &id, true);
    }
    bar.separator(app, ui);
    if clicked(bar.tool(app, ui, "square", x.get("notebook.interrupt"), false, !busy)) && busy {
        notebook::interrupt(&chain);
    }
    if clicked(bar.tool(app, ui, "rotate-ccw", x.get("notebook.restart"), false, !kernel)) && kernel {
        notebook::restart(&chain);
    }
    bar.separator(app, ui);
    // Own (BUGS #114): the cells' text size.
    let size = font_size(app);
    // Own (owner request 2026-11-25, BUGS #270): "− 14px +", the number dragged or typed.
    let limits = crate::cards::number_drag::Limits { step: 1, min: 8, max: 32 };
    if let Some(v) = bar.size(app, ui, Id::NULL.with("notebook-size"), size.round() as i64, limits) {
        set_font_size(app, v as f32);
    }
    bar.separator(app, ui);
    // Own (owner request 2026-12-02, BUGS #494): dynamic (grows with its code and outputs) or fixed (scrolls).
    let on = super::grows(app, card, false);
    if bar.grow(app, ui, on) {
        super::set_grows(app, card.workspace_id, card.node, !on);
    }
    bar.separator(app, ui);
    if clicked(bar.tool(app, ui, "file-output", x.get("notebook.export"), false, false)) {
        export(app, ui, &ws, &chain);
    }
    // Own (owner report 2026-12-17, BUGS #590): "sair dos cards não dá pra voltar": loose cells of a pipeline go back
    // into their notebook from here.
    if chain.len() > 1 && !is_notebook(&ws, &chain)
        && clicked(bar.tool(app, ui, "notebook-tabs", tools::pick(app, "Juntar em notebook", "Join into a notebook"), false, false))
        && let Some(head) = chain.first()
    {
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "notebook": true } } })]);
    }
    bar.separator(app, ui);
    let mut ask = bar.link_tools(app, ui, &id, links, connecting);
    bar.separator(app, ui);
    if clicked(bar.trash(app, ui, x.get("notebook.delete"))) {
        ask = Some(Ask::Delete);
    }
    ask
}

/// Own (owner request 2026-12-16, BUGS #583): "quando clica no grupo tem que aparecer aquela sub barra pra apagar,
/// dinâmico tem que funcionar também, colunas e etc": the bar of a whole notebook (all its cells selected): run all,
/// stop, restart, the text size, dynamic or fixed (every cell), its columns, export, loose cards and delete them all.
pub fn notebook_tools(app: &mut App, ui: &mut Ui, workspace_id: &str, chain: &[String], bar: &mut Bar) -> Option<Ask> {
    let x = app.texts;
    let english = x.english;
    let ws = workspace(app, workspace_id);
    let head = chain.first()?.clone();
    let head_node = ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == head.as_str()).cloned().unwrap_or_default();
    let busy = chain.iter().any(|c| notebook::live(c).is_some_and(|l| l.running || l.queued));
    let kernel = matches!(notebook::status(chain), Status::Ready(_) | Status::Starting);
    let clicked = |r: Option<egui::Response>| r.is_some_and(|r| r.clicked());
    if clicked(bar.tool(app, ui, "fast-forward", x.get("notebook.runPipeline"), false, false)) {
        run(app, workspace_id, &head, true);
    }
    if clicked(bar.tool(app, ui, "square", x.get("notebook.interrupt"), false, !busy)) && busy {
        notebook::interrupt(chain);
    }
    if clicked(bar.tool(app, ui, "rotate-ccw", x.get("notebook.restart"), false, !kernel)) && kernel {
        notebook::restart(chain);
    }
    bar.separator(app, ui);
    let size = font_size(app);
    let limits = crate::cards::number_drag::Limits { step: 1, min: 8, max: 32 };
    if let Some(v) = bar.size(app, ui, Id::NULL.with("notebook-size"), size.round() as i64, limits) {
        set_font_size(app, v as f32);
    }
    bar.separator(app, ui);
    let on = app.store.state.preferences["growsByKind"][KIND].as_bool().or_else(|| head_node["content"][KIND]["grow"].as_bool()).unwrap_or(false);
    if bar.grow(app, ui, on) {
        super::set_grows(app, workspace_id, &head_node, !on);
    }
    bar.separator(app, ui);
    let fallback = app.store.state.preferences["notebookColumns"].as_u64().unwrap_or(1) as usize;
    let columns = columns_of(&ws, chain, fallback);
    if clicked(bar.tool(app, ui, "minus", if english { "Fewer columns" } else { "Menos colunas" }, false, columns <= 1)) && columns > 1 {
        set_columns(app, workspace_id, &head, columns - 1);
    }
    bar.label(app, ui, &format!("{columns} col."), if english { "Columns of the grid (the rows follow)" } else { "Colunas da grade (as linhas vêm delas)" });
    if clicked(bar.tool(app, ui, "plus", if english { "More columns" } else { "Mais colunas" }, false, columns >= 6)) && columns < 6 {
        set_columns(app, workspace_id, &head, columns + 1);
    }
    bar.separator(app, ui);
    // BUGS #590: the perfect grid and its padlock.
    let (uniform, locked) = layout_of(&ws, chain);
    if clicked(bar.tool(app, ui, "layout-grid", if uniform { if english { "Perfect grid (click: each cell its own size)" } else { "Grade perfeita (clique: cada célula com seu tamanho)" } } else if english { "Perfect grid: every cell the same size" } else { "Grade perfeita: todas as células do mesmo tamanho" }, uniform, false)) {
        let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "layout": if uniform { "custom" } else { "grid" } } } })]);
    }
    if uniform && clicked(bar.tool(app, ui, "lock", if locked { if english { "Locked: resizing one resizes all (click to unlock)" } else { "Travado: redimensionar uma redimensiona todas (clique para destravar)" } } else if english { "Unlocked: resizing one makes the grid custom (click to lock)" } else { "Destravado: redimensionar uma vira personalizado (clique para travar)" }, locked, false)) {
        let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "layoutLock": !locked } } })]);
    }
    // Own (owner request 2026-12-17, BUGS #586): "esconder o código e ficar só com o resultado": every cell's code, its
    // own eyes set back to the notebook's choice.
    let hiding = head_node["content"][KIND]["hideCode"] == true;
    if clicked(bar.tool(app, ui, if hiding { "eye" } else { "eye-off" }, if hiding { if english { "Show the code" } else { "Mostrar o código" } } else if english { "Hide the code (results only)" } else { "Esconder o código (só os resultados)" }, hiding, false)) {
        let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "hideCode": !hiding } } })]);
        for c in chain {
            let _ = app.store.change("node.patch", workspace_id, vec![json!(c), json!({ "content": { "kind": KIND, "patch": { "codeHidden": null } } })]);
        }
    }
    if clicked(bar.tool(app, ui, "file-output", x.get("notebook.export"), false, false)) {
        export(app, ui, &ws, chain);
    }
    if clicked(bar.tool(app, ui, "ungroup", if english { "Separate cards (the pipeline stays)" } else { "Cards soltos (o pipeline continua)" }, false, false)) {
        let _ = app.store.change("node.patch", workspace_id, vec![json!(head), json!({ "content": { "kind": KIND, "patch": { "notebook": false } } })]);
    }
    bar.separator(app, ui);
    clicked(bar.trash(app, ui, if english { "Delete the notebook (all its cells)" } else { "Apagar o notebook (todas as células)" })).then_some(Ask::Delete)
}

/// Writes pipeline `chain` of `ws` as a `.ipynb` where the person picks.
fn export(app: &mut App, ui: &Ui, ws: &Value, chain: &[String]) {
    let x = app.texts;
    let nodes = ws["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let fields: Vec<(&str, &Value)> = chain.iter().filter_map(|c| Some((c.as_str(), nodes.iter().find(|n| n["id"] == c.as_str()).and_then(cells::fields)?))).collect();
    let first = fields.first().and_then(|(_, f)| f["name"].as_str()).unwrap_or("notebook").replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let options = json!({ "title": x.get("notebook.export"), "defaultPath": format!("{first}.ipynb"), "filters": [{ "name": "Jupyter Notebook", "extensions": ["ipynb"] }] });
    let Ok(Some(to)) = crate::desktop_host::os::save_dialog(&options) else { return };
    let text = match std::fs::write(&to, serde_json::to_string_pretty(&cells::to_ipynb(&fields)).unwrap_or_default()) {
        Ok(()) => x.call("notebook.exported", &[&to]),
        Err(e) => x.call("notebook.notExported", &[&e.to_string()]),
    };
    crate::ui::toast(app, ui, &text);
}

/// A `.ipynb` the person picks, as a chain of cells from `at` (canvas px) down, each linked to the one before.
pub fn import(app: &mut App, ui: &Ui, workspace: &str, at: (f64, f64)) {
    let x = app.texts;
    let options = json!({ "title": x.get("notebook.import"), "properties": ["openFile"], "filters": [{ "name": "Jupyter Notebook", "extensions": ["ipynb"] }] });
    let Some(path) = crate::desktop_host::os::open_dialog(&options).ok().and_then(|p| p.into_iter().next()) else { return };
    let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())).and_then(|nb| cells::from_ipynb(&nb));
    let list = match read {
        Ok(list) if !list.is_empty() => list,
        Ok(_) => return crate::ui::toast(app, ui, &x.call("notebook.notImported", &[x.get("notebook.noCells")])),
        Err(e) => return crate::ui::toast(app, ui, &x.call("notebook.notImported", &[&e])),
    };
    let (mut before, mut made) = (None::<String>, 0);
    for (i, mut f) in list.into_iter().enumerate() {
        let ws = self::workspace(app, workspace);
        if f["name"].as_str().is_none_or(|n| n.trim().is_empty()) {
            f["name"] = json!(free_name(app, Some(&ws)));
        }
        let id = ork_core::random_uuid();
        let z = ws["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
        let stamp = ork_store::iso_now();
        let node = json!({ "id": id, "frame": { "x": (at.0 - 260.0).round(), "y": (at.1 - 160.0).round() + 360.0 * i as f64, "width": 520, "height": 320 }, "zIndex": z,
            "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": KIND, KIND: f } });
        if app.store.change("node.create", workspace, vec![node]).is_err() {
            break;
        }
        if let Some(b) = before {
            let _ = app.store.change("connection.createCellConnection", workspace, vec![json!(b), json!(id)]);
        }
        before = Some(id);
        made += 1;
    }
    crate::ui::toast(app, ui, &x.call("notebook.imported", &[&made.to_string()]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dataframe_is_read_as_its_rows() {
        let html = "<div><table class=\"dataframe\"><thead><tr><th></th><th>a &amp; b</th></tr></thead><tbody><tr><th>0</th><td>1.5</td></tr><tr><th>1</th><td>&lt;x&gt;</td></tr></tbody></table></div>";
        let rows = html_table(html).unwrap();
        assert_eq!(rows, vec![vec![("".into(), true), ("a & b".into(), true)], vec![("0".into(), true), ("1.5".into(), false)], vec![("1".into(), true), ("<x>".into(), false)]]);
        assert!(html_table("<p>none</p>").is_none());
    }

    // BUGS #626: the owner's cell prints its rows padded to each column's width.
    #[test]
    fn a_table_printed_in_aligned_columns_is_one_and_other_text_stays_text() {
        let table = |text: &str| match &printed(text)[..] { [Printed::Table(rows)] => Some(rows.iter().map(|r| r.iter().map(|c| c.0.clone()).collect::<Vec<_>>()).collect::<Vec<_>>()), _ => None };
        let own = "#  planta                  rooms  diff%  pIA.usd\n0  debug.png               3      2.75   -      \n3  Scherm_afbeelding 2026  0      0.0    -      \n";
        assert_eq!(table(own).unwrap(), [["#", "planta", "rooms", "diff%", "pIA.usd"], ["0", "debug.png", "3", "2.75", "-"], ["3", "Scherm_afbeelding 2026", "0", "0.0", "-"]]);
        // pandas' own print: the index has no heading, the columns are aligned to the right; one column is enough.
        assert_eq!(table("       name  size\n0     a.png    12\n1  long.png     3").unwrap(), [["", "name", "size"], ["0", "a.png", "12"], ["1", "long.png", "3"]]);
        assert_eq!(table("   size\n0    12\n1     3").unwrap(), [["", "size"], ["0", "12"], ["1", "3"]]);
        // A rule under the heading (tabulate) is no row.
        assert_eq!(table("a    b    c\n---  ---  ---\nx    y    z").unwrap(), [["a", "b", "c"], ["x", "y", "z"]]);
        // Text around it stays where it was.
        assert!(matches!(&printed(&format!("sidecar ok\n\n{own}\n[2 rows x 5 columns]"))[..], [Printed::Text(a), Printed::Table(_), Printed::Text(b)] if a == "sidecar ok" && b == "[2 rows x 5 columns]"));
        for text in ["ok", "", "def f(x):\n    if x:\n        return 1\n    return 2", "loss:  0.5\nacc:   0.9\nf1:    0.8", "2026-12-18  INFO  start\n2026-12-18  WARN  slow!\n2026-12-18  INFO  ended",
            "5 Scherm 2026 56s {'status': 'skipped'}\n6 Scherm 2026 151s {'status': 'skipped'}", "a\n\n\nb"] {
            assert_eq!(printed(text), [Printed::Text(text.to_owned())], "{text}");
        }
    }

    #[test]
    fn a_notebook_lays_its_cells_out_row_by_row() {
        let at = grid((0.0, 0.0), &[(100.0, 50.0), (100.0, 80.0), (100.0, 10.0)], 2);
        assert_eq!(at, vec![(0.0, 0.0), (100.0 + STACKED, 0.0), (0.0, 80.0 + ROW_GAP)]);
        assert_eq!(grid((5.0, 5.0), &[(100.0, 50.0), (100.0, 20.0)], 1), vec![(5.0, 5.0), (5.0, 55.0 + ROW_GAP)]);
        // BUGS #587: each keeps its width; a wider cell moves only the ones after it in its row.
        let at = grid((0.0, 0.0), &[(100.0, 10.0), (50.0, 10.0), (300.0, 10.0), (60.0, 10.0)], 2);
        assert_eq!(at[1], (100.0 + STACKED, 0.0));
        assert_eq!(at[3], (300.0 + STACKED, 10.0 + ROW_GAP));
    }

    // BUGS #114 (owner, 2026-11-20): the cells' text size steps by a point and stays readable; the code grows with it,
    // up to 60 % of the body, never under one line's 44.
    #[test]
    fn the_text_size_steps_within_bounds_and_the_code_grows_with_it() {
        assert_eq!((stepped(14.0, 1.0), stepped(14.0, -3.0), stepped(8.0, -1.0), stepped(32.0, 2.0)), (15.0, 11.0, 8.0, 32.0));
        assert!(code_height(3.0, 18.0, 400.0) > code_height(3.0, 14.0, 400.0));
        assert_eq!(code_height(3.0, 14.0, 400.0), 3.0 * 14.0 * CODE_LINE + 2.0 * PAD);
        assert_eq!((code_height(100.0, 14.0, 300.0), code_height(1.0, 8.0, 300.0)), (180.0, 44.0));
    }
}
