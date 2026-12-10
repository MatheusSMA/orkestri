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
    ("FigCraft", "figcraft", "0.20.0", "42d1f0e59fc63ee5003c84bc7c819774f07b975be873d7a792ba7f8aeb614e3c", 127910777, 1, "pencil-ruler", "field", "FIGCRAFT_CONTROL_TOKEN",
     "interface design and prototyping (a Figma-like editor)", ".figcraft (opens .fig, .penpot, .sketch, .svg; exports png, jpg, svg, pdf, webp)",
     "run file.open {\"path\":\"C:/x/a.figcraft\"}", "run file.new {}", "run file.saveAs {\"path\":\"C:/x/a.figcraft\"}",
     "run node.create {\"type\":\"rectangle\",\"x\":100,\"y\":100,\"width\":200,\"height\":120}"),
    ("PhotoCraft", "photocraft", "0.23.1", "d7d1ec8436683142e7967625c8452729e4ec6e3db119c368599ddea319c23dd3", 143488921, 0, "image", "line", "PHOTOCRAFT_CONTROL_TOKEN",
     "a photo editor (layers, brushes, filters, a Photoshop-like editor)", ".pcraft (opens psd, png, jpg, tif, webp, exr, ora)",
     "call app.open {\"path\":\"C:/x/a.png\"}", "run file.new {\"width\":1024,\"height\":1024}", "call app.save {\"path\":\"C:/x/a.png\"}",
     "run paint.stroke {\"points\":[[10,10,1],[400,300,1]],\"size\":20,\"color\":\"#ff0000\"}"),
    ("AniCraft", "anicraft", "0.3.0", "a1fe3fa93367c7df8aa6321c4cb0c0d6846f1fc81ddd17b120569a1dabaf3448", 35911825, 0, "sparkles", "tools", "ANICRAFT_CONTROL_TOKEN",
     "a 2D animation editor (timeline, frames, tweens, a Flash-like editor)", ".anicraft (opens .fla/.xfl, imports svg; exports png, gif, apng, webp, svg, lottie, mp4, webm)",
     "run file.open {\"path\":\"a.anicraft\"}", "run file.new {\"width\":1280,\"height\":720,\"fps\":24}", "run file.save_as {\"path\":\"a.anicraft\"}",
     "run draw.rect {\"x\":10,\"y\":10,\"w\":50,\"h\":50}"),
    ("FilmCraft", "filmcraft", "0.21.0", "bad4d7f95f0dc040c44bfd3aefd6165001c4db9785da784a4adaac3426d7b255", 122896530, 1, "camera", "field", "FILMCRAFT_CONTROL_TOKEN",
     "a nonlinear video editor (timeline, cuts, titles, export)", ".fcproj (imports video, audio, stills, AAF, FCP7 XML, OTIO; exports h264, hevc, prores, png, gif, wav, mp3)",
     "run file.open {\"path\":\"C:/x/a.fcproj\"}", "run file.newProject {\"name\":\"Edit\"}", "run file.saveAs {\"path\":\"C:/x/a.fcproj\"}",
     "run file.import {\"paths\":[\"C:/x/clip.mp4\"]}"),
    ("VectorCraft", "vectorcraft", "0.24.1", "11611f5f94a923a7c210a40c1ad44123496abe238417acc7719689b96b35f2fb", 162977943, 1, "paintbrush", "none", None,
     "vector art (an Illustrator-like editor)", ".vectorcraft (opens svg, svgz, pdf, ai, eps; exports svg, pdf, png, jpg, webp)",
     "call app.open {\"path\":\"C:/x/a.svg\"}", "run file.new {\"width\":1024,\"height\":768}", "call app.save {\"path\":\"C:/x/a.vectorcraft\"}",
     "run shape.rectangle {\"x\":100,\"y\":100,\"width\":200,\"height\":120}"),
    ("GridCraft", "gridcraft", "0.19.1", "089d4d0dc4f1f396c1d863c99f0253bf3dd372576567cc20f2eb4306caca3f63", 52132766, 1, "layout-grid", "line", "GRIDCRAFT_CONTROL_TOKEN",
     "a spreadsheet (an Excel-like editor: formulas, charts, tables)", ".xlsx (also csv, tsv, json, html, pdf; opens xls, xlsb, ods)",
     "call app.open {\"path\":\"C:/x/a.xlsx\"}", "run file.new {}", "call app.save {\"path\":\"C:/x/a.xlsx\"}",
     "run cell.set {\"cell\":\"A1\",\"input\":\"Hello\"}"),
    ("WordCraft", "wordcraft", "0.19.1", "61779543301c241bfd8f8b0b0b1c1cf101ae4df8b3d09b5e815864c1ddb7d2e2", 129880668, 1, "file-text", "line", "WORDCRAFT_CONTROL_TOKEN",
     "a word processor (a Word-like editor)", ".docx (also pdf, odt, rtf, html, md, tex, txt; opens .doc)",
     "run file.open {\"path\":\"C:/x/a.docx\"}", "run file.new {}", "run file.saveAs {\"path\":\"C:/x/a.docx\"}",
     "run text.insert {\"text\":\"Hello\"}"),
    ("DeckCraft", "deckcraft", "0.20.0", "f4883e6ff7c60ffea2887b0487c050364df283d3e8199601356ed3a58be800b9", 111113064, 1, "layers", "none", None,
     "presentations (a PowerPoint-like editor)", ".deckcraft (also pptx, pdf, png, jpeg, gif; opens .ppt)",
     "call app.open {\"path\":\"C:/x/a.pptx\"}", "run file.new {}", "call app.save {\"path\":\"C:/x/a.pptx\"}",
     "run slide.new {\"title\":\"Hello\"}"),
    ("SoundCraft", "soundcraft", "0.20.1", "4b9521156d1c4830a4fd1839ca146cb7677daa7526fab61fb50a602d33655f8c", 19817165, 1, "music", "none", None,
     "a digital audio workstation (tracks, mixer, MIDI, effects)", ".scraft (imports audio, MIDI, video; bounces wav, aiff, flac)",
     "run session.open {\"path\":\"C:/x/a.scraft\"}", "run session.new {\"name\":\"Song\"}", "run session.save_as {\"path\":\"C:/x/a.scraft\"}",
     "run track.new {\"count\":2,\"format\":\"stereo\"}"),
]

