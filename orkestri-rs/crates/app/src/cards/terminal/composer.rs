// Own (owner request 2026-11-18): what the prompt composer of the Electron page left out ("Attaching a file and mentioning
// with @ are not available in this app yet", TerminalCard.jsx): `@` suggests the agents and notes linked to the terminal,
// the clip picks files, and a pasted or dropped image, file or long text becomes an attachment. Everything goes out
// through the same prompter.serialize segments the core already serializes (agent, note, file, image, text).
use crate::App;
use crate::draw::{self, sans};
use eframe::egui::{self, Align2, Color32, Event, Id, Key, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::{Value, json};

/// One attachment of a draft: a file or a picture (its path), or a long pasted text (the text itself).
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub kind: &'static str,
    pub value: String,
}

pub(crate) const IMAGES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

// Own (owner request 2026-11-23, BUGS #160): a picture sits in the text where it was put, not over it. The draft holds
// one private-use character per picture (U+E000 + its index in the attachments); the field draws it as the picture's
// thumbnail, and deleting it drops the picture (its attachment becomes "gone": the indices of the others stay).
const MARK: u32 = 0xE000;

pub fn mark(i: usize) -> char {
    char::from_u32(MARK + i as u32).unwrap_or('\u{FFFD}')
}

/// The attachment a character of the draft stands for.
pub fn marked(c: char) -> Option<usize> {
    (MARK..0xF900).contains(&(c as u32)).then(|| (c as u32 - MARK) as usize)
}

pub fn attachment_of(path: &str) -> Attachment {
    let ext = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    Attachment { kind: if IMAGES.contains(&ext.as_str()) { "image" } else { "file" }, value: path.to_owned() }
}

/// A paste this long goes in as an attachment instead of filling the field.
pub fn long(text: &str) -> bool {
    // A paste of 864 characters already makes a chip (the owner's reference).
    text.lines().count() > 5 || text.chars().count() > 500
}

/// One thing linked to the terminal, as `orkestri list` names it (owner report 58, 2026-11-19): its name, how a message
/// refers to it ("agent", "note", "portal" or "item"), the glyph the menu draws and that glyph's colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    pub kind: &'static str,
    pub glyph: &'static str,
    pub color: Option<Color32>,
    /// Own (BUGS #113): what links it, for the canvas to light: its card (a terminal's own id), or the link's own id.
    pub id: String,
    /// Own (BUGS #611): a cell, the name of its notebook (listed under it when its arrow is opened).
    pub inside: Option<String>,
}

/// The things `reach` (the answer of `orkestri list` for a terminal: facade.rs `list_reachable`) names, in its order:
/// the linked terminals with the glyph and colour of their card's header, then the notes, the portals and every other
/// linked thing (`links`: texts, files, file trees, groups, drawings, regions, other cards), each with its kind's glyph.
/// The names are the core's, distinct from one another (facade.rs `distinct`): what is inserted is what `ask`/`see` read.
pub fn targets_of(reach: &Value, ws: &Value, preferences: &Value) -> Vec<Target> {
    let nodes = ws["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let list = |k: &str| reach[k].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |v: &Value| v["name"].as_str().unwrap_or_default().to_owned();
    let id = |v: &Value| v["id"].as_str().unwrap_or_default().to_owned();
    let terminal = |id: &Value| nodes.iter().find(|n| n["content"]["terminal"]["id"] == *id || n["id"] == *id).map(|n| &n["content"]["terminal"]);
    let mut out = vec![];
    for t in list("terminals") {
        let (glyph, color) = terminal(&t["id"]).map_or(("terminal-window", None), |t| (super::glyph_of(t, preferences), super::tint(t)));
        out.push(Target { name: name(t), kind: "agent", glyph, color, id: id(t), inside: None });
    }
    for n in list("notes") {
        out.push(Target { name: name(n), kind: "note", glyph: "scroll", color: Some(YELLOW), id: id(n), inside: None });
    }
    for p in list("portals") {
        out.push(Target { name: name(p), kind: "portal", glyph: "globe", color: Some(BLUE), id: id(p), inside: None });
    }
    for l in list("links") {
        let node = nodes.iter().find(|n| n["id"] == l["target"]);
        // Own (owner request 2026-11-19, BUGS #61): a group by its own name and the symbol of its label on the canvas (the
        // dashed square, in the group's colour when it has one), mentioned as a group: `ask`/`see` reach it as a whole.
        if l["kind"] == "group" {
            let tint = ws["groups"].as_array().into_iter().flatten().find(|g| g["id"] == l["target"]).and_then(|g| g["colorHex"].as_str()).and_then(draw::css_color);
            out.push(Target { name: name(l), kind: "group", glyph: "square-dashed", color: tint, id: id(l), inside: None });
            continue;
        }
        let (glyph, color) = match l["kind"].as_str().unwrap_or_default() {
            "text" => ("type", None),
            "fileTree" => ("folder", None), // Own (BUGS #247): the tool bar's glyph
            "file" => {
                let shown = node.map_or(String::new(), |n| n["content"]["file"]["displayName"].as_str().unwrap_or_default().to_lowercase());
                (if IMAGES.iter().any(|e| shown.ends_with(&format!(".{e}"))) { "image" } else { "file" }, None)
            }
            "terminal" => node.map_or(("terminal-window", None), |n| (super::glyph_of(&n["content"]["terminal"], preferences), super::tint(&n["content"]["terminal"]))),
            "portal" => ("globe", Some(BLUE)),
            "note" => ("scroll", Some(YELLOW)),
            "drawing" => ("pencil", None),
            "region" => ("square-dashed", None),
            "cell" => ("notebook-tabs", None), // Own (BUGS #75): a notebook cell
            "notebook" => ("notebook-tabs", None), // Own (BUGS #600): a notebook, once for all its cells
            "board" => ("pencil", None), // Own (BUGS #116, #247): a drawing board, the draw tool's glyph
            // Own (owner request 2026-11-25, BUGS #247): any other card (Tarefas, Checklist, Git, Bot…) with its tool bar glyph.
            _ => node.map_or(("square-stack", None), |n| (crate::canvas::glyph_of(n, preferences), None)),
        };
        out.push(Target { name: name(l), kind: "item", glyph, color, id: id(l), inside: None });
        // Own (owner request 2026-12-17, BUGS #611): "no @ o notebook e cada célula, dentro do notebook pra não poluir":
        // its cells, under it.
        if l["kind"] == "notebook" {
            for cell in l["members"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                out.push(Target { name: cell.to_owned(), kind: "item", glyph: "notebook-tabs", color: None, id: id(l), inside: Some(name(l)) });
            }
        }
    }
    out.retain(|t| !t.name.trim().is_empty());
    out
}

/// What `@` can name from terminal `terminal_id` of workspace `workspace`: `targets_of` the core's answer, asked again
/// 2 s after it was last asked.
pub fn targets(app: &mut App, workspace: &str, terminal_id: &str) -> Vec<Target> {
    if let Some(reach) = crate::coop::targets(terminal_id) {
        let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned().unwrap_or(Value::Null);
        return targets_of(&reach, &ws, &app.store.state.preferences);
    }
    let stale = app.terminals.composer.reach.as_ref().is_none_or(|(id, at, _)| id != terminal_id || at.elapsed().as_secs_f32() >= 2.0);
    if stale {
        let reach = app.store.call("composer.targets", vec![json!(terminal_id)]).unwrap_or(Value::Null);
        app.terminals.composer.reach = Some((terminal_id.to_owned(), std::time::Instant::now(), reach));
    }
    let reach = app.terminals.composer.reach.as_ref().map(|r| r.2.clone()).unwrap_or(Value::Null);
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).cloned().unwrap_or(Value::Null);
    targets_of(&reach, &ws, &app.store.state.preferences)
}

/// The `@word` being typed before char `cursor`: (char index of the `@`, the word so far).
pub fn query(text: &str, cursor: usize) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    let at = chars.iter().rposition(|c| *c == '@')?;
    let word: String = chars[at + 1..].iter().collect();
    let starts_word = at == 0 || chars[at - 1].is_whitespace();
    (starts_word && !word.chars().any(char::is_whitespace)).then_some((at, word))
}

