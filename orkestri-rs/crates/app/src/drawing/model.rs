// ui/src/drawing/model.js: the drawings of a workspace: what the draw tool stores, how each stored item is drawn,
// selected, resized, rotated and moved. Pure: no egui, no store. As observed on the current app unless marked: runs vela-td
// 1794938195818, vela-td2 1794939061280, vela-td3 1794939296057, vela-td5 1794939660236 (refT 1794935111852).
// A stored item: { id, tool, color, lineWidth, opacity, origin [x, y], size [w, h], originalSize [w, h], points [[x, y], ...]
// relative to origin, rotation (radians), strokePattern, textFontSize, isLocked, zIndex, fillStyle (shapes), cornerRadius
// (shapes, only once changed from 6) }. The host (desktop/drawings.cjs) gives the id and the zIndex; the page sends the rest.
use super::recognise::recognise;
use super::shapes::{brush_width, hatch_of, is_shape, shape_outline};
use crate::canvas::{Frame, js_round};
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

pub type P = [f64; 2];

/// The tools of the pill, in its order: (id, label, stored tool). Smart drawing (Desenho Inteligente) stores the shape
/// its stroke clearly is (recognise.rs) and a pen stroke otherwise; the rectangle stores the shape chosen in its menu.
/// Own (owner request 2026-11-30, BUGS #428: "uma mescla dos dois como se fosse o excalidraw ali"): Excalidraw's losango,
/// elipse, texto and borracha after the page's seven.
/// Own (owner 2026-11-30, BUGS #429: "a ideia é ser o excalidraw, só que aqui dentro"): in Excalidraw's order, select and the
/// hand first (they draw nothing), then the page's brush, smart drawing and highlighter after a rule.
pub const TOOLS: [(&str, &str, &str); 13] = [("select", "Selecionar", "select"), ("hand", "Mão (mover a vista)", "hand"), ("rectangle", "Retângulo", "rectangle"),
    ("diamond", "Losango", "diamond"), ("ellipse", "Elipse", "ellipse"), ("arrow", "Seta", "arrow"), ("line", "Linha", "line"), ("pen", "Desenhar", "pen"),
    ("text", "Texto", "text"), ("eraser", "Borracha", "eraser"), ("brush", "Pincel", "brush"), ("smart", "Desenho Inteligente", "pen"), ("highlighter", "Marca-texto", "highlighter")];
/// Own (BUGS #429): the tools that draw nothing.
pub fn draws(tool: &str) -> bool {
    !matches!(tool, "select" | "hand" | "eraser")
}
/// Own (BUGS #429): Excalidraw's keys of the tools (Q: the lock).
pub const KEYS: [(&str, &str); 13] = [("select", "V"), ("hand", "H"), ("rectangle", "R"), ("diamond", "D"), ("ellipse", "O"), ("arrow", "A"), ("line", "L"),
    ("pen", "P"), ("text", "T"), ("eraser", "E"), ("brush", "B"), ("smart", "S"), ("highlighter", "M")];
/// Own (BUGS #429): the line under the tool bar, as Excalidraw tells what the tool does.
pub fn hint(tool: &str) -> &'static str {
    match tool {
        "select" => "Clique para selecionar, arraste para mover · Q trava a ferramenta",
        "hand" => "Arraste para mover a vista",
        "arrow" => "Clique e arraste; as pontas se prendem a cards e formas",
        "pen" | "brush" | "highlighter" => "Clique e arraste para desenhar à mão",
        "smart" => "Desenhe à mão: vira forma quando parece uma",
        "text" => "Clique onde quer escrever",
        "eraser" => "Arraste por cima do que quer apagar",
        _ => "Clique e arraste para desenhar · Q trava a ferramenta",
    }
}

/// Tools that keep only where the press started and where it ended.
pub fn two_point(tool: &str) -> bool {
    matches!(tool, "arrow" | "line" | "text") || is_shape(tool)
}
/// Tools whose two points are moved by end handles instead of a box (observed for the line).
pub fn endpoint_tool(tool: &str) -> bool {
    matches!(tool, "arrow" | "line")
}

/// The colour popover, in its order.
pub const COLORS: [&str; 12] = ["#000000", "#545454", "#8E8E93", "#FFFFFF", "#FF3B30", "#FF9500", "#FFCC00", "#34C759", "#007AFF", "#5856D6", "#AF52DE", "#FF2D55"];
/// The pattern and fill listboxes, in their order. The pill button is labelled with the current choice.
pub const PATTERNS: [(&str, &str); 3] = [("solid", "Sólido"), ("dashed", "Tracejado"), ("dotted", "Pontilhado")];
pub const FILLS: [(&str, &str); 5] = [("noFill", "Sem preenchimento"), ("hachure", "Hachura"), ("crossHatch", "Hachura cruzada"), ("tint", "Tonalidade"), ("solidOpaque", "Preenchimento sólido")];

pub const COLOR: &str = "Cor";
pub const CUSTOM_COLOR: &str = "Cor personalizada";
pub const THINNER: &str = "Diminuir largura do traço";
pub const THICKER: &str = "Aumentar largura do traço";
pub const CORNER_RADIUS: &str = "Raio do Canto";
pub const RADIUS_DOWN: &str = "Diminuir o raio do canto";
pub const RADIUS_UP: &str = "Aumentar o raio do canto";
pub const TEXT_SMALLER: &str = "Diminuir tamanho do texto";
pub const TEXT_LARGER: &str = "Aumentar tamanho do texto";
pub const RESIZE: &str = "Redimensionar desenho";
pub const ROTATE: &str = "Girar desenho";
pub const MOVE_START: &str = "Mover ponto inicial do desenho";
pub const MOVE_END: &str = "Mover ponto final do desenho";

/// What the pill says: the tool, the shape of the rectangle tool, colour, width, pattern, fill, corner radius.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawState {
    pub tool: &'static str,
    pub shape: &'static str,
    pub color: String,
    pub line_width: f64,
    pub stroke_pattern: &'static str,
    pub fill_style: &'static str,
    pub corner_radius: f64,
    /// Own (BUGS #429): Excalidraw's lock: off, a shape drawn gives the select tool back.
    pub lock: bool,
    /// Own (owner request 2026-12-01, BUGS #457): the pencil of the bar's pencil group (pen, smart, brush, highlighter)
    /// last taken, armed again by a click on the group.
    pub pencil: &'static str,
}

/// The pill as it opens: rectangle pressed, red, 3 pt, solid, no fill, corners of 6.
impl Default for DrawState {
    fn default() -> Self {
        DrawState { tool: "rectangle", shape: "rectangle", color: "#FF3B30".into(), line_width: 3.0, stroke_pattern: "solid", fill_style: "noFill", corner_radius: 6.0, lock: false, pencil: "pen" }
    }
}

/// Observed: one point per press, - disabled at 1. Owner, U19: a line width has a least of 1 and no most.
pub const WIDTH_MIN: f64 = 1.0;
pub fn step_width(width: f64, delta: f64) -> f64 {
    (js_round(width) + delta).max(WIDTH_MIN)
}
/// Observed: 6 by default, one point per press, - disabled at 0, no most (run vela-uat11c); the desktop stores up to 1000.
pub const RADIUS_DEFAULT: f64 = 6.0;
pub const RADIUS_MIN: f64 = 0.0;
pub const RADIUS_MAX: f64 = 1000.0;
pub fn step_radius(radius: f64, delta: f64) -> f64 {
    (js_round(radius) + delta).clamp(RADIUS_MIN, RADIUS_MAX)
}

/// A whole number as JSON writes it (10, not 10.0), as the page sends it.
pub fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 { json!(v as i64) } else { json!(v) }
}
fn pair(p: P) -> Value {
    json!([num(p[0]), num(p[1])])
}

