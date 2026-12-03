// Own (owner request 2026-11-24, BUGS #196): OrkestraAI's "Fluxo de imagens" card, kind `imageFlow`, a module:
// { name, direction, size, count, transparent, folder, prefix, run: { id, paths, started } | null }.
// "Gerar" types into the Codex terminal linked to the card (or any linked agent's) a job: the creative direction, the
// size, the count, the transparency, and the exact files to write (fixed in advance under the workspace folder); the
// agent makes them with its own image tool (Codex's built-in image generation: no API key). The card watches those
// files: each one that is a real PNG (of the size asked, when one was asked) counts; when all are there the images are
// put on the canvas beside the card. A run waits 30 min at most.
// ponytail: no connected notes or reference images yet (OrkestraAI sends both), no repair prompt for a wrong file.
use super::tools::{self, pick};
use super::Card;
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

const HEADER: f32 = 28.0;
pub const SIZES: [(&str, &str, &str); 5] = [
    ("auto", "Automático · tamanho nativo", "Automatic · native size"), ("1080x1080", "Instagram · 1080 × 1080", "Instagram · 1080 × 1080"),
    ("1080x1350", "Instagram retrato · 1080 × 1350", "Instagram portrait · 1080 × 1350"), ("1080x1920", "Story / TikTok · 1080 × 1920", "Story / TikTok · 1080 × 1920"),
    ("1920x1080", "Paisagem · 1920 × 1080", "Landscape · 1920 × 1080"),
];
const WAIT_MIN: u64 = 30;

pub fn create(app: &App) -> ((f64, f64), Value) {
    ((440.0, 560.0), json!({ "name": pick(app, "Fluxo de imagens", "Image flow"), "direction": "", "size": "auto", "count": 1, "transparent": false,
        "folder": "generated/images", "prefix": "orkestri-image", "run": null }))
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "imageFlow", "patch": fields } })]);
}

/// Own (owner request 2026-11-25, BUGS #249): the agent kinds that make images themselves: Codex and Antigravity (their
/// built-in image tools, no key); Gemini CLI with Google's `nanobanana` extension (a Gemini API key); any other agent.
pub fn executor_kind(t: &Value) -> &'static str {
    let program = t["command"].as_str().and_then(|c| c.split_whitespace().next()).unwrap_or_default().trim_end_matches(".exe").trim_end_matches(".cmd").to_lowercase();
    let is = |name: &str| t["agentType"] == name || program.ends_with(name);
    if is("codex") { "codex" } else if is("antigravity") || program.ends_with("agy") { "antigravity" } else if is("gemini") { "gemini" } else { "other" }
}

/// The terminals linked to the card, the ones that make images first: (its terminal id, its name, its executor kind).
fn executors(app: &App, workspace: &str, node: &str) -> Vec<(String, String, &'static str)> {
    let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace) else { return vec![] };
    let nodes = ws["nodes"].as_array().cloned().unwrap_or_default();
    let terminal_of = |id: &str| nodes.iter().find(|n| n["id"] == id || n["content"]["terminal"]["id"] == id).filter(|n| n["content"]["terminal"].is_object()).cloned();
    let mut out: Vec<(String, String, &'static str)> = ws["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["targetId"] == node)
        .filter_map(|l| terminal_of(l["terminalId"].as_str()?)).map(|n| {
            let t = &n["content"]["terminal"];
            (t["id"].as_str().unwrap_or_default().to_owned(), t["name"].as_str().unwrap_or_default().to_owned(), executor_kind(t))
        }).collect();
    out.sort_by_key(|e| ["codex", "antigravity", "gemini", "other"].iter().position(|k| *k == e.2));
    out
}

/// The job typed into the agent's terminal.
pub fn job(direction: &str, size: &str, count: usize, transparent: bool, paths: &[String]) -> String {
    let mut s = format!("[Orkestri Image Flow] Make {count} image(s) with your image generation tool (Codex or Antigravity: the built-in one; Gemini CLI: /generate of the nanobanana extension), no scripts, no Pillow or ImageMagick to draw.\n");
    s += &format!("Creative direction: {}\n", direction.trim());
    if let Some((w, h)) = size.split_once('x') {
        s += &format!("Delivery size: exactly {w} x {h} px (keep the subject inside a safe margin).\n");
    }
    if transparent {
        s += "Non-negotiable: a PNG with a real alpha channel (transparent background, no white or checkerboard).\n";
    }
    s += "Save each result as a PNG at exactly these paths, one per image, then say done:\n";
    for p in paths {
        s += &format!("- {p}\n");
    }
    s
}