# BUGS #406: the card's "Só o resultado" switch: the controller op (and its words) that shows only the result, and the
# one that brings the tools back. From each app's command list; AniCraft (a second window) and SoundCraft have none.
VIEWS = {
    "figcraft": (["run", "view.toggleUi", '{"on":true}'], ["run", "view.toggleUi", '{"on":false}']),
    "photocraft": (["run", "view.screenMode.fullScreen", "{}"], ["run", "view.screenMode.standard", "{}"]),
    "filmcraft": (["run", "view.fullScreenProgram", "{}"], ["run", "view.fullScreenProgram", "{}"]),
    "vectorcraft": (["run", "view.screenMode", '{"mode":2}'], ["run", "view.screenMode", '{"mode":0}']),
    "gridcraft": (["call", "ui.set", '{"ribbonCollapsed":true,"formulaBar":false}'], ["call", "ui.set", '{"ribbonCollapsed":false,"formulaBar":true}']),
    # BUGS #424: Read Mode kept the menus and the search; Focus shows only the page (the card holds the window in place).
    "wordcraft": (["run", "view.focus", '{"value":true}'], ["run", "view.focus", '{"value":false}']),
    "deckcraft": (["call", "show.start", "{}"], ["call", "show.end", "{}"]),
}

# BUGS #427: the op that draws the app's interface at the canvas's scale (`${percent}`, 50..300), sent as the card zooms.
# BUGS #432: the five that have one (the others have no interface size to set from outside: DeckCraft, SoundCraft,
# AniCraft). ${percent} is Orkestri's content scale in percent, ${scale} a multiple of the monitor's, ${scalePercent} that
# multiple in percent; range and steps in that unit (from each app's source at its pinned tag).
SCALE = {
    "wordcraft": {"scale": ["call", "ui.interfaceSize", '{"percent":${percent}}'], "scaleRange": [50, 300]},
    "figcraft": {"scale": ["run", "pref.uiScale", '{"scale":${scale}}'], "scaleRange": [0.75, 3]},
    "photocraft": {"scale": ["run", "prefs.set", '{"values":{"interface.uiScale":"${percent}"}}'],
                   "scaleSteps": [75, 80, 85, 90, 95, 100, 105, 110, 115, 120, 125, 150, 175, 200, 250, 300]},
    "filmcraft": {"scale": ["run", "prefs.set", '{"key":"appearance.uiScale","value":"${percent}"}'], "scaleSteps": [75, 100, 125, 150, 175, 200, 250, 300]},
    "vectorcraft": {"scale": ["run", "prefs.set", '{"key":"uiScaling","value":${scale}}'], "scaleRange": [0.75, 2.0]},
    "gridcraft": {"scale": ["run", "view.interfaceScale", '{"percent":${scalePercent}}'], "scaleRange": [75, 200]},
}

