//! Own (owner request 2026-12-28, BUGS #669: "todo terminal agora já é maestro … modo manual ou automático … se não ele
//! abre um popup pedindo confirmação de abrir terminal"): what the terminals in manual mode ask to open. The command
//! waits on the core's thread (`wait`, called by desktop_host.rs); the person answers on the popup here (`show`), on the
//! phone (wire.rs: the terminal's question) or on another computer with the workspace open (coop/mod.rs `cells`, `act`).
use crate::App;
use crate::cards::tools::pick;
use crate::dialog;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Stroke, Vec2};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer { Open, Always, No }

impl Answer {
    pub const ALL: [Answer; 3] = [Answer::Open, Answer::Always, Answer::No];
    fn word(self) -> &'static str { match self { Answer::Open => "open", Answer::Always => "always", Answer::No => "no" } }
    pub fn label(self, app: &App) -> &'static str {
        match self {
            Answer::Open => pick(app, "Abrir", "Open"),
            Answer::Always => pick(app, "Abrir e deixar no automático", "Open and stay automatic"),
            Answer::No => pick(app, "Recusar", "Refuse"),
        }
    }
}

struct Ask { n: u64, terminal: String, what: Value, tell: Sender<Answer> }
static ASKS: Mutex<Vec<Ask>> = Mutex::new(vec![]);

/// The person is asked and waited for up to `limit`; `shown` runs once the ask can be seen. None: nobody answered.
pub fn wait(terminal: &str, mut what: Value, limit: Duration, shown: impl FnOnce()) -> Option<Answer> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    what["n"] = json!(n);
    let (tell, told) = channel();
    {
        let mut asks = ASKS.lock().unwrap();
        // The same command sent again takes the place of the one its terminal gave up on.
        asks.retain(|a| a.terminal != terminal || a.what["name"] != what["name"]);
        asks.push(Ask { n, terminal: terminal.to_owned(), what, tell });
    }
    shown();
    let answer = told.recv_timeout(limit).ok();
    ASKS.lock().unwrap().retain(|a| a.n != n);
    answer
}

/// The first thing `terminal`, which runs here, asks to open.
fn of(terminal: &str) -> Option<Value> { ASKS.lock().unwrap().iter().find(|a| a.terminal == terminal).map(|a| a.what.clone()) }

/// The same for another computer: without the command line and the folder, which it is never told (coop/policy.rs).
pub fn shared(terminal: &str) -> Option<Value> {
    let what = of(terminal)?;
    let program = what["command"].as_str().unwrap_or_default().split_whitespace().next().unwrap_or_default().rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
    Some(json!({ "n": what["n"], "name": what["name"], "preset": what["preset"], "role": what["role"], "replace": what["replace"], "program": program }))
}

/// `said`: [an `Answer`'s word, the ask it answers]. An ask already answered, or of another terminal, is not there.
pub fn told(terminal: &str, said: &Value) {
    let Some(answer) = Answer::ALL.into_iter().find(|a| said[0] == a.word()) else { return };
    let mut asks = ASKS.lock().unwrap();
    if let Some(i) = asks.iter().position(|a| a.terminal == terminal && said[1] == a.n) {
        let _ = asks.remove(i).tell.send(answer);
    }
}

/// An ask the person sees: its terminal and workspace (of here or of another computer) and what is to be opened.
pub struct Pending { pub terminal: String, workspace: String, who: String, host: Option<String>, what: Value }

