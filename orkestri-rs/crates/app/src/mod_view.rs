//! Own (owner request 2026-12-16, BUGS #579): the view library of the agents' panels (`orkestri mod`): "uma biblioteca
//! de visual e animação, bem css, pra conseguir fazer bastante coisa", drawn natively (no web engine: "isso come RAM").
//! A panel's `view` is a tree of nodes: containers (`col`, `row`, `box`) laid out as a CSS flex box, and leaves (`text`,
//! `icon`, `bar`, `ring`, `spark`, `spinner`, `dot`, `space`). Each node's style uses CSS's names (`gap`, `padding`,
//! `align`, `justify`, `wrap`, `grow`, `width`, `height`, `background`, `gradient`, `border`, `radius`, `shadow`,
//! `glow`, `opacity`, `color`, `font-size`, `font-weight`, `font`, `text-align`), in `style` or on the node itself, and
//! `anim` names an animation (pulse, blink, bounce, float, shake, fade-in, slide-up, slide-left, shimmer, glow, spin).
//! The first panels (`title`, `tiles`, `progress`, `text`, `items`, BUGS #566) are read as such a tree (`legacy`).
//! The full reference is crates/core/src/mod_reference.md, which `orkestri mod help` prints.
use crate::draw::{self, mono, sans};
use crate::glyph::{self, Glyphs};
use crate::theme::Theme;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, Vec2};
use serde_json::{Value, json};
use std::f32::consts::TAU;


struct Cx<'a> {
    ui: &'a egui::Ui,
    glyphs: &'a mut Glyphs,
    t: Theme,
    z: f32,
    now: f64,
    born: f64,
    key: Id,
    moving: bool,
}

/// Paints `panel` filling `rect` at scale `z` (1 in a card at 100 %, small in a thumbnail). `key` names the panel's
/// place (its terminal, a thumbnail): entry animations start when its content first shows there, bars glide between
/// values kept under it.
pub fn paint(ui: &egui::Ui, glyphs: &mut Glyphs, t: Theme, rect: Rect, z: f32, panel: &Value, key: Id) {
    let painter = ui.painter_at(rect.intersect(ui.clip_rect()));
    let view = view_of(panel);
    let now = ui.input(|i| i.time);
    let born_id = key.with(("born", ork_core::hex(&<sha2::Sha256 as sha2::Digest>::digest(view.to_string()))));
    let born = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(born_id, || now));
    // Its own Ui on the same layer, clipped to the panel (a `&Ui` cannot make a child).
    let mut child = egui::Ui::new(ui.ctx().clone(), key.with("ui"), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(rect));
    child.set_clip_rect(painter.clip_rect());
    let mut cx = Cx { ui: &child, glyphs, t, z, now, born, key, moving: false };
    let background = color(&cx, &panel["background"]).unwrap_or(t.bg);
    child.painter().rect_filled(rect, 0.0, background);
    // The root fills the panel, its padding 16 unless it says otherwise.
    let mut root = view;
    if style(&root, "padding").is_null() {
        root["padding"] = json!(16);
    }
    let size = measure(&mut cx, &root, rect.width(), false);
    let height = len(&cx, style(&root, "height"), rect.height()).unwrap_or(size.y).max(rect.height());
    draw(&mut cx, &root, Rect::from_min_size(rect.min, Vec2::new(rect.width(), height)), "r", 1.0);
    if cx.moving {
        ui.ctx().request_repaint();
    }
}

fn view_of(panel: &Value) -> Value {
    if panel["view"].is_object() { panel["view"].clone() } else { legacy(panel) }
}

/// Own (owner request 2026-12-28, BUGS #665): `panel` for the phone, whose page draws the same nodes in CSS (wire.html
/// `modNode`): its view, its background, and the glyphs it names as SVGs (only the app's own: the page puts them in as
/// they are).
pub fn for_phone(panel: &Value) -> Value {
    fn glyphs(n: &Value, into: &mut serde_json::Map<String, Value>) {
        if let Some(name) = n["icon"].as_str() && let Some(svg) = glyph::svg_of(name, 2.0, "currentColor") {
            into.insert(name.to_owned(), json!(svg));
        }
        children(n).iter().for_each(|k| glyphs(k, into));
    }
    let view = view_of(panel);
    let mut icons = serde_json::Map::new();
    glyphs(&view, &mut icons);
    json!({ "view": view, "background": panel["background"], "icons": icons })
}

