// Own (owner request 2026-12-01, BUGS #468): what an agent terminal leaves running: its sub-agents, the shells it left
// in the background and its monitors, read from the agent's own transcript (desktop_host.rs `watch_chats`, Heard::Task
// and Heard::Finished), shown in a tab glued to the card's right edge: folded while nothing is opened, a panel beside
// the card (as a band's) listing them when pressed.
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Vec2};
use ork_desktop::transcript::Heard;
use std::collections::HashMap;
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

/// What terminal `terminal`'s transcript said: its tasks begun and ended (a new conversation starts them over).
pub fn heard(terminal: &str, said: &[Heard]) {
    let mut all = TASKS.lock().unwrap();
    let list = all.get_or_insert_with(HashMap::new).entry(terminal.to_owned()).or_default();
    apply(list, said);
}

fn apply(list: &mut Vec<Task>, said: &[Heard]) {
    for h in said {
        match h {
            Heard::Cleared => list.clear(),
            Heard::Task { id, kind, title, background, at } if !list.iter().any(|t| t.id == *id) => {
                list.push(Task { id: id.clone(), kind, title: title.clone(), background: *background, at: *at, ended: None });
            }
            Heard::Output { id, .. } => {
                if let Some(t) = list.iter_mut().find(|t| t.id == *id && !t.background) {
                    t.ended.get_or_insert_with(|| "completed".into());
                }
            }
            Heard::Finished { id, status } => {
                if let Some(t) = list.iter_mut().find(|t| t.id == *id) {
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

/// The rects drawn last frame, taken.
pub fn drawn() -> Vec<Rect> {
    std::mem::take(&mut *DRAWN.lock().unwrap())
}

fn elapsed(ms: i64) -> String {
    let s = (ms / 1000).max(0);
    if s < 60 { format!("{s}s") } else if s < 3600 { format!("{}m {:02}s", s / 60, s % 60) } else { format!("{}h {:02}m", s / 3600, s / 60 % 60) }
}

/// The tab of terminal `terminal` at the right edge of its card `r` (zoom `z`): nothing while it has no task running
/// and its panel is closed.
pub fn tab(app: &mut App, ui: &mut egui::Ui, terminal: &str, r: Rect, z: f32) {
    let list = TASKS.lock().unwrap().as_ref().and_then(|a| a.get(terminal).cloned()).unwrap_or_default();
    let now = now_ms();
    let live = list.iter().filter(|t| running(t, now)).count();
    let open_id = Id::NULL.with(("ork-tasks-open", terminal));
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    if list.is_empty() || (live == 0 && !open) {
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
    // What runs first, newest on top; then what ended.
    let mut shown: Vec<&Task> = list.iter().rev().filter(|t| running(t, now)).collect();
    shown.extend(list.iter().rev().filter(|t| !running(t, now)));
    for task in shown {
        if y > panel.bottom() - 10.0 * z {
            break;
        }
        let on = running(task, now);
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
            Some(s) => s.clone(),
        };
        draw::text(ui, panel.left() + 32.0 * z, y + 18.0 * z, 14.0 * z, &format!("{kind} · {state}"), sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(w));
        if on {
            let pulse = (ui.input(|i| i.time) * 2.0).sin().abs() as f32;
            ui.painter().circle_filled(Pos2::new(panel.right() - 14.0 * z, y + 10.0 * z), 3.5 * z, t.accent.gamma_multiply(0.4 + 0.6 * pulse));
        }
        y += 40.0 * z;
    }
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
        let task = |id: &str, kind: &'static str, background: bool| Heard::Task { id: id.into(), kind, title: id.into(), background, at: 0 };
        let mut list = vec![];
        apply(&mut list, &[task("a", "agent", false), task("s", "shell", true), task("m", "monitor", true)]);
        apply(&mut list, &[Heard::Output { id: "a".into(), text: String::new() }, Heard::Output { id: "s".into(), text: "started".into() }]);
        let ended: Vec<Option<&str>> = list.iter().map(|t| t.ended.as_deref()).collect();
        assert_eq!(ended, [Some("completed"), None, None]);
        apply(&mut list, &[Heard::Finished { id: "s".into(), status: "killed".into() }]);
        assert_eq!(list[1].ended.as_deref(), Some("killed"));
        assert!(running(&list[2], now_ms()));
        assert!(!running(&Task { at: now_ms() - STALE_MS - 1, ..list[2].clone() }, now_ms()), "one never ended, 6 h on, is no longer running");
        apply(&mut list, &[Heard::Cleared]);
        assert!(list.is_empty());
    }
}
