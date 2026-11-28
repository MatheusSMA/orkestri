// Own (owner request 2026-11-24, BUGS #202): OrkestraAI's design card, a small Figma, kind `design` (a module):
// { name, page: { w, h, fill }, elements: [{ id, type: frame|rect|ellipse|text, x, y, w, h, fill, stroke, radius, text,
// size }], figma: { url } }. In the card: a tool row (select, frame, rectangle, ellipse, text), the page drawn at the
// card's zoom, drawing by dragging, a click picks, a drag moves, the picked one's properties (fill, text, size, radius)
// and its layer list, export as SVG or PNG into the workspace folder, a Figma file imported from its link (the
// Figma REST API with a personal token, sealed for this Windows user). A linked agent reads and writes it whole with
// `orkestri card read|write "Design"` (facade.rs LIST_CARDS): the same JSON.
// ponytail: no prototype, components, variables, revisions or collaboration yet (collaboration needs a relay server
// OrkestraAI hosts); Figma import keeps frames, rectangles, ellipses and texts with their fills.
use ork_os::NoWindow;
use super::tools::pick;
use super::Card;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

const HEADER: f32 = 28.0;
const TOOLS: [(&str, &str, &str, &str); 5] = [("select", "mouse-pointer-2", "Selecionar", "Select"), ("frame", "square-dashed", "Frame (F)", "Frame (F)"),
    ("rect", "square", "Retângulo (R)", "Rectangle (R)"), ("ellipse", "circle", "Elipse", "Ellipse"), ("text", "type", "Texto (T)", "Text (T)")];

pub fn create(app: &App) -> ((f64, f64), Value) {
    ((900.0, 620.0), json!({ "name": pick(app, "Design sem título", "Untitled design"), "page": { "w": 1440, "h": 900, "fill": "#ffffff" }, "elements": [] }))
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "design", "patch": fields } })]);
}

fn color(v: &Value, or: Color32) -> Color32 {
    v.as_str().and_then(draw::css_color).unwrap_or(or)
}

/// The design as an SVG (the page, then each element in order).
pub fn svg(f: &Value) -> String {
    let (w, h) = (f["page"]["w"].as_f64().unwrap_or(1440.0), f["page"]["h"].as_f64().unwrap_or(900.0));
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>", esc(f["page"]["fill"].as_str().unwrap_or("#ffffff")));
    for e in f["elements"].as_array().into_iter().flatten() {
        let n = |k: &str| e[k].as_f64().unwrap_or(0.0);
        let fill = esc(e["fill"].as_str().unwrap_or("#d9d9d9"));
        let stroke = e["stroke"].as_str().map_or(String::new(), |s| format!(" stroke=\"{}\" stroke-width=\"1\"", esc(s)));
        out += &match e["type"].as_str().unwrap_or("rect") {
            "ellipse" => format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{fill}\"{stroke}/>", n("x") + n("w") / 2.0, n("y") + n("h") / 2.0, n("w") / 2.0, n("h") / 2.0),
            "text" => format!("<text x=\"{}\" y=\"{}\" font-family=\"Segoe UI, sans-serif\" font-size=\"{}\" fill=\"{fill}\">{}</text>", n("x"), n("y") + e["size"].as_f64().unwrap_or(24.0), e["size"].as_f64().unwrap_or(24.0), esc(e["text"].as_str().unwrap_or(""))),
            _ => format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{fill}\"{stroke}/>", n("x"), n("y"), n("w"), n("h"), n("radius")),
        };
    }
    out + "</svg>"
}

