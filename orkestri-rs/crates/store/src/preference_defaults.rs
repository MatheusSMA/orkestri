//! The app's own value of every preference the stored file does not hold. Stored preferences are
//! sparse: these are merged when they are read and never written by themselves.
use serde_json::{json, Map, Value};

/// The plain terminal's preset name. Own (owner request 2026-12-22, BUGS #633): Linux calls it a terminal.
pub const PLAIN: &str = if cfg!(windows) { "Shell" } else { "Terminal" };

/// The plain preset stored under its old name shows the system's (a list saved before #633, or from another system).
pub fn name_plain(preferences: &mut Map<String, Value>) {
    for p in preferences.get_mut("agentPresets").and_then(Value::as_array_mut).into_iter().flatten() {
        if p["id"] == "preset-shell" && p["name"] == "Shell" { p["name"] = json!(PLAIN); }
    }
}

pub fn preference_defaults() -> Map<String, Value> {
    let preset = |id: &str, name: &str, command: &str, icon: &str, agent: &str| json!({ "id": id, "name": name, "command": command, "icon": icon, "agentType": agent,
        "isActive": true, "maestroMode": false, "startInChatMode": false, "codexDaemonMigration": "untouched" });
    let v = json!({
        // Agents: where the skill files of this app go (folders of the profile home), and whether usage is read
        "skillBases": [{ "id": "claude", "label": "Claude Code", "path": ".claude/skills", "enabled": true }, { "id": "agents", "label": "Agent Skills", "path": ".agents/skills", "enabled": true },
            // Own (owner report 2026-11-23, BUGS #146): Codex reads $CODEX_HOME/skills, not the profile home's `.agents/skills`
            { "id": "codex", "label": "Codex", "path": ".codex/skills", "enabled": true }],
        "agentUsageEnabled": true,                // Own (owner request 2026-11-18): the corner's usage rings show from the start
        "sleepPrevention": "never",
        "hardwareAcceleration": true,             // Own (owner request 2026-11-18): GPU drawing of the window and the portals
        // Own (owner request 2026-11-19): the optional modules (crates/app modules.rs), all on; off is not loaded
        "modules": { "drawing": true, "fileTree": true, "portal": true, "bands": true, "floors": true, "routines": true, "partituras": true, "tasks": true, "checklist": true, "calendar": true, "device": true, "git": true, "diff": true, "apiClient": true, "imageFlow": true, "bot": true, "design": true, "sketch": true, "lead": true },
        "simpleSidebar": "agents",                // Own (owner request 2026-11-20, BUGS #111): the simple view's sidebar lists 'agents' or 'workspaces'
        "coopFolded": [],                         // Own (owner request 2026-12-22, BUGS #638): the computers whose shared workspaces are folded away in the sidebar
        "coopNames": {},                          // Own (owner request 2026-12-23, BUGS #642): what this person calls each of those computers, by which it is
        // Git hosts: the choice of each workspace, by its id
        "gitHosts": { "workspaces": {} },
        "canvasBackground": "grid",
        // Own (owner request 2026-11-20, BUGS #118): backdrops (crates/app backdrop/): the canvas's default and each
        // workspace's own (by id), the terminals' default; null follows the theme, false is none
        "canvasBackdrop": null,
        "workspaceBackdrops": {},
        "terminalBackdrop": null,
        "pauseBackdropsUnfocused": true,         // animated backdrops pause while the window is not in focus
        "backdropQuality": "economy",             // 'economy' (video 640 px, 15 fps; templates 12 fps) or 'normal'
        "ropeRouting": "avoidNodes",
        // Own (owner request 2026-11-22, BUGS #141, #144): how a message shows on its link (crates/app canvas/flight.rs):
        // 'pulse', 'dot', 'glow' or 'normal'; null follows the theme, which follows the pulse. Its curve and time come with it.
        "linkAnimation": null,
        "cameraMovement": "glide",
        "confirmFileDelete": true,
        "rightDragPansCanvas": true,
        "focusNodeOnHover": false,
        "zoomStepPercent": null,                 // null: zoom moves through fixed levels
        "selectionIndicatorStyle": "dashedBorder",
        "defaultTerminalSize": { "width": 800, "height": 500 },
        "defaultModSize": null,                  // Own (owner request 2026-12-23, BUGS #653): the size of a new terminal whose role shows a panel (a mod); null: the role's last one
        "defaultTerminalFontSize": 13,           // copied into a terminal when it is created
        "defaultTerminalFontFamily": null,       // null: the interface's own terminal font
        "defaultTerminalTheme": "system",        // 'system' follows the app's theme; 'dark' or 'light' fixes it
        "terminalPadding": { "horizontal": 0, "vertical": 0 },
        "usesSystemHorizontalTerminalPadding": true,
        "preferredShellPath": null,              // null: Windows PowerShell
        "wslEnabled": true,                      // Own (owner request 2026-11-22, BUGS #138): a workspace may run its terminals in a WSL distribution
        "memoryLimitEnabled": false,
        "memoryLimitMB": 2048,
        // What a new terminal can run. The person edits this list in Settings > Terminal; "reset" puts this one back.
        "agentPresets": [
            preset("preset-claude", "Claude Code", "claude", "seal", "claudeCode"),
            preset("preset-codex", "Codex", "codex", "brain", "codex"),
            preset("preset-antigravity", "Antigravity", "agy", "sparkle", "antigravityCLI"),
            preset("preset-opencode", "OpenCode", "opencode", "rectangle.portrait", "openCode"),
            preset("preset-shell", PLAIN, "", "terminal", "genericShell"),
        ],
        "copyOnSelect": false,
        "defaultNoteSize": { "width": 260, "height": 220 },
        "defaultNoteFontSize": 14,
        "defaultNoteFontFamily": null,           // null: the interface's own monospace font
        "defaultStickyNoteColor": "yellow",
        "defaultNoteIsPreviewing": true,
        "terminalPlacement": "freeSpace",        // Own (BUGS #394): where a Maestro's recruits go: freeSpace, stack, row, column, grid, circle
        "recruitSize": "maestro",               // Own (BUGS #664): the size of a Maestro's recruits: maestro (their Maestro's) or default (defaultTerminalSize)
        "agentNotePlacement": "stack",           // where a note made by a terminal goes: 'stack' or 'freeSpace'
        "defaultPortalSize": { "width": 800, "height": 600 },
        "agentPortalPlacement": "stack",
        "resumeSessionsOnRelaunch": true,        // Own (owner request 2026-11-24, BUGS #226): conversations come back by default
        "voiceProvider": "local",                // Own (BUGS #225): 'local', 'windows', 'openai' or 'elevenlabs'
        "voiceName": "",
        "voiceMaxChars": "800",
        "voiceKeyOpenAI": null,                  // sealed for this Windows user (DPAPI), as the bots' tokens
        "voiceKeyElevenLabs": null,
        "allowComputerUse": true,
        "portalDefaultUserAgent": "",             // Own (owner request 2026-12-02, BUGS #483): the user agent of the last portal made
        "portalDefaultEngine": "",                // Own (owner request 2026-12-09, BUGS #537): the engine of the last portal made ("servo" or "")
        "portalDefaultScope": "global",          // Own (BUGS #257): new portals share the profile's logins ('isolated', 'workspace', 'global')                // Own (BUGS #239): agents may run `orkestri computer`
        "cardCloseButtons": "both",              // Own (BUGS #214): 'both' (header X and toolbar trash), 'x' or 'trash'
        "portalSizeReadout": "onResize",         // 'never', 'onResize' (while it is resized) or 'always'
        "portalKeepLogin": true,                 // Own (owner request 2026-11-20, BUGS #128): session cookies kept, passwords saved
        "defaultFileEditorSize": { "width": 1000, "height": 650 },
        "fileEditorFontFamily": "Cascadia Mono",
        "fileEditorFontSize": 13,
        "fileEditorTabWidth": 4,
        "fileEditorRendersMarkdown": false,
        "notebookColumns": 1,                   // Own (owner request 2026-12-16, BUGS #571): the columns of a new notebook, the last chosen
        "growsByKind": {},                      // Own (owner request 2026-12-16, BUGS #570): dynamic or fixed, the last choice per card kind
        "notebookFontSize": 14,                  // Own (owner request 2026-11-20, BUGS #114): the text of the Jupyter cells
    });
    let Value::Object(m) = v else { unreachable!() };
    m
}
