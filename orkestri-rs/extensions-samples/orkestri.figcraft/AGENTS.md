FigCraft is interface design and prototyping (a Figma-like editor). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "FigCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "FigCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "FigCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "FigCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .figcraft (opens .fig, .penpot, .sketch, .svg; exports png, jpg, svg, pdf, webp). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `run file.open {"path":"C:/x/a.figcraft"}`
- new: `run file.new {}`
- save: `run file.saveAs {"path":"C:/x/a.figcraft"}`
- example: `run node.create {"type":"rectangle","x":100,"y":100,"width":200,"height":120}`

Opened by you, the card shows only the result (the person may switch it): `orkestri code "FigCraft" view tools` shows the tools, `view result` only the result. Open or create the document first: in result view the person sees it, not the start screen.

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