/// The panels of BUGS #566 as a view: the title, the tiles (a state each), the progress bar, the text in a box, the list.
pub fn legacy(panel: &Value) -> Value {
    let tone = |s: &Value| match s.as_str().unwrap_or_default() { "pass" | "fail" | "warn" | "run" => s.as_str().unwrap().to_owned(), _ => "muted".into() };
    let words = |v: &Value| v.as_str().map(str::to_owned).unwrap_or_else(|| if v.is_null() { String::new() } else { v.to_string() });
    let mut col = vec![];
    if let Some(title) = panel["title"].as_str() {
        col.push(json!({ "text": title, "font-size": 16, "font-weight": 700 }));
    }
    let tiles: Vec<Value> = panel["tiles"].as_array().into_iter().flatten().map(|tile| {
        let c = tone(&tile["s"]);
        let mut kids = vec![json!({ "text": words(&tile["t"]), "font-size": 15, "font-weight": 600, "color": c, "text-align": "center" })];
        let detail = words(&tile["v"]);
        if !detail.is_empty() {
            kids.push(json!({ "text": detail, "font-size": 11.5, "color": "muted", "text-align": "center" }));
        }
        json!({ "col": kids, "width": 128, "height": 76, "gap": 4, "padding": 8, "justify": "center", "align": "stretch", "radius": 12,
            "background": format!("{c}/10"), "border": 1.5, "border-color": c })
    }).collect();
    if !tiles.is_empty() {
        col.push(json!({ "row": tiles, "gap": 10, "wrap": true, "align": "start" }));
    }
    if let Some(share) = panel["progress"].as_f64() {
        col.push(json!({ "bar": share }));
    }
    let text = words(&panel["text"]);
    if !text.is_empty() {
        col.push(json!({ "box": [{ "text": text, "font-size": 15, "color": "muted" }], "padding": 14, "radius": 12, "border": 1.5, "border-color": "border" }));
    }
    for item in panel["items"].as_array().into_iter().flatten() {
        col.push(json!({ "row": [{ "dot": tone(&item["s"]), "size": 8 }, { "text": words(&item["t"]), "font-size": 13 }], "gap": 10 }));
    }
    json!({ "col": col, "gap": 12, "align": "stretch" })
}

const KINDS: [&str; 11] = ["col", "row", "box", "text", "icon", "bar", "ring", "spark", "spinner", "dot", "space"];

fn kind(n: &Value) -> &'static str {
    KINDS.iter().copied().find(|k| !n[*k].is_null()).unwrap_or("space")
}

/// A style property: in `style`, else on the node itself.
fn style<'a>(n: &'a Value, name: &str) -> &'a Value {
    let s = &n["style"][name];
    if s.is_null() { &n[name] } else { s }
}

fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32).or_else(|| v.as_str()?.trim().trim_end_matches("px").parse().ok())
}

/// A length: a number (css px, scaled), "50%" of `base`.
fn len(cx: &Cx, v: &Value, base: f32) -> Option<f32> {
    if let Some(p) = v.as_str().and_then(|s| s.trim().strip_suffix('%')) {
        return p.trim().parse::<f32>().ok().map(|p| base * p / 100.0);
    }
    num(v).map(|n| n * cx.z)
}

/// `padding`: a number, [vertical, horizontal] or [top, right, bottom, left]. Answers (left, top, right, bottom).
fn padding(cx: &Cx, n: &Value) -> [f32; 4] {
    let v = style(n, "padding");
    let p: Vec<f32> = match v.as_array() { Some(a) => a.iter().filter_map(num).collect(), None => num(v).into_iter().collect() };
    let p: Vec<f32> = p.iter().map(|x| x * cx.z).collect();
    match p.as_slice() {
        [a] => [*a; 4],
        [v, h] => [*h, *v, *h, *v],
        [t, r, b, l] => [*l, *t, *r, *b],
        _ => [0.0; 4],
    }
}

