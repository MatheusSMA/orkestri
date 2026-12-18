//! Port of desktop/attachments.cjs: files attached to a canvas. A `file` card points at the original where it is
//! ("referenced") or owns a copy in the media folder of its workspace ("embedded"), as `alwaysCopyAttachments` says.
//! A media request never leaves the media folder of the workspace it names.
use crate::*;
use ork_store::owned_path;

const MAX_IMAGE: u64 = 20 * 1024 * 1024; // the largest image a note takes
const TYPES: [(&str, &str); 5] = [(".png", "image/png"), (".jpg", "image/jpeg"), (".jpeg", "image/jpeg"), (".gif", "image/gif"), (".webp", "image/webp")];
// What Windows runs, instead of showing, when it is asked to open it.
const RUNS: [&str; 30] = [".exe", ".com", ".bat", ".cmd", ".msi", ".msp", ".scr", ".pif", ".cpl", ".lnk", ".url", ".ps1", ".psm1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh", ".hta", ".jar",
    ".reg", ".msc", ".appref-ms", ".application", ".gadget", ".inf", ".scf", ".py", ".pyw"];

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri attachments", code, detail)
}
// One copy that must not replace anything (COPYFILE_EXCL).
fn copy_new(from: &Path, to: &Path) -> R<()> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    std::io::copy(&mut source, &mut target)?;
    Ok(())
}

impl Inner {
    // SPEC_DEVIATION of the JS: the copies live in `files` of the workspace folder.
    pub(crate) fn media_dir(&mut self, workspace_id: &str) -> R<PathBuf> {
        self.ws.get(workspace_id)?;
        owned_path(&self.root.root, &["workspaces", workspace_id, "files"])
    }

    /// The card as it is stored: the linked file as the page named it, or a copy of it (and the copy's path).
    pub(crate) fn attach(&mut self, workspace_id: &str, node: &Value) -> R<(Value, Option<PathBuf>)> {
        let id = st(&node["id"]);
        let file = &node["content"]["file"];
        let mode = &file["storageMode"];
        let name_ok = file["displayName"].as_str().is_some_and(|n| !n.is_empty() && utf16(n) <= 255);
        let original = mode["originalPath"].as_str().filter(|p| absolute(p));
        if !name_ok || mode["kind"] != "referenced" || mode.as_object().is_none_or(|m| m.len() != 2) || original.is_none() {
            return Err(fail("invalid-attachment", id));
        }
        let original = resolve(Path::new(original.unwrap()));
        if !is_file(&original) {
            return Err(fail("not-a-file", original.to_string_lossy()));
        }
        // Own (owner request 2026-11-18, item 53): a file already in this workspace's media folder (a picture pasted on
        // the canvas, saved there by the page) is the card's own copy, whatever the preference says.
        let media = self.media_dir(workspace_id)?;
        if original.parent() == Some(resolve(&media).as_path()) {
            let filename = original.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut stored = node.clone();
            stored["content"]["file"]["storageMode"] = json!({ "kind": "embedded", "filename": filename });
            return Ok((stored, None));
        }
        if self.root.preferences_get()?.get("alwaysCopyAttachments") != Some(&json!(true)) {
            return Ok((node.clone(), None));
        }
        let e: String = extname(&original.to_string_lossy()).to_lowercase().chars().filter(|c| *c == '.' || c.is_ascii_lowercase() || c.is_ascii_digit()).collect();
        let filename = format!("{}{e}", self.t.id());
        let media = self.media_dir(workspace_id)?;
        std::fs::create_dir_all(&media)?;
        let target = owned_path(&media, &[&filename])?;
        copy_new(&original, &target)?;
        let mut stored_file = file.clone();
        stored_file["storageMode"] = json!({ "kind": "embedded", "filename": filename });
        let mut stored = node.clone();
        stored["content"] = json!({ "kind": "file", "file": stored_file });
        Ok((stored, Some(target)))
    }

