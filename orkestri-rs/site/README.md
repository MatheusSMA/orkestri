# Orkestri site

The public page of Orkestri (`index.html`), in the brand's colours (crates/app/src/brand.rs). Its feature videos are the
scenes of `scenes.html`, drawn in the style of the app's introduction (crates/app/src/shell/onboarding.rs) and recorded
frame by frame into `videos/<scene>.mp4` (H.264, 1280 × 800, 30 fps, seamless loop, no sound) and a poster each.

- `scenes.html?s=<scene>` plays one scene; `&t=<seconds>` freezes it. Scenes: canvas, talk, notes, portal, lead, wire,
  music, themes, device, kanban, api, git, connect, simple, extensions.
- Phones (`index.html` below 700 px wide) play `videos/<scene>-v.mp4`: `&v=1` films the scene standing. Every scene
  carries its own phone layout (`V`; BUGS #445, a camera on the wide scene cut every card): a standing frame as wide as
  the window, one column of cards, larger text, terminals' lines wrapped, the camera going down it.
- Terminal headers are the app's: glyph, name, the X at the right end. No macOS window dots (Orkestri ships on Windows
  and Linux).
- `node record.js [scene...]` records them again (ffmpeg on PATH, playwright-core).
- `node shots.js <scene> <t>...` and `node look.js [width height]` take stills for checking (into `shots/`, ignored).

Everything is static: serve the folder as it is (GitHub Pages, Cloudflare Pages, any web server).