/// A number as JS writes it into a string.
pub fn fmt(x: f64) -> String {
    if x == 0.0 { "0".into() } else { format!("{x}") }
}

/// An svg path: its `d`, written as the page writes it, and the same outline as polylines (curves flattened) for hits.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub d: String,
    pub subs: Vec<Vec<P>>,
}

impl Path {
    fn word(&mut self, cmd: &str, nums: &[f64]) {
        if !self.d.is_empty() {
            self.d.push(' ');
        }
        self.d += cmd;
        for x in nums {
            self.d.push(' ');
            self.d += &fmt(*x);
        }
    }
    fn last(&self) -> P {
        self.subs.last().and_then(|s| s.last()).copied().unwrap_or_default()
    }
    fn push(&mut self, p: P) {
        if self.subs.is_empty() {
            self.subs.push(vec![]);
        }
        self.subs.last_mut().unwrap().push(p);
    }
    pub fn m(&mut self, p: P) {
        self.word("M", &p);
        self.subs.push(vec![p]);
    }
    pub fn l(&mut self, p: P) {
        self.word("L", &p);
        self.push(p);
    }
    pub fn q(&mut self, c: P, p: P) {
        self.word("Q", &[c[0], c[1], p[0], p[1]]);
        let a = self.last();
        for i in 1..=12 {
            let t = i as f64 / 12.0;
            let u = 1.0 - t;
            self.push([u * u * a[0] + 2.0 * u * t * c[0] + t * t * p[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * p[1]]);
        }
    }
    pub fn c(&mut self, c1: P, c2: P, p: P) {
        self.word("C", &[c1[0], c1[1], c2[0], c2[1], p[0], p[1]]);
        let a = self.last();
        for i in 1..=16 {
            let t = i as f64 / 16.0;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            self.push([k[0] * a[0] + k[1] * c1[0] + k[2] * c2[0] + k[3] * p[0], k[0] * a[1] + k[1] * c1[1] + k[2] * c2[1] + k[3] * p[1]]);
        }
    }
    /// `A rx ry 0 1 0 p`: half an ellipse from the current point to `p`, the two ends of one horizontal diameter.
    pub fn half_ellipse(&mut self, rx: f64, ry: f64, p: P) {
        self.word("A", &[rx, ry, 0.0, 1.0, 0.0, p[0], p[1]]);
        let a = self.last();
        let c = [(a[0] + p[0]) / 2.0, (a[1] + p[1]) / 2.0];
        let from = if a[0] < p[0] { PI } else { 0.0 };
        for i in 1..=24 {
            let t = from - PI * i as f64 / 24.0;
            self.push([c[0] + rx * t.cos(), c[1] - ry * t.sin()]);
        }
    }
    pub fn z(&mut self) {
        self.d += " Z";
        if let Some(first) = self.subs.last().and_then(|s| s.first()).copied() {
            self.push(first);
        }
    }
    fn polyline(points: &[P]) -> Path {
        let mut d = Path::default();
        for (i, p) in points.iter().enumerate() {
            if i == 0 { d.m(*p) } else { d.l(*p) }
        }
        d
    }
}

/// A stored item as read from the workspace (fields the page reads; `raw` keeps the whole object).
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: String,
    pub tool: String,
    pub color: String,
    pub line_width: f64,
    pub opacity: f64,
    pub origin: P,
    pub size: Option<P>,
    pub original_size: Option<P>,
    pub points: Vec<P>,
    pub rotation: f64,
    pub stroke_pattern: String,
    pub text_font_size: f64,
    pub text_content: Option<String>,
    pub is_locked: bool,
    pub z_index: f64,
    pub fill_style: Option<String>,
    pub corner_radius: Option<f64>,
    pub source: Option<Value>,
    pub target: Option<Value>,
    pub raw: Value,
}

fn p_of(v: &Value) -> Option<P> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

impl Item {
    pub fn of(v: &Value) -> Item {
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        Item {
            id: s("id").unwrap_or_default(),
            tool: s("tool").unwrap_or_default(),
            color: s("color").unwrap_or_else(|| "#000000".into()),
            line_width: v["lineWidth"].as_f64().unwrap_or(3.0),
            opacity: v["opacity"].as_f64().unwrap_or(1.0),
            origin: p_of(&v["origin"]).unwrap_or_default(),
            size: p_of(&v["size"]),
            original_size: p_of(&v["originalSize"]),
            points: v["points"].as_array().into_iter().flatten().filter_map(p_of).collect(),
            rotation: v["rotation"].as_f64().unwrap_or(0.0),
            stroke_pattern: s("strokePattern").unwrap_or_else(|| "solid".into()),
            text_font_size: v["textFontSize"].as_f64().unwrap_or(20.0),
            text_content: s("textContent"),
            is_locked: v["isLocked"] == true,
            z_index: v["zIndex"].as_f64().unwrap_or(0.0),
            fill_style: s("fillStyle"),
            corner_radius: v["cornerRadius"].as_f64(),
            source: v.get("sourceConnection").filter(|c| c.is_object()).cloned(),
            target: v.get("targetConnection").filter(|c| c.is_object()).cloned(),
            raw: v.clone(),
        }
    }
    pub fn size(&self) -> P {
        self.size.unwrap_or_default()
    }
    pub fn filled(&self) -> bool {
        self.fill_style.as_deref().is_some_and(|f| f != "noFill")
    }
}

