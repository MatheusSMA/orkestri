// Own (owner request 2026-12-01, BUGS #465): the skills a terminal's agent can run, for the composer's `/` menu. Claude
// Code lists its own (~/.claude/skills), the project's (<folder>/.claude/skills), its commands (~/.claude/commands) and
// those of its installed plugins (`plugin:skill`), run as `/name`; Codex lists ~/.agents/skills, $CODEX_HOME/skills and
// the project's .agents/skills and .codex/skills, run as `$name` (codex-rs/ext/skills host_roots.rs).
use std::path::{Path, PathBuf};

/// One skill: the name it is run by and the first line of its description.
#[derive(Clone, Debug, PartialEq)]
pub struct Skill {
    pub name: String,
    pub about: String,
}

/// `name:` and `description:` of a SKILL.md's front matter (either may be missing).
fn front(text: &str) -> (Option<String>, String) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, String::new());
    }
    let (mut name, mut about) = (None, String::new());
    for l in lines.take_while(|l| l.trim() != "---") {
        let value = |k: &str| l.strip_prefix(k).map(|v| v.trim().trim_matches(['"', '\'']).to_owned());
        if let Some(v) = value("name:") {
            name = Some(v).filter(|v| !v.is_empty());
        } else if let Some(v) = value("description:") {
            about = v;
        }
    }
    (name, about)
}

/// The skills of folder `root` (one folder each, with its SKILL.md), named `prefix` + their name.
fn skills_in(root: &Path, prefix: &str, out: &mut Vec<Skill>) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path().join("SKILL.md")) else { continue };
        let (name, about) = front(&text);
        let name = name.unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
        out.push(Skill { name: format!("{prefix}{name}"), about });
    }
}

/// The commands of folder `root` (`name.md` each), named `prefix` + their file's name.
fn commands_in(root: &Path, prefix: &str, out: &mut Vec<Skill>) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "md") && let Some(stem) = path.file_stem() {
            let about = std::fs::read_to_string(&path).map(|t| front(&t).1).unwrap_or_default();
            out.push(Skill { name: format!("{prefix}{}", stem.to_string_lossy()), about });
        }
    }
}

