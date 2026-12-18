// Own (owner request 2026-12-01, BUGS #468): what an agent terminal leaves running: its sub-agents, the shells it left
// in the background and its monitors, read from the agent's own transcript (desktop_host.rs `watch_chats`, Heard::Task
// and Heard::Finished), shown in a tab glued to the card's right edge: folded while nothing is opened, a panel beside
// the card (as a band's) listing them when pressed.
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Vec2};
use ork_desktop::transcript::Heard;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub background: bool,
    /// When it began, ms since 1970 (0 unknown).
    pub at: i64,
    /// How it ended ("completed", "killed", "failed"…), None while it runs.
    pub ended: Option<String>,
    /// Own (BUGS #470): what its call gave back (a sub-agent's answer; a shell's "running in the background" line).
    pub output: String,
    /// Own (BUGS #470): the file its output is written to (a shell's or a monitor's), shown live when pressed.
    pub file: Option<String>,
    /// Own (BUGS #471): the id the agent knows it by ("running in background with ID: b2…", "agentId: …"), to stop it.
    pub task_id: Option<String>,
    /// Own (BUGS #530): its command's first line, the name `/tasks` gives a shell.
    pub command: String,
}

/// Own (BUGS #471): the id a tool's answer gives the task it left running.
fn task_ref(text: &str) -> Option<String> {
    ["with ID: ", "agentId: ", "task_id: ", "Task ID: ", "Monitor started (task "].iter().find_map(|k| {
        let rest = &text[text.find(k)? + k.len()..];
        Some(rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>()).filter(|id| !id.is_empty())
    })
}

/// Own (BUGS #471): task `id` of terminal `terminal` leaves the list (the X).
fn dismiss(terminal: &str, id: &str) {
    if let Some(list) = TASKS.lock().unwrap().as_mut().and_then(|a| a.get_mut(terminal)) {
        list.retain(|t| t.id != id);
    }
}

/// Own (BUGS #471): task `task` of terminal `terminal` asked to stop (the square). A sub-agent in the foreground stops
/// with the agent's turn (Escape). Own (owner request 2026-12-08, BUGS #530: "parar igual fazemos na cli, sem mandar
/// essa mensagem"): one in the background is stopped as the person stops it in Claude Code, in its `/tasks`: its row,
/// then `x`; the agent is asked nothing.
fn stop(app: &mut App, terminal: &str, task: &Task) {
    let Some(m) = app.terminals.manager.clone() else { return };
    if !task.background {
        let _ = m.write(terminal, "\u{1b}");
    } else {
        // The dialog cuts a long name: its row is found by the first characters of the description and of the command.
        let keys: Vec<String> = [&task.title, &task.command].iter().map(|k| k.trim().chars().take(20).collect::<String>()).filter(|k| !k.is_empty()).collect();
        let (terminal, id) = (terminal.to_owned(), task.id.clone());
        std::thread::spawn(move || {
            if !stop_in_tasks(&m, &terminal, &keys) {
                set_ended(&terminal, &id, None);
            }
        });
    }
    set_ended(terminal, &task.id, Some("stopping".into()));
}

fn set_ended(terminal: &str, id: &str, ended: Option<String>) {
    if let Some(t) = TASKS.lock().unwrap().as_mut().and_then(|a| a.get_mut(terminal)).and_then(|l| l.iter_mut().find(|t| t.id == id)) {
        t.ended = ended;
    }
}

/// Own (BUGS #530): the row Claude Code's `/tasks` has selected on `screen` (its `❯`), while that dialog is open: the
/// lines from its "Background" heading to its keys' line ("… Esc to close").
fn selected_row(screen: &[String]) -> Option<String> {
    let keys = screen.iter().rposition(|l| l.contains("Esc to close"))?;
    let top = screen[..keys].iter().rposition(|l| l.trim_start().starts_with("Background"))?;
    Some(screen[top..keys].iter().find(|l| l.contains('❯')).map_or_else(String::new, |l| l.trim().to_owned()))
}

