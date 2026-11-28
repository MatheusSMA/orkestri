// ui/src/floors/Floors.jsx and ui/styles/floors.css: the boxes of the floors of a workspace. The canvas and the menus ask
// for them with `ask` (the JS window events ork-floor-new / -rename / -delete / -status / -land / -info) and `opened`
// (ork-floors-opened, the list of floors was opened). The first time, "Conheça os Andares" comes before what was asked.
// A refusal these boxes say in their own words is asked quietly (store.ask). "Cópia independente", "Excluir o branch
// mesmo assim" and landing by a pull request are drawn and not offered, as in the JS.
mod texts;

use crate::App;
use crate::dialog::{self, Head};
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Key, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};
use texts::{Isolated, Labels};

/// What a box is asked for: `kind` is new, rename, delete, status, land or info; the rest as the canvas sends it.
#[derive(Clone, Default)]
pub struct Ask {
    pub kind: &'static str,
    pub workspace_id: String,
    pub floor_id: String,
    pub name: String,
    /// The cards on the floor (a count).
    pub cards: usize,
    /// The floor's status { state, text }, or null.
    pub status: Value,
    /// The floor's isolation { branchName, clonePath, seeding }, or null for a floor that is not isolated.
    pub isolation: Value,
}

impl Ask {
    pub fn new(kind: &'static str, workspace_id: &str) -> Self {
        Ask { kind, workspace_id: workspace_id.to_owned(), ..Default::default() }
    }
}

#[derive(Default)]
pub struct State {
    asked: Option<Ask>,
    /// What waits behind "Conheça os Andares": a box, or nothing.
    meeting: Option<Option<Ask>>,
    /// Whether the introduction was seen (appState.hasSeenFloorOnboarding), once read.
    seen: Option<bool>,
    form: Form,
}

