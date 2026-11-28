//! Port of desktop/data.cjs: backups (now, list, delete, export, import), moving the storage and deleting all data, over
//! the verified copy of ork-store (`walk`, `copy_verified`). A backup is a folder holding `orkestri-backup.json`
//! { format: 'orkestri-backup', version: 1, createdAt, files: [{ path, size, sha256 }] } and `data/`, written last.
use crate::*;
use ork_store::envelope::{LOCK, TAKEOVER};
use ork_store::migrate::{copy_verified, walk};
use ork_store::owned_path;
use sha2::{Digest, Sha256};

pub const MANIFEST: &str = "orkestri-backup.json";
const FORMAT: &str = "orkestri-backup";
const STAGE: &str = ".import-";

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri data", code, detail)
}
fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
// Entries of a data root that are not data: its lock, the import staging, the core's runtime status (also the one older
// builds wrote under the old product's name).
fn transient(name: &str) -> bool {
    name == LOCK || name == TAKEOVER || name.starts_with(STAGE) || name.ends_with("-core-status.json")
}
fn inside(child: &Path, parent: &Path) -> bool {
    below(parent, child).is_some_and(|rel| !rel.is_empty())
}
fn under(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').filter(|s| !s.is_empty()).fold(base.to_path_buf(), |p, part| p.join(part))
}
fn sorted_names(dir: &Path) -> R<Vec<String>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)?.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    Ok(names)
}

/// A full backup of `root` written to `destination` (absent). The manifest is written last.
pub fn write_backup(root: &Path, destination: &Path, created_at: &str) -> R<Value> {
    if exists(destination) {
        return Err(StoreError::new("CopyError", "copy-destination-exists", Some(destination.display().to_string())));
    }
    let data = destination.join("data");
    std::fs::create_dir_all(&data)?;
    let mut files = Vec::new();
    for name in sorted_names(root)? {
        if transient(&name) || name == "backups" {
            continue;
        }
        for mut file in copy_verified(&root.join(&name), &data.join(&name))?["files"].as_array().cloned().unwrap_or_default() {
            let rel = st(&file["path"]).to_string();
            file["path"] = if rel.is_empty() { name.clone() } else { format!("{name}/{rel}") }.into();
            files.push(file);
        }
    }
    let bytes: f64 = files.iter().map(|x| f(&x["size"])).sum();
    ork_store::write_atomic(&destination.join(MANIFEST), format!("{}\n", ork_store::pretty(&json!({ "format": FORMAT, "version": 1, "createdAt": created_at, "files": files }))).as_bytes())?;
    Ok(json!({ "path": destination.to_string_lossy(), "createdAt": created_at, "files": files.len(), "bytes": num(bytes) }))
}

/// The manifest of a backup folder, or why it is not one of ours.
pub fn read_manifest(folder: &Path) -> R<Value> {
    let manifest: Value = std::fs::read(folder.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| fail("backup-unsupported", format!("{} has no {MANIFEST}", folder.display())))?;
    if manifest["format"] != FORMAT || manifest["version"] != 1 || !manifest["files"].is_array() || !manifest["createdAt"].is_string() {
        return Err(fail("backup-unsupported", format!("{}: unknown backup format", folder.display())));
    }
    Ok(manifest)
}

/// Where a picked path leads: the backup folder, from the folder or from its manifest file. An archive of the
/// previous app is refused by name.
pub fn backup_folder(picked: &str) -> R<PathBuf> {
    let resolved = resolve(Path::new(picked));
    if resolved.to_string_lossy().to_lowercase().ends_with(".zip") {
        return Err(fail("backup-legacy-unavailable", "backups of the previous app cannot be imported until a fixture of their format exists"));
    }
    Ok(if resolved.file_name().is_some_and(|n| n == MANIFEST) { resolved.parent().unwrap().to_path_buf() } else { resolved })
}

