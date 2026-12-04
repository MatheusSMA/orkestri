// ui/src/partituras/Partituras.jsx and ui/styles/partituras.css: the floating panel of the saved scores and the boxes
// that make, edit, update and delete one. The desktop keeps the scores; the canvas puts one on the canvas.
//   the canvas asks       `ask(app, "new" | "update", workspace_id, ids)`     "Nova Partitura" / "Atualizar Partitura"
//   this host answers     `State::apply` = Some(id)                         put that score on the canvas (double click, menu)
//   a row dragged out carries `Dragged(id)` as egui's drag-and-drop payload.
// The panel is shown while `App::partituras_open` (the window tool, the Partituras rows of the menus). Not offered, as
// in the JS: exporting all the scores, the chat history, leaving a terminal out, the preset commands.
mod texts;

use crate::App;
use crate::dialog;
use crate::draw::{self, sans};
use crate::menu::{Item, Menu, Outcome};
use eframe::egui::{self, Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use texts::{LABELS, Labels};

/// What a score row carries while it is dragged onto the canvas: the score's id.
#[derive(Clone)]
pub struct Dragged(pub String);

#[derive(Default)]
pub struct State {
    shown: bool,
    scores: Vec<Value>,
    query: String,
    /// The scope: None for all, Some("") for global, or the id of a workspace.
    scope: Option<String>,
    note: Option<String>,
    menu: Option<(Menu, Option<Value>)>,
    form: Option<Form>,
    removing: Option<Value>,
    /// A score to put on the canvas, for the canvas to take.
    pub apply: Option<String>,
}

enum Kind {
    New,
    Edit(Value),
    Update,
}

struct Form {
    kind: Kind,
    workspace_id: String,
    ids: Vec<String>,
    tab: usize,
    busy: bool,
    fresh: bool,
    name: String,
    description: String,
    icon: String,
    everywhere: bool,
    with_commands: bool,
    commands: serde_json::Map<String, Value>,
    query: String,
    chosen: Option<String>,
}

fn same(a: &Value, b: &str) -> bool {
    a.as_str().is_some_and(|a| a.eq_ignore_ascii_case(b))
}

fn load(app: &mut App) {
    app.shell.partituras.scores = app.store.call("partitura.list", vec![]).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
}

/// The canvas asks for "Nova Partitura" (`new`) or "Atualizar Partitura" (`update`) for the cards `ids`.
pub fn ask(app: &mut App, kind: &str, workspace_id: &str, ids: Vec<String>) {
    if workspace_id.is_empty() || ids.is_empty() {
        return;
    }
    load(app);
    let first = app.shell.partituras.scores.first().and_then(|s| s["id"].as_str()).map(str::to_owned);
    let kind = if kind == "update" { Kind::Update } else { Kind::New };
    app.shell.partituras.form = Some(Form::of(kind, workspace_id, ids, first));
}

impl Form {
    fn of(kind: Kind, workspace_id: &str, ids: Vec<String>, chosen: Option<String>) -> Self {
        let score = if let Kind::Edit(s) = &kind { s.clone() } else { Value::Null };
        Form {
            name: score["name"].as_str().unwrap_or_default().into(),
            description: score["description"].as_str().unwrap_or_default().into(),
            icon: score["icon"].as_str().unwrap_or("book").into(),
            everywhere: !score.is_null() && score["workspaceId"].is_null(),
            kind,
            workspace_id: workspace_id.into(),
            ids,
            tab: 0,
            busy: false,
            fresh: true,
            with_commands: true,
            commands: Default::default(),
            query: String::new(),
            chosen,
        }
    }
}

/// The cards of an arrangement for its small picture: { kind, x, y, width, height } and the glyph of a terminal.
fn cards_of(nodes: &[Value]) -> Vec<Value> {
    nodes.iter().map(|n| {
        let kind = n["content"]["kind"].clone();
        let glyph = if kind == "terminal" { crate::shell::glyph_of_icon(n["content"]["terminal"]["icon"].as_str().unwrap_or_default()).map(Value::from) } else { None };
        let f = &n["frame"];
        json!({ "kind": kind, "x": f["x"], "y": f["y"], "width": f["width"], "height": f["height"], "glyph": glyph })
    }).collect()
}

/// `Picture`: each card as a plain sheet in its place, the whole fitted in the frame with 13.125 to spare, on a grid of 8.
pub fn picture(app: &mut App, ui: &egui::Ui, rect: Rect, cards: &[Value], radius: f32) {
    draw::fill(ui, rect, radius, Color32::WHITE);
    // The tile's 0.5 px line stands on its edge and is clipped by the tile: half of it is seen (measured: 7 of 255, not 14).
    let ink = Color32::from_rgb(0x1d, 0x1d, 0x1f).gamma_multiply(0.06);
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut x = rect.left() + 8.0;
    while x < rect.right() {
        p.vline(x, rect.y_range(), Stroke::new(0.5, ink));
        x += 8.0;
    }
    let mut y = rect.top() + 8.0;
    while y < rect.bottom() {
        p.hline(rect.x_range(), y, Stroke::new(0.5, ink));
        y += 8.0;
    }
    if cards.is_empty() {
        return;
    }
    let num = |c: &Value, k: &str| c[k].as_f64().unwrap_or(0.0) as f32;
    let left = cards.iter().map(|c| num(c, "x")).fold(f32::INFINITY, f32::min);
    let top = cards.iter().map(|c| num(c, "y")).fold(f32::INFINITY, f32::min);
    let wide = cards.iter().map(|c| num(c, "x") + num(c, "width")).fold(f32::NEG_INFINITY, f32::max) - left;
    let high = cards.iter().map(|c| num(c, "y") + num(c, "height")).fold(f32::NEG_INFINITY, f32::max) - top;
    let spare = 13.125;
    let scale = ((rect.width() - 2.0 * spare) / wide).min((rect.height() - 2.0 * spare) / high);
    let (x0, y0) = (rect.left() + (rect.width() - wide * scale) / 2.0, rect.top() + (rect.height() - high * scale) / 2.0);
    for c in cards {
        let r = Rect::from_min_size(Pos2::new(x0 + (num(c, "x") - left) * scale, y0 + (num(c, "y") - top) * scale), Vec2::new(num(c, "width") * scale, num(c, "height") * scale));
        let note = c["kind"] == "stickyNote";
        let strip = r.height().min(if note { 16.0 } else { 28.0 } * scale);
        let paper = if note { Color32::from_rgb(0xff, 0xf9, 0xc4) } else { Color32::WHITE };
        p.rect(r, draw::radius_of(8.125 * scale), paper, Stroke::new(0.75, Color32::from_black_alpha(0x1f)), egui::StrokeKind::Middle);
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), strip));
        let tint = if note { Color32::from_black_alpha(0x0f) } else { Color32::from_rgb(0x1d, 0x1d, 0x1f).gamma_multiply(0x0f as f32 / 255.0) };
        p.rect_filled(head, draw::radius_of((8.125 * scale).min(strip / 2.0)), tint);
        if c["kind"] == "terminal" && r.height() > 30.0 {
            app.glyphs.paint(ui, c["glyph"].as_str().unwrap_or("terminal-window"), r.center() - Vec2::splat(6.25), 12.5, 2.0, Color32::from_rgb(0x1d, 0x1d, 0x1f));
        }
    }
}

