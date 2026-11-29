// Own (owner request 2026-11-20, BUGS #110): the blocks of an extension's service on the canvas (n8n's nodes), kind
// `serviceBlock` { service, type, version, name, parameters, credentials, inputs, workflow, output }. Blocks are linked
// as notebook cells are (`cellConnections`, A feeding B): a chain of blocks is one workflow of the service. Orkestri
// sends the chain, the service's controller makes its workflow once and updates it in place afterwards (`sync`; its
// id is kept in the blocks, so a run never makes another one) and runs it (`flow`); each block keeps its node's last
// output in its card. What the service knows (its catalogue of node types, a node's description, its credentials) is
// asked once per start of the service and kept here; nothing is asked while no block is painted.
// docs/store.md "Services and item cards".
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Id, Key, Pos2};
use ork_core::cells::{self, BLOCK};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock, mpsc};
use std::time::Duration;

/// A block's card size (a form over its output).
pub const SIZE: (f64, f64) = (380.0, 460.0);
/// How far apart n8n's editor and the canvas place things (an imported workflow keeps its layout, larger).
const SCALE: f64 = 2.0;

#[derive(Default)]
struct Known {
    /// The service's start this was asked in (its bridge's connections so far): a new start asks again.
    start: u64,
    kept: HashMap<String, Result<Value, String>>,
    asking: HashSet<String>,
}

/// The canvas's palette of blocks while it is open: its workspace, where the block goes (canvas), where it shows (screen),
/// what is typed and which block follows the new one (`after`).
struct Palette {
    workspace: String,
    at: (f64, f64),
    screen: Pos2,
    query: String,
    focus: bool,
}

#[derive(Default)]
struct All {
    known: HashMap<String, Known>,
    /// Blocks whose chain is being run or synced now.
    busy: HashSet<String>,
    ctx: Option<egui::Context>,
    palette: Option<Palette>,
    /// Workflows being laid out as blocks: workspace, where, the service and the controller's answer to come.
    imports: Vec<(String, (f64, f64), String, mpsc::Receiver<Result<Value, String>>)>,
}

fn all() -> MutexGuard<'static, All> {
    static ALL: OnceLock<Mutex<All>> = OnceLock::new();
    ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

type Persist = Box<dyn Fn(&str, &str, Value) + Send + Sync>;
static PERSIST: OnceLock<Persist> = OnceLock::new();

/// What keeps a block's fields (`output`, `workflow`) in its card from any thread: (workspace, card, fields).
pub fn persist_with(f: Persist) {
    let _ = PERSIST.set(f);
}

pub fn keep(workspace: &str, node: &str, fields: Value) {
    if let Some(p) = PERSIST.get() {
        p(workspace, node, fields);
    }
}

fn repaint() {
    if let Some(ctx) = &all().ctx {
        ctx.request_repaint();
    }
}

/// Op `op` of the service, its answer (JSON when it is).
fn call(service: &str, op: &str, args: &[&str]) -> Result<String, String> {
    let args: Vec<Value> = args.iter().map(|a| json!(a)).collect();
    crate::app_bridge::call(service, service, op, &args, "", Duration::from_secs(60))
}

fn parsed(answer: Result<String, String>) -> Result<Value, String> {
    answer.and_then(|t| serde_json::from_str(&t).map_err(|e| format!("{e}: {}", t.chars().take(200).collect::<String>())))
}

/// What op `op args` of `service` answers, asked once per start of the service, on a thread; None while it is asked.
pub fn known(ctx: &egui::Context, service: &str, op: &str, args: &[&str]) -> Option<Result<Value, String>> {
    all().ctx.get_or_insert_with(|| ctx.clone());
    fetch(service, op, args)
}

