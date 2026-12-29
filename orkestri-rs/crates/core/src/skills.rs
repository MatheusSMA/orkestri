//! Orkestri's own agent skills and their sync into the profile home (skills.cjs).
//! The commands are data; a test runs each through the CLI parser so a skill never names a refused command.
use crate::{reply, sha256_hex};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The default agent skill folders, relative to the profile home.
/// Own (BUGS #146): Codex reads the skills of `$CODEX_HOME` (the profile home's `.codex`), not of the profile home's `.agents`.
pub const BASES: [&str; 3] = [".claude/skills", ".agents/skills", ".codex/skills"];
pub const MANIFEST: &str = ".orkestri/skills.json";

pub const COMMUNICATION: &[(&[&str], &str)] = &[
    (&["list"], "you and everything linked to you: agents (stopped ones marked), notes, portals, other items (a file with its path)"),
    (&["ask", "Name", "message"], "send a message and wait for its reply: one blocking call (5 min at most); a target still starting gets it once it is up. A message that starts with / (/handoff, /pickup, /clear) is typed as a command and the call returns when the agent's turn ends (3 s of silence): no polling with check. `--async` returns once typed (`queued ID`); its reply is typed into your terminal when it comes (or collect it with `wait ID`)"),
    (&["ask", "--batch", "{\"Name A\":\"message\",\"Name B\":\"message\"}"], "ask up to 16 agents in parallel; one `[Name] answer` line each"),
    (&["ask", "Name", "--raw", "2\\n"], "type raw keys into its terminal (`\\n` `\\e` `\\xNN`), for menus; nothing confirms them"),
    (&["check", "Name", "100"], "the last lines of its screen (40 without a number), without sending anything"),
    (&["reply", "ID", "answer"], "answer a message you received"),
    (&["wait", "ID"], "wait for the reply to a message you sent"),
    (&["cancel", "ID"], "cancel a message you sent"),
    (&["receive"], "plain shell only: wait for one message (JSON)"),
    (&["see", "Name"], "look at anything linked: a note, text or file tree as text, a portal's page, a file's path, a picture of a drawing, board, group or area; a phone card (Celular, Dispositivo móvel): its adb device, a picture of its screen, and how to start an emulator in it and install an app; a Git card: its repository's branch, sync and changed files"),
    (&["note", "read", "Note", "40", "20"], "read a linked note, numbered; `40 20` = 20 lines from line 40 (both optional)"),
    (&["note", "write", "Note", "text"], "replace the whole note"),
    (&["note", "edit", "Note", "old text", "new text"], "replace one passage (prefer it when the note has content); `--lines 3-5 \"new text\"` replaces those lines as `note read` numbers them, `\"\"` deletes them"),
    (&["note", "create", "text", "--name", "Note"], "create a note linked to you"),
    (&["portal", "create", "https://example.com", "--name", "Portal"], "create a portal linked to you"),
    (&["portal", "snapshot", "Portal"], "the page's title, address and controls with refs (e1, e2...) for the actions below"),
    // Own (owner request 2026-11-20, BUGS #115): files and pictures shown on the canvas.
    (&["open", "shot.png", "--name", "Name"], "show a file on the canvas as a card linked to you, beside you (an image as an image; the same path again is the same card; `--name` of a file card linked to you puts the file in that card, no new one; a URL makes a portal); prints its name. `see` it: its path and size, or a text file's text"),
    // Own (owner request 2026-12-16, BUGS #581): the agent's own role prompt.
    (&["prompt", "You review merge requests only. Never edit files."], "the prompt of your role (responsabilidade): `prompt` alone prints it, `prompt 'text'` or `prompt --file prompt.md` replaces it whole (AGENTS.md and CLAUDE.md of the role follow, for your next session). Use it when the person asks you to change your own instructions, or to keep a lesson your role should always follow"),
    // Own (owner request 2026-12-16, BUGS #566): the agent's own panel over its terminal.
    (&["mod", "{\"title\":\"Review\",\"tiles\":[{\"t\":\"Lint\",\"s\":\"fail\",\"v\":\"3 errors\"},{\"t\":\"Tests\",\"s\":\"pass\"}],\"progress\":0.6,\"text\":\"Waiting for the verdict\"}"], "your own panel, drawn by Orkestri over your terminal (the person sees it instead of your screen, and can switch back): `tiles` with a state `s` (pass, fail, warn, run, idle) and an optional detail `v`, `progress` 0 to 1, `text`, `items` [{t, s}]; each call redraws it whole; `--file panel.json` for a long one; `mod off` removes it; `mod help` prints the view library (rows, columns, text, Lucide icons, bars, rings, charts, gradients, shadows, animations, in CSS terms) for a richer one. Use it when your job has a state worth seeing at a glance (a review's checks, a build's stages)"),
    (&["shot"], "a picture of the whole screen, opened so; prints its name and path"),
    // Own (owner request 2026-11-29, BUGS #393): an installed app extension, live beside the agent.
    (&["app", "GridCraft", "sales.xlsx"], "open an installed app extension (its name, as under Extensions you can use) as its own window in a card linked to you, beside you, on the file when given (the same app again is that card); then drive it with `code \"GridCraft\" <op>` so the person watches you work in it"),
    // Own (owner request 2026-11-19, BUGS #75): notebook cells.
    (&["cell", "new", "Cell", "--after", "Load", "print(df.head())"], "create a notebook cell linked to you (Python, a Jupyter kernel); `--after` chains it into that cell's pipeline, whose cells share one kernel; code may be `--file path`; `cell edit \"Cell\" \"code\"` replaces it"),
    (&["cell", "run", "Cell"], "run it, wait, print its outputs (`run --pipeline \"Cell\"`: its whole pipeline in link order, stopping at an error); `cell read \"Cell\"`: code and last outputs"),
    // Own (owner request 2026-11-20, BUGS #116): a drawing board.
    (&["draw", "Board", "--svg", "board.svg"], "draw an SVG file on a white board linked to you: made beside you the first time, redrawn after; prints its PNG path. To change it, edit your file and draw again"),
    (&["computer", "screenshot"], "drive this computer: `computer screenshot [\"Window\"]` saves a PNG and prints its path (read it to see), then `windows`, `focus \"Window\"`, `click X Y [right|double]`, `drag X1 Y1 X2 Y2`, `move X Y`, `type \"text\"`, `key ctrl+s`, `scroll DY` (desktop pixels, as the screenshot shows them). Never to open terminals or make cards on the canvas: a new terminal is `orkestri recruit` (orkestri-manager skill), a card `card create`"),
    (&["card", "read", "Card"], "print a list card linked to you (Tarefas, Checklist, Calendário, Cliente de API, Fluxo de imagens, Esboço) as JSON (tasks: columns [{id,title,color}], tasks [{id,title,description,column}]; checklist: items [{id,text,done,files: attached paths; U+E000+n in text is where file n sits}]; uptime: url (an Uptime Kuma status page, read from outside every minute) and status.monitors [{name,status 1 up 0 down 2 pending,uptime24,ping,msg,beats}] read only; calendar: events [{id,title,date YYYY-MM-DD,time HH:MM|null,end HH:MM|null,endDate YYYY-MM-DD|null (several days),location,notes,calendar: id of calendars [{id,name,color,hidden}] (home, work, family, personal)}], view day|week|month|year and focus YYYY-MM-DD (write them to show the person that view and day), and googleEvents read only (an event you add goes to the Google calendar when the card is signed in); apiClient: requests [{id,name,method,url,headers,body,bodyType,auth}], variables \"name=value\" lines, write {\"send\":\"<request id or name>\"} to send one through the card, then read lastResponse; imageFlow: its settings size (WxH or auto), count, transparent (real alpha), folder (under the workspace); make the images with your own image tool and prompt to those settings, never the mouse, then write {\"deliver\":[\"<png path>\",…]}: the card checks them and puts them on the canvas beside it, run.said tells how many (run.refused: not PNG or not the size); sketch (Esboço, a hand-drawn whiteboard): elements, Excalidraw element JSON [{id,type rectangle|ellipse|diamond|arrow|line|freedraw|text,x,y,width,height,strokeColor,backgroundColor (\"transparent\" or a colour),fillStyle hachure|cross-hatch|solid,strokeWidth 1|2|4,roughness 0|1|2,points [[0,0],[dx,dy]] for arrow/line/freedraw (relative to x,y),text,fontSize,containerId: the shape a text is the label of}], the same as a .excalidraw file's; `see` lists them a line each); change it and `card write \"Card\" --file card.json` replaces those fields; `card create checklist|tasks|calendar|apiClient|uptime|sketch|imageFlow \"Name\"` makes one beside you, linked; `card rename \"Card\" \"New name\"`"),
    (&["say", "answer"], "post to Orkestri Chat; only when a message asks for it (the chat shows your replies by itself); `--progress` says what you are doing, `--file path` sends a long answer"),
    (&["recall", "blue", "--turns", "5"], "the last turns of that chat topic"),
    (&["capabilities"], "what this core implements (JSON)"),
];
pub const MANAGEMENT: &[(&[&str], &str)] = &[
    (&["preset", "list"], "the agent presets you can recruit from"),
    (&["preset", "show", "Preset"], "one preset in full"),
    (&["recruit", "Name", "--preset", "Preset"], "start a new terminal from a preset, already connected to you"),
    (&["recruit", "Name", "--command", "command line"], "the same with an explicit command; `--role \"Role\"` and `--dir \"path\"` are also accepted"),
    (&["connect", "A", "B"], "connect two of your teammates, or a note of your team to a teammate"),
    (&["dismiss", "Name"], "stop a teammate and remove its terminal"),
    (&["role", "list"], "the roles that exist"),
    (&["role", "show", "Role"], "one role in full"),
    (&["role", "create", "Role", "prompt"], "add a role"),
    (&["role", "assign", "Name", "Role"], "give a teammate a role"),
];

