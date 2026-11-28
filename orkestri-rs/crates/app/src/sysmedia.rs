// Own (owner request 2026-11-28, BUGS #386): what plays on this computer in any app (Spotify's app, a browser, a
// player), read from the system's media controls, with its cover, and its buttons pressed: Windows' Global System Media
// Transport Controls, Linux's MPRIS through `playerctl`. No sign-in; it searches nothing.
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default, PartialEq)]
pub struct Now {
    pub title: String,
    pub artist: String,
    /// The app that plays it, as the person knows it (Spotify, Navegador, …).
    pub app: String,
    pub playing: bool,
    /// Its cover, a file on this computer (empty without one).
    pub cover: String,
}

struct State {
    now: Option<Now>,
    asked: Option<Instant>,
    asking: bool,
}

static S: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { now: None, asked: None, asking: false }));

/// What plays, read again on a thread once 1.5 s old (the window drawn again when it changes).
pub fn now(ctx: &eframe::egui::Context) -> Option<Now> {
    let mut s = S.lock().unwrap();
    if !s.asking && s.asked.is_none_or(|a| a.elapsed() > Duration::from_millis(1500)) {
        s.asking = true;
        s.asked = Some(Instant::now());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let got = read().map(with_cover);
            let mut s = S.lock().unwrap();
            let changed = s.now != got;
            s.now = got;
            s.asking = false;
            drop(s);
            if changed {
                ctx.request_repaint();
            }
        });
    }
    ctx.request_repaint_after(Duration::from_millis(1500));
    s.now.clone()
}

/// What plays now, read on the caller's thread (an agent's question).
pub fn read_now() -> Option<Now> {
    read().map(with_cover)
}

/// Own (owner request 2026-11-28): a cover always: when the app gives none, the first YouTube Music song of its title
/// and artist (asked once per song).
fn with_cover(mut n: Now) -> Now {
    static FOUND: LazyLock<Mutex<std::collections::HashMap<String, String>>> = LazyLock::new(Mutex::default);
    if n.cover.is_empty() {
        let key = format!("{} {}", n.title, n.artist);
        let known = FOUND.lock().unwrap().get(&key).cloned();
        n.cover = known.unwrap_or_else(|| {
            let found = crate::ytmusic::search(&key).ok().and_then(|l| l.into_iter().next()).map(|i| i.cover).unwrap_or_default();
            FOUND.lock().unwrap().insert(key, found.clone());
            found
        });
    }
    n
}

/// The app's name from its id: an exe's name, a Store app's family, a browser said as one.
fn app_name(id: &str) -> String {
    let low = id.to_lowercase();
    for (k, name) in [("spotify", "Spotify"), ("chrome", "Navegador"), ("msedge", "Navegador"), ("firefox", "Navegador"), ("brave", "Navegador"), ("opera", "Navegador"),
        ("vlc", "VLC"), ("zune", "Media Player"), ("music", "Música"), ("deezer", "Deezer"), ("tidal", "TIDAL"), ("orkestri", "Orkestri")] {
        if low.contains(k) {
            return name.into();
        }
    }
    // A browser's installed site (a PWA) goes by a hex id of its own.
    if id.len() >= 12 && id.chars().all(|c| c.is_ascii_hexdigit()) {
        return "Navegador".into();
    }
    let base = id.rsplit(['\\', '/', '!']).next().unwrap_or(id);
    base.trim_end_matches(".exe").split('_').next().unwrap_or(base).to_owned()
}

/// A cover's bytes kept as a file under a name of its own (the same bytes, the same file).
fn keep_cover(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let dir = std::env::temp_dir().join("orkestri-covers");
    let _ = std::fs::create_dir_all(&dir);
    // Named by its kind, as the picture loader goes by the name (a JPEG or a PNG, the bytes' own guess).
    let ext = image::guess_format(bytes).ok().and_then(|f| f.extensions_str().first().copied()).unwrap_or("png");
    let path = dir.join(format!("sys-{}.{ext}", &ork_ext::sha256_hex(bytes)[..24]));
    if !path.is_file() && std::fs::write(&path, bytes).is_err() {
        return String::new();
    }
    path.display().to_string()
}

#[cfg(windows)]
fn session() -> Option<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) };
    Manager::RequestAsync().ok()?.get().ok()?.GetCurrentSession().ok()
}

#[cfg(windows)]
fn read() -> Option<Now> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
    let s = session()?;
    let p = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = p.Title().ok()?.to_string();
    if title.is_empty() {
        return None;
    }
    let playing = s.GetPlaybackInfo().ok().and_then(|i| i.PlaybackStatus().ok()) == Some(Status::Playing);
    let cover = p.Thumbnail().ok().and_then(|r| {
        use windows::Storage::Streams::DataReader;
        let stream = r.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()? as u32;
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        reader.LoadAsync(size).ok()?.get().ok()?;
        let mut bytes = vec![0u8; size as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        Some(keep_cover(&bytes))
    }).unwrap_or_default();
    Some(Now { title, artist: p.Artist().map(|a| a.to_string()).unwrap_or_default(), app: app_name(&s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default()), playing, cover })
}

/// play, pause, next, prev on what plays.
#[cfg(windows)]
pub fn act(action: &str) {
    let action = action.to_owned();
    std::thread::spawn(move || {
        let Some(s) = session() else { return };
        let _ = match action.as_str() {
            "play" => s.TryPlayAsync().map(|a| a.get()),
            "pause" => s.TryPauseAsync().map(|a| a.get()),
            "next" => s.TrySkipNextAsync().map(|a| a.get()),
            "prev" => s.TrySkipPreviousAsync().map(|a| a.get()),
            _ => return,
        };
        S.lock().unwrap().asked = None; // read again at once
    });
}

#[cfg(unix)]
fn read() -> Option<Now> {
    let out = std::process::Command::new("playerctl").args(["metadata", "--format", "{{status}}\t{{title}}\t{{artist}}\t{{mpris:artUrl}}\t{{playerName}}"]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() < 5 || f[1].is_empty() {
        return None;
    }
    let art = f[3];
    let cover = match art.strip_prefix("file://") {
        Some(path) => path.to_owned(),
        None => crate::ytmusic::cover_file(art),
    };
    Some(Now { title: f[1].into(), artist: f[2].into(), app: app_name(f[4]), playing: f[0] == "Playing", cover })
}

#[cfg(unix)]
pub fn act(action: &str) {
    let arg = match action { "play" => "play", "pause" => "pause", "next" => "next", "prev" => "previous", _ => return };
    let _ = std::process::Command::new("playerctl").arg(arg).spawn();
    S.lock().unwrap().asked = None;
}

#[cfg(test)]
mod tests {
    #[test]
    fn apps_are_named_as_people_know_them() {
        assert_eq!(super::app_name("Spotify.exe"), "Spotify");
        assert_eq!(super::app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(super::app_name("MSEdge"), "Navegador");
        assert_eq!(super::app_name("C:\\Apps\\foobar2000.exe"), "foobar2000");
        assert_eq!(super::app_name("308046B0AF4A39CB"), "Navegador");
    }
}
