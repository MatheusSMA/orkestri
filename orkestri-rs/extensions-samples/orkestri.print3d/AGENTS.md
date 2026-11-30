Impressão 3D shows a model, its slicing and the printer in a card; you are the terminal linked to it (the person talks
to you there). Model so the person watches the part take shape.

1. `orkestri app "Impressão 3D"`: the card beside you, linked; it reads files of the workspace's folder.
2. Model with code in Python: CadQuery (`pip install cadquery`; precise CAD), manifold3d for booleans that stay
   printable, shapely for 2D outlines you extrude, trimesh to check. Export to the workspace's folder, e.g.
   `cq.exporters.export(part, "peca.stl")`.
3. `orkestri portal eval "Impressão 3D" "ork.open('peca.stl')"` once; after that the card re-reads the file whenever you
   write it again: change the script, export, and the person sees each version. Work in steps (base, then holes, fillets):
   export after each one, then `ork.note('furos de 5 mm')` names that step in the person's language. The person can go back
   to any step and replay them (`ork.steps()`, `ork.step(n)`, `ork.replay()`). Not for printing: `ork.only()` (no bed).
4. Check before slicing: `ork.summary()` (size, volume, overhang share, closed mesh, fits the K1C 220x220x250) and
   `ork.orientations()` (overhang and height of the six resting faces, best first). With trimesh, report walls under 0.8 mm,
   holes under 2 mm and bridges over 10 mm. Rotate the part in the script to the best orientation.
5. Slice without OrcaSlicer's window: the card's Fatiar tab sends you the settings and the exact steps. By hand:
   write `.orkestri/print3d-process.json` as `{"type":"process","name":"orkestri","from":"User","inherits":"0.20mm
   Standard @Creality K1C","compatible_printers":["Creality K1C 0.4 nozzle"], ...overrides}` (layer_height,
   sparse_infill_density "20%", wall_loops, enable_support "1", support_type "tree(auto)"; the base is 0.12mm Fine,
   0.16mm Optimal, 0.20mm Standard or 0.24mm Draft).
   Every OrcaSlicer process setting may go in the overrides, as text like its profiles: first layer
   (initial_layer_print_height, initial_layer_speed, initial_layer_infill_speed), speeds in mm/s (outer_wall_speed,
   inner_wall_speed, sparse_infill_speed, internal_solid_infill_speed, top_surface_speed, gap_infill_speed, bridge_speed,
   travel_speed), shells (top_shell_layers, bottom_shell_layers), sparse_infill_pattern, seam_position, ironing_type,
   brim_type and brim_width, support_threshold_angle. Temperatures and fan go in a filament override loaded after the
   filament (`{"type":"filament","name":"orkestri","from":"User","inherits":"Creality Generic PLA @K1-all",
   "nozzle_temperature":["215"],"hot_plate_temp":["60"],"fan_max_speed":["100"]}` in `.orkestri/print3d-filament.json`,
   then `--load-filaments` that file). Variable layer height is not offered by OrcaSlicer's command line (it lives in a
   3MF's per-object height profile): one layer height per slice.
   The exe is `orkestri code "OrcaSlicer" path`, its profiles in
   `resources/profiles/Creality` beside it. PowerShell (the exe returns at once otherwise):
   `Start-Process -Wait -WindowStyle Hidden -FilePath <exe> -ArgumentList '--slice','0','--load-settings','"<profiles>/machine/Creality K1C 0.4 nozzle.json;.orkestri/print3d-process.json"','--load-filaments','"<profiles>/filament/Creality Generic PLA @K1-all.json"','--outputdir','.orkestri/slice','"peca.stl"'`
   (filaments: PLA, PLA Matte, PLA Silk, PETG, ABS, ASA, TPU, PLA-CF). Move `.orkestri/slice/plate_1.gcode` to
   `peca.gcode`, then `ork.open('peca.gcode')` and `ork.layer(n)`. `orkestri app "OrcaSlicer" peca.stl` opens its
   window only when the person asks for it.
6. Printer (Klipper/Moonraker): `ork.printer('http://IP:7125', 'http://IP:4408/webcam/?action=stream')` saves it and
   answers its status; `ork.status()`. The person prints with the card's Imprimir button. Printing moves a real machine:
   from your side ask the person first, then `ork.print('peca.gcode')`. Without the page: curl Moonraker's
   `/server/files/upload` (-F file=@peca.gcode) and `/printer/print/start?filename=peca.gcode` (POST).
