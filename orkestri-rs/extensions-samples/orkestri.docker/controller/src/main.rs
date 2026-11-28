//! Docker in an Orkestri card (the package README): the controller of the Docker card, which Orkestri draws itself.
//!
//! `docker-panel stdio`: kept alive by Orkestri, one JSON line per op each way, `{ id, op, args }` → `{ id, ok, text |
//! error }`; each op answered on its own thread (a long `exec` does not hold the card's refresh). Every answer is a
//! `docker` command's: the card's ops answer JSON (`engine`, `containers`, `image-list`, `df`), the agents' ops text.
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type R<T> = Result<T, String>;

fn main() {
    if std::env::args().nth(1).as_deref() != Some("stdio") {
        eprintln!("Usage: docker-panel stdio (Orkestri's controller of the Docker card)");
        std::process::exit(1);
    }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let out = out.clone();
        std::thread::spawn(move || {
            let args: Vec<String> = v["args"].as_array().into_iter().flatten().map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_owned)).collect();
            let answer = match control(v["op"].as_str().unwrap_or_default(), &args) {
                Ok(text) => json!({ "id": v["id"], "ok": true, "text": text }),
                Err(e) => json!({ "id": v["id"], "ok": false, "error": e }),
            };
            let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
            let _ = writeln!(o, "{answer}").and_then(|_| o.flush());
        });
    }
    // stdin closed: Orkestri ended the card's controller.
}

// ---- docker --------------------------------------------------------------------------------------------------------

const NO_WINDOW: u32 = 0x0800_0000;

