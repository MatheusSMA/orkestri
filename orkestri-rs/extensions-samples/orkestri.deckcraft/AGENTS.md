DeckCraft is presentations (a PowerPoint-like editor). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "DeckCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "DeckCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "DeckCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "DeckCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .deckcraft (also pptx, pdf, png, jpeg, gif; opens .ppt). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `call app.open {"path":"C:/x/a.pptx"}`
- new: `run file.new {}`
- save: `call app.save {"path":"C:/x/a.pptx"}`
- example: `run slide.new {"title":"Hello"}`

Opened by you, the card shows only the result (the person may switch it): `orkestri code "DeckCraft" view tools` shows the tools, `view result` only the result. Open or create the document first: in result view the person sees it, not the start screen.

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