pub fn pending(app: &App) -> Vec<Pending> {
    let mut list: Vec<(String, Value)> = ASKS.lock().unwrap().iter().map(|a| (a.terminal.clone(), a.what.clone())).collect();
    list.extend(crate::coop::recruits());
    list.into_iter().filter_map(|(terminal, what)| {
        let (w, t) = app.store.state.workspaces.iter().find_map(|w| Some((w, w["nodes"].as_array()?.iter().map(|n| &n["content"]["terminal"]).find(|t| t["id"] == terminal.as_str())?)))?;
        // Another computer's: only while its workspace is open here and this one may answer.
        let caps = &w["coop"]["caps"];
        let may = crate::coop::remote(w).is_none() || w["coop"]["online"] == true && w["coop"]["opened"] == true && (caps["terminals"] == true || caps["total"] == true);
        may.then(|| Pending { terminal, workspace: w["id"].as_str().unwrap_or_default().to_owned(), who: t["name"].as_str().unwrap_or("Terminal").to_owned(), host: crate::coop::remote(w).map(str::to_owned), what })
    }).collect()
}

impl Pending {
    pub fn title(&self, app: &App) -> String {
        let (who, name) = (&self.who, self.what["name"].as_str().unwrap_or_default());
        match self.what["replace"].as_str() {
            Some(old) if app.texts.english => format!("{who} wants to restart {old} with another program"),
            Some(old) => format!("{who} quer reiniciar {old} com outro programa"),
            None if app.texts.english => format!("{who} wants to open the terminal {name}"),
            None => format!("{who} quer abrir o terminal {name}"),
        }
    }
    /// What it runs: the command line (another computer's: its program), then the preset, the role and the folder.
    pub fn details(&self, app: &App) -> (String, String) {
        let s = |k: &str| self.what[k].as_str().filter(|v| !v.trim().is_empty());
        let runs = s("command").or(s("program")).unwrap_or(pick(app, "shell", "shell")).to_owned();
        let role = s("role").map(|r| format!("{} {r}", pick(app, "responsabilidade", "role")));
        let host = self.host.as_ref().map(|h| format!("{} {h}", pick(app, "em", "on")));
        (runs, [s("preset").map(str::to_owned), role, s("dir").map(str::to_owned), host].into_iter().flatten().collect::<Vec<_>>().join(" · "))
    }
    pub fn answer(&self, answer: Answer) {
        let said = json!([answer.word(), self.what["n"]]);
        match &self.host {
            Some(_) => if let Some(host) = crate::coop::of(&self.terminal) { host.act(&self.workspace, &self.terminal, json!({ "recruit": said })); },
            None => told(&self.terminal, &said),
        }
    }
}

