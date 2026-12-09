//! Own (BUGS #138): terminals of a workspace that runs in a WSL distribution (`wslConfig`). The terminal is
//! `wsl.exe -d <distro> --cd <linux dir>` (the distro's default shell, as a login shell); the variables of the `orkestri`
//! command reach it through WSLENV, and the name `orkestri` is a tiny script in the distro that runs the Windows
//! command (`/usr/local/bin`: on the search path of every shell, login or not, whatever the profile does with PATH).
use ork_os::NoWindow;
use std::process::Command;


/// The distributions `wsl.exe -l -q` lists (its output is UTF-16), without Docker Desktop's own.
pub fn parse_distros(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units).lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\0').to_owned())
        .filter(|d| !d.is_empty() && !d.to_ascii_lowercase().starts_with("docker-desktop")).collect()
}

/// The distributions installed here; none when WSL is not (or `wsl.exe` fails).
pub fn distros() -> Vec<String> {
    match Command::new("wsl.exe").args(["-l", "-q"]).no_window().output() {
        Ok(out) if out.status.success() => parse_distros(&out.stdout),
        _ => vec![],
    }
}

/// Where a terminal runs: its own place when it does not follow its workspace's (`inheritsWorkspaceEnvironment: false`:
/// its `wslConfig`, or this computer when that is null), else its workspace's `wslConfig`. Some((distro, user)) for a
/// WSL distribution, None for this computer.
pub fn place(workspace: &serde_json::Value, terminal: &serde_json::Value) -> Option<(String, Option<String>)> {
    let config = if terminal["inheritsWorkspaceEnvironment"] == false { &terminal["wslConfig"] } else { &workspace["wslConfig"] };
    let text = |k: &str| config[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    Some((text("distribution")?, text("user")))
}

/// A folder as `wsl --cd` takes it: `C:\x` is `/mnt/c/x`, `\\wsl$\<distro>\p` and `\\wsl.localhost\<distro>\p` are `/p`;
/// `~` and Linux paths stay. ponytail: drives under the default `/mnt` only (a wsl.conf `root` elsewhere is not read).
pub fn linux_dir(dir: &str, distro: &str) -> String {
    let dir = dir.trim();
    let lower = dir.to_ascii_lowercase();
    for prefix in ["\\\\wsl$\\", "\\\\wsl.localhost\\"] {
        if let Some(rest) = lower.strip_prefix(prefix) && rest.split('\\').next() == Some(distro.to_ascii_lowercase().as_str()) {
            let path = dir[prefix.len() + distro.len()..].replace('\\', "/");
            return if path.is_empty() { "/".into() } else { path };
        }
    }
    let bytes = dir.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let rest = dir[2..].replace('\\', "/");
        return format!("/mnt/{}{}", (bytes[0] as char).to_ascii_lowercase(), rest.trim_end_matches('/'));
    }
    dir.to_owned()
}

/// The arguments of `wsl.exe` for a terminal in `distro`, as `user` when one is given, in `dir` (Linux).
pub fn args(distro: &str, user: Option<&str>, dir: &str) -> Vec<String> {
    let mut args = vec!["-d".to_owned(), distro.to_owned()];
    if let Some(user) = user { args.extend(["-u".to_owned(), user.to_owned()]); }
    args.extend(["--cd".to_owned(), dir.to_owned()]);
    args
}

/// WSLENV: the terminal's own variables go into the distro and back to the Windows `orkestri.exe` it runs (no flag:
/// both ways, as they are); ORKESTRI_CLI as a path (/p); WSL_DISTRO_NAME back to Windows only (/w), so the command
/// knows where a Linux path it is given lives. What the person's WSLENV already had stays first.
pub fn wslenv(existing: Option<&str>) -> String {
    let ours = "ORKESTRI_PIPE:ORKESTRI_TERMINAL_ID:ORKESTRI_WORKSPACE_ID:ORKESTRI_CLI/p:WSL_DISTRO_NAME/w";
    match existing.map(|e| e.trim_matches(':')).filter(|e| !e.is_empty()) { Some(e) => format!("{e}:{ours}"), None => ours.to_owned() }
}

