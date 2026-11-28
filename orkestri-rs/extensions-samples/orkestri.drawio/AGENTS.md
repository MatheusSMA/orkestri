A draw.io card linked to you shows in `orkestri list` among the portals, `draw.io (http://127.0.0.1:…)`. Each card is
one diagram file, saved at every change. Drive it with `orkestri code "draw.io" <op>` (the card's name); paths are from
your folder, and an argument naming a file is read from it (put JSON and long XML in files: PowerShell strips quotes).

- `cells`: what is drawn, a line each: `<id> "<label>" x,y wxh`, or `<id> "<label>" <source>-><target>` for an arrow.
- `add <JSON or file>`: one object or a list, added in one step; answers the ids. Shape
  `{"id":"a","label":"Start","x":40,"y":40}` (w×h 120×60 unless `"w"`,`"h"`; any draw.io `"style"`, e.g.
  `"ellipse;whiteSpace=wrap;html=1;"`, `"rhombus;whiteSpace=wrap;html=1;"`); text `{"type":"text","label":"Note","x":40,"y":140}`;
  arrow `{"id":"e1","label":"yes","source":"a","target":"b"}` (ends added earlier or in the same list).
- `delete <id> [id…]`, `clear`.
- `read`: the diagram's XML. `load <file or XML>`: replaces the diagram (XML, a `.drawio`, or a draw.io PNG/SVG).
- `mermaid <file or text>`, `csv <file>` (draw.io's CSV import format): add what draw.io makes of them, under the rest.
- `export png|svg|pdf <file>`: a picture of it; open the PNG to check your drawing. PNG and SVG reopen in draw.io; the
  PDF is a picture.
- `open <file>`: the card shows and saves that file from now on (a new path starts blank); `save [file]`: saves now,
  or as another file.

XML for `load` (shapes and arrows have `parent="1"`):

```xml
<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="a" value="Start" style="rounded=1;whiteSpace=wrap;html=1;" vertex="1" parent="1"><mxGeometry x="40" y="40" width="120" height="60" as="geometry"/></mxCell>
<mxCell id="b" value="End" style="ellipse;whiteSpace=wrap;html=1;" vertex="1" parent="1"><mxGeometry x="40" y="160" width="120" height="60" as="geometry"/></mxCell>
<mxCell id="e1" edge="1" parent="1" source="a" target="b"><mxGeometry relative="1" as="geometry"/></mxCell>
</root></mxGraphModel>
```

The card answers while it is shown on the canvas (its page runs draw.io); an op waits 27 s at most.
