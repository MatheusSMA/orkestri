# Excalidraw

[Excalidraw](https://github.com/excalidraw/excalidraw) (MIT), the hand-drawn whiteboard, inside an Orkestri card.

- **A page app** (`"page"` in the manifest, BUGS #396): `page/index.html` of this package opens in a portal card as a
  local page (WebView2 maps the package's folder to an https name of its own), so there is no server, no program and
  no browser. Nothing is downloaded: the package carries Excalidraw 0.17.6's production build and React 18.3.1 (both
  MIT, from npm; `page/vendor/`, with their licences).
- **Each card keeps its own drawing** in the page's storage, by the card's id (`?card=` in its address).
- **Agents** (`AGENTS.md`): `orkestri app "Excalidraw"` opens the card beside the agent; `orkestri portal eval
  "Excalidraw" "ork.add([...])"` draws with Excalidraw's element skeletons (`convertToExcalidrawElements`), and
  `ork.list`, `scene`, `load`, `delete`, `clear`, `svg`, `png` read, replace and export it (`page/page.js`).
- It follows the system's light or dark theme.
