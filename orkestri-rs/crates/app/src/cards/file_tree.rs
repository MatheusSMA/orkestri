// ui/src/cards/FileEditorCard.jsx and the file tree rules of ui/styles/cards.css, laid out as the reference draws it
// (run vela-cards, scene 603): the strip is the head of the tree (back and forward, the name of the folder, how it is
// shown, what Git says) and, once a file is open, its tab and the controls of the editor; under them the tree with a
// search field at its foot, and to the right the text of the open file. A file is saved when asked (the save control
// of the strip, or Ctrl+S); an entry is removed with the Delete key, after a confirmation unless the preference says not.
// Entry points: `paint`, `toolbar` (Mostrar na Pasta, Alterar Diretório Raiz, Excluir), `create`, `HEADER` (35).
// `root_form` is TreeRootForm: the box of a new tree and of Alterar Diretório Raiz.
// ponytail: the display options open at the left edge of their control (crate::menu places a menu by its top left).
use super::tools::{self, Bar, pick};
use super::{Ask, Card};
use crate::{App, dialog, draw, editor};
use crate::draw::sans;
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Value, json};

pub const HEADER: f32 = 35.0;
const EDITOR_WIDTH: f64 = 601.0;
const TREE_WIDTH: f64 = 300.0;

type Entries = Vec<(String, String, String)>; // name, path, kind

fn editor_shown(f: &Value) -> bool {
    f["editorVisible"] == true || (f["editorVisible"] != false && f["editorPath"].as_str().is_some_and(|p| !p.is_empty()))
}

fn shown_file(f: &Value) -> Option<String> {
    editor_shown(f).then(|| f["editorPath"].as_str().map(str::to_owned)).flatten()
}

fn base_name(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

fn is_markdown(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".md") || p.ends_with(".markdown")
}

/// fileEditorCard.create: the fields of a stored file card, as the current data has them.
pub fn create(app: &App, fields: &Value) -> ((f64, f64), Value) {
    let p = &app.store.state.preferences;
    let workspace = app.store.state.workspaces.iter().find(|w| Some(w["id"].as_str().unwrap_or_default()) == app.active_id());
    let root = fields["rootPath"].as_str().filter(|r| !r.is_empty()).map(Value::from).or_else(|| workspace.map(|w| w["workingDirectory"].clone())).unwrap_or(Value::Null);
    let size = &p["defaultFileEditorSize"];
    ((size["width"].as_f64().unwrap_or(1000.0), size["height"].as_f64().unwrap_or(650.0)), json!({
        "id": fields["id"], "rootPath": root, "currentPath": root, "viewMode": "list", "showHiddenFiles": true, "expandedPaths": [],
        "sortOrder": "name", "sortReversed": false, "editorPath": null, "editorOpenPaths": [], "editorPreviewPath": null, "editorVisible": false,
        "treeColumnWidth": 240, "editorWrapsText": false, "sshConfig": null, "dockerConfig": null, "sandboxConfig": null, "wslConfig": null,
        "remoteConnection": null, "inheritsWorkspaceEnvironment": false }))
}

fn patch(app: &mut App, workspace: &str, node: &str, fields: Value) {
    let _ = app.store.change("node.patch", workspace, vec![node.into(), json!({ "content": { "kind": "fileTree", "patch": fields } })]);
}

/// showEditor: the editor beside the tree (with `more` in the same change); a card that only shows its tree grows by it.
fn show_editor(app: &mut App, workspace: &str, node: &Value, more: Value) {
    let f = &node["content"]["fileTree"];
    let frame = &node["frame"];
    let width = frame["width"].as_f64().unwrap_or(0.0);
    let alone = !editor_shown(f);
    let wide = width >= TREE_WIDTH + EDITOR_WIDTH;
    let mut fields = more;
    fields["editorVisible"] = true.into();
    if alone {
        fields["treeColumnWidth"] = (if wide { TREE_WIDTH } else { width }).into();
    }
    let id = node["id"].as_str().unwrap_or_default();
    patch(app, workspace, id, fields);
    if alone && !wide {
        let _ = app.store.change("node.setFrame", workspace, vec![id.into(), json!({ "x": frame["x"], "y": frame["y"], "width": width + EDITOR_WIDTH, "height": frame["height"] })]);
    }
}

fn listing(app: &mut App, ui: &Ui, workspace: &str, node: &str, dir: &str) -> Option<Entries> {
    let id = Id::NULL.with(("tree-listing", node, dir));
    if let Some(known) = ui.data(|d| d.get_temp::<Option<Entries>>(id)) {
        return known;
    }
    let entries = app.store.call("file.list", vec![workspace.into(), dir.into()]).ok().and_then(|v| v.as_array().cloned()).map(|list| {
        list.iter().map(|e| (e["name"].as_str().unwrap_or_default().to_owned(), e["path"].as_str().unwrap_or_default().to_owned(), e["kind"].as_str().unwrap_or_default().to_owned())).collect()
    });
    ui.data_mut(|d| d.insert_temp(id, entries.clone()));
    entries
}

