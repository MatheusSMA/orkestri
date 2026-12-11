// Own (owner request 2026-11-27, BUGS #377): Spotify in the music card through its Web API (Orkestri's own app,
// client id below, PKCE: no secret), as a remote: the sound comes out of a Spotify app the person has open (computer
// or phone, Spotify Connect); the API plays only for Premium accounts. The refresh token is kept sealed in the
// preference `spotifyRefresh` (Spotify rotates it: a new one is sealed again). Every call blocks: the card and the
// pill run them on threads of their own (`spawn`), an agent's `orkestri code "Música" ...` on the core's.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const CLIENT_ID: &str = "6c20d3b7ea2b4af79779946632acf406";
const REDIRECT: &str = "http://127.0.0.1:43019/callback";
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing playlist-read-private playlist-read-collaborative";

/// A row of a list: a track or a playlist.
#[derive(Clone, Default, Debug)]
pub struct Item {
    pub name: String,
    pub sub: String,
    pub uri: String,
    /// The cover's address (downloaded to `cover_file` on the thread that read it).
    pub cover: String,
}

#[derive(Default)]
pub struct State {
    /// The refresh token, open (from the sealed preference).
    pub refresh: Option<String>,
    /// A refresh token Spotify gave anew: the window's thread seals it into the preferences.
    pub rotated: Option<String>,
    access: Option<(String, Instant)>,
    /// What plays: { title, artist, cover, playing, device, progress, duration } (empty while nothing does).
    pub now: Value,
    pub now_at: Option<Instant>,
    pub results: Vec<Item>,
    pub searched: String,
    pub playlists: Vec<Item>,
    pub devices: Vec<(String, String, bool)>,
    pub error: String,
    pub busy: usize,
    /// A sign-in that came back: its refresh token, or why not.
    pub signed: Option<Result<String, String>>,
    pub signing: bool,
}

pub static S: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

/// `s` as a URL query value.
fn encode(s: &str) -> String {
    crate::google::encode(s)
}

/// curl: `method` on `url`, a body (its text and type) on stdin, a bearer token in a config file (never on the command
/// line); the status and the body answered.
fn curl(method: &str, url: &str, body: Option<(String, &str)>, bearer: Option<&str>) -> Result<(u16, String), String> {
    use ork_os::NoWindow;
    let mut c = std::process::Command::new(ork_os::system_tool("curl"));
    c.no_window().args(["-sS", "--max-time", "20", "-w", "\n%{http_code}", "-X", method]);
    let config = bearer.map(|t| {
        let path = std::env::temp_dir().join(format!("ork-spotify-{}-{:?}.cfg", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        let _ = std::fs::write(&path, format!("header = \"Authorization: Bearer {t}\"\n"));
        path
    });
    if let Some(path) = &config {
        c.arg("-K").arg(path);
    }
    match &body {
        Some((_, kind)) => { c.args(["-H", &format!("Content-Type: {kind}"), "--data-binary", "@-"]); }
        None if method != "GET" => { c.args(["-H", "Content-Length: 0"]); }
        None => {}
    }
    c.arg("--").arg(url).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let child = c.spawn().map_err(|e| format!("curl: {e}"));
    let out = child.and_then(|mut child| {
        if let (Some(mut stdin), Some((b, _))) = (child.stdin.take(), &body) {
            let _ = stdin.write_all(b.as_bytes());
        }
        child.wait_with_output().map_err(|e| e.to_string())
    });
    if let Some(path) = config {
        let _ = std::fs::remove_file(path);
    }
    let out = out?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    match code.trim().parse::<u16>() {
        Ok(code) if code > 0 => Ok((code, body.to_owned())),
        _ => Err(format!("Sem conexão com o Spotify ({})", String::from_utf8_lossy(&out.stderr).trim())),
    }
}

fn form(fields: &[(&str, &str)]) -> Result<Value, String> {
    let body = fields.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&");
    let (code, text) = curl("POST", "https://accounts.spotify.com/api/token", Some((body, "application/x-www-form-urlencoded")), None)?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code >= 400 {
        if v["error"] == "invalid_grant" {
            let mut s = S.lock().unwrap();
            s.refresh = None;
            s.rotated = Some(String::new()); // signed out: the preference is cleared
            return Err("O login do Spotify expirou: entre de novo".into());
        }
        return Err(format!("Spotify: {}", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("erro no login")));
    }
    Ok(v)
}

/// A valid access token: the kept one, else one from the refresh token.
fn access() -> Result<String, String> {
    let refresh = {
        let s = S.lock().unwrap();
        if let Some((token, until)) = &s.access && Instant::now() < *until {
            return Ok(token.clone());
        }
        s.refresh.clone().ok_or("Entre com o Spotify primeiro")?
    };
    let v = form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", CLIENT_ID)])?;
    let token = v["access_token"].as_str().ok_or("O Spotify não devolveu um token")?.to_owned();
    let mut s = S.lock().unwrap();
    s.access = Some((token.clone(), Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60))));
    if let Some(new) = v["refresh_token"].as_str().filter(|n| *n != refresh) {
        s.refresh = Some(new.to_owned());
        s.rotated = Some(new.to_owned());
    }
    Ok(token)
}

