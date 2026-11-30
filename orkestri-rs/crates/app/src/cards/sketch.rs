// Own (owner request 2026-11-30: "ja faz o excalidraw nativo"): the Esboço card, a hand-drawn whiteboard the app draws
// itself (no web page), kind `sketch`: { name, elements }. The elements are Excalidraw's own JSON (id, type
// rectangle|ellipse|diamond|arrow|line|freedraw|text, x, y, width, height, angle, strokeColor, backgroundColor,
// fillStyle hachure|cross-hatch|solid, strokeWidth, strokeStyle, roughness, opacity, seed, points (relative to x, y),
// text, fontSize, textAlign, containerId), so a .excalidraw file comes in and goes out as it is, and a linked agent
// writes it with `orkestri card write "Esboço"` (facade.rs LIST_CARDS). In the card: Excalidraw's tools (select, pan,
// rectangle, diamond, ellipse, arrow, line, freehand, text, eraser), the stroke, background, fill and width of what is
// picked, handles to resize, Delete, Ctrl+Z, double click to write in a shape, the wheel to pan and Ctrl+wheel to zoom
// its own view. Rough strokes are a cheap jitter seeded by the element (the same every frame).
// ponytail: no arrow bindings (an arrow does not follow its shapes), curved lines, rotation handles, groups, images,
// redo or collaboration; an element of another type is kept and drawn as its box.
use super::Card;
use super::tools::pick;
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use serde_json::{Value, json};

pub const KIND: &str = "sketch";
const HEADER: f32 = 28.0;
/// A point and a box (x0, y0, x1, y1), in the sketch's own units.
type P = (f32, f32);
type Bx = (f32, f32, f32, f32);

const TOOLS: [(&str, &str, &str, &str); 10] = [("select", "mouse-pointer-2", "Selecionar", "Select"), ("hand", "hand", "Mover a vista", "Pan"),
    ("rectangle", "square", "Retângulo", "Rectangle"), ("diamond", "diamond", "Losango", "Diamond"), ("ellipse", "circle", "Elipse", "Ellipse"),
    ("arrow", "arrow-right", "Seta", "Arrow"), ("line", "minus", "Linha", "Line"), ("freedraw", "pencil", "Desenho livre", "Freehand"),
    ("text", "type", "Texto", "Text"), ("eraser", "eraser", "Borracha", "Eraser")];
/// Excalidraw's first picks.
const STROKES: [&str; 5] = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00"];
const BACKS: [&str; 5] = ["transparent", "#ffc9c9", "#b2f2bb", "#a5d8ff", "#ffec99"];
const FILLS: [&str; 3] = ["hachure", "cross-hatch", "solid"];
const WIDTHS: [f32; 3] = [1.0, 2.0, 4.0];

pub fn create(app: &App) -> ((f64, f64), Value) {
    ((900.0, 620.0), json!({ "name": pick(app, "Esboço", "Sketch"), "elements": [] }))
}

fn num(e: &Value, k: &str) -> f32 {
    e[k].as_f64().unwrap_or(0.0) as f32
}
fn kind(e: &Value) -> &str {
    e["type"].as_str().unwrap_or("rectangle")
}
fn linear(e: &Value) -> bool {
    matches!(kind(e), "arrow" | "line" | "freedraw")
}
fn filled(e: &Value) -> bool {
    e["backgroundColor"].as_str().and_then(draw::css_color).is_some_and(|c| c.a() > 0)
}
fn round(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}
fn font_size(e: &Value) -> f32 {
    e["fontSize"].as_f64().map_or(20.0, |s| s as f32).clamp(4.0, 400.0)
}

/// A linear element's points, placed.
fn points(e: &Value) -> Vec<P> {
    let (x, y) = (num(e, "x"), num(e, "y"));
    e["points"].as_array().into_iter().flatten().filter_map(|p| Some((x + p[0].as_f64()? as f32, y + p[1].as_f64()? as f32))).collect()
}

/// A text's size: its own, else guessed from its lines (an agent may leave it out).
fn text_size(e: &Value) -> P {
    let (w, h) = (num(e, "width"), num(e, "height"));
    if w > 0.0 && h > 0.0 {
        return (w, h);
    }
    let text = e["text"].as_str().unwrap_or("");
    let widest = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0).max(1) as f32;
    (widest * font_size(e) * 0.55, text.split('\n').count() as f32 * font_size(e) * 1.25)
}

/// The element's box, unrotated.
pub fn bounds(e: &Value) -> Bx {
    let (x, y) = (num(e, "x"), num(e, "y"));
    if linear(e) {
        let p = points(e);
        if p.is_empty() {
            return (x, y, x, y);
        }
        return p.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, q| (b.0.min(q.0), b.1.min(q.1), b.2.max(q.0), b.3.max(q.1)));
    }
    let (w, h) = if kind(e) == "text" { text_size(e) } else { (num(e, "width"), num(e, "height")) };
    (x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h))
}

fn corners(b: Bx) -> [P; 4] {
    [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)]
}

/// `points` turned by the element's angle about the centre of its box.
fn rotate(points: &mut [P], e: &Value) {
    let a = num(e, "angle");
    if a == 0.0 {
        return;
    }
    let b = bounds(e);
    let (cx, cy) = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
    let (s, c) = a.sin_cos();
    for p in points {
        let (dx, dy) = (p.0 - cx, p.1 - cy);
        *p = (cx + dx * c - dy * s, cy + dx * s + dy * c);
    }
}

/// An ellipse in box `b`, from `start` around `sweep` radians, `n` steps.
fn arc(b: Bx, start: f32, sweep: f32, n: usize) -> Vec<P> {
    let (cx, cy, rx, ry) = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0, (b.2 - b.0) / 2.0, (b.3 - b.1) / 2.0);
    (0..=n).map(|i| {
        let t = start + sweep * i as f32 / n as f32;
        (cx + rx * t.cos(), cy + ry * t.sin())
    }).collect()
}

/// The outline (turned), and whether it closes.
pub fn outline(e: &Value) -> (Vec<P>, bool) {
    let b = bounds(e);
    let (mut p, closed) = match kind(e) {
        "ellipse" => {
            let mut p = arc(b, 0.0, std::f32::consts::TAU, 48);
            p.pop();
            (p, true)
        }
        "diamond" => (vec![((b.0 + b.2) / 2.0, b.1), (b.2, (b.1 + b.3) / 2.0), ((b.0 + b.2) / 2.0, b.3), (b.0, (b.1 + b.3) / 2.0)], true),
        _ if linear(e) => (points(e), false),
        _ => (corners(b).to_vec(), true),
    };
    rotate(&mut p, e);
    (p, closed)
}

fn segments(p: &[P], closed: bool) -> impl Iterator<Item = (P, P)> + '_ {
    let n = p.len();
    (0..if closed { n } else { n.saturating_sub(1) }).map(move |i| (p[i], p[(i + 1) % n]))
}

fn to_segment(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len).clamp(0.0, 1.0) };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

fn inside(p: P, poly: &[P]) -> bool {
    segments(poly, true).filter(|(a, b)| (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)).count() % 2 == 1
}

