// ui/src/settings/AgentsTab.jsx, AgentsRolesPrompts.jsx, AgentsSkillsUsage.jsx (and usage.js), and the Accounts part
// of EnvironmentsSection.jsx. Roles are the preference `rolePresets`; prompts are files the core reads and writes.
use super::controls::{self, Ctl, Face, Flow, Out, row, section};
use super::terminal::{actions, label};
use super::{Form, Prompter, answer, set, t, tc, texts};
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Sense, Vec2};
use serde_json::{Value, json};

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let tabs: Vec<(&'static str, &str)> = ["roles", "prompts", "skills", "accounts", "usage", "control"].map(|id| (id, t(app, &format!("agents.tabs.{id}")))).into();
    match super::sub(app, ui, f, &tabs, "preferences-agents") {
        "control" => {
            // Own (owner request 2026-11-25, BUGS #239): computer use works (`orkestri computer`, BUGS #199); the switch
            // lets the agents use it or not (the core refuses the command while it is off).
            section(app, ui, f, Some(t(app, "agents.computerUse")));
            let on = app.store.state.preferences["allowComputerUse"] != false;
            if let Some(Out::Toggle(on)) = row(app, ui, f, t(app, "agents.computerUseSwitch"), Some(t(app, "agents.computerUseHint")), false, vec![Ctl::Switch { on, disabled: false }]).pop() {
                set(app, json!({ "allowComputerUse": on }));
            }
            f.end();
        }
        "accounts" => {
            accounts(app, ui, f);
            profiles(app, ui, f);
        }
        "roles" => roles(app, ui, f),
        "prompts" => prompts(app, ui, f),
        "skills" => skills(app, ui, f),
        _ => usage(app, ui, f),
    }
}

/// The active workspace when it can be changed (not read-only), as AgentsRolesPrompts.jsx finds it.
fn workspace(app: &App) -> Option<Value> {
    let s = &app.store.state;
    s.workspaces.iter().find(|w| s.active_id.as_deref().is_some_and(|id| w["id"] == id) && w["readOnly"] != true).cloned()
}

fn terminals_of(workspace: &Option<Value>) -> Vec<Value> {
    let nodes = workspace.as_ref().and_then(|w| w["nodes"].as_array().cloned()).unwrap_or_default();
    nodes.into_iter().filter(|n| n["content"]["kind"] == "terminal").map(|n| n["content"]["terminal"].clone()).collect()
}

/// AgentsRolesPrompts.jsx `shown`: an item of the scope ('all', 'global' or 'workspace') whose name or description has the query.
pub fn shown(item: &Value, query: &str, scope: &str, workspace_id: Option<&str>) -> bool {
    let global = item["workspaceId"].is_null();
    let in_scope = scope == "all" || if scope == "global" { global } else { workspace_id.is_some_and(|id| item["workspaceId"] == id) };
    let text = format!("{} {}", item["name"].as_str().unwrap_or_default(), item["description"].as_str().unwrap_or_default()).to_lowercase();
    in_scope && text.contains(&query.trim().to_lowercase())
}

/// `.ork-agents-filter`: the search field and the scope choice shared by the two lists.
fn filter(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str, workspace: &Option<Value>) {
    let th = app.theme;
    let top = f.item(26.0);
    let mut scopes = vec![("all", t(app, "agents.all").to_owned()), ("global", t(app, "agents.global").to_owned())];
    if let Some(w) = workspace {
        scopes.push(("workspace", w["name"].as_str().unwrap_or_default().to_owned()));
    }
    let widths: Vec<f32> = scopes.iter().map(|(_, text)| draw::width(ui, text, sans(12.0, 400.0)) + 18.0).collect();
    let group_w = widths.iter().sum::<f32>() + 1.59375 * (scopes.len() as f32 + 1.0);
    let group = Rect::from_min_size(Pos2::new(f.right - group_w, top + (26.0 - 23.4375) / 2.0), Vec2::new(group_w, 23.4375));
    let mut query = app.settings_ui.panel.part.query.clone();
    let input = Rect::from_min_max(Pos2::new(f.left, top), Pos2::new(group.left() - 8.0, top + 26.0));
    if controls::input(app, ui, input, &mut query, label, Id::unique(("agents-filter", label)), usize::MAX).changed() {
        app.settings_ui.panel.part.query = query;
    }
    draw::fill(ui, controls::px(group), 8.0, th.bg_elevated);
    let mut x = group.left() + 1.59375;
    let selected = app.settings_ui.panel.part.scope.unwrap_or("all");
    for ((id, text), w) in scopes.iter().zip(widths) {
        let rect = Rect::from_min_size(Pos2::new(x, group.top() + 1.59375), Vec2::new(w, 20.25));
        let on = selected == *id;
        if on {
            draw::fill(ui, controls::px(rect), 7.0, th.bg);
        }
        draw::text(ui, x + 9.0, rect.top() + 2.0, 16.25, text, sans(12.0, 400.0), if on { th.fg } else { th.fg_muted }, Align2::LEFT_TOP, None);
        if ui.interact(rect, Id::unique(("scope", *id)), Sense::click()).clicked() {
            app.settings_ui.panel.part.scope = Some(id);
        }
        x += w + 1.59375;
    }
}

/// The scope select of a form: global, or the active workspace.
fn scope_select(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, form: &mut Form, workspace: &Option<Value>) {
    label(app, ui, f, t(app, "agents.scope"));
    let mut options = vec![("global".to_owned(), t(app, "agents.global").to_owned())];
    if let Some(w) = workspace {
        options.push(("workspace".to_owned(), w["name"].as_str().unwrap_or_default().to_owned()));
    }
    let rect = Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0));
    if let Out::Pick(v) = controls::select(app, ui, rect, form.scope, &options, false, Id::unique("form-scope")) {
        form.scope = if v == "workspace" { "workspace" } else { "global" };
    }
    f.y += 26.0 + 10.0;
}

/// The edit form of a role, as its ✎ opens it.
fn role_form(role: &Value) -> Form {
    let scope = if role["workspaceId"].is_null() { "global" } else { "workspace" };
    let text = |k: &str| role[k].as_str().unwrap_or_default().to_owned();
    Form { id: Some(text("id")), name: text("name"), text: text("prompt"), scope, ..Default::default() }
}

/// Own (owner request 2026-12-04, BUGS #502): the tag of a terminal's role opens its instructions, ready to edit.
pub fn edit_role(app: &mut App, role: &Value) {
    super::open_at(app, "agents", "roles");
    app.settings_ui.panel.part.form = Some(role_form(role));
}