/// The segments of prompter.serialize: the text with each `@Name` of a target as its mention and each picture where it
/// sits, then the other attachments.
pub fn segments(text: &str, targets: &[(String, &'static str)], attachments: &[Attachment]) -> Vec<Value> {
    let mut by_length: Vec<&(String, &str)> = targets.iter().collect();
    by_length.sort_by_key(|t| std::cmp::Reverse(t.0.len()));
    let (mut out, mut plain, mut before) = (vec![], String::new(), None::<char>);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let starts_word = before.is_none_or(char::is_whitespace);
        before = Some(c);
        let named = (c == '@' && starts_word).then(|| by_length.iter().find(|(name, _)| {
            rest[1..].starts_with(name.as_str()) && rest[1 + name.len()..].chars().next().is_none_or(|n| !n.is_alphanumeric() && n != '_' && n != '-')
        })).flatten();
        match named {
            Some((name, kind)) => {
                if !plain.is_empty() {
                    out.push(json!({ "kind": "text", "text": std::mem::take(&mut plain) }));
                }
                // "Nova Nota" / "Novo Portal": a request to the terminal's agent to make one (bug 48).
                out.push(if matches!(*kind, "newNote" | "newPortal") { json!({ "kind": kind }) } else { json!({ "kind": kind, "name": name }) });
                rest = &rest[1 + name.len()..];
            }
            None => {
                // Own (owner request 2026-11-24): every attachment goes where its character sits in the text.
                match marked(c).map(|i| attachments.get(i).filter(|a| a.kind != "gone")) {
                    Some(Some(a)) => {
                        if !plain.is_empty() {
                            out.push(json!({ "kind": "text", "text": std::mem::take(&mut plain) }));
                        }
                        out.push(if a.kind == "text" { json!({ "kind": "text", "text": a.value }) } else { json!({ "kind": a.kind, "path": a.value }) });
                    }
                    Some(None) => {}
                    None => plain.push(c),
                }
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push(json!({ "kind": "text", "text": plain }));
    }
    out
}

/// What the composer of terminal `id` keeps between frames besides its draft.
#[derive(Default)]
pub struct State {
    pub attachments: std::collections::HashMap<String, Vec<Attachment>>,
    /// The `@` menu shown: the char index of its `@` and the row that is lit (an index into the rows that act).
    mention: Option<(usize, usize)>,
    /// The `@` whose menu was closed (Esc, a press elsewhere): it stays closed while that word is typed.
    closed: Option<usize>,
    /// The terminal the files being picked are for.
    picking: Option<String>,
    /// Ctrl+V was down last frame (a copied file comes with no paste event: its press is watched here).
    paste_down: bool,
    /// The core's answer of what is linked to a terminal (`targets`): the terminal, when it was asked, the answer.
    reach: Option<(String, std::time::Instant, Value)>,
    /// Pictures of image attachments, by path (None: not readable).
    pictures: std::collections::HashMap<String, Option<(egui::TextureHandle, Vec2)>>,
    /// The chip shown over the composer (terminal, attachment), and the last one shown (it fades out).
    preview: Option<(String, usize)>,
    preview_last: Option<(String, usize)>,
    /// When each picture went into the text (terminal, attachment): it grows in from there.
    born: std::collections::HashMap<(String, usize), std::time::Instant>,
    /// The pictures sent to each terminal, in order: Claude Code shows the n-th as `[Image #n]`.
    pub sent: std::collections::HashMap<String, Vec<String>>,
    /// The picture shown over a terminal (terminal, path) after a Ctrl+click on its name there.
    pub viewing: Option<(String, String)>,
    /// Own (BUGS #465): the skills of the `/` menu, read again 30 s after: (agent and folder, when, the skills).
    skills: Option<(String, std::time::Instant, Vec<super::skills::Skill>)>,
    /// Own (BUGS #519): the responsibility taken in the `@` menu: the char index of its `@`, the responsibility.
    role: Option<(usize, usize)>,
    /// Own (BUGS #611): the notebook of the `@` menus whose cells are shown under it.
    pub(super) unfolded: Option<String>,
}

/// Own (BUGS #160): the picture a Ctrl+click at char `at` of a terminal's `line` names: `[Image #n]` (the n-th of
/// `sent`), or a path to a picture, quoted or between spaces.
pub fn picture_named(line: &str, at: usize, sent: &[String]) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let at = at.min(chars.len().checked_sub(1)?);
    if let Some(s) = chars[..=at].iter().rposition(|c| *c == '[') {
        let rest: String = chars[s..].iter().collect();
        if let Some(n) = rest.strip_prefix("[Image #").and_then(|r| r.split(']').next()).and_then(|n| n.parse::<usize>().ok())
            && s + format!("[Image #{n}]").len() > at
        {
            return sent.get(n.checked_sub(1)?).cloned();
        }
    }
    // Between quotes when the press is inside a pair of them, else between spaces.
    let quoted = ['\'', '"'].iter().find_map(|q| {
        let open = chars[..=at].iter().rposition(|c| c == q)?;
        let close = open + 1 + chars[open + 1..].iter().position(|c| c == q)?;
        (close >= at && chars[..open].iter().filter(|c| *c == q).count() % 2 == 0).then(|| chars[open + 1..close].iter().collect::<String>())
    });
    let word = quoted.unwrap_or_else(|| {
        let from = chars[..=at].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        let to = chars[at..].iter().position(|c| c.is_whitespace()).map_or(chars.len(), |i| at + i);
        chars[from..to.max(from)].iter().collect::<String>().trim_matches(|c: char| "'\"()[]<>,;".contains(c)).trim_end_matches(['.', ':']).to_owned()
    });
    let ext = word.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    (IMAGES.contains(&ext.as_str()) && word.contains(['\\', '/'])).then_some(word)
}

/// The picture of terminal `id` a Ctrl+click asked for, over its `screen`, fading in; a press anywhere or Esc closes it.
pub fn viewer(app: &mut App, ui: &egui::Ui, id: &str, screen: Rect) {
    let anim_id = Id::NULL.with(("terminal-picture", id));
    let shown = app.terminals.composer.viewing.as_ref().is_some_and(|v| v.0 == id);
    let open = ui.ctx().animate_bool_with_time_and_easing(anim_id, shown, crate::ui::motion::DURATION, crate::ui::motion::ease);
    if !shown || open <= 0.0 {
        return;
    }
    let path = app.terminals.composer.viewing.clone().map(|v| v.1).unwrap_or_default();
    let Some((tex, size)) = picture(app, ui, &path) else {
        app.terminals.composer.viewing = None;
        return;
    };
    let room = screen.size() * 0.9;
    let fit = size * (room.x / size.x).min(room.y / size.y).min(1.0);
    let rect = Rect::from_center_size(screen.center(), fit * (0.96 + 0.04 * open));
    egui::Area::new(anim_id).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        let _ = ui.interact(rect, anim_id.with("paper"), Sense::click());
        let painter = ui.painter();
        painter.rect(rect.expand(5.33), draw::radius_of(12.0), app.theme.bg.gamma_multiply(open), Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3a, 0x3d).gamma_multiply(open)), egui::StrokeKind::Inside);
        painter.add(egui::epaint::RectShape::filled(rect, draw::radius_of(8.0), Color32::WHITE.gamma_multiply(open)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
    });
    // The press that opened it is over: the next one, or Esc, closes it.
    let pressed = ui.input(|i| i.pointer.any_pressed()) && open >= 1.0;
    if pressed || ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        app.terminals.composer.viewing = None;
    }
    if open < 1.0 {
        ui.ctx().request_repaint();
    }
}

/// What a row of the `@` menu does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    Mention(usize),
    Prompts,
    File,
    Note,
    Portal,
    /// The app's notifications (notifications.rs).
    Notifications,
    /// Own (BUGS #199): tells the agent it may drive this computer (`orkestri computer`).
    Computer,
    /// Own (owner request 2026-11-24, BUGS #235): makes a card of this kind beside the terminal, linked, and mentions it.
    Create(&'static str),
    /// Own (owner request 2026-11-30, BUGS #425): app `n` of the extensions' window apps (`extensions::usable`) in a card
    /// beside the terminal, linked, and its mention.
    App(usize),
    /// Own (BUGS #425: "de maneira resumida pra não ficar gigante"): a long section folded into one row while no word is
    /// typed; taking it types the word that shows the section (0: Criar, 1: Usar).
    More(u8),
    /// A feature this version does not have: drawn as the others, faded, "(Indisponível)".
    Unavailable,
    /// Own (BUGS #465): skill `n` of the `/` menu.
    Skill(usize),
    /// Own (owner request 2026-12-08, BUGS #519): responsibility `n` of `Roles`: the menu then lists the agents to start it with.
    Role(usize),
    /// Own (BUGS #519): agent preset `n` of `Roles` for the responsibility taken: its terminal beside this one, linked.
    RoleWith(usize),
    /// Own (BUGS #611): the arrow of notebook target `n`: its cells shown under it, or put away.
    Unfold(usize),
}

/// Own (owner request 2026-12-08, BUGS #519): the responsibilities of a workspace for the `@` menu, the agent presets one
/// starts with (the Shell's left out) and the one taken, if one was.
#[derive(Default)]
pub(super) struct Roles {
    list: Vec<Value>,
    presets: Vec<Value>,
    picked: Option<usize>,
    /// Own (BUGS #611): the notebook whose cells are shown (`composer::State::unfolded`).
    unfolded: Option<String>,
}

impl Roles {
    pub(super) fn of(app: &App, workspace: &str, picked: Option<usize>) -> Self {
        let preferences = &app.store.state.preferences;
        let all = |k: &str| preferences[k].as_array().cloned().unwrap_or_default();
        // Own (BUGS #673): in a workspace of another computer, that one's and then this one's.
        let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace).unwrap_or(&Value::Null);
        let list = crate::coop::roles::offered(ws, &preferences["rolePresets"]);
        let presets = all("agentPresets").into_iter()
            .filter(|p| p["isActive"] != false && super::dialog::agent_of(p["command"].as_str().unwrap_or_default()) != "genericShell").collect();
        Roles { list, presets, picked, unfolded: app.terminals.composer.unfolded.clone() }
    }
}

/// Own (BUGS #519): a terminal of the responsibility taken in `roles`, running agent preset `n`, beside terminal `host`
/// (its node or terminal id) in its folder and linked to it; the responsibility is assigned once the card exists. Its name.
pub(super) fn role_linked(app: &mut App, workspace: &str, host: &str, roles: &Roles, n: usize) -> Option<String> {
    let (role, preset) = (roles.list.get(roles.picked?)?, roles.presets.get(n)?);
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace)?;
    let folder = super::nodes(ws).find(|n| n["id"] == host || n["content"]["terminal"]["id"] == host).map(|n| n["content"]["terminal"]["workingDirectory"].clone());
    let command = preset["command"].as_str().unwrap_or_default();
    let agent = preset["agentType"].as_str().unwrap_or_else(|| super::dialog::agent_of(command));
    let fields = json!({ "name": role["name"], "command": command, "agentType": agent, "icon": preset["icon"], "color": preset["color"], "workingDirectory": folder });
    // Before it is made: its size is its responsibility's (`terminal::create`). Then under the name the card got.
    let id = role["id"].as_str()?.to_owned();
    app.terminals.pending_role = Some((role["name"].as_str().unwrap_or_default().to_owned(), id.clone()));
    let name = crate::cards::create_beside(app, workspace, host, "terminal", &fields);
    app.terminals.pending_role = name.clone().map(|name| (name, id));
    name
}

