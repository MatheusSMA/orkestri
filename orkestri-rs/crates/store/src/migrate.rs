//! The verified copy of desktop/data.cjs (`walk`, `copy_verified`): what a backup, an export and a move of the data use.
use crate::{below, js_absolute, resolve, sha256, Result, StoreError};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};


fn copy_error(code: &str, at: impl Into<String>) -> StoreError {
    StoreError::new("CopyError", code, Some(at.into()))
}
fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}
fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ---- verified copy (desktop/data.cjs) ----

/// Every entry under `source` ('' is the source itself) as (path with '/', is folder), in a fixed
/// order. A link, junction or anything that is neither a plain file nor a folder refuses the tree.
pub fn walk(source: &Path) -> Result<Vec<(String, bool)>> {
    fn visit(abs: &Path, rel: String, out: &mut Vec<(String, bool)>) -> Result<()> {
        let m = std::fs::symlink_metadata(abs)?;
        if m.file_type().is_symlink() {
            return Err(copy_error("copy-linked", s(abs)));
        }
        if m.is_dir() {
            out.push((rel.clone(), true));
            let mut names: Vec<String> = std::fs::read_dir(abs)?.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<std::io::Result<_>>()?;
            names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16())); // the order of JS sort()
            for name in names {
                let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                visit(&abs.join(&name), child, out)?;
            }
        } else if m.is_file() {
            out.push((rel, false));
        } else {
            return Err(copy_error("copy-unsupported", s(abs)));
        }
        Ok(())
    }
    let mut out = Vec::new();
    visit(source, String::new(), &mut out)?;
    Ok(out)
}

fn under(base: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() { base.to_path_buf() } else { rel.split('/').fold(base.to_path_buf(), |p, part| p.join(part)) }
}


/// Copies a plain file or folder tree to `destination`, which must not exist, and verifies the copy:
/// every written file is read back and must match the bytes read from the source, and the copied tree
/// must list exactly the entries of the source. Returns `{ files: [{ path, size, sha256 }], bytes }`.
pub fn copy_verified(source: &Path, destination: &Path) -> Result<Value> {
    if !js_absolute(&s(source)) || !js_absolute(&s(destination)) {
        return Err(copy_error("copy-absolute-required", format!("{} -> {}", source.display(), destination.display())));
    }
    let (source, destination) = (resolve(source)?, resolve(destination)?);
    if below(&source, &destination).is_some_and(|rel| !rel.is_empty() && !rel[0].starts_with("..")) {
        return Err(copy_error("copy-destination-inside-source", s(&destination)));
    }
    let entries = walk(&source)?;
    if exists(&destination) {
        return Err(copy_error("copy-destination-exists", s(&destination)));
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut files = Vec::new();
    for (rel, folder) in &entries {
        let target = under(&destination, rel);
        if *folder {
            std::fs::create_dir(&target)?; // never recursive: an existing folder is an error
            continue;
        }
        let bytes = std::fs::read(under(&source, rel))?;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        files.push((rel.clone(), bytes.len(), sha256(&bytes)));
    }
    if walk(&destination)? != entries {
        return Err(copy_error("copy-mismatch", s(&destination)));
    }
    for (rel, size, hash) in &files {
        let bytes = std::fs::read(under(&destination, rel))?;
        if bytes.len() != *size || sha256(&bytes) != *hash {
            return Err(copy_error("copy-mismatch", s(&under(&destination, rel))));
        }
    }
    let total: usize = files.iter().map(|f| f.1).sum();
    let files: Vec<Value> = files.into_iter().map(|(path, size, sha256)| json!({ "path": path, "size": size, "sha256": sha256 })).collect();
    Ok(json!({ "files": files, "bytes": total }))
}

// ---- plan ----