pub fn paint(app: &mut App, ui: &mut Ui, card: &Card) {
    let t = app.theme;
    let z = card.zoom;
    let node_id = card.node["id"].as_str().unwrap_or_default().to_owned();
    let f = card.node["content"]["fileTree"].clone();
    let workspace_dir = app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["workingDirectory"].as_str()).unwrap_or_default().to_owned();
    let root = f["rootPath"].as_str().filter(|r| !r.is_empty()).map(str::to_owned).unwrap_or(workspace_dir);
    let shown = editor_shown(&f);
    let file = shown_file(&f);
    let o = card.rect.min;
    let p = |x: f32, y: f32| o + Vec2::new(x, y) * z;
    let width = card.rect.width() / z;
    let tree_w = if shown { f["treeColumnWidth"].as_f64().unwrap_or(TREE_WIDTH) as f32 } else { width };
    let key = format!("file:{node_id}");

    // ---- the strip: the head of the tree ----
    let mid = 17.25;
    for (i, glyph) in ["chevron-left", "chevron-right"].into_iter().enumerate() {
        let x = 7.5 + i as f32 * 20.5;
        app.glyphs.paint(ui, glyph, p(x + 3.25, mid - 6.5), 13.0 * z, 2.0, t.fg.gamma_multiply(0.3));
    }
    // Own (owner request 2026-11-24, BUGS #214): the X of the header at the head's right end.
    let x_room = if super::shows_x(app) { 24.0 } else { 0.0 };
    super::close_x(app, ui, Rect::from_min_size(p(tree_w - 27.5, mid - 10.0), Vec2::splat(20.0 * z)), z, &node_id);
    let head_right = tree_w - 6.5 - 1.0 - x_room;
    let english = app.texts.english;
    let l = |pt: &'static str, en: &'static str| if english { en } else { pt };
    let (unreadable, outdated) = (l("ilegível", "unreadable"), l("(desatualizado)", "(outdated)"));
    let git_w = 1.0 + 6.5 + 9.75 + 3.25 + draw::width(ui, unreadable, sans(11.0, 400.0)) + 3.25 + draw::width(ui, outdated, sans(11.0, 400.0)) + 6.5 + 1.0;
    let name_left = 7.5 + 40.0 + 4.875;
    let room = (head_right - name_left - 4.875 - 32.5 - 4.875).max(0.0);
    let git_w = git_w.min(room);
    let git_left = head_right - git_w;
    let display_left = git_left - 4.875 - 32.5;
    let title = base_name(&root).to_owned();
    let name_w = (display_left - 4.875 - name_left).max(0.0);
    let np = p(name_left, mid - 9.1);
    tools::text(ui, np.x, np.y, 18.2 * z, &title, sans(13.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(name_w * z));
    // Opções de Exibição: the list glyph and the small up-down chevrons in the muted ink.
    let display = Rect::from_min_size(p(display_left, mid - 9.75), Vec2::new(32.5, 19.5) * z);
    let response = ui.interact(display, Id::NULL.with(("tree-display", node_id.as_str())), Sense::click()).on_hover_text(l("Opções de Exibição", "Display Options"));
    if response.hovered() {
        draw::fill(ui, display, 9.75 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, "list", p(display_left + 4.875, mid - 6.5), 13.0 * z, 2.0, t.fg);
    app.glyphs.paint(ui, "chevrons-up-down", p(display_left + 4.875 + 13.0 + 1.625, mid - 4.0625), 8.125 * z, 2.0, t.fg_muted);
    let menu_key = format!("tree-display:{node_id}");
    if response.clicked() {
        tools::open_menu(app, &menu_key, Pos2::new(display.left().round(), (display.bottom() + 6.5).round()));
    }
    // What Git says: unavailable, at .45 as every disabled control.
    if git_w > 0.0 {
        let git = Rect::from_min_size(p(git_left, mid - 9.75), Vec2::new(git_w, 19.5) * z);
        let a = 0.45;
        draw::rounded(ui, git, 9.75 * z, Color32::TRANSPARENT, Stroke::new(z, t.border.gamma_multiply(a)));
        let gp = p(git_left + 7.5, mid - 4.875);
        app.glyphs.paint(ui, "git-branch", gp, 9.75 * z, 2.0, t.fg_muted.gamma_multiply(a));
        let x = gp.x + (9.75 + 3.25) * z;
        let w = tools::text(ui, x, p(0.0, mid - 7.7).y, 15.4 * z, unreadable, sans(11.0 * z, 400.0), t.fg.gamma_multiply(0.8 * a), Align2::LEFT_TOP, Some(git.right() - x));
        tools::text(ui, x + w + 3.25 * z, p(0.0, mid - 7.7).y, 15.4 * z, outdated, sans(11.0 * z, 400.0), t.fg_muted.gamma_multiply(a), Align2::LEFT_TOP, Some((git.right() - x - w - 3.25 * z).max(0.0)));
        ui.interact(git, Id::NULL.with(("tree-git", node_id.as_str())), Sense::hover()).on_hover_text(l("Não foi possível ler o Git aqui. Atualize para tentar de novo.", "Git could not be read here. Refresh to try again."));
    }
    if shown {
        // The line between the tree and the editor runs through the strip too.
        ui.painter().vline(p(tree_w - 0.5, 0.0).x, p(0.0, 0.0).y..=p(0.0, HEADER).y, Stroke::new(z, t.border));
        // .ork-tree-tabs: 1 under the top, 34 high with its rule; the tab of the open file, then settings and save.
        let tabs = Rect::from_min_max(p(tree_w, 1.0), p(width, 35.0));
        ui.painter().hline(tabs.x_range(), tabs.bottom() - 0.5 * z, Stroke::new(z, t.border));
        let list_right = width - 25.4 - 19.5 - 1.625 - 19.5 - 1.625 - 1.625;
        ui.painter().rect_filled(Rect::from_min_max(tabs.min, p(list_right, 34.0)), 0.0, t.fg.gamma_multiply(0.05));
        if let Some(file) = &file {
            let name = base_name(file);
            let tab_w = (3.25 + 13.0 + 4.875 + draw::width(ui, name, sans(12.0, 500.0)) + 8.125 + 1.0).max(104.0).min(list_right - tree_w);
            let tab = Rect::from_min_max(tabs.min, p(tree_w + tab_w, 34.0));
            ui.painter().rect_filled(tab, 0.0, t.bg);
            ui.painter().vline(tab.right() - 0.5 * z, tab.y_range(), Stroke::new(z, t.border));
            let tp = p(tree_w + 3.25 + 13.0 + 4.875, 1.0 + 16.5 - 8.4);
            tools::text(ui, tp.x, tp.y, 16.8 * z, name, sans(12.0 * z, 500.0), t.fg, Align2::LEFT_TOP, Some(tab.right() - 8.125 * z - tp.x));
            ui.interact(tab, Id::NULL.with(("tree-tab", node_id.as_str())), Sense::hover()).on_hover_text(file.as_str());
        }
        let settings_x = width - 25.4 - 19.5 - 1.625 - 19.5;
        let settings = Rect::from_min_size(p(settings_x, 1.0 + 16.5 - 9.75), Vec2::splat(19.5 * z));
        app.glyphs.paint(ui, "settings-2", settings.center() - Vec2::splat(11.375 * z / 2.0), 11.375 * z, 2.0, t.fg_muted.gamma_multiply(0.45));
        let label = format!("{} ({})", l("Configurações do Editor", "Editor Settings"), app.texts.get("unavailable"));
        ui.interact(settings, Id::NULL.with(("tree-settings", node_id.as_str())), Sense::hover()).on_hover_text(label);
        let save = settings.translate(Vec2::new(21.125 * z, 0.0));
        let dirty = app.editors.open.get(&key).is_some_and(|e| e.dirty);
        let response = ui.interact(save, Id::NULL.with(("tree-save", node_id.as_str())), if dirty { Sense::click() } else { Sense::hover() }).on_hover_text(l("Salvar", "Save"));
        if dirty && response.hovered() {
            draw::fill(ui, save, 9.75 * z, t.bg_hover);
        }
        app.glyphs.paint(ui, "save", save.center() - Vec2::splat(11.375 * z / 2.0), 11.375 * z, 2.0, t.fg_muted.gamma_multiply(if dirty { 1.0 } else { 0.4 }));
        if response.clicked() {
            save_file(app, card.workspace_id, &key, file.as_deref());
        }
    }
    display_menu(app, ui, card, &f, &menu_key);

    // ---- the body ----
    let body = Rect::from_min_max(p(0.0, HEADER), card.rect.max);
    if root.is_empty() {
        let tp = p(12.0, HEADER + 12.0);
        tools::text(ui, tp.x, tp.y, 18.2 * z, app.texts.get("noWorkingFolder"), sans(13.0 * z, 400.0), t.warning, Align2::LEFT_TOP, Some(body.width() - 24.0 * z));
        return;
    }
    if shown {
        ui.painter().vline(p(tree_w - 0.5, 0.0).x, body.y_range(), Stroke::new(z, t.border));
    }
    // The foot: 32.5 with its rule, 1 over the card's edge; the search pill and the editor's control.
    let foot_top = card.rect.height() / z - 1.0 - 32.5;
    ui.painter().hline(p(0.0, 0.0).x..=p(tree_w - if shown { 1.0 } else { 0.0 }, 0.0).x, p(0.0, foot_top + 0.5).y, Stroke::new(z, t.border));
    let fmid = foot_top + 1.0 + 31.5 / 2.0;
    let toggle_x = tree_w - (if shown { 1.0 } else { 0.0 }) - 6.5 - 22.75;
    let search = Rect::from_min_max(p(7.5, fmid - 11.375), p(toggle_x - 4.875, fmid + 11.375));
    draw::fill(ui, search, 11.375 * z, t.fg.gamma_multiply(0.05));
    app.glyphs.paint(ui, "search", search.min + Vec2::new(6.5, 6.5) * z, 9.75 * z, 2.0, t.fg_muted);
    let query_id = Id::NULL.with(("tree-query", node_id.as_str()));
    let mut query: String = ui.data(|d| d.get_temp(query_id)).unwrap_or_default();
    let field = Rect::from_min_max(search.min + Vec2::new((6.5 + 9.75 + 4.875) * z, 0.0), search.max - Vec2::new(if query.is_empty() { 6.5 } else { 6.5 + 13.0 + 4.875 } * z, 0.0));
    let response = dialog::input(ui, query_id.with("field"), field, 0.0, &mut query, sans(12.0 * z, 400.0), 16.8 * z, t.fg, l("Buscar", "Search"), t.fg_muted, 200, false);
    if response.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        query.clear();
    }
    if !query.is_empty() {
        let clear = Rect::from_min_size(Pos2::new(field.right() + 4.875 * z, fmid * z + o.y - 6.5 * z), Vec2::splat(13.0 * z));
        app.glyphs.paint(ui, "x", clear.center() - Vec2::splat(9.75 * z / 2.0), 9.75 * z, 2.0, t.fg_muted);
        if ui.interact(clear, query_id.with("clear"), Sense::click()).on_hover_text(l("Limpar filtro", "Clear filter")).clicked() {
            query.clear();
        }
    }
    ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
    let toggle = Rect::from_min_size(p(toggle_x, fmid - 9.75), Vec2::new(22.75, 19.5) * z);
    let label = if shown { l("Ocultar Editor", "Hide Editor") } else { l("Mostrar Editor", "Show Editor") };
    let response = ui.interact(toggle, Id::NULL.with(("tree-editor", node_id.as_str())), Sense::click()).on_hover_text(label);
    if response.hovered() {
        draw::fill(ui, toggle, 6.125 * z, t.bg_hover);
    }
    app.glyphs.paint(ui, "panel-right", toggle.center() - Vec2::splat(11.375 * z / 2.0), 11.375 * z, 2.0, if shown { t.accent } else { t.fg_muted });
    if response.clicked() {
        if shown { patch(app, card.workspace_id, &node_id, json!({ "editorVisible": false })) } else { show_editor(app, card.workspace_id, card.node, json!({})) }
    }

    // The tree (or what the search found), 1.5 up and 1 in, over the foot.
    let list = Rect::from_min_max(p(1.0, HEADER - 1.5), p(tree_w - if shown { 1.0 } else { 0.0 }, foot_top));
    let wanted = query.trim().to_owned();
    if wanted.is_empty() || wanted.starts_with('>') {
        tree(app, ui, card, &node_id, &f, &root, list, file.as_deref());
    } else {
        found(app, ui, card, &node_id, &root, &wanted, list, file.as_deref());
    }

    // The editor, beside the tree.
    if shown {
        let area = Rect::from_min_max(p(tree_w, HEADER), card.rect.max);
        match &file {
            None => {
                let text = l("Selecione um arquivo para editá-lo ou pré-visualizá-lo aqui.", "Select a file to edit or preview it here.");
                let c = area.center();
                tools::text(ui, c.x, c.y - 8.4 * z, 16.8 * z, text, sans(12.0 * z, 400.0), t.fg_muted, Align2::CENTER_TOP, Some(area.width() - 26.0 * z));
            }
            Some(path) => editor_body(app, ui, card, &key, path, area),
        }
    }
    delete_question(app, ui, card, &node_id, &f);
}