/// A Figma file (its REST JSON) as elements: the first page's frames, rectangles, ellipses and texts, placed from the
/// top left of the first frame, with their solid fills.
pub fn from_figma(doc: &Value) -> (Value, Vec<Value>) {
    let page = &doc["document"]["children"][0];
    let hex = |paint: &Value| -> Option<String> {
        let c = &paint["color"];
        if paint["type"] != "SOLID" || paint["visible"] == false {
            return None;
        }
        Some(format!("#{:02x}{:02x}{:02x}", (c["r"].as_f64()? * 255.0) as u8, (c["g"].as_f64()? * 255.0) as u8, (c["b"].as_f64()? * 255.0) as u8))
    };
    let first = page["children"].as_array().and_then(|c| c.iter().find(|n| n["type"] == "FRAME"));
    let origin = first.map_or((0.0, 0.0), |f| (f["absoluteBoundingBox"]["x"].as_f64().unwrap_or(0.0), f["absoluteBoundingBox"]["y"].as_f64().unwrap_or(0.0)));
    let size = first.map_or(json!({ "w": 1440, "h": 900, "fill": "#ffffff" }), |f| {
        let b = &f["absoluteBoundingBox"];
        json!({ "w": b["width"], "h": b["height"], "fill": f["fills"].as_array().and_then(|p| p.iter().find_map(&hex)).unwrap_or("#ffffff".into()) })
    });
    let mut out = vec![];
    fn walk(n: &Value, origin: (f64, f64), hex: &dyn Fn(&Value) -> Option<String>, out: &mut Vec<Value>, top: bool) {
        let b = &n["absoluteBoundingBox"];
        let kind = match n["type"].as_str().unwrap_or("") {
            "FRAME" | "GROUP" | "COMPONENT" | "INSTANCE" if !top => Some("frame"),
            "RECTANGLE" | "VECTOR" => Some("rect"),
            "ELLIPSE" => Some("ellipse"),
            "TEXT" => Some("text"),
            _ => None,
        };
        if let (Some(kind), Some(x), Some(y)) = (kind, b["x"].as_f64(), b["y"].as_f64()) {
            let fill = n["fills"].as_array().and_then(|p| p.iter().find_map(hex));
            if kind != "frame" || fill.is_some() {
                out.push(json!({ "id": n["id"], "type": kind, "x": x - origin.0, "y": y - origin.1, "w": b["width"], "h": b["height"],
                    "fill": fill.unwrap_or_else(|| if kind == "text" { "#1d1d1f".into() } else { "#d9d9d9".into() }), "radius": n["cornerRadius"].as_f64().unwrap_or(0.0),
                    "text": n["characters"], "size": n["style"]["fontSize"].as_f64().unwrap_or(24.0) }));
            }
        }
        for c in n["children"].as_array().into_iter().flatten() {
            walk(c, origin, hex, out, false);
        }
    }
    match first {
        Some(f) => walk(f, origin, &hex, &mut out, true),
        None => walk(page, origin, &hex, &mut out, true),
    }
    (size, out)
}

/// The file key of a Figma link (figma.com/design/<key>/… or /file/<key>/…).
pub fn figma_key(url: &str) -> Option<String> {
    let rest = url.split("figma.com/").nth(1)?;
    let mut parts = rest.split('/');
    let kind = parts.next()?;
    (["design", "file", "proto"].contains(&kind)).then(|| parts.next().map(str::to_owned)).flatten().filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric()) && !k.is_empty())
}