fn roles(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let a = texts(app, "agents");
    let th = app.theme;
    let roles = app.store.state.preferences["rolePresets"].as_array().cloned().unwrap_or_default();
    let workspace = workspace(app);
    let workspace_id = workspace.as_ref().and_then(|w| w["id"].as_str().map(str::to_owned));
    let terminals = terminals_of(&workspace);
    let keep = |app: &mut App, next: Vec<Value>| set(app, json!({ "rolePresets": next }));
    if let Some(mut form) = app.settings_ui.panel.part.form.take() {
        label(app, ui, f, a("roleName"));
        let name = controls::input(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0)), &mut form.name, "", Id::unique("role-name"), 200);
        if !std::mem::replace(&mut app.settings_ui.panel.part.form_seen, true) {
            name.request_focus();
        }
        f.y += 26.0 + 10.0;
        label(app, ui, f, a("rolePrompt"));
        controls::textarea(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), controls::TEXTAREA_H)), &mut form.text, Id::unique("role-prompt"), 100000);
        f.y += controls::TEXTAREA_H + 10.0;
        scope_select(app, ui, f, &mut form, &workspace);
        let can = !form.name.trim().is_empty() && !form.text.trim().is_empty();
        let (cancelled, saved) = actions(app, ui, f, a("cancel"), a("save"), can, "role");
        if cancelled {
            return;
        }
        if saved {
            let name = form.name.trim().to_owned();
            let owner = if form.scope == "workspace" { workspace_id.clone().map_or(Value::Null, Value::from) } else { Value::Null };
            let next = match &form.id {
                None => [roles, vec![json!({ "id": ork_core::random_uuid(), "name": name, "prompt": form.text, "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": owner })]].concat(),
                Some(id) => roles.into_iter().map(|mut role| {
                    if role["id"] == id.as_str() {
                        role["name"] = json!(name);
                        role["prompt"] = json!(form.text);
                        role["workspaceId"] = owner.clone();
                    }
                    role
                }).collect(),
            };
            keep(app, next);
            return;
        }
        app.settings_ui.panel.part.form = Some(form);
        return;
    }
    app.settings_ui.panel.part.form_seen = false;
    section(app, ui, f, None);
    controls::note(app, ui, f, a("rolesBody"), false, false);
    // Own (owner request 2026-12-29, BUGS #673): the owner's other computers: theirs, and sending them these.
    let computers = crate::coop::roles::computers(&app.store.state.preferences["coopNames"], &app.store.state.workspaces);
    let looked = computer_row(app, ui, f, &computers);
    differs(app, ui, f, &computers);
    filter(app, ui, f, a("searchRoles"), if looked.is_some() { &None } else { &workspace });
    if let Some(there) = looked {
        let named = computers.iter().find(|c| c.0 == there).map(|c| c.1.clone()).unwrap_or_default();
        roles_there(app, ui, f, &there, &named);
        return f.end();
    }
    let mut send: Option<(String, Value, Option<String>)> = None;
    if let Some(problem) = app.settings_ui.panel.part.problem.clone() {
        controls::note(app, ui, f, &format!("{} {problem}", a("roleFailed")), true, false);
    }
    let (query, scope) = (app.settings_ui.panel.part.query.clone(), app.settings_ui.panel.part.scope.unwrap_or("all"));
    let top = f.open();
    let mut y = top;
    let mut next = None;
    let mut assign = None;
    for (index, role) in roles.iter().enumerate().filter(|(_, r)| shown(r, &query, scope, workspace_id.as_deref())) {
        let name = role["name"].as_str().unwrap_or_default();
        let role_id = role["id"].as_str().unwrap_or_default();
        let holders: Vec<&Value> = terminals.iter().filter(|term| term["assignedRoleId"] == role_id).collect();
        let free: Vec<&Value> = terminals.iter().filter(|term| term["assignedRoleId"] != role_id).collect();
        let prompt_h = if role["prompt"].as_str().unwrap_or_default().is_empty() { 0.0 } else { 15.0 };
        let text_h = 18.59375 + prompt_h + 18.59375 * holders.len() as f32;
        let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), controls::li_height(text_h, if free.is_empty() && computers.is_empty() { 22.0 } else { 26.0 })));
        controls::list_item(app, ui, li);
        let id = Id::unique(("role", index));
        let mut right = li.right() - 9.0;
        let edit = Rect::from_min_size(Pos2::new(right - 52.0, li.center().y - 11.0), Vec2::splat(22.0));
        let remove = edit.translate(Vec2::new(30.0, 0.0));
        right = edit.left() - 8.0;
        if (role["workspaceId"].is_null() || workspace_id.as_deref().is_some_and(|w| role["workspaceId"] == w)) && !free.is_empty() {
            let mut options = vec![(String::new(), a("assignTo").to_owned())];
            options.extend(free.iter().map(|term| (term["id"].as_str().unwrap_or_default().to_owned(), term["name"].as_str().unwrap_or_default().to_owned())));
            let w = controls::select_width(ui, &options);
            let rect = Rect::from_min_size(Pos2::new(right - w, li.center().y - 13.0), Vec2::new(w, 26.0));
            if let Out::Pick(terminal) = controls::select(app, ui, rect, "", &options, false, id.with("assign"))
                && !terminal.is_empty() {
                    assign = Some((terminal, json!(role_id)));
                }
            right = rect.left() - 8.0;
        }
        if !computers.is_empty() {
            let mut options = vec![(String::new(), if app.texts.english { "Send to…" } else { "Enviar para…" }.to_owned())];
            options.extend(computers.iter().cloned());
            let w = controls::select_width(ui, &options);
            let rect = Rect::from_min_size(Pos2::new(right - w, li.center().y - 13.0), Vec2::new(w, 26.0));
            if let Out::Pick(to) = controls::select(app, ui, rect, "", &options, false, id.with("send")) && !to.is_empty() {
                send = Some((to, role.clone(), None));
            }
            right = rect.left() - 8.0;
        }
        let tx = li.left() + 9.0;
        let ty = li.center().y - text_h / 2.0;
        draw::text(ui, tx, ty, 18.59375, name, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, Some(right - tx));
        draw::text(ui, tx, ty + 18.59375, 15.0, role["prompt"].as_str().unwrap_or_default(), sans(11.0, 400.0), th.fg_muted, Align2::LEFT_TOP, Some(right - tx));
        for (i, holder) in holders.iter().enumerate() {
            let hy = ty + 18.59375 + prompt_h + 18.59375 * i as f32;
            let holder_name = holder["name"].as_str().unwrap_or_default();
            let w = draw::text(ui, tx, hy, 18.59375, holder_name, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, None);
            let x = Rect::from_min_size(Pos2::new(tx + w + 2.0, hy + 2.3), Vec2::splat(14.0));
            if controls::icon_button(app, ui, x, Face::Icon("x", 9.0), false, &tc(app, "agents.unassign", &[name, holder_name]), id.with(("unassign", i))) {
                assign = Some((holder["id"].as_str().unwrap_or_default().to_owned(), Value::Null));
            }
        }
        if controls::icon_button(app, ui, edit, Face::Char("✎"), false, &tc(app, "agents.edit", &[name]), id.with("edit")) {
            app.settings_ui.panel.part.form = Some(role_form(role));
        }
        if controls::icon_button(app, ui, remove, Face::Icon("x", 11.0), false, &tc(app, "agents.remove", &[name]), id.with("remove")) {
            next = Some(roles.iter().filter(|item| *item != role).cloned().collect());
        }
        y = li.bottom() + 4.0;
    }
    f.y = if y == top { top } else { y - 4.0 };
    // Own (owner request 2026-12-16, BUGS #578): the panels kept on each role (`orkestri mod`): which one its terminals
    // show, or none, and deleting one.
    for (index, role) in roles.iter().enumerate().filter(|(_, r)| r["mods"].as_array().is_some_and(|m| !m.is_empty())) {
        match panels(app, ui, f, index, role, &computers, false) {
            Some(Panel::Show(key)) => next = Some(roles.iter().cloned().map(|mut r| { if r["id"] == role["id"] { r["mod"] = json!(key); } r }).collect()),
            Some(Panel::Delete(key)) => next = Some(roles.iter().cloned().map(|mut r| {
                if r["id"] == role["id"] {
                    let left: Vec<Value> = r["mods"].as_array().into_iter().flatten().filter(|m| m["name"] != key.as_str()).cloned().collect();
                    if r["mod"] == key.as_str() {
                        r["mod"] = left.first().map_or(Value::Null, |m| m["name"].clone());
                    }
                    r["mods"] = json!(left);
                }
                r
            }).collect()),
            Some(Panel::Send(to, key)) => send = Some((to, role.clone(), Some(key))),
            Some(Panel::Bring(_)) | None => {}
        }
    }
    let new = a("newRole");
    let top = f.item(23.0);
    if controls::button(app, ui, Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(controls::button_width(ui, new), 23.0)), new, false, Id::unique("role-new")) {
        app.settings_ui.panel.part.form = Some(Form { scope: "global", ..Default::default() });
    }
    f.end();
    if let Some(next) = next {
        keep(app, next);
    }
    if let Some((computer, role, panel)) = send {
        let named = computers.iter().find(|c| c.0 == computer).map(|c| c.1.clone()).unwrap_or_default();
        crate::coop::roles::carry(crate::coop::roles::Differs { computer, role, panel, brought: false }, named, false, app.texts.english);
    }
    if let Some((terminal, role)) = assign {
        app.settings_ui.panel.part.problem = None;
        let generation = workspace.as_ref().map_or(Value::Null, |w| w["generation"].clone());
        if let Err(error) = app.store.call("agent.assignRole", vec![json!(terminal), role, generation]) {
            app.settings_ui.panel.part.problem = Some(error);
        }
    }
}