fn editor_body(app: &mut App, ui: &mut Ui, card: &Card, key: &str, path: &str, area: Rect) {
    let t = app.theme;
    let problem_id = Id::NULL.with(("tree-problem", key));
    // Another file in the same card: a new editor.
    let open_file = ui.data(|d| d.get_temp::<String>(Id::NULL.with(("tree-file", key))));
    if app.editors.open.contains_key(key) && open_file.as_deref() != Some(path) {
        app.editors.open.remove(key);
    }
    if !app.editors.open.contains_key(key) {
        let read = app.store.call("file.read", vec![card.workspace_id.into(), path.into()]);
        let editor = editor::open(app, key);
        // A file is stored when asked for, never when its card closes: `closing` stays empty.
        match read {
            Ok(text) => {
                editor.text = text.as_str().unwrap_or_default().to_owned();
                editor.loaded = true;
                ui.data_mut(|d| { d.remove::<String>(problem_id); });
            }
            Err(e) => ui.data_mut(|d| { d.insert_temp(problem_id, e); }),
        }
        ui.data_mut(|d| d.insert_temp(Id::NULL.with(("tree-file", key)), path.to_owned()));
    }
    let p = &app.store.state.preferences;
    let font = p["fileEditorFontFamily"].as_str().unwrap_or("Cascadia Mono").to_owned();
    let look = editor::Look {
        font: Some(&font),
        size: p["fileEditorFontSize"].as_f64().unwrap_or(13.0) as f32,
        wrap: card.node["content"]["fileTree"]["editorWrapsText"] == true,
        markdown: p["fileEditorRendersMarkdown"] == true && is_markdown(path),
        read_only: false,
        ink: t.fg,
        padding: 10.0,
        line: 1.4,
        base: Default::default(),
        code: None,
    };
    let response = editor::show(app, ui, key, area, card.zoom, &look);
    if response.is_some_and(|r| r.has_focus()) && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
        save_file(app, card.workspace_id, key, Some(path));
    }
    if let Some(problem) = ui.data(|d| d.get_temp::<String>(problem_id)) {
        // .ork-file-problem: 8 in from the sides, 6 over the foot, on the elevated paper, in the destructive ink.
        let z = card.zoom;
        let g = draw::galley(ui, &problem, sans(11.0 * z, 400.0), t.destructive, Some(card.rect.width() - 32.0 * z));
        let rect = Rect::from_min_max(Pos2::new(card.rect.left() + 8.0 * z, card.rect.bottom() - 6.0 * z - g.size().y - 8.0 * z), Pos2::new(card.rect.right() - 8.0 * z, card.rect.bottom() - 6.0 * z));
        draw::fill(ui, rect, 6.0 * z, t.bg_elevated);
        ui.painter().galley(rect.min + Vec2::new(8.0, 4.0) * z, g, t.destructive);
    }
}

