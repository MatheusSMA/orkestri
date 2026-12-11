// Own (owner request 2026-11-28, BUGS #386): YouTube Music played by Orkestri itself, as vivi-music does on Android: no
// page behind it. The search, the person's playlists and a playlist's songs come from YouTube Music's own web API
// (InnerTube, `music.youtube.com/youtubei/v1`, the WEB_REMIX client); a song's audio (AAC, format 140) is fetched by
// yt-dlp (downloaded once into `<profile>/apps/yt-dlp`, kept up to date by itself) and played here by rodio. Signing in
// with Google is optional: a sign-in page opens once in a portal beside the card, its music.youtube.com cookies are kept
// sealed (`ytmusicCookies`) and the portal goes; with them the API answers as the person (their playlists) and yt-dlp
// fetches as them.
// ponytail: InnerTube is not a public API; when YouTube changes it the search may need its new shape (`songs_of`).
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::Duration;

/// A song (or a playlist) as the card lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub name: String,
    pub sub: String,
    /// A song's video id, or a playlist's browse id (`VL…`).
    pub id: String,
    /// The cover's address, or its file once downloaded (`cover_file`).
    pub cover: String,
    pub secs: f32,
    pub playlist: bool,
}

/// What the native player holds: the list it plays from, the song in it, and how it goes.
#[derive(Default)]
pub struct State {
    pub queue: Vec<Item>,
    pub at: Option<usize>,
    pub playing: bool,
    /// The song is being fetched (or yt-dlp downloaded the first time).
    pub loading: String,
    pub pos: f32,
    /// Own (BUGS #553): the volume set in the player (None: full).
    pub volume: Option<f32>,
    pub error: String,
    /// The person's cookies for music.youtube.com (opened from the sealed preference), and their playlists.
    pub cookies: Option<String>,
    pub playlists: Vec<Item>,
    pub listed: bool,
    commands: Option<mpsc::Sender<Cmd>>,
    /// Bumped by each play: a fetch that finishes after another started is dropped.
    turn: u64,
}

pub static S: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

enum Cmd {
    Play(PathBuf),
    Pause,
    Resume,
    Seek(f32),
    Stop,
    /// Own (BUGS #553): the player's volume, 0 to 1.
    Volume(f32),
}

const ORIGIN: &str = "https://music.youtube.com";
/// The "Songs" filter of a search.
const SONGS: &str = "EgWKAQIIAWoKEAoQAxAEEAkQBQ%3D%3D";

fn curl() -> std::process::Command {
    use ork_os::NoWindow;
    let mut c = std::process::Command::new(ork_os::system_tool("curl"));
    c.no_window();
    c
}