/// What was asked of a panel of a responsibility.
enum Panel {
    /// Its terminals show it (None: no panel).
    Show(Option<String>),
    Delete(String),
    /// Own (BUGS #673): it goes to a computer, or comes from the one looked at.
    Send(String, String),
    Bring(String),
}

/// Own (owner request 2026-12-16, BUGS #579): "um thumbnail com prévia, só escrito é duro de entender, e algo dizendo
/// mods criados": a role's panels as small pictures of themselves; a click picks the one its terminals show, the x deletes
/// one. `there`: the role is another computer's, and the arrow brings one here.
fn panels(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, index: usize, role: &Value, computers: &[(String, String)], there: bool) -> Option<Panel> {
    let english = app.texts.english;
    let mut out = None;
    let name = role["name"].as_str().unwrap_or_default();
    let mods: &[Value] = role["mods"].as_array().map(Vec::as_slice).unwrap_or_default();
    let chosen = role["mod"].as_str().unwrap_or_default().to_owned();
    let title = if english { format!("Panels made (mods) of {name}") } else { format!("Painéis criados (mods) de {name}") };
    let hint = match (there, english) {
        (false, true) => "Click the one its terminals show; the agents make them with orkestri mod",
        (false, false) => "Clique no que os terminais dela mostram; os agentes criam com orkestri mod",
        (true, true) => "Click the one its terminals show there; the arrow brings one to this computer",
        (true, false) => "Clique no que os terminais dela mostram lá; a seta baixa para este PC",
    };
    let top = f.item(38.0);
    let mut right = f.right;
    if !there && !chosen.is_empty() && !computers.is_empty() {
        let mut options = vec![(String::new(), if english { "Send the chosen mod to…" } else { "Enviar o mod escolhido para…" }.to_owned())];
        options.extend(computers.iter().cloned());
        let w = controls::select_width(ui, &options);
        let rect = Rect::from_min_size(Pos2::new(f.right - w, top + 3.0), Vec2::new(w, 26.0));
        if let Out::Pick(to) = controls::select(app, ui, rect, "", &options, false, Id::unique(("role-mod-send", index))) && !to.is_empty() {
            out = Some(Panel::Send(to, chosen.clone()));
        }
        right = rect.left() - 8.0;
    }
    draw::text(ui, f.left, top, 19.0, &title, sans(13.0, 600.0), app.theme.fg, Align2::LEFT_TOP, Some(right - f.left));
    draw::text(ui, f.left, top + 19.0, 17.0, hint, sans(11.5, 400.0), app.theme.fg_muted, Align2::LEFT_TOP, Some(right - f.left));
    let (w, h, gap) = (176.0, 110.0, 12.0);
    let across = ((f.width() + gap) / (w + gap)).floor().max(1.0) as usize;
    let count = mods.len() + 1;
    let top = f.item((count.div_ceil(across)) as f32 * (h + 22.0 + gap) - gap);
    for i in 0..count {
        let at = Pos2::new(f.left + (i % across) as f32 * (w + gap), top + (i / across) as f32 * (h + 22.0 + gap));
        let frame = Rect::from_min_size(at, Vec2::new(w, h));
        let (key, label, panel) = match i {
            0 => (String::new(), if english { "None".to_owned() } else { "Nenhum".to_owned() }, &Value::Null),
            _ => (mods[i - 1]["name"].as_str().unwrap_or_default().to_owned(), mods[i - 1]["name"].as_str().unwrap_or_default().to_owned(), &mods[i - 1]["panel"]),
        };
        let id = Id::unique(("role-mod", there, index, i));
        let response = ui.interact(frame, id, Sense::click());
        let picked = key == chosen;
        if panel.is_object() {
            crate::mod_view::paint(ui, &mut app.glyphs, app.theme, frame.shrink(1.0), 0.42, panel, id);
        } else {
            draw::rounded(ui, frame, 10.0, app.theme.bg, egui::Stroke::NONE);
            draw::text(ui, frame.center().x, frame.center().y - 9.0, 18.0, "—", sans(14.0, 400.0), app.theme.fg_muted, Align2::CENTER_TOP, None);
        }
        let ring = if picked { egui::Stroke::new(2.0, app.theme.accent) } else if response.hovered() { egui::Stroke::new(1.0, app.theme.border_strong) } else { egui::Stroke::new(1.0, app.theme.border) };
        draw::rounded(ui, frame, 10.0, Color32::TRANSPARENT, ring);
        draw::text(ui, at.x, frame.bottom() + 4.0, 17.0, &label, sans(12.0, if picked { 600.0 } else { 400.0 }), if picked { app.theme.fg } else { app.theme.fg_muted }, Align2::LEFT_TOP, Some(w));
        if response.clicked() && !picked {
            out = Some(Panel::Show(Some(key.clone()).filter(|k| !k.is_empty())));
        }
        if i > 0 && response.contains_pointer() {
            let x = Rect::from_min_size(Pos2::new(frame.right() - 24.0, frame.top() + 4.0), Vec2::splat(20.0));
            draw::fill(ui, x, 6.0, app.theme.bg_elevated);
            let (face, tip) = match (there, english) {
                (false, true) => (Face::Icon("x", 11.0), format!("Delete \"{label}\"")),
                (false, false) => (Face::Icon("x", 11.0), format!("Apagar \"{label}\"")),
                (true, true) => (Face::Glyph("arrow-down-to-line", 12.0), format!("Bring \"{label}\" to this computer")),
                (true, false) => (Face::Glyph("arrow-down-to-line", 12.0), format!("Baixar \"{label}\" para este PC")),
            };
            if controls::icon_button(app, ui, x, face, false, &tip, id.with("delete")) {
                out = Some(if there { Panel::Bring(key) } else { Panel::Delete(key) });
            }
        }
    }
    out
}

