// Own (owner request 2026-11-18): "Uso dos Agentes", the agents' plan limits as the owner's original app shows them
// (the owner's picture at 150 %: every value below is a measure of it divided by 1.5); the
// Electron page has only the settings' list (settings/agents.rs). In the canvas's corner a glass pill holds one ring per
// agent; it opens a box over it: per agent its rings, name and plan, then each meter ("Limites do plano", "Fable") with
// its windows as a bar of 36 segments, the share and the reset. The numbers are the core's usage state
// (agentUsage.getState / the event agentUsage.onState), never invented.
use crate::App;
use crate::draw;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use serde_json::Value;

#[derive(Default)]
pub struct Usage {
    open: bool,
    asked: bool,
    scroll: f32,
}

// The box: 333.33 wide, a head of 48, a foot of 36, content 16.67 in; rings of 72 (strokes of 8, 2 apart).
const WIDTH: f32 = 333.33;
const HEAD: f32 = 48.0;
const FOOT: f32 = 36.0;
const LEFT: f32 = 16.67;
const RIGHT: f32 = 17.33;
const RING: f32 = 72.0;
// The vertical rhythm, cap top to cap top: ring top to the first meter 89.33, a meter's heading to its window 26, a
// window's label to its bar 18 (bar 25.33 high) and to its reset line 52, a reset line to the next meter 28, to the next
// agent's ring 30.67, to the foot 16; the head to the first ring 17.33.
const TO_METERS: f32 = 89.33;
const HEADING_TO_WINDOW: f32 = 26.0;
const LABEL_TO_BAR: f32 = 18.0;
const BAR_H: f32 = 25.33;
const LABEL_TO_RESET: f32 = 52.0;
const RESET_TO_NEXT: f32 = 28.0;
const RESET_TO_AGENT: f32 = 30.67;
const RESET_TO_FOOT: f32 = 16.0;
const FIRST_RING: f32 = 17.33;
const SEGMENTS: usize = 36;

/// Paints `text` of Geist `size`/`weight` with the top of its capitals at `cap` (Geist: content area 1.3 em, ascent
/// 1.005, capitals .71).
#[allow(clippy::too_many_arguments)]
fn cap(ui: &egui::Ui, x: f32, cap: f32, text: &str, size: f32, weight: f32, color: Color32, anchor: Align2) -> f32 {
    draw::text(ui, x, cap - 0.295 * size, 1.3 * size, text, draw::sans(size, weight), color, anchor, None)
}