/// The person's own home (the app's process may run with a profile's as its USERPROFILE).
fn home() -> Option<PathBuf> {
    Some(crate::app_bridge::user_profile()).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// Own (owner report 2026-12-02, BUGS #474): Claude Code's own commands and bundled skills, which no folder holds.
const CLAUDE_BUILT_IN: [(&str, &str); 18] = [
    ("clear", "Start a new conversation with empty context"),
    ("compact", "Summarize the conversation to free context"),
    ("context", "Show what fills the context window"),
    ("model", "Choose the model"),
    ("effort", "Set the reasoning effort"),
    ("resume", "Resume an earlier conversation"),
    ("rewind", "Go back to an earlier point of the conversation"),
    ("usage", "Show plan usage and limits"),
    ("init", "Write a CLAUDE.md for this project"),
    ("memory", "Edit Claude's memory files"),
    ("review", "Review a pull request"),
    ("code-review", "Review the current diff for bugs"),
    ("security-review", "Review the pending changes for security issues"),
    ("simplify", "Review the changed code for simplification and apply the fixes"),
    ("loop", "Run a prompt or command on an interval"),
    ("mcp", "Manage MCP servers"),
    ("agents", "Manage sub-agents"),
    ("help", "Show help and the commands"),
];

/// The skills of `program` ("claude" or "codex") for a terminal in `folder`, sorted, each name once.
pub fn of(program: &str, folder: &str) -> Vec<Skill> {
    let mut out = vec![];
    let project = Path::new(folder);
    let Some(home) = home() else { return out };
    match program {
        "claude" => {
            out.extend(CLAUDE_BUILT_IN.iter().map(|(name, about)| Skill { name: (*name).into(), about: (*about).into() }));
            skills_in(&home.join(".claude/skills"), "", &mut out);
            commands_in(&home.join(".claude/commands"), "", &mut out);
            if !folder.is_empty() {
                skills_in(&project.join(".claude/skills"), "", &mut out);
                commands_in(&project.join(".claude/commands"), "", &mut out);
            }
            let installed = std::fs::read_to_string(home.join(".claude/plugins/installed_plugins.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            for (key, list) in installed.as_ref().and_then(|v| v["plugins"].as_object()).into_iter().flatten() {
                let plugin = key.split('@').next().unwrap_or(key);
                for path in list.as_array().into_iter().flatten().filter_map(|i| i["installPath"].as_str()) {
                    skills_in(&Path::new(path).join("skills"), &format!("{plugin}:"), &mut out);
                    commands_in(&Path::new(path).join("commands"), &format!("{plugin}:"), &mut out);
                }
            }
        }
        "codex" => {
            let codex = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".codex"));
            skills_in(&home.join(".agents/skills"), "", &mut out);
            skills_in(&codex.join("skills"), "", &mut out);
            if !folder.is_empty() {
                skills_in(&project.join(".agents/skills"), "", &mut out);
                skills_in(&project.join(".codex/skills"), "", &mut out);
            }
        }
        _ => {}
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// What a skill is typed as in `program`: `/name` in Claude Code, `$name` in Codex.
pub fn typed(program: &str, name: &str) -> String {
    format!("{}{name} ", if program == "codex" { '$' } else { '/' })
}

/// The `/word` being typed before char `cursor`, at the start of the text or of a word: (char index of the `/`, word).
pub fn query(text: &str, cursor: usize) -> Option<(usize, String)> {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    let at = chars.iter().rposition(|c| *c == '/')?;
    let word: String = chars[at + 1..].iter().collect();
    let starts_word = at == 0 || chars[at - 1].is_whitespace();
    (starts_word && !word.chars().any(char::is_whitespace)).then_some((at, word))
}

/// Own (owner request 2026-12-02, BUGS #495): `/handoff ` or `/pickup ` typed up to `cursor` (alone in the composer)
/// and the task word after it (`@` left out): the command and the word, for the saved handoffs' menu.
pub fn handoff_query(text: &str, cursor: usize) -> Option<(&'static str, String)> {
    let typed: String = text.chars().take(cursor).collect();
    if typed.chars().count() != text.chars().count() { return None; }
    let typed = typed.trim_start();
    let (command, rest) = ["handoff", "pickup"].iter().find_map(|c| typed.strip_prefix('/')?.strip_prefix(c)?.strip_prefix(' ').map(|r| (*c, r)))?;
    (!rest.contains(char::is_whitespace)).then(|| (command, rest.trim_start_matches('@').to_owned()))
}

/// The handoff skill's script (`~/.claude/skills/handoff/handoff.sh`), when the person has it.
fn handoff_script() -> Option<PathBuf> {
    Some(home()?.join(".claude/skills/handoff/handoff.sh")).filter(|p| p.is_file())
}

type Saved = std::collections::HashMap<String, (std::time::Instant, Option<Vec<(String, String)>>)>;
static SAVED: std::sync::Mutex<Option<Saved>> = std::sync::Mutex::new(None);

/// BUGS #495: the live tasks saved for the project of `folder` (name without `@`, title), as `handoff.sh tasks` lists
/// them, newest first; read in the background (none while it runs), again 30 s after. None without the script.
pub fn handoffs(folder: &str) -> Option<Vec<(String, String)>> {
    let script = handoff_script()?;
    let mut all = SAVED.lock().unwrap();
    let all = all.get_or_insert_with(Default::default);
    if all.get(folder).is_none_or(|(when, _)| when.elapsed().as_secs() >= 30) {
        let stale = all.get(folder).and_then(|(_, list)| list.clone());
        all.insert(folder.to_owned(), (std::time::Instant::now(), stale));
        let folder = folder.to_owned();
        std::thread::spawn(move || {
            use ork_os::NoWindow;
            let bash = if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "bash" };
            // The person's own home and Claude folder: Orkestri may run with a profile's.
            let home = home().unwrap_or_default();
            let out = std::process::Command::new(bash).arg(&script).arg(&folder).arg("tasks").env("HOME", &home).env("USERPROFILE", &home).env("CLAUDE_CONFIG_DIR", home.join(".claude")).no_window().output();
            let list = out.ok().map(|o| tasks_listed(&String::from_utf8_lossy(&o.stdout)));
            if let Some(all) = SAVED.lock().unwrap().as_mut() { all.insert(folder, (std::time::Instant::now(), list)); }
        });
    }
    Some(all.get(folder).and_then(|(_, list)| list.clone()).unwrap_or_default())
}

/// `@task | title | date` lines, the archived ones left out.
fn tasks_listed(out: &str) -> Vec<(String, String)> {
    out.lines().filter(|l| l.starts_with('@') && !l.trim_end().ends_with("| archived")).map(|l| {
        let mut parts = l.split(" | ");
        let name = parts.next().unwrap_or_default().trim_start_matches('@').to_owned();
        (name, parts.next().unwrap_or_default().to_owned())
    }).collect()
}

/// A typed task name as handoff.sh takes it: lower case, a-z0-9._- (the picker plugin's own fold).
pub fn slug(typed: &str) -> String {
    let mut out = String::new();
    for c in typed.to_lowercase().chars().map(plain_letter) {
        if c.is_ascii_alphanumeric() || "._-".contains(c) { out.push(c) } else if !out.ends_with('-') { out.push('-') }
    }
    out.trim_matches(|c| "-._".contains(c)).to_owned()
}

/// A letter without its accent (the Latin ones a name is typed with).
fn plain_letter(c: char) -> char {
    const FROM: &str = "àáâãäåçèéêëìíîïñòóôõöùúûüýÿ";
    const TO: &str = "aaaaaaceeeeiiiinooooouuuuyy";
    FROM.chars().position(|f| f == c).and_then(|i| TO.chars().nth(i)).unwrap_or(c)
}

/// The skills whose name holds `word` (any case), those starting with it first.
pub fn matching<'a>(skills: &'a [Skill], word: &str) -> Vec<(usize, &'a Skill)> {
    let w = word.to_lowercase();
    let mut hits: Vec<(usize, &Skill)> = skills.iter().enumerate().filter(|(_, s)| s.name.to_lowercase().contains(&w)).collect();
    hits.sort_by_key(|(_, s)| !s.name.to_lowercase().starts_with(&w));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_is_named_by_its_front_matter_and_typed_as_its_agent_runs_it() {
        assert_eq!(front("---\nname: handoff\ndescription: \"Save the session\"\n---\nbody"), (Some("handoff".into()), "Save the session".into()));
        assert_eq!(front("no front matter"), (None, String::new()));
        assert_eq!(typed("claude", "handoff"), "/handoff ");
        assert_eq!(typed("codex", "handoff"), "$handoff ");
        // BUGS #495: the saved handoffs' menu after `/handoff ` and `/pickup `.
        assert_eq!(handoff_query("/pickup ", 8), Some(("pickup", String::new())));
        assert_eq!(handoff_query("/handoff @ref", 13), Some(("handoff", "ref".into())));
        assert_eq!(handoff_query("/handoff a b", 12), None);
        assert_eq!(handoff_query("/handoff", 8), None);
        assert_eq!(handoff_query("/pickup x", 3), None);
        assert_eq!(tasks_listed("@a | Título | 2026-12-02 19:00\n@b | Velha | 2026-11-01 | archived\n(no tasks)\n"), [("a".to_owned(), "Título".to_owned())]);
        assert_eq!(slug("Nova Tarefa: Ação!"), "nova-tarefa-acao");
        assert_eq!(query("/han", 4), Some((0, "han".into())));
        assert_eq!(query("see a/b", 7), None, "a slash inside a word is no skill");
        assert_eq!(query("x /grill now", 12), None);
        let list = [Skill { name: "grill-me".into(), about: String::new() }, Skill { name: "bugsolver".into(), about: String::new() }, Skill { name: "superpowers:grill".into(), about: String::new() }];
        let names: Vec<&str> = matching(&list, "gri").into_iter().map(|(_, s)| s.name.as_str()).collect();
        assert_eq!(names, ["grill-me", "superpowers:grill"]);
    }
}