/// Own (owner request 2026-12-29, BUGS #673): which computer's responsibilities are listed: this one's, or those of
/// another of the owner's that is connected. Answers the one looked at, by which computer it is.
fn computer_row(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, computers: &[(String, String)]) -> Option<String> {
    let looked = app.settings_ui.panel.part.computer.clone().filter(|c| computers.iter().any(|o| o.0 == *c));
    if computers.is_empty() { return None; }
    let th = app.theme;
    let top = f.item(26.0);
    let mut x = f.left;
    let here = (String::new(), if app.texts.english { "This computer" } else { "Este PC" }.to_owned());
    for (id, name) in std::iter::once(&here).chain(computers) {
        let w = draw::width(ui, name, sans(12.0, 500.0)) + 22.0;
        let rect = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, 26.0));
        let on = looked.as_deref().unwrap_or_default() == id;
        let response = ui.interact(rect, Id::unique(("role-computer", id)), Sense::click());
        draw::rounded(ui, rect, 13.0, if on { th.accent_soft } else if response.hovered() { th.bg_hover } else { Color32::TRANSPARENT }, egui::Stroke::new(1.0, if on { th.accent } else { th.border }));
        draw::text(ui, x + 11.0, top + 5.0, 16.25, name, sans(12.0, 500.0), if on { th.fg } else { th.fg_muted }, Align2::LEFT_TOP, None);
        if response.clicked() { app.settings_ui.panel.part.computer = Some(id.clone()).filter(|i| !i.is_empty()); }
        x += w + 6.0;
    }
    looked
}

/// Own (BUGS #673): what was there with other contents, and the person's word on it.
fn differs(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, computers: &[(String, String)]) {
    let Some(d) = crate::coop::roles::differs() else { return };
    let english = app.texts.english;
    let named = computers.iter().find(|c| c.0 == d.computer).map(|c| c.1.clone()).unwrap_or_default();
    let name = d.panel.clone().unwrap_or_else(|| d.role["name"].as_str().unwrap_or_default().to_owned());
    let text = match (d.brought, english) {
        (true, true) => format!("“{name}” already exists on this computer and is different. Replace it with the one from {named}?"),
        (true, false) => format!("“{name}” já existe neste PC e está diferente. Substituir pela de {named}?"),
        (false, true) => format!("“{name}” already exists on {named} and is different. Replace it with this computer's?"),
        (false, false) => format!("“{name}” já existe em {named} e está diferente. Substituir pela deste PC?"),
    };
    controls::note(app, ui, f, &text, true, false);
    let top = f.item(23.0);
    let (keep, replace) = if english { ("Keep it", "Replace") } else { ("Manter", "Substituir") };
    let w = controls::button_width(ui, replace);
    if controls::button(app, ui, Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(w, 23.0)), replace, false, Id::unique("role-replace")) {
        crate::coop::roles::carry(d, named, true, english);
    }
    if controls::button(app, ui, Rect::from_min_size(Pos2::new(f.left + w + 8.0, top), Vec2::new(controls::button_width(ui, keep), 23.0)), keep, false, Id::unique("role-keep")) {
        crate::coop::roles::settle();
    }
}

/// Own (BUGS #673): the responsibilities of another computer: each may be brought here, and the panel its terminals
/// there show picked from here.
fn roles_there(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, computer: &str, named: &str) {
    use crate::coop::roles::{Differs, carry, choose, listed, too_old};
    let (th, english) = (app.theme, app.texts.english);
    let Some(roles) = listed(computer) else {
        let text = match (too_old(computer), english) {
            (true, true) => format!("{named} needs Orkestri 0.1.198 or newer to show its responsibilities here."),
            (true, false) => format!("{named} precisa do Orkestri 0.1.198 ou mais novo para mostrar as responsabilidades aqui."),
            (false, true) => format!("Asking {named}…"),
            (false, false) => format!("Perguntando a {named}…"),
        };
        return controls::note(app, ui, f, &text, false, false);
    };
    // It is asked again while it is looked at.
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(10));
    if roles.is_empty() { return controls::note(app, ui, f, if english { "No responsibilities there." } else { "Nenhuma responsabilidade lá." }, false, false); }
    let bring = if english { "Bring to this computer" } else { "Baixar para este PC" };
    let what = |role: &Value, panel: Option<String>| Differs { computer: computer.to_owned(), role: role.clone(), panel, brought: true };
    let (query, scope) = (app.settings_ui.panel.part.query.clone(), app.settings_ui.panel.part.scope.filter(|s| *s == "global").unwrap_or("all"));
    let top = f.open();
    let mut y = top;
    for (index, role) in roles.iter().enumerate().filter(|(_, r)| shown(r, &query, scope, None)) {
        let prompt = role["prompt"].as_str().unwrap_or_default();
        let text_h = 18.59375 + if prompt.is_empty() { 0.0 } else { 15.0 };
        let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), controls::li_height(text_h, 23.0)));
        controls::list_item(app, ui, li);
        let w = controls::button_width(ui, bring);
        let button = Rect::from_min_size(Pos2::new(li.right() - 9.0 - w, li.center().y - 11.5), Vec2::new(w, 23.0));
        if controls::button(app, ui, button, bring, false, Id::unique(("role-bring", index))) { carry(what(role, None), named.to_owned(), false, english); }
        let (tx, ty) = (li.left() + 9.0, li.center().y - text_h / 2.0);
        let room = button.left() - 8.0 - tx;
        draw::text(ui, tx, ty, 18.59375, role["name"].as_str().unwrap_or_default(), sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, Some(room));
        draw::text(ui, tx, ty + 18.59375, 15.0, prompt, sans(11.0, 400.0), th.fg_muted, Align2::LEFT_TOP, Some(room));
        y = li.bottom() + 4.0;
    }
    f.y = if y == top { top } else { y - 4.0 };
    for (index, role) in roles.iter().enumerate().filter(|(_, r)| shown(r, &query, scope, None) && r["mods"].as_array().is_some_and(|m| !m.is_empty())) {
        match panels(app, ui, f, index, role, &[], true) {
            Some(Panel::Show(key)) => choose(computer, named.to_owned(), role["id"].as_str().unwrap_or_default(), key.as_deref(), english),
            Some(Panel::Bring(key)) => carry(what(role, Some(key)), named.to_owned(), false, english),
            _ => {}
        }
    }
}

/// Every answer of the core is { outcome, … }: anything but the expected outcome is a refusal, never taken as done.
fn done(answer: Result<Value, String>, expected: &str) -> Result<Value, String> {
    let answer = answer?;
    if answer["outcome"] != expected {
        return Err(answer["code"].as_str().or(answer["outcome"].as_str()).unwrap_or("failed").to_owned());
    }
    Ok(answer)
}