/// Whether point `p` touches `e`, with `tol` of slack: its stroke, or its inside when it is filled or a text
/// (Excalidraw's rule: an empty shape is picked by its line, so what is drawn inside it stays reachable).
pub fn hit(e: &Value, p: P, tol: f32) -> bool {
    let (poly, closed) = outline(e);
    let tol = tol + num(e, "strokeWidth") / 2.0;
    if poly.len() == 1 {
        return to_segment(p, poly[0], poly[0]) <= tol;
    }
    segments(&poly, closed).any(|(a, b)| to_segment(p, a, b) <= tol) || (closed && (filled(e) || kind(e) == "text") && inside(p, &poly))
}

/// The topmost element at `p` (a shape's label picks the shape).
pub fn top_at(els: &[Value], p: P, tol: f32) -> Option<String> {
    els.iter().rev().find(|e| hit(e, p, tol)).and_then(|e| e["containerId"].as_str().or(e["id"].as_str()).map(str::to_owned))
}

/// `e` moved and scaled from box `a` to box `b`.
pub fn fit(e: &mut Value, a: Bx, b: Bx) {
    let scale = |a0: f32, a1: f32, b0: f32, b1: f32| if (a1 - a0).abs() > 1e-3 { (b1 - b0) / (a1 - a0) } else { 1.0 };
    let (sx, sy) = (scale(a.0, a.2, b.0, b.2), scale(a.1, a.3, b.1, b.3));
    let (x, y) = (num(e, "x"), num(e, "y"));
    e["x"] = json!(round(b.0 + (x - a.0) * sx));
    e["y"] = json!(round(b.1 + (y - a.1) * sy));
    if (sx, sy) == (1.0, 1.0) {
        return;
    }
    if let Some(points) = e["points"].as_array_mut() {
        for p in points {
            *p = json!([round(p[0].as_f64().unwrap_or(0.0) as f32 * sx), round(p[1].as_f64().unwrap_or(0.0) as f32 * sy)]);
        }
    }
    e["width"] = json!(round(num(e, "width") * sx));
    e["height"] = json!(round(num(e, "height") * sy));
    if kind(e) == "text" {
        e["fontSize"] = json!(round(font_size(e) * sy));
    }
}

/// The labels of shapes (texts with a `containerId`) centred in their shape.
fn settle(els: &mut [Value]) {
    for i in 0..els.len() {
        let Some(c) = els[i]["containerId"].as_str().map(str::to_owned) else { continue };
        let Some(b) = els.iter().find(|e| e["id"] == c.as_str()).map(bounds) else { continue };
        let (w, h) = text_size(&els[i]);
        els[i]["x"] = json!(round((b.0 + b.2 - w) / 2.0));
        els[i]["y"] = json!(round((b.1 + b.3 - h) / 2.0));
    }
}

/// The elements `ids` gone, with their labels and the shapes' references to them.
fn remove(els: &mut Vec<Value>, ids: &[String]) {
    let named = |v: &Value| ids.iter().any(|i| *v == i.as_str());
    els.retain(|e| !named(&e["id"]) && !named(&e["containerId"]));
    for e in els.iter_mut() {
        if let Some(b) = e["boundElements"].as_array_mut() {
            b.retain(|x| !named(&x["id"]));
        }
    }
}

/// The elements as a .excalidraw file.
pub fn to_file(els: &[Value]) -> Value {
    json!({ "type": "excalidraw", "version": 2, "source": "orkestri", "elements": els, "appState": { "viewBackgroundColor": "#ffffff", "gridSize": null }, "files": {} })
}

/// The live elements of a .excalidraw file (or of a bare list of elements).
pub fn from_file(v: &Value) -> Result<Vec<Value>, String> {
    let list = v.as_array().or(v["elements"].as_array()).ok_or("not an Excalidraw file (no elements)")?;
    Ok(list.iter().filter(|e| e.is_object() && e["isDeleted"] != true).cloned().collect())
}

#[derive(Clone, PartialEq)]
struct Style {
    stroke: String,
    back: String,
    fill: String,
    width: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style { stroke: STROKES[0].into(), back: BACKS[0].into(), fill: FILLS[0].into(), width: 2.0 }
    }
}

/// A new element of `tool` at `at` in `style` (its id comes when it is kept).
fn element(tool: &str, at: P, style: &Style) -> Value {
    let seed = ((at.0.to_bits() as u64) << 7 ^ at.1.to_bits() as u64) % 2_147_483_647;
    let mut e = json!({ "type": tool, "x": round(at.0), "y": round(at.1), "width": 0, "height": 0, "angle": 0, "strokeColor": style.stroke,
        "backgroundColor": style.back, "fillStyle": style.fill, "strokeWidth": style.width, "strokeStyle": "solid", "roughness": 1, "opacity": 100,
        "groupIds": [], "frameId": null, "roundness": null, "seed": seed, "version": 1, "versionNonce": seed, "isDeleted": false, "boundElements": null,
        "link": null, "locked": false });
    let extra = match tool {
        "arrow" | "line" => json!({ "points": [[0, 0]], "lastCommittedPoint": null, "startBinding": null, "endBinding": null, "startArrowhead": null,
            "endArrowhead": if tool == "arrow" { json!("arrow") } else { Value::Null } }),
        "freedraw" => json!({ "points": [[0, 0]], "pressures": [], "simulatePressure": true, "lastCommittedPoint": null }),
        "text" => json!({ "text": "", "originalText": "", "fontSize": 20, "fontFamily": 1, "textAlign": "left", "verticalAlign": "top", "containerId": null, "lineHeight": 1.25,
            "backgroundColor": "transparent" }),
        _ => json!({}),
    };
    for (k, v) in extra.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

/// What a drag from `a` to `b` with `tool` draws.
fn make(tool: &str, a: P, b: P, style: &Style) -> Value {
    if matches!(tool, "arrow" | "line") {
        let mut e = element(tool, a, style);
        e["points"] = json!([[0, 0], [round(b.0 - a.0), round(b.1 - a.1)]]);
        e["width"] = json!(round((b.0 - a.0).abs()));
        e["height"] = json!(round((b.1 - a.1).abs()));
        return e;
    }
    let mut e = element(tool, (a.0.min(b.0), a.1.min(b.1)), style);
    e["width"] = json!(round((b.0 - a.0).abs()));
    e["height"] = json!(round((b.1 - a.1).abs()));
    e
}

fn freehand(points: &[P], style: &Style) -> Value {
    let mut e = element("freedraw", points[0], style);
    e["points"] = json!(points.iter().map(|p| [round(p.0 - points[0].0), round(p.1 - points[0].1)]).collect::<Vec<_>>());
    let b = bounds(&e);
    e["width"] = json!(round(b.2 - b.0));
    e["height"] = json!(round(b.3 - b.1));
    e
}

fn seed_of(e: &Value) -> u64 {
    e["seed"].as_u64().unwrap_or_else(|| e["id"].as_str().unwrap_or("").bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)))
}

/// A number in -1..1, always the same for (`seed`, `i`).
fn noise(seed: u64, i: u64) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    (x >> 11) as f32 / (1u64 << 53) as f32 * 2.0 - 1.0
}