/// The popup, at the top of the canvas' middle: it takes neither the keyboard nor the rest of the window, and only its
/// buttons close it (a press meant for the canvas answers nothing).
pub fn show(app: &mut App, ui: &egui::Ui, main: Rect) {
    let list = pending(app);
    let Some(p) = list.first() else { return };
    let t = app.theme;
    let width = 460.0_f32.min(main.width() - 24.0);
    let inner = width - 32.0;
    let title = dialog::wrap(ui, &p.title(app), sans(13.0, 600.0), inner - 24.0);
    let (runs, more) = p.details(app);
    // The whole command: what is agreed to is what is read.
    let runs = dialog::wrap(ui, &runs, mono(11.5), inner - 20.0);
    let more = if more.is_empty() { vec![] } else { dialog::wrap(ui, &more, sans(11.375, 400.0), inner) };
    let shown = runs.len().min(8);
    let height = 16.0 + title.len() as f32 * 19.0 + 10.0 + shown as f32 * 16.0 + 14.0 + if more.is_empty() { 0.0 } else { 8.0 + more.len() as f32 * 16.0 } + 14.0 + 30.0 + 16.0;
    let rect = Rect::from_min_size(Pos2::new(main.center().x - width / 2.0, main.top() + 64.0), Vec2::new(width, height));
    let mut said = None;
    egui::Area::new(Id::unique("ork-recruit")).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        // Presses on its paper stay here.
        ui.interact(rect, Id::unique("ork-recruit-paper"), egui::Sense::click_and_drag());
        crate::cards::tools::shadow(ui.painter(), rect, 14.0, 8.0, 26.0, 0.0, Color32::from_black_alpha(if t.dark { 120 } else { 60 }));
        draw::rounded(ui, rect, 14.0, t.bg_elevated, Stroke::new(1.0, t.border_strong));
        let (x, mut y) = (rect.left() + 16.0, rect.top() + 16.0);
        app.glyphs.paint(ui, "terminal-window", Pos2::new(x, y + 1.0), 16.0, 2.0, t.accent);
        for line in &title {
            draw::text(ui, x + 24.0, y, 19.0, line, sans(13.0, 600.0), t.fg, Align2::LEFT_TOP, None);
            y += 19.0;
        }
        y += 10.0;
        let paper = Rect::from_min_size(Pos2::new(x, y), Vec2::new(inner, shown as f32 * 16.0 + 14.0));
        draw::rounded(ui, paper, 8.0, t.bg_active, Stroke::NONE);
        for (i, line) in runs.iter().take(shown).enumerate() {
            let cut = i + 1 == shown && runs.len() > shown;
            draw::text(ui, x + 10.0, y + 7.0 + i as f32 * 16.0, 16.0, &if cut { format!("{line}…") } else { line.clone() }, mono(11.5), t.fg, Align2::LEFT_TOP, None);
        }
        y = paper.bottom();
        if !more.is_empty() {
            y += 8.0;
            for line in &more {
                draw::text(ui, x, y, 16.0, line, sans(11.375, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
                y += 16.0;
            }
        }
        y += 14.0;
        let mut right = rect.right() - 16.0;
        for answer in Answer::ALL {
            let label = answer.label(app);
            let w = draw::width(ui, label, sans(12.0, 500.0)) + 26.0;
            let r = Rect::from_min_size(Pos2::new(right - w, y), Vec2::new(w, 30.0));
            let (fill, border, ink) = if answer == Answer::Open { (t.accent, None, Color32::WHITE) } else { (t.bg_active, Some(t.border), t.fg) };
            if dialog::button(ui, Id::unique(("ork-recruit", answer.word())), r, 8.0, fill, border, label, sans(12.0, 500.0), ink, true).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                said = Some(answer);
            }
            right -= w + 8.0;
        }
        if list.len() > 1 {
            draw::text(ui, x, y + 7.0, 16.0, &format!("1 {} {}", pick(app, "de", "of"), list.len()), sans(11.375, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        }
    });
    if let Some(answer) = said {
        p.answer(answer);
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ask_waits_for_its_own_answer_and_the_same_one_sent_again_replaces_it() {
        let ask = |name: &'static str, ms| std::thread::spawn(move || wait("T-ask", json!({ "name": name, "command": "C:\\x\\claude.exe --key SEGREDO", "dir": "C:\\casa" }), Duration::from_millis(ms), || {}));
        let there = |name: &str| { for _ in 0..200 { if let Some(w) = of("T-ask").filter(|w| w["name"] == name) { return w; } std::thread::sleep(Duration::from_millis(5)); } panic!("{name} never came") };
        let first = ask("Um", 5000);
        let old = there("Um")["n"].clone();
        let again = ask("Um", 5000);
        assert_eq!(first.join().unwrap(), None, "given up on");
        let now = there("Um")["n"].clone();
        assert_ne!(old, now);
        for wrong in [json!(["open", old]), json!(["sim", now]), json!(null), json!(["open"])] { told("T-ask", &wrong); }
        told("another", &json!(["open", now]));
        let shown = shared("T-ask").unwrap();
        assert!(shown["program"] == "claude.exe" && !shown.to_string().contains("SEGREDO") && !shown.to_string().contains("casa"));
        told("T-ask", &json!(["always", now]));
        assert_eq!(again.join().unwrap(), Some(Answer::Always));
        assert_eq!(ask("Dois", 30).join().unwrap(), None, "nobody answered");
        assert_eq!(of("T-ask"), None);
    }
}
