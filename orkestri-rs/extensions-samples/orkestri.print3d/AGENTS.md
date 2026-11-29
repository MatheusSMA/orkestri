Impressão 3D shows a model, its slicing and the printer in a card, with a chat to you beside them. Model so the person
watches the part take shape.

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
5. Chat: what the person writes in the card reaches you as `[Impressão 3D] <text> (Asked in the card ... write your
   reply to <folder>\.orkestri\cards\<card>.md ...)`. Answer by writing that file (short, in their language, replacing
   what it had): the card shows it. Advise on orientation, layer height, infill, walls, supports and filament for the part.
6. Slice without OrcaSlicer's window: the card's Fatiar tab sends you the settings and the exact steps. By hand:
   write `.orkestri/print3d-process.json` as `{"type":"process","name":"orkestri","from":"User","inherits":"0.20mm
   Standard @Creality K1C","compatible_printers":["Creality K1C 0.4 nozzle"], ...overrides}` (layer_height,
   sparse_infill_density "20%", wall_loops, enable_support "1", support_type "tree(auto)"; the base is 0.12mm Fine,
   0.16mm Optimal, 0.20mm Standard or 0.24mm Draft). The exe is `orkestri code "OrcaSlicer" path`, its profiles in
   `resources/profiles/Creality` beside it. PowerShell (the exe returns at once otherwise):
   `Start-Process -Wait -WindowStyle Hidden -FilePath <exe> -ArgumentList '--slice','0','--load-settings','"<profiles>/machine/Creality K1C 0.4 nozzle.json;.orkestri/print3d-process.json"','--load-filaments','"<profiles>/filament/Creality Generic PLA @K1-all.json"','--outputdir','.orkestri/slice','"peca.stl"'`
   (filaments: PLA, PLA Matte, PLA Silk, PETG, ABS, ASA, TPU, PLA-CF). Move `.orkestri/slice/plate_1.gcode` to
   `peca.gcode`, then `ork.open('peca.gcode')` and `ork.layer(n)`. `orkestri app "OrcaSlicer" peca.stl` opens its
   window only when the person asks for it.
7. Printer (Klipper/Moonraker): `ork.printer('http://IP:7125', 'http://IP:4408/webcam/?action=stream')` saves it and
   answers its status; `ork.status()`. The person prints with the card's Imprimir button. Printing moves a real machine:
   from your side ask the person first, then `ork.print('peca.gcode')`. If the page cannot reach Moonraker, use curl:
   `curl -F file=@peca.gcode http://IP:7125/server/files/upload` and
   `curl -X POST "http://IP:7125/printer/print/start?filename=peca.gcode"`.
