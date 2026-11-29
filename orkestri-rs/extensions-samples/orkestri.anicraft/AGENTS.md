AniCraft is a 2D animation editor (timeline, frames, tweens, a Flash-like editor). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "AniCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "AniCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "AniCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "AniCraft" commands [search]`: every command with its parameters; search before guessing a name.
- No window picture: `run` an export of a frame to PNG and open it.

Files: .anicraft (opens .fla/.xfl, imports svg; exports png, gif, apng, webp, svg, lottie, mp4, webm). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `run file.open {"path":"a.anicraft"}`
- new: `run file.new {"width":1280,"height":720,"fps":24}`
- save: `run file.save_as {"path":"a.anicraft"}`
- example: `run draw.rect {"x":10,"y":10,"w":50,"h":50}`

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
