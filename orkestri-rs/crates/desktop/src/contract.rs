//! Port of desktop/contract.cjs: the one table of what the page may ask the desktop for.
use ork_store::StoreError;
use serde_json::Value;
use std::sync::OnceLock;

pub const VERSION: u32 = 1;

pub const EVENTS: [&str; 15] = ["terminal.onExit", "terminal.onMemory", "terminal.onData", "terminal.onSessionState", "terminal.onStopped", "core.transferActive", "core.asksInFlight",
    "updates.onProgress", "workspace.onChanged", "preferences.onChanged", "note.onChanged", "agentUsage.onState", "chat.onChanged", "routine.onChanged", "app.onQuitting"];

pub fn fail(code: &str, at: &str) -> StoreError {
    StoreError::new("ContractError", code, Some(format!("Bridge contract: {code} at {at}")))
}

#[derive(Clone)]
pub enum T {
    Text(usize),
    Id,
    Bool,
    Num,
    Pid,
    Nullable(Box<T>),
    OneOf(&'static [&'static str]),
    List(Box<T>, usize),
    Shape(Vec<(&'static str, T)>),
    Json(usize),
    ProfileId,
    ProfileName,
}

pub struct Method {
    pub name: &'static str,
    pub mutates: bool,
    pub local: bool,
    pub args: Vec<T>,
}

fn utf16(s: &str) -> usize {
    s.encode_utf16().count()
}
fn controls(s: &str) -> bool {
    s.chars().any(|c| c <= '\u{1f}' || c == '\u{7f}')
}

impl T {
    pub fn check(&self, v: &Value, at: &str) -> Result<(), StoreError> {
        let wrong = || Err(fail("wrong-type", at));
        match self {
            T::Text(max) => match v.as_str() {
                None => wrong(),
                Some(s) if utf16(s) > *max => Err(fail("too-large", at)),
                _ => Ok(()),
            },
            T::Id => {
                T::Text(200).check(v, at)?;
                let s = v.as_str().unwrap();
                if s.is_empty() || controls(s) { wrong() } else { Ok(()) }
            }
            T::Bool => if v.is_boolean() { Ok(()) } else { wrong() },
            T::Num => if v.is_number() { Ok(()) } else { wrong() },
            T::Pid => match v.as_f64() {
                Some(n) if n.fract() == 0.0 && n > 0.0 && n <= 9007199254740991.0 => Ok(()),
                _ => wrong(),
            },
            T::Nullable(t) => if v.is_null() { Ok(()) } else { t.check(v, at) },
            T::OneOf(values) => if v.as_str().is_some_and(|s| values.contains(&s)) { Ok(()) } else { wrong() },
            T::List(t, max) => {
                let Some(items) = v.as_array() else { return wrong() };
                if items.len() > *max {
                    return Err(fail("too-large", at));
                }
                items.iter().enumerate().try_for_each(|(i, item)| t.check(item, &format!("{at}[{i}]")))
            }
            T::Shape(fields) => {
                let Some(map) = v.as_object() else { return wrong() };
                for key in map.keys() {
                    if !fields.iter().any(|(k, _)| k == key) {
                        return Err(fail("unknown-field", &format!("{at}.{key}")));
                    }
                }
                for (key, t) in fields {
                    let Some(value) = map.get(*key) else { return Err(fail("missing-field", &format!("{at}.{key}"))) };
                    t.check(value, &format!("{at}.{key}"))?;
                }
                Ok(())
            }
            T::Json(max) => {
                if !v.is_object() {
                    return wrong();
                }
                if utf16(&serde_json::to_string(v).unwrap()) > *max { Err(fail("too-large", at)) } else { Ok(()) }
            }
            T::ProfileId => match v.as_str() {
                Some(s) if s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') => Ok(()),
                _ => wrong(),
            },
            T::ProfileName => {
                let Some(s) = v.as_str().filter(|s| !s.trim().is_empty() && !controls(s)) else { return wrong() };
                if s.trim().chars().count() > 80 { Err(fail("too-large", at)) } else { Ok(()) }
            }
        }
    }
}

fn table() -> Vec<Method> {
    use T::*;
    let text = Text;
    let file_path = || Text(1024);
    let n = |t: T| Nullable(Box::new(t));
    let list = |t: T, max| List(Box::new(t), max);
    let xy = || Shape(vec![("x", Num), ("y", Num)]);
    let rect = || Shape(vec![("x", Num), ("y", Num), ("width", Num), ("height", Num)]);
    let node = || Shape(vec![("id", Id), ("frame", rect()), ("zIndex", Num), ("isLocked", Bool), ("isRedacted", Bool), ("groupId", n(Id)),
        ("createdAt", text(64)), ("lastModifiedAt", text(64)), ("content", Json(262144))]);
    let segments = || list(Json(65536), 500);
    let r = |name, args: Vec<T>| Method { name, mutates: false, local: false, args };
    let w = |name, args: Vec<T>| Method { name, mutates: true, local: false, args };
    vec![
        r("workspace.create", vec![Shape(vec![("name", text(200)), ("icon", text(64)), ("color", text(32)), ("workingDirectory", file_path()), ("locationType", OneOf(&["local"])), ("localTmux", Bool)])]),
        r("workspace.list", vec![]),
        r("workspace.switch", vec![Id]),
        r("workspace.delete", vec![Id]),
        w("workspace.rename", vec![Id, text(200)]),
        // Own (owner, 2026-11-18): the picture chosen in the new-workspace box, `picture:<file of its media folder>`.
        w("workspace.setIcon", vec![Id, text(64)]),
        // Own (owner request 2026-11-20, BUGS #121): the rows of a workspace's menu (workspace_menu.rs).
        w("workspace.setPinned", vec![Id, Bool]),
        w("workspace.update", vec![Id, Shape(vec![("name", text(200)), ("icon", text(64)), ("color", text(32)), ("workingDirectory", file_path())])]),
        w("workspace.setUnloaded", vec![Id, Bool]),
        // Own (owner request 2026-11-22, BUGS #138): the WSL distribution its terminals run in, or null for this computer.
        w("workspace.setWsl", vec![Id, n(text(200))]),
        r("workspace.duplicate", vec![Id]),
        w("workspace.fromNodes", vec![Id, list(Id, 500)]), // Own (BUGS #423)
        w("workspace.moveNodes", vec![Id, list(Id, 500), Id]), // Own (BUGS #454)
        w("workspace.archive", vec![Id, list(Id, 500)]), // Own (BUGS #486)
        w("workspace.unarchive", vec![Id, Id, n(xy())]), // Own (BUGS #486)
        r("workspace.export", vec![Id]),
        r("workspace.import", vec![]),
        r("workspace.getActiveId", vec![]),
        r("workspace.setCamera", vec![Id, xy(), Num]),
        // simple: Own (owner request 2026-11-19): the mode and the tabs and splits of the simple view (app simple/).
        r("workspace.setSimpleView", vec![Id, Json(65536)]),
        w("node.create", vec![Id, node()]),
        w("node.patch", vec![Id, Id, Json(262144)]),
        w("node.deleteMany", vec![Id, list(Id, 500)]),
        w("node.duplicate", vec![Id, Id, n(xy())]),
        w("node.setFrame", vec![Id, Id, rect()]),
        w("node.setFlags", vec![Id, Id, Json(256)]),
        // Own (owner request 2026-11-18): the shortcut "Elevar elemento" puts a card in front of the others.
        w("node.raise", vec![Id, Id]),
        w("band.create", vec![Id, list(Id, 50)]),
        w("band.select", vec![Id, Id, Id]),
        w("band.move", vec![Id, Id, xy()]),
        w("band.resize", vec![Id, Id, rect()]),
        w("band.dissolve", vec![Id, Id]),
        w("band.update", vec![Id, Id, Json(2000)]),
        w("noteStack.create", vec![Id, list(Id, 500)]),
        w("noteStack.front", vec![Id, Id, Id]),
        w("noteStack.spill", vec![Id, Id, Id, n(xy())]),
        w("noteStack.unstack", vec![Id, Id]),
        w("noteStack.rename", vec![Id, Id, n(text(200))]),
        w("noteStack.insert", vec![Id, Id, Id, n(Id)]),
        w("noteStack.drop", vec![Id, Id, Id]),
        w("noteStack.reorder", vec![Id, Id, Num, Num]),
        w("group.create", vec![Id, list(Id, 500)]),
        w("group.dissolve", vec![Id, list(Id, 500)]),
        w("group.update", vec![Id, Id, Json(2000)]),
        w("group.restore", vec![Id, Json(200000)]),
        w("band.addMembers", vec![Id, Id, list(Id, 50), Bool]),
        w("band.removeMember", vec![Id, Id, Id, n(xy())]),
        w("band.moveMember", vec![Id, Id, Id, Num]),
        w("band.moveMemberTo", vec![Id, Id, Id, Id]),
        w("connection.createTerminalConnection", vec![Id, Id, Id]),
        w("connection.createNoteConnection", vec![Id, Id, Id]),
        w("connection.createNoteToNoteConnection", vec![Id, Id, Id]),
        w("connection.createPortalConnection", vec![Id, Id, Id]),
        w("connection.createPortalToPortalConnection", vec![Id, Id, Id]),
        // Own (owner request 2026-11-19, BUGS #75): two notebook cells of a pipeline, the first runs before the second.
        w("connection.createCellConnection", vec![Id, Id, Id]),
        // Own (owner report 52): a terminal linked to anything on the canvas: a card id, a group or drawing id, or a region.
        w("connection.createTerminalLink", vec![Id, Id, Json(2000)]),
        w("connection.delete", vec![Id, Id]),
        w("connection.setColor", vec![Id, Id, n(text(7))]),
        w("drawing.create", vec![Id, Json(262144)]),
        w("drawing.patch", vec![Id, Id, Json(65536)]),
        w("drawing.deleteMany", vec![Id, list(Id, 500)]),
        r("terminal.write", vec![Id, text(100000)]),
        r("terminal.getScrollback", vec![Id]),
        r("terminal.kill", vec![Id]),
        r("terminal.processList", vec![Id]),
        r("terminal.processStop", vec![Id, Pid, text(64)]),
        r("terminal.sessionState", vec![Id]),
        r("terminal.resize", vec![Id, Num, Num]),
        r("terminal.start", vec![Id, Id]),
        w("terminal.unload", vec![Id, Id]),
        w("terminal.reload", vec![Id, Id]),
        r("note.read", vec![Id, Id]),
        w("note.write", vec![Id, Id, text(1000000)]),
        r("note.mediaDir", vec![Id]),
        r("note.importImage", vec![Id, text(4096)]),
        w("note.rename", vec![Id, Id, text(200)]),
        w("note.moveFile", vec![Id, Id]),
        w("note.saveInApp", vec![Id, Id]),
        r("file.list", vec![Id, file_path()]),
        r("file.read", vec![Id, file_path()]),
        r("file.write", vec![Id, file_path(), text(2097152)]),
        r("file.delete", vec![Id, file_path()]),
        r("file.reveal", vec![Id, file_path()]),
        r("file.search", vec![Id, file_path(), text(200)]),
        r("file.revealAttachment", vec![Id, Id]),
        r("file.openAttachment", vec![Id, Id]),
        r("note.reveal", vec![Id, Id]),
        r("preferences.get", vec![]),
        r("preferences.set", vec![Json(262144)]),
        r("appState.get", vec![]),
        r("routine.list", vec![]),
        r("routine.save", vec![Json(65536)]),
        r("routine.setEnabled", vec![Id, Bool]),
        r("routine.delete", vec![Id]),
        r("routine.run", vec![Id]),
        r("routine.clearHistory", vec![]),
        r("partitura.list", vec![]),
        w("partitura.create", vec![Id, Json(65536)]),
        w("partitura.update", vec![Id, Id, list(Id, 2000)]),
        r("partitura.edit", vec![Id, Json(65536)]),
        r("partitura.delete", vec![Id]),
        r("partitura.export", vec![Id]),
        r("partitura.import", vec![]),
        w("partitura.apply", vec![Id, Id, xy()]),
        r("ide.list", vec![]),
        r("ide.open", vec![Id]),
        w("ide.choose", vec![Id, Id]),
        r("sidebar.get", vec![]),
        r("sidebar.createGroup", vec![text(200)]),
        r("sidebar.moveWorkspace", vec![Id, n(Id), n(Id)]),
        r("sidebar.setGroupExpanded", vec![Id, Bool]),
        r("sidebar.renameGroup", vec![Id, text(200)]),
        r("sidebar.deleteGroup", vec![Id]),
        r("sidebar.createFolder", vec![text(200), n(Id), n(Id)]),
        r("sidebar.moveWorkspaceToFolder", vec![Id, Id]),
        r("sidebar.setFolderExpanded", vec![Id, Bool]),
        r("sidebar.renameFolder", vec![Id, text(200)]),
        r("sidebar.deleteFolder", vec![Id]),
        r("sidebar.moveFolder", vec![Id, n(Id)]),
        r("appState.setOnboardingCompleted", vec![Bool]),
        r("appState.setHasSeenFloorOnboarding", vec![Bool]),
        w("floor.create", vec![Id, Json(4096)]),
        w("floor.switch", vec![Id, n(Id)]),
        w("floor.rename", vec![Id, Id, text(200)]),
        w("floor.delete", vec![Id, Id]),
        w("floor.deleteIsolated", vec![Id, Id, Json(1000)]),
        w("floor.land", vec![Id, Id, Json(1000)]),
        r("floor.inspect", vec![Id, Id, n(text(250))]),
        r("floor.canIsolate", vec![Id]),
        r("floor.unload", vec![Id, n(Id)]),
        w("floor.setStatus", vec![Id, Id, n(Shape(vec![("state", text(40)), ("text", text(500))]))]),
        r("data.storageLocation", vec![]),
        r("data.backupNow", vec![]),
        r("data.listBackups", vec![]),
        r("data.lastBackupAt", vec![]),
        r("data.deleteBackup", vec![file_path()]),
        r("data.exportBackup", vec![]),
        r("data.pickBackupToImport", vec![]),
        r("data.importBackup", vec![file_path(), text(32)]),
        r("data.moveStorage", vec![]),
        r("data.deleteAll", vec![]),
        r("data.clearGlobalPortalStorage", vec![]),
        r("savedPrompts.save", vec![Json(262144), n(Json(262144))]),
        r("savedPrompts.visible", vec![Id]),
        r("savedPrompts.delete", vec![Json(262144)]),
        r("savedPrompts.undoDelete", vec![text(200)]),
        r("portal.capture", vec![Id, Id, Pid, rect()]),
        r("portal.ask", vec![Id, Id, Id, Id, text(20000)]),
        r("portal.openInBrowser", vec![Id, Id]),
        r("portal.copyScreenshot", vec![Id, Id, Pid]),
        r("chat.read", vec![Id, Id]),
        r("chat.send", vec![Id, Id, text(100000)]),
        r("chat.clear", vec![Id, Id, n(Num)]),
        r("prompter.serialize", vec![Id, segments()]),
        r("prompter.deliver", vec![Id, text(200000), segments()]),
        w("agent.assignRole", vec![Id, n(Id)]),
        r("agentUsage.getState", vec![]),
        r("agentUsage.refreshAll", vec![]),
        r("skills.sync", vec![]),
        r("dialog.pickFolder", vec![n(text(4096))]),
        r("clipboard.readText", vec![]),
        r("roles.discover", vec![Id]),
        r("accounts.providers", vec![]),
        r("gitHosts.configure", vec![]),
        r("gitHosts.checkAccount", vec![text(200)]),
        r("updates.state", vec![]),
        r("updates.check", vec![]),
        r("updates.restartAndInstall", vec![]),
        r("updates.peek", vec![]), // Own (owner request 2026-11-19): the "what's new" panel's check, without the download
        r("profiles.list", vec![]),
        r("profiles.create", vec![ProfileName]),
        r("profiles.rename", vec![ProfileId, ProfileName]),
        r("profiles.select", vec![ProfileId]),
        r("profiles.delete", vec![ProfileId]),
        Method { name: "pathForFile", mutates: false, local: true, args: vec![] },
    ]
}

pub fn methods() -> &'static [Method] {
    static TABLE: OnceLock<Vec<Method>> = OnceLock::new();
    TABLE.get_or_init(table)
}