/// One row of the `@` menu: a section heading (`act` None) or an entry with its glyph and the glyph's colour.
pub(super) struct Row {
    pub(super) label: String,
    glyph: &'static str,
    color: Option<Color32>,
    pub(super) act: Option<Act>,
    /// Own (BUGS #611): a notebook's arrow (open or not), and a row inside one (drawn further in).
    fold: Option<bool>,
    inner: bool,
}

// The `@` menu as the owner's reference picture draws it (150 %, divided by 1.5
// here): headings of 24 (10/600), rows of 27.33, the lit row inset 4.67 with corners of 6, glyphs of 13 at 12.1, labels of 13 at
// 29. The glyph colours are the ones measured on that picture.
const HEADING_H: f32 = 24.0;
const ROW_H: f32 = 27.33;
const INSET: f32 = 4.67;
const YELLOW: Color32 = Color32::from_rgb(0xcf, 0xa7, 0x00);
const BLUE: Color32 = Color32::from_rgb(0x57, 0xab, 0xe8);
const ORANGE: Color32 = Color32::from_rgb(0xed, 0x4d, 0x1d);
const GREEN: Color32 = Color32::from_rgb(0x62, 0xc4, 0x57);

/// Own (BUGS #199): what "Usar computador" puts in the message.
pub(super) const COMPUTER: &str = "(você pode usar este computador: `orkestri computer screenshot` mostra a tela, depois click, type, key, focus) ";

/// The rows for the word typed after `@`: the connections, CONTEXTO and AÇÕES, each heading kept only over a row shown
/// (`portals`: the portals module is on). Also the picker of a terminal's own input (mention.rs, BUGS #129).
/// Own (BUGS #235): the cards "Criar …" of the `@` menu makes, with their glyph.
pub(super) const CREATABLE: [(&str, &str); 10] = [("tasks", "square-kanban"), ("checklist", "list-checks"), ("calendar", "calendar"), ("device", "smartphone"),
    ("git", "git-branch"), ("apiClient", "send"), ("imageFlow", "image"), ("bot", "messages-square"),
    ("board", "pencil"), ("sketch", "shapes")]; // Own (BUGS #248): a drawing board of Orkestri's own; Diff is inside Git (BUGS #245)

#[cfg(test)] // only the tests reach it (the `@` menu of a window card checks it gives the composer's rows)
pub(super) fn rows(x: crate::texts::Texts, portals: bool, targets: &[Target], word: &str) -> Vec<Row> {
    rows_with(x, portals, targets, word, &[], &[], &Roles::default())
}

/// The rows, with "Criar …" for each kind of `creatable` (the modules on) and "Usar …" for each of `apps` (name, glyph).
/// Own (BUGS #519): with a responsibility taken, only its heading and the agents to start it with.
pub(super) fn rows_with(x: crate::texts::Texts, portals: bool, targets: &[Target], word: &str, creatable: &[&'static str], apps: &[(String, &'static str)], roles: &Roles) -> Vec<Row> {
    let row = |label: &str, glyph, color, act| Row { label: label.to_owned(), glyph, color, act: Some(act), fold: None, inner: false };
    if let Some(role) = roles.picked.and_then(|i| roles.list.get(i)) {
        let head = Row { label: role["name"].as_str().unwrap_or_default().to_owned(), glyph: "", color: None, act: None, fold: None, inner: false };
        let none = Value::Null;
        let agents = roles.presets.iter().enumerate().map(|(i, p)| row(p["name"].as_str().unwrap_or_default(), super::glyph_of(p, &none), super::tint(p), Act::RoleWith(i)));
        return std::iter::once(head).chain(agents).collect();
    }
    // TERMINAIS: each linked terminal by its own name, its glyph in its colour (as its card's header draws them); CONEXÕES:
    // everything else linked to it, each with its kind's glyph (owner report 58, 2026-11-19).
    // BUGS #611: a notebook's cells only under its opened arrow, or when a word finds them.
    let linked = |agents: bool| targets.iter().enumerate().filter(|(_, t)| (t.kind == "agent") == agents)
        .filter(|(_, t)| t.inside.as_ref().is_none_or(|n| !word.is_empty() || roles.unfolded.as_ref() == Some(n)))
        .map(|(i, t)| {
            let mut r = row(&t.name, t.glyph, t.color, Act::Mention(i));
            r.inner = t.inside.is_some();
            r.fold = targets.iter().any(|c| c.inside.as_ref() == Some(&t.name)).then(|| roles.unfolded.as_ref() == Some(&t.name));
            r
        }).collect();
    let sections: Vec<(&str, Vec<Row>)> = vec![
        ("mention.terminals", linked(true)),
        ("mention.connections", linked(false)),
        ("mention.context", vec![row(x.get("mention.prompts"), "file-text", None, Act::Prompts), row(x.get("mention.file"), "file-text", None, Act::File)]),
        ("mention.actions", vec![
            row(x.get("mention.note"), "scroll", Some(YELLOW), Act::Note),
            row(x.get("mention.portal"), "globe", Some(BLUE), Act::Portal),
            row(x.get("mention.notifications"), "bell-dot", Some(ORANGE), Act::Notifications),
            row(x.get("mention.computer"), "mouse-pointer-click", Some(GREEN), Act::Computer),
        ]),
        ("mention.roles", roles.list.iter().enumerate().map(|(i, r)| {
            row(r["name"].as_str().unwrap_or_default(), super::dialog::symbol_glyph(&r["icon"]).unwrap_or("contact"), super::tint(r), Act::Role(i))
        }).collect()),
        ("mention.create", CREATABLE.iter().filter(|(k, _)| creatable.contains(k)).map(|(k, glyph)| {
            row(&format!("{} {}", x.get("mention.createOne"), x.get(&format!("modules.{k}"))), glyph, None, Act::Create(k))
        }).collect()),
        ("mention.apps", apps.iter().enumerate().map(|(i, (name, glyph))| row(&format!("{} {name}", x.get("mention.useOne")), glyph, None, Act::App(i))).collect()),
    ];
    // BUGS #425: past three rows, Criar and Usar are one row each until a word is typed.
    let sections: Vec<(&str, Vec<Row>)> = sections.into_iter().map(|(heading, items)| match heading {
        "mention.create" | "mention.apps" if word.is_empty() && items.len() > 3 => {
            let (key, n, glyph) = if heading == "mention.create" { ("mention.createOne", 0, "plus") } else { ("mention.useOne", 1, "box") };
            (heading, vec![row(&format!("{}…", x.get(key)), glyph, None, Act::More(n))])
        }
        _ => (heading, items),
    }).collect();
    let word = word.to_lowercase();
    // BUGS #625: the cells of an opened notebook the word finds show with it, whatever their names.
    let of_open = |r: &Row| matches!(r.act, Some(Act::Mention(i)) if targets[i].inside.as_ref().is_some_and(|n| roles.unfolded.as_ref() == Some(n) && n.to_lowercase().contains(&word)));
    let mut out = vec![];
    for (heading, items) in sections {
        // modules: no Novo Portal while the portals are off.
        let kept: Vec<Row> = items.into_iter().filter(|r| (r.label.to_lowercase().contains(&word) || of_open(r)) && (portals || !matches!(r.act, Some(Act::Portal)))).collect();
        if !kept.is_empty() {
            out.push(Row { label: x.get(heading).to_owned(), glyph: "", color: None, act: None, fold: None, inner: false });
            out.extend(kept);
        }
    }
    out
}

/// Own (owner request 2026-11-20, BUGS #113): terminal `terminal` mentioned `target`: the link between them lights, in
/// the next frame (the canvas painted its links before this).
pub(super) fn mentioned(app: &mut App, ctx: &egui::Context, workspace: &str, terminal: &str, target: &Target) {
    if let Some(ws) = app.store.state.workspaces.iter().find(|w| w["id"] == workspace) {
        app.terminals.light_between(ws, terminal, &target.id, std::time::Instant::now());
        ctx.request_repaint();
    }
}

