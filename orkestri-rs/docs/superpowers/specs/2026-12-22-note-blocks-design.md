# The note as blocks

## What was asked
The owner (2026-12-22): make the canvas note like Anytype's, nicer to write in, starting in larger letters. Chosen: a large
title on the first line, a `/` menu, a bar on selection, no visible Markdown signs, and a real block editor for it.

## What it is
- `note_doc.rs` is the model: a note is a list of blocks (kind, depth, text, marks) with a selection across them, undo, and
  every edit. It knows nothing of the screen and has the tests.
- `note_view.rs` draws the blocks and hears the mouse and the keyboard as one field, so a selection goes across blocks.
- `cards/sticky_note.rs` (and a page of a note stack) shows it; `editor.rs` still holds the text and stores it.

## The file stays Markdown
Agents, the phone, coop and the PDF read the same `.md` file, one line a block. A block that was not touched is written back
as it was read. What Markdown has no sign for:

| Block | Line |
|---|---|
| Toggle, closed / open | `- ▸ text` / `- ▾ text`, its content indented by four spaces |
| Callout | `> 💡 text` |
| Line break inside a block | `<br>` |
| Text colour, background | `<span style="color:#…">`, `<span style="background-color:#…">` |
| Underline | `<u>` |

A text written by another (an agent, a guest) while the note is open is read again, the caret kept where it was. What is
being typed at that moment wins, as before.

## Known limits
- A table is edited as its Markdown while the caret is in it.
- The text of an input method shows once committed, not while composed.
- Undo starts again when another writes in the note.
