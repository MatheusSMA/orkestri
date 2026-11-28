A WezTerm card is an Orkestri terminal. Linked to you, `orkestri list` shows it under Agents (or under Linked as
`Name (terminal)`); use that name:

- `orkestri code "WezTerm" run "npm test"` types the line into its shell and presses Enter (`sent: npm test`). It
  does not wait for the command: read the screen afterwards.
- `orkestri code "WezTerm" read` (or `orkestri check "WezTerm"`) answers the last 40 lines of its screen (the visible
  part, not the scrollback).

## Orkestri inside it

The shell in a WezTerm card is that card's terminal: `orkestri list`, `orkestri ask "Name" "message"`, `orkestri see`,
`orkestri note`, `orkestri reply`, `orkestri open` work in it as in a native terminal, and so does an agent you start there (Claude
Code, Codex), with the same skills. `orkestri ask "WezTerm" "…"` from a linked terminal types the message into it on
one line and presses Enter, once its program has run 10 s (Orkestri cannot tell when it is at a prompt): ask an agent
running in it; a plain shell takes messages with `orkestri receive` instead.

`orkestri draw "Board" --svg board.svg` works in it too: a white board beside the card, linked to it, the same
name redrawing it; `orkestri see "Board"` gives its PNG.

It is the person's terminal: they see what you type there. `open`, `editors` and `problems` are not offered.