/// `docker <args>`: what it printed (with `merged`, stdout and stderr in the order written: logs, exec), or why it
/// failed; ended after `secs`. ponytail: the kill ends docker.exe only (an ssh context's ssh child ends by itself).
fn docker(args: &[&str], merged: bool, secs: u64) -> R<String> {
    let mut cmd = Command::new("docker");
    cmd.args(args).stdin(Stdio::null()).creation_flags(NO_WINDOW);
    // Orkestri points USERPROFILE and HOME at its own profile's home: docker would miss the person's `.docker` (their
    // context, a WSL or remote engine) and ssh their `.ssh` (Windows' ssh reads USERPROFILE, Git's HOME).
    if let Some(home) = real_profile() {
        cmd.env("USERPROFILE", &home).env("HOME", &home);
    }
    let mut joined = None;
    if merged {
        let (r, w) = std::io::pipe().map_err(|e| e.to_string())?;
        cmd.stdout(w.try_clone().map_err(|e| e.to_string())?).stderr(w);
        joined = Some(r);
    } else {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = cmd.spawn().map_err(|e| format!("the docker command was not found (install Docker): {e}"))?;
    // Its copies of the pipe's writing end, so the reader sees the end when docker ends.
    drop(cmd);
    let read = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || {
        let mut b = vec![];
        let _ = r.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    });
    let (out, err) = match joined {
        Some(r) => (read(Box::new(r)), None),
        None => (read(Box::new(child.stdout.take().unwrap())), Some(read(Box::new(child.stderr.take().unwrap())))),
    };
    let until = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() > until {
            let _ = child.kill();
            return Err(format!("docker {}: no answer in {secs} s", args[0]));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = out.join().unwrap_or_default();
    let err = err.map(|e| e.join().unwrap_or_default()).unwrap_or_default();
    if status.success() {
        return Ok(out);
    }
    let said = if err.trim().is_empty() { out.trim().to_owned() } else { err.trim().to_owned() };
    // The engine is off (Docker Desktop closed, the WSL machine stopped): said plainly, docker's own words after it.
    if !merged && ["Cannot connect to the Docker daemon", "failed to connect to the docker API", "error during connect"].iter().any(|w| said.contains(w)) {
        return Err(format!("Docker is not running ({said})"));
    }
    Err(if said.is_empty() { format!("docker {} failed ({status})", args[0]) } else { said })
}

/// The person's own Windows profile folder (the known folder, whatever the environment says).
fn real_profile() -> Option<String> {
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: *mut std::ffi::c_void, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(p: *mut std::ffi::c_void);
    }
    const PROFILE: Guid = Guid(0x5E6C858F, 0x0E22, 0x4760, [0x9A, 0xFE, 0xEA, 0x33, 0x17, 0xB6, 0x71, 0x73]);
    let mut p = std::ptr::null_mut();
    unsafe {
        if SHGetKnownFolderPath(&PROFILE, 0, std::ptr::null_mut(), &mut p) != 0 {
            return None;
        }
        let len = (0..).take_while(|&i| *p.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
        CoTaskMemFree(p.cast());
        Some(text)
    }
}

/// A container or project named by the person or an agent: never a flag of docker's.
fn target(s: Option<&String>, what: &str) -> R<String> {
    s.filter(|s| !s.is_empty() && s.len() <= 256 && !s.starts_with('-')).cloned().ok_or_else(|| format!("{what}?"))
}

/// One JSON value per line (docker's `--format '{{json .}}'`) as a JSON list.
fn list(text: &str) -> String {
    format!("[{}]", text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(","))
}

// ---- the ops -------------------------------------------------------------------------------------------------------

const OPS: &str = "ps, logs <container> [lines], start|stop|restart <container>, exec <container> <command…>, images, stats";

fn control(op: &str, a: &[String]) -> R<String> {
    let container = || target(a.first(), "container");
    match op {
        // The card's: JSON.
        "engine" => Ok(match docker(&["version", "--format", "{{.Server.Version}}"], false, 15) {
            Ok(v) => json!({ "ok": true, "version": v.trim(), "desktop": desktop().is_some() }),
            Err(e) => json!({ "ok": false, "error": e, "desktop": desktop().is_some() }),
        }
        .to_string()),
        "containers" => containers(),
        "image-list" => Ok(list(&docker(&["images", "--format", "{{json .}}"], false, 25)?)),
        "df" => Ok(list(&docker(&["system", "df", "--format", "{{json .}}"], false, 60)?)),
        "remove" => {
            let c = container()?;
            docker(&["rm", &c], false, 60)?;
            Ok(format!("removed {c}"))
        }
        "prune-images" => docker(&["image", "prune", "-f"], true, 300),
        // A compose project's containers, by its label: docker compose would need the project's files.
        "project" => {
            let (act, p) = (a.first().map_or("", String::as_str), target(a.get(1), "project")?);
            if !["start", "stop", "restart"].contains(&act) {
                return Err(format!("project {act:?}: start, stop or restart"));
            }
            let ids = docker(&["ps", "-aq", "--filter", &format!("label=com.docker.compose.project={p}")], false, 25)?;
            let mut args = vec![act];
            args.extend(ids.split_whitespace());
            if args.len() == 1 {
                return Err(format!("{p}: no containers"));
            }
            docker(&args, false, 120)?;
            Ok(format!("{} {p} ({})", done(act), args.len() - 1))
        }
        // Docker Desktop through Explorer, so it is the shell's and not in Orkestri's job (which ends with it).
        "desktop" => {
            let exe = desktop().ok_or("Docker Desktop is not installed")?;
            Command::new("explorer.exe").arg(exe).creation_flags(NO_WINDOW).spawn().map_err(|e| e.to_string())?;
            Ok("starting Docker Desktop".into())
        }
        // The card's and the agents'.
        "start" | "stop" | "restart" => {
            let c = container()?;
            docker(&[op, &c], false, 60)?;
            Ok(format!("{} {c}", done(op)))
        }
        "logs" => {
            let c = container()?;
            let n = a.get(1).and_then(|n| n.parse::<u32>().ok()).unwrap_or(100).clamp(1, 5000).to_string();
            docker(&["logs", "--tail", &n, &c], true, 28)
        }
        // The agents': text.
        "exec" => {
            let c = container()?;
            if a.len() < 2 {
                return Err("Usage: exec <container> <command…>".into());
            }
            let mut args = vec!["exec", c.as_str()];
            args.extend(a[1..].iter().map(String::as_str));
            docker(&args, true, 28)
        }
        "ps" => docker(&["ps", "-a", "--format", "table {{.Names}}\t{{.Status}}\t{{.Image}}\t{{.Ports}}\t{{.Label \"com.docker.compose.project\"}}"], false, 25),
        "images" => docker(&["images", "--format", "table {{.Repository}}:{{.Tag}}\t{{.ID}}\t{{.Size}}\t{{.CreatedSince}}"], false, 25),
        "stats" => docker(&["stats", "--no-stream", "--format", "table {{.Name}}\t{{.CPUPerc}}\t{{.MemUsage}}\t{{.MemPerc}}"], false, 28),
        _ => Err(format!("{op}: not an op of Docker; it offers {OPS}")),
    }
}

fn done(op: &str) -> &'static str {
    match op {
        "start" => "started",
        "stop" => "stopped",
        _ => "restarted",
    }
}

