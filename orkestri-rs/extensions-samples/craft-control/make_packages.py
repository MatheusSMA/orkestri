"""Writes the nine Craft packages (orkestri.<app>/) from one table: manifest, README, AGENTS.md and the controller.

Run from this folder after `cargo build --release` (owner request 2026-11-29, BUGS #393). Every package downloads the
app's own portable Windows build from its GitHub release, pinned by sha256, and shows its window inside a card.
"""
import json, os, shutil

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.dirname(HERE)

# name, id, version, tag, sha256, size, strip, glyph, auth, token env, what it is (en), file types,
# open / new / save, one visible example
APPS = [
    ("FigCraft", "figcraft", "0.18.1", "158563f240eea42b939c328569dcf0d1b55545d89cbf035bfd5d354f351b0762", 102176915, 1, "pencil-ruler", "none", None,
     "interface design and prototyping (a Figma-like editor)", ".figcraft (opens .fig, .penpot, .sketch, .svg; exports png, jpg, svg, pdf, webp)",
     "run file.open {\"path\":\"C:/x/a.figcraft\"}", "run file.new {}", "run file.saveAs {\"path\":\"C:/x/a.figcraft\"}",
     "run node.create {\"type\":\"rectangle\",\"x\":100,\"y\":100,\"width\":200,\"height\":120}"),
    ("PhotoCraft", "photocraft", "0.23.1", "6317e764ecfa804227c38079311bea489283ab383ef040c81ef2fd6d86bd60b1", 143135209, 0, "image", "line", "PHOTOCRAFT_CONTROL_TOKEN",
     "a photo editor (layers, brushes, filters, a Photoshop-like editor)", ".pcraft (opens psd, png, jpg, tif, webp, exr, ora)",
     "call app.open {\"path\":\"C:/x/a.png\"}", "run file.new {\"width\":1024,\"height\":1024}", "call app.save {\"path\":\"C:/x/a.png\"}",
     "run paint.stroke {\"points\":[[10,10,1],[400,300,1]],\"size\":20,\"color\":\"#ff0000\"}"),
    ("AniCraft", "anicraft", "0.3.0", "0517bb09cd3ba8a053b7f8d44d3c34b5cda834f27501fcb8279b1ae2b6828514", 35927992, 0, "sparkles", "tools", "ANICRAFT_CONTROL_TOKEN",
     "a 2D animation editor (timeline, frames, tweens, a Flash-like editor)", ".anicraft (opens .fla/.xfl, imports svg; exports png, gif, apng, webp, svg, lottie, mp4, webm)",
     "run file.open {\"path\":\"a.anicraft\"}", "run file.new {\"width\":1280,\"height\":720,\"fps\":24}", "run file.save_as {\"path\":\"a.anicraft\"}",
     "run draw.rect {\"x\":10,\"y\":10,\"w\":50,\"h\":50}"),
    ("FilmCraft", "filmcraft", "0.21.0", "59aa7c7f8e4ad2bb14ce58622b4d22d7ed0142172c5597a6a3f81f6eb20862da", 122916385, 1, "camera", "field", "FILMCRAFT_CONTROL_TOKEN",
     "a nonlinear video editor (timeline, cuts, titles, export)", ".fcproj (imports video, audio, stills, AAF, FCP7 XML, OTIO; exports h264, hevc, prores, png, gif, wav, mp3)",
     "run file.open {\"path\":\"C:/x/a.fcproj\"}", "run file.newProject {\"name\":\"Edit\"}", "run file.saveAs {\"path\":\"C:/x/a.fcproj\"}",
     "run file.import {\"paths\":[\"C:/x/clip.mp4\"]}"),
    ("VectorCraft", "vectorcraft", "0.24.1", "589d1c9c7090a05a033462af04042ee0a9dd3a188d7440a9f965799d2d66161d", 162939900, 1, "paintbrush", "none", None,
     "vector art (an Illustrator-like editor)", ".vectorcraft (opens svg, svgz, pdf, ai, eps; exports svg, pdf, png, jpg, webp)",
     "call app.open {\"path\":\"C:/x/a.svg\"}", "run file.new {\"width\":1024,\"height\":768}", "call app.save {\"path\":\"C:/x/a.vectorcraft\"}",
     "run shape.rectangle {\"x\":100,\"y\":100,\"width\":200,\"height\":120}"),
    ("GridCraft", "gridcraft", "0.19.1", "0b4bf8535f4904fac654326a360ff6d74ea6f4d184a8257c106388fafe74c9ac", 52149109, 1, "layout-grid", "line", "GRIDCRAFT_CONTROL_TOKEN",
     "a spreadsheet (an Excel-like editor: formulas, charts, tables)", ".xlsx (also csv, tsv, json, html, pdf; opens xls, xlsb, ods)",
     "call app.open {\"path\":\"C:/x/a.xlsx\"}", "run file.new {}", "call app.save {\"path\":\"C:/x/a.xlsx\"}",
     "run cell.set {\"cell\":\"A1\",\"input\":\"Hello\"}"),
    ("WordCraft", "wordcraft", "0.19.1", "15156fb90ad8d1fee5ba154ff87a76e9c85ebe0d013ffadb6e5ff776ec1ae8f2", 129929601, 1, "file-text", "line", "WORDCRAFT_CONTROL_TOKEN",
     "a word processor (a Word-like editor)", ".docx (also pdf, odt, rtf, html, md, tex, txt; opens .doc)",
     "run file.open {\"path\":\"C:/x/a.docx\"}", "run file.new {}", "run file.saveAs {\"path\":\"C:/x/a.docx\"}",
     "run text.insert {\"text\":\"Hello\"}"),
    ("DeckCraft", "deckcraft", "0.20.0", "742230a2cc80460cac8346d91454e80bdde6b3d722055a517cf61ab8aa9e14b5", 111137479, 1, "layers", "none", None,
     "presentations (a PowerPoint-like editor)", ".deckcraft (also pptx, pdf, png, jpeg, gif; opens .ppt)",
     "call app.open {\"path\":\"C:/x/a.pptx\"}", "run file.new {}", "call app.save {\"path\":\"C:/x/a.pptx\"}",
     "run slide.new {\"title\":\"Hello\"}"),
    ("SoundCraft", "soundcraft", "0.20.1", "9769223e26f727866b249fc5176caa8b3791a98c7d89e901b78f5f48aff03b82", 19876437, 1, "music", "none", None,
     "a digital audio workstation (tracks, mixer, MIDI, effects)", ".scraft (imports audio, MIDI, video; bounces wav, aiff, flac)",
     "run session.open {\"path\":\"C:/x/a.scraft\"}", "run session.new {\"name\":\"Song\"}", "run session.save_as {\"path\":\"C:/x/a.scraft\"}",
     "run track.new {\"count\":2,\"format\":\"stereo\"}"),
]