/// Own (BUGS #530): `/tasks` opened in terminal `terminal`, its rows walked down to the one that holds one of `keys`,
/// `x` pressed on it, the dialog closed. False when the dialog did not open or the row is not in it.
fn stop_in_tasks(m: &ork_pty::Manager, terminal: &str, keys: &[String]) -> bool {
    use std::time::Duration;
    let screen = || selected_row(&crate::terminal_view::View::screen_text(terminal, m));
    let press = |s: &str| { let _ = m.write(terminal, s); };
    press("/tasks");
    std::thread::sleep(Duration::from_millis(250));
    press("\r");
    let mut row = None;
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        row = screen();
        if row.is_some() { break; }
    }
    let Some(mut row) = row else { return false };
    let mut stopped = false;
    for _ in 0..30 {
        if keys.iter().any(|k| row.contains(k.as_str())) {
            press("x");
            stopped = true;
            std::thread::sleep(Duration::from_millis(300));
            break;
        }
        press("\u{1b}[B");
        std::thread::sleep(Duration::from_millis(250));
        // The last row: Down leaves it selected.
        match screen() {
            Some(next) if next != row => row = next,
            _ => break,
        }
    }
    // Escape only while the dialog is open: at the prompt it would interrupt the agent.
    if screen().is_some() { press("\u{1b}"); }
    stopped
}

/// Own (BUGS #470): the `….output` file a tool's answer names ("Output is being written to: …", `<output-file>`).
fn output_file(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || c == '<' || c == '>').map(|w| w.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | '(' | ')'))).map(|w| w.trim_end_matches('.'))
        .find(|w| w.ends_with(".output") && (w.contains('\\') || w.contains('/'))).map(str::to_owned)
}

/// Own (BUGS #470): the last lines of file `path` (its last 8 KB), read again at most once a second.
fn tail(path: &str) -> String {
    static READ: Mutex<Option<HashMap<String, (std::time::Instant, String)>>> = Mutex::new(None);
    let mut all = READ.lock().unwrap();
    let all = all.get_or_insert_with(HashMap::new);
    if let Some((_, text)) = all.get(path).filter(|(at, _)| at.elapsed().as_millis() < 1000) {
        return text.clone();
    }
    let text = std::fs::read(path).map(|b| String::from_utf8_lossy(&b[b.len().saturating_sub(8192)..]).into_owned()).unwrap_or_default();
    all.insert(path.to_owned(), (std::time::Instant::now(), text.clone()));
    text
}

/// The last `n` lines of `text`, without the empty ones at its end.
fn last_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| l.chars().take(200).collect()).collect()
}

/// The tasks of each terminal, by terminal id, oldest first.
static TASKS: Mutex<Option<HashMap<String, Vec<Task>>>> = Mutex::new(None);
/// Where the tabs and panels were drawn this frame: the canvas keeps its presses off them.
static DRAWN: Mutex<Vec<Rect>> = Mutex::new(Vec::new());

/// A task that began more than 6 hours ago and never ended (its agent was stopped) no longer counts as running.
const STALE_MS: i64 = 6 * 3600 * 1000;
/// The tasks kept per terminal (the ended ones go first).
const KEPT: usize = 30;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Own (BUGS #499): the transcript each terminal's agent writes, by terminal id: its sub-agents' sit beside it.
static SESSIONS: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

/// Own (owner request 2026-12-03, BUGS #499: "ao clicar no subagente ... levar pra conversa dele"): the conversation of
/// sub-agent `task` (its call id) of terminal `terminal`, as rows of (text, kind: 0 its words, 1 what it was asked,
/// 2 a tool it ran). Claude Code writes it to `<session>/subagents/agent-<id>.jsonl`, named by the `toolUseId` of the
/// `.meta.json` beside it. None when there is no such file.
fn conversation(terminal: &str, task: &str) -> Option<Vec<(String, u8)>> {
    // ponytail: the whole file parsed again when it grew, a sub-agent's is a few MB at most; a Tail if it ever lags.
    static READ: Mutex<Option<HashMap<String, (u64, Vec<(String, u8)>)>>> = Mutex::new(None);
    let session = SESSIONS.lock().unwrap().as_ref()?.get(terminal)?.clone();
    let dir = session.with_extension("").join("subagents");
    let meta = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.to_string_lossy().ends_with(".meta.json") && std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|m| m["toolUseId"] == task)
    })?;
    let path = PathBuf::from(format!("{}.jsonl", meta.to_string_lossy().trim_end_matches(".meta.json")));
    let len = std::fs::metadata(&path).ok()?.len();
    let mut read = READ.lock().unwrap();
    let read = read.get_or_insert_with(HashMap::new);
    if let Some((_, rows)) = read.get(task).filter(|(at, _)| *at == len) {
        return Some(rows.clone());
    }
    let mut rows = vec![];
    for line in std::fs::read_to_string(&path).ok()?.lines() {
        let Ok(mut line) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        // Every line of a sub-agent's file is on its side chain, which the main conversation's reading leaves out.
        line["isSidechain"] = false.into();
        for h in ork_desktop::transcript::claude(&line) {
            match h {
                Heard::Person(t) => rows.push((t, 1)),
                Heard::Agent(t) => rows.push((t, 0)),
                Heard::Tool { title, .. } => rows.push((title, 2)),
                _ => {}
            }
        }
    }
    read.insert(task.to_owned(), (len, rows.clone()));
    Some(rows)
}