fn fetch(service: &str, op: &str, args: &[&str]) -> Option<Result<Value, String>> {
    let key = format!("{op} {}", args.join(" "));
    let start = crate::app_bridge::connections(service);
    let mut a = all();
    let k = a.known.entry(service.to_owned()).or_default();
    if k.start != start {
        *k = Known { start, ..Default::default() };
    }
    if let Some(v) = k.kept.get(&key) {
        return Some(v.clone());
    }
    if start > 0 && k.asking.insert(key.clone()) {
        let (service, op, args) = (service.to_owned(), op.to_owned(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        std::thread::spawn(move || {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let answer = parsed(call(&service, &op, &refs));
            let mut a = all();
            if let Some(k) = a.known.get_mut(&service).filter(|k| k.start == start) {
                k.asking.remove(&key);
                k.kept.insert(key, answer);
            }
            drop(a);
            repaint();
        });
    }
    None
}

/// The same answer, asked again (a credential just made).
pub fn forget(service: &str, op: &str, args: &[&str]) {
    if let Some(k) = all().known.get_mut(service) {
        k.kept.remove(&format!("{op} {}", args.join(" ")));
    }
}

/// The same, waited for (an agent's op, off the window's thread).
fn known_now(service: &str, op: &str, args: &[&str]) -> Result<Value, String> {
    let key = format!("{op} {}", args.join(" "));
    let start = crate::app_bridge::connections(service);
    if let Some(v) = all().known.get(service).filter(|k| k.start == start).and_then(|k| k.kept.get(&key).cloned()) {
        return v;
    }
    let answer = parsed(call(service, op, args));
    all().known.entry(service.to_owned()).or_default().kept.insert(key, answer.clone());
    answer
}

pub fn busy(id: &str) -> bool {
    all().busy.contains(id)
}

fn frame_of(node: &Value) -> (f64, f64, f64, f64) {
    let (f, n) = (&node["frame"], |v: &Value| v.as_f64().unwrap_or(0.0));
    if f.is_array() { (n(&f[0][0]), n(&f[0][1]), n(&f[1][0]), n(&f[1][1])) } else { (n(&f["x"]), n(&f["y"]), n(&f["width"]), n(&f["height"])) }
}

/// The chain of block `id` as the controller's `sync` takes it: its workflow (the one a block of it already has), a
/// name, the blocks (their node's name, type, version, parameters, credentials, place) and the links between them
/// (which output of A feeds which input of B: a block's `inputs` says it, by default output 0 and the inputs in the
/// order its sources stand left to right).
pub fn spec(w: &Value, id: &str) -> Value {
    let chain = cells::block_chain_of(w, id);
    let nodes = w["nodes"].as_array().map_or(&[][..], Vec::as_slice);
    let node = |id: &str| nodes.iter().find(|n| n["id"] == id);
    let blocks: Vec<(String, &Value, (f64, f64, f64, f64))> = chain.iter().filter_map(|c| { let n = node(c)?; Some((c.clone(), cells::block(n)?, frame_of(n))) }).collect();
    let workflow = blocks.iter().find_map(|(_, b, _)| b["workflow"].as_str().filter(|w| !w.is_empty())).unwrap_or_default();
    let mut links = vec![];
    for (to, b, _) in &blocks {
        let mut from: Vec<(&String, f64)> = w[cells::LINKS].as_array().into_iter().flatten().filter(|l| l["cellNodeIdB"] == to.as_str())
            .filter_map(|l| blocks.iter().find(|(c, ..)| l["cellNodeIdA"] == c.as_str()).map(|(c, _, f)| (c, f.0))).collect();
        from.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (i, (f, _)) in from.iter().enumerate() {
            let set = &b["inputs"][f.as_str()];
            links.push(json!({ "from": f, "to": to, "output": set["output"].as_u64().unwrap_or(0), "input": set["input"].as_u64().unwrap_or(i as u64) }));
        }
    }
    let first = blocks.first().map_or("", |(_, b, _)| b["name"].as_str().unwrap_or_default());
    json!({ "workflow": workflow, "name": format!("Orkestri · {first}"), "links": links,
        "blocks": blocks.iter().map(|(c, b, f)| json!({ "id": c, "name": b["name"], "type": b["type"], "version": b["version"], "parameters": b["parameters"],
            "credentials": b["credentials"], "x": (f.0 / SCALE).round(), "y": (f.1 / SCALE).round() })).collect::<Vec<_>>() })
}

fn ids(spec: &Value) -> Vec<String> {
    spec["blocks"].as_array().into_iter().flatten().filter_map(|b| b["id"].as_str().map(str::to_owned)).collect()
}

/// The chain made the service's workflow (made once, then updated in place); its id, kept in every block of it.
fn sync_now(service: &str, workspace: &str, spec: &Value) -> Result<String, String> {
    let r = parsed(call(service, "sync", &[&spec.to_string()]))?;
    let workflow = r["workflow"].as_str().ok_or("the service made no workflow")?.to_owned();
    if spec["workflow"] != workflow.as_str() {
        for id in ids(spec) {
            keep(workspace, &id, json!({ "workflow": workflow }));
        }
    }
    Ok(workflow)
}

/// Runs the chain: synced, then its workflow run by the service from its trigger; each block keeps what its node did
/// (status, items, error, time). Answers the run block by block, for an agent. Waits: off the window's thread.
pub fn run_now(service: &str, workspace: &str, spec: &Value) -> Result<String, String> {
    let blocks = ids(spec);
    all().busy.extend(blocks.iter().cloned());
    repaint();
    let out = (|| {
        let workflow = sync_now(service, workspace, spec)?;
        let r = parsed(call(service, "flow", &[&workflow]))?;
        let at = ork_store::iso_now();
        let mut lines = vec![format!("execution {} of workflow {workflow}: {}", r["execution"].as_str().map_or_else(|| r["execution"].to_string(), str::to_owned), r["status"].as_str().unwrap_or("?"))];
        for b in spec["blocks"].as_array().into_iter().flatten() {
            let name = b["name"].as_str().unwrap_or_default();
            let n = &r["nodes"][name];
            let status = if n.is_null() { "not run" } else if n["error"].is_string() { "error" } else { "success" };
            keep(workspace, b["id"].as_str().unwrap_or_default(), json!({ "output": { "status": status, "count": n["count"], "items": n["items"], "error": n["error"],
                "ms": n["ms"], "execution": r["execution"], "at": at } }));
            lines.push(match status {
                "error" => format!("{name}: error: {}", n["error"].as_str().unwrap_or_default()),
                "success" => format!("{name}: {} item(s), {} ms: {}", n["count"], n["ms"], cells::clip(n["items"].as_str().unwrap_or_default(), 600)),
                _ => format!("{name}: not run"),
            });
        }
        if let Some(e) = r["error"].as_str() {
            lines.push(format!("error: {e}"));
        }
        Ok(lines.join("\n"))
    })();
    let mut a = all();
    for b in &blocks {
        a.busy.remove(b);
    }
    drop(a);
    repaint();
    out
}

/// `run_now` on a thread (the card's Run).
pub fn run(service: &str, workspace: &str, spec: Value) {
    let (service, workspace) = (service.to_owned(), workspace.to_owned());
    std::thread::spawn(move || {
        if let Err(e) = run_now(&service, &workspace, &spec) {
            for id in ids(&spec) {
                keep(&workspace, &id, json!({ "output": { "status": "error", "error": e, "at": ork_store::iso_now() } }));
            }
        }
    });
}

/// After an edit: the chain's workflow updated now, on a thread (a run syncs it anyway).
pub fn sync(service: &str, workspace: &str, spec: Value) {
    if ids(&spec).iter().any(|id| busy(id)) {
        return;
    }
    let (service, workspace) = (service.to_owned(), workspace.to_owned());
    std::thread::spawn(move || drop(sync_now(&service, &workspace, &spec)));
}

/// A name for a new block of `base` no block of `w` has ("HTTP Request 2").
fn free_name(w: &Value, base: &str) -> String {
    let taken: Vec<String> = w["nodes"].as_array().into_iter().flatten().filter_map(|n| cells::block(n)?["name"].as_str().map(str::to_lowercase)).collect();
    std::iter::once(base.to_owned()).chain((2..).map(|n| format!("{base} {n}"))).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or_default()
}

/// The card of a new block of node type `entry` ({ type, name, version }) centred at `at`.
fn node_of(w: &Value, service: &str, entry: &Value, at: (f64, f64), fields: Option<Value>) -> (String, Value) {
    let id = ork_core::random_uuid();
    let z = w["nodes"].as_array().into_iter().flatten().filter_map(|n| n["zIndex"].as_i64()).max().unwrap_or(0).max(0) + 1;
    let stamp = ork_store::iso_now();
    let mut f = json!({ "service": service, "type": entry["type"], "version": entry["version"], "name": free_name(w, entry["name"].as_str().unwrap_or("Bloco")),
        "parameters": {}, "credentials": {} });
    if let Some(more) = fields.and_then(|m| m.as_object().cloned()) {
        f.as_object_mut().unwrap().extend(more);
    }
    let node = json!({ "id": id, "frame": { "x": (at.0 - SIZE.0 / 2.0).round(), "y": (at.1 - SIZE.1 / 2.0).round(), "width": SIZE.0, "height": SIZE.1 }, "zIndex": z,
        "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": stamp, "lastModifiedAt": stamp, "content": { "kind": BLOCK, BLOCK: f } });
    (id, node)
}

/// A new block of node type `entry` at `at` (canvas), fed by block `after` when given; brought to view.
pub fn new_block(app: &mut App, workspace: &str, entry: &Value, at: (f64, f64), after: Option<&str>) -> Option<String> {
    let service = crate::extensions::block_service(app)?;
    let w = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned()?;
    let (id, node) = node_of(&w, &service, entry, at, None);
    app.store.change("node.create", workspace, vec![node]).ok()?;
    if let Some(a) = after {
        let _ = app.store.change("connection.createCellConnection", workspace, vec![json!(a), json!(id)]);
    }
    app.canvas.reveal = Some(id.clone());
    Some(id)
}

/// The palette of every node type of the service, searched by name, grouped by category; a pick makes the block at `at`.
pub fn open_palette(workspace: &str, at: (f64, f64), screen: Pos2) {
    all().palette = Some(Palette { workspace: workspace.to_owned(), at, screen, query: String::new(), focus: true });
}

/// Own (BUGS #110): a workflow of the service laid out as blocks (the item card's Montar no canvas): its nodes as blocks
/// at their places (larger), linked as its connections say, all building that same workflow.
pub fn import(service: &str, workspace: &str, workflow: &str, at: (f64, f64)) {
    let (tx, rx) = mpsc::channel();
    let (s, wf) = (service.to_owned(), workflow.to_owned());
    std::thread::spawn(move || drop(tx.send(parsed(call(&s, "export", &[&wf])))));
    all().imports.push((workspace.to_owned(), at, service.to_owned(), rx));
}

/// The cards and links of an exported workflow `x` placed with its top left at `at`: (cards, links as (a, b)).
fn laid_out(w: &Value, service: &str, x: &Value, at: (f64, f64)) -> (Vec<Value>, Vec<(String, String, Value)>) {
    let blocks = x["blocks"].as_array().cloned().unwrap_or_default();
    let (mx, my) = blocks.iter().fold((f64::MAX, f64::MAX), |(a, b), n| (a.min(n["x"].as_f64().unwrap_or(0.0)), b.min(n["y"].as_f64().unwrap_or(0.0))));
    let mut cards = vec![];
    let mut ids: HashMap<String, String> = HashMap::new();
    for b in &blocks {
        let place = (at.0 + (b["x"].as_f64().unwrap_or(0.0) - mx) * SCALE + SIZE.0 / 2.0, at.1 + (b["y"].as_f64().unwrap_or(0.0) - my) * SCALE + SIZE.1 / 2.0);
        let entry = json!({ "type": b["type"], "version": b["version"], "name": b["name"] });
        let (id, mut node) = node_of(w, service, &entry, place, Some(json!({ "parameters": b["parameters"], "credentials": b["credentials"], "workflow": x["workflow"] })));
        // The node's own name stays (the workflow's connections go by it).
        node["content"][BLOCK]["name"] = b["name"].clone();
        ids.insert(b["name"].as_str().unwrap_or_default().to_owned(), id);
        cards.push(node);
    }
    let links = x["links"].as_array().into_iter().flatten().filter_map(|l| {
        let (a, b) = (ids.get(l["from"].as_str()?)?, ids.get(l["to"].as_str()?)?);
        Some((a.clone(), b.clone(), json!({ "output": l["output"], "input": l["input"] })))
    }).collect();
    (cards, links)
}

/// Each frame of the canvas: the palette while it is open, and the workflows being laid out as blocks.
pub fn frame(app: &mut App, ui: &mut egui::Ui) {
    {
        let mut a = all();
        a.ctx.get_or_insert_with(|| ui.ctx().clone());
    }
    let done: Vec<_> = {
        let mut a = all();
        let (ready, going): (Vec<_>, Vec<_>) = std::mem::take(&mut a.imports).into_iter().map(|i| { let r = i.3.try_recv(); (i, r) })
            .partition(|(_, r)| !matches!(r, Err(mpsc::TryRecvError::Empty)));
        a.imports = going.into_iter().map(|(i, _)| i).collect();
        ready.into_iter().filter_map(|((ws, at, service, _), r)| r.ok().map(|r| (ws, at, service, r))).collect()
    };
    for (ws, at, service, answer) in done {
        match answer {
            Ok(x) => {
                let Some(w) = app.store.state.workspaces.iter().find(|w| w["id"] == ws).cloned() else { continue };
                let (cards, links) = laid_out(&w, &service, &x, at);
                for c in cards {
                    let _ = app.store.change("node.create", &ws, vec![c]);
                }
                for (a, b, set) in links {
                    let _ = app.store.change("connection.createCellConnection", &ws, vec![json!(a), json!(b)]);
                    let _ = app.store.change("node.patch", &ws, vec![json!(b), json!({ "content": { "kind": BLOCK, "patch": { "inputs": { a: set } } } })]);
                }
            }
            Err(e) => app.store.state.notice = Some(crate::store::Notice { code: "failed", detail: e }),
        }
    }
    palette(app, ui);
}

/// The palette: a search field over the node types (the service's catalogue), the matches by category; Esc or a
/// press elsewhere closes it.
fn palette(app: &mut App, ui: &mut egui::Ui) {
    let Some((workspace, at, screen, mut query, focus)) = all().palette.as_ref().map(|p| (p.workspace.clone(), p.at, p.screen, p.query.clone(), p.focus)) else { return };
    let Some(service) = crate::extensions::block_service(app) else { return all().palette = None };
    let t = app.theme;
    let types = known(ui.ctx(), &service, "types", &[]);
    let mut picked = None;
    let mut close = ui.input(|i| i.key_pressed(Key::Escape));
    let area = egui::Area::new(Id::NULL.with("ork-block-palette")).fixed_pos(screen).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
        egui::Frame::new().fill(t.bg).stroke(egui::Stroke::new(1.0, t.border)).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            ui.set_width(300.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            // The menus' look: a field box, rows lit by the accent under the pointer.
            let field = Id::NULL.with("ork-block-palette-search");
            let (rect, _) = ui.allocate_exact_size(egui::vec2(300.0, 28.0), egui::Sense::hover());
            draw::rounded(ui, rect, 5.0, t.background, egui::Stroke::new(1.0, t.accent));
            let inner = rect.shrink2(egui::vec2(8.0, 6.0));
            let hint = egui::RichText::new(app.texts.get("blocks.search")).color(t.fg_muted);
            let r = ui.put(inner, egui::TextEdit::singleline(&mut query).id(field).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(egui::FontId::proportional(13.0)).text_color(t.fg).hint_text(hint).desired_width(inner.width()));
            if focus {
                r.request_focus();
                ui.memory_mut(|m| m.request_focus(field));
            }
            ui.add_space(4.0);
            let note = |ui: &mut egui::Ui, text: &str, color| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(300.0, 22.0), egui::Sense::hover());
                draw::text(ui, r.left() + 6.5, r.top() + 4.0, 14.0, text, sans(11.0, 500.0), color, egui::Align2::LEFT_TOP, Some(r.width() - 13.0));
            };
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| match &types {
                None => note(ui, app.texts.get("blocks.loading"), t.fg_muted),
                Some(Err(e)) => note(ui, e, t.destructive),
                Some(Ok(list)) => {
                    let q = query.to_lowercase();
                    let mut by: Vec<(&str, Vec<&Value>)> = vec![];
                    for e in list.as_array().into_iter().flatten().filter(|e| q.is_empty() || format!("{} {} {}", e["name"], e["type"], e["category"]).to_lowercase().contains(&q)) {
                        let c = e["category"].as_str().unwrap_or("Other").trim();
                        match by.iter_mut().find(|(k, _)| *k == c) {
                            Some((_, v)) => v.push(e),
                            None => by.push((c, vec![e])),
                        }
                    }
                    by.sort_by_key(|(c, _)| (*c != "Triggers", *c != "Core Nodes", c.to_string()));
                    for (c, entries) in by {
                        note(ui, c, t.fg_muted);
                        for e in entries.into_iter().take(if q.is_empty() { 12 } else { 60 }) {
                            let (row, res) = ui.allocate_exact_size(egui::vec2(300.0, 28.0), egui::Sense::click());
                            let lit = res.hovered();
                            if lit {
                                draw::rounded(ui, row, 4.0, t.accent, egui::Stroke::NONE);
                            }
                            let ink = if lit { egui::Color32::WHITE } else { t.fg };
                            // Own (owner request 2026-11-29): the node's own glyph in its family's colour.
                            let (glyph, color, _) = crate::cards::service_block::look(e["type"].as_str().unwrap_or_default());
                            app.glyphs.paint(ui, glyph, Pos2::new(row.left() + 6.5, row.top() + 7.5), 13.0, 2.0, if lit { ink } else { color });
                            draw::text(ui, row.left() + 26.0, row.top() + 6.0, 16.0, e["name"].as_str().unwrap_or_default(), sans(13.0, 400.0), ink, egui::Align2::LEFT_TOP, Some(row.width() - 32.0));
                            if res.clicked() {
                                picked = Some(e.clone());
                            }
                        }
                    }
                }
            });
        });
    });
    if ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer() && !focus {
        close = true;
    }
    if let Some(e) = picked {
        new_block(app, &workspace, &e, at, None);
        close = true;
    }
    let mut a = all();
    match (close, a.palette.as_mut()) {
        (true, _) => a.palette = None,
        (false, Some(p)) => (p.query, p.focus) = (query, false),
        _ => {}
    }
}

