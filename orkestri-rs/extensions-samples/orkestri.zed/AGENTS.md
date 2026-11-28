A Zed card linked to you is listed by `orkestri list` under Linked as `Name (app)`; use that name:

- `orkestri code "Zed" open src/main.rs:42` opens a file at a line (`:column` optional; a relative path is from your
  folder) in that card's Zed, through its go-to-file prompt. It answers `opened <path>` once Zed shows the file.

That is all Zed offers from outside: no list of open editors, no selection, no problems (`editors`, `read`,
`problems` and `run` answer that they are not offered). Read and edit the files on disk as usual; Zed reloads a file
changed on disk. The person sees what you open there.