/// `text` cut into lines of at most `n` characters, its own line breaks kept.
fn wrap(text: &str, n: usize) -> Vec<String> {
    let n = n.max(8);
    text.lines().flat_map(|l| {
        let chars: Vec<char> = l.chars().collect();
        if chars.is_empty() { vec![String::new()] } else { chars.chunks(n).map(|c| c.iter().collect()).collect() }
    }).collect()
}

/// What terminal `terminal`'s transcript said: its tasks begun and ended (a new conversation starts them over).
/// `session` is the transcript read (BUGS #499).
pub fn heard(terminal: &str, session: Option<&Path>, said: &[Heard]) {
    if let Some(s) = session {
        SESSIONS.lock().unwrap().get_or_insert_with(HashMap::new).insert(terminal.to_owned(), s.to_owned());
    }
    let mut all = TASKS.lock().unwrap();
    let list = all.get_or_insert_with(HashMap::new).entry(terminal.to_owned()).or_default();
    apply(list, said);
}

fn apply(list: &mut Vec<Task>, said: &[Heard]) {
    for h in said {
        match h {
            Heard::Cleared(_) => list.clear(),
            Heard::Task { id, kind, title, background, at, command } if !list.iter().any(|t| t.id == *id) => {
                list.push(Task { id: id.clone(), kind, title: title.clone(), background: *background, at: *at, ended: None, output: String::new(), file: None, task_id: None, command: command.clone() });
            }
            Heard::Output { id, text } => {
                if let Some(t) = list.iter_mut().find(|t| t.id == *id) {
                    t.file = output_file(text).or(t.file.take());
                    t.task_id = task_ref(text).or(t.task_id.take());
                    t.output = text.clone();
                    // BUGS #493: Claude Code starts a sub-agent in the background unless told otherwise; its call's answer
                    // only says it was launched, and the end comes as a notification.
                    t.background |= text.starts_with("Async agent launched");
                    if !t.background {
                        t.ended.get_or_insert_with(|| "completed".into());
                    }
                }
            }
            // BUGS #513: an end may name the task by its own id (a sub-agent's, a monitor's, a TaskStop's).
            Heard::Finished { id, status } => {
                if let Some(t) = list.iter_mut().find(|t| t.id == *id || t.task_id.as_deref() == Some(id.as_str())) {
                    t.ended = Some(if status.is_empty() { "completed".into() } else { status.clone() });
                }
            }
            _ => {}
        }
    }
    while list.len() > KEPT {
        let i = list.iter().position(|t| t.ended.is_some()).unwrap_or(0);
        list.remove(i);
    }
}

/// Terminal `terminal`'s agent is gone: its tasks with it.
pub fn forget(terminal: &str) {
    if let Some(all) = TASKS.lock().unwrap().as_mut() {
        all.remove(terminal);
    }
}

fn running(t: &Task, now: i64) -> bool {
    t.ended.is_none() && (t.at == 0 || now - t.at < STALE_MS)
}

/// Own (owner request 2026-12-18, BUGS #622: "se terminar ele já apaga, n precisa ficar os mortos ali"): the tasks
/// listed: what runs, newest on top, and the one `opened`, which stays while it is read.
fn listed<'a>(list: &'a [Task], now: i64, opened: Option<&str>) -> Vec<&'a Task> {
    list.iter().rev().filter(|t| running(t, now) || opened == Some(t.id.as_str())).collect()
}

/// Own (owner request 2026-12-02, BUGS #489): terminal `terminal`'s tasks as the phone lists them under its
/// conversation: what runs, newest on top, each with its last 40 lines.
pub fn for_phone(terminal: &str) -> serde_json::Value {
    let list = TASKS.lock().unwrap().as_ref().and_then(|a| a.get(terminal).cloned()).unwrap_or_default();
    let now = now_ms();
    serde_json::Value::Array(listed(&list, now, None).into_iter().map(|t| {
        let text = match &t.file { Some(f) => tail(f), None => t.output.clone() };
        serde_json::json!({ "id": t.id, "kind": t.kind, "title": t.title, "running": running(t, now), "ended": t.ended,
            "elapsed": if t.at > 0 { elapsed(now - t.at) } else { String::new() }, "lines": last_lines(&text, 40) })
    }).collect())
}