pub fn host(app: &mut App, ui: &mut egui::Ui) {
    let l = &LABELS[app.texts.english as usize];
    if app.partituras_open {
        if !app.shell.partituras.shown {
            app.shell.partituras.shown = true;
            load(app);
        }
        panel(app, ui, l);
    } else {
        app.shell.partituras.shown = false;
    }
    if let Some(result) = app.store.answer("partitura.import") {
        bring(app, l, result);
    }
    if let Some((mut menu, score)) = app.shell.partituras.menu.take() {
        let items = match &score {
            Some(_) => vec![Item::row(l.add_to_canvas, 0), Item::row(l.edit, 1), Item::separator(), Item::row(l.save_as, 2), Item::separator(), Item::row(l.remove, 3).danger()],
            None => vec![Item::row(l.import_all, 4), Item::not(l.export_all)],
        };
        match menu.show(app, ui, &items) {
            Some(Outcome::Chosen(k)) => {
                let s = score.unwrap_or_default();
                let p = &mut app.shell.partituras;
                match k {
                    0 => p.apply = s["id"].as_str().map(str::to_owned),
                    1 => p.form = Some(Form::of(Kind::Edit(s.clone()), app.store.state.active_id.as_deref().unwrap_or_default(), vec![], None)),
                    2 => { let _ = app.store.call("partitura.export", vec![s["id"].clone()]); }
                    3 => p.removing = Some(s),
                    _ => {
                        app.shell.partituras.note = None;
                        app.store.post("partitura.import", vec![]);
                    }
                }
            }
            Some(Outcome::Closed) => {}
            None => app.shell.partituras.menu = Some((menu, score)),
        }
    }
    if let Some(mut form) = app.shell.partituras.form.take() {
        let done = if matches!(form.kind, Kind::Update) { update_box(app, ui, l, &mut form) } else { score_box(app, ui, l, &mut form) };
        if !done {
            app.shell.partituras.form = Some(form);
        }
    }
    if let Some(score) = app.shell.partituras.removing.take() {
        match ask_remove(app, ui, l, &score) {
            Some(true) => {
                let _ = app.store.call("partitura.delete", vec![score["id"].clone()]);
                load(app);
            }
            Some(false) => {}
            None => app.shell.partituras.removing = Some(score),
        }
    }
}

/// Importar Partituras…: the desktop reads the files chosen (its dialog answers at a later frame); the ones that are no
/// scores are counted in a line.
fn bring(app: &mut App, l: &Labels, result: Result<Value, String>) {
    match result {
        Ok(Value::Null) => {}
        Ok(result) => {
            load(app);
            let refused = result["refused"].as_array().map_or(0, Vec::len);
            if refused > 0 {
                app.shell.partituras.note = Some((l.ignored)(refused));
            }
        }
        Err(_) => app.shell.partituras.note = Some(l.import_failed.into()),
    }
}