/// The strokes of `e`'s line: one, or two wobbly ones when it is rough (Excalidraw's hand-drawn look).
pub fn strokes(e: &Value) -> Vec<Vec<P>> {
    let rough = e["roughness"].as_f64().unwrap_or(1.0).clamp(0.0, 3.0) as f32;
    let (poly, closed) = outline(e);
    if kind(e) == "freedraw" || rough == 0.0 || poly.len() < 2 {
        let mut p = poly;
        if closed && !p.is_empty() {
            p.push(p[0]);
        }
        return vec![p];
    }
    let s = seed_of(e);
    if kind(e) == "ellipse" {
        let b = bounds(e);
        let (w, h, j) = (b.2 - b.0, b.3 - b.1, rough * 0.02);
        return (0..2u64).map(|pass| {
            let n = |i: u64| noise(s, pass * 8 + i);
            let mut p = arc((b.0 + w * j * n(0), b.1 + h * j * n(1), b.2 + w * j * n(2), b.3 + h * j * n(3)), n(4) * 3.0, std::f32::consts::TAU + 0.15 + 0.2 * n(5).abs(), 48);
            rotate(&mut p, e);
            p
        }).collect();
    }
    let mut out = vec![];
    for pass in 0..2u64 {
        for (i, (a, b)) in segments(&poly, closed).enumerate() {
            let n = |j: u64| noise(s, pass * 4096 + i as u64 * 8 + j);
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            let (off, bow) = (rough * (0.6 + len * 0.004).min(2.5), rough * (len * 0.012).min(4.0));
            let (nx, ny) = if len > 0.0 { (-(b.1 - a.1) / len, (b.0 - a.0) / len) } else { (0.0, 0.0) };
            let at = |t: f32, o: f32| (a.0 + (b.0 - a.0) * t + nx * o, a.1 + (b.1 - a.1) * t + ny * o);
            out.push(vec![(a.0 + off * n(0), a.1 + off * n(1)), at(0.35, bow * n(2)), at(0.7, bow * n(3)), (b.0 + off * n(4), b.1 + off * n(5))]);
        }
    }
    out
}

/// The arrowheads of a line or an arrow: (wing, tip, wing) each.
fn heads(e: &Value) -> Vec<[P; 3]> {
    if !matches!(kind(e), "arrow" | "line") {
        return vec![];
    }
    let (p, _) = outline(e);
    if p.len() < 2 {
        return vec![];
    }
    let end = if e.get("endArrowhead").is_none() && kind(e) == "arrow" { json!("arrow") } else { e["endArrowhead"].clone() };
    let size = 12.0 + num(e, "strokeWidth") * 3.0;
    [(end, p[p.len() - 1], p[p.len() - 2]), (e["startArrowhead"].clone(), p[0], p[1])].into_iter().filter(|(h, _, _)| h.is_string()).filter_map(|(_, tip, from)| {
        let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
        let len = (dx * dx + dy * dy).sqrt();
        (len > 0.0).then(|| {
            let (dx, dy, size) = (dx / len, dy / len, size.min(len * 0.6));
            let wing = |a: f32| {
                let (s, c) = a.sin_cos();
                (tip.0 - size * (dx * c - dy * s), tip.1 - size * (dx * s + dy * c))
            };
            [wing(0.45), tip, wing(-0.45)]
        })
    }).collect()
}

/// Parallel lines `gap` apart across convex polygon `poly` (screen points), at `angle`.
fn hachure(painter: &egui::Painter, poly: &[Pos2], gap: f32, stroke: Stroke, angle: f32) {
    let (d, n) = (Vec2::angled(angle), Vec2::angled(angle).rot90());
    let dots: Vec<f32> = poly.iter().map(|p| p.to_vec2().dot(n)).collect();
    let (lo, hi) = dots.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let mut c = lo + gap / 2.0;
    let mut count = 0;
    while c < hi && count < 600 {
        let mut ts = vec![];
        for i in 0..poly.len() {
            let (a, b, da, db) = (poly[i], poly[(i + 1) % poly.len()], dots[i] - c, dots[(i + 1) % poly.len()] - c);
            if (da <= 0.0) != (db <= 0.0) {
                ts.push((a + (b - a) * (da / (da - db))).to_vec2().dot(d));
            }
        }
        if let (Some(t0), Some(t1)) = (ts.iter().copied().reduce(f32::min), ts.iter().copied().reduce(f32::max)) {
            painter.line_segment([(n * c + d * t0).to_pos2(), (n * c + d * t1).to_pos2()], stroke);
        }
        c += gap;
        count += 1;
    }
}

fn font(size: f32) -> FontId {
    FontId::new(size, sans(size, 400.0).family())
}

fn line_galley(ui: &Ui, text: &str, size: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    ui.fonts_mut(|f| f.layout_job(egui::text::LayoutJob::simple(text.to_owned(), font(size), color, f32::INFINITY)))
}

/// A text's size at its font size, as the app's font lays it out.
fn measure(ui: &Ui, e: &Value) -> (f64, f64) {
    let text = e["text"].as_str().unwrap_or("");
    let w = text.split('\n').map(|l| line_galley(ui, l, font_size(e), Color32::WHITE).size().x).fold(1.0, f32::max);
    (round(w), round(text.split('\n').count() as f32 * font_size(e) * 1.25))
}

fn paint_element(ui: &Ui, painter: &egui::Painter, e: &Value, to: &dyn Fn(P) -> Pos2, k: f32, faded: bool) {
    let alpha = (e["opacity"].as_f64().unwrap_or(100.0) as f32 / 100.0 * if faded { 0.3 } else { 1.0 }).clamp(0.0, 1.0);
    let ink = |v: &Value, or: Color32| v.as_str().and_then(draw::css_color).unwrap_or(or).gamma_multiply(alpha);
    let color = ink(&e["strokeColor"], Color32::from_rgb(0x1e, 0x1e, 0x1e));
    let w = (e["strokeWidth"].as_f64().unwrap_or(2.0) as f32 * k).max(0.5);
    if kind(e) == "text" {
        let size = font_size(e) * k;
        if size < 1.5 {
            return;
        }
        let (b, line) = (bounds(e), size * e["lineHeight"].as_f64().unwrap_or(1.25) as f32);
        let (left, right, top) = (to((b.0, b.1)).x, to((b.2, b.1)).x, to((b.0, b.1)).y);
        for (i, text) in e["text"].as_str().unwrap_or("").split('\n').enumerate() {
            let g = line_galley(ui, text, size, color);
            let x = match e["textAlign"].as_str() { Some("center") => (left + right - g.size().x) / 2.0, Some("right") => right - g.size().x, _ => left };
            painter.galley(Pos2::new(x, top + i as f32 * line + (line - g.size().y) / 2.0), g, color);
        }
        return;
    }
    let (poly, closed) = outline(e);
    if closed && filled(e) && poly.len() > 2 {
        let screen: Vec<Pos2> = poly.iter().map(|p| to(*p)).collect();
        let back = ink(&e["backgroundColor"], Color32::TRANSPARENT);
        match e["fillStyle"].as_str().unwrap_or("hachure") {
            "solid" => {
                painter.add(Shape::convex_polygon(screen, back, Stroke::NONE));
            }
            style => {
                let gap = ((e["strokeWidth"].as_f64().unwrap_or(2.0) as f32 * 4.0 + 4.0) * k).max(3.0);
                hachure(painter, &screen, gap, Stroke::new((w / 2.0).max(0.6), back), -0.73);
                if style == "cross-hatch" {
                    hachure(painter, &screen, gap, Stroke::new((w / 2.0).max(0.6), back), 0.84);
                }
            }
        }
    }
    let stroke = Stroke::new(w, color);
    let dash = match e["strokeStyle"].as_str() { Some("dashed") => Some((8.0, 6.0)), Some("dotted") => Some((1.5, 6.0)), _ => None };
    for line in strokes(e) {
        let pts: Vec<Pos2> = line.iter().map(|p| to(*p)).collect();
        match (pts.len(), dash) {
            (0, _) => {}
            (1, _) => {
                painter.circle_filled(pts[0], w / 2.0, color);
            }
            (_, Some((d, g))) => painter.extend(Shape::dashed_line(&pts, stroke, d * w.max(1.0), g * w.max(1.0))),
            _ => {
                painter.add(Shape::line(pts, stroke));
            }
        }
    }
    for [a, tip, b] in heads(e) {
        painter.add(Shape::line(vec![to(a), to(tip), to(b)], stroke));
    }
}

