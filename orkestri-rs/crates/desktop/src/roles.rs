//! Port of desktop/roles.cjs: roles of terminals. A role is one entry of the preference `rolePresets`. A terminal that
//! has a role runs in <project>/.orkestri/roles/<role id>/, a folder that holds AGENTS.md and CLAUDE.md with its prompt.
//! The `.<old name>/roles` folders older builds and the Electron app made are still read and removed, never written.
//! Order matters on Windows: the terminal is stopped first, the folder it left removed next, and it is started last.
use crate::*;
use ork_store::owned_path;

const FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];
const MAX_FOLDERS: usize = 200;
const MAX_ROLE_FILE: u64 = 65536;
const MAX_PROMPT_FILE: u64 = 1_048_576;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri roles", code, detail)
}
fn role_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty() && b.len() <= 100 && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
}
fn same_id(a: &Value, b: &Value) -> bool {
    matches!((a.as_str(), b.as_str()), (Some(a), Some(b)) if a.to_lowercase() == b.to_lowercase())
}

/// The folder of a role inside a project. A link on the way, or an id that is not a plain name, is refused.
pub fn folder_of(project: &str, id: &str) -> R<PathBuf> {
    folder_in(project, ".orkestri", id)
}
fn folder_in(project: &str, home: &str, id: &str) -> R<PathBuf> {
    if !role_id(id) || id.ends_with('.') {
        return Err(fail("invalid-role-id", id));
    }
    if !absolute(project) || !is_dir(project) {
        return Err(fail("no-project-folder", project));
    }
    owned_path(project, &[home, "roles", id])
}
// The project folder where older builds and the Electron app kept roles.
fn old_home() -> String {
    format!(".{}", ork_store::old_name())
}
/// Writes the files of a role, over what is there: the prompt of the role is the one in the preferences.
pub fn install(project: &str, role: &Value) -> R<PathBuf> {
    let dir = folder_of(project, st(&role["id"]))?;
    std::fs::create_dir_all(&dir)?;
    for name in FILES {
        std::fs::write(dir.join(name), format!("{}\n", crate::ipc::js_text(&role["prompt"])))?;
    }
    let or_null = |k: &str| role.get(k).cloned().unwrap_or(Value::Null);
    std::fs::write(dir.join("role.json"), format!("{}\n", ork_store::pretty(&json!({ "id": role["id"], "name": role["name"], "color": or_null("color"), "icon": or_null("icon") }))))?;
    Ok(dir)
}
/// Removes the folder of a role (and the one an older build made for it), and nothing else. True when it is gone.
pub fn remove(project: &str, id: &str) -> R<bool> {
    let dirs: Vec<PathBuf> = [Some(folder_of(project, id)?), folder_in(project, &old_home(), id).ok()].into_iter().flatten().collect();
    for dir in &dirs {
        for _ in 0..20 {
            if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    Ok(dirs.iter().all(|d| !d.exists()))
}
/// The roles a project folder holds that are not among `known` ids. Reads only.
pub fn discover(project: &Value, known: &[Value]) -> R<Vec<Value>> {
    let Some(project) = project.as_str().filter(|p| absolute(p)) else { return Ok(Vec::new()) };
    let mut folders: Vec<(String, String)> = Vec::new();
    for home in [".orkestri".to_string(), old_home()] {
        let Ok(base) = owned_path(project, &[home.as_str(), "roles"]) else { continue };
        let Ok(read) = std::fs::read_dir(&base) else { continue };
        let here: Vec<String> = read.filter_map(Result::ok).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        if here.len() > MAX_FOLDERS {
            return Err(fail("too-many-roles", here.len().to_string()));
        }
        folders.extend(here.into_iter().map(|name| (home.clone(), name)));
    }
    let small = |file: &Path, limit: u64| std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file() && m.len() <= limit);
    let mut found: Vec<Value> = Vec::new();
    for (home, name) in folders {
        let Ok(dir) = folder_in(project, &home, &name) else { continue };
        let role: Value = if small(&dir.join("role.json"), MAX_ROLE_FILE) {
            match std::fs::read(dir.join("role.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()) { Some(r) => r, None => continue }
        } else {
            continue;
        };
        if !role.is_object() || !role["id"].as_str().is_some_and(role_id) || !role["name"].as_str().is_some_and(|n| !n.trim().is_empty()) {
            continue;
        }
        if known.iter().chain(found.iter().map(|x| &x["id"])).any(|id| same_id(id, &role["id"])) {
            continue;
        }
        let file = dir.join(FILES[0]);
        let prompt = if small(&file, MAX_PROMPT_FILE) { let t = String::from_utf8_lossy(&std::fs::read(&file)?).into_owned(); t.strip_suffix('\n').map_or(t.as_str(), |s| s.strip_suffix('\r').unwrap_or(s)).to_string() } else { String::new() };
        let text = |k: &str| if role[k].is_string() { role[k].clone() } else { Value::Null };
        found.push(json!({ "id": role["id"], "name": role["name"], "color": text("color"), "icon": text("icon"), "prompt": prompt }));
    }
    Ok(found)
}

impl Inner {
    fn presets(&self) -> Vec<Value> {
        self.root.preferences_get().ok().and_then(|p| p.get("rolePresets").and_then(Value::as_array).cloned()).unwrap_or_default()
    }
    // The workspace, its generation and the fields of a terminal, by its id, in any workspace.
    fn site(&mut self, terminal_id: &str) -> Option<(Value, Value)> {
        self.ws.list().ok()?.into_iter().filter(|i| i["readOnly"] != true).find_map(|item| {
            let t = nodes(&item["workspace"]).iter().map(|n| &n["content"]["terminal"]["_0"]).find(|t| same_id(&t["id"], &json!(terminal_id)))?.clone();
            Some((item["workspace"].clone(), t))
        })
    }
    fn project_of(workspace: &Value, terminal: &Value) -> String {
        [&terminal["workingDirectory"], &workspace["workingDirectory"]].into_iter().find(|v| truthy(v)).map_or(String::new(), crate::ipc::js_text)
    }

    /// The folder a terminal starts in because of its role, or None when it has none (or its files are not there).
    pub fn role_cwd_of(&mut self, workspace_id: &str, terminal: &Value) -> Option<PathBuf> {
        let id = terminal["assignedRoleId"].as_str()?;
        let workspace = self.ws.get(workspace_id).ok()?["workspace"].clone();
        let project = Self::project_of(&workspace, terminal);
        // The folder an older build made is used until the role's files are written again in the new one.
        [folder_of(&project, id).ok(), folder_in(&project, &old_home(), id).ok()].into_iter().flatten().find(|d| is_dir(d))
    }

    /// Gives the terminal the role `role_id`, or takes its role away. A stale generation is refused by the store and
    /// nothing changes. Answers the stored fields of the terminal.
    pub(crate) fn role_assign(&mut self, g: &str, terminal_id: &str, role_id_: Option<&str>) -> R<Value> {
        let (workspace, terminal) = self.site(terminal_id).ok_or_else(|| fail("unknown-terminal", terminal_id))?;
        let role = match role_id_ {
            None => None,
            Some(id) => Some(self.presets().into_iter().find(|r| same_id(&r["id"], &json!(id)) && (r["workspaceId"].is_null() || r["workspaceId"] == workspace["id"])).ok_or_else(|| fail("unknown-role", id))?),
        };
        let previous = terminal["assignedRoleId"].as_str().map(str::to_string);
        let project = Self::project_of(&workspace, &terminal);
        if let Some(role) = &role {
            install(&project, role)?; // before the card says so: a role without its files is never stored
        }
        let (wid, tid) = (st(&workspace["id"]).to_string(), terminal["id"].clone());
        let mut fields = Value::Null;
        self.ws.mutate(&wid, g, |d| {
            let t = list(d, "nodes").iter_mut().find(|n| n["content"]["terminal"]["_0"]["id"] == tid).map(|n| &mut n["content"]["terminal"]["_0"]).unwrap();
            match &role {
                Some(r) => t["assignedRoleId"] = r["id"].clone(),
                None => { t.as_object_mut().unwrap().shift_remove("assignedRoleId"); }
            }
            fields = t.clone();
            Ok(())
        })?;
        (self.o.core_sync)();
        let generation = self.ws.get(&wid)?["generation"].clone();
        self.emit("workspace.onChanged", json!({ "workspaceId": wid, "generation": generation }));
        let running = (self.o.is_running)(st(&tid));
        if running
            && let Err(e) = self.stop_terminal(st(&tid)) {
                eprintln!("terminal {tid} not stopped: {e}");
            }
        if let Some(prev) = previous.filter(|p| !role.as_ref().is_some_and(|r| same_id(&r["id"], &json!(p))))
            && !self.role_shared(&project, &tid, &prev) {
                match remove(&project, &prev) {
                    Ok(true) => {}
                    Ok(false) => eprintln!("role folder not removed: {prev}"),
                    Err(e) => eprintln!("role folder not removed: {e}"),
                }
            }
        if running
            && let Err(e) = (self.o.terminal)("terminal.start", &[json!(wid), tid.clone()]) {
                eprintln!("terminal {tid} not started: {e}");
            }
        Ok(fields)
    }
    // Whether another terminal of the same project still has that role: its folder is then kept.
    fn role_shared(&mut self, project: &str, terminal_id: &Value, role: &str) -> bool {
        self.ws.list().unwrap_or_default().iter().filter(|i| i["readOnly"] != true).any(|item| nodes(&item["workspace"]).iter().map(|n| &n["content"]["terminal"]["_0"])
            .any(|t| t.is_object() && t["id"] != *terminal_id && same_id(&t["assignedRoleId"], &json!(role)) && Self::project_of(&item["workspace"], t).to_lowercase() == project.to_lowercase()))
    }

    /// After the roles of the preferences changed: the files of every assigned role follow its prompt, and a terminal
    /// whose role no longer exists loses it.
    pub fn roles_follow(&mut self) {
        let roles = self.presets();
        let items = self.ws.list().unwrap_or_default();
        for item in items.iter().filter(|i| i["readOnly"] != true) {
            for t in nodes(&item["workspace"]).iter().map(|n| n["content"]["terminal"]["_0"].clone()).filter(|t| t["assignedRoleId"].is_string()) {
                let done = match roles.iter().find(|r| same_id(&r["id"], &t["assignedRoleId"])) {
                    Some(role) => install(&Self::project_of(&item["workspace"], &t), role).map(drop),
                    None => self.ws.get(st(&item["workspace"]["id"])).and_then(|w| self.role_assign(st(&w["generation"]), st(&t["id"]), None)).map(drop),
                };
                if let Err(e) = done {
                    eprintln!("role of terminal {} not updated: {e}", t["id"]);
                }
            }
        }
    }

    /// Own (owner request 2026-12-18, BUGS #623: "faz os mods guardarem o último tamanho que você deixou"): the size a
    /// terminal of a role was given, kept on the role (`size`, [width, height]): the next one recruited with it takes it.
    pub(crate) fn role_sized(&mut self, role: &str, size: Value) {
        let mut roles = self.presets();
        let Some(r) = roles.iter_mut().find(|r| same_id(&r["id"], &json!(role))) else { return };
        r["size"] = size;
        match self.root.preferences_set(json!({ "rolePresets": roles })) {
            Ok(result) => self.emit("preferences.onChanged", Value::Object(result)),
            Err(e) => eprintln!("size of role {role} not kept: {e}"),
        }
    }

    /// The roles the working folder of a workspace holds and the preferences do not.
    pub(crate) fn roles_discover(&mut self, workspace_id: &str) -> R<Value> {
        let folder = self.ws.get(workspace_id)?["workspace"]["workingDirectory"].clone();
        let known: Vec<Value> = self.presets().iter().map(|r| r["id"].clone()).collect();
        Ok(discover(&folder, &known)?.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const T: &str = "11111111-1111-4111-8111-111111111111";
    const U: &str = "22222222-2222-4222-8222-222222222222";

    fn role(id: &str, prompt: &str, workspace: Option<&str>) -> Value {
        json!({ "id": id, "name": format!("Role {id}"), "prompt": prompt, "color": "#007AFF", "icon": "person.text.rectangle", "workspaceId": workspace })
    }
    type Log = Arc<Mutex<Vec<Value>>>;
    struct Wd {
        _tmp: Tmp,
        project: PathBuf,
        i: Inner,
        w: String,
        log: Log,
        running: Arc<Mutex<Vec<String>>>,
        rx: Receiver<(String, Value)>,
    }
    fn world() -> Wd {
        let tmp = Tmp::new("ork-roles-");
        let project = tmp.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let (mut i, rx) = open(&tmp, options("a"));
        let w = create_workspace(&mut i, &project.to_string_lossy());
        let terminal = |id: &str| json!({ "id": id, "zIndex": 1, "isLocked": false, "isRedacted": false, "createdAt": "a", "lastModifiedAt": "a", "frame": [[0, 0], [640, 440]],
            "content": { "terminal": { "_0": { "id": id, "name": &id[..4], "agentType": "genericShell", "command": "" } } } });
        seed(&mut i, &w, |d| d["nodes"] = json!([terminal(T), terminal(U)]));
        i.root.preferences_set(json!({ "rolePresets": [role("reviewer", "PROMPT_V1", None), role("tester", "TEST_PROMPT", None), role("elsewhere", "x", Some("another-workspace"))] })).unwrap();
        let log: Log = Default::default();
        let running = Arc::new(Mutex::new(vec![T.to_string()]));
        let (l, r, r2, pr) = (log.clone(), running.clone(), running.clone(), project.clone());
        i.o.is_running = Box::new(move |id| r.lock().unwrap().iter().any(|x| x == id));
        i.o.terminal = Box::new(move |m, a| {
            match m {
                // A stop records whether the folder of the role reviewer still exists at that moment.
                "terminal.kill" => { l.lock().unwrap().push(json!(["stop", a[0], pr.join(".orkestri/roles/reviewer").exists()])); r2.lock().unwrap().retain(|x| x != st(&a[0])); }
                "terminal.start" => { l.lock().unwrap().push(json!(["start", a[1]])); r2.lock().unwrap().push(st(&a[1]).into()); }
                _ => {}
            }
            Ok(Value::Null)
        });
        Wd { _tmp: tmp, project, i, w, log, running, rx }
    }
    fn fields(x: &mut Wd, id: &str) -> Value {
        x.i.ws.get(&x.w).unwrap()["workspace"]["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["content"]["terminal"]["_0"].clone()
    }
    fn folder(x: &Wd, id: &str) -> PathBuf {
        x.project.join(".orkestri/roles").join(id)
    }
    fn assign(x: &mut Wd, t: &str, r: Value) -> Result<Value, String> {
        let g = generation(&mut x.i, &x.w);
        x.i.call("agent.assignRole", vec![json!(t), r], Some(g))
    }

    #[test]
    fn the_files_of_a_role_are_written_into_its_folder_of_the_project_and_rewritten_with_a_new_prompt() {
        let x = world();
        let p = x.project.to_string_lossy().to_string();
        let dir = install(&p, &role("reviewer", "PROMPT_V1", None)).unwrap();
        assert_eq!(dir, folder(&x, "reviewer"));
        assert_eq!(names(&dir), ["AGENTS.md", "CLAUDE.md", "role.json"]);
        for name in FILES {
            assert_eq!(read(dir.join(name)), "PROMPT_V1\n");
        }
        assert_eq!(json_of(dir.join("role.json")), json!({ "id": "reviewer", "name": "Role reviewer", "color": "#007AFF", "icon": "person.text.rectangle" }));
        install(&p, &role("reviewer", "PROMPT_V2", None)).unwrap();
        assert_eq!(read(dir.join("AGENTS.md")), "PROMPT_V2\n");
    }

    #[test]
    fn removing_a_role_removes_its_folder_only_and_an_id_that_is_not_a_plain_name_is_refused() {
        let x = world();
        let p = x.project.to_string_lossy().to_string();
        install(&p, &role("reviewer", "a", None)).unwrap();
        install(&p, &role("tester", "b", None)).unwrap();
        write(x.project.join("keep.txt"), "kept");
        assert!(remove(&p, "reviewer").unwrap());
        assert_eq!([folder(&x, "reviewer").exists(), folder(&x, "tester").exists()], [false, true]);
        assert_eq!(read(x.project.join("keep.txt")), "kept");
        for id in ["..", "../..", "a/b", "a\\b", "", "ends.", "CON:x"] {
            assert_eq!(folder_of(&p, id).unwrap_err().code, "invalid-role-id", "{id}");
        }
        assert_eq!(folder_of(&x.project.join("missing").to_string_lossy(), "reviewer").unwrap_err().code, "no-project-folder");
    }

    // Older builds and the Electron app kept roles in `.<old name>/roles`: such a folder is still found, a terminal starts
    // in it while the new one is not there, and it goes with the role; nothing new is written there.
    #[test]
    fn the_role_folders_of_older_builds_are_read_used_and_removed_never_written() {
        let mut x = world();
        let p = x.project.to_string_lossy().to_string();
        let old = x.project.join(format!(".{}", ork_store::old_name())).join("roles");
        write(old.join("veteran/role.json"), json!({ "id": "veteran", "name": "Veteran" }).to_string());
        write(old.join("veteran/AGENTS.md"), "OLD_PROMPT\n");
        write(old.join("reviewer/role.json"), json!({ "id": "reviewer", "name": "Role reviewer" }).to_string());
        assert_eq!(discover(&json!(p), &[json!("reviewer")]).unwrap(), [json!({ "id": "veteran", "name": "Veteran", "color": null, "icon": null, "prompt": "OLD_PROMPT" })]);
        let w = x.w.clone();
        seed(&mut x.i, &w, |d| d["nodes"][0]["content"]["terminal"]["_0"]["assignedRoleId"] = json!("reviewer"));
        let f = fields(&mut x, T);
        assert_eq!(x.i.role_cwd_of(&w, &f), Some(old.join("reviewer")));
        assign(&mut x, T, Value::Null).unwrap();
        assert!(!old.join("reviewer").exists() && old.join("veteran").exists() && !folder(&x, "reviewer").exists());
        install(&p, &role("veteran", "NEW", None)).unwrap();
        assert_eq!([read(folder(&x, "veteran").join("AGENTS.md")), read(old.join("veteran/AGENTS.md"))], ["NEW\n", "OLD_PROMPT\n"]);
    }

    #[test]
    fn assigning_stores_the_role_on_the_card_writes_its_files_and_restarts_a_running_terminal_inside_the_role_folder() {
        let mut x = world();
        let answer = assign(&mut x, T, json!("REVIEWER")).unwrap();
        assert_eq!(answer["assignedRoleId"], "reviewer");
        assert_eq!(fields(&mut x, T)["assignedRoleId"], "reviewer");
        assert_eq!(read(folder(&x, "reviewer").join("CLAUDE.md")), "PROMPT_V1\n");
        assert_eq!(*x.log.lock().unwrap(), [json!(["stop", T, true]), json!(["start", T])]);
        let w = x.w.clone();
        let f = fields(&mut x, T);
        assert_eq!(x.i.role_cwd_of(&w, &f), Some(folder(&x, "reviewer")), "the terminal starts in the folder of its role");
        assert_eq!(x.rx.try_iter().filter(|(n, _)| n == "workspace.onChanged").map(|(_, p)| p["workspaceId"].clone()).collect::<Vec<_>>(), [json!(w)]);
        assign(&mut x, U, json!("tester")).unwrap();
        assert_eq!(x.log.lock().unwrap().len(), 2, "a terminal that was not running is not started by an assignment");
        let f = fields(&mut x, U);
        assert_eq!(x.i.role_cwd_of(&w, &f), Some(folder(&x, "tester")));
    }

    #[test]
    fn taking_a_role_away_stops_the_terminal_first_then_removes_the_folder_it_stood_in_then_starts_it_in_the_project() {
        let mut x = world();
        assign(&mut x, T, json!("reviewer")).unwrap();
        x.log.lock().unwrap().clear();
        let answer = assign(&mut x, T, Value::Null).unwrap();
        assert_eq!(answer["assignedRoleId"], Value::Null);
        assert_eq!(fields(&mut x, T)["assignedRoleId"], Value::Null);
        assert_eq!(*x.log.lock().unwrap(), [json!(["stop", T, true]), json!(["start", T])]);
        assert!(!folder(&x, "reviewer").exists());
        let (w, f) = (x.w.clone(), fields(&mut x, T));
        assert_eq!(x.i.role_cwd_of(&w, &f), None);
    }

    #[test]
    fn a_role_folder_another_terminal_of_the_project_still_uses_is_kept_changing_role_removes_the_old_folder() {
        let mut x = world();
        assign(&mut x, T, json!("reviewer")).unwrap();
        assign(&mut x, U, json!("reviewer")).unwrap();
        assign(&mut x, T, json!("tester")).unwrap();
        assert_eq!([folder(&x, "reviewer").exists(), folder(&x, "tester").exists()], [true, true]);
        assign(&mut x, U, json!("tester")).unwrap();
        assert!(!folder(&x, "reviewer").exists());
    }

    #[test]
    fn what_may_not_be_assigned_is_refused_and_changes_nothing() {
        let mut x = world();
        let w = x.w.clone();
        let before = x.i.ws.get(&w).unwrap()["workspace"].clone();
        assert_eq!(refused(assign(&mut x, T, json!("no-such-role"))), "unknown-role");
        assert_eq!(refused(assign(&mut x, T, json!("elsewhere"))), "unknown-role");
        assert_eq!(refused(assign(&mut x, "99999999-9999-4999-8999-999999999999", json!("reviewer"))), "unknown-terminal");
        assert_eq!(refused(x.i.call("agent.assignRole", vec![json!(T), json!("reviewer")], Some("an-old-generation".into()))), "stale");
        assert_eq!(x.i.ws.get(&w).unwrap()["workspace"], before);
        assert!(x.log.lock().unwrap().is_empty());
        assert_eq!(x.rx.try_iter().count(), 0);
    }

    // Own (owner request 2026-12-18, BUGS #623): the size a terminal of a role is given is the role's, for the next one.
    #[test]
    fn a_role_keeps_the_last_size_its_terminal_was_given() {
        let mut x = world();
        assign(&mut x, T, json!("reviewer")).unwrap();
        let w = x.w.clone();
        let size = |x: &mut Wd| x.i.presets().iter().map(|r| r["size"].clone()).collect::<Vec<_>>();
        let set = |x: &mut Wd, t: &str, at: f64, width: f64| { ok(&mut x.i, "node.setFrame", json!([w, t, { "x": at, "y": 0, "width": width, "height": 500 }])); };
        set(&mut x, U, 0.0, 900.0);
        assert_eq!(size(&mut x), [Value::Null, Value::Null, Value::Null], "a terminal with no role");
        set(&mut x, T, 0.0, 800.0);
        set(&mut x, T, 50.0, 800.0);
        assert_eq!(size(&mut x), [json!([800, 500]), Value::Null, Value::Null]);
        assert_eq!(read(folder(&x, "reviewer").join("AGENTS.md")), "PROMPT_V1\n");
    }

    #[test]
    fn an_edited_prompt_rewrites_the_files_of_the_terminals_that_have_the_role_a_removed_role_is_taken_from_them() {
        let mut x = world();
        assign(&mut x, T, json!("reviewer")).unwrap();
        ok(&mut x.i, "preferences.set", json!([{ "rolePresets": [role("reviewer", "PROMPT_V2", None), role("tester", "TEST_PROMPT", None)] }]));
        assert_eq!(read(folder(&x, "reviewer").join("AGENTS.md")), "PROMPT_V2\n");
        assert_eq!(fields(&mut x, T)["assignedRoleId"], "reviewer");
        ok(&mut x.i, "preferences.set", json!([{ "rolePresets": [role("tester", "TEST_PROMPT", None)] }]));
        assert_eq!(fields(&mut x, T)["assignedRoleId"], Value::Null);
        assert!(!folder(&x, "reviewer").exists());
        assert!(x.running.lock().unwrap().iter().any(|t| t == T), "the terminal was started again");
    }

    #[test]
    fn discover_lists_the_roles_a_project_folder_holds_that_are_not_known_with_their_prompt_and_writes_nothing() {
        let tmp = Tmp::new("ork-roles-discover-");
        let project = tmp.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let p = json!(project.to_string_lossy());
        assert!(discover(&p, &[]).unwrap().is_empty());
        install(st(&p), &role("reviewer", "REVIEW_PROMPT", None)).unwrap();
        install(st(&p), &role("Tester", "TEST_PROMPT", None)).unwrap();
        let base = project.join(".orkestri/roles");
        for (dir, text) in [("broken", "{ not json".to_string()), ("list", "[1]".into()), ("nameless", json!({ "id": "nameless" }).to_string()), ("odd", json!({ "id": "../escape", "name": "Odd" }).to_string()),
            ("huge", json!({ "id": "huge", "name": "x".repeat(70000) }).to_string()), ("bare", json!({ "id": "bare", "name": "Bare", "color": 7 }).to_string())] {
            write(base.join(dir).join("role.json"), text);
        }
        write(base.join("stray.txt"), "not a folder");
        let before = names(&base);
        let mut ids: Vec<Value> = discover(&p, &[]).unwrap().iter().map(|r| r["id"].clone()).collect();
        ids.sort_by_key(|x| x.to_string());
        assert_eq!(ids, [json!("Tester"), json!("bare"), json!("reviewer")]);
        let all = discover(&p, &[]).unwrap();
        assert_eq!(all.iter().find(|r| r["id"] == "reviewer").unwrap(), &json!({ "id": "reviewer", "name": "Role reviewer", "color": "#007AFF", "icon": "person.text.rectangle", "prompt": "REVIEW_PROMPT" }));
        assert_eq!(all.iter().find(|r| r["id"] == "bare").unwrap(), &json!({ "id": "bare", "name": "Bare", "color": null, "icon": null, "prompt": "" }));
        assert_eq!(discover(&p, &[json!("REVIEWER"), json!("tester")]).unwrap().iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), [json!("bare")]);
        assert_eq!(names(&base), before);
        assert!(discover(&json!("relative/path"), &[]).unwrap().is_empty());
    }

    #[test]
    fn discover_refuses_a_project_with_more_than_200_role_folders() {
        let tmp = Tmp::new("ork-roles-many-");
        for n in 0..201 {
            std::fs::create_dir_all(tmp.join(format!(".orkestri/roles/r{n}"))).unwrap();
        }
        assert_eq!(discover(&json!(tmp.path().to_string_lossy()), &[]).unwrap_err().code, "too-many-roles");
    }

    #[test]
    fn the_roles_of_a_workspace_are_discovered_in_its_working_folder_without_the_ones_the_preferences_hold() {
        let mut x = world();
        let p = x.project.to_string_lossy().to_string();
        install(&p, &role("reviewer", "PROMPT_V1", None)).unwrap();
        install(&p, &role("newcomer", "NEW_PROMPT", None)).unwrap();
        let w = x.w.clone();
        assert_eq!(ok(&mut x.i, "roles.discover", json!([w])).as_array().unwrap().iter().map(|r| json!([r["id"], r["prompt"]])).collect::<Vec<_>>(), [json!(["newcomer", "NEW_PROMPT"])]);
        assert!(call(&mut x.i, "roles.discover", json!(["no-such-workspace"])).is_err());
    }
}
