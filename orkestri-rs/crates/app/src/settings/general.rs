// ui/src/settings/GeneralTab.jsx and EnvironmentsSection.jsx (Environments, Git; Accounts is in agents.rs).
// A control writes its preference at once; what the preference does is done where it applies.
use super::controls::{self, Ctl, Flow, Out, Step, row, section};
use super::{Customize, answer, set, t, texts};
use crate::App;
use crate::draw::{self, mono, sans};
use eframe::egui::{self, Align2, Id, Pos2, Rect, Vec2};
use serde_json::{Value, json};

// GeneralTab.jsx ZOOM_STEP: percent points of one zoom step.
const ZOOM_FIRST: f64 = 25.0;
const ZOOM_STEP: f64 = 5.0;
const ZOOM_MIN: f64 = 5.0;
const ZOOM_MAX: f64 = 100.0;

/// The options of a select from a group of texts, in the order of texts.js.
pub fn entries(app: &App, group: &str, keys: &[&str]) -> Vec<(String, String)> {
    keys.iter().map(|k| (k.to_string(), t(app, &format!("{group}.{k}")).to_owned())).collect()
}

pub fn tab(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let tabs: Vec<(&'static str, &str)> = ["system", "canvas", "notifications", "environments", "git"].map(|id| (id, t(app, &format!("general.tabs.{id}")))).into();
    let part = super::sub(app, ui, f, &tabs, "preferences-general");
    let p = app.store.state.preferences.clone();
    match part {
        "system" => system(app, ui, f, &p),
        "canvas" => canvas(app, ui, f, &p),
        "notifications" => notifications(app, ui, f),
        "environments" => environments(app, ui, f, &p),
        _ => git_hosts(app, ui, f),
    }
}

pub(crate) fn toggle(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value, key: &str, label: &str, hint: Option<&str>) {
    if let Some(Out::Toggle(on)) = row(app, ui, f, label, hint, false, vec![Ctl::Switch { on: p[key] == true, disabled: false }]).pop() {
        set(app, json!({ key: on }));
    }
}

pub(crate) fn choice(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value, key: &str, label: &str, options: Vec<(String, String)>, hint: Option<&str>) {
    let value = p[key].as_str().unwrap_or_default().to_owned();
    if let Some(Out::Pick(v)) = row(app, ui, f, label, hint, false, vec![Ctl::Select { value: &value, options, disabled: false }]).pop() {
        set(app, json!({ key: v }));
    }
}

fn system(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let g = texts(app, "general");
    crate::crashlog::at("settings: general 1");
    section(app, ui, f, Some(g("language")));
    // The two languages this app has, and the computer's own.
    let language = p["appLanguage"].as_str().unwrap_or("pt-BR");
    let options = vec![("system".into(), g("languageSystem").into()), ("en".into(), "English".into()), ("pt-BR".into(), "Português (Brasil)".into())];
    if let Some(Out::Pick(v)) = row(app, ui, f, g("language"), None, false, vec![Ctl::Select { value: language, options, disabled: false }]).pop() {
        set(app, json!({ "appLanguage": v }));
    }
    f.end();
    crate::crashlog::at("settings: general 2");
    section(app, ui, f, Some(g("appearance")));
    // Own (owner request 2026-11-20, BUGS #123): Orkestri, the default theme, first.
    let appearance = p["appearance"].as_str().unwrap_or("orkestri");
    let options = entries(app, "general.appearances", &["orkestri", "system", "light", "dark"]);
    if let Some(Out::Pick(v)) = row(app, ui, f, g("appearance"), Some(g("appearanceHint")), false, vec![Ctl::Select { value: appearance, options, disabled: false }]).pop() {
        // Own (owner request 2026-11-19, BUGS #71): a choice here replaces the theme center's.
        set(app, json!({ "appearance": v, "appTheme": null }));
    }
    // Own (owner request 2026-11-25, BUGS #284): the font of the whole app (the terminals keep theirs).
    let font = p["appFontFamily"].as_str().unwrap_or("").to_owned();
    let mut options: Vec<(String, String)> = vec![(String::new(), "Geist".into())];
    options.extend(crate::APP_FONTS.iter().map(|(n, _, _)| (n.to_string(), n.to_string())));
    let pick = crate::cards::tools::pick;
    let (label, hint) = (pick(app, "Fonte", "Font"), pick(app, "O texto do app inteiro; os terminais têm a deles.", "The text of the whole app; the terminals have their own."));
    if let Some(Out::Pick(v)) = row(app, ui, f, label, Some(hint), false, vec![Ctl::Select { value: &font, options, disabled: false }]).pop() {
        set(app, json!({ "appFontFamily": if v.is_empty() { Value::Null } else { json!(v) } }));
    }
    // Own (owner request 2026-11-25, BUGS #286): the size of everything, for reading from further away.
    let zoom = format!("{}", (p["appZoom"].as_f64().unwrap_or(1.0) * 100.0).round() as i64);
    let options: Vec<(String, String)> = [90, 100, 110, 125, 150, 175].iter().map(|v| (v.to_string(), format!("{v}%"))).collect();
    let (label, hint) = (pick(app, "Tamanho", "Size"), pick(app, "O tamanho do app inteiro: textos, botões e cards.", "The size of the whole app: text, buttons and cards."));
    if let Some(Out::Pick(v)) = row(app, ui, f, label, Some(hint), false, vec![Ctl::Select { value: &zoom, options, disabled: false }]).pop() {
        set(app, json!({ "appZoom": v.parse::<f64>().unwrap_or(100.0) / 100.0 }));
    }
    // Own (owner request 2026-12-08, BUGS #529): the size of the chats' text (the easy mode's), preference `chatFontSize`.
    let (label, hint) = (pick(app, "Texto do chat", "Chat text"), pick(app, "O tamanho do texto das conversas no modo de chat.", "The size of the conversations' text in chat mode."));
    let size = Step::new(crate::cards::terminal::chat_font_size(&Value::Null, p) as f64, " pt").limits(1.0, 10.0, 28.0);
    if let Some(Out::Set(v)) = row(app, ui, f, label, Some(hint), false, vec![Ctl::Stepper(size)]).pop() {
        set(app, json!({ "chatFontSize": v }));
    }
    // Own (owner request 2026-11-19, BUGS #71): the theme center.
    let x = app.texts;
    if let Some(Out::Click) = row(app, ui, f, x.get("themes.center"), Some(x.get("themes.centerHint")), false, vec![Ctl::Button { text: x.get("themes.open"), disabled: false }]).pop() {
        crate::themes::open(app);
    }
    crate::simple::setting(app, ui, f); // simple: Modo de exibição (canvas or simple) of the workspace open now
    toggle(app, ui, f, p, "pointerCursors", g("pointerCursors"), Some(g("pointerCursorsHint")));
    // Own (owner request 2026-11-18): read once at start (main.rs), so a change applies on the next start.
    toggle(app, ui, f, p, "hardwareAcceleration", g("hardwareAcceleration"), Some(g("hardwareAccelerationHint")));
    f.end();
    lead(app, ui, f, p);
    crate::crashlog::at("settings: general 3");
    section(app, ui, f, Some(g("energy")));
    let sleep = p["sleepPrevention"].as_str().unwrap_or("never").to_owned();
    let options = entries(app, "general.sleepModes", &["never", "whileAgentsWork", "whileAppIsOpen"]);
    if let Some(Out::Pick(v)) = row(app, ui, f, g("sleepPrevention"), Some(g("sleepPreventionHint")), false, vec![Ctl::Select { value: &sleep, options, disabled: false }]).pop() {
        set(app, json!({ "sleepPrevention": v }));
    }
    f.end();
    voice(app, ui, f, p);
    crate::crashlog::at("settings: general 4");
    section(app, ui, f, Some(g("quitting")));
    toggle(app, ui, f, p, "confirmBeforeQuitting", g("confirmQuit"), Some(g("confirmQuitHint")));
    toggle(app, ui, f, p, "resumeSessionsOnRelaunch", g("resumeSessions"), Some(g("resumeSessionsHint")));
    // Own (BUGS #353): Linux has no tray of Orkestri's yet.
    if cfg!(windows) {
        toggle(app, ui, f, p, "closeToTray", g("closeToTray"), Some(g("closeToTrayHint")));
    }
    f.end();
}

/// Own (owner request 2026-11-24, BUGS #225): Voz: who reads the agents' replies aloud (and the test of it).
fn voice(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let en = app.texts.english;
    let say = |pt: &'static str, e: &'static str| if en { e } else { pt };
    if crate::voice::TO_SETTINGS.swap(false, std::sync::atomic::Ordering::Relaxed) {
        // Own (BUGS #229): opened by the microphone or the speaker: the section shown at the top.
        ui.scroll_to_rect(egui::Rect::from_min_size(egui::pos2(f.left, f.y), egui::vec2(10.0, 400.0)), Some(egui::Align::Min));
    }
    crate::crashlog::at("settings: general 5");
    section(app, ui, f, Some(say("Voz", "Voice")));
    // The voice pack: dictation always needs it; the replies only with Orkestri's own voice.
    if !crate::voice::ready() {
        let (hint, text) = match crate::voice::downloading() {
            Some(step) => (format!("{} {step}…", say("Baixando", "Downloading")), None),
            None => (format!("{} {} MB.", say("O ditado (microfone) e a voz do Orkestri precisam dele: baixa uma vez, cerca de", "Dictation (the microphone) and Orkestri's own voice need it: downloaded once, about"), crate::voice::SIZE_MB), Some(say("Baixar", "Download"))),
        };
        let ctls = text.map_or_else(Vec::new, |text| vec![Ctl::Button { text, disabled: false }]);
        if let Some(Out::Click) = row(app, ui, f, say("Pacote de voz: não instalado", "Voice pack: not installed"), Some(&hint), false, ctls).pop() {
            crate::voice::download(ui.ctx());
        }
        if crate::voice::downloading().is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
    // Own (owner request 2026-11-27, BUGS #358): who takes the dictation: Orkestri's own model or the Handy app.
    // Own (owner request 2026-11-27, BUGS #359): Handy is the store's extension (orkestri.handy) that brings it.
    let unlocked = crate::extensions::unlocks(app, "dictation");
    let dictation = if unlocked { p["voiceDictation"].as_str().unwrap_or("local").to_owned() } else { "local".to_owned() };
    let found = crate::voice::handy().is_some();
    let hint = if !unlocked {
        say("O modelo do pacote de voz, no computador. A extensão Handy da Loja acrescenta o Handy (Whisper ou Parakeet) aqui.", "The voice pack's model, on this computer. The store's Handy extension adds Handy (Whisper or Parakeet) here.")
    } else if dictation != "handy" {
        say("O modelo do pacote de voz, no computador. Para misturar palavras em inglês, liste-as em Palavras.", "The voice pack's model, on this computer. To mix in English words, list them in Words.")
    } else if found {
        say("O Handy grava e cola o texto no campo do terminal (Whisper ou Parakeet, configurados nele, inclusive o vocabulário).", "Handy records and pastes the text into the terminal's field (Whisper or Parakeet, set up in it, vocabulary included).")
    } else {
        say("O Handy ainda está sendo preparado pela extensão (veja na Loja).", "Handy is still being prepared by the extension (see the store).")
    };
    let mut engines = vec![("local".to_owned(), say("Orkestri (no computador)", "Orkestri (on this computer)").to_owned())];
    if unlocked {
        engines.push(("handy".to_owned(), "Handy".to_owned()));
    }
    let mut ctls = vec![Ctl::Select { value: &dictation, options: engines, disabled: false }];
    if !unlocked {
        ctls.push(Ctl::Button { text: say("Loja", "Store"), disabled: false });
    }
    let outs = row(app, ui, f, say("Ditado", "Dictation"), Some(hint), false, ctls);
    if let Some(Out::Pick(v)) = outs.first() {
        set(app, json!({ "voiceDictation": v }));
    }
    if matches!(outs.get(1), Some(Out::Click)) {
        app.settings = None;
        crate::extensions::show_store(app, ui);
    }
    // Own (owner request 2026-11-27, BUGS #362): the model of Orkestri's dictation (the PC's and the phone's).
    if dictation != "handy" {
        let model = if crate::voice::whisper_chosen() { "whisper" } else { "parakeet" }.to_owned();
        let models = vec![("parakeet".to_owned(), say("Parakeet (rápido)", "Parakeet (fast)").to_owned()), ("whisper".to_owned(), "Whisper Turbo".to_owned())];
        let hint = if model == "parakeet" {
            format!("{} {} MB", say("Whisper entende melhor português com termos em inglês, no PC e no celular; baixa uma vez, cerca de", "Whisper understands Portuguese with English terms better, on the PC and the phone; downloaded once, about"), crate::voice::WHISPER_MB)
                + say(" (1 GB no disco).", " (1 GB on disk).")
        } else if crate::voice::whisper_ready() {
            say("Português com termos em inglês, no PC e no celular. Um pouco mais lento que o Parakeet.", "Portuguese with English terms, on the PC and the phone. A little slower than Parakeet.").to_owned()
        } else {
            match crate::voice::downloading() {
                Some(step) => format!("{} Whisper {step}…", say("Baixando", "Downloading")),
                None => say("Ainda não baixado: escolha de novo para baixar.", "Not downloaded yet: choose it again to download.").to_owned(),
            }
        };
        if crate::voice::downloading().is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        if let Some(Out::Pick(v)) = row(app, ui, f, say("Modelo do ditado", "Dictation model"), Some(&hint), false, vec![Ctl::Select { value: &model, options: models, disabled: false }]).pop() {
            crate::voice::use_whisper(v == "whisper", ui.ctx());
        }
    }
    if dictation != "handy" {
        let note = say("Uma por linha (deploy, commit), ou o que o ditado ouve = o que você quis dizer (comite = commit).", "One a line (deploy, commit), or what dictation hears = what you meant (comite = commit).");
        if let Some(Out::Click) = row(app, ui, f, say("Palavras em inglês", "English words"), Some(note), false, vec![Ctl::Button { text: say("Editar", "Edit"), disabled: false }]).pop()
            && let Err(e) = crate::voice::open_words() {
                crate::shell::toast(app, ui, &e);
            }
    }
    let providers = vec![("local".to_owned(), say("Orkestri (no computador)", "Orkestri (on this computer)").to_owned()), ("windows".to_owned(), say("Vozes do Windows", "Windows voices").to_owned()),
        ("openai".to_owned(), "OpenAI".to_owned()), ("elevenlabs".to_owned(), "ElevenLabs".to_owned())];
    let provider = p["voiceProvider"].as_str().unwrap_or("local").to_owned();
    let hint = match provider.as_str() {
        "local" => say("Grátis e offline, em português do Brasil; usa o pacote de voz (baixado uma vez).", "Free and offline, in Brazilian Portuguese; uses the voice pack (downloaded once)."),
        "windows" => say("Grátis e offline: as vozes instaladas no Windows.", "Free and offline: the voices installed in Windows."),
        "openai" => say("Pela internet, com uma chave da API da OpenAI (platform.openai.com), cobrada à parte. O login do ChatGPT ou do Codex não serve.", "Online, with an OpenAI API key (platform.openai.com), billed apart. The ChatGPT or Codex sign-in does not work here."),
        _ => say("Pela internet, com a sua chave da API da ElevenLabs; cobrado pelo provedor.", "Online, with your ElevenLabs API key; billed by the provider."),
    };
    if let Some(Out::Pick(v)) = row(app, ui, f, say("Quem fala", "Provider"), Some(hint), false, vec![Ctl::Select { value: &provider, options: providers, disabled: false }]).pop() {
        set(app, json!({ "voiceProvider": v, "voiceName": "" }));
    }
    let name = p["voiceName"].as_str().unwrap_or_default().to_owned();
    match provider.as_str() {
        "windows" | "openai" => {
            let names: Vec<String> = if provider == "windows" { crate::voice::windows_voices() } else { crate::voice::OPENAI_VOICES.iter().map(|v| v.to_string()).collect() };
            let mut options: Vec<(String, String)> = vec![(String::new(), say("Padrão", "Default").to_owned())];
            options.extend(names.into_iter().map(|n| (n.clone(), n)));
            if let Some(Out::Pick(v)) = row(app, ui, f, say("Voz", "Voice"), None, false, vec![Ctl::Select { value: &name, options, disabled: false }]).pop() {
                set(app, json!({ "voiceName": v }));
            }
        }
        "elevenlabs" => {
            let shown = if name.is_empty() { say("Padrão (Rachel)", "Default (Rachel)").to_owned() } else { name.clone() };
            if let Some(Out::Click) = row(app, ui, f, say("ID da voz", "Voice ID"), Some(&shown), false, vec![Ctl::Button { text: say("Colar", "Paste"), disabled: false }]).pop()
                && let Ok(text) = app.store.call("clipboard.readText", vec![]) {
                    let id = text.as_str().unwrap_or_default().trim().to_owned();
                    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                        set(app, json!({ "voiceName": id }));
                    }
                }
        }
        _ => {}
    }
    if matches!(provider.as_str(), "openai" | "elevenlabs") {
        let field = if provider == "openai" { "voiceKeyOpenAI" } else { "voiceKeyElevenLabs" };
        let saved = p[field].as_str().and_then(crate::gateway::open);
        // Own (owner request 2026-11-25, BUGS #240): only what looks like the provider's key is kept (a paste of anything
        // else used to be taken as a key); the page where it is made opens from here.
        let note_id = egui::Id::NULL.with(("voice-key-note", field));
        let note: Option<String> = ui.data(|d| d.get_temp(note_id));
        let shown = note.clone().unwrap_or_else(|| saved.as_ref().map_or_else(|| say("Nenhuma: crie a chave em Obter, copie e clique em Colar", "None: make the key with Get, copy it and press Paste").to_owned(),
            |k| if crate::voice::looks_like_key(&provider, k) { format!("{} •••• {}", say("Guardada:", "Saved:"), k.chars().rev().take(4).collect::<String>().chars().rev().collect::<String>()) }
                else { say("O que está guardado não é uma chave (veio de um Colar com outro texto): Remova e cole a chave.", "What is saved is not a key (a Paste of other text): Remove it and paste the key.").to_owned() }));
        let outs = row(app, ui, f, say("Chave da API", "API key"), Some(&shown), false, vec![Ctl::Button { text: say("Obter", "Get"), disabled: false }, Ctl::Button { text: say("Colar", "Paste"), disabled: false }, Ctl::Button { text: say("Remover", "Remove"), disabled: saved.is_none() }]);
        if matches!(outs.first(), Some(Out::Click)) {
            ui.ctx().open_url(egui::OpenUrl::new_tab(if provider == "openai" { "https://platform.openai.com/api-keys" } else { "https://elevenlabs.io/app/settings/api-keys" }));
        }
        if matches!(outs.get(1), Some(Out::Click)) {
            let key = app.store.call("clipboard.readText", vec![]).ok().and_then(|t| t.as_str().map(|s| s.trim().to_owned())).unwrap_or_default();
            if crate::voice::looks_like_key(&provider, &key) {
                if let Some(sealed) = crate::gateway::seal(&key) {
                    set(app, json!({ field: sealed }));
                    ui.data_mut(|d| d.remove::<String>(note_id));
                }
            } else {
                let what = if provider == "openai" { say("A área de transferência não tem uma chave da OpenAI (começa com sk-).", "The clipboard holds no OpenAI key (it starts with sk-).") } else { say("A área de transferência não tem uma chave da ElevenLabs (sk_… ou 32 letras e números).", "The clipboard holds no ElevenLabs key (sk_… or 32 letters and digits).") };
                ui.data_mut(|d| d.insert_temp(note_id, what.to_owned()));
            }
        }
        if matches!(outs.get(2), Some(Out::Click)) {
            set(app, json!({ field: null }));
            ui.data_mut(|d| d.remove::<String>(note_id));
        }
    }
    let max = p["voiceMaxChars"].as_str().unwrap_or("800").to_owned();
    let sizes = vec![("300".to_owned(), say("Curta (uns 20 s)", "Short (about 20 s)").to_owned()), ("800".to_owned(), say("Média (1 min)", "Medium (1 min)").to_owned()), ("2000".to_owned(), say("Longa (2 a 3 min)", "Long (2 to 3 min)").to_owned())];
    if let Some(Out::Pick(v)) = row(app, ui, f, say("Leitura das respostas", "Replies read"), Some(say("Só a última resposta, cortada no fim de uma frase.", "Only the last reply, cut at a sentence's end.")), false, vec![Ctl::Select { value: &max, options: sizes, disabled: false }]).pop() {
        set(app, json!({ "voiceMaxChars": v }));
    }
    let failed = crate::voice::say_error().filter(|_| matches!(provider.as_str(), "openai" | "elevenlabs"));
    if failed.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
    if let Some(Out::Click) = row(app, ui, f, say("Testar a voz", "Test the voice"), failed.as_deref(), false, vec![Ctl::Button { text: say("Ouvir", "Listen"), disabled: false }]).pop() {
        crate::voice::say(say("Olá! Esta é a voz que vai ler as respostas dos agentes.", "Hello! This is the voice that will read the agents' replies.").to_owned(), crate::voice::voice_of(p));
    }
    f.end();
}

/// Own (owner request 2026-11-22, BUGS #141, #144): how a message shows on its connection: pulse, dot, glow or normal
/// (canvas/flight.rs). The curve and the time come with the way, or with the theme: they are not chosen. Also in the theme
/// center's Tela, as tiles.
pub(crate) fn link_animation(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let g = texts(app, "general");
    let now = crate::canvas::flight::setting(&app.store.state.preferences, &app.themes.backdrop[2]).style.id();
    let options = entries(app, "general.linkAnimations", &crate::canvas::flight::Style::ALL.map(|s| s.id()));
    if let Some(Out::Pick(v)) = row(app, ui, f, g("linkAnimation"), Some(g("linkAnimationHint")), false, vec![Ctl::Select { value: now, options, disabled: false }]).pop() {
        set(app, json!({ "linkAnimation": v }));
    }
    // Own (owner request 2026-11-25, BUGS #297): where a link meets its cards: the nearest sides, or where it was dropped.
    let pick = crate::cards::tools::pick;
    let now = if app.store.state.preferences["linkAnchoring"] == "fixed" { "fixed" } else { "auto" };
    let options = vec![("auto".to_owned(), pick(app, "Automática", "Automatic").to_owned()), ("fixed".to_owned(), pick(app, "Onde soltar", "Where dropped").to_owned())];
    let (label, hint) = (pick(app, "Ponta da conexão", "Link ends"), pick(app, "Automática: nos lados mais próximos. Onde soltar: no ponto da borda de onde saiu e onde foi solta.", "Automatic: at the nearest sides. Where dropped: at the border points it left from and was dropped on."));
    if let Some(Out::Pick(v)) = row(app, ui, f, label, Some(hint), false, vec![Ctl::Select { value: now, options, disabled: false }]).pop() {
        set(app, json!({ "linkAnchoring": v }));
    }
}

fn canvas(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let g = texts(app, "general");
    crate::crashlog::at("settings: general 6");
    section(app, ui, f, Some(g("canvasLook")));
    choice(app, ui, f, p, "canvasBackground", g("background"), entries(app, "general.backgrounds", &["grid", "dots", "plain", "transparent"]), None);
    choice(app, ui, f, p, "ropeRouting", g("ropeRouting"), entries(app, "general.ropeRoutings", &["avoidNodes", "behindNodes", "circuit"]), None);
    link_animation(app, ui, f);
    let styles = entries(app, "general.selectionStyles", &["dashedBorder", "solidBorder", "corners", "cornerDots", "elevation"]);
    choice(app, ui, f, p, "selectionIndicatorStyle", g("selectionStyle"), styles, None);
    // Own (owner request 2026-11-24, BUGS #214): how cards close.
    choice(app, ui, f, p, "cardCloseButtons", g("cardClose"), entries(app, "general.cardCloses", &["both", "x", "trash"]), Some(g("cardCloseHint")));
    if let Some(Out::Click) = row(app, ui, f, g("itemDefaults"), None, false, vec![Ctl::Button { text: g("customize"), disabled: false }]).pop() {
        app.settings_ui.panel.part.customize = Some(Customize { tab: "notes", picking: false, family: None });
    }
    // Own (owner request 2026-11-20, BUGS #118): the default backdrop of every canvas (each workspace may have its own),
    // and whether animated ones pause while the window is not in focus.
    let x = app.texts;
    if let Some(Out::Click) = row(app, ui, f, x.get("backdrop.canvasSetting"), Some(x.get("backdrop.canvasHint")), false, vec![Ctl::Button { text: x.get("backdrop.choose"), disabled: false }]).pop() {
        let own = app.active_id().map(|id| crate::backdrop::Target::Workspace(id.to_owned()));
        crate::backdrop::picker::open(app, own, crate::backdrop::Target::Canvas, true);
    }
    toggle(app, ui, f, p, "pauseBackdropsUnfocused", x.get("backdrop.pause"), Some(x.get("backdrop.pauseHint")));
    crate::backdrop::picker::quality(app, ui, f);
    f.end();
    crate::crashlog::at("settings: general 7");
    section(app, ui, f, Some(g("navigation")));
    choice(app, ui, f, p, "cameraMovement", g("cameraMovement"), entries(app, "general.cameraMovements", &["instant", "glide"]), Some(g("cameraMovementHint")));
    toggle(app, ui, f, p, "focusNodeOnHover", g("focusOnHover"), None);
    toggle(app, ui, f, p, "rightDragPansCanvas", g("rightDragPans"), None);
    toggle(app, ui, f, p, "confirmFileDelete", g("confirmFileDelete"), None);
    let zoom = p["zoomStepPercent"].as_f64();
    let mut ctls = vec![];
    if let Some(v) = zoom {
        ctls.push(Ctl::Stepper(Step::new(v, "%").limits(ZOOM_STEP, ZOOM_MIN, ZOOM_MAX)));
    }
    ctls.push(Ctl::Switch { on: zoom.is_some(), disabled: false });
    for out in row(app, ui, f, g("customZoomStep"), None, false, ctls) {
        match out {
            Out::Set(v) => set(app, json!({ "zoomStepPercent": v })),
            Out::Toggle(on) => set(app, json!({ "zoomStepPercent": if on { json!(ZOOM_FIRST) } else { Value::Null } })),
            _ => {}
        }
    }
    f.end();
    crate::crashlog::at("settings: general 8");
    section(app, ui, f, Some(g("attachments")));
    toggle(app, ui, f, p, "alwaysCopyAttachments", g("alwaysCopy"), Some(g("alwaysCopyHint")));
    f.end();
}

/// Badges and system notifications: this version sends none, so every control is shown and disabled.
fn notifications(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let g = texts(app, "general");
    let off = |app: &mut App, ui: &mut egui::Ui, f: &mut Flow, label: &str| {
        row(app, ui, f, label, None, true, vec![Ctl::Switch { on: false, disabled: true }]);
    };
    crate::crashlog::at("settings: general 9");
    section(app, ui, f, Some(g("badges")));
    let options = vec![("all".into(), g("badgesAll").into()), ("maestros".into(), g("badgesMaestros").into())];
    row(app, ui, f, g("badgesOf"), None, true, vec![Ctl::Select { value: "all", options, disabled: true }]);
    off(app, ui, f, g("badgeCount"));
    off(app, ui, f, g("flashTaskbar"));
    f.end();
    // Own (owner request 2026-11-25, BUGS #300): Windows' notifications can be switched off, all of them or an agent's
    // end of work (on by default; the app's own list keeps them all).
    crate::crashlog::at("settings: general 10");
    section(app, ui, f, Some(g("systemNotifications")));
    let pick = crate::cards::tools::pick;
    let p = app.store.state.preferences.clone();
    let all = p["systemNotifications"] != false;
    let rows = [("systemNotifications", pick(app, "Notificações do Windows", "Windows notifications"), Some(pick(app, "Avisos do Windows: um agente que terminou, os lembretes do calendário. A lista do app guarda todos.", "Windows' notices: an agent that finished, the calendar's reminders. The app's list keeps them all.")), false),
        ("notifyTurn", g("notifyTurn"), None, !all)];
    for (key, label, hint, disabled) in rows {
        if let Some(Out::Toggle(on)) = row(app, ui, f, label, hint, false, vec![Ctl::Switch { on: p[key] != false && !disabled, disabled }]).pop() {
            set(app, json!({ key: on }));
        }
    }
    for k in ["notifyAttention", "notifyFloor", "notifyPullRequest"] {
        off(app, ui, f, g(k));
    }
    f.end();
}

/// The engines are shown with their stored value, disabled: a terminal runs on this computer or, own (owner request
/// 2026-11-22, BUGS #138), in a WSL distribution, which this switch allows.
fn environments(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let e = texts(app, "environments");
    crate::crashlog::at("settings: general 11");
    section(app, ui, f, Some(e("title")));
    controls::note(app, ui, f, e("localOnly"), false, false);
    toggle(app, ui, f, p, "wslEnabled", "WSL", Some(e("wslHint")));
    for (key, label, hint) in [("sshEnabled", e("ssh"), e("sshHint")), ("dockerEnabled", e("docker"), e("dockerHint")),
        ("sandboxEnabled", "Docker Sandbox", e("sandboxHint")), ("localTmuxEnabled", "tmux", e("tmuxHint"))] {
        row(app, ui, f, label, Some(hint), true, vec![Ctl::Switch { on: p[key] == true, disabled: true }]);
    }
    f.end();
}

/// A folder of the data root: its path, to read and to copy. Opening it in the file manager is not offered.
pub fn folder(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, path: &str) {
    let top = f.item(23.0);
    let copy = t(app, "environments.copyPath");
    let show = t(app, "environments.showFolder");
    let word = t(app, "unavailable");
    let show_w = controls::button_width(ui, show);
    let span_w = show_w + 6.0 + controls::tag_width(ui, word);
    let copy_w = controls::button_width(ui, copy);
    let code_w = f.width() - span_w - copy_w - 16.0;
    // code: 11 px mono, line-height normal (13.0).
    draw::text(ui, f.left, top + (23.0 - 13.0) / 2.0, 13.0, path, mono(11.0), app.theme.fg_muted, Align2::LEFT_TOP, Some(code_w));
    let copy_rect = Rect::from_min_size(Pos2::new(f.left + code_w + 8.0, top), Vec2::new(copy_w, 23.0));
    if controls::button(app, ui, copy_rect, copy, false, Id::unique(("copy-path", path))) {
        ui.ctx().copy_text(path.to_owned());
    }
    let show_rect = Rect::from_min_size(Pos2::new(copy_rect.right() + 8.0, top), Vec2::new(show_w, 23.0));
    controls::button(app, ui, show_rect, show, true, Id::unique("show-folder"));
    controls::paint_tag(app, ui, show_rect.right() + 6.0, top + 3.5, word);
}

fn git_hosts(app: &mut App, ui: &mut egui::Ui, f: &mut Flow) {
    let e = texts(app, "environments");
    crate::crashlog::at("settings: general 12");
    section(app, ui, f, Some(e("pullRequests")));
    controls::note(app, ui, f, e("gitBody"), false, false);
    match answer(app, "gitHosts.configure", vec![]) {
        Err(error) => controls::note(app, ui, f, &format!("{} {error}", e("registryFailed")), true, false),
        Ok(value) => {
            folder(app, ui, f, value["directory"].as_str().unwrap_or_default());
            let providers = value["providers"].as_array().cloned().unwrap_or_default();
            if providers.is_empty() {
                controls::note(app, ui, f, e("noHosts"), false, false);
            }
            let top = f.open();
            let mut y = top;
            for provider in &providers {
                let id = provider["id"].as_str().unwrap_or_default().to_owned();
                let issue = provider["issue"].is_object();
                let check = e("checkAccount");
                let button_w = if issue { 0.0 } else { controls::button_width(ui, check) + 8.0 };
                let mut small = vec![if issue {
                    provider["issue"]["description"].as_str().unwrap_or_default().to_owned()
                } else {
                    let hosts: Vec<&str> = provider["match"]["hosts"].as_array().map(|h| h.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                    format!("{id} · {}", hosts.join(", "))
                }];
                match app.settings_ui.panel.part.checks.get(&id) {
                    Some(Err(error)) => small.push(format!("{} {error}", e("accountFailed"))),
                    Some(Ok(_)) => small.push(e("noAccount").to_owned()),
                    None => {}
                }
                let h = controls::li_height(18.59375 + 15.0 * small.len() as f32, if issue { 0.0 } else { 23.0 });
                let li = Rect::from_min_size(Pos2::new(f.left, y), Vec2::new(f.width(), h));
                controls::list_item(app, ui, li);
                let tx = li.left() + 9.0;
                let ty = li.center().y - (h - 10.0) / 2.0;
                draw::text(ui, tx, ty, 18.59375, provider["name"].as_str().unwrap_or(&id), sans(13.0, 400.0), app.theme.fg, Align2::LEFT_TOP, None);
                for (i, text) in small.iter().enumerate() {
                    let color = if i == 1 && matches!(app.settings_ui.panel.part.checks.get(&id), Some(Err(_))) { app.theme.destructive } else { app.theme.fg_muted };
                    draw::text(ui, tx, ty + 18.59375 + 15.0 * i as f32, 15.0, text, sans(11.0, 400.0), color, Align2::LEFT_TOP, Some(li.width() - 18.0 - button_w));
                }
                if !issue {
                    let rect = Rect::from_min_size(Pos2::new(li.right() - 9.0 - button_w + 8.0, li.center().y - 11.5), Vec2::new(button_w - 8.0, 23.0));
                    if controls::button(app, ui, rect, check, false, Id::unique(("check-account", &id))) {
                        let result = app.store.call("gitHosts.checkAccount", vec![json!(id)]);
                        app.settings_ui.panel.part.checks.insert(id.clone(), result);
                    }
                }
                y += h + 4.0;
            }
            f.y = if providers.is_empty() { top } else { y - 4.0 };
        }
    }
    let reload = e("reload");
    let top = f.item(23.0);
    let rect = Rect::from_min_size(Pos2::new(f.left, top), Vec2::new(controls::button_width(ui, reload), 23.0));
    if controls::button(app, ui, rect, reload, false, Id::unique("git-hosts-reload")) {
        app.settings_ui.panel.part.answers.remove("gitHosts.configure");
    }
    f.end();
}

/// Own (owner checklist 2026-11-26, BUGS #318, #325): the Lead's own section: its pet (off: a plain crown button) and the
/// pet's motion (still by default; it may hop while a Maestro works). The Lead itself is a module (Módulos).
fn lead(app: &mut App, ui: &mut egui::Ui, f: &mut Flow, p: &Value) {
    let pick = crate::cards::tools::pick;
    section(app, ui, f, Some("Lead"));
    let pet = p["leadPet"] != false;
    if let Some(Out::Toggle(on)) = row(app, ui, f, pick(app, "Mascote do Lead", "The Lead's pet"), Some(pick(app, "O rostinho no canto do canvas. Desligado, o Lead vira um botão simples com uma coroa.", "The face in the canvas corner. Off, the Lead is a plain crown button.")), false, vec![Ctl::Switch { on: pet, disabled: false }]).pop() {
        set(app, json!({ "leadPet": on }));
    }
    let motion = if p["leadPetMotion"] == "hop" { "hop" } else { "still" };
    let options = vec![("still".to_owned(), pick(app, "Parado", "Still").to_owned()), ("hop".to_owned(), pick(app, "Pula enquanto um terminal automático trabalha", "Hops while an automatic terminal works").to_owned())];
    if let Some(Out::Pick(v)) = row(app, ui, f, pick(app, "Animação do mascote", "The pet's motion"), None, !pet, vec![Ctl::Select { value: motion, options, disabled: !pet }]).pop() {
        set(app, json!({ "leadPetMotion": v }));
    }
    f.end();
}
