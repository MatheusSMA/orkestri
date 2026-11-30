// Own (owner request 2026-11-19, BUGS item 59): a card that shows an app extension's own program window (VSCodium),
// kind `appWindow` { app: "<extension>/<app>", name }. Made by the extension's "Abrir" (extensions.rs `window_card`).
// The header carries the app's glyph (its manifest's `icon`) and name; the body shows the program's window
// (native_window.rs) once it runs, and until then what is happening: its install's preparation still going on, with its
// progress (BUGS #88: a card never downloads), the start, a failure, Preparar when the install did not end, or a button
// that starts it. Tools: the card's folder and "Mudar pasta" (own, BUGS #93: an app that takes a folder opens the
// workspace's by default; another one chosen is kept in the card, `folder`, and the program opens it) and Fechar (the
// card goes, and the program's whole tree with it).
// Own (BUGS #66/#67): each card runs its own program; its content follows the canvas zoom (native_window.rs `Want`).
use super::tools::{self, Bar, pick};
use super::{Ask, Card};
use crate::{App, draw};
use crate::draw::sans;
use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, Ui, Vec2};
use serde_json::{Value, json};

/// What the body shows.
enum Body {
    Window,
    Text(String, Option<(&'static str, Do)>),
    Progress(String, f32),
}

#[derive(Clone, Copy)]
enum Do {
    Start,
    /// Own (BUGS #88): its app is not prepared (a failed install): prepare it, then start.
    Prepare,
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let t = app.theme;
    let (z, r) = (card.zoom, card.rect);
    let f = &card.node["content"]["appWindow"];
    let key = f["app"].as_str().unwrap_or_default().to_owned();
    let node = card.node["id"].as_str().unwrap_or_default().to_owned();
    // Own (BUGS #93): the folder its sub-bar asked the system's picker for, once chosen.
    let asking = egui::Id::NULL.with(("ork-app-folder", node.as_str()));
    if ui.data(|d| d.get_temp::<bool>(asking)).unwrap_or(false) && let Some(picked) = app.store.answer("dialog.pickFolder") {
        ui.data_mut(|d| d.remove::<bool>(asking));
        if let Some(folder) = picked.ok().and_then(|p| p.as_str().filter(|p| !p.is_empty()).map(str::to_owned)) {
            crate::extensions::change_folder(app, card.workspace_id, &node, &folder);
        }
    }
    // Own (owner request 2026-11-26, BUGS #311): a window of any program already open, taken into the card.
    if key == "window" {
        return grabbed(app, ui, card, &node);
    }
    let spec = crate::extensions::enabled_spec(app, &key);
    // Own (owner request 2026-11-29, BUGS #393): a card an agent opened (`orkestri app`) starts its program at once; on
    // another file it starts again on that one.
    if spec.is_some() && (f["autostart"] == true || f["restart"] == true) {
        if f["restart"] == true {
            app.extensions.windows.remove(&node);
        }
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": { "autostart": false, "restart": false } } })]);
        crate::extensions::start_window(app, &key, &node);
    }
    // Own (BUGS #97): a card of a terminal app made before the mark gets it (the core then treats it as a terminal).
    if spec.as_ref().is_some_and(|s| s["kind"] == "terminal") && f["terminal"] != true {
        let patch = Value::Object(crate::extensions::terminal_fields(&node));
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": patch } })]);
    }
    // Own (BUGS #102): an item card goes by its item's name (an n8n workflow's).
    let item = spec.as_ref().filter(|s| s["item"].is_string()).cloned();
    let name = item.as_ref().and(f["name"].as_str()).or_else(|| spec.as_ref().and_then(|s| s["name"].as_str())).or(f["name"].as_str()).unwrap_or_default().to_owned();
    // The header as the generic one (canvas/paint.rs `generic_header`): the glyph, then the name.
    let mid = r.top() + 14.0 * z;
    let glyph = spec.as_ref().and_then(|s| s["icon"].as_str()).unwrap_or("monitor").to_owned();
    crate::ui::glyph(app, ui, &glyph, Pos2::new(r.left() + 8.0 * z, mid - 6.5 * z), 13.0 * z, t.fg_muted);
    let left = r.left() + (8.0 + 13.0 + 6.0) * z;
    // Own (owner request 2026-11-24, BUGS #214): the X of the header, on an extension's card too.
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 24.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, &node);
    // Own (owner 2026-11-29, BUGS #407: "não aparece esse olho"): the result-only switch always in the header, left of
    // the X (the bar of a selected card has it too).
    let mut name_right = r.right() - 32.0 * z;
    if let Some(views) = views_of(app, &key) {
        let on = f["resultView"] == true;
        let eye = Rect::from_min_size(Pos2::new(r.right() - 48.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z));
        let hit = ui.interact(eye, egui::Id::NULL.with(("ork-app-view", node.as_str())), egui::Sense::click()).on_hover_text(view_label(app, on));
        if hit.hovered() || on {
            draw::fill(ui, eye, 5.0 * z, if on { t.accent.gamma_multiply(0.18) } else { t.bg_hover });
        }
        crate::ui::glyph(app, ui, if on { "wrench" } else { "eye" }, eye.center() - Vec2::splat(6.0 * z), 12.0 * z, if on { t.accent } else { t.fg_muted });
        if hit.clicked() {
            switch_view(app, card.workspace_id, &node, &views, !on);
        }
        name_right -= 24.0 * z;
    }
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, &name, sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(name_right - left));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + 28.0 * z), r.max);
    if let Some(spec) = item {
        return super::service_item::paint(app, ui, card, body, &spec);
    }
    crate::extensions::seen(app, &node, card.workspace_id);
    let state = match (spec.is_some(), app.extensions.window(&node)) {
        (false, _) => Body::Text(pick(app, "A extensão está desligada ou não está instalada.", "The extension is off or not installed.").into(), None),
        // Own (BUGS #88): a card never downloads: it shows its app's preparation going on (the install's), then starts.
        (true, Some(w)) if w.starting() && !w.progress.done.load(std::sync::atomic::Ordering::Relaxed) => {
            match crate::extensions::progress_line(app.texts, &name, spec.as_ref().unwrap(), &w.progress) {
                (text, Some(done)) => Body::Progress(text, done),
                (text, None) => Body::Text(text, None),
            }
        }
        (true, Some(w)) if w.starting() => Body::Text(format!("{} {name}…", pick(app, "Iniciando", "Starting")), None),
        (true, Some(w)) if w.failed.as_deref().is_some_and(|f| f.starts_with(ork_ext::UNPREPARED)) && !w.alive() => {
            Body::Text(app.texts.call("apps.unprepared", &[&name]), Some((app.texts.get("apps.prepare"), Do::Prepare)))
        }
        (true, Some(w)) if w.failed.is_some() && !w.alive() => Body::Text(w.failed.clone().unwrap_or_default(), Some((pick(app, "Tentar de novo", "Try again"), Do::Start))),
        (true, Some(w)) if w.alive() && w.running.as_ref().is_some_and(|(_, h)| h.found()) => Body::Window,
        (true, Some(w)) if w.alive() => Body::Text(format!("{} {name}…", pick(app, "Iniciando", "Starting")), None),
        (true, _) => Body::Text(format!("{name} {}", pick(app, "não está aberto.", "is not open.")), Some((pick(app, "Abrir", "Open"), Do::Start))),
    };
    // Own (owner 2026-11-29, BUGS #407: "quando é um agente que chama ... já vem com ela ativada ... e só muda se a
    // pessoa for lá e mudar"): the card's choice is put on each run of its program once its window is in the card (an
    // agent's card is made with `resultView`, core `app_op`).
    if f["resultView"] == true && matches!(state, Body::Window) && let Some(views) = views_of(app, &key) {
        apply_once(&node, &views);
    }
    // Own (owner request 2026-11-30, BUGS #427: "o conteudo precisa dar fit na janela sempre ... quando dou zoom in ou
    // zoom out ele n fica certinho na janela"): a program whose package names `views.scale` draws its interface at the
    // canvas's scale, so its window shows the same as the card at every zoom.
    if matches!(state, Body::Window) && let Some(views) = crate::extensions::enabled_spec(app, &key).map(|s| s["views"].clone()).filter(|v| v["scale"].is_array()) {
        let ppp = ui.ctx().pixels_per_point();
        let native = ui.ctx().native_pixels_per_point().unwrap_or(ppp);
        scale_ui(&node, &views["scale"], scale_value(&views, ppp * z, native));
    }
    let radius = draw::radius_of(8.125 * z);
    let corners = CornerRadius { nw: 0, ne: 0, sw: radius.sw, se: radius.se };
    // The paper under the window (the window is cut where something covers it).
    let fill = ui.painter().add(egui::epaint::RectShape::filled(body, corners, t.bg));
    if card.node["content"]["appWindow"]["isUnloaded"] != true && matches!(state, Body::Window) {
        // Own (owner request 2026-11-20, BUGS #105): a terminal's `@` picker, over its card; while it is open the program
        // gets no mouse (a press beside the picker reaches Orkestri and closes it).
        let picking = f["terminal"] == true && crate::cards::terminal::mention::window_card(app, ui, card.workspace_id, &node, body, card.selected);
        crate::native_window::want(crate::native_window::Want { card: node, zoom: z, page: body, clip: ui.clip_rect(), radius: 8.125 * z, layer: ui.layer_id(), fill, input: card.selected && !picking });
        return;
    }
    // A column centred in the body: the glyph, the line (wrapped), then a progress bar or a button.
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(body));
    ui.set_clip_rect(body.intersect(ui.clip_rect()));
    let c = body.center();
    let width = (body.width() - 32.0 * z).max(10.0);
    let (text, ink) = match &state {
        Body::Text(text, _) | Body::Progress(text, _) => (text.clone(), if app.extensions.window(&node).is_some_and(|w| w.failed.is_some() && !w.starting()) { t.destructive } else { t.fg_muted }),
        Body::Window => (String::new(), t.fg_muted),
    };
    let top = c.y - 40.0 * z;
    crate::ui::glyph(app, ui, &glyph, Pos2::new(c.x - 8.0 * z, top), 16.0 * z, t.fg_muted);
    let h = crate::ui::centred(ui, c.x, top + 26.0 * z, width, 15.4 * z, &text, sans(11.0 * z, 400.0), ink);
    let below = top + 26.0 * z + h + 10.0 * z;
    match state {
        Body::Progress(_, done) => {
            let bar = Rect::from_min_size(Pos2::new(c.x - 100.0 * z, below), Vec2::new(200.0 * z, 4.0 * z));
            draw::fill(ui, bar, 2.0 * z, t.bg_elevated);
            draw::fill(ui, Rect::from_min_size(bar.min, Vec2::new(bar.width() * done.clamp(0.0, 1.0), bar.height())), 2.0 * z, t.accent);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        Body::Text(_, Some((label, act))) => {
            let font = sans(11.0 * z, 500.0);
            let size = Vec2::new(draw::width(ui, label, font) + 20.0 * z, 23.0 * z);
            let rect = Rect::from_center_size(Pos2::new(c.x, below + size.y / 2.0), size);
            let id = egui::Id::NULL.with(("app-window-start", node.as_str()));
            if crate::ui::plain_button(ui, id, rect, 6.0 * z, t.bg_elevated, Some(t.border_strong), label, font, t.fg, true).clicked() {
                match act {
                    Do::Start => crate::extensions::start_window(app, &key, &node),
                    Do::Prepare => crate::extensions::prepare_card(app, &key, &node),
                }
            }
        }
        _ => {}
    }
}

