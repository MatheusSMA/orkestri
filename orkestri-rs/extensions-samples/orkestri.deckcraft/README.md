# DeckCraft

[DeckCraft](https://github.com/storytold/deckcraft) by ArtCraft, presentations (a PowerPoint-like editor), as its own window inside an Orkestri card: no web
page, no server you open. MIT or Apache-2.0. Not made or endorsed by ArtCraft.

- **Installing it** downloads `deckcraft-0.20.0-windows-x64-portable.zip` from DeckCraft's GitHub release, checked against its
  pinned size and sha256, unpacked into Orkestri's own folder. Nothing is installed on the computer.
- **Each card** runs its own DeckCraft, started with `--control <port>` on 127.0.0.1 only.
  The person sees only the window; the port is how the card's agents reach it.
- **Agents** (`AGENTS.md`): `orkestri app "DeckCraft" [file]` opens the card beside the agent, linked to it;
  `orkestri code "DeckCraft" run|call|commands|shot` drives it, each step shown at once.
- **The controller** (`controller.exe`, source in `extensions-samples/craft-control/`, shared by the nine Craft
  packages): speaks DeckCraft's JSON-lines control protocol (`--auth none`).