    /// An image the person picked for a note: copied into the media folder under a new name, the original left where it is.
    pub(crate) fn import_image(&mut self, workspace_id: &str, original: &str) -> R<Value> {
        let media = self.media_dir(workspace_id)?;
        if !absolute(original) {
            return Err(fail("not-a-file", original));
        }
        let original = resolve(Path::new(original));
        let kind = extname(&original.to_string_lossy()).to_lowercase();
        if !TYPES.iter().any(|(x, _)| *x == kind) {
            return Err(fail("not-an-image", &kind));
        }
        let meta = std::fs::metadata(&original).ok().filter(|m| m.is_file()).ok_or_else(|| fail("not-a-file", original.to_string_lossy()))?;
        if meta.len() > MAX_IMAGE {
            return Err(fail("image-too-large", original.to_string_lossy()));
        }
        std::fs::create_dir_all(&media)?;
        let target = owned_path(&media, &[&format!("{}{kind}", self.t.id())])?;
        copy_new(&original, &target)?;
        Ok(json!({ "path": target.to_string_lossy() }))
    }

    // That one file of that media folder, or a refusal.
    fn media_file(&mut self, workspace_id: &str, name: &str, pathname: &str) -> R<PathBuf> {
        if basename(name, "") != name || name.starts_with('.') || name.is_empty() {
            return Err(fail("outside-media", pathname));
        }
        let file = owned_path(self.media_dir(workspace_id)?, &[name])?;
        if !is_file(&file) {
            return Err(fail("not-found", pathname));
        }
        Ok(file)
    }


    /// The file of an attached-file card: its copy in the media folder, or the original the card points at.
    pub fn attached(&mut self, workspace_id: &str, node_id: &str) -> R<PathBuf> {
        let workspace = self.ws.get(workspace_id)?["workspace"].clone();
        let mode = nodes(&workspace).iter().find(|n| n["id"] == node_id).map(|n| n["content"]["file"]["_0"]["storageMode"].clone()).unwrap_or(Value::Null);
        let file = if let Some(name) = mode["embedded"]["filename"].as_str() {
            self.media_file(workspace_id, name, &format!("/{workspace_id}/{name}"))?
        } else if let Some(p) = mode["referenced"]["originalPath"].as_str().filter(|p| absolute(p)) {
            resolve(Path::new(p))
        } else {
            return Err(fail("invalid-attachment", node_id));
        };
        if !is_file(&file) {
            return Err(fail("not-a-file", node_id));
        }
        Ok(file)
    }

    /// "Abrir Arquivo": a file the system would RUN instead of show is refused.
    pub(crate) fn open_attachment(&mut self, workspace_id: &str, node_id: &str) -> R<Value> {
        let file = self.attached(workspace_id, node_id)?;
        if runs(&file.to_string_lossy()) {
            return Err(fail("runnable-attachment", node_id));
        }
        (self.o.open_path)(&file).map_err(foreign)?;
        Ok(json!(true))
    }
}

