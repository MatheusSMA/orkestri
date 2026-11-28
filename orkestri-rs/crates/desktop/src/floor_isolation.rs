//! Port of desktop/floor-isolation.cjs: an ISOLATED floor, whose terminals work in a git worktree of their own.
//!   branch   the typed one, or  floor/<slug of the floor name>
//!   folder   <parent of the repository>/.orkestri/floors/<slug of the repository's name>--<slug of the branch>   (-2 … -50 on a clash)
//!            (floors made by older builds and the Electron app stay where they are, under `.<old name>/floors`)
//!   record   isolation { id, branchName, clonePath, workingSubdirectory, cloneKind: 'worktree', seeding }
//!   and a descriptor  <data>/floors/<workspaceId>/<floorId>/floor.json  { version: 1, …, state: 'pending' | 'ready' | 'orphaned' }
//! git runs only when the person asked, with an argument list, never through a shell, never on a remote; nothing is
//! forced; only what the operation itself made is ever taken back, and only while it is still as it was made.
use ork_os::NoWindow;
use crate::*;
use ork_store::owned_path;
use sha2::{Digest, Sha256};

pub struct Git {
    pub ok: bool,
    pub out: String,
    pub err: String,
}
pub type GitFn = Box<dyn Fn(&[&str], &Path) -> Git + Send>;

/// A refusal of this module, with what a floor held when it was refused for holding something.
#[derive(Debug)]
pub struct Refusal(pub StoreError, pub Option<Value>);
impl From<StoreError> for Refusal {
    fn from(e: StoreError) -> Self {
        Refusal(e, None)
    }
}
impl From<std::io::Error> for Refusal {
    fn from(e: std::io::Error) -> Self {
        Refusal(e.into(), None)
    }
}
type IR<T> = Result<T, Refusal>;
/// The key of a descriptor that says the floor made its branch (so only then may it remove it).
const OURS: &str = "branchCreatedByOrkestri";

fn fail(code: &str, detail: impl AsRef<str>) -> Refusal {
    Refusal(refuse("Orkestri floor isolation", code, detail), None)
}

/// The environment git is started in: nothing named GIT_* of this process is passed on (it would select another
/// repository than the folder git is started in), except the ceiling that stops git from looking above a folder.
pub fn git_environment(from: impl Iterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = from.filter(|(k, _)| !k.to_uppercase().starts_with("GIT_") || k.eq_ignore_ascii_case("GIT_CEILING_DIRECTORIES")).collect();
    env.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
    env
}

/// One run of git: { ok, out, err }. Never a shell.
pub fn run_git(args: &[&str], cwd: &Path) -> Git {
    let done = ork_os::NoWindow::no_window(&mut std::process::Command::new("git")).args(args).current_dir(cwd).env_clear().envs(git_environment(std::env::vars()))
        .stdin(std::process::Stdio::null()).no_window().output();
    match done {
        Ok(o) => Git { ok: o.status.success(), out: String::from_utf8_lossy(&o.stdout).trim().into(), err: String::from_utf8_lossy(&o.stderr).trim().into() },
        Err(e) => Git { ok: false, out: String::new(), err: e.to_string() },
    }
}