/// What the person typed and chose in the box shown; made anew for each box.
#[derive(Default)]
struct Form {
    fresh: bool,
    busy: bool,
    name: String,
    text: String,
    branch: String,
    clone: bool,
    isolate: bool,
    existing: bool,
    folder: Option<String>,
    can: Option<Value>,
    refused: Option<String>,
    state: Option<String>,
    /// floor.inspect's answer; `target` the branch chosen to land in.
    seen: Option<Value>,
    target: Option<String>,
    keep: bool,
    lose: bool,
    branch_too: bool,
    said: Option<(&'static str, String, Vec<String>)>,
}

fn seen_intro(app: &mut App) -> bool {
    *app.shell.floors.seen.get_or_insert_with(|| app.store.call("appState.get", vec![]).map_or(true, |a| a["hasSeenFloorOnboarding"] == true))
}

/// A box of the floors is asked for.
pub fn ask(app: &mut App, asked: Ask) {
    if seen_intro(app) { open(app, Some(asked)) } else { app.shell.floors.meeting = Some(Some(asked)) }
}

/// The list of floors was opened: the introduction, the first time.
pub fn opened(app: &mut App) {
    if !seen_intro(app) {
        app.shell.floors.meeting = Some(None);
    }
}

fn open(app: &mut App, asked: Option<Ask>) {
    let f = &mut app.shell.floors;
    f.form = Form { fresh: true, name: asked.as_ref().filter(|a| a.kind == "rename").map(|a| a.name.clone()).unwrap_or_default(), ..Default::default() };
    if let Some(a) = &asked {
        f.form.state = a.status["state"].as_str().map(str::to_owned);
        f.form.text = a.status["text"].as_str().unwrap_or_default().to_owned();
    }
    f.asked = asked;
}

pub fn host(app: &mut App, ui: &mut egui::Ui) {
    if app.shell.floors.meeting.is_some() {
        meet(app, ui);
        return;
    }
    let Some(asked) = app.shell.floors.asked.clone() else { return };
    let en = app.texts.english;
    let (l, i) = (&texts::LABELS[en as usize], &texts::ISOLATED[en as usize]);
    let floor = app.store.state.workspaces.iter().find(|w| w["id"] == asked.workspace_id.as_str()).and_then(|w| w["floors"].as_array()?.iter().find(|f| f["id"] == asked.floor_id.as_str()).cloned()).unwrap_or_default();
    let done = match asked.kind {
        "new" if !asked.workspace_id.is_empty() => new_floor(app, ui, &asked, l, i),
        "rename" => rename(app, ui, &asked, l),
        "delete" if asked.isolation.is_null() => delete(app, ui, &asked, &floor, l, i),
        "delete" => delete_isolated(app, ui, &asked, l, i),
        "status" => status(app, ui, &asked, l),
        "land" => land(app, ui, &asked, l, i),
        "info" => info(app, ui, &asked, &floor, l, i),
        _ => true,
    };
    if done {
        app.shell.floors.asked = None;
    }
}

/// "Conheça os Andares": the whole window darkened, the words in its middle, Começar.
fn meet(app: &mut App, ui: &egui::Ui) {
    let l = &texts::LABELS[app.texts.english as usize];
    let id = Id::unique("ork-floor-meet");
    let mut begin = false;
    let closed = dialog::modal(ui, id, 320.9, Color32::from_black_alpha(0xbf), |ui, rect| {
        let c = rect.center().x;
        let mut y = rect.top() + 4.5;
        app.glyphs.paint(ui, "layers", Pos2::new(c - 28.0, y), 56.0, 2.0, Color32::from_white_alpha(0xe6));
        y += 56.0 + 30.5;
        y += dialog::centred(ui, c, y, rect.width(), 40.0, l.meet, sans(32.0, 700.0), Color32::WHITE) + 9.7;
        y += dialog::centred(ui, c, y, rect.width(), 24.0, l.meet_about, sans(15.0, 400.0), Color32::from_white_alpha(0x99)) + 32.5;
        let w = draw::width(ui, l.begin, sans(14.0, 600.0)) + 45.5;
        let button = Rect::from_min_size(Pos2::new(c - w / 2.0, y), Vec2::new(w, 35.85));
        dialog::ring(ui, button, 999.0);
        begin = dialog::button(ui, id.with("begin"), button, 999.0, Color32::WHITE, None, l.begin, sans(14.0, 600.0), Color32::BLACK, true).clicked();
        y + 35.85 - rect.top()
    });
    if begin || closed {
        app.shell.floors.seen = Some(true);
        let _ = app.store.call("appState.setHasSeenFloorOnboarding", vec![json!(true)]);
        let next = app.shell.floors.meeting.take().flatten();
        if next.is_some() {
            open(app, next);
        }
    }
}

/// The branch a floor gets when none is typed: floor/<the name in small letters, the rest as dashes>.
pub fn branch_of(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut slug = String::new();
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() { slug.push(c) } else if !slug.ends_with('-') { slug.push('-') }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() { "floor".into() } else { format!("floor/{slug}") }
}

/// The words for a refusal: the first code of the table the desktop's answer names.
fn why(error: &str, table: &[(&str, &'static str)], otherwise: &'static str) -> String {
    table.iter().find(|(code, _)| error.contains(code)).map_or(otherwise, |(_, w)| w).to_owned()
}

/// "Novo Andar" (.ork-floor-box): 380 wide, 20 of padding, the name, the folder of the person's own, the clone switch.
fn new_floor(app: &mut App, ui: &mut egui::Ui, asked: &Ask, l: &Labels, i: &Isolated) -> bool {
    let t = app.theme;
    if app.shell.floors.form.can.is_none() {
        app.shell.floors.form.can = Some(app.store.call("floor.canIsolate", vec![json!(asked.workspace_id)]).unwrap_or(Value::Null));
    }
    let id = Id::unique("ork-floor-new");
    let mut close = false;
    let mut submit = false;
    let closed = dialog::modal(ui, id, 380.0, dialog::BACKDROP, |ui, rect| {
        let f = &mut app.shell.floors.form;
        dialog::paper(ui, rect, t.bg);
        let (x, w) = (rect.left() + 20.0, rect.width() - 40.0);
        let mut y = rect.top() + 20.0;
        draw::text(ui, x, y, 18.6, l.add, sans(13.0, 700.0), t.fg, Align2::LEFT_TOP, None);
        y += 18.6 + 8.0;
        y += dialog::lines(ui, x, y, w, 15.15, l.add_about, sans(11.0, 400.0), t.fg_muted) + 19.9;
        draw::text(ui, x, y, 15.7, l.floor_name, sans(11.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 15.7 + 6.0;
        let field = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 24.0));
        let focus = std::mem::take(&mut f.fresh);
        let r = dialog::input(ui, id.with("name"), field.shrink(1.0), 7.0, &mut f.name, sans(13.0, 400.0), 18.2, t.fg, "", t.fg_muted, 200, focus);
        draw::rounded(ui, field, 6.0, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        y = field.bottom();
        let can = f.can.clone().unwrap_or(Value::Null);
        let possible = can["possible"] == true;
        let reason = can["reason"].as_str().and_then(|r| i.cannot.iter().find(|(c, _)| *c == r).map(|(_, w)| *w));
        let offered = f.folder.is_none() && can.is_object() && (possible || reason.is_some());
        let on = f.folder.is_none() && f.isolate && possible;
        if offered {
            y += 20.0;
            switch_row(&t, ui, id.with("isolate"), x, y, i.isolate, &mut f.isolate, possible);
            y += 17.1;
            if let Some(reason) = reason.filter(|_| !possible) {
                y += 6.0 + dialog::lines(ui, x, y + 6.0, w, 15.15, reason, sans(11.0, 400.0), t.fg_muted);
            }
        }
        if on {
            y += 12.0;
            if let Some(root) = can["repoRoot"].as_str() {
                y += dialog::lines(ui, x, y, w, 15.15, &(i.repository)(root), sans(11.0, 400.0), t.fg_muted) + 9.75;
            }
            // The kind: the worktree, chosen; the independent copy, drawn and not offered.
            let mut rx = x;
            for (k, label) in [i.worktree, i.copy].into_iter().enumerate() {
                let rw = draw::width(ui, label, sans(11.0, 400.0)) + 19.5 + 2.0;
                let r = Rect::from_min_size(Pos2::new(rx, y), Vec2::new(rw, 22.0));
                let (fill, edge, ink) = if k == 0 { (t.accent.gamma_multiply(0.12), t.accent, t.fg) } else { (Color32::TRANSPARENT, t.border, t.fg_muted.gamma_multiply(0.45)) };
                draw::rounded(ui, r, 11.0, fill, Stroke::new(1.0, edge));
                draw::text(ui, r.center().x, r.center().y - 7.7, 15.4, label, sans(11.0, 400.0), ink, Align2::CENTER_TOP, None);
                rx += rw + 4.875;
            }
            y += 22.0 + 12.0;
            draw::text(ui, x, y, 15.7, i.branch, sans(11.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
            y += 15.7 + 6.0;
            let field = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 24.0));
            let hint = if f.existing { String::new() } else { branch_of(&f.name) };
            let r = dialog::input(ui, id.with("branch"), field.shrink(1.0), 7.0, &mut f.branch, sans(13.0, 400.0), 18.2, t.fg, &hint, t.fg_muted, 200, false);
            draw::rounded(ui, field, 6.0, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
            if r.changed() {
                f.refused = None;
            }
            y += 24.0 + 9.75;
            let hit = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 17.1));
            if dialog::checkbox(&t, ui, id.with("existing"), Pos2::new(x, y + 2.5), hit, &mut f.existing, true) {
                f.refused = None;
            }
            draw::text(ui, x + 13.0 + 6.5, y, 17.1, i.existing, sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, None);
            y += 17.1;
        }
        y += 20.0;
        let fw = draw::width(ui, l.folder, sans(11.0, 400.0));
        let folder_button = Rect::from_min_size(Pos2::new(x, y), Vec2::new(fw, 15.7));
        draw::text(ui, x, y, 15.7, l.folder, sans(11.0, 400.0), t.accent_text(), Align2::LEFT_TOP, None);
        if ui.interact(folder_button, id.with("folder"), Sense::click()).clicked() {
            let start = f.folder.clone().map_or(Value::Null, Value::from);
            app.store.post("dialog.pickFolder", vec![start]);
        }
        if let Some(Ok(picked)) = app.store.answer("dialog.pickFolder") && let Some(p) = picked.as_str().filter(|p| !p.is_empty()) {
            f.folder = Some(p.to_owned());
            f.refused = None;
        }
        y += 15.7;
        if let Some(folder) = f.folder.clone() {
            y += 4.875;
            let h = dialog::lines(ui, x, y, w - 4.875 - 13.75, 15.15, &folder, mono(11.0), t.fg);
            let x_rect = Rect::from_min_size(Pos2::new(x + w - 13.75, y + (h - 13.75) / 2.0), Vec2::splat(13.75));
            app.glyphs.paint(ui, "x", x_rect.center() - Vec2::splat(9.75 / 2.0), 9.75, 2.0, t.fg_muted);
            if ui.interact(x_rect, id.with("drop"), Sense::click()).on_hover_text(i.drop_folder).clicked() {
                f.folder = None;
            }
            y += h;
        }
        y += 20.0;
        switch_row(&t, ui, id.with("clone"), x, y, l.clone, &mut f.clone, true);
        y += 17.1;
        if let Some(refused) = &f.refused {
            y += 12.0 + dialog::lines(ui, x, y + 12.0, w, 15.15, refused, sans(11.0, 400.0), t.warning);
        }
        y += 20.1;
        let ready = !f.name.trim().is_empty() && !f.busy && (!on || !f.existing || !f.branch.trim().is_empty());
        let cw = draw::width(ui, l.cancel, sans(13.0, 400.0)) + 24.0;
        let gw = draw::width(ui, l.create, sans(13.0, 400.0)) + 24.0;
        let cancel = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cw, 24.0));
        let create = Rect::from_min_size(Pos2::new(x + w - gw, y), Vec2::new(gw, 24.0));
        close |= dialog::button(ui, id.with("cancel"), cancel, 6.0, t.fg.gamma_multiply(0.07), None, l.cancel, sans(13.0, 400.0), t.fg, true).clicked();
        // Disabled: the paper at 4% of the ink, the label at 36%, the whole at half.
        let (fill, ink) = if ready { (t.accent, Color32::WHITE) } else { (t.fg.gamma_multiply(0.04), t.fg.gamma_multiply(0.36)) };
        submit |= dialog::button(ui, id.with("create"), create, 6.0, fill, None, l.create, sans(13.0, 400.0), ink, ready).clicked();
        submit &= ready;
        if submit {
            f.busy = true;
            f.refused = None;
        }
        y + 24.0 + 20.0 - rect.top()
    });
    if submit {
        let f = &app.shell.floors.form;
        let possible = f.can.as_ref().is_some_and(|c| c["possible"] == true);
        let on = f.folder.is_none() && f.isolate && possible;
        let mut input = json!({ "name": f.name.trim(), "cloneGround": f.clone });
        if let Some(folder) = &f.folder {
            input["folderPath"] = json!(folder);
        }
        if on {
            input["isolate"] = json!(true);
            if !f.branch.trim().is_empty() {
                input["branch"] = json!(f.branch.trim());
            }
            if f.existing {
                input["existingBranch"] = json!(true);
            }
        }
        match app.store.ask("floor.create", &asked.workspace_id, vec![input]) {
            Ok(_) => return true,
            Err(e) => {
                let f = &mut app.shell.floors.form;
                f.refused = Some(why(&e, i.create_refusals, i.create_failed));
                f.busy = false;
            }
        }
    }
    closed || close
}

/// `.ork-floor-clone`: the words, 8, then a switch of 36 x 16 (its knob of 18 stands out of it, as drawn by the browser).
fn switch_row(t: &crate::theme::Theme, ui: &egui::Ui, id: Id, x: f32, y: f32, label: &str, on: &mut bool, enabled: bool) {
    let w = draw::text(ui, x, y, 17.1, label, sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, None);
    let rect = Rect::from_min_size(Pos2::new(x + w + 8.0, y + (17.1 - 16.0) / 2.0), Vec2::new(36.0, 16.0));
    dialog::switch(t, ui, id, rect, on, enabled);
}

/// "Renomear andar": the field with its name selected, Salvar once it changed.
fn rename(app: &mut App, ui: &mut egui::Ui, asked: &Ask, l: &Labels) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-floor-rename");
    let mut out = false;
    let mut submit = false;
    let closed = dialog::modal(ui, id, 420.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let ready = { let n = app.shell.floors.form.name.trim(); !n.is_empty() && n != asked.name && !app.shell.floors.form.busy };
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(l.cancel), title: l.rename, save: Some(l.save), save_on: ready, danger: false, small_cancel: false, lit: (false, false) });
        out |= cancel;
        let f = &mut app.shell.floors.form;
        let field = Rect::from_min_size(Pos2::new(rect.left() + 13.0, rect.top() + 44.0 + 16.25), Vec2::new(rect.width() - 26.0, 32.5));
        let focus = std::mem::take(&mut f.fresh);
        let fid = id.with("name");
        let r = dialog::input(ui, fid, field.shrink(1.0), 8.125, &mut f.name, sans(11.375, 400.0), 16.25, t.fg, "", t.fg_muted, 200, focus);
        draw::rounded(ui, field, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
        if focus {
            dialog::select_all(ui, fid, &f.name.clone());
        }
        submit = ready && (save || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))));
        44.0 + 16.25 + 32.5 + 26.0
    });
    if submit {
        app.shell.floors.form.busy = true;
        let name = app.shell.floors.form.name.trim().to_owned();
        if app.store.change("floor.rename", &asked.workspace_id, vec![json!(asked.floor_id), json!(name)]).is_ok() {
            return true;
        }
        app.shell.floors.form.busy = false;
    }
    closed || out
}