/// SAPISIDHASH of the person's cookies, the header InnerTube takes for a signed-in call.
fn auth(cookies: &str) -> Option<String> {
    let sapisid = cookies.split("; ").find_map(|c| c.strip_prefix("SAPISID=").or_else(|| c.strip_prefix("__Secure-3PAPISID=")))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let hash = sha1_hex(format!("{now} {sapisid} {ORIGIN}").as_bytes());
    Some(format!("SAPISIDHASH {now}_{hash}"))
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest;
    sha1::Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A call of InnerTube's `endpoint` with `body` (the client context added); its JSON.
fn call(endpoint: &str, mut body: Value) -> Result<Value, String> {
    body["context"] = json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": "1.20251101.01.00", "hl": "pt", "gl": "BR" } });
    let cookies = S.lock().unwrap().cookies.clone();
    let mut c = curl();
    c.args(["-sS", "--max-time", "20", "-X", "POST", "-H", "Content-Type: application/json", "-H", "Origin: https://music.youtube.com", "-H", "X-Origin: https://music.youtube.com",
        "-A", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36", "--data-binary", "@-"]);
    // The cookies and their hash by a config file, never on the command line.
    let config = cookies.as_deref().and_then(|k| Some((k, auth(k)?))).map(|(k, a)| {
        let path = std::env::temp_dir().join(format!("ork-ytm-{}-{:?}.cfg", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
        let _ = std::fs::write(&path, format!("header = \"Cookie: {k}\"\nheader = \"Authorization: {a}\"\nheader = \"X-Goog-AuthUser: 0\"\n"));
        path
    });
    if let Some(path) = &config {
        c.arg("-K").arg(path);
    }
    c.arg("--").arg(format!("{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false"));
    let out = run_with_input(c, body.to_string());
    if let Some(path) = config {
        let _ = std::fs::remove_file(path);
    }
    let out = out?;
    serde_json::from_slice(&out).map_err(|_| "O YouTube Music não respondeu como esperado".to_owned())
}

fn run_with_input(mut c: std::process::Command, input: String) -> Result<Vec<u8>, String> {
    use std::io::Write;
    c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("curl: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("Sem conexão com o YouTube Music ({})", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

/// Every value named `key` anywhere in `v`.
fn all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => m.iter().for_each(|(k, x)| if k == key { out.push(x) } else { all(x, key, out) }),
        Value::Array(a) => a.iter().for_each(|x| all(x, key, out)),
        _ => {}
    }
}

fn runs(v: &Value) -> String {
    v["runs"].as_array().into_iter().flatten().filter_map(|r| r["text"].as_str()).collect()
}

/// "3:13" or "1:02:03" in seconds.
fn seconds(s: &str) -> Option<f32> {
    let parts: Vec<f32> = s.split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    (parts.len() >= 2).then(|| parts.iter().fold(0.0, |a, p| a * 60.0 + p))
}

/// The songs (and playlists) of an answer: each `musicResponsiveListItemRenderer` with a video id (a song) or a browse
/// id (a playlist): its title, the second line ("artists • album • 3:13", the duration taken off), its largest picture.
pub fn songs_of(v: &Value) -> Vec<Item> {
    let mut rows = vec![];
    all(v, "musicResponsiveListItemRenderer", &mut rows);
    let mut cards = vec![];
    all(v, "musicTwoRowItemRenderer", &mut cards);
    let picture = |r: &Value| {
        let mut t = vec![];
        all(&r["thumbnail"], "thumbnails", &mut t);
        t.first().and_then(|l| l.as_array()).and_then(|l| l.last()).and_then(|p| p["url"].as_str()).unwrap_or_default().to_owned()
    };
    let mut out: Vec<Item> = rows.iter().filter_map(|r| {
        let cols = r["flexColumns"].as_array()?;
        let col = |i: usize| cols.get(i).map(|c| runs(&c["musicResponsiveListItemFlexColumnRenderer"]["text"])).unwrap_or_default();
        let name = col(0);
        let mut parts: Vec<String> = col(1).split(" • ").map(str::to_owned).collect();
        let secs = parts.last().and_then(|p| seconds(p)).inspect(|_| { parts.pop(); }).or_else(|| {
            r["fixedColumns"].as_array().and_then(|f| f.first()).and_then(|c| seconds(&runs(&c["musicResponsiveListItemFixedColumnRenderer"]["text"])))
        }).unwrap_or(0.0);
        let video = r["playlistItemData"]["videoId"].as_str().or_else(|| r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]["videoId"].as_str());
        let browse = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str();
        let (id, playlist) = match (video, browse) {
            (Some(v), _) => (v.to_owned(), false),
            (None, Some(b)) if b.starts_with("VL") => (b.to_owned(), true),
            _ => return None,
        };
        (!name.is_empty()).then(|| Item { name, sub: parts.join(" • "), id, cover: picture(r), secs, playlist })
    }).collect();
    // The library's playlists come as cards.
    out.extend(cards.iter().filter_map(|c| {
        let id = c["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().filter(|b| b.starts_with("VL"))?;
        Some(Item { name: runs(&c["title"]), sub: runs(&c["subtitle"]), id: id.to_owned(), cover: picture(&c["thumbnailRenderer"]), secs: 0.0, playlist: true })
    }));
    out
}

pub fn search(q: &str) -> Result<Vec<Item>, String> {
    let v = call("search", json!({ "query": q, "params": SONGS }))?;
    Ok(covers(songs_of(&v).into_iter().filter(|i| !i.playlist).take(20).collect()))
}

/// The signed-in person's playlists (Biblioteca › Playlists).
pub fn playlists() -> Result<Vec<Item>, String> {
    let v = call("browse", json!({ "browseId": "FEmusic_liked_playlists" }))?;
    Ok(covers(songs_of(&v).into_iter().filter(|i| i.playlist).collect()))
}

/// A playlist's songs (`VL…`).
pub fn playlist(id: &str) -> Result<Vec<Item>, String> {
    let v = call("browse", json!({ "browseId": id }))?;
    Ok(covers(songs_of(&v).into_iter().filter(|i| !i.playlist).collect()))
}

/// Where a cover at `url` is kept on this computer, downloaded once.
pub fn cover_file(url: &str) -> String {
    if url.is_empty() || !url.starts_with("http") {
        return url.to_owned();
    }
    let dir = std::env::temp_dir().join("orkestri-covers");
    let path = dir.join(format!("{}.jpg", &ork_ext::sha256_hex(url.as_bytes())[..24]));
    if !path.is_file() {
        let _ = std::fs::create_dir_all(&dir);
        let part = path.with_extension("part");
        let ok = curl().args(["-sSfL", "--max-time", "15", "-o"]).arg(&part).arg("--").arg(url)
            .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        if !ok || std::fs::rename(&part, &path).is_err() {
            return String::new();
        }
    }
    path.display().to_string()
}

/// The items' covers downloaded at once.
pub fn covers(items: Vec<Item>) -> Vec<Item> {
    std::thread::scope(|s| items.into_iter().map(|mut i| s.spawn(move || { i.cover = cover_file(&i.cover); i })).collect::<Vec<_>>()
        .into_iter().filter_map(|h| h.join().ok()).collect())
}

// ---- the sign-in ----

/// Own (BUGS #386): the cookies of a signed-in music.youtube.com as one Cookie header, if they hold a login.
pub fn header_of(cookies: &[(String, String)]) -> Option<String> {
    cookies.iter().any(|(n, _)| n == "SAPISID" || n == "__Secure-3PAPISID").then(|| cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; "))
}

/// The cookies as yt-dlp reads them (Netscape format), for a fetch as the person.
fn netscape(cookies: &str) -> String {
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for c in cookies.split("; ") {
        if let Some((n, v)) = c.split_once('=') {
            out.push_str(&format!(".youtube.com\tTRUE\t/\tTRUE\t2147483647\t{n}\t{v}\n"));
        }
    }
    out
}

// ---- yt-dlp and the audio ----

fn ytdlp() -> PathBuf {
    PathBuf::from(std::env::var_os("ORKESTRI_PROFILE").unwrap_or_default()).join("apps").join("yt-dlp").join(ork_os::exe("yt-dlp"))
}

/// yt-dlp, downloaded from its releases the first time (Windows' exe, Linux's standalone build).
fn ensure_ytdlp() -> Result<PathBuf, String> {
    let path = ytdlp();
    if path.is_file() {
        return Ok(path);
    }
    S.lock().unwrap().loading = "Preparando o player (baixando o yt-dlp, uma vez só)…".into();
    let asset = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp_linux" };
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let part = path.with_extension("part");
    let ok = curl().args(["-sSfL", "--max-time", "300", "-o"]).arg(&part).arg(format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}"))
        .status().is_ok_and(|s| s.success());
    if !ok {
        return Err("Não consegui baixar o yt-dlp (sem internet?)".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755));
    }
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn cache() -> PathBuf {
    std::env::temp_dir().join("orkestri-music")
}

/// Song `id`'s audio (m4a) in the cache, fetched by yt-dlp unless it is there; once yt-dlp fails it updates itself and
/// tries again. The cache keeps the 30 newest songs.
fn fetch(id: &str) -> Result<PathBuf, String> {
    let dir = cache();
    let file = dir.join(format!("{id}.m4a"));
    if file.is_file() {
        return Ok(file);
    }
    let _ = std::fs::create_dir_all(&dir);
    let exe = ensure_ytdlp()?;
    let cookies = S.lock().unwrap().cookies.clone().map(|k| {
        let path = dir.join(format!("cookies-{}.txt", std::process::id()));
        let _ = std::fs::write(&path, netscape(&k));
        path
    });
    let run = || {
        use ork_os::NoWindow;
        let mut c = std::process::Command::new(&exe);
        c.no_window().args(["-q", "--no-warnings", "--no-playlist", "-f", "140/bestaudio[ext=m4a]", "-o"]).arg(dir.join("%(id)s.%(ext)s"));
        if let Some(k) = &cookies {
            c.arg("--cookies").arg(k);
        }
        c.arg(format!("{ORIGIN}/watch?v={id}")).output()
    };
    let mut out = run().map_err(|e| format!("yt-dlp: {e}"))?;
    if !out.status.success() {
        use ork_os::NoWindow;
        let _ = std::process::Command::new(&exe).no_window().arg("-U").output();
        out = run().map_err(|e| format!("yt-dlp: {e}"))?;
    }
    if let Some(k) = cookies {
        let _ = std::fs::remove_file(k);
    }
    if !file.is_file() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Não consegui tocar essa música ({})", why.lines().last().unwrap_or("sem resposta").trim()));
    }
    prune(&dir, 30);
    Ok(file)
}

fn prune(dir: &Path, keep: usize) {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "m4a"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, f) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(f);
    }
}

/// The thread that owns the sound device and the player (rodio's are not Send): commands in, position and end out.
fn start() -> mpsc::Sender<Cmd> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        let sink = match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut s) => { s.log_on_drop(false); s }
            Err(e) => {
                S.lock().unwrap().error = format!("Sem saída de som: {e}");
                return;
            }
        };
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_volume(volume());
        let mut loaded = false;
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(Cmd::Play(path)) => {
                    player.clear();
                    match std::fs::File::open(&path).map_err(|e| e.to_string()).and_then(|f| rodio::Decoder::try_from(f).map_err(|e| e.to_string())) {
                        Ok(source) => {
                            player.append(source);
                            player.play();
                            loaded = true;
                            let mut s = S.lock().unwrap();
                            s.playing = true;
                            s.pos = 0.0;
                        }
                        Err(e) => S.lock().unwrap().error = format!("Não consegui abrir o áudio: {e}"),
                    }
                }
                Ok(Cmd::Pause) => { player.pause(); S.lock().unwrap().playing = false; }
                Ok(Cmd::Resume) => { player.play(); S.lock().unwrap().playing = loaded; }
                Ok(Cmd::Seek(secs)) => { let _ = player.try_seek(Duration::from_secs_f32(secs.max(0.0))); }
                Ok(Cmd::Stop) => { player.clear(); loaded = false; S.lock().unwrap().playing = false; }
                Ok(Cmd::Volume(v)) => player.set_volume(v),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            let ended = loaded && player.empty();
            {
                let mut s = S.lock().unwrap();
                if loaded {
                    s.pos = player.get_pos().as_secs_f32();
                }
            }
            if ended {
                loaded = false;
                next(true);
            }
        }
    });
    tx
}