/// The `@` menu over the composer at `composer`, before its field reads the keys. Answers the draft when a row changed it.
#[allow(clippy::too_many_arguments)]
pub fn mentions(app: &mut App, ui: &mut egui::Ui, field_id: Id, text: &str, targets: &[Target], focused: bool, composer: Rect, workspace: &str, node_id: &str) -> Option<String> {
    let cursor = egui::TextEdit::load_state(ui.ctx(), field_id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.0);
    if let Some(asked) = cursor.filter(|_| focused).and_then(|c| super::skills::handoff_query(text, c)) {
        return handoffs(app, ui, text, asked, composer, workspace, node_id);
    }
    if let Some(slashed) = cursor.filter(|_| focused).and_then(|c| super::skills::query(text, c)) {
        return slash(app, ui, field_id, text, slashed, cursor, composer, workspace, node_id);
    }
    let asked = cursor.filter(|_| focused).and_then(|c| query(text, c));
    let c = &mut app.terminals.composer;
    // A menu put away stays away only while its own word is typed: the next `@` opens it again (bug 32: it never did).
    if asked.as_ref().is_none_or(|(at, _)| c.closed != Some(*at)) {
        c.closed = None;
    }
    let Some((at, word)) = asked.filter(|(at, _)| c.closed != Some(*at)) else {
        (c.mention, c.role) = (None, None);
        return None;
    };
    let creatable: Vec<&'static str> = CREATABLE.iter().map(|(k, _)| *k).filter(|k| app.modules.kind_on(k)).collect();
    let apps = app_rows(app);
    let roles = Roles::of(app, workspace, app.terminals.composer.role.filter(|(a, _)| *a == at).map(|(_, r)| r));
    let list = rows_with(app.texts, app.modules.on("portal"), targets, &word, &creatable, &apps, &roles);
    let acting: Vec<usize> = (0..list.len()).filter(|i| list[*i].act.is_some()).collect();
    if acting.is_empty() {
        app.terminals.composer.mention = None;
        return None;
    }
    let lit = match app.terminals.composer.mention { Some((a, l)) if a == at => l.min(acting.len() - 1), _ => 0 };
    let height = menu_height(&list);
    // Over the composer; under it when the window has no room above and more below.
    let window = ui.ctx().content_rect();
    let above = composer.top() - 6.0 - height < window.top() + 4.0 && window.bottom() - composer.bottom() > composer.top() - window.top();
    let top = if above { composer.bottom() + 6.0 } else { (composer.top() - 6.0 - height).max(window.top() + 4.0) };
    let rect = Rect::from_min_size(Pos2::new(composer.left(), top), Vec2::new(composer.width(), height));
    // Keys: the arrows move the lit row, Enter or Tab takes it, Esc puts the menu away; none of them reach the field.
    let (down, up, take, away) = ui.input_mut(|i| {
        let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
        (k(Key::ArrowDown), k(Key::ArrowUp), k(Key::Enter) | k(Key::Tab), k(Key::Escape))
    });
    let lit = if down { (lit + 1) % acting.len() } else if up { (lit + acting.len() - 1) % acting.len() } else { lit };
    // BUGS #625: → and ← open and fold the notebook lit; where they do nothing they move the field's cursor.
    let side = [(Key::ArrowRight, true), (Key::ArrowLeft, false)].into_iter().find_map(|(key, right)| {
        fold_key(&list, &acting, lit, right).filter(|_| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)))
    });
    if let Some((notebook, lit)) = side {
        unfold(app, targets, notebook);
        app.terminals.composer.mention = Some((at, lit));
        ui.ctx().request_repaint();
        return None;
    }
    let chosen = take.then(|| list[acting[lit]].act.unwrap());
    let id = Id::NULL.with(("ork-mention-menu", node_id));
    let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !composer.contains(p)));
    let (lit, pressed) = menu(app, ui, id, rect, &list, &acting, lit);
    let chosen = pressed.or(chosen);
    app.terminals.composer.mention = Some((at, lit));
    if away || pressed_out {
        app.terminals.composer.mention = None;
        app.terminals.composer.closed = Some(at);
        app.terminals.composer.role = None;
        return None;
    }
    let act = chosen.filter(|a| *a != Act::Unavailable)?;
    if let Act::Unfold(i) = act {
        unfold(app, targets, i);
        return None;
    }
    // BUGS #519: a responsibility taken shows the agents to start it with, in the same menu.
    if let Act::Role(i) = act {
        (app.terminals.composer.role, app.terminals.composer.mention) = (Some((at, i)), Some((at, 0)));
        return None;
    }
    app.terminals.composer.mention = None;
    app.terminals.composer.role = None;
    app.terminals.composer.unfolded = None;
    if let Act::Mention(i) = act {
        mentioned(app, ui.ctx(), workspace, node_id, &targets[i]);
    }
    app.terminals.focus_composer = true; // a row taken with the pointer gives the keyboard back to the field
    // The `@word` typed goes; a mention puts the name in its place.
    let chars: Vec<char> = text.chars().collect();
    let end = cursor.unwrap_or(chars.len()).min(chars.len());
    // "Nova Nota" / "Novo Portal" put their name in the message: sent, it asks the terminal's agent to make one (bug 48).
    let put = match act { Act::Mention(i) => format!("@{} ", targets[i].name), Act::Note => format!("@{} ", app.texts.get("mention.note")),
        Act::Portal => format!("@{} ", app.texts.get("mention.portal")), Act::Computer => COMPUTER.to_owned(),
        // BUGS #235: the card is made and linked now; its name goes in the message as a mention (sent once it is listed).
        Act::Create(kind) => crate::cards::create_linked(app, workspace, node_id, kind).map(|name| format!("@{name} ")).unwrap_or_default(),
        Act::App(i) => app_linked(app, workspace, node_id, i).map(|name| format!("@{name} ")).unwrap_or_default(),
        Act::RoleWith(n) => role_linked(app, workspace, node_id, &roles, n).map(|name| format!("@{name} ")).unwrap_or_default(),
        Act::More(n) => format!("@{}", more_word(app, n)),
        _ => String::new() };
    match act {
        Act::Prompts => crate::settings::open_at(app, "agents", "prompts"),
        Act::Notifications => app.notifications.open = true,
        Act::File => {
            app.terminals.composer.picking = Some(node_id_terminal(app, workspace, node_id));
            app.store.post("composer.pickFiles", vec![]);
        }
        _ => {}
    }
    if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), field_id) {
        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + put.chars().count()))));
        egui::TextEdit::store_state(ui.ctx(), field_id, s);
    }
    Some(chars[..at].iter().copied().chain(put.chars()).chain(chars[end..].iter().copied()).collect())
}

/// Own (owner request 2026-12-01, BUGS #465): the `/` menu of an agent terminal's composer: its agent's skills (as
/// Claude Code's own `/` lists them), the one taken typed as that agent runs it (Claude `/name`, Codex `$name`).
#[allow(clippy::too_many_arguments)]
/// The agent of terminal card `node_id` ("claude", "codex" or "") and its folder.
fn agent_and_folder(app: &App, workspace: &str, node_id: &str) -> (&'static str, String) {
    let ws = app.store.state.workspaces.iter().find(|w| w["id"] == workspace);
    let terminal = ws.and_then(|w| w["nodes"].as_array()?.iter().find(|n| n["id"] == node_id)).map(|n| &n["content"]["terminal"]);
    let program = terminal.map(|t| match (super::dialog::program_of(t["command"].as_str().unwrap_or_default()).as_str(), t["agentType"].as_str()) {
        ("claude", _) | (_, Some("claudeCode")) => "claude",
        ("codex", _) | (_, Some("codex")) => "codex",
        _ => "",
    }).unwrap_or_default();
    let folder = terminal.and_then(|t| t["workingDirectory"].as_str()).filter(|f| !f.is_empty()).or(ws.and_then(|w| w["workingDirectory"].as_str())).unwrap_or_default().to_owned();
    (program, folder)
}

/// Own (owner request 2026-12-02, BUGS #495): after `/handoff ` or `/pickup `, the handoffs saved for the terminal's
/// project as a menu over the composer (the handoff picker plugin draws its own in the terminal, which the chat view
/// does not show). A row puts `/pickup @task` in the field; `/handoff` also offers a new task named as typed.
fn handoffs(app: &mut App, ui: &mut egui::Ui, text: &str, (command, word): (&'static str, String), composer: Rect, workspace: &str, node_id: &str) -> Option<String> {
    let (program, folder) = agent_and_folder(app, workspace, node_id);
    let at = text.len() - text.trim_start().len();
    let c = &mut app.terminals.composer;
    if program != "claude" || c.closed == Some(at) {
        c.mention = None;
        return None;
    }
    let saved = super::skills::handoffs(&folder)?;
    if saved.is_empty() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)); // read in the background
    }
    let w = word.to_lowercase();
    let mut names: Vec<(String, String)> = saved.into_iter().filter(|(name, title)| name.contains(&w) || title.to_lowercase().contains(&w)).collect();
    let typed = super::skills::slug(&word);
    if command == "handoff" && !typed.is_empty() && !names.iter().any(|(n, _)| *n == typed) {
        names.insert(0, (typed.clone(), (if app.texts.english { "New task" } else { "Nova task" }).to_owned()));
    }
    if names.is_empty() {
        c.mention = None;
        return None;
    }
    let list: Vec<Row> = names.iter().enumerate().map(|(i, (name, title))| {
        let label = if title.is_empty() { format!("@{name}") } else { format!("@{name}  ·  {title}") };
        Row { label, glyph: if command == "pickup" { "clock" } else { "save" }, color: None, act: Some(Act::Skill(i)), fold: None, inner: false }
    }).collect();
    let acting: Vec<usize> = (0..list.len()).collect();
    let lit = match c.mention { Some((a, l)) if a == at => l.min(acting.len() - 1), _ => 0 };
    let height = menu_height(&list).min(INSET * 2.0 + ROW_H * 10.0);
    let window = ui.ctx().content_rect();
    let above = composer.top() - 6.0 - height < window.top() + 4.0 && window.bottom() - composer.bottom() > composer.top() - window.top();
    let top = if above { composer.bottom() + 6.0 } else { (composer.top() - 6.0 - height).max(window.top() + 4.0) };
    let rect = Rect::from_min_size(Pos2::new(composer.left(), top), Vec2::new(composer.width(), height));
    let (down, up, take, away) = ui.input_mut(|i| {
        let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
        (k(Key::ArrowDown), k(Key::ArrowUp), k(Key::Enter) | k(Key::Tab), k(Key::Escape))
    });
    let lit = if down { (lit + 1) % acting.len() } else if up { (lit + acting.len() - 1) % acting.len() } else { lit };
    let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !composer.contains(p)));
    let (lit, pressed) = menu(app, ui, Id::NULL.with(("ork-handoff-menu", node_id)), rect, &list, &acting, lit);
    let chosen = pressed.or(take.then(|| list[lit].act.unwrap()));
    app.terminals.composer.mention = Some((at, lit));
    if away || pressed_out {
        app.terminals.composer.mention = None;
        app.terminals.composer.closed = Some(at);
        return None;
    }
    let Some(Act::Skill(i)) = chosen else { return None };
    app.terminals.composer.mention = None;
    app.terminals.composer.closed = Some(at);
    app.terminals.focus_composer = true;
    Some(format!("/{command} @{}", names[i].0))
}

