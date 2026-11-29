// Own (owner request 2026-11-29, BUGS #392): the calendar card's views, as in the owner's reference (a desktop calendar
// app): Dia, Semana, Mês, Ano; the calendars (Casa, Trabalho, Família, Pessoal) and a small month at the left; search
// at the top right with its results in a column. lists.rs keeps the card (its events, Google, the popups); here only
// the painting and the clicks. Events: { id, title, date, time | null, end "HH:MM" | null, endDate | null, location,
// notes, color, calendar }.
use super::tools::pick;
use crate::App;
use crate::cards::terminal::{civil_from_days, days_from_civil};
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

pub const MONTHS_PT: [&str; 12] = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];
pub const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS_PT: [&str; 7] = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];
const DAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const LETTERS_PT: [&str; 7] = ["D", "S", "T", "Q", "Q", "S", "S"];
const LETTERS_EN: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];
const CALENDARS: [(&str, &str, &str, &str); 4] = [("home", "Casa", "Home", "#3b9cf5"), ("work", "Trabalho", "Work", "#e5484d"), ("family", "Família", "Family", "#b56ee0"), ("personal", "Pessoal", "Personal", "#5ec43a")];
pub const VIEWS: [&str; 4] = ["day", "week", "month", "year"];

/// The card's calendars (`calendars`), else the four of the reference.
pub fn calendars(app: &App, f: &Value) -> Vec<Value> {
    f["calendars"].as_array().filter(|a| !a.is_empty()).cloned()
        .unwrap_or_else(|| CALENDARS.iter().map(|(id, pt, en, c)| json!({ "id": id, "name": pick(app, pt, en), "color": c })).collect())
}

pub fn day_of(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    Some(days_from_civil(n(0, 4)?, n(5, 7)?, n(8, 10)?))
}

fn minutes(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    Some(n(0, 2)? * 60 + n(3, 5)?)
}

pub fn ymd(d: i64) -> String {
    let (y, m, dd) = civil_from_days(d);
    format!("{y:04}-{m:02}-{dd:02}")
}

/// Sunday = 0 (1970-01-01 was a Thursday).
pub fn weekday(d: i64) -> i64 {
    (d + 4).rem_euclid(7)
}

/// An event as the views use it: its days (first, last), its minutes (from, to) when timed, its colour.
#[derive(Clone)]
pub struct Ev {
    pub v: Value,
    pub first: i64,
    pub last: i64,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub color: Color32,
}

impl Ev {
    fn on(&self, d: i64) -> bool {
        (self.first..=self.last).contains(&d)
    }
    /// Shown in the all-day row (no time, or over several days).
    fn whole(&self) -> bool {
        self.from.is_none() || self.last > self.first
    }
    fn title(&self) -> &str {
        self.v["title"].as_str().unwrap_or_default()
    }
}

/// The events shown: the card's and Google's, without those of a hidden calendar.
pub fn shown(events: &[Value], google: &[Value], cals: &[Value]) -> Vec<Ev> {
    let mut out: Vec<Ev> = events.iter().chain(google.iter()).filter_map(|e| {
        let cal = cals.iter().find(|c| c["id"] == e["calendar"]);
        if cal.is_some_and(|c| c["hidden"] == true) || e["google"] == true && cals.iter().any(|c| c["id"] == "google" && c["hidden"] == true) {
            return None;
        }
        let first = day_of(e["date"].as_str()?)?;
        let last = e["endDate"].as_str().and_then(day_of).filter(|l| *l >= first).unwrap_or(first);
        let from = e["time"].as_str().and_then(minutes);
        let to = from.map(|f| e["end"].as_str().and_then(minutes).filter(|t| *t > f).unwrap_or(f + 60));
        let color = cal.and_then(|c| c["color"].as_str()).or(e["color"].as_str()).and_then(draw::css_color).unwrap_or(Color32::from_rgb(0xe8, 0xb8, 0x4a));
        Some(Ev { v: e.clone(), first, last, from, to, color })
    }).collect();
    out.sort_by_key(|e| (e.first, !e.whole(), e.from));
    out
}

