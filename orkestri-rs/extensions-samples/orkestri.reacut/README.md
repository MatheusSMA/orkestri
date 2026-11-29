# ReaCut

[ReaCut](https://github.com/Xiangyu-CAS/ReaCut), the open-source AI video editor (a CapCut alternative, Electron), as
its own window inside an Orkestri card. MIT. Not made or endorsed by ReaCut's authors.

- **Installing it** downloads `reacut-0.9.1-orkestri-windows-x64.zip` (228,702,626 bytes, sha256 `c4a40f21…7c252437`)
  from the `reacut-orkestri-2026-11-29` release of MatheusSMA/orkestri-extensions: ReaCut 0.9.1 built from its source by
  that repo's `build-reacut.yml`, with one patch (`tools/reacut`): every colour of its stylesheets reads Orkestri's
  theme (`ORKESTRI_THEME_FILE`, rewritten by Orkestri when the canvas's colours change) and falls back to ReaCut's own.
  FFmpeg comes from ReaCut's official v0.9.1 installer (checked by sha256). Unpacked into Orkestri's own folder; nothing
  is installed on the computer.
- **Each card** runs its own ReaCut with its settings, recovery files and caches in the card's folder of the extension's
  data (`REACUT_USER_DATA`). `${file}`: `orkestri app "ReaCut" <abs path>.reacut` opens that project.
- **Agents** (`AGENTS.md`): ReaCut's own MCP server is `ReaCut.exe --reacut-plugin` (stdio; the upstream
  `plugin/scripts/launch.py` proxy only looks for a macOS app, so the agent registers the program directly). That
  server is a separate hidden ReaCut with its own session (`%APPDATA%\ReaCut-Plugin\sessions\<uuid>` unless
  `REACUT_USER_DATA` is set in the agent's MCP entry), not the card's window: an agent shows its window
  (`reacut_panel_command` `desktop`, outside the canvas) or saves a `.reacut` that the card then opens. The controller
  (`cmd.exe echo`) only prints the card's `ReaCut.exe`, so the agent can register it.
- ReaCut checks for updates only when asked (Help › Check for Updates opens the browser); it never installs itself.

Licence: ReaCut is MIT (Xiangyu-CAS/ReaCut; its third-party notices ship inside the app).
