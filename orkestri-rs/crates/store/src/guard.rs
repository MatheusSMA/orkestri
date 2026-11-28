//! Refuses upstream material: the copied trees of the old product and a folder named after it (an installed copy).
use crate::{resolve, Result, StoreError};
use std::path::{Path, PathBuf};

pub const CODE: &str = "ORK_UPSTREAM_PATH";
// Whole path segments, case-insensitive. A file merely named like one of them is not under it.
const ROOTS: &[&[&str]] = &[&["replica"], &["replica-test"], &["app-replica"], &["upstream"], &["analysis", "extracted"]];

fn under_forbidden_root(absolute: &str) -> bool {
    let lower = absolute.to_lowercase();
    let segments: Vec<&str> = lower.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    ROOTS.iter().any(|root| segments.windows(root.len()).any(|w| w == *root)) || segments.contains(&crate::old_name().as_str())
}

fn refuse(absolute: &Path) -> Result<()> {
    let s = absolute.to_string_lossy();
    if under_forbidden_root(&s) {
        return Err(StoreError::new("Error", CODE, Some(format!("Orkestri refuses upstream path: {s}"))));
    }
    Ok(())
}

/// Returns the resolved path, or refuses. Checks the written path and, when it exists, the real
/// one: a link or junction pointing into a forbidden tree is a real dependency on it.
pub fn assert_allowed(target: &str, base: &Path) -> Result<PathBuf> {
    if target.is_empty() {
        return Err(StoreError::new("TypeError", "", Some("Path required".into())));
    }
    let resolved = resolve(&base.join(target))?;
    refuse(&resolved)?; // before any filesystem access to that path
    match std::fs::canonicalize(&resolved) {
        Ok(real) => refuse(&real)?,
        Err(e) if crate::is_enoent(&e) => {}
        Err(e) => return Err(e.into()),
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    fn repo() -> PathBuf {
        resolve(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
    }
    fn refused(target: &Path, base: &Path) -> bool {
        assert_allowed(&target.to_string_lossy(), base).is_err_and(|e| e.code == CODE)
    }
    fn cwd() -> PathBuf {
        std::env::current_dir().unwrap()
    }

    #[test]
    fn refuses_every_forbidden_root() {
        let repo = repo();
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        for target in [
            repo.join("replica").join("resources").join("app.asar"),
            repo.join("app-replica").join("launch.cjs"),
            repo.join("dist").join("orkestri").join("resources").join("upstream").join("app.asar"),
            repo.join("analysis").join("extracted").join("out").join("main").join("index.js"),
            home.join("AppData").join("Local").join("Programs").join(crate::old_name()).join("resources").join("app.asar"),
        ] {
            assert!(refused(&target, &cwd()), "{}", target.display());
        }
    }

    #[test]
    fn refuses_relative_mixed_case_and_parent_directory_forms() {
        let repo = repo();
        let base = repo.join("orkestri");
        assert!(refused(Path::new("../replica/resources"), &base));
        assert!(refused(&repo.join("REPLICA").join("Resources"), &cwd()));
        assert!(refused(&repo.join("App-Replica").join("launch.cjs"), &cwd()));
        assert!(refused(&repo.join("orkestri").join("..").join("app-replica").join("launch.cjs"), &cwd()));
        assert!(refused(Path::new("desktop/../../Analysis/Extracted/out"), &base));
    }

    #[test]
    fn allows_own_sources_including_names_that_only_contain_a_forbidden_word() {
        let repo = repo();
        let own = repo.join("orkestri").join("core").join("router.cjs");
        assert_eq!(assert_allowed(&own.to_string_lossy(), &cwd()).unwrap(), own);
        assert_eq!(assert_allowed("desktop/guard.cjs", &repo.join("orkestri")).unwrap(), repo.join("orkestri").join("desktop").join("guard.cjs"));
        for name in ["replica-view.jsx", "upstreaming.md"] {
            let file = repo.join("orkestri").join("ui").join("src").join(name);
            assert_eq!(assert_allowed(&file.to_string_lossy(), &cwd()).unwrap(), file);
        }
        let analysis = repo.join("analysis").join("local-coverage").join("notes.md");
        assert_eq!(assert_allowed(&analysis.to_string_lossy(), &cwd()).unwrap(), analysis);
    }

    #[test]
    fn refuses_a_link_that_points_into_a_forbidden_tree() {
        let t = Tmp::new("ork-guard-");
        let root = t.path();
        for dir in ["replica", "own"] {
            std::fs::create_dir(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("replica").join("secret.cjs"), "module.exports = 'upstream';\n").unwrap();
        junction(&root.join("replica"), &root.join("own").join("vendor"));
        assert!(refused(&root.join("own").join("vendor").join("secret.cjs"), &cwd()));
    }

    #[test]
    fn replica_test_is_a_forbidden_root_like_the_others_by_path() {
        let repo = repo();
        // A folder that only starts with the same letters is not that root.
        let near = repo.join("replica-testing").join("notes.md");
        assert_eq!(assert_allowed(&near.to_string_lossy(), &cwd()).unwrap(), near);
        assert!(refused(&repo.join("replica-test").join("resources").join("app.asar"), &cwd()));
        assert!(refused(Path::new("../Replica-Test/resources"), &repo.join("orkestri")));
        assert!(refused(&repo.join("orkestri").join("..").join("replica-test"), &cwd()));
    }
}
