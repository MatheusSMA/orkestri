// Own (owner request 2026-11-29, BUGS #395): "Nó de custo de tokens: tokens, custo e contexto usado em cima de cada
// terminal (extensão ativável)". With an extension that unlocks `tokenMeter` (orkestri.token-meter), the chat watch
// (desktop_host.rs `watch_chats`) reads every agent terminal's transcript and hands its tokens here; each terminal card
// then wears a small pill over its top edge: tokens, cost, the context in use. Claude Code's cost by Anthropic's API
// prices (cached 2026-11-03, the claude-api skill's table); a Codex terminal shows tokens and context only.
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Vec2};
use ork_desktop::transcript::Tokens;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static ON: AtomicBool = AtomicBool::new(false);
static METERS: Mutex<Option<HashMap<String, Meter>>> = Mutex::new(None);
/// Own (owner request 2026-11-29, BUGS #408: "se clicar na conexão ... mostra o quanto gastou passando por ali nas
/// chamadas"): per link, what the terminals asked through it spent answering: from the ask (core.transferActive from one
/// end) to the reply back, every answer the asked terminal's transcript counts goes to that link too.
static LINKS: Mutex<Option<(HashMap<String, Spent>, HashMap<String, String>)>> = Mutex::new(None);

/// What went through a link: the asks, their tokens and (Claude models) their cost.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Spent {
    pub calls: u32,
    pub tokens: u64,
    pub cost: f64,
}

/// Terminal `to` was asked through link `link`: what it spends from now goes to the link too.
pub fn asked(to: &str, link: &str) {
    let mut l = LINKS.lock().unwrap();
    let (spent, asked) = l.get_or_insert_with(Default::default);
    spent.entry(link.to_owned()).or_default().calls += 1;
    asked.insert(to.to_owned(), link.to_owned());
}

/// Terminal `from` replied: what it spends next is its own.
pub fn answered(from: &str) {
    if let Some((_, asked)) = LINKS.lock().unwrap().as_mut() {
        asked.remove(from);
    }
}

pub fn spent(link: &str) -> Option<Spent> {
    LINKS.lock().unwrap().as_ref()?.0.get(link).copied()
}

fn tokens(m: &Meter) -> u64 {
    m.input + m.cache_write + m.cache_read + m.output
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Meter {
    pub model: String,
    pub effort: String,
    pub input: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub output: u64,
    pub context: u64,
    pub window: u64,
    /// The answers counted (Claude Code writes one answer on several lines).
    seen: Vec<String>,
}

/// Whether some enabled extension unlocks the meter (set by the frame, read by the chat watch).
pub fn on() -> bool {
    ON.load(Relaxed)
}

pub fn set_on(on: bool) {
    ON.store(on, Relaxed);
}

/// A new conversation of terminal `id` (/clear, a session resumed): its meter starts again.
pub fn clear(id: &str) {
    METERS.lock().unwrap().get_or_insert_with(HashMap::new).remove(id);
}

pub fn record(id: &str, t: &Tokens) {
    let mut all = METERS.lock().unwrap();
    let m = all.get_or_insert_with(HashMap::new).entry(id.to_owned()).or_default();
    let before = (tokens(m), cost(m).unwrap_or(0.0));
    add(m, t);
    let mut l = LINKS.lock().unwrap();
    if let Some((spent, asked)) = l.as_mut()
        && let Some(s) = asked.get(id).and_then(|link| spent.get_mut(link))
    {
        s.tokens += tokens(m).saturating_sub(before.0);
        s.cost += (cost(m).unwrap_or(0.0) - before.1).max(0.0);
    }
}

fn add(m: &mut Meter, t: &Tokens) {
    if !t.model.is_empty() {
        m.model = t.model.clone();
    }
    if !t.effort.is_empty() {
        m.effort = t.effort.clone();
    }
    if t.total {
        (m.input, m.cache_read, m.output) = (t.input, t.cache_read, t.output);
    } else if t.input + t.cache_write + t.cache_read + t.output > 0 {
        if !t.id.is_empty() && m.seen.contains(&t.id) {
            return;
        }
        m.seen.push(t.id.clone());
        m.input += t.input;
        m.cache_write += t.cache_write;
        m.cache_read += t.cache_read;
        m.output += t.output;
    }
    if t.context > 0 {
        m.context = t.context;
    }
    if t.window > 0 {
        m.window = t.window;
    }
}

/// Own (BUGS #520): a model or effort just picked shows at once (the next answer says the model's full name).
pub fn picked(id: &str, model: Option<&str>, effort: Option<&str>) {
    let mut all = METERS.lock().unwrap();
    let m = all.get_or_insert_with(HashMap::new).entry(id.to_owned()).or_default();
    if let Some(model) = model { m.model = model.to_owned(); }
    if let Some(effort) = effort { m.effort = effort.to_owned(); }
}

pub fn of(id: &str) -> Option<Meter> {
    METERS.lock().unwrap().as_ref()?.get(id).cloned()
}

/// $ per million tokens: (input, output, cache read) of a Claude model; cache writes are 1.25 × input.
fn price(model: &str) -> Option<(f64, f64, f64)> {
    let m = model.to_ascii_lowercase();
    let table: [(&str, (f64, f64, f64)); 14] = [
        ("fable-5-2", (8.0, 40.0, 0.20)), ("mythos-5-2", (8.0, 40.0, 0.20)), ("fable-5-1", (10.0, 50.0, 1.0)), ("mythos-5-1", (10.0, 50.0, 1.0)),
        ("fable-5", (10.0, 50.0, 1.0)), ("opus-5-5", (4.0, 20.0, 0.20)), ("opus-5", (5.0, 25.0, 0.5)), ("opus-4", (5.0, 25.0, 0.5)),
        ("sonnet-5-5", (2.0, 10.0, 0.10)), ("sonnet-5", (2.0, 10.0, 0.2)), ("sonnet-4", (3.0, 15.0, 0.3)), ("haiku-5-5", (0.10, 0.50, 0.01)),
        ("haiku-4", (1.0, 5.0, 0.1)), ("haiku", (1.0, 5.0, 0.1)),
    ];
    table.iter().find(|(k, _)| m.contains(k)).map(|(_, p)| *p)
}

/// What the meter's tokens cost, in dollars, when its model's price is known.
pub fn cost(m: &Meter) -> Option<f64> {
    let (i, o, r) = price(&m.model)?;
    Some((m.input as f64 * i + m.cache_write as f64 * i * 1.25 + m.cache_read as f64 * r + m.output as f64 * o) / 1e6)
}

/// The context window: the transcript's, else 200K for Claude Haiku 4.x, else 1M (every current Claude model).
fn window(m: &Meter) -> u64 {
    if m.window > 0 { m.window } else if m.model.contains("haiku-4") { 200_000 } else { 1_000_000 }
}

pub fn short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}