/// Own (owner request 2026-11-26, BUGS #311): the card of a taken window: the window over its body while it is held;
/// before (or once it closed, or was let go) the windows open now to pick one, the program the card last held first.
fn grabbed(app: &mut App, ui: &mut Ui, card: &Card, node: &str) {
    let t = app.theme;
    let (z, r) = (card.zoom, card.rect);
    let f = &card.node["content"]["appWindow"];
    let name = f["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(pick(app, "Janela de app", "App window")).to_owned();
    let mid = r.top() + 14.0 * z;
    crate::ui::glyph(app, ui, "monitor", Pos2::new(r.left() + 8.0 * z, mid - 6.5 * z), 13.0 * z, t.fg_muted);
    let left = r.left() + (8.0 + 13.0 + 6.0) * z;
    super::close_x(app, ui, Rect::from_min_size(Pos2::new(r.right() - 24.0 * z, r.top() + 4.0 * z), Vec2::splat(20.0 * z)), z, node);
    draw::text(ui, left, mid - 8.4 * z, 16.8 * z, &name, sans(12.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(r.right() - 32.0 * z - left));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + 28.0 * z), r.max);
    let radius = draw::radius_of(8.125 * z);
    let corners = CornerRadius { nw: 0, ne: 0, sw: radius.sw, se: radius.se };
    let fill = ui.painter().add(egui::epaint::RectShape::filled(body, corners, t.bg));
    let held = crate::native_window::grabbed(node);
    // Own (owner checklist 2026-11-26, BUGS #327): resting, the window is hidden and quiet; a click on the card brings it
    // back (and its sound, unless it is muted on its own).
    if held == Some(true) && f["resting"] == true {
        let hit = ui.interact(body, egui::Id::NULL.with(("ork-grab-rest", node)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        crate::ui::glyph(app, ui, "moon", body.center() - Vec2::new(11.0, 30.0) * z, 22.0 * z, t.fg_muted);
        draw::text(ui, body.center().x, body.center().y, 18.0 * z, pick(app, "Em descanso · clique para voltar", "Resting · click to bring it back"), sans(12.0 * z, 500.0), t.fg_muted, Align2::CENTER_TOP, None);
        if hit.clicked() {
            rest(app, card.workspace_id, node, false, f["muted"] == true);
        }
        return;
    }
    if held == Some(true) {
        crate::native_window::want(crate::native_window::Want { card: node.to_owned(), zoom: z, page: body, clip: ui.clip_rect(), radius: 8.125 * z, layer: ui.layer_id(), fill, input: card.selected });
        return;
    }
    // The windows to pick from, at most every half second (a listing asks each window its title).
    let list_id = egui::Id::NULL.with(("ork-grab-list", node));
    let now = ui.input(|i| i.time);
    let (at, mut list): (f64, Vec<(isize, String, String)>) = ui.data(|d| d.get_temp(list_id)).unwrap_or((f64::NEG_INFINITY, vec![]));
    if now - at > 0.5 {
        list = crate::native_window::open_windows();
        let program = f["program"].as_str().unwrap_or_default().to_owned();
        list.sort_by_key(|(_, _, p)| !(p.eq_ignore_ascii_case(&program) && !program.is_empty()));
        ui.data_mut(|d| d.insert_temp(list_id, (now, list.clone())));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(body.shrink(12.0 * z)));
    ui.set_clip_rect(body.intersect(ui.clip_rect()));
    let note = match held {
        Some(false) => pick(app, "A janela fechou. Escolha outra:", "The window closed. Pick another:"),
        _ => pick(app, "Escolha uma janela aberta para trazer para cá (ela sai de onde está e volta quando você soltar ou fechar o card):",
            "Pick an open window to bring here (it leaves its place and goes back when you let it go or close the card):"),
    };
    ui.label(egui::RichText::new(note).color(t.fg_muted).size(11.5 * z));
    ui.add_space(6.0 * z);
    let mut picked = None;
    egui::ScrollArea::vertical().id_salt(("ork-grab-scroll", node)).auto_shrink([false, false]).show(ui, |ui| {
        for (h, title, program) in &list {
            let text = egui::RichText::new(format!("{title}   ·   {program}")).size(12.0 * z).color(t.fg);
            let row = ui.add(egui::Button::new(text).fill(t.fg.gamma_multiply(0.04)).min_size(Vec2::new(ui.available_width(), 26.0 * z)).wrap_mode(egui::TextWrapMode::Truncate));
            if row.clicked() {
                picked = Some((*h, title.clone(), program.clone()));
            }
        }
    });
    if let Some((h, title, program)) = picked {
        crate::native_window::grab(node, h);
        let _ = app.store.change("node.patch", card.workspace_id, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": { "name": title, "program": program } } })]);
    }
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    let (links, connecting) = (std::mem::take(&mut slot.links), slot.connecting);
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, &links, connecting, bar));
    slot.links = links;
}

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, links: &[super::Link], connecting: bool, bar: &mut Bar) -> Option<Ask> {
    let key = card.node["content"]["appWindow"]["app"].as_str().unwrap_or_default().to_owned();
    let node = card.node["id"].as_str().unwrap_or_default();
    let mut ask = None;
    // Own (owner request 2026-11-20, BUGS #97): a terminal app's card connects as a native terminal does (its Conectar,
    // its links), in the same place: first in the bar.
    if card.node["content"]["appWindow"]["terminal"] == true {
        ask = bar.link_tools(app, ui, node, links, connecting);
        // Own (BUGS #105): its connections called from inside it: the `@` picker (Mencionar no terminal opens it too).
        let keys = crate::settings::shortcuts::describe(&crate::settings::shortcuts::binding_of(&app.store.state.preferences, "mentionInTerminal"));
        let label = format!("{}{}", pick(app, "Mencionar", "Mention"), keys.map(|k| format!(" ({k})")).unwrap_or_default());
        if bar.tool(app, ui, "at-sign", &label, false, false).is_some_and(|r| r.clicked()) {
            crate::cards::terminal::mention::open_on_card(app, node);
        }
        bar.separator(app, ui);
    }
    // Own (owner request 2026-11-19, BUGS #93): the folder it opens (the workspace's unless changed here), and the
    // system's folder picker to open another.
    if crate::extensions::enabled_spec(app, &key).is_some_and(|s| crate::extensions::takes_folder(&s)) {
        let folder = crate::extensions::card_folder(app, node);
        let name = std::path::Path::new(&folder).file_name().map_or(folder.clone(), |n| n.to_string_lossy().into_owned());
        let short: String = if name.chars().count() > 28 { name.chars().take(27).chain(['…']).collect() } else { name };
        bar.label(app, ui, &short, &folder);
        if bar.tool(app, ui, "folder-cog", pick(app, "Mudar pasta", "Change folder"), false, false).is_some_and(|r| r.clicked()) {
            app.store.post("dialog.pickFolder", vec![json!(folder)]);
            ui.data_mut(|d| d.insert_temp(egui::Id::NULL.with(("ork-app-folder", node)), true));
        }
        bar.separator(app, ui);
    }
    // Own (owner request 2026-11-29, BUGS #406: "uma janela só do visualizador ... escolhemos se queremos a visão da
    // ferramenta normal, ou só ver o resultado"): the result-only switch (also in the header, BUGS #407).
    if let Some(views) = views_of(app, &key) {
        let on = card.node["content"]["appWindow"]["resultView"] == true;
        if bar.tool(app, ui, if on { "wrench" } else { "eye" }, view_label(app, on), on, false).is_some_and(|r| r.clicked()) {
            switch_view(app, card.workspace_id, node, &views, !on);
        }
        bar.separator(app, ui);
    }
    // Own (BUGS #311): a taken window goes back where it was, the card stays to take one again. Own (owner checklist
    // 2026-11-26, BUGS #327): its sound muted or back, the card put to rest (hidden and quiet; a click brings it back),
    // and another window taken in its place (this one goes back first).
    if key == "window" && crate::native_window::grabbed(node) == Some(true) {
        let f = &card.node["content"]["appWindow"];
        let (muted, resting) = (f["muted"] == true, f["resting"] == true);
        let sound = if muted { pick(app, "Ligar o som", "Unmute") } else { pick(app, "Silenciar", "Mute") };
        if bar.tool(app, ui, if muted { "volume-x" } else { "volume-2" }, sound, muted, false).is_some_and(|r| r.clicked()) {
            if let Some(program) = crate::native_window::program_of_card(node) {
                crate::native_window::mute(&program, !muted || resting);
            }
            patch(app, card.workspace_id, node, json!({ "muted": !muted }));
        }
        let label = if resting { pick(app, "Acordar", "Wake") } else { pick(app, "Descansar", "Rest") };
        if bar.tool(app, ui, "moon", label, resting, false).is_some_and(|r| r.clicked()) {
            rest(app, card.workspace_id, node, !resting, muted);
        }
        if bar.tool(app, ui, "repeat", pick(app, "Trocar de janela", "Switch window"), false, false).is_some_and(|r| r.clicked()) {
            wake_before_release(app, card.workspace_id, node, f);
            crate::native_window::release(node);
        }
        if bar.tool(app, ui, "square-arrow-out-up-right", pick(app, "Soltar janela", "Let the window go"), false, false).is_some_and(|r| r.clicked()) {
            wake_before_release(app, card.workspace_id, node, f);
            crate::native_window::release(node);
        }
        bar.separator(app, ui);
    }
    if bar.trash(app, ui, pick(app, "Fechar", "Close")).is_some_and(|r| r.clicked()) {
        ask = Some(Ask::Delete);
    }
    ask
}