fn slash(app: &mut App, ui: &mut egui::Ui, field_id: Id, text: &str, (at, word): (usize, String), cursor: Option<usize>, composer: Rect, workspace: &str, node_id: &str) -> Option<String> {
    let (program, folder) = agent_and_folder(app, workspace, node_id);
    let key = format!("{program}|{folder}");
    let c = &mut app.terminals.composer;
    if program.is_empty() || c.closed == Some(at) {
        c.mention = None;
        return None;
    }
    if c.skills.as_ref().is_none_or(|(k, when, _)| *k != key || when.elapsed().as_secs() >= 30) {
        c.skills = Some((key, std::time::Instant::now(), super::skills::of(program, &folder)));
    }
    let skills = c.skills.as_ref().map(|s| s.2.clone()).unwrap_or_default();
    let hits = super::skills::matching(&skills, &word);
    if hits.is_empty() {
        c.mention = None;
        return None;
    }
    let list: Vec<Row> = hits.iter().map(|(i, s)| {
        let label = if s.about.is_empty() { s.name.clone() } else { format!("{}  ·  {}", s.name, s.about) };
        Row { label, glyph: "zap", color: None, act: Some(Act::Skill(*i)), fold: None, inner: false }
    }).collect();
    let acting: Vec<usize> = (0..list.len()).collect();
    let lit = match c.mention { Some((a, l)) if a == at => l.min(acting.len() - 1), _ => 0 };
    let height = menu_height(&list).min(INSET * 2.0 + ROW_H * 10.0);
    let window = ui.ctx().content_rect();
    let above = composer.top() - 6.0 - height < window.top() + 4.0 && window.bottom() - composer.bottom() > composer.top() - window.top();
    let top = if above { composer.bottom() + 6.0 } else { (composer.top() - 6.0 - height).max(window.top() + 4.0) };
    let rect = Rect::from_min_size(Pos2::new(composer.left(), top), Vec2::new(composer.width(), height));
    let (down, up, take, away) = ui.input_mut(|i| {
        let mut k = |key| i.consume_key(egui::Modifiers::NONE, key);
        (k(Key::ArrowDown), k(Key::ArrowUp), k(Key::Enter) | k(Key::Tab), k(Key::Escape))
    });
    let lit = if down { (lit + 1) % acting.len() } else if up { (lit + acting.len() - 1) % acting.len() } else { lit };
    let pressed_out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !composer.contains(p)));
    let (lit, pressed) = menu(app, ui, Id::NULL.with(("ork-skill-menu", node_id)), rect, &list, &acting, lit);
    let chosen = pressed.or(take.then(|| list[lit].act.unwrap()));
    app.terminals.composer.mention = Some((at, lit));
    if away || pressed_out {
        app.terminals.composer.mention = None;
        app.terminals.composer.closed = Some(at);
        return None;
    }
    let Some(Act::Skill(i)) = chosen else { return None };
    app.terminals.composer.mention = None;
    app.terminals.focus_composer = true;
    let put = super::skills::typed(program, &skills[i].name);
    let chars: Vec<char> = text.chars().collect();
    let end = cursor.unwrap_or(chars.len()).min(chars.len());
    if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), field_id) {
        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + put.chars().count()))));
        egui::TextEdit::store_state(ui.ctx(), field_id, s);
    }
    Some(chars[..at].iter().copied().chain(put.chars()).chain(chars[end..].iter().copied()).collect())
}

/// Own (BUGS #425): the window apps of the installed extensions as the `@` menu lists them (name, glyph).
pub(super) fn app_rows(app: &App) -> Vec<(String, &'static str)> {
    crate::extensions::usable(app, false).into_iter().map(|(_, name, glyph)| (name, glyph)).collect()
}

/// Own (BUGS #425): app `i` of `app_rows` in its card beside terminal `terminal`, linked; the card's name.
pub(super) fn app_linked(app: &mut App, workspace: &str, terminal: &str, i: usize) -> Option<String> {
    let (key, name, _) = crate::extensions::usable(app, false).into_iter().nth(i)?;
    crate::cards::app_linked(app, workspace, terminal, &key, &name)
}

/// Own (owner report 2026-12-18, BUGS #625: "aperto a setinha pro lado e ele não abre"): what → (`right`) or ← does on
/// row `lit` of `acting`: the notebook it folds or unfolds (its target) and the row lit then. → opens a folded notebook;
/// ← folds an open one, also from one of its cells. None: the arrow does nothing here.
pub(super) fn fold_key(list: &[Row], acting: &[usize], lit: usize, right: bool) -> Option<(usize, usize)> {
    let row = |n: usize| acting.get(n).map(|i| &list[*i]);
    let at = if !right && row(lit)?.inner { (0..lit).rev().find(|n| row(*n).is_some_and(|r| !r.inner))? } else { lit };
    match row(at)? {
        Row { fold: Some(open), act: Some(Act::Mention(i)), .. } if *open != right => Some((*i, at)),
        _ => None,
    }
}

/// Own (BUGS #611): the cells of notebook `targets[i]` shown under it in the `@` menu, or put away.
pub(super) fn unfold(app: &mut App, targets: &[Target], i: usize) {
    let name = targets.get(i).map(|t| t.name.clone());
    let c = &mut app.terminals.composer;
    c.unfolded = if c.unfolded == name { None } else { name };
}

/// Own (BUGS #425): the word that unfolds section `n` (0 Criar, 1 Usar).
pub(super) fn more_word(app: &App, n: u8) -> String {
    app.texts.get(if n == 0 { "mention.createOne" } else { "mention.useOne" }).to_lowercase()
}

/// The height of the `@` menu of `list`.
pub(super) fn menu_height(list: &[Row]) -> f32 {
    2.0 * INSET + list.iter().map(|r| if r.act.is_some() { ROW_H } else { HEADING_H }).sum::<f32>()
}

/// The `@` menu of `list` at `rect` (egui area `id`), the row `lit` of the `acting` ones lit: answers the lit row (the
/// pointer moves it) and the row pressed. Also the picker of a terminal's own input (mention.rs). Own (BUGS #129): a list
/// taller than `rect` scrolls, and a row lit by the keys is scrolled into view.
pub(super) fn menu(app: &mut App, ui: &egui::Ui, id: Id, rect: Rect, list: &[Row], acting: &[usize], lit: usize) -> (usize, Option<Act>) {
    let t = app.theme;
    let (mut lit, mut chosen) = (lit, None);
    let moved = ui.data(|d| d.get_temp::<usize>(id.with("lit"))) != Some(lit);
    egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        crate::ui::shadow(ui, rect, 12.0, &crate::ui::elevation::FLOATING);
        draw::rounded(ui, rect, 12.0, t.bg, Stroke::new(1.0, t.border));
        let _ = ui.interact(rect, id.with("paper"), Sense::click());
        let inner = rect.shrink2(Vec2::new(0.0, INSET));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(inner.height()).auto_shrink(false).content_margin(0.0).show(&mut child, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(inner.width(), menu_height(list) - 2.0 * INSET), Sense::hover());
            let mut y = rect.top();
            for (i, r) in list.iter().enumerate() {
                let Some(act) = r.act else {
                    // CONTEXTO, AÇÕES: 11/600 upper case in the faint ink (measured #7d7d82 over #2c2c2e: the ink at .4).
                    draw::text(ui, rect.left() + 10.67, y + 6.5, 15.0, &r.label.to_uppercase(), sans(10.0, 600.0).spacing(0.275), t.fg.gamma_multiply(0.4), Align2::LEFT_TOP, None);
                    y += HEADING_H;
                    continue;
                };
                let row = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), ROW_H));
                let n = acting.iter().position(|a| *a == i).unwrap();
                let off = act == Act::Unavailable;
                let label = if off { format!("{} ({})", r.label, app.texts.get("unavailable")) } else { r.label.clone() };
                let response = ui.interact(row, id.with(i), Sense::click()).on_hover_text(label);
                if response.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
                    lit = n;
                }
                if response.clicked() {
                    chosen = Some(act);
                }
                // BUGS #611: a notebook's arrow, at the right end, opens its cells under it.
                if let (Some(open), Act::Mention(n)) = (r.fold, act) {
                    let arrow = Rect::from_min_size(Pos2::new(row.right() - INSET - 26.0, y + 2.0), Vec2::new(24.0, ROW_H - 4.0));
                    let hit = ui.interact(arrow, id.with(("fold", i)), Sense::click());
                    if hit.hovered() {
                        ui.painter().rect_filled(arrow, draw::radius_of(5.0), t.bg_hover);
                    }
                    crate::ui::glyph(app, ui, if open { "chevron-down" } else { "chevron-right" }, arrow.center() - Vec2::splat(6.5), 13.0, if hit.hovered() { t.fg } else { t.fg_muted });
                    if hit.clicked() {
                        chosen = Some(Act::Unfold(n));
                    }
                }
                if n == lit {
                    // The lit row: #2e3b54 over #2c2c2e, measured; the accent's soft tint in the light theme.
                    let fill = if t.dark { Color32::from_rgb(0x2e, 0x3b, 0x54) } else { t.accent_soft };
                    ui.painter().rect_filled(row.shrink2(Vec2::new(INSET, 0.0)), draw::radius_of(6.0), fill);
                    if moved {
                        ui.scroll_to_rect(row, None);
                    }
                }
                let fade = if off { crate::ui::opacity::DISABLED } else { 1.0 };
                let indent = if r.inner { 16.0 } else { 0.0 };
                crate::ui::glyph(app, ui, r.glyph, Pos2::new(rect.left() + 12.1 + indent, y + (ROW_H - 13.0) / 2.0), 13.0, r.color.unwrap_or(t.fg_muted).gamma_multiply(fade));
                draw::text(ui, rect.left() + 29.0 + indent, y + 4.57, 18.2, &r.label, sans(13.0, 400.0), t.fg.gamma_multiply(fade), Align2::LEFT_TOP, Some(rect.width() - 29.0 - INSET - indent - if r.fold.is_some() { 28.0 } else { 0.0 }));
                y += ROW_H;
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id.with("lit"), lit));
    (lit, chosen)
}

/// The terminal id of terminal card `node_id` (the attachments are kept by terminal).
fn node_id_terminal(app: &App, workspace: &str, node_id: &str) -> String {
    app.store.state.workspaces.iter().find(|w| w["id"] == workspace).and_then(|w| w["nodes"].as_array()?.iter().find(|n| n["id"] == node_id))
        .and_then(|n| n["content"]["terminal"]["id"].as_str()).unwrap_or(node_id).to_owned()
}