/// A call of the Web API (`path` after /v1); its JSON (null for an empty answer), or why not, said for a person.
pub fn call(method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    for _ in 0..2 {
        let token = access()?;
        let (code, text) = curl(method, &format!("https://api.spotify.com/v1{path}"), body.as_ref().map(|b| (b.to_string(), "application/json")), Some(&token))?;
        if code == 401 {
            S.lock().unwrap().access = None;
            continue;
        }
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if code < 300 {
            return Ok(v);
        }
        let reason = v["error"]["reason"].as_str().unwrap_or_default();
        return Err(match (code, reason) {
            (404, _) | (_, "NO_ACTIVE_DEVICE") => "Nenhum Spotify aberto: abra o app do Spotify no PC ou no celular".into(),
            (403, _) if reason == "PREMIUM_REQUIRED" || text.contains("Premium") => "O Spotify só deixa tocar por aqui com uma conta Premium".into(),
            (429, _) => "O Spotify pediu um tempo: tente de novo em alguns segundos".into(),
            _ => format!("Spotify: {}", v["error"]["message"].as_str().unwrap_or(&text)),
        });
    }
    Err("O Spotify recusou o login: entre de novo".into())
}

/// The S256 challenge of a PKCE verifier.
fn challenge(verifier: &str) -> String {
    use base64::Engine;
    let hex = ork_ext::sha256_hex(verifier.as_bytes());
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).filter_map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// The browser signs in (Spotify answers on `REDIRECT`); the refresh token. Blocks until it comes back or 5 minutes pass.
pub fn sign_in() -> Result<String, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:43019").map_err(|e| format!("A porta 43019 está ocupada: {e}"))?;
    let state = ork_core::random_uuid();
    let verifier = format!("{}{}", ork_core::random_uuid(), ork_core::random_uuid()).replace('-', "");
    let url = format!("https://accounts.spotify.com/authorize?response_type=code&client_id={CLIENT_ID}&scope={}&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={}",
        encode(SCOPES), encode(REDIRECT), challenge(&verifier));
    crate::desktop_host::open_as_person(&url)?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if Instant::now() > until {
            return Err("O login do Spotify não voltou em 5 minutos".into());
        }
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let mut line = String::new();
        let _ = BufReader::new(&stream).read_line(&mut line);
        let query = line.split_whitespace().nth(1).and_then(|p| p.split_once('?')).map_or("", |(_, q)| q).to_owned();
        if query.is_empty() {
            continue;
        }
        let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| v.to_owned());
        let ok = get("state").as_deref() == Some(state.as_str()) && get("code").is_some();
        let page = if ok { "Pronto! Pode fechar esta aba e voltar ao Orkestri." } else { "O Spotify não autorizou. Volte ao Orkestri e tente de novo." };
        let html = format!("<!doctype html><meta charset=utf-8><title>Orkestri</title><body style=\"font:16px system-ui;padding:40px\">{page}</body>");
        let _ = (&stream).write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()).as_bytes());
        match (ok, get("code"), get("error")) {
            (true, Some(code), _) => break code,
            (_, _, Some(e)) => return Err(format!("Spotify: {e}")),
            _ => return Err("Resposta do Spotify inválida".into()),
        }
    };
    let v = form(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", CLIENT_ID), ("code_verifier", &verifier)])?;
    v["refresh_token"].as_str().map(str::to_owned).ok_or_else(|| "O Spotify não devolveu um refresh token".into())
}