/// A program whose package names `views` (`result`, `tools`: an op of its controller and its words) shows either.
fn views_of(app: &App, key: &str) -> Option<Value> {
    crate::extensions::enabled_spec(app, key).map(|s| s["views"].clone()).filter(|v| v["result"].is_array() && v["tools"].is_array())
}

fn view_label(app: &App, on: bool) -> &'static str {
    if on { pick(app, "Mostrar as ferramentas", "Show the tools") } else { pick(app, "Só o resultado", "Result only") }
}

/// Its program switched to the result only (`result`) or its tools, on a thread; the card keeps which (`resultView`).
fn switch_view(app: &mut App, workspace: &str, node: &str, views: &Value, result: bool) {
    let (id, v) = (node.to_owned(), views.clone());
    std::thread::spawn(move || put_view(&id, &v, result));
    APPLIED.lock().unwrap().get_or_insert_with(Default::default).insert(node.to_owned(), crate::native_window::window_of(node));
    patch(app, workspace, node, json!({ "resultView": result }));
}

/// Its window has the view the card says (put by an agent's `view`): not put again.
pub(crate) fn mark_applied(node: &str) {
    APPLIED.lock().unwrap().get_or_insert_with(Default::default).insert(node.to_owned(), crate::native_window::window_of(node));
}

