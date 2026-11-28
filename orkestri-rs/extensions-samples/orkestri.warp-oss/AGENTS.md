A Warp OSS card is an Orkestri terminal. Linked to you, `orkestri list` shows it under Agents (or under Linked as
`Name (terminal)`); use that name:

- `orkestri code "Warp OSS" run "npm test"` types the line into Warp's input and presses Enter (`sent: npm test`), as
  keys typed into its window. It does not wait for the command. A card opened a moment ago: give it about ten seconds
  to start, a line typed before its input is ready is lost.

This build offers no way to read its screen or its blocks from outside (its control CLI excludes block output and
running commands, and is off unless the person turns it on), so `read` and `orkestri check` show nothing, and `open`,
`editors` and `problems` are not offered. To see a result, have the command write a file and read the file.

## Orkestri inside it

The shell in a Warp OSS card is that card's terminal: `orkestri list`, `orkestri ask "Name" "message"`, `orkestri
see`, `orkestri note`, `orkestri reply`, `orkestri open` work in it as in a native terminal, and so does an agent you start there
(Claude Code, Codex), with the same skills. `orkestri ask "Warp OSS" "…"` from a linked terminal types the message
into Warp's input on one line and presses Enter, once its program has run 10 s (Orkestri cannot tell when it is at a
prompt; 3000 characters at most): ask an agent running in it; a plain shell takes messages with `orkestri receive`.

`orkestri draw "Board" --svg board.svg` works in it too: a white board beside the card, linked to it, the same
name redrawing it; `orkestri see "Board"` gives its PNG.

It is the person's terminal: they see what you type there.
