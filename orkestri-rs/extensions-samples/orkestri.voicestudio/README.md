# VoiceStudio

[VoiceStudio](https://github.com/debpalash/VoiceStudio) (voicestudio.sh), the open-source, fully local ElevenLabs
alternative (text to speech, voice cloning and design, dubbing, transcription), as its own window inside an Orkestri
card. AGPL-3.0. Not made or endorsed by VoiceStudio's authors.

- **Installing it** downloads two files named in `orkestri-extension.json`, each checked against the size and sha256
  GitHub publishes for it (also in the release's `SHA256SUMS.txt`): the Windows x64 installer of the v0.5.9-beta.11
  release (`VoiceStudio-0.5.9-beta.11-win-x64.exe`, 156,818,124 bytes, sha256 `67e24e42…ba42b50c7`; the newest release,
  a prerelease) and 7-Zip's standalone `7zr.exe` 26.06 from 7-Zip's official GitHub release (`ip7z/7zip`, 600,064
  bytes, sha256 `e80db2da…175891bc`).
- **Setup** runs `7zr x -t7z` on the installer: an electron-builder NSIS installer whose payload,
  `$PLUGINSDIR\app-64.7z`, is stored uncompressed inside it; 7-Zip's 7z reader finds it and unpacks VoiceStudio (1,234
  files, 546 MB: `VoiceStudio.exe`, the backend's Python sources, the bundled `uv.exe`, the CLI) into
  `<profile>\apps\voicestudio\0.5.9-beta.11\voicestudio`. The installer never runs, so nothing is installed on the
  computer; it stays beside it (150 MB) for a later preparation.
- **Its first start is large.** VoiceStudio's own setup screen asks the person to press Install local runtime: its
  bundled uv downloads Python 3.11 and PyTorch (VoiceStudio checks for 9 GiB free; about 5 GiB without an NVIDIA
  card, which gets the CPU build), then the voice model (OmniVoice, 2.3 to 3.3 GB) and any other engines chosen
  there. All of it stays in the extension's data: Electron's folder (`--user-data-dir`, where the runtime goes by
  default), `OMNIVOICE_DATA_DIR` (voices, history, engines) and `OMNIVOICE_CACHE_DIR` (models).
- **One card at a time:** VoiceStudio keeps one instance per data folder, and its backend listens on 127.0.0.1:3900
  (it moves to 4900, 5900… only when Windows reserves that port). A VoiceStudio already answering there (the person's
  own install) is used by the card as is. Closing the card ends the window and its backend.
- **Updates are off** (`VOICESTUDIO_DISABLE_UPDATER`): an update would run the real installer. Update by a new version
  of this extension.
- **Agents** (`AGENTS.md`): curl to the local API (`/generate` saves a take the person sees in its history,
  `/transcribe`), the OpenAI- and ElevenLabs-compatible endpoints, or its MCP server at `/mcp/`, whose file root
  (`OMNIVOICE_MCP_BASE_PATH`) is the card's folder and which writes files instead of base64
  (`OMNIVOICE_MCP_OUTPUT_MODE=files`).
- A VoiceStudio the person installed is not reused (no `installed`): it would get this extension's separate data
  folder and download its runtime a second time.

Licences: VoiceStudio is AGPL-3.0 (debpalash/VoiceStudio; its source is that repository, at tag v0.5.9-beta.11 for
this build); the models it downloads carry their own licences, listed in the app. 7-Zip's `7zr.exe` is LGPL-2.1 (Igor
Pavlov). Both are downloaded from their authors' own release pages, never redistributed by this package.