fn send(cmd: Cmd) {
    let mut s = S.lock().unwrap();
    let tx = s.commands.get_or_insert_with(start).clone();
    drop(s);
    let _ = tx.send(cmd);
}

/// Plays item `at` of `queue` (it becomes the list next and back walk): fetched on a thread, then played; the next
/// song fetched ahead.
pub fn play(queue: Vec<Item>, at: usize) {
    let Some(item) = queue.get(at).cloned() else { return };
    let turn = {
        let mut s = S.lock().unwrap();
        s.queue = queue.clone();
        s.at = Some(at);
        s.loading = "Carregando…".into();
        s.error.clear();
        s.turn += 1;
        s.turn
    };
    send(Cmd::Stop);
    std::thread::spawn(move || {
        let got = fetch(&item.id);
        let mut s = S.lock().unwrap();
        if s.turn != turn {
            return;
        }
        s.loading.clear();
        match got {
            Ok(path) => {
                drop(s);
                send(Cmd::Play(path));
                if let Some(next) = queue.get(at + 1) {
                    let _ = fetch(&next.id);
                }
            }
            Err(e) => s.error = e,
        }
    });
}

pub fn toggle() {
    let (playing, has) = { let s = S.lock().unwrap(); (s.playing, s.at.is_some()) };
    if has {
        send(if playing { Cmd::Pause } else { Cmd::Resume });
    }
}

