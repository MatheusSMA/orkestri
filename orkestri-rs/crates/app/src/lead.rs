// Own (owner request 2026-11-25, BUGS #302, #331): Lead mode. A crown among the canvas' corner controls (shown while a
// workspace has a Maestro terminal) opens, growing out of it, a chat with the Lead: its own AI, which sees every terminal
// and answers the person; a terminal marked with `@` is one it looks at closely. It sends a message to terminals (marked
// as the Lead's, and as a Maestro's prompt, `<orkestri-maestro />`) only when the person asks it to.
use crate::App;
use crate::cards::tools::{self, pick};
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 580.0;
/// The mention of every terminal in automatic mode (BUGS #669; `@allMaestro` and `@todos`, the older ones, say the same)
/// and of every terminal.
const MAESTROS: &str = "@allAuto";
const ALL: &str = "@all";

/// A terminal the Lead sees: its id and name, its workspace's id and name, and whether it is a Maestro.
#[derive(Debug, PartialEq)]
pub(crate) struct Maestro {
    pub(crate) terminal: String,
    pub(crate) name: String,
    pub(crate) workspace: String,
    pub(crate) place: String,
    pub(crate) maestro: bool,
}

/// Own (owner request 2026-11-26, BUGS #307, #323): every terminal of every workspace, not only the open one's
/// Maestros (the Lead sees them all; it speaks only to the ones marked).
pub(crate) fn maestros(workspaces: &[Value]) -> Vec<Maestro> {
    workspaces.iter().filter(|w| w["readOnly"] != true).flat_map(|w| {
        w["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "terminal").map(|n| &n["content"]["terminal"]).filter_map(move |t| Some(Maestro {
            terminal: t["id"].as_str()?.to_owned(),
            name: t["name"].as_str().unwrap_or("Terminal").to_owned(),
            workspace: w["id"].as_str().unwrap_or_default().to_owned(),
            place: w["name"].as_str().unwrap_or_default().to_owned(),
            maestro: t["isManager"] == true,
        }))
    }).collect()
}

fn automatic(app: &App, n: usize) -> &str { if n == 1 { pick(app, "automático", "automatic") } else { pick(app, "automáticos", "automatic") } }

/// The message as a terminal gets it: the Lead's, to whom; a Maestro also gets it as a Maestro's prompt.
fn message(text: &str, to: &str, maestro: bool) -> String {
    let body = format!("[Lead, to {to}] {}", text.trim());
    if maestro { format!("{body}\n<orkestri-maestro />") } else { body }
}

/// Own (owner request 2026-11-26, BUGS #309, #323): the terminals a message is for: the ones it names (`@Name`, the
/// longest name first, so `@Codex #2` is not also `@Codex`), every Maestro with `@allMaestro` (or `@todos`), every
/// terminal with `@all`; none when it names nobody (then only the Lead's AI answers).
fn targets(text: &str, list: &[Maestro]) -> Vec<usize> {
    let mut rest = text.to_lowercase();
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(list[i].name.chars().count()));
    let mut named = vec![];
    for i in order {
        let tag = format!("@{}", list[i].name.to_lowercase());
        if rest.contains(&tag) {
            rest = rest.replace(&tag, " ");
            named.push(i);
        }
    }
    for group in [MAESTROS.to_lowercase(), "@allmaestro".to_owned(), "@todos".to_owned()] {
        if rest.contains(&group) {
            rest = rest.replace(&group, " ");
            named.extend((0..list.len()).filter(|&i| list[i].maestro));
        }
    }
    if rest.contains(ALL) {
        named = (0..list.len()).collect();
    }
    named.sort();
    named.dedup();
    named
}

/// An `@` being typed before `cursor` (in chars): its place and what follows it, while a choice starts with that.
fn query(text: &str, cursor: usize, choices: &[String]) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    let at = chars[..cursor].iter().rposition(|c| *c == '@')?;
    if at > 0 && !chars[at - 1].is_whitespace() {
        return None;
    }
    let typed: String = chars[at + 1..cursor].iter().collect();
    let low = typed.to_lowercase();
    choices.iter().any(|c| c.to_lowercase().contains(&low)).then_some((at, typed))
}