/// Whether the system would run `file`, not show it.
pub fn runs(file: &str) -> bool { RUNS.contains(&extname(file).to_lowercase().as_str()) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    struct W {
        tmp: Tmp,
        i: Inner,
        original: PathBuf,
        media: PathBuf,
    }
    fn world(always_copy: bool) -> W {
        let tmp = Tmp::new("ork-attach-");
        let mut o = options("NOW");
        o.new_id = Box::new(|| "name-1".into());
        let (mut i, _) = open(&tmp, o);
        let mut n = 0;
        i.ws.new_id = Box::new(move || { n += 1; ["W", "X"][n - 1].into() });
        create_workspace(&mut i, "");
        create_workspace(&mut i, "");
        i.root.preferences_set(json!({ "alwaysCopyAttachments": always_copy })).unwrap();
        write(tmp.join("originals/photo.PNG"), "ORIGINAL");
        W { original: tmp.join("originals/photo.PNG"), media: tmp.join("data/workspaces/W/files"), tmp, i }
    }
    fn node(mode: Value, name: &str) -> Value {
        json!({ "id": "n1", "frame": { "x": 0, "y": 0, "width": 100, "height": 100 }, "zIndex": 1, "isLocked": false, "isRedacted": false, "groupId": null, "createdAt": "a", "lastModifiedAt": "a",
            "content": { "kind": "file", "file": { "displayName": name, "storageMode": mode } } })
    }
    fn create(w: &mut W, n: Value) -> R<Value> {
        call(&mut w.i, "node.create", json!(["W", n]))
    }
    fn stored(w: &mut W) -> Value {
        file(&w.i, "W")["nodes"][0]["content"]["file"]["_0"].clone()
    }

    #[test]
    fn with_the_preference_off_the_file_is_linked_where_it_is_and_nothing_is_copied() {
        let mut w = world(false);
        let original = w.original.to_string_lossy().to_string();
        create(&mut w, node(json!({ "kind": "referenced", "originalPath": original }), "photo.PNG")).unwrap();
        assert_eq!(stored(&mut w)["storageMode"], json!({ "referenced": { "originalPath": original } }));
        assert!(names(&w.media).is_empty());
        assert_eq!(refused(w.i.call("node.create", vec![json!("W"), node(json!({ "kind": "referenced", "originalPath": original }), "photo.PNG")], Some("old".into()))), "stale");
    }

    #[test]
    fn a_picture_already_in_the_media_folder_is_the_cards_own_copy_and_is_not_copied_again() {
        let mut w = world(false);
        write(w.media.join("pasted.png"), "PASTED");
        let pasted = w.media.join("pasted.png").to_string_lossy().to_string();
        create(&mut w, node(json!({ "kind": "referenced", "originalPath": pasted }), "pasted.png")).unwrap();
        assert_eq!(stored(&mut w), json!({ "displayName": "pasted.png", "storageMode": { "embedded": { "filename": "pasted.png" } } }));
        assert_eq!(names(&w.media), ["pasted.png"]);
    }

    #[test]
    fn with_the_preference_on_the_card_owns_a_copy_in_the_media_folder_of_its_workspace() {
        let mut w = world(true);
        let original = w.original.to_string_lossy().to_string();
        create(&mut w, node(json!({ "kind": "referenced", "originalPath": original }), "photo.PNG")).unwrap();
        assert_eq!(stored(&mut w), json!({ "displayName": "photo.PNG", "storageMode": { "embedded": { "filename": "name-1.png" } } }));
        assert_eq!(ok(&mut w.i, "note.mediaDir", json!(["W"])), json!(w.media.to_string_lossy()));
        assert_eq!(read(w.media.join("name-1.png")), "ORIGINAL");
        std::fs::write(&w.original, "CHANGED").unwrap();
        assert_eq!(read(w.media.join("name-1.png")), "ORIGINAL");
        assert!(names(w.tmp.join("data/workspaces/X/files")).is_empty());
    }

    #[test]
    fn a_change_that_is_refused_leaves_no_copy_behind() {
        let mut w = world(true);
        let original = w.original.to_string_lossy().to_string();
        let n = node(json!({ "kind": "referenced", "originalPath": original }), "photo.PNG");
        assert_eq!(refused(w.i.call("node.create", vec![json!("W"), n.clone()], Some("g0".into()))), "stale");
        assert!(names(&w.media).is_empty());
        create(&mut w, n.clone()).unwrap();
        std::fs::remove_file(w.media.join("name-1.png")).unwrap();
        assert_eq!(refused(create(&mut w, n.clone())), "duplicate-node");
        assert!(names(&w.media).is_empty());
        assert_eq!(read(&w.original), "ORIGINAL");
        // A copy never replaces a file that is already there.
        let mut taken = world(true);
        write(taken.media.join("name-1.png"), "EARLIER");
        let original = taken.original.to_string_lossy().to_string();
        let e = create(&mut taken, node(json!({ "kind": "referenced", "originalPath": original }), "photo.PNG")).unwrap_err();
        assert_eq!(e.code, "EEXIST");
        assert_eq!(read(taken.media.join("name-1.png")), "EARLIER");
    }

    #[test]
    fn the_page_cannot_name_a_copy_a_folder_a_missing_file_or_a_relative_path() {
        let mut w = world(true);
        let original = w.original.to_string_lossy().to_string();
        let originals = w.tmp.join("originals").to_string_lossy().to_string();
        for (mode, name, c) in [(json!({ "kind": "embedded", "filename": "..\\workspace.json" }), "photo.PNG", "invalid-attachment"), (json!({ "kind": "referenced", "originalPath": "photo.PNG" }), "photo.PNG", "invalid-attachment"),
            (json!({ "kind": "referenced", "originalPath": original, "filename": "x" }), "photo.PNG", "invalid-attachment"), (json!({ "kind": "referenced", "originalPath": original }), "", "invalid-attachment"),
            (json!({ "kind": "referenced", "originalPath": originals }), "photo.PNG", "not-a-file"), (json!({ "kind": "referenced", "originalPath": format!("{originals}\\absent.bin") }), "photo.PNG", "not-a-file")] {
            assert_eq!(refused(create(&mut w, node(mode.clone(), name))), c, "{mode}");
        }
        assert!(names(&w.media).is_empty());
    }


    #[test]
    fn an_image_picked_for_a_note_is_copied_into_the_media_folder_under_a_new_name_and_the_original_stays() {
        let mut w = world(false);
        let original = w.original.to_string_lossy().to_string();
        assert_eq!(ok(&mut w.i, "note.importImage", json!(["W", original])), json!({ "path": w.media.join("name-1.png").to_string_lossy() }));
        assert_eq!(read(w.media.join("name-1.png")), "ORIGINAL");
        assert_eq!(read(&w.original), "ORIGINAL");
        write(w.media.join("name-1.png"), "EARLIER");
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", original]))), "EEXIST");
        assert_eq!(read(w.media.join("name-1.png")), "EARLIER");
    }

    #[test]
    fn what_is_no_image_file_is_too_large_or_names_no_workspace_is_not_copied() {
        let mut w = world(false);
        let originals = w.tmp.join("originals");
        for name in ["page.html", "script.js", "photo.png.exe", "photo", "vector.svg"] {
            write(originals.join(name), "x");
            assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", originals.join(name).to_string_lossy()]))), "not-an-image", "{name}");
        }
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", "photo.png"]))), "not-a-file");
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", originals.join("absent.png").to_string_lossy()]))), "not-a-file");
        std::fs::create_dir(originals.join("folder.png")).unwrap();
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", originals.join("folder.png").to_string_lossy()]))), "not-a-file");
        let large = originals.join("large.jpg");
        std::fs::File::create(&large).unwrap().set_len(20 * 1024 * 1024 + 1).unwrap();
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["W", large.to_string_lossy()]))), "image-too-large");
        std::fs::OpenOptions::new().write(true).open(&large).unwrap().set_len(20 * 1024 * 1024).unwrap();
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["unknown", w.original.to_string_lossy()]))), "unknown-workspace");
        assert!(names(&w.media).is_empty());
        assert_eq!(ok(&mut w.i, "note.importImage", json!(["W", large.to_string_lossy()])), json!({ "path": w.media.join("name-1.jpg").to_string_lossy() }));
        // A media folder replaced by a junction is refused before anything is written through it.
        let x = w.tmp.join("data/workspaces/X/files");
        std::fs::remove_dir(&x).unwrap();
        junction(&originals, &x);
        assert_eq!(refused(call(&mut w.i, "note.importImage", json!(["X", w.original.to_string_lossy()]))), "ORK_LINKED_PATH");
        assert!(names(&originals).iter().all(|n| !n.starts_with("name-1")));
        std::fs::remove_dir(&x).unwrap();
    }

    fn cards(w: &mut W) {
        let original = w.original.to_string_lossy().to_string();
        let absent = w.tmp.join("originals/absent.bin").to_string_lossy().to_string();
        let file = |id: &str, mode: Value| json!({ "id": id, "content": { "file": { "_0": { "storageMode": mode } } } });
        seed(&mut w.i, "W", |d| d["nodes"] = json!([file("copied", json!({ "embedded": { "filename": "copy-1.png" } })), file("linked", json!({ "referenced": { "originalPath": original } })),
            file("gone", json!({ "referenced": { "originalPath": absent } })), file("escaping", json!({ "embedded": { "filename": "..\\workspace.json" } })),
            file("relative", json!({ "referenced": { "originalPath": "photo.PNG" } })), { "id": "note", "content": { "stickyNote": { "_0": {} } } },
            file("pdf", json!({ "embedded": { "filename": "doc.pdf" } })), file("exe", json!({ "embedded": { "filename": "tool.EXE" } })), file("bat", json!({ "embedded": { "filename": "run.bat" } })),
            file("lnk", json!({ "embedded": { "filename": "go.lnk" } })), file("ps1", json!({ "embedded": { "filename": "script.ps1" } }))]));
        for name in ["copy-1.png", "doc.pdf", "tool.EXE", "run.bat", "go.lnk", "script.ps1"] {
            write(w.media.join(name), "X");
        }
    }

    #[test]
    fn the_file_manager_is_opened_on_the_file_of_an_attached_file_card_taken_from_the_stored_card() {
        let mut w = world(false);
        cards(&mut w);
        let shown = Arc::new(Mutex::new(Vec::new()));
        let s = shown.clone();
        w.i.o.reveal = Box::new(move |p| { s.lock().unwrap().push(p.to_path_buf()); Ok(()) });
        assert_eq!(ok(&mut w.i, "file.revealAttachment", json!(["W", "copied"])), json!(true));
        assert_eq!(ok(&mut w.i, "file.revealAttachment", json!(["W", "linked"])), json!(true));
        assert_eq!(*shown.lock().unwrap(), [w.media.join("copy-1.png"), w.original.clone()]);
        assert_eq!(refused(call(&mut w.i, "file.revealAttachment", json!(["W", "gone"]))), "not-a-file");
        assert_eq!(refused(call(&mut w.i, "file.revealAttachment", json!(["W", "escaping"]))), "outside-media");
        for id in ["relative", "note", "no-such-card"] {
            assert_eq!(refused(call(&mut w.i, "file.revealAttachment", json!(["W", id]))), "invalid-attachment", "{id}");
        }
        assert_eq!(refused(call(&mut w.i, "file.revealAttachment", json!(["X", "copied"]))), "invalid-attachment");
        assert_eq!(refused(call(&mut w.i, "file.revealAttachment", json!(["unknown", "copied"]))), "unknown-workspace");
        assert_eq!(shown.lock().unwrap().len(), 2, "nothing is shown for a refused card");
    }

    #[test]
    fn abrir_arquivo_opens_the_file_of_the_stored_card_with_the_system_and_never_one_the_system_would_run() {
        let mut w = world(false);
        cards(&mut w);
        let opened = Arc::new(Mutex::new(Vec::new()));
        let s = opened.clone();
        w.i.o.open_path = Box::new(move |p| { s.lock().unwrap().push(p.to_path_buf()); Ok(()) });
        assert_eq!(ok(&mut w.i, "file.openAttachment", json!(["W", "pdf"])), json!(true));
        assert_eq!(ok(&mut w.i, "file.openAttachment", json!(["W", "linked"])), json!(true));
        for id in ["exe", "bat", "lnk", "ps1"] {
            assert_eq!(refused(call(&mut w.i, "file.openAttachment", json!(["W", id]))), "runnable-attachment", "{id}");
        }
        assert_eq!(refused(call(&mut w.i, "file.openAttachment", json!(["W", "escaping"]))), "outside-media");
        assert_eq!(refused(call(&mut w.i, "file.openAttachment", json!(["W", "note"]))), "invalid-attachment");
        assert_eq!(refused(call(&mut w.i, "file.openAttachment", json!(["X", "pdf"]))), "invalid-attachment");
        assert_eq!(*opened.lock().unwrap(), [w.media.join("doc.pdf"), w.original.clone()]);
    }
}
