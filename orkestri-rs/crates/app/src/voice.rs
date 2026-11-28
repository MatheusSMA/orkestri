// Own (owner request 2026-11-24, BUGS #192): dictation and spoken replies, as OrkestraAI does them: sherpa-onnx with
// local models, downloaded once into the profile (`voice/`), offline after. Its command-line programs run them (no
// native library in the app): speech to text by NVIDIA Parakeet TDT 0.6B v3 (it finds the language itself), replies
// read aloud by Supertonic 3 (Portuguese). The microphone is recorded here (winmm waveIn, 16 kHz mono) from the first
// press of the composer's microphone to the second (15 min at most); the text goes into the composer, not sent. The
// speaker of a terminal reads its agent's next answers aloud (the chat's last reply once the agent stops working).
// ponytail: the programs run per use (a model loads in a second or two); a resident server is the upgrade.
use ork_os::NoWindow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const RELEASE: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
/// What is downloaded: (archive URL, the folder it unpacks to).
#[cfg(windows)]
const PARTS: [(&str, &str); 4] = [
    ("v2.0.3/sherpa-onnx-v2.0.3-win-x64-shared-MD-Release.tar.bz2", "sherpa-onnx-v2.0.3-win-x64-shared-MD-Release"),
    ("asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"),
    // Own (owner request 2026-11-25, BUGS #241): Brazilian Portuguese (Piper's Faber) in place of Supertonic's European one;
    // sherpa-onnx 2 reads Piper only with a lexicon (it dropped espeak-ng), so the speech runs on 1.13.8, the last with it.
    ("tts-models/vits-piper-pt_BR-faber-medium.tar.bz2", "vits-piper-pt_BR-faber-medium"),
    ("v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2", "sherpa-onnx-v1.13.8-win-x64-shared-MD-Release"),
];
/// Own (owner request 2026-11-27, BUGS #353): the same models, sherpa-onnx's Linux builds.
#[cfg(unix)]
const PARTS: [(&str, &str); 4] = [
    ("v2.0.3/sherpa-onnx-v2.0.3-linux-x64-shared.tar.bz2", "sherpa-onnx-v2.0.3-linux-x64-shared"),
    ("asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"),
    ("tts-models/vits-piper-pt_BR-faber-medium.tar.bz2", "vits-piper-pt_BR-faber-medium"),
    ("v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared.tar.bz2", "sherpa-onnx-v1.13.8-linux-x64-shared"),
];

/// A sherpa-onnx program of pack `part`: on Linux its shared libraries are beside it in `lib`.
fn sherpa(part: usize, name: &str) -> std::process::Command {
    let dir = folder().join(PARTS[part].1);
    let mut c = std::process::Command::new(dir.join("bin").join(ork_os::exe(name)));
    if cfg!(unix) {
        c.env("LD_LIBRARY_PATH", dir.join("lib"));
    }
    c.no_window();
    c
}

/// Own (owner report 2026-11-27, BUGS #357): what is being said, by number: `hush` moves it on, and whatever speech
/// began before (its synthesis, its sound, the system's voice) stops.
static SPOKEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn spoken() -> u64 {
    SPOKEN.load(std::sync::atomic::Ordering::SeqCst)
}

/// Stops every reply being read aloud (the speaker pressed again).
pub fn hush() {
    SPOKEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Media::Audio::{PlaySoundW, SND_FLAGS};
        let _ = PlaySoundW(windows::core::PCWSTR::null(), None, SND_FLAGS(0));
    }
}

/// A program of speech run to its end, or killed once `hush` moved past `turn`: whether it ended well.
fn run_spoken(command: &mut std::process::Command, turn: u64) -> bool {
    let Ok(mut child) = command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() else { return false };
    wait_spoken(&mut child, turn)
}

fn wait_spoken(child: &mut std::process::Child, turn: u64) -> bool {
    loop {
        if spoken() != turn {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
}

/// A WAV played to its end (unless hushed): Windows' PlaySound, PulseAudio's paplay or ALSA's aplay on Linux.
fn play(wav: &std::path::Path, turn: u64) {
    if spoken() != turn {
        return;
    }
    #[cfg(windows)]
    {
        // Played on its own (a sound played in wait cannot be stopped from another thread), waited for as long as the
        // WAV lasts (its header's byte rate) while not hushed; `hush` stops it.
        use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME};
        let bytes = std::fs::metadata(wav).map_or(0, |m| m.len());
        let rate = std::fs::read(wav).ok().and_then(|h| h.get(28..32).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))).filter(|r| *r > 0).unwrap_or(32000);
        let lasts = std::time::Instant::now() + std::time::Duration::from_secs_f64(bytes.saturating_sub(44) as f64 / rate as f64 + 0.2);
        unsafe { let _ = PlaySoundW(&windows::core::HSTRING::from(wav.as_os_str()), None, SND_FILENAME | SND_ASYNC); }
        while std::time::Instant::now() < lasts && spoken() == turn {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    #[cfg(unix)]
    {
        if !run_spoken(std::process::Command::new("paplay").arg(wav), turn) && spoken() == turn {
            run_spoken(std::process::Command::new("aplay").arg("-q").arg(wav), turn);
        }
    }
}
/// The voice of the pack before BUGS #241, removed once the new one is in.
const OLD_VOICE: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
pub const SIZE_MB: u32 = 600;
const MAX_SECONDS: usize = 15 * 60;

pub fn folder() -> PathBuf {
    crate::bridge::webview_folder().parent().map(|p| p.join("voice")).unwrap_or_else(|| std::env::temp_dir().join("orkestri-voice"))
}

/// Own (owner request 2026-11-24, BUGS #223): the bytes the voice pack takes on disk (0 when not downloaded).
pub fn size_on_disk() -> u64 {
    fn walk(dir: &std::path::Path) -> u64 {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => walk(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        }).sum()
    }
    walk(&folder())
}