/// Where the cover at `url` is kept on this computer, downloaded once.
pub fn cover_file(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    if !url.starts_with("https://") {
        return url.to_owned();
    }
    let dir = std::env::temp_dir().join("orkestri-covers");
    let path = dir.join(format!("{}.jpg", &ork_ext::sha256_hex(url.as_bytes())[..24]));
    if !path.is_file() {
        use ork_os::NoWindow;
        let _ = std::fs::create_dir_all(&dir);
        let part = path.with_extension("part");
        let ok = std::process::Command::new(ork_os::system_tool("curl")).no_window().args(["-sSfL", "--max-time", "15", "-o"]).arg(&part).arg("--").arg(url)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        if !ok || std::fs::rename(&part, &path).is_err() {
            return String::new();
        }
    }
    path.display().to_string()
}

/// The smallest cover of an API image list that is at least 64 px (else the first).
fn image(images: &Value) -> String {
    let list = images.as_array().cloned().unwrap_or_default();
    list.iter().rev().find(|i| i["width"].as_u64().is_none_or(|w| w >= 64)).or(list.first()).and_then(|i| i["url"].as_str()).unwrap_or_default().to_owned()
}

fn artists(track: &Value) -> String {
    track["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ")
}

/// The player's state (`GET /me/player`) as `State::now`.
pub fn now_of(v: &Value) -> Value {
    let item = &v["item"];
    if item.is_null() {
        return json!({ "device": v["device"]["name"], "playing": false });
    }
    let cover = image(&item["album"]["images"]);
    json!({ "title": item["name"], "artist": artists(item), "cover": cover, "playing": v["is_playing"] == true, "device": v["device"]["name"],
        "progress": v["progress_ms"], "duration": item["duration_ms"], "volume": v["device"]["volume_percent"] })
}

/// Tracks and playlists of a search answer.
pub fn found(v: &Value) -> Vec<Item> {
    let tracks = v["tracks"]["items"].as_array().into_iter().flatten().filter(|t| t.is_object()).map(|t| Item {
        name: t["name"].as_str().unwrap_or_default().to_owned(), sub: artists(t), uri: t["uri"].as_str().unwrap_or_default().to_owned(), cover: image(&t["album"]["images"]) });
    let lists = v["playlists"]["items"].as_array().into_iter().flatten().filter(|p| p.is_object()).map(playlist);
    tracks.chain(lists).collect()
}

fn playlist(p: &Value) -> Item {
    Item { name: p["name"].as_str().unwrap_or_default().to_owned(), sub: format!("Playlist · {}", p["owner"]["display_name"].as_str().unwrap_or_default()),
        uri: p["uri"].as_str().unwrap_or_default().to_owned(), cover: image(&p["images"]) }
}

// ---- what the card, the pill and the agents ask ----

pub fn refresh_now() -> Result<(), String> {
    let v = call("GET", "/me/player", None)?;
    let now = now_of(&v);
    let cover = cover_file(now["cover"].as_str().unwrap_or_default());
    let mut s = S.lock().unwrap();
    s.now = now;
    s.now["coverFile"] = cover.into();
    s.now_at = Some(Instant::now());
    Ok(())
}

pub fn search(q: &str) -> Result<Vec<Item>, String> {
    let v = call("GET", &format!("/search?q={}&type=track,playlist&limit=8", encode(q)), None)?;
    Ok(covers(found(&v)))
}