pub fn pause() {
    send(Cmd::Pause);
}

pub fn resume() {
    send(Cmd::Resume);
}

/// The next song of the list (`ended`: the last one ended; at the list's end it stops).
pub fn next(ended: bool) {
    let (queue, at) = { let s = S.lock().unwrap(); (s.queue.clone(), s.at) };
    match at {
        Some(i) if i + 1 < queue.len() => play(queue, i + 1),
        _ if ended => S.lock().unwrap().playing = false,
        _ => {}
    }
}

/// Back to the start of the song, or to the one before when it is in its first three seconds.
pub fn prev() {
    let (queue, at, pos) = { let s = S.lock().unwrap(); (s.queue.clone(), s.at, s.pos) };
    match at {
        Some(i) if pos < 3.0 && i > 0 => play(queue, i - 1),
        Some(_) => send(Cmd::Seek(0.0)),
        None => {}
    }
}

pub fn seek(secs: f32) {
    send(Cmd::Seek(secs));
}

pub fn set_volume(level: f32) {
    S.lock().unwrap().volume = Some(level);
    send(Cmd::Volume(level));
}

pub fn volume() -> f32 {
    S.lock().unwrap().volume.unwrap_or(1.0)
}

/// What plays here: the song, playing or not, where it is.
pub fn now() -> Option<(Item, bool, f32)> {
    let s = S.lock().unwrap();
    let item = s.queue.get(s.at?)?.clone();
    Some((item, s.playing, s.pos))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    // BUGS #386: a search answer read as the card lists it (the shape of 2026-11-28), and the sign-in's header.
    #[test]
    fn innertube_rows_become_songs() {
        let row = |id: &str, name: &str, sub: &str| json!({ "musicResponsiveListItemRenderer": {
            "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": name }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": sub }] } } }],
            "playlistItemData": { "videoId": id },
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [{ "url": "small" }, { "url": "big" }] } } } } });
        let v = json!({ "contents": [row("R73", "P do Pecado (Ao Vivo)", "Grupo Menos É Mais • P do Pecado • 3:13"), row("x", "", "y")] });
        let songs = super::songs_of(&v);
        assert_eq!(songs.len(), 1);
        assert_eq!((songs[0].id.as_str(), songs[0].sub.as_str(), songs[0].secs, songs[0].cover.as_str()), ("R73", "Grupo Menos É Mais • P do Pecado", 193.0, "big"));
        assert_eq!(super::seconds("1:02:03"), Some(3723.0));
        assert_eq!(super::header_of(&[("SID".into(), "a".into())]), None);
        assert_eq!(super::header_of(&[("SAPISID".into(), "b".into()), ("SID".into(), "a".into())]).as_deref(), Some("SAPISID=b; SID=a"));
        assert!(super::auth("SID=a; SAPISID=b").is_some_and(|a| a.starts_with("SAPISIDHASH ")));
    }
}
