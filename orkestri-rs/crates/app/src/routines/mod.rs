// ui/src/routines/Routines.jsx and ui/styles/routines.css: the panel of the routines and their history, and the box
// that makes or edits one. The desktop keeps them and fires them; this host reads `routine.list` (again when the panel
// opens and after each change) and asks. It is opened by the calendar button at the foot of the sidebar
// (`App::routines_open`). Drawn and not acting, as in the JS: the start of an interval, and the tab Script.
// ponytail: dates are read and written in UTC (no time zone of the system is read); the JS uses the local time.
mod texts;

use crate::App;
use crate::dialog::{self, Head};
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use texts::{LABELS, Labels};

#[derive(Default)]
pub struct State {
    /// The panel was opened: the list is read once on opening.
    shown: bool,
    tab: usize,
    scope: Option<String>,
    query: String,
    routines: Vec<Value>,
    history: Vec<Value>,
    form: Option<Form>,
    menu: Option<(crate::menu::Menu, Value)>,
    clearing: bool,
}

/// What the box of one routine holds while it is open.
struct Form {
    routine: Option<Value>,
    tab: usize,
    busy: bool,
    fresh: bool,
    name: String,
    workspace: String,
    terminal: String,
    prompt: String,
    kind: &'static str,
    when: String,
    count: String,
    unit: u64,
    start: String,
    time: String,
    weekdays: Vec<u64>,
    end: &'static str,
    times: String,
    until: String,
    notify: bool,
    enabled: bool,
    skip: bool,
}

const KINDS: [&str; 4] = ["once", "interval", "daily", "weekly"];
const ENDS: [&str; 3] = ["never", "afterCount", "onDate"];
const UNITS: [u64; 3] = [1, 60, 3600];

fn two(v: u64) -> String {
    format!("{v:02}")
}