/// `c` lightened towards white by `f` (the original's second meter and its bars are lighter shades of the agent).
fn lighter(c: Color32, f: f32) -> Color32 {
    let m = |v: u8| (v as f32 + (255.0 - v as f32) * f).round() as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// One ring of an agent: the share used of one window (None: not known) and the index of its meter, outer first.
fn rings(p: &Value) -> Vec<(Option<f32>, usize)> {
    let meters = p["snapshot"]["meters"].as_array().map(Vec::as_slice).unwrap_or_default();
    p["rings"].as_array().into_iter().flatten().map(|r| {
        let m = meters.iter().position(|m| m["id"] == r["meterID"]);
        let share = m.and_then(|m| meters[m]["windows"].as_array()?.iter().find(|w| w["id"] == r["windowID"]))
            .and_then(|w| w["usedFraction"].as_f64()).map(|f| f.clamp(0.0, 1.0) as f32);
        (share, m.unwrap_or(0))
    }).collect()
}

/// A plan or a usage limit of the agent was reached.
fn reached(p: &Value) -> bool {
    let s = &p["snapshot"];
    s["ordinaryUsageAllowed"] == false || s["meters"].as_array().into_iter().flatten().any(|m| {
        !m["limitReachedReason"].is_null() || m["windows"].as_array().into_iter().flatten().any(|w| w["usedFraction"].as_f64().is_some_and(|f| f >= 1.0))
    })
}

/// The agents shown: the providers that are on, draw a ring and (own, owner request 2026-11-20, BUGS #125) have data, a
/// window of a meter; the core lists only the agents present in the profile. Claude Code first as the original lists them.
fn shown(state: &Value) -> Vec<Value> {
    if state["isEnabled"] != true {
        return vec![];
    }
    let data = |p: &&Value| p["snapshot"]["meters"].as_array().is_some_and(|m| m.iter().any(|m| m["windows"].as_array().is_some_and(|w| !w.is_empty())));
    let mut agents: Vec<Value> = state["providers"].as_array().into_iter().flatten().filter(|p| p["isEnabled"] == true && p["showsRing"] == true).filter(data).cloned().collect();
    agents.sort_by_key(|p| p["id"] != "claude");
    agents
}

/// The switch of Uso dos Agentes in the settings, (on, disabled) for the preference `enabled`. Own (owner request
/// 2026-11-20, BUGS #125): while no agent can show anything it is off and disabled, and it comes on by itself once one
/// can; a person's own off stays off and can always be switched on.
pub fn switch(enabled: bool, state: &Value) -> (bool, bool) {
    let nothing = enabled && shown(state).is_empty();
    (enabled && !nothing, nothing)
}

/// "prolite" -> "Pro Lite", "max" -> "Max": the plan as the agent's CLI names it.
pub fn plan_name(plan: &str) -> String {
    let words = plan.replace(['_', '-'], " ").replace("prolite", "pro lite");
    words.split_whitespace().map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

/// "Redefine em 6 dias" / "em 3 h" / "em 20 min": from now to `resets_at` (ms); none when it passed or is not known.
pub fn resets_in(app: &App, resets_at: f64, now: f64) -> Option<String> {
    let left = (resets_at - now) / 60000.0;
    if !left.is_finite() || left <= 0.0 {
        return None;
    }
    let (n, key) = if left >= 1440.0 { ((left / 1440.0).round(), "usage.resetsDays") } else if left >= 60.0 { ((left / 60.0).round(), "usage.resetsHours") } else { (left.ceil(), "usage.resetsMinutes") };
    Some(app.texts.call(key, &[&n.to_string()]))
}

fn color_of(p: &Value, t: &crate::theme::Theme) -> Color32 {
    p["colorHex"].as_str().and_then(draw::css_color).unwrap_or(t.fg_muted)
}

/// Concentric rings around `c`, outer edge at radius `r`, strokes `w` wide and `gap` apart: the track at a fifth of
/// the ring's colour, the share used from the top, clockwise. A ring of the second meter is a lighter shade.
fn paint_rings(ui: &egui::Ui, c: Pos2, r: f32, w: f32, gap: f32, rings: &[(Option<f32>, usize)], color: Color32) {
    let p = ui.painter();
    for (i, (share, meter)) in rings.iter().enumerate() {
        let radius = r - w / 2.0 - i as f32 * (w + gap);
        if radius <= w / 2.0 {
            break;
        }
        let ink = lighter(color, if *meter > 0 { 0.25 } else { 0.0 });
        // An arc from `from` to `to` (shares of the turn, from the top, clockwise) with round ends, as the original's.
        let arc = |from: f32, to: f32, ink: Color32| {
            let n = (96.0 * (to - from)).ceil().max(2.0) as usize;
            let points: Vec<Pos2> = (0..=n).map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (from + (to - from) * k as f32 / n as f32);
                c + Vec2::new(a.cos(), a.sin()) * radius
            }).collect();
            for end in [points[0], points[n]] {
                p.circle_filled(end, w / 2.0, ink);
            }
            p.add(Shape::line(points, Stroke::new(w, ink)));
        };
        let f = share.unwrap_or(0.0);
        if f < 1.0 {
            arc(f, 1.0, ink.gamma_multiply(0.2));
        }
        if f > 0.0 {
            arc(0.0, f, ink);
        }
    }
}

