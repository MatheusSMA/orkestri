# orkestri mod: the view library

`orkestri mod 'JSON'` (or `--file panel.json`) draws your panel over your terminal. Orkestri draws it natively: no web
page, no HTML. Each call replaces the whole panel. `orkestri mod off` removes it. The person's phone shows the same panel.

## Two ways to write a panel

The simple form: `{"title", "tiles": [{"t", "s", "v"}], "progress": 0.6, "text", "items": [{"t", "s"}]}`.
A state `s` is one of `pass`, `fail`, `warn`, `run`, `idle`.

The view form: `{"title": "Name kept on your role", "background": "card", "view": NODE}`. A node is a JSON object
with one kind key, its style properties beside it (or inside `"style": {}`), and an optional `anim`.

## Nodes

| Node | Value | What it is |
|---|---|---|
| `col` | `[nodes]` | children top to bottom (CSS flex column) |
| `row` | `[nodes]` | children left to right (CSS flex row) |
| `box` | `[nodes]` | a column with no gap: a card, a frame, a badge |
| `text` | `"words"` | text, wrapped to its width |
| `icon` | `"shield-check"` | a Lucide icon by name (`size`, `stroke`, `color`) |
| `bar` | `0.6` | a progress bar, 0 to 1; it glides to a new value |
| `ring` | `0.75` | a circular progress (`size`, `thickness`, `label`) |
| `spark` | `[3, 5, 2, 8]` | a line chart of the numbers (`area: true` fills under it) |
| `spinner` | `true` | a turning arc, for work in progress |
| `dot` | `"pass"` | a coloured dot (`size`) |
| `space` | `true` | empty room: with `grow: 1` it pushes the next ones to the end |

## Style (CSS names)

- Layout: `gap`, `padding` (`8`, `[v, h]`, `[top, right, bottom, left]`), `align` (`start`, `center`, `end`,
  `stretch`), `justify` (`start`, `center`, `end`, `between`, `around`, `evenly`), `wrap: true`, `grow: 1`,
  `width` and `height` (a number in px, or `"50%"`).
- Box: `background`, `gradient: ["#7c3aed", "#db2777"]` with `gradient-direction` (`"horizontal"`, or degrees such as
  `"135deg"`), `border` (its width), `border-color`, `radius`, `shadow` (the blur, such as `12`), `glow` (a colour),
  `opacity`.
- Text: `color`, `font-size`, `font-weight` (`400` to `900`, or `"bold"`), `font: "mono"`, `text-align` (`left`,
  `center`, `right`).
- Bars and rings: `color` (the fill), `track` (the rest), `fill: ["#22c55e", "#3b82f6"]` (a gradient fill on a bar).

Defaults: `col` and `row` have a gap of 8; a `row` centres its children vertically; a `col` stretches them across.

## Colours

The theme's colours follow light and dark mode: `fg`, `muted`, `subtle`, `accent`, `pass`/`success`,
`fail`/`danger`, `warn`/`warning`, `run`/`info`, `idle`, `bg`, `card`, `border`, `transparent`. CSS colours also work:
`#rgb`, `#rrggbb`, `#rrggbbaa`, and the basic names. Add `/N` for N % of a colour: `"pass/10"` is a light green
background.

## Animation

`"anim": "pulse"`, or `"anim": {"name": "slide-up", "duration": 400, "delay": 120}` (milliseconds).

- Loops: `pulse`, `blink`, `bounce`, `float`, `shake`, `glow` (with a `glow` colour), `shimmer` (a light sweeping
  across the box), `spin` (turns a `ring`), `ping` (rings spreading from a `dot`).
- Once, when the panel changes: `fade-in`, `slide-up`, `slide-left`. Give them growing `delay`s to make children
  enter one after another.

## Example

```json
{"title": "DevOps Review", "view": {"col": [
  {"row": [{"icon": "shield-check", "size": 22, "color": "accent"},
           {"text": "DevOps Review", "font-size": 18, "font-weight": 700},
           {"space": true, "grow": 1},
           {"box": [{"text": "Round 2", "font-size": 11, "color": "accent"}], "padding": [3, 8], "radius": 99, "background": "accent/15"}]},
  {"row": [
    {"col": [{"text": "Lint", "color": "muted", "font-size": 11}, {"text": "PASS", "font-size": 20, "font-weight": 800, "color": "pass"}],
     "grow": 1, "padding": 12, "radius": 12, "background": "pass/10", "border": 1, "border-color": "pass/40", "anim": {"name": "slide-up", "delay": 0}},
    {"col": [{"text": "Tests", "color": "muted", "font-size": 11}, {"row": [{"spinner": true, "size": 16, "color": "run"}, {"text": "running", "color": "run"}]}],
     "grow": 1, "padding": 12, "radius": 12, "background": "run/10", "anim": {"name": "slide-up", "delay": 120}},
    {"ring": 0.72, "label": "72%", "size": 64, "color": "accent", "anim": {"name": "fade-in", "delay": 240}}]},
  {"bar": 0.72, "fill": ["#7c3aed", "#22c55e"], "size": 6},
  {"spark": [4, 6, 5, 9, 7, 11, 10], "height": 40, "area": true, "color": "accent"}
]}}
```

Keep a panel to what the person needs at a glance; redraw it when the state changes.