/// "Apagar <name>" of a floor that is not isolated: what it holds, and that it cannot be undone.
fn delete(app: &mut App, ui: &egui::Ui, asked: &Ask, floor: &Value, l: &Labels, i: &Isolated) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-floor-delete");
    let title = (l.remove)(&asked.name);
    let mut out = false;
    let mut go = false;
    let busy = app.shell.floors.form.busy;
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(l.cancel), title: &title, save: Some(l.remove_do), save_on: !busy, danger: true, small_cancel: false, lit: (true, false) });
        out |= cancel;
        go |= save;
        let (x, w) = (rect.left() + 13.0, rect.width() - 26.0);
        let mut y = rect.top() + 44.0 + 19.5;
        let first = if asked.cards > 0 { (l.holds)(&asked.name, asked.cards) } else { (l.empty)(&asked.name) };
        y += dialog::lines(ui, x, y, w, 24.4, &first, sans(15.0, 400.0), t.fg_muted);
        if floor["folderPath"].is_string() {
            y += 6.5 + dialog::lines(ui, x, y + 6.5, w, 21.1, i.stays, sans(13.0, 400.0), t.fg_muted);
        }
        y += 12.9 + dialog::lines(ui, x, y + 12.9, w, 21.1, l.forever, sans(13.0, 400.0), t.fg_muted);
        y + 19.6 - rect.top()
    });
    if go {
        app.shell.floors.form.busy = true;
        if app.store.change("floor.delete", &asked.workspace_id, vec![json!(asked.floor_id)]).is_ok() {
            return true;
        }
        app.shell.floors.form.busy = false;
    }
    closed || out
}

