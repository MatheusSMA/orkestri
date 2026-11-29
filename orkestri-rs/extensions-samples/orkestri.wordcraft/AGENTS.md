WordCraft is a word processor (a Word-like editor). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "WordCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "WordCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "WordCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "WordCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .docx (also pdf, odt, rtf, html, md, tex, txt; opens .doc). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `run file.open {"path":"C:/x/a.docx"}`
- new: `run file.new {}`
- save: `run file.saveAs {"path":"C:/x/a.docx"}`
- example: `run text.insert {"text":"Hello"}`

Opened by you, the card shows only the result (the person may switch it): `orkestri code "WordCraft" view tools` shows the tools, `view result` only the result. Open or create the document first: in result view the person sees it, not the start screen.

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
