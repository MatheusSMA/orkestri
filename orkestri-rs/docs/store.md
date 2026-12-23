# Extensions and the store (ROADMAP item 3)

Design plus the first working slice (2026-11-19). The registry is public: https://github.com/MatheusSMA/orkestri-extensions
(its `index.json` is what Disponíveis opens with; a path or `http://127.0.0.1` index still works, for tests).

## What an extension is

A zip with `orkestri-extension.json` at its root, plus its files (README.md, icon.png, prompt files, web assets).

```json
{
  "id": "orkestri.sepia",              // publisher.name, lower case, digits, dashes
  "name": "Orkestri Sépia",
  "version": "1.0.0",                  // x.y.z
  "publisher": "orkestri",             // = first part of the id, a registered publisher
  "author": "Marcos Gabriel",          // optional: who made the content, when not the publisher (below)
  "authorUrl": "https://...",          // optional: where that author is (https)
  "description": "A warm paper theme.",
  "minAppVersion": "0.1.0",
  "kinds": ["contributions"],          // contributions | app | plugin
  "permissions": [],                   // process | localhost | network | files
  "icon": "icon.png",                  // a PNG/SVG file of the package (64 KB at most) or a Lucide glyph name
  "agents": false,                     // or { "manual": "AGENTS.md" }: how agents use it (below)
  "contributes": { "themes": [ { "id": "sepia", "label": "Sépia", "base": "light", "colors": { "accent": "#a0522d" } } ] }
}
```

The signature is not in the manifest (a file cannot sign itself): the publisher signs the zip's bytes (ed25519), and the
signature, the sha256 and the size travel in the index entry. Rules live in one function, `ork_ext::validate`, used by
the app at install and by the registry's CI; an unknown key, kind, permission or token is refused, not ignored.