/// The pill over terminal card `rect` (its top edge, left): tokens · cost · context, with the context as a thin bar.
pub fn paint(app: &mut crate::App, ui: &egui::Ui, id: &str, rect: Rect, z: f32) {
    let Some(m) = of(id) else { return };
    let t = app.theme;
    let total = m.input + m.cache_write + m.cache_read + m.output;
    let share = (m.context as f32 / window(&m) as f32).clamp(0.0, 1.0);
    let mut text = format!("{} tok", short(total));
    if let Some(c) = cost(&m) {
        text += &format!("  ·  ${c:.2}");
    }
    text += &format!("  ·  {:.0}% ctx", share * 100.0);
    let font = crate::draw::sans(11.0 * z, 600.0);
    let w = crate::draw::width(ui, &text, font) + 34.0 * z;
    let pill = Rect::from_min_size(Pos2::new(rect.left(), rect.top() - 26.0 * z), Vec2::new(w, 22.0 * z));
    crate::draw::rounded(ui, pill, 11.0 * z, t.bg_elevated, egui::Stroke::new(z, t.border));
    app.glyphs.paint(ui, "zap", Pos2::new(pill.left() + 8.0 * z, pill.center().y - 6.0 * z), 12.0 * z, 2.0, t.accent);
    crate::draw::text(ui, pill.left() + 24.0 * z, pill.top() + 3.0 * z, 16.0 * z, &text, font, t.fg, Align2::LEFT_TOP, None);
    // The context in use: green, then amber past 60 %, red past 85 %.
    let bar = Rect::from_min_size(Pos2::new(pill.left() + 11.0 * z, pill.bottom() - 3.5 * z), Vec2::new((pill.width() - 22.0 * z) * share, 2.0 * z));
    let ink = if share > 0.85 { t.destructive } else if share > 0.6 { t.warning } else { Color32::from_rgb(0x4c, 0xc3, 0x8a) };
    ui.painter().rect_filled(bar, 1.0 * z, ink);
    let model = if m.model.is_empty() { String::new() } else { format!("{}\n", m.model) };
    let tip = format!("{model}{} input, {} cache write, {} cache read, {} output\n{} of {} tokens of context", m.input, m.cache_write, m.cache_read, m.output, m.context, window(&m));
    ui.interact(pill, egui::Id::NULL.with(("token-meter", id)), egui::Sense::hover()).on_hover_text(tip);
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #408: what an asked terminal spends until it replies goes to the link it was asked through.
    #[test]
    fn an_asked_terminal_spends_on_the_link_until_it_replies() {
        let answer = |id: &str| Tokens { id: id.into(), model: "claude-sonnet-5-5".into(), input: 1_000, output: 100, ..Default::default() };
        record("t408", &answer("x"));
        asked("t408", "link408");
        record("t408", &answer("y"));
        answered("t408");
        record("t408", &answer("z"));
        let s = spent("link408").unwrap();
        assert_eq!((s.calls, s.tokens), (1, 1_100));
        assert!((s.cost - 0.003).abs() < 1e-9, "{}", s.cost);
    }

    // BUGS #395: an answer written on several lines counts once; Codex's totals replace; the price follows the model.
    #[test]
    fn answers_count_once_totals_replace_and_cost_follows_the_model() {
        let mut m = Meter::default();
        let answer = Tokens { id: "a".into(), model: "claude-opus-5-5".into(), input: 1_000_000, output: 100_000, context: 1_000_000, ..Default::default() };
        add(&mut m, &answer);
        add(&mut m, &answer);
        assert_eq!((m.input, m.output, m.context), (1_000_000, 100_000, 1_000_000));
        assert_eq!(cost(&m), Some(4.0 + 2.0));
        let mut c = Meter::default();
        add(&mut c, &Tokens { model: "gpt-5-codex".into(), ..Default::default() });
        add(&mut c, &Tokens { input: 10, output: 5, context: 9, window: 100, total: true, ..Default::default() });
        add(&mut c, &Tokens { input: 20, output: 7, context: 12, window: 100, total: true, ..Default::default() });
        assert_eq!((c.input, c.output, c.context, cost(&c)), (20, 7, 12, None));
        assert_eq!(short(12_345), "12.3k");
    }
}