/// An item with a patch laid over it (`{ ...item, ...patch }`).
pub fn patched(item: &Value, patch: &Value) -> Value {
    let mut out = item.clone();
    if let (Some(o), Some(p)) = (out.as_object_mut(), patch.as_object()) {
        for (k, v) in p {
            o.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The stored item for one press-drag-release of the armed tool, without id and zIndex. `samples` are the pointer
/// positions in canvas units, first to last; every sample is kept. None when the pointer did not move.
pub fn item_from_stroke(state: &DrawState, samples: &[P]) -> Option<Value> {
    let tool = TOOLS.iter().find(|t| t.0 == state.tool && draws(t.0))?;
    if samples.is_empty() {
        return None;
    }
    let all: Vec<P> = samples.iter().map(|p| [js_round(p[0]), js_round(p[1])]).collect();
    let seen = if tool.0 == "smart" { recognise(samples) } else { None };
    let stores = match &seen {
        Some(s) => s.tool,
        None if tool.2 == "rectangle" => if is_shape(state.shape) { state.shape } else { "rectangle" },
        None => tool.2,
    };
    let raw: Vec<P> = match &seen {
        Some(s) => vec![[js_round(s.from[0]), js_round(s.from[1])], [js_round(s.to[0]), js_round(s.to[1])]],
        None if two_point(stores) => vec![all[0], all[all.len() - 1]],
        None => all,
    };
    if raw.len() < 2 || raw.iter().all(|p| *p == raw[0]) {
        return None;
    }
    let min = |i: usize| raw.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min);
    let max = |i: usize| raw.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max);
    let origin = [min(0), min(1)];
    let size = [(max(0) - origin[0]).max(1.0), (max(1) - origin[1]).max(1.0)];
    let mut item = json!({ "tool": stores, "color": state.color, "lineWidth": num(state.line_width), "opacity": 1, "origin": pair(origin), "size": pair(size),
        "originalSize": pair(size), "points": raw.iter().map(|p| pair([p[0] - origin[0], p[1] - origin[1]])).collect::<Vec<_>>(),
        "rotation": num(seen.as_ref().map_or(0.0, |s| s.rotation)), "strokePattern": state.stroke_pattern, "textFontSize": 20, "isLocked": false });
    // BUGS #428: what Excalidraw draws by hand is drawn by hand (`roughness`, as its elements); the pen's strokes stay.
    if matches!(stores, "rectangle" | "ellipse" | "diamond" | "line" | "arrow") {
        item["roughness"] = json!(1);
    }
    if stores == "text" {
        item["textContent"] = json!("");
    }
    if is_shape(stores) {
        item["fillStyle"] = json!(state.fill_style);
        if state.corner_radius != RADIUS_DEFAULT {
            item["cornerRadius"] = num(state.corner_radius);
        }
    }
    Some(item)
}

/// Observed: a resize changes `size` only; the points stay as drawn and are scaled by size / originalSize.
fn scale_of(item: &Item) -> P {
    match (item.size, item.original_size) {
        (Some(s), Some(o)) => [s[0] / if o[0] != 0.0 { o[0] } else { s[0] }, s[1] / if o[1] != 0.0 { o[1] } else { s[1] }],
        _ => [1.0, 1.0],
    }
}
pub fn absolute(item: &Item) -> Vec<P> {
    let [sx, sy] = scale_of(item);
    item.points.iter().map(|p| [item.origin[0] + p[0] * sx, item.origin[1] + p[1] * sy]).collect()
}
pub fn centre_of(item: &Item) -> P {
    let s = item.size();
    [item.origin[0] + s[0] / 2.0, item.origin[1] + s[1] / 2.0]
}
/// The svg transform of a rotated item (observed: radians, about the centre of its box), or None.
pub fn transform_of(item: &Item) -> Option<String> {
    if item.rotation == 0.0 {
        return None;
    }
    let [cx, cy] = centre_of(item);
    Some(format!("rotate({} {} {})", fmt(item.rotation * 180.0 / PI), fmt(cx), fmt(cy)))
}

/// Observed at 3 pt: dashed "14 8", dotted "2 6". SPEC_DEVIATION: scaled with the width at other widths.
pub fn dash_of(item: &Item) -> Option<String> {
    let k = item.line_width / 3.0;
    match item.stroke_pattern.as_str() {
        "dashed" => Some(format!("{} {}", fmt(14.0 * k), fmt(8.0 * k))),
        "dotted" => Some(format!("{} {}", fmt(2.0 * k), fmt(6.0 * k))),
        _ => None,
    }
}

/// The box drawn by a two-point shape: between its two points, scaled.
fn box_of(item: &Item) -> Frame {
    let pts = absolute(item);
    let ([x0, y0], [x1, y1]) = (pts[0], pts[pts.len() - 1]);
    Frame { x: x0.min(x1), y: y0.min(y1), width: (x1 - x0).abs(), height: (y1 - y0).abs() }
}

/// The brush outline: a filled shape around the pointer path with round ends, drawn with quadratic curves through the
/// midpoints of the outline points (the form observed); its width follows brush_width (shapes.rs).
fn brush_path(item: &Item) -> Path {
    let mut pts: Vec<P> = vec![];
    for p in absolute(item) {
        if pts.last() != Some(&p) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Path::default();
    }
    // A half circle of radius `half` around p, from angle `from` turning clockwise (screen) by 180 degrees, ends excluded.
    let cap = |p: P, half: f64, from: f64| (1..=5).map(move |k| [p[0] + (from - PI * k as f64 / 6.0).cos() * half, p[1] + (from - PI * k as f64 / 6.0).sin() * half]);
    let (mut left, mut right) = (vec![], vec![]);
    let n = pts.len();
    for (i, p) in pts.iter().enumerate() {
        let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = if dx.hypot(dy) == 0.0 { 1.0 } else { dx.hypot(dy) };
        let half = brush_width(item.line_width, i) / 2.0;
        left.push([p[0] - dy / len * half, p[1] + dx / len * half]);
        right.insert(0, [p[0] + dy / len * half, p[1] - dx / len * half]);
    }
    let last = n - 1;
    let t0 = (pts[1][1] - pts[0][1]).atan2(pts[1][0] - pts[0][0]);
    let t1 = (pts[last][1] - pts[last - 1][1]).atan2(pts[last][0] - pts[last - 1][0]);
    // Left side forward, round end (left to right through the front), right side back, round start (right to left behind).
    let ring: Vec<P> = left.into_iter().chain(cap(pts[last], brush_width(item.line_width, last) / 2.0, t1 + PI / 2.0)).chain(right)
        .chain(cap(pts[0], brush_width(item.line_width, 0) / 2.0, t0 - PI / 2.0)).collect();
    let mut d = Path::default();
    d.m(ring[0]);
    for i in 0..ring.len() {
        let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
        d.q(p, [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0]);
    }
    d.z();
    d
}

/// One svg path of an item, with its attributes; `fill` / `stroke` None is "none".
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub path: Path,
    pub fill: Option<String>,
    pub fill_opacity: Option<f64>,
    pub stroke: Option<String>,
    pub stroke_opacity: Option<f64>,
    pub stroke_width: Option<f64>,
    pub dash: Option<String>,
    pub cap_round: bool,
    pub join_round: bool,
    /// Hatch lines are drawn inside this outline.
    pub clip: Option<String>,
}

/// The svg path(s) of one stored item, in canvas units, before its rotation (transform_of).
pub fn shapes_of(item: &Item) -> Vec<Spec> {
    let pts = absolute(item);
    if pts.is_empty() {
        return vec![];
    }
    let w = item.line_width;
    let stroke = Spec { stroke: Some(item.color.clone()), stroke_opacity: Some(item.opacity), stroke_width: Some(w), dash: dash_of(item), ..Default::default() };
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    let rough = item.raw["roughness"].as_f64().is_some_and(|r| r > 0.0);
    match item.tool.as_str() {
        // BUGS #428: a text box draws no line of its own (its text is the layer's label).
        "text" => {
            let b = box_of(item);
            let mut d = Path::polyline(&[[b.x, b.y], [b.x + b.width, b.y], [b.x + b.width, b.y + b.height], [b.x, b.y + b.height]]);
            d.z();
            vec![Spec { path: d, ..Default::default() }]
        }
        "line" | "arrow" if rough => {
            let mut d = rough_path(item, "line");
            if item.tool == "arrow" {
                let (a, b, w) = (first, last, item.line_width);
                let (angle, arm) = ((b[1] - a[1]).atan2(b[0] - a[0]), 5.0 * w);
                let side = |s: f64| [b[0] - arm * (angle + s * PI / 6.0).cos(), b[1] - arm * (angle + s * PI / 6.0).sin()];
                d.m(side(-1.0));
                d.l(b);
                d.l(side(1.0));
            }
            vec![Spec { path: d, cap_round: true, join_round: true, ..stroke }]
        }
        "pen" => vec![Spec { path: Path::polyline(&pts), cap_round: true, join_round: true, ..stroke }],
        // Observed: the same path, 0.3 opacity and four times the width.
        "highlighter" => vec![Spec { path: Path::polyline(&pts), stroke_opacity: Some(0.3 * item.opacity), stroke_width: Some(w * 4.0), cap_round: true, join_round: true, ..stroke }],
        "line" => vec![Spec { path: Path::polyline(&[first, last]), cap_round: true, ..stroke }],
        "arrow" => {
            // Observed at 3 pt: an open head of two 15 px arms at 30 degrees. SPEC_DEVIATION: the head is 5 x the width at any width.
            let (a, b) = (first, last);
            let (angle, arm) = ((b[1] - a[1]).atan2(b[0] - a[0]), 5.0 * w);
            let side = |s: f64| [b[0] - arm * (angle + s * PI / 6.0).cos(), b[1] - arm * (angle + s * PI / 6.0).sin()];
            let mut d = Path::default();
            d.m(a);
            d.l(b);
            d.m(side(-1.0));
            d.l(b);
            d.l(side(1.0));
            vec![Spec { path: d, cap_round: true, join_round: true, ..stroke }]
        }
        "brush" => vec![Spec { path: brush_path(item), fill: Some(item.color.clone()), fill_opacity: Some(item.opacity), ..Default::default() }],
        tool => {
            // The shapes (shapes.rs). Observed order: tint or solid fill as a filled copy (0.15 / 1), or the hatch lines
            // (opacity 0.25, half the width, clipped by the outline), then the outline and any inner strokes, round caps and joins.
            let b = box_of(item);
            let Some((outline, inner)) = (if is_shape(tool) { shape_outline(tool, &b, item.corner_radius.unwrap_or(RADIUS_DEFAULT)) } else { None }) else { return vec![] };
            let mut out = vec![];
            let fill = item.fill_style.as_deref().unwrap_or("noFill");
            if fill == "tint" || fill == "solidOpaque" {
                out.push(Spec { path: outline.clone(), fill: Some(item.color.clone()), fill_opacity: Some(if fill == "tint" { 0.15 } else { 1.0 }), ..Default::default() });
            }
            if fill == "hachure" || fill == "crossHatch" {
                out.push(Spec { path: hatch_of(&b, fill == "crossHatch"), clip: Some(outline.d.clone()), stroke: Some(item.color.clone()), stroke_opacity: Some(0.25 * item.opacity),
                    stroke_width: Some(w / 2.0), cap_round: true, ..Default::default() });
            }
            let outline = match tool {
                "rectangle" | "diamond" if rough => rough_round(item, tool),
                "ellipse" if rough => rough_path(item, tool),
                _ => outline,
            };
            out.push(Spec { path: outline, cap_round: true, join_round: true, ..stroke.clone() });
            if let Some(inner) = inner {
                out.push(Spec { path: inner, cap_round: true, join_round: true, ..stroke });
            }
            out
        }
    }
}