/// The days from 1970-01-01 of a civil date, and back (H. Hinnant's algorithms).
fn days_from_civil(y: i64, m: u64, d: u64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
    era * 146097 + doe - 719468
}
fn civil_from_days(z: i64) -> (i64, u64, u64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u64;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u64;
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// Milliseconds since the epoch of an ISO moment ("2026-11-18T09:00:00.000Z" or a field's "2026-11-18T09:00").
fn ms_of(iso: &str) -> Option<i64> {
    let (date, time) = iso.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time = time.trim_end_matches('Z');
    let mut t = time.split(':');
    let h: i64 = t.next()?.parse().ok()?;
    let min: i64 = t.next()?.parse().ok()?;
    let sec: f64 = t.next().map_or(Some(0.0), |s| s.parse().ok())?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 {
        return None;
    }
    Some(days_from_civil(y, m as u64, day as u64) * 86_400_000 + (h * 3600 + min * 60) * 1000 + (sec * 1000.0) as i64)
}
fn parts(ms: i64) -> (i64, u64, u64, u64, u64) {
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    let s = ms.rem_euclid(86_400_000) / 1000;
    (y, m, d, (s / 3600) as u64, (s / 60 % 60) as u64)
}
/// A moment as the date-and-time field writes it, and back as ISO.
fn to_field(ms: i64) -> String {
    let (y, m, d, h, min) = parts(ms);
    format!("{y}-{}-{}T{}:{}", two(m), two(d), two(h), two(min))
}
fn from_field(text: &str) -> Option<String> {
    let ms = ms_of(text)?;
    let (y, m, d, h, min) = parts(ms);
    Some(format!("{y}-{}-{}T{}:{}:00.000Z", two(m), two(d), two(h), two(min)))
}
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
/// toLocaleString('pt-BR', { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' }).
fn day_and_hour(iso: &str) -> String {
    let Some(ms) = ms_of(iso) else { return "Invalid Date".into() };
    let (y, m, d, h, min) = parts(ms);
    const MONTHS: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    format!("{d} de {} de {y}, {}:{}", MONTHS[m as usize - 1], two(h), two(min))
}

/// `wordsOf`: how a schedule is said in the list.
fn words_of(schedule: &Value, l: &Labels) -> String {
    let time = format!("{}:{}", schedule["hour"].as_u64().unwrap_or(0), two(schedule["minute"].as_u64().unwrap_or(0)));
    match schedule["kind"].as_str() {
        Some("daily") => (l.daily)(&time),
        Some("weekly") => {
            let days: Vec<&str> = schedule["weekdays"].as_array().into_iter().flatten().filter_map(|d| d.as_u64()).map(|d| l.days[(d as usize).clamp(1, 7) - 1]).collect();
            (l.weekly)(&days.join(", "), &time)
        }
        Some("interval") => {
            let seconds = schedule["seconds"].as_u64().unwrap_or(0);
            let unit = [3600, 60, 1].into_iter().find(|size| seconds.is_multiple_of(*size)).unwrap_or(1);
            (l.interval_of)(seconds / unit, l.units[UNITS.iter().position(|u| *u == unit).unwrap()])
        }
        _ => (l.once_at)(&day_and_hour(schedule["at"].as_str().unwrap_or_default())),
    }
}

fn terminals_of(workspace: Option<&Value>) -> Vec<(String, String)> {
    workspace.and_then(|w| w["nodes"].as_array()).into_iter().flatten().filter(|n| n["content"]["kind"] == "terminal")
        .map(|n| (n["content"]["terminal"]["id"].as_str().unwrap_or_default().to_owned(), n["content"]["terminal"]["name"].as_str().unwrap_or_default().to_owned())).collect()
}

fn workspaces(app: &App) -> Vec<Value> {
    app.store.state.workspaces.iter().filter(|w| w["readOnly"] != true).cloned().collect()
}

fn load(app: &mut App) {
    if let Ok(v) = app.store.call("routine.list", vec![]) {
        let r = &mut app.shell.routines;
        r.routines = v["routines"].as_array().cloned().unwrap_or_default();
        r.history = v["history"].as_array().cloned().unwrap_or_default();
    }
}

impl Form {
    fn of(routine: Option<Value>, active: Option<&str>) -> Self {
        let r = routine.clone().unwrap_or(Value::Null);
        let first = if r["schedule"].is_object() { r["schedule"].clone() } else { json!({ "kind": "interval", "seconds": 1800 }) };
        let kind = KINDS.iter().find(|k| first["kind"] == **k).copied().unwrap_or("interval");
        let seconds = first["seconds"].as_u64().unwrap_or(1800);
        let unit = if kind == "interval" { [3600, 60, 1].into_iter().find(|s| seconds % s == 0).unwrap_or(1) } else { 60 };
        let now = now_ms();
        let at = |v: &Value| v.as_str().and_then(ms_of);
        Form {
            tab: 0,
            busy: false,
            fresh: true,
            name: r["name"].as_str().unwrap_or_default().into(),
            workspace: r["workspaceId"].as_str().or(active).unwrap_or_default().into(),
            terminal: r["terminalId"].as_str().unwrap_or_default().into(),
            prompt: r["prompt"].as_str().unwrap_or_default().into(),
            kind,
            when: to_field(if kind == "once" { at(&first["at"]).unwrap_or(now) } else { now }),
            count: if kind == "interval" { (seconds / unit).to_string() } else { "30".into() },
            unit,
            start: to_field(at(&r["createdAt"]).unwrap_or(now)),
            time: if first["hour"].is_null() { "09:00".into() } else { format!("{}:{}", two(first["hour"].as_u64().unwrap_or(9)), two(first["minute"].as_u64().unwrap_or(0))) },
            // 1 is Sunday, 7 Saturday: Monday to Friday at first.
            weekdays: first["weekdays"].as_array().map_or(vec![2, 3, 4, 5, 6], |w| w.iter().filter_map(Value::as_u64).collect()),
            end: ENDS.iter().find(|e| r["endRepeat"]["kind"] == **e).copied().unwrap_or("never"),
            times: r["endRepeat"]["count"].as_u64().unwrap_or(1).to_string(),
            until: to_field(at(&r["endRepeat"]["date"]).unwrap_or(now + 30 * 86_400_000)),
            notify: r["notifyOnFire"] != false,
            enabled: r["isEnabled"] != false,
            // On for a new routine, as on the original.
            skip: if routine.is_some() { r["skipIfBusy"] == true } else { true },
            routine,
        }
    }

    /// The schedule and its end as the desktop takes them, or None while they are not ready.
    fn schedule(&self) -> Option<(Value, Value)> {
        let mut hm = self.time.split(':').map(|p| p.parse::<u64>().ok());
        let (hour, minute) = (hm.next().flatten(), hm.next().flatten());
        let schedule = match self.kind {
            "once" => json!({ "kind": "once", "at": from_field(&self.when)? }),
            "interval" => {
                let seconds = (self.count.trim().parse::<f64>().ok()? * self.unit as f64).round();
                if seconds < 1.0 {
                    return None;
                }
                json!({ "kind": "interval", "seconds": seconds as u64 })
            }
            "daily" => json!({ "kind": "daily", "hour": hour?, "minute": minute? }),
            _ => {
                let mut days = self.weekdays.clone();
                days.sort();
                json!({ "kind": "weekly", "weekdays": if days.is_empty() { vec![2] } else { days }, "hour": hour?, "minute": minute? })
            }
        };
        let end = match (self.kind, self.end) {
            ("once", _) | (_, "never") => json!({ "kind": "never" }),
            (_, "afterCount") => json!({ "kind": "afterCount", "count": self.times.trim().parse::<f64>().ok()?.round() as u64 }),
            _ => json!({ "kind": "onDate", "date": from_field(&self.until) }),
        };
        Some((schedule, end))
    }
}

/// Routines.jsx: the list is read again when the desktop says the routines changed (a run, a routine a terminal made):
/// at once while the panel is open, else when it opens.
pub fn on_event(app: &mut App, name: &str) {
    if name == "routine.onChanged" {
        app.shell.routines.shown = false;
    }
}

pub fn host(app: &mut App, ui: &mut egui::Ui) {
    if !app.routines_open {
        app.shell.routines.shown = false;
        return;
    }
    if !app.shell.routines.shown {
        app.shell.routines.shown = true;
        load(app);
    }
    let l = &LABELS[app.texts.english as usize];
    if panel(app, ui, l) {
        app.routines_open = false;
    }
    if let Some((mut menu, routine)) = app.shell.routines.menu.take() {
        let items = [crate::menu::Item::row(l.run, "routine.run"), crate::menu::Item::row(l.remove, "routine.delete").danger()];
        match menu.show(app, ui, &items) {
            Some(crate::menu::Outcome::Chosen(call)) => {
                let _ = app.store.call(call, vec![routine["id"].clone()]);
                load(app);
            }
            Some(crate::menu::Outcome::Closed) => {}
            None => app.shell.routines.menu = Some((menu, routine)),
        }
    }
    if let Some(mut form) = app.shell.routines.form.take()
        && !routine_box(app, ui, l, &mut form) {
            app.shell.routines.form = Some(form);
        }
    if app.shell.routines.clearing
        && let Some(go) = dialog::confirm(app, ui, Id::unique("ork-routines-clear"), l.clear_ask, l.clear_body, l.clear_do, l.cancel) {
            app.shell.routines.clearing = false;
            if go {
                let _ = app.store.call("routine.clearHistory", vec![]);
                load(app);
            }
        }
}

/// The panel (.ork-routines): 480 wide, its head with the + of a new routine, the tabs, the list, Concluído.
fn panel(app: &mut App, ui: &mut egui::Ui, l: &Labels) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-routines");
    let mut done = false;
    let spaces = workspaces(app);
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let r = &app.shell.routines;
        // header: 43.8 high, padding 13 13 6.5.
        draw::text(ui, rect.left() + 13.0, rect.top() + 13.0, 24.3, l.name, sans(17.0, 600.0), t.fg, Align2::LEFT_TOP, None);
        let plus = Rect::from_min_size(Pos2::new(rect.right() - 13.0 - 22.8, rect.top() + 13.0 + (24.3 - 22.8) / 2.0), Vec2::splat(22.8));
        let pr = ui.interact(plus, id.with("add"), Sense::click()).on_hover_text(l.add);
        if pr.hovered() {
            draw::fill(ui, plus, 6.125, t.bg_hover);
        }
        app.glyphs.paint(ui, "plus", plus.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg);
        let tabs = Rect::from_min_size(Pos2::new(rect.left() + 13.0, rect.top() + 43.8 + 9.7), Vec2::new(rect.width() - 26.0, 28.32));
        let tab = r.tab;
        let picked = dialog::tabs(app, ui, id.with("tabs"), tabs, &[l.tab_routines, l.tab_history], tab);
        let r = &mut app.shell.routines;
        if let Some(k) = picked {
            r.tab = k;
        }
        if pr.clicked() {
            r.form = Some(Form::of(None, app.store.state.active_id.as_deref()));
        }
        let (x, w) = (rect.left() + 13.0, rect.width() - 26.0);
        let mut y = tabs.bottom();
        let none = |ui: &egui::Ui, app: &mut App, y: f32, a: &str, b: &str| {
            let c = rect.center().x;
            let mut y = y + 32.5;
            app.glyphs.paint(ui, "calendar-clock", Pos2::new(c - 13.0, y), 26.0, 2.0, t.fg_muted);
            y += 26.0 + 6.5;
            draw::text(ui, c, y, 21.4, a, sans(15.0, 500.0), t.fg_muted, Align2::CENTER_TOP, None);
            y += 21.4 + 6.5;
            y + dialog::centred(ui, c, y, w, 17.1, b, sans(12.0, 400.0), t.fg.gamma_multiply(0.48)) + 32.5
        };
        if r.tab == 0 && r.routines.is_empty() {
            y = none(ui, app, y, l.none, l.about);
        } else if r.tab == 0 {
            // The scope: Todos and each workspace.
            y += 9.8;
            let mut bx = x;
            let scopes: Vec<(Option<String>, String)> = std::iter::once((None, l.all.to_owned())).chain(spaces.iter().map(|s| (s["id"].as_str().map(str::to_owned), s["name"].as_str().unwrap_or_default().to_owned()))).collect();
            for (k, (scope, label)) in scopes.iter().enumerate() {
                let pressed = app.shell.routines.scope == *scope;
                let font = sans(12.0, if pressed { 500.0 } else { 400.0 });
                let bw = draw::width(ui, label, font) + 16.25 + 2.0;
                let b = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 25.6));
                let (fill, edge, ink) = if pressed { (t.accent.gamma_multiply(0.15), t.accent, t.fg) } else { (t.fg.gamma_multiply(0.06), Color32::TRANSPARENT, t.fg_muted) };
                draw::rounded(ui, b, 6.125, fill, Stroke::new(1.0, edge));
                draw::text(ui, b.center().x, b.top() + 4.25, 17.1, label, font, ink, Align2::CENTER_TOP, None);
                if ui.interact(b, id.with(("scope", k)), Sense::click()).clicked() {
                    app.shell.routines.scope = scope.clone();
                }
                bx += bw + 4.875;
            }
            y += 25.6 + 6.5;
            let search = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 26.0));
            let r = dialog::input(ui, id.with("search"), search.shrink(1.0), 8.125, &mut app.shell.routines.query, sans(11.375, 400.0), 16.25, t.fg, l.search, t.fg_muted, 200, false);
            draw::rounded(ui, search, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
            y += 26.0 + 11.4;
            let needle = app.shell.routines.query.trim().to_lowercase();
            let scope = app.shell.routines.scope.clone();
            let shown: Vec<Value> = app.shell.routines.routines.iter().filter(|r| scope.as_ref().is_none_or(|s| r["workspaceId"] == s.as_str()) && r["name"].as_str().unwrap_or_default().to_lowercase().contains(&needle)).cloned().collect();
            let lx = rect.left() + 6.5;
            for routine in shown {
                let row = Rect::from_min_size(Pos2::new(lx, y), Vec2::new(rect.width() - 13.0, 48.9));
                let rid = routine["id"].as_str().unwrap_or_default().to_owned();
                let mut on = routine["isEnabled"] != false;
                let sw = Rect::from_min_size(Pos2::new(row.left() + 6.5, row.center().y - 11.0), Vec2::new(38.0, 22.0));
                if dialog::switch(&t, ui, id.with(("on", &rid)), sw, &mut on, true) {
                    let _ = app.store.call("routine.setEnabled", vec![json!(rid), json!(on)]);
                    load(app);
                }
                let button = Rect::from_min_max(Pos2::new(sw.right() + 8.1, row.top() + 6.5), Pos2::new(row.right() - 6.5, row.bottom() - 6.5));
                let br = ui.interact(button, id.with(("open", &rid)), Sense::click());
                app.glyphs.paint(ui, "calendar-clock", Pos2::new(button.left(), button.top() + 12.0), 13.0, 2.0, t.fg);
                let tx = button.left() + 13.0 + 8.125;
                let tw = button.right() - 11.375 - 8.125 - tx;
                draw::text(ui, tx, button.top(), 18.6, routine["name"].as_str().unwrap_or_default(), sans(13.0, 500.0), t.fg, Align2::LEFT_TOP, Some(tw));
                // small: the repeat glyph, the schedule, ·, the workspace, → the target.
                let sy = button.top() + 18.6 + 1.6;
                app.glyphs.paint(ui, "repeat", Pos2::new(tx, sy + (15.7 - 8.125) / 2.0), 8.125, 2.0, t.fg_muted);
                let ws = spaces.iter().find(|s| s["id"] == routine["workspaceId"]);
                let target = terminals_of(ws).into_iter().find(|(tid, _)| routine["terminalId"] == tid.as_str()).map_or(l.reminder.to_owned(), |(_, n)| n);
                let mut sx = tx + 8.125 + 3.25;
                for part in [words_of(&routine["schedule"], l), "·".into(), ws.and_then(|w| w["name"].as_str()).unwrap_or_default().to_owned(), format!("→ {target}")] {
                    sx += draw::text(ui, sx, sy, 15.7, &part, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some((tx + tw - sx).max(0.0))) + 3.25;
                }
                app.glyphs.paint(ui, "chevron-right", Pos2::new(button.right() - 11.375, button.center().y - 5.6875), 11.375, 2.0, t.fg.gamma_multiply(0.3));
                if br.clicked() {
                    app.shell.routines.form = Some(Form::of(Some(routine.clone()), None));
                }
                let rr = ui.interact(row, id.with(("row", &rid)), Sense::click());
                if (rr.secondary_clicked() || br.secondary_clicked()) && let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                    app.shell.routines.menu = Some((crate::menu::Menu::new(p), routine.clone()));
                }
                y += 48.9;
            }
            y += 4.9;
        } else if r.history.is_empty() {
            y = none(ui, app, y, l.no_history, l.no_history_hint);
        } else {
            y += 11.4;
            for fired in r.history.clone() {
                let row = Rect::from_min_size(Pos2::new(rect.left() + 13.0, y + 6.5), Vec2::new(rect.width() - 26.0, 18.6));
                let sx = row.left() + draw::text(ui, row.left(), row.top(), 18.6, fired["routineName"].as_str().unwrap_or_default(), sans(13.0, 500.0), t.fg, Align2::LEFT_TOP, None) + 3.25;
                let outcome = fired["outcome"].as_str().unwrap_or_default();
                let mut said = if outcome == "skippedWhileBusy" && fired["activity"] == "unknown" { l.skipped_unknown.to_owned() } else { (l.outcomes)(outcome).map_or(outcome.to_owned(), str::to_owned) };
                if outcome == "sentToTerminal" {
                    said += " →";
                }
                let mut parts = vec!["·".to_owned(), said];
                if let Some(name) = fired["terminalName"].as_str().filter(|n| !n.is_empty()) {
                    parts.push(name.to_owned());
                }
                parts.push("·".into());
                parts.push(day_and_hour(fired["firedAt"].as_str().unwrap_or_default()));
                let mut px = sx;
                for part in parts {
                    px += draw::text(ui, px, row.top() + 1.45, 15.7, &part, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None) + 3.25;
                }
                y += 18.6 + 13.0;
            }
            y += 4.9;
        }
        // footer: the rule, Limpar Histórico at the left in the history, Concluído at the right.
        ui.painter().hline(rect.x_range(), y + 0.5, Stroke::new(1.0, t.border));
        let fy = y + 1.0 + 9.75;
        let dw = draw::width(ui, l.done, sans(11.375, 500.0)) + 16.25 + 2.0;
        let done_rect = Rect::from_min_size(Pos2::new(rect.right() - 13.0 - dw, fy), Vec2::new(dw, 26.0));
        // Concluído has the keyboard as the panel opens.
        dialog::ring(ui, done_rect, 8.125);
        if dialog::button(ui, id.with("done"), done_rect, 8.125, t.accent, None, l.done, sans(11.375, 500.0), Color32::WHITE, true).clicked() {
            done = true;
        }
        if app.shell.routines.tab == 1 && !app.shell.routines.history.is_empty() {
            let cw = draw::width(ui, l.clear, sans(11.375, 500.0)) + 16.25 + 2.0;
            let clear = Rect::from_min_size(Pos2::new(rect.left() + 13.0, fy), Vec2::new(cw, 26.0));
            if dialog::button(ui, id.with("clear"), clear, 8.125, t.background, Some(t.border), l.clear, sans(11.375, 500.0), t.fg, true).clicked() {
                app.shell.routines.clearing = true;
            }
        }
        fy + 26.0 + 9.75 - rect.top()
    });
    closed || done
}

