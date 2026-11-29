// Own (owner request 2026-11-20, BUGS #110): a block of an extension's service on the canvas (an n8n node), kind
// `serviceBlock` (blocks.rs). The header: the block's glyph, name, its place in its chain and Run (the chain's
// workflow, synced, then run). The body: a form made from the node's own description (n8n's node properties): string,
// number, boolean, options, multiOptions, dateTime, json and code (a text area), each shown only where its
// `displayOptions` say; anything nested (collections, fixedCollections, filters, assignments, resource mappers) is JSON
// text, kept only once it parses; an expression (`={{ … }}`) stays text whatever the type. Then the credentials the
// node takes (one of n8n's, a new one made here for the simple types, n8n's own page for OAuth), and under a rule the
// node's last output. A committed change is kept in the card and the chain's workflow updated (blocks::sync).
use super::tools::{self, Bar};
use super::{Ask, Card, Link};
use crate::draw::{self, sans};
use crate::{App, blocks};
use eframe::egui::{self, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use ork_core::cells::{self, BLOCK};
use serde_json::{Value, json};

const HEADER: f32 = 46.0;
const PAD: f32 = 10.0;

/// Property types drawn as a field of their own; the rest is JSON text.
const SIMPLE: [&str; 9] = ["string", "number", "boolean", "options", "multiOptions", "dateTime", "json", "credentialsSelect", "notice"];
/// Property types that are no value (an editor's own buttons, a hidden one).
const NONE: [&str; 5] = ["hidden", "curlImport", "button", "callout", "credentials"];
/// The credential types HTTP Request's generic authentication offers.
const GENERIC: [&str; 7] = ["httpBasicAuth", "httpDigestAuth", "httpHeaderAuth", "httpQueryAuth", "httpCustomAuth", "oAuth1Api", "oAuth2Api"];

fn same(a: &Value, b: &Value) -> bool {
    a == b || a.as_f64().is_some_and(|x| b.as_f64() == Some(x))
}

/// One condition of a `displayOptions` list: a value, or `{ _cnd: { eq, not, gte, lte, gt, lt, between, startsWith,
/// endsWith, includes, exists } }`.
fn holds(cond: &Value, v: &Value) -> bool {
    let Some(c) = cond.get("_cnd").and_then(Value::as_object) else { return same(cond, v) };
    let (n, s) = (v.as_f64(), v.as_str().unwrap_or_default());
    c.iter().all(|(k, want)| match k.as_str() {
        "eq" => same(v, want),
        "not" => !same(v, want),
        "gte" => n.zip(want.as_f64()).is_some_and(|(a, b)| a >= b),
        "lte" => n.zip(want.as_f64()).is_some_and(|(a, b)| a <= b),
        "gt" => n.zip(want.as_f64()).is_some_and(|(a, b)| a > b),
        "lt" => n.zip(want.as_f64()).is_some_and(|(a, b)| a < b),
        "between" => n.is_some_and(|a| want["from"].as_f64().is_some_and(|f| a >= f) && want["to"].as_f64().is_some_and(|t| a <= t)),
        "startsWith" => s.starts_with(want.as_str().unwrap_or_default()),
        "endsWith" => s.ends_with(want.as_str().unwrap_or_default()),
        "includes" => s.contains(want.as_str().unwrap_or_default()),
        "exists" => !v.is_null() && v != "",
        _ => true,
    })
}

/// The value parameter `name` has: its own, else its property's default.
/// A parameter's value: set, or the default of the property of that name shown now (a node often has one `operation`
/// per resource, each with its own default).
fn value_of(properties: &[Value], params: &Value, name: &str, version: f64, depth: u8) -> Value {
    params.get(name).cloned().unwrap_or_else(|| {
        let shown = |p: &&Value| p["name"] == name && (depth > 8 || visible_at(p, properties, params, version, depth + 1));
        properties.iter().find(shown).map_or(Value::Null, |p| p["default"].clone())
    })
}

/// Whether `displayOptions` lets `p` show: every `show` key holding one of its values, no `hide` key holding one
/// (`@version` the node's version; `/name` a parameter of the node's top level).
fn visible(p: &Value, properties: &[Value], params: &Value, version: f64) -> bool {
    visible_at(p, properties, params, version, 0)
}

fn visible_at(p: &Value, properties: &[Value], params: &Value, version: f64, depth: u8) -> bool {
    let value = |k: &str| if k == "@version" { json!(version) } else { value_of(properties, params, k.trim_start_matches('/'), version, depth) };
    let any = |k: &String, vals: &Value| vals.as_array().is_some_and(|vs| vs.iter().any(|c| holds(c, &value(k))));
    let d = &p["displayOptions"];
    d["show"].as_object().is_none_or(|o| o.iter().all(|(k, v)| any(k, v))) && !d["hide"].as_object().is_some_and(|o| o.iter().any(|(k, v)| any(k, v)))
}

/// The properties of node description `d` shown for `params`, one per name (the first one shown).
pub fn shown_properties(d: &Value, params: &Value, version: f64) -> Vec<Value> {
    let all = d["properties"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<Value> = vec![];
    for p in &all {
        if !NONE.contains(&p["type"].as_str().unwrap_or_default()) && visible(p, &all, params, version) && !out.iter().any(|o| o["name"] == p["name"]) {
            out.push(p.clone());
        }
    }
    out
}

/// The credential types the node takes now (its `credentials`, as their displayOptions say; HTTP Request's from a
/// parameter).
fn credential_types(d: &Value, params: &Value, version: f64) -> Vec<String> {
    let all = d["properties"].as_array().cloned().unwrap_or_default();
    d["credentials"].as_array().into_iter().flatten().filter(|c| visible(c, &all, params, version)).filter_map(|c| match c["fromParameter"].as_str() {
        Some(p) => value_of(&all, params, p, version, 0).as_str().filter(|v| !v.is_empty()).map(str::to_owned),
        None => c["name"].as_str().map(str::to_owned),
    }).collect()
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(_) | Value::Bool(_) => v.to_string(),
        _ => serde_json::to_string_pretty(v).unwrap_or_default(),
    }
}

/// What a field's text keeps: an expression as text; a number, JSON or nested value parsed (None: not valid yet).
fn parse(kind: &str, text: &str) -> Option<Value> {
    if text.starts_with('=') {
        return Some(json!(text));
    }
    match kind {
        "number" => text.trim().parse::<f64>().ok().map(|n| if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }),
        "string" | "dateTime" | "credentialsSelect" => Some(json!(text)),
        // n8n keeps a `json` parameter as its text, once it parses.
        "json" => serde_json::from_str::<Value>(text).ok().map(|_| json!(text)),
        _ => serde_json::from_str(text).ok(),
    }
}

/// A notice's words without the HTML n8n writes in some (`<br>`, links).
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---- Own (owner request 2026-11-29): the block's face: a glyph and a colour per node family, a line of what it does
// with its parameters, its state (running, just done, failed) drawn and moving. The form only while it is selected,
// kept open by its fold, or edited; otherwise the face, so the canvas reads as a flow.

const TRIGGER: Color32 = Color32::from_rgb(249, 115, 22);
const WEB: Color32 = Color32::from_rgb(59, 130, 246);
const FLOW: Color32 = Color32::from_rgb(139, 92, 246);
const DATA: Color32 = Color32::from_rgb(20, 184, 166);
const CODE: Color32 = Color32::from_rgb(100, 116, 139);
const TALK: Color32 = Color32::from_rgb(34, 197, 94);
const STORE: Color32 = Color32::from_rgb(8, 145, 178);
const AI: Color32 = Color32::from_rgb(236, 72, 153);
/// How long a block stays lit after a run ends (s).
const FLASH: f32 = 1.2;

