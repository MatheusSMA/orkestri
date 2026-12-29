// ui/src/cards/TerminalCard.jsx, ui/src/terminal-pool.js (what it knows of each terminal), ui/src/activity.js and their
// part of ui/styles/cards.css: the terminal card. A header of 28 px with the icon of what runs and the name (press it to
// rename), the screen of one real terminal (terminal_view.rs), and a foot of 16.25 px with the folder the terminal works
// in, what the person needs to know about it (badges), the topics of its chat and its process control.
//
// Entry points (the kind contract of cards/mod.rs):
//   paint(app, ui, card)               the header and the body inside `card.rect` at `card.zoom` (the canvas draws the
//                                      paper). Popovers and dialogs open in egui's foreground.
//   toolbar(app, ui, card, slot)       TerminalToolbar in the canvas's slot; `toolbar_of(.., tail)` lays the same tools
//                                      into someone else's bar (a band puts its own two in the place of the last).
//   create(app, fields), form(app, ui) the `create` and `Form` of the JS entry (form: the dialog that creates one).
//   command(app, workspace, node, what) the window events of the JSX: "rename", "edit", "copy", "paste", "select-all",
//                                      "chat" (the menu of the card and the canvas's shortcut send them).
//   on_event(app, name, payload)       the desktop's events the pool and activity.js follow (terminal.onExit, .onStopped,
//                                      .onSessionState, core.asksInFlight, core.transferActive, chat.onChanged).
pub(crate) mod composer;
pub(crate) mod dialog;
pub(crate) mod rich;
pub(crate) mod mention;
mod skills;

use crate::draw::{self, mono, sans};
use crate::terminal_view::{self, Look, View};
use crate::{App, cards::{Ask, Card, Link, tools::{self, Bar}}};
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use ork_pty::Manager;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub use dialog::{TerminalDialog, agent_of, glyph_of_icon, theme_of_terminal, SYMBOL_GLYPHS};

pub struct Labels {
    pub reload: &'static str,
    pub no_processes: &'static str,
    pub rename: &'static str,
    pub processes: &'static str,
    pub edit: &'static str,
    pub chat: &'static str,
    pub show_terminal: &'static str,
    pub panel: &'static str,
    pub no_messages: &'static str,
    pub no_messages_hint: &'static str,
    /// Own (BUGS #356): a tool call still running, and one done.
    pub tool_running: &'static str,
    pub tool_done: &'static str,
    pub topic_names: [&'static str; 7],
    pub topic_now: &'static str,
    pub topic_filled: &'static str,
    pub topic_empty: &'static str,
    pub today: &'static str,
    pub working: &'static str,
    pub code: &'static str,
    pub copy_code: &'static str,
    pub not_sent_title: &'static str,
    pub not_sent_body: &'static str,
    pub ok: &'static str,
    pub composer: &'static str,
    pub composer_pin: &'static str,
    pub composer_hide: &'static str,
    pub restart: &'static str,
    pub remove: &'static str,
    pub composer_hint: &'static str,
    pub quick_hint: &'static str,
    pub attach: &'static str,
    pub send: &'static str,
    pub not_sent: &'static str,
    /// Own (BUGS #509): the docked bar's hint (Esc stops the agent there).
    pub chat_hint: &'static str,
    /// Own (BUGS #510): over a chat whose terminal runs no agent.
    pub shell_only: &'static str,
    /// Own (BUGS #516): the pill that goes on in the shell ("{}": its name).
    pub continue_in: &'static str,
}

// LABELS of TerminalCard.jsx (the card's own table, picked by the language as `pick` does). `working` and
// `composer_hint` are its two functions of the terminal's name, filled where they are drawn.
const PT: Labels = Labels {
    reload: "Recarregar", no_processes: "Os detalhes dos processos não estão disponíveis agora.",
    rename: "Renomear terminal", processes: "Processos", edit: "Editar terminal", chat: "Mostrar chat", show_terminal: "Mostrar terminal", panel: "Mostrar painel",
    no_messages: "Ainda não há mensagens", no_messages_hint: "Envie uma mensagem e o agente responderá aqui.", tool_running: "rodando", tool_done: "ok",
    topic_names: ["Tópico Azul", "Tópico Roxo", "Tópico Rosa", "Tópico Vermelho", "Tópico Laranja", "Tópico Amarelo", "Tópico Verde"],
    topic_now: "Tópico atual", topic_filled: "Tem mensagens", topic_empty: "Vazio", today: "Hoje", working: "{} está trabalhando…",
    code: "Código", copy_code: "Copiar código", not_sent_title: "Não foi possível enviar a mensagem",
    not_sent_body: "O Orkestri não conseguiu enviar nem salvar esta mensagem. Seu rascunho continua aqui.", ok: "OK", composer: "Mostrar o Compositor de Prompts",
    composer_pin: "Fixar o Compositor de Prompts Abaixo", composer_hide: "Ocultar o Compositor de Prompts", restart: "Reiniciar terminal", remove: "Excluir terminal",
    composer_hint: "Mensagem para {}. @ para mencionar · Esc para fechar", quick_hint: "Prompt rápido... (@ menciona agentes e notas)", attach: "Anexar arquivo", send: "Enviar",
    not_sent: "Não foi possível enviar a mensagem", chat_hint: "Mensagem para {}. @ para mencionar · Esc para parar",
    shell_only: "Nenhum agente rodando: este terminal está no shell, e o que você mandar vira comando.", continue_in: "Continuar no {}",
};
const EN: Labels = Labels {
    reload: "Reload", no_processes: "The details of the processes are not available now.",
    rename: "Rename terminal", processes: "Processes", edit: "Edit terminal", chat: "Show chat", show_terminal: "Show terminal", panel: "Show panel",
    no_messages: "No messages yet", no_messages_hint: "Send a message and the agent will answer here.", tool_running: "running", tool_done: "ok",
    topic_names: ["Blue topic", "Purple topic", "Pink topic", "Red topic", "Orange topic", "Yellow topic", "Green topic"],
    topic_now: "Current topic", topic_filled: "Has messages", topic_empty: "Empty", today: "Today", working: "{} is working…",
    code: "Code", copy_code: "Copy code", not_sent_title: "The message could not be sent",
    not_sent_body: "Orkestri could neither send nor save this message. Your draft is still here.", ok: "OK", composer: "Show the Prompt Composer",
    composer_pin: "Pin the Prompt Composer Below", composer_hide: "Hide the Prompt Composer", restart: "Restart terminal", remove: "Delete terminal",
    composer_hint: "Message for {}. @ to mention · Esc to close", quick_hint: "Quick prompt... (@ mentions agents and notes)", attach: "Attach file", send: "Send",
    not_sent: "The message could not be sent", chat_hint: "Message for {}. @ to mention · Esc to stop",
    shell_only: "No agent running: this terminal is at its shell, and what you send runs as a command.", continue_in: "Continue in {}",
};

pub fn labels(app: &App) -> &'static Labels {
    if app.texts.english { &EN } else { &PT }
}

// The colour of each of the seven topics, as the original names them.
const TOPIC_COLORS: [u32; 7] = [0x0a7aff, 0x953d96, 0xf74f9e, 0xff5257, 0xf7821b, 0xffc600, 0x62ba46];

/// The composer: ONE state for the app (TerminalCard.jsx `COMPOSER`): off, inside (over the foot of the screen of the
/// selected terminal, scaled with it) or pinned (under the card, 560 by 36 on the screen whatever the zoom).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Level {
    #[default]
    Off,
    Inside,
    Pinned,
}

/// What the pool tells of a terminal: { running, exitCode, state, reason, stop } (terminal-pool.js STOPPED).
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub running: bool,
    pub exit_code: Option<i64>,
    pub state: String,
    pub reason: Option<String>,
    pub stop: Option<&'static str>,
}

impl Default for Status {
    fn default() -> Self {
        Status { running: false, exit_code: None, state: "none".into(), reason: None, stop: None }
    }
}

/// What stopping a terminal left behind, from the report of terminal.kill (terminal-pool.js `stopOutcome`): 'ended' when
/// every process is confirmed gone, 'unconfirmed' when something may still be running.
pub fn stop_outcome(report: &Value) -> &'static str {
    if report["closed"] != true {
        return "ended";
    }
    let left = report["left"].as_array().is_some_and(|l| !l.is_empty());
    let truthy = |v: &Value| !(v.is_null() || v == false || v == "" || v == 0);
    if truthy(&report["unconfirmed"]) || left || report["shellLeft"] == false || truthy(&report["error"]) { "unconfirmed" } else { "ended" }
}

#[derive(Default)]
struct Chat {
    /// The key it was read for: (workspace, terminal, topic, clears); read again when it changes or the desktop says so.
    key: (String, String, i64, u32),
    value: Option<Value>,
    /// How far the log is scrolled up from its end, in css px.
    up: f32,
    count: usize,
    /// Own (owner 2026-11-28, BUGS #389): the log's height at the last look, and whether something came under a log
    /// scrolled up (a "Nova resposta" button takes the person down); `stale`: the desktop said it changed.
    content: f32,
    fresh: bool,
    stale: bool,
    /// Own (owner report 2026-12-08, BUGS #531): its log laid out, dropped when the chat is read again.
    laid: Option<Laid>,
}

/// BUGS #531: a chat's rows, their text parsed, and the sizes of its text, code and rich rows for a width and size of
/// the log (`at`).
struct Laid {
    rows: Vec<Row>,
    parsed: Vec<Option<Vec<rich::Block>>>,
    at: Option<(f32, f32, Style)>,
    sizes: Vec<(f32, f32)>,
}

struct Processes {
    id: String,
    /// The control that opened it: its own press toggles it.
    control: Rect,
    /// The card's right and bottom on screen: the list opens under it, right edges aligned.
    anchor: Pos2,
    list: Option<Value>,
    read_at: f64,
}

/// Everything the terminal cards keep between frames (App field `terminals`).
#[derive(Default)]
pub struct Terminals {
    /// SERVICE PLUG: the pseudo-terminals and their screens. Until the desktop crate owns a TerminalService the app has
    /// none and screens show their paper only; the test scene (`scene`) makes its own. When the service lands, set this
    /// to `service.manager().clone()` once at start: writes and resizes then reach the same terminals the desktop runs.
    pub manager: Option<Manager>,
    views: HashMap<String, View>,
    status: HashMap<String, Status>,
    /// core.asksInFlight: request id -> { fromTerminalId, toTerminalId }; core.transferActive: connections in use.
    asks: serde_json::Map<String, Value>,
    transfers: HashSet<String>,
    /// Own (BUGS #113): link id -> until when it shows in use, something having just crossed it.
    lit: HashMap<String, Instant>,
    /// Own (BUGS #141): what is travelling a link now, for the animation along it.
    flights: Vec<Flight>,
    level: Level,
    away: bool,
    focus_composer: bool,
    drafts: HashMap<String, String>,
    composer: composer::State,
    /// The `@` picker of a terminal's own input (mention.rs).
    mention: mention::State,
    /// The pinned composer of this frame, drawn with the tool bar: (card, terminal, title, chat, card rect, zoom).
    pinned: Option<(String, String, String, bool, Rect, f32)>,
    /// Where it was drawn: the canvas keeps its presses off the cards under it.
    pinned_rect: Option<Rect>,
    /// The field of the composer drawn last: while it has the keyboard, its Escape is its own.
    composer_field: Option<Id>,
    failed: HashSet<String>,
    refused: bool,
    selected: HashSet<String>,
    renaming: Option<(String, String, bool)>,
    dialog: Option<TerminalDialog>,
    processes: Option<Processes>,
    chats: HashMap<String, Chat>,
    cleared: u32,
    bubbles: HashMap<String, egui::TextureHandle>,
    copy: Option<String>,
    /// Own (BUGS #640): the terminal whose menu's Colar found a picture: its screen pastes it at the next paint.
    paste_picture: Option<String>,
    /// (name of the terminal being made, its responsibility).
    pending_role: Option<(String, String)>,
    form_done: bool,
    form_open: bool,
    started: HashSet<String>,
    /// Own (BUGS #356): the tool rows of the chats opened to their output (message ids; a group by its first one's).
    opened_tools: HashSet<String>,
    /// Own (BUGS #510): per terminal, when its shell was last looked at and whether an agent ran in it (None: unknown).
    agent_in: HashMap<String, (Instant, Option<bool>)>,
}

impl Terminals {
    fn status_of(&self, id: &str) -> Status {
        let mut status = self.status.get(id).cloned().unwrap_or_default();
        if let Some(manager) = &self.manager {
            status.running = manager.is_running(id);
        }
        status
    }

    /// Own (owner request 2026-11-20, BUGS #113): link `id` carried something at `now`: it shows in use for LIT.
    pub(crate) fn light(&mut self, id: &str, now: Instant) {
        self.lit.insert(id.to_owned(), now + LIT);
    }

    /// Every link of `ws` between cards (or terminals) `a` and `b` lights (`links_between`), and something leaves `a`.
    pub(crate) fn light_between(&mut self, ws: &Value, a: &str, b: &str, now: Instant) {
        for id in links_between(ws, a, b) {
            self.light(&id, now);
            self.fly(&id, a, now);
        }
    }

    /// Own (BUGS #141): something leaves `from` along link `id` at `now`.
    fn fly(&mut self, id: &str, from: &str, now: Instant) {
        self.flights.retain(|f| now.saturating_duration_since(f.at) < crate::canvas::flight::LONGEST);
        self.flights.push(Flight { link: id.to_owned(), from: from.to_owned(), at: now });
    }

    /// Own (BUGS #141): what is travelling at `now` over `ms`: (link, the terminal or card it left, 0 to 1 of the way).
    pub(crate) fn flying(&mut self, now: Instant, ms: f32) -> Vec<(String, String, f32)> {
        self.flights.retain(|f| (now.saturating_duration_since(f.at).as_secs_f32() * 1000.0) < ms);
        self.flights.iter().map(|f| (f.link.clone(), f.from.clone(), now.saturating_duration_since(f.at).as_secs_f32() * 1000.0 / ms)).collect()
    }

    /// Link `id` is in use at `now`: a request is pending through it (core.transferActive), or it is still lit.
    pub(crate) fn in_use(&self, id: &str, now: Instant) -> bool {
        self.transfers.contains(id) || self.lit.get(id).is_some_and(|until| *until > now)
    }

    /// core.transferActive: `{ connectionId, active }` a request through that link starts or settles (its reply), and
    /// own (BUGS #113) `pulse: true` something crossed it at once (a `/command`, `--raw`, `check`); `{ workspaceId,
    /// from, to }` something crossed between those two (`see`, a note, `portal`, `code`, `cell`). Each lights it.
    fn transfer(&mut self, payload: &Value, workspaces: &[Value], now: Instant) {
        if let Some(connection) = payload["connectionId"].as_str() {
            if payload["pulse"] != true {
                if payload["active"] == true { self.transfers.insert(connection.to_owned()) } else { self.transfers.remove(connection) };
            }
            self.light(connection, now);
            if let Some(from) = payload["from"].as_str() {
                self.fly(connection, from, now);
                // Own (BUGS #408): the token meter counts what the asked end spends until it replies.
                if payload["reply"] == true {
                    crate::meter::answered(from);
                } else if let Some(to) = payload["to"].as_str().map(str::to_owned).or_else(|| {
                    workspaces.iter().flat_map(crate::canvas::links_of).find(|(id, _, _)| id == connection).map(|(_, a, b)| if a == from { b } else { a })
                }) {
                    crate::meter::asked(&to, connection);
                }
            }
        }
        if let (Some(a), Some(b), Some(ws)) = (payload["from"].as_str(), payload["to"].as_str(), workspaces.iter().find(|w| w["id"] == payload["workspaceId"])) {
            self.light_between(ws, a, b, now);
        }
    }

    /// When the next lit link goes out (the canvas asks for a frame then: an idle one paints nothing by itself).
    pub(crate) fn next_out(&mut self, now: Instant) -> Option<std::time::Duration> {
        self.lit.retain(|_, until| *until > now);
        self.lit.values().map(|until| *until - now).min()
    }
}

/// Own (BUGS #113): how long a link shows in use after something crossed it, so that an instant send is seen.
pub(crate) const LIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// Own (BUGS #141): something that left terminal (or card) `from` along link `link` at `at`.
struct Flight {
    link: String,
    from: String,
    at: Instant,
}

/// Own (BUGS #141): the link `a` of link ends (`a`, `b`) is where `from` is: a card of that name, or one in the group.
/// Matching is by card id or terminal id, the latter without regard to case (the core lower-cases the ids it gets).
pub(crate) fn leaves_from(ws: &Value, a: &str, from: &str) -> bool {
    ws["nodes"].as_array().into_iter().flatten()
        .find(|n| n["id"] == from || n["content"]["terminal"]["id"].as_str().is_some_and(|t| t.eq_ignore_ascii_case(from)))
        .is_some_and(|n| n["id"] == a || n["groupId"] == a)
}

/// Own (BUGS #113): the ids of the links of `ws` between `a` and `b` (card ids, or a terminal's own id): a link joining
/// them, one from `a` to a group `b` is in, or `b` itself when it is a link's id (a region has no card).
pub(crate) fn links_between(ws: &Value, a: &str, b: &str) -> Vec<String> {
    let card = |id: &str| ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == id || n["content"]["terminal"]["id"] == id);
    let id_of = |id: &str| card(id).and_then(|n| n["id"].as_str()).unwrap_or(id).to_owned();
    let (a, b) = (id_of(a), id_of(b));
    let group = |id: &str| card(id).and_then(|n| n["groupId"].as_str()).map(str::to_owned);
    let (ga, gb) = (group(&a), group(&b));
    crate::canvas::links_of(ws).into_iter().filter(|(id, x, y)| {
        *id == b || (*x == a && (*y == b || gb.as_ref() == Some(y))) || (*y == a && (*x == b || gb.as_ref() == Some(x))) || (*x == b && ga.as_ref() == Some(y))
    }).map(|(id, ..)| id).collect()
}

/// Own (owner request 2026-11-27, BUGS #342): Claude Code, Codex and Antigravity show their own logo.
pub fn brand_of(terminal: &Value) -> Option<&'static str> {
    match dialog::program_of(terminal["command"].as_str().unwrap_or_default()).as_str() {
        "claude" => Some("agent-claude"),
        "codex" => Some("agent-codex"),
        "agy" | "antigravity" => Some("agent-antigravity"),
        _ => match terminal["agentType"].as_str() {
            Some("claudeCode") => Some("agent-claude"),
            Some("codex") => Some("agent-codex"),
            Some("antigravityCLI") => Some("agent-antigravity"),
            _ => None,
        },
    }
}

/// Own (owner request 2026-11-27, BUGS #365): the colour an agent's terminal starts with when its preset names none:
/// Claude Code orange (the palette's Laranja), Codex white, Antigravity blue.
pub fn agent_color(terminal: &Value) -> Option<&'static str> {
    match brand_of(terminal)? {
        "agent-claude" => Some("#FF9500"),
        "agent-codex" => Some("#FFFFFF"),
        "agent-antigravity" => Some("#007AFF"),
        _ => None,
    }
}

/// Own (owner report 2026-12-01, BUGS #472): an icon the person picked for a terminal (any but the two a new terminal
/// starts with, the shell's and Codex's brain) wins over its agent's logo.
pub fn chosen_icon(terminal: &Value) -> Option<&'static str> {
    terminal["icon"].as_str().filter(|i| !matches!(*i, "terminal" | "brain")).and_then(|i| glyph_of_icon(Some(i)))
}

/// The icon of a terminal: the one the person picked (`chosen_icon`), else its agent's logo (`brand_of`), else its own
/// when it has one, else the one of its preset when that is a known one, else by the kind of agent.
pub fn glyph_of(terminal: &Value, preferences: &Value) -> &'static str {
    if let Some(own) = chosen_icon(terminal) {
        return own;
    }
    if let Some(brand) = brand_of(terminal) {
        return brand;
    }
    let presets = preferences["agentPresets"].as_array().map(Vec::as_slice).unwrap_or_default();
    let preset = presets.iter().find(|p| p["name"] == terminal["name"]).or_else(|| presets.iter().find(|p| p["command"].as_str().is_some_and(|c| !c.is_empty()) && p["command"] == terminal["command"]));
    glyph_of_icon(terminal["icon"].as_str())
        .or_else(|| preset.and_then(|p| SYMBOL_GLYPHS.iter().find(|(id, _)| p["icon"] == *id).map(|(_, glyph)| *glyph)))
        .unwrap_or(if terminal["agentType"] == "codex" { "brain" } else { "terminal-window" })
}

/// The card `node` is not taken as selected any more: selected again, its terminal takes the keyboard.
pub fn forget_selected(app: &mut App, node: &str) {
    app.terminals.selected.remove(node);
}

/// The end of a folder path, as the foot shows it: the last two folders after an ellipsis.
pub fn folder_tail(folder: &str) -> String {
    let parts: Vec<&str> = folder.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    if parts.len() > 2 { format!("…\\{}", parts[parts.len() - 2..].join("\\")) } else { parts.join("\\") }
}

/// A name no other terminal of the workspace has: `wanted`, else `wanted (2)`, `wanted (3)`...
pub fn free_name(wanted: &str, taken: &[String]) -> String {
    let mut name = wanted.to_owned();
    let mut n = 2;
    while taken.contains(&name) {
        name = format!("{wanted} ({n})");
        n += 1;
    }
    name
}

/// A terminal's colour when it is one of its own (#rrggbb), as the header and the pill of a connection use it.
pub fn tint(terminal: &Value) -> Option<Color32> {
    let color = terminal["color"].as_str()?;
    (color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())).then(|| draw::css_color(color)).flatten()
}

/// The names of the other terminals of a workspace.
pub(crate) fn taken_names(workspace: &Value, node_id: &str) -> Vec<String> {
    nodes(workspace).filter(|n| n["id"] != node_id && n["content"]["kind"] == "terminal").filter_map(|n| n["content"]["terminal"]["name"].as_str().map(str::to_owned)).collect()
}

fn nodes(workspace: &Value) -> impl Iterator<Item = &Value> {
    workspace["nodes"].as_array().map(Vec::as_slice).unwrap_or_default().iter()
}

fn workspace_of(app: &App, id: &str) -> Value {
    app.store.state.workspaces.iter().find(|w| w["id"] == id).cloned().unwrap_or(Value::Null)
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![json!(node), json!({ "content": { "kind": "terminal", "patch": fields } })]);
}

// ---- the conversation of the chat view ----