/// Own (owner report 2026-11-28, BUGS #382): the items' covers downloaded at once (one after another, 30 playlists took
/// some 25 s before the card showed any).
pub fn covers(items: Vec<Item>) -> Vec<Item> {
    std::thread::scope(|s| items.into_iter().map(|mut i| s.spawn(move || { i.cover = cover_file(&i.cover); i })).collect::<Vec<_>>()
        .into_iter().filter_map(|h| h.join().ok()).collect())
}

pub fn playlists() -> Result<Vec<Item>, String> {
    let v = call("GET", "/me/playlists?limit=30", None)?;
    Ok(covers(v["items"].as_array().into_iter().flatten().filter(|p| p.is_object()).map(playlist).collect()))
}

pub fn devices() -> Result<Vec<(String, String, bool)>, String> {
    let v = call("GET", "/me/player/devices", None)?;
    Ok(v["devices"].as_array().into_iter().flatten().filter(|d| d["is_restricted"] != true)
        .filter_map(|d| Some((d["id"].as_str()?.to_owned(), d["name"].as_str().unwrap_or_default().to_owned(), d["is_active"] == true))).collect())
}

/// Plays `uri` (a track, or a playlist/album/artist from its start); with nothing active, on the first Spotify open.
pub fn play(uri: &str) -> Result<(), String> {
    let body = if uri.starts_with("spotify:track:") { json!({ "uris": [uri] }) } else { json!({ "context_uri": uri }) };
    match call("PUT", "/me/player/play", Some(body.clone())) {
        Err(e) if e.starts_with("Nenhum Spotify") => {
            let first = devices()?.into_iter().next().ok_or(e)?;
            call("PUT", &format!("/me/player/play?device_id={}", encode(&first.0)), Some(body)).map(drop)
        }
        other => other.map(drop),
    }
}

/// play (resume), pause, next, prev.
pub fn control(action: &str) -> Result<(), String> {
    let (method, path) = match action {
        "play" => ("PUT", "/me/player/play"),
        "pause" => ("PUT", "/me/player/pause"),
        "next" => ("POST", "/me/player/next"),
        "prev" => ("POST", "/me/player/previous"),
        other => return Err(format!("unknown action {other}")),
    };
    call(method, path, None).map(drop)
}

pub fn transfer(device: &str) -> Result<(), String> {
    call("PUT", "/me/player", Some(json!({ "device_ids": [device], "play": true }))).map(drop)
}

/// `f` on a thread of its own; its error kept for the card, the window drawn again after.
pub fn spawn(ctx: &eframe::egui::Context, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    S.lock().unwrap().busy += 1;
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = f();
        let mut s = S.lock().unwrap();
        s.busy -= 1;
        s.error = r.err().unwrap_or_default();
        drop(s);
        ctx.request_repaint();
    });
}

/// Each frame of the window: the sealed refresh token opened once, a new one sealed, a sign-in that came back kept.
pub fn frame(app: &mut crate::App) {
    let sealed = app.store.state.preferences["spotifyRefresh"].as_str().map(str::to_owned);
    let mut s = S.lock().unwrap();
    if s.refresh.is_none() && s.rotated.is_none() && let Some(sealed) = &sealed {
        s.refresh = crate::gateway::open(sealed);
    }
    let store = match s.signed.take() {
        Some(Ok(refresh)) => { s.refresh = Some(refresh.clone()); s.access = None; Some(refresh) }
        Some(Err(e)) => { s.error = e; None }
        None => s.rotated.take(),
    };
    drop(s);
    if let Some(refresh) = store {
        let value = if refresh.is_empty() { Value::Null } else { crate::gateway::seal(&refresh).map_or(Value::Null, Value::from) };
        let _ = app.store.call("preferences.set", vec![json!({ "spotifyRefresh": value })]);
    }
}

pub fn signed_in() -> bool {
    S.lock().unwrap().refresh.is_some()
}

pub fn sign_out(app: &mut crate::App) {
    *S.lock().unwrap() = State::default();
    let _ = app.store.call("preferences.set", vec![json!({ "spotifyRefresh": null })]);
}