/// The requests of the `@` menu's AÇÕES as names the draft holds, for `segments`.
pub fn requests(app: &App) -> [(String, &'static str); 2] {
    [(app.texts.get("mention.note").to_owned(), "newNote"), (app.texts.get("mention.portal").to_owned(), "newPortal")]
}

/// Pastes and drops for the composer of terminal `id` in `workspace`: a long text, a picture or copied files become
/// attachments (taken out of the input so the field does not get them); a short text is left to the field.
pub fn take_pastes(app: &mut App, ui: &egui::Ui, workspace: &str, id: &str, focused: bool, area: Rect) {
    let mut added = vec![];
    if focused {
        let events = ui.input(|i| i.events.clone());
        for event in &events {
            match event {
                Event::Paste(text) if !crate::desktop_host::copied_files(text).is_empty() => {
                    added.extend(crate::desktop_host::copied_files(text).iter().map(|p| attachment_of(p)));
                    ui.ctx().input_mut(|i| i.events.retain(|e| e != event));
                }
                Event::Paste(text) if long(text) => added.push(Attachment { kind: "text", value: text.clone() }),
                Event::PasteImage(image) => {
                    if let Some(path) = save_picture(app, workspace, image) {
                        added.push(Attachment { kind: "image", value: path });
                    }
                }
                _ => {}
            }
        }
        ui.ctx().input_mut(|i| i.events.retain(|e| !matches!(e, Event::PasteImage(_)) && !matches!(e, Event::Paste(t) if long(t))));
        // ponytail: Ctrl+V of copied files sends no event (egui reads only text and pictures): its press is read from the
        // keyboard; a `Key` V with Ctrl (what a test injects) counts too.
        let injected = events.iter().any(|e| matches!(e, Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command));
        let down = ui.input(|i| i.focused) && crate::desktop_host::os::paste_keys_down();
        if (down && !app.terminals.composer.paste_down) || injected {
            added.extend(crate::desktop_host::os::clipboard_files().iter().map(|p| attachment_of(p)));
        }
        app.terminals.composer.paste_down = down;
    }
    added.extend(crate::desktop_host::dropped_in(ui.ctx(), area).iter().map(|p| attachment_of(p)));
    attach(app, id, added);
    let came: Vec<Attachment> = crate::coop::landed(id).iter().map(|l| attachment_of(&l.path)).collect();
    if !came.is_empty() { app.terminals.composer.attachments.entry(id.to_owned()).or_default().extend(came); }
}

/// `added` put in the composer of terminal `id`; the files for one of another computer are handed over first (BUGS #634).
fn attach(app: &mut App, id: &str, mut added: Vec<Attachment>) {
    if crate::coop::of(id).is_some() {
        let (texts, files): (Vec<_>, Vec<_>) = added.into_iter().partition(|a| a.kind == "text");
        if !files.is_empty() { crate::coop::hand_to(id, false, files.into_iter().map(|f| f.value).collect(), (0.0, 0.0)); }
        added = texts;
    }
    if !added.is_empty() { app.terminals.composer.attachments.entry(id.to_owned()).or_default().extend(added); }
}

/// A pasted picture written as a PNG into the workspace's media folder (note.mediaDir); its path.
pub(crate) fn save_picture(app: &mut App, workspace: &str, image: &egui::ColorImage) -> Option<String> {
    if crate::coop::of(workspace).is_some() { return png_in(&crate::coop::waiting_room(), image); }
    let dir = app.store.call("note.mediaDir", vec![json!(workspace)]).ok()?;
    png_in(std::path::Path::new(dir.as_str()?), image)
}
/// `image` as a new PNG of folder `dir`.
pub(crate) fn png_in(dir: &std::path::Path, image: &egui::ColorImage) -> Option<String> {
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{}.png", ork_core::random_uuid()));
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    image::RgbaImage::from_raw(image.size[0] as u32, image.size[1] as u32, bytes)?.save_with_format(&path, image::ImageFormat::Png).ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// The clip: the system's box picks files for terminal `id`; they are attached once it answers.
pub fn clip(app: &mut App, ui: &egui::Ui, id: &str, rect: Rect, k: f32, label: &str) {
    let t = app.theme;
    let r = ui.interact(rect, Id::NULL.with(("composer-attach", id)), Sense::click()).on_hover_text(label);
    if r.hovered() {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, t.bg_hover);
    }
    super::paint_glyph(&mut app.glyphs, ui, "paperclip", rect.center() - Vec2::splat(11.375 / 2.0 * k), 11.375 * k, 2.0, t.fg_muted);
    if r.clicked() {
        app.terminals.composer.picking = Some(id.to_owned());
        app.terminals.focus_composer = true; // the field keeps the keyboard
        app.store.post("composer.pickFiles", vec![]);
    }
    // Only a pick of the composer's: a terminal's `@` picker asks the same dialog for its program (mention.rs).
    if app.terminals.composer.picking.is_some() && let Some(Ok(files)) = app.store.answer("composer.pickFiles")
        && let Some(to) = app.terminals.composer.picking.take() {
            let picked = files.as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(attachment_of).collect();
            attach(app, &to, picked);
        }
}

// The chips as the owner's reference draws them (150 %, divided by 1.5): a pasted text is a pill 18
// high, paper #3f3f42 and a ring #626267 (the ink at .1 and .27 over the box), its glyph at 9.33 and its words 11/600 at
// 24 from its left, 7.33 to its right.
// A click on a chip shows what it holds over the composer; deleting its character in the text removes it.
const CHIP_H: f32 = 18.0;

/// The picture of an image attachment, decoded once (at most 1600 wide): its texture and size.
pub(crate) fn picture(app: &mut App, ui: &egui::Ui, path: &str) -> Option<(egui::TextureHandle, Vec2)> {
    if ork_coop::policy::far(path) && crate::coop::showing() {
        return None;
    }
    if !app.terminals.composer.pictures.contains_key(path) {
        let loaded = image::open(path).ok().map(|i| {
            // BUGS #561: a tall picture too (a texture has at most 4096 px a side here).
            let i = if i.width() > 1600 || i.height() > 4096 { i.thumbnail(1600, 4096) } else { i };
            let rgba = i.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let tex = ui.ctx().load_texture(format!("composer-picture-{path}"), egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), egui::TextureOptions::LINEAR);
            (tex, Vec2::new(size[0] as f32, size[1] as f32))
        });
        app.terminals.composer.pictures.insert(path.to_owned(), loaded);
    }
    app.terminals.composer.pictures.get(path).cloned().flatten()
}

/// Own (owner request 2026-11-24): the label and glyph of a file or pasted text attachment, drawn as a chip in the text.
fn label(app: &App, list: &[Attachment], i: usize) -> (String, &'static str) {
    let a = &list[i];
    if a.kind == "text" {
        let n = list[..=i].iter().filter(|a| a.kind == "text").count();
        (app.texts.call("composer.pastedText", &[&n.to_string(), &a.value.chars().count().to_string()]), "file-text")
    } else {
        (a.value.rsplit(['\\', '/']).next().unwrap_or_default().to_owned(), "file")
    }
}

/// The width a chip takes in a line of the field: its words (at most 160), its glyph, and a little air.
fn chip_width(app: &App, ui: &egui::Ui, list: &[Attachment], i: usize, k: f32) -> f32 {
    draw::width(ui, &label(app, list, i).0, sans(11.0 * k, 600.0)).min(160.0 * k) + (24.0 + 7.33 + 4.0) * k
}

/// The chip of a file or pasted text in `chip`.
fn chip(app: &mut App, ui: &egui::Ui, list: &[Attachment], i: usize, chip: Rect, clip: Rect, k: f32) {
    let t = app.theme;
    let (label, glyph) = label(app, list, i);
    let painter = ui.painter().with_clip_rect(clip);
    painter.add(egui::epaint::RectShape::new(chip, chip.height() / 2.0, t.fg.gamma_multiply(0.1), Stroke::new(k, t.fg.gamma_multiply(0.27)), egui::StrokeKind::Inside));
    // ponytail: the words and glyph of a chip the field scrolled half out of sight are left out, not cut.
    if !clip.contains_rect(chip) {
        return;
    }
    super::paint_glyph(&mut app.glyphs, ui, glyph, Pos2::new(chip.left() + 9.33 * k, chip.center().y - 5.5 * k), 11.0 * k, 2.0, t.fg_muted);
    draw::text(ui, chip.left() + 24.0 * k, chip.center().y - 7.15 * k, 14.3 * k, &label, sans(11.0 * k, 600.0), t.fg, Align2::LEFT_TOP, Some(chip.width() - (24.0 + 7.33) * k + 2.0));
}

/// The width a picture takes in a line of the field (`k` the zoom): its thumbnail, 16 high, and a little air.
fn inline_width(app: &mut App, ui: &egui::Ui, path: &str, k: f32) -> f32 {
    let aspect = picture(app, ui, path).map_or(1.6, |(_, s)| s.x / s.y.max(1.0)).clamp(0.5, 3.0);
    (THUMB_IN * aspect + 4.0) * k
}

const THUMB_IN: f32 = 16.0;

/// Own (owner request 2026-11-24): the scale of the pictures and chips in the text: the zoom's, but never smaller than at
/// 100 % (zoomed out they were too small to read); their lines grow to hold them.
fn inline(k: f32) -> f32 {
    k.max(1.0)
}

