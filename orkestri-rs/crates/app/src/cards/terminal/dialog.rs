// ui/src/cards/TerminalDialog.jsx and its part of cards.css (.ork-terminal-dialog, .ork-td-*): the dialog that edits one
// terminal (Cancelar and Salvar in its head, three tabs: Detalhes, Aparência, Agente) and, without a terminal, the one
// that creates one ("Novo Terminal", the presets to start from over the same tabs, Criar). Nothing is stored before
// Salvar. Drawn in egui's foreground over a backdrop, at the window's own scale (not the canvas's).
use crate::draw::{self, mono, sans};
use crate::App;
use eframe::egui::{self, Align2, Color32, CornerRadius, Id, Key, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

struct L {
    title: &'static str, new_title: &'static str, create: &'static str, quick_start: &'static str, tabs: [&'static str; 3],
    name: &'static str, name_hint: &'static str, command: &'static str, command_hint: &'static str, presets_hint: &'static str,
    codex_daemon: &'static str, runs_in: &'static str, runs_in_workspace: &'static str, local: &'static str,
    folder: &'static str, folder_hint: &'static str, browse: &'static str, shell: &'static str, shell_workspace: &'static str, shell_next: &'static str, shell_wsl: &'static str,
    monitor: &'static str, monitor_hint: &'static str, maestro: &'static str, maestro_modes: [&'static str; 2], maestro_hint: &'static str, maestro_about: &'static str, maestro_body: &'static str,
    maestro_can: [(&'static str, &'static str); 3],
    agent_about: &'static str, search_roles: &'static str, all: &'static str, global: &'static str, new_role: &'static str, show_prompt: &'static str,
    hide_prompt: &'static str, in_use: &'static str, discover: &'static str, discover_hint: &'static str, remove_role: &'static str, discover_none: &'static str,
    discover_about: &'static str, import_roles: &'static str, icon: &'static str, emoji: &'static str, theme: &'static str, themes: [&'static str; 3],
    theme_custom: &'static str, paper: &'static str, photo: &'static str, photo_hint: &'static str, views: [&'static str; 2], chat_start: &'static str, chat_font: &'static str, roles_note: &'static str, role_name: &'static str,
    role_name_hint: &'static str, role_prompt: &'static str, role_scope: &'static str, role_global: &'static str, unavailable: &'static str, color: &'static str,
    colors: [&'static str; 8], custom_color: &'static str, font: &'static str, font_default: &'static str, inherits: &'static str, cancel: &'static str, save: &'static str,
}

// LABELS of TerminalDialog.jsx. `in_use` and `inherits` are its functions, filled where they are drawn ("{}").
const PT: L = L {
    title: "Editar Terminal", new_title: "Novo Terminal", create: "Criar", quick_start: "Início Rápido", tabs: ["Detalhes", "Aparência", "Agente"],
    name: "Nome do Terminal", name_hint: "Nome do terminal", command: "Comando", command_hint: "ex: claude, codex, ou deixe vazio para shell",
    presets_hint: "Preenche o comando com um dos seus agentes predefinidos.",
    codex_daemon: "Versões recentes do Codex precisam de --no-daemon para se comunicar corretamente com outros agentes no Orkestri.",
    runs_in: "Executa em", runs_in_workspace: "Padrão do Espaço de Trabalho", local: "Local", folder: "Diretório de Trabalho",
    folder_hint: "ex. ~/projeto ou /home/usuario/projeto", browse: "Procurar...", shell: "Shell", shell_workspace: "Padrão do espaço de trabalho",
    shell_next: "Terá efeito na próxima vez que este terminal iniciar.", shell_wsl: "No WSL o terminal usa o shell padrão da distro (o de login do seu usuário).", monitor: "Monitorar Atividade", monitor_hint: "Detecta a saída do terminal e avisa quando o trabalho termina.",
    maestro: "Modo", maestro_modes: ["Manual", "Auto"], maestro_hint: "Manual: pede a sua confirmação para abrir outro terminal. Auto: abre sozinho.", maestro_about: "Modos manual e automático",
    maestro_body: "Todo terminal pode montar e comandar uma equipe. O modo diz quanto ele faz sozinho:",
    maestro_can: [("Abrir terminais", "No automático ele abre na hora. No manual aparece um pedido, e nada abre sem você aprovar."),
        ("Comandar a equipe", "No automático ele encerra e dá responsabilidades aos terminais ligados a ele. No manual, só aos que ele abriu."),
        ("Conversar", "Nos dois modos ele fala com os terminais ligados a ele, sem pedir.")],
    agent_about: "Atribua uma responsabilidade para definir o foco deste agente.", search_roles: "Buscar responsabilidades...", all: "Todos", global: "Global",
    new_role: "Nova Responsabilidade", show_prompt: "Mostrar Descrição", hide_prompt: "Ocultar Descrição", in_use: "{} em uso", discover: "Descobrir Responsabilidades",
    discover_hint: "Procura arquivos de responsabilidade compartilhados no diretório de trabalho deste espaço de trabalho.", remove_role: "Remover Responsabilidade",
    discover_none: "Nenhuma responsabilidade nova encontrada",
    discover_about: "O Orkestri verifica `.orkestri/roles/*/role.json` dentro do diretório de trabalho deste espaço de trabalho. Responsabilidades que você já tem são ignoradas.",
    import_roles: "Importar", icon: "Ícone", emoji: "Emoji", theme: "Tema", themes: ["Sistema", "Escuro", "Claro"], theme_custom: "Personalizado", paper: "Fundo", photo: "Foto…", photo_hint: "Uma foto, animação ou vídeo atrás do texto deste terminal", views: ["Terminal", "Chat"],
    chat_start: "Iniciar no Modo de Chat", chat_font: "Sistema",
    roles_note: "As responsabilidades de agentes são gerenciadas pelo Orkestri. Uma cópia das instruções será criada em uma pasta `.orkestri` no projeto para o agente seguir ao iniciar. Considere adicionar `.orkestri` ao `.gitignore`.",
    role_name: "Nome", role_name_hint: "Nome da Responsabilidade", role_prompt: "Instruções", role_scope: "Espaço de trabalho", role_global: "Global (Todos os Espaços de Trabalho)",
    unavailable: "Indisponível", color: "Cor", colors: ["Azul", "Vermelho", "Verde", "Laranja", "Roxo", "Rosa", "Ciano", "Amarelo"], custom_color: "Cor personalizada",
    font: "Fonte", font_default: "Padrão das Configurações", inherits: "Herdando {} das Configurações.", cancel: "Cancelar", save: "Salvar",
};
const EN: L = L {
    title: "Edit Terminal", new_title: "New Terminal", create: "Create", quick_start: "Quick Start", tabs: ["Details", "Appearance", "Agent"],
    name: "Terminal Name", name_hint: "Terminal name", command: "Command", command_hint: "e.g. claude, codex, or leave empty for a shell",
    presets_hint: "Fills the command with one of your preset agents.",
    codex_daemon: "Recent versions of Codex need --no-daemon to communicate correctly with other agents in Orkestri.",
    runs_in: "Runs in", runs_in_workspace: "Workspace Default", local: "Local", folder: "Working Directory", folder_hint: "e.g. ~/project or /home/user/project",
    browse: "Browse...", shell: "Shell", shell_workspace: "Workspace default", shell_next: "Takes effect the next time this terminal starts.", shell_wsl: "In WSL the terminal uses the distro's default shell (your user's login shell).",
    monitor: "Monitor Activity", monitor_hint: "Detects the output of the terminal and tells you when the work ends.", maestro: "Mode", maestro_modes: ["Manual", "Auto"],
    maestro_hint: "Manual: asks you to confirm before it opens another terminal. Auto: opens it on its own.", maestro_about: "Manual and automatic modes",
    maestro_body: "Every terminal can build and command a team. The mode says how much it does on its own:",
    maestro_can: [("Open terminals", "In automatic mode it opens them at once. In manual mode you get a request, and nothing opens unless you agree."),
        ("Command the team", "In automatic mode it ends and gives roles to the terminals connected to it. In manual mode, only to the ones it opened."),
        ("Talk", "In both modes it talks to the terminals connected to it without asking.")],
    agent_about: "Assign a role to set the focus of this agent.", search_roles: "Search roles...", all: "All", global: "Global", new_role: "New Role",
    show_prompt: "Show Description", hide_prompt: "Hide Description", in_use: "{} in use", discover: "Discover Roles",
    discover_hint: "Looks for shared role files in the working directory of this workspace.", remove_role: "Remove Role", discover_none: "No new role found",
    discover_about: "Orkestri checks `.orkestri/roles/*/role.json` inside the working directory of this workspace. Roles you already have are ignored.",
    import_roles: "Import", icon: "Icon", emoji: "Emoji", theme: "Theme", themes: ["System", "Dark", "Light"], theme_custom: "Custom", paper: "Background", photo: "Picture…", photo_hint: "A picture, animation or video behind this terminal's text", views: ["Terminal", "Chat"],
    chat_start: "Start in Chat Mode", chat_font: "System",
    roles_note: "Agent roles are managed by Orkestri. A copy of the instructions is created in a `.orkestri` folder of the project for the agent to follow when it starts. Consider adding `.orkestri` to `.gitignore`.",
    role_name: "Name", role_name_hint: "Role Name", role_prompt: "Instructions", role_scope: "Workspace", role_global: "Global (All Workspaces)", unavailable: "Unavailable",
    color: "Colour", colors: ["Blue", "Red", "Green", "Orange", "Purple", "Pink", "Cyan", "Yellow"], custom_color: "Custom colour", font: "Font",
    font_default: "Settings Default", inherits: "Inheriting {} from Settings.", cancel: "Cancel", save: "Save",
};

const MAESTRO_GLYPHS: [&str; 3] = ["user-round-plus", "drama", "messages-square"];
/// The eight colours of the reference, in its order; the first is the one a new terminal has.
pub const COLORS: [&str; 8] = ["#007AFF", "#FF3B30", "#34C759", "#FF9500", "#AF52DE", "#FF2D55", "#5AC8FA", "#FFCC00"];
// ponytail: fixed-width families Windows has (the reference lists the installed ones; that needs a permission).
const FONTS: [&str; 5] = ["Cascadia Code", "Cascadia Mono", "Consolas", "Courier New", "Lucida Console"];
// ponytail: the three shells Windows machines usually have, at the places Settings > Terminal names them.
const SHELLS: [(&str, &str); 3] = [(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "Windows PowerShell"), (r"C:\Program Files\Git\bin\bash.exe", "Git Bash"),
    (r"C:\Windows\System32\cmd.exe", "Prompt de Comando")];
/// The icons a terminal can have, in the order of the reference: the stored id, and the glyph drawn for it.
pub const TERMINAL_ICONS: &[(&str, &str)] = &[("terminal", "terminal-window"), ("sparkles", "sparkles"), ("brain", "brain"), ("shield", "shield"), ("message-circle", "message-circle"),
    ("settings", "settings"), ("rectangle", "square"), ("server", "server"), ("globe", "globe"), ("hammer", "hammer"), ("wrench", "wrench"), ("zap", "zap"), ("cpu", "cpu"),
    ("memory-stick", "memory-stick"), ("laptop", "laptop"), ("monitor", "monitor"), ("paintbrush", "paintbrush"), ("folder", "folder"), ("file-text", "file-text"), ("box", "box"),
    ("shield-check", "shield-check"), ("eye", "eye"), ("wand", "wand"), ("theater", "theater"), ("contact", "contact"), ("lightbulb", "lightbulb"), ("leaf", "leaf"),
    ("flask-conical", "flask-conical"), ("graduation-cap", "graduation-cap"), ("book-open", "book-open"), ("bar-chart-3", "chart-column"), ("radio", "radio"),
    ("pencil-ruler", "pencil-ruler"), ("test-tube", "test-tube"), ("stethoscope", "stethoscope"), ("music", "music"), ("camera", "camera"), ("gamepad", "gamepad"), ("flag", "flag")];
/// The icons a preset or a responsibility can have, in the order of the reference: the stored id and its glyph.
pub const SYMBOL_GLYPHS: &[(&str, &str)] = &[("terminal", "terminal-window"), ("sparkle", "sparkle"), ("brain", "brain"), ("seal", "badge-check"),
    ("bubble.left.and.bubble.right", "messages-square"), ("gearshape", "settings"), ("rectangle.portrait", "rectangle-vertical"), ("server.rack", "server"),
    ("globe.americas", "globe"), ("hammer", "hammer"), ("wrench", "wrench"), ("bolt", "zap"), ("cpu", "cpu"), ("memorychip", "memory-stick"), ("laptopcomputer", "laptop"),
    ("desktopcomputer", "monitor"), ("paintbrush", "paintbrush"), ("folder", "folder"), ("doc.text", "file-text"), ("cube", "box"), ("shield.checkered", "shield-check"),
    ("eye", "eye"), ("wand.and.stars", "wand-sparkles"), ("theatermasks", "drama"), ("person.text.rectangle", "contact"), ("lightbulb", "lightbulb"), ("leaf", "leaf"),
    ("flask", "flask-conical"), ("graduationcap", "graduation-cap"), ("books.vertical", "library"), ("chart.bar", "chart-column"),
    ("antenna.radiowaves.left.and.right", "radio-tower"), ("pencil.and.ruler", "pencil-ruler"), ("testtube.2", "test-tube"), ("stethoscope", "stethoscope"),
    ("music.note", "music"), ("camera", "camera"), ("gamecontroller", "gamepad-2"), ("flag", "flag")];

fn icons() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    TERMINAL_ICONS.iter()
}
fn symbols() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    SYMBOL_GLYPHS.iter()
}
pub fn symbol_glyph(icon: &Value) -> Option<&'static str> {
    symbols().find(|(id, _)| icon == *id).map(|(_, g)| *g)
}

/// The responsibility assigned to a terminal, as the preference `rolePresets` holds it. Own (BUGS #655): in a workspace of
/// another computer it is that computer's (`roles`, `ork_coop::policy::roles`).
pub fn role_of<'a>(workspace: &'a Value, terminal: &Value, preferences: &'a Value) -> Option<&'a Value> {
    let id = &terminal["assignedRoleId"];
    if !id.is_string() { return None }
    [&workspace["roles"], &preferences["rolePresets"]].into_iter().filter_map(Value::as_array).flatten().find(|r| same_id(&r["id"], id))
}

/// The glyph of a terminal's own icon, or None when it has none the app knows.
pub fn glyph_of_icon(icon: Option<&str>) -> Option<&'static str> {
    let icon = icon?;
    icons().find(|(id, _)| *id == icon).map(|(_, glyph)| *glyph)
}

