# Making themes

A theme is a set of colour tokens laid over a base, light or dark. Every screen of Orkestri paints with these tokens
(DESIGN.md, "Colours"), so a theme recolours the whole app at once; sizes, fonts and shapes stay as they are. A theme is
made in the theme center or written by hand, and shared as an extension (docs/store.md) that holds only data.

## The theme center

Settings › Geral › Sistema › Aparência › Central de temas › Abrir. A panel opens at the right of the window, with the
app still in view behind it.

- Every theme there is shows as a card: Orkestri (the default, first), Claro and Escuro (built in), the themes of the
  installed and enabled extensions, and your own. A press on a card uses it.
- The arrows of the head, or ← and → while no field has the keyboard, go through the themes one by one, the app
  restyled at each step.
- Novo tema starts a theme from the one in use. Give it a name, choose its base (Claro or Escuro: what the app treats
  as light or dark, such as shadows and the terminals that follow the app), and press a colour to change it: a colour
  picker opens beside the panel and the app changes as you drag. Salvar keeps it; Cancelar drops the changes.
- With one of your own themes in use: Editar, Exportar (an extension package, below) and Excluir. To duplicate a theme,
  use it and press Novo tema.
- Guia shows this page inside the panel.
- Tela, the second tab of the head (Temas | Tela), is chosen by looking: tiles with a picture each, as the backdrop
  picker's. **Grade**: the canvas's grid (lines, dots, plain, transparent). **Fundo**: the canvas's backdrop, the
  picker's own tiles (none, the theme's, every animation moving, Arquivo… for a picture or a video of the computer)
  and, with one chosen, its fit, dim, blur and grid below. **Conexões**: the animation of a message along a connection
  (below), as four tiles, one for each way, each moving as it will. A press is
  stored at once and the app shows it behind the panel. These are the person's own choices, so they win over a
  theme's (Backdrops, below). The quality of animated backdrops, pausing them out of focus and the connections'
  routing stay in Settings › Geral › Tela.

## Connection animation

What a connection does when a message goes through it (`ask`, `/command`, `--raw`, `check`, a note, `see`, `code`,
`cell`) is one of four ways, always in the connection's highlight colour (`link_active`, which follows the `accent`
unless the theme sets it). The person chooses the way: Settings › Geral › Tela › Animação das conexões, or the tiles of
the center's Tela. The curve and the time are not chosen: each way carries its own, and a theme may set them.

| Way | What it does | Curve, time |
| --- | --- | --- |
| `pulse` (default) | A bright head with a long tail that fades (as long as the connection, 300 to 780 px) runs along the connection from the end that sent it to the other and back, each way in half the time; when the other end answers (`reply`), one does the same from the one that answered. It runs off the ends: nothing is left on the line | `ease`, 2600 ms |
| `dot` | The head alone, there and back | `ease`, 1600 ms |
| `glow` | The whole connection fades in, glows, and fades out until it is out (brightest at 40 % of the time) | 1400 ms |
| `normal` | Nothing moves: the connection is solid while it is in use (a request waits for its answer, and 1.5 s after anything crosses it), as it was before the animations | |

Only `normal` makes the connection solid: with the other three the connection keeps its dashes and the animation is the
sign (a solid line in the same colour would hide it). In every way the frames of the cards at its ends show while a request
waits and for 1.5 s after anything crosses. A frame is asked for at each refresh only while one runs.

A theme may say its own, beside `colors`, in `linkAnimation` of its entry (each key optional):

```json
"linkAnimation": { "style": "glow", "curve": "out", "ms": 1800 }
```

| Key | Value |
| --- | --- |
| `style` | `pulse`, `dot`, `glow` or `normal`: the way when the person has not chosen one |
| `curve` | `ease` (slow at both ends), `out` (fast first) or `linear`: the curve of a `pulse` or a `dot` |
| `ms` | 200 to 3000: how long one round trip, or one glow, takes |

What the person chose (the preference `linkAnimation`) wins over the theme's `style`; the curve and the time are the
theme's, else the way's own. Any other key is refused.

## Built-in themes

