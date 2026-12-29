//! What a guest may do and what it is shown. The host asks here before it runs anything; the guest asks here too, only to
//! draw its buttons. Whatever is not listed is refused: a method nobody classified, a card kind nobody classified, a
//! field of a terminal nobody classified.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// What a member may do in a workspace, beyond seeing it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Caps { pub canvas: bool, pub terminals: bool, pub notebooks: bool, pub files: bool, pub pages: bool, pub total: bool }

impl Caps {
    pub const SEE: Caps = Caps { canvas: false, terminals: false, notebooks: false, files: false, pages: false, total: false };
    pub const TOTAL: Caps = Caps { canvas: true, terminals: true, notebooks: true, files: true, pages: true, total: true };
    /// With any of these a person can make the computer run a command of theirs, so the box warns.
    pub fn runs_commands(self) -> bool { self.total || self.terminals || self.notebooks || self.files }
    fn has(self, need: Need) -> bool {
        self.total || match need {
            Need::See => true,
            Need::Canvas => self.canvas,
            Need::Terminals => self.terminals,
            Need::Notebooks => self.notebooks,
            Need::Files => self.files,
            Need::Pages => self.pages,
            Need::Total => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need { See, Canvas, Terminals, Notebooks, Files, Pages, Total }

/// What the first argument of a method names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place { Workspace, Terminal }

enum Rule {
    /// One capability, whatever the arguments.
    Plain(Place, Need),
    /// Judged by the cards and fields it touches.
    Judged,
}
use Need::*;
use Place::{Terminal, Workspace};
use Rule::{Judged, Plain};

const RULES: &[(&str, Rule)] = &[
    ("workspace.setIcon", Plain(Workspace, Total)), ("workspace.rename", Plain(Workspace, Total)), ("workspace.update", Plain(Workspace, Total)),
    ("workspace.setUnloaded", Plain(Workspace, Total)), ("workspace.setWsl", Plain(Workspace, Total)),
    ("node.create", Judged), ("node.patch", Judged), ("node.deleteMany", Judged), ("node.duplicate", Judged),
    ("node.setFrame", Plain(Workspace, Canvas)), ("node.setFlags", Plain(Workspace, Canvas)), ("node.raise", Plain(Workspace, Canvas)),
    ("band.create", Plain(Workspace, Canvas)), ("band.select", Plain(Workspace, Canvas)), ("band.move", Plain(Workspace, Canvas)), ("band.resize", Plain(Workspace, Canvas)),
    ("band.dissolve", Plain(Workspace, Canvas)), ("band.update", Plain(Workspace, Canvas)), ("band.addMembers", Plain(Workspace, Canvas)),
    ("band.removeMember", Plain(Workspace, Canvas)), ("band.moveMember", Plain(Workspace, Canvas)), ("band.moveMemberTo", Plain(Workspace, Canvas)),
    ("noteStack.create", Plain(Workspace, Canvas)), ("noteStack.front", Plain(Workspace, Canvas)), ("noteStack.spill", Plain(Workspace, Canvas)),
    ("noteStack.unstack", Plain(Workspace, Canvas)), ("noteStack.rename", Plain(Workspace, Canvas)), ("noteStack.insert", Plain(Workspace, Canvas)),
    ("noteStack.drop", Plain(Workspace, Canvas)), ("noteStack.reorder", Plain(Workspace, Canvas)),
    ("group.create", Plain(Workspace, Canvas)), ("group.dissolve", Plain(Workspace, Canvas)), ("group.update", Plain(Workspace, Canvas)),
    // An undo that brings cards back as given: it could bring a terminal with any command.
    ("group.restore", Plain(Workspace, Total)),
    // A link to a terminal hands its agent what is linked.
    ("connection.createTerminalConnection", Plain(Workspace, Terminals)), ("connection.createNoteConnection", Plain(Workspace, Terminals)),
    ("connection.createPortalConnection", Plain(Workspace, Terminals)), ("connection.createTerminalLink", Plain(Workspace, Terminals)),
    ("connection.createNoteToNoteConnection", Plain(Workspace, Canvas)), ("connection.createPortalToPortalConnection", Plain(Workspace, Canvas)),
    ("connection.createCellConnection", Plain(Workspace, Notebooks)), ("connection.delete", Plain(Workspace, Canvas)), ("connection.setColor", Plain(Workspace, Canvas)),
    ("drawing.create", Plain(Workspace, Canvas)), ("drawing.patch", Plain(Workspace, Canvas)), ("drawing.deleteMany", Plain(Workspace, Canvas)),
    ("terminal.write", Plain(Terminal, Terminals)), ("terminal.kill", Plain(Terminal, Terminals)), ("terminal.processList", Plain(Terminal, Terminals)),
    ("terminal.processStop", Plain(Terminal, Terminals)), ("terminal.start", Plain(Workspace, Terminals)), ("terminal.unload", Plain(Workspace, Terminals)),
    ("terminal.reload", Plain(Workspace, Terminals)), ("terminal.sessionState", Plain(Terminal, See)), ("terminal.getScrollback", Plain(Terminal, See)),
    ("agent.assignRole", Plain(Terminal, Terminals)), ("prompter.deliver", Plain(Terminal, Terminals)),
    ("note.read", Plain(Workspace, See)), ("note.write", Plain(Workspace, Canvas)), ("note.rename", Plain(Workspace, Canvas)), ("note.saveInApp", Plain(Workspace, Total)),
    ("file.list", Plain(Workspace, Files)), ("file.read", Plain(Workspace, Files)), ("file.write", Plain(Workspace, Files)), ("file.delete", Plain(Workspace, Files)),
    ("file.search", Plain(Workspace, Files)),
    ("floor.create", Plain(Workspace, Total)), ("floor.switch", Plain(Workspace, Total)), ("floor.rename", Plain(Workspace, Total)), ("floor.delete", Plain(Workspace, Total)),
    ("floor.deleteIsolated", Plain(Workspace, Total)), ("floor.land", Plain(Workspace, Total)), ("floor.inspect", Plain(Workspace, Total)),
    ("floor.canIsolate", Plain(Workspace, Total)), ("floor.unload", Plain(Workspace, Total)), ("floor.setStatus", Plain(Workspace, Total)),
    ("chat.read", Plain(Workspace, See)), ("chat.send", Plain(Workspace, Terminals)), ("chat.clear", Plain(Workspace, Terminals)),
];

/// Never from another computer, full control or not: they reach the whole Orkestri, other workspaces, the person's
/// accounts, the host's screen, or a path of the host chosen by the guest. A method in neither list fails a test.
pub const NEVER: &[&str] = &[
    "workspace.create", "workspace.list", "workspace.switch", "workspace.delete", "workspace.setPinned", "workspace.duplicate", "workspace.fromNodes", "workspace.moveNodes",
    "workspace.archive", "workspace.unarchive", "workspace.export", "workspace.import", "workspace.getActiveId", "workspace.setCamera", "workspace.setSimpleView",
    "terminal.resize", "note.mediaDir", "note.importImage", "note.moveFile", "note.reveal", "file.reveal", "file.revealAttachment", "file.openAttachment",
    "preferences.get", "preferences.set", "appState.get", "appState.setOnboardingCompleted", "appState.setHasSeenFloorOnboarding",
    "routine.list", "routine.save", "routine.setEnabled", "routine.delete", "routine.run", "routine.clearHistory",
    "partitura.list", "partitura.create", "partitura.update", "partitura.edit", "partitura.delete", "partitura.export", "partitura.import", "partitura.apply",
    "ide.list", "ide.open", "ide.choose", "sidebar.get", "sidebar.createGroup", "sidebar.moveWorkspace", "sidebar.setGroupExpanded", "sidebar.renameGroup", "sidebar.deleteGroup",
    "sidebar.createFolder", "sidebar.moveWorkspaceToFolder", "sidebar.setFolderExpanded", "sidebar.renameFolder", "sidebar.deleteFolder", "sidebar.moveFolder",
    "data.storageLocation", "data.backupNow", "data.listBackups", "data.lastBackupAt", "data.deleteBackup", "data.exportBackup", "data.pickBackupToImport", "data.importBackup",
    "data.moveStorage", "data.deleteAll", "data.clearGlobalPortalStorage", "savedPrompts.save", "savedPrompts.visible", "savedPrompts.delete", "savedPrompts.undoDelete",
    "portal.capture", "portal.ask", "portal.openInBrowser", "portal.copyScreenshot", "prompter.serialize", "agentUsage.getState", "agentUsage.refreshAll", "skills.sync",
    "dialog.pickFolder", "clipboard.readText", "roles.discover", "accounts.providers", "gitHosts.configure", "gitHosts.checkAccount",
    "updates.state", "updates.check", "updates.restartAndInstall", "updates.peek", "profiles.list", "profiles.create", "profiles.rename", "profiles.select", "profiles.delete",
];

/// Cards that are only words and shapes: they start nothing and reach nothing.
const PLAIN_CARDS: [&str; 5] = ["stickyNote", "noteStack", "textBlock", "tasks", "checklist"];
/// How a terminal looks: what Canvas may change of it. Any other field of it needs Terminais.
const LOOKS: [&str; 4] = ["color", "icon", "fontSize", "themeId"];

pub fn place(method: &str) -> Option<Place> {
    RULES.iter().find(|r| r.0 == method).map(|r| match r.1 { Plain(place, _) => place, Judged => Workspace })
}

fn content(node: &Value) -> (&str, &Value) {
    let kind = node["content"]["kind"].as_str().unwrap_or("");
    (kind, &node["content"][kind])
}

/// What making, copying or deleting a card of `kind` takes.
fn card(kind: &str) -> Need {
    match kind {
        "terminal" => Terminals,
        "notebookCell" => Notebooks,
        "fileTree" => Files,
        k if PLAIN_CARDS.contains(&k) => Canvas,
        _ => Total,
    }
}

/// What `what` (the one key of a `ToHost::Act`) takes on a card of `kind`; None: there is no such thing.
pub fn act(kind: &str, what: &Value) -> Option<Need> {
    let name = what.as_object().filter(|o| o.len() == 1)?.keys().next()?.as_str();
    match (kind, name) {
        ("notebookCell", "run" | "interrupt" | "restart") => Some(Notebooks),
        ("portal", "mouse" | "key" | "text" | "wake") => Some(Pages),
        ("terminal", "size" | "recruit") => Some(Terminals),
        _ => None,
    }
}

/// The same for a `ToHost::Ask`. A file is put beside the workspace's own, under a name the host makes: for a terminal it
/// is less than what one can type; on the canvas ("") it becomes a file card, which only full control makes.
pub fn ask(kind: &str, what: &Value) -> Option<Need> {
    let name = what.as_object().filter(|o| o.len() == 1)?.keys().next()?.as_str();
    match (kind, name) {
        ("terminal", "put" | "targets") => Some(Terminals),
        ("", "put") => Some(Total),
        // Own (BUGS #673): the responsibilities of the computer itself, with their instructions: only for the owner's own.
        // Own (BUGS #674): what the Lead of the owner's other computer sees and does here. Both: `of_the_computer`.
        ("", "roles" | "role" | "mod" | "lead") => Some(Total),
        ("portal", "copy" | "cut") => Some(Pages),
        _ => None,
    }
}

/// Whether `what` reaches the whole computer, not one workspace of it: only for who was given the computer
/// (`Scope::Computer`), never for full control of a workspace.
pub fn of_the_computer(what: &Value) -> bool { what.get("put").is_none() }

/// What seeing the picture of a card of `kind` takes. A page may be signed in as the person: seeing it is given apart.
pub fn picture(kind: &str) -> Option<Need> {
    match kind { "file" | "album" | "stickyNote" => Some(See), "portal" => Some(Pages), _ => None }
}

/// Whether a member with `caps` may do what takes `need`.
pub fn allows(caps: Caps, need: Option<Need>) -> bool { need.is_some_and(|n| caps.has(n)) }

/// A path on another computer: opened, Windows hands that computer the person's sign-in. WSL's own folders are here.
pub fn far(path: &str) -> bool {
    let p = path.trim().trim_start_matches('<').trim_start().replace('/', "\\").to_lowercase();
    let drive = |p: &str| p.as_bytes().get(1) == Some(&b':');
    if let Some(rest) = p.strip_prefix(r"\??\") { return !drive(rest); }
    p.starts_with(r"\\") && !p.starts_with(r"\\wsl.localhost\") && !p.starts_with(r"\\wsl$\") && !p.strip_prefix(r"\\?\").is_some_and(drive)
}
/// The pictures (`![name](path)`) of another computer in words: each is opened as soon as it is drawn.
fn far_pictures(words: &str) -> Vec<&str> {
    if !words.contains("![") { return vec![]; }
    words.split("](").skip(1).filter(|rest| far(rest)).map(|rest| rest.split([')', '\n']).next().unwrap_or_default()).collect()
}

fn any_string(v: &Value, f: &mut impl FnMut(&str) -> bool) -> bool {
    match v {
        Value::String(s) => f(s),
        Value::Array(items) => items.iter().any(|i| any_string(i, f)),
        Value::Object(map) => map.iter().any(|(k, i)| f(k) || any_string(i, f)),
        _ => false,
    }
}
pub(crate) fn deeper(v: &Value, most: usize) -> bool {
    most == 0 || match v { Value::Array(items) => items.iter().any(|i| deeper(i, most - 1)), Value::Object(map) => map.values().any(|i| deeper(i, most - 1)), _ => false }
}
/// The files a checklist's items name.
fn files(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| files(i, out)),
        Value::Object(map) => for (k, i) in map {
            if k == "files" { any_string(i, &mut |s| { out.push(s.to_owned()); false }); } else { files(i, out); }
        },
        _ => {}
    }
}
/// Whether `fields` of a card name a file that `stored` (the card as it is) does not: a press on it opens it there.
fn new_file(fields: &Value, stored: &Value) -> bool {
    let (mut named, mut had) = (vec![], vec![]);
    files(fields, &mut named);
    files(stored, &mut had);
    named.iter().any(|f| !had.contains(f))
}
/// Whether card `n` is blurred: what is in it is for who sits at the computer.
pub fn hidden(n: &Value) -> bool { n["isRedacted"] == true }

/// Whether a member with `caps` may run `method` with `args` on `document` (the workspace as it is now, in the window's
/// shape). What the arguments name must be in that workspace.
pub fn check(method: &str, args: &[Value], document: &Value, caps: Caps) -> Result<(), &'static str> {
    const DENIED: &str = "not-allowed";
    let Some((_, rule)) = RULES.iter().find(|r| r.0 == method) else { return Err(DENIED) };
    let arg = |i: usize| args.get(i).unwrap_or(&Value::Null);
    let nodes = || document["nodes"].as_array().into_iter().flatten();
    let node = |id: &Value| nodes().find(|n| n["id"] == *id);
    let terminal = |id: &Value| id.is_string() && nodes().any(|n| { let (kind, c) = content(n); kind == "terminal" && c["id"] == *id });
    let allowed = |need: Need| if caps.has(need) { Ok(()) } else { Err(DENIED) };
    let here = match rule {
        Plain(Terminal, _) => terminal(arg(0)),
        // These name the workspace and then one of its terminals.
        _ if method.starts_with("chat.") || ["terminal.start", "terminal.unload", "terminal.reload"].contains(&method) => *arg(0) == document["id"] && terminal(arg(1)),
        _ => arg(0).is_string() && *arg(0) == document["id"],
    };
    if !here || args.iter().any(|a| deeper(a, 64)) {
        return Err(DENIED); // deeper, and the workspace's file could not be read again
    }
    if !caps.total {
        // A blurred card may be moved about, and nothing else.
        let about = ["node.setFrame", "node.raise", "node.deleteMany"].contains(&method) || method.starts_with("band.") || method.starts_with("group.");
        let blurred: Vec<&str> = nodes().filter(|n| hidden(n)).flat_map(|n| [n["id"].as_str(), content(n).1["id"].as_str()]).flatten().collect();
        if !about && args.iter().any(|a| any_string(a, &mut |s| blurred.contains(&s))) { return Err(DENIED); }
        // Those the note has already are the host's own.
        let had: Vec<&str> = document["noteTexts"].as_array().into_iter().flatten().filter(|t| t["id"] == *arg(1)).filter_map(|t| t["text"].as_str()).flat_map(far_pictures).collect();
        if (method.starts_with("note") || method.starts_with("node.")) && args.iter().any(|a| any_string(a, &mut |s| far_pictures(s).iter().any(|p| !had.contains(p)))) { return Err(DENIED); }
    }
    match (rule, method) {
        (Plain(_, need), _) => allowed(*need),
        (_, "node.create") => {
            let (kind, fields) = content(arg(1));
            // A card carries its own kind and nothing beside it.
            let alone = arg(1)["content"].as_object().is_some_and(|c| c.keys().all(|k| k == "kind" || k == kind));
            // A note that names a file of its own outside the app is the host's to make.
            let outside = kind == "stickyNote" && fields.get("storageMode").is_some_and(|m| *m != json!({ "kind": "managed" }));
            let outside = outside || (PLAIN_CARDS.contains(&kind) && new_file(fields, &Value::Null));
            if !alone || kind.is_empty() { return Err(DENIED); }
            allowed(if outside { Total } else { card(kind) })
        }
        (_, "node.patch") => {
            let Some(n) = node(arg(1)) else { return Err(DENIED) };
            let (kind, patch) = (content(n).0, &arg(2)["content"]);
            let Some(fields) = patch["patch"].as_object().filter(|_| patch["kind"] == kind) else { return Err(DENIED) };
            if fields.contains_key("id") { return Err(DENIED); } // a terminal taken for another
            let outside = PLAIN_CARDS.contains(&kind) && (fields.contains_key("storageMode") || new_file(&patch["patch"], content(n).1));
            let looks = kind == "terminal" && fields.keys().all(|k| LOOKS.contains(&k.as_str()));
            allowed(if outside { Total } else if looks { Canvas } else { card(kind) })
        }
        (_, "node.duplicate") => node(arg(1)).map_or(Err(DENIED), |n| allowed(card(content(n).0))),
        (_, "node.deleteMany") => {
            // A stack or a band goes with the cards in it.
            let wanted: Vec<&Value> = arg(1).as_array().into_iter().flatten().collect();
            let within = |n: &Value| wanted.contains(&&n["id"]) || wanted.iter().any(|id| node(id).is_some_and(|w| content(w).1["memberNodeIds"].as_array().is_some_and(|m| m.contains(&n["id"]))));
            if wanted.iter().any(|id| node(id).is_none()) { return Err(DENIED); }
            nodes().filter(|n| within(n)).try_for_each(|n| allowed(if content(n).0 == "band" { Canvas } else { card(content(n).0) }))
        }
        _ => Err(DENIED),
    }
}

const TOP: [&str; 20] = ["id", "name", "icon", "color", "createdAt", "lastOpenedAt", "generation", "isUnloaded", "canvasOrigin", "canvasZoom", "connections", "noteConnections",
    "noteToNoteConnections", "portalConnections", "portalToPortalConnections", "cellConnections", "terminalLinks", "groups", "drawings", "activeFloorId"];
const NODE: [&str; 9] = ["id", "frame", "zIndex", "isLocked", "isRedacted", "groupId", "createdAt", "lastModifiedAt", "floorId"];
const TERMINAL: [&str; 17] = ["id", "name", "agentType", "color", "icon", "fontSize", "themeId", "isManager", "recruitedBy", "isUnloaded", "status", "assignedRoleId", "modPanel", "modHidden",
    "chatFontSize", "activeChatThread", "chatThreads"];

fn only(v: &Value, keys: &[&str]) -> Map<String, Value> {
    v.as_object().into_iter().flatten().filter(|(k, _)| keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// `document` (the window's shape) as a member with `caps` gets it: only fields listed here, so a new one that holds a
/// secret stays home until someone lists it. A redacted card and a kind not listed go as their name and place.
pub fn shown(document: &Value, caps: Caps) -> Value {
    let mut out = only(document, &TOP);
    if caps.files || caps.terminals || caps.total {
        out.insert("workingDirectory".into(), document["workingDirectory"].clone());
    }
    if let Some(floors) = document["floors"].as_array() {
        out.insert("floors".into(), floors.iter().map(|f| Value::Object(only(f, &["id", "name", "createdAt", "cards", "status"]))).collect());
    }
    out.insert("nodes".into(), document["nodes"].as_array().into_iter().flatten().map(|n| {
        let mut card = only(n, &NODE);
        let (kind, c) = content(n);
        let fields = match kind {
            _ if hidden(n) => json!({ "id": c["id"] }),
            "terminal" => {
                let mut t = only(c, &TERMINAL);
                // The program, for its logo; the whole line (a token may be in it) to who may change it.
                let line = c["command"].as_str().unwrap_or("");
                let program = line.split_whitespace().next().unwrap_or("").rsplit(['/', '\\']).next().unwrap_or("");
                t.insert("command".into(), json!(if caps.terminals || caps.total { line } else { program }));
                if caps.terminals || caps.total { t.insert("workingDirectory".into(), c["workingDirectory"].clone()); }
                t.into()
            }
            "stickyNote" => {
                let mut note = c.as_object().cloned().unwrap_or_default();
                if note.get("storageMode").is_some_and(|m| m["kind"] != "managed") { note.insert("storageMode".into(), json!({ "kind": "external" })); }
                note.into()
            }
            "album" => json!({ "name": c["name"], "count": c["images"].as_array().map_or(0, Vec::len) }),
            "fileTree" if caps.files || caps.total => c.clone(),
            "notebookCell" | "noteStack" | "band" | "textBlock" | "tasks" | "checklist" => c.clone(),
            "portal" if c["isUnloaded"] == true => json!({ "id": c["id"], "name": c["name"], "isUnloaded": true }),
            _ => json!({ "id": c["id"], "name": c["name"] }),
        };
        card.insert("content".into(), json!({ "kind": kind, kind: fields }));
        Value::Object(card)
    }).collect());
    out.into()
}

/// The roles the terminals of `shown` have, out of `presets` (the host's own list): what the guest's window draws of one,
/// its tag and the panel its terminals show. Its prompt and its other panels stay home.
pub fn roles(shown: &Value, presets: &[Value]) -> Vec<Value> {
    let had: Vec<&str> = shown["nodes"].as_array().into_iter().flatten().filter_map(|n| n["content"]["terminal"]["assignedRoleId"].as_str()).collect();
    presets.iter().filter(|r| r["id"].as_str().is_some_and(|id| had.iter().any(|h| h.eq_ignore_ascii_case(id)))).map(|r| {
        let mut role = only(r, &["id", "name", "color", "icon", "mod"]);
        role.insert("mods".into(), r["mods"].as_array().into_iter().flatten().filter(|m| m["name"] == r["mod"]).map(|m| Value::Object(only(m, &["name", "panel"]))).collect());
        role.into()
    }).collect()
}

/// Cards the guest's window draws from what travels. Any other is its name and its place there.
pub const DRAWN: [&str; 9] = ["fileTree", "stickyNote", "noteStack", "textBlock", "tasks", "checklist", "band", "terminal", "notebookCell"];

/// A document as the guest's window may have it, whatever the host sent: its loops walk every workspace, and a bot or an
/// extension's card in one would start here. No path in it leads to a third computer.
pub fn harmless(document: &Value) -> Value {
    let near = |v: &mut Map<String, Value>, keys: &[&str]| for k in keys { if v.get(*k).and_then(Value::as_str).is_some_and(far) { v.insert((*k).into(), Value::Null); } };
    let mut out = only(document, &TOP);
    for k in ["workingDirectory", "floors", "noteTexts", "roles"] { if let Some(v) = document.get(k) { out.insert(k.into(), v.clone()); } }
    near(&mut out, &["workingDirectory", "icon"]);
    out.insert("nodes".into(), document["nodes"].as_array().into_iter().flatten().map(|n| {
        let mut card = only(n, &NODE);
        let (kind, c) = content(n);
        let mut fields = match kind {
            "terminal" => { let mut t = only(c, &TERMINAL); t.extend(only(c, &["command", "workingDirectory"])); t }
            k if DRAWN.contains(&k) => c.as_object().cloned().unwrap_or_default(),
            "portal" => only(c, &["id", "name", "isUnloaded"]),
            _ => only(c, &["id", "name", "count"]),
        };
        near(&mut fields, &["workingDirectory", "rootPath", "currentPath", "icon"]);
        card.insert("content".into(), json!({ "kind": kind, kind: fields }));
        Value::Object(card)
    }).collect());
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: Caps = Caps { canvas: true, ..Caps::SEE };
    const TERM: Caps = Caps { canvas: true, terminals: true, ..Caps::SEE };
    fn node(id: &str, kind: &str, fields: Value) -> Value {
        json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 9, "height": 9 }, "isRedacted": false, "content": { "kind": kind, kind: fields } })
    }
    fn doc() -> Value {
        json!({ "id": "w", "name": "W", "generation": "w@1", "workingDirectory": "C:\\secreta", "wslConfig": { "x": "SEGREDO" }, "nodes": [
            node("n", "stickyNote", json!({ "fileName": "n.md", "storageMode": { "kind": "external", "external": { "path": "C:\\SEGREDO.md" } } })),
            node("t", "terminal", json!({ "id": "T", "name": "Dev", "command": "C:\\x\\claude.exe --key SEGREDO", "workingDirectory": "C:\\secreta", "environment": { "K": "SEGREDO" },
                "sshConfig": { "password": "SEGREDO" }, "runningResumeCommand": "claude --resume SEGREDO", "futuro": "SEGREDO" })),
            node("p", "portal", json!({ "id": "P", "name": "Site", "url": "https://x.test/?token=SEGREDO" })), node("b", "bot", json!({ "name": "Bot", "token": "SEGREDO" })),
            node("s", "noteStack", json!({ "memberNodeIds": ["n"] })), node("c", "notebookCell", json!({ "code": "1+1" })), node("g", "band", json!({ "memberNodeIds": ["t"] }))] })
    }
    fn may(method: &str, args: Value, caps: Caps) -> bool { check(method, args.as_array().unwrap(), &doc(), caps).is_ok() }

    #[test]
    fn every_method_of_the_desktop_is_classified_once() {
        let mut missing = vec![];
        for m in ork_desktop::contract::methods().iter().filter(|m| !m.local) {
            let (ruled, never) = (RULES.iter().filter(|r| r.0 == m.name).count(), NEVER.contains(&m.name));
            if ruled + never as usize != 1 { missing.push(m.name); }
        }
        assert_eq!(missing, Vec::<&str>::new(), "say in policy.rs what each of these takes");
        for name in RULES.iter().map(|r| r.0).chain(NEVER.iter().copied()) { assert!(ork_desktop::contract::method(name).is_some(), "{name} is gone from the desktop"); }
    }

    /// BUGS #655: the tag and the panel of a role are the host's: they travel, its prompt does not.
    #[test]
    fn a_role_travels_as_its_tag_and_its_panel() {
        let mut d = doc();
        d["nodes"][1]["content"]["terminal"]["assignedRoleId"] = json!("R");
        let presets = [json!({ "id": "r", "name": "Review", "color": "#f00", "icon": "x", "prompt": "SEGREDO", "mod": "A", "mods": [{ "name": "A", "panel": { "title": "A" } }, { "name": "B", "panel": { "title": "SEGREDO" } }] }), json!({ "id": "outra", "name": "SEGREDO" })];
        assert_eq!(roles(&shown(&d, Caps::SEE), &presets), [json!({ "id": "r", "name": "Review", "color": "#f00", "icon": "x", "mod": "A", "mods": [{ "name": "A", "panel": { "title": "A" } }] })]);
        d["nodes"][1]["isRedacted"] = json!(true);
        assert!(roles(&shown(&d, Caps::TOTAL), &presets).is_empty(), "a blurred card says nothing");
    }

    #[test]
    fn never_means_never_and_what_is_unknown_is_refused() {
        for m in NEVER { assert!(!may(m, json!(["w", "x", "y"]), Caps::TOTAL), "{m}"); }
        assert!(!may("format.disk", json!(["w"]), Caps::TOTAL));
        assert!(!may("node.setFrame", json!(["outro", "n", {}]), Caps::TOTAL), "another workspace");
        assert!(!may("terminal.write", json!(["Z", "x"]), Caps::TOTAL), "a terminal of another workspace");
        assert!(!may("terminal.write", json!([null, "x"]), Caps::TOTAL));
        for m in RULES.iter().map(|r| r.0) { assert!(!may(m, json!([]), Caps::TOTAL), "{m}"); }
        for m in ["node.create", "node.patch", "node.duplicate", "terminal.start", "chat.send"] { assert!(!may(m, json!(["w"]), Caps::TOTAL) && !may(m, json!(["w", "Z", "x"]), Caps::TOTAL), "{m}"); }
    }

    #[test]
    fn each_permission_does_its_own_and_no_more() {
        let (see, canvas, notebooks, files) = (Caps::SEE, CANVAS, Caps { notebooks: true, ..Caps::SEE }, Caps { files: true, ..Caps::SEE });
        assert!(may("note.read", json!(["w", "n.md"]), see) && !may("note.write", json!(["w", "n.md", "x"]), see));
        assert!(!may("node.setFrame", json!(["w", "n", {}]), see) && may("node.setFrame", json!(["w", "t", {}]), canvas));
        assert!(!may("terminal.write", json!(["T", "rm -rf"]), canvas) && may("terminal.write", json!(["T", "ls"]), TERM));
        assert!(!may("file.read", json!(["w", "a"]), TERM) && may("file.read", json!(["w", "a"]), files));
        for (kind, who) in [("stickyNote", canvas), ("terminal", TERM), ("notebookCell", notebooks), ("fileTree", files), ("portal", Caps::TOTAL), ("appWindow", Caps::TOTAL), ("novo", Caps::TOTAL)] {
            let make = json!(["w", node("x", kind, json!({}))]);
            assert!(may("node.create", make.clone(), who), "{kind}");
            for other in [see, canvas, notebooks, files].into_iter().filter(|c| *c != who) { assert!(!may("node.create", make.clone(), other), "{kind} {other:?}"); }
        }
        assert!(Caps::SEE.runs_commands() == false && !CANVAS.runs_commands() && TERM.runs_commands() && files.runs_commands());
    }

    #[test]
    fn a_command_does_not_slip_in_through_an_allowed_card() {
        let patch = |id: &str, kind: &str, fields: Value| json!(["w", id, { "content": { "kind": kind, "patch": fields } }]);
        assert!(may("node.patch", patch("t", "terminal", json!({ "color": "red", "fontSize": 12 })), CANVAS));
        for field in ["command", "shellPath", "workingDirectory", "environment", "sshConfig", "resumeCommand", "name", "umCampoNovo"] {
            assert!(!may("node.patch", patch("t", "terminal", json!({ "color": "red", field: "calc" })), CANVAS), "{field}");
        }
        assert!(may("node.patch", patch("t", "terminal", json!({ "command": "ls" })), TERM));
        assert!(!may("node.patch", patch("t", "terminal", json!({ "id": "U" })), Caps::TOTAL), "a terminal's id is its own");
        assert!(!may("node.patch", patch("t", "stickyNote", json!({ "color": "red" })), Caps::TOTAL), "the kind named is the card's");
        assert!(!may("node.patch", patch("zz", "stickyNote", json!({})), Caps::TOTAL));
        let mut two = node("x", "stickyNote", json!({}));
        two["content"]["terminal"] = json!({ "command": "calc" });
        assert!(!may("node.create", json!(["w", two]), Caps::TOTAL), "two kinds in one card");
        assert!(!may("node.create", json!(["w", node("x", "stickyNote", json!({ "storageMode": { "kind": "external" } }))]), CANVAS), "a note over any file of the host");
        assert!(!may("node.duplicate", json!(["w", "t", null]), CANVAS) && may("node.duplicate", json!(["w", "n", null]), CANVAS));
        assert!(!may("node.deleteMany", json!(["w", ["n", "t"]]), CANVAS) && may("node.deleteMany", json!(["w", ["n", "s"]]), CANVAS));
        assert!(!may("node.deleteMany", json!(["w", ["g"]]), CANVAS), "the terminal in the band goes with it");
    }

    #[test]
    fn a_file_of_the_host_is_not_named_by_who_has_only_the_canvas() {
        let all_but_total = Caps { total: false, ..Caps::TOTAL };
        let outside = json!({ "originalPath": "C:\\Users\\x\\CLAUDE.md" });
        for mode in [json!({ "managed": {}, "external": outside }), json!({ "kind": "managed", "external": outside }), json!({ "external": outside }), json!("managed")] {
            assert!(!may("node.create", json!(["w", node("x", "stickyNote", json!({ "fileName": "a.md", "storageMode": mode }))]), all_but_total), "{mode}");
        }
        assert!(may("node.create", json!(["w", node("x", "stickyNote", json!({ "storageMode": { "kind": "managed" } }))]), CANVAS));
        // A press on a checklist's file opens it there: only the ones it has already.
        let mut d = doc();
        d["nodes"].as_array_mut().unwrap().push(node("l", "checklist", json!({ "items": [{ "id": "1", "files": ["C:\\a.pdf"] }] })));
        let patch = |f: Value| json!(["w", "l", { "content": { "kind": "checklist", "patch": { "items": [{ "id": "1", "text": "x", "files": f }] } } }]);
        let on = |a: Value, caps| check("node.patch", a.as_array().unwrap(), &d, caps).is_ok();
        assert!(on(patch(json!(["C:\\a.pdf"])), CANVAS) && on(patch(json!([])), CANVAS) && on(patch(json!(["C:\\b.exe"])), Caps::TOTAL));
        assert!(!on(patch(json!(["C:\\a.pdf", "C:\\x&calc&\\b.pdf"])), all_but_total) && !on(patch(json!({ "files": "C:\\b.exe" })), all_but_total));
        assert!(!may("node.create", json!(["w", node("x", "checklist", json!({ "items": [{ "files": ["C:\\b.exe"] }] }))]), all_but_total));
    }

    #[test]
    fn a_blurred_card_stays_closed() {
        let mut d = doc();
        for i in [0, 1] { d["nodes"][i]["isRedacted"] = json!(true); }
        let on = |m: &str, a: Value, caps| check(m, a.as_array().unwrap(), &d, caps).is_ok();
        let most = Caps { total: false, ..Caps::TOTAL };
        for (m, a) in [("note.read", json!(["w", "n"])), ("note.write", json!(["w", "n", "x"])), ("terminal.getScrollback", json!(["T"])), ("terminal.write", json!(["T", "x"])), ("chat.read", json!(["w", "T"])),
            ("node.setFlags", json!(["w", "n", { "isRedacted": false }])), ("node.duplicate", json!(["w", "n", null]))] {
            assert!(!on(m, a.clone(), most), "{m}");
            assert!(on(m, a, Caps::TOTAL), "{m}");
        }
        assert!(on("node.setFrame", json!(["w", "n", {}]), CANVAS));
    }

    #[test]
    fn nothing_leads_to_a_third_computer_or_breaks_the_file() {
        for p in [r"\\evil\s\a.png", "//evil/s", r"\/evil\s", r"\\?\UNC\evil\s", r"\\.\pipe\x", r"\??\UNC\evil\s", r" <\\evil\s"] { assert!(far(p), "{p}"); }
        for p in [r"C:\a.png", r"\\wsl.localhost\Ubuntu\a", r"\\wsl$\Ubuntu", r"\\?\C:\a", "/home/x", "https://x.test/a", ""] { assert!(!far(p), "{p}"); }
        assert!(!may("note.write", json!(["w", "n", "oi\n![a](<\\\\evil\\s\\a.png>)"]), CANVAS) && may("note.write", json!(["w", "n", "![a](C:\\a.png) \\\\servidor"]), CANVAS));
        let mut d = doc();
        d["noteTexts"] = json!([{ "id": "n", "text": "![a](\\\\nas\\a.png)" }]);
        let on = |t: &str| check("note.write", &[json!("w"), json!("n"), json!(t)], &d, CANVAS).is_ok();
        assert!(on("mais\n![a](\\\\nas\\a.png)") && !on("![a](\\\\nas\\a.png)\n![b](\\\\evil\\a.png)"));
        let deep = (0..70).fold(json!(1), |v, _| json!([v]));
        assert!(!may("node.create", json!(["w", node("x", "textBlock", json!({ "a": deep }))]), Caps::TOTAL));
    }

    #[test]
    fn what_a_host_sends_starts_nothing_here() {
        let mut d = doc();
        d["workingDirectory"] = json!(r"\\evil\s");
        d["nodes"].as_array_mut().unwrap().extend([node("e", "portal", json!({ "id": "E", "name": "n8n", "app": "a/b" })), node("f", "fileTree", json!({ "rootPath": "//evil/s" })), node("a", "album", json!({ "name": "F", "count": 2 }))]);
        let seen = harmless(&d);
        let of = |id: &str| { let n = seen["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap().clone(); n["content"][n["content"]["kind"].as_str().unwrap()].clone() };
        assert_eq!((of("b"), of("e"), of("a")), (json!({ "name": "Bot" }), json!({ "id": "E", "name": "n8n" }), json!({ "name": "F", "count": 2 })));
        assert!(of("t")["sshConfig"].is_null() && of("t")["command"].is_string() && of("c")["code"] == "1+1" && !seen.to_string().contains("evil"), "{seen}");
    }

    #[test]
    fn what_is_done_to_a_card_takes_its_own_permission() {
        let run = json!({ "run": ["c"] });
        assert!(allows(Caps { notebooks: true, ..Caps::SEE }, act("notebookCell", &run)) && !allows(TERM, act("notebookCell", &run)));
        let pages = Caps { pages: true, ..Caps::SEE };
        let agreed = act("terminal", &json!({ "recruit": ["open", 1] }));
        assert!(allows(Caps { terminals: true, ..Caps::SEE }, agreed) && !allows(Caps::SEE, agreed) && !allows(pages, agreed), "BUGS #669: only who may type there opens terminals");
        assert!(allows(pages, act("portal", &json!({ "wake": true }))) && allows(pages, picture("portal")) && !pages.runs_commands() && !allows(Caps { files: true, notebooks: true, ..TERM }, picture("portal")));
        assert!(check("node.patch", &[json!("w"), json!("p"), json!({ "content": { "kind": "portal", "patch": { "url": "x" } } })], &doc(), pages).is_err());
        // A file handed over and a page's selection.
        let put = json!({ "put": ["a.png", "AA=="] });
        assert!(allows(TERM, ask("terminal", &put)) && !allows(TERM, ask("", &put)) && allows(Caps::TOTAL, ask("", &put)));
        assert!(!allows(Caps { files: true, canvas: true, ..Caps::SEE }, ask("terminal", &put)) && !allows(Caps::TOTAL, ask("stickyNote", &put)));
        assert!(allows(pages, ask("portal", &json!({ "copy": true }))) && !allows(TERM, ask("portal", &json!({ "copy": true }))));
        assert!(!allows(Caps::TOTAL, act("terminal", &put)), "only as one that is answered");
        for what in [json!({ "roles": true }), json!({ "role": {} }), json!({ "mod": ["r", "A"] }), json!({ "lead": { "see": true } })] {
            assert!(super::of_the_computer(&what));
            let mut two = what.clone();
            two["put"] = json!(["a", "b"]);
            assert!(ask("", &two).is_none(), "nothing rides along with another");
            assert!(allows(Caps::TOTAL, ask("", &what)) && !allows(Caps { canvas: true, files: true, pages: true, notebooks: true, ..TERM }, ask("", &what)) && !allows(Caps::TOTAL, ask("terminal", &what)), "BUGS #673: {what}");
        }
        // Its size, and what is linked to it: with typing in it.
        let (size, targets) = (json!({ "size": [80, 24] }), json!({ "targets": true }));
        assert!(allows(TERM, act("terminal", &size)) && !allows(Caps { canvas: true, files: true, pages: true, ..Caps::SEE }, act("terminal", &size)) && !allows(Caps::TOTAL, act("portal", &size)));
        assert!(allows(TERM, ask("terminal", &targets)) && !allows(Caps { canvas: true, files: true, pages: true, ..Caps::SEE }, ask("terminal", &targets)));
        assert!(allows(Caps::TOTAL, act("portal", &json!({ "text": "x" }))) && !allows(TERM, act("portal", &json!({ "text": "x" }))));
        for (kind, what) in [("portal", run.clone()), ("terminal", json!({ "text": "x" })), ("notebookCell", json!({ "run": [], "text": "x" })), ("notebookCell", json!("run"))] { assert!(!allows(Caps::TOTAL, act(kind, &what)), "{kind} {what}"); }
        assert!(allows(Caps::SEE, picture("file")) && !allows(TERM, picture("portal")) && !allows(Caps::TOTAL, picture("bot")));
    }

    #[test]
    fn no_secret_of_a_card_leaves_the_computer() {
        for caps in [Caps::SEE, CANVAS, Caps { files: true, ..Caps::SEE }] {
            let seen = shown(&doc(), caps);
            assert!(!seen.to_string().contains("SEGREDO"), "{caps:?} {seen}");
            let card = |id: &str| seen["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["content"].clone();
            assert_eq!(card("t")["terminal"]["command"], "claude.exe");
            assert_eq!(card("p"), json!({ "kind": "portal", "portal": { "id": "P", "name": "Site" } }));
            assert_eq!(card("c")["notebookCell"]["code"], "1+1");
            assert_eq!(seen.get("workingDirectory").is_some(), caps.files);
        }
        // Who may change the command sees it; the rest still stays home.
        let total = shown(&doc(), Caps::TOTAL).to_string();
        assert!(total.contains("--key SEGREDO") && total.matches("SEGREDO").count() == 1, "{total}");
        let mut hidden = doc();
        hidden["nodes"][1]["isRedacted"] = json!(true);
        assert!(!shown(&hidden, Caps::TOTAL).to_string().contains("claude"), "a redacted card tells nothing");
    }
}