/// The width the pill takes in the corner (none while no agent is shown): rings of 20, 26 apart, 8 in.
pub fn pill_width(app: &mut App) -> Option<f32> {
    let n = shown(&state(app)).len();
    (n > 0).then_some(16.0 + n as f32 * 20.0 + (n as f32 - 1.0) * 6.0)
}

/// The usage state as the core last sent it, asked once when none came yet.
fn state(app: &mut App) -> Value {
    let enabled = app.store.state.preferences["agentUsageEnabled"] == true;
    if app.settings_ui.usage.as_ref().map(|(on, _)| *on) != Some(enabled) && !app.usage.asked {
        app.usage.asked = true;
        let state = app.store.call("agentUsage.getState", vec![]).unwrap_or(Value::Null);
        app.settings_ui.usage = Some((enabled, state));
    }
    if app.settings_ui.usage.as_ref().map(|(on, _)| *on) != Some(enabled) {
        app.usage.asked = false; // the preference changed since: ask again next frame
    }
    app.settings_ui.usage.as_ref().map(|(_, s)| s.clone()).unwrap_or(Value::Null)
}

/// The pill at `rect` in the canvas's corner and, while it is open, the box over it.
pub fn corner(app: &mut App, ui: &mut egui::Ui, rect: Rect, overlays: &mut Vec<Rect>) {
    let t = app.theme;
    let agents = shown(&state(app));
    draw::glass(ui, rect, &t);
    overlays.push(rect);
    let r = ui.interact(rect, Id::NULL.with("ork-usage-pill"), Sense::click()).on_hover_text(app.texts.get("usage.title"));
    for (i, p) in agents.iter().enumerate() {
        let c = Pos2::new(rect.left() + 18.0 + i as f32 * 26.0, rect.center().y);
        let rs = rings(p);
        // One ring is 3 wide; two or more are 2.67, 0.67 apart (measured).
        let (w, gap) = if rs.len() > 1 { (2.67, 0.67) } else { (3.0, 0.0) };
        paint_rings(ui, c, 10.0, w, gap, &rs, color_of(p, &t));
        if reached(p) {
            ui.painter().circle(c + Vec2::new(8.67, 7.33), 3.0, t.warning, Stroke::new(1.0, t.bg));
        }
    }
    if r.clicked() {
        app.usage.open = !app.usage.open;
    }
    if app.usage.open {
        panel(app, ui, &agents, rect);
    }
}

/// The windows of each meter of an agent, and whether its meters carry a heading (only when there are several).
fn meters(p: &Value) -> (Vec<Value>, bool) {
    let m = p["snapshot"]["meters"].as_array().cloned().unwrap_or_default();
    let headed = m.len() > 1;
    (m, headed)
}

/// The height of an agent's block from its ring's top to its last reset line's cap top (or its hint).
fn block(p: &Value) -> f32 {
    let (meters, headed) = meters(p);
    let mut y = TO_METERS;
    let windows: usize = meters.iter().map(|m| m["windows"].as_array().map_or(0, Vec::len)).sum();
    if windows == 0 {
        return y;
    }
    for (i, m) in meters.iter().enumerate() {
        if headed {
            y += HEADING_TO_WINDOW;
        }
        let n = m["windows"].as_array().map_or(0, Vec::len);
        y += n as f32 * LABEL_TO_RESET + n.saturating_sub(1) as f32 * RESET_TO_NEXT;
        if i + 1 < meters.len() && n > 0 {
            y += RESET_TO_NEXT;
        }
    }
    y
}

