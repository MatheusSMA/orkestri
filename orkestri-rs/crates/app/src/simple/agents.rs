// Own (owner request 2026-11-20, BUGS #111): in the simple view the sidebar lists the agents of every workspace; the
// header's switch shows the workspaces instead (preference `simpleSidebar`, per profile). An agent is a terminal that
// runs an AI: its agentType, else the program of its command (Claude Code, Codex, Antigravity, OpenCode, Gemini); a
// plain shell is none. A section per workspace, in the sidebar's order; inside, the workspace's order, agents linked to
// each other (`super::linked`: through another card, a canvas group or an area too) gathered under their group's label
// in the colour the tab row gives that group (`super::look`). Own (owner request 2026-11-30, BUGS #442: "em vez de aba
// pode virar uma outra coisa ali na lateral ... mas pra tudo e tirar isso das abas"): the tab row is gone; the workspace
// open now lists every card the simple view shows, the others too (BUGS #451: "notas, portais, quase tudo"); the groups are the canvas's own (the ones
// the person makes, as the phone lists them), folded by a press on their label; a row dragged onto a pane shows it there.
// A row: the terminal card's glyph in its colour (the plain
// terminal glyph reads as "sparkles"), its name, the time since its last output, and its state:
//   working  a turning arc: its screen's text changed within activity.rs QUIET_MS (10 s) (BUGS #140: a repaint of the
//            same screen, or a message it has not answered, is not work)
//   ready    a green dot: idle with a notification of it not seen yet (desktop_host `watch_work`, "finished working");
//            seen once the person goes to it (a press here, the notification, its pane focused)
//   idle     a hollow dot;  stopped: no program running, the row dimmed
// A press goes to it (its workspace, page and tab, the keyboard). The rows are rebuilt only when a snapshot's
// generation, the sidebar's order, the presets, the language or the accent change; the states are read each frame from
// the terminals the app runs, the arc turns in 12 steps a second and the times wake the window when they change.
use super::{kind_of, layout, node_of};
use crate::App;
use crate::draw;
use crate::shell::Entry;
use crate::ui::{icon, space, type_};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use ork_pty::activity::QUIET_MS;
use serde_json::{Value, json};

const HEAD: f32 = 32.5;
const ROW: f32 = 29.25;
const GAP: f32 = 1.625;
const HEADING: f32 = 24.0;
/// A group's rows stand in by this, its colour's bar at their left.
const INSET: f32 = 13.0;
const LABEL: f32 = 18.0;
/// Own (BUGS #458): the room of a terminal's chevron, and how far a card under it stands in.
const CHEVRON: f32 = 14.0;
const NEST: f32 = 18.0;
/// Steps of the working arc a second.
const STEPS: f64 = 12.0;

#[derive(Default)]
pub struct State {
    /// What the rows were built from: each workspace's (id, generation), the sidebar's layout, the presets, the
    /// language and the accent.
    gens: Vec<(Value, Value)>,
    layout: Value,
    presets: Value,
    english: bool,
    accent: Color32,
    sections: Vec<Section>,
    /// The workspace open when the rows were built: its section lists every card.
    active: Option<String>,
    /// Own (BUGS #442): the groups folded, by workspace and group id (this session only).
    folded: std::collections::HashSet<(String, String)>,
    /// Own (BUGS #458): the terminals whose linked cards are shown under them, by workspace and card id.
    unfolded: std::collections::HashSet<(String, String)>,
    scroll: f32,
    /// Own (BUGS #139): terminals whose card is a plain shell but run an agent (`claude` typed in a canvas terminal), as
    /// their process trees last said, and when they were read.
    running: std::collections::HashSet<String>,
    looked: Option<std::time::Instant>,
}

/// How often the process trees of the plain shells are read for an agent started in them.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// The agent CLIs by program name; Claude Code from npm is node.exe, known by its session file (transcript.rs).
fn runs_agent(exe: &str, pid: u32, claude_dirs: &[std::path::PathBuf]) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    let name = name.trim_end_matches(".exe");
    ["claude", "codex", "opencode", "gemini", "agy", "antigravity"].iter().any(|a| name == *a || name.starts_with(&format!("{a}-")))
        || ork_desktop::transcript::agent_of(exe, pid, claude_dirs).is_some()
}

fn claude_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(Into::into).into_iter().collect();
    for home in [std::env::var("USERPROFILE").unwrap_or_default(), crate::app_bridge::user_profile()].iter().filter(|h| !h.is_empty()) {
        dirs.push(std::path::Path::new(home).join(".claude"));
    }
    dirs
}

/// The running plain shells (`ids`: terminal id) that have an agent among their descendants.
fn shells_running_agents(app: &App, ids: &[String]) -> std::collections::HashSet<String> {
    let Some(m) = app.terminals.manager.as_ref() else { return Default::default() };
    let pids: Vec<(String, u32)> = ids.iter().filter_map(|id| Some((id.clone(), m.pid(id)?))).collect();
    if pids.is_empty() { return Default::default() }
    let claude_dirs = claude_dirs();
    let Some(trees) = ork_proc::trees(&pids.iter().map(|p| p.1).collect::<Vec<_>>()) else { return Default::default() };
    pids.into_iter().filter(|(_, pid)| trees.iter().find(|t| t.0 == *pid).is_some_and(|t| t.2.iter().skip(1).any(|p| runs_agent(&p.exe, p.pid, &claude_dirs)))).map(|p| p.0).collect()
}

