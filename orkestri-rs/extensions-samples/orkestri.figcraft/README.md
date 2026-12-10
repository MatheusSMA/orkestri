# FigCraft

[FigCraft](https://github.com/storytold/figcraft) by ArtCraft, interface design and prototyping (a Figma-like editor), as its own window inside an Orkestri card: no web
page, no server you open. MIT or Apache-2.0. Not made or endorsed by ArtCraft.

- **Installing it** downloads `figcraft-0.20.0-orkestri-windows-x64-portable.zip` (FigCraft 0.20.0 built with Orkestri's
  colours) from the registry's release, checked against its pinned size and sha256, unpacked
  into Orkestri's own folder. Nothing is installed on the computer.
- **Each card** runs its own FigCraft, started with `--control <port>` on 127.0.0.1 only and a token Orkestri makes for it (`FIGCRAFT_CONTROL_TOKEN`).
  The person sees only the window; the port is how the card's agents reach it.
- **Agents** (`AGENTS.md`): `orkestri app "FigCraft" [file]` opens the card beside the agent, linked to it;
  `orkestri code "FigCraft" run|call|commands|shot` drives it, each step shown at once.
- **The controller** (`controller.exe`, source in `extensions-samples/craft-control/`, shared by the nine Craft
  packages): speaks FigCraft's JSON-lines control protocol (`--auth field`).