const THEME_IDS: [(&str, &str); 2] = [("dark", "orkestri-dark"), ("light", "orkestri-light")];

/// The theme of one terminal as it is stored: "system" for the one of Settings, or one of the two fixed ones. Own (owner
/// request 2026-12-09, BUGS #536): or its own, `custom:#rrggbb`, its screen's colour.
pub fn theme_of_terminal(terminal: &Value) -> String {
    if terminal["themeId"].is_null() {
        return "system".into();
    }
    // Terminals saved by older builds and the Electron app name the fixed themes after the old product: read as ours.
    let id = terminal["themeId"]["custom"]["id"].as_str().unwrap_or_default();
    if id.strip_prefix("custom:").and_then(draw::css_color).is_some() {
        return id.into();
    }
    let id = id.strip_prefix(&ork_store::old_name()).map_or(id.to_string(), |rest| format!("orkestri{rest}"));
    THEME_IDS.iter().find(|(_, known)| id == *known).map_or("custom".into(), |(key, _)| (*key).into())
}

fn theme_id(theme: &str) -> Value {
    let own = theme.strip_prefix("custom:").and_then(draw::css_color).is_some().then_some(theme);
    own.or_else(|| THEME_IDS.iter().find(|(key, _)| *key == theme).map(|(_, id)| *id))
        .map_or(Value::Null, |id| json!({ "type": "custom", "custom": { "id": id, "kind": "fixed" } }))
}

/// BUGS #536: the colour of a terminal's own theme, when it has one.
pub fn custom_paper(terminal: &Value) -> Option<Color32> {
    theme_of_terminal(terminal).strip_prefix("custom:").and_then(draw::css_color)
}

fn same_id(a: &Value, b: &Value) -> bool {
    a == b || (a.is_null() && b.is_null()) || matches!((a.as_str(), b.as_str()), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

/// The program a command starts: its first word, without folder or .exe/.cmd, in lower case.
pub fn program_of(command: &str) -> String {
    let first = command.split_whitespace().next().unwrap_or_default();
    let name = first.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    name.strip_suffix(".exe").or_else(|| name.strip_suffix(".cmd")).unwrap_or(&name).to_owned()
}

/// Own (owner report 2026-11-24): the commands the dialog offers: each preset's, and for Claude Code, Codex and
/// Antigravity the same agent without its permission prompts and sandbox (Codex's Windows sandbox runs each command as
/// another account, which cannot reach the `orkestri` command: no connection works in it).
pub(crate) fn command_rows(presets: &[Value], english: bool) -> Vec<(String, String)> {
    let mut rows = vec![];
    for p in presets {
        let (name, command) = (p["name"].as_str().unwrap_or_default().to_owned(), p["command"].as_str().unwrap_or_default().to_owned());
        rows.push((name.clone(), command.clone()));
        let free = match program_of(&command).as_str() {
            "claude" if !command.contains("--dangerously-skip-permissions") => Some(format!("{command} --dangerously-skip-permissions")),
            "codex" if !command.contains("--yolo") && !command.contains("--dangerously-bypass") => Some(format!("{command} --yolo")),
            "agy" if !command.contains("--dangerously-skip-permissions") => Some(format!("{command} --dangerously-skip-permissions")),
            _ => None,
        };
        if let Some(free) = free {
            rows.push((format!("{name} {}", if english { "(no permission prompts)" } else { "(sem pedir permissão)" }), free));
        }
    }
    rows
}

/// The kind of agent a command starts, by its program; anything else is a plain shell command.
pub fn agent_of(command: &str) -> &'static str {
    match program_of(command).as_str() {
        "claude" => "claudeCode",
        "codex" => "codex",
        "agy" => "antigravityCLI",
        "opencode" => "openCode",
        "gemini" => "geminiCLI",
        _ => "genericShell",
    }
}

/// Codex without --no-daemon: the dialog warns.
pub fn needs_no_daemon(command: &str) -> bool {
    program_of(command) == "codex" && !command.split_whitespace().any(|w| w == "--no-daemon")
}

fn color_of(terminal: &Value) -> String {
    super::tint(terminal).and(terminal["color"].as_str()).map_or(COLORS[0].into(), str::to_owned)
}

/// What the dialog edits, in the order the JSX keeps it (the order of the fields of a change).
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub name: String,
    pub command: String,
    pub working_directory: String,
    pub shell_path: String,
    pub monitor_with_ombro: bool,
    pub is_manager: bool,
    pub color: String,
    pub font_family: String,
    pub font_size: i64,
    pub icon: Value,
    pub theme: String,
    pub assigned_role_id: Value,
    pub start_in_chat_mode: bool,
    /// Own (owner request 2026-12-14, BUGS #555): the size of this terminal's chat text (the settings' until changed).
    pub chat_font_size: i64,
    /// Own (owner request 2026-12-16, BUGS #563): the look of this terminal's chat view (`super::Style`), "" the bubbles.
    pub chat_style: String,
    /// Own (owner request 2026-11-22, BUGS #138): "Executa em": None follows the workspace, Some(None) is this computer,
    /// Some(Some(distro)) a WSL distribution (`inheritsWorkspaceEnvironment`, `wslConfig` of the card).
    pub runs: Option<Option<String>>,
}

impl Draft {
    pub fn of(terminal: &Value, preferences: &Value) -> Draft {
        let s = |k: &str| terminal[k].as_str().unwrap_or_default().to_owned();
        Draft {
            name: s("name"), command: s("command"), working_directory: s("workingDirectory"), shell_path: s("shellPath"),
            monitor_with_ombro: terminal["monitorWithOmbro"] == true, is_manager: terminal["isManager"] == true, color: color_of(terminal),
            font_family: s("fontFamily"), font_size: terminal["fontSize"].as_i64().or(preferences["defaultTerminalFontSize"].as_i64()).unwrap_or(13),
            icon: terminal["icon"].clone(), theme: theme_of_terminal(terminal), assigned_role_id: terminal["assignedRoleId"].clone(),
            start_in_chat_mode: terminal["startInChatMode"] == true,
            chat_font_size: super::chat_font_size(terminal, preferences).round() as i64,
            chat_style: s("chatStyle"),
            runs: (terminal["inheritsWorkspaceEnvironment"] == false).then(|| terminal["wslConfig"]["distribution"].as_str().map(str::to_owned)),
        }
    }
    fn entries(&self) -> Vec<(&'static str, Value)> {
        let wsl = self.runs.clone().flatten().map_or(Value::Null, |d| json!({ "distribution": d }));
        vec![("name", json!(self.name)), ("command", json!(self.command)), ("workingDirectory", json!(self.working_directory)), ("shellPath", json!(self.shell_path)),
            ("monitorWithOmbro", json!(self.monitor_with_ombro)), ("isManager", json!(self.is_manager)), ("color", json!(self.color)), ("fontFamily", json!(self.font_family)),
            ("fontSize", json!(self.font_size)), ("icon", self.icon.clone()), ("theme", json!(self.theme)), ("startInChatMode", json!(self.start_in_chat_mode)),
            ("chatFontSize", json!(self.chat_font_size)), ("chatStyle", json!(self.chat_style)), ("inheritsWorkspaceEnvironment", json!(self.runs.is_none())), ("wslConfig", wsl)]
    }
}

/// Own (BUGS #138): the choices of "Executa em" (what is stored, what is shown): the workspace's, this computer, and each
/// WSL distribution offered (none while WSL is off in the settings); the card's own distribution stays offered.
fn runs_options(l: &L, distros: &[String], wsl_on: bool, own: &Option<Option<String>>) -> Vec<(Option<Option<String>>, String)> {
    let mut list: Vec<String> = if wsl_on { distros.to_vec() } else { vec![] };
    if let Some(Some(d)) = own && !list.contains(d) { list.push(d.clone()); }
    let mut options = vec![(None, l.runs_in_workspace.to_owned()), (Some(None), l.local.to_owned())];
    options.extend(list.into_iter().map(|d| (Some(Some(d.clone())), format!("WSL · {d}"))));
    options
}

/// Own (orkestri-releases#1, "ele ainda não enxerga os folders no WSL"): Procurar... for a folder that runs in `distro`
/// opens the system's box in that distro's share, where the field's Linux path is (`~` and an empty field: its `/home`;
/// `/mnt/c/x` is `C:\x`); the folder chosen there is written back as Linux names it. Without a distro both stay as they are.
pub(crate) fn browse_start(folder: &str, distro: Option<&str>) -> Value {
    let folder = folder.trim();
    match distro {
        Some(d) if folder.is_empty() || folder.starts_with('~') => json!(format!("\\\\wsl.localhost\\{d}\\home")),
        Some(d) => json!(ork_core::cli::windows_path(folder, d)),
        None if folder.is_empty() => Value::Null,
        None => json!(folder),
    }
}

pub(crate) fn browse_picked(picked: &str, distro: Option<&str>) -> String {
    distro.map_or_else(|| picked.to_owned(), |d| ork_pty::wsl::linux_dir(picked, d))
}

/// The change Salvar stores, and whether the responsibility changed (it is not a field of the card: the desktop assigns it).
pub fn edit_fields(first: &Draft, draft: &Draft, taken: &[String]) -> (Map<String, Value>, bool) {
    let before: Map<String, Value> = first.entries().into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let mut fields: Map<String, Value> = draft.entries().into_iter().filter(|(k, v)| before[*k] != *v).map(|(k, v)| (k.to_owned(), v)).collect();
    let role = !same_id(&draft.assigned_role_id, &first.assigned_role_id);
    if let Some(name) = fields.get("name").and_then(Value::as_str).map(str::to_owned) {
        let wanted = name.trim();
        let free = super::free_name(wanted, taken);
        // A terminal is never left without a name.
        if !wanted.is_empty() && free != first.name { fields.insert("name".into(), json!(free)) } else { fields.remove("name") };
    }
    if let Some(family) = fields.get("fontFamily").and_then(Value::as_str).map(str::to_owned) {
        fields.insert("fontFamily".into(), if family.trim().is_empty() { Value::Null } else { json!(family.trim()) });
    }
    if let Some(theme) = fields.remove("theme") {
        fields.insert("themeId".into(), theme_id(theme.as_str().unwrap_or_default()));
    }
    // A terminal set to start in the chat mode goes back to its screen, as the original stores it.
    if fields.get("startInChatMode") == Some(&json!(true)) {
        fields.insert("prefersChatMode".into(), json!(false));
    }
    (fields, role)
}

/// The fields of a new terminal (onCreate), from the draft and the preset it started from.
pub fn create_fields(draft: &Draft, preset: &Value, taken: &[String]) -> Value {
    let name = super::free_name(if draft.name.trim().is_empty() { preset["name"].as_str().unwrap_or_default() } else { draft.name.trim() }, taken);
    let agent_type = if draft.command == preset["command"].as_str().unwrap_or_default() { preset["agentType"].as_str().unwrap_or("genericShell") } else { agent_of(&draft.command) };
    let trim_or_null = |s: &str| if s.trim().is_empty() { Value::Null } else { json!(s.trim()) };
    let entries: Map<String, Value> = draft.entries().into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    json!({ "name": name, "command": draft.command, "agentType": agent_type, "workingDirectory": trim_or_null(&draft.working_directory),
        "monitorWithOmbro": draft.monitor_with_ombro, "isManager": draft.is_manager, "color": draft.color, "icon": draft.icon,
        "fontFamily": trim_or_null(&draft.font_family), "fontSize": draft.font_size, "themeId": theme_id(&draft.theme),
        "inheritsWorkspaceEnvironment": entries["inheritsWorkspaceEnvironment"], "wslConfig": entries["wslConfig"] })
}

/// The value after the pointer went `dx` px to the side of where `start` was pressed (number-drag.js `draggedTo`).
pub fn dragged_to(start: i64, dx: f32) -> i64 {
    (start + (dx / 4.0).trunc() as i64).max(1)
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Details = 0,
    Look = 1,
    Agent = 2,
}

struct RoleForm {
    name: String,
    prompt: String,
    workspace_id: String,
    color: String,
    icon: String,
}

pub struct TerminalDialog {
    node: Option<Value>,
    workspace_id: String,
    first: Draft,
    draft: Draft,
    tab: Tab,
    chat_view: bool,
    presets: Vec<Value>,
    preset: usize,
    role_query: String,
    role_scope: &'static str,
    shown_role: Option<String>,
    role_form: Option<RoleForm>,
    found: Option<(Vec<Value>, HashSet<String>)>,
    open: Option<(&'static str, Rect)>,
    busy: bool,
    shown_icon: &'static str,
    /// The fields Criar made, for the canvas to make the card.
    pub made: Option<Value>,
    height: f32,
    scroll: f32,
    icons_scroll: f32,
    roles_scroll: f32,
    size_drag: Option<(i64, f32)>,
    /// Own (BUGS #138): the WSL distributions, listed on a thread as the box opens.
    distros: Vec<String>,
    listing: Option<std::sync::mpsc::Receiver<Vec<String>>>,
}

impl TerminalDialog {
    fn new(app: &App, workspace: &Value, node: Option<&Value>) -> Self {
        let preferences = &app.store.state.preferences;
        let creating = node.is_none();
        let stored: Vec<Value> = preferences["agentPresets"].as_array().into_iter().flatten().filter(|p| p["isActive"] != false && p["name"].is_string()).cloned().collect();
        let presets = if creating && stored.is_empty() { vec![json!({ "id": "shell", "name": ork_store::preference_defaults::PLAIN, "command": "", "icon": "terminal", "agentType": "genericShell" })] } else { stored };
        let terminal = match node {
            Some(node) => node["content"]["terminal"].clone(),
            None => {
                let p = &presets[0];
                json!({ "name": p["name"], "command": p["command"].as_str().unwrap_or_default(), "monitorWithOmbro": true, "isManager": true, // Own (owner request 2026-12-29, BUGS #670): the person's start in automatic mode
                    "color": p["color"].as_str().or_else(|| super::agent_color(p)) })
            }
        };
        let first = Draft::of(&terminal, preferences);
        let shown_icon = node.map_or("terminal", |n| if super::glyph_of(&n["content"]["terminal"], preferences) == "brain" { "brain" } else { "terminal" });
        TerminalDialog {
            node: node.cloned(), workspace_id: workspace["id"].as_str().unwrap_or_default().to_owned(), draft: first.clone(), first, tab: Tab::Details, chat_view: false,
            presets, preset: 0, role_query: String::new(), role_scope: "all", shown_role: None, role_form: None, found: None, open: None, busy: false, shown_icon, made: None,
            height: 580.0, scroll: 0.0, icons_scroll: 0.0, roles_scroll: 0.0, size_drag: None, distros: vec![], listing: crate::shell::boxes::listing(),
        }
    }
    pub fn edit(app: &App, workspace: &Value, node: &Value) -> Self {
        Self::new(app, workspace, Some(node))
    }
    pub fn create(app: &App, workspace: &Value) -> Self {
        Self::new(app, workspace, None)
    }
    pub fn node_id(&self) -> Option<&str> {
        self.node.as_ref().and_then(|n| n["id"].as_str())
    }
    fn creating(&self) -> bool {
        self.node.is_none()
    }
}

/// What is drawn this frame: the painter, the theme and the press that came in.
struct Ui<'a> {
    ui: &'a mut egui::Ui,
    t: crate::theme::Theme,
}