/// A node type's family, first match: words found in the lowercased type (`=word`: its short name is that word).
const LOOKS: [(&[&str], &str, Color32); 33] = [
    (&["=respondtowebhook"], "reply", WEB),
    (&["webhook"], "webhook", TRIGGER),
    (&["manualtrigger"], "mouse-pointer-click", TRIGGER),
    (&["schedule", "=cron", "=interval"], "clock", TRIGGER),
    (&["chattrigger"], "message-circle", TRIGGER),
    (&[".agent"], "brain", AI),
    (&["langchain", "openai", "anthropic", "gemini", "ollama", "mistral", "lmchat"], "sparkles", AI),
    (&["http", "graphql", "rss"], "globe", WEB),
    (&["=if"], "git-branch", FLOW),
    (&["switch"], "split", FLOW),
    (&["merge"], "git-merge", FLOW),
    (&["splitinbatches", "loop"], "repeat", FLOW),
    (&["wait"], "hourglass", FLOW),
    (&["noop"], "arrow-right", FLOW),
    (&["stopanderror"], "triangle-alert", FLOW),
    (&["executeworkflow"], "waypoints", FLOW),
    (&["filter"], "funnel", DATA),
    (&["sort"], "arrow-up-down", DATA),
    (&["aggregate", "splitout", "summarize", "=limit", "removeduplicates", "itemlists"], "layers", DATA),
    (&["=set", "editfields", "renamekeys"], "pencil", DATA),
    (&["datetime"], "calendar-clock", DATA),
    (&["crypto"], "lock", DATA),
    (&["=code", "=function", "functionitem"], "code-xml", CODE),
    (&["executecommand", "ssh"], "square-terminal", CODE),
    (&["html", "xml", "markdown", "json"], "braces", CODE),
    (&["gmail", "email", "imap", "outlook", "smtp"], "mail", TALK),
    (&["slack", "telegram", "discord", "whatsapp", "mattermost", "teams", "matrix", "chat"], "message-circle", TALK),
    (&["sheet", "airtable", "excel", "baserow", "notion"], "sheet", STORE),
    (&["postgres", "mysql", "mongo", "redis", "sqlite", "supabase", "database", "sql"], "database", STORE),
    (&["file", "ftp", "drive", "s3", "dropbox"], "file", STORE),
    (&["formtrigger", "=form"], "file-text", TRIGGER),
    (&["trigger"], "zap", TRIGGER),
    (&["calendar"], "calendar", DATA),
];

/// A node type's short name, lowercased (`n8n-nodes-base.httpRequest`: `httprequest`).
fn short(kind: &str) -> String {
    kind.rsplit('.').next().unwrap_or(kind).to_lowercase()
}

/// Node type `kind`'s glyph, colour and whether it starts its workflow (a trigger).
pub fn look(kind: &str) -> (&'static str, Color32, bool) {
    let (full, k) = (kind.to_lowercase(), short(kind));
    let hit = |w: &&str| w.strip_prefix('=').map_or_else(|| full.contains(*w), |exact| k == exact);
    let (glyph, color) = LOOKS.iter().find(|(words, ..)| words.iter().any(hit)).map_or(("box", CODE), |(_, g, c)| (*g, *c));
    (glyph, color, color == TRIGGER || k.ends_with("trigger"))
}