`author` and `authorUrl` (own, owner request 2026-11-19, BUGS #77): rule, use them to credit the creator of the
content when the publisher is not that person (a theme's colours, a port of someone's work). `author` is a display
name of 1 to 100 characters, `authorUrl` an https address. The store shows "por <author>" where it would show the
publisher, and the entry's details add "publicado por <publisher>" and the address; the publisher still signs the
package (its key is the one the registry knows). The index entry carries both, so Disponíveis shows them too.
`orkestri.lucid-volcano` credits Marcos Gabriel, the author of the VS Code theme its colours come from.

`icon` (own, owner request 2026-11-19, BUGS #64): what the store shows beside the name and the author. The registry
requires it (and an `icon` glyph on every `contributes.apps` entry, its row in the canvas menu); the app takes a package
without it (made before the rule) and then shows its `icon.png`, or a box. The index entry carries it: a glyph name as
is, a file as a `data:image/png;base64,…` (or `svg+xml`) address, so the index's signature covers it
(`ork_ext::index_icon`, `iconOf` in the registry's checker). A glyph the app's table does not have is drawn as a box.

### Rule: does it work with the agents? (owner request 2026-11-19, BUGS #63)

Every extension says whether the agents in Orkestri's terminals can use it, with the required key `agents`:

- `"agents": false`: it is for the person only (a theme, a preset, a program they drive themselves).
- `"agents": { "manual": "AGENTS.md" }`: it works with them, and the package carries their manual: a UTF-8 file of the
  package, 4 KB at most, nothing else in the object. It says what an agent can do with it and how it reaches it: how it
  shows in `orkestri list`, each command with one short example, what it answers. Short: every agent gets it.

While the extension is installed and enabled, its manual is appended to the `orkestri` skill Orkestri writes into each
skill base of the profile home (`skills::extension_manuals`, under "Extensions you can use", `### <name> (<id>)`);
installing, enabling, disabling or uninstalling it syncs the skill files again. `ork_ext::validate` checks the shape and
the file; the registry's checker also requires the key, so no published extension leaves it unsaid. VSCodium's manual is
`extensions-samples/orkestri.vscodium/AGENTS.md` (`orkestri code`, "Native windows in a card").

### Rule: the mouse only after a click (owner request 2026-11-19, BUGS #85)

Whatever an extension shows in a card (a program's window, a web page or local web tool, anything to come) gets no
mouse input until the person selects its card: hover, the wheel and the first click go to Orkestri (the click selects
the card, the wheel pans or zooms the canvas as over any card). Only a selected card's content takes the mouse, and it
gives it back when the card is deselected. With Geral › "Focar ao passar o cursor" on, hovering selects the card, so
the content takes the mouse as the pointer reaches it.

The app enforces this, an extension cannot opt out: window apps through `native_window::Want { input: card.selected }`
(a catcher window of Orkestri's over it while not selected, "Native windows in a card"), pages and web tools through the portal's
`webview::Want { input }`. A new kind of content in a card must go through one of those two, or bring the same gate,
before it ships. What the author's program must not do, since it would get around the gate: take the foreground by
itself (`SetForegroundWindow`, `AllowSetForegroundWindow` tricks), make itself topmost, install global mouse or keyboard
hooks, or open windows outside its card (a second window is refused or parked). A package found doing any of these is
taken out of the registry.

### Rule: what drives a package comes with it (owner request 2026-11-19, BUGS #94)

"Aquilo que vai usar pra controlar a extensão já vem na extensão": the code that talks to a program (its API, its
command line, keys typed into its window, a kernel's protocol) lives in the package, never in Orkestri. Orkestri keeps
only what every package shares: hosting a window or a page in a card, the install, links and permissions, routing an
agent's `orkestri code "<card>" <op> [args]` to the card's package, and generic window primitives declared in the
manifest (`typeRun`, `zoom`). Any op word reaches the package (`ork_core::cli` checks none; `--file path` is that
file's text); the package answers the ops its manual lists and refuses the rest in one line.

An app (or a card, below) names its **controller**, a program of the package or a script run by the package's runtime:

```json
"controller": { "command": "${extensionPath}/controller.exe", "args": [],
                "env": { "WEZTERM_UNIX_SOCKET": "${userProfile}/.local/share/wezterm/gui-sock-${pid}" } }
```

- **Per op**: Orkestri runs `command [args…] <op> [op args…]` through `ork_ext::controller` + `ask` (the extensions
  crate's `quiet` spawn: no console window; in a job; in the package folder), 30 s at most. Its stdout is the answer,
  a non-zero exit the error (its stderr, else its stdout). `command`, `args`, `env` take an app's placeholders plus
  `${pid}` (the card's program) and `${userProfile}` (the person's own profile folder).
- **The card's context**, in its environment: `ORKESTRI_CARD` (the card's id), `ORKESTRI_INSTANCE` (its own folder),
  `ORKESTRI_FOLDER` (its working folder), `ORKESTRI_CWD` (the folder the agent ran the command from: resolve relative
  paths against it), `ORKESTRI_EXTENSION` and `ORKESTRI_DATA` (the package and its data folder), `ORKESTRI_APP`
  (`${appPath}`), `ORKESTRI_PID` and `ORKESTRI_WINDOW` (the program and its main window handle, 0 while it has none),
  `ORKESTRI_PORT` and `ORKESTRI_TOKEN` (a web app's; never print them). A variable that does not apply is not set.
- **Kept alive** where that is clearly cheaper, with the same lines `{ id, op, args, cwd }` → `{ id, ok, text | error }`:
  `"controller": "bridge"` says the app's own program connects to `ORKESTRI_BRIDGE` and answers (VSCodium's bridge
  extension, n8n's `launch.js`: no process of its own, the program already runs); an unlocked card's controller is
  started once per session and spoken to on its stdin and stdout (Jupyter's `kernel.py`, "An extension that unlocks a
  built-in card").
- A package whose agents' manual offers ops must have a controller, or offer only the declarative primitives
  (`typeRun`); the registry's checker refuses it otherwise.

### Rule: an editor opens the workspace's folder (owner request 2026-11-19, BUGS #93)

"Tudo que for IDE, tipo VSCodium ou Zed, lá abre na mesma pasta do workspace que você está": a window app that takes a
folder starts on `${folder}`, which is the card's workspace's working folder (`~` the profile's home; the profile's
home when the workspace has none). Taking a folder is saying `${folder}` in `args`; an editor that can open another
folder while it runs says how in `openFolder` too.

```json
"args": ["--disable-features=CalculateNativeWinOcclusion", "--extensions-dir", "${dataPath}/extensions", "${folder}"],
"openFolder": ["--reuse-window", "${folder}"]
```

The card's sub-bar shows that folder's name (the whole path on hover) and **Mudar pasta**, the system's folder
picker: the folder chosen is kept in the card (`appWindow.folder`, `extensions::change_folder`) and the program opens
it, through `openFolder` while it runs (VSCodium, in the same window), else by starting again on it (Zed, the
terminals); the card then always opens there, while that folder exists. The registry's checker refuses an app whose
`openFolder` does not name `${folder}`, or that has `openFolder` but does not start on `${folder}`.

The same holds for every terminal (owner request 2026-11-20, BUGS #101: Warp OSS 1.1.0 opened in the profile's home,
inside Orkestri's own folder, while the workspace was `C:/_Formify`). A `"kind": "terminal"` app starts on `${folder}`
by whatever its program takes: its arguments (`--cwd ${folder}`, WezTerm; `--working-directory ${folder}`, Alacritty), a
variable of its `env` (Warp: `"WARP_INITIAL_WORKING_DIR": "${folder}"`, which its shell's start-up script goes to), or
its `cwd` (`"cwd": "${folder}"`, a program whose shell starts in its own working folder); Orkestri fills `${folder}` in
all three (app 0.1.11) and gives the program `ORKESTRI_FOLDER` too. Every terminal's card has the folder and Mudar pasta
in its sub-bar, which starts the program again on the folder chosen. The registry's checker refuses a terminal that
names `${folder}` in none of the three.

```json
"env": { "WARP_DATA_ROOT": "${instancePath}/warp", "WARP_DATA_PROFILE": "${instance}", "WARP_INITIAL_WORKING_DIR": "${folder}" }
```

### Rule: a terminal is an Orkestri terminal (owner request 2026-11-20, BUGS #97, #98)

"Tudo que for terminal precisa ter símbolo de conexão ... e claro que as skills de conexão funcionem nele": a window app
that is a terminal says so, `"kind": "terminal"`, and its card is then a full Orkestri terminal: its Conectar and link
chips in the same place as a native terminal's, in the menus' **Terminais** group beside the native terminal, linked as
a terminal (`connections` with another terminal, its notes and portals as a terminal's), listed under Agents by
`orkestri list`, and the `orkestri` command inside it works as that card. Its package must make the communication skills
work ("Terminal plugins", below); the registry refuses a terminal package that cannot deliver an ask or whose manual
lacks its "Orkestri inside it" section.
"Warp conseguiu conectar mas não chamar nenhuma" (owner, 2026-11-20, BUGS #105, #108): connecting is not enough, a
terminal also **calls** its connections from inside it, as a native one: the `@` picker (the card's `@` tool, or
Mencionar no terminal with the card selected) puts a mention of a linked terminal, note, portal or group into its
input, and its agents `ask`, `reply`, `see`; and it is part of an **area**, a member of a group and linked to one, a
drawing or a region, as a native terminal.

### Rule: a terminal draws on Orkestri's own board (owner request 2026-11-20, BUGS #116)

"Um terminal precisa conseguir desenhar usando as coisas do próprio Orkestri ... uma janela com fundo branco para o que
ele precisar desenhar (fazer isso como regra pros terminais de extensão também)": every terminal, native or a
package's, draws with `orkestri draw`, part of Orkestri (no extension). It makes a **board**, a card of kind `board`
`{ name, svg }` with white paper in every theme, beside the terminal and linked to it the first time; drawing the same
name again replaces its picture (never a second board). The format is SVG, which agents write well; to change a drawing
the agent edits its own file and draws again (Orkestri has no shape language of its own to learn). Orkestri checks it
before keeping it: a bad SVG is refused with its reason and nothing changes; 200 KB at most; text in Geist (any font
named), monospace in Cascadia Mono; nothing outside the SVG is read (no `<image>` file). The card shows it fitted,
rasterised once per change and again only when its size on screen changes by a quarter (2048 px at most), never per
frame; `draw` and `orkestri see "<board>"` answer a PNG of it (white, 1024 px at most) that the agent reads to check
what it drew. The card's tools save it (PNG or SVG), copy the picture, clear it, link and delete it. A terminal
package's manual names `orkestri draw` in its `## Orkestri inside it` section (the registry checks it); the command
reaches the core as `list` does, so there is nothing else to build.

```
orkestri draw "Fluxo" --svg fluxo.svg      # created board "Fluxo" (picture: C:\…\board-1a2b3c4d5e6f7a8b.png)
orkestri draw "Fluxo" --svg - < fluxo.svg  # updated board "Fluxo": redrawn from stdin (in bash; PowerShell 5.1 pipes no UTF-8)
orkestri see "Fluxo"                       # picture: C:\…\board-….png
```

### Kinds

**(a) Contributions** (no code runs). Each one is put into a list the app already has, tagged so it can be taken out:

| `contributes.` | Becomes | Status |
| --- | --- | --- |
| `themes` | `app.theme`: the `base` (light/dark) with the listed tokens over it; tokens are the colour fields of DESIGN.md (`background`, `accent`, `sidebar_bg`, ...). Chosen with "Usar tema" or in the theme center; how to make one: [themes.md](themes.md). A theme may also name backdrops (BUGS #118): `backdrop` (canvas) and `terminalBackdrop`, a template of the app or a picture or video of the package (png, jpg, jpeg, webp, gif, mp4; 20 MB each), [themes.md](themes.md) "Backdrops" | built |
| `terminalPresets` | entries of `agentPresets` with id `ext:<extension>:<preset>` | built |
| `prompts` | saved prompts (`savedPrompts.save`), deleted again on disable; one the person edited stays | built |
| `texts` | a language pack: a `texts.json`-shaped overlay for a new `appLanguage` | planned |
| `roles`, `skills` | role presets (`rolePresets`); skill folders synced into `skillBases` as `skills.sync` does | planned |
| `partituras` | partitura templates offered by `partitura.import` | planned |
| `settings` | default values under the person's own (`preference_defaults` overlay; never overrides a value they set) | planned |

**(b) Apps** host another program in a card. Kind `app`: a local web app (needs `process` and `localhost`, below) or
a window app (`"window": true`, needs `process`: the program's own window in an app-window card, "Native windows in a
card").

```json
"apps": [{ "id": "editor", "name": "VS Code", "command": "code.cmd",
  "args": ["serve-web", "--host", "127.0.0.1", "--port", "${port}", "--connection-token", "${token}", "--accept-server-license-terms"],
  "port": "auto", "health": "/", "path": "/?tkn=${token}", "startTimeoutMs": 240000 }]
```

`${port}` (a free 127.0.0.1 port, kept for the next start), `${token}` (a secret, kept too, so the page's cookie stays
valid), `${extensionPath}`, `${dataPath}` (`<profile>\extensions-data\<id>`, the extension's own files). Optional `cwd`,
`env`. The program is started with no console window inside a Windows job object (kill-on-close: the whole tree ends
when the extension is stopped, disabled, uninstalled, or Orkestri ends in any way), its output goes to
`<dataPath>\<app>.log`, and it is ready when `HEAD <health>` on its port answers under 500. The card is an ordinary
portal card (`cards/portal.rs` + `webview.rs`, unchanged) marked with its app (`content.portal.app`,
`<extension>/<app>`): "Abrir" makes it, or brings back the card already showing that app and reloads it (a page per
card, `${card}` in `path`, makes a new one: "A page per card: draw.io"). A web app runs while one of its cards exists,
can download a runtime, has install steps and answers agents: next section.

**(c) Plugins** (WebAssembly with a capability API): designed below, not shipped.

A card Orkestri draws itself can also exist only with an extension: `contributes.cards` (kind `app`) unlocks it and
brings what it runs on ("An extension that unlocks a built-in card"; the notebook cells, BUGS #86).

## Local web tools in a card (built 2026-11-19, BUGS #83: n8n)

The owner's request: n8n, the workflow automation tool, with its editor in a card and agents driving it.
`orkestri.n8n` (`extensions-samples/orkestri.n8n`) is a web app with what the manifest gained for a local server that
runs on an interpreter and installs itself with a package manager. Everything here works for any web app:

```json
"apps": [{ "id": "n8n", "name": "n8n", "icon": "zap",
  "download": { "url": "https://nodejs.org/dist/v24.22.3/node-v24.22.3-win-x64.zip", "sha256": "e612af99…7d9f", "size": 37762649, "version": "24.22.3" },
  "runtime": { "files": ["node.exe", "node_modules/npm/bin/npm-cli.js"], "version": "v24." },
  "setup": [{ "command": "${appPath}/node.exe", "args": ["${extensionPath}/launch.js", "install", "${dataPath}", "n8n@2.48.6"] }],
  "command": "${appPath}/node.exe", "args": ["${extensionPath}/launch.js", "serve", "${port}", "${token}", "${dataPath}"],
  "port": "auto", "health": "/orkestri/health", "path": "/orkestri/login?token=${token}", "startTimeoutMs": 30000 }]
```

- **`runtime`** (`ork_ext::on_path`, `holding`): an interpreter the computer may already have. `files` (1 to 4 paths)
  are what its folder must hold, the first its program; `version` is the start of what `<program> --version` answers
  (Node.js answers `v24.22.3`). A folder on PATH holding them all whose program answers that version is `${appPath}`
  and the `download` is not fetched; otherwise the download is fetched as usual and `${appPath}` is its folder, or the
  one folder in it that holds the files (Node.js's zip wraps them in `node-v24.22.3-win-x64`). Pin the major version
  your tool supports (n8n 2.48 needs Node.js 24: the computer's Node.js 26 here was passed over). It needs a
  `download` to fall back on.
- **`installed`** (`ork_ext::own_install`, BUGS #156): the folders that stand for `${appPath}` when the person installed
  the program themselves, 1 to 8, each `{LocalAppData}` or `{ProgramFiles}` (the person's own known folders, asked of
  Windows, never the profile's environment) or a folder under one. The first that holds the file the `command` names
  (relative to `${appPath}`, which the command must start with) is used and the `download` is not fetched; a `setup`
  step whose program came with the download (under `${appPath}`, missing from that install: Zed's unpacker) is skipped,
  one of the program itself runs from the install. Zed: `["{LocalAppData}\\Programs", "{ProgramFiles}"]` for its
  command `${appPath}/zed/Zed.exe`. It needs a `download` to fall back on.
- **Web apps are prepared as window apps are** (`ork_ext::prepare`): `download`, `runtime` and `setup` are done when the
  extension is installed or enabled, with the store's progress ("Baixando n8n… 12 / 36 MB", then "Preparando n8n:
  passo 1 de 1…"); a start only checks that they are done ("Installing means ready", below); `${appPath}` reaches the
  app's `command`, `args` and `env`. Each setup step now runs in a job object too, so a long one (n8n's `npm install`,
  about 5 minutes) ends with Orkestri instead of running on alone; the next start of Orkestri resumes it.
- **Install with the package manager into `${dataPath}`, never globally.** n8n's `launch.js install` runs npm with the
  runtime's own node first on PATH (npm's scripts call `node`), `--prefix ${dataPath}\n8n --omit=dev --save-exact`, the
  npm cache in `${dataPath}\npm-cache` (deleted after): nothing in the person's npm folders.
- **The program runs while a card of it exists** (`extensions::follow_web`): the first time a card of an installed,
  enabled web app is seen (made by Abrir or the canvas menu, or there when Orkestri starts, in any loaded workspace) the
  app starts, its cards loading it again once it answers; when its last card is deleted (or its workspace) it stops,
  as with Parar, disabling, uninstalling or Orkestri ending (the job object ends the whole tree, the server's children
  included). Another floor's cards are not loaded, so they keep it running. A failed start is not retried until Abrir.
  So the server is warm by the time the person looks at the card: it starts with Orkestri (measured: n8n's launcher
  0.7 s after Orkestri), not when the card is first painted. An update, or enabling it again, starts it again for the
  cards it has (BUGS #87: they are seen afresh). A web app that says `"service": true` runs whatever cards there are
  (n8n since 1.1.0, next section).
- **A loading state of its own**: the card shows the program's page as soon as `health` answers. Make `health` answer
  at once and serve a small "starting" page that reloads itself until the real server is up: `launch.js` listens on
  `${port}` in under a second and proxies to n8n, which listens on a second free 127.0.0.1 port of its own. Do the slow
  first start at install instead (below, "Start time").
- **Signing the card in**: `path` may carry `${token}` (kept between starts). n8n's card opens `/orkestri/login?token=`,
  which sets an `HttpOnly; SameSite=Strict` cookie kept a year (`Max-Age`: a session cookie is kept over a restart only
  while the person leaves "Manter o login dos portais" on, INSTALL.md "Portal logins", and the card's page may reload
  itself before Orkestri sends it to that address again) and redirects to `/`; the proxy gives n8n the owner's session only for
  requests with that cookie, and refuses any request whose `Host` or `Origin` is not its own address (another site
  renamed to 127.0.0.1, or a page of another site posting to it). A program without the cookie (a webhook call) reaches
  n8n as it is.
- **Agents through Orkestri's bridge**: every web app is started with `ORKESTRI_BRIDGE=<port>:<token>`, the same bridge
  as VSCodium's (`app_bridge.rs`). Its program connects to `127.0.0.1:<port>`, sends `{"token":"<token>"}` and a
  newline, then answers one JSON line per request, `{ "id", "op", "args", "cwd" }` → `{ "id", "ok": true, "text" }` or
  `{ "id", "ok": false, "error" }`, within 30 s. One connection serves all its cards. A terminal linked to the card
  sees it in `orkestri list` as `Name (portal)` and runs `orkestri code "Name" <op> [args]`: the core takes a linked
  portal as well as an app card, the desktop finds the card's `app` and asks that app's controller (BUGS #94: here
  `"controller": "bridge"`, its program). Any argument can be `--file path` (that file's text, for JSON a shell would
  mangle). The op words and their arguments are the package's to check (Orkestri passes any); write them in the
  `agents` manual; n8n's is `extensions-samples/orkestri.n8n/AGENTS.md`.

n8n specifics (`launch.js`, Node with no dependency but n8n's own):

- **The owner account**: n8n requires one. `launch.js` sets up a local owner with n8n's own `N8N_INSTANCE_OWNER_*`
  settings (n8n 2.x: email, names, a bcrypt hash made with n8n's `bcryptjs`), the password random and kept in
  `${dataPath}\owner.json`, so the person never meets n8n's account screen; the proxy signs the card in as that owner.
- **The agents' API key**: made once with that account (`POST /rest/api-keys` with every scope the owner may give),
  kept in `${dataPath}\api-key.json`, never printed. `workflows`, `create`, `executions` use n8n's public API with it;
  `run` uses n8n's own "execute workflow" call (`POST /rest/workflows/<id>/run`, `triggerToStartFrom`), which the
  public API lacks, then reads the execution. JSON input goes to a workflow that starts with a Webhook (its body, through
  its published address or n8n's test address): n8n's Manual Trigger takes no input.
- **n8n's settings**: `N8N_USER_FOLDER=${dataPath}`, `N8N_LISTEN_ADDRESS=127.0.0.1` on a free port, the task runners'
  broker on another free 127.0.0.1 port, `N8N_EDITOR_BASE_URL` and `N8N_WEBHOOK_URL` the card's address, no tunnel;
  `N8N_DIAGNOSTICS_ENABLED`, `N8N_VERSION_NOTIFICATIONS_ENABLED` (and its "what's new"), `N8N_PERSONALIZATION_ENABLED`,
  `N8N_HIRING_BANNER_ENABLED` and `N8N_DYNAMIC_BANNERS_ENABLED` false; manual executions saved. Off as well (1.0.1, BUGS
  #87): n8n's own OpenTelemetry (`OTEL_SDK_DISABLED`) and, with `N8N_DISABLED_MODULES`, its modules for n8n's cloud AI
  and offers: `instance-ai` (the AI assistant, whose "Build and debug faster with the n8n Assistant" screen covered the
  card on first open), `workflow-builder` (its AI builder), `promotions` and `quick-connect` (its paid-credits panel).
  The card now opens straight on the workflow list. Kept: templates (fetched only when the person browses them),
  community nodes, Agents, the task runner (the Code node needs it).
- **Start time** (1.0.1, BUGS #87, measured with a timeline of n8n's output and a CPU profile): a warm start was 14-20
  s, mostly before n8n's first line: Windows file lookups (`stat`, `lstat`, reads) and compiles of its thousands of
  modules (about 10 s of the profile), then 3-5 s of n8n's own setup. Two caches, both in `${dataPath}\cache`, made by
  `launch.js` as n8n's preload (`node --require launch.js …/bin/n8n start`), halve it: Node's compile cache
  (`module.enableCompileCache`) and a cache of module resolutions (folder + request → file, `Module._resolveFilename`),
  written while n8n runs (it is ended, never exits by itself). A resolution holds while the files do: another install
  of n8n or of its community nodes (their `package-lock.json`) or a moved profile starts it again. The first start
  (migrations of a new database, the owner, OAuth keys, the API key: 32 s) moved to the install: `launch.js install`
  starts n8n once after npm (skipped when that n8n is already there), waits for the caches' first save and stops it.
  Measured, same machine, alternating runs: warm start 14.0-14.4 s before, 6.8-7.7 s after (standalone); from
  Orkestri's start with an n8n card on the canvas to n8n ready 17.9-24.9 s before, 12.5-13.3 s after (Orkestri starting
  at the same time, the machine at 60-80 % load); the editor itself loads in 0.2 s through the proxy.
- **Licence** (checked 2026-11-19): n8n is under the Sustainable Use License, which allows use for one's own internal
  business purposes or for non-commercial or personal use and free non-commercial distribution. The package is free and
  holds no n8n file: the person's computer downloads n8n from npm and runs it for them. "n8n" is used as its name with
  credit and a link; the icon is our own (n8n's logo is not used) and the README says it is not made or endorsed by
  n8n GmbH.
- **Measured** (n8n 2.48.6, portable Node.js 24.22.3, this machine): `npm install` 2256 packages, 2.6 GB (plus 1.3 GB
  of npm cache meanwhile), 5.4 min with a warm cache and 10-16.5 min cold while other builds ran, then its first start
  (about 40 s); `orkestri code "n8n" workflows` 267 ms, `run` of a two-node workflow 1 s (the execution 183-995 ms).
  RAM (1.0.1, idle after its start): 4 processes (`launch.js` 49 MB, n8n 389 MB, its task runner 157 MB, a hidden
  conhost), 602 MB working set, 588 MB private (1.0.0: 655 / 672 MB); the card's page is a portal's WebView2. Deleting the
  last card, Parar or ending Orkestri leaves no process (checked: 0 node processes, its port closed).
- **End to end** (fresh profile, off screen): Disponíveis › n8n › Instalar (asked: programs, local server, internet,
  files) › "Baixando n8n… 30 / 36 MB" (the computer's Node.js 26 passed over) › "Preparando n8n…" (Abrir pressed
  meanwhile waited: "Iniciando…") › the card with "Iniciando o n8n…" › n8n's editor, signed in, no account screen ›
  Orkestri ended and started again: the card started n8n again › a PowerShell terminal linked to it: `create --file`
  two workflows, `workflows`, `run Soma` → `Set: [{"total":5}]`, `run Eco --file in.json` → `{"dobro":42}`,
  `executions`, `executions 2`, `run Falha` → `error in Code: boom…`, `run Nada` → `no workflow Nada` › card deleted:
  n8n gone. Update to 1.0.1 (BUGS #87): Atualizar › its install step (n8n already there: no npm; its start, caches)
  › the card started n8n again by itself and opened on the workflow list, no AI-assistant screen › Orkestri ended and
  started again: the card signed in and on the list (1.0.0 showed n8n's sign-in here: its cookie did not outlive a
  restart).

## Services and item cards (built 2026-11-20, BUGS #102)

The owner: "o n8n como servidor demora muito pra usar: um núcleo que você liga uma vez e outros itens dentro do Orkestri
que falam com ele, como se fosse nativo". Two things a package can declare, for any local server, n8n first:

```json
"apps": [
  { "id": "n8n", "name": "n8n", "icon": "zap", "command": "…", "port": "auto", "health": "/orkestri/health",
    "controller": "bridge", "service": true },
  { "id": "workflow", "name": "Workflow do n8n", "icon": "zap", "item": "n8n" }
]
```

- **`"service": true`** (a web app): it runs while its extension is installed and switched on, whatever cards there
  are: started once per session (with Orkestri, or as soon as the extension is installed, updated or switched on),
  kept warm for every card and agent, not stopped when its last card goes. The store's switch of the extension is its
  on/off; Parar stops it until its Abrir or an item card's Ligar (a failed start the same: never retried in a loop).
  `extensions::follow_services`. Its `health` and loading page work as any web app's; it is told the app's language
  (`ORKESTRI_LANG`, every web app is) for the words of its item cards.
- **An item app** (`{ id, name, icon, item }`, `item` naming a service app of the same package, nothing else in it):
  a row of the canvas menu's Adicionar that makes a small card drawn by Orkestri (`cards/service_item.rs`), no page and
  no program of its own: it shows one thing the service holds (an n8n workflow). The card is an `appWindow` card `{ app,
  name, service, item }`: without `item` it lists the service's items to choose one (its name becomes the item's).
  Everything it shows comes from the service's controller (BUGS #94: Orkestri knows nothing of workflows):

  | op | answers |
  | --- | --- |
  | `items` | `[{ "ref": "<id>", "title": "Soma" }]` |
  | `item <ref>` | `{ "title", "lines": [{ "text", "tone" }], "actions": [{ "op", "label" }], "open": "/path" }` |
  | each action's `op <ref>` | one line, shown under its buttons (a run: its first two lines) |

  `tone` is `success`, `error`, `warning`, `running`, `strong` or muted (the theme's colours); the first action is the
  primary button; `open` is a page of the service, `${token}` filled by Orkestri (the card's sign-in, never printed),
  opened in the service's portal card (the one showing it, or a new one beside the item card). The card reads `item`
  again every 5 s while it is shown and after each action; while the service starts it says "Iniciando <service>…",
  off it offers Ligar. A linked terminal reaches it by its name in `orkestri list` (`Soma (app)`) and `orkestri code
  "Soma" <op> [args]` is the service's op with the card's item as its first argument (`desktop_host` `code_op`).
- The checker (`ork_ext::validate`, the registry's `tools/registry.mjs`): `service` is `true`, of a web app; an item
  app's `item` names a service app of the package, its keys are `id`, `name`, `icon`, `item` and its icon a glyph.

n8n 1.1.0 (`extensions-samples/orkestri.n8n`, app 0.1.11): the server is a service; "Workflow do n8n" shows the
workflow's name, whether it is published, its last execution (status, how long ago, how long it took), Executar,
Publicar / Despublicar and "Abrir no n8n" (`/orkestri/login?token=…&next=/workflow/<id>`: the editor at that
workflow, signed in). `launch.js` answers `items`, `item`, `activate`, `deactivate` and `executions <workflow>` besides
the ops of before, in the app's language. Its setup no longer ends n8n with `taskkill /T /PID` (a tree by a process id
also reaches processes whose dead parent once had that id): n8n's own children end with it (Node keeps them in a job)
and the rest with the setup step's job.

Measured (this machine, n8n 2.48.6, 2026-11-20): n8n is ready 6.9-8.8 s after `launch.js serve` starts (3.4-4.6 s
of module loading with the caches, then n8n's setup and its task runner); from Orkestri's start to n8n ready about
14 s, in the background and now with no card on the canvas (51 s after an update, whose setup starts n8n once). Before,
every first card of a session, or the first after the last was deleted, waited that start. With the service on: a
workflow card shows its state as it is painted (`item` through the bridge 52 ms), `run` of a two-node workflow 530 ms,
`executions` 67 ms, `activate` / `deactivate` 53 ms, from a linked PowerShell terminal. RAM is n8n's (about 600 MB)
for as long as the extension is on: the price of "warm".

### Blocks of a service (built 2026-11-20, BUGS #110: n8n's nodes)

The owner: "os blocos do n8n como blocos do Orkestri: instalou, liga o núcleo e daí você monta dentro do próprio
Orkestri, não como janela de navegador". A package unlocks a card kind `serviceBlock` for one of its services:

```json
"contributes": { "cards": [{ "id": "block", "kind": "serviceBlock", "service": "n8n" }] }
```

- **The card** (`cards/service_block.rs`, `blocks.rs`): `{ service, type, version, name, parameters, credentials,
  inputs, workflow, output }`; it holds only its own state. Blocks link to each other as notebook cells do
  (`cellConnections`, A feeding B; `inputs` says which output of A and which input of B when it is not output 0 and
  the inputs in the order the sources stand left to right). A chain of linked blocks is one item of the service: n8n,
  a workflow. Run (the header, the tool bar) sends the chain to the service, which makes it once and updates it in
  place afterwards (its id kept in the blocks: running again never makes another), then runs it; each block keeps its
  node's last run (status, items, time, error). A change in a block's form is kept and the chain synced at once.
- **The palette** is the service's own catalogue, asked once per start of the service and kept in memory (n8n: its
  `/types/nodes.json`, kept on disk per n8n version): the canvas menu's Adicionar › "Blocos do <service>" (Buscar
  bloco…, the common blocks, each category with Mais…), and Buscar bloco… opens a search over all of them by name.
- **The form** is made from the node's description, n8n's node properties: `string`, `number`, `boolean`, `options`,
  `multiOptions`, `dateTime`, `json` and code (a text area: `typeOptions.editor` or `rows`) as fields, `notice` as
  text, each shown only where its `displayOptions` (`show`, `hide`, `@version`, `/name`, `_cnd`) let it; anything
  else (collections, fixedCollections, filters, assignments, resource mappers) as JSON text kept only once it parses;
  an expression (`={{ … }}`) stays text whatever the type. A text field is kept when it lets the keyboard go.
- **Credentials**: the types the node takes (its `credentials` as their displayOptions say; HTTP Request's from its
  authentication parameters): one of the service's credentials of that type, a new one made in the block (its fields
  from the credential type's description), or, for OAuth, the service's own credentials page, once.
- **The controller's ops** (here n8n's `launch.js`, over the bridge): `types [search]` (`[{ type, name, category,
  version, trigger }]`), `type <type>` (the description: `properties`, `credentials`, `outputs`, `defaults`),
  `credentials [type]`, `credential-type <type>` (`{ name, oauth, properties }`), `credential-new <type> <name>
  <JSON>`, `sync <chain JSON>` (`{ workflow, name, blocks: [{ id, name, type, version, parameters, credentials, x, y
  }], links: [{ from, to, output, input }] }` → `{ workflow }`), `flow <workflow>` (`{ execution, status, error,
  nodes: { <name>: { count, items, error, ms } } }`), `export <workflow>` (the chain of an existing one, for Montar
  como blocos). An item card whose `item` JSON says `"blocks": true` offers Montar como blocos.
- **Agents**: the core lists a linked block as `Linked: <block> (block: <its chain>)` and reaches every block of the
  chain by name; `orkestri code "<block>" read | params | set | name | credential | add | link | unlink | run |
  types` are Orkestri's (they change cards), the service answering what they need; on the service's card or an item
  card, `block <type> [name]` and `blocks` make blocks linked to the asking terminal.
- **Light**: nothing is asked of the service while no block is painted; the catalogue and each node's description
  once per start of the service; a block's credentials list when its form is shown.

Measured (n8n 2.48.6, this machine, 2026-11-20, on a desktop of its own): the catalogue (453 node types) 400 ms the
first time (n8n's file read and kept), then 2 ms; a block added by an agent 31-36 ms; a chain of Manual Trigger →
HTTP Request → Code → Edit Fields built from a linked terminal and run 2.8 s (its workflow made, then run: each
block 4-56 ms), run again after its Code was changed in the card: the same workflow updated (2 workflows in n8n before
and after), each block showing its new output.

Limits, decided: a block's name is changed by an agent (`name`), not in its card; nested parameters are JSON text;
n8n's AI sub-nodes (language models, tools: outputs that are not `main`) are not offered, they belong to a cluster a
chain cannot hold; Switch's outputs are its parameters' (`link … <output>`); a run waits 24 s for its execution
(agents up to 40 s, the core's limit), a longer one shows in the blocks at its next run; a chain split in two keeps
its workflow in the first part, the other part making a new one at its first run; an old workflow two chains leave
behind stays in n8n.

### Proposal: the rest of the native way (decisions taken, questions for the owner)

Decided this round: the core is the package's service (one process per Orkestri while its extension is on), cards talk
to it only through its controller, and Orkestri draws one generic item card (lines, buttons, a page to open) so no
workflow logic lives in Orkestri. Next steps, in order of value:

1. **Agents make item cards**: `orkestri code "n8n" card <workflow>` places a workflow card beside the asking terminal,
   linked to it (as `orkestri cell new` does). (Blocks, BUGS #110, built: `block`, `blocks`.)
2. **Item cards wired to each other**: linking two workflow cards makes one call the other (an Execute Workflow node
   written into the first). (Blocks now build a workflow on the canvas without the editor, BUGS #110.)
3. **Live state**: the service pushes changes over the bridge (an execution started by a trigger) instead of the 5 s
   read.
4. **Run with input from the card**: a JSON field under Executar for a workflow that starts with a Webhook.
5. **A lighter core**: n8n stays a Node.js server of 600 MB; nothing smaller runs n8n's workflows. A native engine of
   our own would lose n8n's 400+ integrations, so it is not proposed.

Questions for the owner: should a service start with Orkestri always (today) or only the first time one of its cards
or agents needs it in a session (saves 600 MB when n8n goes unused)? Should Parar be a switch kept between sessions?
Which actions belong on a workflow card besides Executar and Publicar (duplicate, open the last execution, see its
output)?

## A page per card: draw.io (built 2026-11-20, BUGS #117)

The owner: "uma extensão do draw.io para abrir no Orkestri também, e o terminal poder desenhar nele também".
`orkestri.drawio` (`extensions-samples/orkestri.drawio`, its README has the details) is a local web app like n8n's, with
what a web app whose page belongs to one card needs:

```json
"apps": [{ "id": "drawio", "name": "draw.io", "icon": "waypoints",
  "download": { "url": "https://github.com/jgraph/drawio/releases/download/v32.7.4/draw.war", "sha256": "caf78463…be42f", "size": 51194251, "version": "32.7.4" },
  "command": "${extensionPath}/drawio.exe", "args": ["serve", "${port}", "${token}", "${appPath}", "${dataPath}", "${extensionPath}/page"],
  "port": "auto", "health": "/orkestri/health", "path": "/orkestri/open?t=${token}&card=${card}&folder=${folder}&theme=${theme}",
  "controller": { "command": "${extensionPath}/drawio.exe", "args": ["op"] } }]
```

- **A page per card** (app 0.1.12, `extensions::page_url`): a web app whose `path` names `${card}` gives each card a
  page of its own. Orkestri fills `${card}` (the card's id, which its controller gets as `ORKESTRI_CARD`), `${folder}`
  (the card's workspace's folder, BUGS #93, the profile's home without one; percent-encoded) and `${theme}` (`light` or
  `dark`, the app's theme as the card opens). Abrir and the Adicionar row make a new card each time (an app without
  `${card}` brings back the card already showing it, as n8n's); when the program starts again for the cards already on
  a canvas (Orkestri's start), each loads its own address. One program still serves all of them, started with the
  first card and ended with the last. Turn the token into a cookie and redirect to an address without it (n8n's and
  draw.io's programs do): the card's bar shows its address.
- **`.war`** (app 0.1.12): a `download` ending in `.war` is unpacked as a zip; draw.io releases its static web app only
  as `draw.war` (49 MB, 128 MB unpacked).
- **What the person gets**: Adicionar › draw.io makes a card with a blank diagram whose file is a free name in the
  workspace's folder (`Diagrama.drawio`, `Diagrama 2.drawio`…), written at its first change, then at every change
  (draw.io's embed mode with autosave, no Save or Exit button); `.drawio`, `.dio`, `.xml`, and draw.io's PNG and SVG
  (saved back in their format) open in it. The card keeps its file across restarts (`<dataPath>\cards\<card>.txt`).
  It is a portal card: the mouse only once selected (BUGS #85), zoomed with the canvas, linked like any portal, a tab
  of the simple view; draw.io in the app's language and theme.
- **The program** (`drawio.exe`, Rust, no dependency, its source in the package): serves draw.io's files and the card's
  page on 127.0.0.1 (another `Host` or `Origin` refused, the API behind the cookie), every page with
  `Content-Security-Policy: default-src 'self' data: blob:` and draw.io in stealth mode, so nothing reaches outside this
  computer. The page holds draw.io in a frame (embed mode, `proto=json`), gets the editor through draw.io's plugin
  entry (`Draw.loadPlugin`, from the `js/PostConfig.js` the program serves in place of draw.io's) and waits at the
  program for the agents' ops (a long poll, 20 s each).
- **Agents** (`AGENTS.md`): a linked terminal runs `orkestri code "draw.io" <op>`, its controller the same program run
  per op: `cells` (a line per shape or arrow), `add <JSON or file>` (shapes, text, arrows; one undo step), `delete`,
  `clear`, `read` (the XML), `load <file or XML>`, `mermaid`, `csv` (draw.io's own converters), `export png|svg|pdf
  <file>` (PNG and SVG reopen in draw.io; the PDF is the diagram's picture: draw.io makes vector PDFs only with an export
  server), `open <file>`, `save [file]`. The controller resolves the agent's paths (`ORKESTRI_CWD`), reads the files it
  is given (a command line holds 32 K characters) and writes the exports; a card that is not shown answers that it is
  not (its page is closed with it).

Measured (draw.io 32.7.4, app 0.1.12 test build, on a desktop of its own, 2026-11-20): installed from the signed index
in 6.7 s from the consent (download, sha256, unpack; one progress line, "Baixando draw.io… 42 / 49 MB"); Adicionar to
the page asking for its file 1.7 s; from a linked PowerShell terminal `load` of a 3-cell diagram 128-212 ms, `add` of 3
cells 147-173 ms, `cells` 109-195 ms, `export png` 127-493 ms (12 KB), `export pdf` 548 ms, `save` 103 ms, `mermaid` 342
ms, `csv` 356 ms; the file reopened after Orkestri started again; deleting the last card ended the program. RAM of a
card with a diagram: the page's renderer 211 MB working set (180 MB private), the program 5 MB (1 MB private); WebView2's
shared processes (browser, GPU, network, about 175 MB private) start with the first portal of any kind. The package is
147 KB.

## SSH (built 2026-11-26, a native card since 2.0.0)

The owner: "extensão para ssh, tipo mostrar pc ou conectar pc remoto e o terminal conseguir usar esse bloco pra mexer".
1.0.0 was a service with item cards, as n8n's: a local web server (`ssh-panel serve`) whose page the SSH card showed in
a portal, plus "Computador remoto" item cards, and only hosts of `~/.ssh/config` or added in that page. The owner's
verdict on it: "n faz sentido extensoes que abrem localhost, e n tem interface rolando aqui mesmo do orkestri sabe? e
ssh tinha q ter como colocar um endereço algo pra conectar em um pc externo". So 2.0.0 is "An extension that unlocks a
built-in card" (below): Orkestri draws the card in egui, in its own look (`crates/app/src/cards/ssh.rs`), and the
package brings only the controller that runs Windows' own OpenSSH client (`System32\OpenSSH\ssh.exe`, `scp.exe`). No
HTTP server, no page, no `localhost` permission.

```json
"kinds": ["app"], "permissions": ["process", "network", "files"], "minAppVersion": "0.1.70",
"contributes": { "cards": [{ "id": "ssh", "kind": "ssh", "path": "bin",
                             "controller": { "command": "${appPath}/ssh-panel.exe", "args": ["stdio"] } }] }
```

- **The kind** `ssh` (`ork_ext::CARDS`, `modules::UNLOCKED` as the module `ssh`, glyph `server`): in the canvas's
  Adicionar and the simple view's "+" while the extension is on; else a card of it shows "Extensão não instalada ou
  desligada" with Abrir a Loja. `path` is `bin/`, the folder holding `ssh-panel.exe` (the checker's "a folder of the
  package"); `extensions::prepare_apps` hands it over (`cards::ssh::prepared`), and disabling, updating or
  uninstalling the extension ends the controller (`cards::ssh::stop`, `follow`).
- **One computer per card**, fields `{ name, alias, host, user, port, key }`: a host of `~/.ssh/config` by its name
  (`alias`: ssh reads the rest there) or an address. New (or Editar), the card is a form: Endereço (`user@host`,
  `host`, `host:port`, `[v6]:port`; what it says wins over the fields), Usuário, Porta (22), Chave (a path, Procurar…
  the system's file box, the person's `~/.ssh/id_ed25519` by default when it exists), and the config's hosts as chips
  (a typed config name is that host too: its user, port and key are the config's). Conectar sends the draft to the
  controller's `probe`; an answer (online, no key login, changed host key) keeps the connection, made whole by the
  controller (`~` of the key the person's folder), in the card; offline or an invalid address stays in the form with
  the reason.
- **Connected**: the header has the name and a dot (green online, amber no key login, red changed key or offline);
  the address; the state line (`Online · 245 ms`); system, kernel, uptime, load, memory and disk (the two with a bar);
  and Abrir terminal, Testar, Editar. The state is the 1.0.0 POSIX probe (one ssh call, `ConnectTimeout=5`), read on a
  thread, never on the frame, kept 15 s and read again only while the card is painted (`request_repaint_after`).
- **Abrir terminal**: a normal Orkestri terminal card beside it, under the cards already there
  (`cards::create_beside`, the `@` menu's "Criar …" generalised), named `ssh <name>`, whose command is
  `C:\Windows\System32\OpenSSH\ssh.exe -t -p <port> -i "<key>" <user>@<host>` (`… -t <alias>` for a config host),
  linked to the SSH card. Windows' own ssh.exe by its path, not `ssh`: measured, a terminal's PATH found Git's
  `usr\bin\ssh.exe` first, which reads `~/.ssh` under the profile Orkestri gives its programs (HOME), so it knew
  neither the config nor the host key the card had just accepted and asked about it.
- **Key login only**: every controller call has `BatchMode=yes`; nothing asks for or keeps a password. A computer that
  refuses shows, in the card, how to make a key and hand its public part over (`ssh-keygen -t ed25519 -f "<key>"`,
  then `type "<key>.pub" | ssh … "mkdir -p ~/.ssh && cat >> ~/.ssh/authorized_keys"`, with the person's real folder)
  and Copiar comandos; a new host key is added (`StrictHostKeyChecking=accept-new`), a changed one refused with its
  `ssh-keygen -R`.
- **The controller** (`ssh-panel stdio`, kept alive while the extension is on and a card needs it, JSON lines, each op
  on its own thread): `config` (the config's hosts and the default key), `probe <conn> <lang>` (the connection made
  whole, name, address, state, its line, the table, the hint), `info`, `run`, `put`, `get`. It reads `~/.ssh` from the
  person's own profile folder (Windows' known folder), not the profile Orkestri gives its programs; no console windows
  (CREATE_NO_WINDOW for ssh, the job of `ork_ext::keep` for its tree).
- **Agents** (`AGENTS.md`): the card links as an `app` (`kind_of` in facade.rs), so `orkestri list` shows
  `<name> (app)` and `orkestri code "<card>" run "<command>"` (stdout, then stderr, the last 200 lines, `exit <code>`;
  stopped at 25 s), `put <local> <remote>`, `get <remote> <local>` (scp; local paths from the agent's `ORKESTRI_CWD`)
  and `info` reach it: `desktop_host` `code_op` sends them to `cards::ssh::agent` with the card's connection.

Measured (this machine, 2026-11-26, the owner's WSL host on 127.0.0.1:2222): a probe 275-610 ms, `run "uname -a"`
about 300 ms from the controller; `ssh-panel.exe` 330 KB. End to end (fresh profile, a local index): Disponíveis › SSH ›
Instalar (asked: programs, internet, files; unsigned) › Adicionar › SSH › the form with the default key and the
config's `docker-wsl` chip › typed `root@127.0.0.1`, Porta 2222, Chave `~/.ssh/docker_wsl` › Conectar (online,
Ubuntu, kernel, uptime, load, memory and disk with bars) › Abrir terminal (the remote prompt `root@…:~#`) › from a
linked PowerShell terminal `orkestri list` → `Linked: root@127.0.0.1:2222 (app)`, `run` (stdout, stderr, `exit 3`),
`put` / `get` of a file, `info`; Editar › the `docker-wsl` chip › Conectar (the same computer by the config, `orkestri
code "docker-wsl" run "uname -a"`); `nobody@127.0.0.1:2222` › the amber dot and the key hint, `run` refused with "it
takes no key login"; the extension disabled › the placeholder, `orkestri code` refused, no `ssh-panel` left; enabled ›
the card back; uninstalled › its folder gone.

## Docker (built 2026-11-26, 2.0.0 a native card)

The owner: "extensão para docker, você baixa e cria um bloco que dá pra ver os dockers e tudo de importante que dá pra
fazer". 1.0.0 was a service with an item card (n8n's way): a localhost web server of the package's shown in a portal,
plus a "Container do Docker" item card. The owner's verdict on it: "n faz sentido extensões que abrem localhost, e n tem
interface rolando aqui mesmo do orkestri sabe? ... melhora esse docker ai, pq n gosto q seja localhost". 2.0.0 is "An
extension that unlocks a built-in card" instead: the card is Orkestri's own egui code in the app's look
(`crates/app/src/cards/docker.rs`), `orkestri.docker` unlocks it and brings only what it talks to. No HTTP server, no
page, no `localhost` permission; the item card is gone (the native card covers it).

```json
"kinds": ["app"], "permissions": ["process"], "minAppVersion": "0.1.70",
"contributes": { "cards": [{ "id": "docker", "kind": "docker",
  "controller": { "command": "${extensionPath}/docker-panel.exe", "args": ["stdio"] } }] }
```

- **The kind** `docker` (`ork_ext::CARDS`, `modules::UNLOCKED` as module `docker`, glyph `box`): `{ id, kind,
  controller }`, no `path` (its program sits at the package's root, `${extensionPath}`; `path` stays optional) and no
  download. The registry's checker needs `docker` in its `CARDS` too. Fields `{ name }`, 860 × 560. Adicionar ›
  Docker on the canvas and the simple view's "+" while the extension is installed and enabled; a card of it otherwise
  shows "Extensão não instalada ou desligada" (that text is now generic: it said Jupyter for every unlocked kind) and
  Abrir a Loja.
- **The controller** (`docker-panel.exe stdio`, Rust with `serde_json` only, its source in `controller/`): one for every
  Docker card and the agents, started at the first op through `ork_ext::controller` + `keep` (its tree in a job object,
  no console window), ended when the extension is disabled, uninstalled or another version unlocks the kind
  (`cards::docker::follow`, called by `modules::follow` each frame). JSON lines both ways, each op on its own thread.
  Card ops answer JSON: `engine` (`{ ok, version | error, desktop }`), `containers` (`docker inspect` of `ps -aq`, with
  `stats --no-stream` read meanwhile: name, id, image, state, health, exit code, seconds since start or stop, ports
  `{ host, to }`, compose project and service, CPU, memory; sorted by project), `image-list`, `df`; actions `start`,
  `stop`, `restart`, `remove`, `logs <c> [n]`, `prune-images`, `project <start|stop|restart> <project>` (by the
  `com.docker.compose.project` label, no compose file needed), `desktop` (Docker Desktop through Explorer). Kept from
  1.0.0: every `docker` gets the person's own profile as `USERPROFILE` and `HOME` (Orkestri gives its programs its
  profile's home, where docker found none of the person's contexts: here `wsl`, an engine over ssh), a time limit, and
  a name starting with `-` is refused.
- **The card**: header with the name and the engine (a dot, `Engine 29.9.1` or "não está rodando"), refresh and close;
  tabs Contêineres / Imagens / Disco. Containers grouped by project (a header folds; start, stop, restart all), each row
  a state dot, name, image, state in words ("Rodando há 3 h · saudável", "Parado há 10 min (código 137)"), port chips
  (a click opens `http://localhost:<port>` in the system browser: the container's own port), CPU and memory, and play
  or stop, restart, logs, remove (a stopped one; a second press within 4 s confirms). Logs open under the row (the last
  200 lines, monospace, scrolled to the end, read again on demand). Images newest first (docker's order of images made
  at once changes between reads), ages in Portuguese; Limpar imagens soltas. Disco is `docker system df`. The last
  action's answer shows at the foot for 10 s. It reads the engine and its tab every 3 s on a thread, only while drawn.
- **Agents**: a terminal linked to the card sees it as `Docker (app)` (`facade::kind_of`) and drives it with `orkestri
  code "Docker" ps | logs <c> [n] | start|stop|restart <c> | exec <c> <cmd…> | images | stats` (`desktop_host`
  `code_op` → `cards::docker::agent`, which passes on only those; removing is the person's). With the extension off it
  answers "The Docker card needs the Docker extension: install or enable it in the store (Loja)".

Measured end to end (a dev build on a fresh profile, a local index, Docker 29.9.1 over ssh to WSL): Disponíveis ›
Docker 2.0.0 › Instalar (asked: programs only) › Adicionar › Docker: the containers by project with CPU and memory in
about 3 s; on a throwaway container stop, start, restart, logs, remove (twice); a throwaway project (one container with
the compose label) stopped and restarted from its header; Imagens and Disco; Orkestri restarted: the card back and its
controller started again; from a linked PowerShell terminal `ps`, `logs <c> 3`, `stop`, `exec <c> cat
/etc/alpine-release` → `3.24.4`, `stats`, `remove` refused; the extension disabled: the placeholder, no
`docker-panel.exe` left, `ps` refused in one line. The program is 296 KB.

## Native windows in a card (built 2026-11-19, BUGS item 59)

The owner's request: VSCodium (the MIT build of VS Code) living inside Orkestri, no server. `orkestri.vscodium` is a
window app:

```json
"apps": [{ "id": "vscodium", "name": "VSCodium", "icon": "code", "window": true,
  "download": { "url": "https://github.com/VSCodium/vscodium/releases/download/1.143.17232/VSCodium-win32-x64-1.143.17232.zip",
                "sha256": "a1090868…53c1d", "size": 231406156, "version": "1.143.17232" },
  "command": "${appPath}/VSCodium.exe", "args": ["--disable-features=CalculateNativeWinOcclusion", "--extensions-dir", "${dataPath}/extensions", "${folder}"],
  "env": { "VSCODE_PORTABLE": "${instancePath}" }, "defaults": "defaults", "openFolder": ["--reuse-window", "${folder}"], "controller": "bridge",
  "setup": [{ "command": "${appPath}/VSCodium.exe",
              "args": ["${appPath}/resources/app/out/cli.js", "--extensions-dir", "${dataPath}/extensions", "--install-extension", "${extensionPath}/bridge.vsix", "--force"],
              "env": { "ELECTRON_RUN_AS_NODE": "1", "VSCODE_PORTABLE": "${dataPath}" } }] }]
```

- **Prepared when installed** (BUGS #65, `ork_ext::prepare`): installing or enabling the extension downloads the program
  and runs its `setup` commands at once, on a thread, the store showing "Baixando VSCodium… 120 / 221 MB", then
  "Preparando VSCodium: passo 1 de 1…", or why it failed; the first card then opens in about a second. `setup` is a list
  of `{ command, args, env }` (`${extensionPath}`, `${dataPath}`, `${appPath}`), each run with no console window and
  required to succeed, recorded in `<dataPath>\.setup-<app>` (the steps done so far; run again only when the steps, the
  program or the extension's version change). VSCodium's installs the bridge (below) with its own command line,
  headless (`ELECTRON_RUN_AS_NODE`: no window). The whole lifecycle: "Installing means ready", under "In the app".

- **The program**: `ork_ext::fetch` downloads the pinned zip once (curl, https only, `--max-filesize` the pinned size;
  the card shows the bytes so far), checks size and sha256 (the release's own `.sha256` file says the same), unpacks it
  with bsdtar into `<profile>\apps\<app id>\<version>` and marks the folder with the sha256 (a folder of the same name
  without that mark is not trusted). The extension package holds no VSCodium file (16 KB: manifest, README, icon, the
  agents' manual, first settings, the bridge).
- **One program per card** (BUGS #67): `start` with the card's id gives that start its own folder, `${instancePath}` =
  `<dataPath>\instances\<card>`. VSCodium's portable mode points there (`VSCODE_PORTABLE`, which VS Code prefers over
  `--user-data-dir`): its `user-data` (settings, history, its single-instance pipe, which VS Code names after it) and
  `argv.json` are the card's, so two cards are two programs; the extensions folder is shared
  (`--extensions-dir ${dataPath}\extensions`). The profile's home and AppData are the process's too, so it never meets
  another VS Code or VSCodium. `defaults/` seeds the card's folder once: native title bar (stripped by the card) with no
  custom title row (`window.customTitleBarVisibility: never`), the menu folded into the activity bar
  (`window.menuStyle: custom`, `menuBarVisibility: compact`), no command center or layout buttons, dialogs and file
  pickers inside its window, folders and files opened in the same window, no welcome page or tips, no update or
  extension update checks, no telemetry, no workspace trust banner (Restricted Mode still shows in the status bar).
- **The card** (`cards/app_window.rs`, kind `appWindow` `{ app: "<extension>/<app>", name, folder? }`): the app's glyph
  and name in the header; the body says Baixando (with a bar), Iniciando, the failure (Tentar de novo) or "não está
  aberto" (Abrir), then is the window. Tools: its folder and Mudar pasta (BUGS #93, "Rule: an editor opens the
  workspace's folder": through `openFolder`, a second `VSCodium.exe --reuse-window <folder>` in the same job hands it to
  the running one) and Fechar.
  Closing the card, the extension's Parar, disabling or uninstalling it, or Orkestri ending in any way ends the whole
  tree (the job object). Abrir in the store opens a card of that app not open yet, or makes a new one.
- **The window** (`native_window.rs`): a WinEvent hook on the program's process catches each framed top-level window as
  it is created and moves it below and to the right of every screen with no taskbar button before the program first
  shows it (measured: created at its own place hidden, parked in 110–145 ms, first shown already off screen); the first
  one shown is the main window: caption, frame and system menu stripped (`WS_POPUP`, `WS_EX_TOOLWINDOW`), then kept over
  the card's body in physical pixels of Orkestri's client area, right above Orkestri's window (under whatever window is
  directly above it, Orkestri's own dialogs included), cut by a window region computed exactly as the portal's page
  (`webview.rs` `uncovered` + `place`: the canvas's clip, every egui shape a quarter opaque or more over it, rounded
  bottom corners), hidden when its card is not painted (another workspace or floor, panned away), the canvas is tilted,
  `isUnloaded`, the extension is off, or Orkestri is minimised; a dialog's backdrop leaves it an empty region. The
  program putting its frame back or maximising itself is undone.
- **The mouse only once the card is selected** (BUGS #85, as a portal's page; BUGS #89): until its card is selected a
  window of Orkestri's own lies over the program's window (`native_window::catcher`: a popup of the window's thread with
  no surface, `WS_EX_NOREDIRECTIONBITMAP`, so nothing of it is seen; never activated; the same place and region), and
  takes the mouse: what it gets goes to egui as Orkestri's own pointer events (an egui plugin, `Catch`), so hover, the
  wheel and the first click reach the canvas: the click selects the card, the wheel follows the canvas's rule for a
  card's body (it scrolls the card's own content, so over an inactive window nothing moves, the program's scroll
  included; over the header it pans). Selected, the catcher is hidden and the program takes the mouse; deselected (a
  click on the canvas or another card), it comes back. With Geral › "Focar ao passar o cursor" (focusNodeOnHover) the
  canvas selects the card on hover, so the program takes the mouse as the pointer reaches it. The program's window
  itself is never changed for this: #85 first made it layered and transparent to hit tests, and the owner's Alacritty
  card stayed blank (BUGS #89, `docs/owner-reports/87-packages-first-open.png`) while WezTerm, drawn through ANGLE on
  Direct3D, showed its prompt: a window drawn with OpenGL (WGL) or a DXGI flip swap chain shows nothing once layered.
  (Not seen on the test desktop: Windows composes no picture of a desktop that is not shown, PrintWindow captures no
  OpenGL there and Windows.Graphics.Capture gives the window a size of 0×0.) Measured there with Alacritty, WezTerm,
  Zed and VSCodium: `WindowFromPoint` in the card's body gives the catcher (Orkestri) while the card is not selected,
  a click posted to it selects the card and the program is hit from then on, a click on the canvas brings the catcher
  back; a wheel on it moves nothing; none of the four windows is layered; Zed and VSCodium draw (PrintWindow). The
  card says it with `native_window::Want { input }` (`card.selected`); a pane of the simple view passes its own.
  ponytail: over the catcher the pointer is the arrow.
- **Cut to its card for real** (BUGS #69): the window's system backdrop is switched off
  (`DWMWA_SYSTEMBACKDROP_TYPE` = none) whenever its region is set. Windows 11 paints that backdrop (#202020 in dark mode)
  over the window's whole rectangle and the window region does not cut it, only VSCodium's own picture: the owner saw a
  dark plate the size of the card over the sidebar and past the app's edge (`docs/owner-reports/69-…png`; PrintWindow
  shows the same plate outside the region in VS Code's dark and light themes; with the backdrop off it is gone). Its
  place reaches the window's thread as the frame that paints the card is presented (`webview::at_present`, as the
  portals), so card and window move in the same frame; Orkestri's own window moving or being resized wakes the threads
  from a subclass of it (measured: the window has followed by the time the move returns, 0.0–0.1 ms; before, 20–25 ms
  later, at Orkestri's next frame); minimised, it is hidden in 34 ms. Another framed window of the program (File › New
  Window, an editor moved to a new window) is parked off screen as it is made, like the first, and closed as soon as it
  shows (BUGS #67: a window stays in its card or nowhere).
- **The bridge** (BUGS #66/#67, `app_bridge.rs` + `bridge/` of the extension, packed as `bridge.vsix`): Orkestri listens
  on one 127.0.0.1 port; each card's program gets `ORKESTRI_BRIDGE=<port>:<token>` (a new token per start), and the
  bridge extension inside it connects and says the token, which names the card; a stranger's connection is dropped.
  Then one JSON line each way, `{ id, op, args, cwd }` → `{ id, ok, text | error }`: the oldest live connection of a
  card answers (a refused window's bridge connects too, then goes). Ops: `zoom`, and what agents ask. It is VSCodium's
  controller (1.2.0, BUGS #94: `"controller": "bridge"`): each op's arguments are checked by the bridge (`Usage: read`),
  and a relative path is from `cwd`, the agent's folder; Orkestri only passes them on.
- **Its content follows the canvas** (BUGS #66): the window already takes the card's size in physical pixels; its
  content is scaled with VS Code's own zoom, `window.zoomLevel` = log₁.₂(Orkestri's scale × canvas zoom ÷ the monitor's
  scale), clamped to −2…8, set by the bridge in the card's settings (each card has its own). Sent when it
  changes or a bridge connects, one at a time and the last value last (a zoom gesture writes a few times, not every
  frame). Measured: 70 % → −4.18 at Orkestri scale 1 on a 150 % monitor before the floor below.
- **A readable floor** (BUGS #69, `app_bridge::FLOOR`): the content never goes below zoom level −2 (69 % of the
  monitor's scale; VS Code's own floor, −8, was unreadable). Below it the content keeps its size and the window still
  fills the card: the program shows less (BUGS #96). Until BUGS #96 the window kept the floor's layout instead, larger
  than the card and cut to it; the owner then saw Warp's prompt, at the bottom of its window, cut away (a black
  shell) and the window's own frame drawn round the card. Measured at 150 %, canvas 40 %: VSCodium, Zed, WezTerm,
  Alacritty and Warp each a 540×360 window over a 540×360 body.
  **The whole content follows the zoom, not only its text** (owner request 2026-11-20, BUGS #104, "a janela do Warp
  fica gigante quando dá zoom out"): the window was the card's size (measured with Warp at 60 % down to 25 %: 810×533
  down to 338×222 over the same body, its region the body; a program's minimum size, Warp's 480×192, does not hold a
  window stripped to a popup, `native_window` test `a_window_is_caught_placed_and_hidden`), but Warp's tab bar, buttons
  and prompt chips do not follow its font size, the one size Orkestri wrote: zoomed out, a card a quarter of its size
  held Warp's chrome at full size, overlapping. A program whose UI has a zoom of its own is zoomed by it: VSCodium's
  `window.zoomLevel`, Warp's `appearance.window.zoom_level` (manifest `zoom.percent`, below), Zed's UI font. Measured
  with Warp 1.1.1: canvas 25 % → `zoom_level = 69` (the floor), 85 % → 85, the chrome in proportion to the card.
- **No frame of Windows' round it** (BUGS #96): with the region, every program's window gets square corners
  (`DWMWA_WINDOW_CORNER_PREFERENCE` = `DWMWCP_DONOTROUND`), no border colour (`DWMWA_BORDER_COLOR` =
  `DWMWA_COLOR_NONE`) and no non-client rendering (`DWMWA_NCRENDERING_POLICY` = `DWMNCRP_DISABLED`, its shadow): Warp
  asks Windows 11 for round corners (`DWMWCP_ROUND`), whose border and shadow were drawn round the whole window,
  outside the card. Read back on Warp's window: the corner preference is square. (The test desktop is not composed, so
  the frame itself was not seen there.)
- **Agents drive it** (BUGS #66): a terminal linked to the card (or to a group holding it) sees it in `orkestri list` as
  `Linked: VSCodium (app)` (two cards: `VSCodium`, `VSCodium (2)`), and runs `orkestri code "<card>" <op>`:
  `open path[:line[:column]]` (a relative path from the terminal's folder), `editors` (`*` the active tab, `(unsaved)`),
  `read` (`path:line:column` of the cursor, then the selection or the whole file, 100 000 characters at most),
  `problems` (`path:line:column severity message (source)`), `run <command id> [args]` (each argument JSON when it
  parses). The core resolves the name among the caller's links (`codeOp`, as `portalOp`), the window's side asks the
  bridge (30 s at most). Measured end to end from a PowerShell terminal: `open README.md:3:2` → `opened …README.md:3:2`;
  `editors` → `* …README.md` in 37 ms; `read` → the path and the file; `problems` → `…broken.json:1:9 error Trailing
  comma (json)`; `run workbench.action.files.newUntitledFile` → `done`, then `editors` lists `* Untitled-1`; an unknown
  command, an unlinked card and a missing path answer one error line each. The first `open` of a JSON file in a card
  just started took over 10 s (VS Code starting its JSON support).

### Choosing the method (measured, not assumed)

A probe (a host window off screen playing Orkestri, VSCodium 1.143.17232 portable) and then the app itself. VSCodium's
main process suspended with `NtSuspendProcess`; each call timed with a 3 s watchdog:

| Call on VSCodium's window while it is hung | (a) child, `SetParent` | (b) owned top-level | (b) unowned top-level |
| --- | --- | --- | --- |
| input queues attached (`SetFocus` on it from the host's thread succeeds) | yes | yes | **no** |
| `ShowWindowAsync` | 7 µs | 7 µs | 7 µs |
| `SetWindowPos` + `SWP_ASYNCWINDOWPOS` (move, resize) | blocks | blocks | **10 µs** |
| `SetWindowRgn`, `SetWindowLong` (style) | blocks | blocks | blocks |
| `SetWindowPos` without async | blocks | blocks | blocks |
| moving the host's own window below / around it | 150 µs | blocks (z-order) | 600 µs |

An owner or a parent in another thread attaches the input queues, and then even the "async" move waits for the hung
program (a real hang would also freeze Orkestri's keyboard and mouse). Chosen: **(b) unowned**, with every call on the
program's window made on a thread of its own per window (`native_window::Host`), so the two that still wait (region,
style) never touch Orkestri's thread. Measured in the app with VSCodium suspended: dragging the card, zooming and
screenshots answered in normal time (drag 0.34 s for 10 frames, a click 0.07 s), `SendMessageTimeout(WM_NULL)` to
Orkestri 22 ms, `IsHungAppWindow` false after 6 s; the window stayed where it was and caught up with the card as soon
as VSCodium was resumed.

What else was measured (off screen, so input is posted to its window: `tools/native.py`):

- **Keyboard**: typing (WM_CHAR) into a new file, Ctrl+N, Ctrl+P (Quick Open), Ctrl+Shift+P (Command Palette) all
  work: it is VSCodium's own window with its own input queue, so its shortcuts, caret and IME are VSCodium's (IME not
  exercised: it needs real keyboard input). Orkestri's shortcuts do not fire while VSCodium has the focus; a press on the
  canvas gives the focus back to Orkestri, and VSCodium is raised back above it within a frame.
- **Mouse**: its own window takes its presses (a posted click on README.md in its Explorer opened the file); a real
  press activates it as any app; where the region cuts the window (Orkestri's menus over the card) the pointer is
  Orkestri's.
- **Its menus and dialogs**: its popups are its own top-level windows, owned by its window: above it and above
  Orkestri, not cut by the card. A native dialog of a window off screen is moved by Windows onto a screen (seen: a
  Save As in a test run), hence the in-window dialogs of `defaults`.
- **Orkestri's popups**: a canvas menu and its submenu over the card are cut out of the window (30 region rects) and
  shown; a dialog's backdrop empties the region; the tilted floors view hides it.
- **DPI**: VSCodium is per-monitor aware and draws at the monitor's scale (150 % here) in the physical rect Orkestri
  gives it, so at the owner's 150 % and canvas zoom 1 it matches Orkestri's own scale; the canvas zoom resizes it, it
  cannot scale its content (VSCodium's own zoom does). Moving Orkestri across monitors sends it `WM_DPICHANGED` as a
  top-level window, unlike a child.
- **Timing and memory**: from Abrir to the window in the card 22 s on the first start (221 MB downloaded, 652 MB
  unpacked, started), 0.86 s once unpacked. Running with the working folder and one file open: 8 processes, 1080 MB
  working set summed (780 MB private; Orkestri itself 209 MB); a closed card leaves 0 VSCodium processes, and so does
  ending Orkestri.
- **End to end** (fresh profile, the published index): Disponíveis › VSCodium (signed by orkestri) › Instalar (asked:
  programs, internet, files) › Abrir VSCodium › progress › editor in the card › Abrir pasta (projeto-u1 in its
  Explorer) › Ctrl+P README.md › typed › Ctrl+S (the file on disk changed) › card moved and zoomed › Fechar (0
  processes left).
- `--disable-features=CalculateNativeWinOcclusion` keeps it drawing when Chromium would think it covered (off screen
  in a test run); `PrintWindow(PW_RENDERFULLCONTENT)` then captures it, which `tools/native.py shot` composes over the
  egui screenshot (egui's own shot does not hold other windows): cut by the window region, plus whatever DWM still
  draws outside it (item 69: cutting the capture by the region alone had hidden the backdrop plate).
- **Test runs with the program go on a desktop of their own** (`tools/desk.py`): started from `tools/shot.sh`, VSCodium
  took the person's foreground at start (seen twice: it inherits the right to from the shell that started the test).
  Measured there for item 69, VSCodium 1.143.17232 at 150 %, the card half under the sidebar, then past the right edge,
  a smaller window, minimised, another workspace: region cut at the canvas's edges each time, nothing drawn outside it.

Left: a refused second window is closed, not turned into a card; settings are per card (one changed in a card stays
there); a card's folder under `instances` stays when the card is deleted (its history), and so does the single-instance
`user-data` of 1.0.0; the person's own VS Code zoom (Ctrl+=) is overridden at the next canvas zoom. RAM, two cards
(README and a JSON file open): 10 processes, 1298 MB working set summed (873 MB private), and 9 processes, 1131 MB (754
MB private); closing a card ended its 9, ending Orkestri the rest.

### Zed (built 2026-11-19, BUGS #72)

`orkestri.zed` (`extensions-samples/orkestri.zed`, its README has the licences) is the same kind of window app, with
what the manifest gained for a program that is not VS Code:

- **`download` may be a list** (up to 4 files, the first names the version; `ork_ext::downloads`): Zed ships for
  Windows only as an Inno Setup installer (`Zed-x86_64.exe`, signed by Zed Industries; no zip exists), so the list pins
  it and [innounp](https://github.com/jrathlev/InnoUnpacker-Windows-GUI) 2.71.4 (GPL-3.0, at a fixed commit), and two
  `setup` steps unpack Zed's files with innounp into `<profile>\apps\zed\<version>\zed`. The installer never runs:
  run silently it would still register Zed in the person's apps (and take over an uninstall entry, the explorer
  menu package and a running Zed of theirs, `zed.iss`). An archive of the list is unpacked, any other file kept by its
  name; the store's progress counts all of their bytes. Measured: 63 MB fetched and unpacked in seconds here.
- **One Zed per card, stateless:** `--user-data-dir ${instancePath}` gives each card its settings, keymap, extensions
  and language servers, but Zed's single-instance lock on Windows is one mutex and one pipe per session
  (`Zed-Editor-Stable-Instance-Mutex`, crates/zed windows_only_instance.rs), so a second card, or the person's own Zed,
  would hand its paths to the first and quit. `ZED_STATELESS=1` skips that lock (and keeps Zed's database in memory: no
  reopened files at the next start; the defaults autosave on focus change and trust the folder, as the trust decision
  cannot be kept either). `${folder}` in an app's arguments is the card's folder (BUGS #93: the workspace's working
  folder unless its sub-bar chose another; the profile's home without one): Zed starts on it (with no path a stateless
  Zed would show its first-run page every time).
- **`zoom`** (`{ file, sizes }`, app_bridge.rs `plain`): the content follows the canvas by writing the font sizes into
  the card's settings file, which Zed reloads live: size × 1.2^level with the same readable floor (level −2); the
  window fills the card at every zoom (BUGS #96). A settings file the person filled with comments is left alone.
  Measured: canvas 60 % at 150 % → 11 / 10.5 and a 937×625 window over an 810×540 body; 100 % → 16 / 15, window = body.
- **Its controller** (1.1.0, BUGS #94: `controller.exe`, a 138 KB Rust program with no dependency, its source in the
  package's `controller/`; until 1.0.0 this was Orkestri's `openFile`): Zed offers nothing from outside a stateless
  instance (no pipe, no CLI to it, its extension API is WebAssembly with no editor access, ACP and MCP need a session
  the person starts), so `open` types into its file finder: the key the defaults bind to `file_finder::Toggle` (F24),
  the path (a relative one from `ORKESTRI_CWD`), Enter, posted to the card's window (`ORKESTRI_WINDOW`). gpui takes
  keys only while it thinks its window is active, so an inactive window is told it is (a posted WM_ACTIVATE, nothing
  is activated) and then that it is not. Measured end to end from a linked PowerShell terminal:
  `orkestri code "Zed" open projeto-u1/README.md:3` → `opened …README.md:3`, the file shown with the cursor on line 3;
  `editors` → "editors is not offered by this program: only open path[:line[:column]]". `read`, `editors`, `problems`
  and `run` are not possible with Zed 1.29.2 on Windows.
- **A fresh profile** (1.1.1): Zed 1.29 panics at start ("failed to determine LocalAppData directory") when
  `%USERPROFILE%\AppData\Local` is missing: it asks Windows for that known folder whatever `--user-data-dir` says, and
  Windows answers only for a folder that exists; Orkestri's profile home starts without it. The package's last setup
  step, `controller.exe prepare`, makes it (and `AppData\Roaming`) with Orkestri's environment, at each install,
  update or enable. A rule for any package: a program that needs a folder of the person's profile makes it itself.
  Since BUGS #102 Orkestri makes `AppData\Local`, `AppData\LocalLow` and `AppData\Roaming` in the profile's home before
  any program starts: without `AppData\Local`, NVIDIA's OpenGL/Vulkan driver walked all of C:\Program Files on a GPU
  program's window thread at its first start (Warp OSS answered nothing for more than 5 minutes; with it, 1 s).
- RAM, one card, a Markdown file open: one process, 174 MB working set (156 MB private), against 8 processes and
  1080 MB for a VSCodium card; the card closed or Orkestri ended, no Zed process is left.
- Tested on a desktop of its own (`tools/desk.py`). There no WinEvents are raised, so the window was caught by
  `find`, not parked as it was created; a window Zed opens itself (File › New Window) is handled by the same code as
  VSCodium's on the person's desktop, not exercised for Zed.

### WezTerm (built 2026-11-19, BUGS #78)

`orkestri.wezterm` (`extensions-samples/orkestri.wezterm`, MIT, from WezTerm's GitHub release):

```json
{ "id": "wezterm", "name": "WezTerm", "icon": "square-terminal", "window": true,
  "download": { "url": "https://github.com/wezterm/wezterm/releases/download/20240203-110809-5046fc22/WezTerm-windows-20240203-110809-5046fc22.zip",
                "sha256": "57e5d03b…", "size": 66162319, "version": "20240203", "strip": 1 },
  "command": "${appPath}/wezterm-gui.exe",
  "args": ["--config-file", "${instancePath}/card.lua", "start", "--always-new-process", "--cwd", "${folder}"],
  "defaults": "defaults", "zoom": { "file": "orkestri.json", "sizes": { "font_size": 12 } }, "kind": "terminal",
  "controller": { "command": "${extensionPath}/controller.exe",
                  "env": { "WEZTERM_UNIX_SOCKET": "${userProfile}/.local/share/wezterm/gui-sock-${pid}" } } }
```

- **`strip`** in a `download` (0 to 3, `ork_ext::install`, bsdtar `--strip-components`): drops the zip's top folder.
  WezTerm 20240203 dies at start (0xC0000409) when its program's path has 171 characters or more; the owner's profile
  path with the zip's own folder and a long version gave 172.
- **One WezTerm per card**: `--config-file` is the card's own `card.lua` (seeded from `defaults/`; `wezterm.lua` until
  1.1.0, whose cards keep it unused, since `defaults` never overwrite a file: no update check,
  `adjust_window_size_when_changing_font_size = false`, tab bar only with two tabs, no close prompt,
  `win32_system_backdrop = 'Disable'`), `start --always-new-process` keeps it from handing the window to another
  WezTerm. It never reads the person's `.wezterm.lua`.
- **Zoom**: `zoom.file` is JSON here (`orkestri.json`, `font_size`), which the Lua config reads and adds to
  `wezterm.add_to_config_reload_watch_list`, so WezTerm reloads at each canvas zoom step. Each reload puts its caption
  back and drops the window region: the window's thread sees it (`GetWindowRgnBox` empty, a frame in the style), redoes
  both and looks again every 16 ms for the next second (before, every 100 ms). Measured: shown uncut for 20 to 60 ms
  per zoom step (was 90 to 120 ms); `strip` no longer hides a window that is already a tool window, which made it blink.
- **Its controller** (1.1.0, BUGS #94: `controller.exe`, a 215 KB Rust program with no dependency, its source in the
  package's `controller/`; until 1.0.0 this was Orkestri's `cli`): agents' `run` and `read` become WezTerm's own command
  line, `wezterm cli --no-auto-start send-text --no-paste <line>` (the line and a carriage return) and `get-text` (10 s
  at most), aimed at the card's WezTerm by `WEZTERM_UNIX_SOCKET`, filled by Orkestri from `${userProfile}` (the
  person's profile folder, the known folder: WezTerm puts its sockets there whatever `USERPROFILE` says) and `${pid}`
  (the card's program). `read` answers the last 40 lines. Measured from a linked PowerShell terminal:
  `orkestri code "WezTerm" run "echo ola do agente"` → `sent: …`, then `read` showed the line and its output.
- **An Orkestri terminal** (1.2.0, BUGS #97): `"kind": "terminal"`; its controller's `write <text>` sends what the core
  types (`send-text --no-paste`, as given: a message, then its Enter) and its `read` is the screen `check` and `see`
  show. WezTerm builds the PATH of the shell it starts from the registry, not from its own environment, so `card.lua`
  puts the folder of `ORKESTRI_CLI` first again (`set_environment_variables`); the other `ORKESTRI_*` pass through.
- Not possible: `open`, `editors`, `problems` (a terminal). Left: WezTerm leaves one empty `gui-sock-<pid>` file per
  start in the person's `%USERPROFILE%\.local\share\wezterm` (no setting moves it). RAM, one card: 157 to 167 MB
  working set, plus cmd.exe 8 MB and OpenConsole 12 MB.

### Alacritty (built 2026-11-19, BUGS #82)

`orkestri.alacritty` (`extensions-samples/orkestri.alacritty`, Apache-2.0 or MIT, from Alacritty's GitHub release), in
place of kitty (no Windows build, row 79):

```json
{ "id": "alacritty", "name": "Alacritty", "icon": "square-terminal", "window": true,
  "download": { "url": "https://github.com/alacritty/alacritty/releases/download/v0.17.0/Alacritty-v0.17.0-portable.exe",
                "sha256": "5ad70ddc…", "size": 6003200, "version": "0.17.0" },
  "command": "${appPath}/Alacritty-v0.17.0-portable.exe",
  "args": ["--config-file", "${instancePath}/alacritty.toml", "--working-directory", "${folder}"],
  "defaults": "defaults", "zoom": { "file": "orkestri.toml", "sizes": { "font.size": 11 } }, "typeRun": true, "kind": "terminal" }
```

- **An Orkestri terminal** (1.1.0, BUGS #97): asks are typed into it (`typeRun`); its shell inherits Orkestri's
  environment, PATH included; no screen to read (`check` shows nothing).
- **A download that is not an archive** is kept by its name (Alacritty's portable program is one exe).
- **Zoom in a TOML file**: a `zoom.file` ending in `.toml` (here the card's `orkestri.toml`, which its `alacritty.toml`
  imports with `live_config_reload`): a key `section.key` is `key` under `[section]`; its line is replaced, or added at
  the end of the section (the section at the end of the file), and every other line is kept (BUGS #74c: Warp's own
  `settings.toml` holds the person's settings too). Measured: canvas 40–60 % → `[font] size = 7.5` (the floor),
  100 % → 11.
- **`typeRun: true`** (`native_window::type_line`): Alacritty has no API on Windows (`alacritty msg` is Unix only), so
  `run` types the line and Enter into its window. winit takes a key down's character only when that character is the
  next message in its queue as it handles the key down, and Windows' TranslateMessage adds a second character of its
  own for a real key code. So the window's thread is suspended while the line is queued (each character a key down with
  the key code 0xFF, which makes no character, the character, a key up), then resumed. Measured with Alacritty's own
  event log: posted one at a time with real key codes, characters came doubled or moved (`ssppeeed2-1.txt`) and half
  the lines broke; this way, 12 of 12 lines and, end to end from a linked terminal, `echo 'Olá Ação #1' > u1.txt`,
  `Get-Date -Format yyyy > d2.txt` and two more, all exact. A line typed in the first seconds after the card opens is
  lost (PowerShell not reading yet; 4 s lost, 10 s fine): its `AGENTS.md` says to wait. 3000 characters at most (a
  thread's queue holds 10 000 messages).
- Not possible: `read` (no way to read its screen), `open`, `editors`, `problems`. RAM, one card: 86 MB working set
  (92 MB private), plus PowerShell 78 MB and conhost 8 MB.
- PrintWindow does not capture Alacritty's OpenGL picture on the test desktop, so its drawing was followed in its log
  (frames drawn) and its typed lines by their files. On the person's screen it was blank while BUGS #85 made its
  window layered (BUGS #89): fixed by never changing the program's window (above).

### DBeaver (built 2026-12-16, owner request "extensao Dbeaver")

`orkestri.dbeaver` (`extensions-samples/orkestri.dbeaver`, DBeaver Community, Apache-2.0, its portable zip from
DBeaver's GitHub release; not made or endorsed by DBeaver Corp.):

```json
{ "id": "dbeaver", "name": "DBeaver", "icon": "database", "window": true,
  "download": { "url": "https://github.com/dbeaver/dbeaver/releases/download/26.3.0/dbeaver-ce-26.3.0-windows-x86_64.zip",
                "sha256": "ae9001ee…3797", "size": 127710595, "version": "26.3.0", "strip": 1 },
  "command": "${appPath}/dbeaver.exe",
  "args": ["-nosplash", "-data", "${instancePath}/workspace", "-configuration", "${dataPath}/configuration/26.3.0",
           "--launcher.appendVmargs", "-vmargs", "-Dproduct.config.disable=true"],
  "env": { "DBEAVER_DATA": "${dataPath}" } }
```

- **One process**: the zip carries its own Java runtime (`jre\`, Java 25) and `dbeaver.exe` (the Eclipse launcher)
  loads it in its own process, so the hooked process is the one whose window the card takes. Its main window
  (`SWT_Window0`, captioned, unowned) is its only framed one; SWT's helper windows have no system menu or sizing frame.
  It also starts one `msedgewebview2.exe` (its data in the workspace), which the job ends with it.
- **Nothing before the main window**: `-nosplash` (no launcher splash outside the card) and
  `-Dproduct.config.disable=true` (DBeaver's first-run "Product Configuration" wizard, an owned dialog of the main
  window shown before it: off screen with its parked owner, and cancelling it quits DBeaver). `--launcher.appendVmargs`
  keeps `dbeaver.ini`'s own `-vmargs`.
- **Its data in `${dataPath}`**: the workspace per card (`-data`; DBeaver locks it, so two cards cannot share one),
  Eclipse's configuration area shared by the cards and named by the version (an update never meets the old cache),
  drivers and secure storage under `DBEAVER_DATA` (`DBeaverData\`). Measured: no file written to the person's home or
  AppData (Java's `user.home` is the person's real home, but nothing used it).
- No agents, no `zoom` (no live UI zoom), no `openFolder`. Measured off screen: main window 9–21 s after the start,
  `dbeaver.exe` about 380 MB working set plus WebView2 about 110 MB; two cards side by side.

### Warp, open-source build (built 2026-11-20, BUGS #74c)

`orkestri.warp-oss` ("Warp (open-source build)", `extensions-samples/orkestri.warp-oss`): Warp's client is AGPL-3.0
(its UI crates MIT) and its authors publish no build of it, so the registry builds it (next section) and the package
downloads that build. Nominative only: "Built by Orkestri from warpdotdev/warp's AGPL source; not made or endorsed by
Warp", and its own icon, never Warp's logo.

```json
{ "id": "warp", "name": "Warp OSS", "icon": "square-terminal", "window": true,
  "download": { "url": "https://github.com/MatheusSMA/orkestri-extensions/releases/download/warp-oss-2c01ad402d83-5/warp-oss-windows-x64-2c01ad402d83.zip",
                "sha256": "619916f6…", "size": 169414675, "version": "2c01ad402d83-5" },
  "command": "${appPath}/warp-oss.exe",
  "env": { "WARP_DATA_ROOT": "${instancePath}/warp", "WARP_DATA_PROFILE": "${instance}", "WARP_INITIAL_WORKING_DIR": "${folder}" },
  "defaults": "defaults", "zoom": { "file": "warp/config/settings.toml", "percent": "appearance.window.zoom_level" },
  "typeRun": true, "kind": "terminal" }
```

- **An Orkestri terminal** (1.1.0, BUGS #97): asks are typed into its input (`typeRun`), no screen to read. Warp builds
  the PATH of each session from the registry, not from its own environment (`local_tty/windows/environment.rs`), so
  the build's patch puts the folder of `ORKESTRI_CLI` first again; the other `ORKESTRI_*` pass through.
- **No account needed** for the terminal: Warp's first start offers "Get started", then on its account step "Skip" and
  "Skip for now" ("Without an account, you won't have access to Warp's AI features"); shell sessions, blocks and typed
  commands then work with no account. The package's `defaults` mark those steps done (`warp/config/
  user_preferences.json`, `HasCompletedOnboarding`), so a card opens straight on a shell session, on the workspace's
  folder since 1.2.0 (BUGS #101: Warp starts its first session in `USERPROFILE`, the profile's home, unless
  `WARP_INITIAL_WORKING_DIR` names a folder, which its PowerShell start-up script goes to; `"WARP_INITIAL_WORKING_DIR":
  "${folder}"` in `env`). A Warp with `WARP_DATA_ROOT` set never restores its last session (the build's patch,
  `general.restore_session` ignored): a restored session kept its old folder, also after the card's Mudar pasta.
  Sign-in, Warp Drive and hosted AI use Warp's servers.
- **One Warp per card, nothing outside its folder**: upstream keeps one Warp per channel (a second start hands its
  arguments to the first and quits), its folders in AppData, its private preferences in the registry
  (`HKCU\Software\Warp.dev\WarpOss`), and on its first start adds itself to HKCU's Run key (start at login) and
  registers `warposs://` (all four seen on the first build's test run and removed by hand). The build's patch
  (`tools/warp/patch.ps1`) changes this only when `WARP_DATA_ROOT` is set: the folders and a preferences file there,
  the lock and pipe named after `WARP_DATA_PROFILE` (the card's id, `${instance}`), no login item, no link handler.
  Measured on the second build: two copies side by side, each its own window and folders; nothing in the registry.
- **Zoom** (1.1.1, BUGS #104): `"zoom": { "file": "warp/config/settings.toml", "percent":
  "appearance.window.zoom_level" }`, Warp's own zoom of its whole UI, a whole percent it reloads live (measured: 40, 69,
  100 written by hand, redrawn within 4 s; `69.5` is refused, "Your settings file contains an error"); Orkestri's TOML
  writer keeps every other line. Until 1.1.0 the package zoomed `appearance.text.font_size`, which leaves Warp's tab bar
  and buttons at full size; a card made then keeps the last font size written (the person's to change in Warp).
- **Tab bar on hover** (1.2.2, app 0.1.30, BUGS #218): `zoom.fixed` writes settings as they are with the sizes,
  `{ "appearance.tabs.workspace_decoration_visibility": "on_hover" }`: Warp's tab bar shows only while the pointer is
  at the top of its window (Warp's own setting, Settings › Appearance › Tabs), the card's header being the window's bar.
  `fixed` is 1 to 8 names to plain values (a number, a switch, or a text of 64 characters at most); an app older than
  0.1.30 refuses the key, hence the package's `minAppVersion`.
- **Agents**: `run` only, typed (`typeRun`; the same typing delivers an ask, BUGS #97). Warp submits its input on the Enter key, not on a carriage return
  character, so `type_line` ends with the real Enter key (Alacritty takes it too, measured). End to end from a linked
  PowerShell terminal: `orkestri code "Warp OSS" run "echo 'Olá do agente' > …\w1.txt"` → `sent: …`, the file holds
  the text; `read` answers that it is not offered. Its control CLI (`warpctrl`) excludes block output and running
  commands and is off by default.
- **Found in its card**: Warp's render threads make captioned helper windows (`NVOpenGLPbuffer`, `wgpu Device Class`)
  and read no messages; the window thread changed one of them and waited forever, so the card stayed on "Iniciando".
  `native_window::framed` now skips a caption with neither a system menu nor a sizing frame. Measured: the window in its
  card 3 s after Abrir, not layered, the mouse rule as for the other window apps (catcher, click, canvas click).
- RAM, one card: Warp 484 MB working set (554 MB private) and a 12 MB crash watcher of its own, plus OpenConsole 12 MB
  and PowerShell 129 MB. The program is 388 MB (169 MB zipped).

### Building an open-source program in CI for a package (built 2026-11-20, BUGS #74c: Warp)

When a program's licence allows it but its authors publish no build Orkestri can use, the registry repository builds
it and the package downloads that build like any other:

- **One workflow in the registry repository** (`.github/workflows/build-warp.yml`, run by hand): checks out the
  upstream repository at a pinned commit, builds on the standard `windows-latest` runner (free for a public
  repository: 4 cores, 16 GB; larger runners are billed, so none is used), caches cargo (`Swatinem/rust-cache`), and
  publishes a release of the registry repository. The job may run 6 hours; the build step stops at 5 h 20 min.
  Measured for Warp at `2c01ad40`: cargo 38 min, the build step 42 to 56 min, the whole job under an hour; no private
  configuration needed (upstream's channel config is skipped for public builds).
- **The build script is in the repository** (`tools/warp/build.ps1`): upstream's own build (`bundle.ps1 -CHANNEL oss`,
  profile `rlto` without debug info), then what upstream's installer would put beside the program. Changes to the
  upstream code are a separate script (`tools/warp/patch.ps1`), each required to match exactly once, so a new commit is
  checked, not patched blindly.
- **The source offer** (AGPL §6): the release carries the program, the exact source it was built from
  (`warp-oss-source-<commit>.tar.gz`, the patches applied) and `SOURCE.md` (the upstream commit, the build script at
  the commit that built it, what was changed); the licence files and the third-party licences go inside the zip.
- **The name**: no trademark rights come with the code, so the package names the program only to say what it is and
  draws its own icon.
- **Test the build like any program**, on a desktop of its own, and look at what it writes outside its folder (the
  registry, the Run key, link handlers): Warp's first build wrote all of them.
- A new build is a new release and a new package version, pinned by sha256 as any download.

### A terminal or an editor in a card: how to add one

What the three packages above share, for a contributor's own (the checker is `ork_ext::validate`, mirrored by the
registry's `tools/registry.mjs`; each rule below answers one error line):

1. **Download, pinned**: `download` `{ url (https), sha256, size, version, strip? }` or a list of up to 4 (the first
   names the version). Prefer the program's own portable zip or exe from its release; an installer is unpacked by a
   `setup` step, never run (see Zed). `strip` 0 to 3 drops an archive's top folders.
2. **Isolation per card**: `${instancePath}` is the card's own folder (seeded from `defaults/`): point the program's
   config or user data there (`--config-file`, `--user-data-dir`, `VSCODE_PORTABLE`), and turn off update checks,
   telemetry and anything that hands the window to another running copy of the program. `${instance}` is the card's
   id itself, for a program that names a lock or a pipe after its data (Warp: `"env": { "WARP_DATA_PROFILE":
   "${instance}" }`).
3. **Zoom**: `zoom` `{ file, sizes, percent }`: up to 8 sizes (4 to 100, each written × 1.2^level to half a point),
   and/or `percent`, the key of the program's own zoom of its whole UI, written as a whole percent (Warp:
   `"percent": "appearance.window.zoom_level"`); JSON keys or `section.key` for a TOML file; the program must reload
   that file by itself. Zoom everything the program draws (BUGS #104): a font size alone leaves its tab bar and buttons
   at full size in a card zoomed out, so a program with a UI zoom takes `percent`. The floor is Orkestri's (69 %); the
   window always fills the card.
4. **Agents**: through the package's controller ("Rule: what drives a package comes with it": a program of the package
   run per op, as Zed's and WezTerm's `controller.exe`), or a bridge inside the program (`"controller": "bridge"`,
   VSCodium), or by typed keys (`typeRun: true`, a window app only, Alacritty and Warp).
   The `agents` manual says exactly what is offered and what is not; anything else answers "<op> is not offered by this
   program: only …".
5. **A folder**: an editor or a terminal starts on `${folder}`, in its `args`, `env` or `cwd` ("Rule: an editor opens
   the workspace's folder").
6. **Test it on a desktop of its own** (`tools/desk.py`): its window must stay off the person's screen and never take
   the foreground.

```
contributes.apps: controller must be "bridge" or { command, args, env }
contributes.apps: typeRun must be true, of a window app
contributes.apps: kind must be "terminal", of a window app with a controller or typeRun (how an ask reaches it)
contributes.apps: zoom must be { file (a relative path), sizes (1 to 8 names to sizes 4..100) and/or percent (a name) } of a window app
```

### Terminal plugins (owner request 2026-11-20, BUGS #97, #98)

A terminal in a card (`"kind": "terminal"`) is an Orkestri terminal, so the communication skills must work in it, both
ways: an agent started there **calls** its connections (`orkestri list`, `ask`, `see`, `note`, `reply` as that card, the
person's `@` mentions typed into it), a linked terminal's `orkestri ask` reaches it, and it is part of an area (a group,
a region) as a native terminal is (BUGS #108). What Orkestri does, what the package must do, and the check to run before
submitting:

1. **Declare it**: `"kind": "terminal"` on the app (a window app), with a way in for an ask: its `controller` answering
   `write`, or `typeRun`. The card then gets its Conectar (`connections` with another terminal, typed connections to
   notes and portals; `extensions::terminal_fields`: `{ terminal: true, id: <the card's id>, agentType: "extension" }`
   in the card, which the core's `terminal_of` reads), its place in the **Terminais** menus, and its row under Agents.
2. **The environment Orkestri injects** into the program (`extensions::start_window`), as a native terminal's shell gets
   it (pty service `launch`): `ORKESTRI_PIPE` (the core's pipe), `ORKESTRI_TERMINAL_ID` (the card's id: the terminal
   `orkestri` speaks as), `ORKESTRI_WORKSPACE_ID`, `ORKESTRI_CLI` (the `orkestri` command), a PATH whose first folder
   holds that command, and the profile's home as `USERPROFILE` (where the agents' skill files are). **The package must
   pass them to the shell it starts.** Most programs inherit them; one that rebuilds the shell's environment must put
   them back: WezTerm and Warp rebuild PATH from the registry, so WezTerm's `card.lua` and Warp's build put the folder
   of `ORKESTRI_CLI` first again (`orkestri` not found in the shell is the sign). Also `ORKESTRI_FOLDER`, the card's
   folder (BUGS #101).
   **Signed in already** (owner request 2026-11-20, BUGS #100): the person never signs in to Claude Code or Codex
   again in an Orkestri terminal. The profile keeps its own agent folders (`CLAUDE_CONFIG_DIR` = `<home>\.claude`,
   `CODEX_HOME` = `<home>\.codex`: Orkestri's skill, status line, history), but when the person is signed in on their
   own Windows profile, Orkestri sets `CLAUDE_SECURESTORAGE_CONFIG_DIR` to their `%USERPROFILE%\.claude` (Claude Code
   2.1 reads its login, `.credentials.json`, from there and keeps it there when it renews it; the variable is not in
   its docs) and links the profile's `.codex\auth.json` to their `%USERPROFILE%\.codex\auth.json` (Codex reads and
   rewrites the file a link points at; Claude Code refuses a linked login file, hence the variable). Nothing secret is
   copied into the profile; making the link needs Windows' Developer Mode (without it the profile keeps its own
   login), and a Codex that keeps its login in the system's keyring is not shared. Signing out in an Orkestri terminal
   signs the person out everywhere. **The package must pass `USERPROFILE`, `CLAUDE_CONFIG_DIR`,
   `CLAUDE_SECURESTORAGE_CONFIG_DIR` and `CODEX_HOME` to the shell as Orkestri gives them**: a program that builds its
   shell's environment from scratch (`CreateEnvironmentBlock`, as Windows Terminal does) leaves its agents asking for
   a login, or using the person's own folders instead of the profile's. WezTerm, Alacritty and Warp keep them (their
   own environment, the registry's variables over it). Check it in the card's shell: `claude auth status` says
   `"loggedIn": true` and `codex login status` "Logged in"; tests use a fake home (`ORK_USER_HOME`, below), never the
   person's.
3. **How `orkestri` identifies the card**: by `ORKESTRI_TERMINAL_ID`, the card's id, which the core finds as the
   terminal of that window card (it is the caller of `list`, `ask`, `reply`); nothing for the package to do but keep
   the variable.
4. **How an ask is delivered**: the core types it (`deliver`: the text on one line, then its Enter) through
   `app_bridge::terminal_write`: the controller's op `write <text>`, called with each piece as is (`\r` is Enter; WezTerm:
   `wezterm cli send-text --no-paste`), or, with `typeRun`, typed into the window in whole lines (what comes before an
   Enter waits for it; 3000 characters a line at most). **Readiness**: a native terminal's agent turns bracketed paste
   on at its prompt; nothing in a card shows that, so the card reports itself ready (`takes_input`) once its window is
   in the card and its program has run 10 s, and a message is typed on one line. Typed into a plain shell, a message is
   a command line: a shell takes messages with `orkestri receive` (the core refuses to type into a shell it knows is
   one; a card's terminal is `agentType: "extension"`, since what runs in it is the person's choice).
   The person's sends reach it the same way (BUGS #112): a portal linked to the card lists it in its brush's "Perguntar
   sobre esta seleção" box, and the comment with the picture's path goes in on one line with its Enter
   (`comentário Seleção do portal "Docs" (https://…): C:\…\selecao-<id>.png`), as an ask does.
5. **`check` and `see`** read its screen through the controller's `read` (WezTerm: the last 40 lines); without one they
   show nothing, and the manual says so.
6. **The manual** (`agents`) has a section `## Orkestri inside it` that names `orkestri list`, `orkestri ask`,
   `orkestri reply` (an agent in it calls its connections and answers, not only receives), `orkestri open` (it shows
   files and pictures on the canvas, item 10) and `orkestri draw` (it draws on a board, "Rule: a terminal draws on
   Orkestri's own board"), and says how a message reaches it and whether its screen can be read. The registry checks
   the section and every name but `open`.
7. **The end-to-end check** before submitting, on a desktop of its own (`tools/desk.py`): a native shell terminal
   linked to the card with the card's Conectar; from the native one `orkestri list` shows it under Agents; inside it
   `orkestri list` (a script that writes the answer to a file: `orkestri list > inside.txt`) shows `You: <card>` and
   the native one under Agents; a reader started in it (`[Console]::ReadLine()` into a file) gets the text of the
   native one's `orkestri ask "<card>" "…" --async`; `orkestri check "<card>"` shows its screen where `read` exists;
   the shell opens in the workspace's folder and Mudar pasta moves it; with `ORK_USER_HOME` naming a fake home of the
   person (fake `.claude\.credentials.json` and `.codex\auth.json`; a test copy, `ORK_DATA`, shares no login without
   it), `claude auth status` and `codex login status` in the card's shell say signed in.
   Measured (2026-11-20) for WezTerm, Alacritty and Warp: all of it, `check` with WezTerm's screen; Alacritty's and
   Warp's empty.
8. **Calling the connections from inside it** (owner request 2026-11-20, BUGS #105, #108): its program draws its own
   screen and takes its own keys, so the native terminal's `@@` and cursor are not Orkestri's there. Orkestri gives the
   card the same picker, every row of the composer's `@` (BUGS #129; `cards/terminal/mention.rs`): its **`@` tool** in
   the card's sub-bar, and
   **Mencionar no terminal** (Ctrl Shift 2, Settings › Atalhos) while the card is selected, heard by Orkestri when it
   has the keyboard and, while the program has it, by a keyboard hook Orkestri holds only while such a card is selected
   (it takes that key and, while the picker is open, the picker's keys; Shift, Ctrl and Alt always go on to the
   program). The picker opens at the card's bottom left; the text of the row chosen goes into the program's input
   **with no Enter**: the tag the composer sends for a mention (`<orkestri-canvas-agent name="X" /> `), Nova Nota's
   `<orkestri-new-note /> ` or Novo Portal's `<orkestri-new-portal /> `, or the files Arquivo picked, each path and a
   space, in double quotes when it holds one (`"C:\my files\a.png" `); Prompts and Notificações open Orkestri's own
   panels and type nothing. It goes by the card's way in for an ask: the controller's `write` given that text alone
   (**`write` sends exactly the text it is given, quotes, `\`, `<` and `>` included, and adds no Enter**: the core
   sends the Enter of a message as its own piece), or typed (`typeRun`); then the program gets the keyboard back. The
   program must take text typed or written into its input at its prompt as it takes the person's keys. The agent in it
   reads the tag as the `orkestri` skill explains. Check: link a native terminal, press the card's `@`, choose the
   terminal, Enter: the tag is in the program's input and nothing ran (Warp, measured: `echo '` typed before and
   `' > m.txt` and Enter after, `m.txt` holds `<orkestri-canvas-agent name="Shell" /> `).
9. **An area** (BUGS #61, #105): the card is a member of a group as any card, and it links to an area as a native
   terminal does: its Conectar, then a card of a group, the group's frame or name pill (the whole group), a drawing, or
   a region dragged out on the empty canvas ("Área N"); the simple view's "Conectar a…" lists the groups and drawings.
   Inside it `orkestri list` shows `Linked: Equipe (group: Plano, Meta), Área 1 (region)` and the picker the group under
   CONEXÕES; `orkestri ask "<group>"` reaches each terminal of it. A native terminal linked to a group that holds the
   card reaches the card (its `ask` typed into it, `see "<group>"` with its screen where `read` exists). Nothing for the
   package to declare. Measured with Warp (2026-11-20): Conectar, then the group's frame, then a region, each stored as
   the card's link, and `orkestri list` inside Warp as above.
10. **Files and pictures** (owner request 2026-11-20, BUGS #115): an agent in it shows a file on the canvas and reads
   the files linked to it, as in a native terminal. `orkestri open shot.png [--name "Tela"]` puts the file beside the
   card, in free space, as a file card linked to it (a path is made absolute from the shell's folder); a picture (PNG,
   JPEG, GIF, WebP, BMP, SVG) shows as the picture, at its own size up to 480 by 360, anything else as the attached-file
   card. The file is kept as a person's drop keeps it: referred to where it is, or copied into the workspace when
   Settings › Geral "Sempre copiar arquivos para o espaço de trabalho" is on; it is never moved. The same path again is the same card (linked to
   the caller, renamed, brought to the front, its copy refreshed). `--name` of a file card already linked to the caller
   (one it opened, a picture a person pasted) puts the new file in that card, where it is, instead of making another;
   so does a picture card a person pinned (its pin tool), for every picture the agent opens. `orkestri open https://…` makes a portal, as `portal
   create`. `orkestri shot` takes a picture of the whole screen (every monitor) into the workspace and opens it the
   same way, printing its path: for a window or a page, take the picture with any tool (a browser's screenshot, the
   portal's `screenshot`) and `orkestri open` it. `orkestri list` shows such a card as `shot.png (image: C:\…\shot.png)`
   (`file:` for any other), the person's own drops linked to it too, and `orkestri see "shot.png"` answers the path and
   `image 1920x1080, 245 KB` (Claude Code and Codex read a picture by its path), a text file's text, or another file's
   kind and size. Nothing for the package to do but give the shell its folder; check it with `orkestri open` of a PNG
   inside the card: a linked picture card beside it, its path in `orkestri list`.

### The Craft apps: agents work in them while the person watches (built 2026-11-29, BUGS #393)

The owner's request: "tudo o agente consegue fazer, mas o melhor é sempre que a gente consiga ver sendo feito". Ask a
terminal for a picture and PhotoCraft opens beside it, drawn in front of you; ask for a sheet and GridCraft fills
itself. Never a page on 127.0.0.1: each app is its own native window inside its card. Nine packages, one per
[ArtCraft](https://github.com/storytold) app (MIT or Apache-2.0, pure Rust): `orkestri.figcraft` (interface design),
`orkestri.photocraft` (photos), `orkestri.anicraft` (2D animation), `orkestri.filmcraft` (video),
`orkestri.vectorcraft` (vector art), `orkestri.gridcraft` (spreadsheet), `orkestri.wordcraft` (word processor),
`orkestri.deckcraft` (slides), `orkestri.soundcraft` (audio). `extensions-samples/craft-control/make_packages.py`
writes all nine from one table; their shared controller is `craft-control/` (`cargo build --release`, copied into each
package as `controller.exe`).

- **Download:** the app's own `<app>-<version>-windows-x64-portable.zip` from its GitHub release, pinned (sha256 and
  size from the release's own digest); `strip: 1` where the zip wraps everything in one folder (all but PhotoCraft and
  AniCraft). Windows only for now.
- **A control port for a window app:** `"port": "auto"` on a `window: true` app gives it a free port (`ork_ext::start`;
  a window app without it still gets none) and its `${port}` and `${token}`; the token is 64 hex characters (FilmCraft
  demands exactly that). The program starts with `--control ${port}`; the apps that check a token get it in their own
  variable (`GRIDCRAFT_CONTROL_TOKEN`, `WORDCRAFT_…`, `PHOTOCRAFT_…`, `FILMCRAFT_…`, `ANICRAFT_…`). The card's
  controller is told both (`ORKESTRI_PORT`, `ORKESTRI_TOKEN`: `app_bridge::started` now carries them for window apps).
- **`${file}`** in an app's `args`: the file an agent opened the card on (`appWindow.file`); without one the argument
  is left out (`extensions.rs` `start_window`).
- **`orkestri app "<App>" [file]`** (core `cli.rs`, `interagent.rs` `app`, facade `app_op`): the installed, enabled
  window app of that name (or id) in a card beside the caller, linked to it, `autostart: true` so the card starts its
  program at once (`cards/app_window.rs`); the same app again is the same card, a different file starts it again on
  that file (`restart`). Unknown name: the answer lists the installed apps.
- **The controller** (`craft-control`, `--auth none|line|field|tools`): `run <command> [json]` (`engine.execute`),
  `call <method> [json]`, `commands [search]`, `shot [file]` (`ui.screenshot`), over the apps' JSON-lines protocol;
  `line` sends the `auth` line first (GridCraft, WordCraft, PhotoCraft), `field` puts `token` in the request
  (FilmCraft), `tools` wraps everything in `tools.call` with the agent's folder as its file roots (AniCraft). It waits
  up to 20 s for a program still starting. Own (BUGS #424, packages 1.2.3): WordCraft 0.19.1 ignores the token it is
  given and writes a key of its own to `%APPDATA%\WordCraft\control-key.local-<port>`, read as a top-level `key`; the
  `auth` line carries that key (the newest `control-key.local-<port>` under `%APPDATA%`, else the token) and the token
  in `params.token`, so both protocols pass.
- **Só o resultado** (`views`): WordCraft's is Focus (`view.focus {"value":true}`, only the page; Read Mode kept the
  menus and the search). Focus puts the program in full screen; the card puts its window back in place every frame.
- **Scale with the canvas** (BUGS #427, packages 1.2.4): `views.scale`, an op of the controller with `${percent}`, sent
  as the card zooms with 100 x Orkestri's scale x the zoom (50..300), the latest last (`app_window::scale_ui`).
  WordCraft's: `call ui.interfaceSize {"percent":${percent}}`. Own (BUGS #432, packages 1.2.5): `${scale}` / `${scalePercent}`
  are a multiple of the monitor's scale (FigCraft, VectorCraft / GridCraft), `views.scaleRange` and `views.scaleSteps` hold
  the value where the app takes it (PhotoCraft and FilmCraft take fixed steps). Own (BUGS #438): `["file", "${scale}"]`
  is no op: the value is written to `orkestri-scale.txt` in the card's instance folder, which our builds of DeckCraft,
  SoundCraft, AniCraft (packages 1.2.6, `tools/craft` `theme::orkestri::scale`) and ReaCut (1.3.0, `setZoomFactor`) read
  as ORKESTRI_SCALE_FILE four times a second.
- **Design is FigCraft from the store** (BUGS #422, replacing #401): no built-in Design card and no fetch on its own;
  once `orkestri.figcraft` is installed and enabled, the tool bar's Design and Adicionar › Design open its card
  (`modules::UNLOCKED` "design", `extensions::open_design`), and it is not listed again among the extensions' apps.
- **The `@` menu** (BUGS #425): "Usar <App>" for each installed window app opens its card beside the terminal, linked,
  and mentions it; with more than three, Criar and Usar are one row each ("Criar…", "Usar…") until a word is typed.
- **The skill:** the "Extensions you can use" part of the `orkestri` skill opens with the rule: when an installed
  extension fits the work, open its card beside you first and work there step by step, then save the file too.
- Checked end to end in a test profile: a shell terminal ran `orkestri app GridCraft` (card beside it, linked, GridCraft
  started with its port and token), then `orkestri code GridCraft run cell.set --file p.json` (`{"cell":"A1",…}`) and
  `shot gc.png`: the picture shows A1 filled.

### Page apps (built 2026-11-29, BUGS #396)

An app may be a web page of its own package instead of a program: `{ "id", "name", "icon", "page": "page/index.html" }`
(no `command`, no permission needed). Its card is a portal on `file:///<the package's folder>/<page>?card=<card id>`,
which WebView2 serves from an https name of that folder (`local_page`), with the address bar hidden: no server, no
browser, nothing on 127.0.0.1. The page keeps each card's work by the `card` in its address. `orkestri app "<Name>"`
opens it beside the agent, linked as a portal, so `orkestri portal eval "<Name>" "<js>"` (or `--file script.js`) drives
it. `orkestri.excalidraw` is the first: Excalidraw's production build in `page/vendor/`, its agent API in `page/page.js`.

### Esboço: Excalidraw drawn by the app (built 2026-11-30)

The same whiteboard without a page: the built-in card kind `sketch` (module `sketch`, `crates/app/src/cards/sketch.rs`),
named Esboço (Sketch in English), in Adicionar, the top bar and the `@` menu's Criar. Its fields are
`{ "name", "elements" }`, and `elements` are Excalidraw's own element JSON, so a `.excalidraw` file opens and saves as
it is (the card's header: Importar / Exportar `.excalidraw`; a deleted element is dropped on import, unknown fields are
kept). Types drawn: `rectangle`, `ellipse`, `diamond`, `arrow`, `line` (points relative to `x`, `y`), `freedraw`,
`text` (a `containerId` makes it a shape's centred label); any other type is kept and drawn as its box. Strokes are
hand-drawn when `roughness` > 0, fills are `hachure`, `cross-hatch` or `solid`. An agent linked to the card drives it
with the list-card commands:

```
orkestri card create sketch "Fluxo"            # a new one beside the agent, linked
orkestri card write "Fluxo" --file flow.json   # {"elements":[{"id":"a","type":"rectangle","x":0,"y":0,"width":180,"height":70,"backgroundColor":"#a5d8ff","fillStyle":"solid"},{"id":"t","type":"text","x":0,"y":0,"text":"Start","containerId":"a"},{"id":"r","type":"arrow","x":180,"y":35,"points":[[0,0],[120,0]]}]}
orkestri see "Fluxo"                           # an element a line: id, type, place, size, text, colours
orkestri card read "Fluxo"                     # the JSON, to change and write back
```

`card write` replaces `elements` whole; the card fills in a missing `id` and a text's missing size. Not yet: arrows
bound to shapes (they do not follow a moved shape), curved lines, rotation handles, groups, images, text wrapping
inside shapes, redo.

### GitLab, OpenRouter and Airflow (built 2026-12-16, owner checklist)

- `orkestri.gitlab` (`extensions-samples/orkestri.gitlab`): a page app. GitLab's `/api/v4` answers any origin
  (`Access-Control-Allow-Origin: *`, `private-token` allowed), so the page calls it directly with the person's token
  (kept in the page's storage, one project per card): pipelines with their stages and jobs (live while one runs), a
  job's log, open merge requests, retry and cancel. Agents call `ork.*` through `orkestri portal eval` (AGENTS.md),
  never seeing the token.
- `orkestri.openrouter` (`extensions-samples/orkestri.openrouter`): a page app, no agents. OpenRouter answers any
  origin. An API key gives `/api/v1/key` (limit, usage, free tier) and `/credits`; a management key adds `/keys`
  (every key's spend and limit) and `/activity` (usage by model, last 30 days); `/models` is the pinned models' prices.
- `orkestri.stripe` (`extensions-samples/orkestri.stripe`, owner 2026-12-23, BUGS #650): a page app, no agents. Stripe's
  `/v1` answers any origin, so the page calls it with a restricted key, `GET` only; it refuses `sk_live_`. Sales are the
  balance transactions whose `reporting_category` is `charge` (and `charge_failure`), summed by local day; `Stripe-Version`
  is pinned in the page. Its README lists the permissions.
- `orkestri.airflow` (`extensions-samples/orkestri.airflow`): a web app, because Airflow sends no CORS headers and a page
  has no fetch bridge. `server.py` (standard library; the computer's Python 3 or the pinned embeddable one) serves the
  page and forwards `/af/api/*` and `/af/auth/token` to the Airflow the page names, only with the card's token and its
  own `Host`. Airflow 2 (`/api/v1`, basic auth) and 3 (`/api/v2`, a token from `/auth/token`) are told apart by
  `/version`. DAGs, a grid of runs, trigger with conf, pause, clear, logs; agents through `orkestri portal eval`.
- 1.1.0 (BUGS #617, owner 2026-12-17: "mais bonitas, dinâmicas, úteis"): OpenRouter opens on a hero, the spend of the
  key's window against its limit (a ring, what is left, the reset at midnight UTC with a countdown, the pace of the
  day), then tiles and, with a management key, a bar a day for 30 days; Airflow has filtering totals, rows sorted by
  what needs a look with their last 8 runs, and a DAG's stats; GitLab a health strip of its last pipelines.

### The theme in an extension's page (BUGS #617)

A card of an extension (a page app's or a web app's whose address carries `card=`) gets Orkestri's theme as CSS
variables on `:root`, in a constructed style sheet put on the page and on every page it loads after
(`webview::theme_page`), set again when the theme changes: `--ork-bg` (the card's paper), `--ork-panel`,
`--ork-hover`, `--ork-fg`, `--ork-muted`, `--ork-subtle`, `--ork-line`, `--ork-accent`, `--ork-accent-soft`,
`--ork-bad`, `--ork-warn`, `--ork-ok`, and `color-scheme`; the event `orkestri-theme` fires on `window` each time. A
page uses them with its own fallback, so it still looks right in a plain browser:
`--bg: var(--ork-bg, #18181b)`. A web app made per card (`${card}` in its `path`) opens without the address bar (the
card's menu shows it again) and at least 1000 × 680, as a page app.

## An extension that unlocks a built-in card (built 2026-11-19, BUGS #86, #90: Jupyter)

The owner's decision: "jupyter notebook é extensão, não nativo". Some cards cannot be drawn by an extension (the UI is
immediate-mode egui and extensions have no renderer ABI), yet should exist only for whoever installs them. The card is
then Orkestri's own code, and an extension **unlocks** it and brings what it runs on, inside its package (BUGS #90):

```json
"kinds": ["app"], "permissions": ["process", "localhost", "network", "files"],
"contributes": { "cards": [{ "id": "jupyter-python", "kind": "notebookCell", "path": "python",
                             "controller": { "command": "${appPath}/python.exe", "args": ["-I", "${extensionPath}/kernel.py"] } }] }
```

- **`contributes.cards`** (`ork_ext::CARDS`, mirrored in the registry's checker): `{ id, kind, path }` or
  `{ id, kind, download, setup }`, kind `app`, `kind` one of the built-in kinds that can be unlocked (`notebookCell`;
  `serviceBlock`, `{ id, kind, service }`, since BUGS #110: "Blocks of a service"; `docker`, `{ id, kind, controller }`
  since 2026-11-26: "Docker"; `ssh`, `{ id, kind, path, controller }` since 2026-11-26: "SSH"), the permission `process` (and `network` for a download). `path` (own, BUGS #90, app 0.1.7) is a folder of
  the package holding what the card runs on: installing the extension only unpacks it (the registry's checker requires
  the folder in the zip; the app says so when it is missing). `download` and `setup` are an app's (`ork_ext::prepare`,
  "Local web tools in a card"), prepared with the store's progress when the extension is installed or enabled (Jupyter
  1.0.0 did that: a 21 MB Python download, then `pip install ipykernel`, about a minute). Either way the folder is found
  again (at once) each time Orkestri starts. A download's file name may hold `+` and `%` (kept as written, never
  decoded; no `..`).
- **`controller`** (own, BUGS #94, app 0.1.8): what the card talks to, the package's (`{ command, args, env }`,
  `${appPath}` the folder above, "Rule: what drives a package comes with it"). Orkestri keeps it alive while the card
  needs it (one per pipeline for `notebookCell`) and speaks JSON lines on its stdin and stdout: `{ id, op, args }` →
  `{ id, event }` lines while it works, then `{ id, ok, text | error }`. The kind's ops are Orkestri's (`notebookCell`:
  `start [python]`, `execute <code>`, `interrupt`, `stop`); everything that knows the program behind them is the
  package's.
- **While no installed, enabled extension unlocks the kind** (`extensions::unlocks`, `modules::UNLOCKED`: the kind is
  gated as an optional module's, under its own id, `notebook`): its rows are not in the canvas's Adicionar nor the
  simple view's "+", a card of it already on a canvas shows "Extensão Jupyter não instalada ou desligada" with a button
  to the store, and its agents' commands refuse in one line (`orkestri cell`: "Notebook cells need the Jupyter
  extension: install or enable it in the store (Loja)", through `Desktop::cells_on`). Disabling or uninstalling it
  stops what the cards run (the kernels) at once. It is not in Orkestri Essentials.
- **A new unlockable kind** needs a line in `ork_ext::CARDS`, `modules::UNLOCKED` and the checker's `CARDS`, its card
  code in the app, and its program's path handed over when the preparation ends (`extensions::prepare_apps` does it for
  `notebookCell`: `notebook::preparing`, `notebook::prepared`). Unlike an app, nothing runs until the card needs it.

### Jupyter: notebook cells (`orkestri.jupyter`, BUGS #75, #86, #90)

`extensions-samples/orkestri.jupyter`, published in the registry. What an extension author (and its agents' manual)
can rely on:

- **The card**: kind `notebookCell`, fields `{ name, code, outputs, executionCount }`; `outputs` in nbformat 4's shape
  (`stream`, `execute_result`, `display_data` with `text/plain`, `image/png` and `text/html`, `error` with its `traceback`; an
  HTML table, pandas' DataFrame, is drawn as a table, BUGS #610, and so are printed lines aligned in columns, #626), kept
  trimmed (each text to its last 20 000 characters, pictures dropped first when a cell's outputs pass 200 000).
- **Pipelines**: two cells linked with the canvas's Conectar make `cellConnections` `{ cellNodeIdA, cellNodeIdB }` (A
  runs before B). The cells of one connected chain share one kernel (variables flow down the chain) and run in link
  order (a cell after every cell linked into it; ties top to bottom). `ork_core::cells` has the rules (`chains`,
  `describe`, `kept`, `to_ipynb` / `from_ipynb`). In the simple view a pipeline and the terminal linked to it are one
  tab group, and "+" makes a cell. A chain of two or more is one notebook: in the `@` menu one Notebook row names it
  whole, its arrow lists its cells to name one (BUGS #611); `orkestri see` gives either. A custom notebook keeps its
  cells where they are dropped, the perfect grid lays them out (BUGS #608).
- **Growing a pipeline** (owner request 2026-11-19, BUGS #90): the "+" on a cell's bottom edge (while the pointer is
  over it), "Adicionar célula abaixo" in the menu of its header's glyph, or Alt+Enter in its code (which runs it first,
  as in Jupyter) adds the next cell: under it and as wide, linked after it; in the middle of a pipeline between it and
  the next one (the links that started at it start at the new cell, and the cells after it that are under it move
  down: `cells::insert_after`, which `orkestri cell new --after` uses too). The new cell takes the keyboard, and is
  brought to view (the simple view shows it in the pane).
- **The kernel** runs on the Python the package brings (BUGS #90, 1.1.0): `python/`, a portable CPython 3.12.16
  (python-build-standalone's `install_only_stripped`, pinned by sha256) with ipykernel 7.4.0 and its dependencies from
  the wheels pinned in `python-requirements.txt` (sha256 each, `--require-hashes --no-deps`), built by
  `tools/jupyter-python.py` and stripped of what a kernel never uses (bytecode caches, Tk, IDLE, test suites, C
  headers, the bundled pip wheels, pip's command launchers, which hold the build machine's path; jedi and debugpy left
  out: completion and the debugger, unused by the cells, `%pip install jedi debugpy` brings them back). Measured: the
  zip 17.9 MB (17 923 069 bytes), 53.9 MB and 3 063 files unpacked; installed from the public registry in about 6.5 s
  (downloaded, checked and unpacked 6.1 s, then 0.2 s after the consent), no step after it; the first run of a
  three-cell pipeline, the kernel's start included, 2.7 s. The computer needs no Python and nothing goes system-wide (no PATH, no registry, no pip cache,
  nothing in the person's own Python folders). A Python of the computer that already has
  ipykernel (a `python.exe` on PATH whose environment holds `ipykernel_launcher.py`) can be chosen instead in the menu
  of a cell's header glyph, which checks the one in use (kept in `<profile>\extensions-data\orkestri.jupyter\python.txt`;
  choosing restarts the kernels). The kernel talk is the package's (1.2.0, BUGS #94; until 1.1.0 Orkestri spoke ZMTP
  3.0 to the kernel itself): its controller `kernel.py`, run by its own Python (`-I`), starts `<python> -m
  ipykernel_launcher -f <connection file>` with jupyter_client (`launch_kernel`, `BlockingKernelClient`), the kernel's
  environment included (below), and answers Orkestri's `start`, `execute` (each iopub message of the cell as an
  `event`, then the status and the execution count), `interrupt` (the kernel's Windows interrupt event) and `stop`; a
  kernel that ends ends its controller. No Jupyter server, no browser. No console window; the controller's whole tree
  (the kernel's too) is in a job object, so it ends with its cells, the extension disabled or uninstalled, a restart,
  or Orkestri. Measured end to end from a linked PowerShell terminal: `cell run "Carregar"` → `ola`, `42`; `cell run
  --pipeline` → both cells, `x` flowing down; `cell read` its outputs. A run while the first install is still preparing waits for it (the card says so).
- **Packages**: `%pip install numpy` in a cell installs for the kernel's Python (IPython runs that Python's own pip;
  the kernel's folder and its Scripts come first on its PATH), and `import numpy` works at once. For the extension's
  own Python they go into `<profile>\extensions-data\orkestri.jupyter\python-packages` (its user site-packages:
  `PYTHONUSERBASE`, `PIP_USER=1`, the folder made before the kernel starts so it is on `sys.path`, and its Scripts on
  the kernel's PATH), so they outlive an update of the extension, which replaces `python/`; `PIP_NO_CACHE_DIR=1` and
  IPython's profile in the extension's data folder.
- **Agents**: a terminal linked to a cell (the canvas's link, `terminalLinks`) reaches it and every cell of its
  pipeline by name. The link is made from either end (own, owner report 2026-11-19, BUGS #92): a Connect started from
  a cell (its tool bar's Conectar, Ctrl+L, the simple view's "Conectar a…") and dropped on a terminal makes the
  terminal's own link, as the terminal's gesture does; so does one from any other card (a note, a portal, a file, a
  text, a window app; a card of a group links its group): `canvas::ends::resolve` decides it for the canvas and the
  simple view alike. Two cells stay a pipeline. `orkestri list` shows the notebook once, `Linked: Notebook (notebook: Carregar, Calcular,
  Desenhar)` (BUGS #600, however many of its cells are linked); `see "Notebook"` reads every cell, `see "Calcular"`
  answers its place, code and last outputs (a picture as the path of a PNG it writes); the composer's `@` lists the
  notebook once.
  The extension's `agents` manual is `extensions-samples/orkestri.jupyter/AGENTS.md`.
- **Code** (BUGS #599, #601, 2026-12-17): a cell's code is coloured as the chat colours code (`rich::tokens`:
  keywords, strings, comments, numbers; `editor::Look::code`). Completion comes from the kernel itself (IPython's
  completer, with the variables the cells made; no language server): Ctrl+Space, Tab after a word or a dot, or a dot
  typed opens the list under the caret (arrows, Enter or Tab, Escape); `notebook::complete` asks the controller's
  `complete` op (1.3.0; it uses a client of its own, so a running cell delays it, 3 s at most) and starts the
  pipeline's kernel when it has none. Without jedi in the package the completer is IPython's own (names, attributes
  of live objects, imports).

```
orkestri cell new "Limpar" --after "Carregar" "df = df.dropna()"   # beside the terminal, linked to it, chained
orkestri cell edit "Limpar" --file limpar.py                        # code from an argument or a file
orkestri cell run "Limpar"                                          # waits (5 min at most), prints the outputs
orkestri cell run --pipeline "Carregar"                             # every cell in order, stops at an error
orkestri cell read "Limpar"                                         # code and last outputs
```

- **Licences**: Python under the PSF License (`python/LICENSE.txt`, with the licences of what CPython bundles);
  python-build-standalone's build scripts MPL-2.0; ipykernel, IPython and the Jupyter libraries BSD-3-Clause; pip MIT;
  each package keeps its licence in its `*.dist-info`. All redistributed unchanged, as their licences allow; the
  README says it is not made or endorsed by Project Jupyter, and the icon is our own.

## Dictation by another program: Handy (built 2026-11-27, BUGS #359)

The owner's request: Handy (handy.computer, MIT, Whisper or Parakeet) as the dictation, fetched by Orkestri, "até uma
extensão da loja, que adiciona essa opção no menu". `orkestri.handy` unlocks the built-in kind **`dictation`**
(`ork_ext::CARDS`, the checker's `CARDS`): not a canvas card, an option of Configurações › Geral › Voz › Ditado.

```json
"kinds": ["app"], "permissions": ["process", "network"],
"contributes": { "cards": [{ "id": "handy", "kind": "dictation",
  "download": { "url": "https://github.com/cjpais/Handy/releases/download/v0.10.2/Handy_0.10.2_x64_en-US.msi", "sha256": "…", "size": 32935936, "version": "0.10.2" },
  "setup": [{ "command": "msiexec", "args": ["/a", "${appPath}\\Handy_0.10.2_x64_en-US.msi", "/qn", "TARGETDIR=${appPath}\\handy"] }],
  "controller": { "command": "${appPath}/handy/PFiles/Handy/handy.exe", "args": ["--toggle-transcription"] } }] }
```

- Own (BUGS #360): a `contributes.cards` entry may name its system, `"os": "windows" | "linux"` (`ork_ext::for_this_os`;
  the checker too): 1.1.0 has the MSI for Windows and, for Linux, Handy's AppImage extracted once by a `sh` step
  (`--appimage-extract` into `${appPath}/squashfs-root`, controller `AppRun`). Only this system's entries are
  prepared, unlock, and are found by `card_of`.
- The MSI is unpacked by an administrative install (`msiexec /a`): files only, nothing registered on the computer.
  `TARGETDIR` must not be the folder holding the MSI (the copy it writes there fails, error 1603).
- The preparation is the store's (`extensions::prepare_apps`), and its end hands the folder to `voice::handy_prepared`;
  `voice::handy` takes that `controller.command` first, then a Handy the person installed (PATH, Program Files,
  AppData\Local[\Programs]\Handy, /usr/bin).
- While the extension is not installed and on, Ditado offers only Orkestri's model and a **Loja** button; with it, Handy,
  and the terminal's microphone button runs the controller (`--toggle-transcription`): Handy records and pastes into
  the composer that has the keyboard.
- Test `handy_is_prepared_into_its_own_folder` (ignored: network and msiexec) prepares it for real.

## Music players (built 2026-11-27, BUGS #370)

The owner's request: "extensão de player de música ... Spotify (logar), YouTube Music, a pill pra dar play e pode
conectar com terminais". `orkestri.music` unlocks the built-in kind **`music`** (`{ "id": "music", "kind": "music" }`:
nothing to run, so no permission; a card entry without `controller`, `download`, `setup` or `path` no longer needs
`process`, in `ork_ext::validate` and the checker).

- Adicionar › Música › Spotify / YouTube Music makes a portal (`music::portal_fields`): the service's address, the shared
  login (`storageScope: global`), `keepInBackground` (plays on off screen) and `player` (its service).
- The pill (`music::corner`, left of the floors in the canvas corner) reads every player's page each 1.5 s
  (`STATE_JS`: the Media Session's title and artist, playing or not) and presses its buttons (`control_js`: Spotify's
  `data-testid` controls, YouTube Music's `#play-pause-button`, `.next-button`, `.previous-button`, else the media element).
- Agents: `orkestri portal music "Spotify" play|pause|next|prev|now` (`portal_ops`, `PORTAL_OPS`), the package's AGENTS.md.
- Checked: the scripts on YouTube Music in Chromium (state, pause, play, next); the pill in the dev build. Spotify's web
  player needs Widevine in WebView2: to be seen with the owner's login.

### The music card (1.1.0, owner request 2026-11-27, BUGS #377)

The owner: "fica um navegador aberto, tinha que ser uma coisa mais integrada, bloco no canvas ou na UI, pra um agente
conectar e dar play, pesquisar". Adicionar › Música now makes the card **`music`** (`{ name, service }`, `music::paint`),
two tabs:

- **Spotify** (`spotify.rs`): Orkestri's own Spotify app (client id `6c20d3b7ea2b4af79779946632acf406`, Development
  mode, redirect `http://127.0.0.1:43019/callback`, Web API), PKCE S256 with no secret; the refresh token sealed in the
  preference `spotifyRefresh` (Spotify rotates it: `State::rotated` is sealed again). A remote: what plays
  (`GET /me/player`, every 3 s while shown), play/pause/next/previous, search (tracks and playlists, limit 8: the API's
  maximum is 10 since February 2026), the person's playlists, the device list and transfer; the sound is a Spotify app
  the person has open, and the API plays only for Premium. Development mode admits the app's owner and up to 25 users
  added in its dashboard (User Management).
- **YouTube Music**: no public API. "Abrir YouTube Music" makes the player portal beside the card
  (`create_beside`); the card's search loads `music.youtube.com/search?q=` in it, reads the rows
  (`ytmusic-responsive-list-item-renderer`: title, second line, its page; pictures from the video id) and a press loads
  that row's page, which plays it.
- The pill opens the same view above itself (`corner`, its panel), so the UI mode has it too.
- Agents: `orkestri code "Música" now|play [song | playlist name | spotify:uri]|pause|next|prev|search|playlists|devices|device`
  (`desktop_host::code_op`, `spotify::agent`).
- Checked: the PKCE challenge against RFC 7636's example and the API answers read (test
  `spotify_answers_become_the_cards_rows`); in the dev build the card's two tabs, the YouTube Music portal made from the
  card, a search shown with pictures, a row pressed playing, the pill's panel. Spotify's sign-in needs the owner's
  account.

### Providers, YouTube Music played here (1.2.0, owner request 2026-11-28, BUGS #386)

The owner: "a ideia era tocar direto daqui nativo", "se precisa de outra coisa aberta não vale", "gostei do spotify,
deixa um + e você adiciona o provedor, e aí escolhe sabendo das limitações", "dar um jeito de fazer login no google e
ficar logado no bloco da música". The card is now `{ name, providers, service }`: its **+** lists the providers with
what each can and cannot do (`PROVIDERS`), a press adds or takes one off (never the last); an older card keeps its
`service` as its one provider (`providers_of`, test `a_card_keeps_its_providers_and_an_old_one_its_service`).

- **YouTube Music** (`ytmusic.rs`), no page behind it, as vivi-music does: search, a playlist's songs and the person's
  playlists from InnerTube (`music.youtube.com/youtubei/v1/search|browse`, client WEB_REMIX; the "Songs" filter; rows
  `musicResponsiveListItemRenderer`, playlists `musicTwoRowItemRenderer`, `songs_of`, test
  `innertube_rows_become_songs`), about 0.6 s a search. A press plays: yt-dlp (downloaded once from its releases into
  `<profile>/apps/yt-dlp`, `yt-dlp -U` when a fetch fails) fetches format 140 (AAC, `<temp>/orkestri-music/<id>.m4a`,
  the 30 newest kept, the next song fetched ahead) and rodio (`mp4` feature: symphonia's AAC and MP4) plays it on a
  thread of its own; back, play/pause, next, the bar seeks, the list goes on by itself. **Entrar com Google** makes a
  portal beside the card at Google's sign-in, in the portals' shared login (BUGS #387: a login already made there is
  found at once); every 1.5 s it reads its music.youtube.com
  cookies (`webview::cookies_of`, WebView2's cookie manager), keeps them sealed (`ytmusicCookies`) when they hold a login
  (`SAPISID`), and deletes the portal (no press: vivi-music's way); signed in, the API calls carry the cookies and their `SAPISIDHASH`
  (`Authorization`, the person's playlists, `FEmusic_liked_playlists`) and yt-dlp gets them as a cookies file. Linux:
  search and play, no sign-in yet (ponytail in webview_unix.rs).
- **Spotify**: as before (Premium, Development mode: the accounts added to the app).
- **Mídia do PC** (`sysmedia.rs`): what plays in any app, read every 1.5 s: Windows' Global System Media Transport
  Controls (title, artist, the app by its id, playing, the thumbnail's bytes as a picture file named by its format), Linux's
  `playerctl` (MPRIS); its buttons pressed there. A song without a cover gets the first YouTube Music song of its title
  and artist's picture (`with_cover`).
- The pill shows what plays (Orkestri's own player, else Spotify, else the system's), its cover too, whenever the
  extension is on and something plays or a music card exists.
- Agents: `orkestri code "Música" ...` on the provider shown (`music::agent`): YouTube Music `now | search text | play
  [n | text] | pause | next | prev | playlists`, Spotify's as before, Mídia do PC `now | play | pause | next | prev`.
- Checked in the dev build: the card's tabs and its + with the limits, a search with covers, a song played here
  (yt-dlp downloaded, the bar moving, paused), Spotify added with its playlists, Mídia do PC showing a browser's
  video with its cover ("Tocando no Navegador"), the sign-in portal made and Pronto answering "Ainda não entrou" before a
  login. The Google sign-in itself needs the owner's account.

## Servo, a portal engine (built 2026-12-09, BUGS #537)

The owner wanted portals off Chromium ("todo motor do meu seja só firefox"). Gecko cannot be embedded on Windows
(GeckoView is Android only, the old XULRunner embedding is gone); Servo, a Rust engine published as the `servo` crate,
can. It ships as the extension `orkestri.servo`, so only who wants it downloads it:

```json
"kinds": ["app"], "permissions": ["process", "network", "files"],
"contributes": { "cards": [{ "id": "servo", "kind": "portalEngine", "os": "windows", "path": "bin",
                             "controller": { "command": "${appPath}/servo-host.exe" } }] }
```

- **The program** is `orkestri-rs/servo-host`, a project of its own outside the app's workspace (`cargo build --release`
  there: about 7 minutes the first time, 112 MB, nothing to install besides Visual Studio's C++ tools; SpiderMonkey comes
  prebuilt). One process for every Servo portal, one Servo view per card, drawn by software. Its main.rs documents the
  protocol: JSON lines in (`open`, `resize`, `load`, `back`, `forward`, `reload`, `focus`, `mouse`, `wheel`, `key`,
  `text`, `eval` with `async` for a promise, `shot`, `logs`, `dialog`, `close`), JSON lines out (`frame`, `url`,
  `history`, `title`, `loading`, `cursor`, `dialog`, `popup`, `crashed`). `--profile <folder>` keeps cookies and logins
  (`<profile>\servo\profile`, one for every Servo portal); `--user-agent` sets Servo's.
- **Frames** go through a file each page's program maps and the app maps read-only: 16 bytes (frame number, width,
  height) and the RGBA pixels. Windows refuses to resize a file someone maps, so each size is a file of its own, named in
  every `frame` event.
- **The app** (`servo_view.rs`): `portal.rs` draws a portal whose `engine` is `"servo"` through it while the extension is
  installed, enabled and prepared (`servo_engine`), else through Chromium; `webview.rs` asks it first for a Servo page
  (address, history, act, asked, answer, shown), and `portal_ops::serve` sends it the agents' steps: a script's promise is
  waited for (Servo answers with the promise itself), the DevTools protocol's mouse, key and text events become Servo
  input, the other protocol calls (file upload) are refused with a line that says to use Chromium.
- **Measured quirks**, kept in the code: text typed as a composition's end typed nothing (it goes as keys); Servo's
  wheel deltas are up-positive; resizing the context before the page left the viewport as it was; starting a script
  from another script's answer panics Servo.
- **Known limits**: some sites fail in Servo (the Formify app shows "Something went wrong"); a `<select>`'s list, the
  page's DevTools and the element picker are Chromium's only; copy goes through the page's selection.
- **Publishing**: zip the package (manifest, README.md, `bin/servo-host.exe`; about 42 MB, under the registry's 50 MB),
  then as any package: a release asset of the registry, `node tools/registry.mjs add`, `index`.

## WebAssembly plugins: measured cost, recommendation

A probe (release, `opt-level = "s"`, thin LTO, strip; one module that adds two numbers and calls one host function,
called 1 000 000 times; this machine):

| Runtime | Executable | Working set | 1M calls |
| --- | --- | --- | --- |
| none (baseline) | 0.12 MB | 4.3 MB | |
| wasmi 2.0 (interpreter) | 1.7 MB (+1.6) | 5.1 MB (+0.7) | 146 ms |
| wasmtime 50 (Cranelift JIT, `runtime`) | 7.7 MB (+7.6) | 7.8 MB (+3.4) | 41 ms |

Capability API (sketch): plain core wasm, one import `ork.call(ptr, len) -> handle` taking JSON messages, gated by the
manifest's permissions: `card.open` (a portal or a note card), `command.register` + `menu.add` (rows in the canvas and
`@` menus), `terminal.write` / `terminal.onOutput` (a terminal the person linked), `storage.get/set` (per extension,
with a quota), `http.fetch` (`network`). CPU limited by fuel (wasmi) or epochs (wasmtime), memory by `ResourceLimiter`.

Recommendation: **not now**. Kinds (a) and (b) cover the owner's examples (themes, presets, prompts, VS Code inside
Orkestri). A plugin is only useful with a stable, versioned capability API, and the UI is immediate-mode egui, so a
plugin cannot draw its own UI without a widget protocol yet. When it comes: wasmi first (small, no JIT, fuel metering),
wasmtime only for a CPU-heavy plugin.

## Registry

The public repository `MatheusSMA/orkestri-extensions` (published 2026-11-19; its README is the contributors' guide):

```
index.json, index.json.sig        written and signed by a maintainer after each merge (the registry key, below)
publishers/<name>.json            { "key": "<ed25519 public key, base64>", "github": "<login>" }
extensions/<id>/                  orkestri-extension.json, README.md, icon.png, release.json (+ CHANGELOG.md)
tools/registry.mjs                the checker CI runs, and keygen / add / index (Node, no dependencies)
.github/workflows/check.yml       CI on every pull request and push
```

`release.json` pins the package: `{ version, package (https URL), size, sha256, signature }`. Packages are release
assets: the first ones are in the release `packages-2026-11-19` of the registry (orkestri.sepia, orkestri.files; the
python-kit and vscode-web packages there are no longer in the index, owner's request), `orkestri.vscodium` in
`packages-2026-11-19b`; an outside publisher may host its zip at any stable https address (its own release), pinned
by the sha256. Contributions by pull request: the first PR of a publisher adds
`publishers/<name>.json`; each version PR updates `extensions/<id>/` with `node tools/registry.mjs add <zip> <key> <url>`.

The checker cannot be `ext-pack`'s Rust (this repository is private), so `tools/registry.mjs` is a standalone Node
mirror of `ork_ext::validate` (plus registry rules: unknown manifest keys, description length, folder files, icon) with
its own tests; keep the two in step when a rule changes. A pull request is checked by the base branch's copy of it.
CI checks:

- the manifest rules, folder = id, `release.json` = the manifest's version, version newer than the last;
- the PR author is the publisher's registered GitHub login; the package downloaded, its size and sha256 as pinned, its
  signature verified with the registered key; the manifest in the zip byte for byte the folder's;
- size: zip at most 50 MB, unpacked at most 200 MB; no links, `..`, absolute paths or zip64; a `contributions`
  package holds only data files (json, md, png, svg, txt, and the files a theme's backdrop names: jpg, jpeg, webp,
  gif, mp4, 20 MB each, BUGS #118), no executables;
- `agents` present: `false` or `{ "manual": "<file>" }`, the file in the package, UTF-8, 4 KB at most (BUGS #63);
- a controller (BUGS #94): each app of a package whose manual offers `orkestri code` ops has `controller` (or only
  `typeRun`), and every `contributes.cards` entry has one; `openFile` and `cli` are gone (2026-11-20);
- an editor opens the workspace's folder (BUGS #93): an app with `openFolder` names `${folder}` there and in `args`;
- services and item cards (BUGS #102): `service` is `true`, of a web app; an item app is `{ id, name, icon, item }`,
  `item` a service app of the package; a `serviceBlock` card (BUGS #110) is `{ id, kind, service }`, `service` a
  service app of the package;
- "no surprises": a new permission, `network`, a new or changed app command/args/env/setup/controller or program `download`, a server bound to anything but
  127.0.0.1, a publisher key change, or files outside `extensions/` and `publishers/` fail the check until a maintainer
  adds the label `permissions-reviewed`;
- `index.json` untouched by a PR; on `main`, `index.json` is exactly the index of the folders and its signature
  verifies.

Two signatures, both ed25519 over exact bytes: the registry key signs the index (so it vouches for the publishers' keys
and hashes), the publisher's key signs the package (so the registry cannot change a package without the publisher).
The app verifies both: `ork_ext::load_index` fetches `<index>.sig` and verifies it with `REGISTRY_KEY`
(`crates/extensions/registry-public.txt`, built in); the registry's own index must verify, another index without a
`.sig` (a local test index) is shown with its publishers' keys dropped, so its packages install as unsigned (asked).
Keys (32-byte ed25519 secrets in base64, the format `ext-pack` reads): the registry's at
`%USERPROFILE%\.orkestri\registry-signing\private.key`, the `orkestri` publisher's at
`%USERPROFILE%\.orkestri\publisher-orkestri\private.key`, both outside every repository and made with
`node tools/registry.mjs keygen` (which refuses to overwrite one). A lost registry key means a new app build with a new
public key; keep copies somewhere safe. After a merge: `node tools/registry.mjs index <registry key>` checks everything,
writes `index.json` and `index.json.sig`; commit both.

ponytail: index.json and its `.sig` are two fetches of raw.githubusercontent.com (cached about 5 minutes each): right
after an index update one may be the new copy and the other the old one, refused until both refresh; a single signed
envelope if that ever bites.

Compared with VS Code's marketplace (Microsoft's service, usable only by Microsoft products, publishing with tokens,
server-side scanning and marketplace-applied signatures) and Open VSX (Eclipse's open server used by VSCodium,
namespace claims, publishing by token, no per-version review): this is the Homebrew/winget/Flathub model, a git
repository with reviewed PRs. Transparent, free to host, every permission change seen by a person; slower to publish.
It fits a small catalogue; an Open VSX-like server is the step if volume ever demands it.

## In the app

The store, **Loja** (BUGS #62, #70): its own row in the sidebar (the `store` glyph, above the usage), or Ctrl+Shift+X,
turns the sidebar's top into the store, as VS Code's Extensions view (no separate screen; the canvas stays beside it):
a back arrow to the workspaces, a search over both tabs (name, id, author, description), "Instalar de arquivo…" (the
archive button, a zip), the heading, the tabs **Instaladas** / **Disponíveis** and the list. Every entry shows its icon,
its name and version, "por <publisher>" and what it brings, one line of its description; a press on it expands it in
place (the whole description, what it may do, the signature of an index entry, Desinstalar). **Instaladas** starts
with **Orkestri Essentials** (the Orkestri icon, by Orkestri), which expands into a switch per optional module, the only
place modules are switched (`modules::switches`, the `modules` preference; Settings has no Módulos tab, BUGS #73), then the **Central de
temas** (BUGS #71, its Abrir opens the theme center, themes.md). Then it lists
`<profile>\extensions\<id>\` (a broken one shows why), each with its switch (enable/disable) and its actions ("Usar
tema", "Abrir <app>", "Parar"). "Usar tema" sets the theme center's choice, the preference `appTheme` (one choice for
the whole app, `extensions::use_theme`), and says "Tema em uso ✓" while `appTheme` names it. **Disponíveis** reads
an index (a path or an address, kept in `<profile>\extensions\state.json`, the field at the foot of the tab) and offers
Instalar / Atualizar.

Nothing the store does blocks the window (BUGS #70): the index is read on a thread as soon as the store opens
(`load`), a package is fetched, checked and unpacked on a thread (`install_entry`, `install_file`), each with the kit's
`spinner` in the list meanwhile ("Carregando extensões…", "Baixando e conferindo…"), and a window app's preparation shows
its progress beside a spinner. Every process `ork_ext` starts (curl, bsdtar, an app, its setup steps) goes through
`quiet`, with CREATE_NO_WINDOW: Orkestri is a GUI program with no console, so a console program it starts without that
flag gets a console window of its own (the two that flashed on opening the store were curl reading `index.json` and
its `.sig`). A test keeps `quiet` the only way that crate makes a process.

Where an extension is used (BUGS #64): each app of an installed, enabled extension is a row of the canvas menu's
Adicionar, after a rule, with its glyph (`extensions::usable`); choosing it makes its card centred where the menu was
opened. Disabled or uninstalled, its rows are gone.

- **Install**: download → size, sha256 and signature checked → unpacked by the system's bsdtar into `.staging-*`
  (its defaults refuse `..`, absolute paths and writes through links) → unpacked size and manifest checked, and it must
  be the id and version its index entry names → the person is asked when it requests permissions or is unsigned
  (title, what it can do in plain words, signed by whom) → moved into place by a rename → its apps and cards prepared
  (below). A zip from a file is unsigned: always asked. The package is kept by its sha256
  (`<profile>\extensions\.downloads\<sha256>.zip`): installing it again does not fetch it.
- **Update**: an index version newer than the installed one shows Atualizar; the old version's contributions are taken
  out, its programs ended, the folder replaced, the new ones put in, then prepared as an install. A signed update that
  asks for no permission the installed version lacked goes in without asking (BUGS #419). "Atualizar todas (N)", over
  both tabs while any update waits, installs each in turn (`extensions::update_all`, the `queue`).
- **Update by itself** (BUGS #648): each start reads the index and puts in what is newer, under the same rule (signed,
  no new permission); what would have to ask stays as Atualizar in the store, and nothing is said when offline. An
  extension with nothing running goes in at once and its open page cards reload; one with a program running, or with a
  card kind of its own (a kernel may run), waits as `.next-<id>` for the next start (`ork_ext::later`, `take_later`), so
  nothing in use stops.
- **Uninstall** asks first ("Desinstalar <name>?"); the switch beside each extension disables it with no question.
- **Disable / uninstall**: contributions out, its programs ended, its themes leave the theme center (`themes::refresh`);
  uninstall also clears `appTheme` when it named one of its themes, and removes the folder. Enabling it again prepares it
  as an install (at once when nothing is missing).
- `state.json`: `disabled`, `index`, `apps` (last port and token of each app),
  `contributed` (the prompts it saved, to delete them later). Its old `theme` (the store's own choice before the theme
  center) is moved into `appTheme` the first time the app reads it.

### Installing means ready (owner request 2026-11-19, BUGS #88)

The owner installed WezTerm and Alacritty and their first cards still showed "Baixando…": the package was "Instalada"
the moment its folder was in place, while each program's preparation went on behind it, shown only in the other tab;
and preparations ran one at a time for every app, so a terminal's waited behind n8n's `npm install` (minutes) or
Jupyter's `pip install`, its card saying "Baixando WezTerm… 0 / 63 MB" the whole time. Now:

- **One operation, one progress.** Instalar, Atualizar and switching a disabled extension on show on its entry, in
  both tabs: the package ("Baixando e conferindo…"), the permissions box, then for each app or card with a `download`,
  `runtime` or `setup`: each file ("Baixando Zed (1 / 2)… 12 / 63 MB"), then each step ("Preparando Zed: passo 1 de
  2…"). Only then does Disponíveis say "Instalada" and the store "Instalada: <id>". Different apps prepare side by side
  (one preparation per app at a time, `ork_ext::prepare`).
- **Opening a card never downloads.** A card's start only checks (`ork_ext::prepared`: the program's folder marked with
  its sha256s, every setup step recorded; nothing fetched, nothing run) after waiting for its own app's preparation
  if one is going (the card shows that progress). Not prepared (a failed install, files deleted): a window app's card
  says "<name> não está pronto…" with **Preparar**, which runs the preparation (its progress in the card) and then
  starts it; the store's entry shows the same state.
- **A failed step** shows why on the entry with **Tentar de novo**, which resumes: a download already verified is not
  fetched again, and the setup steps that succeeded are not run again (`<dataPath>\.setup-<app>` holds the key and how
  many steps are done).
- **Downloads are kept by sha256** in `<profile>\apps\.cache\<sha256>`, checked (size, sha256) before each use, a bad
  one removed and fetched again: reinstalling, updating to a version that pins the same file, or a retry never fetch
  the same file twice. Uninstalling keeps them, as it keeps the unpacked programs (`<profile>\apps\<app>\<version>`).
- **Orkestri starting** checks every enabled extension the same way (at once when it is ready) and resumes an install
  it was closed in the middle of.
- **Restart**: when the old folder cannot be replaced because something still holds it (Windows keeps a folder that is
  the working folder of a process that has not ended yet; a window of Explorer in it), the update waits as
  `<profile>\extensions\.pending-<id>` and the entry says "Reinicie o Orkestri para terminar" with **Reiniciar
  Orkestri**, which restarts it as an update of Orkestri does (the quit sequence, then the same program again, the
  workspaces as they were); the new version is put in place as the extension list is read again. An uninstall in the
  same case is done at once for the app (gone from the list, its programs ended) and its folder removed at the next
  start. Ended programs usually let go within half a second, which `ork_ext::commit` waits for first.

For an extension author: nothing to declare. Make each `setup` step safe to run again after it failed half way (a
retry runs the failed step from its start), and keep downloads pinned (`sha256`), which is what the cache goes by.

### Safety now

Contributions run no code, and every value is validated (colours, ids, prompt files inside the folder, UTF-8, at most
256 KB). An app runs with the person's rights: its permissions are a consent, not a sandbox, except what the job object
enforces (the tree ends with it). Next steps for a real sandbox: job limits (memory, CPU rate, process count) from the
manifest, then AppContainer with capabilities mapped from the permissions (`network` → internetClient, `files` →
broad file access), which is the only way to deny a native program the network.

## Files

- `crates/extensions` (`ork-ext`): manifest rules, installed list, stage/commit/uninstall, index, download, sha256,
  ed25519, the job-object launcher; `src/bin/ext-pack.rs` packs a folder of extensions into zips and a signed-entry
  `index.json` (what a publisher and the CI run). Tests: `cargo test -p ork-ext`.
- `crates/app/src/extensions.rs`: the store's sidebar panel (`sidebar`, drawn by `shell::sidebar` while it is open), the theme, contributions in and out, app cards, window apps started on a
  thread (fetch, start, window caught).
- `crates/app/src/native_window.rs` (a window app's window over its card), `crates/app/src/cards/app_window.rs` (its
  card), `crates/app/src/app_bridge.rs` (Orkestri's side of the bridge, `orkestri code` and the zoom); `tools/native.py` (info, composed screenshot, posted typing, keys and clicks for test runs off screen).
- `extensions-samples/`: `orkestri.sepia` (theme), `orkestri.files` (python `http.server` in a card),
  `orkestri.vscodium` (VSCodium as a window app), `orkestri.lucid-volcano` (two navy themes, Lava and Magma, from Marcos
  Gabriel's Lucid Volcano for VS Code: its palette only, the original states no licence), `orkestri.duck-mode` (two
  themes, Duck in the Dream and Duck in the Lake, from MEvesalTR's Duck Mode! for VS Code, MIT), `orkestri.neon-sunset`
  (a dark theme in the GTA VI sunset palette with an 8 s animated canvas backdrop, `media/sunset.mp4`, rendered by
  `tools/neon-sunset.py`), `orkestri.n8n` (n8n, a local
  web tool on Node.js, its `launch.js` the template for another one); each with its 128×128 `icon.png`. All are
  published in the registry.
- `extensions-samples/orkestri.zed`, `orkestri.wezterm`, `orkestri.alacritty`: Zed, WezTerm and Alacritty as window
  apps (each program downloaded from its own release when installed, pinned by sha256); published too.
- `extensions-samples/orkestri.jupyter`: the notebook cells, unlocked (`contributes.cards`), on a portable Python it
  brings inside its package (BUGS #86, #90: `tools/jupyter-python.py` builds that `python/`); published too.
- `extensions-samples/orkestri.drawio`: draw.io, a page per card (BUGS #117: `drawio.exe` from `server/`, the card's
  page in `page/`); published too.
- `extensions-samples/orkestri.ssh`: the SSH card, a remote computer by its address (unlocked, `bin/ssh-panel.exe`
  from `controller/`, Windows' OpenSSH client underneath); not published yet.

- `extensions-samples/orkestri.docker`: Docker's containers in the native `docker` card it unlocks (2.0.0; its
  controller `docker-panel.exe` from `controller/`).

- `extensions-samples/orkestri.music`: the music card with its providers (YouTube Music played here, Spotify, Mídia do
  PC) and the corner pill (`music`, 1.2.0).

- `extensions-samples/orkestri.handy`: Handy as the dictation (`dictation`, 1.1.0; Windows' MSI unpacked, Linux's
  AppImage extracted).

- `extensions-samples/orkestri.figcraft`, `photocraft`, `anicraft`, `filmcraft`, `vectorcraft`, `gridcraft`,
  `wordcraft`, `deckcraft`, `soundcraft`: the ArtCraft apps as window apps agents drive (BUGS #393; written by
  `craft-control/make_packages.py`, controller from `craft-control/`). 1.2.1 adds `views` (BUGS #406): an app's
  `views: { result, tools }`, each `[op, ...words]` of its controller, gives its card the eye/wrench switch between
  the result only and the full tool (`cards/app_window.rs`, `resultView` on the card, cleared when the program starts
  again). 0.1.109 (BUGS #407): the eye also in the card's header; an agent's card starts in the result view, put on
  each run of the program; `orkestri code "App" view result|tools`; a view may be `["file", text]`, written to
  `orkestri-view.txt` in the card's instance folder (ReaCut reads it as ORKESTRI_VIEW_FILE). Page apps' cards show the
  app's glyph and name and no web tools (`extensions::page_app`).
- `extensions-samples/orkestri.token-meter`: unlocks `tokenMeter` (BUGS #395), the pill of tokens, cost and context
  over each agent terminal (`crates/app/src/meter.rs`); nothing runs.
- `extensions-samples/orkestri.uptime`: unlocks `uptime` (BUGS #403), the Uptime card reading an Uptime Kuma status
  page from outside (`cards/lists.rs`); nothing runs. Before 0.1.107 it was built in.
- `extensions-samples/orkestri.print3d` 1.1.0–1.3.0: the 3D viewer page app plus OrcaSlicer as a window app (the copy under
  Program Files, else the official portable 2.5.3 zip). OrcaSlicer draws its own title bar: `native_window::framed`
  takes a captionless popup with a sizing frame, system menu and min/max boxes as a main window (BUGS #403).
  1.3.0 (BUGS #415): a chat column and a Fatiar tab. A page app of an installed extension (its page under
  `<profile>\extensions`, checked by its https name in local-pages.json) may `postMessage('orkestri:say:<text>')`: web
  messages are on for that page only, taken only from its own address, and the text is typed on one line into the first
  terminal linked to the card (`extensions::say_heard`), with the file to answer in: `<workspace>/.orkestri/cards/<card>.md`.
  Every other page keeps messages off. Slicing is the agent's: OrcaSlicer's CLI on the K1C system profiles plus a user
  process override that `inherits` one of them (it must name `compatible_printers`).
- `extensions-samples/orkestri.reacut` 1.1.0: ReaCut built with Orkestri's colours by the registry repo's
  `build-reacut.yml` (`tools/reacut`: every stylesheet colour reads `ORKESTRI_THEME_FILE`); it names
  `CRAFT_SUITE_DIR`, so `sync_craft_themes` writes it the theme.

Try it:

```
cargo run -p ork-ext --bin ext-pack -- extensions-samples target/store-index target/store-key.txt
TARGET=target/dev PORT=5760 tools/shot.sh shot.png ORK_DATA=<copy of a data folder>
# Loja > Disponíveis > Índice: target/store-index/index.json > Carregar
```

### Measured in the slice

- `orkestri.files` (python `http.server`): 23 MB working set; ready in about 3 s (Python's own start on this machine).
- `orkestri.vscode-web` (VS Code 1.146 `serve-web`, removed 2026-11-19 for `orkestri.vscodium`): worked in a card,
  but downloaded about 690 MB of server on first start and ran about 570 MB of server processes plus 280 MB of
  WebView2 page.
- No new crate in the dependency graph (`sha2`, `ed25519-dalek`, `base64`, `uuid` were already in it).

## Left

- Kinds (a) planned rows (texts, roles, skills, partituras, settings); plugin kind (c).
- Apps: a window app does not start with Orkestri (its card shows its Abrir until pressed; a web app starts with its
  cards since BUGS #83); job limits; extension data and downloaded programs are kept on uninstall (n8n's 2.6 GB too).
- Contributions go through the store's methods from the panel; behind the desktop contract (`extensions.*` methods)
  when a second screen needs them.
- Texts of the panel: the newer ones are in `own-texts.json` (`store.*`), the older ones still inline Portuguese/English
  pairs (`tools::pick`).