/// The events matching `q` (title, place or notes), and what matched.
pub fn search<'a>(evs: &'a [Ev], q: &str) -> Vec<(&'a Ev, &'static str)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    evs.iter().filter_map(|e| {
        let has = |k: &str| e.v[k].as_str().is_some_and(|s| s.to_lowercase().contains(&q));
        if has("title") { Some((e, "title")) } else if has("location") { Some((e, "location")) } else if has("notes") { Some((e, "notes")) } else { None }
    }).collect()
}

/// What a view asks the card: a day to show (and the view to show it in), an event to open (anchored at a point), a
/// new event on a day (and its time), an event to delete.
#[derive(Default)]
pub struct Asked {
    pub focus: Option<(i64, Option<&'static str>)>,
    pub open: Option<(String, Pos2)>,
    pub add: Option<(i64, Option<i64>, Pos2)>,
    pub delete: Option<String>,
}

pub struct Cal<'a> {
    pub node: &'a str,
    pub z: f32,
    /// The text's zoom (the card's `fontSize`).
    pub zs: f32,
    pub english: bool,
    pub today: i64,
}

fn time_label(english: bool, m: i64) -> String {
    let (h, mm) = (m / 60, m % 60);
    if !english {
        return format!("{h:02}:{mm:02}");
    }
    let (h12, half) = (if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" });
    if mm == 0 { format!("{h12} {half}") } else { format!("{h12}:{mm:02} {half}") }
}

/// The click and right click on an event drawn at `r`.
fn event_hit(app: &App, ui: &Ui, c: &Cal, r: Rect, e: &Ev, day: i64, asked: &mut Asked) {
    let id = e.v["id"].as_str().unwrap_or_default();
    let hit = ui.interact(r, Id::NULL.with(("cal-ev", c.node, id, day)), Sense::click()).on_hover_text(pick(app, "Clique para ver; botão direito para excluir", "Click to see; right-click to delete"));
    if hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hit.secondary_clicked() && e.v["google"] != true {
        asked.delete = Some(id.to_owned());
    }
    if hit.clicked() {
        asked.open = Some((format!("e:{id}"), r.left_bottom() + Vec2::new(0.0, 4.0 * c.z)));
    }
}

/// An all-day event's pill: its colour, light, the title in the text's ink.
fn pill(app: &App, ui: &Ui, c: &Cal, r: Rect, e: &Ev, size: f32) {
    draw::fill(ui, r, 4.0 * c.z, e.color.gamma_multiply(0.32));
    draw::text(ui, r.left() + 6.0 * c.z, r.top() + 1.0 * c.zs, r.height() - 2.0 * c.zs, e.title(), sans(size * c.zs, 600.0), app.theme.fg, Align2::LEFT_TOP, Some(r.width() - 10.0 * c.z));
}

// ---- month ---------------------------------------------------------------------------------------------------------

pub fn month(app: &App, ui: &mut Ui, c: &Cal, area: Rect, focus: i64, evs: &[Ev], asked: &mut Asked) {
    let (t, z, zs) = (app.theme, c.z, c.zs);
    let (y, m, _) = civil_from_days(focus);
    let first = days_from_civil(y, m, 1);
    let next = { let k = y * 12 + m; days_from_civil(k.div_euclid(12), k.rem_euclid(12) + 1, 1) };
    let start = first - weekday(first);
    let rows = ((next - start) + 6) / 7;
    let names = if c.english { DAYS_EN } else { DAYS_PT };
    let head = 24.0 * zs;
    let cw = area.width() / 7.0;
    for (i, n) in names.iter().enumerate() {
        draw::text(ui, area.left() + (i as f32 + 1.0) * cw - 8.0 * z, area.top() + 2.0 * zs, 18.0 * zs, n, sans(12.0 * zs, 500.0), t.fg_muted, Align2::RIGHT_TOP, None);
    }
    let top = area.top() + head;
    let ch = (area.bottom() - top) / rows as f32;
    let line = Stroke::new(z.max(0.5), t.border);
    ui.painter().hline(area.x_range(), top, line);
    let months = if c.english { MONTHS_EN } else { MONTHS_PT };
    for k in 0..rows * 7 {
        let day = start + k;
        let (_, dm, dd) = civil_from_days(day);
        let cell = Rect::from_min_size(Pos2::new(area.left() + (k % 7) as f32 * cw, top + (k / 7) as f32 * ch), Vec2::new(cw, ch));
        // The weekend a shade apart, as in the reference.
        if k % 7 == 0 || k % 7 == 6 {
            ui.painter().rect_filled(cell, 0.0, t.fg.gamma_multiply(0.025));
        }
        if k % 7 > 0 {
            ui.painter().vline(cell.left(), cell.y_range(), line);
        }
        ui.painter().hline(cell.x_range(), cell.bottom(), line);
        let inside = dm == m;
        let label = if dd == 1 { format!("{dd} {}", &months[(dm - 1) as usize][..3]) } else { dd.to_string() };
        let font = sans(13.0 * zs, if dd == 1 { 700.0 } else { 500.0 });
        let num = Pos2::new(cell.right() - 8.0 * z, cell.top() + 5.0 * zs);
        let w = draw::width(ui, &label, font);
        if day == c.today {
            draw::fill(ui, Rect::from_min_max(Pos2::new(num.x - w - 7.0 * zs, num.y - 1.0 * zs), Pos2::new(num.x + 7.0 * zs, num.y + 19.0 * zs)), 10.0 * zs, t.accent);
        }
        let ink = if day == c.today { super::lists::ink_on(t.accent) } else if inside { t.fg } else { t.fg_muted.gamma_multiply(0.6) };
        draw::text(ui, num.x, num.y, 18.0 * zs, &label, font, ink, Align2::RIGHT_TOP, None);
        let hit = ui.interact(cell, Id::NULL.with(("cal-day", c.node, k)), Sense::click());
        if hit.double_clicked() {
            asked.add = Some((day, None, cell.left_bottom() + Vec2::new(0.0, 4.0 * z)));
        }
        // A click on the day's number shows that day.
        let num_r = Rect::from_min_max(Pos2::new(num.x - w - 8.0 * zs, num.y), Pos2::new(num.x + 8.0 * zs, num.y + 18.0 * zs));
        if ui.interact(num_r, Id::NULL.with(("cal-num", c.node, k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            asked.focus = Some((day, Some("day")));
        }
        let todays: Vec<&Ev> = evs.iter().filter(|e| e.on(day)).collect();
        let row = 18.0 * zs;
        let y0 = cell.top() + 28.0 * zs;
        let fits = (((cell.bottom() - y0 - 2.0 * z) / row).floor() as usize).max(1);
        let shown = if todays.len() > fits { fits - 1 } else { todays.len() };
        for (i, e) in todays.iter().take(shown).enumerate() {
            let r = Rect::from_min_size(Pos2::new(cell.left() + 4.0 * z, y0 + i as f32 * row), Vec2::new(cw - 8.0 * z, row - 2.0 * zs));
            if e.whole() {
                pill(app, ui, c, r, e, 11.5);
            } else {
                ui.painter().circle_filled(Pos2::new(r.left() + 5.0 * z, r.center().y), 3.5 * zs, e.color);
                let time = time_label(c.english, e.from.unwrap_or(0));
                let tw = if cw > 150.0 * z { draw::width(ui, &time, sans(11.0 * zs, 400.0)) + 6.0 * z } else { 0.0 };
                if tw > 0.0 {
                    draw::text(ui, r.right() - 2.0 * z, r.top() + 1.0 * zs, row - 2.0 * zs, &time, sans(11.0 * zs, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
                }
                draw::text(ui, r.left() + 13.0 * z, r.top() + 1.0 * zs, row - 2.0 * zs, e.title(), sans(11.5 * zs, 500.0), t.fg, Align2::LEFT_TOP, Some((r.width() - 15.0 * z - tw).max(0.0)));
            }
            event_hit(app, ui, c, r, e, day, asked);
        }
        if todays.len() > shown {
            let more = Rect::from_min_size(Pos2::new(cell.left() + 4.0 * z, y0 + shown as f32 * row), Vec2::new(cw - 8.0 * z, row - 2.0 * zs));
            let mh = ui.interact(more, Id::NULL.with(("cal-more", c.node, k)), Sense::click());
            draw::text(ui, more.left() + 4.0 * z, more.top() + 1.0 * zs, row - 2.0 * zs, &format!("+{} {}", todays.len() - shown, pick(app, "mais", "more")), sans(11.0 * zs, 600.0), if mh.hovered() { t.fg } else { t.fg_muted }, Align2::LEFT_TOP, None);
            if mh.clicked() {
                asked.open = Some((format!("d:{}", ymd(day)), more.left_bottom() + Vec2::new(0.0, 4.0 * z)));
            }
        }
    }
}

// ---- week and day --------------------------------------------------------------------------------------------------

/// `n` days from `first` (7: a week, 1: a day): their names, the all-day row, then the hours.
pub fn days(app: &App, ui: &mut Ui, c: &Cal, area: Rect, first: i64, n: i64, evs: &[Ev], asked: &mut Asked) {
    let (t, z, zs) = (app.theme, c.z, c.zs);
    let gutter = 58.0 * zs;
    let cw = (area.width() - gutter) / n as f32;
    let col = |i: i64| area.left() + gutter + i as f32 * cw;
    let names = if c.english { DAYS_EN } else { DAYS_PT };
    let line = Stroke::new(z.max(0.5), t.border);
    // The days' names; today's number in a pill of the accent.
    for i in 0..n {
        let d = first + i;
        let (_, _, dd) = civil_from_days(d);
        let name = names[weekday(d) as usize];
        let num = dd.to_string();
        let font = sans(14.0 * zs, 500.0);
        let (nw, dw) = (draw::width(ui, name, font), draw::width(ui, &num, font));
        let x = col(i) + cw / 2.0 - (nw + 6.0 * zs + dw) / 2.0;
        draw::text(ui, x, area.top() + 4.0 * zs, 20.0 * zs, name, font, t.fg, Align2::LEFT_TOP, None);
        let nx = x + nw + 6.0 * zs;
        if d == c.today {
            draw::fill(ui, Rect::from_min_size(Pos2::new(nx - 6.0 * zs, area.top() + 3.0 * zs), Vec2::new(dw + 12.0 * zs, 22.0 * zs)), 11.0 * zs, t.accent);
        }
        draw::text(ui, nx, area.top() + 4.0 * zs, 20.0 * zs, &num, font, if d == c.today { super::lists::ink_on(t.accent) } else { t.fg }, Align2::LEFT_TOP, None);
        let hit = ui.interact(Rect::from_min_size(Pos2::new(col(i), area.top()), Vec2::new(cw, 28.0 * zs)), Id::NULL.with(("cal-wname", c.node, i)), Sense::click());
        if hit.clicked() && n > 1 {
            asked.focus = Some((d, Some("day")));
        }
    }
    // The all-day row.
    let whole: Vec<&Ev> = evs.iter().filter(|e| e.whole() && e.last >= first && e.first < first + n).collect();
    let row = 20.0 * zs;
    let all_top = area.top() + 30.0 * zs;
    let all_h = (whole.len().max(1) as f32 * row + 6.0 * zs).min(area.height() * 0.3);
    draw::text(ui, area.left() + gutter - 8.0 * z, all_top + 3.0 * zs, 16.0 * zs, pick(app, "dia todo", "all-day"), sans(11.0 * zs, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
    for (i, e) in whole.iter().enumerate() {
        let (a, b) = ((e.first - first).max(0), (e.last - first).min(n - 1));
        let r = Rect::from_min_max(Pos2::new(col(a) + 2.0 * z, all_top + 3.0 * zs + i as f32 * row), Pos2::new(col(b) + cw - 2.0 * z, all_top + 3.0 * zs + i as f32 * row + row - 2.0 * zs));
        if r.bottom() > all_top + all_h {
            break;
        }
        pill(app, ui, c, r, e, 12.0);
        event_hit(app, ui, c, r, e, e.first.max(first), asked);
    }
    let hours_top = all_top + all_h;
    ui.painter().hline(area.x_range(), hours_top, line);
    // The hours, scrolled to 8:00 the first time.
    let hour = 48.0 * zs;
    let rect = Rect::from_min_max(Pos2::new(area.left(), hours_top + 1.0), area.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    let scrolled = Id::NULL.with(("cal-scrolled", c.node, n));
    let mut area_s = egui::ScrollArea::vertical().id_salt(("cal-hours", c.node, n)).auto_shrink([false, false]);
    if !ui.data(|d| d.get_temp::<bool>(scrolled).unwrap_or(false)) {
        ui.data_mut(|d| d.insert_temp(scrolled, true));
        area_s = area_s.vertical_scroll_offset(8.0 * hour - 6.0 * zs);
    }
    let now = {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + crate::cards::terminal::local_offset_minutes() * 60;
        secs.rem_euclid(86400) / 60
    };
    area_s.show(&mut child, |ui| {
        let (tl, _) = ui.allocate_exact_size(Vec2::new(rect.width(), 24.0 * hour + 8.0 * zs), Sense::hover());
        let top = tl.top() + 6.0 * zs;
        for h in 0..24 {
            let y = top + h as f32 * hour;
            if h > 0 {
                draw::text(ui, tl.left() + gutter - 8.0 * z, y - 8.0 * zs, 16.0 * zs, &time_label(c.english, h * 60), sans(11.0 * zs, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
            }
            ui.painter().hline((tl.left() + gutter)..=tl.right(), y, line);
        }
        for i in 0..n {
            let x = col(i);
            let d = first + i;
            let column = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + cw, top + 24.0 * hour));
            if weekday(d) == 0 || weekday(d) == 6 {
                ui.painter().rect_filled(column, 0.0, t.fg.gamma_multiply(0.025));
            }
            ui.painter().vline(x, column.y_range(), line);
            let hit = ui.interact(column, Id::NULL.with(("cal-col", c.node, n, i)), Sense::click());
            if hit.double_clicked() && let Some(p) = hit.interact_pointer_pos() {
                let m = (((p.y - top) / hour).floor() as i64).clamp(0, 23) * 60;
                asked.add = Some((d, Some(m), p + Vec2::new(0.0, 8.0 * z)));
            }
            // The day's timed events, side by side where they meet (lanes).
            let timed: Vec<&Ev> = evs.iter().filter(|e| !e.whole() && e.first == d).collect();
            let mut lanes: Vec<i64> = vec![];
            let placed: Vec<(usize, &Ev)> = timed.iter().map(|e| {
                let (from, to) = (e.from.unwrap_or(0), e.to.unwrap_or(60));
                let lane = lanes.iter().position(|end| *end <= from).unwrap_or_else(|| { lanes.push(0); lanes.len() - 1 });
                lanes[lane] = to;
                (lane, *e)
            }).collect();
            let lw = (cw - 4.0 * z) / lanes.len().max(1) as f32;
            for (lane, e) in placed {
                let (from, to) = (e.from.unwrap_or(0), e.to.unwrap_or(60).min(1440));
                let r = Rect::from_min_size(Pos2::new(x + 2.0 * z + lane as f32 * lw, top + from as f32 / 60.0 * hour + 1.0), Vec2::new(lw - 2.0 * z, ((to - from) as f32 / 60.0 * hour - 2.0).max(18.0 * zs)));
                draw::fill(ui, r, 4.0 * z, e.color.gamma_multiply(0.3));
                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0 * z, r.height())), 2.0 * z, e.color);
                let inner = r.width() - 12.0 * z;
                draw::text(ui, r.left() + 8.0 * z, r.top() + 2.0 * zs, 17.0 * zs, e.title(), sans(12.0 * zs, 700.0), t.fg, Align2::LEFT_TOP, Some(inner));
                if r.height() > 36.0 * zs {
                    draw::text(ui, r.left() + 8.0 * z, r.top() + 19.0 * zs, 16.0 * zs, &time_label(c.english, from), sans(11.0 * zs, 400.0), t.fg, Align2::LEFT_TOP, Some(inner));
                }
                if let Some(place) = e.v["location"].as_str().filter(|s| !s.is_empty() && r.height() > 54.0 * zs) {
                    draw::text(ui, r.left() + 8.0 * z, r.top() + 35.0 * zs, 16.0 * zs, place, sans(11.0 * zs, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(inner));
                }
                event_hit(app, ui, c, r, e, d, asked);
            }
            // Now: a line of the accent across today, a dot at its start.
            if d == c.today {
                let y = top + now as f32 / 60.0 * hour;
                ui.painter().hline(x..=x + cw, y, Stroke::new(1.5 * z, t.accent));
                ui.painter().circle_filled(Pos2::new(x, y), 4.0 * z, t.accent);
            }
        }
    });
}

// ---- year and the small month ----------------------------------------------------------------------------------------

/// A small month in `r`: its name, the weekdays' letters, its days (`spill`: the days of the months around too). Days
/// with events are tinted with the first one's colour; today is the accent. Answers a day clicked, its name clicked.
pub fn mini(app: &App, ui: &mut Ui, c: &Cal, r: Rect, y: i64, m: i64, evs: &[Ev], spill: bool, key: &str) -> (Option<i64>, bool) {
    let (t, z) = (app.theme, c.z);
    let months = if c.english { MONTHS_EN } else { MONTHS_PT };
    let letters = if c.english { LETTERS_EN } else { LETTERS_PT };
    let cw = r.width() / 7.0;
    let rh = ((r.height() - 40.0 * z) / 6.0).min(cw);
    let size = (rh * 0.42).clamp(8.0 * z, 14.0 * z);
    let (ty, tm, _) = civil_from_days(c.today);
    let current = (y, m) == (ty, tm);
    let title = if spill { format!("{} {y}", months[(m - 1) as usize]) } else { months[(m - 1) as usize].to_owned() };
    draw::text(ui, r.left() + 2.0 * z, r.top(), 20.0 * z, &title, sans(14.0 * z, 700.0), if current && !spill { t.accent } else { t.fg }, Align2::LEFT_TOP, None);
    let named = ui.interact(Rect::from_min_size(r.min, Vec2::new(r.width(), 20.0 * z)), Id::NULL.with(("cal-mini-name", c.node, key)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    for (i, l) in letters.iter().enumerate() {
        draw::text(ui, r.left() + (i as f32 + 0.5) * cw, r.top() + 22.0 * z, 16.0 * z, l, sans(size * 0.9, 500.0), t.fg_muted, Align2::CENTER_TOP, None);
    }
    let first = days_from_civil(y, m, 1);
    let start = first - weekday(first);
    let top = r.top() + 40.0 * z;
    let mut clicked = None;
    for k in 0..42 {
        let d = start + k;
        let (_, dm, dd) = civil_from_days(d);
        if dm != m && !spill {
            continue;
        }
        let center = Pos2::new(r.left() + ((k % 7) as f32 + 0.5) * cw, top + ((k / 7) as f32 + 0.5) * rh);
        let spot = Rect::from_center_size(center, Vec2::splat(rh.min(cw) * 0.9));
        if d == c.today {
            ui.painter().circle_filled(center, spot.width() / 2.0, t.accent);
        } else if let Some(e) = evs.iter().find(|e| e.on(d)) {
            draw::fill(ui, spot, 5.0 * z, e.color.gamma_multiply(0.22));
        }
        let ink = if d == c.today { super::lists::ink_on(t.accent) } else if dm != m { t.fg_muted.gamma_multiply(0.6) } else { t.fg };
        ui.painter().text(center, Align2::CENTER_CENTER, dd.to_string(), egui::FontId::new(size, crate::editor::family(ui, crate::editor::SANS, 0).0), ink);
        let hit = ui.interact(spot, Id::NULL.with(("cal-mini", c.node, key, k)), Sense::click());
        if hit.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hit.clicked() {
            clicked = Some(d);
        }
    }
    (clicked, named)
}

pub fn year(app: &App, ui: &mut Ui, c: &Cal, area: Rect, focus: i64, evs: &[Ev], asked: &mut Asked) {
    let z = c.z;
    let (y, _, _) = civil_from_days(focus);
    let cols = if area.width() > 760.0 * z { 4 } else if area.width() > 480.0 * z { 3 } else { 2 };
    let rows = 12 / cols;
    let (w, h) = (area.width() / cols as f32, area.height() / rows as f32);
    for i in 0..12 {
        let r = Rect::from_min_size(Pos2::new(area.left() + (i % cols) as f32 * w, area.top() + (i / cols) as f32 * h), Vec2::new(w, h)).shrink2(Vec2::new(14.0 * z, 8.0 * z));
        let (day, named) = mini(app, ui, c, r, y, i as i64 + 1, evs, false, &format!("y{i}"));
        if let Some(d) = day {
            asked.focus = Some((d, Some("day")));
        }
        if named {
            asked.focus = Some((days_from_civil(y, i as i64 + 1, 1), Some("month")));
        }
    }
}

// ---- the left column and the search results ------------------------------------------------------------------------------

/// The calendars, each ticked when shown; answers the one clicked.
pub fn calendars_list(app: &mut App, ui: &mut Ui, c: &Cal, r: Rect, cals: &[Value]) -> Option<String> {
    let (t, z) = (app.theme, c.z);
    draw::text(ui, r.left(), r.top(), 18.0 * z, pick(app, "Calendários", "Calendars"), sans(12.0 * z, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
    let mut out = None;
    for (i, cal) in cals.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(r.left(), r.top() + 26.0 * z + i as f32 * 28.0 * z), Vec2::new(r.width(), 24.0 * z));
        let color = cal["color"].as_str().and_then(draw::css_color).unwrap_or(t.accent);
        let shown = cal["hidden"] != true;
        let boxr = Rect::from_min_size(Pos2::new(row.left(), row.center().y - 8.0 * z), Vec2::splat(16.0 * z));
        if shown {
            draw::fill(ui, boxr, 4.0 * z, color);
            app.glyphs.paint(ui, "check", boxr.center() - Vec2::splat(6.0 * z), 12.0 * z, 2.5, super::lists::ink_on(color));
        } else {
            draw::rounded(ui, boxr, 4.0 * z, Color32::TRANSPARENT, Stroke::new(1.5 * z, color));
        }
        draw::text(ui, boxr.right() + 9.0 * z, row.top() + 2.0 * z, 20.0 * z, cal["name"].as_str().unwrap_or_default(), sans(14.0 * z, 400.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 30.0 * z));
        let hit = ui.interact(row, Id::NULL.with(("cal-cal", c.node, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.clicked() {
            out = cal["id"].as_str().map(str::to_owned);
        }
    }
    out
}

/// The search's results: each event's colour, title, day and time, place and what matched; a click shows it.
pub fn results(app: &App, ui: &mut Ui, c: &Cal, r: Rect, q: &str, found: &[(&Ev, &str)], asked: &mut Asked) {
    let (t, z) = (app.theme, c.z);
    ui.painter().vline(r.left(), r.y_range(), Stroke::new(z.max(0.5), t.border));
    draw::text(ui, r.left() + 16.0 * z, r.top() + 10.0 * z, 22.0 * z, pick(app, "Resultados da busca", "Search Results"), sans(15.0 * z, 700.0), t.fg, Align2::LEFT_TOP, None);
    draw::text(ui, r.right() - 12.0 * z, r.top() + 12.0 * z, 20.0 * z, &found.len().to_string(), sans(13.0 * z, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
    ui.painter().hline(r.x_range(), r.top() + 42.0 * z, Stroke::new(z.max(0.5), t.border));
    let list = Rect::from_min_max(Pos2::new(r.left() + 1.0, r.top() + 43.0 * z), r.max);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    let months = if c.english { MONTHS_EN } else { MONTHS_PT };
    let names = if c.english { DAYS_EN } else { DAYS_PT };
    egui::ScrollArea::vertical().id_salt(("cal-results", c.node)).auto_shrink([false, false]).show(&mut child, |ui| {
        if found.is_empty() {
            ui.add_space(14.0 * z);
            ui.label(egui::RichText::new(pick(app, "Nada encontrado", "Nothing found")).color(t.fg_muted).size(12.0 * z));
        }
        for (e, what) in found {
            let (row, hit) = ui.allocate_exact_size(Vec2::new(list.width() - 2.0, 92.0 * z), Sense::click());
            if hit.hovered() {
                ui.painter().rect_filled(row, 0.0, t.bg_hover);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().rect_filled(Rect::from_min_size(row.min + Vec2::new(14.0 * z, 10.0 * z), Vec2::new(4.0 * z, row.height() - 20.0 * z)), 2.0 * z, e.color);
            let x = row.left() + 26.0 * z;
            let w = row.width() - 36.0 * z;
            draw::text(ui, x, row.top() + 8.0 * z, 20.0 * z, e.title(), sans(14.0 * z, 700.0), t.fg, Align2::LEFT_TOP, Some(w));
            let (yy, mm, dd) = civil_from_days(e.first);
            let mut when = format!("{}, {dd} {} {yy}", names[weekday(e.first) as usize], &months[(mm - 1) as usize][..3]);
            if let (Some(a), Some(b)) = (e.from, e.to) {
                when += &format!("  {} – {}", time_label(c.english, a), time_label(c.english, b));
            }
            draw::text(ui, x, row.top() + 29.0 * z, 18.0 * z, &when, sans(12.5 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(w));
            draw::text(ui, x, row.top() + 48.0 * z, 18.0 * z, e.v["location"].as_str().unwrap_or_default(), sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(w));
            let field = match *what { "title" => pick(app, "Título contém", "Title contains"), "location" => pick(app, "Local contém", "Place contains"), _ => pick(app, "Notas contêm", "Notes contain") };
            draw::text(ui, x, row.top() + 66.0 * z, 16.0 * z, &format!("{field} “{}”", q.trim()), sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(w));
            ui.painter().hline(row.x_range(), row.bottom(), Stroke::new(z.max(0.5), t.border));
            if hit.clicked() {
                asked.focus = Some((e.first, None));
                asked.open = Some((format!("e:{}", e.v["id"].as_str().unwrap_or_default()), row.left_top()));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // BUGS #392: an event over several days is on each of them; a hidden calendar's events are not shown; search finds
    // by title, then by place.
    #[test]
    fn events_span_their_days_hide_with_their_calendar_and_are_found() {
        let cals = vec![json!({ "id": "work", "color": "#e5484d" }), json!({ "id": "home", "color": "#3b9cf5", "hidden": true })];
        let events = vec![
            json!({ "id": "a", "title": "Offsite", "date": "2026-10-25", "endDate": "2026-10-26", "time": null, "calendar": "work" }),
            json!({ "id": "b", "title": "Mercado", "date": "2026-10-24", "time": "17:30", "calendar": "home" }),
            json!({ "id": "c", "title": "Design", "date": "2026-10-20", "time": "14:00", "end": "15:00", "location": "Sala Review" }),
        ];
        let evs = shown(&events, &[], &cals);
        assert_eq!(evs.len(), 2);
        let off = evs.iter().find(|e| e.v["id"] == "a").unwrap();
        assert!(off.on(day_of("2026-10-26").unwrap()) && !off.on(day_of("2026-10-27").unwrap()) && off.whole());
        let design = evs.iter().find(|e| e.v["id"] == "c").unwrap();
        assert_eq!((design.from, design.to), (Some(840), Some(900)));
        assert_eq!(search(&evs, "review").iter().map(|(e, w)| (e.v["id"].as_str().unwrap(), *w)).collect::<Vec<_>>(), vec![("c", "location")]);
        assert_eq!(weekday(day_of("2026-10-18").unwrap()), 0);
    }
}