/// "Nova Rotina" / "Editar Rotina": 480 x 640, Geral and Script. Answers true when it closes.
fn routine_box(app: &mut App, ui: &mut egui::Ui, l: &Labels, f: &mut Form) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-routine-box");
    let spaces = workspaces(app);
    let mut out = false;
    let mut submit = false;
    let title = if f.routine.is_some() { l.edit_title } else { l.add };
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let ready = !f.name.trim().is_empty() && !f.workspace.is_empty() && f.schedule().is_some() && !f.busy;
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(l.cancel), title, save: Some(if f.routine.is_some() { l.save } else { l.create }), save_on: ready, danger: false, small_cancel: true, lit: (false, false) });
        out |= cancel;
        submit |= save && ready;
        let tabs = Rect::from_min_size(Pos2::new(rect.left() + 13.0, rect.top() + 44.0 + 9.75), Vec2::new(rect.width() - 26.0, 28.32));
        if let Some(k) = dialog::tabs(app, ui, id.with("tabs"), tabs, &[l.tab_general, l.tab_script], f.tab) {
            f.tab = k;
        }
        // .ork-td-panel: padding 16.25 33 26, fields 16.25 apart; it scrolls inside the 640 of the box.
        let panel = Rect::from_min_max(Pos2::new(rect.left(), tabs.bottom()), rect.max);
        let mut pui = ui.new_child(egui::UiBuilder::new().max_rect(panel));
        pui.set_clip_rect(panel.intersect(ui.clip_rect()));
        let ui = &mut pui;
        let (x, w) = (rect.left() + 33.0, rect.width() - 66.0);
        let mut y = panel.top() + 16.25;
        let label = |ui: &egui::Ui, y: f32, text: &str| draw::text(ui, x, y, 18.5714, text, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let edge = |ui: &egui::Ui, r: Rect, radius: f32, focus: bool| draw::rounded(ui, r, radius, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, focus)));
        if f.tab == 1 {
            label(ui, y, l.script);
            let area = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 64.0));
            edge(ui, area, 8.125, false);
            draw::text(ui, area.left() + 9.125, area.top() + 7.5, 16.25, l.script_about, mono(11.375), t.fg_muted.gamma_multiply(0.45), Align2::LEFT_TOP, Some(w - 18.25));
            return 640.0;
        }
        label(ui, y, l.routine_name);
        let field = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 29.3));
        let focus = std::mem::take(&mut f.fresh);
        let r = dialog::input(ui, id.with("name"), field.shrink(1.0), 8.125, &mut f.name, sans(11.375, 400.0), 16.25, t.fg, "", t.fg_muted, 200, focus);
        edge(ui, field, 8.125, dialog::focused(ui, &r));
        y = field.bottom() + 16.25;
        // The workspace and the target: .ork-routine-select, 29.3 high, the chevron 8.1 in.
        let names: Vec<(String, bool)> = std::iter::once((l.choose.to_owned(), true)).chain(spaces.iter().map(|s| (s["name"].as_str().unwrap_or_default().to_owned(), true))).collect();
        let chosen = spaces.iter().position(|s| s["id"] == f.workspace.as_str()).map_or(0, |k| k + 1);
        label(ui, y, l.workspace);
        let sel = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 29.3));
        if let Some(k) = crate::shell::select(app, ui, id.with("workspace"), sel, 8.125, Color32::TRANSPARENT, sans(11.375, 400.0), 8.125, 8.1, &names, chosen, true) {
            f.workspace = if k == 0 { String::new() } else { spaces[k - 1]["id"].as_str().unwrap_or_default().to_owned() };
            f.terminal.clear();
        }
        y = sel.bottom() + 16.25;
        let terms = terminals_of(spaces.iter().find(|s| s["id"] == f.workspace.as_str()));
        let options: Vec<(String, bool)> = std::iter::once((l.reminder.to_owned(), true)).chain(terms.iter().map(|(_, n)| (n.clone(), true))).collect();
        let chosen = terms.iter().position(|(tid, _)| *tid == f.terminal).map_or(0, |k| k + 1);
        label(ui, y, l.target);
        let sel = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 29.3));
        if let Some(k) = crate::shell::select(app, ui, id.with("target"), sel, 8.125, Color32::TRANSPARENT, sans(11.375, 400.0), 8.125, 8.1, &options, chosen, true) {
            f.terminal = if k == 0 { String::new() } else { terms[k - 1].0.clone() };
        }
        y = sel.bottom() + 16.25;
        label(ui, y, if f.terminal.is_empty() { l.notes } else { l.command });
        let area = Rect::from_min_size(Pos2::new(x, y + 18.5714 + 4.875), Vec2::new(w, 64.0));
        let edit = egui::TextEdit::multiline(&mut f.prompt).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
            .font(egui::FontId::new(11.375, sans(11.375, 400.0).family())).text_color(t.fg).desired_width(w - 18.25).char_limit(100_000);
        let r = dialog::text_area(ui, area.shrink2(Vec2::new(9.125, 7.5)), id.with("prompt"), edit);
        edge(ui, area, 8.125, dialog::focused(ui, &r));
        y = area.bottom() + 16.25;

        // The schedule: its heading, the four kinds, then the rows of the kind chosen; 8.125 apart.
        draw::text(ui, x, y, 18.6, l.schedule, sans(13.0, 500.0), t.fg, Align2::LEFT_TOP, None);
        y += 18.6 + 8.125 + 11.4;
        let kinds = Rect::from_min_size(Pos2::new(x + 13.0, y), Vec2::new(w - 26.0, 28.32));
        let kind_labels: Vec<&str> = KINDS.iter().map(|k| (l.kinds)(k)).collect();
        if let Some(k) = dialog::tabs(app, ui, id.with("kinds"), kinds, &kind_labels, KINDS.iter().position(|k| *k == f.kind).unwrap_or(1)) {
            f.kind = KINDS[k];
        }
        y = kinds.bottom() + 1.6;
        // A row: its name at the left, its fields at the right, 26 high at least.
        let row_name = |ui: &egui::Ui, y: f32, text: &str| draw::text(ui, x, y + 13.0 - 9.3, 18.6, text, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
        let boxed = |ui: &mut egui::Ui, key: &str, r: Rect, text: &mut String, on: bool, centre: bool| {
            if on {
                let pad = if centre { (r.width() - draw::width(ui, text, sans(11.375, 400.0))) / 2.0 - 1.0 } else { 8.125 };
                let e = dialog::input(ui, id.with(key), r.shrink(1.0), pad.max(8.125), text, sans(11.375, 400.0), 16.25, t.fg, "", t.fg_muted, 40, false);
                edge(ui, r, 8.125, dialog::focused(ui, &e));
            } else {
                edge(ui, r, 8.125, false);
                draw::text(ui, r.left() + 9.125, r.center().y - 8.125, 16.25, text, sans(11.375, 400.0), t.fg.gamma_multiply(0.45), Align2::LEFT_TOP, None);
            }
        };
        let right = x + w;
        match f.kind {
            "once" => {
                y += 8.125;
                row_name(ui, y, l.when);
                boxed(ui, "when", Rect::from_min_size(Pos2::new(right - 162.6, y), Vec2::new(162.6, 26.0)), &mut f.when, true, false);
                y += 26.0;
            }
            "interval" => {
                y += 8.125;
                row_name(ui, y, l.every);
                let unit = Rect::from_min_size(Pos2::new(right - 104.0, y), Vec2::new(104.0, 26.0));
                let units: Vec<(String, bool)> = l.units.iter().map(|u| (u.to_string(), true)).collect();
                if let Some(k) = crate::shell::select(app, ui, id.with("unit"), unit, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &units, UNITS.iter().position(|u| *u == f.unit).unwrap_or(1), true) {
                    f.unit = UNITS[k];
                }
                boxed(ui, "count", Rect::from_min_size(Pos2::new(unit.left() - 6.5 - 64.0, y), Vec2::new(64.0, 26.0)), &mut f.count, true, true);
                y += 26.0 + 8.125;
                row_name(ui, y, l.start);
                boxed(ui, "start", Rect::from_min_size(Pos2::new(right - 162.6, y), Vec2::new(162.6, 26.0)), &mut f.start.clone(), false, false);
                y += 26.0;
            }
            kind => {
                if kind == "weekly" {
                    y += 8.125;
                    let total = 7.0 * 26.0 + 6.0 * 6.5;
                    for (k, day) in l.days.iter().enumerate() {
                        let b = Rect::from_min_size(Pos2::new(x + (w - total) / 2.0 + k as f32 * 32.5, y), Vec2::splat(26.0));
                        let on = f.weekdays.contains(&(k as u64 + 1));
                        if on { draw::fill(ui, b, 13.0, t.accent) } else { draw::rounded(ui, b, 13.0, Color32::TRANSPARENT, Stroke::new(1.0, t.border)) }
                        draw::text(ui, b.center().x, b.center().y - 8.125, 16.25, day, sans(11.375, 500.0), if on { Color32::WHITE } else { t.fg_muted }, Align2::CENTER_TOP, None);
                        if ui.interact(b, id.with(("day", k)), Sense::click()).on_hover_text(l.day_names[k]).clicked() {
                            if on { f.weekdays.retain(|d| *d != k as u64 + 1) } else { f.weekdays.push(k as u64 + 1) }
                        }
                    }
                    y += 26.0;
                }
                y += 8.125;
                row_name(ui, y, l.hour);
                boxed(ui, "time", Rect::from_min_size(Pos2::new(right - 80.0, y), Vec2::new(80.0, 26.0)), &mut f.time, true, false);
                y += 26.0;
            }
        }
        if f.kind != "once" {
            y += 8.125;
            row_name(ui, y, l.end);
            let end = Rect::from_min_size(Pos2::new(right - 104.0, y), Vec2::new(104.0, 26.0));
            let ends: Vec<(String, bool)> = ENDS.iter().map(|e| ((l.ends)(e).to_owned(), true)).collect();
            if let Some(k) = crate::shell::select(app, ui, id.with("end"), end, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &ends, ENDS.iter().position(|e| *e == f.end).unwrap_or(0), true) {
                f.end = ENDS[k];
            }
            y += 26.0;
            if f.end == "afterCount" {
                y += 8.125;
                let tw = draw::width(ui, l.times, sans(13.0, 400.0));
                draw::text(ui, right - tw, y + 13.0 - 9.3, 18.6, l.times, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
                boxed(ui, "times", Rect::from_min_size(Pos2::new(right - tw - 6.5 - 64.0, y), Vec2::new(64.0, 26.0)), &mut f.times, true, true);
                y += 26.0;
            } else if f.end == "onDate" {
                y += 8.125;
                boxed(ui, "until", Rect::from_min_size(Pos2::new(right - 162.6, y), Vec2::new(162.6, 26.0)), &mut f.until, true, false);
                y += 26.0;
            }
        }
        // The switches: Notificar, Pular se ocupado (with a target, its note under it while on), Ativado.
        let mut switch_row = |ui: &egui::Ui, y: &mut f32, key: &str, text: &str, on: &mut bool, info: Option<&str>| {
            *y += 16.25 + 4.9;
            let w0 = draw::text(ui, x, *y + 11.0 - 9.3, 18.6, text, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
            if let Some(about) = info {
                let mark = Rect::from_min_size(Pos2::new(x + w0 + 4.875, *y + 11.0 - 5.6875 + 0.75), Vec2::splat(11.375));
                app.glyphs.paint(ui, "info", mark.min, 11.375, 2.0, t.fg_muted);
                ui.interact(mark, id.with(("info", key)), Sense::hover()).on_hover_text(about);
            }
            dialog::switch(&t, ui, id.with(("switch", key)), Rect::from_min_size(Pos2::new(right - 38.0, *y), Vec2::new(38.0, 22.0)), on, true);
            *y += 22.0;
        };
        switch_row(ui, &mut y, "notify", l.notify, &mut f.notify, None);
        if !f.terminal.is_empty() {
            switch_row(ui, &mut y, "skip", l.skip_busy, &mut f.skip, Some(l.skip_busy_about));
            if f.skip {
                y += 16.25 + dialog::lines(ui, x, y + 16.25, w, 15.15, l.skip_busy_limits, sans(11.0, 400.0), t.fg_muted);
            }
        }
        switch_row(ui, &mut y, "enabled", l.enabled, &mut f.enabled, None);
        640.0
    });
    if submit && let Some((schedule, end)) = f.schedule() {
        f.busy = true;
        let mut input = json!({ "name": f.name.trim(), "prompt": f.prompt, "workspaceId": f.workspace, "terminalId": if f.terminal.is_empty() { Value::Null } else { json!(f.terminal) },
            "schedule": schedule, "endRepeat": end, "notifyOnFire": f.notify, "skipIfBusy": f.skip });
        if let Some(r) = &f.routine {
            input.as_object_mut().unwrap().insert("id".into(), r["id"].clone());
        }
        // A refused save (its name, its schedule, a terminal that is gone) leaves the box as it is.
        match app.store.call("routine.save", vec![input]) {
            Ok(saved) => {
                let was = f.routine.as_ref().is_none_or(|r| r["isEnabled"] != false);
                if f.enabled != was {
                    let id = saved["id"].as_str().map(str::to_owned).or_else(|| f.routine.as_ref().and_then(|r| r["id"].as_str().map(str::to_owned)));
                    let _ = app.store.call("routine.setEnabled", vec![json!(id), json!(f.enabled)]);
                }
                load(app);
                return true;
            }
            Err(_) => f.busy = false,
        }
    }
    closed || out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_is_said_as_the_list_says_it() {
        let l = &LABELS[0];
        assert_eq!(words_of(&json!({ "kind": "daily", "hour": 9, "minute": 5 }), l), "Diariamente às 9:05");
        assert_eq!(words_of(&json!({ "kind": "interval", "seconds": 3 }), l), "A cada 3 segundos");
        assert_eq!(words_of(&json!({ "kind": "interval", "seconds": 7200 }), l), "A cada 2 horas");
        assert_eq!(words_of(&json!({ "kind": "interval", "seconds": 1800 }), l), "A cada 30 minutos");
        assert_eq!(words_of(&json!({ "kind": "weekly", "weekdays": [2, 6], "hour": 18, "minute": 0 }), l), "Semanalmente (S, S) às 18:00");
        assert_eq!(words_of(&json!({ "kind": "once", "at": "2026-11-18T09:30:00.000Z" }), l), "Uma vez, 18 de nov. de 2026, 09:30");
    }

    #[test]
    fn a_field_moment_goes_to_iso_and_back() {
        assert_eq!(from_field("2026-02-28T23:59").as_deref(), Some("2026-02-28T23:59:00.000Z"));
        assert_eq!(to_field(ms_of("2024-02-29T12:00:00.000Z").unwrap()), "2024-02-29T12:00");
        assert_eq!(from_field("not a date"), None);
        assert_eq!(civil_from_days(days_from_civil(1999, 12, 31)), (1999, 12, 31));
    }

    #[test]
    fn the_box_builds_the_schedule_the_desktop_takes() {
        let mut f = Form::of(None, Some("w"));
        assert_eq!(f.schedule().unwrap().0, json!({ "kind": "interval", "seconds": 1800 }));
        f.kind = "weekly";
        f.weekdays = vec![6, 2];
        f.time = "07:30".into();
        f.end = "afterCount";
        f.times = "3".into();
        assert_eq!(f.schedule().unwrap(), (json!({ "kind": "weekly", "weekdays": [2, 6], "hour": 7, "minute": 30 }), json!({ "kind": "afterCount", "count": 3 })));
        f.kind = "interval";
        f.count = "0".into();
        assert!(f.schedule().is_none());
        let edited = Form::of(Some(json!({ "name": "R", "workspaceId": "w", "schedule": { "kind": "interval", "seconds": 3 }, "skipIfBusy": false })), None);
        assert_eq!((edited.count.as_str(), edited.unit, edited.skip), ("3", 1, false));
    }
}