/// The voice pack removed from disk (the microphone downloads it again when pressed).
pub fn remove() -> Result<(), String> {
    match std::fs::remove_dir_all(folder()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Own (BUGS #229): Configurações › Geral › Sistema, scrolled to Voz (once), where the pack is explained and downloaded.
pub static TO_SETTINGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn show_settings(app: &mut crate::App) {
    crate::settings::open_at(app, "general", "system");
    TO_SETTINGS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// What the download is doing now ("1/3"), or None.
pub fn downloading() -> Option<String> {
    match &state().lock().unwrap().phase { Phase::Downloading(step) => Some(step.clone()), _ => None }
}

/// Own (BUGS #336): what hearing needs (the program and the speech model), for Wire's recordings.
pub fn can_hear() -> bool {
    PARTS[..2].iter().all(|(_, dir)| folder().join(dir).join(".complete").is_file())
}

/// Every part downloaded and unpacked.
pub fn ready() -> bool {
    PARTS.iter().all(|(_, dir)| folder().join(dir).join(".complete").is_file())
}

#[derive(Default, Clone, PartialEq, Debug)]
pub enum Phase {
    #[default]
    Idle,
    Downloading(String),
    Recording,
    Transcribing,
    /// The text heard, for the composer of this terminal.
    Heard(String),
    Failed(String),
}

#[derive(Default)]
struct State {
    phase: Phase,
    /// The terminal the microphone records for.
    terminal: Option<String>,
    stop: Option<Arc<Mutex<bool>>>,
    /// The terminals whose replies are read aloud: their workspace and the last reply read of each (None until the first
    /// reply is seen: what was there when the speaker came on is not read).
    speaking: std::collections::HashMap<String, (String, Option<String>)>,
    /// Own (owner request 2026-11-24, BUGS #224): while recording, its start, the loudness of the last quarter second
    /// (0..1) and whether Ctrl+Space holds it (then no pause ends it).
    started: Option<std::time::Instant>,
    level: f32,
    held: bool,
}

/// Own (BUGS #224): what the recording shows: seconds since its start and the loudness now (0..1).
pub fn recording_of(terminal: &str) -> Option<(f32, f32, bool)> {
    let s = state().lock().unwrap();
    (s.phase == Phase::Recording && s.terminal.as_deref() == Some(terminal)).then(|| (s.started.map_or(0.0, |t| t.elapsed().as_secs_f32()), s.level, s.held))
}

/// Own (BUGS #224): Ctrl+Space: held, it records for `terminal` (no pause ends it); let go, it stops and transcribes.
pub fn hold(terminal: &str, down: bool, ctx: &eframe::egui::Context) {
    let recording = recording_of(terminal).is_some();
    if down && !recording {
        toggle(terminal, ctx);
        state().lock().unwrap().held = true;
    } else if !down && recording && state().lock().unwrap().held {
        toggle(terminal, ctx);
    }
}

fn state() -> &'static Mutex<State> {
    static S: std::sync::OnceLock<Mutex<State>> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

pub fn phase_of(terminal: &str) -> Phase {
    let s = state().lock().unwrap();
    if s.terminal.as_deref() == Some(terminal) || matches!(s.phase, Phase::Downloading(_)) { s.phase.clone() } else { Phase::Idle }
}

/// The text heard for `terminal`, once.
pub fn take_heard(terminal: &str) -> Option<String> {
    let mut s = state().lock().unwrap();
    if s.terminal.as_deref() != Some(terminal) {
        return None;
    }
    if let Phase::Heard(text) = &s.phase {
        let text = text.clone();
        s.phase = Phase::Idle;
        s.terminal = None;
        return Some(text);
    }
    None
}

pub fn clear_failure(terminal: &str) {
    let mut s = state().lock().unwrap();
    if s.terminal.as_deref() == Some(terminal) && matches!(s.phase, Phase::Failed(_)) {
        s.phase = Phase::Idle;
    }
}

fn set(phase: Phase, ctx: &eframe::egui::Context) {
    state().lock().unwrap().phase = phase;
    ctx.request_repaint();
}

/// The models fetched with the system's curl.exe and unpacked with its tar.exe, each part marked done once whole.
pub fn download(ctx: &eframe::egui::Context) {
    download_parts(ctx, PARTS.to_vec(), |_| {});
}

/// Own (owner request 2026-11-27, BUGS #362): Whisper Turbo (sherpa-onnx's export, int8 kept), for a dictation that
/// takes Portuguese with English terms: the PC's and the phone's.
const WHISPER: (&str, &str) = ("asr-models/sherpa-onnx-whisper-turbo.tar.bz2", "sherpa-onnx-whisper-turbo");
pub const WHISPER_MB: u32 = 560;

/// The marker of the chosen model: present, dictation goes to Whisper.
fn whisper_marker() -> PathBuf {
    folder().join("ditado-whisper")
}

pub fn whisper_ready() -> bool {
    folder().join(WHISPER.1).join(".complete").is_file()
}

/// Whether dictation goes to Whisper (chosen and downloaded).
pub fn whisper_on() -> bool {
    whisper_marker().is_file() && whisper_ready()
}

/// Dictation's model: Whisper (downloaded first if needed, then chosen) or the pack's Parakeet.
pub fn use_whisper(on: bool, ctx: &eframe::egui::Context) {
    if !on {
        let _ = std::fs::remove_file(whisper_marker());
        return;
    }
    let _ = std::fs::create_dir_all(folder());
    let _ = std::fs::write(whisper_marker(), "");
    if !whisper_ready() {
        // Only what dictation reads: the int8 encoder and decoder and the tokens (the float copies are 1.5 GB).
        download_parts(ctx, vec![WHISPER], |dir| {
            for extra in ["turbo-encoder.onnx", "turbo-encoder.weights", "turbo-decoder.onnx", "test_wavs"] {
                let _ = std::fs::remove_file(dir.join(extra)).or_else(|_| std::fs::remove_dir_all(dir.join(extra)));
            }
        });
    }
}

/// Whether dictation is Whisper (its marker), downloaded or not.
pub fn whisper_chosen() -> bool {
    whisper_marker().is_file()
}

/// Downloads and unpacks `parts` with the dictation's progress; `after` runs on each part's folder once it is in.
fn download_parts(ctx: &eframe::egui::Context, parts: Vec<(&'static str, &'static str)>, after: fn(&std::path::Path)) {
    {
        let mut s = state().lock().unwrap();
        if matches!(s.phase, Phase::Downloading(_)) {
            return;
        }
        s.phase = Phase::Downloading(String::new());
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let root = folder();
        let _ = std::fs::create_dir_all(&root);
        for (i, (url, dir)) in parts.iter().enumerate() {
            if root.join(dir).join(".complete").is_file() {
                continue;
            }
            set(Phase::Downloading(format!("{}/{}", i + 1, parts.len())), &ctx);
            let archive = root.join(format!("part-{i}.tar.bz2"));
            let got = std::process::Command::new(ork_os::system_tool("curl")).no_window().args(["-sSL", "--fail", "-o"]).arg(&archive).arg(format!("{RELEASE}/{url}")).status();
            let unpacked = got.is_ok_and(|s| s.success())
                && std::process::Command::new(ork_os::system_tool("tar")).no_window().arg("-xjf").arg(&archive).arg("-C").arg(&root).status().is_ok_and(|s| s.success());
            let _ = std::fs::remove_file(&archive);
            if unpacked {
                after(&root.join(dir));
            }
            if !unpacked || std::fs::write(root.join(dir).join(".complete"), "").is_err() {
                set(Phase::Failed("Não foi possível baixar os modelos de voz (verifique a internet e o espaço livre)".into()), &ctx);
                return;
            }
        }
        let _ = std::fs::remove_dir_all(root.join(OLD_VOICE));
        set(Phase::Idle, &ctx);
    });
}

/// Own (owner request 2026-11-27, BUGS #358): Handy (handy.computer, MIT), the dictation app, when it is installed:
/// on PATH, or where its installers put it.
pub fn handy() -> Option<PathBuf> {
    // Own (owner request 2026-11-27, BUGS #359): the copy the store's extension prepared, first.
    if let Some((app, (dir, spec))) = HANDY.lock().unwrap().clone() {
        let text = |p: &std::path::Path| p.to_string_lossy().into_owned();
        let exe = spec["controller"]["command"].as_str().unwrap_or_default().replace("${appPath}", &text(&app)).replace("${extensionPath}", &text(&dir));
        let exe = PathBuf::from(exe);
        if exe.is_file() {
            return Some(exe);
        }
    }
    let person = PathBuf::from(crate::app_bridge::user_profile());
    let mut places: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(ork_os::exe("handy"))).collect()).unwrap_or_default();
    if cfg!(windows) {
        places.extend(std::env::var_os("ProgramFiles").map(|d| PathBuf::from(d).join("Handy").join("handy.exe")));
        places.push(person.join("AppData").join("Local").join("Programs").join("Handy").join("handy.exe"));
        places.push(person.join("AppData").join("Local").join("Handy").join("handy.exe"));
    } else {
        places.extend(["/usr/bin/handy", "/usr/local/bin/handy"].map(PathBuf::from));
    }
    places.into_iter().find(|p| p.is_file())
}

/// The program folder (`${appPath}`) orkestri.handy prepared, with its folder and card entry.
static HANDY: Mutex<Option<(PathBuf, (PathBuf, serde_json::Value))>> = Mutex::new(None);

/// orkestri.handy's preparation ended: where its Handy is (None: it failed or has no download).
pub fn handy_prepared(app: Option<PathBuf>, controller: (PathBuf, serde_json::Value)) {
    *HANDY.lock().unwrap() = app.map(|a| (a, controller));
}

/// Dictation by Handy: its recording toggled (`--toggle-transcription`, the running Handy takes it, or it starts and
/// records); it pastes what it heard into the field that has the keyboard, the terminal's composer.
pub fn handy_toggle() -> Result<(), String> {
    let exe = handy().ok_or("O Handy não está instalado (handy.computer)")?;
    std::process::Command::new(exe).arg("--toggle-transcription").envs(crate::desktop_host::person_homes()).no_window().spawn().map(drop).map_err(|e| e.to_string())
}

/// Own (owner request 2026-11-27, BUGS #358): the person's words file (`palavras.txt` in the voice folder): one word a
/// line as it is written (`deploy`), or `heard = meant` (`comite = commit`).
pub fn words_file() -> PathBuf {
    folder().join("palavras.txt")
}

const WORDS_START: &str = "# Palavras do ditado: uma por linha, como se escrevem (deploy, commit, branch),\n# ou o que o ditado ouve = o que você quis dizer (comite = commit).\n# Uma palavra ouvida quase igual (uma letra de diferença, 5 letras ou mais) vira a da lista.\n";

/// The words file, made with its explanation the first time.
pub fn open_words() -> Result<(), String> {
    let file = words_file();
    if !file.is_file() {
        std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
        std::fs::write(&file, format!("{WORDS_START}deploy\ncommit\nbranch\nmerge\npush\npull request\nbuild\nrelease\nworkspace\nprompt\npool request = pull request\n")).map_err(|e| e.to_string())?;
    }
    crate::desktop_host::open_as_person(&file.to_string_lossy())
}

/// What was heard with the person's words put back: each `heard = meant` replaced (whole words, any case), then a word
/// of 5 letters or more one letter away from a listed one taken as it (Portuguese dictation of English terms).
pub fn with_words(text: &str, list: &str) -> String {
    let (mut pairs, mut words): (Vec<(String, String)>, Vec<String>) = (vec![], vec![]);
    for line in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match line.split_once('=') {
            Some((heard, meant)) => pairs.push((heard.trim().to_lowercase(), meant.trim().to_owned())),
            None => words.push(line.to_owned()),
        }
    }
    let mut out = text.to_owned();
    for (heard, meant) in &pairs {
        out = replace_words(&out, heard, meant);
    }
    let close = |a: &str, b: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for i in 1..=a.len() {
            let mut prev = row[0];
            row[0] = i;
            for j in 1..=b.len() {
                let cur = row[j];
                row[j] = (row[j] + 1).min(row[j - 1] + 1).min(prev + (a[i - 1] != b[j - 1]) as usize);
                prev = cur;
            }
        }
        row[b.len()]
    };
    out.split_inclusive(|c: char| !c.is_alphanumeric()).map(|piece| {
        let word: String = piece.chars().take_while(|c| c.is_alphanumeric()).collect();
        let lower = word.to_lowercase();
        let found = (word.chars().count() >= 5).then(|| words.iter().filter(|w| !w.contains(' ')).find(|w| w.to_lowercase() != lower && close(&lower, &w.to_lowercase()) <= 1)).flatten();
        match found {
            Some(w) => format!("{w}{}", &piece[word.len()..]),
            None => piece.to_owned(),
        }
    }).collect()
}