/// The windows the result view was put on, by card (a new window of the program gets it again).
static APPLIED: std::sync::Mutex<Option<std::collections::HashMap<String, isize>>> = std::sync::Mutex::new(None);

/// The result view put on card `node`'s program once for its window: its control port may still be starting, so a few
/// tries.
fn apply_once(node: &str, views: &Value) {
    let window = crate::native_window::window_of(node);
    let mut applied = APPLIED.lock().unwrap();
    let applied = applied.get_or_insert_with(Default::default);
    if applied.get(node) == Some(&window) {
        return;
    }
    applied.insert(node.to_owned(), window);
    let (id, views) = (node.to_owned(), views.clone());
    std::thread::spawn(move || {
        for _ in 0..10 {
            if put_view(&id, &views, true) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    });
}

/// Own (BUGS #427, #432: "o zoom tem q ser em todos os craft"): the value of the program's interface size for the canvas
/// drawing its content at `content` pixels a point (Orkestri's scale times the zoom) on a monitor of `native`, in the unit
/// its op names: `${percent}` that scale in percent (WordCraft, PhotoCraft, FilmCraft), `${scale}` a multiple of the
/// monitor's own (FigCraft, VectorCraft), `${scalePercent}` that multiple in percent (GridCraft). Kept within
/// `views.scaleRange` (in that unit; else 50..300 percent or 0.5..3), on the nearest of `views.scaleSteps` when named.
fn scale_value(views: &Value, content: f32, native: f32) -> String {
    let text: String = views["scale"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let factor = text.contains("${scale}");
    let relative = factor || text.contains("${scalePercent}");
    let mut v = if relative { content / native.max(0.1) } else { content } as f64 * if factor { 1.0 } else { 100.0 };
    let range = |i: usize, or: f64| views["scaleRange"][i].as_f64().unwrap_or(or);
    v = v.clamp(range(0, if factor { 0.5 } else { 50.0 }), range(1, if factor { 3.0 } else { 300.0 }));
    if let Some(steps) = views["scaleSteps"].as_array().filter(|s| !s.is_empty()) {
        v = steps.iter().filter_map(Value::as_f64).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(v);
    }
    if factor { format!("{:.2}", v) } else { format!("{}", v.round() as i64) }
}

/// Own (BUGS #427): card `node`'s program told to draw its interface at `value` (`op`, its words with `${percent}`,
/// `${scale}` or `${scalePercent}`): on a thread, the latest value last (a zoom gesture changes it every frame), again
/// for a new window of the program; a program still starting is tried a few times.
fn scale_ui(node: &str, op: &Value, value: String) {
    // By card: the value wanted, the window and value last put, and whether a thread is at it.
    static SCALES: std::sync::Mutex<Option<std::collections::HashMap<String, (String, (isize, String), bool)>>> = std::sync::Mutex::new(None);
    let window = crate::native_window::window_of(node);
    let mut all = SCALES.lock().unwrap();
    let s = all.get_or_insert_with(Default::default).entry(node.to_owned()).or_insert((String::new(), (0, String::new()), false));
    s.0 = value.clone();
    if s.2 || s.1 == (window, value.clone()) {
        return;
    }
    s.2 = true;
    let (id, op) = (node.to_owned(), op.clone());
    std::thread::spawn(move || {
        let mut tries = 0;
        loop {
            let want = SCALES.lock().unwrap().as_ref().and_then(|m| m.get(&id)).map_or(value.clone(), |s| s.0.clone());
            let put = |t: &str| ["${percent}", "${scalePercent}", "${scale}"].iter().fold(t.to_owned(), |t, k| t.replace(k, &want));
            let words: Vec<Value> = op.as_array().into_iter().flatten().map(|w| w.as_str().map_or(w.clone(), |t| json!(put(t)))).collect();
            // Own (owner 2026-11-30, BUGS #438): `["file", "${scale}"]` is no op: the value written to `orkestri-scale.txt`
            // in the card's folder of the extension's data, which the program reads (ORKESTRI_SCALE_FILE: DeckCraft,
            // SoundCraft, AniCraft, ReaCut).
            let done = match words.split_first() {
                Some((o, args)) if o == "file" => crate::app_bridge::var(&id, "${instancePath}")
                    .is_some_and(|dir| std::fs::write(std::path::Path::new(&dir).join("orkestri-scale.txt"), args.first().and_then(Value::as_str).unwrap_or_default()).is_ok()),
                Some((o, args)) => crate::app_bridge::call(&id, &id, o.as_str().unwrap_or_default(), args, "", std::time::Duration::from_secs(10)).is_ok(),
                None => false,
            };
            tries += 1;
            let mut all = SCALES.lock().unwrap();
            let Some(s) = all.as_mut().and_then(|m| m.get_mut(&id)) else { return };
            if done {
                s.1 = (window, want.clone());
            }
            if s.0 == s.1.1 || (!done && tries >= 10) {
                s.2 = false;
                return;
            }
            drop(all);
            if !done {
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
        }
    });
}

/// Card `node`'s program shown its result only or its tools (it waits for the program: not on the frame's thread);
/// whether it took.
/// Own (BUGS #407): `["file", "<text>"]` is no op: the text written to `orkestri-view.txt` in the card's folder of the
/// extension's data (`${instancePath}`), which the program reads (ReaCut, ORKESTRI_VIEW_FILE).
pub(crate) fn put_view(node: &str, views: &Value, result: bool) -> bool {
    let words = views[if result { "result" } else { "tools" }].as_array().cloned().unwrap_or_default();
    if words.first().and_then(Value::as_str) == Some("file") {
        return crate::app_bridge::var(node, "${instancePath}")
            .is_some_and(|dir| std::fs::write(std::path::Path::new(&dir).join("orkestri-view.txt"), words.get(1).and_then(Value::as_str).unwrap_or_default()).is_ok());
    }
    if words.first().and_then(Value::as_str).is_none() {
        return false;
    }
    let id = node.to_owned();
    let (op, args) = words.split_first().unwrap();
    match crate::app_bridge::call(&id, &id, op.as_str().unwrap_or_default(), args, "", std::time::Duration::from_secs(10)) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("views of {id}: {e}");
            false
        }
    }
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![json!(node), json!({ "content": { "kind": "appWindow", "patch": fields } })]);
}