/// Own (BUGS #285): the distro a local terminal runs by itself: its shell is `wsl.exe`, or its command starts with
/// `wsl` (as Maestri's terminals did); the one named by `-d`/`--distribution`, else the default (listed first).
pub fn runs_wsl(shell: &str, command: Option<&str>) -> Option<String> {
    let is_wsl = |w: &str| w.trim_matches('"').rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case("wsl") || n.eq_ignore_ascii_case("wsl.exe"));
    let words: Vec<&str> = command.unwrap_or_default().split_whitespace().collect();
    if !is_wsl(shell) && !words.first().is_some_and(|w| is_wsl(w)) {
        return None;
    }
    let named = words.windows(2).find(|w| w[0] == "-d" || w[0] == "--distribution").map(|w| w[1].trim_matches('"').to_owned());
    named.or_else(|| distros().into_iter().next())
}

/// The `orkestri` of the distros: the Windows command the terminal names, with every argument.
pub const SHIM: &str = "#!/bin/sh\n# Orkestri: the orkestri command of its WSL terminals (written by the app).\n[ -n \"$ORKESTRI_CLI\" ] || { echo 'Run this command inside a Orkestri terminal' >&2; exit 1; }\nexec \"$ORKESTRI_CLI\" \"$@\"";

/// Writes the script as /usr/local/bin/orkestri in `distro` (as root, which WSL allows), unless it is there already or
/// that name is someone else's program. Once per distro and run of the app.
pub fn install_shim(distro: &str) {
    static DONE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    if DONE.lock().unwrap().iter().any(|d| d == distro) { return; }
    let script = r#"f=/usr/local/bin/orkestri; [ "$(cat "$f" 2>/dev/null)" = "$1" ] && exit 0; [ -e "$f" ] && ! grep -q ORKESTRI_CLI "$f" && exit 0; mkdir -p /usr/local/bin && printf '%s\n' "$1" > "$f" && chmod 755 "$f""#;
    match Command::new("wsl.exe").args(["-d", distro, "-u", "root", "--exec", "sh", "-c", script, "sh", SHIM]).no_window().output() {
        Ok(out) if out.status.success() => DONE.lock().unwrap().push(distro.to_owned()),
        Ok(out) => eprintln!("orkestri command not installed in {distro}: {}", String::from_utf8_lossy(&out.stderr).trim()),
        Err(e) => eprintln!("orkestri command not installed in {distro}: {e}"),
    }
}

/// Own (BUGS #285): Orkestri's skills in the distro's own home (`~/.claude/skills`, `~/.codex/skills`), as its default
/// user: an agent in WSL reads that home, not the profile's, and found only Maestri's there. Once per distro and run.
pub fn install_skills(distro: &str, skills: &[(&str, String)]) {
    use std::io::Write;
    static DONE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    if DONE.lock().unwrap().iter().any(|d| d == distro) { return; }
    let script = r#"mkdir -p "$HOME/.claude/skills/$1" "$HOME/.codex/skills/$1" && tee "$HOME/.claude/skills/$1/SKILL.md" > "$HOME/.codex/skills/$1/SKILL.md""#;
    for (name, text) in skills {
        let child = Command::new("wsl.exe").args(["-d", distro, "--exec", "sh", "-c", script, "sh", name])
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).no_window().spawn();
        let ok = child.and_then(|mut c| { c.stdin.take().map(|mut i| i.write_all(text.as_bytes())); c.wait_with_output() }).is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("orkestri skills not installed in {distro}");
            return;
        }
    }
    DONE.lock().unwrap().push(distro.to_owned());
}