fn panel(app: &mut App, ui: &mut egui::Ui, agents: &[Value], pill: Rect) {
    let t = app.theme;
    let x = app.texts;
    let now = ork_core::now_ms();
    let content = if agents.is_empty() { 48.0 } else { FIRST_RING + agents.iter().map(block).sum::<f32>() + (agents.len() - 1) as f32 * RESET_TO_AGENT + RESET_TO_FOOT };
    let room = (pill.top() - 8.0 - 60.0).max(160.0);
    let height = (HEAD + content + FOOT).min(room).min(564.67);
    // 8 over the pill, right edges 8 apart (measured).
    let rect = Rect::from_min_size(Pos2::new(pill.right() - 8.0 - WIDTH, pill.top() - 8.0 - height), Vec2::new(WIDTH, height));
    let mut refresh = false;
    let mut settings = false;
    let id = Id::NULL.with("ork-usage-panel");
    let open = crate::cards::tools::floating(app, ui, id, rect, pill, |app, ui, rect| {
        let l = rect.left();
        // Head: "Uso dos Agentes" 13/600, the refresh tool centred 16.67 from the right.
        cap(ui, l + LEFT, rect.top() + 19.33, x.get("usage.title"), 13.0, 600.0, t.fg, Align2::LEFT_TOP);
        let again = Rect::from_center_size(Pos2::new(rect.right() - LEFT, rect.top() + HEAD / 2.0), Vec2::splat(26.0));
        let r = ui.interact(again, id.with("refresh"), Sense::click()).on_hover_text(x.get("settings.usage.refresh"));
        if r.hovered() {
            ui.painter().circle_filled(again.center(), 13.0, t.bg_hover);
        }
        // The original's glyph is 12 (its ink 10 wide).
        crate::ui::glyph(app, ui, "refresh-cw", again.center() - Vec2::splat(6.0), 12.0, t.fg);
        refresh = r.clicked();
        ui.painter().hline(rect.x_range(), rect.top() + HEAD, Stroke::new(1.0, t.border));
        ui.painter().hline(rect.x_range(), rect.bottom() - FOOT, Stroke::new(1.0, t.border));
        // Foot: "Configurações…" 10.5 in the accent, 10 from the right.
        let link = x.get("usage.settings");
        let lw = draw::width(ui, link, draw::sans(10.5, 400.0));
        let link_rect = Rect::from_min_size(Pos2::new(rect.right() - 10.0 - lw, rect.bottom() - FOOT / 2.0 - 7.0), Vec2::new(lw, 14.0));
        let lr = ui.interact(link_rect, id.with("settings"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        cap(ui, link_rect.left(), rect.bottom() - FOOT / 2.0 - 3.73, link, 10.5, 400.0, if lr.hovered() { t.accent_text().gamma_multiply(0.8) } else { t.accent_text() }, Align2::LEFT_TOP);
        settings = lr.clicked();
        // The body scrolls when it is taller than the room.
        let body = Rect::from_min_max(Pos2::new(l, rect.top() + HEAD + 1.0), Pos2::new(rect.right(), rect.bottom() - FOOT));
        let over = (content - body.height()).max(0.0);
        if ui.rect_contains_pointer(body) {
            app.usage.scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        app.usage.scroll = app.usage.scroll.clamp(0.0, over);
        let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(body));
        clip.set_clip_rect(body.intersect(ui.clip_rect()));
        let ui = &mut clip;
        let (left, right) = (l + LEFT, rect.right() - RIGHT);
        let mut y = rect.top() + HEAD + FIRST_RING - app.usage.scroll;
        if agents.is_empty() {
            cap(ui, left, y, x.get("usage.none"), 12.0, 400.0, t.fg_muted, Align2::LEFT_TOP);
        }
        for p in agents {
            let color = color_of(p, &t);
            paint_rings(ui, Pos2::new(left + RING / 2.0, y + RING / 2.0), RING / 2.0, 8.0, 2.0, &rings(p), color);
            // Name 13/600, plan 11 in the muted ink, the warning 11 with its orange triangle, 13.33 right of the ring.
            let tx = left + RING + 13.33;
            let plan = p["snapshot"]["plan"].as_str().map(plan_name).or_else(|| (p["phase"]["kind"] != "ready").then(|| x.get("usage.waiting").to_owned()));
            let warn = reached(p);
            let name_cap = match (plan.is_some(), warn) { (_, true) => 11.33, (true, false) => 21.33, (false, false) => 31.33 };
            cap(ui, tx, y + name_cap, p["name"].as_str().unwrap_or_default(), 13.0, 600.0, t.fg, Align2::LEFT_TOP);
            if let Some(plan) = &plan {
                cap(ui, tx, y + name_cap + 20.67, plan, 11.0, 400.0, t.fg_muted, Align2::LEFT_TOP);
            }
            if warn {
                let wy = y + name_cap + if plan.is_some() { 37.33 } else { 20.67 };
                crate::ui::glyph(app, ui, "triangle-alert", Pos2::new(tx, wy - 2.0), 12.0, t.warning);
                cap(ui, tx + 16.0, wy, x.get("usage.reached"), 11.0, 400.0, t.fg_muted, Align2::LEFT_TOP);
            }
            let (meters, headed) = meters(p);
            let mut c = y + TO_METERS;
            let windows: usize = meters.iter().map(|m| m["windows"].as_array().map_or(0, Vec::len)).sum();
            if windows == 0 {
                let hint = x.get(if p["phase"]["kind"] == "ready" { "usage.noLimits" } else { "usage.waitingHint" });
                draw::text(ui, left, c - 0.295 * 10.0, 14.0, hint, draw::sans(10.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(right - left));
            }
            for (mi, m) in meters.iter().enumerate() {
                let label = if m["label"]["key"] == "plan" || m["id"] == p["id"] { x.get("usage.planLimits").to_owned() } else { m["label"]["text"].as_str().unwrap_or_default().to_owned() };
                if headed {
                    cap(ui, left, c, &label, 11.0, 500.0, t.fg_muted, Align2::LEFT_TOP);
                    c += HEADING_TO_WINDOW;
                }
                let ws = m["windows"].as_array().cloned().unwrap_or_default();
                for (wi, w) in ws.iter().enumerate() {
                    let weekly = w["durationSeconds"].as_f64().map_or(w["id"] != "primary", |d| d > 86400.0);
                    // A window of no known span (an Antigravity bucket) is named as its source names it.
                    let name = w["title"]["text"].as_str().filter(|_| w["durationSeconds"].is_null()).unwrap_or(x.get(if weekly { "usage.weekly" } else { "usage.session" }));
                    cap(ui, left, c, name, 12.0, 400.0, t.fg, Align2::LEFT_TOP);
                    let share = w["usedFraction"].as_f64();
                    let value = share.map_or_else(|| x.get("settings.usage.unknown").to_owned(), |f| format!("{}%", (f * 100.0).round()));
                    cap(ui, right, c, &value, 12.0, 600.0, t.fg, Align2::RIGHT_TOP);
                    // 36 segments of 5.33, 2.98 apart: the used ones a lighter shade of the agent, the rest at a fifth.
                    let used_ink = lighter(color, if mi > 0 { 0.38 } else { 0.17 });
                    let pitch = (right - left + 2.98) / SEGMENTS as f32;
                    let used = share.map_or(0, |f| (f.clamp(0.0, 1.0) * SEGMENTS as f64).round() as usize);
                    for k in 0..SEGMENTS {
                        let s = Rect::from_min_size(Pos2::new(left + k as f32 * pitch, c + LABEL_TO_BAR), Vec2::new(pitch - 2.98, BAR_H));
                        ui.painter().rect_filled(s, draw::radius_of(s.width() / 2.0), if k < used { used_ink } else { lighter(color, if mi > 0 { 0.25 } else { 0.0 }).gamma_multiply(0.2) });
                    }
                    if let Some(reset) = w["resetsAt"].as_str().and_then(|r| resets_in(app, ork_core::parse_date(r), now)) {
                        cap(ui, left, c + LABEL_TO_RESET, &reset, 10.0, 400.0, t.fg_muted, Align2::LEFT_TOP);
                    }
                    if wi + 1 < ws.len() {
                        c += LABEL_TO_RESET + RESET_TO_NEXT;
                    } else {
                        c += LABEL_TO_RESET;
                    }
                }
                if mi + 1 < meters.len() && !ws.is_empty() {
                    c += RESET_TO_NEXT;
                }
            }
            y += block(p) + RESET_TO_AGENT;
        }
    });
    if open.is_none() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.usage.open = false;
    }
    if refresh {
        let _ = app.store.call("agentUsage.refreshAll", vec![]);
        app.settings_ui.usage = Some((app.store.state.preferences["agentUsageEnabled"] == true, app.store.call("agentUsage.getState", vec![]).unwrap_or(Value::Null)));
    }
    if settings {
        app.usage.open = false;
        crate::settings::open_at(app, "agents", "usage");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rings_follow_the_windows_they_name_and_a_reached_limit_is_seen() {
        let p = json!({ "rings": [{ "meterID": "claude", "windowID": "secondary" }, { "meterID": "claude-fable", "windowID": "weekly" }, { "meterID": "x", "windowID": "y" }],
            "snapshot": { "ordinaryUsageAllowed": true, "meters": [
                { "id": "claude", "limitReachedReason": null, "windows": [{ "id": "secondary", "usedFraction": 0.78 }] },
                { "id": "claude-fable", "limitReachedReason": null, "windows": [{ "id": "weekly", "usedFraction": 0.75 }] }] } });
        assert_eq!(rings(&p), vec![(Some(0.78), 0), (Some(0.75), 1), (None, 0)]);
        assert!(!reached(&p));
        let mut full = p.clone();
        full["snapshot"]["meters"][0]["windows"][0]["usedFraction"] = json!(1.0);
        assert!(reached(&full));
        assert_eq!((plan_name("prolite"), plan_name("max"), plan_name("pro")), ("Pro Lite".to_owned(), "Max".to_owned(), "Pro".to_owned()));
        // The original's Claude block: two meters of one window each, ring top to the last reset line.
        assert!((block(&p) - (TO_METERS + 2.0 * HEADING_TO_WINDOW + 2.0 * LABEL_TO_RESET + RESET_TO_NEXT)).abs() < 0.01);
    }

    // Bug 125 (owner, 2026-11-20): an agent shows only with data; with nothing to show the corner draws nothing and the
    // setting is off and disabled, on again by itself once something can show; a person's own off stays off.
    #[test]
    fn only_agents_with_data_show_and_the_setting_follows() {
        let agent = |id: &str, windows: Value| json!({ "id": id, "isEnabled": true, "showsRing": true, "snapshot": if windows.is_null() { Value::Null } else { json!({ "meters": [{ "id": id, "windows": windows }] }) } });
        let waiting = json!({ "isEnabled": true, "providers": [agent("codex", Value::Null), agent("antigravity", json!([]))] });
        assert!(shown(&waiting).is_empty());
        assert_eq!(switch(true, &waiting), (false, true), "nothing to show: off and disabled");
        assert_eq!(switch(true, &Value::Null), (false, true));
        let mut ready = waiting.clone();
        ready["providers"].as_array_mut().unwrap().push(agent("claude", json!([{ "id": "secondary", "usedFraction": 0.4 }])));
        assert_eq!(shown(&ready).iter().map(|p| p["id"].as_str().unwrap()).collect::<Vec<_>>(), ["claude"]);
        assert_eq!(switch(true, &ready), (true, false), "on by itself once something can show");
        assert_eq!(switch(false, &json!({ "isEnabled": false, "providers": [] })), (false, false), "a person's own off stays off and can be switched on");
    }
}