/// Own (owner request 2026-12-02, BUGS #491): task `id` of terminal `terminal` stopped from the phone (its Parar), as
/// the tab's square stops it. False when it is not there.
pub fn stop_by_id(app: &mut App, terminal: &str, id: &str) -> bool {
    let task = TASKS.lock().unwrap().as_ref().and_then(|a| a.get(terminal)).and_then(|l| l.iter().find(|t| t.id == id).cloned());
    task.map(|t| stop(app, terminal, &t)).is_some()
}

/// The rects drawn last frame, taken.
pub fn drawn() -> Vec<Rect> {
    std::mem::take(&mut *DRAWN.lock().unwrap())
}

fn elapsed(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s < 60 { format!("{s}s") } else if s < 3600 { format!("{}m {:02}s", s / 60, s % 60) } else { format!("{}h {:02}m", s / 3600, s / 60 % 60) }
}

/// The tab of terminal `terminal` at the right edge of its card `r` (zoom `z`): nothing while it has no task running
/// and none is being read.
pub fn tab(app: &mut App, ui: &mut egui::Ui, terminal: &str, r: Rect, z: f32) {
    let list = TASKS.lock().unwrap().as_ref().and_then(|a| a.get(terminal).cloned()).unwrap_or_default();
    let now = now_ms();
    let live = list.iter().filter(|t| running(t, now)).count();
    let open_id = Id::NULL.with(("ork-tasks-open", terminal));
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let opened_id = Id::NULL.with(("ork-tasks-opened", terminal));
    let mut opened: Option<String> = ui.data(|d| d.get_temp(opened_id)).flatten();
    let shown = listed(&list, now, opened.as_deref().filter(|_| open));
    if shown.is_empty() {
        return;
    }
    // Over the cards drawn after this one (a card to its right would cover the panel), inside the canvas.
    let clip = ui.clip_rect();
    let mut over = ui.new_child(egui::UiBuilder::new().layer_id(egui::LayerId::new(egui::Order::Middle, Id::NULL.with(("ork-tasks-layer", terminal)))).max_rect(clip));
    over.set_clip_rect(clip);
    let ui = &over;
    let t = app.theme;
    let english = app.texts.english;
    let pick = move |pt: &'static str, en: &'static str| if english { en } else { pt };
    let (name_of, sub, shell, monitor) = (pick("Tarefas", "Tasks"), pick("Subagente", "Sub-agent"), pick("Shell em segundo plano", "Background shell"), pick("Monitor", "Monitor"));
    if live > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
    // Folded: a strip of 22 glued to the right edge, under the header, with the count of what runs.
    let strip = Rect::from_min_size(Pos2::new(r.right() - 1.0 * z, r.top() + 40.0 * z), Vec2::new(22.0 * z, 76.0 * z));
    if !open {
        let hit = ui.interact(strip, Id::NULL.with(("ork-tasks-tab", terminal)), Sense::click()).on_hover_text(format!("{name_of}: {live}"));
        let radius = egui::CornerRadius { nw: 0, sw: 0, ne: (8.0 * z) as u8, se: (8.0 * z) as u8 };
        ui.painter().rect(strip, radius, if hit.hovered() { t.accent.gamma_multiply(0.18) } else { t.bg }, Stroke::new(z, t.border), egui::StrokeKind::Inside);
        crate::ui::glyph(app, ui, "bot", Pos2::new(strip.center().x - 6.5 * z, strip.top() + 9.0 * z), 13.0 * z, t.accent);
        draw::text(ui, strip.center().x, strip.top() + 28.0 * z, 14.0 * z, &live.to_string(), sans(11.0 * z, 600.0), t.fg, Align2::CENTER_TOP, None);
        crate::ui::glyph(app, ui, "chevron-right", Pos2::new(strip.center().x - 6.0 * z, strip.bottom() - 20.0 * z), 12.0 * z, t.fg_muted);
        if hit.clicked() {
            open = true;
        }
        DRAWN.lock().unwrap().push(strip);
        ui.data_mut(|d| d.insert_temp(open_id, open));
        return;
    }
    // Open: a panel of 260 beside the card, 6 apart, as tall as the card.
    let panel = Rect::from_min_size(Pos2::new(r.right() + 6.0 * z, r.top()), Vec2::new(260.0 * z, r.height()));
    ui.interact(panel, Id::NULL.with(("ork-tasks-paper", terminal)), Sense::click());
    draw::rounded(ui, panel, 10.0 * z, t.bg, Stroke::new(z, t.border));
    let head = Rect::from_min_size(panel.min, Vec2::new(panel.width(), 36.0 * z));
    let close = ui.interact(head, Id::NULL.with(("ork-tasks-head", terminal)), Sense::click()).on_hover_text(pick("Recolher", "Fold"));
    crate::ui::glyph(app, ui, "bot", Pos2::new(panel.left() + 12.0 * z, head.center().y - 6.5 * z), 13.0 * z, t.accent);
    draw::text(ui, panel.left() + 32.0 * z, head.center().y - 8.0 * z, 16.0 * z, &format!("{name_of} · {live}"), sans(12.5 * z, 600.0), t.fg, Align2::LEFT_TOP, None);
    crate::ui::glyph(app, ui, "chevron-left", Pos2::new(panel.right() - 24.0 * z, head.center().y - 6.0 * z), 12.0 * z, if close.hovered() { t.fg } else { t.fg_muted });
    ui.painter().hline(panel.x_range().shrink(8.0 * z), head.bottom(), Stroke::new(z, t.border));
    let mut y = head.bottom() + 6.0 * z;
    // Own (BUGS #470): a row pressed opens what the task wrote (a shell's or a monitor's file, live; a sub-agent's
    // answer), with the file's own button.
    for task in shown {
        if y > panel.bottom() - 10.0 * z {
            break;
        }
        let on = running(task, now);
        let row = Rect::from_min_size(Pos2::new(panel.left() + 4.0 * z, y - 3.0 * z), Vec2::new(panel.width() - 8.0 * z, 38.0 * z));
        let hit = ui.interact(row, Id::NULL.with(("ork-tasks-row", terminal, &task.id)), Sense::click());
        let is_open = opened.as_deref() == Some(task.id.as_str());
        if hit.hovered() || is_open {
            ui.painter().rect_filled(row, 6.0 * z, t.fg.gamma_multiply(0.06));
        }
        if hit.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // Own (owner request 2026-12-01, BUGS #471: "um X também pra excluir e quadrado para parar"): the square stops it
        // while it runs, the X takes it off the list.
        let x_rect = Rect::from_center_size(Pos2::new(panel.right() - 18.0 * z, y + 10.0 * z), Vec2::splat(18.0 * z));
        let x_hit = ui.interact(x_rect, Id::NULL.with(("ork-tasks-x", terminal, &task.id)), Sense::click()).on_hover_text(pick("Tirar da lista", "Remove from the list"));
        let stop_rect = x_rect.translate(Vec2::new(-22.0 * z, 0.0));
        let stop_hit = on.then(|| {
            let tip = if task.background { pick("Parar (como o x do /tasks)", "Stop (as /tasks' x does)") } else { pick("Parar (interrompe o agente, Esc)", "Stop (interrupts the agent, Esc)") };
            ui.interact(stop_rect, Id::NULL.with(("ork-tasks-stop", terminal, &task.id)), Sense::click()).on_hover_text(tip)
        });
        if hit.hovered() || x_hit.hovered() || stop_hit.as_ref().is_some_and(|h| h.hovered()) {
            for (r, h) in [(x_rect, &x_hit)].into_iter().chain(stop_hit.as_ref().map(|h| (stop_rect, h))) {
                if h.hovered() {
                    ui.painter().rect_filled(r, 4.0 * z, t.fg.gamma_multiply(0.1));
                }
            }
            crate::ui::glyph(app, ui, "x", x_rect.center() - Vec2::splat(6.0 * z), 12.0 * z, if x_hit.hovered() { t.fg } else { t.fg_muted });
            if stop_hit.is_some() {
                let red = if stop_hit.as_ref().is_some_and(|h| h.hovered()) { t.destructive } else { t.fg_muted };
                crate::ui::glyph(app, ui, "square", stop_rect.center() - Vec2::splat(6.0 * z), 12.0 * z, red);
            }
        }
        if x_hit.clicked() {
            dismiss(terminal, &task.id);
        } else if stop_hit.as_ref().is_some_and(|h| h.clicked()) {
            stop(app, terminal, task);
        } else if hit.clicked() {
            opened = if is_open { None } else { Some(task.id.clone()) };
        }
        let (glyph, kind) = match task.kind { "agent" => ("bot", sub), "shell" => ("square-terminal", shell), _ => ("eye", monitor) };
        let ink = if on { t.fg } else { t.fg_muted };
        crate::ui::glyph(app, ui, glyph, Pos2::new(panel.left() + 12.0 * z, y + 4.0 * z), 13.0 * z, if on { t.accent } else { t.fg_muted });
        let w = panel.width() - 32.0 * z - 24.0 * z;
        draw::text(ui, panel.left() + 32.0 * z, y + 1.0 * z, 16.0 * z, &task.title, sans(12.0 * z, 500.0), ink, Align2::LEFT_TOP, Some(w));
        let state = match &task.ended {
            None if task.at > 0 => elapsed(now - task.at),
            None => pick("rodando", "running").to_owned(),
            Some(s) if s == "completed" => pick("concluído", "done").to_owned(),
            Some(s) if s == "killed" => pick("parado", "stopped").to_owned(),
            Some(s) if s == "stopping" => pick("parando…", "stopping…").to_owned(),
            Some(s) => s.clone(),
        };
        draw::text(ui, panel.left() + 32.0 * z, y + 18.0 * z, 14.0 * z, &format!("{kind} · {state}"), sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(w));
        if on && !(hit.hovered() || x_hit.hovered() || stop_hit.as_ref().is_some_and(|h| h.hovered())) {
            let pulse = (ui.input(|i| i.time) * 2.0).sin().abs() as f32;
            ui.painter().circle_filled(Pos2::new(panel.right() - 14.0 * z, y + 10.0 * z), 3.5 * z, t.accent.gamma_multiply(0.4 + 0.6 * pulse));
        }
        y += 40.0 * z;
    }
    // Own (owner request 2026-12-02, BUGS #485): the task pressed shows what it wrote over the terminal itself (its
    // screen's place, under the card's header), as much as fits; a press anywhere but its file's button closes it.
    if let Some(task) = opened.as_deref().and_then(|o| list.iter().find(|t| t.id == o)) {
        let on = running(task, now);
        let sheet = Rect::from_min_max(Pos2::new(r.left(), r.top() + 28.0 * z), Pos2::new(r.right(), r.bottom() - 16.25 * z));
        ui.painter().rect_filled(sheet, 0.0, t.terminal_paper);
        let (glyph, kind) = match task.kind { "agent" => ("bot", sub), "shell" => ("square-terminal", shell), _ => ("eye", monitor) };
        crate::ui::glyph(app, ui, glyph, Pos2::new(sheet.left() + 12.0 * z, sheet.top() + 11.0 * z), 13.0 * z, t.accent);
        draw::text(ui, sheet.left() + 32.0 * z, sheet.top() + 9.0 * z, 16.0 * z, &format!("{kind} · {}", task.title), sans(12.0 * z, 600.0), t.fg, Align2::LEFT_TOP, Some(sheet.width() - 44.0 * z));
        ui.painter().hline(sheet.x_range().shrink(10.0 * z), sheet.top() + 34.0 * z, Stroke::new(z, t.border));
        let lh = 15.0 * z;
        let file_row = if task.file.is_some() { 26.0 * z } else { 0.0 };
        let room = ((sheet.height() - 46.0 * z - file_row) / lh).max(1.0) as usize;
        // Own (BUGS #499): a sub-agent shows its whole conversation, its newest at the bottom, the wheel going back.
        let convo = (task.kind == "agent").then(|| conversation(terminal, &task.id)).flatten().filter(|rows| !rows.is_empty());
        let mut lines: Vec<(String, egui::Color32)> = match convo {
            Some(rows) => {
                let per = ((sheet.width() - 24.0 * z) / draw::width(ui, "M", mono(12.0 * z)).max(1.0)) as usize;
                let mut all = vec![];
                for (text, kind) in rows {
                    let (lead, ink) = match kind { 1 => ("› ", t.accent), 2 => ("• ", t.fg_muted), _ => ("", t.fg) };
                    all.extend(wrap(&format!("{lead}{text}"), per).into_iter().map(|l| (l, ink)));
                    all.push((String::new(), t.fg));
                }
                let back_id = Id::NULL.with(("ork-tasks-back", terminal, &task.id));
                let mut back: f32 = ui.data(|d| d.get_temp(back_id)).unwrap_or(0.0);
                if ui.rect_contains_pointer(sheet) {
                    back += ui.input(|i| i.smooth_scroll_delta.y) / lh;
                }
                back = back.clamp(0.0, all.len().saturating_sub(room) as f32);
                ui.data_mut(|d| d.insert_temp(back_id, back));
                let end = all.len() - back as usize;
                all.drain(end..);
                all.drain(..end.saturating_sub(room));
                all
            }
            None => {
                let text = match &task.file { Some(f) => tail(f), None => task.output.clone() };
                last_lines(&text, room).into_iter().map(|l| (l, t.fg)).collect()
            }
        };
        if lines.is_empty() {
            let none = if task.kind == "agent" { pick("O subagente responde quando terminar.", "The sub-agent answers when it ends.") } else { pick("Nada escrito ainda.", "Nothing written yet.") };
            lines.push((none.to_owned(), t.fg));
        }
        for (i, (line, ink)) in lines.iter().enumerate() {
            draw::text(ui, sheet.left() + 12.0 * z, sheet.top() + 42.0 * z + i as f32 * lh, lh, line, mono(12.0 * z), *ink, Align2::LEFT_TOP, Some(sheet.width() - 24.0 * z));
        }
        let mut on_file = false;
        if let Some(f) = &task.file {
            let button = Rect::from_min_size(Pos2::new(sheet.left() + 12.0 * z, sheet.bottom() - 22.0 * z), Vec2::new(sheet.width() - 24.0 * z, 18.0 * z));
            let b = ui.interact(button, Id::NULL.with(("ork-tasks-file", terminal, &task.id)), Sense::click()).on_hover_text(f.as_str());
            on_file = b.hovered();
            draw::text(ui, button.left(), button.top() + 2.0 * z, 14.0 * z, pick("Abrir arquivo de saída", "Open the output file"), sans(10.5 * z, 500.0), if b.hovered() { t.fg } else { t.accent }, Align2::LEFT_TOP, None);
            if b.clicked() {
                let _ = crate::desktop_host::open_as_person(f);
            }
        }
        ui.interact(sheet, Id::NULL.with(("ork-tasks-sheet", terminal)), Sense::click());
        if on {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten());
        if pressed.is_some_and(|p| !on_file && !panel.contains(p)) {
            opened = None;
        }
        DRAWN.lock().unwrap().push(sheet);
    }
    ui.data_mut(|d| d.insert_temp(opened_id, opened));
    if close.clicked() {
        open = false;
    }
    DRAWN.lock().unwrap().push(panel);
    ui.data_mut(|d| d.insert_temp(open_id, open));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUGS #468: a sub-agent ends with its answer; a shell left running and a monitor with their notice.
    #[test]
    fn tasks_run_until_their_end_is_heard() {
        let task = |id: &str, kind: &'static str, background: bool| Heard::Task { id: id.into(), kind, title: id.into(), background, at: 0, command: String::new() };
        let mut list = vec![];
        apply(&mut list, &[task("a", "agent", false), task("s", "shell", true), task("m", "monitor", true)]);
        apply(&mut list, &[Heard::Output { id: "a".into(), text: String::new() }, Heard::Output { id: "s".into(), text: "started".into() }]);
        let ended: Vec<Option<&str>> = list.iter().map(|t| t.ended.as_deref()).collect();
        assert_eq!(ended, [Some("completed"), None, None]);
        apply(&mut list, &[Heard::Finished { id: "s".into(), status: "killed".into() }]);
        assert_eq!(list[1].ended.as_deref(), Some("killed"));
        // BUGS #493: a sub-agent Claude Code put in the background runs on after its call's answer.
        apply(&mut list, &[task("b", "agent", false), Heard::Output { id: "b".into(), text: "Async agent launched successfully.
agentId: x1".into() }]);
        assert!(list[3].background && list[3].ended.is_none() && list[3].task_id.as_deref() == Some("x1"));
        apply(&mut list, &[Heard::Finished { id: "b".into(), status: "completed".into() }]);
        assert_eq!(list[3].ended.as_deref(), Some("completed"));
        // BUGS #470: the file a shell's answer names is kept for its live output.
        assert_eq!(output_file("Command running in background with ID: b1. Output is being written to: C:\\T\\tasks\\b1.output"), Some("C:\\T\\tasks\\b1.output".into()));
        assert_eq!(output_file("<output-file>/tmp/tasks/b2.output</output-file>"), Some("/tmp/tasks/b2.output".into()));
        assert_eq!(output_file("no file here.output"), None);
        // BUGS #471: the id the agent stops it by.
        assert_eq!(task_ref("Command running in background with ID: bzeuiy7d2. Output is being written to: x"), Some("bzeuiy7d2".into()));
        assert_eq!(task_ref("Async agent launched. agentId: a1b2-c3"), Some("a1b2-c3".into()));
        assert_eq!(task_ref("ok"), None);
        // BUGS #513: ended by the task's own id (a monitor's expiry, a TaskStop).
        assert_eq!(task_ref("Monitor started (task bt02j7wvu, expires in 30m)"), Some("bt02j7wvu".into()));
        apply(&mut list, &[Heard::Output { id: "m".into(), text: "Monitor started (task bt02j7wvu, expires in 5m)".into() }, Heard::Finished { id: "bt02j7wvu".into(), status: "expired".into() }]);
        assert_eq!(list[2].ended.as_deref(), Some("expired"));
        // BUGS #622: what ended leaves the list; the one being read stays until it is closed.
        apply(&mut list, &[task("r", "shell", true)]);
        let ids = |opened| listed(&list, now_ms(), opened).iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(None), ["r"]);
        assert_eq!(ids(Some("b")), ["r", "b"]);
        assert_eq!(last_lines("a\nb\nc\n\n", 2), ["b", "c"]);
        assert!(running(&Task { ended: None, ..list[2].clone() }, now_ms()));
        assert!(!running(&Task { at: now_ms() - STALE_MS - 1, ended: None, ..list[2].clone() }, now_ms()), "one never ended, 6 h on, is no longer running");
        apply(&mut list, &[Heard::Cleared("s".into())]);
        // BUGS #530: the row `/tasks` has selected, read from the screen while it is open.
        let screen = |s: &str| s.lines().map(str::to_owned).collect::<Vec<_>>();
        let open = screen("● Monitor event: Background ping\n────\n Background\n 1 shell, 1 monitor\n\n   Shells\n   ● Ping loopback 900 times   running\n ❯ ● sleep 900   running\n\n ↑/↓ to navigate · x to stop · Enter to view · Esc to close\n────\n❯ \n");
        assert_eq!(selected_row(&open).as_deref(), Some("❯ ● sleep 900   running"));
        assert_eq!(selected_row(&screen("❯ run the tests\n● Done.\n────\n❯ \n")), None, "the prompt's ❯ is no row");
        assert!(list.is_empty());
    }

    /// A real Claude Code transcript replayed through the tab: `ORK_TRANSCRIPT=<file.jsonl> cargo test ... -- --ignored
    /// --nocapture replays_a_transcript`; prints each task as the tab has it.
    #[test]
    #[ignore]
    fn replays_a_transcript() {
        let text = std::fs::read_to_string(std::env::var("ORK_TRANSCRIPT").unwrap()).unwrap();
        let mut list = vec![];
        for line in text.lines().filter_map(|l| serde_json::from_str(l).ok()) {
            apply(&mut list, &ork_desktop::transcript::claude(&line));
        }
        let session = std::path::PathBuf::from(std::env::var("ORK_TRANSCRIPT").unwrap());
        SESSIONS.lock().unwrap().get_or_insert_with(HashMap::new).insert("T".into(), session);
        for t in &list {
            println!("{} {} bg={} ended={:?} task_id={:?} {}", t.id, t.kind, t.background, t.ended, t.task_id, t.title);
            // BUGS #499: the conversation the tab shows when the sub-agent is pressed.
            for (text, kind) in conversation("T", &t.id).unwrap_or_default().iter().take(6) {
                println!("  [{kind}] {}", text.chars().take(100).collect::<String>().replace('\n', " "));
            }
        }
    }

    /// BUGS #499: a sub-agent's file is found by the call id in the `.meta.json` beside it, and read though every line of
    /// it is on the side chain.
    #[test]
    fn a_sub_agent_shows_its_own_conversation() {
        let dir = std::env::temp_dir().join(format!("ork-tasks-499-{}", std::process::id()));
        let subs = dir.join("s1").join("subagents");
        std::fs::create_dir_all(&subs).unwrap();
        std::fs::write(subs.join("agent-x1.meta.json"), r#"{"agentType":"Explore","toolUseId":"toolu_1"}"#).unwrap();
        let lines = [
            r#"{"type":"user","isSidechain":true,"message":{"role":"user","content":"find the lane"}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"t1","name":"Grep","input":{"pattern":"lane"}}]}}"#,
            r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"text","text":"Found it."}],"stop_reason":"end_turn"}}"#,
        ];
        std::fs::write(subs.join("agent-x1.jsonl"), lines.join("\n")).unwrap();
        heard("T499", Some(&dir.join("s1.jsonl")), &[]);
        let rows = conversation("T499", "toolu_1").unwrap();
        assert_eq!(rows.iter().map(|r| r.1).collect::<Vec<_>>(), [1, 0, 2, 0]);
        assert_eq!((rows[0].0.as_str(), rows[3].0.as_str()), ("find the lane", "Found it."));
        assert!(conversation("T499", "toolu_2").is_none(), "another call has no file");
        assert_eq!(wrap("abcdefghij\n\nxy", 8), ["abcdefgh", "ij", "", "xy"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
