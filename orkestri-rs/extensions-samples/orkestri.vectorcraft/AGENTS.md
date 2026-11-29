VectorCraft is vector art (an Illustrator-like editor). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "VectorCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "VectorCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "VectorCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "VectorCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .vectorcraft (opens svg, svgz, pdf, ai, eps; exports svg, pdf, png, jpg, webp). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `call app.open {"path":"C:/x/a.svg"}`
- new: `run file.new {"width":1024,"height":768}`
- save: `call app.save {"path":"C:/x/a.vectorcraft"}`
- example: `run shape.rectangle {"x":100,"y":100,"width":200,"height":120}`

Result only (the card's eye button does the same): `run view.screenMode {"mode":2}`; tools back: `run view.screenMode {"mode":0}`.

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