/// A message as its parts: its text and, apart, each block of code fenced with three backticks (`partsOf`).
/// (text, is_code)
pub fn parts_of(text: &str) -> Vec<(String, bool)> {
    let mut parts = vec![];
    let mut rest = text;
    while let Some(open) = rest.find("```") {
        let after = &rest[open + 3..];
        let Some(newline) = after.find('\n') else { break };
        let body = &after[newline + 1..];
        let (code, next) = match body.find("\n```") {
            Some(end) => (&body[..end], &body[end + 4..]),
            None => (body, ""),
        };
        parts.push((rest[..open].trim().to_owned(), false));
        parts.push((code.to_owned(), true));
        rest = next;
    }
    parts.push((rest.trim().to_owned(), false));
    parts.into_iter().filter(|(text, code)| *code || !text.is_empty()).collect()
}

/// A row of the log: a line of day and hour, or a part of a message (`mine`: the person's).
#[derive(Debug, PartialEq)]
pub enum Row {
    Date(String),
    Text { mine: bool, value: String },
    Code { mine: bool, value: String },
    /// Own (BUGS #169): an agent's message with more than a plain sentence, drawn whole by `rich`.
    Rich { value: String },
    /// Own (owner request 2026-11-27, BUGS #356): a tool call (`Bash(cargo test)`) that opens to what it gave back, as
    /// on the phone; a run of calls is one row (`title` its tools counted, `list` its calls: key, title, output).
    Tool { key: String, title: String, output: String, list: Vec<(String, String, String)> },
    /// Own (owner request 2026-12-07, BUGS #511): a picture the person sent, by its path.
    Picture { path: String },
}

fn tool_name(title: &str) -> &str {
    title.split('(').next().unwrap_or(title)
}

/// Own (owner request 2026-12-07, BUGS #508): a run's line: each tool and its count, the most used first.
fn tools_counted(list: &[(String, String, String)]) -> String {
    let mut counts: Vec<(&str, usize)> = vec![];
    for (_, title, _) in list {
        match counts.iter_mut().find(|c| c.0 == tool_name(title)) {
            Some(c) => c.1 += 1,
            None => counts.push((tool_name(title), 1)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.1)); // stable: a tie keeps the order they came in
    counts.iter().map(|(name, n)| format!("{name} ×{n}")).collect::<Vec<_>>().join(" · ")
}

/// The rows of a conversation: a line of day and hour starts each group (a new day, or 20 minutes or more without a
/// message). `day(ms)` answers the local day of a moment and `stamp(ms)` its "Hoje, HH:MM".
pub fn rows_of(messages: &[Value], day: impl Fn(i64) -> i64, stamp: impl Fn(i64) -> String) -> Vec<Row> {
    let mut rows = vec![];
    let mut before: Option<i64> = None;
    for message in messages {
        let at = message["at"].as_str().and_then(epoch_ms).unwrap_or(0);
        if before.is_none_or(|b| at - b >= 20 * 60000 || day(at) != day(b)) {
            rows.push(Row::Date(stamp(at)));
        }
        before = Some(at);
        let mine = message["role"] == "user";
        let text = message["text"].as_str().unwrap_or_default();
        if message["role"] == "tool" {
            let call = (message["id"].as_str().unwrap_or_default().to_owned(), text.to_owned(), message["output"].as_str().unwrap_or_default().to_owned());
            // Own (owner request 2026-12-07, BUGS #508): every call in a row, whatever its tool, is one row.
            match rows.last_mut() {
                Some(Row::Tool { key, title, output, list }) => {
                    if list.is_empty() {
                        list.push((std::mem::take(key), std::mem::take(title), std::mem::take(output)));
                        *key = format!("g:{}", list[0].0);
                    }
                    list.push(call);
                    *title = tools_counted(list);
                }
                _ => rows.push(Row::Tool { key: call.0, title: call.1, output: call.2, list: vec![] }),
            }
            continue;
        }
        if !mine && !rich::is_plain(text) {
            rows.push(Row::Rich { value: text.trim().to_owned() });
            continue;
        }
        // Own (owner request 2026-12-07, BUGS #511): a picture the person sent, named by its path, is shown.
        for (piece, picture) in if mine { pictures_in(text) } else { vec![(text.to_owned(), false)] } {
            if picture {
                rows.push(Row::Picture { path: piece });
                continue;
            }
            for (value, code) in parts_of(&piece) {
                rows.push(if code { Row::Code { mine, value } } else { Row::Text { mine, value } });
            }
        }
    }
    rows
}

fn is_picture_path(s: &str) -> bool {
    let ext = s.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    s.contains(['\\', '/']) && !s.contains('\n') && s.len() > ext.len() + 1 && composer::IMAGES.contains(&ext.as_str())
}

/// Own (BUGS #511): `text` cut at the pictures it names by their path (quoted, or a word of its own): (text, false)
/// and (path, true), in their order.
pub fn pictures_in(text: &str) -> Vec<(String, bool)> {
    let mut out = vec![];
    let mut plain = String::new();
    let mut i = 0;
    let found = |out: &mut Vec<(String, bool)>, plain: &mut String, path: &str| {
        if !plain.trim().is_empty() {
            out.push((plain.trim().to_owned(), false));
        }
        plain.clear();
        out.push((path.to_owned(), true));
    };
    while let Some(c) = text[i..].chars().next() {
        if i == 0 || text[..i].ends_with(char::is_whitespace) {
            if let Some(end) = ['\'', '"'].contains(&c).then(|| text[i + 1..].find(c)).flatten()
                && is_picture_path(&text[i + 1..i + 1 + end])
            {
                found(&mut out, &mut plain, &text[i + 1..i + 1 + end]);
                i += end + 2;
                continue;
            }
            let end = text[i..].find(char::is_whitespace).map_or(text.len(), |e| i + e);
            if is_picture_path(&text[i..end]) {
                found(&mut out, &mut plain, &text[i..end]);
                i = end;
                continue;
            }
        }
        plain.push(c);
        i += c.len_utf8();
    }
    if !plain.trim().is_empty() {
        out.push((plain.trim().to_owned(), false));
    }
    out
}

impl Row {
    fn mine(&self) -> Option<bool> {
        match self {
            Row::Date(_) | Row::Tool { .. } => None,
            Row::Text { mine, .. } | Row::Code { mine, .. } => Some(*mine),
            Row::Rich { .. } => Some(false),
            Row::Picture { .. } => Some(true),
        }
    }
}

/// The space above a row: none after a date, 10 px when the side changes, 3.25 before code, 2 between bubbles.
pub fn gap_before(rows: &[Row], index: usize) -> f32 {
    let row = &rows[index];
    match index.checked_sub(1).map(|i| &rows[i]) {
        None | Some(Row::Date(_)) => 0.0,
        Some(before) if before.mine() != row.mine() => 10.0,
        _ if matches!(row, Row::Code { .. }) => 3.25,
        _ => 2.0,
    }
}

/// Own (owner request 2026-12-14, BUGS #560): the agent's side of the chat leaves room at the left for the terminal's
/// icon, drawn by the first bubble of each of its runs, which also opens with the terminal's name.
const AVATAR: f32 = 36.0;
const NAME_LINE: f32 = 18.0;

/// Own (owner request 2026-12-16, BUGS #563): the looks of the chat view, picked in the terminal's Editar
/// (`chatStyle`): bubbles with tails (the default), cards, compact, and terminal (monospace, the agent's words bare).
/// Own (owner request 2026-12-17, BUGS #604: the looks read as one, "outras formas reimaginadas", from four pictures):
/// each is now its picture in the theme's colours (owner 2026-12-17: "devem seguir a cor do tema"): Mensagens (`cards`,
/// outlined named cards), Foco (`focus`, the agent's answer a wide panel), Minimal (`compact`, small pills with the icon
/// by each), Terminal (monospace); each with its picture's message bar (`bar_look`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style { Bubbles, Cards, Focus, Compact, Terminal }

impl Style {
    pub const ALL: [(Style, &'static str); 5] = [(Style::Bubbles, ""), (Style::Cards, "cards"), (Style::Focus, "focus"), (Style::Compact, "compact"), (Style::Terminal, "terminal")];
    pub fn of(terminal: &Value) -> Style {
        let stored = terminal["chatStyle"].as_str().unwrap_or_default();
        Style::ALL.iter().find(|(_, s)| *s == stored).map_or(Style::Bubbles, |(style, _)| *style)
    }
    /// The terminal's icon in a square box and its name over the first bubble of a run.
    fn named(self) -> bool { matches!(self, Style::Bubbles | Style::Cards) }
}

/// Whether a row opens a run of the agent's bubbles (it then wears the icon and the name).
pub fn opens_run(rows: &[Row], index: usize) -> bool {
    rows[index].mine() == Some(false) && index.checked_sub(1).is_none_or(|i| rows[i].mine() != Some(false))
}

/// Whether a bubble is the last of its run: it then has a tail.
pub fn has_tail(rows: &[Row], index: usize) -> bool {
    rows.get(index + 1).is_none_or(|after| after.mine() != rows[index].mine())
}

fn round3(v: f32) -> String {
    let v = (v as f64 * 1000.0).round() / 1000.0;
    if v == v.trunc() { format!("{}", v as i64) } else { format!("{v}") }
}

/// The outline of a bubble of `w` by `h`: corners of 16 px and, on the last bubble of a run, a tail at its foot, at the
/// right for the person and at the left for the agent. The numbers are the ones of the paths the original draws.
pub fn bubble_path(w: f32, h: f32, mine: bool, tail: bool) -> String {
    let n = |v: f32| round3(v);
    if !tail {
        return format!("M16 0L{} 0C{} 0 {} 7.163 {} 16L{} {}C{} {} {} {} {} {}L16 {}C7.163 {} 0 {} 0 {}L0 16C0 7.163 7.163 0 16 0Z",
            n(w - 16.0), n(w - 7.163), n(w), n(w), n(w), n(h - 16.0), n(w), n(h - 7.163), n(w - 7.163), n(h), n(w - 16.0), n(h), n(h), n(h), n(h - 7.163), n(h - 16.0));
    }
    if mine {
        format!("M16 0L{} 0C{} 0 {} 7.163 {} 16L{} {}C{} {} {} {} {} {}C{} {} {} {} {} {}C{} {} {} {} {} {}C{} {} {} {} {} {}L16 {}C7.163 {} 0 {} 0 {}L0 16C0 7.163 7.163 0 16 0Z",
            n(w - 16.0), n(w - 7.163), n(w), n(w), n(w), n(h - 16.0), n(w), n(h - 8.5), n(w - 4.0), n(h - 3.8), n(w - 8.0), n(h - 2.0), n(w - 10.0), n(h), n(w - 8.5), n(h + 4.5),
            n(w - 5.8), n(h + 5.2), n(w - 5.4), n(h + 5.7), n(w - 6.2), n(h + 6.1), n(w - 7.2), n(h + 6.0), n(w - 10.5), n(h + 5.7), n(w - 14.0), n(h), n(w - 16.0), n(h), n(h), n(h),
            n(h - 7.163), n(h - 16.0))
    } else {
        format!("M{} 0L16 0C7.163 0 0 7.163 0 16L0 {}C0 {} 4 {} 8 {}C10 {} 8.5 {} 5.8 {}C5.4 {} 6.2 {} 7.2 {}C10.5 {} 14 {} 16 {}L{} {}C{} {} {} {} {} {}L{} 16C{} 7.163 {} 0 {} 0Z",
            n(w - 16.0), n(h - 16.0), n(h - 8.5), n(h - 3.8), n(h - 2.0), n(h), n(h + 4.5), n(h + 5.2), n(h + 5.7), n(h + 6.1), n(h + 6.0), n(h + 5.7), n(h), n(h), n(w - 16.0), n(h),
            n(w - 7.163), n(h), n(w), n(h - 7.163), n(w), n(h - 16.0), n(w), n(w), n(w - 7.163), n(w - 16.0))
    }
}

// ---- time, as the page writes it (pt-BR, local) ----

/// Milliseconds since the epoch of an ISO time as the desktop stores it ("2026-11-18T15:29:10.185Z").
pub fn epoch_ms(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    let num = |from: usize, len: usize| iso.get(from..from + len)?.parse::<i64>().ok();
    if b.len() < 19 {
        return None;
    }
    let (y, m, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hh, mm, ss) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    let ms = if b.get(19) == Some(&b'.') { iso[20..].trim_end_matches('Z').get(..3).and_then(|f| format!("{f:0<3}").parse().ok()).unwrap_or(0) } else { 0 };
    Some((days_from_civil(y, m, d) * 86400 + hh * 3600 + mm * 60 + ss) * 1000 + ms)
}

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub(crate) fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// Minutes to add to UTC for the local time now (the system's time zone).
// Own (BUGS #353): Linux: the C library's own idea of the time zone (TZ, /etc/localtime).
#[cfg(unix)]
pub(crate) fn local_offset_minutes() -> i64 {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff as i64 / 60
    }
}

#[cfg(windows)]
pub(crate) fn local_offset_minutes() -> i64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTimeZoneInformation(info: *mut [u8; 172]) -> u32;
    }
    let mut info = [0u8; 172];
    let kind = unsafe { GetTimeZoneInformation(&mut info) };
    let at = |o: usize| i32::from_le_bytes(info[o..o + 4].try_into().unwrap()) as i64;
    // TIME_ZONE_INFORMATION: Bias at 0, StandardBias at 84, DaylightBias at 168; 2 = daylight time now.
    -(at(0) + if kind == 2 { at(168) } else { at(84) })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// "Hoje, HH:MM", or "dd/mm/aaaa, HH:MM" on another day (only the first was seen on the original).
pub fn day_and_hour(at: i64, now: i64, offset_min: i64, today: &str) -> String {
    let local = |ms: i64| ms + offset_min * 60000;
    let (day, now_day) = (local(at).div_euclid(86400000), local(now).div_euclid(86400000));
    let minutes = local(at).rem_euclid(86400000) / 60000;
    let hour = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    if day == now_day {
        format!("{today}, {hour}")
    } else {
        let (y, m, d) = civil_from_days(day);
        format!("{d:02}/{m:02}/{y}, {hour}")
    }
}

/// terminal-pool.js themeOf: a card's own 'dark' or 'light', otherwise the preference `defaultTerminalTheme`
/// ('system' follows the app's theme).
fn screen_theme<'a>(own: &'a str, default: &'a Value) -> &'a str {
    if matches!(own, "dark" | "light") { own } else { default.as_str().unwrap_or("system") }
}

// ---- painting ----

/// A glyph (`Glyphs::paint` puts it on the pixel grid, as Chromium does: measured here too, the glyphs of the header and
/// the foot sat 0.15 to 0.36 px off at their exact place, under 0.06 once snapped).
fn paint_glyph(glyphs: &mut crate::glyph::Glyphs, ui: &egui::Ui, name: &str, at: Pos2, size: f32, stroke: f32, color: Color32) {
    glyphs.paint(ui, name, at, size, stroke, color);
}

/// The top at which egui's own text field must stand for its text's baseline to fall on `baseline`.
fn field_top(ui: &egui::Ui, font: draw::Font, baseline: f32) -> (f32, f32) {
    let galley = draw::galley(ui, "Hg", font, Color32::WHITE, None);
    let first = galley.rows.first().map_or(0.0, |row| row.pos.y + row.glyphs.first().map_or(0.0, |g| g.pos.y));
    (baseline - first, galley.size().y)
}

fn ink(color: Color32, share: f32) -> Color32 {
    color.gamma_multiply(share)
}

/// BUGS #563: what a row of words sits on in each look: the tailed bubble, a rounded box (the Terminal look's person
/// rows with a hairline), or nothing (the Terminal look's agent rows).
#[allow(clippy::too_many_arguments)]
fn paper(terminals: &mut Terminals, ui: &egui::Ui, style: Style, at: Pos2, w: f32, h: f32, mine: bool, tail: bool, fill: Color32, scale: f32, border: Color32) {
    match style {
        Style::Bubbles => bubble(terminals, ui, at, w, h, mine, tail, fill, scale),
        _ if fill.a() == 0 => {}
        _ => {
            let r = Rect::from_min_size(at, Vec2::new(w, h) * scale);
            // BUGS #604: Mensagens' cards and Foco's panel are outlined; Minimal's pills are tight.
            let radius = match style { Style::Focus if !mine => 14.0, Style::Compact => 10.0, _ => 12.0 };
            ui.painter().rect_filled(r, radius * scale, fill);
            if style == Style::Terminal || (matches!(style, Style::Cards | Style::Focus) && !mine) {
                ui.painter().rect_stroke(r, radius * scale, Stroke::new(scale, border), StrokeKind::Inside);
            }
        }
    }
}

/// The svg of a bubble's outline, rasterised once per size and scale.
fn bubble(terminals: &mut Terminals, ui: &egui::Ui, at: Pos2, w: f32, h: f32, mine: bool, tail: bool, fill: Color32, scale: f32) {
    use resvg::{tiny_skia, usvg};
    let ppp = ui.ctx().pixels_per_point() * scale;
    // Own (owner report 2026-12-16, BUGS #561: the app closed twice, "texture image of size 208x41149, but the maximum
    // supported texture side is only 32768"): a long message in a narrow log made a bubble taller than any texture; one
    // past 4096 px is a plain rounded box, its tail left out.
    if w * ppp > 4096.0 || (h + 16.0) * ppp > 4096.0 {
        ui.painter().rect_filled(Rect::from_min_size(at, Vec2::new(w, h) * scale), 16.0 * scale, fill);
        return;
    }
    let key = format!("{w:.2} {h:.2} {mine} {tail} {fill:?} {ppp:.3}");
    let texture = terminals.bubbles.entry(key).or_insert_with(|| {
        let [r, g, b, a] = fill.to_srgba_unmultiplied();
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{}" viewBox="0 0 {w} {}"><path d="{}" fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{}"/></svg>"##,
            h + 16.0, h + 16.0, bubble_path(w, h, mine, tail), a as f32 / 255.0);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("bubble svg");
        let (pw, ph) = ((w * ppp).ceil() as u32 + 1, ((h + 16.0) * ppp).ceil() as u32 + 1);
        let mut pixmap = tiny_skia::Pixmap::new(pw, ph).expect("bubble pixmap");
        resvg::render(&tree, tiny_skia::Transform::from_scale(ppp, ppp), &mut pixmap.as_mut());
        let image = egui::ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pixmap.data());
        ui.ctx().load_texture("chat-bubble", image, egui::TextureOptions::LINEAR)
    });
    let size = texture.size_vec2() / ui.ctx().pixels_per_point();
    ui.painter().image(texture.id(), Rect::from_min_size(at, size), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
}

