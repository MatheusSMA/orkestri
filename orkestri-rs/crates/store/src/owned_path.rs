//! A path this app owns under a base folder. Every part that already exists, the base included,
//! must be a real folder or file: a link or junction in the way is refused. This sees links that
//! are already there; it does not defend against a swap between this check and the operation.
use crate::{below, js_absolute, resolve, Result, StoreError};
use std::path::{Path, PathBuf};

pub const LINKED: &str = "ORK_LINKED_PATH";
pub const OUTSIDE: &str = "ORK_OUTSIDE_PATH";

fn refuse(code: &str, message: String) -> StoreError {
    StoreError::new("OwnedPathError", code, Some(message))
}

pub fn owned_path(base: impl AsRef<Path>, parts: &[&str]) -> Result<PathBuf> {
    let base = base.as_ref();
    if !js_absolute(&base.to_string_lossy()) {
        return Err(refuse(OUTSIDE, "Absolute base folder required".into()));
    }
    let root = resolve(base)?;
    let target = resolve(&parts.iter().fold(root.clone(), |p, part| p.join(part)))?;
    let rel = match below(&root, &target) {
        Some(rel) if !rel.first().is_some_and(|p| p.starts_with("..")) => rel,
        _ => return Err(refuse(OUTSIDE, format!("Path leaves {}: {}", root.display(), target.display()))),
    };
    let mut current = root;
    for part in std::iter::once(None).chain(rel.iter().map(Some)) {
        if let Some(part) = part {
            current.push(part);
        }
        match std::fs::symlink_metadata(&current) {
            Err(e) if crate::is_enoent(&e) => break, // nothing below exists yet
            Err(e) => return Err(e.into()),
            // std reports a junction (a name-surrogate reparse point) as a symlink, as Node's lstat does
            Ok(m) if m.file_type().is_symlink() => {
                return Err(refuse(LINKED, format!("Orkestri refuses a linked path: {}", current.display())))
            }
            Ok(_) => {}
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn tree() -> Tmp {
        let t = Tmp::new("ork-owned-");
        let dir = t.path();
        std::fs::create_dir_all(dir.join("base/inner")).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere/inner")).unwrap();
        std::fs::write(dir.join("base/inner/file.txt"), "own").unwrap();
        t
    }
    fn code(r: Result<PathBuf>) -> String {
        let e = r.unwrap_err();
        assert_eq!(e.name, "OwnedPathError");
        e.code
    }

    #[test]
    fn a_plain_path_under_the_base_is_returned_whether_or_not_its_tail_exists_yet() {
        let t = tree();
        let base = t.path().join("base");
        assert_eq!(owned_path(&base, &[]).unwrap(), base);
        assert_eq!(owned_path(&base, &["inner", "file.txt"]).unwrap(), base.join("inner").join("file.txt"));
        assert_eq!(owned_path(&base, &["new", "deeper", "file.txt"]).unwrap(), base.join("new").join("deeper").join("file.txt"));
        assert_eq!(owned_path(t.path().join("not-created-yet"), &["x"]).unwrap(), t.path().join("not-created-yet").join("x"));
    }

    #[test]
    fn a_link_or_junction_at_the_base_in_the_middle_or_at_the_end_is_refused_so_is_leaving_the_base() {
        let t = tree();
        let (dir, base, elsewhere) = (t.path(), t.path().join("base"), t.path().join("elsewhere"));
        junction(&elsewhere, &dir.join("linked-base"));
        assert_eq!(code(owned_path(dir.join("linked-base"), &[])), LINKED);
        assert_eq!(code(owned_path(dir.join("linked-base"), &["inner", "file.txt"])), LINKED);
        junction(&elsewhere, &base.join("middle"));
        assert_eq!(code(owned_path(&base, &["middle", "inner", "file.txt"])), LINKED);
        assert_eq!(code(owned_path(&base, &["middle", "not-there-yet.txt"])), LINKED);
        junction(&elsewhere.join("inner"), &base.join("inner").join("leaf"));
        assert_eq!(code(owned_path(&base, &["inner", "leaf"])), LINKED);
        assert_eq!(code(owned_path(&base, &["..", "elsewhere"])), OUTSIDE);
        assert_eq!(code(owned_path(&base, &["inner", "..", "..", "elsewhere", "inner"])), OUTSIDE);
        assert_eq!(code(owned_path("relative/base", &["x"])), OUTSIDE);
        // The real neighbours of those links are still fine.
        assert_eq!(owned_path(&base, &["inner", "file.txt"]).unwrap(), base.join("inner").join("file.txt"));
    }
}