/// `.ork-scores`: 340 x 600 at 12 from the right and 56 from the top, over the canvas.
fn panel(app: &mut App, ui: &mut egui::Ui, l: &Labels) {
    let t = app.theme;
    let window = ui.ctx().content_rect();
    let rect = Rect::from_min_size(Pos2::new(window.right() - 12.0 - 340.0, window.top() + 56.0), Vec2::new(340.0, 600.0f32.min(window.height() - 72.0)));
    let id = Id::unique("ork-scores");
    egui::Area::new(id).order(Order::Middle).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        ui.interact(rect, id.with("paper"), Sense::click());
        let s = egui::epaint::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(0x29) };
        ui.painter().add(s.as_shape(rect, draw::radius_of(18.0)));
        // color-mix(--background 92%, transparent) over a blur of what is under it. ponytail: no blur; the paper is drawn as it mixes.
        let edge = if t.dark { Color32::from_white_alpha(0x1f) } else { Color32::from_black_alpha(0x16) };
        draw::rounded(ui, rect, 18.0, t.background.gamma_multiply(0.92), Stroke::new(1.0, edge));
        // header: 19.5 high, padding 8.1 9.75 9.8; the close button at the left, the actions at the right.
        let mid = rect.top() + 1.0 + 8.1 + 9.75;
        let close = Rect::from_center_size(Pos2::new(rect.left() + 1.0 + 9.75 + 8.125, mid), Vec2::splat(16.25));
        draw::fill(ui, close, 8.125, t.fg.gamma_multiply(0.06));
        app.glyphs.paint(ui, "x", close.center() - Vec2::splat(8.125 / 2.0), 8.125, 2.0, t.fg_muted);
        if ui.interact(close, id.with("close"), Sense::click()).on_hover_text(l.close).clicked() {
            app.partituras_open = false;
        }
        let actions = Rect::from_center_size(Pos2::new(rect.right() - 1.0 - 9.75 - 9.75, mid), Vec2::splat(19.5));
        let ar = ui.interact(actions, id.with("actions"), Sense::click()).on_hover_text(l.actions);
        if ar.hovered() {
            draw::fill(ui, actions, 6.125, t.bg_hover);
        }
        app.glyphs.paint(ui, "ellipsis", actions.center() - Vec2::splat(11.375 / 2.0), 11.375, 2.0, t.fg_muted);
        if ar.clicked() {
            app.shell.partituras.menu = Some((Menu::new(Pos2::new(actions.right() - 193.6, actions.bottom() + 4.4)), None));
        }
        let (x, w) = (rect.left() + 1.0 + 9.75, rect.width() - 2.0 - 19.5);
        let mut y = rect.top() + 1.0 + 37.4;
        // The search, a pill of 26.5.
        let search = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 26.5));
        draw::fill(ui, search, 13.25, t.fg.gamma_multiply(0.05));
        app.glyphs.paint(ui, "search", Pos2::new(search.left() + 8.125, search.center().y - 4.875), 9.75, 2.0, t.fg_muted);
        let field = Rect::from_min_max(Pos2::new(search.left() + 8.125 + 9.75 + 4.875, search.top()), Pos2::new(search.right() - 8.125, search.bottom()));
        dialog::input(ui, id.with("search"), field, 0.0, &mut app.shell.partituras.query, sans(12.0, 400.0), 16.8, t.fg, l.search, t.fg_muted, 200, false);
        y = search.bottom() + 8.1;
        // The scope: Todos, Global and each workspace.
        let spaces: Vec<Value> = app.store.state.workspaces.iter().filter(|w| w["readOnly"] != true).cloned().collect();
        let scopes: Vec<(Option<String>, String)> = [(None, l.all.to_owned()), (Some(String::new()), l.global.to_owned())].into_iter()
            .chain(spaces.iter().map(|s| (s["id"].as_str().map(str::to_owned), s["name"].as_str().unwrap_or_default().to_owned()))).collect();
        let mut bx = x;
        for (k, (scope, label)) in scopes.iter().enumerate() {
            let bw = draw::width(ui, label, sans(11.0, 500.0)) + 16.25;
            let b = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 21.9));
            let pressed = app.shell.partituras.scope == *scope;
            draw::fill(ui, b, 10.95, if pressed { t.accent } else { t.fg.gamma_multiply(0.05) });
            draw::text(ui, b.center().x, b.top() + 3.25, 15.4, label, sans(11.0, 500.0), if pressed { Color32::WHITE } else { t.fg_muted }, Align2::CENTER_TOP, None);
            if ui.interact(b, id.with(("scope", k)), Sense::click()).clicked() {
                app.shell.partituras.scope = scope.clone();
            }
            bx += bw + 4.875;
        }
        y += 21.9 + 1.625;
        // The foot: the hint (and the note of the last import over it), centred, 9.75 from the bottom.
        let hint_h = dialog::wrap(ui, l.hint, sans(11.0, 400.0), w).len() as f32 * 13.0;
        let hint_top = rect.bottom() - 1.0 - 9.75 - hint_h;
        dialog::centred(ui, rect.center().x, hint_top, w, 13.0, l.hint, sans(11.0, 400.0), t.fg_muted);
        let mut list_bottom = hint_top - 8.125;
        if let Some(note) = app.shell.partituras.note.clone() {
            let h = dialog::wrap(ui, &note, sans(11.0, 400.0), w).len() as f32 * 15.15;
            list_bottom -= h + 6.5;
            dialog::centred(ui, rect.center().x, list_bottom + 6.5, w, 15.15, &note, sans(11.0, 400.0), t.warning);
        }
        let scores = app.shell.partituras.scores.clone();
        if scores.is_empty() {
            // .ork-scores-none: in the middle of what is left, 9.75 between its parts.
            let inner = w + 19.5 - 32.5;
            let parts: Vec<(&str, f32, f32, draw::Font, Color32)> = std::iter::once((l.none, 21.0, 0.0, sans(15.0, 600.0), t.fg))
                .chain(l.about.iter().map(|p| (*p, 18.2, 0.0, sans(13.0, 400.0), t.fg_muted)))
                .chain(std::iter::once((l.how, 17.9, 1.625, sans(11.0, 400.0), t.fg_muted))).collect();
            let heights: Vec<f32> = parts.iter().map(|(text, line, pad, font, _)| dialog::wrap(ui, text, *font, inner).len() as f32 * line + pad).collect();
            let total = heights.iter().sum::<f32>() + 9.75 * (parts.len() - 1) as f32;
            let mut py = y + 8.2 + (list_bottom - y - 8.2 - total) / 2.0;
            for ((text, line, pad, font, color), h) in parts.iter().zip(heights) {
                dialog::lines(ui, rect.left() + 1.0 + 16.25, py + pad, inner, *line, text, *font, *color);
                py += h + 9.75;
            }
            return;
        }
        y += 8.2;
        let needle = app.shell.partituras.query.trim().to_lowercase();
        let scope = app.shell.partituras.scope.clone();
        let mut list = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        list.set_clip_rect(Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), list_bottom)));
        for score in scores.iter().filter(|s| match &scope {
            None => true,
            Some(g) if g.is_empty() => s["workspaceId"].is_null(),
            Some(w) => same(&s["workspaceId"], w),
        } && s["name"].as_str().unwrap_or_default().to_lowercase().contains(&needle)) {
            let row = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 6.5 + 150.0 + 6.5 + 18.2 + 6.5));
            let sid = score["id"].as_str().unwrap_or_default().to_owned();
            let r = list.interact(row, id.with(("score", &sid)), Sense::click_and_drag()).on_hover_text(l.add);
            r.dnd_set_drag_payload(Dragged(sid.clone()));
            draw::fill(&list, row, 13.0, Color32::from_rgba_unmultiplied(0, 0x7a, 0xff, 0x17));
            let pic = Rect::from_min_size(row.min + Vec2::splat(6.5), Vec2::new(305.5, 150.0));
            let cards = score["cards"].as_array().cloned().unwrap_or_default();
            picture(app, &list, pic, &cards, 8.0);
            let label_top = pic.bottom() + 6.5;
            app.glyphs.paint(&list, "book", Pos2::new(row.left() + 6.5 + 1.6, label_top + 3.1), 12.0, 2.0, t.accent);
            draw::text(&list, row.left() + 6.5 + 1.6 + 12.0 + 4.9, label_top, 18.2, score["name"].as_str().unwrap_or_default(), sans(13.0, 500.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 13.0 - 3.2 - 16.9));
            if r.double_clicked() {
                app.shell.partituras.apply = Some(sid);
            } else if r.secondary_clicked() && let Some(p) = r.interact_pointer_pos() {
                app.shell.partituras.menu = Some((Menu::new(p), Some(score.clone())));
            }
            y = row.bottom() + 6.5;
        }
    });
}

