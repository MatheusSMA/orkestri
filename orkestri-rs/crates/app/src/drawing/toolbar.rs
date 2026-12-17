// ui/src/drawing/DrawToolbar.jsx and `.ork-draw-*` of ui/styles/drawing.css: the pill of the draw tool, in the canvas's
// contextual slot (`.ork-glass.ork-contextual`). Two uses:
//   armed:    the seven tools, the colour, the width, the stroke pattern, and with the rectangle its fill and corner
//             radius; every choice changes the draw state for the next strokes.
//   selected: the same controls without the tools, for one selected drawing; every choice is stored on it (drawing.patch).
// The size of the text of a shape follows: the selected shape's, or the one whose text is being written (U15b).
// Entry point: `show` (answers the rects it covers). Glyphs are the page's lucide geometry, rasterised here by resvg.
use super::layer::View;
use super::model::{self, COLORS, FILLS, Item, PATTERNS, RADIUS_DEFAULT, RADIUS_MAX, RADIUS_MIN, TOOLS, WIDTH_MIN, fmt, num, step_radius, step_width};
use super::shapes::{SHAPES, is_shape};
use crate::App;
use crate::cards::number_drag::{Limits, number_drag};
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, ColorImage, Id, Order, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, TextureOptions, Ui, Vec2};
use serde_json::{Value, json};