/// Own (a friend's report 2026-11-29: Claude Code in WSL never came back after a restart): the conversation of the
/// Claude Code that runs in `distro` for terminal `terminal_id`. Its `~/.claude/sessions/<pid>.json` names a Linux pid,
/// which Windows' process table does not have: the process whose environment holds the terminal's id is the one (WSLENV
/// hands ORKESTRI_TERMINAL_ID in), and only a conversation with its transcript is answered.
pub fn claude_session(distro: &str, user: Option<&str>, terminal_id: &str) -> Option<String> {
    let (_, path) = claude_transcript(distro, user, terminal_id)?;
    path.rsplit('\\').next()?.strip_suffix(".jsonl").map(str::to_owned)
}

/// Own (owner report 2026-12-08, BUGS #532: a Claude Code installed in the distro left the tasks tab, the chat and the
/// meter empty): that Claude Code's Linux pid and its transcript, as Windows reads it (`\\wsl$\<distro>\…`).
pub fn claude_transcript(distro: &str, user: Option<&str>, terminal_id: &str) -> Option<(u32, String)> {
    const SCRIPT: &str = r#"for f in "$HOME"/.claude/sessions/*.json; do p=${f##*/}; p=${p%.json}; tr '\0' '\n' < /proc/$p/environ 2>/dev/null | grep -qx "ORKESTRI_TERMINAL_ID=$1" || continue; id=$(sed -n 's/.*"sessionId" *: *"\([^"]*\)".*/\1/p' "$f"); [ -n "$id" ] || continue; for t in "$HOME"/.claude/projects/*/"$id.jsonl"; do [ -f "$t" ] && echo "$p $t" && exit 0; done; done"#;
    let mut args = vec!["-d", distro];
    if let Some(user) = user { args.extend(["-u", user]); }
    args.extend(["--exec", "sh", "-c", SCRIPT, "sh", terminal_id]);
    let out = Command::new("wsl.exe").args(args).no_window().output().ok()?;
    found(distro, &String::from_utf8_lossy(&out.stdout))
}

