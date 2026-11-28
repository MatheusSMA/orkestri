//! Port of desktop/files.cjs: files of a workspace folder for the file card. Every path is checked against the
//! working folder of the workspace the call names, the roots of its file tree cards, and (for a listing) the folders
//! chosen for it in the folder dialog during this run. A link on the way is refused.
use crate::*;
use ork_store::{owned_path, owned_path::LINKED};

pub const MAX_BYTES: u64 = 2 * 1024 * 1024;

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri files", code, detail)
}
fn within(base: &Path, target: &Path) -> bool {
    below(base, target).is_some()
}
fn kind_of_entry(t: std::fs::FileType) -> &'static str {
    if t.is_symlink() { "link" } else if t.is_dir() { "directory" } else if t.is_file() { "file" } else { "other" }
}

impl Inner {
    fn folder_of(&mut self, workspace_id: &str) -> R<PathBuf> {
        let folder = self.ws.get(workspace_id)?["workspace"]["workingDirectory"].clone();
        match folder.as_str() {
            Some(f) if absolute(f) && is_dir(f) => Ok(resolve(Path::new(f))),
            _ => Err(fail("no-working-directory", workspace_id)),
        }
    }
    fn working(&mut self, workspace_id: &str) -> R<Option<PathBuf>> {
        match self.folder_of(workspace_id) {
            Ok(f) => Ok(Some(f)),
            Err(e) if e.code == "no-working-directory" => Ok(None),
            Err(e) => Err(e),
        }
    }
    /// A folder a file tree may be rooted at: a plain absolute path on a local drive to a real folder, with no link on
    /// the way, and neither inside nor around the data of the app.
    fn plain_root(&self, folder: &str) -> R<PathBuf> {
        // Stricter than the JS: a path that starts with two separators of either kind (a network path) is refused here.
        if utf16(folder) > 4096 || !absolute(folder) || folder.starts_with("\\\\") || folder.starts_with("//") || folder.starts_with("\\/") || folder.starts_with("/\\") || folder.chars().any(|c| c <= '\u{1f}') {
            return Err(fail("invalid-root", folder.chars().take(200).collect::<String>()));
        }
        let resolved = resolve(Path::new(folder));
        let drive = resolved.ancestors().last().unwrap().to_path_buf();
        let checked = owned_path(&drive, &[&resolved.to_string_lossy()]).map_err(|e| fail(if e.code == LINKED { "linked-path" } else { "invalid-root" }, folder))?;
        if !is_dir(&checked) {
            return Err(fail("not-a-directory", folder));
        }
        let data = resolve(&self.root.root);
        if within(&data, &checked) || within(&checked, &data) {
            return Err(fail("invalid-root", folder));
        }
        Ok(checked)
    }
    // The roots of the file tree cards that workspace holds now, each checked again.
    fn tree_roots(&mut self, workspace_id: &str) -> R<Vec<PathBuf>> {
        let workspace = self.ws.get(workspace_id)?["workspace"].clone();
        Ok(nodes(&workspace).iter().filter_map(|n| n["content"]["fileTree"]["_0"]["rootPath"].as_str().filter(|s| !s.is_empty())).filter_map(|r| self.plain_root(r).ok()).collect())
    }
    fn inside(&mut self, workspace_id: &str, target: &str, listing: bool) -> R<PathBuf> {
        let mut bases: Vec<PathBuf> = self.working(workspace_id)?.into_iter().collect();
        bases.extend(self.tree_roots(workspace_id)?);
        if listing {
            bases.extend(self.chosen.get(workspace_id).cloned().unwrap_or_default());
        }
        if bases.is_empty() {
            return Err(fail("no-working-directory", workspace_id));
        }
        if !absolute(target) {
            return Err(fail("outside-workspace", target));
        }
        let resolved = resolve(Path::new(target));
        let base = bases.iter().find(|b| within(b, &resolved)).ok_or_else(|| fail("outside-workspace", target))?;
        let rel = below(base, &resolved).unwrap();
        let parts: Vec<&str> = rel.iter().map(String::as_str).collect();
        owned_path(base, &parts).map_err(|e| fail(if e.code == LINKED { "linked-path" } else { "outside-workspace" }, target))
    }
    /// The root a file tree card may be stored with: inside the working folder, a tree root the workspace holds, or a
    /// folder chosen for it in this run. Anything else is refused, whatever the page sends.
    pub(crate) fn root_for(&mut self, workspace_id: &str, root_path: &Value) -> R<()> {
        let Some(r) = root_path.as_str().filter(|s| !s.is_empty()) else {
            return if root_path.is_null() || root_path.as_str() == Some("") { Ok(()) } else { Err(fail("invalid-root", crate::ipc::js_text(root_path))) };
        };
        let root = self.plain_root(r)?;
        let mut bases: Vec<PathBuf> = self.working(workspace_id)?.into_iter().collect();
        bases.extend(self.tree_roots(workspace_id)?);
        bases.extend(self.chosen.get(workspace_id).cloned().unwrap_or_default());
        if !bases.iter().any(|b| within(b, &root)) {
            return Err(fail("tree-root-not-chosen", r));
        }
        Ok(())
    }
    /// What the folder dialog answered while that workspace was the open one. A folder that is no plain root is not kept.
    pub fn chose(&mut self, workspace_id: &str, folder: &str) {
        if let Ok(root) = self.plain_root(folder) {
            let kept = self.chosen.entry(workspace_id.into()).or_default();
            kept.push(root);
            if kept.len() > 50 {
                kept.remove(0);
            }
        }
    }