/// Whether `path` is a PNG of the size asked (any size for "auto"), and its size.
pub fn valid(path: &std::path::Path, size: &str) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return false;
    }
    let Ok((w, h)) = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|_| ()).and_then(|r| r.into_dimensions().map_err(|_| ())) else { return false };
    match size.split_once('x').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))) {
        // The ratio within 0.5 %, as OrkestraAI checks (the exact pixels may differ).
        Some((sw, sh)) => ((w as f64 / h as f64) / (sw / sh) - 1.0).abs() <= 0.005,
        None => w > 0 && h > 0,
    }
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, z, r) = (app.theme, card.zoom, card.rect);
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["imageFlow"].clone();
    let mid = r.top() + HEADER / 2.0 * z;
    app.glyphs.paint(ui, "image", Pos2::new(r.left() + 10.0 * z, mid - 7.0 * z), 14.0 * z, 2.0, t.accent);
    draw::text(ui, r.left() + 31.0 * z, mid - 9.0 * z, 18.0 * z, f["name"].as_str().unwrap_or_default(), sans(13.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    ui.painter().hline(r.x_range(), r.top() + HEADER * z, Stroke::new(z, t.border));
    let close = Rect::from_min_size(Pos2::new(r.right() - 30.0 * z, r.top() + 3.0 * z), Vec2::splat(22.0 * z));
    super::close_x(app, ui, close, z, &node);
    let left = r.left() + 14.0 * z;
    let width = r.width() - 28.0 * z;
    let mut y = r.top() + (HEADER + 12.0) * z;
    let mut fields = json!({});
    // The executor.
    let execs = executors(app, card.workspace_id, &node);
    let (line, ok) = match execs.first() {
        Some((_, name, "codex")) => (format!("Codex: {name}"), true),
        Some((_, name, "antigravity")) => (format!("Antigravity: {name}"), true),
        Some((_, name, "gemini")) => (format!("Gemini CLI: {name} ({})", pick(app, "precisa da extensão nanobanana e de uma chave do Gemini", "needs the nanobanana extension and a Gemini key")), true),
        Some((_, name, _)) => (format!("{name} ({})", pick(app, "precisa de uma ferramenta de imagem", "needs an image tool")), true),
        None => (pick(app, "Sem executor: conecte um Codex ou Antigravity a este fluxo", "No executor: connect a Codex or Antigravity agent to this flow").to_owned(), false),
    };
    let badge = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 30.0 * z));
    draw::fill(ui, badge, 8.0 * z, if ok { t.success.gamma_multiply(0.12) } else { t.warning.gamma_multiply(0.15) });
    draw::text(ui, left + 10.0 * z, y + 7.0 * z, 16.0 * z, &line, sans(11.5 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(width - 20.0 * z));
    y += 42.0 * z;
    // Direção criativa. Own (owner request 2026-12-03, BUGS #501): optional, switched off by the box beside its title (an
    // agent that has its own prompt only needs the delivery settings and gives its images back with `deliver`).
    let label = |ui: &Ui, y: f32, text: &str| draw::text(ui, left, y, 16.0 * z, text, sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    let on = f["directionOff"] != true;
    let switch = Rect::from_min_size(Pos2::new(left, y - 1.0 * z), Vec2::splat(16.0 * z));
    let sw = ui.interact(switch.union(Rect::from_min_size(switch.min, Vec2::new(150.0 * z, 16.0 * z))), Id::NULL.with(("flow-direction-on", &node)), Sense::click())
        .on_hover_text(pick(app, "Usar a direção criativa (desligada: o agente usa o prompt dele)", "Use the creative direction (off: the agent uses its own prompt)"));
    draw::rounded(ui, switch, 4.0 * z, if on { t.accent } else { Color32::TRANSPARENT }, Stroke::new(1.5 * z, if on { t.accent } else { t.border }));
    if on {
        app.glyphs.paint(ui, "check", switch.center() - Vec2::splat(5.5 * z), 11.0 * z, 2.5, Color32::WHITE);
    }
    if sw.clicked() {
        fields["directionOff"] = json!(on);
    }
    draw::text(ui, switch.right() + 6.0 * z, y, 16.0 * z, pick(app, "DIREÇÃO CRIATIVA", "CREATIVE DIRECTION"), sans(11.0 * z, 700.0), t.fg_muted, Align2::LEFT_TOP, None);
    y += 20.0 * z;
    let mut direction = f["direction"].as_str().unwrap_or_default().to_owned();
    if !on {
        draw::text(ui, left, y, 16.0 * z, pick(app, "Desligada: o agente gera com o prompt dele e entrega aqui.", "Off: the agent makes them with its own prompt and delivers here."), sans(11.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
        y += 30.0 * z;
    }
    let area = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, if on { 110.0 } else { 0.0 } * z));
    if on {
        draw::rounded(ui, area, 8.0 * z, t.bg, Stroke::new(z, t.border));
        if direction.is_empty() {
            draw::text(ui, left + 8.0 * z, y + 8.0 * z, 16.0 * z, pick(app, "Descreva a imagem: assunto, estilo, cores, luz…", "Describe the image: subject, style, colours, light…"), sans(12.0 * z, 400.0), t.fg_muted.gamma_multiply(0.6), Align2::LEFT_TOP, Some(width - 16.0 * z));
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(8.0 * z)));
        child.set_clip_rect(area.intersect(ui.clip_rect()));
        let edit = egui::TextEdit::multiline(&mut direction).id(Id::NULL.with(("flow-direction", &node))).frame(egui::Frame::NONE).char_limit(32000)
            .font(egui::FontId::new(12.0 * z, crate::editor::family(ui, crate::editor::SANS, 0).0)).text_color(t.fg).desired_width(width - 16.0 * z);
        if egui::ScrollArea::vertical().id_salt(("flow-scroll", &node)).show(&mut child, |ui| ui.add(edit)).inner.changed() {
            fields["direction"] = json!(direction);
        }
        draw::text(ui, area.right(), area.bottom() + 2.0 * z, 14.0 * z, &format!("{}/32000", direction.chars().count()), mono(9.5 * z), t.fg_muted, Align2::RIGHT_TOP, None);
        y = area.bottom() + 22.0 * z;
    }
    // Entrega: size, results, transparency.
    label(ui, y, pick(app, "ENTREGA", "DELIVERY"));
    y += 20.0 * z;
    let size = f["size"].as_str().unwrap_or("auto").to_owned();
    let row = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 28.0 * z));
    let shown = SIZES.iter().find(|s| s.0 == size).map_or(size.clone(), |s| pick(app, s.1, s.2).to_owned());
    let sh = ui.interact(row, Id::NULL.with(("flow-size", &node)), Sense::click());
    draw::rounded(ui, row, 7.0 * z, if sh.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
    draw::text(ui, row.left() + 10.0 * z, row.top() + 6.0 * z, 16.0 * z, &shown, sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 30.0 * z));
    app.glyphs.paint(ui, "chevron-down", Pos2::new(row.right() - 20.0 * z, row.center().y - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    let key = format!("flow-size:{node}");
    if sh.clicked() {
        tools::open_menu(app, &key, Pos2::new(row.left(), row.bottom() + 4.0));
    }
    let items: Vec<crate::menu::Item<&str>> = SIZES.iter().map(|s| {
        let item = crate::menu::Item::row(pick(app, s.1, s.2).to_owned(), s.0);
        if s.0 == size { item.icon("check") } else { item }
    }).collect();
    if let Some(s) = tools::menu(app, ui, &key, &items) {
        fields["size"] = json!(s);
    }
    y = row.bottom() + 10.0 * z;
    let count = f["count"].as_u64().unwrap_or(1).clamp(1, 10);
    draw::text(ui, left, y + 4.0 * z, 16.0 * z, pick(app, "Resultados", "Results"), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, None);
    for (i, (glyph, step)) in [("minus", -1i64), ("plus", 1)].into_iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(left + width - if i == 0 { 84.0 } else { 26.0 } * z, y), Vec2::splat(24.0 * z));
        let h = ui.interact(b, Id::NULL.with(("flow-count", &node, i)), Sense::click());
        draw::rounded(ui, b, 6.0 * z, if h.hovered() { t.bg_hover } else { t.bg }, Stroke::new(z, t.border));
        app.glyphs.paint(ui, glyph, b.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.0, t.fg);
        if h.clicked() {
            fields["count"] = json!((count as i64 + step).clamp(1, 10));
        }
    }
    draw::text(ui, left + width - 48.0 * z, y + 4.0 * z, 16.0 * z, &count.to_string(), mono(12.0 * z), t.fg, Align2::CENTER_TOP, None);
    y += 34.0 * z;
    let transparent = f["transparent"] == true;
    let tr = Rect::from_min_size(Pos2::new(left, y), Vec2::new(width, 22.0 * z));
    let th = ui.interact(tr, Id::NULL.with(("flow-alpha", &node)), Sense::click());
    let tick = Rect::from_min_size(tr.min, Vec2::splat(18.0 * z));
    draw::rounded(ui, tick, 4.0 * z, if transparent { t.accent } else { Color32::TRANSPARENT }, Stroke::new(1.5 * z, if transparent { t.accent } else { t.border }));
    if transparent {
        app.glyphs.paint(ui, "check", tick.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.5, Color32::WHITE);
    }
    draw::text(ui, tick.right() + 8.0 * z, tr.top() + 1.0 * z, 16.0 * z, pick(app, "Fundo transparente (PNG com alpha real)", "Transparent background (PNG with real alpha)"), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, None);
    if th.clicked() {
        fields["transparent"] = json!(!transparent);
    }
    y += 34.0 * z;
    // Destino.
    label(ui, y, pick(app, "DESTINO", "DESTINATION"));
    y += 20.0 * z;
    let folder = f["folder"].as_str().unwrap_or("generated/images");
    let prefix = f["prefix"].as_str().unwrap_or("orkestri-image");
    draw::text(ui, left, y, 16.0 * z, &format!("{folder}/{prefix}-…png"), mono(11.0 * z), t.fg_muted, Align2::LEFT_TOP, Some(width));
    y += 26.0 * z;
    // The run, and Gerar.
    let root = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["workingDirectory"].as_str()).unwrap_or_default().to_owned();
    let run = f["run"].clone();
    let paths: Vec<String> = run["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
    let running = !paths.is_empty() && run["done"] != true;
    if running {
        let done: Vec<&String> = paths.iter().filter(|p| valid(std::path::Path::new(p), run["size"].as_str().unwrap_or("auto"))).collect();
        let started = run["started"].as_f64().unwrap_or(0.0);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        if done.len() == paths.len() {
            super::ask_attach(ui, &node, &paths);
            fields["run"] = json!({ "paths": paths, "size": run["size"], "started": started, "done": true, "said": format!("{} {}", paths.len(), pick(app, "imagem(ns) pronta(s), no canvas", "image(s) ready, on the canvas")) });
        } else if now - started > (WAIT_MIN * 60) as f64 {
            fields["run"] = json!({ "paths": paths, "done": true, "said": pick(app, "O agente não entregou em 30 min", "The agent did not deliver within 30 min") });
        } else {
            draw::text(ui, left, y, 16.0 * z, &format!("{} {} {} {}…", pick(app, "Gerando:", "Generating:"), done.len(), pick(app, "de", "of"), paths.len()), sans(12.0 * z, 600.0), t.accent, Align2::LEFT_TOP, None);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
    } else if let Some(said) = run["said"].as_str() {
        draw::text(ui, left, y, 16.0 * z, said, sans(12.0 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
    }
    // Own (owner report 2026-12-03, BUGS #500, #501: "o codex tá usando o mouse para mexer no fluxo de imagem", "se ele sabe
    // o prompt n precisa se remandar"): a linked agent makes the images with its own prompt to the card's settings and
    // gives them back, `orkestri card write "Card" '{"deliver": ["<png>", …]}'`: those that are PNGs of the size asked go
    // on the canvas beside the card, as a run's do, and `run` says how many.
    if let Some(given) = f["deliver"].as_array() {
        fields["deliver"] = Value::Null;
        let given: Vec<String> = given.iter().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        let (good, bad): (Vec<String>, Vec<String>) = given.into_iter().partition(|p| valid(std::path::Path::new(p), &size));
        if !good.is_empty() {
            super::ask_attach(ui, &node, &good);
        }
        let mut said = format!("{} {}", good.len(), pick(app, "imagem(ns) do agente, no canvas", "image(s) from the agent, on the canvas"));
        if !bad.is_empty() {
            said += &format!("; {} {}", bad.len(), pick(app, "recusada(s): não é PNG ou o tamanho não bate", "refused: not a PNG or not the size asked"));
        }
        fields["run"] = json!({ "paths": good, "refused": bad, "size": size, "done": true, "said": said });
    }
    let go = Rect::from_min_size(Pos2::new(left, r.bottom() - 46.0 * z), Vec2::new(width, 34.0 * z));
    let can = on && ok && !running && !direction.trim().is_empty() && !root.is_empty();
    let gh = on.then(|| ui.interact(go, Id::NULL.with(("flow-go", &node)), if can { Sense::click() } else { Sense::hover() }));
    if on {
        draw::fill(ui, go, 9.0 * z, if can { t.accent } else { t.fg.gamma_multiply(0.1) });
        draw::text(ui, go.center().x, go.top() + 8.0 * z, 18.0 * z, if running { pick(app, "Gerando…", "Generating…") } else { pick(app, "Gerar", "Generate") }, sans(13.0 * z, 700.0), if can { Color32::WHITE } else { t.fg_muted }, Align2::CENTER_TOP, None);
    }
    if gh.is_some_and(|g| g.clicked()) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let dir = std::path::Path::new(&root).join(folder.replace('/', "\\"));
        let _ = std::fs::create_dir_all(&dir);
        let paths: Vec<String> = (1..=count).map(|i| dir.join(format!("{prefix}-{stamp}-{i}.png")).to_string_lossy().into_owned()).collect();
        let text = job(&direction, &size, count as usize, transparent, &paths);
        let terminal = execs[0].0.clone();
        // Typed as a prompt (the same delivery the composer uses).
        let sent = app.store.call("prompter.deliver", vec![json!(terminal), json!(text), json!([{ "kind": "text", "text": text }])]);
        fields["run"] = match sent {
            Ok(_) => json!({ "paths": paths, "size": size, "started": stamp as f64, "done": false }),
            Err(e) => json!({ "done": true, "said": format!("{}: {e}", pick(app, "Não foi possível enviar ao agente", "Could not send to the agent")) }),
        };
    }
    if fields.as_object().is_some_and(|m| !m.is_empty()) {
        patch(app, card.workspace_id, &node, fields);
    }
}





#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_names_every_file_and_a_png_is_checked_for_its_ratio() {
        let paths = vec!["C:\\w\\generated\\images\\a-1.png".to_owned(), "C:\\w\\generated\\images\\a-2.png".to_owned()];
        let text = job("um gato astronauta", "1080x1350", 2, true, &paths);
        assert!(text.contains("Make 2 image(s)") && text.contains("um gato astronauta") && text.contains("1080 x 1350") && text.contains("alpha"));
        assert!(paths.iter().all(|p| text.contains(p.as_str())));
        assert!(!job("x", "auto", 1, false, &paths[..1]).contains("Delivery size"));
        let dir = std::env::temp_dir().join(format!("ork-flow-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("p.png");
        image::RgbaImage::new(108, 135).save(&png).unwrap();
        assert!(valid(&png, "1080x1350") && valid(&png, "auto") && !valid(&png, "1080x1920"));
        std::fs::write(dir.join("f.png"), b"not a png").unwrap();
        assert!(!valid(&dir.join("f.png"), "auto") && !valid(&dir.join("none.png"), "auto"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