/// An agent's `orkestri code "Música" <op> ...` (`sealed`: the preference, for a core that runs before the window
/// opened it).
pub fn agent(sealed: &Value, op: &str, words: &[String]) -> Result<String, String> {
    if S.lock().unwrap().refresh.is_none() {
        let open = sealed.as_str().and_then(crate::gateway::open).ok_or("Spotify is not signed in on this card (the person presses Entrar com Spotify)")?;
        S.lock().unwrap().refresh = Some(open);
    }
    let rest = words.join(" ");
    let line = |i: &Item| format!("{} - {} ({})", i.name, i.sub, i.uri);
    match op {
        "now" => {
            let v = call("GET", "/me/player", None)?;
            let n = now_of(&v);
            Ok(if n["title"].is_null() { "nothing playing".into() } else {
                format!("{} {} - {} on {}", if n["playing"] == true { "playing" } else { "paused" }, n["title"].as_str().unwrap_or_default(), n["artist"].as_str().unwrap_or_default(), n["device"].as_str().unwrap_or("?"))
            })
        }
        "play" if rest.is_empty() => control("play").map(|_| "play".into()),
        "play" => {
            let uri = if rest.starts_with("spotify:") { rest.clone() } else {
                let (kind, q) = rest.strip_prefix("playlist ").map_or(("track", rest.as_str()), |q| ("playlist", q));
                let v = call("GET", &format!("/search?q={}&type={kind}&limit=1", encode(q)), None)?;
                found(&v).into_iter().next().map(|i| i.uri).ok_or(format!("nothing found for {q}"))?
            };
            play(&uri)?;
            Ok(format!("playing {uri}"))
        }
        "pause" | "next" | "prev" => control(op).map(|_| op.to_owned()),
        "search" => Ok(search_lines(&rest, &line)?),
        "playlists" => Ok(playlists()?.iter().map(line).collect::<Vec<_>>().join("\n")),
        "devices" => Ok(devices()?.iter().map(|d| format!("{}{}", d.1, if d.2 { " (active)" } else { "" })).collect::<Vec<_>>().join("\n")),
        "device" => {
            let want = rest.to_lowercase();
            let d = devices()?.into_iter().find(|d| d.1.to_lowercase().contains(&want)).ok_or(format!("no Spotify device named {rest}"))?;
            transfer(&d.0).map(|_| format!("playing on {}", d.1))
        }
        _ => Err("Usage: orkestri code \"Música\" now | play [song | playlist name | spotify:uri] | pause | next | prev | search text | playlists | devices | device name".into()),
    }
}

fn search_lines(q: &str, line: &dyn Fn(&Item) -> String) -> Result<String, String> {
    let v = call("GET", &format!("/search?q={}&type=track,playlist&limit=8", encode(q)), None)?;
    Ok(found(&v).iter().map(line).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    // BUGS #377: the S256 challenge (RFC 7636's own example), the player's state and a search read as the card shows them.
    #[test]
    fn spotify_answers_become_the_cards_rows() {
        assert_eq!(super::challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let player = json!({ "is_playing": true, "progress_ms": 1000, "device": { "name": "PC" }, "item": { "name": "Song", "duration_ms": 2000,
            "artists": [{ "name": "A" }, { "name": "B" }], "album": { "images": [{ "url": "big", "width": 640 }, { "url": "small", "width": 64 }] } } });
        let n = super::now_of(&player);
        assert_eq!((n["title"].as_str(), n["artist"].as_str(), n["cover"].as_str(), n["playing"].as_bool()), (Some("Song"), Some("A, B"), Some("small"), Some(true)));
        let found = super::found(&json!({ "tracks": { "items": [{ "name": "T", "uri": "spotify:track:1", "artists": [{ "name": "X" }], "album": { "images": [] } }, null] },
            "playlists": { "items": [null, { "name": "P", "uri": "spotify:playlist:2", "owner": { "display_name": "Me" }, "images": [] }] } }));
        assert_eq!(found.iter().map(|i| i.uri.as_str()).collect::<Vec<_>>(), ["spotify:track:1", "spotify:playlist:2"]);
        assert_eq!(found[1].sub, "Playlist · Me");
    }
}