/// The script's answer, `<pid> <Linux path of the transcript>`, as (pid, the path Windows opens).
fn found(distro: &str, said: &str) -> Option<(u32, String)> {
    let (pid, path) = said.trim().split_once(' ')?;
    let id = path.rsplit('/').next()?.strip_suffix(".jsonl")?;
    if !path.starts_with('/') || id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None; }
    Some((pid.parse().ok()?, format!(r"\\wsl$\{distro}{}", path.replace('/', "\\"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distros_are_read_from_utf16_without_docker_desktops_own() {
        let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        assert_eq!(parse_distros(&utf16("\u{feff}Ubuntu-24.04\r\ndocker-desktop\r\ndocker-desktop-data\r\nDebian\r\n\r\n")), ["Ubuntu-24.04", "Debian"]);
        assert_eq!(parse_distros(&utf16("docker\r\n")), ["docker"], "a distro named docker is the person's own");
        assert!(parse_distros(b"").is_empty());
    }

    #[test]
    fn a_terminal_runs_where_its_workspace_does_unless_it_says_otherwise() {
        use serde_json::json;
        let wsl = json!({ "wslConfig": { "distribution": "Ubuntu", "user": "dev" } });
        let local = json!({ "wslConfig": null });
        assert_eq!(place(&wsl, &json!({})), Some(("Ubuntu".into(), Some("dev".into()))));
        assert_eq!(place(&wsl, &json!({ "inheritsWorkspaceEnvironment": true, "wslConfig": { "distribution": "Debian" } })), Some(("Ubuntu".into(), Some("dev".into()))));
        assert_eq!(place(&wsl, &json!({ "inheritsWorkspaceEnvironment": false, "wslConfig": null })), None, "a Local terminal in a WSL workspace");
        assert_eq!(place(&local, &json!({ "inheritsWorkspaceEnvironment": false, "wslConfig": { "distribution": "Debian" } })), Some(("Debian".into(), None)));
        assert_eq!(place(&local, &json!({})), None);
        assert_eq!(place(&json!({}), &json!({})), None, "a workspace of before has no wslConfig");
    }

    #[test]
    fn folders_become_what_wsl_cd_takes() {
        assert_eq!(linux_dir(r"C:\work\my proj", "Ubuntu"), "/mnt/c/work/my proj");
        assert_eq!(linux_dir(r"D:\", "Ubuntu"), "/mnt/d");
        assert_eq!(linux_dir("e:/x/y/", "Ubuntu"), "/mnt/e/x/y");
        assert_eq!(linux_dir(r"\\wsl$\Ubuntu\home\a\proj", "Ubuntu"), "/home/a/proj");
        assert_eq!(linux_dir(r"\\wsl.localhost\ubuntu\home\a", "Ubuntu"), "/home/a");
        assert_eq!(linux_dir(r"\\wsl.localhost\Ubuntu", "Ubuntu"), "/");
        assert_eq!(linux_dir(r"\\wsl.localhost\Other\home", "Ubuntu"), r"\\wsl.localhost\Other\home", "another distro's folder is left to wsl");
        for kept in ["~", "~/proj", "/home/a/proj"] { assert_eq!(linux_dir(kept, "Ubuntu"), kept); }
    }

    // BUGS #285: a Maestri terminal runs WSL by its shell or its command.
    #[test]
    fn a_local_terminal_that_runs_wsl_is_seen() {
        assert_eq!(runs_wsl(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", Some("claude")), None);
        assert_eq!(runs_wsl("powershell.exe", Some("wsl -d Ubuntu-24.04 -- claude")), Some("Ubuntu-24.04".into()));
        assert_eq!(runs_wsl("powershell.exe", Some("wsl.exe --distribution \"Debian\" claude")), Some("Debian".into()));
        assert_eq!(runs_wsl(r"C:\Windows\System32\wsl.exe", Some("-d Arch")), Some("Arch".into()));
    }

    // BUGS #532: the Claude Code of a WSL terminal, as the distro's script names it.
    #[test]
    fn a_claude_in_the_distro_is_read_from_windows() {
        let said = "4321 /home/dev/.claude/projects/-home-dev-my-app/0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab.jsonl\n";
        assert_eq!(found("Ubuntu-24.04", said), Some((4321, r"\\wsl$\Ubuntu-24.04\home\dev\.claude\projects\-home-dev-my-app\0b7f3c2e-1a2b-4c3d-9e8f-0123456789ab.jsonl".into())));
        assert_eq!(found("Ubuntu", ""), None);
        assert_eq!(found("Ubuntu", "12 /home/a/.claude/projects/x/notes.txt"), None);
        assert_eq!(found("Ubuntu", "x /home/a/.claude/projects/x/a1.jsonl"), None);
    }

    #[test]
    fn the_launch_line_and_wslenv() {
        assert_eq!(args("Ubuntu", None, "/mnt/c/x"), ["-d", "Ubuntu", "--cd", "/mnt/c/x"]);
        assert_eq!(args("Ubuntu", Some("dev"), "~"), ["-d", "Ubuntu", "-u", "dev", "--cd", "~"]);
        assert_eq!(crate::conpty::command_line(r"C:\Windows\system32\wsl.exe", &args("My Distro", None, "/mnt/c/a b")), r#"C:\Windows\system32\wsl.exe -d "My Distro" --cd "/mnt/c/a b""#);
        let ours = "ORKESTRI_PIPE:ORKESTRI_TERMINAL_ID:ORKESTRI_WORKSPACE_ID:ORKESTRI_CLI/p:WSL_DISTRO_NAME/w";
        assert_eq!(wslenv(None), ours);
        assert_eq!(wslenv(Some("")), ours);
        assert_eq!(wslenv(Some("GOPATH/l:")), format!("GOPATH/l:{ours}"));
    }
}