/// The rows of the canvas menu's "n8n" group: Buscar bloco…, the common blocks, then each category (its first ones and
/// Mais…, which opens the palette there). Empty while the catalogue is read (the row says so).
pub fn menu_rows(app: &App) -> Option<(String, Vec<Value>)> {
    let service = crate::extensions::block_service(app)?;
    let name = crate::extensions::app_spec(app, &service).and_then(|s| s["name"].as_str().map(str::to_owned)).unwrap_or_default();
    let list = match fetch(&service, "types", &[]) {
        Some(Ok(l)) => l.as_array().cloned().unwrap_or_default(),
        _ => vec![],
    };
    Some((name, list))
}

/// The node types an agent or the menu names first.
pub const COMMON: [&str; 10] = ["n8n-nodes-base.manualTrigger", "n8n-nodes-base.scheduleTrigger", "n8n-nodes-base.webhook", "n8n-nodes-base.httpRequest",
    "n8n-nodes-base.code", "n8n-nodes-base.set", "n8n-nodes-base.if", "n8n-nodes-base.switch", "n8n-nodes-base.merge", "n8n-nodes-base.wait"];

// ---- what an agent does with blocks (`orkestri code "<block>" <op>`, desktop_host.rs) ----------------------------------

/// The workspace as stored now, and a change of it (a store method with its arguments after the workspace's id).
pub struct Canvas<'a> {
    pub doc: &'a dyn Fn() -> Value,
    pub change: &'a dyn Fn(&str, Vec<Value>) -> Result<Value, String>,
}