/// Wrapped text whose rows stand `line` apart, each placed in its CSS line box; answers the galley and its baseline shift.
fn wrapped(ui: &egui::Ui, text: &str, font: draw::Font, color: Color32, line: f32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_owned(), egui::TextFormat {
        font_id: egui::FontId::new(font.size, font.family()), color, line_height: Some(line), ..Default::default()
    });
    job.wrap.max_width = width;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Own (BUGS #385): `wrapped` with the web addresses at `links` (char ranges) underlined, for the chat view.
fn linked(ui: &egui::Ui, text: &str, font: draw::Font, color: Color32, line: f32, width: f32, links: &[(std::ops::Range<usize>, String)]) -> std::sync::Arc<egui::Galley> {
    let format = |under: bool| egui::TextFormat {
        font_id: egui::FontId::new(font.size, font.family()), color, line_height: Some(line),
        underline: if under { Stroke::new(1.0, color) } else { Stroke::NONE }, ..Default::default()
    };
    let chars: Vec<char> = text.chars().collect();
    let mut job = egui::text::LayoutJob::default();
    let mut last = 0;
    for (r, _) in links {
        job.append(&chars[last..r.start].iter().collect::<String>(), 0.0, format(false));
        job.append(&chars[r.clone()].iter().collect::<String>(), 0.0, format(true));
        last = r.end;
    }
    job.append(&chars[last..].iter().collect::<String>(), 0.0, format(false));
    job.wrap.max_width = width;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Paints a wrapped galley with the top of its first line box at `top`, the baseline where the browser puts it.
fn paint_wrapped(ui: &egui::Ui, galley: std::sync::Arc<egui::Galley>, left: f32, top: f32, line: f32, size: f32, mono: bool, color: Color32) {
    // Each row of the wrapped text as a line box of its own, `line` apart: draw::text places its baseline.
    let font = if mono { draw::mono(size) } else { sans(size, 400.0) };
    for (n, row) in galley.rows.iter().enumerate() {
        let text: String = row.glyphs.iter().map(|g| g.chr).collect();
        draw::text(ui, left, top + n as f32 * line, line, &text, font, color, Align2::LEFT_TOP, None);
    }
}

/// The terminal card: header, the screen (or the chat view, or the unloaded notice), the foot, and the composer.
pub fn paint(app: &mut App, ui: &mut egui::Ui, card: &Card) {
    let t = app.theme;
    let l = labels(app);
    let (r, z) = (card.rect, card.zoom);
    let node = card.node;
    let terminal = &node["content"]["terminal"];
    let id = terminal["id"].as_str().unwrap_or_default().to_owned();
    let node_id = node["id"].as_str().unwrap_or_default().to_owned();
    let workspace = workspace_of(app, card.workspace_id);
    let preferences = app.store.state.preferences.clone();
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * z, r.top() + y * z);
    let painter = ui.painter_at(r);
    if let Some(text) = app.terminals.copy.take() {
        ui.ctx().copy_text(text);
    }

    // The header: the card's paper under six hundredths of the ink, a hairline towards the screen.
    let header = Rect::from_min_size(r.min, Vec2::new(r.width(), 28.0 * z));
    painter.rect_filled(header, CornerRadius { nw: (8.125 * z).round() as u8, ne: (8.125 * z).round() as u8, sw: 0, se: 0 }, ink(t.fg, 0.06));
    painter.hline(header.x_range(), header.bottom() - 0.5 * z, Stroke::new(z, t.border));
    let glyph = glyph_of(terminal, &preferences);
    paint_glyph(&mut app.glyphs, ui, glyph, at(5.5, 6.5), 15.0 * z, 2.0, tint(terminal).unwrap_or(t.accent));
    let title = terminal["name"].as_str().unwrap_or_default().to_owned();
    // Own (owner request 2026-11-24, BUGS #214): the X of the header, at its right end.
    let x_room = if super::shows_x(app) { 22.0 * z } else { 0.0 };
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 25.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, &node_id);
    let title_rect = Rect::from_min_max(at(24.0, 7.0), Pos2::new(r.right() - 8.125 * z - x_room, r.top() + 20.0 * z));
    let renaming = app.terminals.renaming.as_ref().is_some_and(|(n, _, _)| *n == node_id);
    if renaming {
        rename_field(app, ui, card.workspace_id, &workspace, &node_id, &title, title_rect, z);
    } else {
        let w = draw::text(ui, title_rect.left(), title_rect.top(), 13.0 * z, &title, sans(9.75 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(title_rect.width()));
        let button = Rect::from_min_size(title_rect.min, Vec2::new(w, 13.0 * z));
        // Own (owner 2026-11-28, BUGS #390): a Maestro wears its crown after its name, as in the Lead.
        let crown = terminal["isManager"] == true && w + 16.0 * z < title_rect.width();
        if crown {
            paint_glyph(&mut app.glyphs, ui, "crown", Pos2::new(title_rect.left() + w + 5.0 * z, title_rect.top() + 0.5 * z), 11.0 * z, 2.0, MAESTRO_GOLD);
        }
        // Own (owner request 2026-12-04, BUGS #502): the terminal's responsibility, a tag in its colour after the name.
        if let Some(role) = dialog::role_of(&workspace, terminal, &preferences) {
            let left = title_rect.left() + w + (if crown { 22.0 } else { 6.0 }) * z;
            let font = sans(9.0 * z, 500.0);
            let name = role["name"].as_str().unwrap_or_default();
            let text_w = draw::width(ui, name, font).min(title_rect.right() - left - 25.0 * z);
            if text_w > 12.0 * z {
                let color = tint(role).unwrap_or(t.accent);
                let tag = Rect::from_min_size(Pos2::new(left, title_rect.top() - 1.0 * z), Vec2::new(25.0 * z + text_w, 15.0 * z));
                painter.rect_filled(tag, 7.5 * z, color.gamma_multiply(0.16));
                paint_glyph(&mut app.glyphs, ui, dialog::symbol_glyph(&role["icon"]).unwrap_or("contact"), Pos2::new(tag.left() + 5.0 * z, tag.top() + 2.5 * z), 10.0 * z, 2.0, color);
                draw::text(ui, tag.left() + 19.0 * z, tag.top() + 1.0 * z, 13.0 * z, name, font, color, Align2::LEFT_TOP, Some(text_w + 0.5 * z));
                let hint = tools::pick(app, "Ver e editar a responsabilidade", "View and edit the role");
                // Another computer's role is edited there.
                if crate::coop::remote(&workspace).is_none() && ui.interact(tag, Id::NULL.with(("terminal-role", &node_id)), Sense::click()).on_hover_text(hint).clicked() {
                    crate::settings::edit_role(app, role);
                }
            }
        }
        if ui.interact(button, Id::NULL.with(("terminal-title", &node_id)), Sense::click()).on_hover_text(l.rename).clicked() {
            app.terminals.renaming = Some((node_id.clone(), title.clone(), true));
        }
    }

    // The body: the screen between the header and the foot.
    let foot = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - 16.25 * z), r.max);
    let unloaded = terminal["isUnloaded"] == true;
    let chat = terminal["prefersChatMode"] == true;
    // Own (BUGS #169): the chat view is for talking: its composer shows even while the composer is off elsewhere.
    let level = if chat && !unloaded && app.terminals.level == Level::Off { Level::Inside } else { app.terminals.level };
    // Own (owner request 2026-11-24, BUGS #189): the composer's first mode is a bar of every terminal, over its foot (as
    // OrkestraAI's): the screen ends above it, so the screen keeps its size whichever terminal is selected.
    let dock = (level == Level::Inside && !unloaded).then(|| Rect::from_min_max(Pos2::new(r.left(), foot.top() - DOCK * z), Pos2::new(r.right(), foot.top())));
    let screen = Rect::from_min_max(Pos2::new(r.left(), header.bottom()), Pos2::new(r.right(), dock.map_or(foot.top(), |d| d.top())));

    let background = |theme_of: &str| match theme_of {
        "dark" => (Color32::from_rgb(0x1a, 0x1a, 0x1e), Color32::from_rgb(0xf5, 0xf5, 0xf7)),
        "light" => (Color32::WHITE, Color32::from_rgb(0x1d, 0x1d, 0x1f)),
        _ => (t.terminal_paper, t.fg),
    };
    if unloaded {
        // Own (BUGS #591): its screen's paper darker, "Em descanso" in the accent and the control that loads it again.
        let paper = dialog::custom_paper(terminal).unwrap_or_else(|| background(screen_theme(&theme_of_terminal(terminal), &preferences["defaultTerminalTheme"])).0);
        if crate::rest::screen(app, ui, screen, z, Some(paper), None, l.reload, Id::NULL.with(("terminal-reload", &node_id))) {
            let _ = app.store.change("terminal.reload", card.workspace_id, vec![json!(id)]);
        }
    } else {
        // Own (owner request 2026-12-09, BUGS #536): a terminal of its own theme is drawn on its colour.
        let (paper, text) = dialog::custom_paper(terminal).map(|p| (p, ink_on(p))).unwrap_or_else(|| background(screen_theme(&theme_of_terminal(terminal), &preferences["defaultTerminalTheme"])));
        let padding = &preferences["terminalPadding"];
        // Own (owner request 2026-11-20, BUGS #118): the terminal's backdrop under its text, the screen's paper left out.
        let bare = app.terminals.manager.is_some() && crate::backdrop::terminal(app, ui, screen, terminal, paper);
        let look = Look {
            font_size: terminal["fontSize"].as_f64().or(preferences["defaultTerminalFontSize"].as_f64()).unwrap_or(13.0) as f32,
            background: paper,
            foreground: text,
            padding: Vec2::new(padding["horizontal"].as_f64().unwrap_or(0.0) as f32, padding["vertical"].as_f64().unwrap_or(0.0) as f32),
            copy_on_select: preferences["copyOnSelect"] == true,
            bare,
            alt_image_paste: terminal["agentType"] == "claudeCode",
            far: crate::coop::of(&id).is_some(),
        };
        match app.terminals.manager.clone() {
            Some(manager) => {
                if app.terminals.paste_picture.as_ref() == Some(&id) {
                    app.terminals.paste_picture = None;
                    ui.memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(&id)));
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                // Own (BUGS #640): files let go on the screen: their paths, as a paste of them (the chat attaches its own).
                if !chat {
                    let files = crate::desktop_host::dropped_in(ui.ctx(), screen.with_max_y(dock.map_or(screen.bottom(), |d| d.top())));
                    if !files.is_empty() {
                        paste_files(app, &id, &manager, files);
                        ui.memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(&id)));
                    }
                }
                mention::keys(app, ui, card.workspace_id, &id);
                let view = app.terminals.views.entry(id.clone()).or_default();
                // Own (owner report 2026-12-08, BUGS #531): under the chat the screen is only sized, never drawn.
                if chat {
                    crate::terminal_view::View::fit_to(ui, screen, z, &id, &manager, &look);
                } else {
                    ui.scope(|ui| {
                        ui.set_clip_rect(screen.intersect(ui.clip_rect()));
                        view.show(ui, screen, z, &id, &manager, &look);
                    });
                }
                // Own (owner request 2026-11-24, BUGS #222): with the docked bar, the agent's own input box (Claude
                // Code's, Codex's) is covered with the screen's paper: the bar stands in for it; the lines under it (the
                // permission mode, the model, the chat's name) stay.
                let program = dialog::program_of(terminal["command"].as_str().unwrap_or_default());
                let view = app.terminals.views.entry(id.clone()).or_default();
                if dock.is_some() && !chat && view.at_bottom() && matches!(program.as_str(), "claude" | "codex") {
                    let lines = crate::terminal_view::View::screen_text(&id, &manager);
                    if let Some((top, bottom)) = crate::terminal_view::agent_input_rows(&lines, &program) {
                        let cell = crate::terminal_view::cell_size(ui, look.font_size);
                        let y = |row: usize| screen.top() + (look.padding.y.floor() + row as f32 * cell.y) * z;
                        let cover = Rect::from_min_max(Pos2::new(screen.left(), y(top)), Pos2::new(screen.right() - crate::terminal_view::SCROLLBAR * z, y(bottom + 1).min(screen.bottom()))); // the scroll bar stays whole
                        ui.painter().with_clip_rect(screen.intersect(ui.clip_rect())).rect_filled(cover, 0.0, look.background);
                    }
                }
                // Own (BUGS #204): a press on the screen takes the keyboard from the composer's field (the card's own hit,
                // over the screen, kept the press from the screen, so the arrows went on to the field).
                if ui.input(|i| i.pointer.primary_pressed() && i.pointer.interact_pos().is_some_and(|p| screen.contains(p))) && ui.ctx().memory(|m| m.focused()) == app.terminals.composer_field {
                    ui.memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(&id)));
                }
                // Own (BUGS #160): Ctrl+click on a picture's name in the terminal (`[Image #n]` or its path) shows it.
                if let Some((line, at)) = app.terminals.views.get_mut(&id).and_then(|v| v.ctrl_pressed.take()) {
                    let sent = app.terminals.composer.sent.get(&id).cloned().unwrap_or_default();
                    if let Some(path) = composer::picture_named(&line, at, &sent).filter(|p| !(ork_coop::policy::far(p) && crate::coop::showing()) && std::path::Path::new(p).is_file()) {
                        app.terminals.composer.viewing = Some((id.clone(), path));
                    }
                }
                composer::viewer(app, ui, &id, screen);
                mention::picker(app, ui, card.workspace_id, &id, &manager);
            }
            None => {
                painter.rect_filled(screen, 0.0, look.background);
            }
        }
        if chat {
            chat_view(app, ui, card, screen);
        }
        // Own (owner request 2026-12-16, BUGS #566): the agent's panel (`orkestri mod`) over its screen, until put away.
        let panel = panel_of(app, card.workspace_id, &card.node["content"]["terminal"]);
        if panel.is_object() && card.node["content"]["terminal"]["modHidden"] != true {
            panel_view(app, ui, card, screen, &panel);
        }
    }

    // The foot: folder, badges, topics, process control.
    painter.rect_filled(foot, CornerRadius { nw: 0, ne: 0, sw: (8.125 * z).round() as u8, se: (8.125 * z).round() as u8 }, ink(t.fg, 0.06));
    painter.hline(foot.x_range(), foot.top() + 0.5 * z, Stroke::new(z, t.border));
    let mid = foot.top() + (1.0 + 15.25 / 2.0) * z;
    paint_glyph(&mut app.glyphs, ui, "folder-solid", Pos2::new(r.left() + 7.0 * z, mid - 6.0 * z), 12.0 * z, 2.0, t.fg_muted);
    let mut right = r.right() - 8.125 * z;
    // The process control: its margin of -3.25 lets its round stand out of the padding.
    let control = Rect::from_min_max(Pos2::new(right - 11.375 * z, mid - 6.5 * z), Pos2::new(right + 3.25 * z, mid + 6.5 * z));
    let open = app.terminals.processes.as_ref().is_some_and(|p| p.id == id);
    let response = ui.interact(control, Id::NULL.with(("terminal-processes", &node_id)), Sense::click()).on_hover_text(l.processes);
    if response.hovered() || open {
        painter.rect_filled(control, 3.25 * z, ink(t.fg, 0.1));
    }
    paint_glyph(&mut app.glyphs, ui, "server", control.center() - Vec2::splat(5.5 * z), 11.0 * z, 2.0, t.fg_muted);
    if response.clicked() {
        app.terminals.processes = if open { None } else { Some(Processes { id: id.clone(), control, anchor: Pos2::new(r.right(), r.bottom() + 1.0), list: None, read_at: f64::NEG_INFINITY }) };
    }
    right = control.left() + 3.25 * z - 4.875 * z;
    if chat && !unloaded {
        right = topics(app, ui, card, &node_id, right - 17.1 * z, mid, z);
        right -= 4.875 * z;
        right = model_chip(app, ui, card, &node_id, &id, right, mid, z);
    }
    let status = app.terminals.status_of(&id);
    let asking = app.terminals.asks.values().any(|ask| ask["fromTerminalId"] == id.as_str() || ask["toTerminalId"] == id.as_str());
    let transferring = workspace["connections"].as_array().into_iter().flatten()
        .any(|link| link["id"].as_str().is_some_and(|c| app.terminals.transfers.contains(c)) && (link["terminalIdA"] == id.as_str() || link["terminalIdB"] == id.as_str()));
    let texts = app.texts;
    let not_resumed = format!("{}: {}", texts.get("sessionNotResumed"), {
        let key = format!("notResumedReasons.{}", status.reason.as_deref().unwrap_or("unknown"));
        let reason = all_texts_has(texts, &key);
        reason.unwrap_or(texts.get("notResumedReasons.unknown"))
    });
    let mut badges: Vec<(String, u8)> = vec![];
    if status.stop == Some("unconfirmed") {
        badges.push((texts.get("terminalUnconfirmed").into(), 1));
    }
    if status.state == "resumed" {
        badges.push((texts.get("sessionResumed").into(), 0));
    }
    if status.state == "not-resumed" {
        badges.push((not_resumed, 1));
    }
    if asking {
        badges.push((texts.get("askInFlight").into(), 2));
    }
    if transferring {
        badges.push((texts.get("transferActive").into(), 2));
    }
    for (text, kind) in badges.iter().rev() {
        let (bg, fg) = match kind {
            1 => (Color32::from_rgba_unmultiplied(0xff, 0x9f, 0x0a, 0x33), t.warning),
            2 => (t.accent_soft, t.accent),
            _ => (t.bg_active, t.fg_muted),
        };
        let w = draw::width(ui, text, sans(9.0 * z, 400.0)) + 10.0 * z;
        let badge = Rect::from_min_max(Pos2::new(right - w, mid - 6.0 * z), Pos2::new(right, mid + 6.0 * z));
        painter.rect_filled(badge, 6.0 * z, bg);
        draw::text(ui, badge.left() + 5.0 * z, badge.top(), 12.0 * z, text, sans(9.0 * z, 400.0), fg, Align2::LEFT_TOP, None);
        right = badge.left() - 4.875 * z;
    }
    let folder = terminal["workingDirectory"].as_str().filter(|f| !f.is_empty()).or(workspace["workingDirectory"].as_str()).unwrap_or_default();
    let left = r.left() + 23.0 * z;
    let tail = folder_tail(folder);
    draw::text(ui, left, foot.top() + 1.625 * z, 14.0 * z, &tail, mono(10.0 * z), t.fg_muted, Align2::LEFT_TOP, Some((right - left).max(0.0)));
    ui.interact(Rect::from_min_max(Pos2::new(left, foot.top()), Pos2::new(right, foot.bottom())), Id::NULL.with(("terminal-folder", &node_id)), Sense::hover()).on_hover_text(folder);
    crate::tasks::tab(app, ui, &id, r, z); // Own (BUGS #468)

    // The composer, when it is on, is drawn for the selected terminal; a terminal selected anew brings it back after Esc.
    if card.selected && app.terminals.selected.insert(node_id.clone()) {
        app.terminals.away = false;
        // Own (owner report 2026-11-23, BUGS #175): a terminal selected anew (by resting the pointer on it with
        // focusNodeOnHover, or by a click on its frame) takes the keyboard at once, unless its composer or chat does.
        // Own (BUGS #204): also with the composer on: the bar takes the keyboard only when clicked (arrows, Enter reach
        // the program).
        if !chat && !unloaded {
            ui.memory_mut(|m| m.request_focus(crate::terminal_view::focus_id(&id)));
        }
    } else if !card.selected {
        app.terminals.selected.remove(&node_id);
    }
    // Own (owner request 2026-11-24, BUGS #224): Ctrl+Space held over the selected terminal records for it.
    if card.selected && !unloaded && crate::voice::ready() {
        let down = ui.input(|i| i.modifiers.ctrl && i.key_down(egui::Key::Space));
        crate::voice::hold(&id, down, ui.ctx());
    }
    if level == Level::Inside && !app.terminals.away && card.selected {
        composer(app, ui, card, &id, &title, chat && !unloaded, r, z);
    } else if let Some(dock) = dock {
        let look = if chat { Style::of(&card.node["content"]["terminal"]) } else { Style::Bubbles };
        idle_bar(app, ui, dock, z, (chat && !unloaded).then_some(title.as_str()), look);
    } else if level == Level::Pinned && !app.terminals.away && card.selected {
        // Pinned, it lies over every card (the page portals it to the canvas's host): drawn with the tool bar, after them.
        app.terminals.pinned = Some((node_id.clone(), id.clone(), title.clone(), chat && !unloaded, r, z));
    }
    if app.terminals.processes.as_ref().is_some_and(|p| p.id == id) {
        processes(app, ui, &id);
    }
    if app.terminals.dialog.as_ref().is_some_and(|d| d.node_id() == Some(node_id.as_str())) {
        dialog::show(app, ui);
    }
    assign_pending(app, &workspace);
}

fn all_texts_has(texts: crate::texts::Texts, key: &str) -> Option<&'static str> {
    // texts.get asserts in debug for a missing key: the reasons are a closed list.
    ["notResumedReasons.unidentified", "notResumedReasons.core-not-ready", "notResumedReasons.core-failed", "notResumedReasons.unmergeable"]
        .contains(&key).then(|| texts.get(key))
}

#[allow(clippy::too_many_arguments)]
fn rename_field(app: &mut App, ui: &mut egui::Ui, workspace_id: &str, workspace: &Value, node_id: &str, title: &str, rect: Rect, z: f32) {
    let t = app.theme;
    let id = Id::NULL.with(("terminal-rename", node_id));
    let Some((_, text, first)) = app.terminals.renaming.as_mut() else { return };
    let field = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + 13.0 * z));
    ui.painter().rect_stroke(field.expand(2.0 * z + 0.5 * z), 2.0 * z, Stroke::new(z, t.accent), StrokeKind::Middle);
    let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).char_limit(200)
        .font(egui::FontId::new(9.75 * z, draw::sans(9.75, 500.0).family())).text_color(t.fg).desired_width(field.width());
    let response = ui.put(field, edit);
    if *first {
        *first = false;
        response.request_focus();
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()))));
            state.store(ui.ctx(), id);
        }
        return;
    }
    let dropped = ui.input(|i| i.key_pressed(Key::Escape));
    if !(response.lost_focus() || dropped) {
        return;
    }
    let (_, value, _) = app.terminals.renaming.take().unwrap();
    let wanted = value.trim();
    if dropped || wanted.is_empty() || wanted == title {
        return;
    }
    let name = free_name(wanted, &taken_names(workspace, node_id));
    patch(app, workspace_id, node_id, json!({ "name": name }));
}

