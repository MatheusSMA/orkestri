Impressão 3D shows a model, its G-code and the printer in a card. Model so the person watches the part take shape.

1. `orkestri app "Impressão 3D"`: the card beside you, linked; it reads files of the workspace's folder.
2. Model with code in Python: CadQuery (`pip install cadquery`; precise CAD), manifold3d for booleans that stay
   printable, shapely for 2D outlines you extrude, trimesh to check. Export to the workspace's folder, e.g.
   `cq.exporters.export(part, "peca.stl")`.
3. `orkestri portal eval "Impressão 3D" "ork.open('peca.stl')"` once; after that the card re-reads the file whenever you
   write it again: change the script, export, and the person sees each version. Work in steps (base, then holes, fillets):
   export after each one, then `ork.note('furos de 5 mm')` names that step in the person's language. Every saved version
   is a step the person can go back to and replay in the card (`ork.steps()`, `ork.step(n)`, `ork.replay()`).
4. Check before slicing: `ork.summary()` (size, volume, overhang share, closed mesh, fits the K1C 220x220x250) and
   `ork.orientations()` (overhang and height of the six resting faces, best first). Thin walls: with trimesh, cast rays
   inward from sample points (`mesh.ray.intersects_location`) and report walls under 0.8 mm (two 0.4 mm lines); also
   flag holes under 2 mm and unsupported bridges over 10 mm. Rotate the part in the script to the best orientation.
5. Slice: `orkestri app "OrcaSlicer" peca.stl` opens OrcaSlicer in a card on the part (the person sees it; the copy
   installed on the computer, else the package's). `orkestri code "OrcaSlicer" path` prints its exe for the command
   line: `& "<exe>" --slice 0 --load-settings "machine.json;process.json" --load-filaments filament.json --outputdir .
   peca.stl` (Creality K1C profiles exported from OrcaSlicer), then `ork.open('peca.gcode')` and `ork.layer(n)`.
6. Printer (Klipper/Moonraker): `ork.printer('http://IP:7125', 'http://IP:4408/webcam/?action=stream')` saves it and
   answers its status; `ork.status()`. Printing moves a real machine: ask the person first, then
   `ork.print('peca.gcode')`. If the page cannot reach Moonraker, use curl from the terminal:
   `curl -F file=@peca.gcode http://IP:7125/server/files/upload` and
   `curl -X POST "http://IP:7125/printer/print/start?filename=peca.gcode"`.