fn save_file(app: &mut App, workspace: &str, key: &str, path: Option<&str>) {
    let (Some(path), Some(editor)) = (path, app.editors.open.get(key)) else { return };
    let text = editor.text.clone();
    if app.store.call("file.write", vec![workspace.into(), path.into(), text.into()]).is_ok()
        && let Some(editor) = app.editors.open.get_mut(key) { editor.dirty = false; editor.unsaved = None }
}

/// Entries: rows of 24 (the arrow of a folder or its gap, the glyph, the name), 14 more in at each depth.
fn tree(app: &mut App, ui: &mut Ui, card: &Card, node: &str, f: &Value, root: &str, list: Rect, file: Option<&str>) {
    let z = card.zoom;
    let open: Vec<String> = f["expandedPaths"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let hidden = f["showHiddenFiles"] == false;
    let selected_id = Id::NULL.with(("tree-selected", node));
    let selected: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(selected_id)).unwrap_or_else(|| f["editorPath"].as_str().map(str::to_owned));
    let mut rows: Vec<(usize, String, String, String)> = vec![];
    // Depth first, in the listed order.
    fn walk(app: &mut App, ui: &Ui, ws: &str, node: &str, dir: &str, depth: usize, open: &[String], hidden: bool, rows: &mut Vec<(usize, String, String, String)>) {
        let Some(entries) = listing(app, ui, ws, node, dir) else { return };
        for (name, path, kind) in entries {
            if hidden && name.starts_with('.') {
                continue;
            }
            let expanded = kind == "directory" && open.contains(&path);
            rows.push((depth, name, path.clone(), kind));
            if expanded {
                walk(app, ui, ws, node, &path, depth + 1, open, hidden, rows);
            }
        }
    }
    walk(app, ui, card.workspace_id, node, root, 0, &open, hidden, &mut rows);
    let t = app.theme;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list).id_salt(("tree-rows", node)));
    child.set_clip_rect(list.intersect(ui.clip_rect()));
    let mut picked = None;
    let mut toggled = None;
    egui::ScrollArea::vertical().id_salt(("tree-scroll", node)).auto_shrink([false, false]).show(&mut child, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for (depth, name, path, kind) in &rows {
            let (row, response) = ui.allocate_exact_size(Vec2::new(list.width(), 24.0 * z), Sense::click());
            let folder = kind == "directory";
            if response.hovered() || selected.as_deref() == Some(path.as_str()) {
                draw::fill(ui, row, 4.0 * z, t.fg.gamma_multiply(0.05));
            }
            let mut x = row.left() + (4.0 + *depth as f32 * 14.0) * z;
            let mid = row.center().y;
            let ink = if kind == "link" || kind == "other" { t.fg_muted } else { t.fg };
            if folder {
                let arrow = Rect::from_min_size(Pos2::new(x, mid - 6.5 * z), Vec2::splat(13.0 * z));
                let expanded = open.contains(path);
                let glyph_at = arrow.center() - Vec2::splat(9.75 * z / 2.0);
                if expanded {
                    // rotate(90deg) of the chevron: the down chevron is the same glyph turned.
                    app.glyphs.paint(ui, "chevron-down", glyph_at, 9.75 * z, 2.0, t.fg_muted);
                } else {
                    app.glyphs.paint(ui, "chevron-right", glyph_at, 9.75 * z, 2.0, t.fg_muted);
                }
                if ui.interact(arrow, Id::NULL.with(("tree-arrow", node, path.as_str())), Sense::click()).clicked() {
                    toggled = Some(path.clone());
                }
            }
            x += (13.0 + 4.875) * z;
            app.glyphs.paint(ui, if folder { "folder" } else { "file" }, Pos2::new(x, mid - 6.5 * z), 13.0 * z, 2.0, t.fg_muted);
            x += (13.0 + 4.875) * z;
            tools::text(ui, x, mid - 6.5 * z, 13.0 * z, name, sans(13.0 * z, 400.0), ink, Align2::LEFT_TOP, Some(row.right() - 6.5 * z - x));
            if response.double_clicked() && folder {
                toggled = Some(path.clone());
            } else if response.clicked() {
                picked = Some((path.clone(), kind.clone()));
            }
        }
    });
    if let Some(path) = toggled {
        let mut next = open.clone();
        if let Some(i) = next.iter().position(|p| *p == path) { next.remove(i); } else { next.push(path.clone()); }
        patch(app, card.workspace_id, node, json!({ "expandedPaths": next }));
    }
    if let Some((path, kind)) = picked {
        ui.data_mut(|d| d.insert_temp(selected_id, Some(path.clone())));
        if kind == "file" && Some(path.as_str()) != file {
            show_editor(app, card.workspace_id, card.node, json!({ "editorPath": path, "editorOpenPaths": [path] }));
        }
    }
    // The Delete key on the selected entry (the confirmation first unless the preference says otherwise).
    if let Some(path) = selected.filter(|_| list.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or_default()) || card.selected)
        && ui.memory(|m| m.focused().is_none()) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
            if app.store.state.preferences["confirmFileDelete"] == false { erase(app, ui, card, node, f, &path) } else { ui.data_mut(|d| { d.insert_temp(Id::NULL.with(("tree-asking", node)), Some(path)); }) }
        }
}