/// Own (BUGS #428): item `item` drawn by hand as Excalidraw draws element `kind` (rectangle, ellipse, diamond, line): two
/// wobbly passes, the same every frame (seeded by its id; cards/sketch.rs `strokes`).
fn rough_path(item: &Item, kind: &str) -> Path {
    let e = if kind == "line" {
        let pts = absolute(item);
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        json!({ "type": "line", "x": 0, "y": 0, "points": [a, b], "id": item.id, "roughness": item.raw["roughness"] })
    } else {
        let b = box_of(item);
        json!({ "type": kind, "x": b.x, "y": b.y, "width": b.width, "height": b.height, "id": item.id, "roughness": item.raw["roughness"] })
    };
    let mut d = Path::default();
    for line in crate::cards::sketch::strokes(&e) {
        for (i, p) in line.iter().enumerate() {
            let q = [p.0 as f64, p.1 as f64];
            if i == 0 { d.m(q) } else { d.l(q) }
        }
    }
    d
}

/// Own (BUGS #429): Excalidraw's round corners drawn by hand, for a rectangle or a diamond: its outline with corners of a
/// quarter of its shorter side (32 at most), then two passes, each moved by a slow wobble along it and closing a little
/// past where it began. The same every frame (seeded by its id).
fn rough_round(item: &Item, kind: &str) -> Path {
    let b = box_of(item);
    let (x0, y0, x1, y1) = (b.x, b.y, b.x + b.width, b.y + b.height);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let corners: Vec<P> = if kind == "diamond" { vec![[cx, y0], [x1, cy], [cx, y1], [x0, cy]] } else { vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]] };
    // Own (BUGS #431): the corners the column's radius set (0: sharp, Excalidraw's other edges), else Excalidraw's.
    let r = item.corner_radius.unwrap_or((b.width.min(b.height) * 0.25).min(32.0)).min(b.width.min(b.height) / 2.0);
    let n = corners.len();
    let mut ring: Vec<P> = vec![];
    for i in 0..n {
        let (prev, c, next) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
        let toward = |a: P| {
            let (dx, dy) = (a[0] - c[0], a[1] - c[1]);
            let k = (r / (dx * dx + dy * dy).sqrt().max(1e-9)).min(0.5);
            [c[0] + dx * k, c[1] + dy * k]
        };
        let (a, z) = (toward(prev), toward(next));
        for s in 0..=8 {
            let (t, u) = (s as f64 / 8.0, 1.0 - s as f64 / 8.0);
            ring.push([u * u * a[0] + 2.0 * u * t * c[0] + t * t * z[0], u * u * a[1] + 2.0 * u * t * c[1] + t * t * z[1]]);
        }
    }
    // Long straight sides get points of their own, so the wobble bends them.
    let mut pts: Vec<P> = vec![];
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let steps = ((((z[0] - a[0]).powi(2) + (z[1] - a[1]).powi(2)).sqrt() / 16.0).ceil() as usize).max(1);
        pts.extend((0..steps).map(|s| [a[0] + (z[0] - a[0]) * s as f64 / steps as f64, a[1] + (z[1] - a[1]) * s as f64 / steps as f64]));
    }
    let seed = item.id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01b3));
    let phase = |k: u64| ((seed.rotate_left(k as u32 * 7) % 10_000) as f64 / 10_000.0) * std::f64::consts::TAU;
    let rough = item.raw["roughness"].as_f64().unwrap_or(1.0).clamp(0.0, 3.0);
    let amp = (0.6 + (b.width + b.height) * 0.002).min(1.8) * rough;
    let count = pts.len();
    let mut d = Path::default();
    for pass in 0..2u64 {
        let (p1, p2, start) = (phase(pass * 3 + 1), phase(pass * 3 + 2), (phase(pass * 3 + 3) / std::f64::consts::TAU * count as f64) as usize);
        let extra = count / 20 + 1;
        for j in 0..=count + extra {
            let i = (start + j) % count;
            let t = i as f64 / count as f64 * std::f64::consts::TAU;
            let (prev, next) = (pts[(i + count - 1) % count], pts[(i + 1) % count]);
            let (tx, ty) = (next[0] - prev[0], next[1] - prev[1]);
            let len = (tx * tx + ty * ty).sqrt().max(1e-9);
            let off = amp * (0.6 * (t * 2.0 + p1).sin() + 0.4 * (t * 5.0 + p2).sin());
            let q = [pts[i][0] - ty / len * off, pts[i][1] + tx / len * off];
            if j == 0 { d.m(q) } else { d.l(q) }
        }
    }
    d
}

/// The box of an item in canvas units, around its points (not its line width), before rotation.
pub fn bounds_of(item: &Item) -> Frame {
    let s = item.size();
    Frame { x: item.origin[0], y: item.origin[1], width: s[0], height: s[1] }
}

/// A canvas point turned into the item's own unrotated frame.
pub fn unrotate(item: &Item, p: P) -> P {
    if item.rotation == 0.0 {
        return p;
    }
    let [cx, cy] = centre_of(item);
    let (s, c) = (-item.rotation).sin_cos();
    let (dx, dy) = (p[0] - cx, p[1] - cy);
    [cx + dx * c - dy * s, cy + dx * s + dy * c]
}
pub fn segment_distance(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let t = if len != 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}


/// Whether a closed outline holds `p` (nonzero rule, as svg fills).
pub fn inside(path: &Path, p: P) -> bool {
    let mut winding = 0;
    for sub in &path.subs {
        for w in sub.windows(2) {
            let (a, b) = (w[0], w[1]);
            let cross = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
            if a[1] <= p[1] && b[1] > p[1] && cross > 0.0 {
                winding += 1;
            } else if a[1] > p[1] && b[1] <= p[1] && cross < 0.0 {
                winding -= 1;
            }
        }
    }
    winding != 0
}