/// Own (owner report 2026-12-07, BUGS #510): whether terminal `id`'s shell runs an agent now; None when it cannot be
/// told (not running, its tree half read, or a program that runs others out of sight: WSL, ssh).
pub(crate) fn shell_runs_agent(app: &App, id: &str) -> Option<bool> {
    let pid = app.terminals.manager.as_ref()?.pid(id)?;
    let (_, partial, tree) = ork_proc::trees(&[pid])?.into_iter().next()?;
    let claude_dirs = claude_dirs();
    if tree.iter().skip(1).any(|p| runs_agent(&p.exe, p.pid, &claude_dirs)) {
        return Some(true);
    }
    let hides = |exe: &str| {
        let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
        matches!(name.trim_end_matches(".exe"), "wsl" | "wslhost" | "ssh" | "docker")
    };
    (!partial && !tree.iter().any(|p| hides(&p.exe))).then_some(false)
}

struct Section {
    id: String,
    name: String,
    read_only: bool,
    /// Own (BUGS #638): the other computer it runs on.
    computer: Option<String>,
    rows: Vec<Row>,
    /// Own (BUGS #458): some card stands under a terminal.
    nested: bool,
}

enum Row {
    /// A canvas group: its id, name, colour and how many rows it holds.
    Label(String, String, Color32, usize),
    Agent(Agent),
}

struct Agent {
    node: String,
    /// "" for a card that is no terminal: no state, no time.
    terminal: String,
    name: String,
    glyph: &'static str,
    tint: Option<Color32>,
    /// Its group's colour, and whether it is the group's last row.
    group: Option<Color32>,
    last: bool,
    /// Own (BUGS #458): the terminal card it stands under, and how many stand under it.
    parent: Option<String>,
    children: usize,
}

impl State {
    fn stale(&self, app: &App) -> bool {
        let all = &app.store.state.workspaces;
        self.gens.len() != all.len() || self.gens.iter().zip(all).any(|((id, g), w)| w["id"] != *id || w["generation"] != *g)
            || self.layout != app.shell.layout || self.presets != app.store.state.preferences["agentPresets"]
            || self.english != app.texts.english || self.accent != app.theme.accent || self.active.as_deref() != app.active_id()
    }

    fn build(&mut self, app: &App) {
        let all = &app.store.state.workspaces;
        self.gens = all.iter().map(|w| (w["id"].clone(), w["generation"].clone())).collect();
        self.layout = app.shell.layout.clone();
        self.presets = app.store.state.preferences["agentPresets"].clone();
        (self.english, self.accent) = (app.texts.english, app.theme.accent);
        self.active = app.active_id().map(str::to_owned);
        let ids: Vec<String> = all.iter().filter_map(|w| w["id"].as_str().map(str::to_owned)).collect();
        self.sections = order(&app.shell.layout, &ids).iter().filter_map(|id| all.iter().find(|w| w["id"] == id.as_str())).filter_map(|ws| {
            let (lines, groups) = lines_of(ws, &self.running, true);
            let colour = |g: &(String, String, Option<String>)| g.2.as_deref().and_then(draw::css_color).unwrap_or(app.theme.accent);
            let rows: Vec<Row> = lines.iter().enumerate().filter_map(|(i, line)| match line {
                Line::Label(g) => {
                    let name = if groups[*g].1.is_empty() { crate::cards::tools::pick(app, "Grupo", "Group").to_owned() } else { groups[*g].1.clone() };
                    let count = lines.iter().filter(|l| matches!(l, Line::Agent(_, Some(x)) | Line::Under(_, _, Some(x)) if x == g)).count();
                    Some(Row::Label(groups[*g].0.clone(), name, colour(&groups[*g]), count))
                }
                Line::Agent(id, g) | Line::Under(id, _, g) => {
                    let parent = if let Line::Under(_, p, _) = line { Some(p.clone()) } else { None };
                    let children = lines.iter().filter(|l| matches!(l, Line::Under(_, p, _) if p == id)).count();
                    let node = node_of(ws, id)?;
                    let terminal = &node["content"]["terminal"];
                    let glyph = match crate::canvas::glyph_of(node, &app.store.state.preferences) {
                        "terminal-window" => "sparkles",
                        glyph if kind_of(node) == "terminal" => glyph,
                        _ => super::glyph_of(app, node),
                    };
                    let tint = if kind_of(node) == "terminal" { crate::cards::terminal::tint(terminal) } else { Some(super::tint_of(node, &app.theme)) };
                    let last = !matches!(lines.get(i + 1), Some(Line::Agent(_, next) | Line::Under(_, _, next)) if next == g);
                    Some(Row::Agent(Agent { node: id.clone(), terminal: if kind_of(node) == "terminal" { terminal["id"].as_str().unwrap_or_default().to_owned() } else { String::new() },
                        name: super::name_of(app, node), glyph, tint, group: g.map(|g| colour(&groups[g])), last, parent, children }))
                }
            }).collect();
            let name = ws["name"].as_str().unwrap_or_default().to_owned();
            let nested = lines.iter().any(|l| matches!(l, Line::Under(..)));
            // Own (BUGS #641): of another computer and not opened yet, its cards are not here: it is listed to be opened.
            (!rows.is_empty() || ws["coop"]["opened"] == false).then(|| Section { id: ws["id"].as_str().unwrap_or_default().to_owned(), name, read_only: ws["readOnly"] == true, computer: crate::coop::computer(ws).map(str::to_owned), rows, nested })
        }).collect();
        // Own (BUGS #638): this computer's first, then each other's together, in the order they came.
        let hosts: Vec<Option<String>> = std::iter::once(None).chain(all.iter().map(|w| crate::coop::computer(w).map(str::to_owned)).filter(Option::is_some)).collect();
        self.sections.sort_by_key(|s| hosts.iter().position(|h| *h == s.computer));
    }
}