/// A backup whose every file is present with its recorded size and hash, and nothing else: (folder, createdAt, data).
pub fn verified_backup(folder: &Path) -> R<(PathBuf, String, PathBuf)> {
    let manifest = read_manifest(folder)?;
    let data = folder.join("data");
    let mut found: Vec<String> = walk(&data).map_err(|e| fail("backup-damaged", e.to_string()))?.into_iter().filter(|(_, d)| !d).map(|(p, _)| p).collect();
    let mut listed: Vec<String> = manifest["files"].as_array().unwrap().iter().map(|x| st(&x["path"]).to_string()).collect();
    found.sort();
    listed.sort();
    if found != listed {
        return Err(fail("backup-damaged", format!("{}: files differ from the manifest", folder.display())));
    }
    for file in manifest["files"].as_array().unwrap() {
        let bytes = std::fs::read(under(&data, st(&file["path"])))?;
        if bytes.len() as f64 != f(&file["size"]) || sha(&bytes) != st(&file["sha256"]) {
            return Err(fail("backup-damaged", st(&file["path"])));
        }
    }
    Ok((folder.to_path_buf(), st(&manifest["createdAt"]).into(), data))
}

/// The data root this run uses: the one a move recorded in `pointer`, else `fallback`. A recorded root that is gone
/// stops the start; it is never silently replaced by another.
pub fn storage_root(pointer: &Path, fallback: &Path) -> R<PathBuf> {
    let text = match std::fs::read(pointer) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(fallback.to_path_buf()),
        Err(e) => return Err(e.into()),
    };
    let recorded: Value = serde_json::from_slice(&text).map_err(|e| StoreError::new("Error", "", Some(e.to_string())))?;
    let path = recorded["path"].as_str().filter(|p| absolute(p)).ok_or_else(|| fail("storage-pointer-invalid", pointer.to_string_lossy()))?;
    if !Path::new(path).exists() {
        return Err(fail("storage-missing", format!("{path}; remove {} to use {}", pointer.display(), fallback.display())));
    }
    owned_path(path, &[])
}