/// The four states of a floor as the original draws them: a ring half filled, a ring with a mark, a ring three quarters
/// filled, a filled disc with a tick. 14 px.
fn state_glyph(ui: &egui::Ui, at: Pos2, state: &str) {
    let color = match state {
        "working" => Color32::from_rgb(0xf8, 0xce, 0x00),
        "blocked" => Color32::from_rgb(0xf1, 0x9c, 0x05),
        "review" => Color32::from_rgb(0x62, 0xc4, 0x57),
        _ => crate::theme::LIGHT.accent,
    };
    let c = at + Vec2::splat(7.0);
    let p = ui.painter();
    if state == "done" {
        p.circle_filled(c, 7.0, color);
        p.add(egui::Shape::line([(4.0, 7.3), (6.1, 9.4), (10.0, 5.2)].map(|(x, y)| at + Vec2::new(x, y)).to_vec(), Stroke::new(1.6, Color32::WHITE)));
        return;
    }
    p.circle_stroke(c, 6.0, Stroke::new(1.9, color));
    let wedge = |from: f32, to: f32| {
        let mut pts = vec![c];
        for k in 0..=24 {
            let a = (from + (to - from) * k as f32 / 24.0).to_radians();
            pts.push(c + Vec2::new(a.sin(), -a.cos()) * 4.2);
        }
        egui::Shape::convex_polygon(pts, color, Stroke::NONE)
    };
    match state {
        "working" => { p.add(wedge(0.0, 180.0)); }
        "review" => { p.add(wedge(0.0, 270.0)); }
        _ => {
            p.line_segment([at + Vec2::new(7.0, 3.9), at + Vec2::new(7.0, 7.5)], Stroke::new(1.6, color));
            p.circle_filled(at + Vec2::new(7.0, 9.95), 0.8, color);
        }
    }
}

const STATES: [&str; 4] = ["working", "blocked", "review", "done"];