/// The view (scroll x, y and zoom) that shows every element, or the origin at 100 %.
fn fit_view(els: &[Value], area: Rect, z: f32) -> (f32, f32, f32) {
    let Some(b) = els.iter().map(bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))) else { return (-40.0, -60.0, 1.0) };
    let vz = ((area.width() - 80.0 * z) / ((b.2 - b.0).max(1.0) * z)).min((area.height() - 140.0 * z) / ((b.3 - b.1).max(1.0) * z)).clamp(0.1, 1.0);
    let k = vz * z;
    ((b.0 + b.2) / 2.0 - area.width() / 2.0 / k, (b.1 + b.3) / 2.0 - (area.height() / 2.0 + 20.0 * z) / k, vz)
}

/// `view` zoomed by `by`, the sketch's point under screen point `at` kept there.
fn zoom_about(view: &mut (f32, f32, f32), by: f32, at: Pos2, area: Rect, z: f32) {
    let k = view.2 * z;
    let p = ((at.x - area.left()) / k + view.0, (at.y - area.top()) / k + view.1);
    view.2 = (view.2 * by).clamp(0.1, 8.0);
    let k = view.2 * z;
    view.0 = p.0 - (at.x - area.left()) / k;
    view.1 = p.1 - (at.y - area.top()) / k;
}

#[derive(Clone, PartialEq)]
enum Drag {
    Move(P),
    Resize(String, usize, Bx),
    Make(P),
    Free(Vec<P>),
    Box(P),
    Pan(Pos2, P),
    Erase(Vec<String>),
}

/// What the card keeps between frames (not saved): the tool, the picked elements, its view, its undo steps.
#[derive(Clone, Default, PartialEq)]
struct State {
    tool: String,
    picked: Vec<String>,
    view: Option<(f32, f32, f32)>,
    undo: Vec<Value>,
    drag: Option<Drag>,
    editing: Option<String>,
    style: Style,
}