/// "Nova Partitura" and "Editar Partitura": 900 x 680, the picture at the left, the tabs Partitura and Detalhes at the right.
fn score_box(app: &mut App, ui: &mut egui::Ui, l: &Labels, f: &mut Form) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-score-box");
    let score = if let Kind::Edit(s) = &f.kind { Some(s.clone()) } else { None };
    let home = app.store.state.workspaces.iter().find(|w| w["readOnly"] != true && same(&w["id"], score.as_ref().and_then(|s| s["workspaceId"].as_str()).unwrap_or(&f.workspace_id))).cloned();
    let nodes: Vec<Value> = if score.is_some() { vec![] } else { home.as_ref().and_then(|h| h["nodes"].as_array()).into_iter().flatten().filter(|n| n["id"].as_str().is_some_and(|i| f.ids.iter().any(|x| x == i))).cloned().collect() };
    let cards = score.as_ref().map_or_else(|| cards_of(&nodes), |s| s["cards"].as_array().cloned().unwrap_or_default());
    let terminals: Vec<Value> = score.as_ref().map_or_else(
        || nodes.iter().filter(|n| n["content"]["kind"] == "terminal").map(|n| json!({ "id": n["id"], "name": n["content"]["terminal"]["name"], "command": n["content"]["terminal"]["command"].as_str().unwrap_or_default() })).collect(),
        |s| s["terminals"].as_array().cloned().unwrap_or_default());
    let title = if score.is_some() { l.edit_title } else { l.new_title };
    let mut out = false;
    let mut submit = false;
    let window = ui.ctx().content_rect();
    let (bw, bh) = (900.0f32.min(window.width() - 32.0), 680.0f32.min(window.height() - 32.0));
    let closed = dialog::modal(ui, id, bw, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let rect = Rect::from_min_size(rect.min, Vec2::new(bw, bh));
        draw::text(ui, rect.center().x, rect.top() + 13.0, 24.3, title, sans(17.0, 600.0), t.fg, Align2::CENTER_TOP, None);
        ui.painter().hline(rect.x_range(), rect.top() + 51.3 - 0.5, Stroke::new(1.0, t.border));
        let foot_top = rect.bottom() - 53.0;
        ui.painter().hline(rect.x_range(), foot_top + 0.5, Stroke::new(1.0, t.border));
        // The body: the picture's frame of 503.8, then the side.
        let body_top = rect.top() + 51.3 + 16.2;
        let preview = Rect::from_min_max(Pos2::new(rect.left() + 16.25, body_top), Pos2::new(rect.left() + 16.25 + 503.8, foot_top - 16.2));
        draw::rounded(ui, preview, 12.125, t.fg.gamma_multiply(0.02), Stroke::new(1.0, t.border));
        if !cards.is_empty() {
            picture(app, ui, preview.shrink(1.0), &cards, 10.0);
        }
        let side = Rect::from_min_max(Pos2::new(preview.right() + 16.2 + 3.2, body_top), Pos2::new(rect.right() - 16.25 - 9.75, foot_top - 16.2));
        let pill = Rect::from_min_size(Pos2::new(side.left() - 3.2, side.top()), Vec2::new(side.width() + 3.2 + 9.75, 30.1));
        draw::fill(ui, pill, 8.125, t.fg.gamma_multiply(0.06));
        let half = (pill.width() - 3.25) / 2.0;
        for (k, label) in [l.tab_score, l.tab_details].into_iter().enumerate() {
            let tab = Rect::from_min_size(Pos2::new(pill.left() + 1.625 + k as f32 * half, pill.top() + 1.625), Vec2::new(half, 30.1 - 3.25));
            if f.tab == k {
                ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(0x1f) }.as_shape(tab, draw::radius_of(6.125)));
                draw::fill(ui, tab, 6.125, t.background);
            }
            draw::text(ui, tab.center().x, tab.center().y - 8.55, 17.1, label, sans(12.0, 500.0), if f.tab == k { t.fg } else { t.fg_muted }, Align2::CENTER_TOP, None);
            if ui.interact(tab, id.with(("tab", k)), Sense::click()).clicked() {
                f.tab = k;
            }
        }
        let (x, w) = (side.left(), side.width());
        let mut y = pill.bottom() + 16.2;
        let span = |ui: &egui::Ui, y: f32, text: &str| draw::text(ui, x, y, 17.1, text, sans(12.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let edge = |ui: &egui::Ui, r: Rect, focus: bool| draw::rounded(ui, r, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, focus)));
        if f.tab == 0 {
            span(ui, y, l.score_name);
            let field = Rect::from_min_size(Pos2::new(x, y + 17.1 + 4.875), Vec2::new(w, 29.3));
            let focus = std::mem::take(&mut f.fresh);
            let r = dialog::input(ui, id.with("name"), field.shrink(1.0), 8.125, &mut f.name, sans(11.375, 500.0), 16.25, t.fg, "", t.fg_muted, 200, focus);
            edge(ui, field, dialog::focused(ui, &r));
            submit |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            y = field.bottom() + 16.2;
            span(ui, y, l.description);
            let area = Rect::from_min_size(Pos2::new(x, y + 17.1 + 4.875), Vec2::new(w, 52.0));
            let edit = egui::TextEdit::multiline(&mut f.description).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
                .font(egui::FontId::new(11.375, sans(11.375, 500.0).family())).text_color(t.fg).desired_width(w - 18.25).char_limit(4000);
            let r = dialog::text_area(ui, area.shrink2(Vec2::new(9.125, 7.5)), id.with("description"), edit);
            edge(ui, area, dialog::focused(ui, &r));
            y = area.bottom() + 16.2;
            if score.is_none() {
                // What a score keeps of its terminals is chosen when it is made.
                let check = |ui: &egui::Ui, y: f32, key: &str, label: &str, small: &str, on: &mut bool, enabled: bool| {
                    let a = if enabled { 1.0 } else { 0.6 };
                    let tx = x + 13.0 + 6.5;
                    draw::text(ui, tx, y, 18.6, label, sans(13.0, 400.0), t.fg.gamma_multiply(a), Align2::LEFT_TOP, None);
                    let h = 18.6 + 1.6 + dialog::lines(ui, tx, y + 18.6 + 1.6, w - 19.5, 17.9, small, sans(11.0, 400.0), t.fg_muted.gamma_multiply(a));
                    dialog::checkbox(&t, ui, id.with(key), Pos2::new(x, y + 1.6), Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)), on, enabled);
                    h
                };
                y += check(ui, y, "commands", l.commands, l.commands_hint, &mut f.with_commands, true) + 16.2 - 8.0;
                y += check(ui, y, "history", l.history, l.history_hint, &mut false, false) + 16.2;
            }
            span(ui, y, l.workspace);
            let sel = Rect::from_min_size(Pos2::new(x, y + 17.1 + 4.875), Vec2::new(w, 29.3));
            let options = [(l.everywhere.to_owned(), true), (home.as_ref().and_then(|h| h["name"].as_str()).unwrap_or_default().to_owned(), true)];
            if let Some(k) = crate::shell::select(app, ui, id.with("where"), sel, 8.125, t.background, sans(13.0, 400.0), 8.125, 8.1, &options, if f.everywhere { 0 } else { 1 }, true) {
                f.everywhere = k == 0;
            }
            y = sel.bottom() + 16.2;
            draw::text(ui, x, y, 18.5714, l.icon, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
            let grid = Rect::from_min_size(Pos2::new(x, y + 18.5714), Vec2::new(w, 2.0 + 13.0 + 5.0 * 26.0 + 4.0 * 4.875));
            draw::rounded(ui, grid, 8.125, t.bg, Stroke::new(1.0, t.border));
            let col = (grid.width() - 2.0 - 13.0 - 7.0 * 4.875) / 8.0;
            for k in 0..=crate::shell::TERMINAL_ICONS.len() {
                let cell = Rect::from_min_size(Pos2::new(grid.left() + 7.5 + (k % 8) as f32 * (col + 4.875), grid.top() + 7.5 + (k / 8) as f32 * 30.875), Vec2::splat(26.0));
                if k == 0 {
                    crate::shell::emoji(ui, cell.center());
                    continue;
                }
                let icon = crate::shell::TERMINAL_ICONS[k - 1];
                let r = ui.interact(cell, id.with(("icon", k)), Sense::click());
                if f.icon == icon {
                    draw::fill(ui, cell, 6.125, t.accent.gamma_multiply(0.2));
                    ui.painter().rect_stroke(cell, draw::radius_of(6.125), Stroke::new(1.5, t.accent), egui::StrokeKind::Outside);
                } else if r.hovered() {
                    draw::fill(ui, cell, 6.125, t.bg_hover);
                }
                app.glyphs.paint(ui, crate::shell::glyph_of_icon(icon).unwrap_or("terminal-window"), cell.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg.gamma_multiply(0.8));
                if r.clicked() {
                    f.icon = icon.to_owned();
                }
            }
        } else {
            draw::text(ui, x, y, 15.7, l.terminals, sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
            y += 15.7 + 3.2 + 3.25;
            if terminals.is_empty() {
                draw::text(ui, x, y, 16.25, l.no_terminals, sans(11.375, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
            }
            for term in &terminals {
                let tid = term["id"].as_str().unwrap_or_default().to_owned();
                let name = term["name"].as_str().unwrap_or_default();
                app.glyphs.paint(ui, "terminal-window", Pos2::new(x, y + 2.3), 14.0, 2.0, t.accent);
                draw::text(ui, x + 14.0 + 6.5, y, 18.6, name, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, Some(w - 40.0 - 13.0));
                app.glyphs.paint(ui, "x", Pos2::new(x + w - 19.5 + 4.0625, y + 3.6), 11.375, 2.0, t.fg_muted.gamma_multiply(0.45));
                let field = Rect::from_min_size(Pos2::new(x + 14.0 + 6.5, y + 18.6 + 3.25), Vec2::new(w - 14.0 - 6.5 - 6.5 - 19.5, 26.0));
                let mut command = f.commands.get(&tid).and_then(Value::as_str).unwrap_or(term["command"].as_str().unwrap_or_default()).to_owned();
                let r = dialog::input(ui, id.with(("command", &tid)), field.shrink(1.0), 8.125, &mut command, sans(11.375, 400.0), 16.25, t.fg, "", t.fg_muted, 2000, false);
                edge(ui, field, dialog::focused(ui, &r));
                if r.changed() {
                    f.commands.insert(tid.clone(), json!(command));
                }
                app.glyphs.paint(ui, "chevrons-up-down", Pos2::new(field.right() + 6.5 + 4.25, field.center().y - 5.5), 11.0, 2.0, t.fg_muted.gamma_multiply(0.45));
                y = field.bottom() + 9.75;
            }
        }
        // The foot: Cancelar and Criar / Salvar at the right.
        let ready = !f.name.trim().is_empty() && !f.busy;
        let go = if score.is_some() { l.save } else { l.create };
        let gw = draw::width(ui, go, sans(11.375, 500.0)) + 16.25 + 2.0;
        let cw = draw::width(ui, l.cancel, sans(11.375, 500.0)) + 16.25 + 2.0;
        let go_rect = Rect::from_min_size(Pos2::new(rect.right() - 16.25 - gw, foot_top + 1.0 + 12.5), Vec2::new(gw, 26.0));
        let cancel = Rect::from_min_size(Pos2::new(go_rect.left() - 6.6 - cw, go_rect.top()), Vec2::new(cw, 26.0));
        out |= dialog::button(ui, id.with("cancel"), cancel, 8.125, t.background, Some(t.border), l.cancel, sans(11.375, 500.0), t.fg, true).clicked();
        submit |= dialog::button(ui, id.with("go"), go_rect, 8.125, t.accent, None, go, sans(11.375, 500.0), Color32::WHITE, ready).clicked();
        submit &= ready;
        bh
    });
    if submit {
        f.busy = true;
        let mut input = json!({ "name": f.name.trim(), "description": f.description, "icon": f.icon });
        if !f.commands.is_empty() {
            input["commands"] = Value::Object(f.commands.clone());
        }
        let result = match &score {
            Some(s) => {
                input["workspaceId"] = if f.everywhere { Value::Null } else if s["workspaceId"].is_null() { json!(f.workspace_id) } else { s["workspaceId"].clone() };
                app.store.call("partitura.edit", vec![s["id"].clone(), input])
            }
            None => {
                input["global"] = json!(f.everywhere);
                input["ids"] = json!(f.ids);
                input["includeCommands"] = json!(f.with_commands);
                app.store.change("partitura.create", &f.workspace_id, vec![input])
            }
        };
        if result.is_ok() {
            load(app);
            return true;
        }
        f.busy = false;
    }
    closed || out
}