/// "Status do Andar": the name, the four states, the line of text, Limpar Status when it had one. Salvar waits for a state.
fn status(app: &mut App, ui: &mut egui::Ui, asked: &Ask, l: &Labels) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-floor-status");
    let had = !asked.status.is_null();
    let mut out = false;
    let mut send: Option<Value> = None;
    let closed = dialog::modal(ui, id, 380.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let ready = app.shell.floors.form.state.is_some() && !app.shell.floors.form.busy;
        let (cancel, save) = dialog::head(app, ui, id, rect, &Head { cancel: Some(l.cancel), title: l.status, save: Some(l.save), save_on: ready, danger: false, small_cancel: false, lit: (false, false) });
        out |= cancel;
        let (x, w) = (rect.left() + 16.25, rect.width() - 32.5);
        let mut y = rect.top() + 44.0 + 16.3;
        draw::text(ui, x, y, 12.0, &asked.name, sans(12.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 12.0 + 13.0;
        for (k, key) in STATES.iter().enumerate() {
            let row = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 30.0));
            let chosen = app.shell.floors.form.state.as_deref() == Some(key);
            if chosen {
                draw::fill(ui, row, 7.0, t.accent.gamma_multiply(0.12));
            }
            state_glyph(ui, Pos2::new(row.left() + 8.125, row.center().y - 7.0), key);
            draw::text(ui, row.left() + 8.125 + 14.0 + 8.125, row.center().y - 9.2857, 18.5714, (l.states)(key), sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
            if chosen {
                app.glyphs.paint(ui, "check", Pos2::new(row.right() - 8.125 - 11.0, row.center().y - 5.5), 11.0, 3.0, t.accent);
            }
            if ui.interact(row, id.with(("state", k)), Sense::click()).clicked() {
                app.shell.floors.form.state = Some((*key).to_owned());
            }
            y += 30.0 + if k < 3 { 1.625 } else { 0.0 };
        }
        y += 13.0;
        let f = &mut app.shell.floors.form;
        let field = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 32.5));
        let r = dialog::input(ui, id.with("text"), field.shrink(1.0), 8.125, &mut f.text, sans(11.375, 400.0), 16.25, t.fg, l.status_text, t.fg_muted, 500, false);
        draw::rounded(ui, field, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, dialog::edge(&t, dialog::focused(ui, &r))));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if (save || enter) && ready {
            send = Some(json!({ "state": f.state, "text": f.text.trim() }));
        }
        y += 32.5;
        if had {
            y += 13.0;
            let cw = draw::width(ui, l.status_clear, sans(11.375, 500.0)) + 16.25 + 2.0;
            let clear = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cw, 26.0));
            if dialog::button(ui, id.with("clear"), clear, 8.125, Color32::TRANSPARENT, None, l.status_clear, sans(11.375, 500.0), Color32::from_rgb(0xff, 0x3b, 0x30), !f.busy).clicked() {
                send = Some(Value::Null);
            }
            y += 26.0;
        }
        y + 19.4 - rect.top()
    });
    if let Some(value) = send {
        app.shell.floors.form.busy = true;
        if app.store.change("floor.setStatus", &asked.workspace_id, vec![json!(asked.floor_id), value]).is_ok() {
            return true;
        }
        app.shell.floors.form.busy = false;
    }
    closed || out
}

/// The body of a sheet (.ork-floor-sheet-body): blocks 9.75 apart, 12 px on 17.1, from `y`.
struct Body {
    t: crate::theme::Theme,
    x: f32,
    w: f32,
    y: f32,
    first: bool,
}

impl Body {
    fn gap(&mut self) {
        if !self.first {
            self.y += 9.75;
        }
        self.first = false;
    }
    fn para(&mut self, ui: &egui::Ui, text: &str, color: Color32) {
        self.gap();
        self.y += dialog::lines(ui, self.x, self.y, self.w, 17.1, text, sans(12.0, 400.0), color);
    }
    /// A check box with its words (and a smaller line under them); answers true when pressed.
    fn check(&mut self, ui: &egui::Ui, id: Id, label: &str, small: Option<&str>, on: &mut bool, enabled: bool) -> bool {
        self.gap();
        let (x, w) = (self.x + 13.0 + 6.5, self.w - 13.0 - 6.5);
        let mut h = dialog::lines(ui, x, self.y, w, 17.1, label, sans(12.0, 400.0), self.t.fg);
        if let Some(small) = small {
            h += dialog::lines(ui, x, self.y + h, w, 15.15, small, sans(11.0, 400.0), self.t.fg_muted);
        }
        let hit = Rect::from_min_size(Pos2::new(self.x, self.y), Vec2::new(self.w, h));
        let pressed = dialog::checkbox(&self.t, ui, id, Pos2::new(self.x, self.y + 2.5), hit, on, enabled);
        self.y += h;
        pressed
    }
    /// `.ork-floor-risk`: a box tinted by the warning colour around its own blocks.
    fn risk(&mut self, ui: &egui::Ui, inner: impl FnOnce(&mut Body)) {
        self.gap();
        let top = self.y;
        let mut b = Body { t: self.t, x: self.x + 10.75, w: self.w - 21.5, y: top + 10.75, first: true };
        // The tint goes under what is drawn inside: its paper is painted after, as a frame only, plus a faint fill.
        inner(&mut b);
        let r = Rect::from_min_max(Pos2::new(self.x, top), Pos2::new(self.x + self.w, b.y + 10.75));
        draw::rounded(ui, r, 8.125, self.t.warning.gamma_multiply(0.08), Stroke::new(1.0, self.t.warning.gamma_multiply(0.45)));
        self.y = r.bottom();
    }
}

fn sheet_head(app: &mut App, ui: &egui::Ui, id: Id, rect: Rect, cancel: Option<&str>, title: &str, save: &str, on: bool, danger: bool, lit: (bool, bool)) -> (bool, bool) {
    // A sheet with no Cancel keeps its place: a span of 62.7.
    dialog::head(app, ui, id, rect, &Head { cancel, title, save: Some(save), save_on: on, danger, small_cancel: false, lit })
}