fn erase(app: &mut App, ui: &Ui, card: &Card, node: &str, f: &Value, path: &str) {
    match app.store.call("file.delete", vec![card.workspace_id.into(), path.into()]) {
        Ok(_) => {
            if f["editorPath"].as_str() == Some(path) {
                patch(app, card.workspace_id, node, json!({ "editorPath": null, "editorOpenPaths": [], "editorVisible": false }));
            }
            let parent = &path[..path.len() - base_name(path).len()].trim_end_matches(['/', '\\']).to_owned();
            ui.data_mut(|d| { d.remove::<Option<Entries>>(Id::NULL.with(("tree-listing", node, parent.as_str()))); });
        }
        Err(e) => ui.data_mut(|d| { d.insert_temp(Id::NULL.with(("tree-problem", format!("file:{node}").as_str())), e); }),
    }
}

fn delete_question(app: &mut App, ui: &mut Ui, card: &Card, node: &str, f: &Value) {
    let asking_id = Id::NULL.with(("tree-asking", node));
    let Some(path) = ui.data(|d| d.get_temp::<Option<String>>(asking_id)).flatten() else { return };
    let body = app.texts.call("deleteFileBody", &[base_name(&path)]);
    let (title, go, cancel) = (app.texts.get("deleteFileTitle"), app.texts.get("moveToBin"), app.texts.get("cancel"));
    if let Some(answer) = dialog::ask(app, ui, asking_id.with("box"), title, &body, go, cancel, Some("confirmFileDelete")) {
        ui.data_mut(|d| d.remove::<Option<String>>(asking_id));
        if answer {
            erase(app, ui, card, node, f, &path);
        }
    }
}

