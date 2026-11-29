ReaCut is a video editor (timeline, clips, text, transitions, keyframes, MP4/MOV export). A ReaCut card linked to you is
listed by `orkestri list` as `ReaCut (app)`.

- `orkestri app "ReaCut" [C:/abs/project.reacut]`: its window in a card beside you, linked to you; with a project file
  (absolute path) it opens that file, and a different file starts the card again on it.
- `orkestri code "ReaCut" path` prints the card's `ReaCut.exe` (the card must be open).

Editing by tools goes through ReaCut's own MCP server: `ReaCut.exe --reacut-plugin` speaks MCP over stdio. Register it
once in your own client with the printed path, then start a new session so the tools load:

- Claude Code: `claude mcp add reacut -- "<path>" --reacut-plugin`
- Codex: `codex mcp add reacut -- "<path>" --reacut-plugin`

That server is a second ReaCut, hidden, with its own session: it is not the card's window, and edits do not flow
between them live. So the person can follow:

1. Show its window: `reacut_panel_command` `{"action":"desktop","revision":<rev>}` (it opens as a separate window,
   outside the canvas), and check your work with `reacut_screenshot`.
2. Or hand the result to the card: `reacut_output_folder` (the person picks a folder in a dialog, once per session),
   `reacut_save` `{"revision":<rev>,"name":"cut-v1"}`, then `orkestri app "ReaCut" <folder>/cut-v1.reacut`.

Work loop:

- `reacut_state` first: revision, assets, tracks, clips, selection. Every edit names the latest revision; on a stale
  revision read the state again.
- `reacut_import` `{"paths":["C:/abs/clip.mp4"]}` only files the person gave you (no paths opens their file picker).
- `reacut_edit` `{"revision":<rev>,"actions":[...],"summary":"..."}`: up to 40 actions, one undo step. Use
  `reacut_propose_edit` when the person wants to review first.
- `reacut_control` play, pause, seek `{"command":"seek","time":12.5}`, undo, redo.
- Export: `reacut_export_start` `{"revision":<rev>,"name":"final","format":"mp4"}`, then poll `reacut_export_status`.

Limits on Windows: `reacut_transcribe` and ReaCut's text to speech are macOS-only (they answer that they are missing).
Native dialogs (file picker, output folder) appear on the person's screen and wait for them.

Opened by you (`orkestri app "ReaCut"`), the card shows only the video player (the person may switch it): `orkestri code "ReaCut" view tools` shows the editor, `view result` only the player. Until the project has clips the player shows "Aguardando um projeto…".