impl Ui<'_> {
    fn text(&self, x: f32, top: f32, line: f32, text: &str, font: draw::Font, color: Color32, anchor: Align2, max: Option<f32>) -> f32 {
        draw::text(self.ui, x, top, line, text, font, color, anchor, max)
    }
    fn click(&mut self, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> egui::Response {
        self.ui.interact(rect, Id::NULL.with(("terminal-dialog", id)), Sense::click())
    }
    fn field_border(&self) -> Color32 {
        if self.t.dark { self.t.border } else { Color32::from_black_alpha(0x1a) }
    }
    /// A text field of the dialog: 1 px border, its radius, the text 8.125 in, the placeholder when empty.
    #[allow(clippy::too_many_arguments)]
    fn input(&mut self, rect: Rect, id: &str, value: &mut String, size: f32, mono_font: bool, placeholder: &str, radius: f32, enabled: bool) -> egui::Response {
        let edit_id = Id::NULL.with(("terminal-dialog-input", id));
        let focused = self.ui.memory(|m| m.has_focus(edit_id));
        draw::rounded(self.ui, rect, radius, Color32::TRANSPARENT, Stroke::new(1.0, if focused { self.t.accent } else { self.field_border() }));
        let pad = if id == "size" || id == "family" { 6.5 } else { 8.125 };
        let right = if id == "family" { 22.75 } else { pad };
        let inner = Rect::from_min_max(Pos2::new(rect.left() + 1.0 + pad, rect.top()), Pos2::new(rect.right() - 1.0 - right, rect.bottom()));
        let font = if mono_font { mono(size) } else { sans(size, 400.0) };
        // An input centres its inner editor (a line of the font's own height) in its content box, inside the border and the
        // padding of 3.25; the text is a line box of that height in it. Measured: the fields of the dialog within 0.03.
        let (ascent, descent) = font.metrics();
        let ppp = self.ui.ctx().pixels_per_point();
        let normal = ((ascent * ppp).round() + (descent * ppp).round()) / ppp;
        let content = rect.shrink2(Vec2::new(0.0, 1.0 + 3.25));
        let editor = content.top() + (content.height() - normal) / 2.0;
        if value.is_empty() {
            draw::text(self.ui, inner.left(), editor, normal, placeholder, font, self.t.fg_muted, Align2::LEFT_TOP, Some(inner.width()));
        }
        let (top, height) = super::field_top(self.ui, font, draw::baseline(self.ui, editor, normal, font));
        let edit = egui::TextEdit::singleline(value).id(edit_id).frame(egui::Frame::NONE).margin(egui::Margin::ZERO)
            .font(egui::FontId::new(size, font.family())).text_color(self.t.fg).desired_width(inner.width()).interactive(enabled);
        self.ui.put(Rect::from_min_size(Pos2::new(inner.left(), top), Vec2::new(inner.width(), height)), edit)
    }
    /// .ork-switch: 38 by 22, the knob of 18 at 1 px inside its border, at the right when on.
    fn switch(&mut self, at: Pos2, on: bool, id: &str) -> bool {
        let rect = Rect::from_min_size(at, Vec2::new(38.0, 22.0));
        let off = if self.t.dark { Color32::from_white_alpha(0x40) } else { Color32::from_black_alpha(0x29) };
        draw::fill(self.ui, rect, 11.0, if on { self.t.accent } else { off });
        let knob = Pos2::new(rect.left() + 2.0 + 9.0 + if on { 16.0 } else { 0.0 }, rect.top() + 2.0 + 9.0);
        self.ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 3, spread: 0, color: Color32::from_black_alpha(0x4d) }.as_shape(Rect::from_center_size(knob, Vec2::splat(18.0)), CornerRadius::same(9)));
        self.ui.painter().circle_filled(knob, 9.0, Color32::WHITE);
        self.click(rect, ("switch", id)).clicked()
    }
    /// A select of the dialog (.ork-td-select): the value, the chevron at the right; a press opens its list.
    fn select(&mut self, rect: Rect, text: &str, id: &'static str, enabled: bool, glyphs: &mut crate::glyph::Glyphs) -> Option<Rect> {
        draw::rounded(self.ui, rect, 6.125, self.t.bg_elevated, Stroke::new(1.0, self.field_border()));
        // Measured: a disabled select's text is the system's GrayText (#6d6d6d), as Chromium draws it.
        let ink = if enabled { self.t.fg } else { Color32::from_gray(0x6d) };
        self.text(rect.left() + 1.0 + 8.125, rect.top() + 1.0 + 3.25, 18.5714, text, sans(13.0, 400.0), ink, Align2::LEFT_TOP, Some(rect.width() - 31.0));
        super::paint_glyph(glyphs, self.ui, "chevron-down", Pos2::new(rect.right() - 6.5 - 9.75, rect.center().y - 4.875), 9.75, 2.0, self.t.fg_muted);
        (self.click(rect, ("select", id)).clicked() && enabled).then_some(rect)
    }
}

fn hex(color: &str) -> Color32 {
    draw::css_color(color).unwrap_or(Color32::GRAY)
}

/// Draws the open dialog of `app.terminals.dialog` and acts on what is pressed in it.
pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let Some(mut d) = app.terminals.dialog.take() else { return };
    let mut close = false;
    let screen = ui.ctx().content_rect();
    egui::Area::new(Id::NULL.with("terminal-dialog")).order(Order::Foreground).fixed_pos(screen.min).show(ui.ctx(), |ui| {
        // .ork-backdrop: the window under a veil; a press on it closes the dialog.
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(0x8c));
        let backdrop = ui.interact(screen, Id::NULL.with("terminal-dialog-backdrop"), Sense::click());
        crate::shell::window_bar(ui, screen, app.theme.fg); // Own (BUGS #124): the window moves under the dialog too
        let height = if d.creating() && d.role_form.is_none() { d.height } else { 580.0f32 }.min(screen.height() - 32.0);
        let rect = Rect::from_center_size(screen.center(), Vec2::new(480.0, height));
        if backdrop.clicked() && backdrop.interact_pointer_pos().is_some_and(|p| !rect.contains(p)) && d.open.is_none() {
            if d.role_form.is_some() { d.role_form = None } else { close = true }
        }
        let t = app.theme;
        crate::cards::tools::shadow(ui.painter(), rect, 12.125, 25.0, 50.0, -12.0, Color32::from_black_alpha(0x40));
        draw::fill(ui, rect, 12.125, t.background);
        ui.interact(rect, Id::NULL.with("terminal-dialog-box"), Sense::click());
        let mut u = Ui { ui, t };
        close |= body(app, &mut u, &mut d, rect);
        let escape = u.ui.input(|i| i.key_pressed(Key::Escape));
        if escape {
            if d.open.is_some() { d.open = None } else if d.found.is_some() { d.found = None } else if d.role_form.is_some() { d.role_form = None } else { close = true }
        }
    });
    if !close {
        app.terminals.dialog = Some(d);
    }
}

/// The head of the dialog: Cancelar, the title, Salvar (or Criar), 44 high with a hairline under it.
fn head(u: &mut Ui, rect: Rect, title: &str, cancel: &str, save: &str, save_enabled: bool) -> (bool, bool) {
    let t = u.t;
    let head = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 44.0));
    u.ui.painter().rect_filled(head, CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, t.background.gamma_multiply(0.7));
    u.ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, t.border));
    let mid = head.top() + 9.75 + 33.25 / 2.0;
    let cw = draw::width(u.ui, cancel, sans(17.0, 500.0)) + 2.0 * 8.125 + 2.0;
    let cancel_rect = Rect::from_min_size(Pos2::new(head.left() + 9.75, mid - 13.0), Vec2::new(cw, 26.0));
    let cancel_response = u.click(cancel_rect, "cancel");
    // Cancelar has the keyboard when the dialog opens (Dialog.jsx focuses its first button): it shows the hover paper.
    if cancel_response.hovered() || u.ui.memory(|m| m.focused()).is_none() {
        draw::fill(u.ui, cancel_rect, 8.125, t.bg_hover);
    }
    u.text(cancel_rect.left() + 9.125, cancel_rect.top() + 1.0 + (24.0 - 24.2857) / 2.0, 24.2857, cancel, sans(17.0, 500.0), t.accent_text(), Align2::LEFT_TOP, None);
    u.text(head.center().x, mid - 21.25 / 2.0, 21.25, title, sans(17.0, 600.0), t.fg, Align2::CENTER_TOP, None);
    let sw = draw::width(u.ui, save, sans(15.0, 500.0)) + 2.0 * 8.125 + 2.0;
    let save_rect = Rect::from_min_size(Pos2::new(head.right() - 9.75 - sw, mid - 13.0), Vec2::new(sw, 26.0));
    let save_response = u.click(save_rect, "save");
    if save_response.hovered() && save_enabled {
        draw::fill(u.ui, save_rect, 8.125, t.bg_hover);
    }
    u.text(save_rect.left() + 9.125, save_rect.top() + 1.0 + (24.0 - 21.4286) / 2.0, 21.4286, save, sans(15.0, 500.0), if save_enabled { t.accent_text() } else { t.accent_text().gamma_multiply(0.5) }, Align2::LEFT_TOP, None);
    (cancel_response.clicked(), save_response.clicked() && save_enabled)
}

/// A pill of tabs (.ork-td-tabs): the chosen one on the paper of the app, with its small shadow.
fn tabs(u: &mut Ui, at: Pos2, widths: &[f32], labels: &[&str], chosen: usize, disabled: Option<usize>, id: &str) -> Option<usize> {
    let t = u.t;
    let total: f32 = widths.iter().sum::<f32>() + 1.625 * (widths.len() as f32 - 1.0) + 3.25;
    let pill = Rect::from_min_size(at, Vec2::new(total, 28.32));
    draw::fill(u.ui, pill, 9.0, t.fg.gamma_multiply(0.06));
    u.ui.painter().rect_stroke(pill, 9.0, Stroke::new(0.5, Color32::from_black_alpha(0x0a)), StrokeKind::Inside);
    let mut x = pill.left() + 1.625;
    let mut pressed = None;
    for (index, (w, label)) in widths.iter().zip(labels).enumerate() {
        let button = Rect::from_min_size(Pos2::new(x, pill.top() + 1.625), Vec2::new(*w, 25.07));
        if index == chosen {
            u.ui.painter().add(egui::epaint::Shadow { offset: [0, 1], blur: 2, spread: 0, color: Color32::from_black_alpha(0x1f) }.as_shape(button, CornerRadius::same(7)));
            draw::rounded(u.ui, button, 7.0, t.bg, Stroke::new(0.5, Color32::from_black_alpha(0x14)));
        }
        let off = disabled == Some(index);
        // A disabled button stands at .45 (shell.css `button:disabled`).
        let color = if index == chosen { t.fg } else if off { t.fg_muted.gamma_multiply(0.45) } else { t.fg_muted };
        u.text(button.center().x, button.top() + 3.25, 18.5714, label, sans(13.0, 500.0), color, Align2::CENTER_TOP, None);
        if u.click(button, (id, index)).clicked() && !off {
            pressed = Some(index);
        }
        x += w + 1.625;
    }
    pressed
}

/// The colours of a terminal: eight of the reference and one of the person's own; the chosen one wears a ring.
fn swatches(u: &mut Ui, at: Pos2, value: &str, id: &str, l: &L) -> Option<String> {
    let t = u.t;
    let mut picked = None;
    let chosen_own = !COLORS.iter().any(|c| c.eq_ignore_ascii_case(value));
    for index in 0..9 {
        let rect = Rect::from_min_size(Pos2::new(at.x + index as f32 * 26.0, at.y), Vec2::splat(19.5));
        let chosen = if index < 8 { COLORS[index].eq_ignore_ascii_case(value) } else { chosen_own };
        if chosen {
            u.ui.painter().circle_filled(rect.center(), 9.75 + 4.0, t.accent);
            u.ui.painter().circle_filled(rect.center(), 9.75 + 2.0, t.background);
        }
        if index < 8 {
            u.ui.painter().circle_filled(rect.center(), 9.75, hex(COLORS[index]));
            u.ui.painter().circle_stroke(rect.center(), 9.25, Stroke::new(1.0, Color32::from_black_alpha(0x1a)));
            if u.click(rect, (id, index)).on_hover_text(l.colors[index]).clicked() {
                picked = Some(COLORS[index].to_owned());
            }
        } else {
            // The conic gradient of the custom colour.
            let ring = ["#ff3b30", "#ff9500", "#ffcc00", "#34c759", "#5ac8fa", "#007aff", "#af52de", "#ff2d55", "#ff3b30"];
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.center(), hex("#ffffff").gamma_multiply(0.0));
            let steps = 48;
            for s in 0..=steps {
                let f = s as f32 / steps as f32;
                let a = (f * 360.0 - 90.0).to_radians();
                let i = (f * 8.0).floor().min(7.0) as usize;
                let local = f * 8.0 - i as f32;
                let color = egui::lerp(egui::Rgba::from(hex(ring[i]))..=egui::Rgba::from(hex(ring[i + 1])), local);
                mesh.colored_vertex(rect.center() + Vec2::new(a.cos(), a.sin()) * 9.75, color.into());
                if s > 0 {
                    mesh.add_triangle(0, s, s + 1);
                }
            }
            let centre = mesh.vertices[1].color;
            mesh.vertices[0].color = centre;
            u.ui.painter().add(mesh);
            // Own (owner report 2026-11-27, BUGS #365): the wheel opens a picker of any colour (it did nothing).
            let open_id = Id::NULL.with((id, "custom-open"));
            let mut open = u.ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
            let wheel = u.ui.interact(rect, Id::NULL.with((id, "custom")), Sense::click()).on_hover_text(l.custom_color);
            if wheel.hovered() {
                u.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if wheel.clicked() {
                open = !open;
            }
            if open {
                let mut color = draw::css_color(value).unwrap_or(Color32::WHITE);
                let area = egui::Area::new(Id::NULL.with((id, "custom-picker"))).order(egui::Order::Foreground).fixed_pos(rect.left_bottom() + Vec2::new(-120.0, 8.0))
                    .show(u.ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            if egui::color_picker::color_picker_color32(ui, &mut color, egui::color_picker::Alpha::Opaque) {
                                picked = Some(format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b()));
                            }
                        });
                    });
                if area.response.clicked_elsewhere() && !wheel.clicked() {
                    open = false;
                }
            }
            u.ui.data_mut(|d| d.insert_temp(open_id, open));
        }
    }
    picked
}