fn replace_words(text: &str, heard: &str, meant: &str) -> String {
    let lower = text.to_lowercase();
    if heard.is_empty() || lower.len() != text.len() {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut at = 0;
    while let Some(found) = lower[at..].find(heard) {
        let start = at + found;
        let end = start + heard.len();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&text[at..start]);
        if edge(text[..start].chars().next_back()) && edge(text[end..].chars().next()) { out.push_str(meant) } else { out.push_str(&text[start..end]) }
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// The first press records for `terminal`, the second stops and transcribes.
pub fn toggle(terminal: &str, ctx: &eframe::egui::Context) {
    let mut s = state().lock().unwrap();
    if s.phase == Phase::Recording && s.terminal.as_deref() == Some(terminal) {
        if let Some(stop) = s.stop.take() {
            *stop.lock().unwrap() = true;
        }
        return;
    }
    if matches!(s.phase, Phase::Recording | Phase::Transcribing | Phase::Downloading(_)) {
        return;
    }
    let stop = Arc::new(Mutex::new(false));
    s.phase = Phase::Recording;
    s.terminal = Some(terminal.to_owned());
    s.stop = Some(stop.clone());
    s.started = Some(std::time::Instant::now());
    s.level = 0.0;
    s.held = false;
    drop(s);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let samples = match record(&stop, &ctx) {
            Ok(s) => s,
            Err(e) => return set(Phase::Failed(e), &ctx),
        };
        // Silence (or a press and nothing said) is not sent to the model.
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        if samples.len() < 8000 || peak < 600 {
            return set(Phase::Failed("Nada foi ouvido".into()), &ctx);
        }
        set(Phase::Transcribing, &ctx);
        let wav = folder().join("ditado.wav");
        let words = std::fs::read_to_string(words_file()).unwrap_or_default();
        let result = write_wav(&wav, &samples).and_then(|_| transcribe(&wav)).map(|t| with_words(&t, &words));
        set(match result { Ok(text) if !text.trim().is_empty() => Phase::Heard(text.trim().to_owned()), Ok(_) => Phase::Failed("Nada foi ouvido".into()), Err(e) => Phase::Failed(e) }, &ctx);
    });
}

