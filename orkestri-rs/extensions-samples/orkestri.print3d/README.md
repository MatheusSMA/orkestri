# Impressão 3D

A 3D printing bench in an Orkestri card, made for agents that model with code (CadQuery, OpenSCAD, manifold3d) while
the person watches.

- **A page app** (`page/index.html`, `page/viewer.js`, three.js 0.169 in `page/vendor/three`, MIT): no server, no
  browser. The card's address carries the workspace's folder (`files=`), which Orkestri serves to the page by an https
  name of its own (BUGS #399), so the page reads the model and the G-code an agent writes there.
- **Model** (STL, OBJ, 3MF, GLB): placed on a 220 x 220 mm bed (Creality K1C), unsupported overhangs (faces steeper
  than 45° facing down, off the bed) in red, size, volume, overhang share, closed mesh or not, fits or not. The file is
  re-read every 1.2 s: each new export shows at once.
- **Só ver** (1.5.0, owner 2026-11-30): a button in the bar (or `ork.only()`) for a model that is only to be looked
  at: no bed, no overhang marks, no fit, no Fatiar or Impressora tabs; kept per card.
- **Steps**: each version of the model the agent saves is a numbered step at the bottom of the card, named by the agent
  (`ork.note`); a click shows that version again, ▶ replays them all. The latest is live.
- **Agent** (1.4.0, owner 2026-11-30: no agent column in the card): the agent is the terminal linked to the card; the
  person talks to it there. Fatiar types its request into that terminal (the page posts `orkestri:say:`, which Orkestri
  takes only from an installed extension's page); a short line in the card's bar says what was sent. Every OrcaSlicer
  setting (first layer, speeds, shells, seam, ironing, brim, temperatures, fan) is the agent's to set (AGENTS.md).
- **Fatiar**: layer height, infill, walls, supports and filament, then Fatiar: the agent slices with OrcaSlicer's engine
  from the command line (no window), on the K1C's own profiles plus a small override, and opens the G-code here.
- **G-code**: the extruding moves layer by layer (OrcaSlicer's `;TYPE:` comments colour walls, infill, support),
  with a slider, the estimated time and filament.
- **OrcaSlicer** (AGPL-3.0): its own window in a card ("OrcaSlicer" in Adicionar, or `orkestri app "OrcaSlicer" file`): the copy installed under Program Files, else the official portable 2.5.3 zip (193 MB, pinned sha256) unpacked into Orkestri's folder.
- **Printer**: Klipper's Moonraker by its address (status, temperatures, progress), the Imprimir button (two clicks)
  that sends the G-code and starts it, and the camera's MJPEG stream.
- **Agents** (`AGENTS.md`): `orkestri app "Impressão 3D"`, then `orkestri portal eval "Impressão 3D" "ork.…"`:
  `open`, `summary`, `orientations`, `layer`, `view`, `only`, `printer`, `status`, `print`, `files`.