for (name, app, ver, sha, size, strip, glyph, auth, token_env, what, files, open_, new_, save_, example) in APPS:
    ext = f"orkestri.{app}"
    dest = os.path.join(OUT, ext)
    os.makedirs(dest, exist_ok=True)
    url = f"https://github.com/storytold/{app}/releases/download/v{ver}/{app}-{ver}-windows-x64-portable.zip"
    exe = "${appPath}/" + f"{app}.exe"
    # BUGS #397: the folder of the apps' themes, where Orkestri writes its own (they follow the canvas's colours).
    env = {**({token_env: "${token}"} if token_env else {}), "CRAFT_SUITE_DIR": "${dataPath}/themes", "CRAFT_VERSIONS_FILE": "${dataPath}/versions.json"}
    manifest = {
        "id": ext, "name": name, "version": "1.1.0", "publisher": "orkestri",
        "author": "ArtCraft (storytold)", "authorUrl": f"https://github.com/storytold/{app}",
        "description": f"{name}, {what}, open source (MIT or Apache-2.0), as its own window inside a card: nothing runs in a browser. "
                       f"Installing it downloads {name} {ver}'s portable build for Windows x64 from its GitHub release (pinned sha256). "
                       f"Linked agents open it beside them and work in it while you watch. Not made or endorsed by ArtCraft.",
        "minAppVersion": "0.1.103", "icon": "icon.png", "kinds": ["app"],
        "permissions": ["process", "localhost", "network", "files"],
        "agents": {"manual": "AGENTS.md"},
        "contributes": {"apps": [{
            "id": app, "name": name, "icon": glyph, "window": True, "port": "auto",
            "download": {"url": url, "sha256": sha, "size": size, "version": ver, **({"strip": strip} if strip else {})},
            # PhotoCraft and FigCraft read and write files only under the folders given at launch: the card's folder.
            "command": exe, "args": ["--control", "${port}", *(["--automation-read-root", "${folder}", "--automation-write-root", "${folder}"] if app in ("photocraft", "figcraft") else []), "${file}"],
            **({"env": env} if env else {}),
            "controller": {"command": "${extensionPath}/controller.exe", "args": ["--auth", auth]},
        }]},
    }
    with open(os.path.join(dest, "orkestri-extension.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, indent=2, ensure_ascii=False)
        f.write("\n")
    shot = ("- `shot [file.png]`: a picture of its window, to check your work (open the PNG).\n" if auth != "tools"
            else "- No window picture: `run` an export of a frame to PNG and open it.\n")
    agents = f"""{name} is {what}. Do the work in it so the person watches: open it beside you, then drive it.

- `orkestri app "{name}" [file]`: its window in a card linked to you (the same card again; with a file, it opens it). It
  starts in a few seconds; the first op waits for it.
- `orkestri code "{name}" run <command> [json]`: an engine command, one undoable step the person sees at once.
- `orkestri code "{name}" call <method> [json]`: a control method (`app.open`, `ui.inspect`...).
- `orkestri code "{name}" commands [search]`: every command with its parameters; search before guessing a name.
{shot}
Files: {files}. Use absolute paths. Put JSON in a file and pass `--file params.json` (shells strip quotes).

- open: `{open_}`
- new: `{new_}`
- save: `{save_}`
- example: `{example}`

Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
"""
    with open(os.path.join(dest, "AGENTS.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(agents)
    readme = f"""# {name}

[{name}](https://github.com/storytold/{app}) by ArtCraft, {what}, as its own window inside an Orkestri card: no web
page, no server you open. MIT or Apache-2.0. Not made or endorsed by ArtCraft.

- **Installing it** downloads `{app}-{ver}-windows-x64-portable.zip` from {name}'s GitHub release, checked against its
  pinned size and sha256, unpacked into Orkestri's own folder. Nothing is installed on the computer.
- **Each card** runs its own {name}, started with `--control <port>` on 127.0.0.1 only{" and a token Orkestri makes for it (`" + token_env + "`)" if token_env else ""}.
  The person sees only the window; the port is how the card's agents reach it.
- **Agents** (`AGENTS.md`): `orkestri app "{name}" [file]` opens the card beside the agent, linked to it;
  `orkestri code "{name}" run|call|commands|shot` drives it, each step shown at once.
- **The controller** (`controller.exe`, source in `extensions-samples/craft-control/`, shared by the nine Craft
  packages): speaks {name}'s JSON-lines control protocol (`--auth {auth}`).
"""
    with open(os.path.join(dest, "README.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(readme)
    shutil.copy(os.path.join(HERE, "target", "release", "craft-control.exe"), os.path.join(dest, "controller.exe"))
    print(ext, len(agents.encode()), "bytes manual")