fn prompts(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let a = texts(app, "agents");
    let th = app.theme;
    let workspace = workspace(app);
    let workspace_id = workspace.as_ref().and_then(|w| w["id"].as_str().map(str::to_owned));
    // Loaded when the part opens and after every change.
    if let Some(id) = &workspace_id
        && !app.settings_ui.panel.part.answers.contains_key("savedPrompts.visible") {
            let loaded = answer(app, "savedPrompts.visible", vec![json!(id)]);
            app.settings_ui.panel.part.problem = loaded.err();
        }
    let list = app.settings_ui.panel.part.answers.get("savedPrompts.visible").and_then(|a| a.as_ref().ok()).and_then(Value::as_array).cloned().unwrap_or_default();
    let run = |app: &mut App, result: Result<Value, String>| {
        match result {
            Ok(_) => {
                app.settings_ui.panel.part.answers.remove("savedPrompts.visible");
            }
            Err(error) => app.settings_ui.panel.part.problem = Some(error),
        }
    };
    if let Some(mut form) = app.settings_ui.panel.part.form.take() {
        label(app, ui, f, a("promptName"));
        let name = controls::input(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0)), &mut form.name, "", Id::unique("prompt-name"), 200);
        if !std::mem::replace(&mut app.settings_ui.panel.part.form_seen, true) {
            name.request_focus();
        }
        f.y += 26.0 + 10.0;
        label(app, ui, f, a("promptDescription"));
        controls::input(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 26.0)), &mut form.second, "", Id::unique("prompt-description"), 500);
        f.y += 26.0 + 10.0;
        label(app, ui, f, a("promptText"));
        controls::textarea(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), controls::TEXTAREA_H)), &mut form.text, Id::unique("prompt-text"), 200000);
        f.y += controls::TEXTAREA_H + 10.0;
        scope_select(app, ui, f, &mut form, &workspace);
        let can = !form.name.trim().is_empty() && !form.text.trim().is_empty();
        let (cancelled, saved) = actions(app, ui, f, a("cancel"), a("save"), can, "prompt");
        if cancelled {
            return;
        }
        if saved {
            let owner = if form.scope == "workspace" { workspace_id.clone().map_or(Value::Null, Value::from) } else { Value::Null };
            let extra = form.original.as_ref().map_or(json!([]), |o| o["extraFrontmatter"].clone());
            let draft = json!({ "name": form.name.trim(), "description": form.second.trim(), "text": form.text, "workspaceId": owner, "extraFrontmatter": extra });
            let result = done(app.store.call("savedPrompts.save", vec![draft, form.original.clone().unwrap_or(Value::Null)]), "saved");
            run(app, result);
            return;
        }
        app.settings_ui.panel.part.form = Some(form);
        return;
    }
    app.settings_ui.panel.part.form_seen = false;
    section(app, ui, f, None);
    controls::note(app, ui, f, a("promptsBody"), false, false);
    filter(app, ui, f, a("searchPrompts"), &workspace);
    if let Some(problem) = app.settings_ui.panel.part.problem.clone() {
        controls::note(app, ui, f, &format!("{} {problem}", a("promptFailed")), true, false);
    }
    if let Some((deletion, name)) = app.settings_ui.panel.part.deleted.clone() {
        let text = tc(app, "agents.promptDeleted", &[&name]);
        let top = f.item(23.0);
        let w = draw::text(ui, f.left, top + 3.0, 17.0, &text, sans(12.0, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
        let undo = a("undo");
        let rect = Rect::from_min_size(Pos2::new(f.left + w + 4.0, top), Vec2::new(controls::button_width(ui, undo), 23.0));
        if controls::button(app, ui, rect, undo, false, Id::unique("prompt-undo")) {
            app.settings_ui.panel.part.deleted = None;
            let result = done(app.store.call("savedPrompts.undoDelete", vec![json!(deletion)]), "restored");
            run(app, result);
        }
    }
    let no_terminals = terminals_of(&workspace).is_empty();
    let (query, scope) = (app.settings_ui.panel.part.query.clone(), app.settings_ui.panel.part.scope.unwrap_or("all"));
    let top = f.open();
    let mut y = top;
    for (index, prompt) in list.iter().enumerate().filter(|(_, p)| shown(p, &query, scope, workspace_id.as_deref())) {
        let name = prompt["name"].as_str().unwrap_or_default();
        let small = prompt["description"].as_str().filter(|d| !d.is_empty()).or(prompt["text"].as_str()).unwrap_or_default();
        let text_h = 18.59375 + if small.is_empty() { 0.0 } else { 15.0 };
        let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), controls::li_height(text_h, 23.0)));
        controls::list_item(app, ui, li);
        let id = Id::unique(("prompt", index));
        let send = a("send");
        let send_w = controls::button_width(ui, send);
        let remove = Rect::from_min_size(Pos2::new(li.right() - 9.0 - 22.0, li.center().y - 11.0), Vec2::splat(22.0));
        let edit = remove.translate(Vec2::new(-30.0, 0.0));
        let send_rect = Rect::from_min_size(Pos2::new(edit.left() - 8.0 - send_w, li.center().y - 11.5), Vec2::new(send_w, 23.0));
        let tx = li.left() + 9.0;
        draw::text(ui, tx, li.center().y - text_h / 2.0, 18.59375, name, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, Some(send_rect.left() - 8.0 - tx));
        draw::text(ui, tx, li.center().y - text_h / 2.0 + 18.59375, 15.0, small, sans(11.0, 400.0), th.fg_muted, Align2::LEFT_TOP, Some(send_rect.left() - 8.0 - tx));
        if controls::button(app, ui, send_rect, send, no_terminals, id.with("send")) {
            let target = terminals_of(&workspace).first().and_then(|term| term["id"].as_str().map(str::to_owned)).unwrap_or_default();
            app.settings_ui.panel.part.sending = Some(Prompter { text: prompt["text"].as_str().unwrap_or_default().to_owned(), target, error: None });
        }
        if controls::icon_button(app, ui, edit, Face::Char("✎"), false, &tc(app, "agents.edit", &[name]), id.with("edit")) {
            let scope = if prompt["workspaceId"].is_null() { "global" } else { "workspace" };
            app.settings_ui.panel.part.form = Some(Form { id: None, name: name.to_owned(), second: prompt["description"].as_str().unwrap_or_default().to_owned(),
                text: prompt["text"].as_str().unwrap_or_default().to_owned(), scope, original: Some(prompt.clone()) });
        }
        if controls::icon_button(app, ui, remove, Face::Icon("x", 11.0), false, &tc(app, "agents.remove", &[name]), id.with("remove")) {
            match done(app.store.call("savedPrompts.delete", vec![prompt.clone()]), "deleted") {
                Ok(answer) => {
                    app.settings_ui.panel.part.deleted = Some((answer["deletionId"].as_str().unwrap_or_default().to_owned(), name.to_owned()));
                    app.settings_ui.panel.part.answers.remove("savedPrompts.visible");
                }
                Err(error) => app.settings_ui.panel.part.problem = Some(error),
            }
        }
        y = li.bottom() + 4.0;
    }
    f.y = if y == top { top } else { y - 4.0 };
    let new = a("newPrompt");
    let top = f.item(23.0);
    if controls::button(app, ui, Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(controls::button_width(ui, new), 23.0)), new, workspace.is_none(), Id::unique("prompt-new")) {
        app.settings_ui.panel.part.form = Some(Form { scope: "global", ..Default::default() });
    }
    f.end();
}

/// The prompter dialog: sends a text into a terminal of the active workspace, as the person edits it here.
pub fn prompter(app: &mut App, ui: &mut egui::Ui, window: Rect) {
    let Some(mut state) = app.settings_ui.panel.part.sending.take() else { return };
    let a = texts(app, "agents");
    let failure = state.error.as_ref().map(|e| format!("{} {e}", a("sendFailed")));
    let failure_h = failure.as_ref().map_or(0.0, |_| 16.25 + 12.0);
    let h = 16.25 + 10.0 + (16.25 + 4.0 + 28.0 + 10.0) + (16.25 + 4.0 + controls::TEXTAREA_H + 10.0) + failure_h + 28.25;
    let mut keep = true;
    let closed = super::dialog(app, ui, window, 520.0, h, a("prompter"), "prompter", |app, ui, content| keep = prompter_body(app, ui, content, &mut state));
    if keep && !closed {
        app.settings_ui.panel.part.sending = Some(state);
    }
}

