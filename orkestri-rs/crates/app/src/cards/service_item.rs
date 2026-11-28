// Own (owner request 2026-11-20, BUGS #102): an item card: one thing a service of an extension holds (an n8n
// workflow), drawn by Orkestri from what the service's controller answers; no page and no program of its own
// (docs/store.md "Services and item cards"). Kind `appWindow` { app: "<ext>/<item app>", name, service: "<ext>/<app>",
// item: "<ref>" }; without `item` the card lists the service's items to choose one.
use super::Card;
use crate::draw::{self, sans};
use crate::extensions::Service;
use crate::App;
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Rect, Ui, Vec2};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What a card last heard from its service: its item (or the items to choose from) and when, whether an answer is
/// awaited, and the last action's answer.
#[derive(Default)]
struct Heard {
    data: Option<Result<Value, String>>,
    at: Option<Instant>,
    busy: bool,
    said: Option<Result<String, String>>,
}

static HEARD: Mutex<Option<HashMap<String, Heard>>> = Mutex::new(None);

fn heard<T>(node: &str, f: impl FnOnce(&mut Heard) -> T) -> T {
    let mut all = HEARD.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_with(HashMap::new).entry(node.to_owned()).or_default())
}

/// How often a card shown reads its item again (a run started elsewhere, a workflow published in the editor).
const EVERY: Duration = Duration::from_secs(5);

/// Op `op` of the service, on a thread: `item` / `items` are what the card shows; any other is an action, whose answer
/// is shown and after which the item is read again.
fn ask(ctx: &egui::Context, service: &str, node: &str, op: &str, args: Vec<Value>) {
    heard(node, |h| h.busy = true);
    let (ctx, service, node, op) = (ctx.clone(), service.to_owned(), node.to_owned(), op.to_owned());
    std::thread::spawn(move || {
        let answer = crate::app_bridge::call(&service, &node, &op, &args, "", Duration::from_secs(30));
        heard(&node, |h| {
            h.busy = false;
            if matches!(op.as_str(), "item" | "items") {
                h.data = Some(answer.and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())));
                h.at = Some(Instant::now());
            } else {
                h.said = Some(answer);
                h.at = None;
            }
        });
        ctx.request_repaint();
    });
}

fn tone(app: &App, tone: &Value) -> Color32 {
    let t = app.theme;
    match tone.as_str() {
        Some("success") => t.success,
        Some("error") => t.destructive,
        Some("warning") => t.warning,
        Some("running") => t.accent,
        Some("strong") => t.fg,
        _ => t.fg_muted,
    }
}