/// The grid of icons: eight to a row in a box of 120 that scrolls, the chosen one on a tint of the accent.
fn icon_grid(u: &mut Ui, glyphs: &mut crate::glyph::Glyphs, at: Pos2, list: &[(&str, &str)], chosen: &str, scroll: &mut f32, id: &str, unavailable: &str, emoji: &str) -> Option<String> {
    let t = u.t;
    let rect = Rect::from_min_size(at, Vec2::new(454.0, 120.0));
    draw::rounded(u.ui, rect, 8.125, t.bg, Stroke::new(1.0, t.border));
    let inner = rect.shrink(1.0 + 6.5);
    let count = list.len() + 1;
    let rows = count.div_ceil(8);
    let content = rows as f32 * 26.0 + (rows as f32 - 1.0) * 4.875;
    let width = inner.width() - 8.0;
    let column = (width - 7.0 * 4.875) / 8.0;
    if u.ui.rect_contains_pointer(rect) {
        *scroll = (*scroll - u.ui.input(|i| i.smooth_scroll_delta.y)).clamp(0.0, (content - inner.height()).max(0.0));
    }
    let mut picked = None;
    let clip = u.ui.clip_rect();
    u.ui.set_clip_rect(rect.shrink(1.0).intersect(clip));
    for index in 0..count {
        let (row, col) = (index / 8, index % 8);
        let button = Rect::from_min_size(Pos2::new(inner.left() + col as f32 * (column + 4.875), inner.top() + row as f32 * 30.875 - *scroll), Vec2::splat(26.0));
        if index == 0 {
            // The emoji panel of Windows is not opened by this app.
            u.text(button.center().x, button.top() + 4.0, 18.0, "😀", sans(18.0, 400.0), t.fg.gamma_multiply(0.8 * 0.45), Align2::CENTER_TOP, None);
            u.ui.interact(button, Id::NULL.with((id, "emoji")), Sense::hover()).on_hover_text(format!("{emoji} ({unavailable})"));
            continue;
        }
        let (icon, glyph) = list[index - 1];
        let response = u.click(button, (id, index));
        if icon == chosen {
            draw::fill(u.ui, button, 6.125, t.accent.gamma_multiply(0.15));
            u.ui.painter().rect_stroke(button, 6.125, Stroke::new(1.5, t.accent), StrokeKind::Outside);
        } else if response.hovered() {
            draw::fill(u.ui, button, 6.125, t.bg_hover);
        }
        super::paint_glyph(glyphs, u.ui, glyph, button.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg.gamma_multiply(0.8));
        if response.clicked() {
            picked = Some(icon.to_owned());
        }
    }
    u.ui.set_clip_rect(clip);
    if content > inner.height() {
        let bar = Rect::from_min_max(Pos2::new(rect.right() - 1.0 - 8.0, rect.top() + 1.0), Pos2::new(rect.right() - 1.0, rect.bottom() - 1.0));
        let h = bar.height() * inner.height() / content;
        let top = bar.top() + (bar.height() - h) * *scroll / (content - inner.height());
        draw::fill(u.ui, Rect::from_min_size(Pos2::new(bar.left() + 2.0, top + 2.0), Vec2::new(4.0, h - 4.0)), 2.0, t.fg.gamma_multiply(0.25));
    }
    picked
}