| Theme | Base | What it is for |
| --- | --- | --- |
| Orkestri (default) | dark | The face of the app, the introduction's black, purple and red: near-black plum grounds (the window and the canvas on the intro's `#130013`, the sidebar darker, menus, boxes and cards a shade above it), the canvas on the introduction's still lights (its backdrop is the template `glow`: crimson low at the left, violet high at the right), violet rims, crimson (`#c9024f`) as the second colour (primary buttons, the chosen row, selections; warm rims on the cards; the link in use hot crimson-magenta `#ff2e88`), text white and lavender. Every text reads at 4.5:1 or better on every paper it is painted on. |
| Escuro | dark | The quiet dark look of before (Apple's greys and blue), unchanged; the values of the "Dark" columns below. |
| Claro | light | The light look; the values of the "Light" columns below. |

A theme's base is Claro or Escuro (`light`, `dark`), the tokens it lists laid over it; Novo tema while Orkestri is in
use copies every colour of Orkestri over the dark base, so a theme can start from it too.

## Tokens

Each token is a colour, written `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. A theme lists only the tokens it changes;
the others come from its base. The editor groups them as below.

### Background

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `background` | the window, the main area, field paper in the settings | `#1a1a1c` | `#f6f6f6` |
| `canvas_bg` | the canvas | `#1e1e1e` | `#ffffff` |
| `grid_line` | the canvas grid: its lines, or the dots of the Pontos style (Settings › Geral › Tela › Fundo; a dot at each crossing, stronger than a line: a see-through colour 2.5 times as opaque, an opaque one twice as far from `canvas_bg`; the dots fade out when they come closer than 8 px) | `#303030` | `#00000014` |
| `paper` | the window when it has no material behind it | `#1a1a1c` | `#f6f6f6` |

### Surfaces

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `bg` | paper of menus, boxes, sheets, chosen segments | `#2c2c2e` | `#ffffff` |
| `bg_elevated` | notices, secondary buttons, the sub-tab bar | `#3a3a3c` | `#f6f6f6` |
| `bg_hover` | paper under the pointer | `#ffffff0f` | `#0000000d` |
| `bg_active` | pressed paper | `#ffffff1a` | `#00000014` |
| `glass_rgb` | the glass of controls floating over the canvas (red, green, blue only) | `#2c2c2e` | `#ffffff` |
| `glass_highlight` | the light edge of that glass | `#ffffff24` | `#ffffffb3` |

### Text and icons

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `fg` | text | `#f5f5f7` | `#1d1d1f` |
| `fg_muted` | hints, unchosen tabs, captions | `#ebebf599` | `#3c3c4399` |
| `fg_subtle` | the faintest text | `#ebebf54d` | `#3c3c434d` |
| `icon`, `icon_soft`, `icon_softer` | glyphs of floating controls | `#f5f5f7d9`, `cc`, `b3` | `#1d1d1fd9`, `cc`, `b3` |

### Accent and states

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `accent` | primary buttons, the lit menu row, focus borders, switches on, pressed tools, the turning arc of a working agent in the simple view's Agents list | `#0a84ff` | `#007aff` |
| `accent_soft` | accent tints | `#0a84ff33` | `#007aff1f` |
| `accent_text` | text in the accent on paper: a sheet's Cancel and action, links, a pressed key, a running cell's count | the `accent` | the `accent` |
| `destructive` | danger text, failures; lines removed (Git card), DELETE (API client) | `#ff453a` | `#ff3b30` |
| `warning` | "Indisponível" and warnings; POST (API client) | `#ff9f0a` | `#ff9500` |
| `success` | done states; the dot of an agent that finished and waits (the Agents list); lines added (Git card), GET (API client) | `#30d158` | `#34c759` |

### Borders and ropes

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `border` | rules, menu and floating borders | `#54545880` | `#0000001f` |
| `border_strong` | dialog borders, settings buttons, tags | `#ffffff24` | `#0000002e` |
| `rope` | the links between cards | `#ffffff54` | `#00000044` |
| `link_active` | a link in use: its rope and the frames of the cards (or the group, the area) at its ends, while a request through it waits for its answer and for 1.5 s after anything crosses it (an ask, a reply, a `/command`, a mention, the portal brush's selection, a note read or written, `see`, `code`, `cell`) | the `accent` | the `accent` |

`link_active` and `accent_text` are the tokens without a colour of their own: a theme that does not set them uses its
`accent`, so the link in use looks like a selected card and the accent's text is the accent. Set `link_active` to tell
the two apart, and `accent_text` when the accent is too deep to read as text on the paper (white text on the accent and
the accent as text on a dark paper cannot both reach 4.5:1: Orkestri's accent carries white text, its `accent_text` is
the light pink):

```json
"colors": { "accent": "#2bb3a3", "link_active": "#ffbe41" }
```

### Sidebar

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `sidebar_bg` | the sidebar (see-through over the window) | `#2c2c2e8c` | `#e9e9eb9e` |
| `sidebar_fg` | its text | `#f5f5f7` | `#1d1d1f` |
| `sidebar_hover` | a row under the pointer | `#ffffff0f` | `#0000000d` |
| `sidebar_active` | the chosen row (the workspace open, the agent of the focused pane) | `#ffffff1c` | `#00000014` |
| `sidebar_border` | its rules | `#ffffff1a` | `#0000001a` |

### Cards

| Token | Colours | Dark | Light |
| --- | --- | --- | --- |
| `terminal_paper` | terminal cards | `#1a1a1e` | `#ffffff` |
| `card_rim` | the thin rim around every card on the canvas | `#ffffff14` | `#00000014` |
| `note_paper` | sticky notes | `#fff9c4` | `#fff9c4` |
| `note_ink` | their text | `#5d4037` | `#5d4037` |

The colours of the terminals' own text (the ANSI palette) are not part of a theme: Settings › Terminal › Aparência
chooses them.

The introduction (the slides of the first run) is the one screen a theme does not restyle: it is the first impression,
so it keeps the colours of the logo (the mascot artwork) in every theme. Its palette, measured from the artwork, is
fixed in `crates/app/src/brand.rs`, which the Orkestri theme, the introduction and the "O que há de novo" panel share:
`GROUND` `#130013` (the plum-black ground), `PLUM` `#340121` (notes), `SHELL` `#18162c` and `RIM` `#766cc4` (the indigo
window: glass, terminals, rims), `CRIMSON` `#c9024f`, `VIOLET` `#8109ca`, `MAGENTA` `#f83abd` and `PINK` `#f753ef` (the
windows and the face: glows, rims, links, the lit dot), with `LAVENDER` `#c4bdea` for its softer text and `PILL_END`
`#c8249e` where the button's gradient ends.

A drawing board (`orkestri draw`, BUGS #116) keeps white paper under its header in every theme: an agent's SVG is drawn
for a white page, as a browser shows it, and its PNG for the agent is the same picture.

## A theme's file

The file the center saves is the same object an extension lists under `contributes.themes`:

```json
{
  "id": "night-sea",
  "label": "Night sea",
  "base": "dark",
  "colors": { "background": "#0f1720", "canvas_bg": "#111c27", "accent": "#2bb3a3", "accent_soft": "#2bb3a333" }
}
```

`id`: lower-case letters, digits and dashes, 40 at most. `label`: the name the cards show. `base`: `light` or `dark`.
`colors`: tokens of the tables above; an unknown token or a colour in another form is refused. `backdrop` and
`terminalBackdrop` (optional): below.

## Backdrops

A theme may bring a backdrop: a picture, an animation or a video behind the canvas's grid (`backdrop`) and behind the
terminals' text (`terminalBackdrop`), beside `colors` in its entry:

```json
{
  "id": "night-sea",
  "label": "Night sea",
  "base": "dark",
  "colors": { "accent": "#2bb3a3" },
  "backdrop": { "template": "waves", "dim": 0.3 },
  "terminalBackdrop": { "file": "media/sea.jpg", "dim": 0.85, "blur": 6 }
}
```

| Key | Value | When left out |
| --- | --- | --- |
| `template` | one of the templates below, drawn by the app in the theme's `accent` (and a colour next to it on the hue wheel) and `fg` (`glow`: in the logo's colours) | |
| `file` | a picture or video of the package, by its path inside it: `png`, `jpg`, `jpeg`, `webp`, `gif` (animated ones play) or `mp4` (H.264), 20 MB at most | |
| `fit` | `cover` (fills the area, cut at two sides), `contain` (whole, bars at two sides) or `stretch` | `cover` |
| `dim` | 0 to 1: how much of the paper (`canvas_bg`, or the terminal's paper) lies over it, so cards and text stay readable | 0.3 on the canvas, 0.75 behind a terminal |
| `blur` | 0 to 40 px, still pictures only | 0 |
| `grid` | the canvas's grid stays over it, fainter; `false` hides it | `true` |

One of `template` and `file`, never both; any other key is refused. The templates, each a few dozen soft shapes the
app draws itself (no file, next to no cost):

| `template` | What moves |
| --- | --- |
| `drift` | three large soft lights drifting on slow loops |
| `bokeh` | soft circles rising and swaying |
| `aurora` | three bands of light waving across the top half |
| `stars` | a field of stars twinkling and drifting sideways |
| `rain` | thin slanted streaks falling |
| `waves` | three layers of sea along the bottom |
| `pulse` | a lattice of dots lit by rings going out from the middle |
| `ripples` | rings spreading from three slowly moving points |
| `glow` | nothing: the introduction's still lights in the logo's colours whatever the theme (crimson low at the left, violet high at the right, a soft light in the middle); it never asks for a frame (Orkestri's own) |
| `smoke` | large soft blue-violet smoke over the dark ground, drifting and changing shape slowly; back where it started after 8 minutes of its time, with no seam, so it loops for ever. Its colour is the accent turned towards violet, kept dark (saturation and brightness capped) |
| `fog` | the same, calmer: one fainter layer, no shadows |

Smoke and fog are not shapes: each is one small texture, about a seventh of the area's size and at most 200 pixels
wide (200 × 113 on a large canvas), computed from a tile of fractal noise baked once and stretched by the graphics card
with linear filtering (smoke is blurry anyway). It is computed again at most 6 times a second in Econômico (it drifts
slowly enough for that; 15 in Normal) and only while backdrops play; the texture is made again only when the area's
size changes.

What the person chooses wins over the theme. For the canvas: the workspace's own (the canvas's menu › Fundo do
canvas…), then the default of every canvas (Settings › Geral › Canvas › Fundo do canvas), then the theme's. For a
terminal: its own (its menu › Fundo…), then Settings › Terminal › Aparência › Fundo dos terminais, then the theme's. In
the picker, "Do tema" follows the theme and "Nenhum" shows none even when the theme has one. A file the person picks
is used where it is (never copied); a theme's file is read from its installed package.

`orkestri.neon-sunset` (extensions-samples) is the example of a theme with a video: an 8 s 1280 × 720 H.264 loop with
no sound (840 KB), `"backdrop": { "file": "media/sunset.mp4", "dim": 0.25, "grid": false }`; uninstalling the
theme takes it away. `tools/neon-sunset.py` draws its frames (Python, Pillow, numpy) for ffmpeg.

The phone (Wire › Ajustes › Tema) follows the PC's theme or takes one of its own from the PC's list (`/api/themes`): the
page's colours come from the theme's tokens, Orkestri keeps the page's own; backdrops stay on the PC.

In the theme center the editor's "Fundo do canvas" picks a template for an own theme (saved in its file, exported with
it); a file is written by hand in a package's manifest.

The rules that keep backdrops light (the app's point is low RAM and CPU):

- No audio: only a video's picture stream is read; its sound is never decoded.
- Capped, by the quality chosen (Settings › Geral › Tela › Qualidade dos fundos animados, also at the foot of the
  picker): **Econômico**, the default, shows a video's or an animation's frames at most 640 px on their longest side
  and 15 a second (a slower GIF at its own rate), and draws templates 12 times a second with their motion slowed to
  match; **Normal** 960 px and 24 a second for all three. The window is asked to redraw at that rate and never in
  between: a template asks for its next frame, a file's thread for each frame it brings. A still picture is decoded
  once, at most 1920 px, into one texture; a moving one's frames replace each other in one texture.
- Paused: nothing moves while the window is minimised or covered, while it is not in focus (Settings › Geral › Canvas
  › Pausar fundos animados sem foco, on by default) or while the CPU draws it (hardware acceleration off): the last
  frame stays. A backdrop out of view (a terminal off the canvas's view, the canvas in the simple view) is not drawn,
  so it waits; one not drawn for a second is dropped with its decoder and its texture.
- Videos are decoded by Windows itself (Media Foundation): H.264 MP4 always plays; HEVC, VP9 or AV1 only with the
  system's extension for them. A short 720p H.264 loop is plenty: it lies under the paper anyway.

Measured (release build, a 1280 × 800 window, one workspace with a terminal and a note; RAM is the private memory of
the app, CPU the share of one core, then how many times a second the window is drawn):

| Backdrop | Econômico | Normal |
| --- | --- | --- |
| none | 259 MB, 0.3 %, 0 | the same |
| a template (aurora) | the same RAM, 2.8 to 3.6 %, 12 | the same RAM, 6.6 %, 24 |
| smoke (fog) | the same RAM, 2.9 % (fog 2.6 %), 6 | the same RAM, 6.1 %, 15 |
| a still picture | +17 MB, 0.4 %, 0 | the same |
| a 12 fps GIF | the same RAM, 0.4 %, 12 | the same |
| a 720p H.264 loop | +20 to +23 MB, 14 %, 13 | +30 MB, 23 %, 21 |
| a 1080p H.264 loop | +43 MB, 24 %, 12 | |
| any, paused or off screen | as none: 0.4 %, 0 (a paused video keeps its decoder: +20 MB) | the same |

Most of an animated backdrop's cost is the window drawn again: about 0.4 % of a core for each time a second in this
scene, measured with the smoke's own computation left out (4.8 % at 12 a second, 5.2 % with it); smoke's texture itself
takes about 1.2 ms a frame. In Econômico the video decoder runs on one thread, in its fastest mode (no loop filter), and may drop the frames no
other frame needs.

## A theme extension

Exportar in the center writes a zip with this manifest at its root (plus a README.md), the format of
`extensions-samples/orkestri.sepia`:

```json
{
  "id": "local.night-sea",
  "name": "Night sea",
  "version": "1.0.0",
  "publisher": "local",
  "description": "A theme made in Orkestri's theme center.",
  "minAppVersion": "0.1.0",
  "icon": "palette",
  "kinds": ["contributions"],
  "permissions": [],
  "agents": false,
  "contributes": { "themes": [ { "id": "night-sea", "label": "Night sea", "base": "dark", "colors": { "...": "..." } } ] }
}
```

One extension may hold several themes. It asks for no permission and runs no code; `agents` is `false` because a theme
is for the person, not for the agents. `icon` is a Lucide glyph name or a PNG/SVG of the package (64 KB at most). A
backdrop's file goes in the package too (`media/sea.mp4` beside the manifest), named by that path.

## Trying it locally

1. Make the package: Exportar in the center, or a folder with `orkestri-extension.json` (and README.md, icon.png)
   packed with `cargo run -p ork-ext --bin ext-pack -- <folder of extensions> <out folder> <key file>`, which also
   writes a local `index.json`.
2. Install it: Loja › Instaladas › Instalar de arquivo… and the zip (an unsigned package is always asked about first),
   or Loja › Disponíveis with the path of the local `index.json`.
3. Use it: its card is in the theme center (or "Usar tema" in the store). Change the manifest, pack and install again
   to see a new version; the version must be newer to show as an update.

## Publishing it

The store's registry is the public repository `MatheusSMA/orkestri-extensions`; its README is the contributors' guide
and docs/store.md ("Registry") says what its checks are. In short:

1. Make the id yours: `<publisher>.<name>`, with `publisher` your registered publisher name (not `local`), a real
   `description`, a `version` (x.y.z, higher than the last one published) and an icon (a 128 × 128 `icon.png` or a glyph
   name).
2. The first time, make your publisher key (`node tools/registry.mjs keygen`) and add `publishers/<name>.json` in a
   pull request.
3. Pack and sign the zip, host it at a stable https address (a release asset of your own repository), and run
   `node tools/registry.mjs add <zip> <key> <url>`: it writes `extensions/<id>/` (manifest, README, icon,
   `release.json`). Open a pull request with it.
4. The checker runs in CI: the manifest rules, the signature, and that a contributions package holds only data files
   (json, md, png, svg, txt, and a theme's backdrop files: jpg, jpeg, webp, gif, mp4). After the merge a maintainer
   signs the new index, and the theme shows in Loja › Disponíveis.
