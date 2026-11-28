# Roadmap (owner, 2026-11-18)

Order agreed with the owner: finish the fixes of `BUGS-20261118.md` first, then:

1. **Updates for everyone.** An ed25519 key pair: the private key stays off the repository (owner's machine / CI
   secret), the public key ships inside the app. Releases are published to a public GitHub repository (the source repo
   is private), the app checks that feed, downloads, verifies the signature and replaces its folder (updater already
   ported from the Electron app: `crates/desktop/src/updates.rs`). `tools/pack.ps1` signs and uploads.
   The update is offered in a "what's new" panel like the original Maestri's (owner request): the release notes of the
   new version and the button to download and install. Build it from an owner screenshot of that panel.
   **Prepared 2026-11-19, not published** (the owner approves publishing): key at
   `%USERPROFILE%\.orkestri\release-signing\private.key` (public half in `crates/desktop/release-public.pem`, built into
   the app), feed `https://github.com/MatheusSMA/orkestri-releases/releases/latest/download/` (`updates.rs FEED_URL`),
   `tools/release.ps1` (build, sign, notes from `RELEASE_NOTES.md`; `-Publish` creates the repo and the release), the
   staged release applied at the next start by a copy of the exe beside the install (`updates.rs at_start`).
   **To do: match the panel to the owner's screenshot.** `whats_new.rs` (Own) was built from the design-system kit
   without one: a centred card (title, version, the notes in the note editor's Markdown styling, a foot with "Agora
   não" / "Baixar e instalar", then the progress bar, then "Reiniciar e instalar"; after the update, once, "Versão X
   instalada" and OK). Captures: `docs/references/updates/`.
2. **Modules.** Essentials always on: canvas, terminals, notes, workspaces, agents. Optional, switched in
   the store's Orkestri Essentials and not loaded when off: drawing, file tree, portal, bands, floors, routines, partituras.
3. **Store with real extensions, open to contributors** (like the VS Code marketplace). Not only themes: extensions that
   change the app, e.g. VSCodium or the Warp terminal inside Orkestri. Needs: a package format with a manifest and
   permissions, a plugin runtime (to decide: WebAssembly plugins with a capability API, plus "app" extensions that host
   another program's window or web UI in a card), a public registry repository where people contribute by pull request
   with automatic checks, packages signed and served from releases. Design and first slice (2026-11-19): `docs/store.md`.
4. **A view without the canvas.** Same tools, simplified layout (sidebar + tabs/splits), reusing the cards.

## Not built yet: two rows of the composer's `@` menu (owner, 2026-11-19, bug 46)

They stay in the menu, faded and marked "Indisponível", until built.

- **Novo Portal de Dispositivo** (an Android emulator or phone screen in a card). Design: a portal kind `device` whose
  card shows the device's screen and sends taps, swipes and keys to it. Source of frames and input: `adb` of the
  Android SDK (found on PATH or in Settings › Agentes), `adb exec-out screenrecord --output-format=h264 -` decoded to
  frames (or `screencap -p` at a few frames a second as a first step) and `adb shell input tap/swipe/text/keyevent`
  for input; `emulator -list-avds` / `emulator -avd NAME` to start an emulator, `adb devices` for phones. The agent
  side: `orkestri device screenshot|tap X Y|swipe|type TEXT|key NAME|tree` (the last through
  `uiautomator dump`), linked like a portal. Size: about 2 weeks (screencap first version 4–5 days; h264 stream,
  device picker, agent commands and tests the rest). Risks: decoding h264 without a new heavy dependency, phones that
  need USB debugging authorised by the person.
- **Usar computador** (the agent operates the person's computer). Design: the core offers `orkestri computer
  screenshot|click X Y|type TEXT|key COMBO|scroll|windows`, implemented in the app with Windows APIs
  (`BitBlt`/DXGI capture for screenshots, `SendInput` for mouse and keyboard, `EnumWindows` for the window list),
  each session asked to the person first ("Codex quer controlar o computador: Permitir / Negar"), a visible border
  and a stop button while it runs, every action logged in the terminal's chat. Size: about 1.5–2 weeks (capture and
  input 3 days, permission flow and safety UI 3 days, CLI, skill text and tests the rest). Risks: safety (it must
  never run without the person's yes, and must stop on any real mouse movement), high-DPI coordinates.