/// Every container (`inspect` of `ps -aq`), CPU and memory of the running ones (`stats`, read meanwhile).
fn containers() -> R<String> {
    let stats = std::thread::spawn(|| docker(&["stats", "--no-stream", "--format", "{{json .}}"], false, 25).unwrap_or_default());
    let ids = docker(&["ps", "-aq", "--no-trunc"], false, 25)?;
    let mut args = vec!["inspect", "--type", "container"];
    args.extend(ids.split_whitespace());
    let all: Value = if args.len() == 3 { json!([]) } else { serde_json::from_str(&docker(&args, false, 25)?).map_err(|e| e.to_string())? };
    Ok(containers_of(&all, &stats.join().unwrap_or_default(), now()).to_string())
}

/// What the card shows of each container (`inspect`'s, `stats`' JSON lines): name, image, state, health, exit code,
/// seconds since it started (running) or stopped, published ports, compose project and service, CPU and memory.
/// Sorted by project, then name.
fn containers_of(all: &Value, stats: &str, now: i64) -> Value {
    let stats: Vec<Value> = stats.lines().filter_map(|l| serde_json::from_str(l.trim()).ok()).collect();
    let mut out: Vec<Value> = all.as_array().into_iter().flatten().map(|c| {
        let name = c["Name"].as_str().unwrap_or_default().trim_start_matches('/');
        let s = &c["State"];
        let state = s["Status"].as_str().unwrap_or_default();
        let at = if state == "running" { "StartedAt" } else { "FinishedAt" };
        let label = |k: &str| c["Config"]["Labels"][k].as_str().unwrap_or_default().to_owned();
        let st = stats.iter().find(|x| x["Name"] == name);
        json!({
            "name": name, "id": c["Id"].as_str().unwrap_or_default().chars().take(12).collect::<String>(),
            "image": c["Config"]["Image"], "state": state, "health": s["Health"]["Status"].as_str().unwrap_or_default(),
            "exit": s["ExitCode"].as_i64().unwrap_or(0), "since": epoch(s[at].as_str().unwrap_or_default()).map(|t| (now - t).max(0)),
            "ports": ports_of(c), "project": label("com.docker.compose.project"), "service": label("com.docker.compose.service"),
            "cpu": st.map_or("", |x| x["CPUPerc"].as_str().unwrap_or_default()), "mem": st.map_or("", |x| x["MemUsage"].as_str().unwrap_or_default()),
        })
    }).collect();
    out.sort_by(|a, b| (a["project"].as_str(), a["name"].as_str()).cmp(&(b["project"].as_str(), b["name"].as_str())));
    Value::Array(out)
}