/// The form of the prompter; answers false when it is done (sent or cancelled).
fn prompter_body(app: &mut App, ui: &mut egui::Ui, content: Rect, state: &mut Prompter) -> bool {
    let a = texts(app, "agents");
    let workspace = workspace(app);
    let terminals = terminals_of(&workspace);
    let failure = state.error.as_ref().map(|e| format!("{} {e}", a("sendFailed")));
    let mut f = Flow::new(content.left(), content.right(), content.top() + 16.25 + 10.0);
    label(app, ui, &mut f, a("sendTo"));
    let options: Vec<(String, String)> = terminals.iter().map(|term| (term["id"].as_str().unwrap_or_default().to_owned(), term["name"].as_str().unwrap_or_default().to_owned())).collect();
    if let Out::Pick(v) = controls::select(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), 28.0)), &state.target, &options, false, Id::unique("prompter-target")) {
        state.target = v;
    }
    f.y += 28.0 + 10.0;
    label(app, ui, &mut f, a("promptText"));
    controls::textarea(app, ui, Rect::from_min_size(Pos2::new(f.left, f.y), Vec2::new(f.width(), controls::TEXTAREA_H)), &mut state.text, Id::unique("prompter-text"), 200000);
    f.y += controls::TEXTAREA_H + 10.0;
    if let Some(failure) = &failure {
        draw::text(ui, f.left, f.y, 16.25, failure, sans(12.0, 400.0), app.theme.destructive, Align2::LEFT_TOP, Some(f.width()));
        f.y += 16.25 + 12.0;
    }
    let can = !state.target.is_empty() && !state.text.trim().is_empty();
    let (cancelled, sent) = actions(app, ui, &mut f, a("cancel"), a("send"), can, "prompter");
    if cancelled {
        return false;
    }
    if sent {
        let id = workspace.as_ref().map_or(Value::Null, |w| w["id"].clone());
        let result = app.store.call("prompter.serialize", vec![id, json!([{ "kind": "text", "text": state.text }])])
            .and_then(|made| app.store.call("prompter.deliver", vec![json!(state.target), made["prompt"].clone(), made["segments"].clone()]));
        match result {
            Ok(_) => return false,
            Err(error) => state.error = Some(error),
        }
    }
    true
}

fn checkbox_list(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, items: &[(bool, String, String)], base: &str) -> Option<usize> {
    let top = f.open();
    let mut y = top;
    let mut picked = None;
    for (i, (on, name, small)) in items.iter().enumerate() {
        let text_h = 18.59375 + if small.is_empty() { 0.0 } else { 15.0 };
        let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), controls::li_height(text_h, 16.0)));
        controls::list_item(app, ui, li);
        let label = tc(app, "skills.enable", &[name]);
        let rect = Rect::from_min_size(Pos2::new(li.left() + 9.0, li.center().y - 8.0), Vec2::splat(16.0));
        if controls::checkbox(app, ui, rect, *on, false, Id::unique((base, i))) {
            picked = Some(i);
        }
        ui.interact(rect, Id::unique((base, i, "label")), Sense::hover()).on_hover_text(label);
        let tx = rect.right() + 8.0;
        draw::text(ui, tx, li.center().y - text_h / 2.0, 18.59375, name, sans(13.0, 400.0), app.theme.fg, Align2::LEFT_TOP, Some(li.right() - 9.0 - tx));
        draw::text(ui, tx, li.center().y - text_h / 2.0 + 18.59375, 15.0, small, sans(11.0, 400.0), app.theme.fg_muted, Align2::LEFT_TOP, Some(li.right() - 9.0 - tx));
        y = li.bottom() + 4.0;
    }
    f.y = if items.is_empty() { top } else { y - 4.0 };
    picked
}