/// The pictures attached to terminal `id` since the last frame go into `text` where its cursor is (at its end without
/// one), and the cursor goes after them; a picture whose character left the text is gone.
pub fn place(app: &mut App, ctx: &egui::Context, field_id: Id, id: &str, text: &mut String) {
    let list = app.terminals.composer.attachments.get(id).cloned().unwrap_or_default();
    let fresh: Vec<usize> = list.iter().enumerate().filter(|(i, a)| a.kind != "gone" && !text.contains(mark(*i))).map(|(i, _)| i).collect();
    if fresh.is_empty() {
        return;
    }
    let state = egui::TextEdit::load_state(ctx, field_id);
    let count = text.chars().count();
    let at = state.as_ref().and_then(|s| s.cursor.char_range()).map_or(count, |r| r.primary.index.0.min(count));
    let byte = text.char_indices().nth(at).map_or(text.len(), |(b, _)| b);
    let marks: String = fresh.iter().map(|i| mark(*i)).collect();
    text.insert_str(byte, &marks);
    let now = std::time::Instant::now();
    for i in fresh {
        app.terminals.composer.born.insert((id.to_owned(), i), now);
    }
    if let Some(mut s) = state {
        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at + marks.chars().count()))));
        s.store(ctx, field_id);
    }
}

/// After the field: the pictures whose character was deleted are gone.
pub fn forget(app: &mut App, id: &str, text: &str) {
    for (i, a) in app.terminals.composer.attachments.get_mut(id).into_iter().flatten().enumerate() {
        if a.kind != "gone" && !text.contains(mark(i)) {
            a.kind = "gone";
        }
    }
}

/// The font size that makes each picture's character of terminal `id` as wide as its thumbnail (`k` the zoom).
pub fn sizes(app: &mut App, ui: &egui::Ui, id: &str, k: f32) -> Vec<(char, f32)> {
    let list = app.terminals.composer.attachments.get(id).cloned().unwrap_or_default();
    list.iter().enumerate().filter(|(_, a)| a.kind != "gone").map(|(i, a)| {
        let w = if a.kind == "image" { inline_width(app, ui, &a.value, inline(k)) } else { chip_width(app, ui, &list, i, inline(k)) };
        let unit = ui.fonts_mut(|f| f.glyph_width(&egui::FontId::proportional(100.0), mark(i))).max(1.0);
        (mark(i), 100.0 * w / unit)
    }).collect()
}

/// The draft laid out as the field shows it: 13 high on lines of 20 (`k` the zoom), each picture's character at its
/// size from `sizes`, not seen (`thumbs` draws the picture over it).
pub fn job(text: &str, sizes: &[(char, f32)], k: f32, color: Color32, wrap: f32) -> egui::text::LayoutJob {
    let format = egui::TextFormat { font_id: egui::FontId::proportional(13.0 * k), color, line_height: Some(20.0 * k), ..Default::default() };
    let mut job = egui::text::LayoutJob::default();
    let mut from = 0;
    for (b, c) in text.char_indices() {
        let Some((_, size)) = sizes.iter().find(|(m, _)| *m == c) else { continue };
        job.append(&text[from..b], 0.0, format.clone());
        let line_height = Some(((CHIP_H + 2.0) * inline(k)).max(20.0 * k));
        job.append(&text[b..b + c.len_utf8()], 0.0, egui::TextFormat { font_id: egui::FontId::proportional(*size), color: Color32::TRANSPARENT, line_height, ..format.clone() });
        from = b + c.len_utf8();
    }
    job.append(&text[from..], 0.0, format);
    job.wrap.max_width = wrap;
    job
}

