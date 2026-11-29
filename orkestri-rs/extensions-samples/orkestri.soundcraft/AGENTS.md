SoundCraft is a digital audio workstation (tracks, mixer, MIDI, effects). Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "SoundCraft" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "SoundCraft" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "SoundCraft" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "SoundCraft" commands [search]`: every command with its parameters; search before guessing a name.
- `shot [file.png]`: a picture of its window, to check your work (open the PNG).

Files: .scraft (imports audio, MIDI, video; bounces wav, aiff, flac). Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `run session.open {"path":"C:/x/a.scraft"}`
- new: `run session.new {"name":"Song"}`
- save: `run session.save_as {"path":"C:/x/a.scraft"}`
- example: `run track.new {"count":2,"format":"stereo"}`

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
