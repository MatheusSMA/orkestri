VoiceStudio is a local voice studio (text to speech, voice cloning, voice design, transcription). While its card is
open it serves an API on http://127.0.0.1:3900 (no key from this computer). Open it so the person watches:

- `orkestri app "VoiceStudio"`: its window in a card beside you, linked to you (one VoiceStudio card at a time).
- Ready when `curl.exe -s http://127.0.0.1:3900/health` answers. The first start needs the person: they press
  Install local runtime in the window (a Python runtime, 5 to 9 GB) and install a voice model (OmniVoice, 2 to 3 GB).
  Until then tell them what to click and wait; do not retry in a loop. In PowerShell write `curl.exe`, not `curl`.

Speech into a file (a take saved in the app's history: the person sees it under Recent takes and can play it there):

```
curl.exe -sf http://127.0.0.1:3900/generate -F "text=Hello, this is a test." -F language=en -o out/hello.wav
```

Optional fields: `profile_id` (a saved voice: `curl.exe -s http://127.0.0.1:3900/profiles` lists id and name),
`instruct` (`whisper`, `excited`, `narrator`), `speed` (0.5 to 2), `num_step` (8 fast, 16, 32 best),
`paragraph_gap_ms`. Long text is split into chunks by itself. The first take loads the model: it can take minutes on
a computer without an NVIDIA card.

Transcription (JSON with `text`):

```
curl.exe -sf http://127.0.0.1:3900/transcribe -F "audio=@talk.wav" -F language=pt
```

Compatible APIs, for code that speaks them (their takes may not show in the window; prefer `/generate` while the
person watches):

- OpenAI: `POST /v1/audio/speech` JSON `{"model":"omnivoice","input":"...","voice":"default","response_format":"mp3"}`;
  `POST /v1/audio/transcriptions` form `file=@a.wav`, `response_format` json, text, srt or vtt; `GET /v1/audio/voices`.
- ElevenLabs: base URL `http://127.0.0.1:3900/elevenlabs`, e.g. `POST /elevenlabs/v1/text-to-speech/default`
  JSON `{"text":"..."}` with `?output_format=mp3_44100_128`; `POST /elevenlabs/v1/speech-to-text`.

MCP (optional): `http://127.0.0.1:3900/mcp/` (keep the slash), Streamable HTTP. Claude Code:
`claude mcp add --transport http voicestudio http://127.0.0.1:3900/mcp/`; Codex: `[mcp_servers.voicestudio]`
`url = "http://127.0.0.1:3900/mcp/"` in `~/.codex/config.toml`. Tools: `generate_speech`, `transcribe`,
`clone_voice`, `design_voice`, `list_voices`, `check_health`. The card's folder is the MCP file root: `generate_speech`
writes its file there (`output_path`), and `transcribe` `audio_path` / `clone_voice` `ref_audio_path` read only
from inside it.

Clone a voice only from a recording the person gave you and has the right to use.