/// A terminal that runs an AI: by its card, or (`running`) by what runs in its shell.
fn is_agent(node: &Value, running: &std::collections::HashSet<String>) -> bool {
    let t = &node["content"]["terminal"];
    let kind = t["agentType"].as_str().filter(|k| *k != "genericShell").unwrap_or_else(|| crate::cards::terminal::agent_of(t["command"].as_str().unwrap_or_default()));
    kind_of(node) == "terminal" && (kind != "genericShell" || t["id"].as_str().is_some_and(|id| running.contains(id)))
}

#[derive(Debug, PartialEq)]
enum Line {
    /// The label of group `.0`.
    Label(usize),
    Agent(String, Option<usize>),
    /// Own (BUGS #458): card `.0` linked to terminal card `.1`, listed under it.
    Under(String, String, Option<usize>),
}

/// The lines of workspace `ws`: its cards (`all`: every card the simple view shows, else its agents) in its order, those
/// of a canvas group (BUGS #442: the groups the person makes on the canvas, as the phone lists them) gathered at the
/// first one under the group's label; and those groups: (id, name, colour).
fn lines_of(ws: &Value, running: &std::collections::HashSet<String>, all: bool) -> (Vec<Line>, Vec<(String, String, Option<String>)>) {
    let held = super::holders(ws);
    let mut items: Vec<String> = if all { super::shown(ws) } else {
        ws["nodes"].as_array().into_iter().flatten().filter(|n| is_agent(n, running)).filter_map(|n| n["id"].as_str().map(str::to_owned)).collect()
    };
    // Own (owner request 2026-12-01, BUGS #458: "essa hierarquia é boa", the Lead's): a card linked to a terminal stands
    // under the first terminal it is linked to (in the workspace's order), not among the others.
    let card_of = |end: &str| ws["nodes"].as_array().into_iter().flatten().find(|n| n["id"] == end || n["content"]["terminal"]["id"] == end).and_then(|n| n["id"].as_str()).map(str::to_owned);
    let terminals: Vec<String> = items.iter().filter(|i| node_of(ws, i).is_some_and(|n| kind_of(n) == "terminal")).cloned().collect();
    let links: Vec<(String, String)> = crate::canvas::links_of(ws).into_iter().filter_map(|(_, a, b)| Some((card_of(&a)?, card_of(&b)?))).collect();
    let mut under: Vec<(String, Vec<String>)> = terminals.iter().map(|t| (t.clone(), vec![])).collect();
    for item in items.iter().filter(|i| !terminals.contains(i)) {
        let near = |t: &String| links.iter().any(|(a, b)| a == t && b == item || b == t && a == item);
        if let Some(slot) = under.iter_mut().find(|(t, _)| near(t)) {
            slot.1.push(item.clone());
        }
    }
    let nested: Vec<String> = under.iter().flat_map(|(_, c)| c.iter().cloned()).collect();
    items.retain(|i| !nested.contains(i));
    // A member of a band or a stack is in its holder's group when it has none of its own.
    let group_of = |id: &str| node_of(ws, id).and_then(|n| n["groupId"].as_str()).or_else(|| node_of(ws, held.get(id)?)?["groupId"].as_str()).map(str::to_owned);
    let (mut defs, mut groups) = (vec![], vec![]);
    for g in ws["groups"].as_array().into_iter().flatten() {
        let gid = g["id"].as_str().unwrap_or_default();
        let mine: Vec<String> = items.iter().filter(|i| group_of(i).as_deref() == Some(gid)).cloned().collect();
        if !mine.is_empty() {
            defs.push((gid.to_owned(), g["name"].as_str().unwrap_or_default().trim().to_owned(), g["colorHex"].as_str().map(str::to_owned)));
            groups.push(mine);
        }
    }
    let mut lines = vec![];
    for id in layout::gather(&items, &groups) {
        let g = groups.iter().position(|g| g.contains(&id));
        if let Some(g) = g && groups[g][0] == id {
            lines.push(Line::Label(g));
        }
        let children = under.iter().find(|(t, _)| *t == id).map(|(_, c)| c.clone()).unwrap_or_default();
        lines.push(Line::Agent(id.clone(), g));
        lines.extend(children.into_iter().map(|c| Line::Under(c, id.clone(), g)));
    }
    (lines, defs)
}