/// The microphone (the system's default), 16 kHz mono 16 bit, until `stop` (15 min at most).
/// Own (BUGS #224): what ends a recording by itself: 4 s quiet after the person spoke, or 10 s with nothing said.
const PAUSE_SECONDS: f32 = 4.0;
const NOTHING_SECONDS: f32 = 10.0;
/// The loudness (peak of a quarter second) above which someone speaks.
const SPEECH: u16 = 1500;

/// Own (BUGS #353): Linux: the microphone through PulseAudio's parec (ALSA's arecord without it), 16 kHz mono, the same
/// pauses ending it as on Windows.
#[cfg(unix)]
fn record(stop: &Arc<Mutex<bool>>, ctx: &eframe::egui::Context) -> Result<Vec<i16>, String> {
    use std::io::Read;
    const RATE: usize = 16_000;
    let spawn = |program: &str, args: &[&str]| std::process::Command::new(program).args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn();
    let mut child = spawn("parec", &["--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=100"])
        .or_else(|_| spawn("arecord", &["-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw"]))
        .map_err(|_| "Nenhum microfone disponível (instale pulseaudio-utils ou alsa-utils)".to_string())?;
    let mut input = child.stdout.take().ok_or("Nenhum microfone disponível")?;
    let (tell, told) = std::sync::mpsc::channel::<Vec<i16>>();
    std::thread::spawn(move || {
        let mut chunk = vec![0u8; 8000]; // a quarter of a second
        while let Ok(()) = input.read_exact(&mut chunk) {
            if tell.send(chunk.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect()).is_err() {
                break;
            }
        }
    });
    let mut out: Vec<i16> = vec![];
    let begun = std::time::Instant::now();
    let (mut spoke, mut last_voice) = (false, std::time::Instant::now());
    while !*stop.lock().unwrap() && out.len() < MAX_SECONDS * RATE {
        while let Ok(got) = told.try_recv() {
            let peak = got.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            if peak > SPEECH {
                (spoke, last_voice) = (true, std::time::Instant::now());
            }
            state().lock().unwrap().level = (peak as f32 / 12000.0).min(1.0);
            ctx.request_repaint();
            out.extend_from_slice(&got);
        }
        let held = state().lock().unwrap().held;
        if !held && ((spoke && last_voice.elapsed().as_secs_f32() > PAUSE_SECONDS) || (!spoke && begun.elapsed().as_secs_f32() > NOTHING_SECONDS)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    while let Ok(got) = told.try_recv() {
        out.extend_from_slice(&got);
    }
    Ok(out)
}

#[cfg(windows)]
fn record(stop: &Arc<Mutex<bool>>, ctx: &eframe::egui::Context) -> Result<Vec<i16>, String> {
    use windows::Win32::Media::Audio::*;
    const RATE: u32 = 16_000;
    let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
    let mut device = HWAVEIN::default();
    if unsafe { waveInOpen(Some(&mut device), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) } != 0 {
        return Err("Nenhum microfone disponível".into());
    }
    const CHUNK: usize = 4000; // a quarter of a second
    let mut buffers: Vec<Vec<i16>> = (0..6).map(|_| vec![0i16; CHUNK]).collect();
    let mut headers: Vec<WAVEHDR> = buffers.iter_mut().map(|b| WAVEHDR { lpData: windows::core::PSTR(b.as_mut_ptr().cast()), dwBufferLength: (CHUNK * 2) as u32, ..Default::default() }).collect();
    let size = std::mem::size_of::<WAVEHDR>() as u32;
    for h in headers.iter_mut() {
        unsafe {
            waveInPrepareHeader(device, h, size);
            waveInAddBuffer(device, h, size);
        }
    }
    unsafe { waveInStart(device) };
    let mut out: Vec<i16> = vec![];
    let begun = std::time::Instant::now();
    let (mut spoke, mut last_voice) = (false, std::time::Instant::now());
    while !*stop.lock().unwrap() && out.len() < MAX_SECONDS * RATE as usize {
        for (h, b) in headers.iter_mut().zip(buffers.iter()) {
            if h.dwFlags & WHDR_DONE != 0 {
                let got = &b[..(h.dwBytesRecorded as usize / 2).min(CHUNK)];
                let peak = got.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
                if peak > SPEECH {
                    (spoke, last_voice) = (true, std::time::Instant::now());
                }
                state().lock().unwrap().level = (peak as f32 / 12000.0).min(1.0);
                ctx.request_repaint();
                out.extend_from_slice(got);
                h.dwFlags &= !WHDR_DONE;
                unsafe { waveInAddBuffer(device, h, size) };
            }
        }
        // Own (BUGS #224): a pause of 4 s after speech (or 10 s of nothing) ends it, unless Ctrl+Space holds it.
        let held = state().lock().unwrap().held;
        if !held && ((spoke && last_voice.elapsed().as_secs_f32() > PAUSE_SECONDS) || (!spoke && begun.elapsed().as_secs_f32() > NOTHING_SECONDS)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    unsafe {
        waveInStop(device);
        waveInReset(device);
        for h in headers.iter_mut() {
            if h.dwFlags & WHDR_DONE != 0 && h.dwBytesRecorded > 0 {
                let b = std::slice::from_raw_parts(h.lpData.0 as *const i16, h.dwBytesRecorded as usize / 2);
                out.extend_from_slice(b);
            }
            waveInUnprepareHeader(device, h, size);
        }
        waveInClose(device);
    }
    Ok(out)
}

pub fn write_wav(path: &std::path::Path, samples: &[i16]) -> Result<(), String> {
    write_wav_at(path, samples, 16_000)
}

/// A mono 16-bit WAV of `samples` at `rate` per second.
pub fn write_wav_at(path: &std::path::Path, samples: &[i16], rate: u32) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    let data = (samples.len() * 2) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}


/// The samples of a 16-bit mono WAV (its "data" chunk) and its rate.
fn read_wav(path: &std::path::Path) -> Result<(Vec<i16>, u32), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let rate = b.get(24..28).map(|r| u32::from_le_bytes([r[0], r[1], r[2], r[3]])).ok_or("not a wav")?;
    let mut at = 12;
    while at + 8 <= b.len() {
        let size = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        if &b[at..at + 4] == b"data" {
            let data = &b[at + 8..(at + 8 + size).min(b.len())];
            return Ok((data.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect(), rate));
        }
        at += 8 + size + size % 2;
    }
    Err("not a wav".into())
}

/// Where to cut `samples` so each piece is at most `max` samples: the quietest 0.2 s in the last third of each piece.
pub fn pieces(samples: &[i16], rate: usize, max: usize) -> Vec<(usize, usize)> {
    let (mut out, mut start) = (vec![], 0);
    while samples.len() - start > max {
        let window = rate / 5;
        let from = start + max * 2 / 3;
        let cut = (from..start + max - window).step_by(window / 2).min_by_key(|&i| samples[i..i + window].iter().map(|s| s.unsigned_abs() as u64).sum::<u64>()).unwrap_or(start + max) + window / 2;
        out.push((start, cut));
        start = cut;
    }
    out.push((start, samples.len()));
    out
}

/// Whisper takes 30 s at a time: the recording in pieces of at most 28 s, heard in one run, their texts joined.
fn transcribe_whisper(wav: &std::path::Path) -> Result<String, String> {
    let (samples, rate) = read_wav(wav)?;
    let parts = pieces(&samples, rate as usize, rate as usize * 28);
    let files: Vec<PathBuf> = (0..parts.len()).map(|i| folder().join(format!("ditado-parte-{i}.wav"))).collect();
    for (file, (a, b)) in files.iter().zip(&parts) {
        write_wav_at(file, &samples[*a..*b], rate)?;
    }
    let m = folder().join(WHISPER.1);
    let arg = |k: &str, f: &str| format!("--{k}={}", m.join(f).display());
    // Portuguese said with English terms: Portuguese keeps them as they are said (auto may take a sentence as English).
    let out = sherpa(0, "sherpa-onnx-offline")
        .args([arg("whisper-encoder", "turbo-encoder.int8.onnx"), arg("whisper-decoder", "turbo-decoder.int8.onnx"), arg("tokens", "turbo-tokens.txt"),
            "--whisper-language=pt".into(), "--whisper-task=transcribe".into(), "--num-threads=4".into()])
        .args(&files).output().map_err(|e| format!("sherpa-onnx: {e}"));
    for file in &files {
        let _ = std::fs::remove_file(file);
    }
    let out = out?;
    let all = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let texts = texts_of(&all);
    if texts.is_empty() {
        return Err("O ditado não entendeu o áudio".into());
    }
    Ok(texts.join(" "))
}

/// Every "text" of the JSON lines sherpa-onnx-offline prints, in order (one per WAV).
fn texts_of(output: &str) -> Vec<String> {
    output.lines().filter_map(|l| {
        let v: serde_json::Value = serde_json::from_str(&l[l.find('{')?..]).ok()?;
        v["text"].as_str().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
    }).collect()
}

/// The text sherpa-onnx-offline prints for a WAV: its JSON line's "text".
pub fn text_of(output: &str) -> Option<String> {
    output.lines().rev().find_map(|l| {
        let start = l.find('{')?;
        let v: serde_json::Value = serde_json::from_str(&l[start..]).ok()?;
        v["text"].as_str().map(str::to_owned)
    })
}

pub fn transcribe(wav: &std::path::Path) -> Result<String, String> {
    if whisper_on() {
        return transcribe_whisper(wav);
    }
    let m = folder().join(PARTS[1].1);
    let arg = |k: &str, f: &str| format!("--{k}={}", m.join(f).display());
    let out = sherpa(0, "sherpa-onnx-offline")
        .args([arg("encoder", "encoder.int8.onnx"), arg("decoder", "decoder.int8.onnx"), arg("joiner", "joiner.int8.onnx"), arg("tokens", "tokens.txt"), "--model-type=nemo_transducer".into(), "--num-threads=2".into()])
        .arg(wav).output().map_err(|e| format!("sherpa-onnx: {e}"))?;
    let all = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    text_of(&all).ok_or_else(|| "O ditado não entendeu o áudio".into())
}

/// Own (owner request 2026-11-24, BUGS #225): who speaks, chosen in Configurações › Geral › Voz: `local` (Supertonic,
/// offline, the default), `windows` (the system's voices, Maria in Portuguese), `openai` or `elevenlabs` (with the
/// person's key, sealed for this Windows user as the bots' tokens); the voice; the longest text read.
#[derive(Clone, Debug, PartialEq)]
pub struct Voice {
    pub provider: String,
    pub name: String,
    pub max: usize,
    pub key: Option<String>,
}

pub const OPENAI_VOICES: [&str; 9] = ["alloy", "ash", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer"];

pub fn voice_of(prefs: &serde_json::Value) -> Voice {
    let provider = prefs["voiceProvider"].as_str().unwrap_or("local").to_owned();
    let key = match provider.as_str() {
        "openai" => prefs["voiceKeyOpenAI"].as_str(),
        "elevenlabs" => prefs["voiceKeyElevenLabs"].as_str(),
        _ => None,
    }.and_then(crate::gateway::open);
    let max = prefs["voiceMaxChars"].as_str().and_then(|m| m.parse().ok()).or(prefs["voiceMaxChars"].as_u64().map(|m| m as usize)).unwrap_or(800);
    Voice { provider, name: prefs["voiceName"].as_str().unwrap_or_default().to_owned(), max, key }
}

/// The voices of Windows installed here (their names), asked once on a thread; empty until they are known.
#[cfg(unix)]
pub fn windows_voices() -> Vec<String> {
    vec![]
}

#[cfg(windows)]
pub fn windows_voices() -> Vec<String> {
    static VOICES: Mutex<Option<Vec<String>>> = Mutex::new(None);
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        std::thread::spawn(|| {
            let out = std::process::Command::new("powershell").no_window()
                .args(["-NoProfile", "-Command", "Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() | % { $_.VoiceInfo.Name }"]).output();
            let names = out.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()).unwrap_or_default();
            *VOICES.lock().unwrap() = Some(names);
        });
    });
    VOICES.lock().unwrap().clone().unwrap_or_default()
}