fn fetch_figma(key: &str, token: &str) -> Result<Value, String> {
    let exe = ork_os::system_tool("curl");
    let out = std::process::Command::new(exe).no_window().args(["-sS", "--max-time", "60", "-H", &format!("X-Figma-Token: {token}"), &format!("https://api.figma.com/v1/files/{key}")]).output().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "A Figma não respondeu".to_string())?;
    if v["document"].is_object() { Ok(v) } else { Err(format!("Figma: {}", v["err"].as_str().or(v["message"].as_str()).unwrap_or("erro"))) }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    // Keyed by where it is drawn too: in focus mode the canvas draws it under the focused one in the same frame, and two
    // widgets of one id take each other's clicks.
    let node = format!("{}@{:.0},{:.0}", card.node["id"].as_str().unwrap_or_default(), r.left(), r.top());
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["design"].clone();
    let mut fields = json!({});
    let mut elements: Vec<Value> = f["elements"].as_array().cloned().unwrap_or_default();
    let mut changed = false;
    // Title bar: name, export SVG, export PNG, Figma, close.
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "pencil-ruler", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, f["name"].as_str().unwrap_or_default(), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(r.width() * 0.4));
    let mut x = r.right() - 8.0 * z;
    let mut button = |app: &mut App, ui: &mut Ui, glyph: &str, tip: &str| {
        let b = Rect::from_min_size(Pos2::new(x - 22.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
        x = b.left() - 2.0 * z;
        let hit = ui.interact(b, Id::NULL.with(("design-btn", &node, glyph.to_owned())), Sense::click()).on_hover_text(tip);
        if hit.hovered() { draw::fill(ui, b, 6.0 * z, t.bg_hover); }
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, t.fg_muted);
        hit.clicked()
    };
    if super::shows_x(app) && button(app, ui, "x", pick(app, "Fechar", "Close")) {
        super::ask_delete(ui, &node_id);
    }
    let root = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["workingDirectory"].as_str()).unwrap_or_default().to_owned();
    let note_id = Id::NULL.with(("design-note", &node));
    let export = |kind: &str| -> Result<String, String> {
        let dir = std::path::Path::new(&root).join("designs");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let name: String = f["name"].as_str().unwrap_or("design").chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let text = svg(&f);
        let path = dir.join(format!("{name}.{kind}"));
        if kind == "svg" {
            std::fs::write(&path, &text).map_err(|e| e.to_string())?;
        } else {
            super::board::raster_on(&text, 1.0, 8192, None)?.save_png(&path).map_err(|e| e.to_string())?;
        }
        Ok(path.display().to_string())
    };
    for (glyph, kind, pt, en) in [("image", "png", "Exportar PNG", "Export PNG"), ("file-down", "svg", "Exportar SVG", "Export SVG")] {
        if button(app, ui, glyph, pick(app, pt, en)) {
            let said = match export(kind) { Ok(p) => format!("{} {p}", pick(app, "Salvo em", "Saved to")), Err(e) => e };
            ui.data_mut(|d| d.insert_temp(note_id, said));
        }
    }
    let figma_open = Id::NULL.with(("design-figma", &node));
    if button(app, ui, "link", pick(app, "Importar do Figma (link)", "Import from Figma (link)")) {
        let open = ui.data(|d| d.get_temp::<bool>(figma_open)).unwrap_or(false);
        ui.data_mut(|d| d.insert_temp(figma_open, !open));
    }
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let mut top = r.top() + (HEADER + 6.0) * z;
    // The Figma row: link, token (sealed), Importar.
    if ui.data(|d| d.get_temp::<bool>(figma_open)).unwrap_or(false) {
        let row = Rect::from_min_size(Pos2::new(r.left() + 8.0 * z, top), Vec2::new(r.width() - 16.0 * z, 28.0 * z));
        let link_id = Id::NULL.with(("design-figma-link", &node));
        let token_id = Id::NULL.with(("design-figma-token", &node));
        let mut link: String = ui.data(|d| d.get_temp(link_id)).unwrap_or_else(|| f["figma"]["url"].as_str().unwrap_or_default().to_owned());
        let mut token: String = ui.data(|d| d.get_temp(token_id)).unwrap_or_default();
        let w = (row.width() - 100.0 * z) / 2.0;
        for (i, (value, hint, id, secret)) in [(&mut link, "https://www.figma.com/design/…", link_id, false), (&mut token, if app.store.state.preferences["figmaToken"].is_string() { "•••• (token salvo)" } else { "Token pessoal da Figma" }, token_id, true)].into_iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (w + 6.0 * z), row.top()), Vec2::new(w, row.height()));
            draw::rounded(ui, cell, 6.0 * z, t.bg, Stroke::new(z, t.border));
            if value.is_empty() { draw::text(ui, cell.left() + 8.0 * z, cell.top() + 6.0 * z, 16.0 * z, hint, mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, Some(cell.width() - 16.0 * z)); }
            let edit = egui::TextEdit::singleline(value).id(id.with("edit")).password(secret).frame(egui::Frame::NONE).font(egui::FontId::monospace(11.0 * z)).text_color(t.fg).desired_width(cell.width() - 16.0 * z);
            ui.put(cell.shrink2(Vec2::new(8.0 * z, 6.0 * z)), edit);
            ui.data_mut(|d| d.insert_temp(id, value.clone()));
        }
        let go = Rect::from_min_size(Pos2::new(row.right() - 88.0 * z, row.top()), Vec2::new(88.0 * z, row.height()));
        draw::fill(ui, go, 6.0 * z, t.accent);
        draw::text(ui, go.center().x, go.top() + 6.0 * z, 16.0 * z, pick(app, "Importar", "Import"), sans(12.0 * z, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
        if ui.interact(go, Id::NULL.with(("design-figma-go", &node)), Sense::click()).clicked() {
            if !token.trim().is_empty()
                && let Some(sealed) = crate::gateway::seal(token.trim()) {
                    let _ = app.store.call("preferences.set", vec![json!({ "figmaToken": sealed })]);
                }
            let saved = app.store.state.preferences["figmaToken"].as_str().and_then(crate::gateway::open);
            let token = Some(token.trim().to_owned()).filter(|t| !t.is_empty()).or(saved);
            let said = match (figma_key(&link), token) {
                (None, _) => pick(app, "Link da Figma inválido", "Not a Figma link").to_owned(),
                (_, None) => pick(app, "Falta o token pessoal da Figma (Settings › Security › Personal access tokens)", "A Figma personal token is needed").to_owned(),
                (Some(key), Some(token)) => match fetch_figma(&key, &token) {
                    Ok(doc) => {
                        let (page, found) = from_figma(&doc);
                        let n = found.len();
                        fields["page"] = page;
                        fields["figma"] = json!({ "url": link });
                        elements = found;
                        changed = true;
                        format!("{n} {}", pick(app, "elementos importados", "elements imported"))
                    }
                    Err(e) => e,
                },
            };
            ui.data_mut(|d| d.insert_temp(note_id, said));
        }
        top = row.bottom() + 6.0 * z;
    }
    // Tools on the left, layers and properties on the right, the page between.
    let tool_id = Id::NULL.with(("design-tool", &node));
    let mut tool: String = ui.data(|d| d.get_temp(tool_id)).unwrap_or_else(|| "select".into());
    let tool_was = tool.clone();
    let bar = Rect::from_min_size(Pos2::new(r.left() + 8.0 * z, top), Vec2::new(34.0 * z, 5.0 * 32.0 * z + 4.0 * z));
    draw::fill(ui, bar, 8.0 * z, t.fg.gamma_multiply(0.06));
    for (i, (id, glyph, pt, en)) in TOOLS.iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(bar.left() + 3.0 * z, bar.top() + 3.0 * z + i as f32 * 32.0 * z), Vec2::splat(28.0 * z));
        let on = tool == *id;
        let hit = ui.interact(b, Id::NULL.with(("design-tool-b", &node, i)), Sense::click()).on_hover_text(pick(app, pt, en));
        if on || hit.hovered() { draw::fill(ui, b, 6.0 * z, if on { t.accent.gamma_multiply(0.2) } else { t.bg_hover }); }
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, if on { t.accent } else { t.fg_muted });
        if hit.clicked() { tool = id.to_string(); }
    }
    let side = Rect::from_min_max(Pos2::new(r.right() - 190.0 * z, top), Pos2::new(r.right() - 8.0 * z, r.bottom() - 8.0 * z));
    let area = Rect::from_min_max(Pos2::new(bar.right() + 8.0 * z, top), Pos2::new(side.left() - 8.0 * z, r.bottom() - 24.0 * z));
    draw::fill(ui, area, 6.0 * z, t.fg.gamma_multiply(0.04));
    let (pw, ph) = (f["page"]["w"].as_f64().unwrap_or(1440.0) as f32, f["page"]["h"].as_f64().unwrap_or(900.0) as f32);
    let k = (area.width() / pw).min(area.height() / ph) * 0.96;
    let page = Rect::from_center_size(area.center(), Vec2::new(pw, ph) * k);
    let to_screen = |x: f64, y: f64| page.min + Vec2::new(x as f32, y as f32) * k;
    let to_page = |p: Pos2| ((p.x - page.left()) / k, (p.y - page.top()) / k);
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    painter.rect_filled(page, 0.0, color(&f["page"]["fill"], Color32::WHITE));
    let picked_id = Id::NULL.with(("design-picked", &node));
    let mut picked: Option<String> = ui.data(|d| d.get_temp(picked_id));
    let picked_was = picked.clone();
    for e in &elements {
        let n = |key: &str| e[key].as_f64().unwrap_or(0.0);
        let rect = Rect::from_min_max(to_screen(n("x"), n("y")), to_screen(n("x") + n("w"), n("y") + n("h")));
        let fill = color(&e["fill"], Color32::from_gray(0xd9));
        match e["type"].as_str().unwrap_or("rect") {
            "ellipse" => { painter.add(egui::epaint::EllipseShape::filled(rect.center(), rect.size() / 2.0, fill)); }
            "text" => {
                let size = (e["size"].as_f64().unwrap_or(24.0) as f32 * k).max(1.0);
                painter.text(rect.min, Align2::LEFT_TOP, e["text"].as_str().unwrap_or(""), egui::FontId::new(size, crate::editor::family(ui, crate::editor::SANS, 0).0), fill);
            }
            kind => {
                painter.rect_filled(rect, (n("radius") as f32 * k).min(rect.height() / 2.0), fill);
                if kind == "frame" || e["stroke"].is_string() { painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color(&e["stroke"], Color32::from_gray(0x99))), egui::StrokeKind::Inside); }
            }
        }
        if picked.as_deref() == e["id"].as_str() {
            painter.rect_stroke(rect.expand(1.0), 0.0, Stroke::new(1.5, t.accent), egui::StrokeKind::Outside);
        }
    }
    // Draw, pick, move.
    let response = ui.interact(area, Id::NULL.with(("design-area", &node)), Sense::click_and_drag());
    let drag_id = Id::NULL.with(("design-drag", &node));
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            let (px, py) = to_page(p);
            if tool == "select" {
                let hit = elements.iter().rev().find(|e| {
                    let n = |key: &str| e[key].as_f64().unwrap_or(0.0) as f32;
                    px >= n("x") && py >= n("y") && px <= n("x") + n("w").max(4.0) && py <= n("y") + n("h").max(4.0)
                }).and_then(|e| e["id"].as_str().map(str::to_owned));
                picked = hit.clone();
                ui.data_mut(|d| d.insert_temp(drag_id, (hit, px, py)));
            } else {
                ui.data_mut(|d| d.insert_temp(drag_id, (None::<String>, px, py)));
            }
        }
    if response.drag_stopped() {
        if let (Some((moving, sx, sy)), Some(p)) = (ui.data(|d| d.get_temp::<(Option<String>, f32, f32)>(drag_id)), response.interact_pointer_pos()) {
            let (ex, ey) = to_page(p);
            if tool == "select" {
                if let Some(e) = moving.and_then(|m| elements.iter_mut().find(|e| e["id"] == m.as_str())) {
                    e["x"] = json!((e["x"].as_f64().unwrap_or(0.0) + (ex - sx) as f64).round());
                    e["y"] = json!((e["y"].as_f64().unwrap_or(0.0) + (ey - sy) as f64).round());
                    changed = true;
                }
            } else {
                let (x0, y0, w, h) = (sx.min(ex).round(), sy.min(ey).round(), (ex - sx).abs().round().max(8.0), (ey - sy).abs().round().max(8.0));
                let id = ork_core::random_uuid();
                let (fill, extra) = match tool.as_str() {
                    "frame" => ("#ffffff", json!({ "stroke": "#999999" })),
                    "text" => ("#1d1d1f", json!({ "text": pick(app, "Texto", "Text"), "size": (h * 0.7).clamp(12.0, 200.0) })),
                    _ => ("#d9d9d9", json!({})),
                };
                let mut e = json!({ "id": id, "type": tool, "x": x0, "y": y0, "w": w, "h": h, "fill": fill, "radius": 0 });
                for (k2, v) in extra.as_object().unwrap() { e[k2] = v.clone(); }
                elements.push(e);
                picked = Some(id);
                tool = "select".into();
                changed = true;
            }
        }
        ui.data_mut(|d| d.remove::<(Option<String>, f32, f32)>(drag_id));
    }
    if response.clicked() && tool == "select"
        && let Some(p) = response.interact_pointer_pos() {
            let (px, py) = to_page(p);
            picked = elements.iter().rev().find(|e| {
                let n = |key: &str| e[key].as_f64().unwrap_or(0.0) as f32;
                px >= n("x") && py >= n("y") && px <= n("x") + n("w").max(4.0) && py <= n("y") + n("h").max(4.0)
            }).and_then(|e| e["id"].as_str().map(str::to_owned));
        }
    if response.has_focus() || response.clicked() {
        response.request_focus();
    }
    if response.has_focus() && picked.is_some() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
        elements.retain(|e| e["id"].as_str() != picked.as_deref());
        picked = None;
        changed = true;
    }
    // Footer: the page's size and the note.
    let foot = format!("{} {} · {} × {}", elements.len(), pick(app, "camadas", "layers"), pw, ph);
    draw::text(ui, area.left(), r.bottom() - 20.0 * z, 16.0 * z, &foot, sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    if let Some(note) = ui.data(|d| d.get_temp::<String>(note_id)) {
        draw::text(ui, area.right(), r.bottom() - 20.0 * z, 16.0 * z, &note, sans(11.0 * z, 500.0), t.accent, Align2::RIGHT_TOP, Some(area.width() * 0.7));
    }
    // Side: layers, then the picked one's properties.
    draw::text(ui, side.left(), side.top(), 16.0 * z, pick(app, "CAMADAS", "LAYERS"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let mut y = side.top() + 20.0 * z;
    let half = side.top() + side.height() * 0.45;
    for e in elements.iter().rev() {
        if y > half { break; }
        let row = Rect::from_min_size(Pos2::new(side.left(), y), Vec2::new(side.width(), 20.0 * z));
        y += 21.0 * z;
        let on = picked.as_deref() == e["id"].as_str();
        let hit = ui.interact(row, Id::NULL.with(("design-layer", &node, e["id"].as_str())), Sense::click());
        if on || hit.hovered() { draw::fill(ui, row, 4.0 * z, if on { t.accent.gamma_multiply(0.18) } else { t.bg_hover }); }
        let kind = e["type"].as_str().unwrap_or("rect");
        let label = if kind == "text" { e["text"].as_str().unwrap_or("Texto").to_owned() } else { match kind { "frame" => "Frame", "ellipse" => pick(app, "Elipse", "Ellipse"), _ => pick(app, "Retângulo", "Rectangle") }.to_owned() };
        draw::text(ui, row.left() + 6.0 * z, row.top() + 3.0 * z, 14.0 * z, &label, sans(11.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 12.0 * z));
        if hit.clicked() { picked = e["id"].as_str().map(str::to_owned); }
    }
    if let Some(index) = picked.as_ref().and_then(|p| elements.iter().position(|e| e["id"] == p.as_str())) {
        let mut y = half + 10.0 * z;
        draw::text(ui, side.left(), y, 16.0 * z, pick(app, "PROPRIEDADES", "PROPERTIES"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 20.0 * z;
        let kind = elements[index]["type"].as_str().unwrap_or("rect").to_owned();
        let mut props: Vec<(&str, &str)> = vec![("fill", pick(app, "Preenchimento", "Fill"))];
        if kind == "text" { props.extend([("text", pick(app, "Texto", "Text")), ("size", pick(app, "Tamanho", "Size"))]); }
        if kind == "rect" || kind == "frame" { props.push(("radius", pick(app, "Raio", "Radius"))); }
        for (key, label) in props {
            draw::text(ui, side.left(), y + 4.0 * z, 14.0 * z, label, sans(10.5 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
            let cell = Rect::from_min_size(Pos2::new(side.left() + 70.0 * z, y), Vec2::new(side.width() - 70.0 * z, 22.0 * z));
            draw::rounded(ui, cell, 5.0 * z, t.bg, Stroke::new(z, t.border));
            if key == "fill" { ui.painter().circle_filled(Pos2::new(cell.right() - 11.0 * z, cell.center().y), 6.0 * z, color(&elements[index]["fill"], Color32::GRAY)); }
            let mut value = match &elements[index][key] { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() };
            let edit = egui::TextEdit::singleline(&mut value).id(Id::NULL.with(("design-prop", &node, key, elements[index]["id"].as_str()))).frame(egui::Frame::NONE).font(egui::FontId::monospace(10.5 * z)).text_color(t.fg).desired_width(cell.width() - 30.0 * z);
            if ui.put(cell.shrink2(Vec2::new(6.0 * z, 4.0 * z)), edit).changed() {
                elements[index][key] = if key == "size" || key == "radius" { value.parse::<f64>().map_or(Value::Null, |n| json!(n)) } else { json!(value) };
                changed = true;
            }
            y += 28.0 * z;
        }
    }
    // Only what this pass changed is kept (the card may be painted twice a frame, in focus mode).
    if tool != tool_was {
        ui.data_mut(|d| d.insert_temp(tool_id, tool));
    }
    if picked != picked_was {
        // Kept as the id itself (the reader asks for a String).
        ui.data_mut(|d| match picked {
            Some(p) => { d.insert_temp(picked_id, p); }
            None => d.remove::<String>(picked_id),
        });
    }
    if changed {
        fields["elements"] = json!(elements);
    }
    if fields.as_object().is_some_and(|m| !m.is_empty()) {
        patch(app, card.workspace_id, &node_id, fields);
    }
}





#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_becomes_svg_and_a_figma_file_becomes_elements() {
        let f = json!({ "page": { "w": 100, "h": 50, "fill": "#fff" }, "elements": [
            { "type": "rect", "x": 1, "y": 2, "w": 3, "h": 4, "fill": "#f00", "radius": 2 }, { "type": "text", "x": 0, "y": 0, "text": "a<b", "size": 10, "fill": "#000" }] });
        let s = svg(&f);
        assert!(s.starts_with("<svg") && s.contains("<rect x=\"1\" y=\"2\" width=\"3\" height=\"4\" rx=\"2\" fill=\"#f00\"/>") && s.contains(">a&lt;b</text>"));
        assert!(super::super::board::raster_on(&s, 1.0, 512, None).is_ok(), "an SVG resvg draws");
        assert_eq!(figma_key("https://www.figma.com/design/AbC123xyz/Meu-App?node-id=1-2").as_deref(), Some("AbC123xyz"));
        assert_eq!(figma_key("https://example.com/design/x"), None);
        let solid = |r: f64| json!([{ "type": "SOLID", "color": { "r": r, "g": 0.0, "b": 0.0, "a": 1.0 } }]);
        let doc = json!({ "document": { "children": [{ "type": "CANVAS", "children": [{ "type": "FRAME", "absoluteBoundingBox": { "x": 100, "y": 100, "width": 400, "height": 300 }, "fills": solid(1.0), "children": [
            { "id": "1:2", "type": "RECTANGLE", "absoluteBoundingBox": { "x": 110, "y": 120, "width": 50, "height": 40 }, "fills": solid(0.5), "cornerRadius": 4 },
            { "id": "1:3", "type": "TEXT", "absoluteBoundingBox": { "x": 100, "y": 100, "width": 80, "height": 20 }, "fills": [], "characters": "Olá", "style": { "fontSize": 18 } }] }] }] } });
        let (page, els) = from_figma(&doc);
        assert_eq!((page["w"].clone(), page["fill"].clone()), (json!(400), json!("#ff0000")));
        assert_eq!(els.len(), 2);
        assert_eq!((els[0]["x"].clone(), els[0]["y"].clone(), els[0]["fill"].clone(), els[0]["radius"].clone()), (json!(10.0), json!(20.0), json!("#7f0000"), json!(4.0)));
        assert_eq!((els[1]["type"].clone(), els[1]["text"].clone(), els[1]["size"].clone()), (json!("text"), json!("Olá"), json!(18.0)));
    }
}
