A VSCodium card linked to you is listed by `orkestri list` under Linked as `Name (app)`; use that name:

- `orkestri code "VSCodium" open src/main.rs:42` opens a file at a line (`:column` optional; a relative path is from your folder)
- `orkestri code "VSCodium" editors` the open tabs, `*` the active one, `(unsaved)` when changed
- `orkestri code "VSCodium" read` the active editor: `path:line:column`, then the selected text, or the whole file
- `orkestri code "VSCodium" problems` the Problems list, `path:line:column severity message (source)`
- `orkestri code "VSCodium" run workbench.action.files.saveAll` runs a VS Code command; more arguments are JSON or text

The person sees what you open there. Edit files on disk as usual; `read` shows unsaved changes too.