fn block_by_name(w: &Value, chain: &[String], name: &str) -> Result<String, String> {
    w["nodes"].as_array().into_iter().flatten().filter(|n| chain.iter().any(|c| n["id"] == c.as_str()))
        .find(|n| cells::block(n).and_then(|b| b["name"].as_str()).is_some_and(|b| b.trim().eq_ignore_ascii_case(name.trim())))
        .and_then(|n| n["id"].as_str().map(str::to_owned)).ok_or_else(|| format!("no block named {} in this chain", json!(name)))
}

/// A node type by its type or its name (`HTTP Request`, `httpRequest`), from the service's catalogue.
fn type_of(service: &str, name: &str) -> Result<Value, String> {
    let list = known_now(service, "types", &[])?;
    let n = name.trim().to_lowercase();
    list.as_array().into_iter().flatten().find(|e| ["type", "name"].iter().any(|k| e[*k].as_str().is_some_and(|v| v.to_lowercase() == n || v.to_lowercase().ends_with(&format!(".{n}")))))
        .cloned().ok_or_else(|| format!("no node type {}: see `types {name}`", json!(name)))
}

/// A parameter's value from what an agent typed: JSON when it is JSON, else the text (an expression is `={{ … }}`).
fn value_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

/// Puts `value` at `path` (`options.timeout`) of `parameters`.
fn set_path(parameters: &mut Value, path: &str, value: Value) {
    let mut at = parameters;
    let parts: Vec<&str> = path.split('.').collect();
    for p in &parts[..parts.len() - 1] {
        if !at[*p].is_object() {
            at[*p] = json!({});
        }
        at = &mut at[*p];
    }
    at[parts[parts.len() - 1]] = value;
}