/// Skills: which folders get the skill files of this app; the desktop says what it left alone.
fn skills(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let s = texts(app, "skills");
    let th = app.theme;
    let bases = app.store.state.preferences["skillBases"].as_array().cloned().unwrap_or_default();
    let report = answer(app, "skills.sync", vec![]);
    section(app, ui, f, None);
    controls::note(app, ui, f, s("body"), false, false);
    let items: Vec<(bool, String, String)> = bases.iter().map(|b| (b["enabled"] == true, b["label"].as_str().unwrap_or_default().to_owned(), b["path"].as_str().unwrap_or_default().to_owned())).collect();
    if let Some(i) = checkbox_list(app, ui, f, &items, "skill-base") {
        let next: Vec<Value> = bases.iter().enumerate().map(|(j, b)| if j == i { let mut b = b.clone(); b["enabled"] = json!(!items[i].0); b } else { b.clone() }).collect();
        // The preference is stored first; the desktop then makes the files follow it.
        if app.store.set_preferences(json!({ "skillBases": next })).is_ok() {
            app.settings_ui.panel.part.answers.remove("skills.sync");
        }
    }
    match &report {
        Err(problem) => controls::note(app, ui, f, &format!("{} {problem}", s("failed")), true, false),
        Ok(report) => {
            if let Some(refused) = report["refused"].as_str().filter(|r| !r.is_empty()) {
                controls::note(app, ui, f, &format!("{} {refused}", s("failed")), true, false);
            }
            let preserved = report["preserved"].as_array().cloned().unwrap_or_default();
            if !preserved.is_empty() {
                controls::note(app, ui, f, s("preserved"), false, false);
                // .ork-settings-paths: one 11 px mono line per file, a disc 14 px in.
                for file in &preserved {
                    let y = f.y;
                    draw::text(ui, f.left + 4.0, y, 13.0, "•", sans(11.0, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
                    f.y += controls::para(ui, f.left + 14.0, y, f.width() - 14.0, 13.0, file.as_str().unwrap_or_default(), mono(11.0), th.fg_muted).max(13.0);
                }
            }
        }
    }
    f.end();
    section(app, ui, f, Some(s("wsl")));
    controls::note(app, ui, f, s("wslBody"), false, true);
    f.end();
}

/// Accounts: no provider program runs here; the folder of the definitions is shown, never an account.
fn accounts(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let e = texts(app, "environments");
    section(app, ui, f, Some(e("accounts")));
    controls::note(app, ui, f, e("accountsBody"), false, true);
    match answer(app, "accounts.providers", vec![]) {
        Err(error) => controls::note(app, ui, f, &format!("{} {error}", e("registryFailed")), true, false),
        Ok(value) => {
            super::general::folder(app, ui, f, value["providersDirectory"].as_str().unwrap_or_default());
            let providers: Vec<&str> = value["providers"].as_array().map(|p| p.iter().filter_map(|p| p["id"].as_str()).collect()).unwrap_or_default();
            let text = if providers.is_empty() { e("noProviders").to_owned() } else { providers.join(", ") };
            controls::note(app, ui, f, &text, false, false);
        }
    }
    f.end();
}

/// Profiles: names only; no credential and no sign-in belongs to a profile.
fn profiles(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let p = texts(app, "profiles");
    let th = app.theme;
    let ask = |app: &mut App, method: &str, args: Vec<Value>| -> bool {
        match app.store.call(&format!("profiles.{method}"), args) {
            Ok(value) => {
                app.settings_ui.panel.part.answers.insert("profiles.list", Ok(value));
                app.settings_ui.panel.part.problem = None;
                true
            }
            Err(error) => {
                let code = ["duplicate-name", "last-profile", "unknown-profile"].into_iter().find(|c| error.contains(c)).map_or(error.clone(), str::to_owned);
                app.settings_ui.panel.part.problem = Some(code);
                false
            }
        }
    };
    if !app.settings_ui.panel.part.answers.contains_key("profiles.list") {
        app.settings_ui.panel.part.answers.insert("profiles.list", Ok(Value::Null));
        ask(app, "list", vec![]);
    }
    let state = app.settings_ui.panel.part.answers.get("profiles.list").and_then(|a| a.as_ref().ok()).cloned().unwrap_or(Value::Null);
    section(app, ui, f, Some(p("title")));
    controls::note(app, ui, f, p("body"), false, false);
    let list = state["profiles"].as_array().cloned().unwrap_or_default();
    let active = state["activeProfileId"].clone();
    let top = f.open();
    let mut y = top;
    for (i, profile) in list.iter().enumerate() {
        let name = profile["name"].as_str().unwrap_or_default();
        let pid = profile["id"].clone();
        let current = pid == active;
        let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), controls::li_height(if current { 33.59375 } else { 18.59375 }, 23.0)));
        let stroke = if current { th.accent } else { th.border };
        draw::rounded(ui, li, 8.0, Color32::TRANSPARENT, egui::Stroke::new(1.0, stroke));
        let id = Id::unique(("profile", i));
        let use_text = p("use");
        let use_w = controls::button_width(ui, use_text);
        let remove = Rect::from_min_size(Pos2::new(li.right() - 9.0 - 22.0, li.center().y - 11.0), Vec2::splat(22.0));
        let edit = remove.translate(Vec2::new(-30.0, 0.0));
        let use_rect = Rect::from_min_size(Pos2::new(edit.left() - 8.0 - use_w, li.center().y - 11.5), Vec2::new(use_w, 23.0));
        let tx = li.left() + 9.0;
        let renaming = app.settings_ui.panel.part.renaming.clone().filter(|(rid, _)| pid == rid.as_str());
        if let Some((rid, mut next)) = renaming {
            let rect = Rect::from_min_max(Pos2::new(tx, li.center().y - 13.0), Pos2::new(use_rect.left() - 8.0, li.center().y + 13.0));
            let response = controls::input(app, ui, rect, &mut next, "", id.with("rename"), 80);
            if response.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) && !next.trim().is_empty() {
                if ask(app, "rename", vec![json!(rid), json!(next.trim())]) {
                    app.settings_ui.panel.part.renaming = None;
                }
            } else {
                app.settings_ui.panel.part.renaming = Some((rid, next));
            }
        } else {
            let ty = li.center().y - if current { 16.8 } else { 9.3 };
            draw::text(ui, tx, ty, 18.59375, name, sans(13.0, 400.0), th.fg, Align2::LEFT_TOP, Some(use_rect.left() - 8.0 - tx));
            if current {
                draw::text(ui, tx, ty + 18.59375, 15.0, p("active"), sans(11.0, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
            }
        }
        if controls::button(app, ui, use_rect, use_text, current, id.with("use")) {
            ask(app, "select", vec![pid.clone()]);
        }
        if controls::icon_button(app, ui, edit, Face::Char("✎"), false, &tc(app, "profiles.rename", &[name]), id.with("edit")) {
            app.settings_ui.panel.part.renaming = Some((pid.as_str().unwrap_or_default().to_owned(), name.to_owned()));
        }
        if controls::icon_button(app, ui, remove, Face::Icon("x", 11.0), false, &tc(app, "profiles.remove", &[name]), id.with("remove")) {
            ask(app, "delete", vec![pid.clone()]);
        }
        y = li.bottom() + 4.0;
    }
    f.y = if list.is_empty() { top } else { y - 4.0 };
    if let Some(problem) = app.settings_ui.panel.part.problem.clone() {
        let key = format!("settings.profiles.problems.{problem}");
        let text = if ["duplicate-name", "last-profile", "unknown-profile"].contains(&problem.as_str()) { app.texts.get(&key).to_owned() } else { format!("{} {problem}", p("failed")) };
        controls::note(app, ui, f, &text, true, false);
    }
    // The create form: the name and the button, as `.ork-agents-filter`.
    let top = f.item(26.0);
    let create = p("create");
    let create_w = controls::button_width(ui, create);
    let mut name = app.settings_ui.panel.part.name.clone();
    let input = Rect::from_min_max(Pos2::new(f.left, top), Pos2::new(f.right - create_w - 8.0, top + 26.0));
    let response = controls::input(app, ui, input, &mut name, p("newName"), Id::unique("profile-new"), 80);
    let button = Rect::from_min_size(Pos2::new(f.right - create_w, top + 1.5), Vec2::new(create_w, 23.0));
    let clicked = controls::button(app, ui, button, create, name.trim().is_empty(), Id::unique("profile-create"));
    let entered = response.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter));
    if (clicked || entered) && !name.trim().is_empty() && ask(app, "create", vec![json!(name.trim())]) {
        name.clear();
    }
    app.settings_ui.panel.part.name = name;
    f.end();
}

/// usage.js `usageRows`: one row per provider that is on, each meter its own line; without fresh data a provider is
/// unknown and carries no number, and a share that is missing is unknown (None), never zero.
#[derive(Debug, PartialEq)]
pub struct UsageRow {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub known: bool,
    pub meters: Vec<(String, String, Vec<Option<i64>>)>,
}

pub fn usage_rows(state: &Value, plan: &str) -> Vec<UsageRow> {
    let Some(providers) = state["providers"].as_array().filter(|_| state["isEnabled"] == true) else { return vec![] };
    providers.iter().filter(|p| p["isEnabled"] != false).map(|p| {
        let known = p["phase"]["kind"] == "ready" && p["isStale"] != true && p["snapshot"]["meters"].is_array();
        let meters = if !known { vec![] } else {
            p["snapshot"]["meters"].as_array().unwrap().iter().map(|m| {
                let label = m["label"]["text"].as_str().map(str::to_owned).unwrap_or_else(|| match m["label"]["key"].as_str() {
                    Some("plan") => plan.to_owned(),
                    Some(key) => key.to_owned(),
                    None => m["id"].as_str().unwrap_or_default().to_owned(),
                });
                let windows = m["windows"].as_array().map(|w| w.iter().map(|w| w["usedFraction"].as_f64().filter(|v| v.is_finite()).map(|v| (v * 100.0).round() as i64)).collect()).unwrap_or_default();
                (m["id"].as_str().unwrap_or_default().to_owned(), label, windows)
            }).collect()
        };
        UsageRow { id: p["id"].as_str().unwrap_or_default().to_owned(), name: p["name"].as_str().or(p["id"].as_str()).unwrap_or_default().to_owned(),
            color: p["colorHex"].as_str().map(str::to_owned), known, meters }
    }).collect()
}

/// The state of usage as the core last sent it, asked once per switch of the preference.
fn usage_state(app: &mut App, enabled: bool) -> Value {
    if app.settings_ui.usage.as_ref().map(|(on, _)| *on) != Some(enabled) {
        let state = app.store.call("agentUsage.getState", vec![]).unwrap_or(Value::Null);
        app.settings_ui.usage = Some((enabled, state));
    }
    app.settings_ui.usage.as_ref().map(|(_, s)| s.clone()).unwrap_or(Value::Null)
}

