GridCraft is a spreadsheet (an Excel-like editor: formulas, charts, tables). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "GridCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "GridCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "GridCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "GridCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .xlsx (also csv, tsv, json, html, pdf; opens xls, xlsb, ods). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `call app.open {"path":"C:/x/a.xlsx"}`
- new: `run file.new {}`
- save: `call app.save {"path":"C:/x/a.xlsx"}`
- example: `run cell.set {"cell":"A1","input":"Hello"}`

Result only (the card's eye button does the same): `call ui.set {"ribbonCollapsed":true,"formulaBar":false}`; tools back: `call ui.set {"ribbonCollapsed":false,"formulaBar":true}`.

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
