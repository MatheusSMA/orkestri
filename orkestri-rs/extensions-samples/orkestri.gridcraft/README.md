# GridCraft

[GridCraft](https://github.com/storytold/gridcraft) by ArtCraft, a spreadsheet (an Excel-like editor: formulas, charts, tables), as its own window inside an Orkestri card: no web
page, no server you open. MIT or Apache-2.0. Not made or endorsed by ArtCraft.

- **Installing it** downloads `gridcraft-0.19.1-windows-x64-portable.zip` from GridCraft's GitHub release, checked against its
  pinned size and sha256, unpacked into Orkestri's own folder. Nothing is installed on the computer.
- **Each card** runs its own GridCraft, started with `--control <port>` on 127.0.0.1 only and a token Orkestri makes for it (`GRIDCRAFT_CONTROL_TOKEN`).
  The person sees only the window; the port is how the card's agents reach it.
- **Agents** (`AGENTS.md`): `orkestri app "GridCraft" [file]` opens the card beside the agent, linked to it;
  `orkestri code "GridCraft" run|call|commands|shot` drives it, each step shown at once.
- **The controller** (`controller.exe`, source in `extensions-samples/craft-control/`, shared by the nine Craft
  packages): speaks GridCraft's JSON-lines control protocol (`--auth line`).