/// `<UsageView>`: one line per meter of each provider. Answers the height drawn from `top`, 0 when usage is off. Own
/// (owner request 2026-11-19, BUGS #91): the sidebar's compact form is gone; the limits live in the canvas's corner.
fn usage_view(app: &mut App, ui: &egui::Ui, left: f32, right: f32, top: f32) -> f32 {
    let enabled = app.store.state.preferences["agentUsageEnabled"] == true;
    let state = usage_state(app, enabled);
    if !enabled {
        return 0.0;
    }
    let th = app.theme;
    let rows = usage_rows(&state, t(app, "usage.plan"));
    let unknown = t(app, "usage.unknown");
    let (size, line) = (12.0, 16.25);
    let x0 = left;
    let mut y = top;
    for row in &rows {
        let mut x = x0;
        // Pieces of the line, wrapped as `flex-wrap` does: 10 apart, 4 between lines.
        let put = |w: f32, x: &mut f32, y: &mut f32| {
            if *x > x0 && *x + w > right {
                *x = x0;
                *y += line + 4.0;
            }
            let at = Pos2::new(*x, *y);
            *x += w + 10.0;
            at
        };
        let name_font = sans(size, 600.0);
        let at = put(8.0 + 6.0 + draw::width(ui, &row.name, name_font), &mut x, &mut y);
        let dot = row.color.as_deref().and_then(draw::css_color).unwrap_or(th.fg_muted);
        ui.painter().circle_filled(Pos2::new(at.x + 4.0, at.y + line / 2.0), 4.0, dot);
        draw::text(ui, at.x + 14.0, at.y, line, &row.name, name_font, th.fg, Align2::LEFT_TOP, None);
        if !row.known {
            let at = put(draw::width(ui, unknown, sans(size, 400.0)), &mut x, &mut y);
            draw::text(ui, at.x, at.y, line, unknown, sans(size, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
        }
        for (_, label, windows) in &row.meters {
            let values: Vec<(String, bool)> = if windows.is_empty() { vec![(unknown.to_owned(), false)] } else {
                windows.iter().map(|w| w.map_or((unknown.to_owned(), false), |p| (format!("{p}%"), true))).collect()
            };
            let widths: Vec<f32> = values.iter().map(|(v, known)| draw::width(ui, v, if *known { mono(11.0) } else { sans(size, 400.0) })).collect();
            let w = draw::width(ui, label, sans(size, 400.0)) + widths.iter().map(|w| w + 5.0).sum::<f32>();
            let at = put(w, &mut x, &mut y);
            let mut mx = at.x + draw::text(ui, at.x, at.y, line, label, sans(size, 400.0), th.fg_muted, Align2::LEFT_TOP, None) + 5.0;
            for ((v, known), w) in values.iter().zip(widths) {
                if *known {
                    draw::text(ui, mx, at.y, line, v, mono(11.0), th.fg, Align2::LEFT_TOP, None);
                } else {
                    draw::text(ui, mx, at.y, line, v, sans(size, 400.0), th.fg_muted, Align2::LEFT_TOP, None);
                }
                mx += w + 5.0;
            }
        }
        y += line + 6.0;
    }
    if rows.is_empty() { 0.0 } else { y - 6.0 - top }
}

fn usage(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let u = texts(app, "usage");
    let preference = app.store.state.preferences["agentUsageEnabled"] == true;
    let state = usage_state(app, preference);
    let (enabled, nothing) = crate::usage::switch(preference, &state);
    section(app, ui, f, Some(u("title")));
    let hint = if nothing { u("nothing") } else { u("enableHint") };
    if let Some(Out::Toggle(on)) = row(app, ui, f, u("enable"), Some(hint), false, vec![Ctl::Switch { on: enabled, disabled: nothing }]).pop() {
        set(app, json!({ "agentUsageEnabled": on }));
    }
    if enabled {
        let top = f.open();
        f.y = top + usage_view(app, ui, f.left, f.right, top);
        let refresh = u("refresh");
        let top = f.item(23.0);
        if controls::button(app, ui, Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(controls::button_width(ui, refresh), 23.0)), refresh, false, Id::unique("usage-refresh")) {
            app.settings_ui.panel.part.problem = app.store.call("agentUsage.refreshAll", vec![]).err();
        }
        if let Some(problem) = app.settings_ui.panel.part.problem.clone() {
            controls::note(app, ui, f, &format!("{} {problem}", u("failed")), true, false);
        }
    }
    f.end();
}

#[cfg(test)]
mod tests {
    use super::*;
    // ui/src/usage.test.cjs
    fn window(used: Value) -> Value {
        json!({ "usedFraction": used, "resetsAt": null, "durationSeconds": 300 })
    }
    fn provider(id: &str, name: &str, color: Value, fields: Value) -> Value {
        let mut p = json!({ "id": id, "name": name, "colorHex": color, "isEnabled": true, "isStale": false, "phase": { "kind": "ready" }, "snapshot": null });
        for (k, v) in fields.as_object().unwrap() {
            p[k] = v.clone();
        }
        p
    }
    fn codex() -> Value {
        provider("codex", "Codex", json!("#22C55E"), json!({ "snapshot": { "meters": [{ "id": "codex", "label": { "key": "plan" }, "windows": [window(json!(0.37)), window(json!(0.19))] }] } }))
    }
    fn claude() -> Value {
        provider("claude", "Claude Code", json!("#F97316"), json!({ "snapshot": { "meters": [
            { "id": "claude", "label": { "text": "Todos os modelos" }, "windows": [window(json!(0.8))] },
            { "id": "claude-fable", "label": { "text": "Fable" }, "windows": [window(json!(0.62))] }] } }))
    }

    #[test]
    fn each_provider_keeps_its_colour_and_numbers() {
        let rows = usage_rows(&json!({ "isEnabled": true, "providers": [codex(), claude()] }), "Plano");
        assert_eq!(rows[0], UsageRow { id: "codex".into(), name: "Codex".into(), color: Some("#22C55E".into()), known: true, meters: vec![("codex".into(), "Plano".into(), vec![Some(37), Some(19)])] });
        assert_eq!(rows[1].meters, vec![("claude".into(), "Todos os modelos".into(), vec![Some(80)]), ("claude-fable".into(), "Fable".into(), vec![Some(62)])]);
    }

    #[test]
    fn missing_failed_or_stale_data_is_unknown() {
        let mut stale = claude();
        stale["id"] = json!("stale");
        stale["isStale"] = json!(true);
        let rows = usage_rows(&json!({ "isEnabled": true, "providers": [
            provider("codex", "Codex", json!("#22C55E"), json!({ "phase": { "kind": "waiting" } })),
            provider("claude", "Claude Code", json!("#F97316"), json!({ "phase": { "kind": "failed", "error": { "message": "x" } } })),
            stale,
            provider("partial", "Partial", Value::Null, json!({ "snapshot": { "meters": [{ "id": "m", "label": { "text": "M" }, "windows": [window(Value::Null), window(json!(0))] }] } }))] }), "Plan");
        assert!(rows[..3].iter().all(|r| !r.known && r.meters.is_empty()));
        assert_eq!(rows[3].meters[0].2, vec![None, Some(0)]);
    }

    #[test]
    fn usage_off_shows_nothing() {
        assert!(usage_rows(&json!({ "isEnabled": false, "providers": [codex()] }), "Plan").is_empty());
        assert!(usage_rows(&Value::Null, "Plan").is_empty());
        let mut off = codex();
        off["isEnabled"] = json!(false);
        let ids: Vec<String> = usage_rows(&json!({ "isEnabled": true, "providers": [off, claude()] }), "Plan").into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["claude"]);
    }

    #[test]
    fn a_list_shows_its_scope_and_query() {
        let global = json!({ "name": "Reviewer", "description": "reads diffs", "workspaceId": null });
        let local = json!({ "name": "Builder", "workspaceId": "w" });
        assert!(shown(&global, "", "all", None));
        assert!(shown(&global, " DIFFS ", "global", Some("w")));
        assert!(!shown(&local, "", "global", Some("w")));
        assert!(shown(&local, "build", "workspace", Some("w")));
        assert!(!shown(&local, "", "workspace", None));
        assert!(!shown(&global, "", "workspace", Some("w")));
    }
}