/// The patch that moves an item by (dx, dy) canvas units (observed: origin only, exact).
pub fn moved_by(item: &Item, dx: f64, dy: f64) -> Value {
    json!({ "origin": pair([js_round(item.origin[0] + dx), js_round(item.origin[1] + dy)]) })
}

/// The eight resize handles, as observed (data-resize-position): corners and side middles of the box.
pub const HANDLES: [&str; 8] = ["tl", "tc", "tr", "ml", "mr", "bl", "bc", "br"];

/// The patch of a resize by the pointer moved (dx, dy) canvas units from where `handle` was pressed. Observed: the
/// bottom-right handle by (60, 40) changed `size` only. A handle on the left or top also moves the origin so the opposite
/// side stays. The move is read in the item's own frame when it is rotated. Size at least 1.
pub fn resized_by(item: &Item, handle: &str, dx: f64, dy: f64) -> Value {
    let (s, c) = (-item.rotation).sin_cos();
    let (lx, ly) = (dx * c - dy * s, dx * s + dy * c);
    let ([mut x, mut y], [mut w, mut h]) = (item.origin, item.size());
    let (v, side) = (handle.as_bytes()[0], handle.as_bytes()[1]);
    if side == b'r' {
        w += lx;
    }
    if side == b'l' {
        x += lx;
        w -= lx;
    }
    if v == b'b' {
        h += ly;
    }
    if v == b't' {
        y += ly;
        h -= ly;
    }
    if w < 1.0 {
        if side == b'l' {
            x -= 1.0 - w;
        }
        w = 1.0;
    }
    if h < 1.0 {
        if v == b't' {
            y -= 1.0 - h;
        }
        h = 1.0;
    }
    json!({ "origin": pair([js_round(x), js_round(y)]), "size": pair([js_round(w), js_round(h)]) })
}
/// The rotation after the pointer went from `from` to `to` (canvas units) around the box centre, in radians.
/// Observed: a quarter turn clockwise stored 1.5707963267948966.
pub fn rotated_by(item: &Item, from: P, to: P) -> Value {
    let [cx, cy] = centre_of(item);
    json!({ "rotation": item.rotation + (to[1] - cy).atan2(to[0] - cx) - (from[1] - cy).atan2(from[0] - cx) })
}
/// The patch of an end handle of a line or an arrow moved to canvas point `to`. Observed: only `points` changes.
pub fn endpoint_moved_to(item: &Item, end: bool, to: P) -> Value {
    let [sx, sy] = scale_of(item);
    let p = unrotate(item, to);
    let mut next = item.points.clone();
    let i = if end { next.len() - 1 } else { 0 };
    next[i] = [js_round((p[0] - item.origin[0]) / sx), js_round((p[1] - item.origin[1]) / sy)];
    json!({ "points": next.into_iter().map(pair).collect::<Vec<_>>() })
}

/// The drawing menu (observed: Trazer para Frente, Enviar para Trás, Bloquear / Desbloquear, Duplicar, Apagar).
pub const MENU_FRONT: &str = "Trazer para Frente";
pub const MENU_BACK: &str = "Enviar para Trás";
pub const MENU_LOCK: &str = "Bloquear";
pub const MENU_UNLOCK: &str = "Desbloquear";
pub const MENU_DUPLICATE: &str = "Duplicar";
pub const MENU_REMOVE: &str = "Apagar";

fn zs(ws: &Value) -> impl Iterator<Item = f64> + '_ {
    ["nodes", "drawings"].into_iter().flat_map(move |k| ws[k].as_array().into_iter().flatten().map(|n| n["zIndex"].as_f64().unwrap_or(0.0)))
}
/// Front: above every card and drawing; back: under all of them.
pub fn to_front(ws: &Value) -> Value {
    json!({ "zIndex": num(zs(ws).fold(0.0, f64::max) + 1.0) })
}
pub fn to_back(ws: &Value) -> Value {
    json!({ "zIndex": num(zs(ws).fold(0.0, f64::min) - 1.0) })
}
/// Duplicate: a copy 30 px right and down (observed), without id and zIndex.
pub fn duplicate_of(item: &Value) -> Value {
    let mut copy: Map<String, Value> = item.as_object().cloned().unwrap_or_default();
    copy.remove("id");
    copy.remove("zIndex");
    let o = p_of(&item["origin"]).unwrap_or_default();
    copy.insert("origin".into(), pair([o[0] + 30.0, o[1] + 30.0]));
    Value::Object(copy)
}

/// Own (owner report 2026-12-16, BUGS #577): what a change of the store did to the drawings, `before` and `after` it: the
/// items as they were and as they are (one made: none was; one removed: none is). One step of Ctrl+Z. A text box with no
/// text yet is left out: placing one is no step, writing its first text is its making, and leaving it empty removes nothing.
pub fn changed(before: &[Value], after: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let kept = |d: &&Value| !(d["tool"] == "text" && d["textContent"].as_str().unwrap_or_default().trim().is_empty());
    (before.iter().filter(kept).filter(|b| !after.contains(b)).cloned().collect(), after.iter().filter(kept).filter(|a| !before.contains(a)).cloned().collect())
}

/// Own (BUGS #577): how the drawings go from `from` (as the store has them) back to `to`, for Ctrl+Z or Ctrl+Shift+Z: the
/// ids to remove, the items to make again, and the patch of each kept one (the fields that changed, as they were; a binding
/// or a text it did not have is cleared). `originalSize` is fixed at the making (the host refuses it in a patch).
pub fn undo_plan(from: &[Value], to: &[Value]) -> (Vec<Value>, Vec<Value>, Vec<(Value, Value)>) {
    let find = |list: &[Value], d: &Value| list.iter().find(|x| x["id"] == d["id"]).cloned();
    let gone = from.iter().filter(|d| find(to, d).is_none()).map(|d| d["id"].clone()).collect();
    let made = to.iter().filter(|d| find(from, d).is_none()).cloned().collect();
    let patches = to.iter().filter_map(|d| {
        let now = find(from, d)?;
        let mut patch = d.as_object()?.clone();
        patch.retain(|k, v| now.get(k) != Some(v) && k != "id" && k != "originalSize");
        for (key, clear) in [("sourceConnection", Value::Null), ("targetConnection", Value::Null), ("textContent", json!(""))] {
            if now.get(key).is_some() && d.get(key).is_none() {
                patch.insert(key.into(), clear);
            }
        }
        Some((d["id"].clone(), Value::Object(patch)))
    }).collect();
    (gone, made, patches)
}

/// Own (BUGS #577): the ids of items made again under new ids (`renamed`: old, new) in a step of Ctrl+Z.
pub fn rename(items: &mut [Value], renamed: &[(Value, Value)]) {
    for d in items {
        if let Some((_, new)) = renamed.iter().find(|(old, _)| d["id"] == *old) {
            d["id"] = new.clone();
        }
    }
}

/// Own (owner report 2026-12-16, BUGS #577): the patch of a new size of a text: a text box grows by as much (its lines
/// still fit it, as Excalidraw's text); a shape keeps its box.
pub fn font_sized(item: &Item, font: f64) -> Value {
    let mut patch = json!({ "textFontSize": num(font) });
    if item.tool == "text" && item.text_font_size > 0.0 {
        let (k, [w, h]) = (font / item.text_font_size, item.size());
        let size = [js_round((w * k).max(1.0)), js_round((h * k).max(1.0))];
        patch["size"] = pair(size);
        patch["points"] = json!([[0, 0], pair(size)]);
    }
    patch
}

/// Own (BUGS #577): the clipboard text of copied drawings (Ctrl+C), read back by `pasted`.
pub fn clip_of(items: &[Value]) -> String {
    json!({ "orkestri": "drawings", "drawings": items }).to_string()
}

