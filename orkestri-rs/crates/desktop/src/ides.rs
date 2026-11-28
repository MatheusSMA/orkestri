//! Port of desktop/ides.cjs: Abrir no IDE and Escolher IDE. A fixed list of six; one is "installed" when its launcher is
//! found, on PATH by its command name or at its usual install places. The IDE is started on the folder of the
//! workspace with an argument list, never through a command line built from text: a batch launcher of the Visual
//! Studio Code family is READ, and the program it names is started directly.
use crate::*;

struct Ide {
    id: &'static str,
    name: &'static str,
    label: &'static str,
    commands: &'static [&'static str],
    places: &'static [&'static str],
}
const IDES: [Ide; 6] = [
    Ide { id: "vscode", name: "Visual Studio Code", label: "VS Code", commands: &["code"], places: &["Microsoft VS Code\\bin\\code.cmd"] },
    Ide { id: "vscodeInsiders", name: "VS Code Insiders", label: "VS Code Insiders", commands: &["code-insiders"], places: &["Microsoft VS Code Insiders\\bin\\code-insiders.cmd"] },
    Ide { id: "cursor", name: "Cursor", label: "Cursor", commands: &["cursor"], places: &["cursor\\resources\\app\\bin\\cursor.cmd"] },
    Ide { id: "zed", name: "Zed", label: "Zed", commands: &["zed"], places: &["Zed\\bin\\zed.exe", "Zed\\zed.exe"] },
    Ide { id: "antigravity", name: "Antigravity", label: "Antigravity", commands: &["antigravity-ide", "antigravity"], places: &["Antigravity\\bin\\antigravity.cmd"] },
    Ide { id: "xcode", name: "Xcode", label: "Xcode", commands: &[], places: &[] }, // never found on Windows; listed because the reference lists it
];

fn fail(code: &str, detail: impl AsRef<str>) -> StoreError {
    refuse("Orkestri IDE", code, detail)
}
fn var(env: &[(String, String)], name: &str) -> Option<String> {
    env.iter().find(|(k, _)| k == name).or_else(|| env.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))).map(|(_, v)| v.clone())
}
fn launcher_of(ide: &Ide, env: &[(String, String)]) -> Option<PathBuf> {
    let folders: Vec<String> = var(env, "PATH").unwrap_or_default().split(';').filter(|f| !f.is_empty() && absolute(f)).map(str::to_string).collect();
    let mut suffixes: Vec<String> = var(env, "PATHEXT").unwrap_or_default().split(';').filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
    for s in [".exe", ".cmd", ".bat"] {
        if !suffixes.iter().any(|x| x == s) {
            suffixes.push(s.into());
        }
    }
    for command in ide.commands {
        for folder in &folders {
            for suffix in &suffixes {
                let file = Path::new(folder).join(format!("{command}{suffix}"));
                if is_file(&file) {
                    return Some(file);
                }
            }
        }
    }
    let bases = [var(env, "LOCALAPPDATA").map(|l| Path::new(&l).join("Programs")), var(env, "ProgramFiles").map(PathBuf::from)];
    bases.into_iter().flatten().flat_map(|b| ide.places.iter().map(move |p| b.join(p))).find(|f| is_file(f))
}
// `/"%~dp0([^"\r\n]+\.exe)"\s+"%~dp0([^"\r\n]+\.js)"\s+%\*/i`: the program and the cli.js of a batch launcher.
fn batch_targets(text: &str) -> Option<(String, String)> {
    let quoted = |s: &str, ext: &str| -> Option<(String, usize)> {
        let rest = s.strip_prefix("\"%~dp0").or_else(|| s.get(..6).filter(|p| p.eq_ignore_ascii_case("\"%~dp0")).map(|_| &s[6..]))?;
        let end = rest.find(['"', '\r', '\n'])?;
        let inner = &rest[..end];
        (rest.as_bytes()[end] == b'"' && !inner.is_empty() && inner.to_lowercase().ends_with(ext)).then(|| (inner.to_string(), 6 + end + 1))
    };
    let spaces = |s: &str| s.len() - s.trim_start().len();
    for (at, _) in text.match_indices('"') {
        let s = &text[at..];
        let Some((program, used)) = quoted(s, ".exe") else { continue };
        let s = &s[used..];
        let gap = spaces(s);
        if gap == 0 {
            continue;
        }
        let Some((script, used)) = quoted(&s[gap..], ".js") else { continue };
        let s = &s[gap + used..];
        let gap = spaces(s);
        if gap > 0 && s[gap..].starts_with("%*") {
            return Some((program, script));
        }
    }
    None
}
// What to start for a launcher and a folder: (program, arguments, extra environment).
fn command(launcher: &Path, folder: &str) -> Option<(PathBuf, Vec<String>, Vec<(String, String)>)> {
    if launcher.to_string_lossy().to_lowercase().ends_with(".exe") {
        return Some((launcher.to_path_buf(), vec![folder.into()], vec![]));
    }
    let text = std::fs::read_to_string(launcher).ok()?;
    let (program, script) = batch_targets(&text)?;
    if !text.to_lowercase().contains("electron_run_as_node=1") {
        return None;
    }
    let home = launcher.parent()?;
    let (program, script) = (resolve(&home.join(program)), resolve(&home.join(script)));
    // Both belong to the install the launcher is part of: at most three folders above it.
    let top = resolve(&home.join("..").join("..").join(".."));
    let inside = |f: &Path| below(&top, f).is_some_and(|parts| !parts.is_empty());
    if !inside(&program) || !inside(&script) || !is_file(&program) || !is_file(&script) {
        return None;
    }
    Some((program, vec![script.to_string_lossy().into(), folder.into()], vec![("ELECTRON_RUN_AS_NODE".into(), "1".into())]))
}