# The packages that moved on alone: their version and the registry release that holds their build.
PACKAGE = {"figcraft": ("1.3.0", "craft-orkestri-2026-12-10"), "photocraft": ("1.2.6", "craft-orkestri-2026-11-29")}

for (name, app, ver, sha, size, strip, glyph, auth, token_env, what, files, open_, new_, save_, example) in APPS:
    ext = f"orkestri.{app}"
    dest = os.path.join(OUT, ext)
    os.makedirs(dest, exist_ok=True)
    # BUGS #397: our own builds (tools/craft in the registry repo): the apps take Orkestri's colours from ORKESTRI_THEME_FILE.
    package, tag = PACKAGE.get(app, ("1.2.5", "craft-orkestri-2026-11-29"))
    url = f"https://github.com/MatheusSMA/orkestri-extensions/releases/download/{tag}/{app}-{ver}-orkestri-windows-x64-portable.zip"
    exe = "${appPath}/" + f"{app}.exe"
    # BUGS #397: the folder of the apps' themes, where Orkestri writes its own (they follow the canvas's colours).
    env = {**({token_env: "${token}"} if token_env else {}), "CRAFT_SUITE_DIR": "${dataPath}/themes", "CRAFT_VERSIONS_FILE": "${dataPath}/versions.json", "ORKESTRI_THEME_FILE": "${dataPath}/themes/library/orkestri.json"}
    manifest = {
        "id": ext, "name": name, "version": package, "publisher": "orkestri",
        "author": "ArtCraft (storytold)", "authorUrl": f"https://github.com/storytold/{app}",
        "description": f"{name}, {what}, open source (MIT or Apache-2.0), as its own window inside a card: nothing runs in a browser. "
                       f"Installing it downloads {name} {ver} for Windows x64, built by Orkestri from its source with Orkestri's colours (pinned sha256). "
                       f"Linked agents open it beside them and work in it while you watch. Not made or endorsed by ArtCraft.",
        "minAppVersion": "0.1.106", "icon": "icon.png", "kinds": ["app"],
        "permissions": ["process", "localhost", "network", "files"],
        "agents": {"manual": "AGENTS.md"},
        "contributes": {"apps": [{
            "id": app, "name": name, "icon": glyph, "window": True, "port": "auto",
            "download": {"url": url, "sha256": sha, "size": size, "version": f"{ver}-orkestri", **({"strip": strip} if strip else {})},
            # No --automation-read-root/--automation-write-root: agents open and export files in any folder (1.2.6).
            "command": exe, "args": ["--control", "${port}", "${file}"],
            **({"env": env} if env else {}),
            "controller": {"command": "${extensionPath}/controller.exe", "args": ["--auth", auth]},
            **({"views": {"result": VIEWS[app][0], "tools": VIEWS[app][1], **SCALE.get(app, {})}} if app in VIEWS else {}),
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

{("Opened by you, the card shows only the result (the person may switch it): `orkestri code " + chr(34) + name + chr(34) + " view tools` shows the tools, `view result` only the result. Open or create the document first: in result view the person sees it, not the start screen." + chr(10) + chr(10)) if app in VIEWS else ""}Work in small steps (one shape, one cell, one slide at a time) so the person sees it grow, then save to their folder.
It wears Orkestri's colours (its theme "Orkestri", kept in step with the canvas); leave the app's theme as it is.
"""
    with open(os.path.join(dest, "AGENTS.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(agents)
    readme = f"""# {name}

[{name}](https://github.com/storytold/{app}) by ArtCraft, {what}, as its own window inside an Orkestri card: no web
page, no server you open. MIT or Apache-2.0. Not made or endorsed by ArtCraft.

- **Installing it** downloads `{app}-{ver}-orkestri-windows-x64-portable.zip` ({name} {ver} built with Orkestri's
  colours) from the registry's release, checked against its pinned size and sha256, unpacked
  into Orkestri's own folder. Nothing is installed on the computer.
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