pub fn method(name: &str) -> Option<&'static Method> {
    methods().iter().find(|m| m.name == name)
}

pub fn validate(method_name: &str, args: &[Value]) -> Result<&'static Method, StoreError> {
    let m = method(method_name).filter(|m| !m.local).ok_or_else(|| fail("unknown-method", method_name))?;
    if args.len() != m.args.len() {
        return Err(fail("argument-count", method_name));
    }
    for (i, (t, v)) in m.args.iter().zip(args).enumerate() {
        t.check(v, &format!("{method_name}[{i}]"))?;
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const U: &str = "0f6f3c1e-7a51-4d3e-9a5b-2c1d7e8f9a10";
    const U2: &str = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    fn workspace() -> Value {
        json!({ "name": "Fixture", "icon": "terminal", "color": "purple", "workingDirectory": "C:\\work", "locationType": "local", "localTmux": false })
    }
    fn node() -> Value {
        json!({ "id": U2, "frame": { "x": 40, "y": 40, "width": 640, "height": 420 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null,
            "createdAt": "2026-11-16T12:00:00.000Z", "lastModifiedAt": "2026-11-16T12:00:00.000Z", "content": { "kind": "stickyNote", "stickyNote": { "id": U2, "fileName": "", "text": "" } } })
    }
    // One valid call per method, in the shapes the own smokes pass.
    fn valid() -> Vec<(&'static str, Value)> {
        let prompt = json!({ "name": "Own prompt", "description": "Local", "text": "Explain.", "workspaceId": U, "extraFrontmatter": [] });
        let text = json!([{ "kind": "text", "text": "hello" }]);
        vec![
            ("workspace.create", json!([workspace()])), ("workspace.list", json!([])), ("workspace.switch", json!([U])), ("workspace.delete", json!([U])), ("workspace.getActiveId", json!([])),
            ("workspace.rename", json!([U, "Renomeado"])), ("workspace.setIcon", json!([U, "picture:a.png"])), ("workspace.setCamera", json!([U, { "x": 12, "y": -8 }, 1.25])),
            ("workspace.setSimpleView", json!([U, { "mode": "simple", "tabs": [U2], "panes": [U2], "focus": 0 }])), // simple
            ("workspace.setPinned", json!([U, true])), ("workspace.update", json!([U, { "name": "Site", "icon": "globe", "color": "#ff3b30", "workingDirectory": "C:\\site" }])),
            ("workspace.setUnloaded", json!([U, true])), ("workspace.setWsl", json!([U, "Ubuntu"])), ("workspace.duplicate", json!([U])), ("workspace.fromNodes", json!([U, [U2]])), ("workspace.moveNodes", json!([U, [U2], U2])), ("workspace.archive", json!([U, [U2]])), ("workspace.unarchive", json!([U, U2, { "x": 1, "y": 2 }])), ("workspace.export", json!([U])), ("workspace.import", json!([])),
            ("drawing.create", json!([U, { "tool": "rectangle" }])), ("drawing.patch", json!([U, U2, { "color": "#FF3B30" }])), ("drawing.deleteMany", json!([U, [U2]])),
            ("node.create", json!([U, node()])), ("node.patch", json!([U, U2, { "content": { "kind": "terminal", "patch": { "isManager": true } } }])), ("node.deleteMany", json!([U, [U2]])),
            ("node.duplicate", json!([U, U2, { "x": 10, "y": 20 }])), ("node.setFrame", json!([U, U2, { "x": 40, "y": 40, "width": 640, "height": 420 }])), ("node.setFlags", json!([U, U2, { "isLocked": true }])), ("node.raise", json!([U, U2])),
            ("band.create", json!([U, [U, U2]])), ("band.select", json!([U, U2, U])), ("band.move", json!([U, U2, { "x": 1, "y": 2 }])), ("band.resize", json!([U, U2, { "x": 1, "y": 2, "width": 600, "height": 300 }])),
            ("band.dissolve", json!([U, U2])), ("band.update", json!([U, U2, { "name": "Equipe" }])), ("noteStack.create", json!([U, [U, U2]])), ("noteStack.front", json!([U, U2, U])),
            ("noteStack.spill", json!([U, U2, U, null])), ("noteStack.unstack", json!([U, U2])), ("noteStack.rename", json!([U, U2, "Pesquisa"])), ("noteStack.insert", json!([U, U2, U, null])),
            ("noteStack.drop", json!([U, U2, U])), ("noteStack.reorder", json!([U, U2, 0, 1])), ("group.create", json!([U, [U, U2]])), ("group.dissolve", json!([U, [U]])),
            ("group.update", json!([U, U2, { "name": "Pesquisa" }])), ("group.restore", json!([U, { "groups": [], "members": {} }])), ("band.addMembers", json!([U, U2, [U], false])),
            ("band.removeMember", json!([U, U2, U, null])), ("band.moveMember", json!([U, U2, U, 0])), ("band.moveMemberTo", json!([U, U2, U, U2])),
            ("connection.createTerminalConnection", json!([U, U2, U])), ("connection.createNoteConnection", json!([U, U2, U])), ("connection.createNoteToNoteConnection", json!([U, U2, U])),
            ("connection.createPortalConnection", json!([U, U2, U])), ("connection.createPortalToPortalConnection", json!([U, U2, U])), ("connection.createCellConnection", json!([U, U2, U])), ("connection.createTerminalLink", json!([U, U2, { "x": 0, "y": 0, "width": 10, "height": 10 }])), ("connection.delete", json!([U, U2])), ("connection.setColor", json!([U, U2, "#FF3B30"])),
            ("terminal.write", json!([U2, "echo ok\r"])), ("terminal.getScrollback", json!([U2])), ("terminal.kill", json!([U2])), ("terminal.processList", json!([U2])),
            ("terminal.processStop", json!([U2, 4321, "134000000000000000"])), ("terminal.sessionState", json!([U2])), ("terminal.resize", json!([U2, 120, 30])), ("terminal.start", json!([U, U2])),
            ("terminal.unload", json!([U, U2])), ("terminal.reload", json!([U, U2])),
            ("note.read", json!([U, U2])), ("note.write", json!([U, U2, "Orkestri local core"])), ("note.mediaDir", json!([U])), ("note.importImage", json!([U, "C:\\work\\a.png"])),
            ("note.rename", json!([U, U2, "Nota renomeada"])), ("note.moveFile", json!([U, U2])), ("note.saveInApp", json!([U, U2])),
            ("file.list", json!([U, "C:\\work"])), ("file.read", json!([U, "C:\\work\\a.md"])), ("file.write", json!([U, "C:\\work\\a.md", "# A"])), ("file.delete", json!([U, "C:\\work\\a.md"])),
            ("file.reveal", json!([U, "C:\\work\\a.md"])), ("file.search", json!([U, "C:\\work", "util"])), ("file.revealAttachment", json!([U, U2])), ("file.openAttachment", json!([U, U2])), ("note.reveal", json!([U, U2])),
            ("preferences.get", json!([])), ("preferences.set", json!([{ "appLanguage": "en", "confirmBeforeQuitting": false }])), ("appState.get", json!([])), ("appState.setOnboardingCompleted", json!([true])),
            ("appState.setHasSeenFloorOnboarding", json!([true])), ("floor.create", json!([U, { "name": "Andar" }])), ("floor.switch", json!([U, null])), ("floor.rename", json!([U, U2, "Andar Dois"])),
            ("floor.delete", json!([U, U2])), ("floor.deleteIsolated", json!([U, U2, { "keepFolder": true }])), ("floor.land", json!([U, U2, { "target": "main" }])), ("floor.inspect", json!([U, U2, null])),
            ("floor.canIsolate", json!([U])), ("floor.unload", json!([U, null])), ("routine.list", json!([])),
            ("routine.save", json!([{ "name": "Rotina", "prompt": "x", "workspaceId": U, "terminalId": null, "schedule": { "kind": "daily", "hour": 9, "minute": 0 } }])),
            ("routine.setEnabled", json!([U, false])), ("routine.delete", json!([U])), ("routine.run", json!([U])), ("routine.clearHistory", json!([])),
            ("partitura.list", json!([])), ("partitura.import", json!([])), ("partitura.create", json!([U, { "name": "Uma", "ids": [U2] }])), ("partitura.update", json!([U, U2, [U]])),
            ("partitura.edit", json!([U, { "name": "Outra", "workspaceId": null }])), ("partitura.delete", json!([U])), ("partitura.export", json!([U])),
            ("partitura.apply", json!([U, U2, { "x": 1, "y": 2 }])), ("ide.list", json!([])), ("ide.open", json!([U])), ("ide.choose", json!([U, "zed"])), ("sidebar.get", json!([])),
            ("sidebar.createGroup", json!(["Grupo"])), ("sidebar.moveWorkspace", json!([U, U2, null])), ("sidebar.setGroupExpanded", json!([U, false])), ("sidebar.renameGroup", json!([U, "Outro"])),
            ("sidebar.deleteGroup", json!([U])), ("sidebar.createFolder", json!(["Nova Pasta", U, null])), ("sidebar.moveWorkspaceToFolder", json!([U, U2])), ("sidebar.setFolderExpanded", json!([U, false])),
            ("sidebar.renameFolder", json!([U, "Clientes"])), ("sidebar.deleteFolder", json!([U])), ("sidebar.moveFolder", json!([U, null])), ("floor.setStatus", json!([U, U2, { "state": "blocked", "text": "x" }])),
            ("data.storageLocation", json!([])), ("data.backupNow", json!([])), ("data.listBackups", json!([])), ("data.lastBackupAt", json!([])), ("data.deleteBackup", json!(["C:\\backups\\a.zip"])),
            ("data.exportBackup", json!([])), ("data.pickBackupToImport", json!([])), ("data.importBackup", json!(["C:\\backups\\a.zip", "full"])), ("data.moveStorage", json!([])),
            ("data.deleteAll", json!([])), ("data.clearGlobalPortalStorage", json!([])),
            ("savedPrompts.save", json!([prompt, null])), ("savedPrompts.visible", json!([U])), ("savedPrompts.delete", json!([prompt])), ("savedPrompts.undoDelete", json!(["deletion-1"])),
            ("prompter.serialize", json!([U, text])), ("prompter.deliver", json!([U2, "hello", text])),
            ("agent.assignRole", json!([U2, "smoke-reviewer"])), ("agentUsage.getState", json!([])), ("agentUsage.refreshAll", json!([])), ("accounts.providers", json!([])),
            ("gitHosts.configure", json!([])), ("gitHosts.checkAccount", json!(["missing-provider"])),
            ("updates.state", json!([])), ("updates.check", json!([])), ("updates.restartAndInstall", json!([])), ("updates.peek", json!([])),
            ("skills.sync", json!([])), ("dialog.pickFolder", json!([null])), ("clipboard.readText", json!([])), ("chat.read", json!([U, U2])), ("chat.send", json!([U, U2, "oi"])),
            ("chat.clear", json!([U, U2, null])), ("portal.openInBrowser", json!([U, U2])), ("portal.copyScreenshot", json!([U, U2, 7])),
            ("portal.capture", json!([U, U2, 7, { "x": 0, "y": 0, "width": 10, "height": 10 }])), ("portal.ask", json!([U, U2, U, U2, "o que é isto?"])), ("roles.discover", json!([U])),
            ("profiles.list", json!([])), ("profiles.create", json!(["Trabalho"])), ("profiles.rename", json!([U, "Trabalho"])), ("profiles.select", json!([U])), ("profiles.delete", json!([U])),
        ]
    }
    fn args(v: &Value) -> Vec<Value> {
        v.as_array().unwrap().clone()
    }
    fn refuses(code: &str, method: &str, a: Value) {
        let e = validate(method, &args(&a)).err().unwrap_or_else(|| panic!("{method} {code}"));
        assert_eq!((e.name, e.code.as_str()), ("ContractError", code), "{method} {code}");
    }

    #[test]
    fn the_table_holds_the_methods_and_events() {
        // The inventory of the old app is a file outside this crate; the table itself is the reference here.
        assert_eq!(methods().len(), 175); // workspace.archive and workspace.unarchive (BUGS #486); connection.setColor (BUGS #462); workspace.moveNodes (BUGS #454); workspace.fromNodes (BUGS #423); the 157 entries of contract.cjs, pathForFile among them, workspace.setIcon, node.raise, connection.createTerminalLink and updates.peek; simple: workspace.setSimpleView; notebook: connection.createCellConnection; the six of the workspace menu (BUGS #121); workspace.setWsl (BUGS #138)
        for event in ["terminal.onExit", "terminal.onMemory", "workspace.onChanged", "preferences.onChanged", "terminal.onData", "terminal.onSessionState", "core.transferActive", "core.asksInFlight", "note.onChanged", "agentUsage.onState"] {
            assert!(EVENTS.contains(&event), "{event}");
        }
        assert_eq!(VERSION, 1);
    }

    #[test]
    fn every_method_accepts_the_shape_the_smokes_pass() {
        let mut named: Vec<&str> = valid().iter().map(|(m, _)| *m).collect();
        named.sort();
        let mut all: Vec<&str> = methods().iter().filter(|m| m.name != "pathForFile").map(|m| m.name).collect();
        all.sort();
        assert_eq!(named, all);
        for (method, a) in valid() {
            validate(method, &args(&a)).unwrap_or_else(|e| panic!("{method}: {e}"));
        }
    }

    #[test]
    fn every_validator_refuses_a_wrong_type_in_each_position_and_a_wrong_argument_count() {
        // [[]] stands for the BigInt of the JS test: no validator of the table accepts it.
        for (method, a) in valid() {
            let mut more = args(&a);
            more.push(json!("extra"));
            refuses("argument-count", method, Value::Array(more));
            for i in 0..args(&a).len() {
                let mut changed = args(&a);
                changed[i] = json!([[]]);
                refuses("wrong-type", method, Value::Array(changed));
            }
        }
    }

    #[test]
    fn oversized_strings_and_payloads_are_refused() {
        let x = |n: usize| "x".repeat(n);
        refuses("too-large", "terminal.write", json!([U2, x(100001)]));
        refuses("too-large", "note.write", json!([U, U2, x(1000001)]));
        refuses("too-large", "file.write", json!([U, "C:\\work\\a.md", x(2097153)]));
        refuses("too-large", "file.read", json!([U, x(1025)]));
        let mut big = workspace();
        big["name"] = x(201).into();
        refuses("too-large", "workspace.create", json!([big]));
        refuses("too-large", "workspace.switch", json!([x(201)]));
        refuses("too-large", "dialog.pickFolder", json!([x(4097)]));
        refuses("too-large", "terminal.processStop", json!([U2, 4321, x(65)]));
        for pid in [json!(0), json!(-1), json!(1.5), json!("4321"), json!(9007199254740992u64)] {
            refuses("wrong-type", "terminal.processStop", json!([U2, pid, "1"]));
        }
        refuses("too-large", "note.rename", json!([U, U2, x(201)]));
        refuses("too-large", "note.importImage", json!([U, x(4097)]));
        refuses("wrong-type", "dialog.pickFolder", json!([{ "path": "C:\\" }]));
        refuses("wrong-type", "dialog.pickFolder", json!([7]));
        refuses("too-large", "profiles.create", json!([x(81)]));
        refuses("too-large", "preferences.set", json!([{ "blob": x(262144) }]));
        refuses("too-large", "node.deleteMany", json!([U, vec![U2; 501]]));
    }

    #[test]
    fn unknown_and_missing_fields_are_refused_where_the_shape_is_fixed() {
        let mut extra = workspace();
        extra["shell"] = "cmd".into();
        refuses("unknown-field", "workspace.create", json!([extra]));
        let mut n = node();
        n["preload"] = "x".into();
        refuses("unknown-field", "node.create", json!([U, n]));
        let mut n = node();
        n["frame"]["depth"] = 1.into();
        refuses("unknown-field", "node.create", json!([U, n]));
        refuses("unknown-field", "node.setFrame", json!([U, U2, { "x": 40, "y": 40, "width": 640, "height": 420, "depth": 1 }]));
        refuses("missing-field", "workspace.setCamera", json!([U, { "x": 1 }, 1]));
        let mut partial = workspace();
        partial.as_object_mut().unwrap().shift_remove("localTmux");
        refuses("missing-field", "workspace.create", json!([partial]));
        let mut ssh = workspace();
        ssh["locationType"] = "ssh".into();
        refuses("wrong-type", "workspace.create", json!([ssh]));
    }

    #[test]
    fn unknown_methods_local_only_methods_and_malformed_ids_are_refused() {
        refuses("unknown-method", "workspace.destroyAll", json!([]));
        refuses("unknown-method", "constructor", json!([]));
        refuses("unknown-method", "pathForFile", json!([]));
        refuses("wrong-type", "workspace.switch", json!([""]));
        refuses("wrong-type", "workspace.switch", json!(["a\u{0}b"]));
        refuses("wrong-type", "profiles.select", json!(["not-a-profile-id"]));
        refuses("wrong-type", "profiles.create", json!(["line\nbreak"]));
    }

    #[test]
    fn exactly_the_calls_that_change_a_workspace_document_are_marked_as_mutating() {
        let mut mutating: Vec<&str> = methods().iter().filter(|m| m.mutates).map(|m| m.name).collect();
        mutating.sort();
        assert_eq!(mutating, ["agent.assignRole", "band.addMembers", "band.create", "band.dissolve", "band.move", "band.moveMember", "band.moveMemberTo", "band.removeMember", "band.resize", "band.select", "band.update", "connection.createCellConnection", "connection.createNoteConnection", "connection.createNoteToNoteConnection",
            "connection.createPortalConnection", "connection.createPortalToPortalConnection", "connection.createTerminalConnection", "connection.createTerminalLink", "connection.delete", "connection.setColor", "drawing.create", "drawing.deleteMany", "drawing.patch", "floor.create", "floor.delete", "floor.deleteIsolated", "floor.land", "floor.rename", "floor.setStatus", "floor.switch", "group.create", "group.dissolve", "group.restore", "group.update", "ide.choose", "node.create", "node.deleteMany", "node.duplicate", "node.patch", "node.raise", "node.setFlags", "node.setFrame", "note.moveFile", "note.rename", "note.saveInApp", "note.write", "noteStack.create", "noteStack.drop", "noteStack.front", "noteStack.insert", "noteStack.rename", "noteStack.reorder", "noteStack.spill", "noteStack.unstack", "partitura.apply", "partitura.create", "partitura.update", "terminal.reload", "terminal.unload", "workspace.archive", "workspace.fromNodes", "workspace.moveNodes", "workspace.rename", "workspace.setIcon", "workspace.setPinned", "workspace.setUnloaded", "workspace.setWsl", "workspace.unarchive", "workspace.update"]);
    }
}