/// Own (BUGS #577): Ctrl+V of a `clip_of` text: the items to make, moved together so their top left is at `at`, without id,
/// zIndex or bindings (ponytail: a pasted arrow is not bound, even to a shape pasted with it).
pub fn pasted(text: &str, at: P) -> Option<Vec<Value>> {
    let clip: Value = serde_json::from_str(text.trim()).ok()?;
    let items = clip["drawings"].as_array().filter(|_| clip["orkestri"] == "drawings")?;
    let origins: Vec<P> = items.iter().filter_map(|i| p_of(&i["origin"])).collect();
    let left = origins.iter().map(|o| o[0]).fold(f64::INFINITY, f64::min);
    let top = origins.iter().map(|o| o[1]).fold(f64::INFINITY, f64::min);
    let out: Vec<Value> = items.iter().filter_map(|i| {
        let o = p_of(&i["origin"])?;
        let mut copy = i.as_object()?.clone();
        for key in ["id", "zIndex", "sourceConnection", "targetConnection"] {
            copy.remove(key);
        }
        copy.insert("origin".into(), pair([js_round(o[0] - left + at[0]), js_round(o[1] - top + at[1])]));
        Some(Value::Object(copy))
    }).collect();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pts: &[[f64; 2]]) -> Vec<P> {
        pts.to_vec()
    }
    fn state(tool: &'static str) -> DrawState {
        DrawState { tool, color: "#FF3B30".into(), line_width: 3.0, ..Default::default() }
    }
    fn item(v: Value) -> Item {
        Item::of(&v)
    }
    fn base(extra: Value) -> Item {
        item(patched(&json!({ "color": "#FF3B30", "lineWidth": 3, "opacity": 1, "rotation": 0, "strokePattern": "solid" }), &extra))
    }
    fn zig() -> Value {
        json!({ "color": "#FF3B30", "lineWidth": 3, "opacity": 1, "rotation": 0, "strokePattern": "solid", "tool": "pen", "origin": [9640, 9735], "size": [200, 50], "originalSize": [200, 50], "points": [[0, 25], [100, 0], [200, 50]] })
    }

    #[test]
    fn the_pill_opens_on_the_rectangle_red_3_pt_and_the_tools_are_the_seven_observed() {
        let d = DrawState::default();
        assert_eq!((d.tool, d.shape, d.color.as_str(), d.line_width, d.stroke_pattern, d.fill_style, d.corner_radius), ("rectangle", "rectangle", "#FF3B30", 3.0, "solid", "noFill", 6.0));
        assert_eq!(TOOLS.map(|t| t.1), ["Selecionar", "Mão (mover a vista)", "Retângulo", "Losango", "Elipse", "Seta", "Linha", "Desenhar", "Texto", "Borracha", "Pincel", "Desenho Inteligente", "Marca-texto"]);
        assert_eq!(TOOLS.iter().find(|t| t.0 == "smart").unwrap().2, "pen");
        assert_eq!(COLORS.len(), 12);
    }

    #[test]
    fn a_pen_stroke_is_stored_as_the_current_app_stores_it() {
        let i = item_from_stroke(&state("pen"), &at(&[[9570.0, 9650.0], [9576.6, 9646.7], [9576.6, 9646.7], [9610.0, 9630.0], [9770.0, 9650.0]]));
        assert_eq!(i.unwrap().to_string(), json!({ "tool": "pen", "color": "#FF3B30", "lineWidth": 3, "opacity": 1, "origin": [9570, 9630], "size": [200, 20], "originalSize": [200, 20],
            "points": [[0, 20], [7, 17], [7, 17], [40, 0], [200, 20]], "rotation": 0, "strokePattern": "solid", "textFontSize": 20, "isLocked": false }).to_string());
    }

    #[test]
    fn arrow_line_and_rectangle_keep_the_first_and_last_point_and_only_the_rectangle_has_a_fill_style() {
        let arrow = item_from_stroke(&state("arrow"), &at(&[[9570.0, 9905.0], [9600.0, 9890.0], [9770.0, 9905.0]])).unwrap();
        assert_eq!([&arrow["origin"], &arrow["size"], &arrow["points"], &arrow["fillStyle"]], [&json!([9570, 9905]), &json!([200, 1]), &json!([[0, 0], [200, 0]]), &Value::Null]);
        let rect = item_from_stroke(&state("rectangle"), &at(&[[10240.0, 9640.0], [10300.0, 9700.0], [10420.0, 9680.0]])).unwrap();
        assert_eq!([&rect["origin"], &rect["size"], &rect["points"], &rect["fillStyle"]], [&json!([10240, 9640]), &json!([180, 40]), &json!([[0, 0], [180, 40]]), &json!("noFill")]);
        assert_eq!(item_from_stroke(&state("smart"), &at(&[[0.0, 0.0], [5.0, 5.0]])).unwrap()["tool"], "pen");
    }

    #[test]
    fn a_press_without_movement_stores_nothing() {
        assert!(item_from_stroke(&state("pen"), &at(&[[5.0, 5.0], [5.2, 4.9]])).is_none());
        assert!(item_from_stroke(&state("line"), &at(&[[5.0, 5.0]])).is_none());
    }

    #[test]
    fn shapes_match_the_observed_paths() {
        let pen = &shapes_of(&base(json!({ "tool": "pen", "origin": [9570, 9630], "points": [[0, 20], [7, 17]] })))[0];
        assert_eq!(pen.path.d, "M 9570 9650 L 9577 9647");
        assert!(pen.fill.is_none() && pen.stroke.as_deref() == Some("#FF3B30") && pen.stroke_opacity == Some(1.0) && pen.stroke_width == Some(3.0) && pen.cap_round && pen.join_round);
        let hl = &shapes_of(&base(json!({ "tool": "highlighter", "origin": [0, 0], "points": [[0, 0], [1, 1]] })))[0];
        assert_eq!((hl.stroke_opacity, hl.stroke_width), (Some(0.3), Some(12.0)));
        let line = &shapes_of(&base(json!({ "tool": "line", "origin": [9570, 10075], "points": [[0, 0], [200, 0]] })))[0];
        assert_eq!(line.path.d, "M 9570 10075 L 9770 10075");
        assert!(!line.join_round);
        let arrow = &shapes_of(&base(json!({ "tool": "arrow", "origin": [9570, 9905], "points": [[0, 0], [200, 0]] })))[0];
        let n: Vec<f64> = arrow.path.d.split([' ', 'M', 'L']).filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect();
        assert_eq!(n[..4], [9570.0, 9905.0, 9770.0, 9905.0]);
        assert!((n[4] - 9757.0096).abs() < 0.001 && (n[5] - 9912.5).abs() < 0.001 && (n[9] - 9897.5).abs() < 0.001, "{}", arrow.path.d);
        let rect = &shapes_of(&base(json!({ "tool": "rectangle", "origin": [10240, 9640], "points": [[0, 0], [180, 40]], "fillStyle": "noFill" })))[0];
        assert_eq!(rect.path.d, "M 10246 9640 L 10414 9640 Q 10420 9640 10420 9646 L 10420 9674 Q 10420 9680 10414 9680 L 10246 9680 Q 10240 9680 10240 9674 L 10240 9646 Q 10240 9640 10246 9640 Z");
        assert!(rect.cap_round && rect.join_round);
        let brush = &shapes_of(&base(json!({ "tool": "brush", "origin": [0, 0], "points": [[0, 0], [10, 0]] })))[0];
        assert!(brush.fill.as_deref() == Some("#FF3B30") && brush.stroke.is_none());
        assert!(brush.path.d.starts_with("M ") && brush.path.d.ends_with(" Z"));
    }


    #[test]
    fn width_steps_clamp_and_a_move_rounds_to_whole_units() {
        assert_eq!([step_width(3.0, 1.0), step_width(1.0, -1.0), step_width(24.0, 1.0), step_width(2.0, -1.0)], [4.0, 1.0, 25.0, 1.0]);
        assert_eq!(moved_by(&item(json!({ "origin": [9570, 9630] })), 37.4, 22.6), json!({ "origin": [9607, 9653] }));
    }

    #[test]
    fn pattern_fill_and_radius_from_the_pill_are_stored_the_radius_only_once_it_is_not_6() {
        let line = item_from_stroke(&DrawState { tool: "line", stroke_pattern: "dashed", ..Default::default() }, &at(&[[0.0, 0.0], [100.0, 0.0]])).unwrap();
        assert_eq!((&line["strokePattern"], line.get("fillStyle"), line.get("cornerRadius")), (&json!("dashed"), None, None));
        let plain = item_from_stroke(&DrawState::default(), &at(&[[0.0, 0.0], [160.0, 50.0]])).unwrap();
        assert_eq!((&plain["fillStyle"], plain.get("cornerRadius")), (&json!("noFill"), None));
        let rect = item_from_stroke(&DrawState { fill_style: "tint", corner_radius: step_radius(6.0, -1.0), ..Default::default() }, &at(&[[0.0, 0.0], [160.0, 50.0]])).unwrap();
        assert_eq!((&rect["fillStyle"], &rect["cornerRadius"]), (&json!("tint"), &json!(5)));
    }

    #[test]
    fn dash_arrays_at_3_pt_are_the_observed_ones_and_tint_and_solid_fills_add_a_filled_copy() {
        let line = |p: &str| shapes_of(&base(json!({ "tool": "line", "strokePattern": p, "origin": [9570, 9742], "size": [160, 1], "originalSize": [160, 1], "points": [[0, 0], [160, 0]] })))[0].dash.clone();
        assert_eq!([line("solid"), line("dashed"), line("dotted")], [None, Some("14 8".into()), Some("2 6".into())]);
        let rect = |fill: &str| shapes_of(&base(json!({ "tool": "rectangle", "fillStyle": fill, "origin": [0, 0], "size": [160, 50], "originalSize": [160, 50], "points": [[0, 0], [160, 50]] })));
        let tint = rect("tint");
        assert_eq!(tint.iter().map(|s| (s.fill.clone(), s.fill_opacity, s.stroke.clone())).collect::<Vec<_>>(),
            [(Some("#FF3B30".into()), Some(0.15), None), (None, None, Some("#FF3B30".into()))]);
        assert_eq!(rect("solidOpaque")[0].fill_opacity, Some(1.0));
        assert_eq!((rect("noFill").len(), rect("hachure").len()), (1, 2));
        let r0 = &shapes_of(&base(json!({ "tool": "rectangle", "fillStyle": "noFill", "cornerRadius": 0, "origin": [0, 0], "size": [10, 10], "originalSize": [10, 10], "points": [[0, 0], [10, 10]] })))[0];
        assert!(r0.path.d.starts_with("M 0 0 L 10 0 Q 10 0 10 0"), "{}", r0.path.d);
    }

    #[test]
    fn a_resized_item_draws_its_points_scaled_and_a_rotated_one_turns_about_its_centre() {
        assert_eq!(shapes_of(&item(patched(&zig(), &json!({ "size": [260, 100] }))))[0].path.d, "M 9640 9785 L 9770 9735 L 9900 9835");
        assert_eq!(transform_of(&item(zig())), None);
        assert_eq!(transform_of(&item(patched(&zig(), &json!({ "rotation": PI / 2.0 })))).as_deref(), Some("rotate(90 9740 9760)"));
    }

    #[test]
    fn resize_rotation_and_end_handles_produce_the_observed_patches() {
        let z = item(zig());
        assert_eq!(resized_by(&z, "br", 60.0, 40.0), json!({ "origin": [9640, 9735], "size": [260, 90] }));
        assert_eq!(resized_by(&z, "tl", 20.0, 10.0), json!({ "origin": [9660, 9745], "size": [180, 40] }));
        assert_eq!(resized_by(&z, "ml", 500.0, 0.0), json!({ "origin": [9839, 9735], "size": [1, 50] }));
        assert_eq!(resized_by(&z, "tc", 7.0, 0.0), json!({ "origin": [9640, 9735], "size": [200, 50] }));
        let quarter = rotated_by(&z, [9740.0, 9700.0], [9800.0, 9760.0]);
        assert!((quarter["rotation"].as_f64().unwrap() - PI / 2.0).abs() < 1e-9);
        let line = base(json!({ "tool": "line", "origin": [9960, 10020], "size": [200, 50], "originalSize": [200, 50], "points": [[0, 0], [200, 50]] }));
        assert_eq!(endpoint_moved_to(&line, true, [10200.0, 10010.0]), json!({ "points": [[0, 0], [240, -10]] }));
        assert_eq!(moved_by(&item(json!({ "origin": [9990, 9675] })), 10.0, 50.0), json!({ "origin": [10000, 9725] }));
    }


    // Own (owner report 2026-12-16, BUGS #577): a move is one step of Ctrl+Z (patched back), a made drawing is removed and
    // made again, a text box counts once it has text; a copy pastes at the pointer without id, zIndex or bindings.
    #[test]
    fn a_change_of_the_drawings_is_a_step_of_ctrl_z_and_a_copy_pastes_at_the_pointer() {
        let a = json!({ "id": "a", "tool": "pen", "origin": [10, 20], "originalSize": [5, 5], "zIndex": 3 });
        let moved = json!({ "id": "a", "tool": "pen", "origin": [40, 50], "originalSize": [5, 5], "zIndex": 3 });
        let b = json!({ "id": "b", "tool": "arrow", "origin": [100, 0], "targetConnection": { "drawingId": "a", "edge": "left" } });
        let (was, now) = changed(&[a.clone(), b.clone()], &[moved.clone(), b.clone()]);
        assert_eq!((&was, &now), (&vec![a.clone()], &vec![moved.clone()]));
        assert_eq!(undo_plan(&now, &was), (vec![], vec![], vec![(json!("a"), json!({ "origin": [10, 20] }))]));
        let (was, now) = changed(&[], &[b.clone()]);
        assert_eq!(undo_plan(&now, &was).0, vec![json!("b")], "Ctrl+Z removes what was made");
        assert_eq!(undo_plan(&was, &now).1, vec![b.clone()], "Ctrl+Shift+Z makes it again");
        let (empty, written) = (json!({ "id": "t", "tool": "text", "textContent": "" }), json!({ "id": "t", "tool": "text", "textContent": "Olá" }));
        assert_eq!(changed(&[], &[empty.clone()]), (vec![], vec![]));
        assert_eq!(changed(&[empty], &[written.clone()]), (vec![], vec![written]));
        let mut again = vec![a.clone()];
        rename(&mut again, &[(json!("a"), json!("z"))]);
        assert_eq!(again[0]["id"], "z");
        let copies = pasted(&clip_of(&[a, b]), [500.0, 600.0]).unwrap();
        assert_eq!(copies, vec![json!({ "tool": "pen", "origin": [500, 620], "originalSize": [5, 5] }), json!({ "tool": "arrow", "origin": [590, 600] })]);
        assert!(pasted("Olá", [0.0, 0.0]).is_none() && pasted(r#"{"drawings":[]}"#, [0.0, 0.0]).is_none());
    }

    // Own (owner report 2026-12-16, BUGS #577): a bigger text grows its text box; a shape keeps its box.
    #[test]
    fn a_bigger_text_grows_its_box() {
        let text = Item::of(&json!({ "id": "t", "tool": "text", "origin": [0, 0], "size": [240, 40], "points": [[0, 0], [240, 40]], "textFontSize": 20 }));
        assert_eq!(font_sized(&text, 30.0), json!({ "textFontSize": 30, "size": [360, 60], "points": [[0, 0], [360, 60]] }));
        let shape = Item::of(&json!({ "id": "r", "tool": "rectangle", "origin": [0, 0], "size": [240, 40], "points": [[0, 0], [240, 40]], "textFontSize": 20 }));
        assert_eq!(font_sized(&shape, 30.0), json!({ "textFontSize": 30 }));
    }

    #[test]
    fn the_drawing_menu_front_above_all_back_under_all_a_duplicate_30_px_right_and_down() {
        let ws = json!({ "nodes": [{ "zIndex": 4 }], "drawings": [{ "zIndex": 20 }, { "zIndex": 22 }] });
        assert_eq!([to_front(&ws), to_back(&ws)], [json!({ "zIndex": 23 }), json!({ "zIndex": -1 })]);
        let copy = duplicate_of(&patched(&zig(), &json!({ "id": "a", "zIndex": 23, "origin": [10390, 9820] })));
        assert_eq!((&copy["origin"], copy.get("id"), copy.get("zIndex")), (&json!([10420, 9850]), None, None));
    }

    #[test]
    fn the_brush_outline_is_a_closed_curve_through_midpoints_3_35_wide_at_the_start_and_2_40_after_it() {
        assert!((brush_width(3.0, 0) - 3.351).abs() < 0.001 && (brush_width(3.0, 4) - 2.4 - 0.95 * 0.727f64.powi(4)).abs() < 0.01 && (brush_width(3.0, 40) - 2.4).abs() < 0.001);
        let points: Vec<Value> = (0..41).map(|i| json!([i as f64 * 7.5, 0])).collect();
        let brush = &shapes_of(&base(json!({ "tool": "brush", "origin": [0, 100], "size": [300, 1], "originalSize": [300, 1], "points": points })))[0];
        assert!(brush.path.d.starts_with("M ") && brush.path.d.ends_with(" Z") && brush.path.d.matches('Q').count() > 40);
        let nums: Vec<f64> = brush.path.d.split(' ').filter_map(|s| s.parse().ok()).collect();
        let ys: Vec<f64> = nums.iter().skip(1).step_by(2).copied().collect();
        let spread = ys.iter().copied().fold(f64::MIN, f64::max) - ys.iter().copied().fold(f64::MAX, f64::min);
        assert!((spread - 3.351).abs() < 0.01, "widest at the start: {spread}");
    }

    #[test]
    fn the_rectangle_tool_stores_the_chosen_shape_with_fill_and_radius_other_tools_never_carry_them() {
        let star = item_from_stroke(&DrawState { shape: "star", fill_style: "tint", ..Default::default() }, &at(&[[0.0, 0.0], [160.0, 100.0]])).unwrap();
        assert_eq!((&star["tool"], &star["fillStyle"], &star["points"]), (&json!("star"), &json!("tint"), &json!([[0, 0], [160, 100]])));
        assert!(item_from_stroke(&DrawState { tool: "pen", fill_style: "tint", ..Default::default() }, &at(&[[0.0, 0.0], [10.0, 10.0]])).unwrap().get("fillStyle").is_none());
    }

    // BUGS #428 (owner, 2026-11-30): Excalidraw's tools in the pencil. Its shapes and lines are drawn by hand (two
    // wobbly passes, the same each time), the pen's strokes and older drawings as they were; a text box draws no line
    // and is hit inside; the eraser stores nothing.
    #[test]
    fn excalidraws_tools_draw_by_hand_and_the_eraser_stores_nothing() {
        let at = |pts: &[P]| pts.to_vec();
        let drawn = |tool: &'static str| item_from_stroke(&DrawState { tool, ..Default::default() }, &at(&[[0.0, 0.0], [120.0, 80.0]])).unwrap();
        for tool in ["diamond", "ellipse", "rectangle", "line", "arrow"] {
            let item = Item::of(&json!({ "id": "a", "zIndex": 1 }).as_object().unwrap().clone().into_iter().chain(drawn(tool).as_object().unwrap().clone()).collect::<Map<String, Value>>().into());
            assert_eq!((item.tool.as_str(), &item.raw["roughness"]), (tool, &json!(1)));
            let outline = shapes_of(&item).into_iter().rev().find(|s| s.stroke.is_some()).unwrap();
            assert!(outline.path.subs.len() >= 2, "{tool}: two passes");
            assert_eq!(outline.path.d, shapes_of(&item).into_iter().rev().find(|s| s.stroke.is_some()).unwrap().path.d, "{tool}: the same every frame");
        }
        let smooth = Item::of(&json!({ "id": "b", "tool": "rectangle", "origin": [0, 0], "size": [120, 80], "points": [[0, 0], [120, 80]] }));
        assert_eq!(shapes_of(&smooth).last().unwrap().path.subs.len(), 1, "a drawing without roughness stays smooth");
        let text = Item::of(&drawn("text"));
        assert_eq!((text.tool.as_str(), text.text_content.as_deref()), ("text", Some("")));
        assert!(shapes_of(&text).iter().all(|s| s.stroke.is_none() && s.fill.is_none()), "a text box draws no line");
        assert!(item_from_stroke(&DrawState { tool: "eraser", ..Default::default() }, &at(&[[0.0, 0.0], [50.0, 50.0]])).is_none());
    }

    #[test]
    fn smart_drawing_stores_the_shape_a_stroke_clearly_is_and_the_free_stroke_otherwise() {
        let s = DrawState { tool: "smart", color: "#007AFF".into(), line_width: 5.0, ..Default::default() };
        let by = |name: &str| super::super::recognise::tests::fixture(name);
        let b = item_from_stroke(&s, &by("rough-rectangle")).unwrap();
        assert_eq!(b.to_string(), json!({ "tool": "rectangle", "color": "#007AFF", "lineWidth": 5, "opacity": 1, "origin": [330, 139], "size": [190, 132], "originalSize": [190, 132],
            "points": [[0, 0], [190, 132]], "rotation": 0, "strokePattern": "solid", "textFontSize": 20, "isLocked": false, "roughness": 1, "fillStyle": "noFill" }).to_string());
        let arrow = item_from_stroke(&s, &by("arrow")).unwrap();
        assert_eq!((&arrow["tool"], &arrow["origin"], &arrow["points"]), (&json!("arrow"), &json!([620, 341]), &json!([[0, 78], [199, 0]])), "from where it began to its tip");
        assert_eq!(item_from_stroke(&s, &by("triangle")).unwrap()["tool"], "triangle");
        assert_eq!(item_from_stroke(&s, &by("rough-circle")).unwrap()["tool"], "ellipse");
        let scribble = item_from_stroke(&s, &by("scribble")).unwrap();
        assert_eq!((&scribble["tool"], scribble["points"].as_array().unwrap().len()), (&json!("pen"), 31), "a scribble keeps every point");
        assert_eq!(item_from_stroke(&DrawState { tool: "pen", ..s }, &by("rough-rectangle")).unwrap()["tool"], "pen");
    }

    #[test]
    fn a_closed_outline_holds_its_inside_only() {
        let (outline, _) = shape_outline("ellipse", &Frame { x: 0.0, y: 0.0, width: 100.0, height: 50.0 }, 6.0).unwrap();
        assert!(inside(&outline, [50.0, 25.0]) && !inside(&outline, [2.0, 2.0]) && !inside(&outline, [150.0, 25.0]));
    }
}