/// A colour: a theme name (fg, muted, subtle, accent, pass/success, fail/danger, warn/warning, run/info, idle, bg,
/// card, border, white, black, transparent), a CSS colour (#rgb, #rrggbb, #rrggbbaa, basic names), with `/N` for N %
/// of it ("pass/10").
fn color(cx: &Cx, v: &Value) -> Option<Color32> {
    let text = v.as_str()?.trim();
    let (name, share) = match text.rsplit_once('/') {
        Some((n, p)) if p.trim().parse::<f32>().is_ok() => (n.trim(), p.trim().parse::<f32>().ok().map(|p| p / 100.0)),
        _ => (text, None),
    };
    let t = &cx.t;
    let c = match name.to_ascii_lowercase().as_str() {
        "fg" | "text" => t.fg,
        "muted" | "idle" => t.fg_muted,
        "subtle" => t.fg_subtle,
        "accent" => t.accent,
        "pass" | "success" => t.success,
        "fail" | "danger" | "error" => t.destructive,
        "warn" | "warning" => t.warning,
        "run" | "info" => Color32::from_rgb(0x3b, 0x82, 0xf6),
        "bg" => t.bg,
        "card" => t.bg_elevated,
        "border" => t.border,
        "transparent" => Color32::TRANSPARENT,
        other => draw::css_color(other)?,
    };
    Some(share.map_or(c, |s| c.gamma_multiply(s.clamp(0.0, 1.0))))
}

fn font(cx: &Cx, n: &Value, size: f32) -> draw::Font {
    let size = num(style(n, "font-size")).unwrap_or(size) * cx.z;
    if style(n, "font") == "mono" {
        return mono(size);
    }
    let weight = match style(n, "font-weight") { Value::String(s) if s == "bold" => 700.0, v => num(v).unwrap_or(400.0) };
    sans(size, (weight / 100.0).round().clamp(1.0, 9.0) * 100.0)
}

fn galley(cx: &Cx, n: &Value, width: f32) -> std::sync::Arc<egui::Galley> {
    let f = font(cx, n, 13.0);
    let text = n["text"].as_str().map(str::to_owned).unwrap_or_else(|| n["text"].to_string());
    let mut job = egui::text::LayoutJob::single_section(text, egui::TextFormat {
        font_id: egui::FontId::new(f.size, f.family()), color: Color32::PLACEHOLDER, line_height: Some(f.size * 1.4), ..Default::default()
    });
    job.wrap.max_width = width.max(1.0);
    cx.ui.fonts_mut(|fonts| fonts.layout_job(job))
}

fn children(n: &Value) -> &[Value] {
    let k = kind(n);
    n[k].as_array().map_or(&[][..], Vec::as_slice)
}

/// The size `n` takes: `avail` wide at most; `fit` its own width (a row's child), else the whole of `avail`.
fn measure(cx: &mut Cx, n: &Value, avail: f32, fit: bool) -> Vec2 {
    let w = len(cx, style(n, "width"), avail);
    let h = len(cx, style(n, "height"), 0.0);
    let z = cx.z;
    let own = match kind(n) {
        "col" | "row" | "box" => {
            let [l, t, r, b] = padding(cx, n);
            let inner = w.unwrap_or(avail) - l - r;
            let (_, content) = lay(cx, n, inner, h.map(|h| h - t - b), fit && w.is_none());
            Vec2::new(content.x + l + r, content.y + t + b)
        }
        "text" => {
            let g = galley(cx, n, w.unwrap_or(avail));
            g.size()
        }
        "icon" | "spinner" => Vec2::splat(num(style(n, "size")).unwrap_or(if kind(n) == "icon" { 18.0 } else { 20.0 }) * z),
        "dot" => Vec2::splat(num(style(n, "size")).unwrap_or(10.0) * z),
        "ring" => Vec2::splat(num(style(n, "size")).unwrap_or(48.0) * z),
        "bar" => Vec2::new(120.0 * z, num(style(n, "size")).unwrap_or(8.0) * z),
        "spark" => Vec2::new(120.0 * z, 32.0 * z),
        _ => Vec2::ZERO,
    };
    let width = w.unwrap_or(if fit || matches!(kind(n), "icon" | "spinner" | "dot" | "ring") { own.x.min(avail) } else { avail });
    Vec2::new(width, h.unwrap_or(own.y))
}

