# Keyboard shortcuts (BUGS #80)

Every key the Electron Orkestri hears, plus the original Maestri's default keymap the owner asked for ("os mesmos do
maestri"), and where each lives in the Rust app. Ctrl means the Ctrl key; Alt the Alt key.

Sources:
- **E**: the Electron Orkestri (`orkestri/ui/src`): `shortcuts.js`, `shell/AppShell.jsx`, `canvas/Canvas.jsx`, the
  cards. Its desktop process has no application menu (`Menu.setApplicationMenu(null)`), so no menu accelerator exists.
- **O**: the default keymap the owner was used to (`command` is Ctrl on Windows). E listed most of these actions in Settings › Atalhos as unavailable, with no keys.
- **Own**: the Rust app's.

"Terminal focused" says what a press does while a terminal's screen has the keyboard:
- *typed*: the terminal sends it to the program and nothing else happens. This is E's rule for its window shortcuts:
  xterm sends a key it knows (Ctrl with a letter, an arrow, Tab, `\`; Alt with a key) and stops it there
  (`settings/shortcuts.rs` `typed`). A press xterm does not send (Ctrl with a digit, `=`, `-`, `,`; Ctrl+Shift with a
  letter; Ctrl+Alt, which is AltGr on Windows) reaches the window and acts.
- *acts*: the shortcut is heard before the terminal, which never types it.

No shortcut acts while a dialog or the settings are open (E: `[aria-modal="true"]`), except Ctrl+comma and the zoom
keys, which E does not hold back either. While a shortcut is being recorded in Settings › Atalhos every key belongs to
its button.

## Settings › Atalhos (changeable)

A row is rebound by pressing its button and then the keys (Escape leaves it; a key needs Ctrl or Alt), cleared with
its ×. Keys given to one row are taken from the row that had them (`shortcuts.js` `rebind`). Stored under
`preferences.shortcuts.<action>Shortcut`.

| Section | Row | Default keys | Source | Does | Terminal focused | Rust |
| --- | --- | --- | --- | --- | --- | --- |
| Navegação de espaços de trabalho | Próximo espaço de trabalho | Ctrl ↓ | E, O | the next writable workspace (round the end) | typed | `shell.rs` `keys` |
| | Espaço de trabalho anterior | Ctrl ↑ | E, O | the previous one | typed | `shell.rs` `keys` |
| Navegação de elementos | Zoom para a seleção | Alt Ctrl \ | E (no keys), O | the camera on the selected cards, at 100% | acts | `canvas/mod.rs` `key` |
| | Próximo elemento | Ctrl Tab | O (`nextTerminal`) | Own: the next card in reading order is selected and shown; simple view: the next tab | acts | `canvas/navigate.rs`, `simple/mod.rs` |
| | Elemento anterior | Ctrl Shift Tab | O (`prevTerminal`) | the previous one | acts | same |
| | Alternar foco | Ctrl \ | O (`zoomToggle`) | Own: the keyboard into the selected terminal's screen (simple view: the focused pane's), or back out | acts | `canvas/navigate.rs`, `simple/mod.rs` |
| | Elevar elemento | none | O (`lift`, no keys) | Own: the selected cards in front | acts | `canvas/navigate.rs` |
| | Próximo elemento conectado | Alt Ctrl → | O | Own: the same walk among the selected card and the cards linked to it | acts | `canvas/navigate.rs` |
| | Elemento conectado anterior | Alt Ctrl ← | O | the previous one | acts | `canvas/navigate.rs` |
| Notificações | Ir para a próxima notificação | Ctrl Shift A | O (`jumpToAttention`) | Own: the next notification's card | acts | `shell.rs` → `notifications.rs` |
| | Mostrar todas as notificações | Alt Ctrl A | O | Own: the list of notifications, shown or hidden | acts | `shell.rs` → `notifications.rs` |
| Ações (own section) | Apagar elemento | Ctrl W | O (`deleteElement`) | the terminal whose screen has the keyboard, else the selection, goes after the question the delete control asks (strokes at once); a text being typed keeps the key; simple view: the focused pane's card goes as its tab's × makes it go (a running terminal asks first) | acts | `canvas/navigate.rs`, `simple/mod.rs` |
| | Conectar elemento | Ctrl L | O (`connect`) | the link mode of the one selected card (its tool bar's Conectar) | acts | `canvas/navigate.rs` |
| | Mostrar partituras | Ctrl Shift L | O (`partituras`) | the Partituras panel, shown or hidden | acts | `shell.rs` |
| | Mostrar minimapa | Ctrl Shift M | O (`minimap`) | the minimap, shown or hidden | acts | `canvas/navigate.rs` |
| | Organizar seleção | Ctrl Shift T | O (`tidy`) | the selection arranged (the selection menu's Organizar) | acts | `canvas/navigate.rs` |
| | Mostrar andares | Ctrl Shift \ | O (`floorOverview`) | the floors list, shown or hidden | acts | `canvas/navigate.rs` |
| | Modo foco | Ctrl Shift F | Own (BUGS #84) | the selected card takes the whole window (canvas or simple view), or gives it back | acts | `focus.rs` |
| | Mencionar no terminal | Ctrl Shift 2 (Ctrl with the `@` key) | Own (BUGS #99, #105) | the `@` picker at the cursor of the native terminal with the keyboard, as `@@` opens it; on the selected card of an extension's terminal (Warp, WezTerm, Alacritty), its picker at the card's bottom left, also while its program has the keyboard (below) | acts (xterm sends nothing for it; the program never gets it) | `cards/terminal/mention.rs` |
| Modo simples (own, BUGS #68) | Próxima página / Página anterior | Ctrl PgDn / Ctrl PgUp | Own | the next / previous page | acts | `simple/mod.rs` |
| | Dividir painel à direita / para baixo | Ctrl Shift D / Ctrl Shift E | Own | splits the focused pane | acts | `simple/mod.rs` |
| | Fechar painel | Ctrl Shift W | Own | closes the focused pane | acts | `simple/mod.rs` |

The simple view has no canvas: zoom to selection, the connected elements, raise, connect, minimap, arrange and floors
act on the canvas only; there a terminal with the keyboard gets those keys.

## Fixed keys

| Keys | Where | Does | Terminal focused | Source | Rust |
| --- | --- | --- | --- | --- | --- |
| Ctrl , | everywhere, also over a dialog | opens the settings on Geral | acts (xterm does not send it) | E `AppShell.jsx` | `shell.rs` `keys` |
| Ctrl T (Alt allowed) | canvas | the new-terminal box | typed | E `Canvas.jsx` | `canvas/mod.rs` `key` |
| Ctrl Shift J | canvas, simple view | the chat view of the terminal with the keyboard, or of the one selected terminal, or its screen again | acts | E `Canvas.jsx` (capture phase); O `chatTerminalSwap` has the same keys | `canvas/mod.rs` `input` |
| Ctrl Z / Ctrl Shift Z | canvas, nothing being typed | undoes / redoes the last step (E: removed strokes; Rust also an Organizar) | typed | E `Canvas.jsx` | `canvas/mod.rs` `key` |
| Ctrl 0 | canvas | zoom 100% | acts | E `Canvas.jsx` | `canvas/mod.rs` `key` |
| Ctrl = / Ctrl + | canvas | zoom in one step | acts | E | same |
| Ctrl - | canvas | zoom out one step | acts | E | same |
| Escape | canvas | leaves the text of a card, clears the selection, the armed tool and the link mode, ends placing a card | typed (the program needs it) | E `Canvas.jsx` | `canvas/mod.rs` `key` |
| Escape twice (400 ms) | focus mode | leaves it; one Escape stays the card's (its terminal, page or program; a page's and a program's are seen by a keyboard hook held only in focus mode) | acts (and typed) | Own (BUGS #84) | `focus.rs` |
| Delete / Backspace | canvas, nothing being typed | the selection: strokes at once, cards after the question | typed | E `Canvas.jsx` | `canvas/mod.rs` `delete_selected` |
| Escape | a dialog, a menu, the floors list, a box | closes the one on top | — | E `Dialog.jsx`, `Menu.jsx`, `Canvas.jsx` | `dialog.rs`, `menu.rs`, boxes |
| ↑ ↓ → Escape | an open menu | moves, opens a submenu, closes | — | E `Menu.jsx` | `menu.rs` |
| ← → ↑ ↓ Escape | the link pill | moves between its buttons, closes | — | E `LinkPill.jsx` | `canvas/link_pill.rs` |
| Ctrl S | file editor card | saves the open file | — | E `FileEditorCard.jsx` | `cards/file_tree.rs` |
| Alt ↑ ↓ (Ctrl Shift ↑ ↓ too) | a note being written | moves the lines selected, with what is under them; the first and the last of an item leave it | — | Own (BUGS #663) | `note_view.rs` `key`, `note_doc.rs` `nudge` |
| Shift Alt ↑ ↓, Ctrl D | same | doubles them, over or under | — | Own (BUGS #663) | `note_doc.rs` `duplicate` |
| Ctrl Shift K | same | deletes them | — | Own (BUGS #663) | `note_doc.rs` `remove_lines` |
| Delete / Escape | file tree | removes the entry / clears the filter | — | E `FileEditorCard.jsx` | `cards/file_tree.rs` |
| Enter / Escape | rename fields (workspace, group, terminal, stack, band, portal address), text block, composer | keeps / drops the edit; Enter sends a chat or portal message (Shift+Enter a new line) | — | E (each field) | each card |
| Escape / Ctrl-or-Alt key | Settings › Atalhos while recording | cancels / records the keys | — | E `ShortcutsTab.jsx` | `settings/shortcuts.rs` |
| Ctrl Shift X | everywhere | the store | — | Own | `extensions.rs` |
| Ctrl 1…8, Ctrl 9, Ctrl T, Ctrl W | simple view | a browser's tab keys while no row of Atalhos has them (own, BUGS #81) | acts | Own | `simple/mod.rs` |
| `@@` (the second within 400 ms) | a native terminal with the keyboard | the `@` picker (below) | acts on the second `@` | Own (BUGS #99) | `cards/terminal/mention.rs` |
| letters, Backspace, ↑ ↓, Enter or Tab, Escape | the terminal's `@` picker | filter it, unfilter it (closes it when nothing is typed), move, take the lit row, close it | the picker's: the program gets none | Own (BUGS #99, #129) | `cards/terminal/mention.rs` |

## Mentioning from inside a terminal (BUGS #99)

The composer's `@` menu, without the composer: in a native terminal (Orkestri draws its screen, so it owns its keys),
type `@@` quickly or press Mencionar no terminal (Ctrl Shift 2) while typing in the program (Claude Code's prompt,
Codex, a shell). A lone `@` stays the program's: Claude Code and Codex open their own file menu on it. On the second `@`
the picker opens at the terminal's cursor, the second `@` is not typed and the first, already typed, is erased with one
Backspace. A paste holding `@@` is a paste, never the trigger.

The picker has every row of the composer's `@` menu (BUGS #129), with its headings, order, glyphs and filter: TERMINAIS
(each linked terminal by its own name, glyph and colour), CONEXÕES (notes, portals, groups and every other linked item),
CONTEXTO (Prompts…, Arquivo…) and AÇÕES (Nova Nota, Novo Portal while the portals module is on, Notificações, and the
faded Novo Portal de Dispositivo and Usar computador, Indisponível, which do nothing). Typed letters filter it (a letter
that would leave nothing is not taken), ↑ ↓ or the pointer light a row, Enter, Tab or a click take it, Escape or a press
outside close it; no key typed while it is open reaches the program. A list taller than the room beside the cursor goes
on the roomier side, as tall as the window lets it, and scrolls (the wheel; the row lit by ↑ ↓ is scrolled into view).

What a row does there is what it does in the composer. Text goes into the program's input as one paste, bracketed when
the program asked for bracketed paste, with no line end, so nothing runs:

| Row | In the program's input |
| --- | --- |
| a terminal or a connection | the tag the composer sends for that kind (`<orkestri-canvas-agent name="X" />`, `-note`, `-portal`, `-group`, `-item`, from the core's serializer) and a space |
| Nova Nota, Novo Portal | what the composer sends for them, `<orkestri-new-note /> ` or `<orkestri-new-portal /> `: the agent creates one with its commands |
| Arquivo… | the composer's file dialog; each file chosen as its path and a space, in double quotes when it holds a space (`"C:\my files\a.png" `); nothing when it is closed |
| Prompts… | nothing: Settings › Agentes › Prompts opens, as from the composer |
| Notificações | nothing: the notifications panel opens |

The agent reads the tags as the `orkestri` skill explains (`ask` X, `note read` X, `see` X, create a note or portal). In
a plain shell a tag is only text: there `orkestri ask "X" "..."` names X directly.

Extension terminals (WezTerm, Alacritty, Warp) draw their own screens and take their own keys: Orkestri sees neither the
`@@` nor the cursor there. Own (BUGS #105): their card has the same picker instead, opened by the `@` tool of its sub-bar
or by Mencionar no terminal while the card is selected, at the card's bottom left (where the programs keep their
input). While the program has the keyboard, a keyboard hook that Orkestri holds only while such a card is selected hears
the shortcut (the program does not get it) and, while the picker is open, gives it the picker's keys (letters, ↑ ↓,
Enter or Tab, Escape, Backspace; Shift, Ctrl and Alt always go on to the program). Its rows do what they do in a native
terminal; their text (the same tag, request or paths) goes into the program's input with no Enter, the way an ask
reaches that card (its controller's `write`, or typed keys), and the program gets the keyboard back. The picker stays
inside the window (a card running off its bottom puts it at the window's bottom) and scrolls when taller. While the
picker is open the program gets no mouse: a press beside the picker closes it.

## Not ported

From the original's keymap, with nothing in Orkestri to act on: `panToggleShortcut` (H, a hand tool), `filterShortcut`
(Ctrl+P, a command palette), the modifiers `scrollSwitch`, `workspaceJump`, `nodeJump`, `tile` (Ctrl) and `zoomScroll`
(Alt), whose behaviour is not observable from Orkestri's sources, and `alignShortcuts` (all without keys). E's new
note / portal, select all, duplicate, find and sidebar keys do not exist in E or in O.