/// Own (owner request 2026-12-08, BUGS #520): the easy mode shows the agent's model and effort (as its transcript says
/// them, meter.rs), right edge at `right`; answers the left edge left for what comes next. A pick types `/model` or
/// `/effort` into Claude Code; Codex picks both in its own `/model`, opened on the terminal's screen.
#[allow(clippy::too_many_arguments)]
fn model_chip(app: &mut App, ui: &mut egui::Ui, card: &Card, node_id: &str, id: &str, right: f32, mid: f32, z: f32) -> f32 {
    let Some(m) = crate::meter::of(id).filter(|m| !m.model.is_empty()) else { return right };
    let t = app.theme;
    let claude = m.model.starts_with("claude");
    let text = [model_name(&m.model), m.effort.clone()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    let font = sans(9.0 * z, 400.0);
    let chip = Rect::from_min_max(Pos2::new(right - draw::width(ui, &text, font.clone()) - 19.0 * z, mid - 6.0 * z), Pos2::new(right, mid + 6.0 * z));
    let key = format!("terminal-model:{id}");
    let hit = ui.interact(chip, Id::NULL.with(("terminal-model", node_id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&m.model);
    ui.painter().rect_filled(chip, 6.0 * z, if hit.hovered() { ink(t.fg, 0.12) } else { t.bg_active });
    draw::text(ui, chip.left() + 5.0 * z, chip.top(), 12.0 * z, &text, font, t.fg_muted, Align2::LEFT_TOP, None);
    paint_glyph(&mut app.glyphs, ui, "chevron-down", Pos2::new(chip.right() - 12.0 * z, mid - 4.0 * z), 8.0 * z, 2.0, t.fg_muted);
    let mut typed = None;
    if hit.clicked() && !claude {
        command(app, card.workspace_id, card.node, "chat");
        typed = Some("/model".to_owned());
    } else if hit.clicked() {
        tools::open_menu(app, &key, Pos2::new(chip.left(), chip.bottom() + 4.0 * z));
    }
    if claude {
        let claude_code = crate::lead_ai::engine("claude").expect("Claude Code is known");
        let mut items = vec![];
        for name in crate::lead_ai::models(claude_code) {
            let row = crate::menu::Item::row(name.clone(), format!("/model {name}"));
            items.push(if m.model.contains(&format!("-{name}")) { row.icon("check") } else { row });
        }
        items.push(crate::menu::Item::separator());
        for effort in claude_code.efforts {
            let row = crate::menu::Item::row(*effort, format!("/effort {effort}"));
            items.push(if m.effort == *effort { row.icon("check") } else { row });
        }
        if let Some(picked) = tools::menu(app, ui, &key, &items) {
            let (model, effort) = (picked.strip_prefix("/model ").map(|n| format!("claude-{n}")), picked.strip_prefix("/effort "));
            crate::meter::picked(id, model.as_deref(), effort);
            typed = Some(picked);
        }
    }
    if let Some(typed) = typed {
        let _ = app.store.call("prompter.deliver", vec![json!(id), json!(typed), json!([{ "kind": "text", "text": typed }])]);
    }
    chip.left() - 4.875 * z
}

/// A model as people say it: `claude-opus-5-5` is Opus 5.5 (a date stamp left out); another agent's, as it is.
fn model_name(model: &str) -> String {
    let Some(rest) = model.strip_prefix("claude-") else { return model.to_owned() };
    let mut parts = rest.split('-').filter(|p| p.len() < 8);
    let family = parts.next().unwrap_or_default();
    let mut name: String = family.chars().take(1).flat_map(char::to_uppercase).chain(family.chars().skip(1)).collect();
    let version = parts.collect::<Vec<_>>().join(".");
    if !version.is_empty() {
        name = format!("{name} {version}");
    }
    name
}

/// The seven topics of the chat, right edge at `right`; answers their left edge.
fn topics(app: &mut App, ui: &egui::Ui, card: &Card, node_id: &str, right: f32, mid: f32, z: f32) -> f32 {
    let t = app.theme;
    let l = labels(app);
    let terminal = &card.node["content"]["terminal"];
    let shown = terminal["activeChatThread"].as_i64().unwrap_or(0);
    let filled = app.terminals.chats.get(terminal["id"].as_str().unwrap_or_default()).and_then(|c| c.value.as_ref()).map(|v| v["filled"].clone());
    let left = right - (7.0 * 18.0 + 6.0 * 2.0 + 4.0) * z;
    for index in 0..7 {
        let x = left + (2.0 + index as f32 * 20.0) * z;
        let button = Rect::from_min_size(Pos2::new(x, mid - 11.0 * z), Vec2::new(18.0 * z, 22.0 * z));
        // Measured: the reference draws the dot from a whole pixel (0.5 to 0.8 px off at its exact place).
        let dot = Rect::from_min_size(draw::snap(ui, button.center() - Vec2::splat(4.5 * z)), Vec2::splat(9.0 * z));
        let now = index == shown;
        let [cr, cg, cb] = [(TOPIC_COLORS[index as usize] >> 16) as u8, (TOPIC_COLORS[index as usize] >> 8) as u8, TOPIC_COLORS[index as usize] as u8];
        if now {
            ui.painter().rect_filled(dot, 4.5 * z, Color32::from_rgb(cr, cg, cb));
        } else {
            ui.painter().rect_stroke(dot, 4.5 * z, Stroke::new(1.25 * z, ink(t.fg, 0.2)), StrokeKind::Inside);
        }
        let state = if now { l.topic_now } else if filled.as_ref().is_some_and(|f| f[index as usize] == true) { l.topic_filled } else { l.topic_empty };
        let response = ui.interact(button, Id::NULL.with(("terminal-topic", node_id, index)), Sense::click()).on_hover_text(format!("{} · {state}", l.topic_names[index as usize]));
        if response.clicked() && !now {
            patch(app, card.workspace_id, node_id, json!({ "activeChatThread": index }));
        }
        // ponytail: the dot's menu (Limpar Tópico…) and its question are not drawn yet; chat.clear is reached from the card's menu.
    }
    left
}

// Own (owner request 2026-12-07, BUGS #508): bigger, the call 13 and its output 12.
const TOOL_ROW: f32 = 28.0;
const TOOL_LINE: f32 = 16.5;

fn tool_output_height(output: &str) -> f32 {
    if output.is_empty() { 0.0 } else { output.lines().count() as f32 * TOOL_LINE + 12.0 + 4.0 }
}

/// Own (BUGS #356): the height of a tool row (canvas units): its line, and opened its output or its calls.
fn tool_height(row: &Row, opened: &HashSet<String>) -> f32 {
    let Row::Tool { key, output, list, .. } = row else { return 0.0 };
    match (opened.contains(key), list.is_empty()) {
        (false, _) => TOOL_ROW,
        (true, true) => TOOL_ROW + tool_output_height(output),
        (true, false) => TOOL_ROW + list.iter().map(|(k, _, o)| TOOL_ROW + if opened.contains(k) { tool_output_height(o) } else { 0.0 }).sum::<f32>(),
    }
}

/// Own (BUGS #356): a tool row at `at` (`w` canvas units wide): a chevron in the state's colour (amber while `live`,
/// green once done), the call in mono, the state at the right; a press opens it to its output, or a run to its calls.
fn paint_tool(opened: &mut HashSet<String>, ui: &mut egui::Ui, at: Pos2, w: f32, z: f32, row: &Row, live: bool, look: &rich::Look, l: &Labels) {
    let Row::Tool { key, title, output, list } = row else { return };
    let color = if live { Color32::from_rgb(0xf0, 0xb4, 0x4c) } else { look.success };
    let line = |ui: &mut egui::Ui, opened: &mut HashSet<String>, key: &str, x: f32, y: f32, w: f32, text: &str, state: &str, can_open: bool| {
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, TOOL_ROW * z));
        let response = ui.interact(r, Id::NULL.with(("chat-tool", key)), Sense::click());
        if can_open && response.hovered() {
            ui.painter().rect_filled(r, 6.0 * z, look.head);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if can_open && response.clicked() && !opened.remove(key) {
            opened.insert(key.to_owned());
        }
        // The chevron: right when closed, down when open.
        let c = Pos2::new(x + 10.0 * z, y + TOOL_ROW / 2.0 * z);
        let s = 4.0 * z;
        let pts = if opened.contains(key) { [c + Vec2::new(-s, -s / 2.0), c + Vec2::new(0.0, s / 2.0), c + Vec2::new(s, -s / 2.0)] } else { [c + Vec2::new(-s / 2.0, -s), c + Vec2::new(s / 2.0, 0.0), c + Vec2::new(-s / 2.0, s)] };
        ui.painter().line(pts.to_vec(), Stroke::new(1.6 * z, color));
        let state_w = draw::width(ui, state, sans(12.0 * z, 500.0));
        let room = w - 22.0 * z - state_w - 16.0 * z;
        let mut shown = text.to_owned();
        while shown.chars().count() > 1 && draw::width(ui, &shown, mono(13.0 * z)) > room {
            shown = format!("{}…", shown.chars().take(shown.chars().count().saturating_sub(2)).collect::<String>());
        }
        draw::text(ui, x + 22.0 * z, y + 5.5 * z, 17.0 * z, &shown, mono(13.0 * z), look.ink, Align2::LEFT_TOP, None);
        draw::text(ui, x + w - 8.0 * z, y + 5.5 * z, 17.0 * z, state, sans(12.0 * z, 500.0), color, Align2::RIGHT_TOP, None);
    };
    let output_box = |ui: &mut egui::Ui, x: f32, y: f32, w: f32, output: &str| {
        let h = tool_output_height(output) - 4.0;
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h * z));
        ui.painter().rect_filled(r, 6.0 * z, look.paper);
        ui.painter().rect_stroke(r, 6.0 * z, Stroke::new(z, look.border), StrokeKind::Inside);
        let clip = ui.clip_rect().intersect(r.shrink(4.0 * z));
        ui.scope(|ui| {
            ui.set_clip_rect(clip);
            for (n, text) in output.lines().enumerate() {
                draw::text(ui, x + 8.0 * z, y + (6.0 + n as f32 * TOOL_LINE) * z, TOOL_LINE * z, text, mono(12.0 * z), look.muted, Align2::LEFT_TOP, None);
            }
        });
    };
    let state = if live { l.tool_running } else { l.tool_done };
    if list.is_empty() {
        line(ui, opened, key, at.x, at.y, w * z, title, if output.is_empty() && !live { "" } else { state }, !output.is_empty());
        if opened.contains(key) && !output.is_empty() {
            output_box(ui, at.x + 22.0 * z, at.y + TOOL_ROW * z, w * z - 22.0 * z, output);
        }
        return;
    }
    line(ui, opened, key, at.x, at.y, w * z, &format!("{title} ×{}", list.len()), state, true);
    if !opened.contains(key) {
        return;
    }
    let mut y = at.y + TOOL_ROW * z;
    for (n, (k, t, o)) in list.iter().enumerate() {
        let sub = if live && n + 1 == list.len() { l.tool_running } else if o.is_empty() { "" } else { l.tool_done };
        line(ui, opened, k, at.x + 16.0 * z, y, w * z - 16.0 * z, t, sub, !o.is_empty());
        y += TOOL_ROW * z;
        if opened.contains(k) && !o.is_empty() {
            output_box(ui, at.x + 38.0 * z, y, w * z - 38.0 * z, o);
            y += tool_output_height(o) * z;
        }
    }
}

/// A Maestro's crown, the gold the phone shows it in.
pub const MAESTRO_GOLD: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x4c);

/// White or black, whichever reads on `fill`.
pub(crate) fn ink_on(fill: Color32) -> Color32 {
    let luminance = 0.2126 * fill.r() as f32 + 0.7152 * fill.g() as f32 + 0.0722 * fill.b() as f32;
    if luminance > 160.0 { Color32::from_rgb(0x1c, 0x1c, 0x1e) } else { Color32::WHITE }
}

/// Own (owner request 2026-12-08, BUGS #529): the size of the chats' text, preference `chatFontSize` (13 when none);
/// a terminal's own `chatFontSize` first (owner request 2026-12-14, BUGS #555: set in its Editar > Aparência > Chat).
pub fn chat_font_size(terminal: &Value, preferences: &Value) -> f32 {
    terminal["chatFontSize"].as_f64().or(preferences["chatFontSize"].as_f64()).map_or(13.0, |s| s.clamp(10.0, 28.0) as f32)
}

/// Own (owner request 2026-12-16, BUGS #566): "cada agente que tenha responsabilidade tenha uma janela customizável". The
/// panel an agent keeps over its terminal (`orkestri mod`, `modPanel`), drawn here, no web page: its title, a row of tiles
/// (a state each: pass, fail, warn, run, idle; a detail under it), a progress bar, a text in a box and a list.
/// The panel a terminal shows: its own (`modPanel`), else its role's default (BUGS #578: `mods`, `mod` of its role).
pub fn panel_of(app: &App, workspace: &str, terminal: &Value) -> Value {
    if terminal["modPanel"].is_object() {
        return terminal["modPanel"].clone();
    }
    let workspace = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).unwrap_or(&Value::Null);
    dialog::role_of(workspace, terminal, &app.store.state.preferences).and_then(|r| r["mods"].as_array()?.iter().find(|m| m["name"] == r["mod"]).map(|m| m["panel"].clone())).unwrap_or(Value::Null)
}

fn panel_view(app: &mut App, ui: &mut egui::Ui, card: &Card, rect: Rect, panel: &Value) {
    // The screen under it takes no press while the panel shows.
    let key = Id::NULL.with(("mod-panel", card.node["id"].as_str()));
    let _ = ui.interact(rect, key, Sense::click_and_drag());
    // BUGS #579: drawn by the view library (mod_view.rs).
    crate::mod_view::paint(ui, &mut app.glyphs, app.theme, rect, card.zoom, panel, key);
}