/// lowercase, every run of what is no letter of a to z or digit becomes one dash, the dashes at both ends go.
pub fn slug_for_branch(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() { "floor".into() } else { format!("floor/{slug}") }
}
/// lowercase, spaces become dashes, only letters, digits and dashes are kept.
pub fn slug_for_folder(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.to_lowercase().chars() {
        if c.is_whitespace() {
            if !space {
                out.push('-');
            }
            space = true;
            continue;
        }
        space = false;
        if c.is_alphabetic() || c.is_numeric() || c == '-' {
            out.push(c);
        }
    }
    out
}
fn same(a: &str, b: &str) -> bool {
    resolve(Path::new(a)).to_string_lossy().to_lowercase() == resolve(Path::new(b)).to_string_lossy().to_lowercase()
}
fn p(x: &Path) -> String {
    x.to_string_lossy().into_owned()
}
fn sha_file(file: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(file)?, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub struct Isolation {
    pub data_root: PathBuf,
    pub git: GitFn,
}

impl Isolation {
    pub fn new(data_root: &Path) -> Isolation {
        Isolation { data_root: data_root.to_path_buf(), git: Box::new(run_git) }
    }
    fn git(&self, args: &[&str], cwd: &str) -> Git {
        (self.git)(args, Path::new(cwd))
    }
    fn descriptor_of(&self, workspace_id: &str, floor_id: &str) -> R<PathBuf> {
        owned_path(&self.data_root, &["floors", workspace_id, floor_id, "floor.json"])
    }
    // A checkout is owned only under <parent>/.orkestri/floors (or the `.<old name>/floors` of older builds), as a real folder.
    fn owned_checkout(&self, d: &Value) -> IR<PathBuf> {
        let repo = PathBuf::from(st(&d["repoRoot"]));
        let parent = repo.parent().unwrap_or(&repo).to_path_buf();
        let wt = resolve(Path::new(&crate::ipc::js_text(&d["worktreePath"])));
        for home in [".orkestri".to_string(), format!(".{}", ork_store::old_name())] {
            if let Some(inside) = below(&parent.join(&home).join("floors"), &wt).filter(|parts| parts.len() == 1) {
                return Ok(owned_path(&parent, &[home.as_str(), "floors", &inside[0]])?);
            }
        }
        Err(fail("folder-not-owned", crate::ipc::js_text(&d["worktreePath"])))
    }
    pub fn read_descriptor(&self, workspace_id: &str, floor_id: &str) -> Option<Value> {
        let file = self.descriptor_of(workspace_id, floor_id).ok()?;
        let mut d: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        // Older builds and the Electron app named this key after the old product: read as ours, so it is written back as ours.
        let old = ork_store::old_name();
        if let Some(made) = d.as_object_mut().and_then(|o| o.shift_remove(&format!("branchCreatedBy{}{}", old[..1].to_uppercase(), &old[1..]))) {
            d[OURS] = made;
        }
        Some(d)
    }
    fn write_descriptor(&self, d: &Value) -> R<()> {
        let file = self.descriptor_of(st(&d["workspaceId"]), st(&d["floorId"]))?;
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(&file, format!("{}\n", ork_store::pretty(d)))?;
        Ok(())
    }
    fn drop_descriptor(&self, workspace_id: &str, floor_id: &str) -> R<()> {
        let file = self.descriptor_of(workspace_id, floor_id)?;
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
        Ok(())
    }

    /// The repository a folder is in: its root, its common git folder and the commit it stands on; or why there is none.
    pub fn repository_of(&self, folder: &Value) -> IR<Value> {
        let folder = folder.as_str().filter(|f| !f.is_empty() && is_dir(f)).ok_or_else(|| fail("no-working-directory", ""))?;
        if !self.git(&["--version"], folder).ok {
            return Err(fail("git-unavailable", ""));
        }
        let (root, common) = (self.git(&["rev-parse", "--show-toplevel"], folder), self.git(&["rev-parse", "--git-common-dir"], folder));
        if !root.ok || !common.ok {
            return Err(fail("not-a-repository", folder));
        }
        let head = self.git(&["rev-parse", "--verify", "HEAD^{commit}"], folder);
        if !head.ok {
            return Err(fail("no-commit", folder));
        }
        let repo_root = resolve(Path::new(&root.out));
        // The folder must be a project OF that repository: its root, or a folder that holds something it tracks.
        if !same(&p(&repo_root), folder) && self.git(&["ls-files", "--", "."], folder).out.is_empty() {
            return Err(fail("folder-not-of-the-repository", p(&repo_root)));
        }
        let common_dir = resolve(&Path::new(folder).join(&common.out));
        let sub = below(&repo_root, &resolve(Path::new(folder))).unwrap_or_default().join("/");
        Ok(json!({ "repoRoot": p(&repo_root), "commonDir": p(&common_dir), "head": head.out, "workingSubdirectory": sub }))
    }
    fn branch_exists(&self, repo: &str, branch: &str) -> bool {
        self.git(&["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")], repo).ok
    }
    fn tip_of(&self, repo: &str, branch: &str) -> Option<String> {
        let done = self.git(&["rev-parse", "--verify", &format!("refs/heads/{branch}^{{commit}}")], repo);
        done.ok.then_some(done.out)
    }
    /// The checkouts git knows of that repository: [{ path, head, branch | null }].
    pub fn checkouts(&self, repo: &str) -> Vec<Value> {
        let out = self.git(&["worktree", "list", "--porcelain"], repo).out.replace("\r\n", "\n");
        out.split("\n\n").filter_map(|block| {
            let value = |key: &str| block.lines().find_map(|l| l.strip_prefix(&format!("{key} ")).map(|v| v.trim().to_string()));
            let path = value("worktree")?;
            Some(json!({ "path": p(&resolve(Path::new(&path))), "head": value("HEAD"), "branch": value("branch").map(|b| b.trim_start_matches("refs/heads/").to_string()) }))
        }).collect()
    }

    /// Makes the checkout of a new floor. Answers (descriptor still 'pending', isolation record): `settle` marks it ready
    /// once the floor is in its workspace, `undo` takes it back when it could not be.
    #[allow(clippy::too_many_arguments)]
    pub fn provision(&self, workspace_id: &str, floor_id: &str, working_directory: &Value, name: &str, branch: Option<&str>, existing_branch: bool, id: &str, now: &str) -> IR<(Value, Value)> {
        let repository = self.repository_of(working_directory)?;
        let repo = st(&repository["repoRoot"]).to_string();
        let branch_name = branch.map(str::trim).filter(|b| !b.is_empty()).map(str::to_string).unwrap_or_else(|| slug_for_branch(name));
        if !self.git(&["check-ref-format", "--branch", &branch_name], &repo).ok {
            return Err(fail("invalid-branch", &branch_name));
        }
        let exists_ = self.branch_exists(&repo, &branch_name);
        if existing_branch && !exists_ {
            return Err(fail("branch-missing", &branch_name));
        }
        if !existing_branch && exists_ {
            return Err(fail("branch-exists", &branch_name));
        }
        if self.checkouts(&repo).iter().any(|c| c["branch"] == branch_name.as_str()) {
            return Err(fail("branch-in-use", &branch_name));
        }
        // A folder that is there already is never used and never emptied: the next free name is taken.
        let repo_path = PathBuf::from(&repo);
        let parent = repo_path.parent().unwrap_or(&repo_path).to_path_buf();
        let folder_name = format!("{}--{}", slug_for_folder(&p(Path::new(repo_path.file_name().unwrap_or_default()))), slug_for_folder(&branch_name.replace('/', "-")));
        let placed = |suffix: &str| owned_path(&parent, &[".orkestri", "floors", &format!("{folder_name}{suffix}")]);
        let mut worktree = placed("")?;
        let mut number = 2;
        while worktree.exists() {
            if number > 50 {
                return Err(fail("folder-taken", p(&placed("")?)));
            }
            worktree = placed(&format!("-{number}"))?;
            number += 1;
        }
        self.descriptor_of(workspace_id, floor_id)?; // the place of the record is checked before anything is made
        let base = if existing_branch { self.tip_of(&repo, &branch_name) } else { Some(st(&repository["head"]).to_string()) };
        let descriptor = json!({ "version": 1, "workspaceId": workspace_id, "floorId": floor_id, "commonDir": repository["commonDir"], "repoRoot": repo, "worktreePath": p(&worktree), "branch": branch_name,
            OURS: !existing_branch, "createdAt": now, "state": "pending", "baseOid": base });
        self.write_descriptor(&descriptor)?;
        std::fs::create_dir_all(worktree.parent().unwrap())?;
        let wt = p(&worktree);
        let added = if existing_branch { self.git(&["worktree", "add", &wt, &branch_name], &repo) } else { self.git(&["worktree", "add", "-b", &branch_name, &wt, st(&repository["head"])], &repo) };
        if !added.ok {
            self.undo(&descriptor);
            return Err(fail("worktree-failed", added.err.lines().next().unwrap_or("")));
        }
        Ok((descriptor, json!({ "id": id, "branchName": branch_name, "clonePath": wt, "workingSubdirectory": repository["workingSubdirectory"], "cloneKind": "worktree", "seeding": "checkout" })))
    }
    pub fn settle(&self, descriptor: &Value) -> R<()> {
        let mut d = descriptor.clone();
        d["state"] = "ready".into();
        self.write_descriptor(&d)
    }

    /// Takes back what `provision` made, and only that, and only while it is as it was made. Answers what was LEFT, with
    /// the reason for each. Whatever is left keeps its descriptor, marked 'orphaned'.
    pub fn undo(&self, d: &Value) -> Vec<String> {
        let orphan = |left: &[String]| {
            let mut o = d.clone();
            o["state"] = "orphaned".into();
            o["left"] = json!(left);
            let _ = self.write_descriptor(&o);
        };
        if self.owned_checkout(d).is_err() {
            let left = vec!["folder-not-owned".to_string()];
            orphan(&left);
            return left;
        }
        let (repo, wt, branch) = (st(&d["repoRoot"]), st(&d["worktreePath"]), st(&d["branch"]));
        let mut left = Vec::new();
        match self.checkouts(repo).into_iter().find(|c| same(st(&c["path"]), wt)) {
            Some(known) if known["branch"] != branch => left.push("checkout-on-another-branch".to_string()),
            // A checkout that holds anything in no commit stays; a state that cannot be read is treated as holding something.
            Some(_) => {
                let empty = self.holds(wt).is_ok_and(|seen| seen["changed"] == 0 && seen["untracked"] == 0 && seen["ignored"] == 0);
                if !empty || !self.git(&["worktree", "remove", wt], repo).ok {
                    left.push("checkout-has-changes".into());
                }
            }
            None if Path::new(wt).exists() => left.push("folder-is-not-a-checkout".into()),
            None => {}
        }
        if left.is_empty() && d[OURS] == true && self.branch_exists(repo, branch) {
            // The branch goes only if it still points at the commit it was made at.
            if self.tip_of(repo, branch).map(Value::from).unwrap_or(Value::Null) != d["baseOid"] {
                left.push("branch-has-new-commits".into());
            } else if !self.git(&["branch", "-D", branch], repo).ok {
                left.push("branch-not-removed".into());
            }
        }
        if left.is_empty() {
            let _ = self.drop_descriptor(st(&d["workspaceId"]), st(&d["floorId"]));
        } else {
            orphan(&left);
        }
        left
    }

    /// What a checkout holds that is in no commit: changed, untracked and IGNORED entries, and the state they were read
    /// from ({ stamp, folders }). A checkout whose state cannot be read is refused: unknown is never taken for empty.
    pub fn holds(&self, folder: &str) -> IR<Value> {
        let status = self.git(&["-c", "core.quotepath=false", "status", "--porcelain", "--ignored=matching", "--untracked-files=all"], folder);
        if !status.ok {
            return Err(fail("checkout-unreadable", folder));
        }
        let lines: Vec<String> = status.out.split('\n').map(|l| l.trim_end_matches('\r').to_string()).filter(|l| !l.is_empty()).collect();
        let ignored = lines.iter().filter(|l| l.starts_with("!!")).count();
        let untracked = lines.iter().filter(|l| l.starts_with("??")).count();
        let (folders, stamp) = state_of(Path::new(folder), &lines);
        Ok(json!({ "changed": lines.len() - ignored - untracked, "untracked": untracked, "ignored": ignored, "folders": folders, "stamp": stamp }))
    }

    /// Before anything is done to a floor, the workspace's record, the app's descriptor and git must agree. Answers what
    /// is known of it, with what it holds that is not committed.
    pub fn inspect(&self, floor: &Value) -> IR<Value> {
        let d = self.read_descriptor(st(&floor["workspaceId"]), st(&floor["floorId"])).ok_or_else(|| fail("no-record", "the app has no record that it made this checkout"))?;
        let iso = &floor["isolation"];
        if !truthy(&iso["clonePath"]) || !same(&crate::ipc::js_text(&d["worktreePath"]), st(&iso["clonePath"])) || d["branch"] != iso["branchName"] {
            return Err(fail("record-mismatch", ""));
        }
        self.owned_checkout(&d)?;
        let repo = st(&d["repoRoot"]);
        if !self.git(&["rev-parse", "--git-common-dir"], repo).ok {
            return Err(fail("not-a-repository", repo));
        }
        let checkout = self.checkouts(repo).into_iter().find(|c| same(st(&c["path"]), st(&d["worktreePath"]))).ok_or_else(|| fail("checkout-missing", st(&d["worktreePath"])))?;
        if checkout["branch"].is_null() {
            return Err(fail("detached-head", ""));
        }
        if checkout["branch"] != d["branch"] {
            return Err(fail("checkout-on-another-branch", st(&checkout["branch"])));
        }
        let mut seen = self.holds(st(&d["worktreePath"]))?;
        seen["descriptor"] = d;
        seen["checkout"] = checkout;
        Ok(seen)
    }
    fn busy(&self, folder: &str) -> bool {
        let dir = self.git(&["rev-parse", "--absolute-git-dir"], folder);
        dir.ok && ["MERGE_HEAD", "rebase-merge", "rebase-apply", "CHERRY_PICK_HEAD"].iter().any(|n| Path::new(&dir.out).join(n).exists())
    }
    fn holders(&self, repo: &str, branch: &str) -> Vec<String> {
        self.git(&["branch", "--format=%(refname:short)", "--contains", &format!("refs/heads/{branch}")], repo).out.lines().map(|l| l.trim().to_string()).filter(|n| !n.is_empty() && n != branch).collect()
    }

    /// Whether the folder of a floor may be removed under the choices of the person (`choice`: keepFolder,
    /// discardChanges, discardIgnored, confirmed). It READS THE FOLDER NOW. A floor that holds something may go only
    /// under the value true itself, made for THIS state (`confirmed` is the `stamp` the person saw), of the right kind;
    /// and never when a whole folder is among what is held. Answers (seen, force).
    pub fn may_remove(&self, floor: &Value, choice: &Value) -> IR<(Value, bool)> {
        let seen = self.inspect(floor)?;
        let n = |k: &str| seen[k].as_u64().unwrap_or(0);
        let (changed, untracked, ignored, folders) = (n("changed"), n("untracked"), n("ignored"), n("folders"));
        if choice["keepFolder"] == true || changed + untracked + ignored == 0 {
            return Ok((seen, false));
        }
        let for_this_state = choice["confirmed"].is_string() && !seen["stamp"].is_null() && choice["confirmed"] == seen["stamp"];
        let everything = choice["discardChanges"] == true && for_this_state;
        let ignored_only = choice["discardIgnored"] == true && for_this_state && changed == 0 && untracked == 0;
        let refused = |code: &str| {
            let message = format!("Orkestri floor isolation: {code} ({changed} changed, {untracked} untracked, {ignored} ignored, {folders} whole folders)");
            Refusal(StoreError::new("Error", code, Some(message)), Some(json!({ "changed": changed, "untracked": untracked, "ignored": ignored, "folders": folders })))
        };
        if !everything && !ignored_only {
            return Err(refused("floor-has-changes"));
        }
        if folders > 0 {
            return Err(refused("floor-has-folders"));
        }
        Ok((seen, everything && changed + untracked > 0))
    }

    /// Excluir Andar of an isolated floor. Answers { folder: 'removed' | 'kept', branch: 'removed' | 'kept' | 'kept-not-merged' | 'kept-not-ours' }.
    pub fn remove(&self, floor: &Value, choice: &Value) -> IR<Value> {
        let (seen, force) = self.may_remove(floor, choice)?;
        let d = &seen["descriptor"];
        let (repo, wt, branch) = (st(&d["repoRoot"]), st(&d["worktreePath"]), st(&d["branch"]));
        let mut result = json!({ "folder": "kept", "branch": "kept" });
        if choice["keepFolder"] != true {
            // Forced only under the choice to lose everything.
            let args: Vec<&str> = ["worktree", "remove"].into_iter().chain(force.then_some("--force")).chain([wt]).collect();
            let removed = self.git(&args, repo);
            if !removed.ok {
                return Err(fail("checkout-not-removed", removed.err.lines().next().unwrap_or("")));
            }
            result["folder"] = "removed".into();
            let remove_branch = choice["removeBranch"].as_str().unwrap_or("no");
            if remove_branch != "no" {
                result["branch"] = if d[OURS] != true {
                    "kept-not-ours".into()
                } else if remove_branch != "evenUnmerged" && self.holders(repo, branch).is_empty() {
                    "kept-not-merged".into()
                } else if self.git(&["branch", "-D", branch], repo).ok {
                    "removed".into()
                } else {
                    "kept".into()
                };
            }
        }
        self.drop_descriptor(st(&d["workspaceId"]), st(&d["floorId"]))?;
        Ok(result)
    }

    /// Pousar Andar: the commits of the floor's branch are merged into `target`, always as a merge commit. A floor with
    /// changes is refused; a conflict is aborted and the repository is as it was.
    /// Answers { status: 'landed', commit } | { status: 'nothingToLand' } | { status: 'conflicts', files }.
    pub fn land(&self, floor: &Value, target: &Value) -> IR<Value> {
        let seen = self.inspect(floor)?;
        let d = &seen["descriptor"];
        let (repo, branch) = (st(&d["repoRoot"]), st(&d["branch"]));
        let target = match target.as_str() {
            Some(t) if self.branch_exists(repo, t) => t,
            _ => return Err(fail("target-missing", if target.is_null() { "undefined".into() } else { crate::ipc::js_text(target) })),
        };
        if target == branch {
            return Ok(json!({ "status": "nothingToLand" }));
        }
        if seen["changed"] != 0 || seen["untracked"] != 0 {
            return Err(fail("floor-has-changes", format!("{} changed, {} untracked, {} ignored", seen["changed"], seen["untracked"], seen["ignored"])));
        }
        if self.busy(st(&d["worktreePath"])) {
            return Err(fail("floor-busy", ""));
        }
        if self.busy(repo) {
            return Err(fail("ground-busy", ""));
        }
        if self.git(&["merge-base", "--is-ancestor", &format!("refs/heads/{branch}"), &format!("refs/heads/{target}")], repo).ok {
            return Ok(json!({ "status": "nothingToLand" }));
        }
        let all = self.checkouts(repo);
        let ground = all.iter().find(|c| same(st(&c["path"]), repo));
        if let Some(elsewhere) = all.iter().find(|c| c["branch"] == target && !same(st(&c["path"]), repo)) {
            return Err(fail("target-checked-out-elsewhere", st(&elsewhere["path"])));
        }
        let message = format!("Merge {branch} into {target}");
        if ground.is_some_and(|g| g["branch"] == target) {
            // The target is what the project folder is on: a real merge there.
            let before = self.tip_of(repo, target);
            let merged = self.git(&["merge", "--no-ff", "--no-edit", "-m", &message, branch], repo);
            if merged.ok {
                return Ok(json!({ "status": "landed", "commit": self.tip_of(repo, target) }));
            }
            let files: Vec<String> = self.git(&["diff", "--name-only", "--diff-filter=U"], repo).out.lines().filter(|l| !l.is_empty()).map(str::to_string).collect();
            if self.busy(repo) {
                self.git(&["merge", "--abort"], repo);
            }
            if self.tip_of(repo, target) != before {
                return Err(fail("merge-left-the-target-changed", ""));
            }
            if !files.is_empty() {
                return Ok(json!({ "status": "conflicts", "files": files }));
            }
            let text = format!("{}\n{}", merged.err, merged.out).to_lowercase();
            return Err(fail(if text.contains("would be overwritten") || text.contains("local changes") { "ground-dirty" } else { "merge-failed" }, merged.err.lines().next().unwrap_or("")));
        }
        // The target is not checked out anywhere: merged without a checkout, so no folder changes under anybody.
        let tree = self.git(&["merge-tree", "--write-tree", "--name-only", &format!("refs/heads/{target}"), &format!("refs/heads/{branch}")], repo);
        let lines: Vec<&str> = tree.out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !tree.ok {
            let mut files: Vec<String> = Vec::new();
            for l in lines.iter().skip(1).filter(|l| !l.starts_with("Auto-merging") && !l.starts_with("CONFLICT")) {
                if !files.iter().any(|x| x == l) {
                    files.push(l.to_string());
                }
            }
            if !files.is_empty() {
                return Ok(json!({ "status": "conflicts", "files": files }));
            }
            return Err(fail("merge-failed", tree.err.lines().next().unwrap_or("")));
        }
        let old = self.tip_of(repo, target).unwrap_or_default();
        let tip = self.tip_of(repo, branch).unwrap_or_default();
        let made = self.git(&["commit-tree", lines[0], "-p", &old, "-p", &tip, "-m", &message], repo);
        if !made.ok {
            return Err(fail("merge-failed", made.err.lines().next().unwrap_or("")));
        }
        if !self.git(&["update-ref", "-m", &message, &format!("refs/heads/{target}"), &made.out, &old], repo).ok {
            return Err(fail("target-moved", ""));
        }
        Ok(json!({ "status": "landed", "commit": made.out }))
    }

    /// What the boxes of a floor show: what is not committed in it, the branch the project is on, the branches it could
    /// land into, and, for a `target`, how many commits and which files landing would bring.
    pub fn describe(&self, floor: &Value, target: Option<&str>) -> IR<Value> {
        let seen = self.inspect(floor)?;
        let d = &seen["descriptor"];
        let repo = st(&d["repoRoot"]);
        let all = self.checkouts(repo);
        let elsewhere: Vec<&Value> = all.iter().filter(|c| !same(st(&c["path"]), repo)).map(|c| &c["branch"]).filter(|b| b.is_string()).collect();
        let targets: Vec<String> = self.git(&["branch", "--format=%(refname:short)"], repo).out.lines().map(|l| l.trim().to_string())
            .filter(|n| !n.is_empty() && d["branch"] != n.as_str() && !elsewhere.contains(&&json!(n))).collect();
        let mut out = json!({ "branchName": d["branch"], "clonePath": d["worktreePath"], "branchIsOurs": d[OURS] == true, "changed": seen["changed"], "untracked": seen["untracked"],
            "ignored": seen["ignored"], "folders": seen["folders"], "stamp": seen["stamp"], "groundBranch": all.iter().find(|c| same(st(&c["path"]), repo)).map_or(Value::Null, |c| c["branch"].clone()), "targets": targets });
        let Some(target) = target.filter(|t| targets.iter().any(|x| x == t)) else { return Ok(out) };
        let branch = st(&d["branch"]);
        let count = self.git(&["rev-list", "--count", &format!("refs/heads/{target}..refs/heads/{branch}")], repo);
        let stat = self.git(&["diff", "--numstat", &format!("refs/heads/{target}...refs/heads/{branch}")], repo);
        let files: Vec<Value> = stat.out.lines().filter(|l| !l.is_empty()).map(|l| {
            let mut parts = l.split('\t');
            let (a, r) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            json!({ "name": parts.collect::<Vec<_>>().join("\t"), "additions": a.parse::<i64>().unwrap_or(0), "deletions": r.parse::<i64>().unwrap_or(0) })
        }).collect();
        out["target"] = target.into();
        out["commits"] = count.out.parse::<i64>().unwrap_or(0).into();
        out["files"] = files.into();
        Ok(out)
    }

    /// The folder a terminal of the floor starts in: its checkout, at the sub-folder the workspace has in the repository.
    pub fn directory_of(isolation: &Value) -> Option<PathBuf> {
        let clone = isolation["clonePath"].as_str().filter(|c| !c.is_empty())?;
        let sub = st(&isolation["workingSubdirectory"]);
        Some(sub.split('/').filter(|s| !s.is_empty()).fold(PathBuf::from(clone), |p, part| p.join(part)))
    }
}