/// The dialog's content; answers whether it is to close.
fn body(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, rect: Rect) -> bool {
    let l = if app.texts.english { &EN } else { &PT };
    let t = u.t;
    let workspace = super::workspace_of(app, &d.workspace_id);
    let preferences = app.store.state.preferences.clone();
    if d.role_form.is_some() {
        return role_form(app, u, d, rect, l, &workspace, &preferences);
    }
    let creating = d.creating();
    let (cancel, save) = head(u, rect, if creating { l.new_title } else { l.title }, l.cancel, if creating { l.create } else { l.save }, !d.busy);
    if cancel {
        return true;
    }
    let mut y = rect.top() + 44.0;
    if creating {
        // The presets to start from, five to a row.
        u.text(rect.left() + 13.0, y + 13.0, 15.7143, &l.quick_start.to_uppercase(), sans(11.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 13.0 + 15.7143 + 4.875;
        let w = (454.0 - 4.0 * 3.25) / 5.0;
        for (index, preset) in d.presets.clone().iter().enumerate() {
            let button = Rect::from_min_size(Pos2::new(rect.left() + 13.0 + (index % 5) as f32 * (w + 3.25), y + (index / 5) as f32 * 57.25), Vec2::new(w, 54.0));
            let response = u.click(button, ("preset", index));
            let pressed = index == d.preset;
            if pressed {
                draw::fill(u.ui, button, 12.125, t.accent.gamma_multiply(0.1));
            } else if response.hovered() {
                draw::fill(u.ui, button, 12.125, t.bg_hover);
            }
            let color = if pressed { t.fg } else { t.fg_muted };
            super::paint_glyph(&mut app.glyphs, u.ui, super::brand_of(preset).or_else(|| symbol_glyph(&preset["icon"])).unwrap_or("terminal-window"), Pos2::new(button.center().x - 12.0, button.top() + 6.5), 24.0, 2.0, color);
            u.text(button.center().x, button.top() + 33.75, 13.75, preset["name"].as_str().unwrap_or_default(), sans(11.0, 400.0), color, Align2::CENTER_TOP, Some(w - 6.5));
            if response.clicked() {
                d.preset = index;
                d.draft.name = preset["name"].as_str().unwrap_or_default().to_owned();
                d.draft.command = preset["command"].as_str().unwrap_or_default().to_owned();
                // Own (BUGS #365): each agent starts in its colour (the preset's own, else the agent's).
                if let Some(color) = preset["color"].as_str().or_else(|| super::agent_color(preset)) {
                    d.draft.color = color.to_owned();
                }
            }
        }
        y += (d.presets.len().div_ceil(5)) as f32 * 57.25 - 3.25;
    }
    // The three tabs.
    if let Some(tab) = tabs(u, Pos2::new(rect.left() + 13.0, y + 9.75), &[149.2, 149.2, 149.2], &l.tabs, d.tab as usize, None, "tabs") {
        d.tab = [Tab::Details, Tab::Look, Tab::Agent][tab];
        d.open = None;
        d.scroll = 0.0;
    }
    y += 9.75 + 28.32;
    let panel = Rect::from_min_max(Pos2::new(rect.left(), y), rect.max);
    let clip = u.ui.clip_rect();
    u.ui.set_clip_rect(panel.intersect(clip));
    let top = panel.top() + 16.25 - d.scroll;
    let end = match d.tab {
        Tab::Details => details(app, u, d, panel, top, l, &workspace),
        Tab::Look => look(app, u, d, panel, top, l, &preferences),
        Tab::Agent => agent(app, u, d, panel, top, l, &workspace, &preferences),
    };
    u.ui.set_clip_rect(clip);
    let bottom_pad = if creating { 26.0 } else { 12.5 };
    let content = end + d.scroll - panel.top() + bottom_pad;
    if creating {
        d.height = (y - rect.top()) + content;
    } else if u.ui.rect_contains_pointer(panel) && d.open.is_none() {
        d.scroll = (d.scroll - u.ui.input(|i| i.smooth_scroll_delta.y)).clamp(0.0, (content - panel.height()).max(0.0));
    }
    popovers(app, u, d, l, &preferences);
    if let Some(found) = d.found.take() {
        d.found = discover_window(app, u, found, l, &workspace, &preferences);
    }
    save && do_save(app, d, &workspace)
}

/// Salvar or Criar: the change, or the new card, and then the responsibility. Answers whether the dialog closes.
fn do_save(app: &mut App, d: &mut TerminalDialog, workspace: &Value) -> bool {
    let node_id = d.node_id().unwrap_or_default().to_owned();
    let taken = super::taken_names(workspace, &node_id);
    if d.creating() {
        // The canvas makes the card from these; a responsibility chosen for it is assigned once that card exists.
        let fields = create_fields(&d.draft, &d.presets[d.preset], &taken);
        if let Some(role) = d.draft.assigned_role_id.as_str() {
            app.terminals.pending_role = Some((fields["name"].as_str().unwrap_or_default().to_owned(), role.to_owned()));
        }
        d.made = Some(fields);
        return false;
    }
    let (fields, role) = edit_fields(&d.first, &d.draft, &taken);
    if fields.is_empty() && !role {
        return true;
    }
    d.busy = true;
    let mut generation = workspace["generation"].clone();
    if !fields.is_empty() {
        match app.store.change("node.patch", &d.workspace_id, vec![json!(node_id), json!({ "content": { "kind": "terminal", "patch": fields } })]) {
            Ok(changed) => generation = changed.get("generation").cloned().unwrap_or(generation),
            Err(_) => {
                d.busy = false;
                return false;
            }
        }
    }
    if role {
        let id = d.node.as_ref().map(|n| n["content"]["terminal"]["id"].clone()).unwrap_or_default();
        if super::give_role(app, workspace, id, d.draft.assigned_role_id.clone(), generation).is_err() {
            d.busy = false;
            return false;
        }
    }
    true
}

fn label(u: &Ui, x: f32, y: f32, text: &str) {
    u.text(x, y, 18.5714, text, sans(13.0, 500.0), u.t.fg_muted, Align2::LEFT_TOP, None);
}

fn hint(u: &Ui, x: f32, y: f32, text: &str, width: f32) -> f32 {
    let g = super::wrapped(u.ui, text, sans(11.0, 400.0), u.t.fg_muted, 15.7143, width);
    let h = g.size().y.max(15.7143);
    super::paint_wrapped(u.ui, g, x, y, 15.7143, 11.0, false, u.t.fg_muted);
    h
}

/// A switch row: its name and the line under it at the left, the switch at the right. Answers its height.
fn switch_row(u: &mut Ui, x: f32, y: f32, name: &str, small: Option<&str>, on: &mut bool, id: &str) -> f32 {
    u.text(x, y, 18.5714, name, sans(13.0, 400.0), u.t.fg, Align2::LEFT_TOP, None);
    let mut h = 18.5714;
    if let Some(small) = small {
        let g = super::wrapped(u.ui, small, sans(11.0, 400.0), u.t.fg_muted, 15.125, 454.0 - 13.0 - 38.0);
        h += 1.5 + g.size().y;
        super::paint_wrapped(u.ui, g, x, y + 18.5714 + 1.5, 15.125, 11.0, false, u.t.fg_muted);
    }
    if u.switch(Pos2::new(x + 454.0 - 38.0, y), *on, id) {
        *on = !*on;
    }
    h.max(22.0)
}

fn details(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, panel: Rect, mut y: f32, l: &L, workspace: &Value) -> f32 {
    let t = u.t;
    let x = panel.left() + 13.0;
    let creating = d.creating();
    label(u, x, y, l.name);
    u.input(Rect::from_min_size(Pos2::new(x, y + 23.45), Vec2::new(454.0, 32.5)), "name", &mut d.draft.name, 11.375, false, l.name_hint, 8.125, true);
    y += 56.0 + 16.25;
    label(u, x, y, l.command);
    // Own (owner request 2026-11-24): the commands to pick are offered when creating too (typed ones still work).
    let width = 454.0 - 4.875 - 19.5;
    u.input(Rect::from_min_size(Pos2::new(x, y + 23.45), Vec2::new(width, 32.5)), "command", &mut d.draft.command, 11.375, true, l.command_hint, 8.125, true);
    {
        let button = Rect::from_min_size(Pos2::new(x + 454.0 - 19.5, y + 23.45 + 6.5), Vec2::splat(19.5));
        let response = u.click(button, "presets").on_hover_text(l.presets_hint);
        if response.hovered() || d.open.is_some_and(|(w, _)| w == "presets") {
            draw::fill(u.ui, button, 6.125, t.bg_active);
        }
        super::paint_glyph(&mut app.glyphs, u.ui, "chevrons-up-down", button.center() - Vec2::splat(5.5), 11.0, 2.0, t.fg_muted);
        if response.clicked() {
            d.open = if d.open.is_some_and(|(w, _)| w == "presets") { None } else { Some(("presets", button)) };
        }
    }
    y += 18.5714 + 4.875 + 32.5;
    if needs_no_daemon(&d.draft.command) {
        y += 4.875;
        super::paint_glyph(&mut app.glyphs, u.ui, "triangle-alert", Pos2::new(x, y + 1.0), 9.75, 2.0, Color32::from_rgb(0xff, 0x69, 0x00));
        let g = super::wrapped(u.ui, l.codex_daemon, sans(11.0, 400.0), t.fg_muted, 15.125, 454.0 - 9.75 - 4.875);
        let h = g.size().y;
        super::paint_wrapped(u.ui, g, x + 9.75 + 4.875, y, 15.125, 11.0, false, t.fg_muted);
        y += h;
    }
    y += 16.25;
    // Where the terminal runs. Own (owner request 2026-11-22, BUGS #138): as its workspace (the default), on this
    // computer, or in a WSL distribution; the line under it says where it runs with that choice.
    if let Some(list) = d.listing.as_ref().and_then(|rx| rx.try_recv().ok()) {
        d.distros = list;
        d.listing = None;
    }
    if d.listing.is_some() {
        u.ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    let wsl_on = app.store.state.preferences["wslEnabled"] != false;
    let options = runs_options(l, &d.distros, wsl_on, &d.draft.runs);
    let shown = options.iter().find(|(v, _)| *v == d.draft.runs).map_or(l.runs_in_workspace.to_owned(), |(_, n)| n.clone());
    label(u, x, y + 3.71, l.runs_in);
    let w = draw::width(u.ui, &shown, sans(13.0, 400.0)).max(draw::width(u.ui, l.runs_in_workspace, sans(13.0, 400.0))) + 8.125 + 22.75 + 2.0;
    if let Some(at) = u.select(Rect::from_min_size(Pos2::new(x + 454.0 - w, y), Vec2::new(w, 26.0)), &shown, "runs", true, &mut app.glyphs) {
        d.open = Some(("runs", at));
    }
    y += 26.0 + 16.25 - 8.125;
    let distro = ork_pty::wsl::place(workspace, &json!({ "inheritsWorkspaceEnvironment": d.draft.runs.is_none(), "wslConfig": d.draft.runs.clone().flatten().map(|x| json!({ "distribution": x })) }))
        .filter(|_| wsl_on).map(|(distro, _)| distro);
    let place = distro.as_ref().map_or(l.local.to_owned(), |distro| format!("WSL · {distro}"));
    y += hint(u, x, y, &place, 454.0) + 16.25;
    label(u, x, y, l.folder);
    let browse_w = 2.0 + 8.125 * 2.0 + 11.375 + 4.875 + draw::width(u.ui, l.browse, sans(10.4, 500.0));
    let placeholder = if creating { workspace["workingDirectory"].as_str().filter(|w| !w.is_empty()).unwrap_or(l.folder_hint) } else { l.folder_hint };
    u.input(Rect::from_min_size(Pos2::new(x, y + 18.5714), Vec2::new(454.0 - 6.5 - browse_w, 29.25)), "folder", &mut d.draft.working_directory, 11.375, true, placeholder, 8.125, true);
    let browse = Rect::from_min_size(Pos2::new(x + 454.0 - browse_w, y + 18.5714), Vec2::new(browse_w, 29.25));
    draw::rounded(u.ui, browse, 6.125, t.bg_elevated, Stroke::new(1.0, t.border));
    super::paint_glyph(&mut app.glyphs, u.ui, "folder-open", Pos2::new(browse.left() + 9.125, browse.center().y - 5.6875), 11.375, 2.0, t.fg);
    u.text(browse.left() + 9.125 + 11.375 + 4.875, browse.center().y - 7.43, 14.8571, l.browse, sans(10.4, 500.0), t.fg, Align2::LEFT_TOP, None);
    // The folder is chosen in the system's own dialog; leaving it without a choice changes nothing.
    if u.click(browse, "browse").clicked() {
        app.store.post("dialog.pickFolder", vec![browse_start(&d.draft.working_directory, distro.as_deref())]);
    }
    if let Some(Ok(Value::String(folder))) = app.store.answer("dialog.pickFolder") && !folder.is_empty() {
        d.draft.working_directory = browse_picked(&folder, distro.as_deref());
    }
    y += 18.5714 + 29.25 + 16.25;
    // Own (a friend's report 2026-11-29): a terminal in WSL is `wsl.exe` with the distro's own shell; the Windows
    // shells were offered there and did nothing.
    if !creating && distro.is_some() {
        label(u, x, y, l.shell);
        y += 18.5714;
        y += hint(u, x, y, l.shell_wsl, 454.0) + 16.25;
    } else if !creating {
        label(u, x, y + 3.71, l.shell);
        let shell = d.draft.shell_path.clone();
        let mut options: Vec<(String, String)> = vec![(String::new(), l.shell_workspace.to_owned())];
        options.extend(SHELLS.iter().map(|(p, n)| (p.to_string(), n.to_string())));
        if !shell.is_empty() && !SHELLS.iter().any(|(p, _)| p.eq_ignore_ascii_case(&shell)) {
            options.push((shell.clone(), shell.clone()));
        }
        let shown = options.iter().find(|(p, _)| p.eq_ignore_ascii_case(&shell)).map_or(l.shell_workspace.to_owned(), |(_, n)| n.clone());
        let w = draw::width(u.ui, &shown, sans(13.0, 400.0)).max(options.iter().map(|(_, n)| draw::width(u.ui, n, sans(13.0, 400.0))).fold(0.0, f32::max)) + 8.125 + 22.75 + 2.0;
        if let Some(at) = u.select(Rect::from_min_size(Pos2::new(x + 454.0 - w, y), Vec2::new(w, 26.0)), &shown, "shell", true, &mut app.glyphs) {
            d.open = Some(("shell", at));
        }
        y += 26.0 + 16.25 - 11.375;
        y += hint(u, x, y, l.shell_next, 454.0) + 16.25;
    }
    y += 4.875;
    y += switch_row(u, x, y, l.monitor, Some(l.monitor_hint), &mut d.draft.monitor_with_ombro, "monitor") + 16.25 + 4.875;
    // Maestro: its name, the accent wand and the button that tells about it.
    let name_w = draw::width(u.ui, l.maestro, sans(13.0, 400.0));
    super::paint_glyph(&mut app.glyphs, u.ui, "wand-sparkles", Pos2::new(x + name_w + 4.875, y + 3.6), 11.375, 2.0, t.accent);
    let info = Rect::from_min_size(Pos2::new(x + name_w + 4.875 + 11.375 + 4.875, y + 1.16), Vec2::splat(16.25));
    let response = u.click(info, "maestro-info").on_hover_text(l.maestro_about);
    if response.hovered() || d.open.is_some_and(|(w, _)| w == "maestro") {
        draw::fill(u.ui, info, 8.125, t.bg_active);
    }
    super::paint_glyph(&mut app.glyphs, u.ui, "info", info.center() - Vec2::splat(5.6875), 11.375, 2.0, t.fg_muted);
    if response.clicked() {
        d.open = if d.open.is_some_and(|(w, _)| w == "maestro") { None } else { Some(("maestro", info)) };
    }
    // Own (owner request 2026-12-29, BUGS #669): the mode is a pill that names both, not a switch.
    u.text(x, y, 18.5714, l.maestro, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
    let wide = l.maestro_modes.map(|name| draw::width(u.ui, name, sans(12.0, 500.0)) + 22.0);
    let pill = Rect::from_min_size(Pos2::new(x + 454.0 - wide[0] - wide[1] - 4.0, y), Vec2::new(wide[0] + wide[1] + 4.0, 26.0));
    draw::fill(u.ui, pill, 13.0, t.fg.gamma_multiply(0.1));
    for (auto, name) in [false, true].into_iter().zip(l.maestro_modes) {
        let left = pill.left() + 2.0 + if auto { wide[0] } else { 0.0 };
        let half = Rect::from_min_size(Pos2::new(left, pill.top() + 2.0), Vec2::new(wide[usize::from(auto)], 22.0));
        let chosen = d.draft.is_manager == auto;
        if chosen {
            draw::fill(u.ui, half, 11.0, t.accent);
        }
        u.text(half.center().x, half.top() + 2.0, 18.0, name, sans(12.0, 500.0), if chosen { crate::cards::lists::ink_on(t.accent) } else { t.fg_muted }, Align2::CENTER_TOP, None);
        if u.click(half, ("mode", auto)).clicked() {
            d.draft.is_manager = auto;
        }
    }
    y += 26.0 + 1.5;
    y += hint(u, x, y, l.maestro_hint, 454.0);
    y
}

fn look(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, panel: Rect, mut y: f32, l: &L, preferences: &Value) -> f32 {
    let t = u.t;
    let x = panel.left() + 13.0;
    label(u, x, y, l.icon);
    let chosen = d.draft.icon.as_str().map(str::to_owned).unwrap_or_else(|| {
        if d.creating() { if d.presets[d.preset]["icon"] == "brain" { "brain".into() } else { "terminal".into() } } else { d.shown_icon.into() }
    });
    let list: Vec<(&str, &str)> = icons().copied().collect();
    if let Some(icon) = icon_grid(u, &mut app.glyphs, Pos2::new(x, y + 18.5714), &list, &chosen, &mut d.icons_scroll, "icons", l.unavailable, l.emoji) {
        d.draft.icon = json!(icon);
    }
    y += 18.5714 + 120.0 + 16.25;
    label(u, x, y, l.color);
    if let Some(color) = swatches(u, Pos2::new(x, y + 18.5714), &d.draft.color.clone(), "colors", l) {
        d.draft.color = color;
    }
    y += 18.5714 + 19.5 + 16.25;
    // The look of each of the two views of a terminal; the chat part cannot be opened in the box that creates one.
    let widths = [draw::width(u.ui, l.views[0], sans(13.0, 500.0)) + 22.75, draw::width(u.ui, l.views[1], sans(13.0, 500.0)) + 22.75];
    if let Some(view) = tabs(u, Pos2::new(x, y), &widths, &l.views, d.chat_view as usize, d.creating().then_some(1), "views") {
        d.chat_view = view == 1;
    }
    y += 28.32 + 16.25;
    if d.chat_view {
        y += 4.875;
        y += switch_row(u, x, y, l.chat_start, None, &mut d.draft.start_in_chat_mode, "chat-start") + 4.875 + 16.25;
        // The font of the chat view is shown and cannot be changed here (its stored names were not observed); its size is
        // the terminal's own (BUGS #555), the settings' until changed (BUGS #529).
        label(u, x, y, l.font);
        let family = Rect::from_min_size(Pos2::new(x, y + 18.5714), Vec2::new(454.0 - 6.5 - 52.0 - 6.5 - 12.5 + 3.25, 26.0));
        draw::rounded(u.ui, family, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, u.field_border()));
        u.text(family.left() + 7.5, family.top() + 3.7 - 0.95, 18.5714, l.chat_font, sans(13.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        super::paint_glyph(&mut app.glyphs, u.ui, "chevron-down", Pos2::new(family.right() - 6.5 - 11.375, family.center().y - 5.6875), 11.375, 2.0, t.fg_muted);
        let size = Rect::from_min_size(Pos2::new(family.right() + 6.5, family.top()), Vec2::new(52.0, 26.0));
        let mut text = d.draft.chat_font_size.to_string();
        u.input(size, "chat-size", &mut text, 13.0, false, "", 8.125, true);
        if let Ok(value) = text.trim().parse::<f64>() {
            let value = value.round() as i64;
            if value >= 1 {
                d.draft.chat_font_size = value;
            }
        }
        let drag = u.ui.interact(size, Id::NULL.with("chat-size-drag"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if drag.drag_started() {
            d.size_drag = Some((d.draft.chat_font_size, drag.interact_pointer_pos().map_or(0.0, |p| p.x)));
        }
        if let (Some((start, from)), Some(p)) = (d.size_drag, drag.interact_pointer_pos())
            && drag.dragged() {
                d.draft.chat_font_size = dragged_to(start, p.x - from).clamp(10, 28);
            }
        if drag.drag_stopped() {
            d.size_drag = None;
        }
        u.text(size.right() + 3.25, size.top() + 3.7, 18.5714, "pt", sans(13.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 18.5714 + 26.0 + 5.4;
        let px = d.draft.chat_font_size.clamp(10, 28) as f32;
        let sample = Rect::from_min_size(Pos2::new(x, y), Vec2::new(454.0, 15.0 + 18.5714f32.max(px * 1.4)));
        draw::rounded(u.ui, sample, 8.125, t.background.blend(t.fg.gamma_multiply(0.04)), Stroke::new(1.0, t.border));
        u.text(x + 10.75, y + 7.5, sample.height() - 15.0, "abc 012 →│←", sans(px, 400.0), t.fg, Align2::LEFT_TOP, None);
        y += sample.height() + 16.25;
        // Own (owner request 2026-12-16, BUGS #563): the chat's look, a button each.
        label(u, x, y, if app.texts.english { "Look" } else { "Visual" });
        // BUGS #604: five, each its picture.
        let names = if app.texts.english { ["Bubbles", "Messages", "Focus", "Minimal", "Terminal"] } else { ["Bolhas", "Mensagens", "Foco", "Minimal", "Terminal"] };
        let w = (454.0 - 4.0 * 6.5) / 5.0;
        for (index, (_, stored)) in super::Style::ALL.iter().enumerate() {
            let button = Rect::from_min_size(Pos2::new(x + index as f32 * (w + 6.5), y + 18.5714), Vec2::new(w, 30.0));
            let chosen = d.draft.chat_style == *stored;
            let hit = u.click(button, ["chat-look-0", "chat-look-1", "chat-look-2", "chat-look-3", "chat-look-4"][index]);
            draw::rounded(u.ui, button, 6.125, if chosen { t.accent.gamma_multiply(0.15) } else if hit.hovered() { t.bg_hover } else { Color32::TRANSPARENT },
                Stroke::new(if chosen { 1.5 } else { 1.0 }, if chosen { t.accent } else { u.field_border() }));
            let font = if *stored == "terminal" { mono(12.0) } else { sans(12.5, 500.0) };
            u.text(button.center().x, button.center().y - 8.0, 16.0, names[index], font, t.fg, Align2::CENTER_TOP, None);
            if hit.clicked() {
                d.draft.chat_style = stored.to_string();
            }
        }
        return y + 18.5714 + 30.0;
    }
    label(u, x, y, l.theme);
    let w = (454.0 - 3.0 * 6.5) / 4.0;
    for (index, name) in ["system", "dark", "light", "custom"].iter().enumerate() {
        let button = Rect::from_min_size(Pos2::new(x + index as f32 * (w + 6.5), y + 18.5714), Vec2::new(w, 74.0));
        let chosen = d.draft.theme == *name || index == 3 && d.draft.theme.starts_with("custom:");
        if chosen {
            draw::fill(u.ui, button, 6.125, t.accent.gamma_multiply(0.15));
            u.ui.painter().rect_stroke(button, 6.125, Stroke::new(1.5, t.accent), StrokeKind::Outside);
        }
        let sample = Rect::from_min_size(button.min + Vec2::splat(3.25), Vec2::new(w - 6.5, 50.0));
        let text = if index < 3 { l.themes[index] } else { l.theme_custom };
        if index == 3 {
            // Own (owner request 2026-12-09, BUGS #536): its own theme, a colour of the person's (and a picture, below).
            match d.draft.theme.strip_prefix("custom:").and_then(draw::css_color) {
                Some(paper) => {
                    draw::fill(u.ui, sample, 4.125, paper);
                    let ink = super::ink_on(paper);
                    u.text(sample.left() + 8.125, sample.top() + 15.4, 8.0, "~/dev", mono(8.0), ink, Align2::LEFT_TOP, None);
                    u.text(sample.left() + 8.125, sample.top() + 26.6, 8.0, "$", mono(8.0), ink, Align2::LEFT_TOP, None);
                }
                None => {
                    u.ui.painter().add(egui::Shape::dashed_line(&draw::rounded_path(sample.shrink(0.5), 4.125), Stroke::new(1.0, t.border), 3.0, 3.0));
                    super::paint_glyph(&mut app.glyphs, u.ui, "plus", sample.center() - Vec2::splat(6.5), 13.0, 2.0, t.fg_muted);
                }
            }
            if u.click(button, ("theme", index)).clicked() && !d.draft.theme.starts_with("custom:") {
                d.draft.theme = "custom:#1E1E2E".into();
            }
        } else {
            let (paper, ink, prompt) = match *name {
                "dark" => (Color32::from_rgb(0x1a, 0x1a, 0x1e), Color32::from_rgb(0xe5, 0xe5, 0xeb), Color32::from_rgb(0x32, 0xd7, 0x4b)),
                "light" => (Color32::WHITE, Color32::from_rgb(0x1d, 0x1d, 0x1f), Color32::from_rgb(0, 0x74, 0)),
                _ => (t.terminal_paper, t.fg, t.success),
            };
            draw::fill(u.ui, sample, 4.125, paper);
            u.text(sample.left() + 8.125, sample.top() + 15.4, 8.0, "~/dev", mono(8.0), ink, Align2::LEFT_TOP, None);
            u.text(sample.left() + 8.125, sample.top() + 26.6, 8.0, "$", mono(8.0), prompt, Align2::LEFT_TOP, None);
            if u.click(button, ("theme", index)).clicked() {
                d.draft.theme = (*name).into();
            }
        }
        u.text(button.center().x, sample.bottom() + 3.25, 14.2857, text, sans(10.0, 400.0), t.fg, Align2::CENTER_TOP, None);
    }
    y += 18.5714 + 74.0 + 16.25;
    // BUGS #536: its own theme's colour, and a picture behind its text (the card's backdrop, chosen at once in the
    // system's box; only a card that exists has one).
    if let Some(paper) = d.draft.theme.strip_prefix("custom:").map(str::to_owned) {
        label(u, x, y, l.paper);
        if let Some(color) = swatches(u, Pos2::new(x, y + 18.5714), &paper, "paper", l) {
            d.draft.theme = format!("custom:{color}");
        }
        if let Some(node) = d.node.as_ref().and_then(|n| n["id"].as_str()).map(str::to_owned) {
            let w = draw::width(u.ui, l.photo, sans(11.375, 500.0)) + 2.0 * 8.125;
            let photo = Rect::from_min_size(Pos2::new(x + 9.0 * 26.0 + 13.0, y + 18.5714 - 3.25), Vec2::new(w, 26.0));
            draw::rounded(u.ui, photo, 6.125, t.bg_elevated, Stroke::new(1.0, t.border));
            u.text(photo.center().x, photo.top() + 4.0, 18.0, l.photo, sans(11.375, 500.0), t.fg, Align2::CENTER_TOP, None);
            if u.click(photo, "photo").on_hover_text(l.photo_hint).clicked() {
                crate::backdrop::picker::choose_file(app, crate::backdrop::Target::Terminal(d.workspace_id.clone(), node));
            }
        }
        y += 18.5714 + 19.5 + 16.25;
    }
    label(u, x, y, l.font);
    let family = Rect::from_min_size(Pos2::new(x, y + 18.5714), Vec2::new(454.0 - 6.5 - 52.0 - 6.5 - 12.5 + 3.25, 26.0));
    let response = u.input(family, "family", &mut d.draft.font_family, 13.0, false, l.font_default, 8.125, true);
    super::paint_glyph(&mut app.glyphs, u.ui, "chevron-down", Pos2::new(family.right() - 6.5 - 11.375, family.center().y - 5.6875), 11.375, 2.0, t.fg_muted);
    if response.clicked() || response.gained_focus() {
        d.open = Some(("fonts", family));
    }
    let size = Rect::from_min_size(Pos2::new(family.right() + 6.5, family.top()), Vec2::new(52.0, 26.0));
    let mut text = d.draft.font_size.to_string();
    u.input(size, "size", &mut text, 13.0, false, "", 8.125, true);
    if let Ok(value) = text.trim().parse::<f64>() {
        let value = value.round() as i64;
        if value >= 1 {
            d.draft.font_size = value;
        }
    }
    // The number is dragged to the side: one step for every 4 px from where it was pressed.
    let drag = u.ui.interact(size, Id::NULL.with("size-drag"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if drag.drag_started() {
        d.size_drag = Some((d.draft.font_size, drag.interact_pointer_pos().map_or(0.0, |p| p.x)));
    }
    if let (Some((start, from)), Some(p)) = (d.size_drag, drag.interact_pointer_pos())
        && drag.dragged() {
            d.draft.font_size = dragged_to(start, p.x - from);
        }
    if drag.drag_stopped() {
        d.size_drag = None;
    }
    u.text(size.right() + 3.25, size.top() + 3.7, 18.5714, "pt", sans(13.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    y += 18.5714 + 26.0;
    let inherited = preferences["defaultTerminalFontFamily"].as_str().filter(|f| !f.is_empty()).unwrap_or("Cascadia Mono").to_owned();
    if d.draft.font_family.trim().is_empty() {
        y += 5.4;
        u.text(x, y, 15.125, &l.inherits.replace("{}", &inherited), sans(11.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
        y += 15.125;
    }
    y += 5.4;
    let size = d.draft.font_size as f32;
    let height = 13.0 + 2.0 + 18.5714f32.max(size * 1.2);
    let sample = Rect::from_min_size(Pos2::new(x, y), Vec2::new(454.0, height));
    draw::rounded(u.ui, sample, 8.125, t.background.blend(t.fg.gamma_multiply(0.04)), Stroke::new(1.0, t.border));
    // ponytail: the sample is drawn in the app's monospace font whatever family is named.
    u.text(x + 10.75, y + 7.5, height - 15.0, "abc 012 →│←", mono(size), t.fg, Align2::LEFT_TOP, None);
    y + height
}

#[allow(clippy::too_many_arguments)]
fn agent(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, panel: Rect, mut y: f32, l: &L, workspace: &Value, preferences: &Value) -> f32 {
    let t = u.t;
    let x = panel.left() + 13.0;
    u.text(x, y, 17.1429, l.agent_about, sans(12.0, 400.0), t.fg_muted, Align2::LEFT_TOP, Some(454.0));
    y += 17.1429 + 9.75;
    let ws_id = workspace["id"].as_str().unwrap_or_default();
    let ws_name = workspace["name"].as_str().unwrap_or_default();
    // Own (BUGS #673): in a workspace of another computer, that one's responsibilities and then those only this one has.
    let host = crate::coop::remote(workspace);
    let roles = crate::coop::roles::offered(workspace, &preferences["rolePresets"]);
    let only_here = if app.texts.english { "Only on this computer (it goes there)" } else { "Só neste computador (vai para lá)" };
    let query = d.role_query.trim().to_lowercase();
    let shown: Vec<&Value> = roles.iter().filter(|r| (d.role_scope == "all" || (d.role_scope == "global") == r["workspaceId"].is_null())
        && r["name"].as_str().unwrap_or_default().to_lowercase().contains(&query)).collect();
    let groups: Vec<(Option<&str>, Vec<&Value>)> = if let Some(host) = host {
        [(Some(host), shown.iter().filter(|r| r["at"].is_string()).copied().collect::<Vec<_>>()), (Some(only_here), shown.iter().filter(|r| r["at"].is_null()).copied().collect())]
            .into_iter().filter(|(_, list)| !list.is_empty()).collect()
    } else if d.role_scope == "all" {
        [(Some(l.global), shown.iter().filter(|r| r["workspaceId"].is_null()).copied().collect::<Vec<_>>()), (Some(ws_name), shown.iter().filter(|r| !r["workspaceId"].is_null()).copied().collect())]
            .into_iter().filter(|(_, list)| !list.is_empty()).collect()
    } else {
        vec![(None, shown.clone())]
    };
    let holders: Vec<Value> = super::nodes(workspace).filter(|n| n["content"]["kind"] == "terminal").map(|n| n["content"]["terminal"]["assignedRoleId"].clone()).collect();
    // The box of the roles: the search, the scopes, "Nova Responsabilidade" and the list, 195 at most, scrolling.
    let mut inner_h = 26.0 + 6.5 + 23.8 + 6.5 + 30.0;
    if !shown.is_empty() {
        inner_h += 6.5 - 4.875;
        for (title, list) in &groups {
            if title.is_some() { inner_h += 25.5 + 1.625 }
            inner_h += list.len() as f32 * (30.0 + 1.625);
        }
        inner_h -= 1.625;
    }
    let box_h = (inner_h + 19.5 + 2.0).min(195.0);
    let roles_box = Rect::from_min_size(Pos2::new(x, y), Vec2::new(454.0, box_h));
    draw::rounded(u.ui, roles_box, 8.125, t.bg.gamma_multiply(0.5), Stroke::new(1.0, t.fg.gamma_multiply(0.06)));
    let clip = u.ui.clip_rect();
    if u.ui.rect_contains_pointer(roles_box) {
        d.roles_scroll = (d.roles_scroll - u.ui.input(|i| i.smooth_scroll_delta.y)).clamp(0.0, (inner_h + 19.5 + 2.0 - box_h).max(0.0));
    }
    u.ui.set_clip_rect(roles_box.shrink(1.0).intersect(clip));
    let ix = x + 1.0 + 9.75;
    let iw = 454.0 - 2.0 - 19.5 - if inner_h + 21.5 > box_h { 8.0 } else { 0.0 };
    let mut iy = y + 1.0 + 9.75 - d.roles_scroll;
    let mut query_text = d.role_query.clone();
    u.input(Rect::from_min_size(Pos2::new(ix, iy), Vec2::new(iw, 26.0)), "roles", &mut query_text, 11.375, false, l.search_roles, 8.125, true);
    d.role_query = query_text;
    iy += 26.0 + 6.5;
    let mut sx = ix;
    for (id, text) in [("all", l.all), ("global", l.global), ("workspace", ws_name)] {
        let w = draw::width(u.ui, text, sans(11.0, 500.0)) + 16.25;
        let button = Rect::from_min_size(Pos2::new(sx, iy), Vec2::new(w, 22.2));
        let chosen = d.role_scope == id;
        if chosen {
            draw::fill(u.ui, button, 6.125, t.bg.blend(t.fg.gamma_multiply(0.08)));
        }
        u.text(button.left() + 8.125, button.top() + 3.25, 15.7143, text, sans(11.0, 500.0), if chosen { t.fg } else { t.fg_muted }, Align2::LEFT_TOP, None);
        if u.click(button, ("scope", id)).clicked() {
            d.role_scope = id;
        }
        sx += w + 3.25;
    }
    iy += 23.8 + 6.5;
    let new = Rect::from_min_size(Pos2::new(ix, iy), Vec2::new(iw, 30.0));
    u.ui.painter().add(egui::Shape::dashed_line(&draw::rounded_path(new.shrink(0.5), 7.0), Stroke::new(1.0, t.border), 3.0, 3.0));
    super::paint_glyph(&mut app.glyphs, u.ui, "plus", Pos2::new(new.left() + 13.5, new.center().y - 4.875), 9.75, 2.0, t.fg_muted);
    u.text(new.left() + 13.5 + 9.75 + 6.5 + 8.125, new.center().y - 8.57, 17.1429, l.new_role, sans(12.0, 400.0), t.fg_muted, Align2::LEFT_TOP, None);
    if u.click(new, "new-role").clicked() {
        d.open = None;
        d.role_form = Some(RoleForm { name: String::new(), prompt: String::new(), workspace_id: ws_id.to_owned(), color: COLORS[0].into(), icon: "person.text.rectangle".into() });
    }
    iy += 30.0;
    if !shown.is_empty() {
        iy += 6.5 - 4.875;
        for (title, list) in &groups {
            if let Some(title) = title {
                u.text(ix + 6.5, iy + 8.125, 15.7143, &title.to_uppercase(), sans(11.0, 500.0), t.fg_muted, Align2::LEFT_TOP, None);
                iy += 25.5 + 1.625;
            }
            for role in list {
                let role_id = role["id"].as_str().unwrap_or_default().to_owned();
                let chosen = !d.draft.assigned_role_id.is_null() && same_id(&d.draft.assigned_role_id, &role["id"]);
                let used = holders.iter().filter(|h| h.is_string() && same_id(h, &role["id"])).count();
                let open = d.shown_role.as_deref() == Some(role_id.as_str());
                let more = Rect::from_min_size(Pos2::new(ix + 4.875, iy), Vec2::new(13.0, 30.0));
                let chevron = Pos2::new(more.center().x - 4.0625, more.center().y - 4.0625);
                super::paint_glyph(&mut app.glyphs, u.ui, if open { "chevron-down" } else { "chevron-right" }, chevron, 8.125, 2.0, t.fg_muted);
                if u.click(more, ("role-more", &role_id)).on_hover_text(if open { l.hide_prompt } else { l.show_prompt }).clicked() {
                    d.shown_role = if open { None } else { Some(role_id.clone()) };
                }
                let radio = Rect::from_min_max(Pos2::new(more.right() + 3.25, iy), Pos2::new(ix + iw - 4.875, iy + 30.0));
                let response = u.click(radio, ("role", &role_id));
                if chosen {
                    draw::fill(u.ui, radio, 5.0, t.accent_soft);
                } else if response.hovered() {
                    draw::fill(u.ui, radio, 5.0, t.bg_hover);
                }
                let color = super::tint(role).unwrap_or(t.accent);
                super::paint_glyph(&mut app.glyphs, u.ui, symbol_glyph(&role["icon"]).unwrap_or("contact"), Pos2::new(radio.left() + 3.5 + 1.75, radio.center().y - 7.5), 15.0, 2.0, color);
                let mut right = radio.right() - 6.5;
                if chosen {
                    super::paint_glyph(&mut app.glyphs, u.ui, "check", Pos2::new(right - 9.75, radio.center().y - 4.875), 9.75, 2.0, t.accent);
                    right -= 9.75 + 8.125;
                }
                if used > 0 {
                    let w = u.text(right, radio.center().y - 7.14, 14.2857, &l.in_use.replace("{}", &used.to_string()), sans(10.0, 400.0), t.fg_muted, Align2::RIGHT_TOP, None);
                    right -= w + 8.125;
                }
                let name_x = radio.left() + 3.5 + 18.5 + 8.125;
                u.text(name_x, radio.center().y - 8.57, 17.1429, role["name"].as_str().unwrap_or_default(), sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, Some(right - name_x));
                if response.clicked() {
                    d.draft.assigned_role_id = role["id"].clone();
                }
                iy += 30.0;
                if open {
                    // The description of a responsibility is its instructions; changing them is Settings > Agentes' work.
                    let g = super::wrapped(u.ui, role["prompt"].as_str().unwrap_or_default(), sans(11.0, 400.0), t.fg_muted, 15.125, iw - 35.75 - 3.25 - 22.0 - 6.5 - 16.25);
                    let h = g.size().y.max(26.0);
                    super::paint_wrapped(u.ui, g, radio.left() + 35.75, iy, 15.125, 11.0, false, t.fg_muted);
                    let edit = Rect::from_min_size(Pos2::new(radio.right() - 3.25 - 22.0, iy + 4.0), Vec2::splat(22.0));
                    super::paint_glyph(&mut app.glyphs, u.ui, "square-pen", edit.center() - Vec2::splat(4.875), 9.75, 2.0, t.fg_muted.gamma_multiply(0.5));
                    iy += h + 6.5;
                }
                iy += 1.625;
            }
        }
    }
    u.ui.set_clip_rect(clip);
    let content = inner_h + 19.5 + 2.0;
    if content > box_h {
        // The scroll bar of the box: a thumb of 4 in a track of 8 (::-webkit-scrollbar, 2 px transparent border).
        let bar = Rect::from_min_max(Pos2::new(roles_box.right() - 1.0 - 8.0, roles_box.top() + 1.0), Pos2::new(roles_box.right() - 1.0, roles_box.bottom() - 1.0));
        let h = bar.height() * box_h / content;
        let top = bar.top() + (bar.height() - h) * d.roles_scroll / (content - box_h);
        draw::fill(u.ui, Rect::from_min_size(Pos2::new(bar.left() + 2.0, top + 2.0), Vec2::new(4.0, h - 4.0)), 2.0, t.fg.gamma_multiply(0.25));
    }
    y += box_h + 9.75;
    // Descobrir and Remover, and the note.
    let discover_w = 2.0 + 16.25 + 11.375 + 4.875 + draw::width(u.ui, l.discover, sans(10.4, 500.0));
    let discover = Rect::from_min_size(Pos2::new(x, y), Vec2::new(discover_w, 22.75));
    let response = u.click(discover, "discover").on_hover_text(l.discover_hint);
    if response.hovered() {
        draw::fill(u.ui, discover, 6.125, t.bg_hover);
    }
    super::paint_glyph(&mut app.glyphs, u.ui, "search", Pos2::new(discover.left() + 9.125, discover.center().y - 5.6875), 11.375, 2.0, t.fg);
    u.text(discover.left() + 9.125 + 11.375 + 4.875, discover.center().y - 7.43, 14.8571, l.discover, sans(10.4, 500.0), t.fg, Align2::LEFT_TOP, None);
    if response.clicked() {
        let list = app.store.call("roles.discover", vec![json!(ws_id)]).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let picked = list.iter().filter_map(|r| r["id"].as_str().map(str::to_owned)).collect();
        d.found = Some((list, picked));
    }
    let remove_w = 2.0 + 16.25 + draw::width(u.ui, l.remove_role, sans(10.4, 500.0));
    let remove = Rect::from_min_size(Pos2::new(x + 454.0 - remove_w, y), Vec2::new(remove_w, 22.75));
    let enabled = !d.draft.assigned_role_id.is_null();
    let response = u.click(remove, "remove-role");
    if response.hovered() && enabled {
        draw::fill(u.ui, remove, 6.125, t.bg_hover);
    }
    u.text(remove.left() + 9.125, remove.center().y - 7.43, 14.8571, l.remove_role, sans(10.4, 500.0), if enabled { t.fg } else { t.fg.gamma_multiply(0.45) }, Align2::LEFT_TOP, None);
    if response.clicked() && enabled {
        d.draft.assigned_role_id = Value::Null;
    }
    y += 22.75 + 9.75;
    let g = super::wrapped(u.ui, l.roles_note, sans(10.0, 400.0), t.fg_muted, 13.75, 454.0);
    let h = g.size().y;
    super::paint_wrapped(u.ui, g, x, y, 13.75, 10.0, false, t.fg_muted);
    y + h
}

/// "Nova Responsabilidade": in the place of the dialog; Cancelar and Salvar both come back to the tab Agente.
fn role_form(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, rect: Rect, l: &L, workspace: &Value, preferences: &Value) -> bool {
    let t = u.t;
    let form = d.role_form.as_mut().unwrap();
    let ready = !form.name.trim().is_empty() && !d.busy;
    let (cancel, save) = head(u, rect, l.new_role, l.cancel, l.save, ready);
    let x = rect.left() + 13.0;
    let mut y = rect.top() + 44.0 + 16.25;
    label(u, x, y, l.role_name);
    u.input(Rect::from_min_size(Pos2::new(x, y + 23.45), Vec2::new(454.0, 29.25)), "role-name", &mut form.name, 11.375, false, l.role_name_hint, 8.125, true);
    y += 18.5714 + 4.875 + 29.25 + 13.0;
    label(u, x, y, l.role_prompt);
    let area = Rect::from_min_size(Pos2::new(x, y + 23.45), Vec2::new(454.0, 78.0));
    draw::rounded(u.ui, area, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, u.field_border()));
    let edit = egui::TextEdit::multiline(&mut form.prompt).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).char_limit(100000)
        .font(egui::FontId::proportional(11.375)).text_color(t.fg).desired_width(area.width() - 18.25);
    // Own (owner report 2026-12-04, BUGS #503): long instructions spilled over the fields below; the box scrolls.
    crate::dialog::text_area(u.ui, area.shrink2(Vec2::new(9.125, 4.25)), Id::NULL.with("role-prompt"), edit);
    y += 18.5714 + 4.875 + 78.0 + 13.0;
    label(u, x, y, l.role_scope);
    let ws_id = workspace["id"].as_str().unwrap_or_default().to_owned();
    let scope_text = if form.workspace_id.is_empty() { l.role_global.to_owned() } else { workspace["name"].as_str().unwrap_or_default().to_owned() };
    let select = Rect::from_min_size(Pos2::new(x, y + 23.45), Vec2::new(454.0, 29.25));
    draw::rounded(u.ui, select, 8.125, Color32::TRANSPARENT, Stroke::new(1.0, u.field_border()));
    u.text(select.left() + 9.125, select.center().y - 9.0, 18.0, &scope_text, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
    if u.click(select, "role-scope").clicked() {
        form.workspace_id = if form.workspace_id.is_empty() { ws_id.clone() } else { String::new() };
    }
    y += 18.5714 + 4.875 + 29.25 + 13.0;
    label(u, x, y, l.icon);
    let list: Vec<(&str, &str)> = symbols().copied().collect();
    let chosen = form.icon.clone();
    if let Some(icon) = icon_grid(u, &mut app.glyphs, Pos2::new(x, y + 23.45), &list, &chosen, &mut d.icons_scroll, "role-icons", l.unavailable, l.emoji) {
        d.role_form.as_mut().unwrap().icon = icon;
    }
    y += 18.5714 + 4.875 + 120.0 + 13.0;
    label(u, x, y, l.color);
    let color = d.role_form.as_ref().unwrap().color.clone();
    if let Some(color) = swatches(u, Pos2::new(x, y + 23.45), &color, "role-colors", l) {
        d.role_form.as_mut().unwrap().color = color;
    }
    if cancel {
        d.role_form = None;
        return false;
    }
    if save {
        // A new responsibility is one more of the preference `rolePresets`; it is not assigned by being created.
        let form = d.role_form.as_ref().unwrap();
        let id = ork_core::random_uuid().to_uppercase();
        let mut made = json!({ "id": id, "name": form.name.trim(), "prompt": form.prompt, "color": form.color, "icon": form.icon });
        if !form.workspace_id.is_empty() {
            made["workspaceId"] = json!(form.workspace_id);
        }
        let mut all = preferences["rolePresets"].as_array().cloned().unwrap_or_default();
        all.push(made);
        d.busy = true;
        if app.store.set_preferences(json!({ "rolePresets": all })).is_ok() {
            d.role_form = None;
        }
        d.busy = false;
    }
    false
}



/// What opens over the dialog: the preset commands, the shells, the fonts and the note about the Maestro mode.
fn popovers(app: &mut App, u: &mut Ui, d: &mut TerminalDialog, l: &L, preferences: &Value) {
    let Some((what, anchor)) = d.open else { return };
    let t = u.t;
    let ctx = u.ui.ctx().clone();
    let mut close = false;
    egui::Area::new(Id::NULL.with(("terminal-dialog-popover", what))).order(Order::Tooltip).fixed_pos(Pos2::ZERO).show(&ctx, |ui| {
        let floating = |ui: &egui::Ui, rect: Rect| {
            for (blur, y, spread) in [(6.0, 4.0, -1.0), (4.0, 2.0, -2.0)] {
                crate::cards::tools::shadow(ui.painter(), rect, 6.125, y, blur, spread, Color32::from_black_alpha(0x1a));
            }
            draw::rounded(ui, rect, 6.125, t.bg, Stroke::new(1.0, t.border));
        };
        let rect;
        match what {
            "presets" => {
                // 364 wide under the control, right edges aligned; one row per preset with its command.
                let rows = command_rows(&d.presets, app.texts.english);
                let height: f32 = 2.0 + 6.5 + rows.iter().map(|(_, c)| 13.0 + 17.1429 + if c.is_empty() { 0.0 } else { 1.625 + 17.875 }).sum::<f32>();
                rect = Rect::from_min_size(Pos2::new(anchor.right() - 364.0, anchor.bottom() + 4.0), Vec2::new(364.0, height.min(346.0)));
                floating(ui, rect);
                let mut y = rect.top() + 1.0 + 3.25;
                for (index, (name, command)) in rows.iter().enumerate() {
                    let h = 13.0 + 17.1429 + if command.is_empty() { 0.0 } else { 1.625 + 17.875 };
                    let row = Rect::from_min_size(Pos2::new(rect.left() + 4.25, y), Vec2::new(rect.width() - 8.5, h));
                    let response = ui.interact(row, Id::NULL.with(("preset-row", index)), Sense::click());
                    if response.hovered() {
                        draw::fill(ui, row, 4.125, t.bg_active);
                    }
                    draw::text(ui, row.left() + 8.125, row.top() + 6.5, 17.1429, name, sans(12.0, 500.0), t.fg, Align2::LEFT_TOP, None);
                    if !command.is_empty() {
                        draw::text(ui, row.left() + 8.125, row.top() + 6.5 + 17.1429 + 1.625, 17.875, command, mono(11.0), t.fg_muted, Align2::LEFT_TOP, Some(row.width() - 16.25));
                    }
                    if response.clicked() {
                        d.draft.command = command.clone();
                        close = true;
                    }
                    y += h;
                }
            }
            // Own (BUGS #138): the list of "Executa em", as the shell's.
            "runs" => {
                let options = runs_options(l, &d.distros, preferences["wslEnabled"] != false, &d.draft.runs);
                let widest = options.iter().map(|(_, n)| draw::width(ui, n, sans(13.0, 400.0))).fold(0.0, f32::max) + 13.0 + 10.6;
                // As wide as its longest name, right edge on the control's (a long one grows to the left).
                let width = anchor.width().max(widest);
                rect = Rect::from_min_size(Pos2::new(anchor.right() - width, anchor.bottom() + 4.0), Vec2::new(width, 2.0 + 8.6 + options.len() as f32 * 26.0));
                floating(ui, rect);
                for (index, (value, text)) in options.into_iter().enumerate() {
                    let row = Rect::from_min_size(Pos2::new(rect.left() + 5.3, rect.top() + 5.3 + index as f32 * 26.0), Vec2::new(rect.width() - 10.6, 26.0));
                    let response = ui.interact(row, Id::NULL.with(("option", what, index)), Sense::click());
                    if response.hovered() || d.draft.runs == value {
                        draw::fill(ui, row, 4.125, t.bg_active);
                    }
                    draw::text(ui, row.left() + 6.5, row.top() + 6.5, 13.0, &text, sans(13.0, 400.0), t.fg, Align2::LEFT_TOP, None);
                    if response.clicked() {
                        d.draft.runs = value;
                        close = true;
                    }
                }
            }
            "shell" | "fonts" => {
                let options: Vec<(String, String)> = if what == "fonts" {
                    FONTS.iter().map(|f| (f.to_string(), f.to_string())).collect()
                } else {
                    let mut o = vec![(String::new(), l.shell_workspace.to_owned())];
                    o.extend(SHELLS.iter().map(|(p, n)| (p.to_string(), n.to_string())));
                    o
                };
                let width = if what == "fonts" { (anchor.width() * 10.0).round() / 10.0 } else { anchor.width().max(180.0) };
                rect = Rect::from_min_size(Pos2::new(anchor.left(), anchor.bottom() + 4.0), Vec2::new(width, 2.0 + 8.6 + options.len() as f32 * 26.0));
                floating(ui, rect);
                for (index, (value, text)) in options.iter().enumerate() {
                    let row = Rect::from_min_size(Pos2::new(rect.left() + 5.3, rect.top() + 5.3 + index as f32 * 26.0), Vec2::new(rect.width() - 10.6, 26.0));
                    let chosen = if what == "fonts" { d.draft.font_family == *value } else { d.draft.shell_path.eq_ignore_ascii_case(value) };
                    let response = ui.interact(row, Id::NULL.with(("option", what, index)), Sense::click());
                    if response.hovered() || chosen {
                        draw::fill(ui, row, 4.125, t.bg_active);
                    }
                    draw::text(ui, row.left() + 6.5, row.top() + 6.5, 13.0, text, if what == "fonts" { mono(13.0) } else { sans(13.0, 400.0) }, t.fg, Align2::LEFT_TOP, None);
                    if response.clicked() {
                        if what == "fonts" { d.draft.font_family = value.clone() } else { d.draft.shell_path = value.clone() }
                        close = true;
                    }
                }
            }
            _ => {
                // About the two modes: over the control, 260 wide.
                let body = super::wrapped(ui, l.maestro_body, sans(12.0, 400.0), t.fg_muted, 19.5, 260.0 - 2.0 - 22.75);
                let items: Vec<_> = l.maestro_can.iter().map(|(_, text)| super::wrapped(ui, text, sans(11.0, 400.0), t.fg_muted, 17.875, 260.0 - 2.0 - 22.75 - 9.75 - 6.5)).collect();
                let list_h: f32 = items.iter().map(|g| 16.8 + 1.0 + g.size().y).sum::<f32>() + 8.125 * 3.0;
                let height = 2.0 + 22.75 + 18.2 + 9.75 * 2.0 + body.size().y + list_h;
                rect = Rect::from_min_size(Pos2::new(anchor.left(), anchor.top() - 4.0 - height), Vec2::new(260.0, height));
                floating(ui, rect);
                let (x, mut y) = (rect.left() + 1.0 + 11.375, rect.top() + 1.0 + 11.375);
                super::paint_glyph(&mut app.glyphs, ui, "wand-sparkles", Pos2::new(x, y + 3.4), 11.375, 2.0, t.accent);
                draw::text(ui, x + 11.375 + 4.875, y, 18.2, l.maestro_about, sans(13.0, 600.0), t.fg, Align2::LEFT_TOP, None);
                y += 18.2 + 9.75;
                let h = body.size().y;
                super::paint_wrapped(ui, body, x, y, 19.5, 12.0, false, t.fg_muted);
                y += h + 9.75;
                for (index, ((name, _), text)) in l.maestro_can.iter().zip(items).enumerate() {
                    super::paint_glyph(&mut app.glyphs, ui, MAESTRO_GLYPHS[index], Pos2::new(x, y + 1.0), 9.75, 2.0, t.accent);
                    draw::text(ui, x + 9.75 + 6.5, y, 16.8, name, sans(12.0, 500.0), t.fg, Align2::LEFT_TOP, None);
                    let h = text.size().y;
                    super::paint_wrapped(ui, text, x + 9.75 + 6.5, y + 16.8 + 1.0, 17.875, 11.0, false, t.fg_muted);
                    y += 16.8 + 1.0 + h + 8.125;
                }
            }
        }
        // A press anywhere else closes it (the control that opened it toggles it itself).
        if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p) && !anchor.contains(p))) {
            close = true;
        }
    });
    if close {
        d.open = None;
    }
}

/// "Descobrir Responsabilidades": 720 by 520 over the dialog; what is found and ticked becomes a role of this workspace.
fn discover_window(app: &mut App, u: &mut Ui, mut found: (Vec<Value>, HashSet<String>), l: &L, workspace: &Value, preferences: &Value) -> Option<(Vec<Value>, HashSet<String>)> {
    let t = u.t;
    let ctx = u.ui.ctx().clone();
    let screen = ctx.content_rect();
    let mut keep = true;
    egui::Area::new(Id::NULL.with("roles-discover")).order(Order::Tooltip).fixed_pos(screen.min).show(&ctx, |ui| {
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(0x8c));
        crate::shell::window_bar(ui, screen, t.fg); // Own (BUGS #124)
        let rect = Rect::from_center_size(screen.center(), Vec2::new(720.0f32.min(screen.width() - 32.0), 520.0f32.min(screen.height() - 32.0)));
        crate::cards::tools::shadow(ui.painter(), rect, 12.125, 25.0, 50.0, -12.0, Color32::from_black_alpha(0x40));
        draw::fill(ui, rect, 12.125, t.background);
        ui.interact(rect, Id::NULL.with("roles-discover-box"), Sense::click());
        let inner = rect.shrink(19.5);
        draw::text(ui, inner.center().x, inner.top(), 19.5, l.discover, sans(13.0, 500.0), t.fg, Align2::CENTER_TOP, None);
        let actions_top = inner.bottom() - 22.75;
        if found.0.is_empty() {
            let about = super::wrapped(ui, l.discover_about, sans(11.0, 400.0), t.fg_muted, 15.125, 430.0);
            let h = 19.5 + 6.5 + 18.2 + 6.5 + about.size().y;
            let mid = (inner.top() + 19.5 + actions_top) / 2.0;
            let top = mid - h / 2.0;
            super::paint_glyph(&mut app.glyphs, ui, "search", Pos2::new(inner.center().x - 9.75, top), 19.5, 2.0, t.fg_muted);
            draw::text(ui, inner.center().x, top + 26.0, 18.2, l.discover_none, sans(13.0, 500.0), t.fg, Align2::CENTER_TOP, None);
            let w = about.size().x;
            super::paint_wrapped(ui, about, inner.center().x - w / 2.0, top + 50.7, 15.125, 11.0, false, t.fg_muted);
        } else {
            let mut y = inner.top() + 19.5 + 13.0;
            for role in &found.0 {
                let id = role["id"].as_str().unwrap_or_default().to_owned();
                let row = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 30.0));
                let response = ui.interact(row, Id::NULL.with(("discover-row", &id)), Sense::click());
                if response.hovered() {
                    draw::fill(ui, row, 5.0, t.bg_hover);
                }
                let tick = Rect::from_min_size(Pos2::new(row.left() + 6.5, row.center().y - 6.5), Vec2::splat(13.0));
                let on = found.1.contains(&id);
                draw::rounded(ui, tick, 3.0, if on { t.accent } else { t.bg }, Stroke::new(1.0, if on { t.accent } else { t.border_strong }));
                if on {
                    super::paint_glyph(&mut app.glyphs, ui, "check", tick.min + Vec2::splat(1.5), 10.0, 3.0, Color32::WHITE);
                }
                draw::text(ui, tick.right() + 8.125, row.center().y - 8.4, 16.8, role["name"].as_str().unwrap_or_default(), sans(12.0, 400.0), t.fg, Align2::LEFT_TOP, None);
                if response.clicked() && !found.1.remove(&id) {
                    found.1.insert(id);
                }
                y += 30.0;
            }
        }
        let cancel_w = draw::width(ui, l.cancel, sans(10.4, 500.0)) + 18.25;
        let import_w = draw::width(ui, l.import_roles, sans(10.4, 500.0)) + 18.25;
        let left = inner.center().x - (cancel_w + 9.75 + import_w) / 2.0;
        let cancel = Rect::from_min_size(Pos2::new(left, actions_top), Vec2::new(cancel_w, 22.75));
        let import = Rect::from_min_size(Pos2::new(cancel.right() + 9.75, actions_top), Vec2::new(import_w, 22.75));
        draw::rounded(ui, cancel, 6.125, t.bg, Stroke::new(1.0, t.border));
        draw::text(ui, cancel.center().x, cancel.center().y - 7.4, 14.8, l.cancel, sans(10.4, 500.0), t.fg, Align2::CENTER_TOP, None);
        let enabled = !found.1.is_empty();
        draw::fill(ui, import, 6.125, if enabled { t.accent } else { t.accent.gamma_multiply(0.5) });
        draw::text(ui, import.center().x, import.center().y - 7.4, 14.8, l.import_roles, sans(10.4, 500.0), Color32::WHITE, Align2::CENTER_TOP, None);
        if ui.interact(cancel, Id::NULL.with("discover-cancel"), Sense::click()).clicked() {
            keep = false;
        }
        if ui.interact(import, Id::NULL.with("discover-import"), Sense::click()).clicked() && enabled {
            let ws_id = workspace["id"].clone();
            let chosen: Vec<Value> = found.0.iter().filter(|r| r["id"].as_str().is_some_and(|id| found.1.contains(id)))
                .map(|r| json!({ "id": r["id"], "name": r["name"], "prompt": r["prompt"].as_str().unwrap_or_default(), "color": r["color"].as_str().unwrap_or("#007AFF"),
                    "icon": r["icon"].as_str().unwrap_or("person.text.rectangle"), "workspaceId": ws_id })).collect();
            let mut all = preferences["rolePresets"].as_array().cloned().unwrap_or_default();
            all.extend(chosen);
            if app.store.set_preferences(json!({ "rolePresets": all })).is_ok() {
                keep = false;
            }
        }
    });
    keep.then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft::of(&json!({ "name": "Codex", "command": "codex", "color": "#007AFF", "fontSize": 13, "monitorWithOmbro": true, "themeId": null }), &json!({}))
    }

    #[test]
    fn browse_opens_in_the_distro_and_writes_back_its_linux_path() {
        let u = Some("Ubuntu");
        assert_eq!(browse_start("", u), json!(r"\\wsl.localhost\Ubuntu\home"));
        assert_eq!(browse_start("~/proj", u), json!(r"\\wsl.localhost\Ubuntu\home"));
        assert_eq!(browse_start("/home/a/proj", u), json!(r"\\wsl.localhost\Ubuntu\home\a\proj"));
        assert_eq!(browse_start("/mnt/c/work", u), json!(r"C:\work"));
        assert_eq!(browse_picked(r"\\wsl.localhost\Ubuntu\home\a\proj", u), "/home/a/proj");
        assert_eq!(browse_picked(r"C:\work", u), "/mnt/c/work");
        assert_eq!(browse_start("", None), Value::Null);
        assert_eq!(browse_start(r" C:\x ", None), json!(r"C:\x"));
        assert_eq!(browse_picked(r"C:\x", None), r"C:\x");
    }

    #[test]
    fn the_program_and_the_agent_of_a_command() {
        assert_eq!(program_of(r"C:\home\bin\codex.exe --x"), "codex");
        assert_eq!(program_of("Claude.CMD"), "claude");
        assert_eq!(agent_of("gemini -p"), "geminiCLI");
        assert_eq!(agent_of("powershell"), "genericShell");
        assert!(needs_no_daemon(r"C:\home\bin\codex.exe"));
        assert!(!needs_no_daemon("codex --no-daemon"));
        assert!(!needs_no_daemon("claude"));
    }

    #[test]
    fn icons_and_themes_as_stored() {
        assert_eq!(glyph_of_icon(Some("bar-chart-3")), Some("chart-column"));
        assert_eq!(glyph_of_icon(Some("brain")), Some("brain"));
        assert_eq!(glyph_of_icon(Some("")), None);
        assert_eq!(glyph_of_icon(None), None);
        assert_eq!(theme_of_terminal(&json!({ "themeId": null })), "system");
        assert_eq!(theme_of_terminal(&json!({ "themeId": { "type": "custom", "custom": { "id": "orkestri-dark", "kind": "fixed" } } })), "dark");
        assert_eq!(theme_of_terminal(&json!({ "themeId": { "type": "custom", "custom": { "id": format!("{}-light", ork_store::old_name()), "kind": "fixed" } } })), "light", "an id of older builds");
        assert_eq!(theme_of_terminal(&json!({ "themeId": { "custom": { "id": "other" } } })), "custom");
        // BUGS #536: its own theme keeps its colour, stored and read back.
        let own = json!({ "themeId": theme_id("custom:#1E1E2E") });
        assert_eq!(theme_of_terminal(&own), "custom:#1E1E2E");
        assert_eq!(custom_paper(&own), Some(Color32::from_rgb(0x1e, 0x1e, 0x2e)));
        assert_eq!(theme_id("custom:not a colour"), Value::Null);
        assert_eq!(custom_paper(&json!({ "themeId": theme_id("dark") })), None);
        assert_eq!(dragged_to(13, 9.0), 15);
        assert_eq!(dragged_to(2, -40.0), 1);
    }

    #[test]
    fn salvar_stores_only_what_changed() {
        let first = draft();
        let mut d = first.clone();
        assert_eq!(edit_fields(&first, &d, &[]), (Map::new(), false));
        d.name = "  Shell  ".into();
        d.font_family = "  ".into();
        d.theme = "light".into();
        d.start_in_chat_mode = true;
        d.assigned_role_id = json!("R");
        let (fields, role) = edit_fields(&first, &d, &["Shell".to_owned()]);
        assert!(role);
        // A family of blanks is a change, stored as none: the one of Settings.
        assert_eq!(Value::Object(fields), json!({ "name": "Shell (2)", "fontFamily": null, "startInChatMode": true,
            "themeId": { "type": "custom", "custom": { "id": "orkestri-light", "kind": "fixed" } }, "prefersChatMode": false }));
        // An emptied name is not stored; nor is one that comes back to the first.
        let mut d = first.clone();
        d.name = " ".into();
        assert!(edit_fields(&first, &d, &[]).0.is_empty());
        assert!(!edit_fields(&first, &Draft { assigned_role_id: json!(null), ..first.clone() }, &[]).1);
    }

    #[test]
    fn criar_makes_the_fields_of_a_new_terminal() {
        let preset = json!({ "name": "Codex", "command": "codex", "agentType": "codex" });
        let mut d = draft();
        d.name = String::new();
        d.working_directory = "  ".into();
        let fields = create_fields(&d, &preset, &["Codex".to_owned()]);
        assert_eq!(fields["name"], "Codex (2)");
        assert_eq!(fields["agentType"], "codex");
        assert_eq!(fields["workingDirectory"], Value::Null);
        d.command = "claude --x".into();
        assert_eq!(create_fields(&d, &preset, &[])["agentType"], "claudeCode");
        assert_eq!([&fields["inheritsWorkspaceEnvironment"], &fields["wslConfig"]], [&json!(true), &Value::Null], "it runs where its workspace does");
        d.runs = Some(Some("Ubuntu".into()));
        let fields = create_fields(&d, &preset, &[]);
        assert_eq!([&fields["inheritsWorkspaceEnvironment"], &fields["wslConfig"]], [&json!(false), &json!({ "distribution": "Ubuntu" })]);
    }

    // Own (BUGS #138): "Executa em" of a card: its workspace's, this computer, or a WSL distribution; only a change is stored.
    #[test]
    fn executa_em_of_a_terminal() {
        let first = draft();
        assert_eq!(first.runs, None);
        let mut d = first.clone();
        d.runs = Some(None);
        assert_eq!(Value::Object(edit_fields(&first, &d, &[]).0), json!({ "inheritsWorkspaceEnvironment": false }));
        d.runs = Some(Some("Debian".into()));
        assert_eq!(Value::Object(edit_fields(&first, &d, &[]).0), json!({ "inheritsWorkspaceEnvironment": false, "wslConfig": { "distribution": "Debian" } }));
        let own = Draft::of(&json!({ "inheritsWorkspaceEnvironment": false, "wslConfig": { "distribution": "Debian", "user": "dev" } }), &json!({}));
        assert_eq!(own.runs, Some(Some("Debian".into())));
        assert!(edit_fields(&own, &own.clone(), &[]).0.is_empty());
        let l = &PT;
        let shown = |o: Vec<(Option<Option<String>>, String)>| o.into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(shown(runs_options(l, &["Ubuntu".into()], true, &None)), [l.runs_in_workspace, "Local", "WSL · Ubuntu"]);
        assert_eq!(shown(runs_options(l, &["Ubuntu".into()], false, &Some(Some("Debian".into())))), [l.runs_in_workspace, "Local", "WSL · Debian"], "WSL off: only the card's own");
    }
}