/// Markdown and code left out, at most `max` characters (cut at a sentence's end): what is worth hearing of a reply.
pub fn speakable(reply: &str, max: usize) -> String {
    let mut out = String::new();
    let mut fence = false;
    for line in reply.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let clean: String = line.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '#' | '>' | '|')).collect();
        let clean = clean.trim().trim_start_matches("- ").trim();
        if !clean.is_empty() {
            out.push_str(clean);
            out.push(' ');
        }
    }
    let mut out: String = out.chars().take(max).collect();
    if let Some(end) = out.rfind(['.', '!', '?']).filter(|e| *e > max / 4) {
        out.truncate(end + 1);
    }
    out.trim().to_owned()
}

/// `text` read aloud by `voice`'s provider, on a thread; the local voice once its models are here.
pub fn say(text: String, voice: Voice) {
    if text.is_empty() {
        return;
    }
    match voice.provider.as_str() {
        "windows" => return say_windows(text, voice),
        "openai" | "elevenlabs" => return say_online(text, voice),
        _ if !ready() => return,
        _ => {}
    }
    let turn = spoken();
    std::thread::spawn(move || {
        let m = folder().join(PARTS[2].1);
        let arg = |k: &str, f: &str| format!("--vits-{k}={}", m.join(f).display());
        let wav = folder().join(format!("fala-{}.wav", std::process::id()));
        let mut made = sherpa(3, "sherpa-onnx-offline-tts");
        made
            .args([arg("model", "pt_BR-faber-medium.onnx"), arg("tokens", "tokens.txt"), arg("data-dir", "espeak-ng-data"), "--num-threads=2".into(), "--vits-length-scale=0.95".into()])
            .arg(format!("--output-filename={}", wav.display())).arg(&text);
        if run_spoken(&mut made, turn) {
            play(&wav, turn);
        }
        let _ = std::fs::remove_file(&wav);
    });
}