/// The workspaces in the sidebar's order: its top (a folder's in it), then its groups'.
fn order(layout: &Value, ids: &[String]) -> Vec<String> {
    let (top, groups) = crate::shell::entries(layout, ids, false);
    let mut out: Vec<String> = vec![];
    for entry in top.iter().chain(groups.iter().flat_map(|(_, held)| held)) {
        let found: Vec<&str> = match entry {
            Entry::Workspace(id) => vec![id.as_str()],
            Entry::Folder(f) => f["workspaceIds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect(),
        };
        for id in found {
            if ids.iter().any(|i| i == id) && !out.iter().any(|o| o == id) {
                out.push(id.to_owned());
            }
        }
    }
    for id in ids {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    Working,
    Ready,
    Idle,
    Stopped,
    /// Own (owner request 2026-11-25, BUGS #299): running, and it has not worked yet since it started.
    Fresh,
}

/// Own (BUGS #299): what is known of each running terminal: when it was first seen running, whether it has worked since
/// (its start's own output, the first 15 s, does not count), and whether that work waits for the person (owed until its
/// screen has the keyboard or its row is chosen).
struct Track {
    first: std::time::Instant,
    worked: bool,
    owed: bool,
}

static TRACK: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Track>>> = std::sync::LazyLock::new(Default::default);

/// Own (BUGS #299): the state of terminal `terminal` as the lists show it: working; waiting for the person (it worked
/// and they have not looked since, or its notification is unseen); fresh (started, no work yet); idle; stopped.
pub(crate) fn status(app: &App, ctx: &egui::Context, terminal: &str) -> Mark {
    let quiet = app.terminals.manager.as_ref().and_then(|m| m.still_ms(terminal));
    let mut all = TRACK.lock().unwrap();
    let Some(quiet) = quiet else {
        all.remove(terminal);
        return Mark::Stopped;
    };
    let t = all.entry(terminal.to_owned()).or_insert(Track { first: std::time::Instant::now(), worked: false, owed: false });
    let looked = ctx.memory(|m| m.has_focus(crate::terminal_view::focus_id(terminal)));
    if quiet < QUIET_MS {
        if t.first.elapsed() > std::time::Duration::from_secs(15) {
            t.worked = true;
            t.owed = !looked;
        }
        return Mark::Working;
    }
    if looked {
        t.owed = false;
    }
    match () {
        _ if app.notifications.waiting(terminal) || t.owed => Mark::Ready,
        _ if !t.worked => Mark::Fresh,
        _ => Mark::Idle,
    }
}

/// Own (BUGS #299): the person looked at terminal `terminal` (its row chosen): its work no longer waits for them.
pub(crate) fn looked(terminal: &str) {
    if let Some(t) = TRACK.lock().unwrap().get_mut(terminal) {
        t.owed = false;
    }
}

/// Own (BUGS #299): a state in words.
pub(crate) fn label(app: &App, m: Mark) -> &'static str {
    let pick = crate::cards::tools::pick;
    match m {
        Mark::Working => pick(app, "trabalhando", "working"),
        Mark::Ready => pick(app, "aguardando você", "waiting for you"),
        Mark::Fresh => pick(app, "sem interação ainda", "not used yet"),
        Mark::Idle => pick(app, "parado", "idle"),
        Mark::Stopped => pick(app, "desligado", "stopped"),
    }
}

/// Own (BUGS #299): the mark of a state at `dot`: a turning arc, a green dot, a hollow ring (fresh in the accent).
/// Answers when the arc next moves (seconds).
pub(crate) fn paint_mark(ui: &egui::Ui, dot: Pos2, m: Mark, t: &crate::theme::Theme) -> f64 {
    match m {
        Mark::Working => return arc(ui, dot, 4.5, t.fg_subtle, t.accent),
        Mark::Ready => { ui.painter().circle_filled(dot, 3.5, t.success); }
        Mark::Fresh => { ui.painter().circle_stroke(dot, 3.0, Stroke::new(1.25, t.accent)); }
        Mark::Idle => { ui.painter().circle_stroke(dot, 3.0, Stroke::new(1.25, t.fg_muted)); }
        Mark::Stopped => { ui.painter().circle_stroke(dot, 3.0, Stroke::new(1.25, t.fg_muted.gamma_multiply(0.45))); }
    }
    f64::INFINITY
}

/// How long ago, as the list says it, and the milliseconds until that changes.
fn ago(ms: u64) -> (String, u64) {
    const M: u64 = 60_000;
    let (unit, text) = match ms {
        ..M => (M, "<1m".to_owned()),
        ..3_600_000 => (M, format!("{}m", ms / M)),
        ..86_400_000 => (60 * M, format!("{}h", ms / (60 * M))),
        _ => (1440 * M, format!("{}d", ms / (1440 * M))),
    };
    (text, unit - ms % unit)
}

/// The simple view shows the workspace open now: its sidebar offers the Agents list.
pub fn offered(app: &App) -> bool {
    let Some(id) = app.active_id() else { return false };
    match app.simple.views.get(id) {
        Some(l) => l.on,
        None => app.store.state.workspaces.iter().any(|w| w["id"] == id && w["readOnly"] != true && w["simpleView"]["mode"] == "simple"),
    }
}

/// The sidebar shows the Agents list, not the workspaces.
pub fn shown(app: &App) -> bool {
    offered(app) && app.store.state.preferences["simpleSidebar"] != "workspaces"
}

/// The switch of a list's header: from the Agents list to the workspaces (`agents`), or back.
pub fn switch(app: &mut App, ui: &egui::Ui, rect: Rect, agents: bool) {
    let (label, ink) = (app.texts.get(if agents { "simple.showWorkspaces" } else { "simple.showAgents" }), app.theme.icon_softer);
    if crate::shell::icon_button(app, ui, rect, "layers", icon::MENU, ink, label).clicked() {
        let _ = app.store.set_preferences(json!({ "simpleSidebar": if agents { "workspaces" } else { "agents" } }));
    }
}

/// The agent the focused pane of the workspace open now shows (a band's shown member).
fn selected(app: &App) -> Option<String> {
    let id = app.active_id()?;
    let l = app.simple.views.get(id)?;
    let card = l.panes().get(l.focus())?.clone();
    let node = node_of(app.store.state.workspaces.iter().find(|w| w["id"] == id)?, &card)?;
    if kind_of(node) == "band" { node["content"]["band"]["selectedMemberId"].as_str().map(str::to_owned) } else { Some(card) }
}

/// The working mark: a faint ring and an arc turning once a second in STEPS steps. Answers the seconds to the next step.
pub(crate) fn arc(ui: &egui::Ui, c: Pos2, r: f32, track: Color32, ink: Color32) -> f64 {
    let time = ui.input(|i| i.time);
    let step = (time * STEPS).floor();
    let turn = (step / STEPS).fract() as f32 * std::f32::consts::TAU;
    ui.painter().circle_stroke(c, r, Stroke::new(1.5, track));
    let points = (0..=16).map(|i| c + Vec2::angled(turn + i as f32 / 16.0 * 1.9) * r).collect();
    ui.painter().add(egui::Shape::line(points, Stroke::new(1.5, ink)));
    (step + 1.0) / STEPS - time
}

/// The Agents list in `rect` (the sidebar above its store row): its header, then the sections, scrolled under the pointer.
pub fn panel(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let t = app.theme;
    let x = app.texts;
    let mut s = std::mem::take(&mut app.simple.agents);
    if s.looked.is_none_or(|l| l.elapsed() >= LOOK_EVERY) {
        s.looked = Some(std::time::Instant::now());
        let shells: Vec<String> = app.store.state.workspaces.iter().flat_map(|w| w["nodes"].as_array().into_iter().flatten())
            .filter(|n| kind_of(n) == "terminal" && !is_agent(n, &Default::default())).filter_map(|n| n["content"]["terminal"]["id"].as_str().map(str::to_owned)).collect();
        let running = shells_running_agents(app, &shells);
        if running != s.running {
            s.running = running;
            s.gens.clear(); // rebuilt below
        }
    }
    ui.ctx().request_repaint_after(LOOK_EVERY);
    if s.stale(app) {
        s.build(app);
    }
    let (left, right) = (rect.left() + 9.75, rect.right() - 9.75);
    let head = Rect::from_min_max(Pos2::new(left, rect.top() + 12.0), Pos2::new(right, rect.top() + 12.0 + HEAD));
    let (font, line) = type_::BODY_MEDIUM;
    draw::text(ui, left + 3.25, head.center().y - line / 2.0, line, x.get("simple.agents"), font, t.fg_muted, Align2::LEFT_TOP, None);
    switch(app, ui, Rect::from_center_size(Pos2::new(right - 13.0, head.center().y), Vec2::splat(26.0)), true);

    let list = Rect::from_min_max(Pos2::new(rect.left() + 4.875, head.bottom() + space::S), Pos2::new(rect.right() - 4.875, rect.bottom() - space::S));
    if s.sections.is_empty() {
        let (f, l) = type_::BODY;
        let h = crate::dialog::centred(ui, list.center().x, list.top() + 20.0, list.width() - 16.0, l, x.get("simple.noAgents"), f, t.fg_muted);
        let (f, l) = type_::SMALL;
        crate::dialog::centred(ui, list.center().x, list.top() + 20.0 + h + space::XS, list.width() - 16.0, l, x.get("simple.noAgentsHint"), f, t.fg_subtle);
        app.simple.agents = s;
        return;
    }
    let lui = &mut ui.new_child(egui::UiBuilder::new().max_rect(list));
    lui.set_clip_rect(list.intersect(ui.clip_rect()));
    let active = app.active_id().map(str::to_owned);
    let lit = selected(app);
    let mut y = list.top() - s.scroll;
    let mut wake = f64::INFINITY;
    let mut pressed = None;
    let (mut fold, mut dragged, mut nest) = (None, None, None);
    let mut open = true;
    let mut enter = None;
    for (n, section) in s.sections.iter().enumerate() {
        if let Some(host) = &section.computer && (n == 0 || s.sections[n - 1].computer != section.computer) {
            let count = s.sections.iter().filter(|x| x.computer == section.computer).count();
            (y, open) = crate::coop::ui::computer_row(app, lui, list.left(), list.width(), y + if n > 0 { space::S } else { 0.0 }, host, count);
        }
        if !open { continue; }
        if n > 0 {
            y += space::S;
        }
        let (f, l) = type_::SMALL_MEDIUM;
        draw::text(lui, list.left() + 6.5, y + HEADING - l - 3.0, l, &section.name, f, t.fg_muted, Align2::LEFT_TOP, Some(list.width() - 13.0));
        y += HEADING;
        if section.rows.is_empty() {
            let row = Rect::from_min_max(Pos2::new(list.left(), y), Pos2::new(list.right(), y + ROW));
            y = row.bottom() + GAP;
            let r = lui.interact(row, Id::NULL.with(("simple-open", &section.id)), Sense::click());
            if r.hovered() { draw::fill(lui, row, 6.125, t.sidebar_hover); }
            crate::ui::glyph(app, lui, "chevron-right", Pos2::new(row.left() + 6.5, row.center().y - 8.0), 16.0, t.fg_muted);
            let (f, l) = type_::BODY;
            draw::text(lui, row.left() + 29.0, row.center().y - l / 2.0, l, crate::cards::tools::pick(app, "Abrir", "Open"), f, t.sidebar_fg, Align2::LEFT_TOP, None);
            if r.clicked() { enter = Some(section.id.clone()); }
        }
        let mut bar = y;
        let mut shut = false;
        for row in &section.rows {
            let a = match row {
                Row::Label(key, name, colour, count) => {
                    let (f, l) = type_::UI_MEDIUM;
                    let key = (section.id.clone(), key.clone());
                    shut = s.folded.contains(&key);
                    let name = if shut { format!("{name} · {count}") } else { name.clone() };
                    let w = (space::M + draw::width(lui, &name, f).ceil() + 1.0 + space::M).min(list.width() - INSET);
                    let pill = Rect::from_min_size(Pos2::new(list.left() + 6.5, y + 3.0), Vec2::new(w, LABEL));
                    let r = lui.interact(pill, Id::NULL.with(("simple-group-label", &key)), Sense::click());
                    draw::fill(lui, pill, LABEL / 2.0, if r.hovered() { colour.gamma_multiply(0.85) } else { *colour });
                    // BUGS #441: on a light group colour (Codex's white) the name was white on white.
                    draw::text(lui, pill.center().x, pill.center().y - l / 2.0, l, &name, f, crate::cards::terminal::ink_on(*colour), Align2::CENTER_TOP, Some(w - 2.0 * space::M));
                    if r.clicked() {
                        fold = Some(key);
                    }
                    y = pill.bottom() + GAP;
                    bar = y;
                    continue;
                }
                Row::Agent(a) if shut && a.group.is_some() => continue,
                Row::Agent(a) if a.parent.as_ref().is_some_and(|p| !s.unfolded.contains(&(section.id.clone(), p.clone()))) => continue,
                Row::Agent(a) => a,
            };
            // Own (BUGS #458): the rows of a section with nesting stand in by the chevron's room; a nested one by more.
            let gutter = if section.nested { CHEVRON } else { 0.0 } + if a.parent.is_some() { NEST } else { 0.0 };
            let row = Rect::from_min_max(Pos2::new(list.left() + if a.group.is_some() { INSET } else { 0.0 } + gutter, y), Pos2::new(list.right(), y + ROW));
            y = row.bottom() + GAP;
            if let (Some(colour), true) = (a.group, a.last) {
                lui.painter().rect_filled(Rect::from_min_max(Pos2::new(list.left() + 7.0, bar + 2.0), Pos2::new(list.left() + 9.0, row.bottom() - 4.0)), 1.0, colour);
            }
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            let open = active.as_deref() == Some(section.id.as_str());
            let r = lui.interact(row, Id::NULL.with(("simple-agent", &section.id, &a.node)), match () {
                _ if section.read_only => Sense::hover(),
                _ if open => Sense::click_and_drag(),
                _ => Sense::click(),
            });
            if open && r.drag_started() {
                dragged = Some(a.node.clone());
            }
            let hover = lui.ctx().animate_bool_with_time_and_easing(r.id, r.hovered() && !section.read_only, 0.15, crate::shell::ease);
            let chosen = active.as_deref() == Some(section.id.as_str()) && lit.as_deref() == Some(a.node.as_str());
            if chosen {
                draw::fill(lui, row, 6.125, t.sidebar_active);
                if !a.terminal.is_empty() {
                    app.notifications.seen(&a.terminal);
                    looked(&a.terminal);
                }
            } else if hover > 0.0 {
                draw::fill(lui, row, 6.125, t.sidebar_hover.gamma_multiply(hover));
            }
            let terminal = !a.terminal.is_empty();
            let quiet = app.terminals.manager.as_ref().and_then(|m| m.still_ms(&a.terminal)).filter(|_| terminal);
            let state = if terminal { status(app, lui, &a.terminal) } else { Mark::Idle };
            let dim = if state == Mark::Stopped { 0.45 } else { 1.0 };
            let mid = row.center().y;
            crate::ui::glyph(app, lui, a.glyph, Pos2::new(row.left() + 6.5, mid - 8.0), 16.0, a.tint.unwrap_or(t.fg_muted).gamma_multiply(dim));
            let dot = Pos2::new(row.right() - 8.0 - 5.0, mid);
            let mut end = row.right() - space::S;
            if terminal {
                wake = wake.min(paint_mark(lui, dot, state, &t));
                let _ = lui.interact(Rect::from_center_size(dot, Vec2::splat(12.0)), r.id.with("mark"), Sense::hover()).on_hover_text(label(app, state));
                end = dot.x - 5.0 - space::S;
            }
            if let Some(q) = quiet {
                let (text, next) = ago(q);
                wake = wake.min(next as f64 / 1000.0);
                let (f, l) = type_::SMALL;
                end -= draw::text(lui, end, mid - l / 2.0, l, &text, f, t.fg_muted, Align2::RIGHT_TOP, None) + space::S;
            }
            let (f, l) = type_::BODY;
            let name_left = row.left() + 6.5 + 16.0 + 6.5;
            draw::text(lui, name_left, mid - l / 2.0, l, &a.name, f, t.sidebar_fg.gamma_multiply(dim), Align2::LEFT_TOP, Some((end - name_left).max(0.0)));
            if a.children > 0 {
                let key = (section.id.clone(), a.node.clone());
                let shown = s.unfolded.contains(&key);
                let at = Rect::from_center_size(Pos2::new(row.left() - CHEVRON / 2.0, mid), Vec2::splat(CHEVRON));
                let c = lui.interact(at, r.id.with("chevron"), Sense::click());
                crate::ui::glyph(app, lui, if shown { "chevron-down" } else { "chevron-right" }, at.center() - Vec2::splat(6.0), 12.0, if c.hovered() { t.fg } else { t.fg_muted });
                if c.clicked() {
                    nest = Some(key);
                }
            }
            if r.clicked() {
                pressed = Some((section.id.clone(), a.node.clone(), a.terminal.clone()));
            }
        }
    }
    if let Some(key) = nest && !s.unfolded.remove(&key) {
        s.unfolded.insert(key);
    }
    // The list scrolls under the pointer when it is longer than its box.
    let overflow = (y - GAP + s.scroll - list.bottom()).max(0.0);
    if ui.rect_contains_pointer(list) {
        s.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
    }
    s.scroll = s.scroll.clamp(0.0, overflow);
    if wake.is_finite() {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(wake.max(0.01)));
    }
    if let Some(key) = fold && !s.folded.remove(&key) {
        s.folded.insert(key);
    }
    app.simple.agents = s;
    if dragged.is_some() {
        app.simple.drag = dragged;
    }
    if let Some(ws) = enter { app.switch_to(&ws); }
    if let Some((ws, node, terminal)) = pressed {
        if app.active_id() != Some(ws.as_str()) {
            app.switch_to(&ws);
        }
        app.canvas.reveal = Some(node);
        app.notifications.seen(&terminal);
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(id: &str, agent: &str, command: &str, colour: &str) -> Value {
        json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 100, "height": 50 }, "content": { "kind": "terminal", "terminal": { "id": format!("t-{id}"), "name": id, "agentType": agent, "command": command, "color": colour } } })
    }

    fn card(id: &str, kind: &str, x: f64, group: Option<&str>) -> Value {
        json!({ "id": id, "frame": { "x": x, "y": 0, "width": 100, "height": 50 }, "groupId": group, "content": { "kind": kind, kind: {} } })
    }

    #[test]
    fn only_terminals_running_an_ai_are_agents() {
        let none = Default::default();
        assert!(is_agent(&terminal("a", "claudeCode", "claude", ""), &none));
        assert!(is_agent(&terminal("b", "codex", "codex --no-daemon", ""), &none));
        assert!(is_agent(&terminal("c", "genericShell", r"C:\bin\gemini.exe", ""), &none), "a shell preset running an AI's program");
        assert!(!is_agent(&terminal("d", "genericShell", "", ""), &none), "a plain shell");
        assert!(is_agent(&terminal("d", "genericShell", "", ""), &["t-d".to_owned()].into()), "a plain shell an agent was started in (BUGS #139)");
        assert!(!is_agent(&card("n", "stickyNote", 0.0, None), &none));
        assert!(!is_agent(&json!({ "id": "w", "content": { "kind": "appWindow", "appWindow": { "terminal": true } } }), &none), "an extension's terminal runs no AI");
    }

    #[test]
    fn agent_programs_are_known_by_name() {
        for exe in [r"C:\x\claude.exe", r"C:\x\codex.exe", r"C:\x\codex-x86_64-pc-windows-msvc.exe", "/usr/bin/opencode", r"C:\x\agy.exe", r"C:\x\gemini.exe"] {
            assert!(runs_agent(exe, 1, &[]), "{exe}");
        }
        for exe in [r"C:\x\node.exe", r"C:\x\pwsh.exe", r"C:\x\claudette.exe", r"C:\x\cmd.exe"] {
            assert!(!runs_agent(exe, 1, &[]), "{exe}");
        }
    }

    // BUGS #442 (owner, 2026-11-30): the groups are the canvas's own, not links: the cards of a group stand together under
    // its label at the place of the first one, a group of one too; the open workspace lists every card, others agents.
    #[test]
    fn cards_are_gathered_under_their_canvas_group_in_the_workspaces_order() {
        let mut far = terminal("F", "codex", "codex", "");
        far["frame"]["x"] = json!(900);
        let ws = json!({ "id": "W",
            "nodes": [terminal("A", "claudeCode", "claude", "#ff9500"), terminal("S", "genericShell", "", ""), terminal("B", "codex", "codex", ""),
                card("N", "stickyNote", 300.0, None), terminal("C", "claudeCode", "claude", ""), terminal("D", "geminiCLI", "gemini", ""),
                far, terminal("E", "openCode", "opencode", ""), card("G1", "textBlock", 0.0, Some("G")), terminal("H", "codex", "codex", "")],
            "groups": [{ "id": "G", "name": "" }],
            "connections": [{ "id": "l1", "terminalIdA": "S", "terminalIdB": "E" }],
            "noteConnections": [{ "id": "l2", "terminalId": "A", "noteNodeId": "N" }, { "id": "l3", "terminalId": "D", "noteNodeId": "N" }],
            "terminalLinks": [{ "id": "l4", "terminalId": "C", "region": { "x": 850, "y": 0, "width": 100, "height": 100 } },
                { "id": "l5", "terminalId": "H", "targetId": "G" }] });
        let mut w = ws.clone();
        w["nodes"][8]["groupId"] = json!("G");
        w["nodes"][9]["groupId"] = json!("G");
        w["nodes"][3]["groupId"] = json!("G");
        w["nodes"][1]["groupId"] = json!("G");
        let (lines, groups) = lines_of(&w, &Default::default(), false);
        let a = |id: &str, g: Option<usize>| Line::Agent(id.into(), g);
        assert_eq!(lines, [a("A", None), a("B", None), a("C", None), a("D", None), a("F", None), a("E", None), Line::Label(0), a("H", Some(0))],
            "links make no group; H's canvas group holds only one agent (the shell and the note are no agents)");
        assert_eq!(groups, [("G".to_owned(), String::new(), None)]);
        let (lines, _) = lines_of(&w, &Default::default(), true);
        assert_eq!(lines, [a("A", None), Line::Under("N".into(), "A".into(), None), Line::Label(0), a("S", Some(0)), a("H", Some(0)), a("B", None), a("C", None), a("D", None), a("F", None), a("E", None)],
            "every card the simple view shows (not the text), the group's at the first of them; the note under A, the first terminal linked to it (BUGS #458)");
    }

    #[test]
    fn the_sections_follow_the_sidebars_order() {
        let layout = json!({ "groups": [{ "id": "g", "items": [{ "workspace": { "id": "w3" } }] }],
            "topLevelItems": [{ "workspace": { "id": "w2" } }, { "folder": { "_0": { "id": "f", "workspaceIds": ["w4", "gone"] } } }] });
        let ids: Vec<String> = ["w1", "w2", "w3", "w4"].iter().map(|s| s.to_string()).collect();
        assert_eq!(order(&layout, &ids), ["w2", "w4", "w1", "w3"]);
        assert_eq!(order(&json!({}), &ids), ids, "no layout: the store's order");
    }

    #[test]
    fn times_read_in_the_largest_whole_unit_and_wake_when_they_change() {
        assert_eq!(ago(0), ("<1m".into(), 60_000));
        assert_eq!(ago(59_999), ("<1m".into(), 1));
        assert_eq!(ago(60_000), ("1m".into(), 60_000));
        assert_eq!(ago(4 * 60_000 + 500), ("4m".into(), 59_500));
        assert_eq!(ago(3_600_000), ("1h".into(), 3_600_000));
        assert_eq!(ago(2 * 86_400_000 + 1), ("2d".into(), 86_400_000 - 1));
    }
}