const OPS: &str = "read, params, set <parameter> <value>, name <new name>, credential <type> <id|name>, add <node type> [name], link <block> [output] [input], unlink <block>, run, types [search]";

/// Op `op` of an agent on block `node`.
pub fn agent(c: &Canvas, workspace: &str, node: &str, op: &str, args: &[String]) -> Result<String, String> {
    let w = (c.doc)();
    let n = w["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == node).cloned().ok_or("the block is gone")?;
    let b = cells::block(&n).cloned().ok_or("not a block")?;
    let service = b["service"].as_str().unwrap_or_default().to_owned();
    let chain = cells::block_chain_of(&w, node);
    let patch = |fields: Value| (c.change)("node.patch", vec![json!(node), json!({ "content": { "kind": BLOCK, "patch": fields } })]).map(drop);
    let arg = |i: usize, usage: &str| args.get(i).cloned().ok_or_else(|| format!("Usage: {usage}"));
    match op {
        "read" => {
            let names: Vec<String> = chain.iter().filter_map(|id| w["nodes"].as_array()?.iter().find(|n| n["id"] == id.as_str()).and_then(cells::block).and_then(|b| b["name"].as_str().map(str::to_owned))).collect();
            let o = &b["output"];
            Ok(format!("{} ({} v{}), block {} of {}: {}\nworkflow: {}\nparameters: {}\ncredentials: {}\nlast run: {}{}",
                b["name"].as_str().unwrap_or_default(), b["type"].as_str().unwrap_or_default(), b["version"], chain.iter().position(|c| c == node).map_or(0, |i| i + 1), chain.len(),
                names.join(" -> "), b["workflow"].as_str().unwrap_or("(none yet)"), b["parameters"], b["credentials"],
                o["status"].as_str().unwrap_or("never"), o["items"].as_str().map(|i| format!("\n{}", cells::clip(i, 3000))).unwrap_or_else(|| o["error"].as_str().map(|e| format!(": {e}")).unwrap_or_default())))
        }
        "params" => {
            let d = known_now(&service, "type", &[b["type"].as_str().unwrap_or_default()])?;
            let version = b["version"].as_f64().unwrap_or(1.0);
            let shown = crate::cards::service_block::shown_properties(&d, &b["parameters"], version);
            Ok(shown.iter().map(|p| {
                let options: Vec<String> = p["options"].as_array().into_iter().flatten().filter_map(|o| o["value"].as_str().map(str::to_owned).or_else(|| o["value"].as_f64().map(|v| v.to_string()))).collect();
                format!("{} ({}) = {}{}", p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default(),
                    b["parameters"].get(p["name"].as_str().unwrap_or_default()).unwrap_or(&p["default"]), if options.is_empty() { String::new() } else { format!("  [{}]", options.join("|")) })
            }).collect::<Vec<_>>().join("\n"))
        }
        "set" => {
            let (path, text) = (arg(0, "set <parameter> <value>")?, args[1..].join(" "));
            let mut parameters = if b["parameters"].is_object() { b["parameters"].clone() } else { json!({}) };
            set_path(&mut parameters, &path, value_of(&text));
            patch(json!({ "parameters": parameters }))?;
            Ok(format!("{}: {path} = {}", b["name"].as_str().unwrap_or_default(), value_of(&text)))
        }
        "name" => {
            let name = args.join(" ");
            if name.trim().is_empty() || block_by_name(&w, &chain, &name).is_ok_and(|other| other != node) {
                return Err("a new name, not one of another block of the chain".into());
            }
            patch(json!({ "name": name.trim() }))?;
            Ok(format!("renamed {}", json!(name.trim())))
        }
        "credential" => {
            let (kind, which) = (arg(0, "credential <type> <id|name>")?, args[1..].join(" "));
            let list = parsed(call(&service, "credentials", &[&kind]))?;
            let cred = list.as_array().into_iter().flatten().find(|c| c["id"] == which.as_str() || c["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&which)))
                .ok_or_else(|| format!("no {kind} credential {}", json!(which)))?;
            let mut creds = if b["credentials"].is_object() { b["credentials"].clone() } else { json!({}) };
            creds[&kind] = json!({ "id": cred["id"], "name": cred["name"] });
            patch(json!({ "credentials": creds }))?;
            Ok(format!("{}: credential {kind} = {}", b["name"].as_str().unwrap_or_default(), cred["name"].as_str().unwrap_or_default()))
        }
        "add" => {
            let entry = type_of(&service, &arg(0, "add <node type> [name]")?)?;
            let (x, y, wd, _) = frame_of(&n);
            let (id, mut card) = node_of(&w, &service, &entry, (x + wd + 60.0 + SIZE.0 / 2.0, y + SIZE.1 / 2.0), None);
            if args.len() > 1 {
                card["content"][BLOCK]["name"] = json!(args[1..].join(" "));
            }
            (c.change)("node.create", vec![card.clone()])?;
            (c.change)("connection.createCellConnection", vec![json!(node), json!(id)])?;
            Ok(format!("added {} after {}", card["content"][BLOCK]["name"], json!(b["name"])))
        }
        "link" | "unlink" => {
            let other = block_by_name(&w, &cells::block_chains(&w).concat(), &arg(0, "link <block> [output] [input]")?)?;
            let existing = w[cells::LINKS].as_array().into_iter().flatten().find(|l| l["cellNodeIdA"] == node && l["cellNodeIdB"] == other.as_str()).cloned();
            if op == "unlink" {
                let l = existing.ok_or("those blocks are not linked")?;
                (c.change)("connection.delete", vec![l["id"].clone()])?;
                return Ok("unlinked".into());
            }
            if existing.is_none() {
                (c.change)("connection.createCellConnection", vec![json!(node), json!(other)])?;
            }
            if args.len() > 1 {
                let set = json!({ "output": args[1].parse::<u64>().unwrap_or(0), "input": args.get(2).and_then(|i| i.parse::<u64>().ok()).unwrap_or(0) });
                (c.change)("node.patch", vec![json!(other), json!({ "content": { "kind": BLOCK, "patch": { "inputs": { node: set } } } })])?;
            }
            Ok(format!("{} feeds {}", json!(b["name"]), json!(args[0])))
        }
        "run" => run_now(&service, workspace, &spec(&(c.doc)(), node)),
        "types" => {
            let list = known_now(&service, "types", &[])?;
            let q = args.join(" ").to_lowercase();
            let rows: Vec<String> = list.as_array().into_iter().flatten().filter(|e| q.is_empty() || e.to_string().to_lowercase().contains(&q))
                .map(|e| format!("{}  {}  ({})", e["type"].as_str().unwrap_or_default(), e["name"].as_str().unwrap_or_default(), e["category"].as_str().unwrap_or_default())).collect();
            Ok(if rows.len() > 80 { format!("{}\n… {} more: narrow the search", rows[..80].join("\n"), rows.len() - 80) } else { rows.join("\n") })
        }
        _ => Err(format!("{op} is not offered by a block: only {OPS}")),
    }
}

/// Op `op` asked of a card that is not a block but whose service has blocks (n8n's card, a workflow card): `block
/// <type> [name]` makes a block beside it, linked to every terminal linked to that card; on a workflow card `blocks`
/// lays its workflow out as blocks, so linked. None for any other op (the service's controller answers it).
pub fn agent_on_card(c: &Canvas, service: &str, node: &str, op: &str, args: &[String], workflow: Option<&str>) -> Option<Result<String, String>> {
    if op != "block" && !(op == "blocks" && workflow.is_some()) {
        return None;
    }
    Some((|| {
        let w = (c.doc)();
        let n = w["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == node).cloned().ok_or("the card is gone")?;
        let (x, y, wd, _) = frame_of(&n);
        let terminals: Vec<Value> = w["terminalLinks"].as_array().into_iter().flatten().filter(|l| l["targetId"] == node).map(|l| l["terminalId"].clone())
            .chain(w["portalConnections"].as_array().into_iter().flatten().filter(|l| l["portalNodeId"] == node).map(|l| l["terminalId"].clone())).collect();
        let (cards, links) = if op == "block" {
            let entry = type_of(service, args.first().ok_or("Usage: block <node type> [name]")?)?;
            let (_, mut card) = node_of(&w, service, &entry, (x + wd + 60.0 + SIZE.0 / 2.0, y + SIZE.1 / 2.0), None);
            if args.len() > 1 {
                card["content"][BLOCK]["name"] = json!(args[1..].join(" "));
            }
            (vec![card], vec![])
        } else {
            let x2 = parsed(call(service, "export", &[workflow.unwrap()]))?;
            laid_out(&w, service, &x2, (x + wd + 60.0, y))
        };
        for card in &cards {
            (c.change)("node.create", vec![card.clone()])?;
        }
        for (a, b, set) in &links {
            (c.change)("connection.createCellConnection", vec![json!(a), json!(b)])?;
            (c.change)("node.patch", vec![json!(b), json!({ "content": { "kind": BLOCK, "patch": { "inputs": { a.as_str(): set } } } })])?;
        }
        // The first block is the one the terminals reach; the chain gives them the rest.
        if let Some(first) = cards.first() {
            for t in &terminals {
                let _ = (c.change)("connection.createTerminalLink", vec![t.clone(), json!({ "targetId": first["id"] })]);
            }
        }
        let names: Vec<String> = cards.iter().filter_map(|c| c["content"][BLOCK]["name"].as_str().map(str::to_owned)).collect();
        Ok(format!("made {} block(s), linked to you: {}", names.len(), names.join(", ")))
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #110: a chain of blocks is sent as its nodes and links: a link's output and input as the target says, else
    // output 0 and the inputs in the order the sources stand; its workflow is the one a block already has.
    #[test]
    fn a_chain_of_blocks_is_one_workflow() {
        let block = |id: &str, x: i64, name: &str, more: Value| {
            let mut f = json!({ "service": "orkestri.n8n/n8n", "type": "n8n-nodes-base.code", "version": 2, "name": name, "parameters": { "jsCode": "return []" } });
            f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            json!({ "id": id, "frame": [[x, 100], [380, 460]], "content": { BLOCK: { "_0": f } } })
        };
        let w = json!({ "nodes": [
            block("t", 0, "Start", json!({ "type": "n8n-nodes-base.manualTrigger" })),
            block("a", 500, "A", json!({ "workflow": "wf1" })),
            block("b", 500, "B", json!({})),
            block("m", 1000, "Merge", json!({ "inputs": { "b": { "output": 1, "input": 0 } } })),
            block("x", 3000, "Lone", json!({ "workflow": "wf9" })) ],
            "cellConnections": [{ "cellNodeIdA": "t", "cellNodeIdB": "a" }, { "cellNodeIdA": "t", "cellNodeIdB": "b" }, { "cellNodeIdA": "a", "cellNodeIdB": "m" }, { "cellNodeIdA": "b", "cellNodeIdB": "m" }] });
        let s = spec(&w, "m");
        assert_eq!(s["workflow"], "wf1");
        assert_eq!(s["name"], "Orkestri · Start");
        assert_eq!(s["blocks"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Start", "A", "B", "Merge"]);
        assert_eq!(s["blocks"][1]["x"], 250.0, "n8n's place, half the canvas's");
        let links: Vec<(String, String, u64, u64)> = s["links"].as_array().unwrap().iter()
            .map(|l| (l["from"].as_str().unwrap().into(), l["to"].as_str().unwrap().into(), l["output"].as_u64().unwrap(), l["input"].as_u64().unwrap())).collect();
        assert!(links.contains(&("a".into(), "m".into(), 0, 0)) && links.contains(&("b".into(), "m".into(), 1, 0)) && links.contains(&("t".into(), "b".into(), 0, 0)), "{links:?}");
        assert_eq!(spec(&w, "x")["workflow"], "wf9");
        assert_eq!(free_name(&w, "A"), "A 2");
        let mut p = json!({ "url": "x" });
        set_path(&mut p, "options.timeout", json!(5));
        assert_eq!(p, json!({ "url": "x", "options": { "timeout": 5 } }));
        assert_eq!((value_of("5"), value_of("={{ $json.a }}"), value_of("{\"a\":1}")), (json!(5), json!("={{ $json.a }}"), json!({ "a": 1 })));
    }
}