/// Card `node` put to rest (its window hidden, its sound off) or woken (shown, its sound back unless `muted`).
fn rest(app: &mut App, workspace: &str, node: &str, on: bool, muted: bool) {
    if let Some(program) = crate::native_window::program_of_card(node) {
        crate::native_window::mute(&program, on || muted);
    }
    patch(app, workspace, node, json!({ "resting": on }));
}

/// A window let go leaves its sound as it found it and the card awake.
fn wake_before_release(app: &mut App, workspace: &str, node: &str, f: &Value) {
    if f["muted"] == true || f["resting"] == true {
        if let Some(program) = crate::native_window::program_of_card(node) {
            crate::native_window::mute(&program, false);
        }
        patch(app, workspace, node, json!({ "muted": false, "resting": false }));
    }
}

#[cfg(test)]
mod scale_tests {
    use super::scale_value;
    use serde_json::json;

    // BUGS #432: each Craft app's interface size in its own unit, within its range and on its steps.
    #[test]
    fn each_app_gets_its_interface_size_in_its_own_unit() {
        let views = |op: &str, extra: serde_json::Value| { let mut v = json!({ "scale": ["run", "x", op] }); v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone()); v };
        // Orkestri at 1.5 on a monitor of 1.5, the canvas at 50%: the content at 0.75 a point.
        assert_eq!(scale_value(&views("{\"percent\":${percent}}", json!({})), 0.75, 1.5), "75");
        assert_eq!(scale_value(&views("{\"scale\":${scale}}", json!({ "scaleRange": [0.75, 3] })), 0.75, 1.5), "0.75", "half the monitor's, held at the least");
        assert_eq!(scale_value(&views("{\"scale\":${scale}}", json!({ "scaleRange": [0.75, 3] })), 1.8, 1.5), "1.20");
        assert_eq!(scale_value(&views("{\"percent\":${scalePercent}}", json!({ "scaleRange": [75, 200] })), 3.6, 1.5), "200");
        assert_eq!(scale_value(&views("\"${percent}\"", json!({ "scaleSteps": [75, 100, 125, 150] })), 1.32, 1.0), "125");
        assert_eq!(scale_value(&views("{\"percent\":${percent}}", json!({})), 9.0, 1.0), "300", "a sane most when none is named");
        // BUGS #438: the file our builds read takes the multiple of the monitor's.
        assert_eq!(scale_value(&json!({ "scale": ["file", "${scale}"], "scaleRange": [0.5, 3] }), 0.75, 1.5), "0.50");
    }
}