/// Where the children of container `n` go, relative to its content box `inner` wide (and `height` tall when it is
/// set), and the size they take together; `shrink`: the container takes its children's width (in a row), so a column's
/// children are measured at their own width.
fn lay(cx: &mut Cx, n: &Value, inner: f32, height: Option<f32>, shrink: bool) -> (Vec<Rect>, Vec2) {
    let kids = children(n);
    let row = kind(n) == "row" || style(n, "direction") == "row";
    let gap = num(style(n, "gap")).unwrap_or(if kind(n) == "box" { 0.0 } else { 8.0 }) * cx.z;
    let align = style(n, "align").as_str().unwrap_or(if row { "center" } else { "stretch" }).to_owned();
    let justify = style(n, "justify").as_str().unwrap_or("start").to_owned();
    let grow = |k: &Value| num(style(k, "grow")).unwrap_or(0.0).max(0.0);
    let spread = |extra: f32, count: usize| -> (f32, f32) {
        let extra = extra.max(0.0);
        match justify.as_str() {
            "center" => (extra / 2.0, 0.0),
            "end" => (extra, 0.0),
            "between" | "space-between" if count > 1 => (0.0, extra / (count - 1) as f32),
            "around" | "space-around" if count > 0 => (extra / count as f32 / 2.0, extra / count as f32),
            "evenly" | "space-evenly" if count > 0 => (extra / (count + 1) as f32, extra / (count + 1) as f32),
            _ => (0.0, 0.0),
        }
    };
    let mut rects = vec![Rect::NOTHING; kids.len()];
    if !row {
        let fit = shrink || align != "stretch";
        let mut sizes: Vec<Vec2> = kids.iter().map(|k| measure(cx, k, inner, fit)).collect();
        let total = |s: &[Vec2]| s.iter().map(|v| v.y).sum::<f32>() + gap * s.len().saturating_sub(1) as f32;
        let growth: f32 = kids.iter().map(grow).sum();
        if let Some(h) = height && growth > 0.0 {
            let extra = (h - total(&sizes)).max(0.0);
            for (i, k) in kids.iter().enumerate() {
                sizes[i].y += extra * grow(k) / growth;
            }
        }
        let (mut y, between) = if growth > 0.0 { (0.0, 0.0) } else { spread(height.unwrap_or(0.0) - total(&sizes), kids.len()) };
        let mut width: f32 = 0.0;
        for (i, s) in sizes.iter().enumerate() {
            let x = match align.as_str() { "center" => (inner - s.x) / 2.0, "end" => inner - s.x, _ => 0.0 }.max(0.0);
            rects[i] = Rect::from_min_size(Pos2::new(x, y), *s);
            y += s.y + gap + between;
            width = width.max(s.x);
        }
        return (rects, Vec2::new(if shrink { width } else { inner }, total(&sizes).max(height.unwrap_or(0.0))));
    }
    // A row: each child its own width, in lines when it wraps; what is left goes to the growing ones, else by `justify`.
    let wrap = style(n, "wrap") == true;
    let mut sizes: Vec<Vec2> = kids.iter().map(|k| measure(cx, k, inner, true)).collect();
    let mut lines: Vec<Vec<usize>> = vec![vec![]];
    let mut x = 0.0;
    for (i, s) in sizes.iter().enumerate() {
        let line = lines.last_mut().unwrap();
        if wrap && !line.is_empty() && x + gap + s.x > inner {
            lines.push(vec![i]);
            x = s.x;
        } else {
            x += if line.is_empty() { s.x } else { gap + s.x };
            lines.last_mut().unwrap().push(i);
        }
    }
    let (mut y, mut width) = (0.0f32, 0.0f32);
    for line in &lines {
        let used = |s: &[Vec2]| line.iter().map(|&i| s[i].x).sum::<f32>() + gap * line.len().saturating_sub(1) as f32;
        let growth: f32 = line.iter().map(|&i| grow(&kids[i])).sum();
        if growth > 0.0 {
            let extra = (inner - used(&sizes)).max(0.0);
            for &i in line {
                if grow(&kids[i]) > 0.0 {
                    let w = sizes[i].x + extra * grow(&kids[i]) / growth;
                    sizes[i] = Vec2::new(w, measure(cx, &kids[i], w, false).y);
                }
            }
        }
        let tall = line.iter().map(|&i| sizes[i].y).fold(0.0, f32::max);
        let (mut x, between) = if growth > 0.0 { (0.0, 0.0) } else { spread(inner - used(&sizes), line.len()) };
        for &i in line {
            let s = sizes[i];
            let (top, h) = match align.as_str() { "start" => (0.0, s.y), "end" => (tall - s.y, s.y), "stretch" => (0.0, tall), _ => ((tall - s.y) / 2.0, s.y) };
            rects[i] = Rect::from_min_size(Pos2::new(x, y + top), Vec2::new(s.x, h));
            x += s.x + gap + between;
        }
        width = width.max(used(&sizes));
        y += tall + gap;
    }
    let content = Vec2::new(width, (y - gap).max(0.0));
    if let Some(h) = height {
        // Rows in a set height are placed by `justify` down it only when a single line: lines stay at the top.
        if lines.len() == 1 && style(n, "align-content").is_null() {
            let shift = match align.as_str() { "center" => (h - content.y) / 2.0, "end" => h - content.y, _ => 0.0 };
            for r in &mut rects {
                *r = r.translate(Vec2::new(0.0, shift.max(0.0)));
            }
        }
        return (rects, Vec2::new(content.x, h.max(content.y)));
    }
    (rects, content)
}