fn shown(arg: &str) -> String {
    let plain = { let a = arg.strip_prefix("--").unwrap_or(arg); !a.is_empty() && a.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') };
    if plain || arg == "ID" { arg.into() } else if arg.starts_with('{') { format!("'{arg}'") } else { format!("\"{arg}\"") }
}
fn lines(cli: &str, commands: &[(&[&str], &str)]) -> String {
    commands.iter().map(|(args, does)| format!("- `{cli} {}`: {does}", args.iter().map(|a| shown(a)).collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join("\n")
}

/// `[(name, content)]` of our skills for the CLI name `cli`.
pub fn skills(cli: &str) -> Result<Vec<(&'static str, String)>, String> {
    let mut chars = cli.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) || !chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-') { return Err("Invalid CLI name".into()); }
    Ok(vec![("orkestri", format!("---
name: orkestri
description: Talk to the agents and use the notes, portals and other items linked to this terminal on the Orkestri canvas. Use for \"ask/tell [name]...\", \"check on [name]\", a message ending in `orkestri reply`, a prompt with <orkestri-canvas-agent> or <orkestri-canvas-note> tags, a note to read or update, a linked portal to browse, a linked item to look at, or a file or screenshot to show on the canvas. In a terminal with ORKESTRI_TERMINAL_ID use only these `orkestri` commands, never another canvas app's skill or command.
---

# Orkestri: what is linked to this terminal

`{cli}` is on PATH (else `\"$ORKESTRI_CLI\"`). You reach only what is linked to this terminal: `{cli} list` names it; use names exactly as printed.
In a prompt, `<orkestri-canvas-agent name=\"X\" />` is agent X (use `ask`), `<orkestri-canvas-note name=\"X\" />` is note X (use `note read`; never guess it), `<orkestri-canvas-portal name=\"X\" />` / `<orkestri-canvas-item name=\"X\" />` is linked portal or item X (use `see`, a portal also `portal`, a notebook cell also `cell`), `<orkestri-canvas-group name=\"X\" />` is linked group X (`see` shows its cards; `ask` X reaches every terminal in it, one `[Name] answer` line each; its cards answer to their own names), `<orkestri-new-note />` / `<orkestri-new-portal />` ask you to create one, `<orkestri-maestro />` says you are in automatic mode: you recruit without the person confirming (orkestri-manager skill; without it you may recruit too, and the person confirms). Report a missing, ambiguous or unlinked name; never guess.

{}

Portal actions, `{cli} portal <action> \"Portal\" ...`: `snapshot`, `text [selector]`, `info`, `html [selector]`, `navigate URL`, `back`, `forward`, `reload`, `click <ref|selector|text|x,y>`, `hover <target>`, `fill <target> \"value\"`, `upload <target> file [file...]` (files of this computer into a file field), `type [target] \"text\"`, `key Enter|Tab|Escape|ctrl+a`, `select <target> \"option\"`, `check|uncheck <target>`, `focus <target>`, `clear <target>`, `drag <from> <to>`, `scroll down|up [px]`, `wait <selector|text|ms>`, `screenshot` (prints a PNG path), `eval \"js\"`, `logs [--clear]` (its console and errors, one line each), `dialog [accept|dismiss] [\"text\"]` (an alert, confirm or prompt the page waits on; every other action is refused until it is answered). Take a new `snapshot` after the page changes. \"the page is not responding\" means the action may have run: check before repeating it.

## Rules

- A message for you ends with `{cli} reply ID \"...\"`: answer with that command (or one `ask` back to its sender). Text left on your screen is no answer.
- `ask` blocks until the reply: give your shell tool a timeout of 5+ minutes and do not poll. Never re-send: on `timedOut` run `check` first.
- `failed: Not delivered ...` means the target never got it (stopped or unloaded): say so.
- A plain shell receives only while it runs `{cli} receive`. Locked notes refuse `write` and `edit`.
- A refusal prints `error: <reason>` and exits non-zero.
- Not available here: deleting notes or portals, routines, workspaces, floors, bands, devices, other workspaces.
", lines(cli, COMMUNICATION))), ("orkestri-manager", format!("---
name: orkestri-manager
description: Build and manage a team of agent terminals on the Orkestri canvas - recruit, connect, dismiss, presets and roles. Use when the user asks to open, create, start or spawn new terminals, agents or workers (\"abre outros terminais\", \"cria agentes pra trabalhar\"), to delegate work to them, assemble a team, add or remove an agent, or give an agent a role; and whenever a prompt has <orkestri-maestro />. A new terminal is `orkestri recruit`: never open terminals or windows through the desktop, a GUI or computer use. Every terminal can recruit; in manual mode the person confirms each one. Use only `orkestri` here, never another canvas app's skill or command.
---

# Orkestri: team management

Run `{cli} list` first: if a connected teammate already covers the job, use `{cli} ask` instead of recruiting.

{}

## Limits

- Every terminal can `recruit`. One the person opened starts in automatic mode; one another terminal opened (every recruit) starts in manual mode, and only the person changes it: plan for your recruits to need the person's yes to open terminals of their own. In automatic mode (`<orkestri-maestro />` in the prompt) it opens at once. In manual mode the person gets a popup and the command waits up to 5 minutes for the answer: give your shell tool a timeout of 5+ minutes, run it once and never send it again while it waits. `error: The person refused ...` is final: do not retry or look for another way; go on alone or ask them. The person changes the mode in the terminal's menu; you cannot.
- In manual mode you `dismiss` or give a role only to terminals you recruited; in automatic mode, to any terminal connected to you.
- Recruits are local and land in your own workspace and floor. Remote terminals, other workspaces or floors, bands and presets bound to an account are refused.
- `--preset` and `--role` must match exactly one existing name. A recruit whose name is taken gets a suffix such as \"Name (2)\"; use the name printed in the answer.
- `connect` works for you and the terminals directly connected to you, on one floor; at least one side must be a terminal.
- `dismiss` removes another terminal directly connected to you, never yourself.
- Your first `ask` to a new recruit waits until it is up.
- A refusal is final and states the reason. Nothing is simulated.
", lines(cli, MANAGEMENT)))])
}

/// Core route `skillContent {name}`: only our own skills; the vendor ones the app asks for are refused.
pub fn handle(ty: &str, p: &Value) -> Option<Value> {
    if ty != "skillContent" { return None; }
    let name = p.get("name");
    Some(match skills("orkestri").unwrap().into_iter().find(|s| name.and_then(Value::as_str) == Some(s.0)) {
        Some((name, content)) => reply(true, json!({ "name": name, "content": content })),
        None => {
            let shown = match name { None => "undefined".to_string(), Some(Value::String(s)) => s.clone(), Some(v) => v.to_string() };
            reply(false, json!({ "error": format!("Orkestri has no skill named {}", Value::from(shown.chars().take(80).collect::<String>())), "reason": "unsupported" }))
        }
    })
}

/// Own (owner request 2026-11-19, BUGS #63): the agent manual of each installed, enabled extension that works with the
/// agents (its manifest's `agents.manual`, a file inside it, docs/store.md), appended to the `orkestri` skill.
/// The app checked them at install (ork_ext::validate); read here again without trusting the path or the size.
pub fn extension_manuals(profile: &Path) -> String {
    let root = profile.join("extensions");
    let state: Value = fs::read_to_string(root.join("state.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).collect();
    dirs.sort();
    let manuals: Vec<String> = dirs.iter().filter_map(|dir| {
        let m: Value = serde_json::from_str(&fs::read_to_string(dir.join("orkestri-extension.json")).ok()?).ok()?;
        let id = m["id"].as_str().filter(|id| dir.file_name().is_some_and(|f| f == *id))?;
        if state["disabled"].as_array().is_some_and(|d| d.iter().any(|x| x == id)) { return None; }
        let file = m["agents"]["manual"].as_str().filter(|f| !f.is_empty() && Path::new(f).components().all(|c| matches!(c, std::path::Component::Normal(_))))?;
        let text = fs::read_to_string(dir.join(file)).ok().filter(|t| t.len() <= 4096)?;
        Some(format!("### {} ({id})\n\n{}", m["name"].as_str().unwrap_or(id), text.trim()))
    }).collect();
    // Own (owner request 2026-11-29, BUGS #393): "o melhor é sempre que a gente consiga ver sendo feito": an installed
    // extension that fits the work is where the agent does it, in front of the person.
    let lead = "When one of these fits what you were asked (a picture, a sheet, a document, slides, a diagram, sound, video), do the work in it where the person sees it: open its card beside you first (`orkestri app \"Name\"` for an app), work there step by step, then save the file too.";
    if manuals.is_empty() { String::new() } else { format!("\n## Extensions you can use\n\n{lead}\n\n{}\n", manuals.join("\n\n")) }
}

fn read(file: &Path) -> std::io::Result<Option<String>> {
    match fs::read_to_string(file) { Ok(s) => Ok(Some(s)), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None), Err(e) => Err(e) }
}
fn within(root: &Path, target: &str) -> bool { target.to_lowercase().starts_with(&(root.to_string_lossy().to_lowercase() + "\\")) }
// False when an existing folder or file between `root` and `target` is a link (symbolic link or junction).
fn link_free(root: &Path, target: &Path) -> bool {
    let Ok(rel) = target.strip_prefix(root) else { return true };
    let mut current = root.to_path_buf();
    for part in rel.components() {
        current.push(part);
        match fs::symlink_metadata(&current) { Err(_) => return true, Ok(st) if st.file_type().is_symlink() => return false, _ => {} }
    }
    true
}
// The core (at start) and the app (on a preferences change) both sync: one at a time.
fn locked<T>(root: &Path, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let lock = root.join(".orkestri").join("skills.lock");
    fs::create_dir_all(lock.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut tries = 0;
    loop {
        match fs::create_dir(&lock) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if tries >= 60 { return Err("Skill sync is busy".into()); }
                let age = fs::metadata(&lock).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default();
                // Left by a killed process.
                if age > Duration::from_secs(10) { let _ = fs::remove_dir(&lock); } else { std::thread::sleep(Duration::from_millis(50)); }
                tries += 1;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let r = work();
    let _ = fs::remove_dir(&lock);
    r
}
struct Owned { known: bool, bases: Vec<String>, owned: Vec<(String, String, String)> }
// Only entries shaped like our own files survive the read, so a damaged manifest can never name another file.
fn read_manifest(file: &Path, names: &[&str]) -> Result<Owned, String> {
    let text = read(file).map_err(|e| e.to_string())?;
    let parsed: Option<Value> = text.as_deref().and_then(|t| serde_json::from_str(t).ok());
    let doc = parsed.filter(|d| d["bases"].as_array().is_some_and(|b| b.iter().all(Value::is_string)) && d["files"].is_object());
    let Some(doc) = doc else { return Ok(Owned { known: false, bases: vec![], owned: vec![] }) };
    let mut owned = vec![];
    for (rel, hash) in doc["files"].as_object().unwrap() {
        let parts: Vec<&str> = rel.split('/').collect();
        let hash_ok = hash.as_str().is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        if hash_ok && !Path::new(rel).is_absolute() && parts.len() >= 3 && parts.last() == Some(&"SKILL.md") && names.contains(&parts[parts.len() - 2]) && !parts.iter().any(|p| p.is_empty() || *p == "..") {
            owned.push((rel.to_lowercase(), rel.clone(), hash.as_str().unwrap().to_string()));
        }
    }
    Ok(Owned { known: true, bases: doc["bases"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().to_string()).collect(), owned })
}

/// Makes our skill files match the enabled skill bases. Confined to `<profile>/home`, which must be the process home.
/// A file is written when absent or still exactly our older text; removed only when its base is off and it is still ours.
/// `skill_bases`: the preferences rows `{path, enabled}`; None means the bases of the last sync (or the defaults).
pub fn sync(profile: Option<&Path>, home: Option<&Path>, skill_bases: Option<&Value>) -> Result<Value, String> {
    let profile = profile.filter(|p| p.is_absolute()).ok_or("ORKESTRI_PROFILE is not set: not a Orkestri profile")?;
    let root = PathBuf::from(crate::win_resolve("C:\\", &profile.to_string_lossy())).join("home");
    let home_ok = home.is_some_and(|h| crate::win_resolve("C:\\", &h.to_string_lossy()).to_lowercase() == root.to_string_lossy().to_lowercase());
    if !home_ok { return Err("Not a Orkestri profile: skills go only under the profile home".into()); }
    let rows = match skill_bases {
        None => None,
        Some(Value::Array(rows)) if rows.iter().all(|r| r["path"].is_string() && r["enabled"].is_boolean()) => Some(rows),
        _ => return Err("Invalid skill bases".into()),
    };
    let manifest = root.join(MANIFEST.replace('/', "\\"));
    // Older builds kept the manifest, and named their skills, after the old product: read while ours is absent, then removed.
    let old_name = format!("{}p", crate::old_name());
    let old_manifest = root.join(format!(".{old_name}")).join("skills.json");
    let mut own = skills("orkestri")?;
    own[0].1 += &extension_manuals(profile);
    if !link_free(&root, &manifest) || !link_free(&root, &old_manifest) { return Err("Skill manifest path goes through a link".into()); }
    let relative = |file: &Path| file.strip_prefix(&root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    let io = |e: std::io::Error| e.to_string();
    locked(&root, || {
        let from_old = !manifest.exists() && old_manifest.exists();
        let old = read_manifest(if from_old { &old_manifest } else { &manifest }, &["orkestri", "orkestri-manager", &old_name, &format!("{old_name}-manager")])?;
        let (mut written, mut removed, mut kept, mut skipped) = (vec![], vec![], vec![], vec![]);
        // Same guard as the app: an empty row list is what an unreadable preferences file looks like.
        if rows.is_some_and(|r| r.is_empty()) && !old.owned.is_empty() {
            return Ok(json!({ "written": [], "removed": [], "kept": [], "skipped": [], "refused": "empty skill base list" }));
        }
        let bases: Vec<String> = match rows {
            None => if old.known { old.bases.clone() } else { BASES.iter().map(|b| b.to_string()).collect() },
            Some(rows) => rows.iter().filter(|r| r["enabled"] == true && r["path"] != "").map(|r| r["path"].as_str().unwrap().to_string()).collect(),
        };
        let mut wanted: Vec<(String, PathBuf, &str)> = vec![];
        let mut seen = vec![];
        for base in &bases {
            if seen.contains(base) { continue; }
            seen.push(base.clone());
            let dir = crate::win_resolve(&root.to_string_lossy(), base);
            if !within(&root, &dir) { skipped.push(json!({ "base": base, "reason": "outside the profile home" })); continue; }
            for (name, content) in &own {
                let file = Path::new(&dir).join(name).join("SKILL.md");
                let key = relative(&file).to_lowercase();
                if let Some(w) = wanted.iter_mut().find(|w| w.0 == key) { *w = (key, file, content); } else { wanted.push((key, file, content)); }
            }
        }
        let mut files = Map::new();
        for (key, file, content) in &wanted {
            if !link_free(&root, file) { skipped.push(json!({ "base": file, "reason": "reached through a link" })); continue; }
            let current = read(file).map_err(io)?;
            let ours_before = old.owned.iter().find(|o| &o.0 == key).map(|o| o.2.as_str());
            if current.is_none() || (current.as_deref() != Some(content) && Some(sha256_hex(current.as_deref().unwrap().as_bytes())).as_deref() == ours_before) {
                fs::create_dir_all(file.parent().unwrap()).map_err(io)?;
                fs::write(file, content).map_err(io)?;
                written.push(json!(file));
            } else if current.as_deref() != Some(content) { kept.push(json!(file)); continue; }
            files.insert(relative(file), json!(sha256_hex(content.as_bytes())));
        }
        for (key, rel, hash) in &old.owned {
            let file = root.join(rel.replace('/', "\\"));
            let file = PathBuf::from(crate::win_resolve("C:\\", &file.to_string_lossy()));
            if wanted.iter().any(|w| &w.0 == key) || !within(&root, &file.to_string_lossy()) || !link_free(&root, &file) { continue; }
            let current = read(&file).map_err(io)?;
            if current.is_none_or(|c| &sha256_hex(c.as_bytes()) != hash) { continue; }
            fs::remove_file(&file).map_err(io)?;
            let _ = fs::remove_dir(file.parent().unwrap());
            removed.push(json!(file));
        }
        let tmp = PathBuf::from(format!("{}.tmp", manifest.display()));
        fs::write(&tmp, serde_json::to_string_pretty(&json!({ "version": 1, "bases": bases, "files": files })).unwrap()).map_err(io)?;
        fs::rename(&tmp, &manifest).map_err(io)?;
        if from_old { let _ = fs::remove_file(&old_manifest); let _ = fs::remove_dir(old_manifest.parent().unwrap()); }
        Ok(json!({ "written": written, "removed": removed, "kept": kept, "skipped": skipped }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(a: &[&str]) -> Vec<String> { a.iter().map(|s| s.to_string()).collect() }
    struct Profile { tmp: PathBuf, profile: PathBuf, home: PathBuf, outside: PathBuf }
    impl Drop for Profile { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.tmp); } }
    impl Profile {
        fn new() -> Profile {
            let tmp = crate::temp_dir("orkestri-skills-");
            let (profile, outside) = (tmp.join("profile"), tmp.join("outside"));
            let home = profile.join("home");
            fs::create_dir_all(&home).unwrap();
            fs::create_dir(&outside).unwrap();
            Profile { tmp, profile, home, outside }
        }
        fn file(&self, base: &str, name: &str) -> PathBuf { self.home.join(base.replace('/', "\\")).join(name).join("SKILL.md") }
        fn manifest(&self) -> Value { serde_json::from_str(&fs::read_to_string(self.home.join(MANIFEST)).unwrap()).unwrap() }
        fn rows(enabled: &[&str]) -> Value { json!([".claude/skills", ".agents/skills", ".codex/skills", ".hermes/skills"].iter().map(|b| json!({ "id": b, "label": b, "path": b, "sshPath": null, "icon": "folder", "enabled": enabled.contains(b) })).collect::<Vec<_>>()) }
        fn run(&self, rows: Option<Value>) -> Result<Value, String> { sync(Some(&self.profile), Some(&self.home), rows.as_ref()) }
    }
    fn put(file: &Path, text: &str) { fs::create_dir_all(file.parent().unwrap()).unwrap(); fs::write(file, text).unwrap(); }
    fn junction(link: &Path, target: &Path) {
        let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success();
        assert!(ok, "junction not created");
    }
    fn paths(v: &Value) -> Vec<String> { v.as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect() }
    fn p(f: PathBuf) -> String { f.to_string_lossy().into_owned() }

    #[test]
    // The manifest of older builds (under the old product's folder, naming its skills after it) is read once: their
    // unchanged files are removed or brought up to date, then only our manifest is left.
    fn legacy_skills_and_manifest_of_older_builds_removed_only_when_unchanged() {
        let pr = Profile::new();
        let legacy = format!("{}p", crate::old_name());
        let mut files = Map::new();
        for name in [legacy.clone(), format!("{legacy}-manager"), "orkestri".into()] {
            let old = format!("generated {name}");
            put(&pr.file(".agents/skills", &name), if name.ends_with("manager") { "user edited" } else { &old });
            files.insert(format!(".agents/skills/{name}/SKILL.md"), json!(sha256_hex(old.as_bytes())));
        }
        let old_manifest = pr.home.join(format!(".{legacy}")).join("skills.json");
        put(&old_manifest, &json!({ "bases": [".agents/skills"], "files": files }).to_string());
        let r = pr.run(None).unwrap();
        assert_eq!(r["removed"].as_array().unwrap().len(), 1);
        assert!(!pr.file(".agents/skills", &legacy).exists());
        assert_eq!(fs::read_to_string(pr.file(".agents/skills", &format!("{legacy}-manager"))).unwrap(), "user edited");
        assert_eq!(fs::read_to_string(pr.file(".agents/skills", "orkestri")).unwrap(), skills("orkestri").unwrap()[0].1, "our older text is updated");
        for name in ["orkestri", "orkestri-manager"] { assert!(fs::read_to_string(pr.file(".agents/skills", name)).unwrap().contains("Orkestri")); }
        assert!(!old_manifest.parent().unwrap().exists());
        assert_eq!(pr.manifest()["bases"], json!([".agents/skills"]));
    }

    #[test]
    fn every_documented_command_parses_and_every_verb_is_documented() {
        let id = Some("6b06d5c1-f589-4ad6-99c6-930b291184df");
        for (args, _) in COMMUNICATION.iter().chain(MANAGEMENT) { assert!(crate::cli::parse(&v(args), id).is_ok(), "{args:?}"); }
        assert_eq!(crate::cli::parse(&v(&["recruit", "Name", "--role", "Role", "--dir", "path"]), id).unwrap()["input"], json!({ "name": "Name", "role": "Role", "dir": "path" }));
        let verbs = |c: &[(&[&'static str], &str)]| -> Vec<&'static str> { let mut s: Vec<&'static str> = c.iter().map(|(a, _)| a[0]).collect(); s.sort(); s.dedup(); s };
        assert_eq!(verbs(COMMUNICATION), ["app", "ask", "cancel", "capabilities", "card", "cell", "check", "computer", "draw", "list", "mod", "note", "open", "portal", "prompt", "recall", "receive", "reply", "say", "see", "shot", "wait"]);
        assert_eq!(verbs(MANAGEMENT), ["connect", "dismiss", "preset", "recruit", "role"]);
        let mut in_help: Vec<&str> = crate::cli::HELP.strip_prefix("Orkestri: ").unwrap().split(" | ").map(|part| part.split([' ', '/']).next().unwrap()).collect();
        in_help.sort(); in_help.dedup();
        let mut all = [verbs(COMMUNICATION), verbs(MANAGEMENT)].concat();
        all.sort();
        assert_eq!(in_help, all);
    }

    #[test]
    fn skills_are_compact_well_formed_and_never_name_the_vendor() {
        let all = skills("orkestri").unwrap();
        assert_eq!(all.iter().map(|s| s.0).collect::<Vec<_>>(), ["orkestri", "orkestri-manager"]);
        for (name, content) in &all {
            assert!(content.starts_with(&format!("---\nname: {name}\ndescription: ")));
            assert!(content.split('\n').count() <= 51); // BUGS #393: `app`; BUGS #116: one line for `draw`; BUGS #194: `card`; #199: `computer`; #566: `mod`; #581: `prompt`
            assert!(!content.to_lowercase().contains(&crate::old_name()), "{name} names the old product");
            assert!(!content.contains("undefined"));
        }
        assert!(all[1].1.contains("Every terminal can `recruit`.") && !all[1].1.contains("marked as Maestro"));
        assert!(skills("mp").unwrap()[0].1.contains("- `mp list`:"));
        assert_eq!(skills("bad name; rm").unwrap_err(), "Invalid CLI name");
    }

    #[test]
    fn skill_content_serves_ours_and_refuses_vendor() {
        assert!(handle("savedPrompts", &json!({})).is_none());
        let own = handle("skillContent", &json!({ "name": "orkestri-manager" })).unwrap();
        assert_eq!(own["ok"], true);
        assert_eq!(own["result"].as_object().unwrap().keys().collect::<Vec<_>>(), ["name", "content"]);
        let old = crate::old_name();
        for name in [json!(format!("{old}-portal-devices")), json!(format!("{old}-computer")), json!(old), json!(""), Value::Null] {
            let r = handle("skillContent", &json!({ "name": name })).unwrap();
            assert_eq!(r["ok"], false);
            assert_eq!(r["result"]["reason"], "unsupported");
        }
        assert_eq!(handle("skillContent", &Value::Null).unwrap()["ok"], false);
    }

    #[test]
    fn first_run_installs_defaults_updates_ours_keeps_edited() {
        let pr = Profile::new();
        let all: Vec<String> = BASES.iter().flat_map(|b| ["orkestri", "orkestri-manager"].map(|n| p(pr.file(b, n)))).collect();
        assert_eq!(pr.run(None).unwrap(), json!({ "written": all, "removed": [], "kept": [], "skipped": [] }));
        assert_eq!(fs::read_to_string(&all[0]).unwrap(), skills("orkestri").unwrap()[0].1);
        assert_eq!(pr.manifest()["bases"], json!(BASES));
        assert_eq!(pr.manifest()["files"].as_object().unwrap().keys().collect::<Vec<_>>(), [".claude/skills/orkestri/SKILL.md", ".claude/skills/orkestri-manager/SKILL.md", ".agents/skills/orkestri/SKILL.md", ".agents/skills/orkestri-manager/SKILL.md", ".codex/skills/orkestri/SKILL.md", ".codex/skills/orkestri-manager/SKILL.md"]);
        assert_eq!(fs::read_dir(&pr.profile).unwrap().count(), 1);
        assert_eq!(pr.run(None).unwrap(), json!({ "written": [], "removed": [], "kept": [], "skipped": [] }));
        let mut recorded = pr.manifest();
        fs::write(&all[0], "our older text").unwrap();
        recorded["files"][".claude/skills/orkestri/SKILL.md"] = json!(sha256_hex(b"our older text"));
        fs::write(pr.home.join(MANIFEST), recorded.to_string()).unwrap();
        fs::write(&all[1], "edited by the user").unwrap();
        assert_eq!(pr.run(None).unwrap(), json!({ "written": [all[0]], "removed": [], "kept": [all[1]], "skipped": [] }));
        assert_eq!(fs::read_to_string(&all[1]).unwrap(), "edited by the user");
        assert!(pr.manifest()["files"].get(".claude/skills/orkestri-manager/SKILL.md").is_none());
    }

    #[test]
    fn base_turned_off_loses_only_our_unchanged_files() {
        let pr = Profile::new();
        pr.run(None).unwrap();
        let vendor = pr.file(".agents/skills", &crate::old_name());
        put(&vendor, "vendor skill");
        fs::write(pr.file(".agents/skills", "orkestri-manager"), "edited by the user").unwrap();
        let off = pr.run(Some(Profile::rows(&[".claude/skills", ".codex/skills", ".hermes/skills"]))).unwrap();
        assert_eq!(paths(&off["removed"]), [p(pr.file(".agents/skills", "orkestri"))]);
        assert_eq!(paths(&off["written"]), [p(pr.file(".hermes/skills", "orkestri")), p(pr.file(".hermes/skills", "orkestri-manager"))]);
        let mut left: Vec<String> = fs::read_dir(pr.home.join(".agents\\skills")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, [crate::old_name(), "orkestri-manager".into()]);
        assert_eq!(fs::read_to_string(&vendor).unwrap(), "vendor skill");
        assert_eq!(pr.manifest()["bases"], json!([".claude/skills", ".codex/skills", ".hermes/skills"]));
        assert_eq!(pr.run(None).unwrap()["written"], json!([]));
        assert!(!pr.file(".agents/skills", "orkestri").exists());
        let on = pr.run(Some(Profile::rows(&[".claude/skills", ".agents/skills", ".codex/skills", ".hermes/skills"]))).unwrap();
        assert_eq!((paths(&on["written"]), paths(&on["kept"])), (vec![p(pr.file(".agents/skills", "orkestri"))], vec![p(pr.file(".agents/skills", "orkestri-manager"))]));
        let none = pr.run(Some(Profile::rows(&[]))).unwrap();
        assert_eq!(none["removed"].as_array().unwrap().len(), 7);
        assert_eq!(pr.manifest(), json!({ "version": 1, "bases": [], "files": {} }));
        assert_eq!(fs::read_to_string(&vendor).unwrap(), "vendor skill");
    }

    #[test]
    fn nothing_written_or_removed_outside_the_home() {
        let pr = Profile::new();
        let ours = skills("orkestri").unwrap()[0].1.clone();
        put(&pr.outside.join("linked\\orkestri\\SKILL.md"), &ours);
        junction(&pr.home.join(".linked"), &pr.outside.join("linked"));
        let row = |b: &str| json!({ "path": b, "enabled": true });
        let r = pr.run(Some(json!([row(&p(pr.outside.clone())), row("..\\..\\outside"), row(".claude/../../x"), row("."), row(".linked"), row(".linked/deeper"), row(".claude/skills")]))).unwrap();
        assert_eq!(paths(&r["written"]), [p(pr.file(".claude/skills", "orkestri")), p(pr.file(".claude/skills", "orkestri-manager"))]);
        let reasons: Vec<&str> = r["skipped"].as_array().unwrap().iter().map(|e| e["reason"].as_str().unwrap()).collect();
        assert_eq!(reasons, [["outside the profile home"; 4].as_slice(), &["reached through a link"; 4]].concat());
        assert_eq!(fs::read_dir(&pr.outside).unwrap().count(), 1);
        assert_eq!(fs::read_dir(pr.outside.join("linked")).unwrap().count(), 1);
        let mut recorded = pr.manifest();
        recorded["files"][".linked/orkestri/SKILL.md"] = json!(sha256_hex(ours.as_bytes()));
        fs::write(pr.home.join(MANIFEST), recorded.to_string()).unwrap();
        assert_eq!(pr.run(Some(json!([{ "path": ".claude/skills", "enabled": false }]))).unwrap()["removed"].as_array().unwrap().len(), 2);
        assert!(pr.outside.join("linked\\orkestri\\SKILL.md").exists());
        fs::remove_dir_all(pr.home.join(".orkestri")).unwrap();
        junction(&pr.home.join(".orkestri"), &pr.outside);
        assert!(pr.run(None).unwrap_err().contains("manifest path goes through a link"));
        assert_eq!(fs::read_dir(&pr.outside).unwrap().count(), 1);
        fs::remove_dir(pr.home.join(".orkestri")).unwrap();
        fs::remove_dir(pr.home.join(".linked")).unwrap();
    }

    #[test]
    fn forged_manifest_cannot_remove_foreign_files() {
        let pr = Profile::new();
        let (vendor, stray, other) = (pr.file(".claude/skills", &crate::old_name()), pr.outside.join("orkestri\\SKILL.md"), pr.home.join("notes\\orkestri\\README.md"));
        for f in [&vendor, &stray, &other] { put(f, "keep me"); }
        let hash = sha256_hex(b"keep me");
        put(&pr.home.join(MANIFEST), &json!({ "version": 1, "bases": [".claude/skills"], "files": { format!(".claude/skills/{}/SKILL.md", crate::old_name()): hash, "../../outside/orkestri/SKILL.md": hash,
            p(stray.clone()).replace('\\', "/"): hash, "notes/orkestri/README.md": hash, "orkestri/SKILL.md": hash } }).to_string());
        assert_eq!(pr.run(Some(Profile::rows(&[]))).unwrap()["removed"], json!([]));
        for f in [&vendor, &stray, &other] { assert_eq!(fs::read_to_string(f).unwrap(), "keep me"); }
        fs::write(pr.home.join(MANIFEST), "{ not json").unwrap();
        assert_eq!(pr.run(Some(Profile::rows(&[".claude/skills"]))).unwrap()["removed"], json!([]));
        assert_eq!(pr.manifest()["files"].as_object().unwrap().keys().collect::<Vec<_>>(), [".claude/skills/orkestri/SKILL.md", ".claude/skills/orkestri-manager/SKILL.md"]);
    }

    #[test]
    fn refusals_and_empty_row_list_never_uninstalls() {
        let pr = Profile::new();
        assert!(sync(None, Some(&pr.home), None).unwrap_err().contains("ORKESTRI_PROFILE is not set"));
        assert!(sync(Some(&pr.profile), None, None).unwrap_err().contains("Not a Orkestri profile"));
        assert!(sync(Some(&pr.profile), Some(&pr.profile), None).unwrap_err().contains("Not a Orkestri profile"));
        assert!(sync(Some(Path::new("relative")), Some(&pr.home), None).unwrap_err().contains("ORKESTRI_PROFILE is not set"));
        for rows in [json!({}), json!("x"), json!([null]), json!([{ "path": 1, "enabled": true }]), json!([{ "path": ".claude/skills" }])] { assert_eq!(pr.run(Some(rows)).unwrap_err(), "Invalid skill bases"); }
        assert_eq!(fs::read_dir(&pr.home).unwrap().count(), 0);
        pr.run(None).unwrap();
        assert_eq!(pr.run(Some(json!([]))).unwrap()["refused"], "empty skill base list");
        assert!(pr.file(".claude/skills", "orkestri").exists());
    }

    #[test]
    fn stale_lock_is_taken_over_and_a_live_one_gives_up() {
        let pr = Profile::new();
        let lock = pr.home.join(".orkestri\\skills.lock");
        fs::create_dir_all(&lock).unwrap();
        assert_eq!(pr.run(None).unwrap_err(), "Skill sync is busy");
        assert!(!pr.file(".claude/skills", "orkestri").exists());
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS opens a directory handle.
        fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(&lock).unwrap().set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        assert_eq!(pr.run(None).unwrap()["written"].as_array().unwrap().len(), 6);
        assert!(!lock.exists());
    }

    // BUGS #63 (owner, 2026-11-19): the manual of each enabled extension that works with the agents reaches their skill;
    // a disabled one, one that does not work with them, or a manual outside its folder does not; the skill follows.
    #[test]
    fn enabled_extension_manuals_are_appended_to_the_skill() {
        let pr = Profile::new();
        let ext = |id: &str, agents: Value| {
            let dir = pr.profile.join("extensions").join(id);
            put(&dir.join("orkestri-extension.json"), &json!({ "id": id, "name": format!("Name {id}"), "agents": agents }).to_string());
            put(&dir.join("AGENTS.md"), &format!("use {id}\n"));
        };
        ext("a.code", json!({ "manual": "AGENTS.md" }));
        ext("b.off", json!({ "manual": "AGENTS.md" }));
        ext("c.none", json!(false));
        ext("d.out", json!({ "manual": "../a.code/AGENTS.md" }));
        put(&pr.profile.join("extensions").join("state.json"), &json!({ "disabled": ["b.off"] }).to_string());
        let manuals = extension_manuals(&pr.profile);
        assert!(manuals.starts_with("\n## Extensions you can use\n\nWhen one of these fits") && manuals.ends_with("\n\n### Name a.code (a.code)\n\nuse a.code\n"), "{manuals}");
        pr.run(None).unwrap();
        let skill = fs::read_to_string(pr.file(".claude/skills", "orkestri")).unwrap();
        assert!(skill.starts_with(&skills("orkestri").unwrap()[0].1) && skill.ends_with("use a.code\n"));
        put(&pr.profile.join("extensions").join("state.json"), &json!({ "disabled": ["a.code", "b.off"] }).to_string());
        assert_eq!(pr.run(None).unwrap()["written"].as_array().unwrap().len(), 3, "every base follows");
        assert_eq!(fs::read_to_string(pr.file(".claude/skills", "orkestri")).unwrap(), skills("orkestri").unwrap()[0].1);
    }
}