/// "Apagar <name>" of an isolated floor: its folder is read first, and what it holds in no commit decides whether Apagar may be pressed.
fn delete_isolated(app: &mut App, ui: &egui::Ui, asked: &Ask, l: &Labels, i: &Isolated) -> bool {
    let t = app.theme;
    if app.shell.floors.form.seen.is_none() {
        let seen = app.store.call("floor.inspect", vec![json!(asked.workspace_id), json!(asked.floor_id), Value::Null]);
        app.shell.floors.form.seen = Some(seen.unwrap_or_else(|_| json!({ "isolated": true, "changed": 0, "untracked": 0, "branchIsOurs": false })));
    }
    let id = Id::unique("ork-floor-delete-isolated");
    let title = (l.remove)(&asked.name);
    let mut out = false;
    let mut press: Option<bool> = None;
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let f = &app.shell.floors.form;
        let seen = f.seen.clone().unwrap_or_default();
        let n = |k: &str| seen[k].as_u64().unwrap_or(0) as usize;
        let at_risk = if f.keep { 0 } else { n("changed") + n("untracked") + n("ignored") };
        let fixed = at_risk > 0 && (n("folders") > 0 || seen["stamp"].is_null());
        let ready = !f.busy && (at_risk == 0 || (f.lose && !fixed));
        let branch = seen["branchName"].as_str().or(asked.isolation["branchName"].as_str()).unwrap_or_default().to_owned();
        let said = f.said.clone();
        let (cancel_label, save_label, on, danger) = match said.as_ref().map(|s| s.0) {
            Some("branchKept") => (None, i.close, true, false),
            Some("forget") => (Some(i.forget_keep), i.forget_go, !f.busy, true),
            _ => (Some(l.cancel), l.remove_do, ready, true),
        };
        let (cancel, save) = sheet_head(app, ui, id, rect, cancel_label, &title, save_label, on, danger, (cancel_label.is_some(), cancel_label.is_none()));
        out |= cancel;
        let mut b = Body { t, x: rect.left() + 16.25, w: rect.width() - 32.5, y: rect.top() + 44.0 + 16.25, first: true };
        match said.as_ref().map(|s| s.0) {
            Some("branchKept") => {
                out |= save;
                b.para(ui, &(i.branch_kept)(&branch), t.fg_muted);
                b.para(ui, i.branch_anyway, t.accent.gamma_multiply(0.45));
            }
            Some("forget") => {
                if save {
                    press = Some(true);
                }
                b.para(ui, i.forget, t.fg_muted);
            }
            _ => {
                if save {
                    press = Some(false);
                }
                b.para(ui, &(i.removes)(&asked.name, asked.cards), t.fg_muted);
                let f = &mut app.shell.floors.form;
                b.para(ui, if f.keep { i.folder_kept } else { i.folder_goes }, t.fg_muted);
                b.check(ui, id.with("keep"), i.keep_folder, None, &mut f.keep, true);
                if at_risk > 0 {
                    let (changed, untracked, ignored, folders) = (n("changed"), n("untracked"), n("ignored"), n("folders"));
                    let lose = &mut f.lose;
                    b.risk(ui, |r| {
                        r.para(ui, &(i.at_risk)(changed, untracked, ignored), t.fg);
                        if fixed { r.para(ui, &(i.cannot_discard)(folders, i.keep_folder), t.fg) } else { r.check(ui, id.with("lose"), i.lose, None, lose, true); }
                    });
                }
                if seen["branchIsOurs"] == true && !f.keep {
                    b.check(ui, id.with("branch"), i.branch_too, Some(&(i.branch_too_about)(&branch)), &mut f.branch_too, true);
                }
                b.para(ui, l.forever, t.fg_muted);
                if let Some((_, text, _)) = said.as_ref().filter(|s| s.0 == "refused") {
                    b.para(ui, text, t.warning);
                }
            }
        }
        b.y + 19.5 - rect.top()
    });
    if let Some(forget) = press {
        let f = &mut app.shell.floors.form;
        f.busy = true;
        f.said = None;
        let args = if forget { json!({ "forgetCheckout": true }) } else {
            json!({ "keepFolder": f.keep, "discardChanges": f.lose && !f.keep, "confirmed": f.seen.as_ref().map_or(Value::Null, |s| s["stamp"].clone()), "removeBranch": if f.branch_too && !f.keep { "ifMerged" } else { "no" } })
        };
        match app.store.ask("floor.deleteIsolated", &asked.workspace_id, vec![json!(asked.floor_id), args]) {
            Ok(answer) if answer["removal"]["branch"] == "kept-not-merged" => {
                let f = &mut app.shell.floors.form;
                f.said = Some(("branchKept", String::new(), vec![]));
                f.busy = false;
            }
            Ok(_) => return true,
            Err(e) => {
                let f = &mut app.shell.floors.form;
                if e.contains("no-record") || e.contains("checkout-missing") {
                    f.said = Some(("forget", String::new(), vec![]));
                } else {
                    if e.contains("floor-has-changes") || e.contains("floor-has-folders") {
                        f.lose = false;
                        f.seen = None;
                    }
                    f.said = Some(("refused", why(&e, i.delete_refusals, i.delete_failed), vec![]));
                }
                f.busy = false;
            }
        }
    }
    closed || out
}