/// Published ports, `{ host, to }` (`8080`, `80/tcp`), each once (docker lists IPv4 and IPv6 apart).
fn ports_of(c: &Value) -> Vec<Value> {
    let mut out: Vec<(String, String)> = vec![];
    for (inner, binds) in c["NetworkSettings"]["Ports"].as_object().into_iter().flatten() {
        for b in binds.as_array().into_iter().flatten() {
            let p = (b["HostPort"].as_str().unwrap_or_default().to_owned(), inner.clone());
            if !p.0.is_empty() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.sort_by_key(|p| p.0.parse::<u32>().unwrap_or(u32::MAX));
    out.into_iter().map(|(host, to)| json!({ "host": host, "to": to })).collect()
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Seconds since 1970 of docker's UTC times (`2026-11-26T13:10:32.95Z`); None for its "never" (year 1).
fn epoch(t: &str) -> Option<i64> {
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
    let (y, m, d, h, mi, s) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if y < 1970 || !t.ends_with('Z') {
        return None;
    }
    // Days from the civil date (Howard Hinnant's days_from_civil).
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s)
}

/// Docker Desktop's program, when it is installed.
fn desktop() -> Option<std::path::PathBuf> {
    let f = std::path::Path::new(&std::env::var("ProgramFiles").ok()?).join("Docker").join("Docker").join("Docker Desktop.exe");
    f.is_file().then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    // `inspect` and `stats` become the card's rows; docker's times are read as UTC.
    #[test]
    fn docker_json_becomes_the_cards_containers() {
        assert_eq!(epoch("1970-01-02T00:00:01.5Z"), Some(86_401));
        assert_eq!(epoch("2026-11-26T13:10:32.9516883Z"), Some(1_795_698_632));
        assert_eq!(epoch("0001-01-01T00:00:00Z"), None);
        let now = epoch("2026-11-26T16:10:32Z").unwrap();
        let all: Value = serde_json::from_str(r#"[
            {"Id":"b2c3d4e5f6a7b8c9","Name":"/web-1","State":{"Status":"running","ExitCode":0,
             "StartedAt":"2026-11-26T13:10:32.9516883Z","FinishedAt":"0001-01-01T00:00:00Z","Health":{"Status":"healthy"}},
             "Config":{"Image":"nginx:alpine","Labels":{"com.docker.compose.project":"site","com.docker.compose.service":"web"}},
             "NetworkSettings":{"Ports":{"80/tcp":[{"HostIp":"0.0.0.0","HostPort":"8080"},{"HostIp":"::","HostPort":"8080"}],"443/tcp":null,"9000/tcp":[{"HostPort":"90"}]}}},
            {"Id":"a1","Name":"/db-1","State":{"Status":"exited","ExitCode":137,"StartedAt":"2026-11-26T10:00:00Z","FinishedAt":"2026-11-26T16:00:32Z"},
             "Config":{"Image":"postgres:16","Labels":{}},"NetworkSettings":{"Ports":{}}}]"#).unwrap();
        let stats = "{\"Name\":\"web-1\",\"CPUPerc\":\"0.50%\",\"MemUsage\":\"12MiB / 7.6GiB\"}\n\n";
        let v = containers_of(&all, stats, now);
        assert_eq!(v[0], json!({ "name": "db-1", "id": "a1", "image": "postgres:16", "state": "exited", "health": "", "exit": 137, "since": 600,
            "ports": [], "project": "", "service": "", "cpu": "", "mem": "" }), "no project first");
        assert_eq!(v[1]["name"], "web-1");
        assert_eq!(v[1]["id"], "b2c3d4e5f6a7");
        assert_eq!((v[1]["health"].as_str(), v[1]["since"].as_i64(), v[1]["project"].as_str()), (Some("healthy"), Some(3 * 3600), Some("site")));
        assert_eq!(v[1]["ports"], json!([{ "host": "90", "to": "9000/tcp" }, { "host": "8080", "to": "80/tcp" }]));
        assert_eq!((v[1]["cpu"].as_str(), v[1]["mem"].as_str()), (Some("0.50%"), Some("12MiB / 7.6GiB")));
        assert_eq!(containers_of(&json!([]), "", now), json!([]));
        assert_eq!(list("{\"a\":1}\n\n{\"b\":2}\n"), r#"[{"a":1},{"b":2}]"#);
    }

    // What the person or an agent names is never a flag of docker's; an op it does not know says what it offers.
    #[test]
    fn a_target_is_never_a_flag() {
        assert_eq!(target(Some(&"web-1".into()), "c"), Ok("web-1".into()));
        assert!(target(Some(&"--privileged".into()), "c").is_err());
        assert!(target(Some(&String::new()), "c").is_err() && target(None, "c").is_err());
        assert!(control("start", &["-f".into()]).unwrap_err().contains("container?"));
        assert!(control("project", &["kill".into(), "site".into()]).is_err());
        assert!(control("nope", &[]).unwrap_err().contains("it offers"));
        assert!(real_profile().is_some_and(|p| std::path::Path::new(&p).is_dir()));
    }
}