/// "Atualizar Partitura": 980 x 560, the scores at the left, the current layout and the new one side by side.
fn update_box(app: &mut App, ui: &mut egui::Ui, l: &Labels, f: &mut Form) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-score-update");
    let scores = app.shell.partituras.scores.clone();
    let home = app.store.state.workspaces.iter().find(|w| same(&w["id"], &f.workspace_id)).cloned().unwrap_or_default();
    let selected: Vec<Value> = cards_of(&home["nodes"].as_array().into_iter().flatten().filter(|n| n["id"].as_str().is_some_and(|i| f.ids.iter().any(|x| x == i))).cloned().collect::<Vec<_>>());
    let score = scores.iter().find(|s| s["id"].as_str() == f.chosen.as_deref()).cloned();
    let mut out = false;
    let mut submit = false;
    let window = ui.ctx().content_rect();
    let (bw, bh) = (980.0f32.min(window.width() - 32.0), 560.0f32.min(window.height() - 32.0));
    let closed = dialog::modal(ui, id, bw, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let rect = Rect::from_min_size(rect.min, Vec2::new(bw, bh));
        draw::text(ui, rect.center().x, rect.top() + 13.0, 24.3, l.update_title, sans(17.0, 600.0), t.fg, Align2::CENTER_TOP, None);
        ui.painter().hline(rect.x_range(), rect.top() + 51.3 - 0.5, Stroke::new(1.0, t.border));
        let foot_top = rect.bottom() - 100.8;
        ui.painter().hline(rect.x_range(), foot_top + 0.5, Stroke::new(1.0, t.border));
        let top = rect.top() + 51.3 + 16.2;
        let x = rect.left() + 16.25;
        // The list: the search, then one row per score.
        let search = Rect::from_min_size(Pos2::new(x, top), Vec2::new(210.0, 29.3));
        let focus = std::mem::take(&mut f.fresh);
        let r = dialog::input(ui, id.with("search"), search.shrink(1.0), 8.125, &mut f.query, sans(11.375, 400.0), 16.25, t.fg, l.search, t.fg_muted, 200, focus);
        draw::rounded(ui, search, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
        let mut y = search.bottom() + 9.2 + 3.2;
        let needle = f.query.trim().to_lowercase();
        for s in scores.iter().filter(|s| s["name"].as_str().unwrap_or_default().to_lowercase().contains(&needle)) {
            let row = Rect::from_min_size(Pos2::new(x + 5.8, y), Vec2::new(210.0 - 11.6, 30.1));
            let pressed = s["id"].as_str() == f.chosen.as_deref();
            if pressed {
                draw::fill(ui, row, 6.125, t.accent.gamma_multiply(0.15));
            }
            app.glyphs.paint(ui, "book-open", Pos2::new(row.left() + 6.5, row.center().y - 6.5), 13.0, 2.0, t.fg_muted);
            draw::text(ui, row.left() + 6.5 + 13.0 + 6.5, row.top() + 6.5, 17.1, s["name"].as_str().unwrap_or_default(), sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, Some(row.width() - 32.5));
            if ui.interact(row, id.with(("choice", s["id"].as_str())), Sense::click()).clicked() {
                f.chosen = s["id"].as_str().map(str::to_owned);
            }
            y += 30.1 + 3.2;
        }
        // The two sections: Atual and Nova, each a heading, the picture of 208 and a line.
        let left = x + 210.0 + 16.2;
        let width = (rect.right() - 16.25 - left - 16.3) / 2.0;
        let made = score.as_ref().map_or(String::new(), |s| (l.made)(&made_day(s["createdAt"].as_str().unwrap_or_default())));
        for (k, (heading, cards, line)) in [(l.current, score.as_ref().and_then(|s| s["cards"].as_array().cloned()).unwrap_or_default(), made), (l.next, selected.clone(), l.selection.to_owned())].into_iter().enumerate() {
            let sx = left + k as f32 * (width + 16.3);
            let sy = top + 63.2;
            draw::text(ui, sx, sy, 15.7, heading, sans(11.0, 600.0), t.fg_muted, Align2::LEFT_TOP, None);
            let frame = Rect::from_min_size(Pos2::new(sx, sy + 15.7 + 4.875), Vec2::new(width, 208.0));
            draw::rounded(ui, frame, 12.125, t.fg.gamma_multiply(0.02), Stroke::new(1.0, t.border));
            if !cards.is_empty() {
                picture(app, ui, frame.shrink(1.0), &cards, 10.0);
            }
            draw::text(ui, sx, frame.bottom() + 4.875, 15.7, &line, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        }
        // The foot: the chat history (not offered), then Cancelar and Atualizar.
        let fx = rect.left() + 16.25;
        let fy = foot_top + 1.0 + 12.5;
        draw::text(ui, fx + 13.0 + 6.5, fy, 18.6, l.history, sans(13.0, 400.0), t.fg.gamma_multiply(0.6), Align2::LEFT_TOP, None);
        dialog::lines(ui, fx + 13.0 + 6.5, fy + 18.6 + 1.6, rect.width() - 52.0, 17.9, l.history_hint, sans(11.0, 400.0), t.fg_muted.gamma_multiply(0.6));
        dialog::checkbox(&t, ui, id.with("history"), Pos2::new(fx, fy + 1.6), Rect::NOTHING, &mut false, false);
        let by = fy + 38.1 + 9.75;
        let gw = draw::width(ui, l.update, sans(11.375, 500.0)) + 16.25 + 2.0;
        let cw = draw::width(ui, l.cancel, sans(11.375, 500.0)) + 16.25 + 2.0;
        let go = Rect::from_min_size(Pos2::new(rect.right() - 16.25 - gw, by), Vec2::new(gw, 26.0));
        let cancel = Rect::from_min_size(Pos2::new(go.left() - 6.6 - cw, by), Vec2::new(cw, 26.0));
        out |= dialog::button(ui, id.with("cancel"), cancel, 8.125, t.background, Some(t.border), l.cancel, sans(11.375, 500.0), t.fg, true).clicked();
        let on = score.is_some() && !f.busy;
        submit = dialog::button(ui, id.with("go"), go, 8.125, t.accent, None, l.update, sans(11.375, 500.0), Color32::WHITE, on).clicked() && on;
        bh
    });
    if submit && let Some(s) = score {
        f.busy = true;
        if app.store.change("partitura.update", &f.workspace_id, vec![s["id"].clone(), json!(f.ids)]).is_ok() {
            load(app);
            return true;
        }
        f.busy = false;
    }
    closed || out
}