/// A parameter's words for one line: an expression without its `=`, the whitespace folded.
fn brief(v: &Value) -> String {
    let s = text_of(v);
    s.strip_prefix('=').unwrap_or(&s).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One plain line of what node type `kind` does with parameters `p` (None: nothing says it; the node's description
/// does then).
pub fn summary(kind: &str, p: &Value, en: bool) -> Option<String> {
    let w = |pt: &'static str, e: &'static str| if en { e } else { pt };
    let s = |k: &str| Some(brief(&p[k])).filter(|v| !v.is_empty());
    let unit = |u: &str| match u {
        "seconds" => "s",
        "minutes" => "min",
        "hours" => "h",
        "weeks" => w("semana(s)", "week(s)"),
        "months" => w("mês(es)", "month(s)"),
        _ => w("dia(s)", "day(s)"),
    };
    let k = short(kind);
    let line = match k.as_str() {
        "httprequest" => format!("{} {}", s("method").unwrap_or_else(|| "GET".into()), s("url")?),
        "webhook" => format!("{} /{}", s("httpMethod").unwrap_or_else(|| "GET".into()), s("path")?),
        "manualtrigger" => w("ao apertar Executar", "when you press Run").into(),
        "scheduletrigger" => {
            let i = &p["rule"]["interval"][0];
            let field = i["field"].as_str().unwrap_or("days");
            if field == "cronExpression" {
                format!("cron {}", brief(&i["expression"]))
            } else {
                format!("{} {} {}", w("a cada", "every"), i[format!("{field}Interval").as_str()].as_u64().unwrap_or(1), unit(field))
            }
        }
        "if" | "filter" => {
            let all = p["conditions"]["conditions"].as_array()?;
            let c = all.first()?;
            let sym = match c["operator"]["operation"].as_str().unwrap_or_default() {
                "equals" => "=",
                "notEquals" => "!=",
                "gt" | "after" => ">",
                "lt" | "before" => "<",
                "gte" | "afterOrEquals" => ">=",
                "lte" | "beforeOrEquals" => "<=",
                "contains" => w("contém", "contains"),
                "notContains" => w("não contém", "does not contain"),
                "startsWith" => w("começa com", "starts with"),
                "endsWith" => w("termina com", "ends with"),
                "exists" => w("existe", "exists"),
                "notExists" => w("não existe", "does not exist"),
                "empty" => w("vazio", "is empty"),
                "notEmpty" => w("não vazio", "is not empty"),
                "true" => w("verdadeiro", "is true"),
                "false" => w("falso", "is false"),
                o => o,
            };
            let lead = if k == "if" { w("se", "if") } else { w("manter se", "keep if") };
            let (left, right) = (brief(&c["leftValue"]), brief(&c["rightValue"]));
            let more = if all.len() > 1 { format!(" (+{})", all.len() - 1) } else { String::new() };
            [lead, left.as_str(), sym, right.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ") + &more
        }
        "switch" => {
            let n = p["rules"]["values"].as_array().or(p["rules"]["rules"].as_array()).map_or(0, Vec::len);
            if n == 0 { return None }
            format!("{n} {}", w("caminhos", "routes"))
        }
        "set" => {
            let names: Vec<String> = match p["assignments"]["assignments"].as_array() {
                Some(a) => a.iter().map(|a| brief(&a["name"])).collect(),
                None => p["values"].as_object().into_iter().flat_map(|o| o.values()).filter_map(Value::as_array).flatten().map(|v| brief(&v["name"])).collect(),
            };
            if names.is_empty() { return None }
            let one = names.len() == 1;
            format!("{} {}: {}", names.len(), if one { w("campo", "field") } else { w("campos", "fields") }, names[..names.len().min(3)].join(", "))
        }
        "code" => {
            let python = p["language"].as_str().is_some_and(|l| l.starts_with("python"));
            let code = text_of(&p[if python { "pythonCode" } else { "jsCode" }]);
            let lang = if python { "Python" } else { "JavaScript" };
            if code.trim().is_empty() { lang.into() } else { format!("{lang} · {} {}", code.lines().count(), w("linhas", "lines")) }
        }
        "wait" => match p["resume"].as_str().unwrap_or("timeInterval") {
            "timeInterval" => format!("{} {} {}", w("espera", "waits"), s("amount").unwrap_or_else(|| "1".into()), unit(p["unit"].as_str().unwrap_or("hours"))),
            "webhook" => w("espera uma chamada", "waits for a call").into(),
            "form" => w("espera o formulário", "waits for the form").into(),
            _ => format!("{} {}", w("até", "until"), s("dateTime")?),
        },
        "gmail" | "emailsend" | "microsoftoutlook" => format!("{} {}", w("enviar para", "send to"), s("sendTo").or_else(|| s("toEmail")).or_else(|| s("toRecipients"))?),
        "slack" | "telegram" | "discord" | "mattermost" | "whatsapp" => format!("\"{}\"", s("text")?),
        "executecommand" => format!("$ {}", s("command")?),
        "readwritefile" => format!("{} {}", if s("operation").as_deref() == Some("write") { w("gravar", "write") } else { w("ler", "read") }, s("fileSelector").or_else(|| s("fileName"))?),
        "sort" => format!("{} {}", w("ordenar por", "sort by"), Some(brief(&p["sortFieldsUi"]["sortField"][0]["fieldName"])).filter(|f| !f.is_empty())?),
        "limit" => format!("{} {}", w("primeiros", "first"), s("maxItems").unwrap_or_else(|| "1".into())),
        _ => {
            let m = &p["model"];
            let model = m["cachedResultName"].as_str().or(m["value"].as_str()).or(m.as_str()).map(|m| m.trim_start_matches('=').to_owned());
            s("operation").map(|op| s("resource").map_or_else(|| op.clone(), |r| format!("{r} · {op}"))).or(model).or_else(|| s("text")).or_else(|| s("prompt"))?
        }
    };
    Some(line.chars().take(140).collect())
}

/// A block's state for its face.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    Running,
    Done,
    Failed,
}

/// The part of closed outline `path` from `from` to `from + len` of its length (fractions), as points.
fn along(path: &[Pos2], from: f32, len: f32) -> Vec<Pos2> {
    let n = path.len();
    let seg = |i: usize| path[i].distance(path[(i + 1) % n]);
    let total: f32 = (0..n).map(seg).sum();
    let (start, end) = (from * total, (from + len) * total);
    let (mut at, mut out) = (0.0, vec![]);
    // Twice round, for a part that wraps past the start.
    for i in 0..2 * n {
        let (a, b, l) = (path[i % n], path[(i + 1) % n], seg(i % n));
        if l > 0.0 && at + l >= start && at <= end {
            out.push(a.lerp(b, ((start - at) / l).clamp(0.0, 1.0)));
            out.push(a.lerp(b, ((end - at) / l).clamp(0.0, 1.0)));
        }
        at += l;
    }
    out.dedup();
    out
}

/// A light running round `path` (a turn each `period` s), over a faint outline of it.
fn comet(ui: &Ui, path: Vec<Pos2>, color: Color32, width: f32, now: f64, period: f64) {
    let part = along(&path, ((now / period) % 1.0) as f32, 0.28);
    ui.painter().add(egui::Shape::closed_line(path, Stroke::new(width * 0.6, color.gamma_multiply(0.3))));
    ui.painter().add(egui::Shape::line(part, Stroke::new(width, color)));
}

/// The node's tile at `rect`: its family's colour (a trigger's left side round, with a bolt), its glyph white; while it
/// runs it breathes with a light running round it; a green check pops and a ring spreads `FLASH` s after a success; a
/// red mark after an error.
#[allow(clippy::too_many_arguments)]
fn tile(app: &mut App, ui: &Ui, rect: Rect, look: (&str, Color32, bool), state: State, flash: f32, now: f64, z: f32) {
    let t = app.theme;
    let (glyph, color, trigger) = look;
    let h = rect.height();
    let (full, small) = ((h / 2.0).round() as u8, (h * 0.25).round() as u8);
    let corners = if trigger { egui::CornerRadius { nw: full, sw: full, ne: small, se: small } } else { egui::CornerRadius::same(small) };
    let ring_r = if trigger { h / 2.0 } else { h * 0.25 };
    if state == State::Running {
        comet(ui, draw::rounded_path(rect.expand(3.0 * z), ring_r + 3.0 * z), color, 2.0 * z, now, 1.1);
    }
    if state == State::Done && flash < FLASH {
        let k = flash / FLASH;
        draw::rounded(ui, rect.expand((2.0 + 9.0 * k) * z), ring_r + (2.0 + 9.0 * k) * z, Color32::TRANSPARENT, Stroke::new(2.0 * z, t.success.gamma_multiply(1.0 - k)));
    }
    let breath = if state == State::Running { 0.8 + 0.2 * (now as f32 * 5.0).sin() } else { 1.0 };
    ui.painter().rect_filled(rect, corners, color.gamma_multiply(breath));
    let g = (h * 0.55).round();
    crate::ui::glyph(app, ui, glyph, rect.center() - Vec2::splat(g / 2.0), g, Color32::WHITE);
    let badge = |app: &mut App, at: Pos2, fill: Color32, mark: &str, ink: Color32, grow: f32| {
        let rad = (h * 0.21).max(6.0 * z) * grow;
        ui.painter().circle(at, rad, fill, Stroke::new(1.5 * z, t.bg));
        crate::ui::glyph(app, ui, mark, at - Vec2::splat(rad * 0.65), rad * 1.3, ink);
    };
    if trigger {
        badge(app, rect.left_bottom() + Vec2::new(h * 0.08, -h * 0.08), t.bg, "zap", TRIGGER, 1.0);
    }
    let pop = if flash < FLASH { 1.0 + 0.4 * (1.0 - flash / FLASH) } else { 1.0 };
    match state {
        State::Done => badge(app, rect.right_top() + Vec2::new(-h * 0.08, h * 0.08), t.success, "check", Color32::WHITE, pop),
        State::Failed => badge(app, rect.right_top() + Vec2::new(-h * 0.08, h * 0.08), t.destructive, "x", Color32::WHITE, pop),
        _ => {}
    }
}

/// What the block's last run says, and its colour.
fn status_of(app: &App, o: &Value, busy: bool) -> (String, Color32) {
    let (t, x) = (app.theme, app.texts);
    match (busy, o["status"].as_str()) {
        (true, _) => (x.get("blocks.running").to_owned(), t.accent),
        (_, Some("success")) => (x.call("blocks.success", &[&o["count"].to_string(), &o["ms"].to_string()]), t.success),
        (_, Some("error")) => (o["error"].as_str().unwrap_or("error").lines().next().unwrap_or_default().to_owned(), t.destructive),
        _ => (x.get("blocks.notRun").to_owned(), t.fg_muted),
    }
}

fn workspace(app: &App, id: &str) -> Value {
    app.store.state.workspaces.iter().find(|w| w["id"] == id).cloned().unwrap_or_default()
}

/// Kept in the card, then the chain's workflow updated.
fn save(app: &mut App, workspace_id: &str, id: &str, service: &str, patch: Value) {
    if app.store.change("node.patch", workspace_id, vec![json!(id), json!({ "content": { "kind": BLOCK, "patch": patch } })]).is_ok() {
        blocks::sync(service, workspace_id, blocks::spec(&workspace(app, workspace_id), id));
    }
}

fn set_param(app: &mut App, workspace_id: &str, id: &str, service: &str, b: &Value, name: &str, value: Value) {
    let mut params = if b["parameters"].is_object() { b["parameters"].clone() } else { json!({}) };
    params[name] = value;
    save(app, workspace_id, id, service, json!({ "parameters": params }));
}

/// Draws a field's box (the accent while it has the keyboard, the danger colour when its text is not valid).
fn field_box(app: &App, ui: &Ui, rect: Rect, z: f32, focused: bool, bad: bool) {
    let t = app.theme;
    draw::rounded(ui, rect, 5.0 * z, t.background, Stroke::new(1.0, if bad { t.destructive } else if focused { t.accent } else { t.border_strong }));
}

/// A text field over `rect` holding `value`, kept as `kind` says once it loses the keyboard (Enter for one line).
/// Answers the value to keep.
fn text_field(app: &App, ui: &mut Ui, rect: Rect, z: f32, id: Id, value: &Value, kind: &str, lines: usize) -> Option<Value> {
    let t = app.theme;
    let stored = text_of(value);
    let focused = ui.memory(|m| m.has_focus(id));
    let (mut buf, kept_bad) = ui.data(|d| d.get_temp::<(String, bool)>(id)).filter(|(_, bad)| focused || *bad).unwrap_or((stored.clone(), false));
    field_box(app, ui, rect, z, focused, kept_bad);
    let inner = rect.shrink2(Vec2::new(6.0 * z, 3.0 * z));
    let font = if lines > 1 { FontId::monospace(10.5 * z) } else { FontId::proportional(11.0 * z) };
    let edit = if lines > 1 { egui::TextEdit::multiline(&mut buf).desired_rows(lines) } else { egui::TextEdit::singleline(&mut buf) };
    ui.put(inner, edit.id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(font).text_color(t.fg).desired_width(inner.width()));
    // The field's own focus (the response `put` answers is its frame's): kept while it has the keyboard, done once it
    // lets it go (a press elsewhere, Enter on one line).
    let now = ui.memory(|m| m.has_focus(id));
    let done = focused && !now;
    let parsed = parse(kind, &buf);
    if now || (done && parsed.is_none()) {
        let bad = done && parsed.is_none();
        ui.data_mut(|d| d.insert_temp(id, (buf.clone(), bad)));
    } else if done {
        ui.data_mut(|d| d.remove::<(String, bool)>(id));
    }
    (done && buf != stored).then_some(parsed).flatten()
}

/// A box showing `label` with an arrow; a press opens menu `key` under it. Answers whether it was pressed.
fn picker(app: &mut App, ui: &Ui, rect: Rect, z: f32, key: &str, label: &str) -> bool {
    let t = app.theme;
    let r = ui.interact(rect, Id::NULL.with(("blk-pick", key)), Sense::click());
    field_box(app, ui, rect, z, app.editors.menus.contains_key(key), false);
    draw::text(ui, rect.left() + 6.0 * z, rect.center().y - 7.5 * z, 15.0 * z, label, sans(11.0 * z, 400.0), t.fg, Align2::LEFT_TOP, Some(rect.width() - 20.0 * z));
    let at = Pos2::new(rect.right() - 12.0 * z, rect.center().y - 2.0 * z);
    ui.painter().add(egui::Shape::line(vec![at, at + Vec2::new(3.5 * z, 4.0 * z), at + Vec2::new(7.0 * z, 0.0)], Stroke::new(1.3 * z, t.fg_muted)));
    if r.clicked() {
        tools::open_menu(app, key, Pos2::new(rect.left().round(), (rect.bottom() + 2.0).round()));
    }
    r.clicked()
}

/// Menu `key` while it is open, drawn over everything (the form's scrolled area would cut it).
fn menu<T: Clone>(app: &mut App, ui: &mut Ui, key: &str, items: &[crate::menu::Item<T>]) -> Option<T> {
    let mut free = ui.new_child(egui::UiBuilder::new());
    free.set_clip_rect(ui.ctx().content_rect());
    tools::menu(app, &mut free, key, items)
}

/// What a press in the form chose.
#[derive(Clone)]
enum Pick {
    Value(String, Value),
    Credential(String, Value),
    NewCredential(String),
    OpenCredentials,
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let (t, x) = (app.theme, app.texts);
    let (z, r) = (card.zoom, card.rect);
    let id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let b = card.node["content"][BLOCK].clone();
    let ws = workspace(app, card.workspace_id);
    let service = b["service"].as_str().unwrap_or_default().to_owned();
    let version = b["version"].as_f64().unwrap_or(1.0);
    let chain = cells::block_chain_of(&ws, &id);
    let busy = blocks::busy(&id);
    let ctx = ui.ctx().clone();
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(r));
    ui.set_clip_rect(r.intersect(ui.clip_rect()));
    let kind = b["type"].as_str().unwrap_or_default().to_owned();
    let look = look(&kind);
    let o = &b["output"];
    // The last output seen: a new one (a run just ended) lights the block for FLASH s; none on the first sight.
    let now = ui.input(|i| i.time);
    let seen_key = Id::NULL.with(("blk-seen", id.as_str()));
    let stamp = o["at"].as_str().unwrap_or_default().to_owned();
    let since = match ui.data(|d| d.get_temp::<(String, f64)>(seen_key)) {
        Some((s, at)) if s == stamp => at,
        seen => {
            let at = if seen.is_some() { now } else { f64::NEG_INFINITY };
            ui.data_mut(|d| d.insert_temp(seen_key, (stamp.clone(), at)));
            at
        }
    };
    let flash = (now - since) as f32;
    let face_state = match (busy, o["status"].as_str()) {
        (true, _) => State::Running,
        (_, Some("success")) => State::Done,
        (_, Some("error")) => State::Failed,
        _ => State::Idle,
    };
    if busy || flash < FLASH {
        ctx.request_repaint();
    }
    // The card's edge: a light running round it while its chain runs, green for a moment after, red after an error.
    let radius = 8.125 * z;
    match face_state {
        State::Running => comet(ui, draw::rounded_path(r.shrink(z), radius), look.1, 2.0 * z, now, 2.4),
        State::Done if flash < FLASH => draw::rounded(ui, r, radius, Color32::TRANSPARENT, Stroke::new(2.0 * z, t.success.gamma_multiply(1.0 - flash / FLASH))),
        State::Failed => draw::rounded(ui, r, radius, Color32::TRANSPARENT, Stroke::new(z, t.destructive.gamma_multiply(0.7))),
        _ => {}
    }

    // The header: the node's tile, name and what it does; at the right its place in the chain, the fold and Run.
    let mid = r.top() + 14.0 * z;
    tile(app, ui, Rect::from_min_size(Pos2::new(r.left() + 8.0 * z, r.top() + 7.0 * z), Vec2::splat(32.0 * z)), look, face_state, flash, now, z);
    // Own (owner request 2026-11-24, BUGS #214): the X at the right end, Run left of it.
    let x_room = if super::shows_x(app) { 22.0 * z } else { 0.0 };
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 24.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, card.node["id"].as_str().unwrap_or_default());
    let button = Rect::from_min_size(Pos2::new(r.right() - 24.0 * z - x_room, r.top() + 4.0 * z), Vec2::splat(20.0 * z));
    let fold = button.translate(Vec2::new(-22.0 * z, 0.0));
    let mut right = fold.left() - 6.0 * z;
    if chain.len() > 1 {
        let at = chain.iter().position(|c| *c == id).map_or(0, |i| i + 1);
        right -= draw::text(ui, right, mid - 7.7 * z, 15.4 * z, &x.call("notebook.place", &[&at.to_string(), &chain.len().to_string()]), sans(11.0 * z, 400.0), t.fg_muted, Align2::RIGHT_TOP, None) + 6.0 * z;
    }
    let left = r.left() + 48.0 * z;
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, b["name"].as_str().unwrap_or_default(), sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some((right - left).max(0.0)));
    let press = ui.interact(button, Id::NULL.with(("blk-run", id.as_str())), Sense::click()).on_hover_text(x.get("blocks.run"));
    if press.hovered() {
        draw::fill(ui, button, 6.0 * z, t.bg_hover);
    }
    crate::ui::glyph(app, ui, "play", button.center() - Vec2::splat(6.0 * z), 12.0 * z, if press.hovered() || busy { t.accent } else { t.fg_muted });
    let go = press.clicked() && !busy;
    // The fold: the form kept open while the block is not selected.
    let open_key = Id::NULL.with(("blk-open", id.as_str()));
    let pinned = ui.data(|d| d.get_temp::<bool>(open_key)).unwrap_or(false);
    let fr = ui.interact(fold, Id::NULL.with(("blk-fold", id.as_str())), Sense::click()).on_hover_text(tools::pick(app, "Manter os campos abertos", "Keep the fields open"));
    if fr.hovered() || pinned {
        draw::fill(ui, fold, 6.0 * z, t.bg_hover);
    }
    crate::ui::glyph(app, ui, if pinned { "chevron-up" } else { "chevron-down" }, fold.center() - Vec2::splat(6.0 * z), 12.0 * z, if fr.hovered() { t.fg } else { t.fg_muted });
    if fr.clicked() {
        ui.data_mut(|d| d.insert_temp(open_key, !pinned));
    }

    // While its service is off or starting, the block says so (Ligar starts it again).
    let state = crate::extensions::service(app, &service);
    let waiting = !matches!(state, crate::extensions::Service::On);
    let desc = if waiting { None } else { blocks::known(&ctx, &service, "type", &[&kind]) };
    let line = summary(&kind, &b["parameters"], app.texts.english)
        .or_else(|| desc.as_ref().and_then(|d| d.as_ref().ok()).and_then(|d| d["description"].as_str().map(str::to_owned)))
        .unwrap_or_default();
    draw::text(ui, left, r.top() + 24.0 * z, 15.0 * z, &line, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some((r.right() - 10.0 * z - left).max(0.0)));

    // The form while the block is selected, kept open, or a field, menu or new credential of it is in use (a field
    // keeps its text only once it lets the keyboard go: the form stays the frame after).
    let edit_key = Id::NULL.with(("blk-editing", id.as_str()));
    let menu_open = app.editors.menus.keys().any(|k| k.starts_with(&format!("blk-menu:{id}:")) || k.starts_with(&format!("blk-cred:{id}:")));
    let editing = ui.data(|d| d.get_temp::<bool>(edit_key).unwrap_or(false) || d.get_temp::<String>(Id::NULL.with(("blk-newcred", id.as_str()))).is_some());
    let show_form = card.selected || pinned || menu_open || editing;
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + HEADER * z), r.max);
    let out_h = match (o.is_object() || busy, show_form) {
        (false, _) => 0.0,
        (true, true) => (body.height() * 0.36).max(40.0 * z),
        (true, false) => body.height() * 0.45,
    };
    let form = Rect::from_min_max(body.min, Pos2::new(body.right(), body.bottom() - out_h));
    let mut picked: Option<Pick> = None;
    let mut fields: Vec<Id> = vec![];
    if waiting {
        let server = crate::extensions::app_spec(app, &service).and_then(|s| s["name"].as_str().map(str::to_owned)).unwrap_or_default();
        let off = matches!(state, crate::extensions::Service::Off);
        let text = x.call(if off { "serviceItem.off" } else { "serviceItem.starting" }, &[&server]);
        // Own (BUGS #403): the block keeps its face (the tile large) while its service is off; the line and Ligar under it.
        let big = Rect::from_center_size(Pos2::new(form.center().x, form.center().y - 30.0 * z), Vec2::splat(64.0 * z));
        tile(app, ui, big, look, State::Idle, FLASH, now, z);
        draw::text(ui, form.center().x, big.bottom() + 12.0 * z, 15.0 * z, &text, sans(11.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(form.width() - 2.0 * PAD * z));
        let on = Rect::from_center_size(Pos2::new(form.center().x, big.bottom() + 46.0 * z), Vec2::new(70.0 * z, 23.0 * z));
        if off && crate::ui::plain_button(ui, Id::NULL.with(("blk-on", id.as_str())), on, 6.0 * z, t.accent, None, x.get("serviceItem.on"), sans(11.0 * z, 500.0), Color32::WHITE, true).clicked() {
            crate::extensions::start_service(app, &service);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    } else if !show_form {
        // The face: the tile large, the state under it, a hint that a press shows the fields.
        let big = Rect::from_center_size(Pos2::new(form.center().x, form.center().y - 18.0 * z), Vec2::splat(64.0 * z));
        tile(app, ui, big, look, face_state, flash, now, z);
        let (status, ink) = status_of(app, o, busy);
        draw::text(ui, form.center().x, big.bottom() + 12.0 * z, 15.0 * z, &status, sans(11.0 * z, 500.0), ink, Align2::CENTER_TOP, Some(form.width() - 2.0 * PAD * z));
        draw::text(ui, form.center().x, big.bottom() + 30.0 * z, 15.0 * z, tools::pick(app, "Clique para ver os campos", "Click to see the fields"), sans(10.5 * z, 400.0), t.fg_subtle, Align2::CENTER_TOP, Some(form.width() - 2.0 * PAD * z));
    }
    match desc.filter(|_| show_form) {
        None if waiting || !show_form => {}
        None => drop(draw::text(ui, r.left() + PAD * z, form.top() + 8.0 * z, 15.0 * z, x.get("blocks.loading"), sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(form.width()))),
        Some(Err(e)) => drop(draw::text(ui, r.left() + PAD * z, form.top() + 8.0 * z, 15.0 * z, &e, sans(11.0 * z, 400.0), t.destructive, Align2::LEFT_TOP, Some(form.width() - 2.0 * PAD * z))),
        Some(Ok(d)) => {
            let shown = shown_properties(&d, &b["parameters"], version);
            let creds = credential_types(&d, &b["parameters"], version);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(form).id_salt(("blk-form", id.as_str())));
            child.set_clip_rect(form.intersect(ui.clip_rect()));
            child.style_mut().spacing.item_spacing = Vec2::ZERO;
            child.style_mut().spacing.scroll.floating = true;
            let width = form.width() - 2.0 * PAD * z;
            egui::ScrollArea::vertical().id_salt(("blk-form-scroll", id.as_str())).auto_shrink([false, false]).show(&mut child, |ui| {
                ui.add_space((6.0 * z).round());
                // The node's type under the header.
                let row = |ui: &mut Ui, h: f32| ui.allocate_exact_size(Vec2::new(form.width(), (h * z).round()), Sense::hover()).0;
                let line = row(ui, 16.0);
                draw::text(ui, line.left() + PAD * z, line.top(), 15.0 * z, &format!("{} · v{}", d["name"].as_str().unwrap_or_default(), version), sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
                for p in &shown {
                    let (name, kind) = (p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default());
                    let label = p["displayName"].as_str().unwrap_or(name);
                    let value = b["parameters"].get(name).cloned().unwrap_or_else(|| p["default"].clone());
                    if kind == "notice" {
                        let label = plain(label);
                        let h = 15.0 * crate::ui::wrap(ui, &label, sans(10.5 * z, 400.0), width).len().max(1) as f32 + 4.0;
                        let at = row(ui, h);
                        for (i, l) in crate::ui::wrap(ui, &label, sans(10.5 * z, 400.0), width).iter().enumerate() {
                            draw::text(ui, at.left() + PAD * z, at.top() + i as f32 * 15.0 * z, 15.0 * z, l, sans(10.5 * z, 400.0), t.warning, Align2::LEFT_TOP, None);
                        }
                        continue;
                    }
                    let at = row(ui, 17.0);
                    let star = if p["required"] == true { " *" } else { "" };
                    draw::text(ui, at.left() + PAD * z, at.top() + 2.0 * z, 15.0 * z, &format!("{label}{star}"), sans(10.5 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
                    let expression = value.as_str().is_some_and(|s| s.starts_with('='));
                    let fid = Id::NULL.with(("blk-field", id.as_str(), name));
                    fields.push(fid);
                    let key = format!("blk-menu:{id}:{name}");
                    let simple = SIMPLE.contains(&kind) || expression;
                    let code = p["typeOptions"]["editor"].is_string() || p["typeOptions"]["rows"].as_u64().is_some_and(|r| r > 1);
                    let rows = if kind == "json" || code || !simple { p["typeOptions"]["rows"].as_u64().unwrap_or(if code { 8 } else { 5 }).clamp(3, 12) as usize } else { 1 };
                    let h = if rows > 1 { rows as f32 * 14.5 + 8.0 } else { 22.0 };
                    let rect = row(ui, h + 6.0);
                    let rect = Rect::from_min_size(rect.min + Vec2::new(PAD * z, 0.0), Vec2::new(width, h * z));
                    match kind {
                        _ if expression => if let Some(v) = text_field(app, ui, rect, z, fid, &value, "string", rows) { picked = Some(Pick::Value(name.into(), v)) },
                        "boolean" => {
                            let on = value == true;
                            let tick = Rect::from_min_size(rect.min + Vec2::new(0.0, 4.0 * z), Vec2::splat(14.0 * z));
                            let pr = ui.interact(tick, fid, Sense::click());
                            draw::rounded(ui, tick, 3.5 * z, if on { t.accent } else { t.bg }, Stroke::new(1.0, if on { t.accent } else { t.border_strong }));
                            if on {
                                draw::text(ui, tick.center().x, tick.top(), 14.0 * z, "✓", sans(10.0 * z, 600.0), Color32::WHITE, Align2::CENTER_TOP, None);
                            }
                            if pr.clicked() {
                                picked = Some(Pick::Value(name.into(), json!(!on)));
                            }
                        }
                        "options" | "multiOptions" | "credentialsSelect" => {
                            let options: Vec<(String, Value)> = if kind == "credentialsSelect" && name == "genericAuthType" {
                                GENERIC.iter().map(|g| (g.to_string(), json!(g))).collect()
                            } else {
                                p["options"].as_array().into_iter().flatten().map(|o| (o["name"].as_str().unwrap_or_default().to_owned(), o["value"].clone())).collect()
                            };
                            if options.is_empty() {
                                if let Some(v) = text_field(app, ui, rect, z, fid, &value, "string", 1) { picked = Some(Pick::Value(name.into(), v)) }
                                continue;
                            }
                            let chosen: Vec<&Value> = if kind == "multiOptions" { value.as_array().map(|a| a.iter().collect()).unwrap_or_default() } else { vec![&value] };
                            let label = options.iter().filter(|(_, v)| chosen.iter().any(|c| same(c, v))).map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ");
                            picker(app, ui, rect, z, &key, if label.is_empty() { "—" } else { &label });
                            let items: Vec<crate::menu::Item<Value>> = options.iter().map(|(n, v)| {
                                let row = crate::menu::Item::row(n.clone(), v.clone());
                                if chosen.iter().any(|c| same(c, v)) { row.icon("check") } else { row }
                            }).collect();
                            if let Some(v) = menu(app, ui, &key, &items) {
                                picked = Some(Pick::Value(name.into(), if kind == "multiOptions" {
                                    let mut now: Vec<Value> = chosen.into_iter().cloned().collect();
                                    match now.iter().position(|c| same(c, &v)) { Some(i) => drop(now.remove(i)), None => now.push(v) }
                                    json!(now)
                                } else { v }));
                            }
                        }
                        _ => {
                            let kind = if SIMPLE.contains(&kind) { kind } else { "nested" };
                            if let Some(v) = text_field(app, ui, rect, z, fid, &value, kind, rows) { picked = Some(Pick::Value(name.into(), v)) }
                        }
                    }
                }
                // The credentials the node takes: one of n8n's, a new one, or n8n's own page.
                for kind in &creds {
                    let at = row(ui, 17.0);
                    let info = blocks::known(&ctx, &service, "credential-type", &[kind]);
                    let shown = info.as_ref().and_then(|i| i.as_ref().ok()).and_then(|i| i["name"].as_str()).unwrap_or(kind.as_str()).to_owned();
                    draw::text(ui, at.left() + PAD * z, at.top() + 2.0 * z, 15.0 * z, &x.call("blocks.credential", &[&shown]), sans(10.5 * z, 500.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
                    let rect = row(ui, 28.0);
                    let rect = Rect::from_min_size(rect.min + Vec2::new(PAD * z, 0.0), Vec2::new(width, 22.0 * z));
                    let key = format!("blk-cred:{id}:{kind}");
                    let mine = &b["credentials"][kind.as_str()];
                    let list = blocks::known(&ctx, &service, "credentials", &[kind]);
                    picker(app, ui, rect, z, &key, mine["name"].as_str().unwrap_or("—"));
                    let mut items: Vec<crate::menu::Item<Pick>> = list.and_then(Result::ok).and_then(|l| l.as_array().cloned()).unwrap_or_default().into_iter()
                        .map(|c| crate::menu::Item::row(c["name"].as_str().unwrap_or_default().to_owned(), Pick::Credential(kind.clone(), json!({ "id": c["id"], "name": c["name"] })))).collect();
                    items.push(crate::menu::Item::separator());
                    let oauth = info.and_then(Result::ok).is_some_and(|i| i["oauth"] == true);
                    items.push(if oauth { crate::menu::Item::row(x.get("blocks.credentialInService"), Pick::OpenCredentials).icon("globe") }
                        else { crate::menu::Item::row(x.get("blocks.newCredential"), Pick::NewCredential(kind.clone())).icon("plus") });
                    if let Some(p) = menu(app, ui, &key, &items) {
                        picked = Some(p);
                    }
                    new_credential(app, ui, &ctx, &service, &id, &mut picked, kind, width, z, form.left() + PAD * z);
                }
                ui.add_space((8.0 * z).round());
            });
        }
    }
    let focused = ui.memory(|m| m.focused());
    ui.data_mut(|d| d.insert_temp(edit_key, focused.is_some_and(|f| fields.contains(&f))));
    match picked {
        Some(Pick::Value(name, v)) => set_param(app, card.workspace_id, &id, &service, &b, &name, v),
        Some(Pick::Credential(kind, c)) => {
            let mut creds = if b["credentials"].is_object() { b["credentials"].clone() } else { json!({}) };
            creds[kind.as_str()] = c;
            save(app, card.workspace_id, &id, &service, json!({ "credentials": creds }));
        }
        Some(Pick::NewCredential(kind)) => ui.data_mut(|d| { d.insert_temp(Id::NULL.with(("blk-newcred", id.as_str())), kind); }),
        Some(Pick::OpenCredentials) => crate::extensions::open_service_page(app, card.workspace_id, &service, "/orkestri/login?token=${token}&next=%2Fhome%2Fcredentials", (r.center().x as f64, r.center().y as f64)),
        None => {}
    }
    if go {
        blocks::run(&service, card.workspace_id, blocks::spec(&workspace(app, card.workspace_id), &id));
    }

    // The node's last output, under a rule.
    if out_h <= 0.0 {
        return;
    }
    let out = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - out_h), r.max);
    ui.painter().hline(out.x_range(), out.top(), Stroke::new(z, t.border));
    let (status, ink) = status_of(app, o, busy);
    draw::text(ui, out.left() + PAD * z, out.top() + 5.0 * z, 15.0 * z, &status, sans(10.5 * z, 500.0), ink, Align2::LEFT_TOP, Some(out.width() - 2.0 * PAD * z));
    let items = Rect::from_min_max(out.min + Vec2::new(0.0, 22.0 * z), out.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(items).id_salt(("blk-out", id.as_str())));
    child.set_clip_rect(items.intersect(ui.clip_rect()));
    child.style_mut().spacing.scroll.floating = true;
    egui::ScrollArea::vertical().id_salt(("blk-out-scroll", id.as_str())).auto_shrink([false, false]).show(&mut child, |ui| {
        let mut job = egui::text::LayoutJob::simple(o["items"].as_str().unwrap_or_default().to_owned(), FontId::monospace(10.0 * z), t.fg, items.width() - 2.0 * PAD * z);
        job.round_output_to_gui = false;
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(items.width(), g.size().y.ceil() + 8.0 * z), Sense::hover());
        ui.painter().galley(rect.min + Vec2::new(PAD * z, 0.0), g, t.fg);
    });
}

/// The form of a new credential of type `kind` (its fields from the service's description of the type), while the
/// block's credential menu asked for it; Criar makes it in the service and picks it.
#[allow(clippy::too_many_arguments)]
fn new_credential(app: &mut App, ui: &mut Ui, ctx: &egui::Context, service: &str, id: &str, picked: &mut Option<Pick>, kind: &str, width: f32, z: f32, left: f32) {
    let (t, x) = (app.theme, app.texts);
    let open = Id::NULL.with(("blk-newcred", id));
    if ui.data(|d| d.get_temp::<String>(open)).as_deref() != Some(kind) {
        return;
    }
    let Some(Ok(info)) = blocks::known(ctx, service, "credential-type", &[kind]) else { return };
    let values = Id::NULL.with(("blk-newcred-values", id));
    // The credential's own name apart from its fields (a header credential has a field `name`).
    let mut data: Value = ui.data(|d| d.get_temp::<Value>(values)).unwrap_or_else(|| json!({ "__name": info["name"] }));
    let fields = std::iter::once(json!({ "name": "__name", "displayName": x.get("blocks.credentialName"), "type": "string" }))
        .chain(info["properties"].as_array().cloned().unwrap_or_default().into_iter().filter(|p| ["string", "number", "boolean", "options"].contains(&p["type"].as_str().unwrap_or_default())));
    for f in fields {
        let name = f["name"].as_str().unwrap_or_default().to_owned();
        let at = ui.allocate_exact_size(Vec2::new(width, 17.0 * z), Sense::hover()).0;
        draw::text(ui, left, at.top() + 2.0 * z, 15.0 * z, f["displayName"].as_str().unwrap_or(&name), sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(width));
        let rect = ui.allocate_exact_size(Vec2::new(width, 26.0 * z), Sense::hover()).0;
        let rect = Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(width, 22.0 * z));
        let fid = Id::NULL.with(("blk-newcred-field", id, name.as_str()));
        let v = data.get(&name).cloned().unwrap_or_else(|| f["default"].clone());
        if let Some(v) = text_field(app, ui, rect, z, fid, &v, if f["type"] == "number" { "number" } else { "string" }, 1) {
            data[name.as_str()] = v;
        }
    }
    ui.data_mut(|d| d.insert_temp(values, data.clone()));
    let rect = ui.allocate_exact_size(Vec2::new(width, 30.0 * z), Sense::hover()).0;
    let make = Rect::from_min_size(Pos2::new(left, rect.top() + 3.0 * z), Vec2::new(70.0 * z, 23.0 * z));
    if crate::ui::plain_button(ui, Id::NULL.with(("blk-newcred-make", id)), make, 6.0 * z, t.accent, None, x.get("blocks.create"), sans(11.0 * z, 500.0), Color32::WHITE, true).clicked() {
        let name = data["__name"].as_str().unwrap_or(kind).to_owned();
        let mut secret = data.clone();
        secret.as_object_mut().map(|o| o.remove("__name"));
        let (service, kind, node) = (service.to_owned(), kind.to_owned(), id.to_owned());
        ui.data_mut(|d| { d.remove::<String>(open); d.remove::<Value>(values); });
        // Made on a thread; the block then uses it (the card's list read again).
        let ws = app.active_id().unwrap_or_default().to_owned();
        let creds = app.store.state.workspaces.iter().find(|w| w["id"] == ws.as_str()).and_then(|w| w["nodes"].as_array()?.iter().find(|n| n["id"] == node.as_str()).cloned())
            .and_then(|n| cells::block(&n).map(|b| b["credentials"].clone())).filter(Value::is_object).unwrap_or_else(|| json!({}));
        std::thread::spawn(move || {
            if let Ok(made) = crate::app_bridge::call(&service, &service, "credential-new", &[json!(kind), json!(name), json!(secret.to_string())], "", std::time::Duration::from_secs(30)) {
                let made: Value = serde_json::from_str(&made).unwrap_or_default();
                blocks::forget(&service, "credentials", &[&kind]);
                let mut creds = creds;
                creds[kind.as_str()] = json!({ "id": made["id"], "name": made["name"] });
                blocks::keep(&ws, &node, json!({ "credentials": creds }));
            }
        });
        *picked = None;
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
    let b = card.node["content"][BLOCK].clone();
    let service = b["service"].as_str().unwrap_or_default().to_owned();
    let clicked = |r: Option<egui::Response>| r.is_some_and(|r| r.clicked());
    if clicked(bar.tool(app, ui, "play", x.get("blocks.run"), false, blocks::busy(&id))) && !blocks::busy(&id) {
        blocks::run(&service, card.workspace_id, blocks::spec(&workspace(app, card.workspace_id), &id));
    }
    // The workflow these blocks build, in the service's own editor.
    if let Some(wf) = b["workflow"].as_str().filter(|w| !w.is_empty())
        && clicked(bar.tool(app, ui, "globe", x.get("blocks.openWorkflow"), false, false))
    {
        let path = format!("/orkestri/login?token=${{token}}&next=%2Fworkflow%2F{wf}");
        let (cx, cy) = (card.rect.center().x as f64, card.rect.center().y as f64);
        crate::extensions::open_service_page(app, card.workspace_id, &service, &path, (cx, cy));
    }
    bar.separator(app, ui);
    let mut ask = bar.link_tools(app, ui, &id, links, connecting);
    bar.separator(app, ui);
    if clicked(bar.trash(app, ui, x.get("blocks.delete"))) {
        ask = Some(Ask::Delete);
    }
    ask
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #110: a node's form shows what its displayOptions allow (Code's code field of its mode, Set's assignments only
    // from version 3.3 on, HTTP Request's credential by its authentication), one field per name; values typed are kept
    // as their type says, an expression always as text.
    #[test]
    fn a_nodes_form_follows_its_description() {
        let code = json!({ "properties": [
            { "name": "mode", "type": "options", "default": "runOnceForAllItems", "options": [{ "name": "All", "value": "runOnceForAllItems" }, { "name": "Each", "value": "runOnceForEachItem" }] },
            { "name": "jsCode", "type": "string", "default": "all", "displayOptions": { "show": { "@version": [2], "mode": ["runOnceForAllItems"] } } },
            { "name": "jsCode", "type": "string", "default": "each", "displayOptions": { "show": { "@version": [2], "mode": ["runOnceForEachItem"] } } },
            { "name": "assignments", "type": "assignmentCollection", "displayOptions": { "hide": { "@version": [3, 3.1, 3.2] } } },
            { "name": "late", "type": "boolean", "displayOptions": { "show": { "@version": [{ "_cnd": { "gte": 3 } }] } } },
            { "name": "secret", "type": "hidden" }] });
        let names_of = |d: &Value, params: Value, v: f64| shown_properties(d, &params, v).iter().map(|p| (p["name"].as_str().unwrap().to_owned(), p["default"].as_str().unwrap_or("").to_owned())).collect::<Vec<_>>();
        let names = |params: Value, v: f64| names_of(&code, params, v);
        assert_eq!(names(json!({}), 2.0), [("mode".into(), "runOnceForAllItems".into()), ("jsCode".into(), "all".into()), ("assignments".into(), String::new())]);
        assert_eq!(names(json!({ "mode": "runOnceForEachItem" }), 2.0)[1].1, "each");
        assert!(!names(json!({}), 3.1).iter().any(|n| n.0 == "assignments") && names(json!({}), 3.4).iter().any(|n| n.0 == "late"));
        let http = json!({ "properties": [{ "name": "authentication", "type": "options", "default": "none" }],
            "credentials": [{ "fromParameter": "genericAuthType", "displayOptions": { "show": { "authentication": ["genericCredentialType"] } } }, { "name": "httpSslAuth", "displayOptions": { "show": { "x": [true] } } }] });
        assert!(credential_types(&http, &json!({}), 4.0).is_empty());
        assert_eq!(credential_types(&http, &json!({ "authentication": "genericCredentialType", "genericAuthType": "httpHeaderAuth" }), 4.0), ["httpHeaderAuth"]);
        assert_eq!((parse("number", "12"), parse("number", "1.5"), parse("number", "x")), (Some(json!(12)), Some(json!(1.5)), None));
        assert_eq!((parse("number", "={{ $json.n }}"), parse("json", "{\"a\":1}"), parse("json", "{")), (Some(json!("={{ $json.n }}")), Some(json!("{\"a\":1}")), None));
        assert_eq!((parse("nested", "{\"values\":[]}"), parse("nested", "[")), (Some(json!({ "values": [] })), None));
        // Slack: one `operation` per resource; what follows is shown by the operation of the resource shown.
        let slack = json!({ "properties": [
            { "name": "resource", "type": "options", "default": "message" },
            { "name": "operation", "type": "options", "default": "archive", "displayOptions": { "show": { "resource": ["channel"] } } },
            { "name": "operation", "type": "options", "default": "post", "displayOptions": { "show": { "resource": ["message"] } } },
            { "name": "select", "type": "options", "default": "channel", "displayOptions": { "show": { "resource": ["message"], "operation": ["post"] } } }] });
        assert_eq!(names_of(&slack, json!({}), 2.7).iter().map(|n| n.0.as_str()).collect::<Vec<_>>(), ["resource", "operation", "select"]);
        assert!(holds(&json!({ "_cnd": { "between": { "from": 1, "to": 3 } } }), &json!(2)) && !holds(&json!({ "_cnd": { "not": "a" } }), &json!("a")));
    }

    // Owner request 2026-11-29: each node shows its family's glyph (one the app has) and a line of what it does.
    #[test]
    fn a_node_shows_what_it_is_and_does() {
        assert!(LOOKS.iter().all(|(_, g, _)| crate::glyph::known(g).is_some()), "every glyph of LOOKS is in glyphs.txt");
        let g = |k: &str| look(k).0;
        assert_eq!([g("n8n-nodes-base.httpRequest"), g("n8n-nodes-base.if"), g("n8n-nodes-base.set"), g("n8n-nodes-base.respondToWebhook"), g("@n8n/n8n-nodes-langchain.agent"), g("n8n-nodes-base.splitInBatches"), g("x.unknown")],
            ["globe", "git-branch", "pencil", "reply", "brain", "repeat", "box"]);
        assert!(look("n8n-nodes-base.scheduleTrigger").2 && look("n8n-nodes-base.gmailTrigger") == ("mail", TALK, true) && !look("n8n-nodes-base.gmail").2);
        assert_eq!(look("n8n-nodes-base.formTrigger").0, "file-text");
        let s = |k: &str, p: Value| summary(&format!("n8n-nodes-base.{k}"), &p, false);
        assert_eq!(s("httpRequest", json!({ "url": "https://api.x/y" })).as_deref(), Some("GET https://api.x/y"));
        assert_eq!(s("scheduleTrigger", json!({ "rule": { "interval": [{ "field": "minutes", "minutesInterval": 5 }] } })).as_deref(), Some("a cada 5 min"));
        let cond = json!({ "conditions": { "conditions": [{ "leftValue": "={{ $json.total }}", "rightValue": 100, "operator": { "operation": "gt" } }] } });
        assert_eq!(s("if", cond).as_deref(), Some("se {{ $json.total }} > 100"));
        assert_eq!(s("set", json!({ "assignments": { "assignments": [{ "name": "a" }, { "name": "b" }, { "name": "c" }] } })).as_deref(), Some("3 campos: a, b, c"));
        assert_eq!(s("gmail", json!({ "sendTo": "ana@x.com" })).as_deref(), Some("enviar para ana@x.com"));
        assert_eq!(summary("n8n-nodes-base.wait", &json!({ "amount": 5, "unit": "minutes" }), true).as_deref(), Some("waits 5 min"));
        assert_eq!((s("httpRequest", json!({})), s("slack", json!({ "resource": "channel", "operation": "archive" }))), (None, None));
        assert_eq!(s("notion", json!({ "resource": "page", "operation": "get" })).as_deref(), Some("page · get"));
        let square = draw::rounded_path(Rect::from_min_size(Pos2::ZERO, Vec2::splat(10.0)), 0.0);
        let half = along(&square, 0.0, 0.5);
        assert!(half.first().is_some_and(|p| p.distance(square[0]) < 1e-3) && half.last().is_some_and(|p| p.distance(Pos2::new(0.0, 10.0)) < 1e-3), "{half:?}");
    }
}