/// What the search found under the root (file.search): the count, then one row per entry with its folder under its name.
fn found(app: &mut App, ui: &mut Ui, card: &Card, node: &str, root: &str, wanted: &str, list: Rect, file: Option<&str>) {
    let t = app.theme;
    let z = card.zoom;
    let id = Id::NULL.with(("tree-found", node, wanted));
    let matches: Vec<Value> = match ui.data(|d| d.get_temp::<Vec<Value>>(id)) {
        Some(m) => m,
        None => {
            let m = app.store.call("file.search", vec![card.workspace_id.into(), root.into(), wanted.into()]).ok().and_then(|a| a["matches"].as_array().cloned()).unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(id, m.clone()));
            m
        }
    };
    let count = if app.texts.english { format!("{} match{}", matches.len(), if matches.len() == 1 { "" } else { "es" }) } else { format!("{} ocorrência{}", matches.len(), if matches.len() == 1 { "" } else { "s" }) };
    let status = Rect::from_min_size(list.min, Vec2::new(list.width(), (3.25 * 2.0 + 15.4 + 1.0) * z));
    tools::text(ui, status.left() + 8.125 * z, status.top() + 3.25 * z, 15.4 * z, &count, sans(11.0 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    ui.painter().hline(status.x_range(), status.bottom() - 0.5 * z, Stroke::new(z, t.border));
    let mut y = status.bottom();
    let mut picked = None;
    for m in &matches {
        let folder = m["folder"].as_str().unwrap_or_default();
        let h = (3.25 * 2.0 + 16.8 + if folder.is_empty() { 0.0 } else { 14.7 }) * z;
        let row = Rect::from_min_size(Pos2::new(list.left(), y), Vec2::new(list.width(), h));
        if row.top() > list.bottom() {
            break;
        }
        let path = m["path"].as_str().unwrap_or_default().to_owned();
        let response = ui.interact(row, Id::NULL.with(("tree-found-row", node, path.as_str())), Sense::click());
        if response.hovered() {
            draw::fill(ui, row, 0.0, t.fg.gamma_multiply(0.05));
        }
        let dir = m["kind"] == "directory";
        app.glyphs.paint(ui, if dir { "folder" } else { "file" }, Pos2::new(row.left() + 8.125 * z, row.center().y - 11.375 * z / 2.0), 11.375 * z, 2.0, t.fg_muted);
        let x = row.left() + (8.125 + 11.375 + 6.5) * z;
        tools::text(ui, x, row.top() + 3.25 * z, 16.8 * z, m["name"].as_str().unwrap_or_default(), sans(12.0 * z, 400.0), t.fg, Align2::LEFT_TOP, Some(row.right() - 8.125 * z - x));
        if !folder.is_empty() {
            tools::text(ui, x, row.top() + (3.25 + 16.8) * z, 14.7 * z, folder, sans(10.5 * z, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(row.right() - 8.125 * z - x));
        }
        if response.clicked() {
            picked = Some((path, dir));
        }
        y += h;
    }
    if let Some((path, dir)) = picked {
        ui.data_mut(|d| d.insert_temp(Id::NULL.with(("tree-selected", node)), Some(path.clone())));
        if !dir && Some(path.as_str()) != file {
            show_editor(app, card.workspace_id, card.node, json!({ "editorPath": path, "editorOpenPaths": [path] }));
        }
    }
}

/// "Opções de Exibição" (reference run vela-tree2, scene 703), in its order.
fn display_menu(app: &mut App, ui: &mut Ui, card: &Card, f: &Value, key: &str) {
    use crate::menu::Item;
    let shown = editor_shown(f);
    let hidden = f["showHiddenFiles"] == false;
    let l = |pt: &str, en: &str| if app.texts.english { en.to_owned() } else { pt.to_owned() };
    let unavailable = app.texts.get("unavailable");
    let off = |label: String| Item::not(format!("{label} ({unavailable})"));
    let items: Vec<Item<u8>> = vec![
        Item::row(l("Visualização em Lista", "List View"), 0).icon("check"),
        off(l("Visualização em Ícones", "Icon View")),
        Item::not(l("Visualização de Diferenças", "Diff View")),
        Item::not(l("Visualização de Gráfico", "Graph View")),
        Item::separator(),
        Item::row(if shown { l("Ocultar Editor", "Hide Editor") } else { l("Mostrar Editor", "Show Editor") }, 1),
        off(l("Preferir o Editor do Orkestri", "Prefer the Orkestri Editor")),
        Item::separator(),
        Item::row(if hidden { l("Mostrar Arquivos Ocultos", "Show Hidden Files") } else { l("Ocultar Arquivos Ocultos", "Hide Hidden Files") }, 2),
        Item::separator(),
        off(l("Ordenar por", "Sort by")),
        Item::separator(),
        Item::row(l("Recolher Tudo", "Collapse All"), 3),
    ];
    let node = card.node["id"].as_str().unwrap_or_default();
    match tools::menu(app, ui, key, &items) {
        Some(0) => patch(app, card.workspace_id, node, json!({ "viewMode": "list" })),
        Some(1) => if shown { patch(app, card.workspace_id, node, json!({ "editorVisible": false })) } else { show_editor(app, card.workspace_id, card.node, json!({})) },
        Some(2) => patch(app, card.workspace_id, node, json!({ "showHiddenFiles": hidden })),
        Some(3) => patch(app, card.workspace_id, node, json!({ "expandedPaths": [] })),
        _ => {}
    }
}

/// TreeRootForm, as the reference draws it (scene 93; run vela-tree2, scene 706): the folder the tree shows, first the
/// folder of the workspace, typed or chosen in the system's box. Criar asks the desktop to list that folder first: one it
/// refuses leaves the box open, the field marked. Only "local" exists. With `node` it is Alterar Diretório Raiz of that
/// tree: Salvar stores the other root and the tree starts again from it. None while it is open, Some(None) once it is
/// closed, Some(Some(fields)) to make the new tree with them.
pub fn root_form(app: &mut App, ui: &mut Ui, workspace: &str, node: Option<&Value>) -> Option<Option<Value>> {
    let t = app.theme;
    let id = Id::NULL.with(("ork-tree-root-form", node.map(|n| n["id"].as_str().unwrap_or_default())));
    let state = id.with("state");
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned().unwrap_or_default();
    let stored = node.and_then(|n| n["content"]["fileTree"]["rootPath"].as_str()).map(str::to_owned);
    let (mut folder, mut refused) = ui.data(|d| d.get_temp::<(String, bool)>(state))
        .unwrap_or_else(|| (stored.clone().or_else(|| ws["workingDirectory"].as_str().map(str::to_owned)).unwrap_or_default(), false));
    let title = if node.is_some() { pick(app, "Alterar Diretório Raiz", "Change Root Directory") } else { pick(app, "Nova Árvore de Arquivos", "New File Tree") };
    let save = if node.is_some() { pick(app, "Salvar", "Save") } else { app.texts.get("create") };
    let (mut cancel, mut submit) = (false, false);
    let closed = dialog::modal(ui, id, 520.0, dialog::BACKDROP, |ui, rect| {
        dialog::paper(ui, rect, t.background);
        (cancel, submit) = dialog::head(app, ui, id, rect, &dialog::Head { cancel: Some(app.texts.get("cancel")), title, save: Some(save), save_on: true, danger: false, small_cancel: false, lit: (false, false) });
        // .ork-file-tree-new .ork-td-panel: padding 16.25 33 26; the folder's name over its line (gap 0).
        let (x, w) = (rect.left() + 33.0, rect.width() - 66.0);
        let muted = |ui: &Ui, y: f32, text: &str| draw::text(ui, x, y, 18.5714, text, sans(13.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        let mut y = rect.top() + 44.0 + 16.25;
        muted(ui, y, pick(app, "Pasta raiz", "Root folder"));
        let line = y + 18.5714;
        let browse_label = pick(app, "Procurar...", "Browse...");
        let bw = 8.125 + 11.375 + 4.875 + draw::width(ui, browse_label, sans(10.4, 500.0)) + 8.125 + 2.0;
        let browse = Rect::from_min_size(Pos2::new(x + w - bw, line), Vec2::new(bw, 29.25));
        let field = Rect::from_min_max(Pos2::new(x, line), Pos2::new(browse.left() - 6.5, line + 29.25));
        let before = folder.clone();
        let r = dialog::field(app, ui, id.with("folder"), field, 8.125, 9.125, &mut folder, draw::mono(11.375), "", 4096, false);
        refused &= folder == before;
        if refused {
            draw::rounded(ui, field, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, t.warning));
        }
        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let br = ui.interact(browse, id.with("browse"), Sense::click());
        draw::rounded(ui, browse, 6.125, t.bg_elevated, Stroke::new(1.0, t.border));
        app.glyphs.paint(ui, "folder-open", Pos2::new(browse.left() + 9.125, browse.center().y - 5.6875), 11.375, 2.0, t.fg);
        draw::text(ui, browse.left() + 9.125 + 11.375 + 4.875, browse.center().y - 7.4286, 14.8571, browse_label, sans(10.4, 500.0), t.fg, Align2::LEFT_TOP, None);
        if br.clicked() {
            app.store.post("dialog.pickFolder", vec![if folder.trim().is_empty() { Value::Null } else { json!(folder.trim()) }]);
        }
        if let Some(Ok(picked)) = app.store.answer("dialog.pickFolder") && let Some(p) = picked.as_str().filter(|p| !p.is_empty()) {
            folder = p.to_owned();
            refused = false;
        }
        // .ork-td-root-hint: 9.75 into the gap of 16.25, lines of 15.125.
        y = line + 29.25 + 6.5;
        let hint = pick(app, "A pasta que esta árvore mostra, na máquina escolhida abaixo.", "The folder this tree shows, on the machine chosen below.");
        draw::text(ui, x, y, 15.125, hint, sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        // .ork-td-row (unavailable): Executa em, and the one choice there is at the right; then "Local" 8.125 under it.
        y += 15.125 + 16.25;
        muted(ui, y + 13.0 - 9.2857, pick(app, "Executa em", "Runs in"));
        let runs = [(pick(app, "Padrão do Espaço de Trabalho", "Workspace Default").to_owned(), true)];
        let sw = draw::width(ui, &runs[0].0, sans(13.0, 400.0)) + 8.125 + 22.75 + 2.0;
        crate::shell::select(app, ui, id.with("runs"), Rect::from_min_size(Pos2::new(x + w - sw, y), Vec2::new(sw, 26.0)), 6.125, t.bg_elevated, sans(13.0, 400.0), 8.125, 6.5, &runs, 0, false);
        y += 26.0 + 8.125;
        draw::text(ui, x, y, 15.7143, pick(app, "Local", "Local"), sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        y + 15.7143 + 26.0 - rect.top()
    });
    let mut answer = (closed || cancel).then_some(None);
    if submit && answer.is_none() {
        let root = folder.trim().to_owned();
        match app.store.call("file.list", vec![json!(workspace), json!(root)]) {
            Err(_) => refused = true,
            Ok(_) => match node {
                None => answer = Some(Some(json!({ "rootPath": root }))),
                Some(n) => {
                    if stored.as_deref() != Some(root.as_str()) {
                        let fields = json!({ "rootPath": root, "currentPath": root, "expandedPaths": [], "editorPath": null, "editorOpenPaths": [], "editorVisible": false });
                        patch(app, workspace, n["id"].as_str().unwrap_or_default(), fields);
                    }
                    answer = Some(None);
                }
            },
        }
    }
    if answer.is_some() {
        ui.data_mut(|d| d.remove::<(String, bool)>(state));
    } else {
        ui.data_mut(|d| d.insert_temp(state, (folder, refused)));
    }
    answer
}

pub fn toolbar(app: &mut App, ui: &mut Ui, card: &Card, slot: &mut super::Toolbar) {
    tools::pill(app, ui, slot, |app, ui, bar| tools_of(app, ui, card, bar));
}

fn tools_of(app: &mut App, ui: &mut Ui, card: &Card, bar: &mut Bar) -> Option<Ask> {
    let f = &card.node["content"]["fileTree"];
    let root = f["rootPath"].as_str().filter(|r| !r.is_empty()).map(str::to_owned)
        .or_else(|| app.store.state.workspaces.iter().find(|w| w["id"] == card.workspace_id).and_then(|w| w["workingDirectory"].as_str().map(str::to_owned)));
    if bar.tool(app, ui, "folder-open", pick(app, "Mostrar na Pasta", "Show in Folder"), false, false).is_some_and(|r| r.clicked()) {
        let _ = app.store.call("file.reveal", vec![card.workspace_id.into(), root.into()]);
    }
    let changing = Id::NULL.with(("ork-tree-root-changing", card.node["id"].as_str().unwrap_or_default()));
    if bar.tool(app, ui, "folder-cog", pick(app, "Alterar Diretório Raiz", "Change Root Directory"), false, false).is_some_and(|r| r.clicked()) {
        ui.data_mut(|d| d.insert_temp(changing, true));
    }
    if bar.paint && ui.data(|d| d.get_temp::<bool>(changing)).unwrap_or(false) && root_form(app, ui, card.workspace_id, Some(card.node)).is_some() {
        ui.data_mut(|d| d.remove::<bool>(changing));
    }
    bar.separator(app, ui);
    bar.trash(app, ui, pick(app, "Excluir árvore de arquivos", "Delete file tree")).filter(|r| r.clicked()).map(|_| Ask::Delete)
}