fn chat_view(app: &mut App, ui: &mut egui::Ui, card: &Card, rect: Rect) {
    let t = app.theme;
    let l = labels(app);
    // BUGS #529: the whole log drawn bigger or smaller, the card's size kept.
    let terminal = &card.node["content"]["terminal"];
    // Own (owner report 2026-12-14, BUGS #558): zoomed out, the log keeps its size on screen (fewer words a line) so
    // it can still be read.
    // Own (owner request 2026-12-16, BUGS #562): the canvas's zoom leaves the log's size alone (it was #558's floor).
    // Own (owner request 2026-12-17, BUGS #602: "quando da zoom in ou out ele da crescendo as msgs"): the log scales with
    // the canvas as every card does, so what the card shows is the same at every zoom.
    let z = card.zoom * chat_font_size(terminal, &app.store.state.preferences) / 13.0;
    let style = Style::of(terminal);
    let bare = style == Style::Terminal;
    // The rows that start at the icons' column: the agent's, and in the Terminal look the person's too.
    let indent = move |mine: bool| if !mine || bare { AVATAR } else { 0.0 };
    let text_font = move |size: f32| if bare { mono(size * 0.95) } else { sans(size, 400.0) };
    let id = terminal["id"].as_str().unwrap_or_default().to_owned();
    let key = (card.workspace_id.to_owned(), id.clone(), terminal["activeChatThread"].as_i64().unwrap_or(0), app.terminals.cleared);
    if app.terminals.chats.get(&id).is_none_or(|c| c.key != key || c.stale) {
        let value = app.store.call("chat.read", vec![json!(card.workspace_id), json!(id)]).ok();
        // Read again where the person is (the same topic): its place kept.
        let kept = app.terminals.chats.remove(&id).filter(|c| c.key == key);
        let (up, count, content, fresh) = kept.map_or((0.0, 0, 0.0, false), |c| (c.up, c.count, c.content, c.fresh));
        app.terminals.chats.insert(id.clone(), Chat { key, value, up, count, content, fresh, stale: false, laid: None });
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, t.terminal_paper);
    let (strong, soft) = if t.dark { (Color32::from_white_alpha(0x80), Color32::from_white_alpha(0x42)) } else { (Color32::from_black_alpha(0x80), Color32::from_black_alpha(0x42)) };
    // Own (owner report 2026-12-08, BUGS #531: the chat lagged with several terminals open): what each frame needs of the
    // chat is read in place; its messages are copied only to be laid out again.
    let (working, progress, empty, last_mine) = {
        let chat = app.terminals.chats.get(&id).and_then(|c| c.value.as_ref());
        let messages = chat.and_then(|c| c["messages"].as_array());
        (chat.is_some_and(|c| c["working"] == true), chat.and_then(|c| c["progress"].as_str()).filter(|p| !p.is_empty()).map(str::to_owned),
            messages.is_none_or(|m| m.is_empty()), messages.and_then(|m| m.last()).is_some_and(|m| m["role"] == "user"))
    };
    let name = terminal["name"].as_str().unwrap_or_default();
    let agent_name = name;
    // Own (owner report 2026-12-02, BUGS #479): a terminal that ended waits on nothing.
    let ended = app.terminals.manager.as_ref().is_some_and(|m| !m.is_running(&id));
    let line = (working && !ended).then(|| progress.unwrap_or_else(|| l.working.replace("{}", name)));
    // Own (owner report 2026-12-07, BUGS #510): a shell with no agent in it is said over the chat (what is sent there
    // runs as a command), its process tree read again every 3 s.
    let every = std::time::Duration::from_secs(3);
    if app.terminals.agent_in.get(&id).is_none_or(|(at, _)| at.elapsed() >= every) {
        let now = crate::simple::agents::shell_runs_agent(app, &id);
        app.terminals.agent_in.insert(id.clone(), (Instant::now(), now));
    }
    ui.ctx().request_repaint_after(every);
    let shell_only = app.terminals.agent_in[&id].1 == Some(false);
    ui.interact(rect, Id::NULL.with(("terminal-chat", &id)), Sense::click());
    // Own (owner report 2026-11-26, BUGS #330): the question the agent waits on, read off its screen (the transcript
    // holds no permission prompt), answered here with a press.
    let menu = app.terminals.manager.as_ref().and_then(|m| terminal_view::menu_on_screen(&View::screen_text(&id, m)).map(|menu| terminal_view::Menu { tab: View::current_tab(&id, m), ..menu }));
    let asked = menu.as_ref().map_or(0.0, |m| question(app, ui, rect, z, &id, m, false));
    if empty && line.is_none() && menu.is_none() {
        // The glyph, then two lines, 8 apart, in the middle.
        let height = 26.0 + 8.0 + 18.2 + 8.0 + 15.4;
        let top = rect.center().y - height / 2.0 * z;
        let c = rect.center().x;
        paint_glyph(&mut app.glyphs, ui, "messages-square", Pos2::new(c - 13.0 * z, top), 26.0 * z, 2.0, soft);
        draw::text(ui, c, top + 34.0 * z, 18.2 * z, l.no_messages, sans(13.0 * z, 700.0), strong, Align2::CENTER_TOP, None);
        let hint = wrapped(ui, l.no_messages_hint, sans(11.0 * z, 400.0), soft, 15.4 * z, rect.width() - 48.0 * z);
        let w = hint.size().x;
        paint_wrapped(ui, hint, c - w / 2.0, top + 60.2 * z, 15.4 * z, 11.0 * z, false, soft);
        if shell_only {
            shell_start(app, ui, card, rect);
        }
        return;
    }
    // BUGS #531: the rows and their text parsed once per read of the chat (given back to it at the end).
    let mut laid = match app.terminals.chats.get_mut(&id).and_then(|c| c.laid.take()) {
        Some(laid) => laid,
        None => {
            let messages = app.terminals.chats.get(&id).and_then(|c| c.value.as_ref()).and_then(|c| c["messages"].as_array().cloned()).unwrap_or_default();
            let offset = local_offset_minutes();
            let now = now_ms();
            let rows = rows_of(&messages, |ms| (ms + offset * 60000).div_euclid(86400000), |ms| day_and_hour(ms, now, offset, l.today));
            // BUGS #511: a picture that cannot be read stays its path, as text.
            let rows: Vec<Row> = rows.into_iter().map(|row| match row {
                Row::Picture { path } if composer::picture(app, ui, &path).is_none() => Row::Text { mine: true, value: path },
                row => row,
            }).collect();
            let parsed = rows.iter().map(|row| match row { Row::Rich { value } => Some(rich::parse(value)), _ => None }).collect();
            Laid { rows, parsed, at: None, sizes: vec![] }
        }
    };
    // The log: padding 10 above and under, rows 12 in from the sides, a gutter of 8 kept for its scroll bar.
    let inner = rect.width() / z - 8.0 - 24.0;
    let mut y = 10.0;
    let mut shapes: Vec<(usize, f32, &Row, f32, f32)> = vec![];
    // Own (BUGS #169): the theme's colours: the person's bubbles in its accent, the agent's in its raised paper.
    // Own (owner report 2026-11-24): the person's words in white or black, whichever reads on the accent (the theme's
    // accent_text is the accent as text on the paper: pink on pink in the main theme).
    let (user_ink, agent_ink) = (if style == Style::Bubbles { ink_on(t.accent) } else { t.fg }, t.fg);
    // BUGS #604: the person's words on a soft wash of the look's accent over its paper.
    let wash = |share: f32| t.terminal_paper.lerp_to_gamma(t.accent, share);
    let (user_fill, agent_fill) = match style {
        Style::Bubbles => (t.accent, t.bg_active),
        Style::Cards => (wash(0.12), t.bg),
        Style::Focus => (wash(0.1), t.bg_active),
        Style::Compact => (wash(0.16), t.bg_active),
        Style::Terminal => (t.bg_hover, Color32::TRANSPARENT),
    };
    let look = rich::Look {
        ink: agent_ink, muted: t.fg_muted, accent: t.accent, paper: t.bg, head: t.bg_hover, border: t.border, success: t.success,
        destructive: t.destructive, dark: t.dark,
        series: [t.accent, t.success, t.warning, t.destructive, Color32::from_rgb(0x8e, 0x6c, 0xef), Color32::from_rgb(0x2a, 0xb3, 0xc0)],
    };
    let mut glyphs = std::mem::take(&mut app.glyphs); // given back at the end
    let mut copy_glyph = |ui: &egui::Ui, at: Pos2, size: f32, color: Color32| paint_glyph(&mut glyphs, ui, "copy", at, size, 2.0, color);
    let mut tools = rich::Tools { copy: &mut copy_glyph, code: l.code, copy_code: l.copy_code };
    // BUGS #531: the sizes of the text, code and rich rows measured once per width and size of the log.
    if laid.at != Some((inner, z, style)) {
        let named = draw::width(ui, agent_name, sans(13.0, 700.0)) + 24.0;
        laid.sizes = laid.rows.iter().zip(&laid.parsed).enumerate().map(|(index, (row, parsed))| {
            // BUGS #560: the name over the first bubble of the agent's run, the bubble at least as wide as it.
            let head = |(w, h): (f32, f32)| if style.named() && opens_run(&laid.rows, index) { (w.max(named), h + NAME_LINE) } else { (w, h) };
            match row {
                Row::Text { mine, value } => {
                    let lh = if *mine { 18.25 } else { 18.2 };
                    let room = inner - 48.0 - indent(*mine);
                    let galley = wrapped(ui, value, text_font(13.0), if *mine { user_ink } else { agent_ink }, lh, room - 24.0);
                    // BUGS #604: in Foco the agent's answer is a panel as wide as the log.
                    let w = if galley.rows.len() > value.lines().count().max(1) || (style == Style::Focus && !*mine) { room } else { galley.size().x + 24.0 };
                    let size = (w, galley.rows.len() as f32 * lh + 14.0);
                    if *mine { size } else { head(size) }
                }
                Row::Code { mine, value } => {
                    let lines = value.split('\n').count() as f32;
                    let w = value.split('\n').map(|s| draw::width(ui, s, mono(11.5))).fold(0.0, f32::max) + 22.0;
                    (w.min(inner - 48.0 - indent(*mine)), 31.0 + lines * 16.1 + 20.0 + 2.0)
                }
                Row::Rich { .. } => {
                    let blocks = parsed.as_deref().unwrap_or_default();
                    let full = inner - 24.0 - AVATAR;
                    let h = rich::show(ui, blocks, Pos2::ZERO, (full - 24.0) * z, z, &look, false, &mut tools, Id::NULL) / z;
                    // BUGS #554: a bubble of words ends with them (1 px spare so the lines break as measured).
                    let w = if style == Style::Focus { full } else { rich::fit(ui, blocks, (full - 24.0) * z, z, &look).map_or(full, |fit| (fit / z + 24.0 + 1.0).min(full)) };
                    head((w, h + 14.0))
                }
                _ => (0.0, 0.0),
            }
        }).collect();
        laid.at = Some((inner, z, style));
    }
    let rows = &laid.rows;
    let avatar_glyph = glyph_of(terminal, &app.store.state.preferences);
    let avatar_tint = tint(terminal).unwrap_or(t.accent);
    for (index, row) in rows.iter().enumerate() {
        y += gap_before(rows, index);
        let (w, h) = match row {
            Row::Date(_) => (inner, 14.0 + 15.4 + 6.0),
            Row::Tool { .. } => (inner, tool_height(row, &app.terminals.opened_tools)),
            // At most 240 by 240 (and the bubbles' width), its shape kept, never enlarged.
            Row::Picture { path } => {
                let size = composer::picture(app, ui, path).map_or(Vec2::splat(1.0), |p| p.1);
                let s = (240.0f32.min(inner - 48.0) / size.x).min(240.0 / size.y).min(1.0);
                (size.x * s, size.y * s)
            }
            _ => laid.sizes[index],
        };
        shapes.push((index, y, row, w, h));
        y += h;
    }
    if line.is_some() {
        y += 9.0 + 15.4 + 9.0;
    }
    let content = y + 10.0 + asked;
    let view = rect.height() / z;
    let chat_state = app.terminals.chats.get_mut(&id).unwrap();
    if chat_state.count != rows.len() + line.is_some() as usize {
        // Own (owner 2026-11-28, BUGS #389): scrolled up, the log stays where the person reads and says something came;
        // at its end (or after the person's own message) it follows.
        if chat_state.count > 0 && chat_state.up > 1.0 && !last_mine {
            chat_state.up += (content - chat_state.content).max(0.0);
            chat_state.fresh = true;
        } else {
            chat_state.up = 0.0;
        }
        chat_state.count = rows.len() + line.is_some() as usize;
    }
    chat_state.content = content;
    if ui.rect_contains_pointer(rect) {
        chat_state.up = (chat_state.up + ui.input(|i| i.smooth_scroll_delta.y) / z).clamp(0.0, (content - view).max(0.0));
    }
    if chat_state.up <= 1.0 {
        chat_state.fresh = false;
    }
    let fresh = chat_state.fresh;
    let top = rect.top() - ((content - view).max(0.0) - chat_state.up) * z;
    let last_tool = rows.iter().rposition(|r| matches!(r, Row::Tool { .. }));
    let clip = ui.clip_rect();
    let mut icons = vec![];
    ui.scope(|ui| {
        ui.set_clip_rect(rect.intersect(clip));
        for (index, y, row, w, h) in shapes {
            let y = top + y * z;
            // BUGS #531: only the rows in view are drawn.
            if y > rect.bottom() || y + h * z < rect.top() {
                continue;
            }
            // BUGS #560: the terminal's icon beside the first bubble of the agent's run, its name inside it; BUGS #563: the
            // Compact look puts the icon by each of the agent's bubbles, the Terminal look a person's by the person's rows.
            let opens = opens_run(rows, index);
            let named = if style.named() && opens && matches!(row, Row::Text { .. } | Row::Rich { .. }) { NAME_LINE * z } else { 0.0 };
            let words = matches!(row, Row::Text { .. } | Row::Rich { .. } | Row::Code { .. });
            let person_opens = bare && row.mine() == Some(true) && index.checked_sub(1).is_none_or(|i| rows[i].mine() != Some(true));
            if style.named() && opens {
                let icon = Rect::from_min_size(Pos2::new(rect.left() + 12.0 * z, y), Vec2::splat(28.0 * z));
                draw::rounded(ui, icon, 8.0 * z, t.bg, Stroke::new(z, t.border));
                icons.push((icon.center() - Vec2::splat(8.0 * z), avatar_glyph, avatar_tint));
                // BUGS #604: the name goes over its card, once the card is painted (below).
            } else if words && row.mine() == Some(false) && (opens || style == Style::Compact) {
                icons.push((Pos2::new(rect.left() + 18.0 * z, y + 8.0 * z), avatar_glyph, avatar_tint));
            } else if words && person_opens {
                icons.push((Pos2::new(rect.left() + 18.0 * z, y + 8.0 * z), "user", t.fg_muted));
            }
            match row {
                Row::Date(text) => {
                    draw::text(ui, rect.left() + (12.0 + inner / 2.0) * z, y + 14.0 * z, 15.4 * z, text, sans(11.0 * z, 600.0), strong, Align2::CENTER_TOP, None);
                }
                Row::Text { mine, value } => {
                    let x = if indent(*mine) == 0.0 { rect.left() + (12.0 + inner - w) * z } else { rect.left() + (12.0 + AVATAR) * z };
                    let fill = if *mine { user_fill } else { agent_fill };
                    paper(&mut app.terminals, ui, style, Pos2::new(x, y), w, h, *mine, has_tail(rows, index), fill, z, t.border);
                    let lh = if *mine { 18.25 } else { 18.2 };
                    // Own (owner request 2026-11-28, BUGS #385): selectable, its web addresses links.
                    let ink = if *mine { user_ink } else { agent_ink };
                    let links = rich::addresses(value);
                    let room = inner - 48.0 - indent(*mine);
                    let scaled = linked(ui, value, text_font(13.0 * z), ink, lh * z, (room - 24.0) * z, &links);
                    rich::selectable(ui, scaled, Pos2::new(x + 12.0 * z, y + 7.0 * z + named), ink, &links, Id::NULL.with(("chat-text", &id, index)));
                }
                Row::Code { mine, value } => {
                    let x = if indent(*mine) == 0.0 { rect.left() + (12.0 + inner - w) * z } else { rect.left() + (12.0 + AVATAR) * z };
                    let block = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h) * z);
                    let (paper, head, border, label, text) = (look.paper, look.head, look.border, t.fg_muted, t.fg);
                    let radius = CornerRadius::same((12.0 * z).round() as u8);
                    ui.painter().rect_filled(block, radius, paper);
                    ui.painter().rect_filled(Rect::from_min_size(block.min, Vec2::new(block.width(), 32.0 * z)), CornerRadius { nw: radius.nw, ne: radius.ne, sw: 0, se: 0 }, head);
                    ui.painter().rect_stroke(block, radius, Stroke::new(z, border), StrokeKind::Inside);
                    draw::text(ui, block.left() + 11.0 * z, block.top() + 1.0 * z + 7.8 * z, 15.4 * z, l.code, sans(11.0 * z, 400.0), label, Align2::LEFT_TOP, None);
                    let copy = Rect::from_min_size(Pos2::new(block.right() - 11.0 * z - 17.0 * z, block.top() + 8.0 * z), Vec2::splat(17.0 * z));
                    (tools.copy)(ui, copy.min + Vec2::splat(3.0 * z), 11.0 * z, label);
                    if ui.interact(copy, Id::NULL.with(("chat-copy", &id, y as i32)), Sense::click()).on_hover_text(l.copy_code).clicked() {
                        ui.ctx().copy_text(value.clone());
                    }
                    for (n, text_line) in value.split('\n').enumerate() {
                        draw::text(ui, block.left() + 11.0 * z, block.top() + (32.0 + 10.0 + n as f32 * 16.1) * z, 16.1 * z, text_line, mono(11.5 * z), text, Align2::LEFT_TOP, None);
                    }
                }
                Row::Picture { path } => {
                    // A press shows it big over the terminal (the viewer of BUGS #160).
                    let Some((tex, _)) = composer::picture(app, ui, path) else { continue };
                    let at = Rect::from_min_size(Pos2::new(rect.left() + (12.0 + inner - w) * z, y), Vec2::new(w, h) * z);
                    ui.painter().add(egui::epaint::RectShape::filled(at, draw::radius_of(12.0 * z), Color32::WHITE).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
                    ui.painter().rect_stroke(at, 12.0 * z, Stroke::new(z, t.border), StrokeKind::Inside);
                    if ui.interact(at, Id::NULL.with(("chat-picture", &id, y as i32)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.terminals.composer.viewing = Some((id.clone(), path.clone()));
                    }
                }
                Row::Tool { .. } => {
                    let live = line.is_some() && last_tool == Some(index);
                    // BUGS #604: the light looks put a run of tools on a rounded bar of their paper.
                    if matches!(style, Style::Cards | Style::Focus | Style::Compact) {
                        let bar = Rect::from_min_size(Pos2::new(rect.left() + 12.0 * z, y), Vec2::new(w, TOOL_ROW) * z);
                        ui.painter().rect_filled(bar, 8.0 * z, t.bg_hover);
                    }
                    paint_tool(&mut app.terminals.opened_tools, ui, Pos2::new(rect.left() + 12.0 * z, y), w, z, row, live, &look, &l);
                }
                Row::Rich { .. } => {
                    let x = rect.left() + (12.0 + AVATAR) * z;
                    paper(&mut app.terminals, ui, style, Pos2::new(x, y), w, h, false, has_tail(rows, index), agent_fill, z, t.border);
                    let blocks = laid.parsed[index].as_deref().unwrap_or_default();
                    rich::show(ui, blocks, Pos2::new(x + 12.0 * z, y + 7.0 * z + named), (w - 24.0) * z, z, &look, true, &mut tools, Id::NULL.with(("chat-rich", &id, index)));
                }
            }
            if named > 0.0 {
                draw::text(ui, rect.left() + (12.0 + AVATAR + 12.0) * z, y + 7.0 * z, NAME_LINE * z, agent_name, sans(13.0 * z, 700.0), agent_ink, Align2::LEFT_TOP, Some((w - 24.0) * z));
            }
        }
        if let Some(line) = &line {
            // Own (owner request 2026-11-24): three dots that pulse in turn before the line, so that a thinking agent never
            // looks stuck.
            let y = top + (content - asked - 10.0 - 15.4 - 9.0) * z;
            let c = rect.left() + (12.0 + inner / 2.0) * z;
            let w = draw::width(ui, line, sans(11.0 * z, 400.0));
            let x = c - (w + 26.0 * z) / 2.0;
            let time = ui.input(|i| i.time);
            for k in 0..3 {
                let pulse = (((time * 3.0 - k as f64 * 0.6).sin() + 1.0) / 2.0) as f32;
                ui.painter().circle_filled(Pos2::new(x + (3.0 + k as f32 * 8.0) * z, y + 7.7 * z), (2.0 + pulse) * z, t.accent.gamma_multiply(0.35 + 0.65 * pulse));
            }
            draw::text(ui, x + 26.0 * z, y, 15.4 * z, line, sans(11.0 * z, 400.0), strong, Align2::LEFT_TOP, None);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    });
    if let Some(c) = app.terminals.chats.get_mut(&id) {
        c.laid = Some(laid);
    }
    app.glyphs = glyphs;
    ui.scope(|ui| {
        ui.set_clip_rect(rect.intersect(clip));
        for (at, glyph, color) in icons { paint_glyph(&mut app.glyphs, ui, glyph, at, 16.0 * z, 2.0, color); }
    });
    if let Some(menu) = &menu {
        question(app, ui, rect, z, &id, menu, true);
    }
    if fresh {
        let label = if app.store.state.preferences["appLanguage"].as_str().is_some_and(|l| l.starts_with("en")) { "New reply  ↓" } else { "Nova resposta  ↓" };
        let w = draw::width(ui, label, sans(11.5 * z, 600.0)) + 24.0 * z;
        let pill = Rect::from_center_size(Pos2::new(rect.center().x, rect.bottom() - 24.0 * z), Vec2::new(w, 26.0 * z));
        let hit = ui.interact(pill, Id::NULL.with(("chat-fresh", &id)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(pill, CornerRadius::same((13.0 * z) as u8), if hit.hovered() { t.accent.gamma_multiply(0.85) } else { t.accent });
        draw::text(ui, pill.center().x, pill.center().y, 15.0 * z, label, sans(11.5 * z, 600.0), ink_on(t.accent), Align2::CENTER_CENTER, None);
        if hit.clicked() && let Some(c) = app.terminals.chats.get_mut(&id) {
            (c.up, c.fresh) = (0.0, false);
        }
    }
    if shell_only {
        shell_start(app, ui, card, rect);
    }
    // Own (owner request 2026-11-28, BUGS #385): a link pressed in the chat opens a portal at it, beside this terminal and
    // connected to it (the agent can drive what the person opened).
    if let Some(url) = ui.ctx().data_mut(|d| d.remove_temp::<String>(Id::new(rich::LINK))) {
        let name = url.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default().to_owned();
        let node = card.node["id"].as_str().unwrap_or_default().to_owned();
        crate::cards::create_beside(app, card.workspace_id, &node, "portal", &json!({ "name": name, "url": url }));
    }
}

/// Own (BUGS #510): the notice over a chat whose terminal is at its shell. Own (owner request 2026-12-08, BUGS #516): under
/// it a pill per agent of the person's presets (its logo and name; a press types its command in the shell), then one that
/// goes on in the shell (its screen).
/// Each agent of the person's active presets once (its first preset): its logo, its short name and its command.
fn agent_pills(presets: &Value) -> Vec<(Option<&'static str>, String, String)> {
    let mut pills: Vec<(Option<&'static str>, String, String)> = vec![];
    for p in presets.as_array().into_iter().flatten().filter(|p| p["isActive"] != false) {
        let command = p["command"].as_str().unwrap_or_default().trim();
        let program = dialog::program_of(command);
        if dialog::agent_of(command) == "genericShell" || pills.iter().any(|(_, _, c)| dialog::program_of(c) == program) {
            continue;
        }
        let name = match program.as_str() {
            "claude" => "Claude".to_owned(),
            "codex" => "Codex".to_owned(),
            "agy" => "Antigravity".to_owned(),
            "gemini" => "Gemini".to_owned(),
            "opencode" => "OpenCode".to_owned(),
            _ => p["name"].as_str().unwrap_or(&program).to_owned(),
        };
        pills.push((brand_of(p), name, command.to_owned()));
    }
    pills
}

fn shell_start(app: &mut App, ui: &egui::Ui, card: &Card, rect: Rect) {
    let (t, l, z) = (app.theme, labels(app), card.zoom);
    let terminal = &card.node["content"]["terminal"];
    let id = terminal["id"].as_str().unwrap_or_default().to_owned();
    // The shell's pill last, with no command.
    let mut pills: Vec<(Option<&'static str>, String, Option<String>)> = agent_pills(&app.store.state.preferences["agentPresets"]).into_iter().map(|(logo, name, command)| (logo, name, Some(command))).collect();
    let shell = dialog::program_of(terminal["shellPath"].as_str().filter(|s| !s.is_empty()).unwrap_or("powershell"));
    let shell = if matches!(shell.as_str(), "powershell" | "pwsh") { "PowerShell".to_owned() } else { shell };
    pills.push((None, l.continue_in.replace("{}", &shell), None));
    // Laid out in rows inside the strip, under its text.
    let galley = wrapped(ui, l.shell_only, sans(11.5 * z, 500.0), t.warning, 16.0 * z, rect.width() - 48.0 * z);
    let room = rect.width() - 40.0 * z;
    let (mut x, mut y, mut places) = (0.0, 0.0, vec![]);
    for (logo, name, _) in &pills {
        let w = draw::width(ui, name, sans(11.5 * z, 600.0)) + if logo.is_some() { 20.0 * z } else { 0.0 } + 24.0 * z;
        if x > 0.0 && x + w > room {
            (x, y) = (0.0, y + 32.0 * z);
        }
        places.push((x, y, w));
        x += w + 6.0 * z;
    }
    let strip = Rect::from_min_size(rect.min + Vec2::splat(8.0 * z), Vec2::new(rect.width() - 16.0 * z, galley.size().y + 24.0 * z + y + 26.0 * z + 7.0 * z));
    ui.painter().rect_filled(strip, 8.0 * z, t.bg);
    ui.painter().rect_filled(strip, 8.0 * z, t.warning.gamma_multiply(0.16));
    ui.painter().rect_stroke(strip, 8.0 * z, Stroke::new(z, t.warning.gamma_multiply(0.5)), StrokeKind::Inside);
    let top = strip.top() + 7.0 * z + galley.size().y + 10.0 * z;
    paint_wrapped(ui, galley, strip.left() + 12.0 * z, strip.top() + 7.0 * z, 16.0 * z, 11.5 * z, false, t.warning);
    let mut picked = None;
    for (i, ((logo, name, _), (x, y, w))) in pills.iter().zip(places).enumerate() {
        let pill = Rect::from_min_size(Pos2::new(strip.left() + 12.0 * z + x, top + y), Vec2::new(w, 26.0 * z));
        let hit = ui.interact(pill, Id::NULL.with(("shell-start", &id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(pill, CornerRadius::same((13.0 * z) as u8), if hit.hovered() { t.bg_hover } else { t.bg_elevated });
        ui.painter().rect_stroke(pill, CornerRadius::same((13.0 * z) as u8), Stroke::new(z, t.border), StrokeKind::Inside);
        let mut at = pill.left() + 12.0 * z;
        if let Some(logo) = logo {
            paint_glyph(&mut app.glyphs, ui, logo, Pos2::new(at, pill.center().y - 7.0 * z), 14.0 * z, 2.0, t.fg);
            at += 20.0 * z;
        }
        draw::text(ui, at, pill.center().y - 7.5 * z, 15.0 * z, name, sans(11.5 * z, 600.0), t.fg, Align2::LEFT_CENTER, None);
        if hit.clicked() {
            picked = Some(pills[i].2.clone());
        }
    }
    match picked {
        Some(Some(typed)) => {
            if let Some(m) = app.terminals.manager.clone() {
                let _ = m.write(&id, &format!("{typed}\r"));
            }
            // The notice waits for the next look at the shell's processes (the agent is starting).
            app.terminals.agent_in.insert(id, (Instant::now(), None));
        }
        // Owner request 2026-12-08: the shell opens clean.
        Some(None) => {
            if let Some(m) = app.terminals.manager.clone() {
                let _ = m.write(&id, if matches!(shell.as_str(), "PowerShell" | "cmd") { "cls\r" } else { "clear\r" });
            }
            command(app, card.workspace_id, card.node, "chat");
        }
        None => {}
    }
}

/// Own (BUGS #330): the question the agent waits on, at the foot of the chat: its lines, then a button per choice (the
/// one its screen marks outlined); a press picks it in the terminal. Answers its height (canvas units, with the gap
/// over it); `paint` false only measures.
fn question(app: &mut App, ui: &mut egui::Ui, rect: Rect, z: f32, id: &str, menu: &terminal_view::Menu, paint: bool) -> f32 {
    let t = app.theme;
    let w = rect.width() / z - 8.0 - 24.0;
    // Own (owner request 2026-12-02, BUGS #480): Claude Code's row of questions ("← ☐ Um  ☐ Dois  ✓ Submit →") drawn as
    // dots, filled once answered; a dot pressed, or an arrow, goes to that question (the left and right keys).
    let tab_line = menu.question.iter().position(|l| question_tabs(l).is_some());
    let tabs = tab_line.and_then(|i| question_tabs(&menu.question[i])).unwrap_or_default();
    let lines: Vec<&str> = menu.question.iter().enumerate().filter(|(i, _)| Some(*i) != tab_line).map(|(_, l)| l.as_str()).collect();
    let first = lines.iter().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or_default();
    // BUGS #504: the tab the screen paints current; its text alone never says (the question under it is not its name).
    let current = menu.tab.filter(|i| *i < tabs.len())
        .or_else(|| tabs.iter().position(|(name, _)| !name.is_empty() && first.starts_with(name.as_str()))).unwrap_or(tabs.len().saturating_sub(1));
    let dots = if tabs.is_empty() { 0.0 } else { 28.0 };
    let text = lines.join("\n").trim_matches('\n').to_owned();
    let lh = 16.0;
    let galley = (!text.is_empty()).then(|| wrapped(ui, &text, sans(12.0 * z, 400.0), t.fg, lh * z, (w - 24.0) * z));
    let rows = galley.as_ref().map_or(0, |g| g.rows.len().min(12)) as f32;
    let button = |c: &(String, String)| if c.1.is_empty() { 30.0 } else { 44.0 };
    // Own (owner report 2026-12-02, BUGS #481): a choice that takes words ("Type something.") opens a field under it;
    // Enter sends the words with that choice (pressed alone, it left Claude Code waiting on words the chat never asked).
    let typing_id = Id::NULL.with(("chat-typing", id));
    let typing: Option<usize> = ui.data(|d| d.get_temp(typing_id)).filter(|i| *i < menu.choices.len());
    let field = if typing.is_some() { 36.0 } else { 0.0 };
    let h = field + 12.0 + dots + rows * lh + if rows > 0.0 { 8.0 } else { 0.0 } + menu.choices.iter().map(|c| button(c) + 6.0).sum::<f32>() + 6.0;
    if !paint {
        return h + 10.0;
    }
    let panel = Rect::from_min_size(Pos2::new(rect.left() + 12.0 * z, rect.bottom() - (h + 10.0) * z), Vec2::new(w, h) * z);
    draw::rounded(ui, panel, 12.0 * z, t.bg, Stroke::new(z, t.accent));
    let mut y = panel.top() + 12.0 * z;
    if !tabs.is_empty() {
        let mid = y + 10.0 * z;
        let mut x = panel.left() + 12.0 * z;
        let mut goto = None;
        let arrow = |ui: &mut egui::Ui, glyphs: &mut crate::glyph::Glyphs, x: f32, glyph: &str, salt: &str| {
            let r = Rect::from_center_size(Pos2::new(x + 10.0 * z, mid), Vec2::splat(20.0 * z));
            let hit = ui.interact(r, Id::NULL.with(("chat-tab-arrow", id, salt)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.hovered() { draw::fill(ui, r, 6.0 * z, t.bg_hover); }
            paint_glyph(glyphs, ui, glyph, r.center() - Vec2::splat(6.5 * z), 13.0 * z, 2.0, t.fg_muted);
            hit.clicked()
        };
        if arrow(ui, &mut app.glyphs, x, "chevron-left", "l") && current > 0 { goto = Some(current - 1); }
        x += 26.0 * z;
        for (i, (name, answered)) in tabs.iter().enumerate() {
            let c = Pos2::new(x + 8.0 * z, mid);
            let r = Rect::from_center_size(c, Vec2::splat(16.0 * z));
            let submit = i + 1 == tabs.len() && name.is_empty();
            let tip = if submit { if app.texts.english { "Submit" } else { "Enviar" } } else { name.as_str() };
            let hit = ui.interact(r, Id::NULL.with(("chat-tab", id, i)), Sense::click()).on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand);
            if i == current { ui.painter().circle_stroke(c, 7.5 * z, Stroke::new(1.5 * z, t.accent)); }
            if submit {
                paint_glyph(&mut app.glyphs, ui, "check", c - Vec2::splat(5.5 * z), 11.0 * z, 2.0, if hit.hovered() { t.accent } else { t.fg_muted });
            } else if *answered {
                ui.painter().circle_filled(c, 4.5 * z, t.accent);
            } else {
                ui.painter().circle_stroke(c, 4.5 * z, Stroke::new(1.2 * z, if hit.hovered() { t.accent } else { t.fg_muted }));
            }
            if hit.clicked() { goto = Some(i); }
            x += 20.0 * z;
        }
        if arrow(ui, &mut app.glyphs, x, "chevron-right", "r") && current + 1 < tabs.len() { goto = Some(current + 1); }
        x += 28.0 * z;
        if let Some(name) = tabs.get(current).map(|t| t.0.as_str()).filter(|n| !n.is_empty()) {
            draw::text(ui, x, mid - 8.0 * z, 16.0 * z, name, sans(11.5 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, Some(panel.right() - x - 12.0 * z));
        }
        if let (Some(to), Some(m)) = (goto.filter(|to| *to != current), &app.terminals.manager) {
            let (m, id, key) = (m.clone(), id.to_owned(), if to > current { "\x1b[C" } else { "\x1b[D" });
            let times = to.abs_diff(current);
            std::thread::spawn(move || for _ in 0..times { let _ = m.write(&id, key); std::thread::sleep(std::time::Duration::from_millis(50)); });
        }
        y += dots * z;
    }
    if let Some(galley) = galley {
        ui.scope(|ui| {
            ui.set_clip_rect(Rect::from_min_max(panel.min, Pos2::new(panel.right(), y + rows * lh * z)).intersect(ui.clip_rect()));
            paint_wrapped(ui, galley, panel.left() + 12.0 * z, y, lh * z, 12.0 * z, false, t.fg);
        });
        y += (rows * lh + 8.0) * z;
    }
    let manager = app.terminals.manager.clone();
    for (i, choice) in menu.choices.iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(panel.left() + 12.0 * z, y), Vec2::new(w - 24.0, button(choice)) * z);
        let hit = ui.interact(b, Id::NULL.with(("chat-choice", id, i)), Sense::click());
        let fill = if hit.hovered() { t.bg_active } else { t.bg_hover };
        draw::rounded(ui, b, 8.0 * z, fill, if i == menu.at { Stroke::new(z, t.accent) } else { Stroke::NONE });
        draw::text(ui, b.left() + 10.0 * z, b.top() + 7.0 * z, 16.0 * z, &format!("{}.", i + 1), sans(12.0 * z, 700.0), t.accent, Align2::LEFT_TOP, None);
        draw::text(ui, b.left() + 28.0 * z, b.top() + 7.0 * z, 16.0 * z, &choice.0, sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(b.width() - 38.0 * z));
        if !choice.1.is_empty() {
            draw::text(ui, b.left() + 28.0 * z, b.top() + 23.0 * z, 14.0 * z, &choice.1, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(b.width() - 38.0 * z));
        }
        let words = choice.0.trim_end_matches('.').to_lowercase();
        // BUGS #559: Claude Code 2.1.346 says "Type something else".
        let takes_words = words.starts_with("type something") || matches!(words.as_str(), "digite algo" | "other" | "outro");
        if hit.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && let Some(m) = &manager {
            if takes_words {
                ui.data_mut(|d| { d.insert_temp(typing_id, i); d.insert_temp(typing_id.with("focus"), true); });
            } else {
                terminal_view::choose(m, id, menu.at, i, None);
            }
        }
        y += (button(choice) + 6.0) * z;
        if typing == Some(i) {
            let r = Rect::from_min_size(Pos2::new(panel.left() + 12.0 * z, y), Vec2::new(w - 24.0, 30.0) * z);
            draw::rounded(ui, r, 8.0 * z, t.bg, Stroke::new(z, t.accent));
            let fid = typing_id.with("field");
            let mut text: String = ui.data(|d| d.get_temp(fid)).unwrap_or_default();
            let edit = egui::TextEdit::singleline(&mut text).id(fid).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
                .font(egui::FontId::new(12.0 * z, draw::sans(12.0, 400.0).family())).text_color(t.fg).hint_text(if app.texts.english { "Your answer, Enter to send" } else { "Sua resposta, Enter para enviar" });
            let out = ui.put(r.shrink2(Vec2::new(10.0, 7.0) * z), edit);
            if ui.data_mut(|d| d.remove_temp::<bool>(typing_id.with("focus"))).is_some() { out.request_focus(); }
            let (enter, escape) = ui.input(|k| (k.key_pressed(egui::Key::Enter), k.key_pressed(egui::Key::Escape)));
            if out.lost_focus() && enter && !text.trim().is_empty() && let Some(m) = &manager {
                terminal_view::choose(m, id, menu.at, i, Some(std::mem::take(&mut text)));
                ui.data_mut(|d| d.remove::<usize>(typing_id));
            } else if escape {
                ui.data_mut(|d| d.remove::<usize>(typing_id));
            }
            ui.data_mut(|d| d.insert_temp(fid, text));
            y += 36.0 * z;
        }
    }
    h + 10.0
}

/// Claude Code's row of questions, "← ☐ Um  ☒ Dois  ✓ Submit →": each question's name and whether it is answered; the
/// last, Submit, with no name.
fn question_tabs(line: &str) -> Option<Vec<(String, bool)>> {
    Some(terminal_view::tab_row(line)?.into_iter().map(|(name, answered, _)| (name, answered)).collect())
}

/// Own (BUGS #192): the composer's microphone and speaker. The first press of the microphone without the voice models
/// asks to download them (once, ~640 MB); recording, it is red; the text heard goes into the field at its end.
fn voice_tools(app: &mut App, ui: &mut egui::Ui, card: &Card, id: &str, mic: Rect, speaker: Rect, k: f32) {
    let t = app.theme;
    let phase = crate::voice::phase_of(id);
    let english = app.texts.english;
    let say = |pt: &'static str, en: &'static str| if english { en } else { pt };
    let tip = match &phase {
        crate::voice::Phase::Recording => say("Parar e transcrever", "Stop and transcribe").to_owned(),
        crate::voice::Phase::Transcribing => say("Transcrevendo…", "Transcribing…").to_owned(),
        crate::voice::Phase::Downloading(step) => format!("{} {step}", say("Baixando os modelos de voz", "Downloading the voice models")),
        crate::voice::Phase::Failed(e) => e.clone(),
        _ if !crate::voice::ready() => format!("{} (~{} MB)", say("Ditado: baixar os modelos de voz uma vez", "Dictation: download the voice models once"), crate::voice::SIZE_MB),
        _ => say("Ditar: para sozinho após 4 s de pausa; ou segure Ctrl+Espaço", "Dictate: stops after a 4 s pause; or hold Ctrl+Space").to_owned(),
    };
    let hit = ui.interact(mic, Id::NULL.with(("composer-mic", id)), Sense::click()).on_hover_text(tip);
    let recording = phase == crate::voice::Phase::Recording;
    if recording {
        // Own (BUGS #224): a pulse round the microphone and, over the bar, "Gravando 0:04" with the loudness.
        let (seconds, level, held) = crate::voice::recording_of(id).unwrap_or_default();
        let pulse = (ui.input(|i| i.time) * 3.0).sin().abs() as f32;
        ui.painter().circle_filled(mic.center(), mic.width() / 2.0 + (2.0 + 4.0 * level) * k, t.destructive.gamma_multiply(0.25 + 0.25 * pulse));
        ui.painter().circle_filled(mic.center(), mic.width() / 2.0, t.destructive);
        let label = format!("{} {}:{:02}{}", say("Gravando", "Recording"), seconds as u32 / 60, seconds as u32 % 60,
            if held { say(" · solte Ctrl+Espaço para parar", " · let go of Ctrl+Space to stop") } else { say(" · para após 4 s de pausa", " · stops after a 4 s pause") });
        let font = sans(11.0 * k, 600.0);
        let w = draw::width(ui, &label, font) + (26.0 + 46.0) * k;
        let pill = Rect::from_min_size(Pos2::new(mic.right() - w, mic.top() - 34.0 * k), Vec2::new(w, 24.0 * k));
        draw::rounded(ui, pill, 12.0 * k, t.bg, Stroke::new(k, t.destructive));
        ui.painter().circle_filled(Pos2::new(pill.left() + 12.0 * k, pill.center().y), 4.0 * k, t.destructive.gamma_multiply(0.5 + 0.5 * pulse));
        draw::text(ui, pill.left() + 22.0 * k, pill.top() + 4.0 * k, 16.0 * k, &label, font, t.fg, Align2::LEFT_TOP, None);
        for i in 0..5 {
            let on = level * 5.0 > i as f32;
            let bar = Rect::from_min_size(Pos2::new(pill.right() - (44.0 - i as f32 * 7.0) * k, pill.center().y - (2.0 + i as f32 * 1.5) * k), Vec2::new(4.0 * k, (4.0 + i as f32 * 3.0) * k));
            ui.painter().rect_filled(bar, 1.0 * k, if on { t.destructive } else { t.fg_muted.gamma_multiply(0.3) });
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    } else if hit.hovered() {
        ui.painter().circle_filled(mic.center(), mic.width() / 2.0, t.bg_hover);
    }
    let busy = matches!(phase, crate::voice::Phase::Transcribing | crate::voice::Phase::Downloading(_));
    let ink = if recording { Color32::WHITE } else if busy { t.accent } else if matches!(phase, crate::voice::Phase::Failed(_)) { t.warning } else { t.fg_muted };
    paint_glyph(&mut app.glyphs, ui, "mic", mic.center() - Vec2::splat(6.5 * k), 13.0 * k, 2.0, ink);
    if busy {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
    if hit.clicked() {
        crate::voice::clear_failure(id);
        // Own (owner request 2026-11-24, BUGS #229): without the voice pack, the first press opens Configurações › Voz,
        // which says what it is and downloads it there.
        // Own (owner request 2026-11-27, BUGS #358): with Handy chosen for dictation, it records and pastes into the composer.
        if app.store.state.preferences["voiceDictation"] == "handy" && crate::extensions::unlocks(app, "dictation") {
            if let Err(e) = crate::voice::handy_toggle() {
                crate::shell::toast(app, ui, &e);
            }
        } else if crate::voice::ready() { crate::voice::toggle(id, ui.ctx()) } else { crate::voice::show_settings(app) }
        app.terminals.focus_composer = true;
    }
    if let Some(text) = crate::voice::take_heard(id) {
        let draft = app.terminals.drafts.entry(id.to_owned()).or_default();
        if !draft.is_empty() && !draft.ends_with(' ') {
            draft.push(' ');
        }
        draft.push_str(&text);
        app.terminals.focus_composer = true;
    }
    // The speaker: on, the agent's next finished replies are read aloud (the chat's last reply, asked every 2 s).
    let on = crate::voice::speaking(id);
    let hit = ui.interact(speaker, Id::NULL.with(("composer-speaker", id)), Sense::click()).on_hover_text(if on { say("Parar de ler as respostas", "Stop reading the replies") } else { say("Ler as respostas em voz alta", "Read the replies aloud") });
    if hit.hovered() || on {
        ui.painter().circle_filled(speaker.center(), speaker.width() / 2.0, if on { t.accent.gamma_multiply(0.2) } else { t.bg_hover });
    }
    paint_glyph(&mut app.glyphs, ui, if on { "volume-2" } else { "volume-x" }, speaker.center() - Vec2::splat(6.5 * k), 13.0 * k, 2.0, if on { t.accent } else { t.fg_muted });
    if hit.clicked() {
        let local = crate::voice::voice_of(&app.store.state.preferences).provider == "local";
        if local && !crate::voice::ready() {
            crate::voice::show_settings(app);
        } else {
            let (last, _) = last_reply(app, card.workspace_id, id);
            crate::voice::toggle_speaker(id, card.workspace_id, last);
        }
    }
}

/// The last reply of `terminal`'s agent and whether it is still working (its chat, which follows the agent's own
/// transcript while the speaker is on: desktop_host `watch_chats`).
fn last_reply(app: &mut App, workspace: &str, terminal: &str) -> (String, bool) {
    let chat = app.store.call("chat.read", vec![json!(workspace), json!(terminal)]).unwrap_or_default();
    let last = chat["messages"].as_array().and_then(|m| m.iter().rev().find(|x| x["role"] == "agent")).and_then(|x| x["text"].as_str()).unwrap_or_default().to_owned();
    (last, chat["working"] == true)
}

/// Own (owner report 2026-11-24, BUGS #224: "ouvir as respostas... não ouvi nada"): each frame of the window, every 2 s,
/// the terminals whose speaker is on have their agent's finished reply read aloud, whether their card is drawn or not.
pub fn read_aloud(app: &mut App, ctx: &egui::Context) {
    let speakers = crate::voice::speakers();
    if speakers.is_empty() {
        return;
    }
    let key = Id::NULL.with("composer-speaker-asked");
    let now = ctx.input(|i| i.time);
    if ctx.data(|d| d.get_temp::<f64>(key)).is_some_and(|at| now - at < 2.0) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(key, now));
    let voice = crate::voice::voice_of(&app.store.state.preferences);
    for (terminal, workspace) in speakers {
        let (last, working) = last_reply(app, &workspace, &terminal);
        if !working && !last.is_empty() {
            crate::voice::heard_reply(&terminal, &last, &voice);
        }
    }
    ctx.request_repaint_after(std::time::Duration::from_secs(2));
}

/// The height of the docked composer bar at zoom 1 (BUGS #189).
const DOCK: f32 = 36.0;

/// The docked bar's paper: the card's, a hairline towards the screen.
fn bar_paper(ui: &egui::Ui, rect: Rect, z: f32, t: crate::theme::Theme) {
    ui.painter().rect_filled(rect, 0.0, t.bg);
    ui.painter().hline(rect.x_range(), rect.top() + 0.5 * z, Stroke::new(z, t.border));
}

/// The docked bar of a terminal not being typed to: the clip, the hint and the send arrow, at rest (selecting the card
/// brings the field).
fn idle_bar(app: &mut App, ui: &mut egui::Ui, rect: Rect, z: f32, chat: Option<&str>, look: Style) {
    let (t, l) = (app.theme, labels(app));
    bar_paper(ui, rect, z, t);
    let mid = rect.center().y;
    let clip = Rect::from_center_size(Pos2::new(rect.left() + 17.0 * z, mid), Vec2::splat(19.5 * z));
    let send = Rect::from_center_size(Pos2::new(rect.right() - 17.75 * z, mid), Vec2::splat(19.5 * z));
    let (shape, shift) = bar_look(ui, &mut app.glyphs, look, rect, clip, send.left() - 10.0 * z, send, z, t, false);
    paint_glyph(&mut app.glyphs, ui, "paperclip", clip.center() - Vec2::splat(7.0 * z), 14.0 * z, 2.0, t.fg_muted);
    let hint = chat.map_or_else(|| l.quick_hint.to_owned(), |name| l.chat_hint.replace("{}", name));
    let right = send.left() - 14.0 * z;
    let left = rect.left() + (34.0 + shift) * z;
    let font = if look == Style::Terminal { mono(12.5 * z) } else { sans(13.0 * z, 400.0) };
    draw::text(ui, left, mid - 10.0 * z, 20.0 * z, &hint, font, t.fg_muted, Align2::LEFT_TOP, Some((right - left).max(0.0)));
    send_glyph(&mut app.glyphs, ui, shape, send, z, t, false);
}

/// The send's mark on its shape: white (or black) on a filled one, the accent or muted when bare.
fn send_glyph(glyphs: &mut crate::glyph::Glyphs, ui: &egui::Ui, shape: Send, send: Rect, k: f32, t: crate::theme::Theme, ready: bool) {
    let (name, color) = match shape {
        Send::Bare => ("send", if ready { t.accent } else { ink(t.fg_muted, 0.6) }),
        Send::Circle | Send::Pill => ("arrow-up", ink_on(t.accent)),
        Send::Square => ("send", ink_on(t.accent)),
    };
    glyphs.paint(ui, name, send.center() - Vec2::splat(7.0 * k), 14.0 * k, 2.0, color);
}

/// How a chat look's send is drawn (BUGS #605/#606).
#[derive(Clone, Copy, PartialEq)]
enum Send { Bare, Square, Circle, Pill }

/// Own (owner request 2026-12-17, BUGS #605: "o importante é a barra de envio ser parecida com as imagens", in the
/// theme's colours; BUGS #606: "precisa de outras variações pra n ficar 100% igual"): each chat look's own message bar,
/// drawn under its clip, field and send: Mensagens a pill floating over the bar with a round send; Foco a field boxed
/// in the accent with a square send beside it; Minimal no box, an accent line under the field and a sparkle before it,
/// a pill send; Terminal the chat's own paper, a `❯` prompt in the accent and a bare send. `field_end` is where the
/// field ends. Gives the send's shape and how far the field's words start further right.
#[allow(clippy::too_many_arguments)]
fn bar_look(ui: &egui::Ui, glyphs: &mut crate::glyph::Glyphs, look: Style, rect: Rect, clip: Rect, field_end: f32, send: Rect, z: f32, t: crate::theme::Theme, ready: bool) -> (Send, f32) {
    let (top, bottom) = ((rect.bottom() - (DOCK - 5.0) * z).min(rect.top() + 5.0 * z), rect.bottom() - 5.0 * z);
    let accent = if ready { t.accent } else { t.accent.gamma_multiply(0.55) };
    match look {
        Style::Bubbles => (Send::Bare, 0.0),
        Style::Terminal => {
            ui.painter().rect_filled(rect, 0.0, t.terminal_paper);
            ui.painter().hline(rect.x_range(), rect.top() + 0.5 * z, Stroke::new(z, t.border));
            glyphs.paint(ui, "chevron-right", Pos2::new(clip.right() + 6.0 * z, rect.center().y - 7.0 * z), 14.0 * z, 2.4, t.accent);
            (Send::Bare, 14.0)
        }
        Style::Cards => {
            let pill = Rect::from_min_max(Pos2::new(rect.left() + 5.0 * z, top - 1.0 * z), Pos2::new(rect.right() - 5.0 * z, bottom + 1.0 * z));
            tools::shadow(ui.painter(), pill, pill.height() / 2.0, 2.0 * z, 6.0 * z, -1.0 * z, Color32::from_black_alpha(0x30));
            draw::rounded(ui, pill, pill.height() / 2.0, t.bg_active, Stroke::new(z, t.border_strong));
            ui.painter().circle_filled(send.center(), send.width() / 2.0 + 4.0 * z, accent);
            (Send::Circle, 0.0)
        }
        Style::Focus => {
            let r = Rect::from_min_max(Pos2::new(clip.left() - 4.0 * z, top), Pos2::new(field_end, bottom));
            draw::rounded(ui, r, 7.0 * z, t.bg, Stroke::new(1.5 * z, t.accent.gamma_multiply(0.8)));
            draw::rounded(ui, send.expand(4.0 * z), 6.0 * z, accent, Stroke::NONE);
            (Send::Square, 0.0)
        }
        Style::Compact => {
            let y = bottom - 1.0 * z;
            ui.painter().hline((clip.right() + 4.0 * z)..=field_end, y, Stroke::new(1.5 * z, t.accent.gamma_multiply(0.7)));
            glyphs.paint(ui, "sparkles", Pos2::new(clip.right() + 6.0 * z, rect.center().y - 6.5 * z), 13.0 * z, 2.0, t.accent);
            let pill = Rect::from_center_size(send.center(), Vec2::new(send.width() + 14.0 * z, send.height() + 4.0 * z));
            draw::rounded(ui, pill, pill.height() / 2.0, accent, Stroke::NONE);
            (Send::Pill, 16.0)
        }
    }
}

/// The prompt composer: a round field over the foot of the screen (or pinned under the card). Enter sends what was
/// written into the terminal (or, in the chat view, to the conversation) and leaves the field open and empty;
/// Shift+Enter makes a new line; Esc stops the agent (docked) or puts it away (pinned).
#[allow(clippy::too_many_arguments)]
fn composer(app: &mut App, ui: &mut egui::Ui, card: &Card, id: &str, name: &str, chat: bool, r: Rect, z: f32) {
    let l = labels(app);
    let pinned = app.terminals.level == Level::Pinned;
    let t = app.theme;
    // BUGS #605: docked under a chat, the bar of its look.
    let look = if chat && !pinned { Style::of(&card.node["content"]["terminal"]) } else { Style::Bubbles };
    // Pinned, it keeps its size on the screen whatever the zoom: 560 wide, 12 under the card, centred.
    let k = if pinned { 1.0 } else { z };
    let draft = app.terminals.drafts.get(id).cloned().unwrap_or_default();
    let width = if pinned { 560.0 } else { r.width() - 19.5 * z };
    // It grows with its lines as they wrap, up to 6; past them the field scrolls. Own (BUGS #461): measured at the
    // field's own width (clip, speaker, microphone, send, their gaps and the field's margins take 126.75, and the "not
    // sent" notice its own): measured wider, a line the field wrapped grew the bar only at the next Enter.
    let failed = app.terminals.failed.contains(id);
    let problem_w = if failed { draw::width(ui, l.not_sent, sans(10.0 * k, 400.0)) + 6.5 * k } else { 0.0 };
    let sizes = composer::sizes(app, ui, id, k);
    // A line holding a picture or chip is taller zoomed out (composer::inline): the lines' own heights, the first 6.
    let lines = {
        let job = composer::job(if draft.is_empty() { " " } else { &draft }, &sizes, k, t.fg, (width - 126.75 * k - problem_w).max(10.0));
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        galley.rows.iter().take(6).map(|r| r.size.y).sum::<f32>().max(20.0 * k)
    };
    let height = lines + (14.0 + 2.0) * k;
    let rect = if pinned {
        Rect::from_min_size(Pos2::new(r.center().x - 280.0, r.bottom() + 12.0), Vec2::new(560.0, height))
    } else {
        // Docked over the foot (BUGS #189); more lines grow it over the screen.
        let bottom = r.bottom() - 16.25 * z;
        Rect::from_min_max(Pos2::new(r.left(), bottom - height.max(DOCK * z)), Pos2::new(r.right(), bottom))
    };
    if pinned {
        app.terminals.pinned_rect = Some(rect.expand(4.0)); // with the suggestions' gap
    }
    if pinned {
        let radius = 19.0 * k;
        for (blur, y, spread) in [(6.0, 4.0, -1.0), (4.0, 2.0, -2.0)] {
            tools::shadow(ui.painter(), rect, radius, y * k, blur * k, spread * k, Color32::from_black_alpha(0x1a));
        }
        draw::rounded(ui, rect, radius, t.bg, Stroke::new(k, t.border));
    } else {
        bar_paper(ui, rect, z, t);
    }
    ui.interact(rect, Id::NULL.with(("composer-frame", id)), Sense::click());
    let bottom = rect.bottom() - (1.0 + 7.25) * k;
    // BUGS #605: a filled send of a chat look takes a little more room.
    let inset = if look == Style::Bubbles { 8.0 } else { 12.0 };
    let clip = Rect::from_min_size(Pos2::new(rect.left() + inset * k, bottom - 19.5 * k), Vec2::splat(19.5 * k));
    let send = Rect::from_min_size(Pos2::new(rect.right() - inset * k - 19.5 * k, bottom - 19.5 * k), Vec2::splat(19.5 * k));
    // Own (owner request 2026-11-24, BUGS #192): the microphone (dictation into this field) and the speaker (the agent's
    // replies read aloud), left of the send arrow.
    let gap = if matches!(look, Style::Focus | Style::Compact) { 14.0 } else { 6.0 };
    let mic = Rect::from_min_size(Pos2::new(send.left() - gap * k - 19.5 * k, send.top()), send.size());
    let speaker = Rect::from_min_size(Pos2::new(mic.left() - 4.0 * k - 19.5 * k, send.top()), send.size());
    let draft_ready = !draft.chars().filter(|c| composer::marked(*c).is_none()).collect::<String>().trim().is_empty()
        || app.terminals.composer.attachments.get(id).is_some_and(|a| a.iter().any(|a| a.kind != "gone"));
    let (shape, shift) = bar_look(ui, &mut app.glyphs, look, rect, clip, mic.right() + 5.0 * k, send, k, t, draft_ready);
    composer::clip(app, ui, id, clip, k, l.attach);
    voice_tools(app, ui, card, id, mic, speaker, k);
    let field = Rect::from_min_max(Pos2::new(clip.right() + (6.5 + shift) * k, rect.top() + k), Pos2::new(speaker.left() - 6.5 * k - problem_w, rect.bottom() - k));
    let text_rect = field.shrink2(Vec2::new(4.875 * k, 7.0 * k));
    let field_id = Id::NULL.with(("composer-field", id));
    app.terminals.composer_field = Some(field_id);
    composer::preview(app, ui, id, rect);
    let mut text = draft.clone();
    let focused = ui.memory(|m| m.has_focus(field_id));
    let node_id = card.node["id"].as_str().unwrap_or_default();
    let targets = composer::targets(app, card.workspace_id, id);
    if let Some(next) = composer::mentions(app, ui, field_id, &text, &targets, focused, rect, card.workspace_id, node_id) {
        text = next;
    }
    composer::take_pastes(app, ui, card.workspace_id, id, focused, rect.union(r));
    composer::place(app, ui.ctx(), field_id, id, &mut text);
    if text.is_empty() {
        let hint = if pinned { l.composer_hint.replace("{}", name) } else if chat { l.chat_hint.replace("{}", name) } else { l.quick_hint.to_owned() };
        let font = if look == Style::Terminal { mono(12.5 * k) } else { sans(13.0 * k, 400.0) };
        draw::text(ui, text_rect.left(), text_rect.top(), 20.0 * k, &hint, font, t.fg_muted, Align2::LEFT_TOP, Some(text_rect.width()));
    }
    let enter = ui.memory(|m| m.has_focus(field_id)) && ui.input_mut(sends);
    let escape = ui.memory(|m| m.has_focus(field_id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    // The pictures' widths, read here: the layouter cannot reach the app.
    let sizes = composer::sizes(app, ui, id, k);
    let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| ui.fonts_mut(|fonts| fonts.layout_job(composer::job(buffer.as_str(), &sizes, k, t.fg, width)));
    // The field keeps the keyboard on Esc (egui would give it up): it closes the @ menu, then stops the agent (BUGS #509).
    let edit = egui::TextEdit::multiline(&mut text).id(field_id).event_filter(egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true }).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).char_limit(200000)
        .return_key(egui::KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)).desired_width(text_rect.width()).desired_rows(1).layouter(&mut layouter);
    let output = ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
        egui::ScrollArea::vertical().id_salt(("composer-scroll", id)).max_height(text_rect.height()).auto_shrink([false, true]).show(ui, |ui| edit.show(ui)).inner
    }).inner;
    composer::thumbs(app, ui, id, &output.galley, output.galley_pos, output.text_clip_rect.intersect(text_rect), k);
    composer::forget(app, id, &text);
    let response = output.response.response;
    if std::mem::take(&mut app.terminals.focus_composer) {
        response.request_focus();
    }
    if text != draft {
        app.terminals.failed.remove(id);
        if text.is_empty() { app.terminals.drafts.remove(id) } else { app.terminals.drafts.insert(id.to_owned(), text.clone()) };
    }
    if failed {
        draw::text(ui, field.right() + 6.5 * k, rect.center().y - 7.0 * k, 14.0 * k, l.not_sent, sans(10.0 * k, 400.0), t.destructive, Align2::LEFT_TOP, None);
    }
    let attached = app.terminals.composer.attachments.get(id).cloned().unwrap_or_default();
    let plain: String = text.chars().filter(|c| composer::marked(*c).is_none()).collect();
    let ready = !plain.trim().is_empty() || attached.iter().any(|a| a.kind != "gone");
    if look != Style::Bubbles {
        send_glyph(&mut app.glyphs, ui, shape, send, k, t, ready);
    } else if !pinned {
        paint_glyph(&mut app.glyphs, ui, "send", send.center() - Vec2::splat(7.0 * k), 14.0 * k, 2.0, if ready { t.accent } else { t.fg_muted });
    } else if ready {
        ui.painter().circle_filled(send.center(), send.width() / 2.0, t.accent);
        paint_glyph(&mut app.glyphs, ui, "arrow-up", send.center() - Vec2::splat(7.0 * k), 14.0 * k, 2.0, Color32::WHITE);
    } else {
        ui.painter().circle_filled(send.center(), send.width() / 2.0, ink(t.fg, 0.1 * 0.5));
        paint_glyph(&mut app.glyphs, ui, "arrow-up", send.center() - Vec2::splat(7.0 * k), 14.0 * k, 2.0, ink(t.fg_muted, 0.5));
    }
    let pressed = ui.interact(send, Id::NULL.with(("composer-send", id)), Sense::click()).on_hover_text(l.send).clicked();
    if (enter || pressed) && ready {
        // Own (owner report 2026-11-29, BUGS #391): the chat sent only the text, the pasted pictures stayed in the field; with any
        // attachment it sends the serialized prompt (each picture named by its path where it sat).
        let sent = if chat && attached.iter().all(|a| a.kind == "gone") {
            app.store.call("chat.send", vec![json!(card.workspace_id), json!(id), json!(plain)]).map(|_| ())
        } else if chat {
            let segments = composer::segments(text.trim_end(), &[targets.iter().map(|t| (t.name.clone(), t.kind)).collect(), composer::requests(app).to_vec()].concat(), &attached);
            app.store.call("prompter.serialize", vec![json!(card.workspace_id), json!(segments)])
                .and_then(|made| app.store.call("chat.send", vec![json!(card.workspace_id), json!(id), made["prompt"].clone()]).map(|_| ()))
        } else {
            // Own (owner report 2026-11-25, BUGS #295): a Maestro's prompt says so (`<orkestri-maestro />`): its agent opened
            // terminals through computer use instead of `orkestri recruit`, never told it could.
            let mut segments = composer::segments(text.trim_end(), &[targets.iter().map(|t| (t.name.clone(), t.kind)).collect(), composer::requests(app).to_vec()].concat(), &attached);
            // Own (owner report 2026-12-02, BUGS #474): not after a slash command: "/clear<orkestri-maestro />" reached
            // Claude Code as text, the command never ran.
            if card.node["content"]["terminal"]["isManager"] == true && !text.trim_start().starts_with('/') {
                segments.push(json!({ "kind": "maestro" }));
            }
            app.store.call("prompter.serialize", vec![json!(card.workspace_id), json!(segments)])
                // The prompt already names a picture by its path: it is typed as text, as main.cjs delivers every prompt
                // (the delivery refuses any other segment).
                .and_then(|made| app.store.call("prompter.deliver", vec![json!(id), made["prompt"].clone(), json!([{ "kind": "text", "text": made["prompt"] }])]).map(|_| ()))
        };
        match sent {
            Ok(()) => {
                app.terminals.drafts.remove(id);
                let pictures = text.chars().filter_map(composer::marked).filter_map(|i| attached.get(i).filter(|a| a.kind == "image").map(|a| a.value.clone()));
                app.terminals.composer.sent.entry(id.to_owned()).or_default().extend(pictures);
                app.terminals.composer.attachments.remove(id);
            }
            Err(_) if chat => app.terminals.refused = true,
            Err(_) => {
                app.terminals.failed.insert(id.to_owned());
            }
        }
    }
    // Own (owner report 2026-12-07, BUGS #509): docked, the bar stands in for the agent's own input box: Esc stops it,
    // as there (it put the bar away, and nothing brought it back while the card stayed selected). Pinned, it closes.
    if escape && pinned {
        app.terminals.away = true;
    } else if escape && let Some(m) = &app.terminals.manager {
        let _ = m.write(id, "\u{1b}");
    }
    if app.terminals.refused {
        refused(app, ui);
    }
}

/// The window that says a message of the chat could not be sent (Dialog role alertdialog of shell/Dialog.jsx).
fn refused(app: &mut App, ui: &egui::Ui) {
    let t = app.theme;
    let l = labels(app);
    let screen = ui.ctx().content_rect();
    egui::Area::new(Id::NULL.with("terminal-chat-refused")).order(Order::Foreground).fixed_pos(screen.min).show(ui.ctx(), |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(0x8c));
        let backdrop = ui.interact(screen, Id::NULL.with("terminal-chat-refused-backdrop"), Sense::click());
        // .ork-dialog: 16 of padding, 320 to 480 wide, the title 14/600, the text in the muted ink, OK at the right.
        let width = 360.0f32.clamp(320.0, 480.0);
        let body = wrapped(ui, l.not_sent_body, sans(13.0, 400.0), t.fg_muted, 18.2, width - 32.0);
        let height = 16.0 + 18.2 + 10.0 + body.size().y + 12.0 + 4.0 + 26.1 + 16.0;
        let rect = Rect::from_center_size(screen.center(), Vec2::new(width, height));
        draw::rounded(ui, rect, 10.0, t.bg, Stroke::new(1.0, t.border_strong));
        draw::text(ui, rect.left() + 16.0, rect.top() + 16.0, 18.2, l.not_sent_title, sans(14.0, 600.0), t.fg, Align2::LEFT_TOP, None);
        paint_wrapped(ui, body, rect.left() + 16.0, rect.top() + 44.2, 18.2, 13.0, false, t.fg_muted);
        let w = draw::width(ui, l.ok, sans(11.5, 500.0)) + 20.0;
        let ok = Rect::from_min_size(Pos2::new(rect.right() - 16.0 - w, rect.bottom() - 16.0 - 26.1), Vec2::new(w, 26.1));
        draw::fill(ui, ok, 8.0, t.accent);
        draw::text(ui, ok.center().x, ok.top() + 5.0, 16.1, l.ok, sans(11.5, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
        let pressed = ui.interact(ok, Id::NULL.with("terminal-chat-refused-ok"), Sense::click()).clicked();
        if pressed || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)) || (backdrop.clicked() && !rect.contains(backdrop.interact_pointer_pos().unwrap_or(rect.center()))) {
            app.terminals.refused = false;
        }
    });
}

/// What runs inside one terminal, under its card (Processes): how many and how much memory, then each one with its
/// number and memory, read again every 3 s while open. A press anywhere else closes it.
fn processes(app: &mut App, ui: &egui::Ui, id: &str) {
    let t = app.theme;
    let l = labels(app);
    let now = ui.input(|i| i.time);
    let Some(open) = app.terminals.processes.as_mut() else { return };
    if now - open.read_at >= 3.0 {
        open.read_at = now;
        let none = json!({ "available": false, "count": 0, "totalMB": 0, "processes": [] });
        let read = app.store.call("terminal.processList", vec![json!(id)]).ok().filter(|v| !v.is_null()).unwrap_or(none);
        if let Some(open) = app.terminals.processes.as_mut() {
            open.list = Some(read);
        }
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
    let open = app.terminals.processes.as_ref().unwrap();
    let list = open.list.clone().unwrap_or(Value::Null);
    let items = list["processes"].as_array().cloned().unwrap_or_default();
    let unavailable = list["available"] == false;
    let note = wrapped(ui, l.no_processes, sans(11.0, 400.0), t.fg_muted, 15.4, 260.0 - 2.0 - 22.75 - 19.5);
    let height = 2.0 + 22.75 + 29.8 + if unavailable { note.size().y + 13.0 + 1.0 } else { 0.0 } + if items.is_empty() { 0.0 } else { 1.0 + items.len() as f32 * (15.4 + 1.625 + 14.0 + 9.75) };
    let rect = Rect::from_min_size(Pos2::new(open.anchor.x - 260.0, open.anchor.y + 4.0), Vec2::new(260.0, height));
    let mut close = false;
    let mut stop = None;
    egui::Area::new(Id::NULL.with("terminal-processes")).order(Order::Foreground).fixed_pos(rect.min).show(ui.ctx(), |ui| {
        for (blur, y, spread) in [(6.0, 4.0, -1.0), (4.0, 2.0, -2.0)] {
            tools::shadow(ui.painter(), rect, 6.125, y, blur, spread, Color32::from_black_alpha(0x1a));
        }
        draw::rounded(ui, rect, 6.125, t.bg, Stroke::new(1.0, t.border));
        let inner = rect.shrink(1.0 + 11.375);
        draw::text(ui, inner.left() + 9.75, inner.top() + 6.5, 16.8, l.processes, sans(12.0, 600.0), t.fg, Align2::LEFT_TOP, None);
        let count = format!("{} · {} MB", list["count"].as_i64().unwrap_or(0), list["totalMB"].as_f64().map_or("0".into(), |v| format!("{v}")));
        if !list.is_null() {
            draw::text(ui, inner.right() - 9.75, inner.top() + 6.5 + 1.4, 14.0, &count, mono(10.0), t.fg_muted, Align2::RIGHT_TOP, None);
        }
        let mut y = inner.top() + 29.8;
        if unavailable {
            ui.painter().hline(inner.x_range(), y + 0.5, Stroke::new(1.0, t.border));
            paint_wrapped(ui, note, inner.left() + 9.75, y + 1.0 + 6.5, 15.4, 11.0, false, t.fg_muted);
        } else if !items.is_empty() {
            ui.painter().hline(inner.x_range(), y + 0.5, Stroke::new(1.0, t.border));
            y += 1.0;
            for item in &items {
                let row_h = 15.4 + 1.625 + 14.0 + 9.75;
                let pid = item["pid"].as_i64().unwrap_or(0);
                let name = item["name"].as_str().unwrap_or_default();
                draw::text(ui, inner.left() + 12.0, y + 4.875, 15.4, name, sans(11.0, 500.0), t.fg, Align2::LEFT_TOP, Some(inner.width() - 12.0 - 9.75 - 16.25 - 6.5));
                let small = format!("PID {pid}");
                let w = draw::text(ui, inner.left() + 12.0, y + 4.875 + 15.4 + 1.625, 14.0, &small, mono(10.0), t.fg_muted, Align2::LEFT_TOP, None);
                draw::text(ui, inner.left() + 12.0 + w + 4.875, y + 4.875 + 15.4 + 1.625, 14.0, &format!("{} MB", item["memoryMB"].as_f64().unwrap_or(0.0)), mono(10.0), t.fg_muted, Align2::LEFT_TOP, None);
                let x = Rect::from_center_size(Pos2::new(inner.right() - 9.75 - 8.125, y + row_h / 2.0), Vec2::splat(16.25));
                paint_glyph(&mut app.glyphs, ui, "x", x.center() - Vec2::splat(9.75 / 2.0), 9.75, 2.0, t.fg_muted);
                let label = if app.texts.english { format!("Stop {name} (PID {pid})") } else { format!("Parar {name} (PID {pid})") };
                if ui.interact(x, Id::NULL.with(("process-stop", pid)), Sense::click()).on_hover_text(label).clicked() {
                    stop = Some((pid, item["startTime"].clone()));
                }
                y += row_h;
            }
        }
        close = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !open.control.contains(p)));
    });
    // The x of a row stops that one process, named by its number and its start time; the list is read again at once.
    if let Some((pid, start)) = stop {
        let _ = app.store.call("terminal.processStop", vec![json!(id), json!(pid), start]);
        if let Some(open) = app.terminals.processes.as_mut() {
            open.read_at = f64::NEG_INFINITY;
        }
    }
    if close {
        app.terminals.processes = None;
    }
}

// ---- the tool bar, the menu's commands, the desktop's events ----

/// TerminalToolbar in the canvas's slot.
pub fn toolbar(app: &mut App, ui: &mut egui::Ui, card: &Card, slot: &mut crate::cards::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| toolbar_of(app, ui, card.workspace_id, card.node, &links, connecting, bar, true));
    slot.links = links;
    app.terminals.pinned_rect = None;
    if let Some((_, id, title, chat, r, z)) = app.terminals.pinned.take_if(|p| card.node["id"] == p.0.as_str()) {
        composer(app, ui, card, &id, &title, chat, r, z);
    }
}

/// The composer's field has the keyboard (the canvas leaves it its Escape, as the page's field stops it).
pub fn composer_has_keyboard(app: &App, ctx: &egui::Context) -> bool {
    app.terminals.composer_field.is_some_and(|f| ctx.memory(|m| m.has_focus(f)))
}

/// The pinned composer drawn with the tool bar this frame, if any.
pub fn pinned_composer(app: &App) -> Option<Rect> {
    app.terminals.pinned_rect
}

/// The tools of a selected terminal, in the order of the reference. The chat tool shows the chat view in the place of
/// the screen and, while it is shown, is the pressed tool that brings the screen back. `tail`: the delete tool last (a
/// band puts its own two there).
#[allow(clippy::too_many_arguments)]
pub fn toolbar_of(app: &mut App, ui: &mut egui::Ui, workspace_id: &str, node: &Value, links: &[Link], connecting: bool, bar: &mut Bar, tail: bool) -> Option<Ask> {
    let l = labels(app);
    let terminal = &node["content"]["terminal"];
    let id = terminal["id"].as_str().unwrap_or_default().to_owned();
    let node_id = node["id"].as_str().unwrap_or_default().to_owned();
    let chat = terminal["prefersChatMode"] == true;
    let level = app.terminals.level;
    let composer_label = match level { Level::Off => l.composer, Level::Inside => l.composer_pin, Level::Pinned => l.composer_hide };
    if bar.tool(app, ui, "square-pen", l.edit, false, false).is_some_and(|r| r.clicked()) {
        command(app, workspace_id, node, "edit");
    }
    bar.separator(app, ui);
    if bar.tool(app, ui, if chat { "square-terminal" } else { "messages-square" }, if chat { l.show_terminal } else { l.chat }, chat, false).is_some_and(|r| r.clicked()) {
        command(app, workspace_id, node, "chat");
    }
    // Own (BUGS #566): the agent's panel, once it made one: shown by default, put away and back here.
    if panel_of(app, workspace_id, terminal).is_object() {
        let shown = terminal["modHidden"] != true;
        if bar.tool(app, ui, "layout-grid", if shown { l.show_terminal } else { l.panel }, shown, false).is_some_and(|r| r.clicked()) {
            patch(app, workspace_id, &node_id, json!({ "modHidden": shown }));
        }
    }
    // The press that shows the composer, or moves it, gives it the keyboard.
    if bar.tool(app, ui, "panel-bottom", composer_label, level != Level::Off, false).is_some_and(|r| r.clicked()) {
        app.terminals.focus_composer = true;
        app.terminals.level = match level { Level::Off => Level::Inside, Level::Inside => Level::Pinned, Level::Pinned => Level::Off };
        app.terminals.away = false;
    }
    bar.separator(app, ui);
    let mut ask = bar.link_tools(app, ui, &node_id, links, connecting);
    bar.separator(app, ui);
    // The desktop ends what runs and starts the card again, loaded or not: a plain new start, as observed.
    if bar.tool(app, ui, "rotate-cw", l.restart, false, false).is_some_and(|r| r.clicked()) {
        let _ = app.store.change("terminal.reload", workspace_id, vec![json!(id)]);
    }
    if tail {
        bar.separator(app, ui);
        if bar.trash(app, ui, l.remove).is_some_and(|r| r.clicked()) {
            ask = Some(Ask::Delete);
        }
    }
    ask
}

/// `create` of the JS entry: the size and the fields of a stored terminal card, as the current data has them. The
/// terminal's id is the card's (newNode gives both one id): `fields.id` when the canvas passes it, else a new one.
pub fn create(app: &App, fields: &Value) -> ((f64, f64), Value) {
    let preferences = &app.store.state.preferences;
    // Own (BUGS #653): a responsibility that shows a panel (a mod) has a size of its own, when one was chosen.
    let role = app.terminals.pending_role.as_ref().filter(|(name, _)| fields["name"] == name.as_str()).map_or(Value::Null, |(_, r)| json!(r));
    let size = ork_core::host::management::mod_size(preferences, &role).unwrap_or_else(|| preferences["defaultTerminalSize"].clone());
    let id = fields["id"].as_str().map(str::to_owned).unwrap_or_else(ork_core::random_uuid);
    let workspace = app.active_id().map(|w| workspace_of(app, w)).unwrap_or(Value::Null);
    let folder = fields["workingDirectory"].as_str().filter(|f| !f.is_empty()).or(workspace["workingDirectory"].as_str().filter(|f| !f.is_empty()));
    let or_null = |v: &Value| if v.is_null() { Value::Null } else { v.clone() };
    ((size["width"].as_f64().unwrap_or(800.0), size["height"].as_f64().unwrap_or(500.0)), json!({
        "id": id, "name": fields["name"], "agentType": fields["agentType"], "command": fields["command"], "shellPath": null, "workingDirectory": folder,
        "fontSize": fields["fontSize"].as_f64().or(preferences["defaultTerminalFontSize"].as_f64()).unwrap_or(13.0), "status": "idle", "exitCode": null,
        "isUnloaded": false, "scrollbackFile": format!("{id}.scrollback"), "scrollbackLineCount": 0, "color": fields["color"].as_str().or_else(|| agent_color(fields)).unwrap_or("#007AFF"),
        "isManager": fields["isManager"] != false, "assignedRoleId": null, "monitorWithOmbro": fields["monitorWithOmbro"] != false,
        "icon": or_null(&fields["icon"]), "fontFamily": or_null(&fields["fontFamily"]), "themeId": or_null(&fields["themeId"]),
        // Own (BUGS #138): where it runs, as its box chose (its workspace's unless it says otherwise).
        "inheritsWorkspaceEnvironment": fields["inheritsWorkspaceEnvironment"] != false, "wslConfig": or_null(&fields["wslConfig"]),
    }))
}

/// `Form` of the JS entry: the dialog that creates a terminal, drawn each frame while it is open. None while it stays
/// open, Some(None) when it was closed, Some(Some(fields)) to make the card (the responsibility chosen in it is
/// assigned once that card exists).
pub fn form(app: &mut App, ui: &mut egui::Ui) -> Option<Option<Value>> {
    if app.terminals.dialog.as_ref().is_none_or(|d| d.node_id().is_some()) && !app.terminals.form_open {
        let workspace = app.active_id().map(|w| workspace_of(app, w)).unwrap_or(Value::Null);
        app.terminals.dialog = Some(TerminalDialog::create(app, &workspace));
    }
    app.terminals.form_open = true;
    dialog::show(app, ui);
    let answer = match app.terminals.dialog.as_mut() {
        Some(d) if d.node_id().is_none() => d.made.take().map(Some),
        _ => Some(None),
    };
    if answer.is_some() {
        app.terminals.form_open = false;
        if app.terminals.dialog.as_ref().is_some_and(|d| d.node_id().is_none()) {
            app.terminals.dialog = None;
        }
    }
    answer
}

/// The window events of TerminalCard.jsx for the terminal of `node`: rename, edit, copy, paste, select-all, chat.
pub fn command(app: &mut App, workspace_id: &str, node: &Value, what: &str) {
    let terminal = &node["content"]["terminal"];
    let id = terminal["id"].as_str().unwrap_or_default().to_owned();
    let node_id = node["id"].as_str().unwrap_or_default().to_owned();
    let manager = app.terminals.manager.clone();
    match what {
        "rename" => app.terminals.renaming = Some((node_id, terminal["name"].as_str().unwrap_or_default().to_owned(), true)),
        "edit" => {
            let workspace = workspace_of(app, workspace_id);
            app.terminals.dialog = Some(TerminalDialog::edit(app, &workspace, node));
        }
        "chat" => {
            let chat = terminal["prefersChatMode"] != true;
            patch(app, workspace_id, &node_id, json!({ "prefersChatMode": chat }));
            // Own (BUGS #169): the chat view opens with its composer, ready to type in.
            if chat {
                app.terminals.focus_composer = true;
                app.terminals.away = false;
            }
        }
        "copy" | "select-all" | "paste" => {
            let Some(manager) = manager else { return };
            let copy_on_select = app.store.state.preferences["copyOnSelect"] == true;
            let view = app.terminals.views.entry(id.clone()).or_default();
            match what {
                // The selection goes to the clipboard at the next paint (egui's output of that frame).
                "copy" => app.terminals.copy = view.selection_text(&id, &manager),
                "select-all" => {
                    if let Some(text) = view.select_all(&id, &manager, copy_on_select) {
                        app.terminals.copy = Some(text);
                    }
                }
                // The page is granted no clipboard read of its own: the text to paste is asked of the desktop.
                // Own (BUGS #640): copied files and a picture too, not the text alone.
                _ => {
                    let files = crate::desktop_host::os::clipboard_files();
                    if !files.is_empty() { return paste_files(app, &id, &manager, files); }
                    if app.store.call("clipboard.readText", vec![]).ok().and_then(|t| t.as_str().map(str::is_empty)).unwrap_or(true) { app.terminals.paste_picture = Some(id.clone()); return; }
                    if let Ok(text) = app.store.call("clipboard.readText", vec![]) {
                        app.terminals.views.entry(id.clone()).or_default().paste(&id, &manager, text.as_str().unwrap_or_default());
                    }
                }
            }
        }
        _ => {}
    }
}

/// The paths of `files` pasted in terminal `id`, those they get there when it runs on another computer.
fn paste_files(app: &mut App, id: &str, manager: &ork_pty::Manager, files: Vec<String>) {
    if crate::coop::of(id).is_some() { return crate::coop::paste_files(id, manager, files); }
    let quoted: Vec<String> = files.iter().map(|f| crate::terminal_view::quoted(f)).collect();
    app.terminals.views.entry(id.to_owned()).or_default().paste(id, manager, &quoted.join(" "));
}

/// The desktop's events the pool and the activity follow.
pub fn on_event(app: &mut App, name: &str, payload: &Value) {
    let terminals = &mut app.terminals;
    let id = payload["terminalId"].as_str().unwrap_or_default().to_owned();
    match name {
        "terminal.onExit" => {
            let status = terminals.status.entry(id).or_default();
            status.running = false;
            status.exit_code = payload["exitCode"].as_i64();
        }
        // A stop the desktop made itself (unloading or reloading a terminal): what it left behind.
        "terminal.onStopped" if !id.is_empty() => {
            let status = terminals.status.entry(id).or_default();
            status.running = false;
            status.stop = Some(stop_outcome(payload));
        }
        "terminal.onSessionState" => {
            let status = terminals.status.entry(id).or_default();
            status.running = payload["running"] == true;
            status.state = payload["state"].as_str().unwrap_or("none").to_owned();
            status.reason = payload["reason"].as_str().map(str::to_owned);
            if status.running {
                status.exit_code = None;
                status.stop = None;
            }
        }
        "core.asksInFlight" => terminals.asks = payload["asks"].as_object().cloned().unwrap_or_default(),
        "core.transferActive" => terminals.transfer(payload, &app.store.state.workspaces, Instant::now()),
        "chat.onChanged" => {
            if let Some(c) = terminals.chats.get_mut(&id) {
                c.stale = true;
            }
        }
        _ => {}
    }
}

// ---- the test scene ----

/// ORK_TERMINAL_SCENE=1: until the desktop's terminal service exists, the app gets its own pseudo-terminals here and
/// each terminal card of the active workspace that is not unloaded gets its shell (its `shellPath`, else powershell
/// -NoProfile) at the size of its card. ORK_TERMINAL_FORM=1 also opens the dialog that creates a terminal and prints
/// what it makes. Nothing happens without the variables.
pub fn scene(app: &mut App, ui: &mut egui::Ui) {
    if std::env::var_os("ORK_TERMINAL_SCENE").is_none() {
        return;
    }
    if app.terminals.manager.is_none() {
        let ctx = ui.ctx().clone();
        app.terminals.manager = Some(Manager::new(ork_pty::ManagerOptions { on_data: Box::new(move |_, _| ctx.request_repaint()), ..Default::default() }));
    }
    let manager = app.terminals.manager.clone().unwrap();
    let workspace = app.active_id().map(str::to_owned).map(|id| workspace_of(app, &id)).unwrap_or(Value::Null);
    for node in nodes(&workspace).filter(|n| n["content"]["kind"] == "terminal") {
        let terminal = &node["content"]["terminal"];
        let id = terminal["id"].as_str().unwrap_or_default().to_owned();
        if terminal["isUnloaded"] == true || manager.is_running(&id) || !app.terminals.started.insert(id.clone()) {
            continue;
        }
        let shell = terminal["shellPath"].as_str().filter(|s| !s.is_empty()).unwrap_or("powershell");
        let args = if shell.contains("powershell") { vec!["-NoProfile".to_owned()] } else { vec![] };
        let cwd = terminal["workingDirectory"].as_str().filter(|c| std::path::Path::new(c).is_dir()).map(str::to_owned)
            .unwrap_or_else(|| std::env::temp_dir().to_string_lossy().into_owned());
        let size = |k: &str| node["frame"][k].as_f64().unwrap_or(0.0) as f32;
        let cell = terminal_view::cell_size(ui, terminal["fontSize"].as_f64().unwrap_or(13.0) as f32);
        let (cols, rows) = terminal_view::fit(Vec2::new(size("width"), size("height") - 28.0 - 16.25), cell, Vec2::ZERO);
        let _ = manager.start(&id, ork_pty::StartSpec { command: shell.into(), args, cwd, cols: cols as i64, rows: rows as i64, ..Default::default() });
    }
    // The dialog that creates a terminal, as the canvas opens it from its tool bar.
    if std::env::var_os("ORK_TERMINAL_FORM").is_some() && !app.terminals.form_done
        && let Some(made) = form(app, ui) {
            app.terminals.form_done = true;
            if let Some(fields) = made {
                eprintln!("terminal form made: {}", create(app, &fields).1);
            }
        }
}

/// A responsibility chosen in the dialog that created a terminal, assigned once its card is in the workspace.
fn assign_pending(app: &mut App, workspace: &Value) {
    let Some((name, role)) = app.terminals.pending_role.clone() else { return };
    let Some(made) = nodes(workspace).find(|n| n["content"]["kind"] == "terminal" && n["content"]["terminal"]["name"] == name.as_str()) else { return };
    let id = made["content"]["terminal"]["id"].clone();
    app.terminals.pending_role = None;
    let _ = give_role(app, workspace, id, json!(role), workspace["generation"].clone());
}

/// Responsibility `role` (null: none) given to terminal `id`. Own (BUGS #673): on another computer, one that only this
/// one has goes there first.
fn give_role(app: &mut App, workspace: &Value, id: Value, role: Value, generation: Value) -> Result<Value, String> {
    if crate::coop::roles::give(id.as_str().unwrap_or_default(), &role, &app.store.state.preferences["rolePresets"], workspace, app.texts.english) { return Ok(Value::Null); }
    app.store.call("agent.assignRole", vec![id, role, generation])
}

/// The composer's message goes on a plain Enter only. consume_key alone took Shift+Enter too (egui ignores an extra Shift).
fn sends(i: &mut egui::InputState) -> bool {
    let plain = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none()));
    plain && i.consume_key(Modifiers::NONE, Key::Enter)
}