impl Inner {
    fn ides(&self) -> Vec<(&'static Ide, bool)> {
        let env = (self.o.env)();
        IDES.iter().map(|ide| (ide, launcher_of(ide, &env).is_some())).collect()
    }
    /// The one the button opens: the last one chosen when it is still there, otherwise Visual Studio Code.
    pub(crate) fn ide_current(&self) -> String {
        let last = self.root.preferences_get().ok().and_then(|p| p.get("lastSelectedIDE").cloned()).unwrap_or(Value::Null);
        self.ides().into_iter().find(|(ide, installed)| last == ide.id && *installed).map_or("vscode".into(), |(ide, _)| ide.id.into())
    }
    pub(crate) fn ide_list(&self) -> R<Value> {
        let all = self.ides();
        let current = self.ide_current();
        let (ide, installed) = all.iter().find(|(ide, _)| ide.id == current).unwrap();
        Ok(json!({ "ides": all.iter().filter(|(_, i)| *i).map(|(ide, i)| json!({ "id": ide.id, "name": ide.name, "label": ide.label, "installed": i })).collect::<Vec<_>>(),
            "current": { "id": current, "label": ide.label, "installed": installed } }))
    }
    pub(crate) fn ide_open(&mut self, workspace_id: &str, ide_id: &str) -> R<Value> {
        let ide = IDES.iter().find(|i| i.id == ide_id).ok_or_else(|| fail("unknown-ide", ide_id))?;
        let launcher = launcher_of(ide, &(self.o.env)());
        let folder = self.ws.get(workspace_id)?["workspace"]["workingDirectory"].clone();
        let folder = folder.as_str().filter(|f| !f.trim().is_empty()).ok_or_else(|| fail("no-folder", ide.name))?; // nothing is started, as observed
        let launcher = launcher.ok_or_else(|| fail("not-installed", ide.name))?;
        let (program, args, extra) = command(&launcher, folder).ok_or_else(|| fail("unsupported-launcher", ide.name))?;
        // A folder that is gone is passed as it is, as observed: the IDE says what it thinks of it.
        (self.o.spawn)(&program, &args, &extra).map_err(foreign)?;
        Ok(json!({ "id": ide.id, "name": ide.name }))
    }
    /// The chooser: that one is opened at once and remembered, as observed.
    pub(crate) fn ide_choose(&mut self, g: &str, workspace_id: &str, ide_id: &str) -> R<Value> {
        self.ws.assert_current(workspace_id, g)?;
        let opened = self.ide_open(workspace_id, ide_id)?;
        self.root.preferences_set(json!({ "lastSelectedIDE": opened["id"] }))?;
        self.ws.set_preferred_ide(workspace_id, st(&opened["name"]))?;
        Ok(opened)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use std::sync::{Arc, Mutex};

    const FOLDER: &str = "C:\\work\\meu projeto & %PATH%";
    type Started = Arc<Mutex<Vec<(PathBuf, Vec<String>, Vec<(String, String)>)>>>;
    struct Wd {
        tmp: Tmp,
        i: Inner,
        bin: PathBuf,
        local: PathBuf,
        started: Started,
    }
    fn world() -> Wd {
        let tmp = Tmp::new("ork-ides-");
        let (bin, local) = (tmp.join("bin"), tmp.join("local"));
        std::fs::create_dir_all(&bin).unwrap();
        let (mut i, _) = open(&tmp, options("a"));
        let mut n = 0;
        i.ws.new_id = Box::new(move || { n += 1; ["W", "OTHER", "EMPTY"][n - 1].into() });
        create_workspace(&mut i, FOLDER);
        create_workspace(&mut i, FOLDER);
        create_workspace(&mut i, "");
        let env = vec![("PATH".to_string(), format!("relative;{}", bin.display())), ("PATHEXT".into(), ".COM;.EXE".into()), ("LOCALAPPDATA".into(), local.to_string_lossy().into()), ("ProgramFiles".into(), tmp.join("pf").to_string_lossy().into())];
        i.o.env = Box::new(move || env.clone());
        let started: Started = Default::default();
        let s = started.clone();
        i.o.spawn = Box::new(move |f, a, e| { s.lock().unwrap().push((f.to_path_buf(), a.to_vec(), e.to_vec())); Ok(()) });
        Wd { tmp, i, bin, local, started }
    }
    // An install of the Visual Studio Code family: bin\<name>.cmd beside the program and its cli.js.
    fn install(base: &Path, name: &str, program: &str, shim: Option<&str>) -> PathBuf {
        write(base.join(program), "");
        write(base.join("resources/app/out/cli.js"), "");
        let text = shim.map(str::to_string).unwrap_or(format!("@echo off\r\nsetlocal\r\nset ELECTRON_RUN_AS_NODE=1\r\n\"%~dp0..\\{program}\" \"%~dp0..\\resources\\app\\out\\cli.js\" %*\r\n"));
        write(base.join("bin").join(format!("{name}.cmd")), text);
        base.to_path_buf()
    }
    fn choose(w: &mut Wd, id: &str) -> R<Value> {
        call(&mut w.i, "ide.choose", json!(["W", id]))
    }
    fn prefs(w: &Wd) -> Value {
        w.i.root.preferences.get().unwrap().get("lastSelectedIDE").cloned().unwrap_or(Value::Null)
    }

    #[test]
    fn nothing_found_the_list_is_empty_and_visual_studio_code_is_the_one_named_not_installed() {
        let mut w = world();
        assert_eq!(ok(&mut w.i, "ide.list", json!([])), json!({ "ides": [], "current": { "id": "vscode", "label": "VS Code", "installed": false } }));
        assert_eq!(refused(call(&mut w.i, "ide.open", json!(["W"]))), "not-installed");
        assert!(w.started.lock().unwrap().is_empty());
    }

    #[test]
    fn an_ide_is_found_on_path_by_its_command_name_or_at_its_install_place_in_the_order_of_the_reference_and_xcode_never() {
        let mut w = world();
        write(w.bin.join("zed.exe"), "");
        write(w.bin.join("antigravity.bat"), "");
        write(w.bin.join("xcode.exe"), "");
        install(&w.local.join("Programs/Microsoft VS Code"), "code", "Code.exe", None);
        std::fs::create_dir(w.bin.join("cursor.exe")).unwrap();
        assert_eq!(ok(&mut w.i, "ide.list", json!([]))["ides"].as_array().unwrap().iter().map(|i| json!([i["id"], i["name"]])).collect::<Vec<_>>(),
            [json!(["vscode", "Visual Studio Code"]), json!(["zed", "Zed"]), json!(["antigravity", "Antigravity"])]);
    }

    #[test]
    fn a_program_launcher_is_started_on_the_folder_as_one_argument_detached_and_without_a_shell_whatever_the_folder_is_called() {
        let mut w = world();
        write(w.bin.join("zed.exe"), "");
        assert_eq!(choose(&mut w, "zed").unwrap(), json!({ "id": "zed", "name": "Zed" }));
        assert_eq!(w.started.lock().unwrap()[0], (w.bin.join("zed.exe"), vec![FOLDER.to_string()], vec![]));
        assert_eq!(prefs(&w), "zed");
        assert_eq!(file(&w.i, "W")["preferredIDE"], "Zed", "the id in the preferences, the display name in the workspace");
        assert_eq!(ok(&mut w.i, "ide.list", json!([]))["current"], json!({ "id": "zed", "label": "Zed", "installed": true }));
        ok(&mut w.i, "ide.open", json!(["OTHER"]));
        assert_eq!(w.started.lock().unwrap()[1].0, w.bin.join("zed.exe"), "the button opens the last one chosen, in any workspace");
    }

    #[test]
    fn a_batch_launcher_of_the_visual_studio_code_family_is_read_its_program_runs_its_cli_js_with_the_folder_never_cmd_exe() {
        let mut w = world();
        let home = install(&w.local.join(r"Programs\cursor\resources\app"), "cursor", "..\\..\\Cursor.exe", None);
        choose(&mut w, "cursor").unwrap();
        let (file, args, extra) = w.started.lock().unwrap()[0].clone();
        assert_eq!(file, resolve(&home.join("../../Cursor.exe")));
        assert_eq!(args, [home.join("resources\\app\\out\\cli.js").to_string_lossy().to_string(), FOLDER.into()]);
        assert_eq!(extra, [("ELECTRON_RUN_AS_NODE".to_string(), "1".to_string())]);
    }

    #[test]
    fn a_batch_launcher_of_another_shape_or_one_that_points_outside_its_install_is_not_started_and_nothing_is_remembered() {
        let mut w = world();
        write(w.bin.join("code.cmd"), "@echo off\r\nstart \"\" calc.exe %*\r\n");
        assert_eq!(refused(choose(&mut w, "vscode")), "unsupported-launcher");
        install(&w.local.join("Programs/Microsoft VS Code Insiders"), "code-insiders", "Code.exe",
            Some("set ELECTRON_RUN_AS_NODE=1\r\n\"%~dp0..\\..\\..\\..\\..\\Windows\\System32\\cmd.exe\" \"%~dp0..\\resources\\app\\out\\cli.js\" %*\r\n"));
        assert_eq!(refused(choose(&mut w, "vscodeInsiders")), "unsupported-launcher");
        assert!(w.started.lock().unwrap().is_empty());
        assert_eq!(prefs(&w), Value::Null);
        assert_eq!(file(&w.i, "W")["preferredIDE"], Value::Null);
    }

    #[test]
    fn no_folder_starts_nothing_an_unknown_ide_one_that_is_not_there_and_a_stale_workspace_are_refused() {
        let mut w = world();
        write(w.bin.join("zed.exe"), "");
        assert_eq!(refused(call(&mut w.i, "ide.choose", json!(["EMPTY", "zed"]))), "no-folder");
        assert_eq!(refused(choose(&mut w, "notepad")), "unknown-ide");
        assert_eq!(refused(choose(&mut w, "cursor")), "not-installed");
        assert_eq!(refused(w.i.call("ide.choose", vec![json!("W"), json!("zed")], Some("old".into()))), "stale");
        assert!(w.started.lock().unwrap().is_empty());
        assert_eq!(prefs(&w), Value::Null);
        let _ = &w.tmp;
    }
}