/// toLocaleDateString('pt-BR', { day: 'numeric', month: 'short', year: 'numeric' }) of an ISO moment ("18 de nov. de 2026").
fn made_day(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.", "dez."];
    let mut p = iso.get(..10).unwrap_or_default().split('-').map(|n| n.parse::<usize>().ok());
    match (p.next().flatten(), p.next().flatten(), p.next().flatten()) {
        (Some(y), Some(m @ 1..=12), Some(d)) => format!("{d} de {} de {y}", MONTHS[m - 1]),
        _ => "Invalid Date".into(),
    }
}

/// `Excluir “name”?` (.ork-score-ask): 380 wide, the question, the line, Cancelar and Excluir Partitura.
fn ask_remove(app: &mut App, ui: &egui::Ui, l: &Labels, score: &Value) -> Option<bool> {
    let t = app.theme;
    let id = Id::unique("ork-score-ask");
    let title = (l.remove_ask)(score["name"].as_str().unwrap_or_default());
    let mut answer = None;
    let closed = dialog::modal(ui, id, 380.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.bg);
        let (x, w) = (rect.left() + 16.25, rect.width() - 32.5);
        let mut y = rect.top() + 16.25;
        y += dialog::lines(ui, x, y, w, 21.4, &title, sans(15.0, 600.0), t.fg) + 9.8;
        y += dialog::lines(ui, x, y, w, 21.1, l.remove_body, sans(13.0, 400.0), t.fg_muted) + 9.7;
        let red = Color32::from_rgb(0xff, 0x3b, 0x30);
        let dw = draw::width(ui, l.remove_do, sans(10.4, 500.0)) + 16.25 + 2.0;
        let cw = draw::width(ui, l.cancel, sans(10.4, 500.0)) + 16.25 + 2.0;
        let go = Rect::from_min_size(Pos2::new(x + w - dw, y), Vec2::new(dw, 22.8));
        let cancel = Rect::from_min_size(Pos2::new(go.left() - 6.5 - cw, y), Vec2::new(cw, 22.8));
        if dialog::button(ui, id.with("cancel"), cancel, 6.125, Color32::TRANSPARENT, Some(t.border), l.cancel, sans(10.4, 500.0), t.fg, true).clicked() {
            answer = Some(false);
        }
        if dialog::button(ui, id.with("go"), go, 6.125, red.gamma_multiply(0.1), None, l.remove_do, sans(10.4, 500.0), red, true).clicked() {
            answer = Some(true);
        }
        y + 22.8 + 16.25 - rect.top()
    });
    if closed { Some(false) } else { answer }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cards_of_a_selection_keep_their_frame_and_terminal_glyph() {
        let nodes = [json!({ "id": "a", "frame": { "x": 1, "y": 2, "width": 3, "height": 4 }, "content": { "kind": "terminal", "terminal": { "icon": "brain" } } })];
        let cards = cards_of(&nodes);
        assert_eq!(cards[0]["glyph"], "brain");
        assert_eq!((cards[0]["x"].as_f64(), cards[0]["height"].as_f64()), (Some(1.0), Some(4.0)));
    }

    #[test]
    fn a_creation_day_is_written_as_the_page_writes_it() {
        assert_eq!(made_day("2026-11-18T10:00:00.000Z"), "18 de nov. de 2026");
        assert_eq!(made_day("x"), "Invalid Date");
    }
}