/// The backups under backups/ of a root, newest first.
pub fn list(root: &Path) -> R<Vec<Value>> {
    let backups = owned_path(root, &["backups"])?;
    let names = match std::fs::read_dir(&backups) {
        Ok(r) => r.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut all: Vec<Value> = names.iter().filter_map(|name| {
        let folder = backups.join(name);
        let m = read_manifest(&folder).ok()?;
        let files = m["files"].as_array().unwrap();
        Some(json!({ "path": folder.to_string_lossy(), "createdAt": m["createdAt"], "files": files.len(), "bytes": num(files.iter().map(|x| f(&x["size"])).sum()) }))
    }).collect();
    all.sort_by(|a, b| locale_cmp(st(&b["createdAt"]), st(&a["createdAt"])));
    Ok(all)
}

/// Only a backup folder directly under backups/ of this root.
pub fn delete_backup(root: &Path, target: &str) -> R<Value> {
    let folder = resolve(Path::new(target));
    let backups = owned_path(root, &["backups"])?;
    if folder.parent() != Some(backups.as_path()) {
        return Err(fail("not-a-backup", folder.to_string_lossy()));
    }
    read_manifest(&owned_path(&backups, &[&folder.file_name().unwrap().to_string_lossy()])?)?;
    std::fs::remove_dir_all(&folder)?;
    Ok(json!(true))
}

impl Inner {
    fn backup_now(&mut self, label: &str) -> R<Value> {
        let now = self.now();
        let stamp = format!("{}-{}{label}", now.replace([':', '.'], "-"), &uuid::Uuid::new_v4().to_string()[..8]);
        let root = self.root.root.clone();
        write_backup(&root, &owned_path(&root, &["backups", &stamp])?, &now)
    }
    pub(crate) fn data_backup_now(&mut self) -> R<Value> {
        self.backup_now("")
    }
    pub(crate) fn data_export(&mut self) -> R<Value> {
        let now = self.now();
        let options = json!({ "title": "Export Full Backup", "defaultPath": format!("Orkestri backup {}", now.chars().take(10).collect::<String>()) });
        let Some(target) = (self.o.save_dialog)(&options).map_err(foreign)?.filter(|t| !t.is_empty()) else { return Ok(Value::Null) };
        let root = self.root.root.clone();
        Ok(write_backup(&root, &resolve(Path::new(&target)), &now)?["path"].clone())
    }
    pub(crate) fn data_pick(&mut self) -> R<Value> {
        let options = json!({ "title": "Restore From Backup", "properties": ["openFile"], "filters": [{ "name": "Orkestri backup", "extensions": ["json"] }, { "name": "All files", "extensions": ["*"] }] });
        let Some(picked) = (self.o.open_dialog)(&options).map_err(foreign)?.into_iter().next() else { return Ok(Value::Null) };
        let (path, created_at, _) = verified_backup(&backup_folder(&picked)?)?;
        Ok(json!({ "path": path.to_string_lossy(), "kind": "full", "createdAt": created_at }))
    }
    // Ends the terminals of every workspace through the guarded deletion, then removes every data entry but `keep`.
    fn clear(&mut self, keep: &[&str]) -> R<()> {
        let ids: Vec<String> = self.ws.list()?.iter().filter_map(|w| w["id"].as_str().or(w["workspace"]["id"].as_str()).map(str::to_string)).collect();
        for id in ids {
            let _ = self.dispatch("workspace.delete", &[json!(id)], "");
        }
        let root = self.root.root.clone();
        for name in sorted_names(&root)? {
            if !transient(&name) && !keep.contains(&name.as_str()) {
                let target = owned_path(&root, &[&name])?;
                let _ = std::fs::remove_dir_all(&target).or_else(|_| std::fs::remove_file(&target));
            }
        }
        Ok(())
    }
    // The files of the root were replaced: the stores, the core and the terminals read them again.
    fn replaced(&mut self) -> R<()> {
        self.ws.reload();
        (self.o.core_sync)();
        let preferences = Value::Object(self.root.preferences_get()?);
        self.emit("preferences.onChanged", preferences);
        (self.o.start_stored)();
        Ok(())
    }
    /// The current data is backed up first (verified), the chosen backup is verified and copied into a staging folder of
    /// the root (verified), and only then is the current data replaced by it.
    pub(crate) fn data_import(&mut self, picked: &str, kind: &str) -> R<Value> {
        if kind != "full" {
            return Err(fail("backup-kind-unsupported", kind));
        }
        let (path, _, data) = verified_backup(&backup_folder(picked)?)?;
        let safety = self.backup_now("-before-import")?;
        let root = self.root.root.clone();
        let stage = owned_path(&root, &[&format!("{STAGE}{}", uuid::Uuid::new_v4())])?;
        copy_verified(&data, &stage)?;
        self.clear(&["backups"])?;
        for name in sorted_names(&stage)? {
            if name != "backups" {
                std::fs::rename(stage.join(&name), owned_path(&root, &[&name])?)?;
            }
        }
        let _ = std::fs::remove_dir_all(&stage);
        self.replaced()?;
        Ok(json!({ "restored": path.to_string_lossy(), "safetyBackup": safety["path"] }))
    }
    /// Copies every data entry, backups included, into an empty folder and records it as the root of the next start.
    pub(crate) fn data_move(&mut self) -> R<Value> {
        let pointer = self.o.pointer_file.clone().ok_or_else(|| foreign("not-wired:storage-pointer".into()))?;
        let options = json!({ "title": "Choose Storage Location", "properties": ["openDirectory", "createDirectory"] });
        let Some(picked) = (self.o.open_dialog)(&options).map_err(foreign)?.into_iter().next() else { return Ok(Value::Null) };
        let target = owned_path(resolve(Path::new(&picked)), &[])?;
        let root = self.root.root.clone();
        if target == root || inside(&target, &root) || inside(&root, &target) {
            return Err(fail("storage-target-overlaps", target.to_string_lossy()));
        }
        if std::fs::read_dir(&target)?.next().is_some() {
            return Err(fail("storage-target-not-empty", target.to_string_lossy()));
        }
        for name in sorted_names(&root)? {
            if !transient(&name) {
                copy_verified(&root.join(&name), &target.join(&name))?;
            }
        }
        ork_store::write_atomic(&pointer, format!("{}\n", json!({ "path": target.to_string_lossy() })).as_bytes())?;
        Ok(json!({ "path": target.to_string_lossy(), "restartRequired": true }))
    }
    /// Asked first in the Data tab. Backups stay, so this too can be undone by an import.
    pub(crate) fn data_delete_all(&mut self) -> R<Value> {
        self.clear(&["backups"])?;
        self.replaced()?;
        Ok(json!(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    // Every file under a folder with its bytes, as a sorted list.
    fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        fn visit(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
                let p = e.path();
                if p.is_dir() { visit(base, &p, out) } else { out.push((below(base, &p).unwrap().join("/"), std::fs::read(&p).unwrap())); }
            }
        }
        visit(dir, dir, &mut out);
        out.sort();
        out
    }
    fn sample(dir: &Path) {
        write(dir.join("workspaces/w1/workspace.json"), "{\"schemaVersion\":2}");
        write(dir.join("workspaces/w1/notes/nota ç.md"), "texto\n");
        std::fs::create_dir_all(dir.join("workspaces/w1/snapshots")).unwrap();
        write(dir.join("blob.bin"), [0u8, 255, 1, 254]);
        write(dir.join("orkestri-core-status.json"), "{\"pid\":1}");
    }
    type Answers = Arc<Mutex<Vec<(String, Option<String>)>>>;
    struct Tl {
        tmp: Tmp,
        i: Inner,
        root: PathBuf,
        answers: Answers,
        stops: Arc<Mutex<usize>>,
        rx: Receiver<(String, Value)>,
    }
    fn tools() -> Tl {
        let tmp = Tmp::new("ork-data-");
        let clock = std::sync::atomic::AtomicI64::new(0);
        let mut o = options("x");
        o.pointer_file = None;
        let (mut i, rx) = open(&tmp, o);
        i.t.now = Box::new(move || iso(1_795_003_200_000 + 1000 * clock.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        let root = i.root.root.clone();
        sample(&root);
        let answers: Answers = Default::default();
        let (a1, a2) = (answers.clone(), answers.clone());
        let answer = move |a: &Answers, o: &Value| { let (title, path) = a.lock().unwrap().remove(0); assert_eq!(title, st(&o["title"])); path };
        i.o.save_dialog = Box::new(move |o| Ok(answer(&a1, o)));
        i.o.open_dialog = Box::new(move |o| Ok(answer(&a2, o).into_iter().collect()));
        i.o.pointer_file = Some(tmp.join("storage-location.json"));
        let stops: Arc<Mutex<usize>> = Default::default();
        let s = stops.clone();
        i.o.start_stored = Box::new(move || *s.lock().unwrap() += 1);
        Tl { tmp, i, root, answers, stops, rx }
    }
    fn data_of(root: &Path) -> Vec<(String, Vec<u8>)> {
        tree(root).into_iter().filter(|(n, _)| ![LOCK, "orkestri-core-status.json"].contains(&n.as_str()) && !n.starts_with("backups/")).collect()
    }
    fn p(x: &Path) -> String {
        x.to_string_lossy().into()
    }

    #[test]
    fn backup_now_writes_a_listed_backup_whose_manifest_hashes_are_the_real_bytes_and_delete_removes_only_it() {
        let mut t = tools();
        assert_eq!(ok(&mut t.i, "data.lastBackupAt", json!([])), Value::Null);
        let made = ok(&mut t.i, "data.backupNow", json!([]));
        let listed = ok(&mut t.i, "data.listBackups", json!([]));
        assert_eq!(listed.as_array().unwrap().iter().map(|b| b["path"].clone()).collect::<Vec<_>>(), [made["path"].clone()]);
        assert_eq!(ok(&mut t.i, "data.lastBackupAt", json!([])), made["createdAt"]);
        let manifest = json_of(Path::new(st(&made["path"])).join(MANIFEST));
        assert_eq!(manifest["format"], "orkestri-backup");
        let paths: Vec<String> = manifest["files"].as_array().unwrap().iter().map(|x| st(&x["path"]).to_string()).collect();
        for want in ["blob.bin", "workspaces/w1/notes/nota ç.md", "workspaces/w1/workspace.json"] {
            assert!(paths.contains(&want.to_string()), "{want}");
        }
        assert!(!paths.iter().any(|x| x == LOCK || x == "orkestri-core-status.json"));
        assert!(transient(&format!("{}p-core-status.json", ork_store::old_name())));
        for file in manifest["files"].as_array().unwrap() {
            assert_eq!(st(&file["sha256"]), sha(&std::fs::read(under(&t.root, st(&file["path"]))).unwrap()));
        }
        std::fs::create_dir(t.root.join("backups/half")).unwrap();
        assert_eq!(ok(&mut t.i, "data.listBackups", json!([])).as_array().unwrap().len(), 1);
        assert_eq!(refused(call(&mut t.i, "data.deleteBackup", json!([p(&t.root)]))), "not-a-backup");
        assert_eq!(refused(call(&mut t.i, "data.deleteBackup", json!([p(&t.root.join("backups/half"))]))), "backup-unsupported");
        assert_eq!(ok(&mut t.i, "data.deleteBackup", json!([made["path"]])), json!(true));
        assert!(!Path::new(st(&made["path"])).exists());
        assert!(t.root.join("workspaces/w1/workspace.json").exists());
    }

    #[test]
    fn export_then_import_restores_the_exported_state_after_a_verified_backup_of_the_current_one() {
        let mut t = tools();
        let ws = create_workspace(&mut t.i, "");
        let exported = t.tmp.join("exports/full");
        t.answers.lock().unwrap().push(("Export Full Backup".into(), Some(p(&exported))));
        assert_eq!(ok(&mut t.i, "data.exportBackup", json!([])), json!(p(&exported)));
        let at_export = data_of(&t.root);
        write(t.root.join("workspaces/w2/workspace.json"), "{\"later\":true}");
        write(t.root.join("workspaces/w1/notes/nota ç.md"), "changed\n");
        let before_import = data_of(&t.root);
        t.answers.lock().unwrap().push(("Restore From Backup".into(), Some(p(&exported.join(MANIFEST)))));
        let picked = ok(&mut t.i, "data.pickBackupToImport", json!([]));
        assert_eq!([&picked["path"], &picked["kind"]], [&json!(p(&exported)), &json!("full")]);
        let result = ok(&mut t.i, "data.importBackup", json!([picked["path"], "full"]));
        assert_eq!(data_of(&t.root), at_export);
        assert!(t.rx.try_iter().any(|(n, _)| n == "workspace.onChanged"), "the workspace {ws} was deleted through the guarded deletion");
        assert_eq!(*t.stops.lock().unwrap(), 1, "replaced: the stored terminals start again");
        assert!(t.root.join(LOCK).exists());
        assert!(names(&t.root).iter().all(|n| !n.starts_with(".import-")));
        assert_eq!(tree(&Path::new(st(&result["safetyBackup"])).join("data")).into_iter().filter(|(n, _)| n != "orkestri-core-status.json").collect::<Vec<_>>(), before_import);
        assert!(ok(&mut t.i, "data.listBackups", json!([])).as_array().unwrap().iter().any(|b| b["path"] == result["safetyBackup"]));
    }

    #[test]
    fn backups_of_the_previous_app_foreign_folders_and_damaged_backups_are_refused_with_the_reason_and_nothing_changes() {
        let mut t = tools();
        let before = data_of(&t.root);
        let legacy = t.tmp.join("Backup antigo.zip");
        write(&legacy, "PK");
        t.answers.lock().unwrap().push(("Restore From Backup".into(), Some(p(&legacy))));
        assert_eq!(refused(call(&mut t.i, "data.pickBackupToImport", json!([]))), "backup-legacy-unavailable");
        assert_eq!(refused(call(&mut t.i, "data.importBackup", json!([p(&legacy), "full"]))), "backup-legacy-unavailable");
        assert_eq!(refused(call(&mut t.i, "data.importBackup", json!([p(&t.tmp.join("nothing")), "full"]))), "backup-unsupported");
        let made = ok(&mut t.i, "data.backupNow", json!([]));
        let made = PathBuf::from(st(&made["path"]));
        write(made.join("data/workspaces/w1/workspace.json"), "{\"schemaVersion\":3}");
        assert_eq!(refused(call(&mut t.i, "data.importBackup", json!([p(&made), "full"]))), "backup-damaged");
        std::fs::remove_file(made.join("data/workspaces/w1/workspace.json")).unwrap();
        assert_eq!(refused(call(&mut t.i, "data.importBackup", json!([p(&made), "full"]))), "backup-damaged");
        assert_eq!(refused(call(&mut t.i, "data.importBackup", json!([p(&made), "partial"]))), "backup-kind-unsupported");
        assert_eq!(data_of(&t.root), before);
    }

    #[test]
    fn move_copies_the_data_and_backups_into_an_empty_folder_and_records_it_the_current_root_is_left_as_it_was() {
        let mut t = tools();
        ok(&mut t.i, "data.backupNow", json!([]));
        let before = tree(&t.root);
        let target = t.tmp.join("moved");
        std::fs::create_dir(&target).unwrap();
        write(t.tmp.join("full/x.txt"), "x");
        t.answers.lock().unwrap().push(("Choose Storage Location".into(), Some(p(&t.tmp.join("full")))));
        assert_eq!(refused(call(&mut t.i, "data.moveStorage", json!([]))), "storage-target-not-empty");
        t.answers.lock().unwrap().push(("Choose Storage Location".into(), Some(p(&t.root.join("workspaces")))));
        assert_eq!(refused(call(&mut t.i, "data.moveStorage", json!([]))), "storage-target-overlaps");
        t.answers.lock().unwrap().push(("Choose Storage Location".into(), Some(p(&target))));
        assert_eq!(ok(&mut t.i, "data.moveStorage", json!([])), json!({ "path": p(&target), "restartRequired": true }));
        assert_eq!(tree(&target), before.iter().filter(|(n, _)| ![LOCK, "orkestri-core-status.json"].contains(&n.as_str())).cloned().collect::<Vec<_>>());
        assert_eq!(tree(&t.root), before);
        let pointer = t.tmp.join("storage-location.json");
        assert_eq!(storage_root(&pointer, &t.root).unwrap(), target);
        std::fs::remove_dir_all(&target).unwrap();
        assert_eq!(storage_root(&pointer, &t.root).unwrap_err().code, "storage-missing");
        assert_eq!(storage_root(&t.tmp.join("none.json"), &t.root).unwrap(), t.root);
    }

    #[test]
    fn delete_all_ends_the_workspaces_through_the_guarded_deletion_and_removes_all_data_but_the_backups() {
        let mut t = tools();
        let ws = create_workspace(&mut t.i, "");
        let made = ok(&mut t.i, "data.backupNow", json!([]));
        assert_eq!(ok(&mut t.i, "data.deleteAll", json!([])), json!(true));
        assert!(t.rx.try_iter().any(|(n, p)| n == "workspace.onChanged" && p["workspaceId"] == ws.as_str()));
        assert_eq!(*t.stops.lock().unwrap(), 1);
        assert_eq!(names(&t.root), [LOCK, "backups", "orkestri-core-status.json"]);
        assert!(Path::new(st(&made["path"])).join(MANIFEST).exists());
    }

    #[test]
    fn a_cancelled_dialog_changes_nothing() {
        let mut t = tools();
        let before = tree(&t.root);
        for title in ["Export Full Backup", "Restore From Backup", "Choose Storage Location"] {
            t.answers.lock().unwrap().push((title.into(), None));
        }
        assert_eq!(ok(&mut t.i, "data.exportBackup", json!([])), Value::Null);
        assert_eq!(ok(&mut t.i, "data.pickBackupToImport", json!([])), Value::Null);
        assert_eq!(ok(&mut t.i, "data.moveStorage", json!([])), Value::Null);
        assert_eq!(tree(&t.root), before);
    }
}
