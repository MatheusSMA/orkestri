# Installing Orkestri

`OrkestriSetup.exe` is a single file, written in Rust (`crates/setup`), that installs Orkestri for the current user on
Windows 10/11 x64. It needs no administrator rights.

## For users

### Install

1. Download `OrkestriSetup.exe` and open it.
2. Windows may show **"Windows protected your PC"** (SmartScreen, "unrecognized app"): the installer is not signed with a
   code-signing certificate. Click **More info**, then **Run anyway**.
3. The window shows the folder Orkestri goes to; **Alterar pasta…** (Change folder) picks another one (Orkestri goes to an
   `Orkestri` folder inside it). Click **Instalar** (Install). A bar follows the copy; at the end, **Abrir o Orkestri**
   (Open Orkestri) starts the app. A failure shows its message and **Tentar de novo** (Try again).

What it does:

- The app goes to `%LOCALAPPDATA%\Programs\Orkestri\orkestri-next\` (or `<chosen folder>\Orkestri\orkestri-next\`).
  The folder must be writable without administrator rights (not `Program Files`); the setup says so before copying.
- Your data (chats, terminals, settings) lives in `profiles\orkestri-next\` beside the app folder
  (`%LOCALAPPDATA%\Programs\Orkestri\profiles\orkestri-next\` by default), never inside it. Orkestri creates it the first
  time it starts.
- "Orkestri" shortcuts in the Start Menu and on the Desktop.
- An entry in Settings > Apps > Installed apps.

The texts are in Portuguese, or in English when the Windows display language is English.

Installing again (a newer setup, or the same one) replaces only the app folder, where it already is (no **Alterar
pasta…** then); your data stays. If Orkestri is open, the setup asks you to close it first (also from the tray icon).

### Portable

`Orkestri-<version>-portable.zip` (beside the setup in each release) needs no installer: unpack it anywhere (a USB
drive too) and open `Orkestri\app\Orkestri.exe`. Its data goes to `Orkestri\profiles\` beside `app`, so the whole
`Orkestri` folder moves as one. No shortcuts, no entry in Installed apps, no automatic updates: a newer version is a new
zip whose `app` folder replaces the old one (keep `profiles`).

Portals (web pages inside Orkestri) need the Microsoft Edge WebView2 Runtime. It comes with Windows 11 and most Windows 10
machines; if it is missing, the setup says so at the end and links Microsoft's installer
(<https://go.microsoft.com/fwlink/p/?LinkId=2124703>).

### Portal logins

A portal stays signed in like a browser that restores its session. Its login (portal menu › Login, and the Login field
of a new portal) is the card's own (**Deste cartão**, the default of a new portal, as in the original app), the
workspace's (**Compartilhado no espaço de trabalho**: one sign-in serves every portal of the workspace that shares it;
**Um login para todos os portais deste espaço** moves them all there, each signing in once more, and a new portal of
that workspace then joins it), or the one every portal shares (**Compartilhado em todos**, also every portal made before
the choice existed).

With Settings › Dados › **Manter o login dos portais** (on by default):

- Sign-ins outlive a restart. WebView2 drops a cookie without an expiry (a session cookie, what most sites sign in with)
  when its browser ends, so Orkestri saves each one again with an expiry of 400 days (the longest a browser keeps any
  cookie) after each page load, every minute while a portal is open, and as Orkestri quits. Cookies with their own
  expiry were always kept, even when Orkestri is killed.
- The browser offers to save a password signed in with ("Salvar sua senha") and fills it on the next visit, in the
  portals that share that login.
- The trade-off: a site that meant its sign-in to end with the browser (a bank, a shared machine) stays signed in, up to
  400 days or until it is forgotten. Turn the setting off for that: session sign-ins then end when Orkestri closes (the
  ones already kept stay until forgotten) and no password is offered.

Everything stays in the profile beside the app, `profiles\orkestri-next\WebView2\EBWebView\WV2Profile_portal-<card id>`,
`…portal-ws-<workspace id>` or `…portal-global`; cookies and passwords are encrypted by the browser for the Windows user
and Orkestri never reads them. An update, or the profile folder copied on the same Windows account, keeps every login; on
another account or computer they cannot be read. **Esquecer login…** (portal menu) clears that login's cookies, site
data and saved passwords (not the cache) and reloads the portals that share it. Deleting a portal card removes its own
login (at the next start, since its page holds it until then); a workspace's login goes with the workspace, and the
shared one with Settings › Dados › Limpar dados dos portais.

### WSL terminals

A workspace can run its terminals in a WSL distribution: **Executa em** in the new-workspace box (and in Editar Espaço de
Trabalho) lists `WSL · <distro>` for each distribution `wsl -l -q` names (Docker Desktop's own `docker-desktop*` are
left out). It is greyed, with the reason beside it, when no distribution is installed or Settings › Geral › Ambientes ›
WSL is off (on by default; off, every terminal runs on this computer again). The choice is the workspace's `wslConfig`
(`{ "distribution": "<name>" }`; a `"user"` added by hand is used too) and counts from each terminal's next start. A
terminal follows its workspace unless its own **Executa em** (Novo/Editar Terminal) says Local or another distribution
(`inheritsWorkspaceEnvironment: false` and its own `wslConfig`), so WSL and Local terminals can share a canvas and talk.

- A terminal is `wsl.exe -d <distro> --cd <folder>`: the distribution's default shell as a login shell, in the card's
  folder as Linux names it (`C:\x` is `/mnt/c/x`, `\\wsl.localhost\<distro>\p` is `/p`, `~` and Linux paths stay; none:
  the Linux home). An agent card's command (Claude Code, Codex...) is typed into that shell, so the agent must be
  installed in the distribution. Colours, resizing, `@`/`@@` (Arquivo types `/mnt/c/...` paths), ask/reply, restart and
  resume work as in a Local terminal.
- `orkestri` works inside: before the first terminal of a distribution starts, Orkestri writes a two-line script
  `/usr/local/bin/orkestri` there (as root, which WSL allows; a file of that name that is not Orkestri's is left alone)
  that runs the Windows `bin\orkestri.exe` named by `ORKESTRI_CLI`. `/usr/local/bin` is on the search path of every
  shell, login or not, whatever a profile does with PATH (Alpine's `/etc/profile` resets it), so agents' own shells find
  it too. The terminal's variables cross with `WSLENV` (`ORKESTRI_PIPE`, `ORKESTRI_TERMINAL_ID`, `ORKESTRI_WORKSPACE_ID`,
  `ORKESTRI_CLI/p`, and `WSL_DISTRO_NAME/w` back to Windows). Paths given to `open`, `draw --svg` and `--file` are
  turned into Windows ones (`/mnt/c/x` is `C:\x`, any other is `\\wsl.localhost\<distro>\...`).
- Not in WSL: the memory limit (the core sees only `wsl.exe`, so it reports the terminal as not measured), the chat
  view's reading of the agent's own transcript (the chat keeps the framed prompt), `orkestri recruit` (refused: "local
  terminals only"), floors' worktrees, and the skills (installed in the profile's Windows home, not the distribution's).

### Updates

Orkestri checks the public releases (<https://github.com/MatheusSMA/orkestri-releases>) when it starts and every 6
hours. A newer version opens the "O que há de novo" panel: its notes in three parts (Novidades, Correções and Novas
extensões, each new extension a row that opens it in the store), then **Baixar e instalar** (the download, checked
against the release signature) and **Reiniciar e instalar**. Orkestri closes, a copy of it beside the app folder
(`orkestri-next.updater`) swaps the folder (the previous one stays as `orkestri-next.prev`) and opens the new version,
which shows its notes once; meanwhile a small Orkestri window shows the update going in. Your data is beside the app folder and is not touched. A download that does not match the
signature is thrown away. Settings › Atualizações shows the version, checks by hand and opens the panel again (**O que
há de novo › Ver**); the arrows beside the version in the panel go through the notes of earlier versions, which the app
carries with it.

### Uninstall

Settings > Apps > Installed apps > Orkestri > Uninstall (or run `uninstall.exe` in the install folder,
`%LOCALAPPDATA%\Programs\Orkestri\` by default).
It removes the app, the shortcuts and the entry. It asks whether to also delete your data; by default the data is kept,
so installing again later finds everything as it was.

### Scripted install

`OrkestriSetup.exe /S` installs silently (exit code 0: installed, 1: failed, 2: Orkestri is running from the install
folder). `uninstall.exe /S` uninstalls silently and always keeps the data.

## For maintainers

### Build

```
powershell -File orkestri-rs/tools/pack.ps1 [-Target target/pack] [-Dist dist]
```

builds `orkestri-rs/dist/orkestri/` (the app folder) and then `orkestri-rs/dist/OrkestriSetup.exe` (`-Dist` names another
folder; pack refuses while an Orkestri runs from the folder it would replace). The setup's build script
(`crates/setup/build.rs`) embeds every file under the folder named by `ORK_SETUP_PAYLOAD` (pack.ps1 sets it to
`dist/orkestri`), uncompressed, and takes `DisplayVersion` from `version.json`. Built without that variable
(`cargo build`, `cargo test --workspace`) the setup is empty and refuses to install.

Both executables carry the Orkestri icon (`crates/app/assets/orkestri.ico`): `crates/app/icon_res.rs` writes it as a `.res`
that each build script hands to the linker beside the manifest. The app also uses `crates/app/assets/orkestri-taskbar.png` as its
window, taskbar and tray icon.

### Test

```
[DIST=dist] bash orkestri-rs/tools/setup-test.sh
```

runs the built setup on a throwaway root (`orkestri-rs/target/installer-root`) through the hidden `--root <dir>` flag:
install, the installed app starts off screen and creates its data beside the app folder, a running app blocks the setup,
an upgrade keeps the data, the uninstall keeps the data and removes the rest. With `--root` the setup registers as
"Orkestri (teste)" and puts the shortcuts under the root, so the real install, Start Menu and Desktop are never touched;
the test entry in `HKCU\...\Uninstall` is removed at the end.

The window is one for the setup, the uninstaller and the updater (`crates/setup/src/lib.rs`; `paint.rs` draws it in the
introduction's colours, Geist and the mascot, at the monitor's scale). `cargo test -p ork-setup` checks its layout, text
fitting and contrast;

```
python orkestri-rs/tools/setup-shots.py <OrkestriSetup.exe> <out> <scale> [<Orkestri.exe>]
```

takes a picture of each screen (and of the update window, given an Orkestri.exe) on a desktop of its own, on throwaway
roots: `docs/owner-reports/119-setup-*.png` are its pictures at 100% and 150%.

### Releasing an update

```
powershell -File orkestri-rs/tools/release.ps1 -Version 0.2.0     # build and sign; publishes nothing
powershell -File orkestri-rs/tools/release.ps1 -Publish           # publish what was built
```

The version lives in `orkestri-rs/version.json` (`-Version` sets it); the notes are the section `## 0.2.0` of
`RELEASE_NOTES.md`, written as its top says (the parts `### New`, `### Fixes` and `### Extensions`, an extension as
`- <id>: <one line>`, or a plain bullet list); the script refuses a section in neither form before it builds anything. The same section, in Portuguese, goes in
`RELEASE_NOTES.pt-BR.md` (BUGS #158); both are signed into the manifest (`notes`, `notesPt`) and the panel shows the
one of the app's language.
The app carries that file, so a section belongs in it before the build. The script runs `pack.ps1`, then
`ork-release pack` (`crates/desktop/src/bin/ork-release.rs`, the same code `updates.rs` verifies with): `orkestri-<version>.tgz` and `latest.json` (the manifest, its notes, size and
sha256, signed with Ed25519) in `dist/release-<version>/`, beside `OrkestriSetup.exe`. A package the key built into the
app does not verify is refused there. Without `-Publish` it prints the `gh` commands; with it, it creates the public
repository once (`gh repo create --public --add-readme`), the release `v<version>` with the three files (`--latest`),
and checks that the feed answers it.

- Feed: `https://github.com/MatheusSMA/orkestri-releases/releases/latest/download/` (`updates.rs FEED_URL`): GitHub
  redirects `latest/download/<file>` to the asset of the latest release, and the app's `curl` follows it.
- Key: the private key is `%USERPROFILE%\.orkestri\release-signing\private.key`, outside every repository; keep a copy
  somewhere safe (a password manager): an install trusts only the public key built into it
  (`crates/desktop/release-public.pem`), so a lost key means the next version reaches people only through a new setup.
  `ork-release keygen <private> <public>` made it and refuses to overwrite one.
- An `update-config.json` beside `Orkestri.exe` (`{ "feedUrl", "publicKey" }`) replaces the built-in feed and key
  (tests, a private channel) and is carried over by each update. Builds outside an `orkestri-next` folder never update.

### Signing

The setup and the app are not signed, so SmartScreen warns on first download until the file builds reputation. Signing
needs a code-signing certificate (OV or EV; EV clears SmartScreen at once) and `signtool` from the Windows SDK.
`tools/pack.ps1` marks the two places: sign `Orkestri.exe` and `bin/orkestri.exe` before the setup is built (so the
installed files are signed), then sign `dist/OrkestriSetup.exe` itself.