/// The animation of `n`: its name and phase (0 to 1 in its cycle), and the time since it began (s), when one runs.
fn anim(cx: &mut Cx, n: &Value) -> Option<(String, f32, f32, f32)> {
    let a = style(n, "anim");
    let name = a.as_str().or(a["name"].as_str())?.to_owned();
    let duration = num(&a["duration"]).unwrap_or(match name.as_str() { "fade-in" | "slide-up" | "slide-left" => 450.0, "spin" => 900.0, "shake" => 600.0, _ => 1400.0 }) / 1000.0;
    let delay = num(&a["delay"]).unwrap_or(0.0) / 1000.0;
    let since = (cx.now - cx.born) as f32 - delay;
    let once = matches!(name.as_str(), "fade-in" | "slide-up" | "slide-left");
    if !once || since < duration {
        cx.moving = true;
    }
    let phase = (since.max(0.0) / duration.max(0.05)).fract();
    let done = (since / duration.max(0.05)).clamp(0.0, 1.0);
    Some((name, phase, done, since))
}

fn draw(cx: &mut Cx, n: &Value, rect: Rect, path: &str, alpha: f32) {
    let z = cx.z;
    let mut alpha = alpha * num(style(n, "opacity")).unwrap_or(1.0).clamp(0.0, 1.0);
    let mut rect = rect;
    let mut glow_pulse = 1.0;
    let motion = anim(cx, n);
    if let Some((name, p, done, since)) = &motion {
        let ease = 1.0 - (1.0 - done).powi(3);
        match name.as_str() {
            "pulse" => alpha *= 0.55 + 0.45 * (0.5 + 0.5 * (TAU * p).cos()),
            "blink" => alpha *= if *p < 0.5 { 1.0 } else { 0.2 },
            "bounce" => rect = rect.translate(Vec2::new(0.0, -(std::f32::consts::PI * p).sin().abs() * 6.0 * z)),
            "float" => rect = rect.translate(Vec2::new(0.0, (TAU * p).sin() * 3.0 * z)),
            "shake" => rect = rect.translate(Vec2::new((TAU * p * 4.0).sin() * 3.0 * z, 0.0)),
            "fade-in" => alpha *= if *since < 0.0 { 0.0 } else { ease },
            "slide-up" => {
                alpha *= if *since < 0.0 { 0.0 } else { ease };
                rect = rect.translate(Vec2::new(0.0, (1.0 - ease) * 14.0 * z));
            }
            "slide-left" => {
                alpha *= if *since < 0.0 { 0.0 } else { ease };
                rect = rect.translate(Vec2::new((1.0 - ease) * 18.0 * z, 0.0));
            }
            "glow" => glow_pulse = 0.35 + 0.65 * (0.5 + 0.5 * (TAU * p).cos()),
            _ => {}
        }
    }
    let ui = cx.ui;
    let radius = num(style(n, "radius")).unwrap_or(0.0) * z;
    let paint = |c: Color32| c.gamma_multiply(alpha);
    // The box: glow, shadow, background (a colour or a gradient), border.
    if let Some(c) = color(cx, style(n, "glow")) {
        for i in 1..=6 {
            let e = i as f32 * 2.0 * z;
            draw::rounded(ui, rect.expand(e), radius + e, Color32::TRANSPARENT, Stroke::new(2.0 * z, paint(c).gamma_multiply(glow_pulse * 0.22 * (1.0 - i as f32 / 7.0))));
        }
    }
    if let Some(s) = num(style(n, "shadow")) {
        draw::outer_shadow(ui, rect, radius, s * 0.4 * z, s * z, (90.0 * alpha) as u8);
    }
    let stops: Vec<Color32> = style(n, "gradient").as_array().into_iter().flatten().filter_map(|c| color(cx, c)).map(paint).collect();
    if stops.len() >= 2 {
        let angle = match style(n, "gradient-direction").as_str() { Some("horizontal") | Some("to right") => 0.0, v => v.and_then(|s| s.trim_end_matches("deg").parse::<f32>().ok()).map_or(90.0, |d| d - 90.0) };
        gradient(ui, rect, radius, angle.to_radians(), &stops);
    } else if let Some(c) = color(cx, style(n, "background")) {
        draw::rounded(ui, rect, radius, paint(c), Stroke::NONE);
    }
    if let Some((name, p, _, _)) = &motion && name == "shimmer" {
        let band = rect.width() * 0.35;
        let x = rect.left() - band + (rect.width() + band * 2.0) * p;
        let clip = ui.painter().clip_rect().intersect(rect);
        let painter = ui.painter().with_clip_rect(clip);
        let mut mesh = egui::Mesh::default();
        let white = |a: f32| Color32::from_white_alpha((a * 60.0 * alpha) as u8);
        for (i, (dx, a)) in [(0.0, 0.0), (band / 2.0, 1.0), (band, 0.0)].iter().enumerate() {
            mesh.colored_vertex(Pos2::new(x + dx, rect.top()), white(*a));
            mesh.colored_vertex(Pos2::new(x + dx, rect.bottom()), white(*a));
            if i > 0 {
                let j = (i as u32) * 2;
                mesh.add_triangle(j - 2, j - 1, j);
                mesh.add_triangle(j - 1, j + 1, j);
            }
        }
        painter.add(mesh);
    }
    if let Some(b) = num(style(n, "border")).filter(|b| *b > 0.0) {
        let c = color(cx, style(n, "border-color")).unwrap_or(cx.t.border);
        draw::rounded(ui, rect.shrink(b * z / 2.0), radius, Color32::TRANSPARENT, Stroke::new(b * z, paint(c)));
    }
    let fg = color(cx, style(n, "color"));
    let spin = motion.as_ref().filter(|m| m.0 == "spin").map_or(0.0, |m| m.1 * TAU);
    match kind(n) {
        "col" | "row" | "box" => {
            let [l, t, r, b] = padding(cx, n);
            let inner = Rect::from_min_max(rect.min + Vec2::new(l, t), rect.max - Vec2::new(r, b));
            let height = len(cx, style(n, "height"), 0.0).map(|_| inner.height());
            let (rects, _) = lay(cx, n, inner.width(), height, false);
            for (i, (k, at)) in children(n).iter().zip(rects).enumerate() {
                draw(cx, k, at.translate(inner.min.to_vec2()), &format!("{path}.{i}"), alpha);
            }
        }
        "text" => {
            let g = galley(cx, n, rect.width());
            let x = match style(n, "text-align").as_str() { Some("center") => rect.center().x - g.size().x / 2.0, Some("right") | Some("end") => rect.right() - g.size().x, _ => rect.left() };
            let y = rect.center().y - g.size().y / 2.0;
            ui.painter().galley(Pos2::new(x, y), g, paint(fg.unwrap_or(cx.t.fg)));
        }
        "icon" => {
            let name = n["icon"].as_str().unwrap_or_default();
            if let Some(found) = glyph::known(name) {
                let s = rect.width().min(rect.height());
                let at = rect.center() - Vec2::splat(s / 2.0);
                let stroke = num(style(n, "stroke")).unwrap_or(2.0);
                cx.glyphs.paint(ui, found, at, s, stroke, paint(fg.unwrap_or(cx.t.fg)));
            }
        }
        "dot" => {
            let c = paint(color(cx, &n["dot"]).or(fg).unwrap_or(cx.t.accent));
            let r = rect.width().min(rect.height()) / 2.0;
            ui.painter().circle_filled(rect.center(), r, c);
            if let Some((name, p, _, _)) = &motion && name == "ping" {
                ui.painter().circle_stroke(rect.center(), r * (1.0 + p * 1.6), Stroke::new(1.5 * z, c.gamma_multiply(1.0 - p)));
            }
        }
        "bar" => {
            let target = num(&n["bar"]).unwrap_or(0.0).clamp(0.0, 1.0);
            let value = glide(cx, path, target);
            let r = num(style(n, "radius")).map_or(rect.height() / 2.0, |r| r * z);
            draw::rounded(ui, rect, r, paint(color(cx, style(n, "track")).unwrap_or(cx.t.bg_active)), Stroke::NONE);
            let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * value, rect.height()));
            let stops: Vec<Color32> = style(n, "fill").as_array().into_iter().flatten().filter_map(|c| color(cx, c)).map(paint).collect();
            if stops.len() >= 2 && fill.width() > 1.0 {
                gradient(ui, fill, r, 0.0, &stops);
            } else if fill.width() > 0.5 {
                draw::rounded(ui, fill, r, paint(fg.unwrap_or(cx.t.accent)), Stroke::NONE);
            }
        }
        "ring" | "spinner" => {
            let s = rect.width().min(rect.height());
            let thick = num(style(n, "thickness")).map_or(s * 0.12, |t| t * z);
            let (c, r) = (rect.center(), (s - thick) / 2.0);
            let (start, share) = if kind(n) == "spinner" {
                cx.moving = true;
                ((cx.now as f32 * TAU / 0.9) % TAU, 0.72)
            } else {
                (spin, glide(cx, path, num(&n["ring"]).unwrap_or(0.0).clamp(0.0, 1.0)))
            };
            let track = color(cx, style(n, "track")).unwrap_or(if kind(n) == "spinner" { Color32::TRANSPARENT } else { cx.t.bg_active });
            ui.painter().circle_stroke(c, r, Stroke::new(thick, paint(track)));
            let steps = (64.0 * share).ceil().max(2.0) as usize;
            let points: Vec<Pos2> = (0..=steps).map(|i| {
                let a = start - TAU / 4.0 + TAU * share * i as f32 / steps as f32;
                c + Vec2::new(a.cos(), a.sin()) * r
            }).collect();
            if share > 0.0 {
                ui.painter().add(Shape::line(points, Stroke::new(thick, paint(fg.unwrap_or(cx.t.accent)))));
            }
            if let Some(label) = n["label"].as_str() {
                draw::text(ui, c.x, c.y - s * 0.14, s * 0.28, label, sans(s * 0.22, 700.0), paint(cx.t.fg), Align2::CENTER_TOP, None);
            }
        }
        "spark" => {
            let values: Vec<f32> = n["spark"].as_array().into_iter().flatten().filter_map(num).collect();
            if values.len() >= 2 {
                let (lo, hi) = values.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
                let span = (hi - lo).max(1e-6);
                let points: Vec<Pos2> = values.iter().enumerate().map(|(i, v)| {
                    Pos2::new(rect.left() + rect.width() * i as f32 / (values.len() - 1) as f32, rect.bottom() - rect.height() * (v - lo) / span)
                }).collect();
                let c = paint(fg.unwrap_or(cx.t.accent));
                if style(n, "area") == true {
                    let mut mesh = egui::Mesh::default();
                    for p in &points {
                        mesh.colored_vertex(*p, c.gamma_multiply(0.25));
                        mesh.colored_vertex(Pos2::new(p.x, rect.bottom()), c.gamma_multiply(0.0));
                    }
                    for i in 0..points.len() as u32 - 1 {
                        mesh.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
                        mesh.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
                    }
                    ui.painter().add(mesh);
                }
                ui.painter().add(Shape::line(points, Stroke::new(num(style(n, "thickness")).unwrap_or(2.0) * z, c)));
            }
        }
        _ => {}
    }
}