/// Windows' own voices (System.Speech), the text given on its input so no quoting is needed.
/// Own (BUGS #353): Linux: the system's speech (speech-dispatcher's spd-say, else espeak-ng), in Brazilian Portuguese.
#[cfg(unix)]
fn say_windows(text: String, _voice: Voice) {
    let turn = spoken();
    std::thread::spawn(move || {
        if !run_spoken(std::process::Command::new("spd-say").args(["-w", "-l", "pt-BR", "--"]).arg(&text), turn) && spoken() == turn {
            run_spoken(std::process::Command::new("espeak-ng").args(["-v", "pt-br", "--"]).arg(&text), turn);
        }
    });
}

#[cfg(windows)]
fn say_windows(text: String, voice: Voice) {
    let turn = spoken();
    std::thread::spawn(move || {
        use std::io::Write;
        let script = "[Console]::InputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; if ($env:ORK_VOICE) { try { $s.SelectVoice($env:ORK_VOICE) } catch {} }; $s.Speak([Console]::In.ReadToEnd())";
        let child = std::process::Command::new("powershell").no_window().args(["-NoProfile", "-Command", script])
            .env("ORK_VOICE", &voice.name).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        if let Ok(mut child) = child {
            if let Some(mut input) = child.stdin.take() {
                let _ = input.write_all(text.as_bytes());
            }
            wait_spoken(&mut child, turn);
        }
    });
}