/// The thumbnails of the pictures in the field's `galley` (at `origin`, seen through `clip`): each grows in when it
/// arrives; a click shows it over the composer.
#[allow(clippy::too_many_arguments)]
pub fn thumbs(app: &mut App, ui: &egui::Ui, id: &str, galley: &egui::Galley, origin: Pos2, clip: Rect, k: f32) {
    let t = app.theme;
    let list = app.terminals.composer.attachments.get(id).cloned().unwrap_or_default();
    let k = inline(k);
    for placed in &galley.rows {
        let top = origin.y + placed.pos.y;
        for g in &placed.row.glyphs {
            let Some(i) = marked(g.chr).filter(|i| list.get(*i).is_some_and(|a| a.kind != "gone")) else { continue };
            if list[i].kind != "image" {
                let at = Rect::from_min_size(Pos2::new(origin.x + placed.pos.x + g.pos.x + 2.0 * k, top + (placed.row.size.y - CHIP_H * k) / 2.0), Vec2::new(g.advance_width - 4.0 * k, CHIP_H * k));
                chip(app, ui, &list, i, at, clip, k);
                if ui.interact(at.intersect(clip), Id::NULL.with(("composer-thumb", id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let open = app.terminals.composer.preview.as_ref().is_some_and(|p| p.0 == id && p.1 == i);
                    app.terminals.composer.preview = (!open).then(|| (id.to_owned(), i));
                    app.terminals.focus_composer = true;
                }
                continue;
            }
            let Some((tex, _)) = picture(app, ui, &list[i].value) else { continue };
            let full = Rect::from_min_size(Pos2::new(origin.x + placed.pos.x + g.pos.x + 2.0 * k, top + (placed.row.size.y - THUMB_IN * k) / 2.0), Vec2::new(g.advance_width - 4.0 * k, THUMB_IN * k));
            let born = app.terminals.composer.born.get(&(id.to_owned(), i)).map_or(1.0, |b| b.elapsed().as_secs_f32() / 0.22);
            let grow = crate::ui::motion::ease(born.clamp(0.0, 1.0));
            if born < 1.0 {
                ui.ctx().request_repaint();
            }
            let rect = Rect::from_center_size(full.center(), full.size() * (0.4 + 0.6 * grow));
            let painter = ui.painter().with_clip_rect(clip);
            painter.add(egui::epaint::RectShape::filled(rect.expand(k), draw::radius_of(4.0 * k), t.fg.gamma_multiply(0.15 * grow)));
            painter.add(egui::epaint::RectShape::filled(rect, draw::radius_of(3.0 * k), Color32::WHITE.gamma_multiply(grow)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
            let r = ui.interact(rect.intersect(clip), Id::NULL.with(("composer-thumb", id, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                let open = app.terminals.composer.preview.as_ref().is_some_and(|p| p.0 == id && p.1 == i);
                app.terminals.composer.preview = (!open).then(|| (id.to_owned(), i));
                app.terminals.focus_composer = true;
            }
        }
    }
}

/// What a chip holds, over the composer, 8 above it and centred on it: a picture at most 420 by 300 in a box with 5.33
/// of padding (the original's preview, measured), or a pasted text in the same box; it opens and closes with a short
/// fade and scale. A press outside it and its chips, or Esc, closes it.
pub fn preview(app: &mut App, ui: &egui::Ui, id: &str, composer: Rect) {
    let t = app.theme;
    let shown = app.terminals.composer.preview.clone().filter(|p| p.0 == id);
    let anim_id = Id::NULL.with(("composer-preview", id));
    let open = ui.ctx().animate_bool_with_time_and_easing(anim_id, shown.is_some(), crate::ui::motion::DURATION, crate::ui::motion::ease);
    if shown.is_some() {
        app.terminals.composer.preview_last = shown.clone();
    }
    let Some((_, i)) = app.terminals.composer.preview_last.clone().filter(|p| p.0 == id) else { return };
    if open <= 0.0 {
        return;
    }
    let Some(a) = app.terminals.composer.attachments.get(id).and_then(|l| l.get(i)).cloned() else {
        app.terminals.composer.preview = None;
        return;
    };
    let pad = 5.33;
    let (inner, content) = if a.kind == "image" {
        let Some((tex, size)) = picture(app, ui, &a.value) else { return };
        let s = (420.0 / size.x).min(300.0 / size.y);
        (size * s, Some(tex))
    } else {
        (Vec2::new(420.0, 240.0), None)
    };
    let full = Rect::from_center_size(Pos2::new(composer.center().x, composer.top() - 8.0 - (inner.y + 2.0 * pad) / 2.0), inner + Vec2::splat(2.0 * pad));
    // Opening: from 0.96 of its size and transparent, over the motion's duration.
    let rect = Rect::from_center_size(full.center(), full.size() * (0.96 + 0.04 * open));
    let fade = |c: Color32| c.gamma_multiply(open);
    egui::Area::new(anim_id).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(ui.ctx(), |ui| {
        ui.set_min_size(rect.size());
        let _ = ui.interact(rect, anim_id.with("paper"), Sense::click()); // what is under it hears nothing
        let painter = ui.painter();
        painter.rect(rect, draw::radius_of(12.0), fade(t.bg), Stroke::new(1.0, fade(Color32::from_rgb(0x3a, 0x3a, 0x3d))), egui::StrokeKind::Inside);
        let body = rect.shrink(pad * (0.96 + 0.04 * open));
        match &content {
            Some(tex) => {
                painter.add(egui::epaint::RectShape::filled(body, draw::radius_of(8.0), fade(Color32::WHITE)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))));
            }
            None => {
                let galley = ui.ctx().fonts_mut(|f| f.layout(a.value.chars().take(4000).collect(), egui::FontId::monospace(11.0), fade(t.fg), body.width() - 12.0));
                painter.with_clip_rect(body).galley(body.min + Vec2::new(6.0, 6.0), galley, fade(t.fg));
            }
        }
    });
    let out = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !composer.contains(p)));
    let esc = shown.is_some() && ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    if shown.is_some() && (out || esc) {
        app.terminals.composer.preview = None;
    }
    if open < 1.0 {
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Owner request 2026-12-08 (BUGS #519): the `@` menu lists the responsibilities after the actions; one taken, only
    // the agents to start it with (the Shell's preset is no agent).
    #[test]
    fn a_responsibility_of_the_at_menu_lists_the_agents_to_start_it_with() {
        let x = crate::texts::Texts::default();
        // BUGS #611: a notebook's cells only under its opened arrow, or found by a word.
        let nb = |name: &str, inside: Option<&str>| Target { name: name.into(), kind: "item", glyph: "", color: None, id: String::new(), inside: inside.map(str::to_owned) };
        let targets = [nb("Notebook", None), nb("load", Some("Notebook"))];
        let shown = |roles: &Roles, word: &str| rows_with(x, true, &targets, word, &[], &[], roles).into_iter().filter(|r| matches!(r.act, Some(Act::Mention(_)))).map(|r| (r.label, r.fold, r.inner)).collect::<Vec<_>>();
        let mut folded = Roles::default();
        assert_eq!(shown(&folded, ""), [("Notebook".to_owned(), Some(false), false)]);
        assert_eq!(shown(&folded, "lo"), [("load".to_owned(), None, true)]);
        folded.unfolded = Some("Notebook".into());
        assert_eq!(shown(&folded, ""), [("Notebook".to_owned(), Some(true), false), ("load".to_owned(), None, true)]);
        // BUGS #625: → opens the notebook lit, ← folds it, from a cell too; with a word that found only the notebook, open,
        // its cells show.
        assert_eq!(shown(&folded, "note"), [("Notebook".to_owned(), Some(true), false), ("load".to_owned(), None, true)]);
        let arrow = |roles: &Roles, lit: usize, right: bool| {
            let list = rows_with(x, true, &targets, "", &[], &[], roles);
            let acting: Vec<usize> = (0..list.len()).filter(|i| list[*i].act.is_some()).collect();
            fold_key(&list, &acting, lit, right)
        };
        assert_eq!([arrow(&folded, 0, true), arrow(&folded, 0, false), arrow(&folded, 1, false), arrow(&folded, 1, true), arrow(&folded, 2, false)], [None, Some((0, 0)), Some((0, 0)), None, None]);
        folded.unfolded = None;
        assert_eq!([arrow(&folded, 0, true), arrow(&folded, 0, false), arrow(&folded, 1, true)], [Some((0, 0)), None, None]);
        let mut roles = Roles { list: vec![json!({ "id": "r1", "name": "DevOps Review", "icon": "sparkle", "color": "#FF2D55" })],
            presets: vec![json!({ "name": "Claude Code", "command": "claude" }), json!({ "name": "Codex", "command": "codex --yolo" })], picked: None, unfolded: None };
        let of = |list: Vec<Row>| list.into_iter().map(|r| (r.label, r.act)).collect::<Vec<_>>();
        let menu = of(rows_with(x, true, &[], "", &[], &[], &roles));
        let at = menu.iter().position(|r| r.0 == x.get("mention.roles")).expect("the section");
        assert_eq!(menu[at - 1].1, Some(Act::Computer), "after the actions");
        assert_eq!(menu[at + 1], ("DevOps Review".into(), Some(Act::Role(0))));
        assert!(!of(rows_with(x, true, &[], "nota", &[], &[], &roles)).iter().any(|r| r.1 == Some(Act::Role(0))), "the word filters it");
        roles.picked = Some(0);
        assert_eq!(of(rows_with(x, true, &[], "dev", &[], &[], &roles)), [("DevOps Review".into(), None), ("Claude Code".into(), Some(Act::RoleWith(0))), ("Codex".into(), Some(Act::RoleWith(1)))]);
    }

    #[test]
    fn a_word_after_an_at_sign_asks_for_suggestions() {
        assert_eq!(query("ask @Co", 7), Some((4, "Co".into())));
        assert_eq!(query("@", 1), Some((0, String::new())));
        assert_eq!(query("mail@x", 6), None, "not at the start of a word");
        assert_eq!(query("@Codex done", 11), None, "the word ended");
    }

    #[test]
    fn mentions_and_attachments_become_their_segments() {
        let targets = vec![("Shell".to_owned(), "agent"), ("Shell (2)".to_owned(), "agent"), ("TODO".to_owned(), "note")];
        let files = [attachment_of(r"C:\a\shot.PNG"), attachment_of(r"C:\a\b.txt"), Attachment { kind: "text", value: "long".into() }];
        // BUGS #160: a picture goes where its character sits in the text.
        assert_eq!(segments(&format!("ask @Shell (2) about {} @TODO, not me@Shell or @Nobody", mark(0)), &targets, &files), vec![
            json!({ "kind": "text", "text": "ask " }), json!({ "kind": "agent", "name": "Shell (2)" }), json!({ "kind": "text", "text": " about " }),
            json!({ "kind": "image", "path": r"C:\a\shot.PNG" }), json!({ "kind": "text", "text": " " }),
            json!({ "kind": "note", "name": "TODO" }), json!({ "kind": "text", "text": ", not me@Shell or @Nobody" })]);
        // Owner request 2026-11-24: a file and a pasted text go where they were put too, not at the end.
        assert_eq!(segments(&format!("olha {} e {} diz", mark(1), mark(2)), &targets, &files), vec![
            json!({ "kind": "text", "text": "olha " }), json!({ "kind": "file", "path": r"C:\a\b.txt" }), json!({ "kind": "text", "text": " e " }),
            json!({ "kind": "text", "text": "long" }), json!({ "kind": "text", "text": " diz" })]);
        assert_eq!(segments("@Shellfish", &targets, &[]), vec![json!({ "kind": "text", "text": "@Shellfish" })]);
        // A picture deleted from the text (its attachment gone) is not sent, and its character with it.
        let gone = [Attachment { kind: "gone", value: "x.png".into() }];
        assert_eq!(segments(&format!("a{}b", mark(0)), &targets, &gone), vec![json!({ "kind": "text", "text": "ab" })]);
    }

    #[test]
    fn a_ctrl_click_finds_the_picture_a_terminal_line_names() {
        // BUGS #160: the path as the composer types it (quoted, spaces inside), a bare one, and Claude Code's `[Image #n]`.
        let sent = vec![r"C:\a\one.png".to_owned(), r"C:\a\two.png".to_owned()];
        let line = r"olha 'C:\My Shots\p6.png' e C:\x\y.JPG. e [Image #2] fim";
        let at = |needle: &str| line.chars().count() - line[line.find(needle).unwrap()..].chars().count() + 1;
        assert_eq!(picture_named(line, at("Shots"), &sent).as_deref(), Some(r"C:\My Shots\p6.png"));
        assert_eq!(picture_named(line, at(r"x\y"), &sent).as_deref(), Some(r"C:\x\y.JPG"));
        assert_eq!(picture_named(line, at("Image #2"), &sent).as_deref(), Some(r"C:\a\two.png"));
        assert_eq!(picture_named(line, at("fim"), &sent), None);
        assert_eq!(picture_named(line, at("olha"), &sent), None);
        assert_eq!(picture_named("[Image #3]", 2, &sent), None, "one not sent from here");
        assert_eq!(picture_named("", 0, &sent), None);
    }

    #[test]
    fn everything_linked_is_a_target_with_its_own_name_glyph_and_colour() {
        // Bug 58 (owner, 2026-11-19): two terminals named alike are two rows, by the names the core gives them, with
        // their header's glyph in their colour; every other linked thing follows with its kind's glyph.
        let ws = json!({ "nodes": [
            { "id": "c1", "content": { "kind": "terminal", "terminal": { "id": "c1", "name": "Codex", "agentType": "codex", "color": "#FF3B30" } } },
            { "id": "c2", "content": { "kind": "terminal", "terminal": { "id": "c2", "name": "Codex", "agentType": "codex", "color": "#34C759" } } },
            { "id": "f", "content": { "kind": "file", "file": { "displayName": "shot.PNG" } } }], "groups": [{ "id": "g", "name": "Grupo A", "colorHex": "#FF9500" }] });
        let reach = json!({ "terminals": [{ "id": "c1", "name": "Codex" }, { "id": "c2", "name": "Codex (2)" }],
            "notes": [{ "id": "n", "name": "Plano" }], "portals": [{ "id": "p", "name": "Docs" }],
            "links": [{ "name": "Desenho 1", "kind": "drawing" }, { "name": "Grupo A", "kind": "group", "target": "g" }, { "name": "Área 1", "kind": "region" },
                { "name": "Olá", "kind": "text" }, { "name": "shot.PNG", "kind": "file", "target": "f" }] });
        let found: Vec<(String, &str, &str, Option<Color32>)> = targets_of(&reach, &ws, &json!({})).into_iter().map(|t| (t.name, t.kind, t.glyph, t.color)).collect();
        let s = |x: &str| x.to_owned();
        assert_eq!(found, vec![
            (s("Codex"), "agent", "agent-codex", Some(Color32::from_rgb(0xff, 0x3b, 0x30))), (s("Codex (2)"), "agent", "agent-codex", Some(Color32::from_rgb(0x34, 0xc7, 0x59))),
            (s("Plano"), "note", "scroll", Some(YELLOW)), (s("Docs"), "portal", "globe", Some(BLUE)),
            // BUGS #61: a group by its own name, with its label's dashed square in its colour, mentioned as a group.
            (s("Desenho 1"), "item", "pencil", None), (s("Grupo A"), "group", "square-dashed", Some(Color32::from_rgb(0xff, 0x95, 0x00))), (s("Área 1"), "item", "square-dashed", None),
            (s("Olá"), "item", "type", None), (s("shot.PNG"), "item", "image", None)]);
        let named = [(s("Codex"), "agent"), (s("Codex (2)"), "agent"), (s("Área 1"), "item"), (s("Docs"), "portal"), (s("Nova Nota"), "newNote")];
        assert_eq!(segments("@Codex (2) e @Codex olhem @Área 1, @Docs e @Nova Nota", &named, &[]), vec![
            json!({ "kind": "agent", "name": "Codex (2)" }), json!({ "kind": "text", "text": " e " }), json!({ "kind": "agent", "name": "Codex" }),
            json!({ "kind": "text", "text": " olhem " }), json!({ "kind": "item", "name": "Área 1" }), json!({ "kind": "text", "text": ", " }),
            json!({ "kind": "portal", "name": "Docs" }), json!({ "kind": "text", "text": " e " }), json!({ "kind": "newNote" })]);
        assert!(long(&"x\n".repeat(11)) && !long("short"));
    }
}