/// A bar's or ring's shown value, moving toward `target` (a CSS transition of ~0.4 s).
fn glide(cx: &mut Cx, path: &str, target: f32) -> f32 {
    let id = cx.key.with(("glide", path.to_owned()));
    let now = cx.now;
    let (value, at) = cx.ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || (target, now)));
    let step = ((now - at) as f32 / 0.4).clamp(0.0, 1.0);
    let next = value + (target - value) * step.max(0.12);
    let next = if (next - target).abs() < 0.002 { target } else { cx.moving = true; next };
    cx.ui.data_mut(|d| d.insert_temp(id, (next, now)));
    next
}

/// A linear gradient over a rounded box: `stops` spread evenly along the direction `angle` (radians, 0 is to the
/// right, π/2 down).
fn gradient(ui: &egui::Ui, rect: Rect, radius: f32, angle: f32, stops: &[Color32]) {
    let dir = Vec2::new(angle.cos(), angle.sin());
    let outline = draw::rounded_path(rect, radius);
    let along = |p: Pos2| (p - rect.center()).dot(dir);
    let (lo, hi) = outline.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(along(*p)), b.max(along(*p))));
    let at = |p: Pos2| {
        let t = ((along(p) - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) * (stops.len() - 1) as f32;
        let i = (t.floor() as usize).min(stops.len() - 2);
        lerp(stops[i], stops[i + 1], t - i as f32)
    };
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), at(rect.center()));
    for p in &outline {
        mesh.colored_vertex(*p, at(*p));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    ui.painter().add(mesh);
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_panel_reads_as_a_view_with_its_title_tiles_bar_text_and_items() {
        let v = legacy(&json!({ "title": "Review", "tiles": [{ "t": "Lint", "s": "fail", "v": "3" }], "progress": 0.5, "text": "t", "items": [{ "t": "a", "s": "pass" }] }));
        let col = v["col"].as_array().unwrap();
        assert_eq!(col.iter().map(|n| kind(n)).collect::<Vec<_>>(), ["text", "row", "bar", "box", "row"]);
        assert_eq!(col[1]["row"][0]["border-color"], "fail");
        assert_eq!(col[1]["row"][0]["background"], "fail/10");
    }

    const REFERENCE: &str = include_str!("../../core/src/mod_reference.md");

    // BUGS #665: the phone gets the same view, with the app's own glyphs and no other markup; its page knows every kind.
    #[test]
    fn the_phone_gets_the_view_and_its_glyphs() {
        let p = super::for_phone(&json!({ "background": "card", "view": { "col": [{ "row": [{ "icon": "shield-check" }, { "icon": "<img onerror=x>" }] }] } }));
        assert_eq!((p["background"].as_str(), p["icons"].as_object().unwrap().len()), (Some("card"), 1));
        assert!(p["icons"]["shield-check"].as_str().is_some_and(|s| s.starts_with("<svg") && s.contains("currentColor")));
        assert!(super::for_phone(&json!({ "title": "Um", "progress": 0.5 }))["view"]["col"].is_array(), "a first panel reads as a view");
        let page = include_str!("wire.html");
        let known = page.lines().find(|l| l.starts_with("const MOD_KINDS")).unwrap();
        assert!(super::KINDS.iter().all(|k| known.contains(&format!("\"{k}\""))), "{known}");
    }

    #[test]
    fn the_reference_names_every_kind_of_node() {
        for k in KINDS {
            assert!(REFERENCE.contains(&format!("`{k}`")), "{k}");
        }
    }

    /// The reference's example, drawn twice (its entry animations and bars move on): it paints boxes, text, an icon, the
    /// ring's arc and the chart's line inside the panel, and asks for the next frame while something moves.
    #[test]
    fn the_reference_example_paints_inside_its_panel_and_keeps_moving() {
        let example = REFERENCE.split("```json").nth(1).unwrap().split("```").next().unwrap();
        let panel: Value = serde_json::from_str(example).unwrap();
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts());
        let mut glyphs = Glyphs::default();
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(520.0, 360.0));
        for frame in 0..2 {
            let input = egui::RawInput { time: Some(frame as f64 * 0.2), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| paint(ui, &mut glyphs, crate::theme::ORKESTRI, rect, 1.0, &panel, Id::new("t")));
            out.textures_delta.clear();
            let shapes: Vec<_> = out.shapes.iter().map(|s| &s.shape).collect();
            let texts = shapes.iter().filter(|s| matches!(s, Shape::Text(_))).count();
            let lines = shapes.iter().filter(|s| matches!(s, Shape::Path(_))).count();
            assert!(texts >= 7 && lines >= 2, "frame {frame}: {texts} texts, {lines} lines");
            for s in &shapes {
                let b = s.visual_bounding_rect();
                if b.is_positive() {
                    assert!(rect.expand(30.0).contains_rect(b), "{b:?} outside the panel");
                }
            }
            assert!(ctx.has_requested_repaint(), "it keeps moving");
        }
    }
}