// The state the counts were read from: which entries, and the CONTENT of each file among them. None (no stamp) when it
// cannot be vouched for. `folders` counts whole folders among the entries; what is inside them is not read.
// ponytail: every listed file is read whole on each reading; bound the size and refuse above it if it bites.
fn state_of(folder: &Path, lines: &[String]) -> (usize, Value) {
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let (mut hash, mut folders, mut vouched) = (Sha256::new(), 0, true);
    for line in &sorted {
        let entry = if line.len() >= 3 && line.as_bytes()[2] == b' ' { &line[3..] } else if line.len() >= 2 && line.as_bytes()[1] == b' ' { &line[2..] } else { line.as_str() };
        let marks = &line[..line.len() - entry.len()];
        let named = entry.rsplit(" -> ").next().unwrap_or(entry).trim_end_matches('/');
        let full = folder.join(named);
        let version: Value = match std::fs::symlink_metadata(&full) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if !marks.contains('D') {
                    vouched = false;
                }
                "absent".into()
            }
            Err(_) => { vouched = false; Value::Null }
            Ok(m) if m.is_dir() => { folders += 1; "folder".into() }
            Ok(m) if m.file_type().is_symlink() => match std::fs::read_link(&full) {
                Ok(t) => format!("link:{}", t.display()).into(),
                Err(_) => { vouched = false; Value::Null }
            },
            Ok(m) if m.is_file() => match sha_file(&full) {
                Ok(h) => h.into(),
                Err(_) => { vouched = false; Value::Null }
            },
            Ok(_) => { vouched = false; Value::Null }
        };
        hash.update(json!([line, version]).to_string());
    }
    (folders, if vouched { hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>().into() } else { Value::Null })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testutil::*;

    /// git as the tests run it: never above the temp folder.
    pub fn test_git(args: &[&str], cwd: &Path) -> Git {
        let mut env: Vec<(String, String)> = git_environment(std::env::vars()).into_iter().filter(|(k, _)| !k.eq_ignore_ascii_case("GIT_CEILING_DIRECTORIES")).collect();
        env.push(("GIT_CEILING_DIRECTORIES".into(), std::env::temp_dir().to_string_lossy().trim_end_matches('\\').into()));
        let o = std::process::Command::new("git").args(args).current_dir(cwd).env_clear().envs(env).stdin(std::process::Stdio::null()).output().unwrap();
        Git { ok: o.status.success(), out: String::from_utf8_lossy(&o.stdout).trim().into(), err: String::from_utf8_lossy(&o.stderr).trim().into() }
    }
    pub fn git_in(cwd: &Path, args: &[&str]) -> String {
        let mut all = vec!["-c", "user.name=Teste", "-c", "user.email=teste@example.invalid", "-c", "commit.gpgsign=false"];
        all.extend_from_slice(args);
        let done = test_git(&all, cwd);
        assert!(done.ok, "{}: {}", args.join(" "), done.err);
        done.out
    }
    pub fn init(repo: &Path) {
        std::fs::create_dir_all(repo).unwrap();
        git_in(repo, &["init", "-q", "-b", "main"]);
        git_in(repo, &["config", "core.autocrlf", "false"]);
    }
    pub fn commit(folder: &Path, name: &str, text: &str, message: &str) -> String {
        write(folder.join(name), text);
        git_in(folder, &["add", "."]);
        git_in(folder, &["commit", "-q", "-m", message]);
        git_in(folder, &["rev-parse", "HEAD"])
    }
    pub fn branches(repo: &Path) -> Vec<String> {
        let mut v: Vec<String> = git_in(repo, &["branch", "--list"]).lines().map(|l| l.trim_start_matches(['*', '+', ' ']).trim().to_string()).filter(|l| !l.is_empty()).collect();
        v.sort();
        v
    }
    fn iso(data: &Path) -> Isolation {
        Isolation { data_root: data.to_path_buf(), git: Box::new(test_git) }
    }
    struct W {
        tmp: Tmp,
        repo: PathBuf,
        iso: Isolation,
        n: std::cell::Cell<usize>,
    }
    impl W {
        fn provision(&self, floor: &str, folder: &Path, name: &str, branch: Option<&str>, existing: bool) -> IR<(Value, Value)> {
            self.n.set(self.n.get() + 1);
            self.iso.provision("W", floor, &json!(p(folder)), name, branch, existing, &format!("I{}", self.n.get()), "NOW")
        }
        fn worktrees(&self) -> Vec<(String, Value)> {
            self.iso.checkouts(&p(&self.repo)).iter().map(|c| (st(&c["path"]).to_string(), c["branch"].clone())).collect()
        }
        fn floor(&self, id: &str, name: &str, branch: Option<&str>, existing: bool) -> Value {
            let (d, isolation) = self.provision(id, &self.repo, name, branch, existing).unwrap();
            self.iso.settle(&d).unwrap();
            json!({ "workspaceId": "W", "floorId": id, "isolation": isolation })
        }
    }
    fn world(name: &str, first: bool) -> W {
        let tmp = Tmp::new("ork-floor-git-");
        let repo = tmp.join(name);
        init(&repo);
        std::fs::create_dir_all(tmp.join("data")).unwrap();
        if first {
            commit(&repo, "app/web/index.html", "<p>térreo</p>\n", "primeiro");
        }
        W { iso: iso(&tmp.join("data")), tmp, repo, n: Default::default() }
    }
    fn code<T: std::fmt::Debug>(r: IR<T>) -> String {
        r.unwrap_err().0.code
    }
    fn clone_path(f: &Value) -> PathBuf {
        PathBuf::from(st(&f["isolation"]["clonePath"]))
    }

    #[test]
    fn the_names_of_a_floor_the_branch_from_the_name_of_the_floor_the_folder_from_the_repository_and_the_branch() {
        assert_eq!(["Correção do Login!", "  ", "a--b__c", "Çá 1"].map(slug_for_branch), ["floor/corre-o-do-login", "floor", "floor/a-b-c", "floor/1"]);
        assert_eq!(["Meu Projeto", "floor-corre-o", "Ação_1!"].map(slug_for_folder), ["meu-projeto", "floor-corre-o", "ação1"]);
    }

    #[test]
    fn an_isolated_floor_gets_a_worktree_of_its_own_on_a_new_branch_beside_the_repository_and_a_descriptor_that_says_the_app_made_it() {
        let w = world("Meu Projeto", true);
        let head = git_in(&w.repo, &["rev-parse", "HEAD"]);
        let (d, isolation) = w.provision("F", &w.repo.join("app/web"), "Correção do Login", None, false).unwrap();
        let folder = w.tmp.join(".orkestri/floors/meu-projeto--floor-corre-o-do-login");
        assert_eq!(isolation, json!({ "id": "I1", "branchName": "floor/corre-o-do-login", "clonePath": p(&folder), "workingSubdirectory": "app/web", "cloneKind": "worktree", "seeding": "checkout" }));
        assert_eq!(d, json!({ "version": 1, "workspaceId": "W", "floorId": "F", "commonDir": p(&w.repo.join(".git")), "repoRoot": p(&w.repo), "worktreePath": p(&folder), "branch": "floor/corre-o-do-login", "branchCreatedByOrkestri": true,
            "createdAt": "NOW", "state": "pending", "baseOid": head }));
        assert_eq!(w.worktrees(), [(p(&w.repo), json!("main")), (p(&folder), json!("floor/corre-o-do-login"))]);
        assert_eq!(read(folder.join("app/web/index.html")), "<p>térreo</p>\n");
        assert_eq!(Isolation::directory_of(&isolation), Some(folder.join("app").join("web")));
        assert_eq!(git_in(&w.repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
        w.iso.settle(&d).unwrap();
        assert_eq!(w.iso.read_descriptor("W", "F").unwrap()["state"], "ready");
    }

    #[test]
    fn a_folder_or_a_branch_that_is_there_already_is_never_reused_emptied_or_moved() {
        let w = world("Meu Projeto", true);
        let taken = w.tmp.join(".orkestri/floors/meu-projeto--outra");
        write(taken.join("de-alguem.txt"), "não é do app");
        let (_, isolation) = w.provision("F", &w.repo, "x", Some("outra"), false).unwrap();
        assert_eq!(isolation["clonePath"], json!(format!("{}-2", p(&taken))));
        assert_eq!(read(taken.join("de-alguem.txt")), "não é do app");
        git_in(&w.repo, &["branch", "pronta"]);
        let tip = git_in(&w.repo, &["rev-parse", "pronta"]);
        assert_eq!(code(w.provision("X", &w.repo, "Pronta", Some("pronta"), false)), "branch-exists");
        assert_eq!([json!(git_in(&w.repo, &["rev-parse", "pronta"])), json!(w.iso.read_descriptor("W", "X")), json!(w.tmp.join(".orkestri/floors/meu-projeto--pronta").exists())], [json!(tip), Value::Null, json!(false)]);
    }

    #[test]
    fn an_existing_branch_is_checked_out_as_it_is_a_branch_that_is_in_use_missing_or_badly_named_is_refused_and_nothing_is_made() {
        let w = world("Meu Projeto", true);
        git_in(&w.repo, &["branch", "pronta"]);
        let (d, isolation) = w.provision("F", &w.repo, "Andar", Some("pronta"), true).unwrap();
        assert_eq!([isolation["branchName"].clone(), d[OURS].clone()], [json!("pronta"), json!(false)]);
        assert_eq!(w.worktrees().last().unwrap().1, "pronta");
        let before = (w.worktrees(), branches(&w.repo));
        for (branch, existing, c) in [("pronta", true, "branch-in-use"), ("main", true, "branch-in-use"), ("nunca", true, "branch-missing"), ("pronta", false, "branch-exists"), ("a..b", false, "invalid-branch"), ("-x", false, "invalid-branch")] {
            assert_eq!(code(w.provision("X", &w.repo, "Andar", Some(branch), existing)), c, "{branch}");
            assert!(w.iso.read_descriptor("W", "X").is_none());
        }
        assert_eq!((w.worktrees(), branches(&w.repo)), before);
    }

    #[test]
    fn a_folder_that_is_no_repository_a_repository_with_no_commit_and_a_missing_folder_are_refused() {
        let w = world("Meu Projeto", false);
        assert_eq!(code(w.provision("F", &w.repo, "Andar", None, false)), "no-commit");
        assert_eq!(code(w.provision("F", &w.tmp.join("data"), "Andar", None, false)), "not-a-repository");
        assert_eq!(code(w.provision("F", &w.tmp.join("nada"), "Andar", None, false)), "no-working-directory");
        assert!(!w.tmp.join(".orkestri").exists());
    }

    #[test]
    fn taking_a_floor_back_removes_only_what_was_made_for_it_and_is_still_as_it_was_made() {
        let w = world("Meu Projeto", true);
        let (fresh, fi) = w.provision("F", &w.repo, "Novo", None, false).unwrap();
        git_in(&w.repo, &["branch", "antiga"]);
        let (old, _) = w.provision("G", &w.repo, "Velho", Some("antiga"), true).unwrap();
        assert!(w.iso.undo(&fresh).is_empty());
        assert!(w.iso.undo(&old).is_empty());
        assert_eq!(w.worktrees(), [(p(&w.repo), json!("main"))]);
        assert_eq!(branches(&w.repo), ["antiga", "main"], "the branch that was there before the floor stays");
        assert!(!Path::new(st(&fi["clonePath"])).exists());
        assert!(w.iso.read_descriptor("W", "F").is_none() && w.iso.read_descriptor("W", "G").is_none());
    }

    // A floor made by an older build or the Electron app stays where it is, under `.<old name>/floors`, with the old key
    // in its record: it is still the app's own, its record reads under the new key, and it is taken back like any other.
    #[test]
    fn a_floor_of_an_older_build_is_still_owned_where_it_is() {
        let w = world("Meu Projeto", true);
        let (d, isolation) = w.provision("F", &w.repo, "Antigo", None, false).unwrap();
        let old = ork_store::old_name();
        let there = w.tmp.join(format!(".{old}")).join("floors").join(Path::new(st(&isolation["clonePath"])).file_name().unwrap());
        std::fs::create_dir_all(there.parent().unwrap()).unwrap();
        git_in(&w.repo, &["worktree", "move", st(&isolation["clonePath"]), &p(&there)]);
        let mut record = d.clone();
        record.as_object_mut().unwrap().shift_remove(OURS);
        record["worktreePath"] = p(&there).into();
        record[format!("branchCreatedBy{}{}", old[..1].to_uppercase(), &old[1..])] = true.into();
        write(w.tmp.join("data/floors/W/F/floor.json"), record.to_string());
        let read = w.iso.read_descriptor("W", "F").unwrap();
        assert!(read[OURS] == true && read.as_object().unwrap().keys().all(|k| !k.to_lowercase().contains(&old)));
        assert!(w.iso.undo(&read).is_empty());
        assert!(!there.exists() && !branches(&w.repo).contains(&"floor/antigo".to_string()) && w.iso.read_descriptor("W", "F").is_none());
    }

    #[test]
    fn what_a_person_put_in_a_floor_is_never_thrown_away_by_taking_it_back() {
        let w = world("Meu Projeto", true);
        let (dirty, di) = w.provision("D", &w.repo, "Sujo", None, false).unwrap();
        let dc = PathBuf::from(st(&di["clonePath"]));
        write(dc.join("app/web/index.html"), "<p>mudança sem commit</p>\n");
        write(dc.join("rascunho.txt"), "não rastreado");
        assert_eq!(w.iso.undo(&dirty), ["checkout-has-changes"]);
        assert_eq!([read(dc.join("app/web/index.html")), read(dc.join("rascunho.txt"))], ["<p>mudança sem commit</p>\n", "não rastreado"]);
        assert!(branches(&w.repo).contains(&"floor/sujo".to_string()));
        let rd = w.iso.read_descriptor("W", "D").unwrap();
        assert_eq!([&rd["state"], &rd["left"]], [&json!("orphaned"), &json!(["checkout-has-changes"])]);
        let (worked, wi) = w.provision("C", &w.repo, "Com commit", None, false).unwrap();
        let wc = PathBuf::from(st(&wi["clonePath"]));
        commit(&wc, "novo.txt", "trabalho", "trabalho do andar");
        let tip = git_in(&w.repo, &["rev-parse", "floor/com-commit"]);
        assert_eq!(w.iso.undo(&worked), ["branch-has-new-commits"]);
        assert_eq!([json!(wc.exists()), json!(git_in(&w.repo, &["rev-parse", "floor/com-commit"])), w.iso.read_descriptor("W", "C").unwrap()["state"].clone()], [json!(false), json!(tip), json!("orphaned")]);
        let (moved, mi) = w.provision("M", &w.repo, "Mudou", None, false).unwrap();
        git_in(Path::new(st(&mi["clonePath"])), &["checkout", "-q", "-b", "outra-coisa"]);
        assert_eq!(w.iso.undo(&moved), ["checkout-on-another-branch"]);
        assert!(Path::new(st(&mi["clonePath"])).exists());
        let (ghost, gi) = w.provision("Z", &w.repo, "Fantasma", None, false).unwrap();
        git_in(&w.repo, &["worktree", "remove", st(&gi["clonePath"])]);
        write(Path::new(st(&gi["clonePath"])).join("meu.txt"), "de alguém");
        assert_eq!(w.iso.undo(&ghost), ["folder-is-not-a-checkout"]);
        assert_eq!(read(Path::new(st(&gi["clonePath"])).join("meu.txt")), "de alguém");
    }

    #[test]
    fn a_folder_that_only_sits_inside_a_repository_with_nothing_of_it_tracked_there_is_not_isolated() {
        let w = world("Meu Projeto", true);
        let (loose, ignored) = (w.repo.join("pasta solta"), w.repo.join("perfis/um"));
        write(loose.join("nota.txt"), "não rastreado");
        write(ignored.join("dados.json"), "{}");
        write(w.repo.join(".gitignore"), "perfis/
");
        git_in(&w.repo, &["add", ".gitignore"]);
        git_in(&w.repo, &["commit", "-q", "-m", "ignora perfis"]);
        let before = (w.worktrees(), branches(&w.repo));
        for folder in [&loose, &ignored] {
            assert_eq!(code(w.provision("F", folder, "Andar", None, false)), "folder-not-of-the-repository");
        }
        assert_eq!((w.worktrees(), branches(&w.repo)), before);
        assert!(!w.tmp.join(".orkestri").exists() && w.iso.read_descriptor("W", "F").is_none());
        let of = |x: &Path| w.iso.repository_of(&json!(p(x))).unwrap();
        assert_eq!([of(&w.repo)["repoRoot"].clone(), of(&w.repo.join("app/web"))["repoRoot"].clone(), of(&w.repo.join("app/web"))["workingSubdirectory"].clone()], [json!(p(&w.repo)), json!(p(&w.repo)), json!("app/web")]);
    }

    // ---- floor-landing.test.cjs ----

    fn landing() -> W {
        let w = world("projeto", false);
        commit(&w.repo, "a.txt", "linha do térreo\n", "primeiro");
        w
    }

    #[test]
    fn a_clean_floor_is_landed_into_the_branch_the_project_is_on_one_merge_commit_with_both_parents() {
        let w = landing();
        let f = w.floor("F", "Trabalho", None, false);
        let base = git_in(&w.repo, &["rev-parse", "main"]);
        let work = commit(&clone_path(&f), "b.txt", "feito no andar\n", "trabalho do andar");
        let landed = w.iso.land(&f, &json!("main")).unwrap();
        assert_eq!(landed["status"], "landed");
        assert_eq!(git_in(&w.repo, &["rev-list", "--parents", "-n", "1", "main"]).split(' ').collect::<Vec<_>>(), [st(&landed["commit"]), &base, &work]);
        assert_eq!(git_in(&w.repo, &["log", "-1", "--format=%s", "main"]), "Merge floor/trabalho into main");
        assert_eq!([read(w.repo.join("b.txt")), read(w.repo.join("a.txt")), git_in(&w.repo, &["rev-parse", "--abbrev-ref", "HEAD"]), git_in(&w.repo, &["status", "--porcelain"])], ["feito no andar\n", "linha do térreo\n", "main", ""]);
        assert_eq!(git_in(&w.repo, &["rev-parse", "floor/trabalho"]), work);
        assert_eq!(w.iso.land(&f, &json!("main")).unwrap(), json!({ "status": "nothingToLand" }));
    }

    #[test]
    fn landing_into_a_branch_that_is_checked_out_nowhere_merges_it_without_a_checkout() {
        let w = landing();
        git_in(&w.repo, &["branch", "release"]);
        let f = w.floor("F", "Trabalho", None, false);
        let release = git_in(&w.repo, &["rev-parse", "release"]);
        let work = commit(&clone_path(&f), "b.txt", "feito no andar\n", "trabalho do andar");
        let landed = w.iso.land(&f, &json!("release")).unwrap();
        assert_eq!(landed["status"], "landed");
        assert_eq!(git_in(&w.repo, &["rev-list", "--parents", "-n", "1", "release"]).split(' ').collect::<Vec<_>>(), [st(&landed["commit"]), &release, &work]);
        assert_eq!(git_in(&w.repo, &["show", "release:b.txt"]), "feito no andar");
        assert_eq!([git_in(&w.repo, &["rev-parse", "--abbrev-ref", "HEAD"]), json!(w.repo.join("b.txt").exists()).to_string(), git_in(&w.repo, &["status", "--porcelain"]), git_in(&w.repo, &["rev-parse", "main"])], ["main".to_string(), "false".into(), String::new(), release]);
    }

    #[test]
    fn a_conflict_lands_nothing() {
        for target in ["main", "release"] {
            let w = landing();
            git_in(&w.repo, &["branch", "release"]);
            let f = w.floor("F", "Conflito", None, false);
            commit(&clone_path(&f), "a.txt", "linha do andar\n", "andar muda a mesma linha");
            if target == "main" {
                commit(&w.repo, "a.txt", "linha do térreo, mudada\n", "térreo muda a mesma linha");
            } else {
                git_in(&w.repo, &["checkout", "-q", "release"]);
                commit(&w.repo, "a.txt", "linha da release\n", "release muda a mesma linha");
                git_in(&w.repo, &["checkout", "-q", "main"]);
            }
            let state = || (git_in(&w.repo, &["rev-parse", target]), git_in(&w.repo, &["rev-parse", "floor/conflito"]), read(w.repo.join("a.txt")), git_in(&w.repo, &["status", "--porcelain"]));
            let before = state();
            assert_eq!(w.iso.land(&f, &json!(target)).unwrap(), json!({ "status": "conflicts", "files": ["a.txt"] }), "{target}");
            assert_eq!(state(), before, "{target}");
            assert!(!w.repo.join(".git/MERGE_HEAD").exists());
        }
    }

    #[test]
    fn nothing_uncommitted_is_lost_by_landing() {
        let w = landing();
        let f = w.floor("F", "Sujo", None, false);
        let fc = clone_path(&f);
        commit(&fc, "b.txt", "feito no andar\n", "trabalho do andar");
        let main = git_in(&w.repo, &["rev-parse", "main"]);
        write(fc.join("b.txt"), "mudança sem commit\n");
        assert_eq!(code(w.iso.land(&f, &json!("main"))), "floor-has-changes");
        git_in(&fc, &["checkout", "-q", "--", "b.txt"]);
        write(fc.join("rascunho.txt"), "não rastreado");
        assert_eq!(code(w.iso.land(&f, &json!("main"))), "floor-has-changes");
        assert_eq!([read(fc.join("rascunho.txt")), git_in(&w.repo, &["rev-parse", "main"])], ["não rastreado".to_string(), main.clone()]);
        std::fs::remove_file(fc.join("rascunho.txt")).unwrap();
        write(w.repo.join("b.txt"), "rascunho do térreo, sem commit\n");
        let c = code(w.iso.land(&f, &json!("main")));
        assert!(c == "ground-dirty" || c == "merge-failed", "{c}");
        assert_eq!([read(w.repo.join("b.txt")), git_in(&w.repo, &["rev-parse", "main"])], ["rascunho do térreo, sem commit\n".to_string(), main]);
        assert_eq!(code(w.iso.land(&f, &json!("nunca"))), "target-missing");
        assert_eq!(code(w.iso.land(&f, &Value::Null)), "target-missing");
    }

    #[test]
    fn a_floor_is_acted_on_only_when_its_record_its_descriptor_and_git_agree() {
        let w = landing();
        let (f, g) = (w.floor("F", "Certo", None, false), w.floor("G", "Outro", None, false));
        let state = || (w.worktrees(), branches(&w.repo), clone_path(&f).exists(), clone_path(&g).exists());
        let before = state();
        let with = |k: &str, v: Value| { let mut x = f.clone(); x["isolation"][k] = v; x };
        let mut nope = f.clone();
        nope["floorId"] = "nope".into();
        for (floor, c) in [(nope, "no-record"), (with("clonePath", json!(p(&clone_path(&g)))), "record-mismatch"), (with("clonePath", json!(p(&w.repo))), "record-mismatch"), (with("branchName", json!("main")), "record-mismatch")] {
            assert_eq!(code(w.iso.remove(&floor, &json!({ "discardChanges": true, "removeBranch": "evenUnmerged" }))), c);
            assert_eq!(code(w.iso.land(&floor, &json!("main"))), c);
        }
        assert_eq!(state(), before);
        git_in(&clone_path(&g), &["checkout", "-q", "-b", "por-fora"]);
        assert_eq!(code(w.iso.remove(&g, &json!({}))), "checkout-on-another-branch");
        git_in(&w.repo, &["worktree", "remove", &p(&clone_path(&f))]);
        assert_eq!(code(w.iso.remove(&f, &json!({}))), "checkout-missing");
        assert!(clone_path(&g).exists());
        assert_eq!(branches(&w.repo), ["floor/certo", "floor/outro", "main", "por-fora"]);
    }

    #[test]
    fn excluir_andar_removes_a_clean_checkout_one_with_changes_or_untracked_files_is_refused_until_the_person_chooses_to_lose_them() {
        let w = landing();
        let (clean, dirty) = (w.floor("C", "Limpo", None, false), w.floor("D", "Sujo", None, false));
        assert_eq!(w.iso.remove(&clean, &json!({})).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
        assert!(!clone_path(&clean).exists() && branches(&w.repo).contains(&"floor/limpo".into()) && w.iso.read_descriptor("W", "C").is_none());
        write(clone_path(&dirty).join("a.txt"), "mudança sem commit\n");
        write(clone_path(&dirty).join("rascunho.txt"), "não rastreado");
        let e = w.iso.remove(&dirty, &json!({})).unwrap_err().0;
        assert!(e.code == "floor-has-changes" && e.to_string().contains("1 changed, 1 untracked"), "{e}");
        assert_eq!(w.iso.read_descriptor("W", "D").unwrap()["state"], "ready");
        assert_eq!(w.iso.remove(&dirty, &json!({ "keepFolder": true, "removeBranch": "evenUnmerged" })).unwrap(), json!({ "folder": "kept", "branch": "kept" }));
        assert!(clone_path(&dirty).join("rascunho.txt").exists() && branches(&w.repo).contains(&"floor/sujo".into()) && w.iso.read_descriptor("W", "D").is_none());
        let lost = w.floor("L", "Descartado", None, false);
        write(clone_path(&lost).join("rascunho.txt"), "não rastreado");
        let stamp = w.iso.inspect(&lost).unwrap()["stamp"].clone();
        assert_eq!(w.iso.remove(&lost, &json!({ "discardChanges": true, "confirmed": stamp })).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
        assert!(!clone_path(&lost).exists());
    }

    #[test]
    fn the_branch_of_a_floor_goes_only_when_the_app_made_it_and_another_branch_holds_its_commits() {
        let w = landing();
        let rb = |x: &str| json!({ "removeBranch": x });
        assert_eq!(w.iso.remove(&w.floor("A", "Vazio", None, false), &rb("ifMerged")).unwrap(), json!({ "folder": "removed", "branch": "removed" }));
        let loose = w.floor("B", "Solto", None, false);
        let work = commit(&clone_path(&loose), "b.txt", "x\n", "trabalho");
        assert_eq!(w.iso.remove(&loose, &rb("ifMerged")).unwrap(), json!({ "folder": "removed", "branch": "kept-not-merged" }));
        assert_eq!(git_in(&w.repo, &["rev-parse", "floor/solto"]), work);
        let landed = w.floor("C", "Pousado", None, false);
        commit(&clone_path(&landed), "c.txt", "y\n", "trabalho");
        assert_eq!(w.iso.land(&landed, &json!("main")).unwrap()["status"], "landed");
        assert_eq!(w.iso.remove(&landed, &rb("ifMerged")).unwrap(), json!({ "folder": "removed", "branch": "removed" }));
        git_in(&w.repo, &["branch", "do-dono"]);
        assert_eq!(w.iso.remove(&w.floor("D", "Emprestado", Some("do-dono"), true), &rb("evenUnmerged")).unwrap(), json!({ "folder": "removed", "branch": "kept-not-ours" }));
        let thrown = w.floor("E", "Jogado fora", None, false);
        commit(&clone_path(&thrown), "e.txt", "z\n", "trabalho");
        assert_eq!(w.iso.remove(&thrown, &rb("evenUnmerged")).unwrap(), json!({ "folder": "removed", "branch": "removed" }));
        assert_eq!(branches(&w.repo), ["do-dono", "floor/solto", "main"]);
    }

    fn with_ignored(w: &W, folder: bool) -> Value {
        commit(&w.repo, ".gitignore", "segredo.local\nnode_modules/\n", "ignora o que é local");
        let f = w.floor("I", "Com ignorados", None, false);
        write(clone_path(&f).join("segredo.local"), "TOKEN=sentinela\n");
        if folder {
            write(clone_path(&f).join("node_modules/pacote/index.js"), "// sentinela\n");
        }
        f
    }
    fn sentinels(f: &Value) -> [Option<String>; 2] {
        [std::fs::read_to_string(clone_path(f).join("segredo.local")).ok(), std::fs::read_to_string(clone_path(f).join("node_modules/pacote/index.js")).ok()]
    }
    fn kept() -> [Option<String>; 2] {
        [Some("TOKEN=sentinela\n".into()), Some("// sentinela\n".into())]
    }

    #[test]
    fn what_git_ignores_in_a_floor_counts_as_what_the_floor_holds() {
        let w = landing();
        let f = with_ignored(&w, true);
        let seen = w.iso.inspect(&f).unwrap();
        assert_eq!([&seen["changed"], &seen["untracked"], &seen["ignored"]], [&json!(0), &json!(0), &json!(2)]);
        assert_eq!(w.iso.describe(&f, None).unwrap()["ignored"], 2);
        for options in [json!({}), json!({ "discardChanges": false }), json!({ "discardChanges": "true" }), json!({ "discardChanges": 1 }), json!({ "removeBranch": "evenUnmerged" })] {
            let e = w.iso.remove(&f, &options).unwrap_err().0;
            assert!(e.code == "floor-has-changes" && e.to_string().contains("2 ignored"), "{options}");
            assert_eq!(sentinels(&f), kept());
            assert_eq!(w.iso.read_descriptor("W", "I").unwrap()["state"], "ready");
        }
        assert_eq!(w.iso.remove(&f, &json!({ "keepFolder": true })).unwrap(), json!({ "folder": "kept", "branch": "kept" }));
        assert_eq!(sentinels(&f), kept());
    }

    #[test]
    fn the_choice_to_lose_what_a_floor_holds_made_in_so_many_words_removes_that_floor_and_only_that_floor() {
        let w = landing();
        let f = with_ignored(&w, false);
        let other = w.floor("O", "Outro", None, false);
        write(clone_path(&other).join("segredo.local"), "TOKEN=do outro andar\n");
        let stamp = w.iso.inspect(&f).unwrap()["stamp"].clone();
        assert_eq!(w.iso.remove(&f, &json!({ "discardChanges": true, "confirmed": stamp })).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
        assert!(!clone_path(&f).exists());
        assert_eq!(read(clone_path(&other).join("segredo.local")), "TOKEN=do outro andar\n");
        assert_eq!(w.iso.read_descriptor("W", "O").unwrap()["state"], "ready");
    }

    #[test]
    fn taking_a_floor_back_does_not_delete_what_git_ignores_in_it() {
        let w = landing();
        commit(&w.repo, ".gitignore", "segredo.local\n", "ignora");
        let (d, i) = w.provision("R", &w.repo, "Desfeito", None, false).unwrap();
        write(Path::new(st(&i["clonePath"])).join("segredo.local"), "TOKEN=posto depois\n");
        assert_eq!(w.iso.undo(&d), ["checkout-has-changes"]);
        assert_eq!(read(Path::new(st(&i["clonePath"])).join("segredo.local")), "TOKEN=posto depois\n");
        assert_eq!(w.iso.read_descriptor("W", "R").unwrap()["state"], "orphaned");
        assert!(branches(&w.repo).contains(&"floor/desfeito".into()));
    }

    #[test]
    fn the_choice_to_lose_what_a_floor_holds_is_good_only_for_the_state_that_was_read() {
        let w = landing();
        let f = w.floor("S", "Estado", None, false);
        let fc = clone_path(&f);
        write(fc.join("rascunho.txt"), "um");
        let read0 = w.iso.inspect(&f).unwrap();
        assert!(read0["stamp"].is_string() && read0["stamp"] == w.iso.inspect(&f).unwrap()["stamp"]);
        let refused_ = |options: Value| {
            assert_eq!(code(w.iso.remove(&f, &options)), "floor-has-changes", "{options}");
            assert!(fc.exists() && w.iso.read_descriptor("W", "S").unwrap()["state"] == "ready");
        };
        refused_(json!({ "discardChanges": true }));
        refused_(json!({ "discardChanges": true, "confirmed": "not a state" }));
        std::fs::remove_file(fc.join("rascunho.txt")).unwrap();
        write(fc.join("outro.txt"), "um");
        refused_(json!({ "discardChanges": true, "confirmed": read0["stamp"] }));
        let second = w.iso.inspect(&f).unwrap()["stamp"].clone();
        write(fc.join("outro.txt"), "um e mais um pouco");
        refused_(json!({ "discardChanges": true, "confirmed": second }));
        write(fc.join("a.txt"), "mudado\n");
        let third = w.iso.inspect(&f).unwrap()["stamp"].clone();
        write(fc.join("a.txt"), "mudado de novo, e maior\n");
        refused_(json!({ "discardChanges": true, "confirmed": third }));
        let now = w.iso.inspect(&f).unwrap()["stamp"].clone();
        assert_eq!(w.iso.remove(&f, &json!({ "discardChanges": true, "confirmed": now })).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
        assert!(!fc.exists());
    }

    #[test]
    fn the_choice_to_lose_only_what_git_ignores_never_removes_a_changed_or_an_untracked_file() {
        let w = landing();
        let f = with_ignored(&w, false);
        let fc = clone_path(&f);
        let read0 = w.iso.inspect(&f).unwrap()["stamp"].clone();
        let now = || w.iso.inspect(&f).unwrap()["stamp"].clone();
        let refused_ = |options: Value| {
            assert_eq!(code(w.iso.remove(&f, &options)), "floor-has-changes", "{options}");
            assert!(fc.join("segredo.local").exists() && w.iso.read_descriptor("W", "I").unwrap()["state"] == "ready");
        };
        write(fc.join("novo.txt"), "apareceu depois");
        refused_(json!({ "discardIgnored": true, "confirmed": read0 }));
        refused_(json!({ "discardIgnored": true, "confirmed": now() }));
        std::fs::remove_file(fc.join("novo.txt")).unwrap();
        write(fc.join("a.txt"), "mudado\n");
        refused_(json!({ "discardIgnored": true, "confirmed": now() }));
        git_in(&fc, &["checkout", "--", "a.txt"]);
        write(fc.join("segredo.local"), "TOKEN=outro, posto depois\n");
        refused_(json!({ "discardIgnored": true, "confirmed": read0 }));
        assert_eq!(w.iso.remove(&f, &json!({ "discardIgnored": true, "confirmed": now() })).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
        assert!(!fc.exists());
    }

    #[test]
    fn a_file_written_again_with_the_same_size_is_another_state() {
        let w = landing();
        let f = with_ignored(&w, false);
        for (name, first, second) in [("rascunho.txt", "aaaa", "bbbb"), ("segredo.local", "TOKEN=um!\n", "TOKEN=dois"), ("a.txt", "mudado um\n", "mudado 2!\n")] {
            write(clone_path(&f).join(name), first);
            let stamp = w.iso.inspect(&f).unwrap()["stamp"].clone();
            write(clone_path(&f).join(name), second);
            assert_eq!(code(w.iso.remove(&f, &json!({ "discardChanges": true, "confirmed": stamp }))), "floor-has-changes", "{name}");
            assert_eq!(read(clone_path(&f).join(name)), second);
            assert_ne!(w.iso.inspect(&f).unwrap()["stamp"], stamp);
        }
        let now = w.iso.inspect(&f).unwrap()["stamp"].clone();
        assert_eq!(w.iso.remove(&f, &json!({ "discardChanges": true, "confirmed": now })).unwrap(), json!({ "folder": "removed", "branch": "kept" }));
    }

    #[test]
    fn a_floor_that_holds_a_whole_folder_git_ignores_is_never_removed_with_it_whatever_is_chosen() {
        let w = landing();
        let f = with_ignored(&w, true);
        let deep = clone_path(&f).join("node_modules/pacote/dentro/mais");
        write(deep.join("fundo.txt"), "bem lá dentro\n");
        let seen = w.iso.inspect(&f).unwrap();
        let described = w.iso.describe(&f, None).unwrap();
        assert_eq!([&seen["changed"], &seen["untracked"], &seen["ignored"], &seen["folders"], &described["folders"]], [&json!(0), &json!(0), &json!(2), &json!(1), &json!(1)]);
        assert_eq!(described["stamp"], seen["stamp"]);
        for options in [json!({ "discardChanges": true, "confirmed": seen["stamp"] }), json!({ "discardIgnored": true, "confirmed": seen["stamp"] }), json!({ "discardChanges": true, "discardIgnored": true, "confirmed": seen["stamp"], "removeBranch": "evenUnmerged" })] {
            let r = w.iso.remove(&f, &options).unwrap_err();
            assert_eq!((r.0.code.as_str(), r.1.unwrap()["folders"].clone()), ("floor-has-folders", json!(1)), "{options}");
            assert_eq!(sentinels(&f), kept());
            assert_eq!(read(deep.join("fundo.txt")), "bem lá dentro\n");
        }
        assert_eq!(w.iso.remove(&f, &json!({ "keepFolder": true, "removeBranch": "evenUnmerged" })).unwrap(), json!({ "folder": "kept", "branch": "kept" }));
        assert_eq!(sentinels(&f), kept());
    }

    #[test]
    fn a_state_that_cannot_be_vouched_for_names_nothing() {
        // A listed file that cannot be opened: here an untracked file held open with no sharing by this process.
        use std::os::windows::fs::OpenOptionsExt;
        let w = landing();
        let f = w.floor("U", "Ilegível", None, false);
        write(clone_path(&f).join("rascunho.txt"), "não rastreado");
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(clone_path(&f).join("rascunho.txt")).unwrap();
        let seen = w.iso.inspect(&f).unwrap();
        assert_eq!([&seen["untracked"], &seen["stamp"]], [&json!(1), &Value::Null]);
        for confirmed in [Value::Null, json!("null"), json!("")] {
            assert_eq!(code(w.iso.remove(&f, &json!({ "discardChanges": true, "confirmed": confirmed }))), "floor-has-changes");
        }
        drop(held);
        assert_eq!(read(clone_path(&f).join("rascunho.txt")), "não rastreado");
        assert_eq!(w.iso.remove(&f, &json!({ "keepFolder": true })).unwrap(), json!({ "folder": "kept", "branch": "kept" }));
    }

    // ---- floor-boundaries.test.cjs ----

    #[test]
    fn git_selectors_inherited_from_the_environment_are_not_passed_on() {
        // The JS test sets GIT_DIR and friends in the process; tests here run in parallel, so the filter is checked on a given environment.
        let given = [("GIT_DIR", "C:\\other\\.git"), ("GIT_WORK_TREE", "C:\\other"), ("git_index_file", "x"), ("GIT_CEILING_DIRECTORIES", "C:\\ceiling"), ("PATH", "C:\\bin"), ("GIT_TERMINAL_PROMPT", "1")];
        let env = git_environment(given.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        assert_eq!(env, [("GIT_CEILING_DIRECTORIES".to_string(), "C:\\ceiling".to_string()), ("PATH".into(), "C:\\bin".into()), ("GIT_TERMINAL_PROMPT".into(), "0".into())]);
    }

    #[test]
    fn a_junction_where_the_checkouts_of_a_repository_go_is_refused() {
        let w = landing();
        let away = w.tmp.join("outro lugar");
        write(away.join("sentinela.txt"), "de outra pessoa");
        junction(&away, &w.tmp.join(".orkestri"));
        assert_eq!(code(w.provision("F", &w.repo, "Desviado", None, false)), "ORK_LINKED_PATH");
        assert_eq!(names(&away), ["sentinela.txt"]);
        assert!(w.iso.read_descriptor("W", "F").is_none());
        std::fs::remove_dir(w.tmp.join(".orkestri")).unwrap();
        let f = w.floor("G", "Real", None, false);
        write(clone_path(&f).join("rascunho.txt"), "não rastreado");
        std::fs::rename(w.tmp.join(".orkestri"), w.tmp.join("movido")).unwrap();
        junction(&w.tmp.join("movido"), &w.tmp.join(".orkestri"));
        assert_eq!(code(w.iso.remove(&f, &json!({ "discardChanges": true, "removeBranch": "evenUnmerged" }))), "ORK_LINKED_PATH");
        assert_eq!(code(w.iso.land(&f, &json!("main"))), "ORK_LINKED_PATH");
        assert_eq!(code(w.iso.inspect(&f)), "ORK_LINKED_PATH");
        let d = w.iso.read_descriptor("W", "G").unwrap();
        assert_eq!(w.iso.undo(&d), ["folder-not-owned"]);
        let sentinel = w.tmp.join("movido/floors").join(clone_path(&f).file_name().unwrap()).join("rascunho.txt");
        assert_eq!(read(sentinel), "não rastreado");
        assert_eq!(w.iso.read_descriptor("W", "G").unwrap()["state"], "orphaned");
        std::fs::remove_dir(w.tmp.join(".orkestri")).unwrap();
    }

    #[test]
    fn a_junction_where_the_app_keeps_its_record_of_a_floor_is_refused() {
        let w = landing();
        let away = w.tmp.join("fora dos dados");
        write(away.join("W/F/sentinela.txt"), "não é do app");
        junction(&away, &w.tmp.join("data/floors"));
        assert_eq!(code(w.provision("F", &w.repo, "Registro desviado", None, false)), "ORK_LINKED_PATH");
        assert_eq!(names(away.join("W/F")), ["sentinela.txt"]);
        assert!(!w.tmp.join(".orkestri").exists());
        std::fs::remove_dir(w.tmp.join("data/floors")).unwrap();
        let f = w.floor("H", "Honesto", None, false);
        let file = w.tmp.join("data/floors/W/H/floor.json");
        let mut edited = json_of(&file);
        edited["worktreePath"] = p(&w.repo).into();
        write(&file, edited.to_string());
        let mut forged = f.clone();
        forged["isolation"]["clonePath"] = p(&w.repo).into();
        let c = code(w.iso.remove(&forged, &json!({ "discardChanges": true })));
        assert!(c == "ORK_OUTSIDE_PATH" || c == "folder-not-owned", "{c}");
        assert_eq!(read(w.repo.join("a.txt")), "linha do térreo\n");
        assert_eq!(w.worktrees().len(), 2);
    }
}