/// Own (owner checklist 2026-11-27, BUGS #341): a row of the `@` menu: a group, a workspace (no `tag`: choosing it
/// folds it), a terminal, or a card connected to one; `key` names it in `folds`.
#[derive(Clone, Debug)]
struct Pick {
    depth: usize,
    key: String,
    label: String,
    side: String,
    tag: Option<String>,
    kids: bool,
    open: bool,
    /// Its icon and colour (BUGS #342: a terminal's agent logo in the terminal's colour).
    glyph: Option<(&'static str, Option<Color32>)>,
}

/// The `@` menu's rows. As a tree (`flat` false): the groups, then each workspace (the open one unfolded at first), its
/// terminals, and each terminal's connections when it is unfolded; `folds` keeps what was folded or unfolded. Flat: the
/// groups, terminals and connections whose name has `typed`, each once.
fn picks(app: &App, list: &[Maestro], folds: &[(String, bool)], typed: &str, flat: bool) -> Vec<Pick> {
    let low = typed.to_lowercase();
    let fits = |s: &str| s.to_lowercase().contains(&low);
    let is_open = |key: &str, default: bool| folds.iter().rev().find(|f| f.0 == key).map_or(default, |f| f.1);
    let row = |depth: usize, key: String, label: &str, side: &str, tag: bool, kids: bool, open: bool| Pick {
        depth, key, label: label.to_owned(), side: side.to_owned(), tag: tag.then(|| label.to_owned()), kids, open, glyph: None,
    };
    let prefs = &app.store.state.preferences;
    let icon = |n: &Value| match n["content"]["kind"].as_str() {
        Some("terminal") => (crate::cards::terminal::glyph_of(&n["content"]["terminal"], prefs), crate::cards::terminal::tint(&n["content"]["terminal"])),
        _ => (crate::canvas::glyph_of(n, prefs), None),
    };
    let mut out = vec![];
    for (tag, side) in [(&MAESTROS[1..], pick(app, "todos os automáticos", "every automatic terminal")), (&ALL[1..], pick(app, "todos os terminais", "every terminal"))] {
        if fits(tag) {
            out.push(row(0, tag.to_owned(), tag, side, true, false, false));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for w in app.store.state.workspaces.iter().filter(|w| w["readOnly"] != true) {
        let wid = w["id"].as_str().unwrap_or_default();
        let terms: Vec<&Maestro> = list.iter().filter(|m| m.workspace == wid).collect();
        if terms.is_empty() {
            continue;
        }
        let wkey = format!("w:{wid}");
        let wopen = is_open(&wkey, app.active_id() == Some(wid));
        if !flat {
            let name = w["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(pick(app, "Espaço de trabalho", "Workspace"));
            out.push(row(0, wkey.clone(), name, &format!("{} {}", terms.len(), pick(app, "terminais", "terminals")), false, true, wopen));
            if !wopen {
                continue;
            }
        }
        let nodes: &[Value] = w["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
        let links = crate::canvas::links_of(w);
        for m in terms {
            let node = nodes.iter().find(|n| n["content"]["terminal"]["id"] == m.terminal.as_str());
            let card = node.and_then(|n| n["id"].as_str()).unwrap_or_default();
            let own = node.map(&icon);
            let ends = |x: &str| x == m.terminal || x == card;
            let near: Vec<(String, String, (&'static str, Option<Color32>))> = links.iter().filter_map(|(_, a, b)| {
                let other = if ends(a) { b } else if ends(b) { a } else { return None };
                let n = nodes.iter().find(|n| n["id"] == other.as_str() || n["content"]["terminal"]["id"] == other.as_str())?;
                let kind = n["content"]["kind"].as_str().unwrap_or_default();
                let title = match crate::cards::title_of(n) {
                    t if t.trim().is_empty() && kind == "terminal" => "Terminal".to_owned(),
                    t => t,
                };
                let kind = crate::wire::PHONE_KINDS.iter().find(|k| k.0 == kind).map_or(kind, |k| k.1);
                (!title.trim().is_empty()).then(|| (title, kind.to_owned(), icon(n)))
            }).collect();
            let tkey = format!("t:{}", m.terminal);
            if flat {
                if fits(&m.name) && seen.insert(m.name.clone()) {
                    out.push(Pick { glyph: own, ..row(0, tkey.clone(), &m.name, &m.place, true, false, false) });
                }
                for (title, _, glyph) in &near {
                    if fits(title) && seen.insert(title.clone()) {
                        out.push(Pick { glyph: Some(*glyph), ..row(0, format!("{tkey}>{title}"), title, &format!("{} {}", pick(app, "ligado a", "linked to"), m.name), true, false, false) });
                    }
                }
                continue;
            }
            let topen = is_open(&tkey, false);
            out.push(Pick { glyph: own, ..row(1, tkey.clone(), &m.name, if m.maestro { pick(app, "automático", "automatic") } else { "" }, true, !near.is_empty(), topen) });
            if topen {
                for (title, kind, glyph) in near {
                    out.push(Pick { glyph: Some(glyph), ..row(2, format!("{tkey}>{title}"), &title, &kind, true, false, false) });
                }
            }
        }
    }
    out
}

/// Own (owner checklist 2026-11-27, BUGS #341): the `@` tree for the phone (wire.rs `/api/tree`): the rows of `picks`
/// with every workspace and terminal unfolded; the page folds them itself. A row's `agent` and `color` give its icon.
pub(crate) fn tree(app: &App) -> Value {
    let list = maestros(&app.store.state.workspaces);
    let mut folds: Vec<(String, bool)> = app.store.state.workspaces.iter().filter_map(|w| Some((format!("w:{}", w["id"].as_str()?), true))).collect();
    folds.extend(list.iter().map(|m| (format!("t:{}", m.terminal), true)));
    let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    Value::Array(picks(app, &list, &folds, "", false).into_iter().map(|p| {
        let agent = match p.glyph.map(|g| g.0) {
            Some("agent-claude") => "claude",
            Some("agent-codex") => "codex",
            Some("agent-antigravity") => "antigravity",
            _ if p.key.starts_with("t:") && !p.key.contains('>') => "shell",
            _ => "",
        };
        json!({ "depth": p.depth, "key": p.key, "label": p.label, "side": p.side, "tag": p.tag, "kids": p.kids, "agent": agent,
            "color": p.glyph.and_then(|g| g.1).map(hex) })
    }).collect())
}

/// `text` with chars `from..to` replaced by `@name `, and where the cursor goes after it.
fn put(text: &str, from: usize, to: usize, name: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let tag = format!("@{name} ");
    let out = chars[..from].iter().copied().chain(tag.chars()).chain(chars[to.min(chars.len())..].iter().copied()).collect();
    (out, from + tag.chars().count())
}

/// The field's text with the mention of `name` added at its end (`None`: every mention taken out, the groups too).
fn mark(text: &str, list: &[Maestro], name: Option<&str>) -> String {
    let Some(name) = name else {
        let mut out = text.replace(MAESTROS, "").replace("@allMaestro", "").replace("@todos", "");
        let mut names: Vec<&str> = list.iter().map(|m| m.name.as_str()).collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.chars().count())); // "@Codex #2" before "@Codex"
        for name in names {
            out = out.replace(&format!("@{name}"), "");
        }
        let out = out.replace(ALL, "");
        return out.split_whitespace().collect::<Vec<_>>().join(" ");
    };
    let base = text.trim_end();
    if base.is_empty() { format!("@{name} ") } else { format!("{base} @{name} ") }
}

/// Own (owner report 2026-11-26, BUGS #331): a message to the Lead is always a question to its AI, which sends nothing
/// on its own. The terminals the message marks (`@Name`, `@allMaestro`, `@all`) are only what it looks at (the last
/// lines of their screens); none marked, it sees every terminal and the Maestros' screens. It sends to a terminal only
/// when the person says so (its answer's `SEND` lines, `flush`). Also Wire's (wire.rs).
pub(crate) fn send(app: &mut App, list: &[Maestro], text: &str) {
    let marked = targets(text, list);
    let names = marked.iter().map(|&i| list[i].name.as_str()).collect::<Vec<_>>().join(", ");
    let mut context = if marked.is_empty() { seen(app, list) } else { screens(app, list, &marked) };
    // Own (owner checklist 2026-11-27, BUGS #341): a note chosen in the `@` menu (a terminal's connection) goes to the
    // Lead's AI with its text.
    let notes = mentioned_notes(app, text);
    if !notes.is_empty() {
        context = format!("{context}\n\n{notes}");
    }
    let choice = crate::lead_ai::Choice::of(&app.store.state.preferences);
    let terminals: Vec<String> = list.iter().map(|m| m.name.clone()).collect();
    crate::lead_ai::sent(text.trim(), names, choice, context, &terminals, !app.texts.english);
}

/// The notes `text` mentions (`@Title`), each with its text (6000 characters at most).
fn mentioned_notes(app: &mut App, text: &str) -> String {
    let low = text.to_lowercase();
    let found: Vec<(String, String, String)> = app.store.state.workspaces.iter().flat_map(|w| {
        let ws = w["id"].as_str().unwrap_or_default().to_owned();
        let low = &low;
        w["nodes"].as_array().into_iter().flatten().filter(|n| n["content"]["kind"] == "stickyNote").filter_map(move |n| {
            let title = crate::cards::title_of(n);
            (!title.trim().is_empty() && low.contains(&format!("@{}", title.to_lowercase()))).then(|| (ws.clone(), n["id"].as_str().unwrap_or_default().to_owned(), title))
        }).collect::<Vec<_>>()
    }).collect();
    found.into_iter().map(|(ws, id, title)| {
        let body = app.store.call("note.read", vec![json!(ws), json!(id)]).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        format!("- note \"{title}\":\n{}", body.chars().take(6000).collect::<String>())
    }).collect::<Vec<_>>().join("\n\n")
}

/// The marked terminals as the Lead's AI sees them: each with its workspace and the last 60 lines of its screen.
fn screens(app: &App, list: &[Maestro], marked: &[usize]) -> String {
    marked.iter().map(|&i| {
        let m = &list[i];
        let lines: Vec<String> = app.terminals.manager.as_ref().and_then(|g| g.logical_lines(&m.terminal, 120)).unwrap_or_default()
            .into_iter().map(|l| l.text.trim_end().to_owned()).filter(|l| !l.trim().is_empty()).collect();
        format!("- {} (workspace \"{}\"{}), last lines of its screen:\n{}", m.name, m.place, if m.maestro { ", automatic mode" } else { "" }, lines[lines.len().saturating_sub(60)..].join("\n"))
    }).collect::<Vec<_>>().join("\n\n")
}

/// The Lead's sends: each answer's `SEND` lines delivered to the terminals they name (a name, `allMaestro`, `all`),
/// marked as the Lead's; who got them is kept in the round.
fn flush(app: &mut App, list: &[Maestro]) {
    let mut rounds = crate::lead_ai::ROUNDS.lock().unwrap();
    for round in rounds.iter_mut() {
        let sends = std::mem::take(&mut *round.outbox.lock().unwrap());
        for (to, body) in sends {
            for i in targets(&format!("@{to}"), list) {
                let prompt = message(&body, &list[i].name, list[i].maestro);
                if app.store.call("prompter.deliver", vec![json!(list[i].terminal), json!(prompt), json!([{ "kind": "text", "text": prompt }])]).is_ok() {
                    round.delivered.push(list[i].name.clone());
                }
            }
        }
    }
}

/// What the Lead's AI is shown for a question to it: each terminal (its workspace, a Maestro or not) and the last lines
/// of each Maestro's screen.
fn seen(app: &App, list: &[Maestro]) -> String {
    list.iter().map(|m| {
        let head = format!("- {} (workspace \"{}\"{})", m.name, m.place, if m.maestro { ", automatic mode" } else { "" });
        if !m.maestro {
            return head;
        }
        let lines: Vec<String> = app.terminals.manager.as_ref().and_then(|g| g.logical_lines(&m.terminal, 60)).unwrap_or_default()
            .into_iter().map(|l| l.text.trim_end().to_owned()).filter(|l| !l.trim().is_empty()).collect();
        format!("{head}, last lines of its screen:\n{}", lines[lines.len().saturating_sub(20)..].join("\n"))
    }).collect::<Vec<_>>().join("\n")
}

/// Own (owner request 2026-11-26, BUGS #313): the message with `marks` as its mentions, at its start (none: no mention,
/// a question for the Lead's AI).
pub(crate) fn with_marks(text: &str, list: &[Maestro], marks: &[usize]) -> String {
    let body = mark(text, list, None);
    let tags: Vec<String> = marks.iter().map(|&i| format!("@{}", list[i].name)).collect();
    match (tags.is_empty(), body.is_empty()) {
        (true, _) => body,
        (false, true) => format!("{} ", tags.join(" ")),
        (false, false) => format!("{} {body}", tags.join(" ")),
    }
}

/// Own (BUGS #313, #323): terminal `i`'s `@` pressed: marked (by name or by a group), it is unmarked; else marked.
fn toggle(text: &str, list: &[Maestro], i: usize) -> Vec<usize> {
    let mut now = targets(text, list);
    if let Some(at) = now.iter().position(|&k| k == i) { now.remove(at); } else { now.push(i); now.sort(); }
    now
}

/// The crown, `button` among the corner controls; and, open, the panel above the corner, its right edge at `right`.
/// Returns the card to bring to the middle (a Maestro's pill clicked): the canvas is borrowed out of `app` meanwhile.
pub fn corner(app: &mut App, ui: &mut egui::Ui, button: Rect, right: f32, overlays: &mut Vec<Rect>) -> Option<String> {
    if !app.modules.on("lead") {
        return None;
    }
    let list = maestros(&app.store.state.workspaces);
    if !list.iter().any(|m| m.maestro) {
        return None;
    }
    flush(app, &list);
    let t = app.theme;
    let open_id = Id::new("ork-lead-open");
    let open: bool = ui.data(|d| d.get_temp(open_id)).unwrap_or(false);
    overlays.push(button);
    let tip = pick(app, "Lead: falar com os terminais", "Lead: speak to the terminals");
    let hit = ui.interact(button.expand(4.0), open_id.with("pet"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    if hit.clicked() {
        ui.data_mut(|d| d.insert_temp(open_id, !open));
    }
    if app.store.state.preferences["leadPet"] == false {
        crown(app, ui, button, &list, hit.hovered() || open);
    } else {
        pet(app, ui, button, &list, hit.hovered(), open);
    }
    // It grows out of the crown, and folds back into it.
    let shown = ui.ctx().animate_bool_with_time_and_easing(open_id.with("anim"), open, 0.22, crate::ui::motion::ease);
    if shown <= 0.0 {
        return None;
    }
    if shown < 1.0 {
        ui.ctx().request_repaint();
    }
    let full = Rect::from_min_max(Pos2::new(right - WIDTH, button.top() - 8.0 - HEIGHT), Pos2::new(right, button.top() - 8.0));
    let from = Rect::from_center_size(button.center(), Vec2::splat(36.0));
    let r = Rect::from_min_max(from.min.lerp(full.min, shown), from.max.lerp(full.max, shown));
    overlays.push(r);
    let fade = |c: Color32| c.gamma_multiply(shown);
    egui::Area::new(open_id.with("panel")).order(egui::Order::Foreground).fixed_pos(r.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(r.size());
        let _ = ui.interact(r, open_id.with("paper"), Sense::click());
        crate::cards::tools::shadow(ui.painter(), r, 14.0, 8.0, 24.0, 0.0, Color32::from_black_alpha((90.0 * shown) as u8));
        ui.painter().rect(r, 14.0, fade(t.bg_elevated), Stroke::new(1.0, fade(t.accent.gamma_multiply(0.6))), egui::StrokeKind::Inside);
        if shown < 0.6 {
            return None; // ponytail: the content shows once the panel is most of the way out
        }
        panel(app, ui, r, &list, open_id)
    }).inner
}

/// Own (owner request 2026-11-26, BUGS #306): the Lead's pet, Orkestri's own face: it floats gently, hops while a Maestro
/// works, leans in under the pointer, and wears a green badge with how many Maestros wait for the person.
fn pet(app: &mut App, ui: &egui::Ui, at: Rect, list: &[Maestro], hovered: bool, open: bool) {
    let t = app.theme;
    let texture = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(Id::new("ork-pet"))).unwrap_or_else(|| {
        let image = image::load_from_memory(include_bytes!("../assets/orkestri-pet.png")).map(|i| i.to_rgba8()).ok();
        let color = image.map_or_else(|| egui::ColorImage::new([1, 1], vec![Color32::TRANSPARENT]), |i| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
        let tex = ui.ctx().load_texture("ork-pet", color, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(Id::new("ork-pet"), tex.clone()));
        tex
    });
    let states: Vec<crate::simple::agents::Mark> = list.iter().filter(|m| m.maestro).map(|m| crate::simple::agents::status(app, ui.ctx(), &m.terminal)).collect();
    let working = states.contains(&crate::simple::agents::Mark::Working);
    let waiting = states.iter().filter(|m| **m == crate::simple::agents::Mark::Ready).count();
    let time = ui.input(|i| i.time) as f32;
    // Under the pointer: a little bigger. Own (owner checklist 2026-11-26, BUGS #325): it hops while a Maestro works only
    // when asked (`leadPetMotion: "hop"`); still by default.
    // ponytail: still while nothing works, so an idle canvas is not redrawn for it (BUGS #305: frames cost while typing).
    let working = working && app.store.state.preferences["leadPetMotion"] == "hop";
    let lift = if working { -((time * 7.0).sin().abs() * 5.0) } else { 0.0 };
    let grow = ui.ctx().animate_bool_with_time(Id::new("ork-pet-hover"), hovered || open, 0.15);
    let size = at.width() * (1.0 + 0.12 * grow);
    let aspect = texture.size()[1] as f32 / texture.size()[0].max(1) as f32;
    let r = Rect::from_center_size(at.center() + Vec2::new(0.0, lift), Vec2::new(size, size * aspect));
    ui.painter().add(egui::epaint::RectShape::filled(Rect::from_center_size(Pos2::new(at.center().x, at.bottom() - 1.0), Vec2::new(size * 0.7, 4.0)), 2.0, Color32::from_black_alpha(70)));
    ui.painter().image(texture.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    if waiting > 0 {
        let badge = Pos2::new(r.right() - 2.0, r.top() + 2.0);
        ui.painter().circle_filled(badge, 8.0, t.success);
        draw::text(ui, badge.x, badge.y - 7.0, 14.0, &waiting.to_string(), sans(10.0, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
    }
    if working {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// Own (owner request 2026-11-26, BUGS #318): the Lead without its pet: a round button with a crown, the same green
/// badge; no motion, so it never asks for a frame.
fn crown(app: &mut App, ui: &egui::Ui, at: Rect, list: &[Maestro], lit: bool) {
    let t = app.theme;
    let waiting = list.iter().filter(|m| m.maestro && crate::simple::agents::status(app, ui.ctx(), &m.terminal) == crate::simple::agents::Mark::Ready).count();
    let r = Rect::from_center_size(at.center(), Vec2::splat(34.0));
    ui.painter().circle(r.center(), 17.0, if lit { t.bg_hover } else { t.bg_elevated }, Stroke::new(1.0, t.border));
    app.glyphs.paint(ui, "crown", r.center() - Vec2::splat(8.0), 16.0, 2.0, if lit { t.accent } else { t.icon });
    if waiting > 0 {
        let badge = Pos2::new(r.right() - 3.0, r.top() + 3.0);
        ui.painter().circle_filled(badge, 8.0, t.success);
        draw::text(ui, badge.x, badge.y - 7.0, 14.0, &waiting.to_string(), sans(10.0, 700.0), Color32::WHITE, Align2::CENTER_TOP, None);
    }
}

fn panel(app: &mut App, ui: &mut egui::Ui, r: Rect, list: &[Maestro], open_id: Id) -> Option<String> {
    let t = app.theme;
    // Header: the crown, "Lead", how many Maestros, and the close.
    if let Some(tex) = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(Id::new("ork-pet"))) {
        ui.painter().image(tex.id(), Rect::from_min_size(Pos2::new(r.left() + 12.0, r.top() + 12.0), Vec2::new(22.0, 18.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
    let count = list.iter().filter(|m| m.maestro).count();
    let title = format!("Lead · {count} {} · {} {}", automatic(app, count), list.len(), pick(app, "terminais", "terminals"));
    draw::text(ui, r.left() + 38.0, r.top() + 12.0, 18.0, &title, sans(13.0, 700.0), t.fg, Align2::LEFT_TOP, None);
    let close = Rect::from_center_size(Pos2::new(r.right() - 22.0, r.top() + 21.0), Vec2::splat(24.0));
    if tools::tool(app, ui, close, Some("x"), pick(app, "Minimizar", "Minimize"), false, false).clicked() {
        ui.data_mut(|d| d.insert_temp(open_id, false));
    }
    ui.painter().hline(r.x_range(), r.top() + 42.0, Stroke::new(1.0, t.border));
    ai_strip(app, ui, Rect::from_min_max(Pos2::new(r.left() + 10.0, r.top() + 48.0), Pos2::new(r.right() - 10.0, r.top() + 72.0)));
    // The field at the foot.
    let foot = Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 50.0), Pos2::new(r.right() - 10.0, r.bottom() - 10.0));
    draw::rounded(ui, foot, 20.0, t.bg, Stroke::new(1.0, t.border));
    let send = Rect::from_center_size(Pos2::new(foot.right() - 22.0, foot.center().y), Vec2::splat(28.0));
    let field = Rect::from_min_max(Pos2::new(foot.left() + 14.0, foot.center().y - 10.0), Pos2::new(send.left() - 8.0, foot.center().y + 10.0));
    let id = Id::new("ork-lead-field");
    let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut go = None;
    // Own (BUGS #309, #312, #313, #323): at the top, who the message is for: "@allMaestro" and "@all", then every terminal
    // as a row (its state, a crown for a Maestro, its name and state in words, a button that goes to it, its "@" that
    // marks it), grouped by workspace under a header that folds them, folded at first. A click on a row shows its
    // screen's last lines under it, read here (no AI, no tokens); again, it hides them.
    let named = targets(&text, list);
    let mut marked: Option<String> = None;
    const ROW: f32 = 28.0;
    let opened_id = Id::new("ork-lead-opened");
    let mut opened: Vec<String> = ui.data(|d| d.get_temp(opened_id)).unwrap_or_default();
    let peek_id = Id::new("ork-lead-peek");
    let mut peek: Option<String> = ui.data(|d| d.get_temp(peek_id));
    let mut groups: Vec<(String, String, Vec<usize>)> = vec![];
    for (i, m) in list.iter().enumerate() {
        match groups.iter_mut().find(|g| g.0 == m.workspace) {
            Some(g) => g.2.push(i),
            None => groups.push((m.workspace.clone(), m.place.clone(), vec![i])),
        }
    }
    let area = Rect::from_min_size(Pos2::new(r.left() + 10.0, r.top() + 80.0), Vec2::new(r.width() - 20.0, 270.0));
    let mut top = ui.new_child(egui::UiBuilder::new().max_rect(area));
    top.set_clip_rect(area.intersect(ui.clip_rect()));
    let (unmark, mark_tip, go_tip) = (pick(app, "Desmarcar", "Unmark").to_owned(), pick(app, "Marcar na mensagem", "Mark in the message").to_owned(), pick(app, "Ir para o terminal", "Go to the terminal").to_owned());
    let at_button = |ui: &mut egui::Ui, row: Rect, id: Id, on: bool| {
        let at = Rect::from_center_size(Pos2::new(row.right() - 16.0, row.center().y), Vec2::splat(20.0));
        let tip = if on { unmark.as_str() } else { mark_tip.as_str() };
        let hit = ui.interact(at, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
        let lit = on || hit.hovered();
        ui.painter().circle_filled(at.center(), 10.0, if lit { t.accent } else { t.fg.gamma_multiply(0.08) });
        draw::text(ui, at.center().x, at.center().y - 8.0, 16.0, "@", sans(11.0, 700.0), if lit { Color32::WHITE } else { t.fg_muted }, Align2::CENTER_TOP, None);
        hit
    };
    let mut used = 0.0;
    let list_id = Id::new("ork-lead-list-open");
    let mut list_open: bool = ui.data(|d| d.get_temp(list_id)).unwrap_or(false);
    egui::ScrollArea::vertical().id_salt("ork-lead-rows").max_height(area.height()).auto_shrink([false, true]).show(&mut top, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
        let start = ui.cursor().top();
        let paint_row = |ui: &egui::Ui, row: Rect, on: bool, hovered: bool| {
            let fill = if on { t.accent.gamma_multiply(0.25) } else if hovered { t.fg.gamma_multiply(0.09) } else { t.fg.gamma_multiply(0.05) };
            ui.painter().rect(row, 8.0, fill, Stroke::new(1.0, if on { t.accent } else { t.border }), egui::StrokeKind::Inside);
        };
        // Own (owner checklist 2026-11-27, BUGS #341): the list folded under one line at first (it flooded the panel); "@"
        // in the field reaches every terminal and its connections.
        let (row, hit) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW - 6.0), Sense::click());
        let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
        if hit.hovered() {
            ui.painter().rect_filled(row, 6.0, t.fg.gamma_multiply(0.05));
        }
        app.glyphs.paint(ui, if list_open { "chevron-down" } else { "chevron-right" }, Pos2::new(row.left() + 4.0, row.center().y - 6.0), 12.0, 2.0, t.fg_muted);
        let head = match named.len() {
            0 => pick(app, "Terminais", "Terminals").to_owned(),
            n => format!("{}  ·  {n} @", pick(app, "Terminais", "Terminals")),
        };
        draw::text(ui, row.left() + 22.0, row.top() + 3.0, 16.0, &head, sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
        if hit.clicked() {
            list_open = !list_open;
        }
        if list_open {
        // The two groups: every Maestro, every terminal.
        let maestros = list.iter().filter(|m| m.maestro).count();
        for (tag, label, tip) in [(MAESTROS, format!("{maestros} {}", automatic(app, maestros)), pick(app, "Mandar para todos os terminais automáticos", "Send to every automatic terminal")),
            (ALL, format!("{} {}", list.len(), pick(app, "terminais", "terminals")), pick(app, "Mandar para todos os terminais", "Send to every terminal"))] {
            let (row, hit) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
            let on = !named.is_empty() && if tag == ALL { named.len() == list.len() } else { (0..list.len()).filter(|&i| list[i].maestro).all(|i| named.contains(&i)) };
            paint_row(ui, row, on, hit.hovered());
            draw::text(ui, row.left() + 10.0, row.top() + 6.0, 16.0, tag, sans(12.0, 700.0), t.fg, Align2::LEFT_TOP, None);
            draw::text(ui, row.right() - 10.0, row.top() + 7.0, 16.0, &label, sans(11.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
            if hit.clicked() {
                marked = Some(if on { mark(&text, list, None) } else { format!("{tag} {}", mark(&text, list, None)).trim_end().to_owned() + " " });
            }
        }
        for (workspace, place, members) in &groups {
            // The workspace's header: its name and how many; a click unfolds or folds it.
            let open = opened.contains(workspace);
            let (row, hit) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW - 6.0), Sense::click());
            let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
            if hit.hovered() {
                ui.painter().rect_filled(row, 6.0, t.fg.gamma_multiply(0.05));
            }
            app.glyphs.paint(ui, if open { "chevron-down" } else { "chevron-right" }, Pos2::new(row.left() + 4.0, row.center().y - 6.0), 12.0, 2.0, t.fg_muted);
            let title = if place.is_empty() { pick(app, "Espaço de trabalho", "Workspace").to_owned() } else { place.clone() };
            let lit = members.iter().filter(|i| named.contains(i)).count();
            let count = if lit > 0 { format!("{title}  ·  {}  ·  {lit} @", members.len()) } else { format!("{title}  ·  {}", members.len()) };
            draw::text(ui, row.left() + 22.0, row.top() + 3.0, 16.0, &count, sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
            if hit.clicked() {
                if open { opened.retain(|w| w != workspace); } else { opened.push(workspace.clone()); }
            }
            if !open {
                continue;
            }
            for &i in members {
                let m = &list[i];
                let state = crate::simple::agents::status(app, ui.ctx(), &m.terminal);
                let on = named.contains(&i);
                let (row, hit) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
                let mark_hit = at_button(ui, row, Id::new("ork-lead-at").with(i), on);
                let go_rect = Rect::from_center_size(Pos2::new(row.right() - 42.0, row.center().y), Vec2::splat(22.0));
                let go_hit = ui.interact(go_rect, Id::new("ork-lead-go").with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(go_tip.as_str());
                let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
                paint_row(ui, row, on, hit.hovered() && !mark_hit.hovered() && !go_hit.hovered());
                if go_hit.hovered() {
                    ui.painter().circle_filled(go_rect.center(), 11.0, t.fg.gamma_multiply(0.1));
                }
                app.glyphs.paint(ui, "square-arrow-out-up-right", go_rect.center() - Vec2::splat(6.0), 12.0, 2.0, t.fg_muted);
                if crate::simple::agents::paint_mark(ui, Pos2::new(row.left() + 14.0, row.center().y), state, &t).is_finite() {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
                }
                let mut x = row.left() + 26.0;
                if m.maestro {
                    app.glyphs.paint(ui, "crown", Pos2::new(x, row.center().y - 6.0), 12.0, 2.0, t.accent);
                    x += 16.0;
                }
                let state_label = crate::simple::agents::label(app, state);
                let label_w = draw::width(ui, state_label, sans(11.0, 400.0));
                let name_right = row.right() - 62.0 - label_w - 8.0;
                draw::text(ui, x, row.top() + 6.0, 16.0, &m.name, sans(12.0, 600.0), t.fg, Align2::LEFT_TOP, Some((name_right - x).max(20.0)));
                draw::text(ui, row.right() - 60.0, row.top() + 7.0, 16.0, state_label, sans(11.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
                if mark_hit.clicked() {
                    marked = Some(with_marks(&text, list, &toggle(&text, list, i)));
                } else if go_hit.clicked() {
                    go = Some((m.workspace.clone(), m.terminal.clone()));
                } else if hit.clicked() {
                    peek = if peek.as_deref() == Some(m.terminal.as_str()) { None } else { Some(m.terminal.clone()) };
                }
                if peek.as_deref() == Some(m.terminal.as_str()) {
                    let lines: Vec<String> = app.terminals.manager.as_ref().and_then(|g| g.logical_lines(&m.terminal, 40)).unwrap_or_default()
                        .into_iter().map(|l| l.text.trim_end().to_owned()).filter(|l| !l.trim().is_empty()).collect();
                    let tail = lines[lines.len().saturating_sub(10)..].join("\n");
                    let none = pick(app, "(nada na tela ainda)", "(nothing on screen yet)");
                    egui::Frame::new().fill(t.terminal_paper).corner_radius(8.0).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(egui::RichText::new(if tail.is_empty() { none } else { &tail }).monospace().size(10.5).color(t.fg)));
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                }
            }
        }
        }
        used = ui.cursor().top() - start;
    });
    ui.data_mut(|d| {
        d.insert_temp(list_id, list_open);
        d.insert_temp(opened_id, opened);
        match peek { Some(p) => { d.insert_temp(peek_id, p); } None => d.remove::<String>(peek_id) }
    });
    let area = Rect::from_min_size(area.min, Vec2::new(area.width(), used.min(area.height())));
    let pills_bottom = area.bottom();
    if let Some(next) = marked {
        text = next;
        let end = text.chars().count();
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
            egui::TextEdit::store_state(ui.ctx(), id, st);
        }
        ui.memory_mut(|m| m.request_focus(id));
    }
    // Own (owner checklist 2026-11-27, BUGS #341): while the `@` menu is open, the arrows walk its tree and Enter or Tab
    // chooses, before the field takes them.
    let menu_id = id.with("at-menu");
    let menu_open: bool = ui.data(|d| d.get_temp(menu_id)).unwrap_or(false);
    let mut keys = [false; 5];
    if menu_open {
        ui.input_mut(|i| {
            for (k, key) in [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight, Key::Enter].into_iter().enumerate() {
                keys[k] = i.consume_key(egui::Modifiers::NONE, key);
            }
            keys[4] |= i.consume_key(egui::Modifiers::NONE, Key::Tab);
        });
    }
    let edit = egui::TextEdit::singleline(&mut text).id(id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
        .font(egui::FontId::new(13.0, crate::editor::family(ui, crate::editor::SANS, 0).0)).text_color(t.fg).desired_width(field.width());
    let response = ui.put(field, edit);
    if text.is_empty() {
        let hint = pick(app, "Fale com o Lead… @ marca quem ele olha", "Talk to the Lead… @ marks whom it looks at");
        draw::text(ui, field.left(), field.top() + 1.0, 18.0, hint, sans(13.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(field.width()));
    }
    // Own (BUGS #309, #323, #341): "@" typed opens the choices above the field, as a tree: the two groups, then each
    // workspace, its terminals and, unfolded (→, or a click on the arrow), what each one is connected to; letters after
    // "@" list what has them, flat. Drawn above the conversation (it was drawn under its text).
    let folds_id = id.with("folds");
    let mut folds: Vec<(String, bool)> = ui.data(|d| d.get_temp(folds_id)).unwrap_or_default();
    let choices: Vec<String> = picks(app, list, &folds, "", true).into_iter().filter_map(|p| p.tag).collect();
    let cursor = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map_or(text.chars().count(), |c| c.primary.index.0);
    let asking = query(&text, cursor, &choices).filter(|_| response.has_focus() || response.lost_focus());
    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    let mut chosen = None;
    ui.data_mut(|d| d.insert_temp(menu_id, asking.is_some()));
    if let Some((_, typed)) = &asking {
        let rows = picks(app, list, &folds, typed, !typed.is_empty());
        let sel_id = id.with("at-sel");
        let mut sel: usize = ui.data(|d| d.get_temp::<usize>(sel_id)).unwrap_or(0).min(rows.len().saturating_sub(1));
        let [up, down, left, right, take] = keys;
        let fold = |folds: &mut Vec<(String, bool)>, key: &str, open: bool| {
            folds.retain(|f| f.0 != key);
            folds.push((key.to_owned(), open));
        };
        if up {
            sel = sel.saturating_sub(1);
        }
        if down && sel + 1 < rows.len() {
            sel += 1;
        }
        if let Some(row) = rows.get(sel) {
            if right && row.kids {
                if row.open { sel += 1; } else { fold(&mut folds, &row.key, true); }
            }
            if left {
                if row.kids && row.open {
                    fold(&mut folds, &row.key, false);
                } else if let Some(parent) = (0..sel).rev().find(|&k| rows[k].depth < row.depth) {
                    sel = parent;
                }
            }
            if take {
                match &row.tag { Some(tag) => chosen = Some(tag.clone()), None => fold(&mut folds, &row.key, !row.open) }
            }
        }
        let line_h = 28.0;
        let height = line_h * rows.len().clamp(1, 10) as f32 + 8.0;
        let menu = Rect::from_min_max(Pos2::new(foot.left(), foot.top() - 6.0 - height), Pos2::new(foot.right(), foot.top() - 6.0));
        let moved = up || down || left || right;
        egui::Area::new(menu_id.with("area")).order(egui::Order::Tooltip).fixed_pos(menu.min).constrain(false).show(ui.ctx(), |ui| {
            ui.set_min_size(menu.size());
            ui.set_max_size(menu.size());
            ui.painter().rect(menu, 10.0, t.bg_elevated, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
            let inner = menu.shrink(4.0);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            child.set_clip_rect(inner);
            egui::ScrollArea::vertical().id_salt(menu_id.with("scroll")).auto_shrink([false, false]).max_height(inner.height()).show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (k, row) in rows.iter().enumerate() {
                    let (line, hit) = ui.allocate_exact_size(Vec2::new(ui.available_width(), line_h), Sense::click());
                    let hit = hit.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if k == sel || hit.hovered() {
                        ui.painter().rect_filled(line, 6.0, t.fg.gamma_multiply(if k == sel { 0.1 } else { 0.06 }));
                    }
                    if k == sel && moved {
                        ui.scroll_to_rect(line, None);
                    }
                    let x = line.left() + 6.0 + row.depth as f32 * 18.0;
                    if row.kids {
                        app.glyphs.paint(ui, if row.open { "chevron-down" } else { "chevron-right" }, Pos2::new(x, line.center().y - 6.0), 12.0, 2.0, t.fg_muted);
                    }
                    let mut tx = x + 18.0;
                    if let Some((glyph, tint)) = row.glyph {
                        app.glyphs.paint(ui, glyph, Pos2::new(tx, line.center().y - 6.5), 13.0, 2.0, tint.unwrap_or(t.fg_muted));
                        tx += 19.0;
                    }
                    let (shown, font, ink) = match &row.tag {
                        Some(_) => (format!("@{}", row.label), sans(12.5, 600.0), t.fg),
                        None => (row.label.clone(), sans(12.0, 700.0), t.fg_muted),
                    };
                    let side_w = draw::width(ui, &row.side, sans(11.0, 400.0));
                    draw::text(ui, tx, line.top() + 6.0, 16.0, &shown, font, ink, Align2::LEFT_TOP, Some((line.right() - 16.0 - side_w - tx).max(30.0)));
                    draw::text(ui, line.right() - 8.0, line.top() + 7.0, 16.0, &row.side, sans(11.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
                    if hit.clicked() {
                        sel = k;
                        let on_arrow = hit.interact_pointer_pos().is_some_and(|p| p.x < x + 18.0);
                        match &row.tag {
                            Some(tag) if !(row.kids && on_arrow) => chosen = Some(tag.clone()),
                            _ => fold(&mut folds, &row.key, !row.open),
                        }
                    }
                }
            });
        });
        ui.data_mut(|d| {
            d.insert_temp(sel_id, sel);
            d.insert_temp(folds_id, folds.clone());
        });
        if !rows.is_empty() {
            ui.ctx().request_repaint();
        }
    }
    if let (Some(name), Some((at, _))) = (chosen.as_ref(), asking.as_ref()) {
        let (next, end) = put(&text, *at, cursor, name);
        text = next;
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
            st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
            egui::TextEdit::store_state(ui.ctx(), id, st);
        }
        response.request_focus();
    }
    let ready = !text.trim().is_empty();
    let hit = ui.interact(send, id.with("send"), Sense::click()).on_hover_text(pick(app, "Enviar", "Send"));
    ui.painter().circle_filled(send.center(), 13.0, if ready { t.accent } else { t.fg.gamma_multiply(0.08) });
    app.glyphs.paint(ui, "arrow-up", send.center() - Vec2::splat(7.0), 14.0, 2.0, if ready { Color32::WHITE } else { t.fg_muted });
    if ((enter && chosen.is_none()) || hit.clicked()) && ready {
        crate::lead::send(app, list, &text);
        text.clear();
        response.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(id, text));
    // The conversation: what the Lead sent, its bubbles at the right, each with who got it.
    let body = Rect::from_min_max(Pos2::new(r.left() + 10.0, pills_bottom + 10.0), Pos2::new(r.right() - 10.0, foot.top() - 8.0));
    ui.painter().hline(r.x_range(), pills_bottom + 5.0, Stroke::new(1.0, t.border));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
    child.set_clip_rect(body);
    let intro_closed = app.store.state.preferences["leadIntroClosed"] == true;
    let mut close_intro = false;
    egui::ScrollArea::vertical().id_salt("ork-lead-scroll").stick_to_bottom(true).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
        let rounds = crate::lead_ai::ROUNDS.lock().unwrap();
        // Own (owner checklist 2026-11-27, BUGS #341): the how-to shows until it is closed (preference `leadIntroClosed`).
        if rounds.is_empty() && !intro_closed {
            egui::Frame::new().fill(t.fg.gamma_multiply(0.05)).stroke(Stroke::new(1.0, t.border)).corner_radius(10.0).inner_margin(egui::Margin { left: 10, right: 28, top: 8, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(pick(app, "Converse com o Lead: ele vê os terminais e responde, sem mandar nada para eles. Marque com @ quem ele deve olhar de perto (um terminal, @allAuto, @all). Ele só envia uma mensagem quando você pedir, por exemplo \"envie para o Codex: rode os testes\". Clique num terminal para ver a tela dele aqui.", "Talk with the Lead: it sees the terminals and answers, sending them nothing. Mark with @ whom it should look at closely (a terminal, @allAuto, @all). It sends a message only when you ask, e.g. \"send to Codex: run the tests\". Click a terminal to see its screen here.")).color(t.fg_muted).size(12.0));
                let x = Rect::from_center_size(Pos2::new(ui.max_rect().right() + 16.0, ui.max_rect().top() + 6.0), Vec2::splat(18.0));
                let hit = ui.interact(x, Id::new("ork-lead-intro-x"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(pick(app, "Fechar", "Close"));
                if hit.hovered() {
                    ui.painter().circle_filled(x.center(), 9.0, t.fg.gamma_multiply(0.1));
                }
                app.glyphs.paint(ui, "x", x.center() - Vec2::splat(5.0), 10.0, 2.0, t.fg_muted);
                close_intro = hit.clicked();
            });
        }
        for round in rounds.iter() {
            let names = &round.names;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                egui::Frame::new().fill(t.accent.gamma_multiply(0.85)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_max_width(body.width() * 0.8);
                    ui.label(egui::RichText::new(&round.asked).color(Color32::WHITE).size(13.0));
                });
            });
            let who = if names.is_empty() { "→ Lead".to_owned() } else { format!("→ Lead · {} {names}", pick(app, "olhando", "looking at")) };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                ui.label(egui::RichText::new(who).color(t.fg_muted).size(10.5));
            });
            // Own (BUGS #310): the Lead's one answer, at the left, made of the Maestros' answers.
            let phase = round.phase.lock().unwrap().clone();
            let (line, ink) = match phase {
                crate::lead_ai::Phase::Off => (pick(app, "Nenhuma IA do Lead escolhida: escolha uma acima.", "No Lead AI picked: pick one above.").to_owned(), t.warning),
                crate::lead_ai::Phase::Thinking => (pick(app, "Pensando…", "Thinking…").to_owned(), t.fg_muted),
                crate::lead_ai::Phase::Done(text) if !round.delivered.is_empty() => (format!("{text}\n\n{} {}", pick(app, "Enviado para", "Sent to"), round.delivered.join(", ")), t.fg),
                crate::lead_ai::Phase::Done(text) => (text, t.fg),
                crate::lead_ai::Phase::Failed(e) => (format!("{} {e}", pick(app, "A IA do Lead falhou:", "The Lead's AI failed:")), t.warning),
            };
            egui::Frame::new().fill(t.fg.gamma_multiply(0.07)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_max_width(body.width() * 0.9);
                ui.label(egui::RichText::new(format!("Lead · {}", round.by)).color(t.fg_muted).size(10.5));
                ui.add(egui::Label::new(egui::RichText::new(line).color(ink).size(12.5)).selectable(true));
            });
        }
    });
    if close_intro {
        let _ = app.store.call("preferences.set", vec![json!({ "leadIntroClosed": true })]);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    let (workspace, terminal) = go?;
    ui.data_mut(|d| d.insert_temp(open_id, false));
    reach(app, &workspace, &terminal)
}

/// Own (BUGS #310, #312): the Lead's AI as menus in a row: the CLI (every known one, those not installed greyed; none:
/// only pass the message on; Personalizado: a command of the person's, the input on its stdin), its model (the known
/// ones, or one typed: Personalizado) and its effort; kept in preference `leadAi`.
fn ai_strip(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    use crate::lead_ai::{self as ai, Choice};
    const TYPED: &str = "\u{1}typed";
    let t = app.theme;
    let choice = Choice::of(&app.store.state.preferences);
    let engine = ai::engine(&choice.engine).filter(|e| ai::found(e.key).is_some());
    let default = pick(app, "padrão", "default");
    let custom_label = pick(app, "Personalizado…", "Custom…");
    let mut x = r.left();
    draw::text(ui, x, r.top() + 4.0, 16.0, pick(app, "IA do Lead", "Lead's AI"), sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
    x += 66.0;
    // A value typed in place of a menu (a model, or the custom command): Enter keeps it, Escape leaves it.
    let edit_id = Id::new("ork-lead-ai-edit");
    if let Some((kind, mut text)) = ui.data(|d| d.get_temp::<(String, String)>(edit_id)) {
        let field = Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(r.right(), r.top() + 22.0));
        ui.painter().rect(field, 11.0, t.bg, Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
        let hint = if kind == "command" { pick(app, "comando, ex.: ollama run llama3 (a entrada vai no stdin)", "command, e.g. ollama run llama3 (input on stdin)") } else { pick(app, "nome do modelo", "model name") };
        let edit = egui::TextEdit::singleline(&mut text).id(edit_id.with("field")).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).hint_text(hint)
            .font(egui::FontId::proportional(11.5)).text_color(t.fg).desired_width(field.width() - 16.0);
        let response = ui.put(field.shrink2(Vec2::new(8.0, 4.0)), edit);
        if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if escape || (response.lost_focus() && !enter) {
            ui.data_mut(|d| d.remove::<(String, String)>(edit_id));
        } else if enter {
            ui.data_mut(|d| d.remove::<(String, String)>(edit_id));
            let next = if kind == "command" { Choice { engine: "custom".into(), command: text.trim().to_owned(), ..Default::default() } } else { Choice { model: text.trim().to_owned(), ..choice.clone() } };
            save(app, &next);
        } else {
            ui.data_mut(|d| d.insert_temp(edit_id, (kind, text)));
        }
        return;
    }
    let mut picked: Option<Choice> = None;
    let mut chip = |app: &mut App, ui: &mut egui::Ui, x: &mut f32, key: &str, label: String, rows: Vec<(String, Choice, bool)>| {
        let shown: String = if label.chars().count() > 26 { label.chars().take(25).chain(['…']).collect() } else { label.clone() };
        let galley = ui.painter().layout_no_wrap(format!("{shown} ▾"), egui::FontId::proportional(11.5), t.fg);
        let rect = Rect::from_min_size(Pos2::new(*x, r.top()), Vec2::new(galley.size().x + 16.0, 22.0));
        let hit = ui.interact(rect, Id::new("ork-lead-ai").with(key), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label);
        ui.painter().rect(rect, 11.0, if hit.hovered() { t.fg.gamma_multiply(0.12) } else { t.fg.gamma_multiply(0.06) }, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        ui.painter().galley(Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0), galley, t.fg);
        let menu_key = format!("lead-ai:{key}");
        if hit.clicked() {
            tools::open_menu(app, &menu_key, Pos2::new(rect.left(), rect.bottom() + 4.0));
        }
        let items: Vec<crate::menu::Item<Choice>> = rows.into_iter().map(|(text, value, off)| {
            let row = crate::menu::Item::row(text, value.clone()).disabled(off);
            if value == choice { row.icon("check") } else { row }
        }).collect();
        if let Some(c) = tools::menu(app, ui, &menu_key, &items) {
            picked = Some(c);
        }
        *x = rect.right() + 6.0;
    };
    let not_installed = pick(app, "não instalado", "not installed");
    let mut engines = vec![(pick(app, "Nenhuma (só repassar)", "None (only pass on)").to_owned(), Choice { engine: "off".into(), ..Default::default() }, false)];
    engines.extend(ai::ENGINES.iter().map(|e| {
        let here = ai::found(e.key).is_some();
        (if here { e.name.to_owned() } else { format!("{} ({not_installed})", e.name) }, Choice { engine: e.key.into(), ..Default::default() }, !here)
    }));
    engines.push((custom_label.to_owned(), Choice { engine: "custom".into(), command: TYPED.into(), ..Default::default() }, false));
    let engine_label = match (engine, choice.engine.as_str()) {
        (Some(e), _) => e.name.to_owned(),
        (None, "custom") => choice.command.clone(),
        _ => pick(app, "nenhuma", "none").to_owned(),
    };
    chip(app, ui, &mut x, "engine", engine_label, engines);
    if let Some(e) = engine {
        let mut models = vec![(default.to_owned(), Choice { model: String::new(), ..choice.clone() }, false)];
        models.extend(ai::models(e).into_iter().map(|m| (m.clone(), Choice { model: m, ..choice.clone() }, false)));
        models.push((custom_label.to_owned(), Choice { model: TYPED.into(), ..choice.clone() }, false));
        let label = if choice.model.is_empty() { default.to_owned() } else { choice.model.clone() };
        chip(app, ui, &mut x, "model", label, models);
        if !e.efforts.is_empty() {
            let mut efforts = vec![(default.to_owned(), Choice { effort: String::new(), ..choice.clone() }, false)];
            efforts.extend(e.efforts.iter().map(|f| (f.to_string(), Choice { effort: f.to_string(), ..choice.clone() }, false)));
            let label = if choice.effort.is_empty() { default.to_owned() } else { choice.effort.clone() };
            chip(app, ui, &mut x, "effort", label, efforts);
        }
    }
    match picked {
        Some(c) if c.model == TYPED => { ui.data_mut(|d| d.insert_temp(edit_id, ("model".to_owned(), choice.model.clone()))); }
        Some(c) if c.command == TYPED => { ui.data_mut(|d| d.insert_temp(edit_id, ("command".to_owned(), if choice.engine == "custom" { choice.command.clone() } else { String::new() }))); }
        Some(c) => save(app, &c),
        None => {}
    }
}

fn save(app: &mut App, c: &crate::lead_ai::Choice) {
    let _ = app.store.call("preferences.set", vec![json!({ "leadAi": { "engine": c.engine, "model": c.model, "effort": c.effort, "command": c.command } })]);
}

/// Opens `terminal`'s workspace; its card, to bring to the middle.
fn reach(app: &mut App, workspace: &str, terminal: &str) -> Option<String> {
    if app.active_id() != Some(workspace) {
        app.switch_to(workspace);
    }
    crate::simple::agents::looked(terminal);
    app.store.state.workspaces.iter().filter(|w| w["id"] == workspace).flat_map(|w| w["nodes"].as_array().into_iter().flatten())
        .find(|n| n["content"]["terminal"]["id"] == terminal).and_then(|n| n["id"].as_str()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    // BUGS #302, #307, #323: the Lead sees every terminal of every workspace, knows its Maestros, and says it is the Lead.
    #[test]
    fn the_lead_sees_every_terminal_and_knows_the_maestros() {
        let ws = serde_json::json!([{ "id": "w1", "name": "Um", "nodes": [
            { "content": { "kind": "terminal", "terminal": { "id": "a", "name": "Infra", "isManager": true } } },
            { "content": { "kind": "terminal", "terminal": { "id": "b", "name": "Worker", "isManager": false } } },
            { "content": { "kind": "stickyNote", "stickyNote": {} } }] },
            { "id": "w2", "name": "Dois", "nodes": [{ "content": { "kind": "terminal", "terminal": { "id": "c", "name": "App", "isManager": true } } }] }]);
        let found: Vec<(String, String, bool)> = super::maestros(ws.as_array().unwrap()).into_iter().map(|m| (m.terminal, m.workspace, m.maestro)).collect();
        assert_eq!(found, vec![("a".into(), "w1".into(), true), ("b".into(), "w1".into(), false), ("c".into(), "w2".into(), true)]);
        assert_eq!(super::message(" go ", "every Maestro", true), "[Lead, to every Maestro] go\n<orkestri-maestro />");
        assert_eq!(super::message("go", "Worker", false), "[Lead, to Worker] go");
    }

    fn named(names: &[(&str, bool)]) -> Vec<super::Maestro> {
        names.iter().map(|(n, maestro)| super::Maestro { terminal: n.to_string(), name: n.to_string(), workspace: "w".into(), place: String::new(), maestro: *maestro }).collect()
    }

    // BUGS #309, #323: "@Name" marks who the message is for, "@allMaestro" (or "@todos") every Maestro, "@all" every
    // terminal; none marks nobody (a question for the Lead's AI).
    #[test]
    fn a_mention_picks_who_hears_the_lead() {
        let list = named(&[("Codex", true), ("Codex #2", false), ("Claude Code", true)]);
        assert_eq!(super::targets("vai", &list), Vec::<usize>::new());
        assert_eq!(super::targets("@Codex #2 vai", &list), vec![1]);
        assert_eq!(super::targets("@codex vai @claude code", &list), vec![0, 2]);
        assert_eq!((super::targets("@allAuto vai", &list), super::targets("@allMaestro vai", &list)), (vec![0, 2], vec![0, 2]));
        assert_eq!(super::targets("@todos vai @Codex #2", &list), vec![0, 1, 2]);
        assert_eq!(super::targets("@all vai", &list), vec![0, 1, 2]);
        let choices: Vec<String> = ["allMaestro", "all", "Codex", "Claude Code"].iter().map(|s| s.to_string()).collect();
        assert_eq!(super::query("oi @cl", 6, &choices), Some((3, "cl".to_owned())));
        assert_eq!(super::query("oi @Claude Code ", 16, &choices), None);
        assert_eq!(super::query("a@b", 3, &choices), None);
        assert_eq!(super::put("oi @cl x", 3, 6, "Claude Code"), ("oi @Claude Code  x".to_owned(), 16));
        assert_eq!(super::mark("oi", &list, Some("Codex")), "oi @Codex ");
        assert_eq!(super::mark("@Codex #2 oi @Codex @allMaestro @all", &list, None), "oi");
        // BUGS #313: the "@" of a row marks it, again unmarks it; marked by a group, it leaves the group's others marked.
        assert_eq!(super::toggle("oi", &list, 1), vec![1]);
        assert_eq!(super::toggle("@Codex #2 oi", &list, 1), Vec::<usize>::new());
        assert_eq!(super::toggle("@Codex #2 oi", &list, 0), vec![0, 1]);
        assert_eq!(super::toggle("@allMaestro oi", &list, 2), vec![0]);
        assert_eq!(super::with_marks("@Codex oi", &list, &[1, 2]), "@Codex #2 @Claude Code oi");
        assert_eq!(super::with_marks("@allMaestro ", &list, &[]), "");
    }
}