/// A button of the card, `primary` the accent; its right edge.
fn button(app: &App, ui: &Ui, z: f32, x: f32, y: f32, id: Id, label: &str, primary: bool, on: bool) -> (bool, f32) {
    let t = app.theme;
    let font = sans(11.0 * z, 500.0);
    let rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(draw::width(ui, label, font) + 20.0 * z, 23.0 * z));
    let (fill, border, ink) = if primary { (t.accent, None, Color32::WHITE) } else { (t.bg_elevated, Some(t.border_strong), t.fg) };
    (crate::ui::plain_button(ui, id, rect, 6.0 * z, fill, border, label, font, ink, on).clicked(), rect.right())
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card, body: Rect, spec: &Value) {
    let t = app.theme;
    let z = card.zoom;
    let f = &card.node["content"]["appWindow"];
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    let service = f["service"].as_str().unwrap_or_default().to_owned();
    let item = f["item"].as_str().unwrap_or_default().to_owned();
    let radius = draw::radius_of(8.125 * z);
    ui.painter().add(egui::epaint::RectShape::filled(body, CornerRadius { nw: 0, ne: 0, sw: radius.sw, se: radius.se }, t.bg));
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(body));
    ui.set_clip_rect(body.intersect(ui.clip_rect()));
    let server = crate::extensions::app_spec(app, &service).and_then(|s| s["name"].as_str().map(str::to_owned)).unwrap_or_else(|| spec["name"].as_str().unwrap_or_default().to_owned());
    let (pad, line) = (14.0 * z, 17.0 * z);
    let (left, width) = (body.left() + pad, body.width() - 2.0 * pad);
    let mut y = body.top() + 12.0 * z;
    // One line of text at `y`, which then moves down a line.
    let say = |ui: &Ui, y: &mut f32, text: &str, color: Color32, size: f32| {
        draw::text(ui, left, *y, line, text, sans(size * z, 400.0), color, Align2::LEFT_TOP, Some(width));
        *y += line;
    };
    let id = |what: &str| Id::NULL.with(("ork-service-item", node.as_str(), what.to_owned()));
    match crate::extensions::service(app, &service) {
        Service::Off => {
            say(ui, &mut y, &app.texts.call("serviceItem.off", &[&server]), t.fg_muted, 11.5);
            if button(app, ui, z, left, y + 6.0 * z, id("on"), app.texts.get("serviceItem.on"), true, true).0 {
                crate::extensions::start_service(app, &service);
            }
        }
        Service::Starting => {
            say(ui, &mut y, &app.texts.call("serviceItem.starting", &[&server]), t.fg_muted, 11.5);
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        Service::On => {
            let (stale, busy) = heard(&node, |h| (h.at.is_none_or(|a| a.elapsed() >= EVERY), h.busy));
            if stale && !busy {
                let (op, args) = if item.is_empty() { ("items", vec![]) } else { ("item", vec![json!(item)]) };
                ask(ui.ctx(), &service, &node, op, args);
            }
            ui.ctx().request_repaint_after(EVERY);
            let (data, said) = heard(&node, |h| (h.data.clone(), h.said.clone()));
            match data {
                None => say(ui, &mut y, app.texts.get("serviceItem.reading"), t.fg_muted, 11.5),
                Some(Err(e)) => say(ui, &mut y, &e, t.destructive, 11.0),
                // Not chosen yet: the service's items, one button each; the one pressed becomes the card's.
                Some(Ok(list)) if item.is_empty() => {
                    let items = list.as_array().cloned().unwrap_or_default();
                    say(ui, &mut y, &app.texts.call(if items.is_empty() { "serviceItem.none" } else { "serviceItem.choose" }, &[&server]), t.fg_muted, 11.5);
                    for (i, it) in items.iter().enumerate() {
                        let label = it["title"].as_str().unwrap_or_default();
                        if button(app, ui, z, left, y + 4.0 * z, id(&format!("pick{i}")), label, false, true).0 {
                            let patch = json!({ "item": it["ref"], "name": label });
                            let _ = app.store.change("node.patch", card.workspace_id, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": patch } })]);
                            heard(&node, |h| *h = Heard::default());
                        }
                        y += 27.0 * z;
                    }
                }
                Some(Ok(v)) => {
                    for l in v["lines"].as_array().into_iter().flatten() {
                        say(ui, &mut y, l["text"].as_str().unwrap_or_default(), tone(app, &l["tone"]), 11.5);
                    }
                    let mut x = left;
                    let top = y + 8.0 * z;
                    for (i, a) in v["actions"].as_array().into_iter().flatten().enumerate() {
                        let (pressed, right) = button(app, ui, z, x, top, id(&format!("act{i}")), a["label"].as_str().unwrap_or_default(), i == 0, !busy);
                        if pressed {
                            ask(ui.ctx(), &service, &node, a["op"].as_str().unwrap_or_default(), vec![json!(item)]);
                        }
                        x = right + 6.0 * z;
                    }
                    // Own (owner request 2026-11-20, BUGS #110): a workflow laid out as blocks, beside the card.
                    if v["blocks"] == true && app.modules.kind_on("serviceBlock") {
                        let label = app.texts.get("blocks.import").to_owned();
                        let (pressed, right) = button(app, ui, z, x, top, id("blocks"), &label, false, true);
                        if pressed {
                            let n = |k: &str| card.node["frame"][k].as_f64().unwrap_or(0.0);
                            crate::blocks::import(&service, card.workspace_id, &item, (n("x") + n("width") + 60.0, n("y")));
                        }
                        x = right + 6.0 * z;
                    }
                    if let Some(path) = v["open"].as_str() {
                        let label = app.texts.call("serviceItem.open", &[&server]);
                        if button(app, ui, z, x, top, id("open"), &label, false, true).0 {
                            // The service's page beside the card, centred on a portal-sized card to its right.
                            let n = |k: &str| card.node["frame"][k].as_f64().unwrap_or(0.0);
                            crate::extensions::open_service_page(app, card.workspace_id, &service, path, (n("x") + n("width") + 440.0, n("y") + 300.0));
                        }
                    }
                    y = top + 31.0 * z;
                    if let Some(s) = said {
                        let (text, color) = match &s { Ok(said) => (said.as_str(), t.fg_muted), Err(e) => (e.as_str(), t.destructive) };
                        // The answer's first lines (a run: its execution, then the last node's items).
                        for l in text.lines().take(2) {
                            say(ui, &mut y, l, color, 10.5);
                        }
                    }
                }
            }
        }
    }
}