    /// The entries of one folder: folders first, then by name. A link is listed as a link and never followed.
    pub(crate) fn file_list(&mut self, workspace_id: &str, directory: &str) -> R<Value> {
        let checked = self.inside(workspace_id, directory, true)?;
        if !is_dir(&checked) {
            return Err(fail("not-a-directory", directory));
        }
        let mut entries: Vec<(String, &str)> = std::fs::read_dir(&checked)?.filter_map(Result::ok).map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().map_or("other", kind_of_entry))).collect();
        entries.sort_by(|a, b| (b.1 == "directory").cmp(&(a.1 == "directory")).then_with(|| locale_cmp(&a.0, &b.0)));
        Ok(entries.into_iter().map(|(name, kind)| json!({ "name": name, "path": checked.join(&name).to_string_lossy(), "kind": kind })).collect())
    }
    pub(crate) fn file_read(&mut self, workspace_id: &str, file: &str) -> R<Value> {
        let checked = self.inside(workspace_id, file, false)?;
        let meta = std::fs::metadata(&checked).ok().filter(|m| m.is_file()).ok_or_else(|| fail("not-a-file", file))?;
        if meta.len() > MAX_BYTES {
            return Err(fail("too-large", file));
        }
        Ok(String::from_utf8_lossy(&std::fs::read(&checked)?).into_owned().into())
    }
    /// Replaces the text of a file that exists. The bytes change only by a completed write.
    pub(crate) fn file_write(&mut self, workspace_id: &str, file: &str, text: &str) -> R<Value> {
        let checked = self.inside(workspace_id, file, false)?;
        if !is_file(&checked) {
            return Err(fail("not-a-file", file));
        }
        ork_store::write_atomic(&checked, text.as_bytes())?;
        Ok(json!(true))
    }
    /// The search of a file tree: every entry below `directory` whose name holds the text, whatever its case.
    /// ponytail: names only, at most 20000 entries looked at and 200 answered, 12 folders deep.
    pub(crate) fn file_search(&mut self, workspace_id: &str, directory: &str, query: &str) -> R<Value> {
        let root = self.inside(workspace_id, directory, false)?;
        let wanted = query.trim().to_lowercase();
        if !is_dir(&root) {
            return Err(fail("not-a-directory", directory));
        }
        struct Walk { found: Vec<Value>, seen: usize, truncated: bool }
        fn walk(w: &mut Walk, root: &Path, folder: &Path, wanted: &str, depth: usize) {
            let Ok(read) = std::fs::read_dir(folder) else { return }; // a folder that cannot be listed is passed over
            let mut entries: Vec<(String, &str)> = read.filter_map(Result::ok).map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().map_or("other", kind_of_entry))).collect();
            entries.sort_by(|a, b| locale_cmp(&a.0, &b.0));
            for (name, kind) in entries {
                w.seen += 1;
                if w.seen > 20000 || w.found.len() >= 200 {
                    w.truncated = true;
                    return;
                }
                if name.to_lowercase().contains(wanted) {
                    let rel = below(root, folder).unwrap_or_default().join("/");
                    w.found.push(json!({ "name": name, "path": folder.join(&name).to_string_lossy(), "kind": kind, "folder": rel }));
                }
                if kind == "directory" && depth < 12 {
                    walk(w, root, &folder.join(&name), wanted, depth + 1);
                }
                if w.truncated {
                    return;
                }
            }
        }
        let mut w = Walk { found: Vec::new(), seen: 0, truncated: false };
        if !wanted.is_empty() {
            walk(&mut w, &root, &root, &wanted, 0);
        }
        Ok(json!({ "matches": w.found, "truncated": w.truncated }))
    }
    /// The file manager of the system is opened on an entry this workspace may reach, and on nothing else.
    pub(crate) fn file_reveal(&mut self, workspace_id: &str, target: &str) -> R<Value> {
        let checked = self.inside(workspace_id, target, false)?;
        if !exists(&checked) {
            return Err(fail("not-found", target));
        }
        (self.o.reveal)(&checked).map_err(foreign)?;
        Ok(json!(true))
    }
    /// Removes that one entry, to the recycle bin. The folder of the workspace and the root of a file tree never.
    pub(crate) fn file_delete(&mut self, workspace_id: &str, target: &str) -> R<Value> {
        let checked = self.inside(workspace_id, target, false)?;
        if self.working(workspace_id)?.as_ref() == Some(&checked) {
            return Err(fail("workspace-folder", target));
        }
        if self.tree_roots(workspace_id)?.contains(&checked) {
            return Err(fail("tree-root", target));
        }
        if !exists(&checked) {
            return Err(fail("not-found", target));
        }
        (self.o.trash)(&checked).map_err(foreign)?;
        Ok(json!(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<PathBuf>>>;
    fn desk(tmp: &Tmp, folders: &[(&'static str, String)]) -> (Inner, Log) {
        let (mut i, _) = open(tmp, options("NOW"));
        let ids: Vec<&'static str> = folders.iter().map(|(id, _)| *id).collect();
        let mut n = 0;
        i.ws.new_id = Box::new(move || { n += 1; ids[n - 1].into() });
        for (_, folder) in folders {
            create_workspace(&mut i, folder);
        }
        let removed: Log = Default::default();
        let r = removed.clone();
        i.o.trash = Box::new(move |p| { r.lock().unwrap().push(p.to_path_buf()); std::fs::remove_dir_all(p).or_else(|_| std::fs::remove_file(p)).map_err(|e| e.to_string()) });
        (i, removed)
    }
    fn world() -> (Tmp, Inner, PathBuf, Log) {
        let tmp = Tmp::new("ork-files-");
        let project = tmp.join("project");
        write(project.join("b.txt"), "bee");
        write(project.join("a.md"), "# A");
        write(project.join("src/main.js"), "main");
        write(tmp.join("project-other/x.txt"), "other");
        write(tmp.join("secret.txt"), "secret");
        junction(&tmp.join("project-other"), &project.join("linked"));
        let (i, removed) = desk(&tmp, &[("W", project.to_string_lossy().into()), ("EMPTY", String::new()), ("GONE", tmp.join("missing").to_string_lossy().into())]);
        (tmp, i, project, removed)
    }
    fn p(x: &Path) -> String {
        x.to_string_lossy().into()
    }

    #[test]
    fn a_folder_is_listed_with_its_folders_first_and_a_link_is_listed_as_a_link() {
        let (_t, mut i, project, _) = world();
        assert_eq!(ok(&mut i, "file.list", json!(["W", p(&project)])), json!([
            { "name": "src", "path": p(&project.join("src")), "kind": "directory" }, { "name": "a.md", "path": p(&project.join("a.md")), "kind": "file" },
            { "name": "b.txt", "path": p(&project.join("b.txt")), "kind": "file" }, { "name": "linked", "path": p(&project.join("linked")), "kind": "link" }]));
        assert_eq!(ok(&mut i, "file.list", json!(["W", p(&project.join("src"))])).as_array().unwrap().iter().map(|e| e["name"].clone()).collect::<Vec<_>>(), [json!("main.js")]);
        assert_eq!(refused(call(&mut i, "file.list", json!(["W", p(&project.join("a.md"))]))), "not-a-directory");
    }

    #[test]
    fn a_text_file_is_read_and_written_only_as_a_whole() {
        let (_t, mut i, project, _) = world();
        let file = p(&project.join("a.md"));
        assert_eq!(ok(&mut i, "file.read", json!(["W", file])), json!("# A"));
        assert_eq!(ok(&mut i, "file.write", json!(["W", file, "# A\n\nmais"])), json!(true));
        assert_eq!(read(&file), "# A\n\nmais");
        assert_eq!(names(&project), ["a.md", "b.txt", "linked", "src"], "no temporary file is left");
        assert_eq!(refused(call(&mut i, "file.write", json!(["W", p(&project.join("new.txt")), "x"]))), "not-a-file");
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", p(&project.join("src"))]))), "not-a-file");
        std::fs::File::create(project.join("big.bin")).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", p(&project.join("big.bin"))]))), "too-large");
    }

    #[test]
    fn every_path_outside_the_folder_of_the_workspace_is_refused_for_every_method() {
        let (tmp, mut i, project, removed) = world();
        for target in [p(&tmp.join("secret.txt")), format!("{}\\..\\secret.txt", p(&project)), p(&tmp.join("project-other/x.txt")), p(tmp.path()), "secret.txt".into(), "..\\secret.txt".into(), "Z:\\elsewhere\\x.txt".into()] {
            for (m, a) in [("file.read", json!(["W", target])), ("file.list", json!(["W", target])), ("file.write", json!(["W", target, "changed"])), ("file.delete", json!(["W", target]))] {
                assert_eq!(refused(call(&mut i, m, a)), "outside-workspace", "{m} {target}");
            }
        }
        let through = p(&project.join("linked/x.txt"));
        for (m, a) in [("file.read", json!(["W", through])), ("file.write", json!(["W", through, "changed"])), ("file.delete", json!(["W", through]))] {
            assert_eq!(refused(call(&mut i, m, a)), "linked-path", "{m}");
        }
        assert!(removed.lock().unwrap().is_empty());
        assert_eq!([read(tmp.join("secret.txt")), read(tmp.join("project-other/x.txt"))], ["secret", "other"]);
    }

    #[test]
    fn a_workspace_without_a_folder_or_an_unknown_one_reaches_no_file() {
        let (_t, mut i, project, _) = world();
        for id in ["EMPTY", "GONE"] {
            assert_eq!(refused(call(&mut i, "file.list", json!([id, p(&project)]))), "no-working-directory", "{id}");
        }
        assert_eq!(refused(call(&mut i, "file.read", json!(["NOPE", p(&project.join("a.md"))]))), "unknown-workspace");
        assert_eq!(refused(call(&mut i, "file.delete", json!(["NOPE", p(&project.join("a.md"))]))), "unknown-workspace");
        assert!(project.join("a.md").exists());
    }

    #[test]
    fn a_removal_takes_exactly_the_chosen_entry_never_the_folder_of_the_workspace() {
        let (_t, mut i, project, removed) = world();
        assert_eq!(ok(&mut i, "file.delete", json!(["W", p(&project.join("b.txt"))])), json!(true));
        assert_eq!(*removed.lock().unwrap(), [project.join("b.txt")]);
        assert_eq!(names(&project), ["a.md", "linked", "src"]);
        assert_eq!(refused(call(&mut i, "file.delete", json!(["W", p(&project)]))), "workspace-folder");
        assert_eq!(refused(call(&mut i, "file.delete", json!(["W", p(&project.join("b.txt"))]))), "not-found");
        assert_eq!(removed.lock().unwrap().len(), 1);
        assert!(project.join("src/main.js").exists());
    }

    // File trees rooted outside the working folder. <tmp>/project is the folder of W and X; <tmp>/shared a folder the
    // person chooses; the data of the app is <tmp>/data.
    fn rooted() -> (Tmp, Inner, Log) {
        let tmp = Tmp::new("ork-tree-roots-");
        let project = tmp.join("project");
        std::fs::create_dir_all(&project).unwrap();
        write(tmp.join("shared/docs/a.md"), "# A");
        write(tmp.join("shared/top.txt"), "top");
        write(tmp.join("secret.txt"), "secret");
        write(tmp.join("elsewhere/x.txt"), "x");
        junction(&tmp.join("elsewhere"), &tmp.join("shared/linked"));
        junction(&tmp.join("shared"), &tmp.join("shortcut"));
        let (i, removed) = desk(&tmp, &[("W", p(&project)), ("X", p(&project))]);
        (tmp, i, removed)
    }
    fn trees(i: &mut Inner, id: &str, roots: &[PathBuf]) {
        let nodes: Vec<Value> = roots.iter().map(|r| json!({ "id": format!("tree-{}", r.display()), "content": { "fileTree": { "_0": { "rootPath": p(r) } } } })).collect();
        seed(i, id, |d| d["nodes"] = nodes.into());
    }
    fn tree(id: &str, root: Value) -> Value {
        json!({ "id": id, "frame": { "x": 0, "y": 0, "width": 300, "height": 300 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": "a", "lastModifiedAt": "a",
            "content": { "kind": "fileTree", "fileTree": { "rootPath": root } } })
    }

    #[test]
    fn a_folder_chosen_in_the_dialog_can_be_listed_and_become_the_root_of_a_file_tree_nothing_else_outside_the_workspace_can() {
        let (tmp, mut i, _) = rooted();
        let shared = tmp.join("shared");
        let mut n = 0;
        let mut create = |i: &mut Inner, id: &str, root: Value| { n += 1; call(i, "node.create", json!([id, tree(&format!("n{n}"), root)])) };
        assert_eq!(refused(call(&mut i, "file.list", json!(["W", p(&shared)]))), "outside-workspace");
        assert_eq!(refused(create(&mut i, "W", json!(p(&shared)))), "tree-root-not-chosen");
        i.chose("W", &p(&shared));
        assert_eq!(ok(&mut i, "file.list", json!(["W", p(&shared)])).as_array().unwrap().iter().map(|e| json!([e["name"], e["kind"]])).collect::<Vec<_>>(),
            [json!(["docs", "directory"]), json!(["linked", "link"]), json!(["top.txt", "file"])]);
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", p(&shared.join("top.txt"))]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.write", json!(["W", p(&shared.join("top.txt")), "changed"]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.list", json!(["X", p(&shared)]))), "outside-workspace");
        assert_eq!(refused(create(&mut i, "X", json!(p(&shared)))), "tree-root-not-chosen");
        for root in [json!(p(&shared)), json!(p(&shared.join("docs"))), json!(p(&tmp.join("project"))), Value::Null, json!("")] {
            create(&mut i, "W", root.clone()).unwrap_or_else(|e| panic!("{root}: {e}"));
        }
        for (root, c) in [(p(&shared.join("top.txt")), "not-a-directory"), (p(&shared.join("absent")), "not-a-directory"), (p(&tmp.join("shortcut")), "linked-path"),
            (p(&shared.join("linked")), "linked-path"), ("\\\\server\\share".into(), "invalid-root"), ("shared".into(), "invalid-root"), (p(tmp.path()), "invalid-root"), (p(&tmp.join("data")), "invalid-root"),
            (p(&tmp.join("data/workspaces")), "invalid-root"), (p(&tmp.join("elsewhere")), "tree-root-not-chosen")] {
            assert_eq!(refused(create(&mut i, "W", json!(root))), c, "{root}");
        }
        let id = file(&i, "W")["nodes"][0]["id"].clone();
        assert_eq!(refused(call(&mut i, "node.patch", json!(["W", id, { "content": { "kind": "fileTree", "patch": { "rootPath": p(&tmp.join("elsewhere")) } } }]))), "tree-root-not-chosen");
        ok(&mut i, "node.patch", json!(["W", id, { "content": { "kind": "fileTree", "patch": { "rootPath": p(&shared.join("docs")) } } }]));
        ok(&mut i, "node.patch", json!(["W", id, { "content": { "kind": "fileTree", "patch": { "currentPath": "anything" } } }]));
        assert_eq!(file(&i, "W")["nodes"].as_array().unwrap().len(), 5);
        assert_eq!(read(shared.join("top.txt")), "top");
    }

    #[test]
    fn inside_the_root_of_a_file_tree_the_workspace_holds_files_are_read_written_and_removed_outside_it_they_are_not() {
        let (tmp, mut i, removed) = rooted();
        let shared = tmp.join("shared");
        let f = p(&shared.join("docs/a.md"));
        trees(&mut i, "W", std::slice::from_ref(&shared));
        assert_eq!(ok(&mut i, "file.read", json!(["W", f])), json!("# A"));
        ok(&mut i, "file.write", json!(["W", f, "# B"]));
        assert_eq!(read(&f), "# B");
        assert_eq!(ok(&mut i, "file.list", json!(["W", p(&shared.join("docs"))]))[0]["name"], "a.md");
        for (m, a) in [("file.list", json!(["X", p(&shared)])), ("file.read", json!(["X", f])), ("file.write", json!(["X", f, "x"])), ("file.delete", json!(["X", f]))] {
            assert_eq!(refused(call(&mut i, m, a)), "outside-workspace", "{m}");
        }
        for target in [format!("{}\\..\\secret.txt", p(&shared)), p(&tmp.join("secret.txt")), p(&tmp.join("elsewhere/x.txt"))] {
            assert_eq!(refused(call(&mut i, "file.read", json!(["W", target]))), "outside-workspace", "{target}");
        }
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", p(&shared.join("linked/x.txt"))]))), "linked-path");
        assert_eq!(refused(call(&mut i, "file.list", json!(["W", p(&shared.join("linked"))]))), "linked-path");
        assert_eq!(refused(call(&mut i, "file.delete", json!(["W", p(&shared)]))), "tree-root");
        assert_eq!(refused(call(&mut i, "file.delete", json!(["W", p(&tmp.join("project"))]))), "workspace-folder");
        ok(&mut i, "file.delete", json!(["W", p(&shared.join("top.txt"))]));
        assert_eq!(*removed.lock().unwrap(), [shared.join("top.txt")]);
        assert!(Path::new(&f).exists());
        trees(&mut i, "W", &[tmp.join("shortcut")]);
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", p(&tmp.join("shortcut/docs/a.md"))]))), "outside-workspace");
        trees(&mut i, "W", &[]);
        assert_eq!(refused(call(&mut i, "file.read", json!(["W", f]))), "outside-workspace");
        assert_eq!(read(tmp.join("secret.txt")), "secret");
    }

    #[test]
    fn the_file_manager_is_opened_only_on_an_entry_the_workspace_may_reach() {
        let tmp = Tmp::new("ork-reveal-");
        let (project, shared) = (tmp.join("project"), tmp.join("shared"));
        write(project.join("a.md"), "# A");
        write(shared.join("b.md"), "# B");
        write(tmp.join("secret.txt"), "secret");
        let (mut i, _) = desk(&tmp, &[("W", p(&project)), ("X", p(&project))]);
        trees(&mut i, "W", std::slice::from_ref(&shared));
        let shown: Log = Default::default();
        let s = shown.clone();
        i.o.reveal = Box::new(move |x| { s.lock().unwrap().push(x.to_path_buf()); Ok(()) });
        for target in [project.join("a.md"), shared.clone(), shared.join("b.md")] {
            assert_eq!(ok(&mut i, "file.reveal", json!(["W", p(&target)])), json!(true));
        }
        assert_eq!(*shown.lock().unwrap(), [project.join("a.md"), shared.clone(), shared.join("b.md")]);
        assert_eq!(refused(call(&mut i, "file.reveal", json!(["W", p(&tmp.join("secret.txt"))]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.reveal", json!(["X", p(&shared.join("b.md"))]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.reveal", json!(["W", p(&project.join("absent.md"))]))), "not-found");
        assert_eq!(refused(call(&mut i, "file.reveal", json!(["W", "a.md"]))), "outside-workspace");
        assert_eq!(shown.lock().unwrap().len(), 3);
    }

    #[test]
    fn the_search_of_a_tree_finds_entries_by_name_below_a_folder_the_workspace_may_reach_and_enters_no_link() {
        let (tmp, mut i, _) = rooted();
        let project = tmp.join("project");
        write(project.join("src/lib/util.js"), "x");
        write(project.join("UTIL-notes.md"), "x");
        write(project.join("other.txt"), "x");
        write(tmp.join("elsewhere/util-outside.js"), "x");
        junction(&tmp.join("elsewhere"), &project.join("linked"));
        let found = ok(&mut i, "file.search", json!(["W", p(&project), "util"]));
        assert_eq!(found["truncated"], false);
        assert_eq!(found["matches"].as_array().unwrap().iter().map(|m| json!([m["name"], m["folder"], m["kind"]])).collect::<Vec<_>>(), [json!(["util.js", "src/lib", "file"]), json!(["UTIL-notes.md", "", "file"])]);
        assert_eq!(found["matches"][0]["path"], json!(p(&project.join(r"src\lib\util.js"))));
        let mut li: Vec<Value> = ok(&mut i, "file.search", json!(["W", p(&project), "LI"]))["matches"].as_array().unwrap().iter().map(|m| json!([m["name"], m["kind"]])).collect();
        li.sort_by_key(|x| x.to_string());
        assert_eq!(li, [json!(["lib", "directory"]), json!(["linked", "link"])]);
        assert_eq!(ok(&mut i, "file.search", json!(["W", p(&project), "   "]))["matches"], json!([]));
        assert_eq!(ok(&mut i, "file.search", json!(["W", p(&project.join("src")), "util"]))["matches"][0]["folder"], "lib");
        assert_eq!(refused(call(&mut i, "file.search", json!(["W", p(tmp.path()), "util"]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.search", json!(["W", p(&project.join("linked")), "util"]))), "linked-path");
        assert_eq!(refused(call(&mut i, "file.search", json!(["W", p(&tmp.join("shared")), "a"]))), "outside-workspace");
        trees(&mut i, "W", &[tmp.join("shared")]);
        assert_eq!(ok(&mut i, "file.search", json!(["W", p(&tmp.join("shared")), "a.md"]))["matches"][0]["folder"], "docs");
        assert_eq!(refused(call(&mut i, "file.search", json!(["X", p(&tmp.join("shared")), "a"]))), "outside-workspace");
        assert_eq!(refused(call(&mut i, "file.search", json!(["W", p(&project.join("other.txt")), "x"]))), "not-a-directory");
        for n in 0..230 {
            write(project.join(format!("many/same-{n:03}.log")), "");
        }
        let many = ok(&mut i, "file.search", json!(["W", p(&project.join("many")), "same"]));
        assert_eq!([json!(many["matches"].as_array().unwrap().len()), many["truncated"].clone()], [json!(200), json!(true)]);
    }
}
