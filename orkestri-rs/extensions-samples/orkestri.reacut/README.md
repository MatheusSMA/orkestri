# ReaCut

[ReaCut](https://github.com/Xiangyu-CAS/ReaCut), the open-source AI video editor (a CapCut alternative, Electron), as
its own window inside an Orkestri card. MIT. Not made or endorsed by ReaCut's authors.

- **Installing it** downloads two files named in `orkestri-extension.json`, each checked against the size and sha256
  GitHub publishes for it: ReaCut's Windows installer from its v0.9.1 release (`ReaCut-0.9.1-x64-Setup.exe`, 146,912,994
  bytes, sha256 `3ccda03a…d71e74a9b`, also in the release's `SHA256SUMS-windows.txt`) and 7-Zip's standalone console
  extractor `7zr.exe` 26.06 from 7-Zip's official GitHub release (`ip7z/7zip`, 600,064 bytes, sha256 `e80db2da…175891bc`).
- **Setup** runs `7zr x -t7z` on the installer. It is an electron-builder NSIS installer whose payload,
  `$PLUGINSDIR\app-64.7z`, is stored uncompressed inside it; 7-Zip's 7z reader finds that archive in the file (offset
  152,953) and unpacks ReaCut (242 files, 549 MB: `ReaCut.exe`, `resources\app.asar`, `resources\media-tools` with
  FFmpeg) into `<profile>\apps\reacut\0.9.1\reacut`. The installer never runs, so nothing is installed on the computer.
  The installer stays beside it (140 MB) for a later preparation.
- **A ReaCut the person installed** (`%LOCALAPPDATA%\Programs\ReaCut`, the installer's default) is used instead, and
  nothing is downloaded.
- **Each card** runs its own ReaCut with its settings, recovery files and caches in the card's folder of the extension's
  data (`REACUT_USER_DATA`). `${file}`: `orkestri app "ReaCut" <abs path>.reacut` opens that project.
- **Agents** (`AGENTS.md`): ReaCut's own MCP server is `ReaCut.exe --reacut-plugin` (stdio; the upstream
  `plugin/scripts/launch.py` proxy only looks for a macOS app, so the agent registers the program directly). That
  server is a separate hidden ReaCut with its own session (`%APPDATA%\ReaCut-Plugin\sessions\<uuid>` unless
  `REACUT_USER_DATA` is set in the agent's MCP entry), not the card's window: an agent shows its window
  (`reacut_panel_command` `desktop`, outside the canvas) or saves a `.reacut` that the card then opens. The controller
  (`cmd.exe echo`) only prints the card's `ReaCut.exe`, so the agent can register it.
- ReaCut checks for updates only when asked (Help › Check for Updates opens the browser); it never installs itself.

Licences: ReaCut is MIT (Xiangyu-CAS/ReaCut; its third-party notices ship inside the app); 7-Zip's `7zr.exe` is LGPL-2.1
(Igor Pavlov). Both are downloaded from their authors' own release pages, never redistributed by this package.