const GLYPHS: [(&str, &str); 19] = [
    // Own (BUGS #431): lucide's ellipsis-vertical, Excalidraw's "more".
    ("more", r#"<circle cx="12" cy="12" r="1"/><circle cx="12" cy="5" r="1"/><circle cx="12" cy="19" r="1"/>"#),
    // Own (BUGS #429): lucide's pointer, hand and locks.
    ("select", r#"<path d="M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z"/>"#),
    ("hand", r#"<path d="M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2"/><path d="M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2"/><path d="M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8"/><path d="M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15"/>"#),
    ("lock", r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#),
    ("unlock", r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/>"#),
    // Own (BUGS #428): lucide's diamond, circle, type and eraser.
    ("diamond", r#"<path d="M2.7 10.3a2.41 2.41 0 0 0 0 3.41l7.59 7.59a2.41 2.41 0 0 0 3.41 0l7.59-7.59a2.41 2.41 0 0 0 0-3.41l-7.59-7.59a2.41 2.41 0 0 0-3.41 0Z"/>"#),
    ("ellipse", r#"<circle cx="12" cy="12" r="10"/>"#),
    ("text", r#"<path d="M4 7V4h16v3"/><path d="M9 20h6"/><path d="M12 4v16"/>"#),
    ("eraser", r#"<path d="m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21"/><path d="M22 21H7"/><path d="m5 11 9 9"/>"#),
    ("pen", r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>"#),
    ("brush", r#"<path d="m14.622 17.897-10.68-2.913"/><path d="M18.376 2.622a1 1 0 1 1 3.002 3.002L17.36 9.643a.5.5 0 0 0 0 .707l.944.944a2.41 2.41 0 0 1 0 3.408l-.944.944a.5.5 0 0 1-.707 0L8.354 7.348a.5.5 0 0 1 0-.707l.944-.944a2.41 2.41 0 0 1 3.408 0l.944.944a.5.5 0 0 0 .707 0z"/><path d="M9 8c-1.804 2.71-3.97 3.46-6.583 3.948a.507.507 0 0 0-.302.819l7.32 8.883a1 1 0 0 0 1.185.204C12.735 20.405 16 16.792 16 15"/>"#),
    ("smart", r#"<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/><path d="M4 17v2"/><path d="M5 18H3"/>"#),
    ("arrow", r#"<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>"#),
    ("highlighter", r#"<path d="m9 11-6 6v3h9l3-3"/><path d="m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4"/>"#),
    ("line", r#"<path d="M4 12h16"/>"#),
    ("rectangle", r#"<path d="M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/>"#),
    ("minus", r#"<path d="M5 12h14"/>"#),
    ("plus", r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#),
    ("radius", r#"<path d="M20.34 17.52a10 10 0 1 0-2.82 2.82"/><path d="M13.41 13.41 17.59 17.59"/><circle cx="19" cy="19" r="2"/><circle cx="12" cy="12" r="2"/>"#),
];
/// Own (BUGS #457): the pencil group, and the tools the bar no longer offers (their drawings stay as they are).
const PENCILS: [&str; 4] = ["pen", "smart", "brush", "highlighter"];
// Own (owner 2026-12-01, BUGS #469): the arrow came back ("pode ser fora das formas, ela é importante").
const GONE: [&str; 1] = ["hand"];

fn glyph(name: &str) -> String {
    let inner = GLYPHS.iter().find(|g| g.0 == name).map_or("", |g| g.1);
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"##)
}
/// `PatternGlyph`: a line of 14 with the pattern's dashes.
fn pattern_glyph(id: &str) -> String {
    let dash = match id { "dashed" => r#" stroke-dasharray="4 3""#, "dotted" => r#" stroke-dasharray="0.5 3""#, _ => "" };
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><line x1="2" y1="9" x2="16" y2="9" stroke="#fff" stroke-width="2" stroke-linecap="round"{dash}/></svg>"##)
}
/// `FillGlyph`: a rounded square, empty, hatched, tinted at 15% or filled.
fn fill_glyph(id: &str) -> String {
    let look = match id { "tint" => r##"#fff" fill-opacity="0.15"##, "solidOpaque" => "#fff", _ => "none" };
    let hatch = match id {
        "hachure" => r##"<path d="M5 13 13 5M3 10l7-7M8 15l7-7" stroke="#fff" stroke-width="1"/>"##,
        "crossHatch" => r##"<path d="M5 13 13 5M3 10l7-7M8 15l7-7M5 5l8 8M3 8l7 7M8 3l7 7" stroke="#fff" stroke-width="1"/>"##,
        _ => "",
    };
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><rect x="2.5" y="2.5" width="13" height="13" rx="2" fill="{look}" stroke="#fff" stroke-width="1.5"/>{hatch}</svg>"##)
}
fn shape_glyph(inner: &str) -> String {
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"##)
}

/// Paints an svg glyph of `size` css px white-tinted `color`, its top left at `at`, at its exact sub-pixel place.
fn icon(ui: &Ui, v: &mut View, svg: &str, at: Pos2, size: f32, color: Color32) {
    use resvg::{tiny_skia, usvg};
    let ppp = ui.ctx().pixels_per_point();
    let (x, y) = (at.x * ppp, at.y * ppp);
    let (fx, fy) = (((x - x.floor()) * 8.0).round() / 8.0, ((y - y.floor()) * 8.0).round() / 8.0);
    let px = size * ppp;
    let key = (svg.to_owned(), (px * 100.0) as u32, (fx * 8.0) as u32, (fy * 8.0) as u32);
    if !v.layer.icons.contains_key(&key) {
        let Ok(tree) = usvg::Tree::from_str(svg, &usvg::Options::default()) else { return };
        let (w, h) = ((px + fx).ceil() as u32 + 1, (px + fy).ceil() as u32 + 1);
        let Some(mut pixmap) = tiny_skia::Pixmap::new(w, h) else { return };
        let scale = px / tree.size().width();
        resvg::render(&tree, tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, fx, fy), &mut pixmap.as_mut());
        let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data());
        v.layer.icons.insert(key.clone(), ui.ctx().load_texture("ork-draw-glyph", image, TextureOptions::NEAREST));
    }
    let texture = &v.layer.icons[&key];
    let [w, h] = texture.size();
    let min = Pos2::new(x.floor() / ppp, y.floor() / ppp);
    ui.painter().image(texture.id(), Rect::from_min_size(min, Vec2::new(w as f32, h as f32) / ppp), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), color);
}

/// `.ork-draw-button`: 26 round, the ink of the page (the accent when pressed), the ink at a tenth behind it on hover,
/// 0.4 when disabled; its glyph (16.25 on a 24 grid, or 18 on its own) in the middle.
#[allow(clippy::too_many_arguments)]
fn button(app: &App, ui: &Ui, v: &mut View, rect: Rect, label: &str, pressed: bool, disabled: bool, svg: &str, size: f32) -> bool {
    let t = app.theme;
    let response = ui.interact(rect, Id::NULL.with(("ork-draw-button", label, rect.min.x as i32, rect.min.y as i32)), if disabled { Sense::hover() } else { Sense::click() }).on_hover_text(label);
    if response.hovered() && !disabled {
        draw::fill(ui, rect, 13.0, t.fg.gamma_multiply(0.1));
    }
    let ink = if pressed { t.accent } else { t.fg };
    icon(ui, v, svg, rect.center() - Vec2::splat(size / 2.0), size, if disabled { ink.gamma_multiply(0.4) } else { ink });
    response.clicked()
}

#[derive(Clone, Copy, PartialEq)]
enum Num {
    Width,
    Radius,
    Text,
}

#[derive(Clone, Copy)]
enum El {
    Tool(usize),
    /// Own (BUGS #429): Excalidraw's lock.
    Lock,
    /// Own (owner request 2026-12-01, BUGS #457: "em vez de 3 pontos ... os shapes ficam todos reunidos, lápis e lápis
    /// inteligente também e brush e marcador de texto"): a button for each family, its tools in the popover beside it.
    Shapes,
    Pencils,
    Sep,
    Color,
    Minus(Num),
    Value(Num),
    Plus(Num),
    Pattern,
    Fill,
    Radius,
}

/// What the controls show: the selected drawing, or the draw state.
struct Current {
    tool: String,
    color: String,
    line_width: f64,
    stroke_pattern: String,
    fill_style: String,
    corner_radius: f64,
}

/// The pill, when the draw tool is armed or one drawing (and nothing else) is selected; `top_centre` is the top middle of
/// the contextual slot. Answers the rects it covers (the pill and an open popover).
pub fn show(app: &mut App, ui: &mut Ui, v: &mut View, top_centre: Pos2) -> Option<Vec<Rect>> {
    let item: Option<Item> = match v.selected.as_slice() {
        [one] if !v.armed && !v.layer.state.tool.is_empty() => v.scene.ws["drawings"].as_array().into_iter().flatten().find(|d| d["id"] == one.as_str()).map(Item::of),
        _ => None,
    };
    if !v.mode && item.is_none() {
        v.layer.pill.clear();
        v.layer.open = None;
        return None;
    }
    let t = app.theme;
    let s = &v.layer.state;
    let current = match &item {
        Some(i) => Current { tool: i.tool.clone(), color: i.color.clone(), line_width: i.line_width, stroke_pattern: i.stroke_pattern.clone(),
            fill_style: i.fill_style.clone().unwrap_or_else(|| "noFill".into()), corner_radius: i.corner_radius.unwrap_or(RADIUS_DEFAULT) },
        None => Current { tool: s.tool.into(), color: s.color.clone(), line_width: s.line_width, stroke_pattern: s.stroke_pattern.into(), fill_style: s.fill_style.into(), corner_radius: s.corner_radius },
    };
    let rectangle = is_shape(&current.tool);
    // The size of a text: the one of the selected shape, or of the shape whose text is being written.
    let written = v.layer.editing.as_ref().and_then(|id| v.scene.ws["drawings"].as_array().into_iter().flatten().find(|d| d["id"] == id.as_str())).map(Item::of);
    // Own (owner report 2026-12-16, BUGS #577): a selected text box has its size too (only a shape's showed).
    let text: Option<Item> = item.clone().filter(|i| is_shape(&i.tool) || i.tool == "text").or(written);

    // Own (BUGS #429): Excalidraw's keys, while nothing takes the keyboard.
    if v.mode && v.layer.editing.is_none() && ui.memory(|m| m.focused().is_none()) {
        let typed: Option<String> = ui.input(|i| i.events.iter().find_map(|e| match e {
            egui::Event::Text(t) if t.chars().count() == 1 => Some(t.to_uppercase()),
            _ => None,
        }));
        if let Some(t) = typed {
            if t == "Q" {
                v.layer.state.lock = !v.layer.state.lock;
            } else if let Some((tool, _)) = model::KEYS.iter().find(|k| k.1 == t && !GONE.contains(&k.0)) {
                v.layer.state.tool = tool;
                if PENCILS.contains(&tool) {
                    v.layer.state.pencil = tool;
                }
                v.layer.open = None;
            }
        }
    }
    let s = &v.layer.state;
    let tools_row: Vec<El> = if v.mode {
        // Own (BUGS #457): no hand. Own (BUGS #469): the arrow beside the line, outside the shapes.
        let at = |id: &str| El::Tool(TOOLS.iter().position(|t| t.0 == id).unwrap_or(0));
        vec![El::Lock, El::Sep, at("select"), El::Shapes, at("line"), at("arrow"), El::Pencils, at("text"), at("eraser")]
    } else {
        vec![]
    };
    // The properties: of the selected drawing, or of what the tool will draw.
    let mut els = vec![];
    if item.is_some() || model::draws(s.tool) {
        els.extend([El::Color, El::Sep, El::Minus(Num::Width), El::Value(Num::Width), El::Plus(Num::Width), El::Sep, El::Pattern]);
    }
    if rectangle {
        els.extend([El::Sep, El::Fill, El::Sep, El::Radius]);
    }
    if text.is_some() {
        els.extend([El::Sep, El::Minus(Num::Text), El::Value(Num::Text), El::Plus(Num::Text)]);
    }
    let value_of = |n: Num| match n {
        Num::Width => current.line_width,
        Num::Radius => current.corner_radius,
        Num::Text => text.as_ref().map_or(20.0, |i| i.text_font_size),
    };
    let label_of = |n: Num| format!("{}pt", fmt(value_of(n)));
    let width_of = |ui: &Ui, el: El| match el {
        El::Sep => 0.5 + 12.0,
        El::Value(n) => draw::width(ui, &label_of(n), mono(11.0)).max(26.0),
        _ => 26.0,
    };
    let mut changes: Vec<(&'static str, Value)> = vec![];
    let mut toggle: Option<&'static str> = None;
    let mut anchors: Vec<(&'static str, Rect)> = vec![];
    let mut covered = vec![];
    let mut top = top_centre.y;
    // Own (BUGS #429): the tools in a row of their own (Excalidraw's bar). Own (owner choice 2026-11-30, BUGS #431: "barra fina
    // à esquerda"): the properties in a thin column at the canvas's left, as Excalidraw's, each opening beside it.
    let column_w = els.iter().map(|e| width_of(ui, *e)).fold(26.0f32, f32::max);
    let tall = |el: El| if matches!(el, El::Sep) { 12.5 } else { 26.0 };
    for (side, row) in [(false, tools_row), (true, els)].into_iter().filter(|r| !r.1.is_empty()) {
    let pill = if side {
        let inner: f32 = row.iter().map(|e| tall(*e)).sum::<f32>() + 4.875 * (row.len() - 1) as f32;
        Rect::from_min_size(Pos2::new(v.scene.rect.left() + 12.0, v.scene.rect.top() + 104.0), Vec2::new(column_w + 13.0, inner + 13.0))
    } else {
        let inner: f32 = row.iter().map(|e| width_of(ui, *e)).sum::<f32>() + 4.875 * (row.len() - 1) as f32;
        Rect::from_min_size(Pos2::new(top_centre.x - (inner + 13.0) / 2.0, top), Vec2::new(inner + 13.0, 26.0 + 2.0 * 4.875))
    };
    if !side {
        top = pill.bottom() + 6.0;
    }
    draw::glass(ui, pill, &t);
    let _ = ui.interact(pill, Id::NULL.with(("ork-draw-toolbar", side)), Sense::click_and_drag());
    covered.push(pill);
    let (mut x, mut y) = (pill.left() + 6.5, pill.top() + 6.5);
    for el in row {
        let r = if side {
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(column_w, tall(el)));
            y += tall(el) + 4.875;
            r
        } else {
            let w = width_of(ui, el);
            let r = Rect::from_min_size(Pos2::new(x, pill.center().y - 13.0), Vec2::new(w, 26.0));
            x += w + 4.875;
            r
        };
        let mid = r.center().y;
        match el {
            El::Sep => {
                // `.ork-draw-sep`: .5 x 16.25 of the ink at a fifth, 6 each side (lying down in the column).
                ui.painter().rect_filled(Rect::from_center_size(r.center(), if side { Vec2::new(16.25, 0.5) } else { Vec2::new(0.5, 16.25) }), 0.0, t.fg.gamma_multiply(0.2));
            }
            El::Shapes => {
                let s = &v.layer.state;
                let on = matches!(s.tool, "rectangle" | "diamond" | "ellipse");
                let shape = match s.tool { "diamond" | "ellipse" => s.tool, _ => s.shape };
                let inner = SHAPES.iter().find(|x| x.0 == shape).unwrap_or(&SHAPES[0]).2;
                if button(app, ui, v, r, "Formas — R", on || v.layer.open == Some("shapes"), false, &shape_glyph(inner), 16.25) {
                    if !on {
                        changes.push(("tool", json!("rectangle")));
                    }
                    toggle = Some("shapes");
                }
                anchors.push(("shapes", r));
            }
            El::Pencils => {
                let s = &v.layer.state;
                let on = PENCILS.contains(&s.tool);
                let pencil = if on { s.tool } else { s.pencil };
                let label = TOOLS.iter().find(|t| t.0 == pencil).map_or("Desenhar", |t| t.1);
                if button(app, ui, v, r, &format!("{label} — P"), on || v.layer.open == Some("pencils"), false, &glyph(pencil), 16.25) {
                    if !on {
                        changes.push(("tool", json!(pencil)));
                    }
                    toggle = Some("pencils");
                }
                anchors.push(("pencils", r));
            }
            El::Tool(i) => {
                let (id, label, _) = TOOLS[i];
                let key = model::KEYS.iter().find(|k| k.0 == id).map_or("", |k| k.1);
                // Observed: a click on the rectangle while it is pressed opens the shape menu ("Formas"); it keeps its label and glyph.
                if button(app, ui, v, r, &format!("{label} — {key}"), v.layer.state.tool == id, false, &glyph(id), 16.25) {
                    changes.push(("tool", json!(id)));
                }
                // Own (BUGS #429): the key in the button's corner, as Excalidraw writes it.
                draw::text(ui, r.right() - 1.0, r.bottom() - 9.0, 9.0, key, sans(7.5, 500.0), t.fg_muted.gamma_multiply(0.8), Align2::RIGHT_TOP, None);
            }
            El::Lock => {
                let lock = v.layer.state.lock;
                if button(app, ui, v, r, if lock { "Ferramenta travada — Q" } else { "Travar a ferramenta — Q" }, lock, false, &glyph(if lock { "lock" } else { "unlock" }), 16.25) {
                    changes.push(("lock", json!(!lock)));
                }
            }
            El::Color => {
                let response = ui.interact(r, Id::NULL.with("ork-draw-color"), Sense::click()).on_hover_text(model::COLOR);
                if response.hovered() {
                    draw::fill(ui, r, 13.0, t.fg.gamma_multiply(0.1));
                }
                // `.ork-draw-swatch`: 13 round in the colour, ringed inside by .5 of black at a fifth.
                ui.painter().circle_filled(r.center(), 6.5, draw::css_color(&current.color).unwrap_or(Color32::BLACK));
                ui.painter().circle_stroke(r.center(), 6.25, Stroke::new(0.5, Color32::from_black_alpha(51)));
                if response.clicked() {
                    toggle = Some("color");
                }
                anchors.push(("color", r));
            }
            El::Minus(n) | El::Plus(n) => {
                let plus = matches!(el, El::Plus(_));
                let value = value_of(n);
                let (label, disabled) = match (n, plus) {
                    (Num::Width, false) => (model::THINNER, value <= WIDTH_MIN),
                    (Num::Width, true) => (model::THICKER, false),
                    (Num::Radius, false) => (model::RADIUS_DOWN, value <= RADIUS_MIN),
                    (Num::Radius, true) => (model::RADIUS_UP, value >= RADIUS_MAX),
                    (Num::Text, false) => (model::TEXT_SMALLER, value <= 1.0),
                    (Num::Text, true) => (model::TEXT_LARGER, value >= 1000.0),
                };
                if button(app, ui, v, r, label, false, disabled, &glyph(if plus { "plus" } else { "minus" }), 16.25) {
                    let d = if plus { 1.0 } else { -1.0 };
                    changes.push(match n {
                        Num::Width => ("lineWidth", num(step_width(value, d))),
                        Num::Radius => ("cornerRadius", num(step_radius(value, d))),
                        Num::Text => ("textFontSize", num((crate::canvas::js_round(value) + d).clamp(1.0, 1000.0))),
                    });
                }
            }
            El::Value(n) => {
                // `.ork-draw-width`: the number in 11 px mono, muted; dragged to the side it changes (number-drag).
                draw::text(ui, r.center().x, mid - 6.39, 12.78, &label_of(n), mono(11.0), t.fg_muted, Align2::CENTER_TOP, None);
                let response = ui.interact(r, Id::NULL.with(("ork-draw-value", n as u8)), Sense::drag());
                let limits = match n { Num::Radius => Limits { step: 1, min: 0, max: 1000 }, _ => Limits { step: 1, min: 1, max: 1000 } };
                if let Some(next) = number_drag(ui, &response, value_of(n) as i64, limits) {
                    changes.push((match n { Num::Width => "lineWidth", Num::Radius => "cornerRadius", Num::Text => "textFontSize" }, json!(next)));
                }
            }
            El::Pattern => {
                let label = PATTERNS.iter().find(|p| p.0 == current.stroke_pattern).unwrap_or(&PATTERNS[0]);
                if button(app, ui, v, r, label.1, false, false, &pattern_glyph(label.0), 18.0) {
                    toggle = Some("pattern");
                }
                anchors.push(("pattern", r));
            }
            El::Fill => {
                let label = FILLS.iter().find(|f| f.0 == current.fill_style).unwrap_or(&FILLS[0]);
                if button(app, ui, v, r, label.1, false, false, &fill_glyph(label.0), 18.0) {
                    toggle = Some("fill");
                }
                anchors.push(("fill", r));
            }
            El::Radius => {
                if button(app, ui, v, r, model::CORNER_RADIUS, false, false, &glyph("radius"), 16.25) {
                    toggle = Some("radius");
                }
                anchors.push(("radius", r));
            }
        }
    }
    }
    if v.mode {
        // Own (BUGS #429): what the tool does, under the bar.
        let top = covered.first().map_or(top, |p| p.bottom() + 6.0);
        draw::text(ui, top_centre.x, top + 2.0, 14.0, model::hint(v.layer.state.tool), sans(11.0, 400.0), t.fg_muted, Align2::CENTER_TOP, None);
    }
    if let Some(name) = toggle {
        v.layer.open = if v.layer.open == Some(name) { None } else { Some(name) };
        v.layer.picking = false;
    }
    if let Some((name, anchor)) = v.layer.open.and_then(|o| anchors.iter().find(|a| a.0 == o).copied()) {
        let (chosen, closed) = popover(app, ui, v, name, anchor, &current, value_of(Num::Radius), &mut covered);
        changes.extend(chosen);
        if closed {
            v.layer.open = None;
            v.layer.picking = false;
        }
    }
    v.layer.pill = covered.clone();
    for (key, value) in changes {
        set(app, v, item.as_ref(), text.as_ref(), key, value);
    }
    Some(covered)
}

/// A choice: stored on the selected drawing (or, for the size of a text, on the shape whose text it is), or kept in the
/// draw state for the next strokes.
fn set(app: &mut App, v: &mut View, item: Option<&Item>, text: Option<&Item>, key: &'static str, value: Value) {
    // Own (BUGS #429): the tool and the lock are the pencil's, never the selected drawing's.
    let target = if key == "tool" || key == "lock" { None } else if key == "textFontSize" { text } else { item };
    if let Some(i) = target {
        // Own (BUGS #577): one step of Ctrl+Z (ponytail: a drag of a number is a step for each value it passes).
        let before = super::layer::drawings_of(app, &v.scene.id);
        let patch = if key == "textFontSize" { model::font_sized(i, value.as_f64().unwrap_or(i.text_font_size)) } else { json!({ key: value }) };
        let _ = app.store.change("drawing.patch", &v.scene.id, vec![json!(i.id), patch]);
        super::layer::note(v.layer, app, &v.scene.id, before);
        return;
    }
    let s = &mut v.layer.state;
    let pick = |list: &[&'static str]| list.iter().copied().find(|x| value == **x);
    match key {
        "tool" => {
            s.tool = pick(&TOOLS.map(|t| t.0)).unwrap_or(s.tool);
            if PENCILS.contains(&s.tool) {
                s.pencil = s.tool;
            }
            // Own (BUGS #428): another tool puts the rectangle's shape menu away (BUGS #457: and the pencils').
            if v.layer.open == Some("shapes") && !matches!(s.tool, "rectangle" | "diamond" | "ellipse") || v.layer.open == Some("pencils") && !PENCILS.contains(&s.tool) {
                v.layer.open = None;
            }
        }
        "shape" => s.shape = pick(&SHAPES.map(|t| t.0)).unwrap_or(s.shape),
        "lock" => s.lock = value == true,
        "color" => s.color = value.as_str().unwrap_or("#000000").to_owned(),
        "lineWidth" => s.line_width = value.as_f64().unwrap_or(s.line_width).min(1000.0),
        "strokePattern" => s.stroke_pattern = pick(&PATTERNS.map(|t| t.0)).unwrap_or(s.stroke_pattern),
        "fillStyle" => s.fill_style = pick(&FILLS.map(|t| t.0)).unwrap_or(s.fill_style),
        "cornerRadius" => s.corner_radius = value.as_f64().unwrap_or(s.corner_radius),
        _ => {}
    }
}

/// `.ork-draw-popover`: under its button (6 below, its left edge), 8 inside, corners of 12, the page's paper and a soft
/// shadow. Answers the choices made in it and whether it closes.
#[allow(clippy::too_many_arguments)]
fn popover(app: &mut App, ui: &mut Ui, v: &mut View, name: &'static str, anchor: Rect, current: &Current, radius: f64, covered: &mut Vec<Rect>) -> (Vec<(&'static str, Value)>, bool) {
    let t = app.theme;
    let option_h = 26.0;
    let inner = match name {
        "shapes" => Vec2::new(4.0 * 30.0 + 3.0 * 4.0, 4.0 * 28.0 + 3.0 * 4.0),
        "pencils" => Vec2::new(4.0 * 30.0 + 3.0 * 4.0, 28.0),
        "color" => Vec2::new(6.0 * 23.0 + 5.0 * 4.75, 3.0 * 23.0 + 2.0 * 4.75),
        "pattern" => Vec2::new(168.0, 3.0 * option_h + 2.0 * 2.0),
        "fill" => Vec2::new(168.0, 5.0 * option_h + 4.0 * 2.0),
        _ => Vec2::new(26.0 + 4.0 + draw::width(ui, &format!("{}pt", fmt(radius)), mono(11.0)).max(26.0) + 4.0 + 26.0, 26.0),
    };
    // Own (BUGS #431): from the column at the left, beside its button.
    let at = if anchor.center().x < v.scene.rect.left() + 80.0 { Pos2::new(anchor.right() + 14.0, anchor.top()) } else { Pos2::new(anchor.left(), anchor.bottom() + 6.0) };
    let rect = Rect::from_min_size(at, inner + Vec2::splat(16.0));
    covered.push(rect);
    let mut chosen = vec![];
    let mut closed = false;
    let area = egui::Area::new(Id::NULL.with(("ork-draw-popover", name))).order(Order::Foreground).fixed_pos(rect.min).constrain(false);
    area.show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        let painter = ui.painter().clone();
        // box-shadow: 0 4px 16px rgba(0,0,0,.14), 0 0 0 .5px rgba(0,0,0,.08).
        crate::cards::tools::shadow(&painter, rect, 12.0, 4.0, 16.0, 0.0, Color32::from_black_alpha(36));
        painter.rect(rect, 12, t.bg, Stroke::new(0.5, Color32::from_black_alpha(20)), StrokeKind::Outside);
        let _ = ui.interact(rect, Id::NULL.with(("ork-draw-popover-paper", name)), Sense::click_and_drag());
        let o = rect.min + Vec2::splat(8.0);
        // `.ork-draw-option`: the ink (the accent when chosen), the ink at a tenth behind it on hover, corners of 6.
        let option = |ui: &Ui, r: Rect, key: &str, chosen: bool| {
            let response = ui.interact(r, Id::NULL.with(("ork-draw-option", name, key)), Sense::click());
            if response.hovered() {
                draw::fill(ui, r, 6.0, t.fg.gamma_multiply(0.1));
            }
            (response, if chosen { t.accent } else { t.fg })
        };
        match name {
            // Own (BUGS #457): the four pencils.
            "pencils" => {
                for (i, id) in PENCILS.into_iter().enumerate() {
                    let r = Rect::from_min_size(o + Vec2::new(i as f32 * 34.0, 0.0), Vec2::new(30.0, 28.0));
                    let (response, ink) = option(ui, r, id, v.layer.state.tool == id);
                    icon(ui, v, &glyph(id), r.center() - Vec2::splat(8.0), 16.0, ink);
                    let (label, key) = (TOOLS.iter().find(|t| t.0 == id).map_or(id, |t| t.1), model::KEYS.iter().find(|k| k.0 == id).map_or("", |k| k.1));
                    if response.on_hover_text(format!("{label} — {key}")).clicked() {
                        chosen.push(("tool", json!(id)));
                        closed = true;
                    }
                }
            }
            "shapes" => {
                for (i, (id, label, inner)) in SHAPES.iter().enumerate() {
                    let r = Rect::from_min_size(o + Vec2::new((i % 4) as f32 * 34.0, (i / 4) as f32 * 32.0), Vec2::new(30.0, 28.0));
                    let (response, ink) = option(ui, r, id, v.layer.state.tool == "rectangle" && v.layer.state.shape == *id);
                    icon(ui, v, &shape_glyph(inner), r.center() - Vec2::splat(8.0), 16.0, ink);
                    if response.on_hover_text(*label).clicked() {
                        chosen.push(("tool", json!("rectangle")));
                        chosen.push(("shape", json!(id)));
                        closed = true;
                    }
                }
            }
            "color" => {
                for (i, c) in COLORS.iter().chain(["custom"].iter()).enumerate() {
                    let r = Rect::from_min_size(o + Vec2::new((i % 6) as f32 * 27.75, (i / 6) as f32 * 27.75), Vec2::splat(23.0));
                    let custom = *c == "custom";
                    let label = if custom { model::CUSTOM_COLOR.to_owned() } else { format!("{} {c}", model::COLOR) };
                    let response = ui.interact(r, Id::NULL.with(("ork-draw-swatch", i)), Sense::click()).on_hover_text(label);
                    if custom {
                        // `input[type=color]`: a conic rainbow.
                        let mut mesh = egui::Mesh::default();
                        mesh.colored_vertex(r.center(), Color32::WHITE);
                        for k in 0..=36 {
                            let a = k as f32 / 36.0 * std::f32::consts::TAU;
                            mesh.colored_vertex(r.center() + Vec2::new(a.sin(), -a.cos()) * 11.5, egui::ecolor::Hsva::new(k as f32 / 36.0, 1.0, 1.0, 1.0).into());
                            if k > 0 {
                                mesh.add_triangle(0, k, k + 1);
                            }
                        }
                        // ponytail: the conic centre is white here (a mesh fan), the page's has no centre colour.
                        ui.painter().add(Shape::mesh(mesh));
                        if response.clicked() {
                            v.layer.picking = !v.layer.picking;
                        }
                        continue;
                    }
                    ui.painter().circle_filled(r.center(), 11.5, draw::css_color(c).unwrap_or_default());
                    ui.painter().circle_stroke(r.center(), 11.25, Stroke::new(0.5, Color32::from_black_alpha(51)));
                    if current.color.eq_ignore_ascii_case(c) {
                        // outline: 2px solid accent, offset 1px.
                        ui.painter().circle_stroke(r.center(), 11.5 + 1.0 + 1.0, Stroke::new(2.0, t.accent));
                    }
                    if response.clicked() {
                        chosen.push(("color", json!(c)));
                        closed = true;
                    }
                }
            }
            "pattern" | "fill" => {
                let list: &[(&str, &str)] = if name == "pattern" { &PATTERNS } else { &FILLS };
                let now = if name == "pattern" { &current.stroke_pattern } else { &current.fill_style };
                for (i, (id, label)) in list.iter().enumerate() {
                    let r = Rect::from_min_size(o + Vec2::new(0.0, i as f32 * (option_h + 2.0)), Vec2::new(168.0, option_h));
                    let (response, ink) = option(ui, r, id, now == id);
                    let svg = if name == "pattern" { pattern_glyph(id) } else { fill_glyph(id) };
                    icon(ui, v, &svg, Pos2::new(r.left() + 8.0, r.top() + 4.0), 18.0, ink);
                    draw::text(ui, r.left() + 8.0 + 18.0 + 8.0, r.top() + 5.2, 15.6, label, sans(12.0, 400.0), ink, Align2::LEFT_TOP, None);
                    if response.clicked() {
                        chosen.push((if name == "pattern" { "strokePattern" } else { "fillStyle" }, json!(id)));
                        closed = true;
                    }
                }
            }
            _ => {
                // `.ork-draw-radius`: -, the value, +, 4 apart.
                let value_w = inner.x - 26.0 * 2.0 - 8.0;
                let (minus, value, plus) = (Rect::from_min_size(o, Vec2::splat(26.0)), Rect::from_min_size(o + Vec2::new(30.0, 0.0), Vec2::new(value_w, 26.0)), Rect::from_min_size(o + Vec2::new(34.0 + value_w, 0.0), Vec2::splat(26.0)));
                if button(app, ui, v, minus, model::RADIUS_DOWN, false, radius <= RADIUS_MIN, &glyph("minus"), 16.25) {
                    chosen.push(("cornerRadius", num(step_radius(radius, -1.0))));
                }
                draw::text(ui, value.center().x, value.center().y - 6.39, 12.78, &format!("{}pt", fmt(radius)), mono(11.0), t.fg_muted, Align2::CENTER_TOP, None);
                let response = ui.interact(value, Id::NULL.with("ork-draw-radius-value"), Sense::drag()).on_hover_text(model::CORNER_RADIUS);
                if let Some(next) = number_drag(ui, &response, radius as i64, Limits { step: 1, min: 0, max: 1000 }) {
                    chosen.push(("cornerRadius", json!(next)));
                }
                if button(app, ui, v, plus, model::RADIUS_UP, false, radius >= RADIUS_MAX, &glyph("plus"), 16.25) {
                    chosen.push(("cornerRadius", num(step_radius(radius, 1.0))));
                }
            }
        }
    });
    // The custom colour (the page opens the system's picker): a picker under the popover.
    if name == "color" && v.layer.picking {
        let mut c = draw::css_color(&current.color).unwrap_or_default();
        let at = Pos2::new(rect.left(), rect.bottom() + 6.0);
        let shown = egui::Area::new(Id::NULL.with("ork-draw-picker")).order(Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| egui::color_picker::color_picker_color32(ui, &mut c, egui::color_picker::Alpha::Opaque)).inner
        });
        covered.push(shown.response.rect);
        if shown.inner {
            chosen.push(("color", json!(format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()))));
        }
    }
    (chosen, closed)
}
