Excalidraw is a hand-drawn whiteboard. Draw in it so the person watches: open it beside you, then add to it.

- `orkestri app "Excalidraw"`: its card beside you, linked (the same card again). It shows in `orkestri list` as a portal.
- `orkestri portal eval "Excalidraw" "ork.<call>"` runs one call in it and prints the answer. Put a long call in a file
  and pass `--file draw.js` (shells strip quotes).

Calls:
- `ork.add([...])`: shapes in one step (Excalidraw element skeletons); answers their ids.
  `{"type":"rectangle","id":"a","x":0,"y":0,"width":180,"height":70,"label":{"text":"Start"}}` (also `ellipse`, `diamond`;
  `backgroundColor`, `strokeColor`), `{"type":"text","x":0,"y":120,"text":"Note","fontSize":20}`,
  `{"type":"arrow","x":180,"y":35,"start":{"id":"a"},"end":{"id":"b"},"label":{"text":"yes"}}` (ends drawn before or in the same list).
- `ork.list()`: what is drawn, a line each (id, type, text, x,y, wxh). `ork.delete("id1","id2")`, `ork.clear()`.
- `ork.scene()`: the drawing as `.excalidraw` JSON (write it to a file to keep it); `ork.load(json)` replaces the drawing.
- `await ork.svg()`: an SVG text; `await ork.png()`: a PNG as a data: address.

Add a few shapes at a time so the person sees the drawing grow; lay shapes on a grid (x, y in steps of 200).