/// "Pousar": the branch of the floor merged into a branch of the ground. Read first for the branches it can land in,
/// then again for what would land in the one chosen.
fn land(app: &mut App, ui: &egui::Ui, asked: &Ask, l: &Labels, i: &Isolated) -> bool {
    let t = app.theme;
    if app.shell.floors.form.seen.is_none() {
        let target = app.shell.floors.form.target.clone().map_or(Value::Null, Value::from);
        let seen = app.store.call("floor.inspect", vec![json!(asked.workspace_id), json!(asked.floor_id), target.clone()]).unwrap_or_else(|_| json!({ "isolated": false, "targets": [] }));
        let f = &mut app.shell.floors.form;
        if target.is_null() && let Some(targets) = seen["targets"].as_array().filter(|t| !t.is_empty()) {
            let ground = &seen["groundBranch"];
            f.target = (if targets.contains(ground) { ground } else { &targets[0] }).as_str().map(str::to_owned);
            if f.target.is_some() {
                // Read again for the branch chosen.
                f.seen = None;
                return false;
            }
        }
        f.seen = Some(seen);
    }
    let id = Id::unique("ork-floor-land");
    let mut out = false;
    let mut go = false;
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let f = &app.shell.floors.form;
        let seen = f.seen.clone().unwrap_or_default();
        let n = |k: &str| seen[k].as_u64().unwrap_or(0) as usize;
        let read = f.target.is_some() && seen["commits"].is_number();
        let dirty = n("changed") + n("untracked") > 0;
        let nothing = read && seen["commits"] == 0;
        let done = f.said.as_ref().is_some_and(|s| s.0 == "landed");
        let ignored = if f.keep { 0 } else { n("ignored") };
        let fixed = ignored > 0 && (n("folders") > 0 || seen["stamp"].is_null());
        let held = ignored > 0 && (fixed || !f.lose);
        let on = !f.busy && read && !dirty && !nothing && !done && !held;
        let branch = seen["branchName"].as_str().or(asked.isolation["branchName"].as_str()).unwrap_or_default().to_owned();
        let target = f.target.clone();
        let said = f.said.clone();
        let (cancel, save) = sheet_head(app, ui, id, rect, Some(if done { i.close } else { l.cancel }), i.land, i.go, on, false, (true, false));
        out |= cancel;
        go |= save && on;
        let mut b = Body { t, x: rect.left() + 16.25, w: rect.width() - 32.5, y: rect.top() + 44.0 + 16.25, first: true };
        b.para(ui, i.land_about, t.fg_muted);
        // The branch to land in: the ground's first, then the others.
        b.gap();
        draw::text(ui, b.x, b.y + 4.45, 17.1, i.target, sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, None);
        let mut targets: Vec<String> = seen["targets"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        targets.sort_by_key(|name| seen["groundBranch"] != name.as_str());
        let options: Vec<(String, bool)> = if targets.is_empty() { vec![("—".into(), true)] } else { targets.iter().map(|n| (n.clone(), true)).collect() };
        let chosen = targets.iter().position(|n| Some(n) == target.as_ref()).unwrap_or(0);
        let select = Rect::from_min_size(Pos2::new(b.x + b.w - 180.0, b.y), Vec2::new(180.0, 26.0));
        if let Some(k) = crate::shell::select(app, ui, id.with("target"), select, 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &options, chosen, !done)
            && let Some(name) = targets.get(k) {
            let f = &mut app.shell.floors.form;
            f.said = None;
            f.target = Some(name.clone());
            f.seen = None;
        }
        b.y += 26.0;
        if let Some(target) = &target {
            b.para(ui, &(i.land_into)(target), t.fg_muted);
        }
        // .ork-floor-changes: a bordered list under its heading with the count of commits.
        b.gap();
        let top = b.y;
        draw::text(ui, b.x + 9.75, top + 6.5, 15.15, i.changes, sans(11.0, 600.0), t.fg, Align2::LEFT_TOP, None);
        if read {
            draw::text(ui, b.x + b.w - 9.75, top + 6.5, 15.15, &(i.commits)(n("commits")), sans(11.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
        }
        let rule = top + 6.5 + 15.15 + 6.5;
        ui.painter().hline(b.x..=b.x + b.w, rule + 0.5, Stroke::new(1.0, t.border));
        let mut y = rule + 1.0;
        if target.is_none() || !read {
            let text = if target.is_none() { i.pick_target } else { i.land_reading };
            y += 9.75 + dialog::lines(ui, b.x + 9.75, y + 9.75, b.w - 19.5, 17.1, text, sans(12.0, 400.0), t.fg_muted) + 9.75;
        } else {
            y += 4.875;
            for file in seen["files"].as_array().into_iter().flatten() {
                let (add, del) = (format!("+{}", file["additions"]), format!("−{}", file["deletions"]));
                let dw = draw::width(ui, &del, mono(11.0));
                let aw = draw::width(ui, &add, mono(11.0));
                draw::text(ui, b.x + b.w - 9.75, y + 1.625, 15.15, &del, mono(11.0), Color32::from_rgb(0xff, 0x3b, 0x30), Align2::RIGHT_TOP, None);
                draw::text(ui, b.x + b.w - 9.75 - dw - 6.5, y + 1.625, 15.15, &add, mono(11.0), Color32::from_rgb(0x34, 0xc7, 0x59), Align2::RIGHT_TOP, None);
                draw::text(ui, b.x + 9.75, y + 1.625, 15.15, file["name"].as_str().unwrap_or_default(), mono(11.0), t.fg, Align2::LEFT_TOP, Some(b.w - 19.5 - dw - aw - 13.0));
                y += 15.15 + 3.25;
            }
            y += 4.875;
        }
        draw::rounded(ui, Rect::from_min_max(Pos2::new(b.x, top), Pos2::new(b.x + b.w, y + 1.0)), 8.125, Color32::TRANSPARENT, Stroke::new(1.0, t.border));
        b.y = y + 1.0;
        let f = &mut app.shell.floors.form;
        if seen["branchIsOurs"] == true {
            b.check(ui, id.with("branch"), &(i.remove_after)(&branch), None, &mut f.branch_too, !done);
        }
        // .ork-floor-keep: the words with their line under them, the switch at the right.
        b.gap();
        draw::text(ui, b.x, b.y, 17.1, i.keep_floor, sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, None);
        let line = if f.keep { i.keep_floor_on } else { i.keep_floor_off };
        let h = 17.1 + dialog::lines(ui, b.x, b.y + 17.1, b.w - 46.0, 15.15, line, sans(11.0, 400.0), t.fg_muted);
        dialog::switch(&t, ui, id.with("keep"), Rect::from_min_size(Pos2::new(b.x + b.w - 36.0, b.y + (h - 16.0) / 2.0), Vec2::new(36.0, 16.0)), &mut f.keep, !done);
        b.y += h;
        if ignored > 0 && !done {
            let folders = n("folders");
            let lose = &mut f.lose;
            b.risk(ui, |r| {
                r.para(ui, &(i.land_risk)(ignored), t.fg);
                if fixed { r.para(ui, &(i.cannot_land)(folders, i.keep_floor), t.fg) } else { r.check(ui, id.with("lose"), i.land_lose, None, lose, true); }
            });
        }
        let target = target.unwrap_or_default();
        if dirty && said.is_none() {
            b.para(ui, i.dirty, t.warning);
        }
        if nothing && !dirty && said.is_none() {
            b.para(ui, &(i.nothing)(&target), t.fg_muted);
        }
        match &said {
            Some(("conflicts", _, files)) => {
                b.para(ui, i.conflicts, t.warning);
                for name in files {
                    b.y += 4.875;
                    draw::text(ui, b.x + 16.25, b.y, 15.15, name, mono(11.0), t.fg, Align2::LEFT_TOP, None);
                    b.y += 15.15 - 4.875;
                }
            }
            Some(("text", text, _)) => b.para(ui, text, t.warning),
            Some(("landed", text, _)) => b.para(ui, text, t.fg),
            _ => {}
        }
        b.y + 19.5 - rect.top()
    });
    if go {
        let f = &mut app.shell.floors.form;
        f.busy = true;
        f.said = None;
        let target = f.target.clone().unwrap_or_default();
        let seen = f.seen.clone().unwrap_or_default();
        let ignored = if f.keep { 0 } else { seen["ignored"].as_u64().unwrap_or(0) };
        let mut args = json!({ "target": target, "keepFloor": f.keep, "removeBranch": f.branch_too });
        if ignored > 0 && f.lose {
            args["discardIgnored"] = json!(true);
            args["confirmed"] = seen["stamp"].clone();
        }
        let keep = f.keep;
        let answer = app.store.ask("floor.land", &asked.workspace_id, vec![json!(asked.floor_id), args]);
        let f = &mut app.shell.floors.form;
        f.said = Some(match answer {
            Ok(a) => match a["landing"]["status"].as_str() {
                Some("conflicts") => ("conflicts", String::new(), a["landing"]["files"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()),
                Some("nothingToLand") => ("text", (i.nothing)(&target), vec![]),
                _ => ("landed", if !keep && !a["removal"]["because"].is_null() { (i.landed_kept)(&asked.name, &target) } else { (i.landed)(&asked.name, &target) }, vec![]),
            },
            Err(e) if e.contains("floor-has-changes") || e.contains("floor-has-folders") => {
                f.lose = false;
                f.seen = None;
                ("text", i.land_changed.to_owned(), vec![])
            }
            Err(e) => ("text", why(&e, i.land_refusals, i.land_failed), vec![]),
        });
        f.busy = false;
    }
    closed || out
}

/// "Informações do Andar": the kind of floor, its files, branch and folder, from what the workspace keeps of it.
fn info(app: &mut App, ui: &egui::Ui, asked: &Ask, floor: &Value, l: &Labels, i: &Isolated) -> bool {
    let t = app.theme;
    let id = Id::unique("ork-floor-info");
    let isolation = if asked.isolation.is_null() { floor["isolation"].clone() } else { asked.isolation.clone() };
    let seeding = isolation["seeding"].as_str().unwrap_or_default();
    let rows: Vec<(&str, String, Option<&str>)> = if !isolation.is_null() {
        vec![(i.kind_label, i.worktree.into(), None), (i.files, (i.seeded)(seeding).unwrap_or("—").into(), (i.seeded_about)(seeding)),
            (i.branch, isolation["branchName"].as_str().unwrap_or_default().into(), None), (i.folder_label, isolation["clonePath"].as_str().unwrap_or_default().into(), None)]
    } else if let Some(own) = floor["folderPath"].as_str() {
        vec![(i.kind_label, i.own_folder.into(), None), (i.folder_label, own.into(), None)]
    } else {
        vec![(i.kind_label, i.same_folder.into(), Some(i.same_folder_about))]
    };
    let mut out = false;
    let closed = dialog::modal(ui, id, 480.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        let (_, save) = sheet_head(app, ui, id, rect, None, i.info, i.close, true, false, (false, true));
        out |= save;
        let mut b = Body { t, x: rect.left() + 16.25, w: rect.width() - 32.5, y: rect.top() + 44.0 + 16.25, first: true };
        for (label, value, about) in std::iter::once((l.floor_name, asked.name.clone(), None)).chain(rows) {
            b.gap();
            draw::text(ui, b.x, b.y, 17.1, label, sans(12.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
            let (x, w) = (b.x + 72.0 + 9.75, b.w - 72.0 - 9.75);
            let mut h = dialog::lines(ui, x, b.y, w, 17.1, &value, sans(12.0, 400.0), t.fg);
            if let Some(about) = about {
                h += dialog::lines(ui, x, b.y + h, w, 15.15, about, sans(11.0, 400.0), t.fg_muted);
            }
            b.y += h;
        }
        b.y + 19.5 - rect.top()
    });
    closed || out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_floor_branch_is_named_after_the_floor() {
        assert_eq!(branch_of("Andar Novo 2"), "floor/andar-novo-2");
        assert_eq!(branch_of("  --Ação!! "), "floor/a-o");
        assert_eq!(branch_of("!!!"), "floor");
    }

    #[test]
    fn a_refusal_is_said_by_the_first_code_named() {
        let table = [("branch-exists", "exists"), ("invalid-branch", "invalid")];
        assert_eq!(why("Orkestri desktop: invalid-branch (x)", &table, "failed"), "invalid");
        assert_eq!(why("not-wired", &table, "failed"), "failed");
    }
}