static SAY_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Own (BUGS #240): whether `key` has the shape of `provider`'s API keys (OpenAI `sk-…`; ElevenLabs `sk_…` or 32 hex).
pub fn looks_like_key(provider: &str, key: &str) -> bool {
    let plain = key.len() <= 400 && !key.contains(char::is_whitespace);
    plain && match provider {
        "openai" => key.starts_with("sk-") && key.len() > 20,
        _ => key.starts_with("sk_") && key.len() > 20 || key.len() == 32 && key.chars().all(|c| c.is_ascii_hexdigit()),
    }
}

/// Own (owner request 2026-11-25, BUGS #240): why the last online voice said nothing (no key, the provider's refusal).
pub fn say_error() -> Option<String> {
    SAY_ERROR.lock().unwrap().clone()
}

/// The provider's own words for a refusal (OpenAI `error.message`, ElevenLabs `detail.message`), else the HTTP code.
pub fn refusal(code: &str, body: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let said = v["error"]["message"].as_str().or(v["detail"]["message"].as_str()).or(v["detail"].as_str()).unwrap_or_default();
    let said: String = said.chars().take(220).collect();
    match code {
        "401" => format!("Chave recusada (401). {said}"),
        "429" => format!("Sem crédito ou limite atingido (429). {said}"),
        "000" | "" => "Sem conexão com o provedor".to_owned(),
        _ => format!("HTTP {code}. {said}"),
    }.trim().to_owned()
}

/// OpenAI's or ElevenLabs' voice: the text sent with the person's key (in a file curl reads, not on its command line),
/// the sound played when it comes back (raw PCM made a WAV here: OpenAI's streamed WAV has no length PlaySound accepts).
fn say_online(text: String, voice: Voice) {
    let Some(key) = voice.key.clone() else {
        *SAY_ERROR.lock().unwrap() = Some("Sem chave da API: cole a chave em Configurações › Geral › Voz".into());
        return;
    };
    *SAY_ERROR.lock().unwrap() = None;
    let turn = spoken();
    std::thread::spawn(move || {
        use std::io::Write;
        let dir = folder();
        let _ = std::fs::create_dir_all(&dir);
        let id = std::process::id();
        let (config, raw, wav) = (dir.join(format!("voz-{id}.cfg")), dir.join(format!("voz-{id}.raw")), dir.join(format!("voz-{id}.wav")));
        let elevenlabs = voice.provider == "elevenlabs";
        let (url, header, body) = if elevenlabs {
            let name = if voice.name.is_empty() { "21m00Tcm4TlvDq8ikWAM" } else { voice.name.as_str() };
            (format!("https://api.elevenlabs.io/v1/text-to-speech/{name}?output_format=pcm_16000"), format!("xi-api-key: {key}"),
                serde_json::json!({ "text": text, "model_id": "eleven_multilingual_v2" }))
        } else {
            let name = if OPENAI_VOICES.contains(&voice.name.as_str()) { voice.name.as_str() } else { "coral" };
            ("https://api.openai.com/v1/audio/speech".to_owned(), format!("Authorization: Bearer {key}"),
                serde_json::json!({ "model": "gpt-4o-mini-tts", "voice": name, "input": text, "response_format": "pcm" }))
        };
        let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = std::fs::write(&config, format!("url = \"{}\"\nheader = \"{}\"\nheader = \"Content-Type: application/json\"\n", quote(&url), quote(&header)));
        let child = std::process::Command::new(ork_os::system_tool("curl")).no_window().args(["-sS", "-X", "POST", "--data-binary", "@-", "-w", "%{http_code}", "-K"]).arg(&config).arg("-o").arg(&raw)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn();
        let code = child.ok().and_then(|mut c| {
            if let Some(mut input) = c.stdin.take() {
                let _ = input.write_all(body.to_string().as_bytes());
            }
            c.wait_with_output().ok()
        }).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
        let _ = std::fs::remove_file(&config);
        let ok = code.starts_with('2');
        let bytes = std::fs::read(&raw).unwrap_or_default();
        if ok {
            let samples: Vec<i16> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            let _ = write_wav_at(&wav, &samples, if elevenlabs { 16_000 } else { 24_000 });
        } else {
            *SAY_ERROR.lock().unwrap() = Some(refusal(&code, &String::from_utf8_lossy(&bytes)));
        }
        if ok {
            play(&wav, turn);
        }
        let _ = std::fs::remove_file(&raw);
        let _ = std::fs::remove_file(&wav);
    });
}

pub fn speaking(terminal: &str) -> bool {
    state().lock().unwrap().speaking.contains_key(terminal)
}

/// The terminals read aloud, with their workspace.
pub fn speakers() -> Vec<(String, String)> {
    state().lock().unwrap().speaking.iter().map(|(t, (w, _))| (t.clone(), w.clone())).collect()
}

/// The speaker of `terminal` switched: on, it remembers the reply there now (only the next ones are read).
pub fn toggle_speaker(terminal: &str, workspace: &str, last: String) {
    let mut s = state().lock().unwrap();
    if s.speaking.remove(terminal).is_none() {
        s.speaking.insert(terminal.to_owned(), (workspace.to_owned(), Some(last).filter(|l| !l.is_empty())));
    } else {
        // Own (owner report 2026-11-27, BUGS #357): turned off, it stops talking now, not at the end of the reply.
        hush();
    }
}

/// A reply of `terminal`'s agent, finished: read aloud when it is new and the speaker is on. Own (owner report
/// 2026-11-24, BUGS #225: "leu tudo em vez da última"): the first reply seen after the speaker came on is the one that
/// was there (the chat only follows the agent from then): taken as read, not read.
pub fn heard_reply(terminal: &str, reply: &str, voice: &Voice) {
    let mut s = state().lock().unwrap();
    let Some((_, last)) = s.speaking.get_mut(terminal) else { return };
    match last {
        None => *last = Some(reply.to_owned()),
        Some(l) if l != reply => {
            *l = reply.to_owned();
            drop(s);
            say(speakable(reply, voice.max), voice.clone());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BUGS #357: `hush` ends a reply being played and a speech program still running (needs a sound device).
    #[test]
    #[ignore]
    fn hush_stops_what_is_being_said() {
        let wav = std::env::temp_dir().join("ork-hush.wav");
        write_wav_at(&wav, &vec![1000i16; 16000 * 8], 16000).unwrap();
        let turn = spoken();
        let (w, started) = (wav.clone(), std::time::Instant::now());
        let playing = std::thread::spawn(move || play(&w, turn));
        std::thread::sleep(std::time::Duration::from_millis(500));
        hush();
        playing.join().unwrap();
        assert!(started.elapsed().as_secs() < 3, "played on for {:?}", started.elapsed());
        let turn = spoken();
        let program = if cfg!(windows) { ("ping", vec!["-n", "20", "127.0.0.1"]) } else { ("sleep", vec!["20"]) };
        let started = std::time::Instant::now();
        let waiting = std::thread::spawn(move || run_spoken(std::process::Command::new(program.0).args(program.1), turn));
        std::thread::sleep(std::time::Duration::from_millis(300));
        hush();
        assert!(!waiting.join().unwrap() && started.elapsed().as_secs() < 3);
    }

    /// BUGS #362: a long recording goes to Whisper in pieces of at most 28 s, cut where it is quiet.
    #[test]
    fn long_dictation_is_cut_where_it_is_quiet() {
        let rate = 100;
        let mut samples = vec![3000i16; rate * 70];
        samples[rate * 25..rate * 25 + 30].fill(0);
        let cuts = pieces(&samples, rate, rate * 28);
        assert!(cuts.iter().all(|(a, b)| b - a <= rate * 28 && a < b), "{cuts:?}");
        assert_eq!((cuts[0].0, cuts.last().unwrap().1), (0, samples.len()));
        assert!((rate * 25..rate * 25 + 30).contains(&cuts[0].1), "cut in the quiet: {cuts:?}");
        assert_eq!(pieces(&samples[..rate * 10], rate, rate * 28), [(0, rate * 10)]);
        assert_eq!(texts_of("a.wav\n{\"text\": \" um \"}\nb.wav\n{\"text\": \"dois\"}"), ["um", "dois"]);
    }

    /// BUGS #358: the person's words put back into a Portuguese dictation.
    #[test]
    fn dictation_takes_the_persons_words() {
        let list = "# words\ndeploy\ncommit\nmerge\ncomite = commit\npul request = pull request";
        assert_eq!(with_words("faz o deplou e o comite, depois abre o Pul request.", list), "faz o deploy e o commit, depois abre o pull request.");
        // Portuguese words near an English one stay: only one letter away, and 5 letters or more.
        assert_eq!(with_words("o merece e o merge, a mesa", list), "o merece e o merge, a mesa");
        assert_eq!(with_words("comitê não muda", list), "comitê não muda");
    }

    // BUGS #240: a refused key says why, in the provider's words.
    #[test]
    fn a_refusal_says_the_providers_reason() {
        assert_eq!(refusal("401", r#"{"error":{"message":"Incorrect API key provided"}}"#), "Chave recusada (401). Incorrect API key provided");
        assert_eq!(refusal("429", r#"{"detail":{"message":"quota"}}"#), "Sem crédito ou limite atingido (429). quota");
        assert_eq!(refusal("000", ""), "Sem conexão com o provedor");
        assert!(looks_like_key("openai", "sk-proj-abcdefghijklmnopqrstuvwxyz") && !looks_like_key("openai", "https://example.com/x"));
        assert!(looks_like_key("elevenlabs", "sk_0123456789abcdef0123456789abcdef0123456789abcdef") && looks_like_key("elevenlabs", "0123456789abcdef0123456789abcdef"));
        assert!(!looks_like_key("elevenlabs", "qualquer-coisa-copiada") && !looks_like_key("elevenlabs", "sk_ curto"));
    }

    #[test]
    fn the_transcript_is_read_from_the_programs_json_line_and_replies_are_made_speakable() {
        let out = "C:\\x\\ditado.wav\n{\"lang\": \"\", \"emotion\": \"\", \"event\": \"\", \"text\": \" Olá, tudo bem?\", \"timestamps\": [0.1]}\n----\nnum threads: 2";
        assert_eq!(text_of(out).as_deref(), Some(" Olá, tudo bem?"));
        assert_eq!(text_of("nothing"), None);
        let reply = "## Pronto\n\nFiz **três** mudanças:\n- a `nota`\n```rust\nfn x() {}\n```\nTudo certo.";
        assert_eq!(speakable(reply, 800), "Pronto Fiz três mudanças: a nota Tudo certo.");
        let dir = std::env::temp_dir().join(format!("ork-voice-{}.wav", std::process::id()));
        write_wav(&dir, &[0, 1000, -1000]).unwrap();
        let bytes = std::fs::read(&dir).unwrap();
        assert_eq!((&bytes[..4], bytes.len(), u32::from_le_bytes(bytes[24..28].try_into().unwrap())), (&b"RIFF"[..], 44 + 6, 16_000));
        let _ = std::fs::remove_file(&dir);
    }
}