/// Ids for elements without one, sizes for texts without one: what an agent may leave out.
fn normalize(ui: &Ui, els: &mut Vec<Value>) -> bool {
    let before = els.len();
    els.retain(Value::is_object);
    let mut changed = els.len() != before;
    for e in els.iter_mut() {
        if !e["id"].is_string() {
            e["id"] = json!(ork_core::random_uuid());
            changed = true;
        }
        if kind(e) == "text" && num(e, "width") <= 0.0 {
            let (w, h) = measure(ui, e);
            e["width"] = json!(w);
            e["height"] = json!(h);
            changed = true;
        }
    }
    changed
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    // Widgets keyed by the layer the card is drawn in too (focus mode draws it twice a frame, see design.rs), not by
    // its place: a selected card moves a little as it lifts, and a widget whose id changes loses the keyboard.
    let key = format!("{node_id}@{:?}", ui.layer_id());
    let state_id = Id::NULL.with(("sketch-state", &node_id));
    let before: State = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let mut s = before.clone();
    let f = &card.node["content"][KIND];
    let stored: Vec<Value> = f["elements"].as_array().cloned().unwrap_or_default();
    let mut els = stored.clone();
    let mut changed = normalize(ui, &mut els);
    let mut step = false;
    let mut undo = false;
    // Header: glyph, name, undo, import, export, close.
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "shapes", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, f["name"].as_str().unwrap_or_default(), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(r.width() * 0.4));
    let mut x = r.right() - 8.0 * z;
    let mut button = |app: &mut App, ui: &mut Ui, glyph: &str, tip: &str| {
        let b = Rect::from_min_size(Pos2::new(x - 22.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
        x = b.left() - 2.0 * z;
        let hit = ui.interact(b, Id::NULL.with(("sketch-btn", &key, glyph.to_owned())), Sense::CLICK).on_hover_text(tip);
        if hit.hovered() {
            draw::fill(ui, b, 6.0 * z, t.bg_hover);
        }
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, t.fg_muted);
        hit.clicked()
    };
    if super::shows_x(app) && button(app, ui, "x", pick(app, "Fechar", "Close")) {
        super::ask_delete(ui, &node_id);
    }
    if button(app, ui, "file-down", pick(app, "Exportar .excalidraw", "Export .excalidraw")) {
        let name: String = f["name"].as_str().unwrap_or("esboco").chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let options = json!({ "title": pick(app, "Exportar esboço", "Export sketch"), "defaultPath": format!("{name}.excalidraw"), "filters": [{ "name": "Excalidraw", "extensions": ["excalidraw"] }] });
        if let Ok(Some(to)) = crate::desktop_host::os::save_dialog(&options) {
            let said = match std::fs::write(&to, serde_json::to_string_pretty(&to_file(&els)).unwrap_or_default()) {
                Ok(()) => format!("{} {to}", pick(app, "Salvo em", "Saved to")),
                Err(e) => e.to_string(),
            };
            crate::ui::toast(app, ui, &said);
        }
    }
    if button(app, ui, "folder-open", pick(app, "Importar .excalidraw", "Import .excalidraw")) {
        let options = json!({ "title": pick(app, "Importar esboço", "Import sketch"), "properties": ["openFile"], "filters": [{ "name": "Excalidraw", "extensions": ["excalidraw", "json"] }] });
        if let Some(path) = crate::desktop_host::os::open_dialog(&options).ok().and_then(|p| p.into_iter().next()) {
            let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())).and_then(|v| from_file(&v));
            let said = match read {
                Ok(list) => {
                    let n = list.len();
                    els = list;
                    normalize(ui, &mut els);
                    step = true;
                    s.picked.clear();
                    s.view = None;
                    format!("{n} {}", pick(app, "elementos importados", "elements imported"))
                }
                Err(e) => e,
            };
            crate::ui::toast(app, ui, &said);
        }
    }
    if button(app, ui, "undo-2", pick(app, "Desfazer (Ctrl+Z)", "Undo (Ctrl+Z)")) {
        undo = true;
    }
    // The paper (white whatever the theme, as Excalidraw's light page) and the drawing's own view.
    let area = Rect::from_min_max(Pos2::new(r.left(), r.top() + HEADER * z), r.max);
    let round_corner = draw::radius_of(8.125 * z);
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    painter.rect_filled(area, CornerRadius { nw: 0, ne: 0, sw: round_corner.sw, se: round_corner.se }, Color32::WHITE);
    let response = ui.interact(area, Id::NULL.with(("sketch-area", &key)), Sense::click_and_drag());
    let view = s.view.get_or_insert_with(|| fit_view(&els, area, z));
    if response.contains_pointer() {
        let at = ui.input(|i| i.pointer.hover_pos()).unwrap_or(area.center());
        for (d, m, unit) in ui.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::MouseWheel { unit, delta, modifiers, .. } => Some((*delta, *modifiers, *unit)), _ => None }).collect::<Vec<_>>()) {
            let px = match unit { egui::MouseWheelUnit::Point => 1.0, egui::MouseWheelUnit::Line => 40.0, egui::MouseWheelUnit::Page => area.height() };
            if m.ctrl || m.command {
                zoom_about(view, if d.y > 0.0 { 1.1 } else { 1.0 / 1.1 }, at, area, z);
            } else {
                let (dx, dy) = if m.shift && d.x == 0.0 { (d.y, 0.0) } else { (d.x, d.y) };
                view.0 -= dx * px / (view.2 * z);
                view.1 -= dy * px / (view.2 * z);
            }
        }
    }
    if let (Some(Drag::Pan(from, scroll)), Some(p)) = (&s.drag, ui.input(|i| i.pointer.interact_pos())) {
        view.0 = scroll.0 - (p.x - from.x) / (view.2 * z);
        view.1 = scroll.1 - (p.y - from.y) / (view.2 * z);
    }
    let (sx, sy, vz) = *view;
    let k = vz * z;
    let to = |p: P| Pos2::new(area.left() + (p.0 - sx) * k, area.top() + (p.1 - sy) * k);
    let from = |q: Pos2| ((q.x - area.left()) / k + sx, (q.y - area.top()) / k + sy);
    let tol = 6.0 / k;
    let tool = if s.tool.is_empty() { "select".to_owned() } else { s.tool.clone() };
    let shift = ui.input(|i| i.modifiers.shift);
    if response.hovered() {
        ui.ctx().set_cursor_icon(match tool.as_str() { "hand" => egui::CursorIcon::Grab, "select" => egui::CursorIcon::Default, "text" => egui::CursorIcon::Text, _ => egui::CursorIcon::Crosshair });
    }
    // Keys while the drawing has the keyboard (the canvas leaves them alone then: something has the focus). Asked of the
    // memory: `Response::has_focus` is also false while the window is not the active one (an off-screen test).
    if ui.ctx().memory(|m| m.has_focus(response.id)) {
        undo |= ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if !s.picked.is_empty() && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            remove(&mut els, &s.picked);
            s.picked.clear();
            step = true;
        }
    }
    // Escape (egui takes the keyboard away on it, so not asked of the focus): nothing picked, the select tool.
    if s.editing.is_none() && response.contains_pointer() && ui.input(|i| i.key_pressed(Key::Escape)) {
        s.picked.clear();
        s.tool.clear();
    }
    let mut shown = els.clone();
    settle(&mut shown);
    if response.drag_started()
        && let Some(q) = ui.input(|i| i.pointer.press_origin())
    {
        response.request_focus();
        let p = from(q);
        s.drag = Some(match tool.as_str() {
            "hand" => Drag::Pan(q, (sx, sy)),
            "freedraw" => Drag::Free(vec![p]),
            "eraser" => Drag::Erase(vec![]),
            "select" => {
                let one = if s.picked.len() == 1 { shown.iter().find(|e| e["id"] == s.picked[0].as_str()) } else { None };
                let corner = one.and_then(|e| corners(bounds(e)).iter().position(|c| (c.0 - p.0).abs() <= tol && (c.1 - p.1).abs() <= tol).map(|i| (i, bounds(e))));
                match (corner, top_at(&shown, p, tol)) {
                    (Some((i, b)), _) => Drag::Resize(s.picked[0].clone(), i, b),
                    (None, Some(id)) => {
                        if !s.picked.contains(&id) {
                            if !shift {
                                s.picked.clear();
                            }
                            s.picked.push(id);
                        }
                        Drag::Move(p)
                    }
                    (None, None) => {
                        if !shift {
                            s.picked.clear();
                        }
                        Drag::Box(p)
                    }
                }
            }
            _ => Drag::Make(p),
        });
    }
    // The drag so far, shown before it is kept.
    let (mut draft, mut boxed, mut erasing) = (None::<Value>, None::<(P, P)>, vec![]);
    if let (Some(drag), Some(c)) = (s.drag.as_mut(), ui.input(|i| i.pointer.interact_pos()).map(from)) {
        match drag {
            Drag::Move(from) => {
                let (dx, dy) = (c.0 - from.0, c.1 - from.1);
                for e in shown.iter_mut().filter(|e| s.picked.iter().any(|p| e["id"] == p.as_str())) {
                    let b = bounds(e);
                    fit(e, b, (b.0 + dx, b.1 + dy, b.2 + dx, b.3 + dy));
                }
            }
            Drag::Resize(id, i, b) => {
                let o = corners(*b)[(*i + 2) % 4];
                let nb = (o.0.min(c.0), o.1.min(c.1), o.0.max(c.0).max(o.0.min(c.0) + 1.0), o.1.max(c.1).max(o.1.min(c.1) + 1.0));
                if let Some(e) = shown.iter_mut().find(|e| e["id"] == id.as_str()) {
                    fit(e, *b, nb);
                }
            }
            Drag::Make(start) if tool != "text" => draft = Some(make(&tool, *start, c, &s.style)),
            Drag::Free(points) => {
                if points.last().is_none_or(|l| (l.0 - c.0).abs() + (l.1 - c.1).abs() > 1.5 / k) {
                    points.push(c);
                }
                draft = Some(freehand(points, &s.style));
            }
            Drag::Box(start) => boxed = Some((*start, c)),
            Drag::Erase(gone) => {
                if let Some(id) = top_at(&shown, c, tol).filter(|id| !gone.contains(id)) {
                    gone.push(id);
                }
                erasing = gone.clone();
            }
            _ => {}
        }
        settle(&mut shown);
    }
    let mut start_text = None::<(P, Option<String>)>;
    if response.drag_stopped()
        && let Some(drag) = s.drag.take()
    {
        match drag {
            Drag::Move(_) | Drag::Resize(..) if shown != els => {
                els = shown.clone();
                step = true;
            }
            Drag::Make(start) if tool == "text" => start_text = Some((start, None)),
            Drag::Make(_) | Drag::Free(_) => {
                if let Some(mut d) = draft.take().filter(|d| { let b = bounds(d); (b.2 - b.0).max(b.3 - b.1) * k >= 3.0 }) {
                    let id = ork_core::random_uuid();
                    d["id"] = json!(id);
                    els.push(d);
                    step = true;
                    if tool != "freedraw" {
                        s.picked = vec![id];
                        s.tool.clear();
                    }
                }
            }
            Drag::Box((a0, a1)) => {
                if let Some((_, c)) = boxed {
                    let b = (a0.min(c.0), a1.min(c.1), a0.max(c.0), a1.max(c.1));
                    for e in shown.iter().filter(|e| !e["containerId"].is_string()) {
                        let eb = bounds(e);
                        if eb.0 >= b.0 && eb.1 >= b.1 && eb.2 <= b.2 && eb.3 <= b.3 && let Some(id) = e["id"].as_str().filter(|id| !s.picked.iter().any(|p| p == id)) {
                            s.picked.push(id.to_owned());
                        }
                    }
                }
                boxed = None;
            }
            Drag::Erase(gone) if !gone.is_empty() => {
                remove(&mut els, &gone);
                s.picked.retain(|p| !gone.contains(p));
                step = true;
                erasing.clear();
            }
            _ => {}
        }
        draft = None;
    }
    if s.drag.is_some() && !ui.input(|i| i.pointer.any_down()) {
        s.drag = None;
    }
    if response.clicked()
        && let Some(q) = response.interact_pointer_pos()
    {
        response.request_focus();
        let p = from(q);
        let at = top_at(&shown, p, tol);
        match (tool.as_str(), at) {
            ("select", Some(id)) if shift => {
                if let Some(i) = s.picked.iter().position(|p| *p == id) {
                    s.picked.remove(i);
                } else {
                    s.picked.push(id);
                }
            }
            ("select", Some(id)) => s.picked = vec![id],
            ("select", None) if !shift => s.picked.clear(),
            ("text", at) => start_text = Some((p, at.filter(|id| shown.iter().any(|e| e["id"] == id.as_str() && kind(e) == "text")))),
            ("eraser", Some(id)) => {
                remove(&mut els, &[id]);
                step = true;
            }
            _ => {}
        }
    }
    if response.double_clicked() && tool == "select"
        && let Some(id) = top_at(&shown, from(response.interact_pointer_pos().unwrap_or_default()), tol)
    {
        start_text = Some(((0.0, 0.0), Some(id)));
    }
    // Writing: in a text, in a shape's label (made when it has none), or a new text where it was clicked.
    if let Some((at, on)) = start_text.clone() {
        let target = on.and_then(|id| els.iter().find(|e| e["id"] == id.as_str()).cloned());
        let editing = match target {
            Some(e) if kind(&e) == "text" => e["id"].as_str().map(str::to_owned),
            Some(e) if !linear(&e) => {
                let shape = e["id"].as_str().unwrap_or_default().to_owned();
                els.iter().find(|x| x["containerId"] == shape.as_str()).and_then(|x| x["id"].as_str().map(str::to_owned)).or_else(|| {
                    let id = ork_core::random_uuid();
                    let mut label = element("text", (num(&e, "x"), num(&e, "y")), &s.style);
                    for (k2, v) in [("id", json!(id)), ("containerId", json!(shape)), ("textAlign", json!("center")), ("verticalAlign", json!("middle"))] {
                        label[k2] = v;
                    }
                    els.push(label);
                    if let Some(c) = els.iter_mut().find(|x| x["id"] == shape.as_str()) {
                        if !c["boundElements"].is_array() {
                            c["boundElements"] = json!([]);
                        }
                        c["boundElements"].as_array_mut().unwrap().push(json!({ "type": "text", "id": id }));
                    }
                    changed = true;
                    Some(id)
                })
            }
            Some(_) => None,
            None => {
                let id = ork_core::random_uuid();
                let mut text = element("text", at, &s.style);
                text["id"] = json!(id);
                els.push(text);
                changed = true;
                Some(id)
            }
        };
        if let Some(id) = editing {
            s.undo.push(json!(stored));
            s.editing = Some(id);
            s.picked.clear();
            s.tool.clear();
            ui.memory_mut(|m| m.request_focus(Id::NULL.with(("sketch-text", &key))));
            shown = els.clone();
            settle(&mut shown);
        }
    }
    // The drawing.
    for e in shown.iter().filter(|e| s.editing.as_deref() != e["id"].as_str()).chain(draft.iter()) {
        paint_element(ui, &painter, e, &to, k, erasing.iter().any(|g| e["id"] == g.as_str()));
    }
    for id in &s.picked {
        if let Some(e) = shown.iter().find(|e| e["id"] == id.as_str()) {
            let b = bounds(e);
            let rect = Rect::from_two_pos(to((b.0, b.1)), to((b.2, b.3)));
            painter.rect_stroke(rect.expand(1.0), 2.0, Stroke::new(1.0, t.accent), egui::StrokeKind::Outside);
            if s.picked.len() == 1 {
                for c in corners(b) {
                    painter.rect(Rect::from_center_size(to(c), Vec2::splat(8.0)), 2.0, Color32::WHITE, Stroke::new(1.0, t.accent), egui::StrokeKind::Middle);
                }
            }
        }
    }
    if let Some((a, b)) = boxed {
        let rect = Rect::from_two_pos(to(a), to(b));
        painter.rect(rect, 0.0, t.accent.gamma_multiply(0.08), Stroke::new(1.0, t.accent), egui::StrokeKind::Middle);
    }
    // The text being written, in place.
    if let Some(eid) = s.editing.clone() {
        match (els.iter().position(|e| e["id"] == eid.as_str()), shown.iter().find(|e| e["id"] == eid.as_str())) {
            (Some(i), Some(e)) => {
                let b = bounds(e);
                let size = font_size(e) * k;
                let rect = Rect::from_min_size(to((b.0, b.1)), Vec2::new(((b.2 - b.0) * k).max(size * 4.0) + size, ((b.3 - b.1) * k).max(size * 1.3)));
                let color = e["strokeColor"].as_str().and_then(draw::css_color).unwrap_or(Color32::BLACK);
                let mut text = els[i]["text"].as_str().unwrap_or("").to_owned();
                // Escape, or a press anywhere else (not the click that opened it), ends it (as drawing/layer.rs's field).
                let (pressed, at, escape) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos(), i.key_pressed(Key::Escape)));
                let elsewhere = pressed && start_text.is_none() && at.is_some_and(|p| !rect.contains(p));
                let edit_id = Id::NULL.with(("sketch-text", &key));
                let edit = egui::TextEdit::multiline(&mut text).id(edit_id).font(font(size)).text_color(color)
                    .frame(egui::Frame::NONE).margin(egui::Margin::ZERO).desired_width(rect.width()).desired_rows(1);
                let out = ui.put(rect, edit);
                // The field keeps the keyboard (the drawing's own press may take it for a moment).
                if ui.ctx().memory(|m| m.focused().is_none_or(|f| f == response.id)) {
                    ui.ctx().memory_mut(|m| m.request_focus(edit_id));
                }
                if out.changed() {
                    els[i]["text"] = json!(text);
                    els[i]["originalText"] = json!(text);
                    let (w, h) = measure(ui, &els[i]);
                    els[i]["width"] = json!(w);
                    els[i]["height"] = json!(h);
                    changed = true;
                }
                if escape || elsewhere {
                    s.editing = None;
                    // The keyboard back to the drawing (Delete, Ctrl+Z), unless the press gave it to something else.
                    if ui.ctx().memory(|m| m.focused().is_none_or(|f| f == edit_id)) {
                        ui.ctx().memory_mut(|m| m.request_focus(response.id));
                    }
                    if text.trim().is_empty() {
                        remove(&mut els, &[eid]);
                        changed = true;
                    }
                }
            }
            _ => s.editing = None,
        }
    }
    // The tools, over the drawing at its top.
    let unit = 30.0 * z;
    let bar = Rect::from_center_size(Pos2::new(area.center().x, area.top() + 26.0 * z), Vec2::new(TOOLS.len() as f32 * unit + 6.0 * z, 36.0 * z));
    let (chrome, chrome_on, chrome_ink, chrome_line) = (Color32::WHITE, Color32::from_rgb(0xe0, 0xdf, 0xff), Color32::from_gray(0x30), Color32::from_gray(0xdd));
    draw::rounded(ui, bar, 8.0 * z, chrome, Stroke::new(z, chrome_line));
    for (i, (id, glyph, pt, en)) in TOOLS.iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(bar.left() + 3.0 * z + i as f32 * unit, bar.top() + 4.0 * z), Vec2::splat(28.0 * z));
        let on = tool == *id;
        let hit = ui.interact(b, Id::NULL.with(("sketch-tool", &key, i)), Sense::CLICK).on_hover_text(pick(app, pt, en));
        if on || hit.hovered() {
            draw::fill(ui, b, 6.0 * z, if on { chrome_on } else { Color32::from_gray(0xf1) });
        }
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, if on { Color32::from_rgb(0x4a, 0x47, 0xb1) } else { chrome_ink });
        if hit.clicked() {
            s.tool = id.to_string();
            if *id != "select" {
                s.picked.clear();
            }
        }
    }
    // The look of what is picked (and of what is drawn next).
    if !s.picked.is_empty() || !matches!(tool.as_str(), "select" | "hand" | "eraser") {
        let first = s.picked.first().and_then(|p| els.iter().find(|e| e["id"] == p.as_str()));
        let now = |k2: &str, or: Value| first.map_or(or, |e| e[k2].clone());
        let current = [now("strokeColor", json!(s.style.stroke)), now("backgroundColor", json!(s.style.back)), now("fillStyle", json!(s.style.fill)), now("strokeWidth", json!(s.style.width))];
        let cell = 22.0 * z;
        let mut panel = Rect::from_min_size(Pos2::new(area.left() + 10.0 * z, bar.bottom() + 10.0 * z), Vec2::new(5.0 * (cell + 4.0 * z) + 16.0 * z, 4.0 * (cell + 22.0 * z) + 8.0 * z));
        // On the right when it would cover what is picked (a small card has little room).
        let covers = |p: Rect| shown.iter().filter(|e| s.picked.iter().any(|id| e["id"] == id.as_str())).any(|e| {
            let b = bounds(e);
            Rect::from_two_pos(to((b.0, b.1)), to((b.2, b.3))).intersects(p)
        });
        if covers(panel) {
            panel = panel.translate(Vec2::new(area.right() - 10.0 * z - panel.right(), 0.0));
        }
        draw::rounded(ui, panel, 8.0 * z, chrome, Stroke::new(z, chrome_line));
        let rows: [(&str, &str, &str, Vec<Value>); 4] = [("strokeColor", "Traço", "Stroke", STROKES.iter().map(|c| json!(c)).collect()), ("backgroundColor", "Fundo", "Background", BACKS.iter().map(|c| json!(c)).collect()),
            ("fillStyle", "Preenchimento", "Fill", FILLS.iter().map(|c| json!(c)).collect()), ("strokeWidth", "Espessura", "Stroke width", WIDTHS.iter().map(|w| json!(w)).collect())];
        let mut set = None::<(&str, Value)>;
        for (row, (field, pt, en, values)) in rows.iter().enumerate() {
            let top = panel.top() + 8.0 * z + row as f32 * (cell + 22.0 * z);
            draw::text(ui, panel.left() + 8.0 * z, top, 14.0 * z, pick(app, pt, en), sans(10.5 * z, 500.0), Color32::from_gray(0x70), Align2::LEFT_TOP, None);
            for (j, v) in values.iter().enumerate() {
                let b = Rect::from_min_size(Pos2::new(panel.left() + 8.0 * z + j as f32 * (cell + 4.0 * z), top + 16.0 * z), Vec2::splat(cell));
                let hit = ui.interact(b, Id::NULL.with(("sketch-look", &key, row, j)), Sense::CLICK);
                let on = current[row] == *v || (current[row].as_f64().is_some() && current[row].as_f64() == v.as_f64());
                if on || hit.hovered() {
                    draw::fill(ui, b.expand(2.0 * z), 6.0 * z, if on { chrome_on } else { Color32::from_gray(0xf1) });
                }
                let inner = b.shrink(3.0 * z);
                match *field {
                    "strokeColor" | "backgroundColor" => {
                        let c = v.as_str().and_then(draw::css_color).unwrap_or(Color32::TRANSPARENT);
                        ui.painter().rect(inner, 4.0 * z, if c.a() == 0 { Color32::WHITE } else { c }, Stroke::new(z, chrome_line), egui::StrokeKind::Inside);
                        if c.a() == 0 {
                            ui.painter().line_segment([inner.left_bottom(), inner.right_top()], Stroke::new(z, Color32::from_rgb(0xe0, 0x31, 0x31)));
                        }
                    }
                    "fillStyle" => {
                        ui.painter().rect_stroke(inner, 3.0 * z, Stroke::new(z, chrome_ink), egui::StrokeKind::Inside);
                        let poly = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom()];
                        match v.as_str() {
                            Some("solid") => {
                                ui.painter().rect_filled(inner.shrink(2.0 * z), 2.0 * z, chrome_ink);
                            }
                            Some(style) => {
                                hachure(ui.painter(), &poly, 4.0 * z, Stroke::new(z, chrome_ink), -0.73);
                                if style == "cross-hatch" {
                                    hachure(ui.painter(), &poly, 4.0 * z, Stroke::new(z, chrome_ink), 0.84);
                                }
                            }
                            None => {}
                        }
                    }
                    _ => {
                        let w = v.as_f64().unwrap_or(1.0) as f32 * z;
                        ui.painter().line_segment([Pos2::new(inner.left() + 2.0 * z, inner.center().y), Pos2::new(inner.right() - 2.0 * z, inner.center().y)], Stroke::new(w, chrome_ink));
                    }
                }
                if hit.clicked() {
                    set = Some((*field, v.clone()));
                }
            }
        }
        if let Some((field, v)) = set {
            match field {
                "strokeColor" => s.style.stroke = v.as_str().unwrap_or_default().to_owned(),
                "backgroundColor" => s.style.back = v.as_str().unwrap_or_default().to_owned(),
                "fillStyle" => s.style.fill = v.as_str().unwrap_or_default().to_owned(),
                _ => s.style.width = v.as_f64().unwrap_or(2.0) as f32,
            }
            for e in els.iter_mut().filter(|e| s.picked.iter().any(|p| e["id"] == p.as_str() || e["containerId"] == p.as_str())) {
                if field == "strokeColor" || kind(e) != "text" {
                    e[field] = v.clone();
                    step = true;
                }
            }
        }
    }
    // The zoom, at the bottom left: −, the percentage (fit everything), +.
    let foot = Rect::from_min_size(Pos2::new(area.left() + 10.0 * z, area.bottom() - 38.0 * z), Vec2::new(110.0 * z, 28.0 * z));
    draw::rounded(ui, foot, 8.0 * z, chrome, Stroke::new(z, chrome_line));
    let percent = format!("{:.0}%", vz * 100.0);
    for (i, (label, w)) in [("−", 28.0), (percent.as_str(), 54.0), ("+", 28.0)].into_iter().enumerate() {
        let left = foot.left() + [0.0, 28.0, 82.0][i] * z;
        let b = Rect::from_min_size(Pos2::new(left, foot.top()), Vec2::new(w * z, foot.height()));
        let tip = [pick(app, "Diminuir", "Zoom out"), pick(app, "Mostrar tudo", "Fit all"), pick(app, "Aumentar", "Zoom in")][i];
        let hit = ui.interact(b, Id::NULL.with(("sketch-zoom", &key, i)), Sense::CLICK).on_hover_text(tip);
        if hit.hovered() {
            draw::fill(ui, b.shrink(2.0 * z), 6.0 * z, Color32::from_gray(0xf1));
        }
        draw::text(ui, b.center().x, b.top() + 6.0 * z, 16.0 * z, label, sans(12.0 * z, 500.0), chrome_ink, Align2::CENTER_TOP, None);
        if hit.clicked() {
            let view = s.view.get_or_insert((sx, sy, vz));
            match i {
                0 => zoom_about(view, 1.0 / 1.25, area.center(), area, z),
                2 => zoom_about(view, 1.25, area.center(), area, z),
                _ => *view = fit_view(&els, area, z),
            }
        }
    }
    if undo && let Some(back) = s.undo.pop() {
        els = back.as_array().cloned().unwrap_or_default();
        s.picked.retain(|p| els.iter().any(|e| e["id"] == p.as_str()));
        s.editing = None;
        changed = true;
    } else if step {
        s.undo.push(json!(stored));
        if s.undo.len() > 60 {
            s.undo.remove(0);
        }
        changed = true;
    }
    if changed {
        settle(&mut els);
        if let Err(e) = app.store.change("node.patch", card.workspace_id, vec![node_id.clone().into(), json!({ "content": { "kind": KIND, "patch": { "elements": els } } })]) {
            crate::ui::toast(app, ui, &format!("{}: {e}", pick(app, "O esboço não foi salvo", "The sketch was not saved")));
        }
    }
    if s != before {
        ui.data_mut(|d| d.insert_temp(state_id, s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excalidraw_elements_go_in_and_come_out_the_same() {
        let elements = json!([
            { "id": "r1", "type": "rectangle", "x": 10, "y": 20, "width": 200, "height": 80, "angle": 0, "strokeColor": "#1e1e1e", "backgroundColor": "#a5d8ff",
              "fillStyle": "hachure", "strokeWidth": 2, "roughness": 1, "seed": 42, "boundElements": [{ "type": "text", "id": "t1" }], "customData": { "kept": true } },
            { "id": "t1", "type": "text", "x": 60, "y": 45, "width": 100, "height": 25, "text": "Start", "fontSize": 20, "containerId": "r1", "textAlign": "center" },
            { "id": "a1", "type": "arrow", "x": 210, "y": 60, "width": 120, "height": 0, "points": [[0, 0], [120, 0]], "endArrowhead": "arrow", "strokeColor": "#e03131" },
            { "id": "f1", "type": "freedraw", "x": 0, "y": 0, "width": 5, "height": 5, "points": [[0, 0], [2, 3], [5, 5]], "pressures": [], "simulatePressure": true },
            { "id": "gone", "type": "ellipse", "x": 0, "y": 0, "width": 9, "height": 9, "isDeleted": true },
        ]);
        let file = json!({ "type": "excalidraw", "version": 2, "source": "https://excalidraw.com", "elements": elements, "appState": {}, "files": {} });
        let live = from_file(&file).unwrap();
        assert_eq!(live.len(), 4, "a deleted element is left out");
        assert_eq!(json!(live), json!(elements.as_array().unwrap()[..4]), "every field kept as it was, unknown ones too");
        let out = to_file(&live);
        assert_eq!((out["type"].clone(), out["version"].clone()), (json!("excalidraw"), json!(2)));
        assert_eq!(from_file(&out).unwrap(), live, "what goes out comes back in the same");
        assert_eq!(from_file(&json!(live)).unwrap(), live, "a bare list of elements is read too (an agent's `card write`)");
        assert!(from_file(&json!({ "nope": 1 })).is_err());
        // A label sits in the middle of its shape; a moved shape takes it along.
        let mut els = live.clone();
        settle(&mut els);
        assert_eq!((els[1]["x"].clone(), els[1]["y"].clone()), (json!(60.0), json!(47.5)));
        let b = bounds(&els[0]);
        fit(&mut els[0], b, (b.0 + 100.0, b.1, b.2 + 100.0, b.3));
        settle(&mut els);
        assert_eq!((els[0]["x"].clone(), els[1]["x"].clone()), (json!(110.0), json!(160.0)));
        remove(&mut els, &["r1".into()]);
        assert!(els.iter().all(|e| e["id"] != "r1" && e["id"] != "t1"), "a shape goes with its label");
    }

    #[test]
    fn hit_testing_follows_excalidraw() {
        let rect = json!({ "id": "r", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 50, "strokeWidth": 2, "backgroundColor": "transparent" });
        assert!(hit(&rect, (0.0, 25.0), 2.0) && hit(&rect, (50.0, 51.0), 2.0), "its line");
        assert!(!hit(&rect, (50.0, 25.0), 2.0), "an empty shape is not picked inside");
        let solid = json!({ "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 50, "backgroundColor": "#ffc9c9" });
        assert!(hit(&solid, (50.0, 25.0), 2.0) && !hit(&solid, (150.0, 25.0), 2.0), "a filled one is");
        let diamond = json!({ "type": "diamond", "x": 0, "y": 0, "width": 100, "height": 100, "backgroundColor": "#b2f2bb" });
        assert!(hit(&diamond, (50.0, 50.0), 1.0) && !hit(&diamond, (5.0, 5.0), 1.0), "a diamond's corner is outside it");
        let ellipse = json!({ "type": "ellipse", "x": 0, "y": 0, "width": 100, "height": 100 });
        assert!(hit(&ellipse, (100.0, 50.0), 2.0) && !hit(&ellipse, (3.0, 3.0), 2.0));
        let arrow = json!({ "type": "arrow", "x": 10, "y": 10, "points": [[0, 0], [100, 100]] });
        assert!(hit(&arrow, (60.0, 61.0), 3.0) && !hit(&arrow, (60.0, 20.0), 3.0));
        assert_eq!(bounds(&arrow), (10.0, 10.0, 110.0, 110.0));
        let turned = json!({ "type": "rectangle", "x": 0, "y": 40, "width": 100, "height": 20, "angle": std::f64::consts::FRAC_PI_2, "backgroundColor": "#000" });
        assert!(hit(&turned, (50.0, 5.0), 1.0) && !hit(&turned, (5.0, 50.0), 1.0), "an angle turns it about its centre");
        let text = json!({ "type": "text", "x": 0, "y": 0, "text": "Hello\nthere", "fontSize": 20 });
        assert!(hit(&text, (10.0, 30.0), 1.0), "a text without a size is picked by its guessed box");
        // The topmost wins; a label picks its shape.
        let els = vec![json!({ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100, "backgroundColor": "#fff" }),
            json!({ "id": "b", "type": "rectangle", "x": 50, "y": 50, "width": 100, "height": 100, "backgroundColor": "#fff" }),
            json!({ "id": "l", "type": "text", "x": 200, "y": 200, "width": 40, "height": 20, "text": "x", "containerId": "a" })];
        assert_eq!(top_at(&els, (75.0, 75.0), 1.0).as_deref(), Some("b"));
        assert_eq!(top_at(&els, (210.0, 210.0), 1.0).as_deref(), Some("a"));
        assert_eq!(top_at(&els, (400.0, 400.0), 1.0), None);
    }

    #[test]
    fn rough_strokes_are_the_same_every_frame() {
        let e = json!({ "id": "x", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 50, "roughness": 1, "seed": 7 });
        assert_eq!(strokes(&e), strokes(&e));
        assert_eq!(strokes(&e).len(), 8, "two passes of four sides");
        let smooth = json!({ "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 50, "roughness": 0 });
        assert_eq!(strokes(&smooth), vec![vec![(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0), (0.0, 0.0)]]);
        assert!(strokes(&e).iter().flatten().all(|p| p.0 > -4.0 && p.0 < 104.0 && p.1 > -4.0 && p.1 < 54.0), "a wobble, not a scribble");
    }
}