#[cfg(test)]
mod tests {
    // BUGS #520: the easy mode's chip names a Claude model as people say it.
    #[test]
    fn a_claude_model_is_named_as_people_say_it() {
        assert_eq!(super::model_name("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(super::model_name("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(super::model_name("claude-sonnet"), "Sonnet");
        assert_eq!(super::model_name("gpt-6.2-sol"), "gpt-6.2-sol");
    }

    #[test]
    fn question_tabs_read_claude_codes_row() {
        let tabs = super::question_tabs("  ← ☐ Sala secreta  ☒ Duplicado  ☐ Rigel  ✓ Submit →").unwrap();
        assert_eq!(tabs, vec![("Sala secreta".into(), false), ("Duplicado".into(), true), ("Rigel".into(), false), (String::new(), true)]);
        assert_eq!(super::question_tabs("← back"), None);
    }

    use super::*;

    // Owner report 2026-11-24: the person's bubble in the main theme read pink on pink; its words are white on a deep
    // accent, black on a light one.
    #[test]
    fn the_persons_words_read_on_the_accent() {
        assert_eq!(ink_on(crate::theme::ORKESTRI.accent), Color32::WHITE);
        assert_eq!(ink_on(Color32::from_rgb(0xff, 0xd6, 0x0a)), Color32::from_rgb(0x1c, 0x1c, 0x1e));
    }

    // BUGS #179 (owner, 2026-11-24): Shift+Enter in the composer sent the message instead of starting a new line.
    #[test]
    fn only_a_plain_enter_sends_the_composers_message() {
        let ctx = egui::Context::default();
        let press = |modifiers: Modifiers| -> bool {
            let mut sent = false;
            let events = vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers }];
            ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| sent = ui.input_mut(sends)).textures_delta.clear();
            sent
        };
        assert!(press(Modifiers::NONE), "Enter sends");
        assert!(!press(Modifiers::SHIFT), "Shift+Enter is a new line");
    }

    // BUGS #113 (owner, 2026-11-20): every send over a link lights it, an instant one for LIT, a pending request until it
    // settles and LIT after (its reply); a pulse never ends a pending request; a send named by its two ends lights the
    // links between them (directly, through a group, a region by its link's id), and nothing else.
    #[test]
    fn a_link_lights_for_a_moment_after_each_send_and_while_a_request_is_pending() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let ws = json!({ "id": "w", "nodes": [{ "id": "A", "content": { "kind": "terminal", "terminal": { "id": "tA" } } }, { "id": "B", "groupId": "G" }, { "id": "N" }, { "id": "X" }],
            "connections": [{ "id": "c1", "terminalIdA": "A", "terminalIdB": "X" }], "noteConnections": [{ "id": "n1", "terminalId": "A", "noteNodeId": "N" }],
            "terminalLinks": [{ "id": "g1", "terminalId": "A", "targetId": "G" }, { "id": "r1", "terminalId": "A", "region": { "x": 0, "y": 0, "width": 9, "height": 9 } }] });
        let mut t = Terminals::default();
        t.transfer(&json!({ "connectionId": "c1", "active": true, "pulse": true }), &[], at(0));
        assert!(t.in_use("c1", at(1400)) && !t.in_use("c1", at(1600)), "an instant send shows for LIT");
        assert_eq!(t.next_out(at(1000)), Some(std::time::Duration::from_millis(500)));
        t.transfer(&json!({ "connectionId": "c1", "active": true }), &[], at(2000));
        t.transfer(&json!({ "connectionId": "c1", "active": true, "pulse": true }), &[], at(2100));
        assert!(t.in_use("c1", at(60_000)), "pending until it settles");
        t.transfer(&json!({ "connectionId": "c1", "active": false }), &[], at(70_000));
        assert!(t.in_use("c1", at(71_000)) && !t.in_use("c1", at(71_600)), "its reply shows for LIT");
        assert_eq!(t.next_out(at(72_000)), None);
        t.transfer(&json!({ "workspaceId": "w", "from": "tA", "to": "N", "pulse": true }), std::slice::from_ref(&ws), at(80_000));
        assert!(t.in_use("n1", at(80_000)) && !t.in_use("c1", at(80_000)) && !t.in_use("g1", at(80_000)));
        assert_eq!(links_between(&ws, "B", "tA"), ["g1"], "a card of a group linked to the terminal");
        assert_eq!(links_between(&ws, "A", "r1"), ["r1"], "a region by its link");
        assert!(links_between(&ws, "N", "X").is_empty());
        t.transfer(&json!({ "workspaceId": "other", "from": "A", "to": "X" }), std::slice::from_ref(&ws), at(80_000));
        assert!(!t.in_use("c1", at(80_000)));
    }

    // BUGS #141 (owner, 2026-11-22): what is sent runs from the end that sent it, for as long as the animation takes; the
    // reply is a trip of its own from the other end. An end is told by card id or terminal id, a group's card by the group.
    #[test]
    fn a_message_leaves_the_end_that_sent_it_and_the_reply_comes_back() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
        let ws = json!({ "id": "w", "nodes": [{ "id": "A", "content": { "kind": "terminal", "terminal": { "id": "tA" } } }, { "id": "B", "groupId": "G" }, { "id": "X", "content": { "terminal": { "id": "tX" } } }],
            "connections": [{ "id": "c2", "terminalIdA": "A", "terminalIdB": "X" }] });
        let mut t = Terminals::default();
        t.transfer(&json!({ "connectionId": "c1", "active": true, "from": "tA", "to": "tX" }), &[], at(0));
        let [(link, from, done)] = &t.flying(at(350), 700.0)[..] else { panic!("one trip") };
        assert_eq!((link.as_str(), from.as_str()), ("c1", "tA"));
        assert!((done - 0.5).abs() < 0.01);
        assert!(t.flying(at(700), 700.0).is_empty(), "over when the time is up");
        t.transfer(&json!({ "connectionId": "c1", "active": false, "from": "tX", "to": "tA", "reply": true }), &[], at(800));
        assert_eq!(t.flying(at(900), 700.0).iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), ["tX"]);
        // The end a trip starts at: the card of that terminal, or of that name, or one in the group.
        assert!(leaves_from(&ws, "A", "tA") && leaves_from(&ws, "A", "TA") && leaves_from(&ws, "A", "A"));
        assert!(!leaves_from(&ws, "A", "tX") && !leaves_from(&ws, "A", "nobody"));
        assert!(leaves_from(&ws, "G", "B") && !leaves_from(&ws, "G", "tA"));
        // Something that leaves a terminal for a card it is linked to (a note, a portal) runs from the terminal.
        t.transfer(&json!({ "workspaceId": "w", "from": "tA", "to": "X", "pulse": true }), std::slice::from_ref(&ws), at(1000));
        assert!(t.flying(at(1100), 700.0).iter().any(|f| (f.0.as_str(), f.1.as_str()) == ("c2", "tA")));
    }

    #[test]
    fn a_screen_without_its_own_theme_takes_the_default_terminal_theme() {
        assert_eq!(screen_theme("dark", &json!("light")), "dark");
        assert_eq!(screen_theme("system", &json!("dark")), "dark");
        assert_eq!(screen_theme("custom", &json!("light")), "light");
        assert_eq!(screen_theme("system", &Value::Null), "system");
    }

    #[test]
    fn the_folder_shows_its_last_two_parts() {
        assert_eq!(folder_tail(r"C:\Users\mathe\source\orkestri-rust\profiles\orkestri-next-smoke-1795015749374\home"), "…\\orkestri-next-smoke-1795015749374\\home");
        assert_eq!(folder_tail("C:/a"), "C:\\a");
        assert_eq!(folder_tail(""), "");
    }

    #[test]
    fn a_name_already_taken_gets_a_number() {
        let taken = vec!["Codex".to_owned(), "Codex (2)".to_owned()];
        assert_eq!(free_name("Codex", &taken), "Codex (3)");
        assert_eq!(free_name("Shell", &taken), "Shell");
    }

    // Owner request 2026-12-08 (BUGS #516): a pill per agent the person has, once each, a shell's preset none.
    #[test]
    fn a_shell_offers_each_agent_once() {
        let presets = json!([
            { "name": "Claude Code", "command": "claude --dangerously-skip-permissions" },
            { "name": "Claude 2", "command": "claude" },
            { "name": "Codex", "command": "codex --yolo" },
            { "name": "Shell", "command": "" },
            { "name": "Off", "command": "gemini", "isActive": false },
        ]);
        let pills: Vec<(Option<&str>, String)> = agent_pills(&presets).into_iter().map(|(logo, name, _)| (logo, name)).collect();
        assert_eq!(pills, [(Some("agent-claude"), "Claude".to_owned()), (Some("agent-codex"), "Codex".to_owned())]);
    }

    #[test]
    fn the_icon_of_a_terminal() {
        let preferences = json!({ "agentPresets": [{ "name": "Codex", "command": "", "icon": "brain" }, { "name": "Shell", "icon": "terminal" }] });
        assert_eq!(glyph_of(&json!({ "name": "Codex" }), &preferences), "brain");
        assert_eq!(glyph_of(&json!({ "name": "Shell" }), &preferences), "terminal-window");
        assert_eq!(glyph_of(&json!({ "name": "X", "icon": "rectangle" }), &preferences), "square");
        // BUGS #342: an agent shows its own logo, before any preset icon.
        assert_eq!(glyph_of(&json!({ "name": "X", "agentType": "codex" }), &preferences), "agent-codex");
        assert_eq!(glyph_of(&json!({ "name": "Codex", "command": "claude --x" }), &preferences), "agent-claude");
        assert_eq!(glyph_of(&json!({ "name": "X", "command": "agy" }), &preferences), "agent-antigravity");
        // BUGS #472: an icon picked for it wins over the logo; the one a new terminal starts with does not.
        assert_eq!(glyph_of(&json!({ "name": "X", "command": "claude", "icon": "rectangle" }), &preferences), "square");
        assert_eq!(glyph_of(&json!({ "name": "X", "command": "claude", "icon": "terminal" }), &preferences), "agent-claude");
        assert_eq!(glyph_of(&json!({ "name": "X", "agentType": "codex", "icon": "brain" }), &preferences), "agent-codex");
        // BUGS #365: each agent's own starting colour; a shell has none.
        assert_eq!([json!({ "agentType": "claudeCode" }), json!({ "command": "codex --x" }), json!({ "command": "agy" }), json!({ "command": "" })].map(|t| agent_color(&t)),
            [Some("#FF9500"), Some("#FFFFFF"), Some("#007AFF"), None]);
        assert_eq!(glyph_of(&json!({ "name": "X", "icon": "nonsense" }), &json!({})), "terminal-window");
        assert_eq!(tint(&json!({ "color": "#FF3B30" })), Some(Color32::from_rgb(0xff, 0x3b, 0x30)));
        assert_eq!(tint(&json!({ "color": "blue" })), None);
    }

    #[test]
    fn what_a_stop_left_behind() {
        assert_eq!(stop_outcome(&Value::Null), "ended");
        assert_eq!(stop_outcome(&json!({ "closed": true, "left": [], "shellLeft": true, "unconfirmed": null })), "ended");
        assert_eq!(stop_outcome(&json!({ "closed": true, "left": [{ "pid": 4 }] })), "unconfirmed");
        assert_eq!(stop_outcome(&json!({ "closed": true, "shellLeft": false })), "unconfirmed");
        assert_eq!(stop_outcome(&json!({ "closed": true, "unconfirmed": "no-helper" })), "unconfirmed");
    }

    #[test]
    fn a_message_is_cut_into_text_and_code() {
        assert_eq!(parts_of("plain"), vec![("plain".into(), false)]);
        assert_eq!(parts_of("before\n```js\nlet a = 1;\n```\nafter"), vec![("before".into(), false), ("let a = 1;".into(), true), ("after".into(), false)]);
        assert_eq!(parts_of("```\nopen"), vec![("open".into(), true)]);
        assert_eq!(parts_of("  "), vec![]);
    }

    /// BUGS #511: a picture's path, quoted or a word of its own, is cut out of the person's message.
    #[test]
    fn pictures_are_cut_out_of_a_message() {
        let p = r"C:\Users\a\files\04b.png";
        assert_eq!(pictures_in(&format!("look at this '{p}'")), vec![("look at this".into(), false), (p.into(), true)]);
        assert_eq!(pictures_in(&format!("{p} and C:/x/y.JPG done")), vec![(p.into(), true), ("and".into(), false), ("C:/x/y.JPG".into(), true), ("done".into(), false)]);
        assert_eq!(pictures_in("a.png is not a path, 'b/c.txt' is no picture"), vec![("a.png is not a path, 'b/c.txt' is no picture".into(), false)]);
        let rows = rows_of(&[json!({ "role": "user", "text": format!("'{p}'"), "at": "2026-11-18T12:00:00.000Z" })], |_| 0, |_| "d".into());
        assert_eq!(rows[1], Row::Picture { path: p.into() });
    }

    /// BUGS #356, #508: tool calls are rows of their own; a run of calls, whatever the tool, is one row of them, its
    /// tools counted; a message ends the run, and a lone call stays itself.
    #[test]
    fn tool_calls_fold_into_one_row() {
        let tool = |id: &str, text: &str| json!({ "id": id, "role": "tool", "text": text, "output": "o", "at": "2026-11-18T12:00:00.000Z" });
        let said = json!({ "role": "agent", "text": "ok", "at": "2026-11-18T12:00:00.000Z" });
        let rows = rows_of(&[tool("1", "Read(a)"), tool("2", "Bash(pwd)"), tool("3", "Bash(id)"), tool("4", "Grep(x)"), tool("5", "Bash(x)"), said, tool("6", "Bash(y)")], |_| 0, |_| "d".into());
        let shape: Vec<(String, usize)> = rows.iter().filter_map(|r| match r { Row::Tool { key, title, list, .. } => Some((format!("{key} {title}"), list.len())), _ => None }).collect();
        assert_eq!(shape, [("g:1 Bash ×3 · Read ×1 · Grep ×1".to_owned(), 5), ("6 Bash(y)".to_owned(), 0)]);
        let mut opened = HashSet::new();
        assert_eq!(tool_height(&rows[1], &opened), TOOL_ROW);
        opened.insert("g:1".to_owned());
        assert_eq!(tool_height(&rows[1], &opened), TOOL_ROW * 6.0);
    }

    #[test]
    fn the_rows_of_a_conversation() {
        let at = |m: i64| format!("2026-11-18T12:{m:02}:00.000Z");
        let messages = vec![json!({ "role": "user", "text": "a", "at": at(0) }), json!({ "role": "user", "text": "b", "at": at(5) }),
            json!({ "role": "agent", "text": "c", "at": at(30) }), json!({ "role": "agent", "text": "d\n```\nx\n```", "at": at(31) })];
        let rows = rows_of(&messages, |ms| ms / 86400000, |ms| format!("{}", ms / 60000 % 60));
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0], Row::Date("0".into()));
        assert_eq!(rows[3], Row::Date("30".into()));
        // BUGS #169: an agent's plain sentence stays a bubble of text; anything more is one rich message.
        assert_eq!(rows[4], Row::Text { mine: false, value: "c".into() });
        assert_eq!(rows[5], Row::Rich { value: "d\n```\nx\n```".into() });
        assert_eq!((gap_before(&rows, 1), gap_before(&rows, 2), gap_before(&rows, 5)), (0.0, 2.0, 2.0));
        assert!(!has_tail(&rows, 1) && has_tail(&rows, 2) && has_tail(&rows, 5));
    }

    #[test]
    fn the_outline_of_a_bubble() {
        assert_eq!(bubble_path(100.0, 32.25, false, false), "M16 0L84 0C92.837 0 100 7.163 100 16L100 16.25C100 25.087 92.837 32.25 84 32.25L16 32.25C7.163 32.25 0 25.087 0 16.25L0 16C0 7.163 7.163 0 16 0Z");
        assert_eq!(bubble_path(100.0, 32.0, true, true).matches('C').count(), 7);
        assert!(bubble_path(100.0, 32.0, false, true).starts_with("M84 0L16 0C7.163 0 0 7.163 0 16L0 16C0 23.5 4 28.2 8 30"));
    }

    #[test]
    fn day_and_hour_as_the_page_writes_them() {
        let at = epoch_ms("2026-11-18T15:29:10.185Z").unwrap();
        assert_eq!(at, 1795015750185);
        assert_eq!(day_and_hour(at, at + 60000, -180, "Hoje"), "Hoje, 12:29");
        assert_eq!(day_and_hour(at, at + 2 * 86400000, -180, "Hoje"), "18/11/2026, 12:29");
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }
}
