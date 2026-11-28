# Orkestri design system

The look of the Rust app, extracted from what the ported screens already draw (no redesign). The kit is
`crates/app/src/ui/` (`mod.rs`): every token as a named constant and every shared component as one entry point, each
the function the screens already use. Build a new screen from it so it looks like the rest.

See it all at once: `ORK_GALLERY=1` (or `ORK_GALLERY=light`) opens the gallery instead of the app, every token and
component with its states; the switch at the top right flips the theme.

```
TARGET=target/dev PORT=5760 tools/shot.sh gallery.png ORK_DATA=<copy of a data folder> ORK_GALLERY=1
```

| Dark | Light |
| --- | --- |
| ![gallery, dark](docs/gallery-dark.png) | ![gallery, light](docs/gallery-light.png) |

## Rules of the house

- **Same look as the Electron app.** Values are copied from `orkestri/ui/styles/*.css` and the JSX; a value that had to be
  calibrated carries a one-line comment saying what was measured. Do not round them (`6.125`, `16.25` are real).
- **Texts** come from `app.texts.get(key)` / `call(key, args)`: `texts.json` (first generated from the Electron
  app's texts, now edited directly), the app's own texts go in `own-texts.json`. Portuguese by default, English when the
  preference says so. No literal user-facing string in code.
- **Colours** only from `app.theme` (both themes). The few literals are browser colours that were measured (the focus ring
  `#db9a00`, the placeholder `#757575`, the window's caption buttons) and say so.
- **Text** is painted with `draw::text` (a CSS line box with Chromium's baseline rounding), never `ui.label`.
- **Glass for floating canvas controls**: anything that floats over the canvas is a `glass` pill holding 26 px `tool`s.
- **Menus are never custom-drawn**: every context menu, and every list a select opens, is `crate::menu`.
- **Lucide glyphs only** (`glyph.rs`, the `GLYPHS` table of `orkestri/ui/src/icons.jsx`, read by `build.rs`), stroke 2,
  at `icon::TOOL` / `MENU` / `SMALL`. A new glyph is added to that table. The settings' own `Icon` set stays in the
  settings.
- **Disabled** controls are painted through `faded` (0.45 of the whole control) and take no press (`Sense::hover`). A
  feature that is not there says "Indisponível" (`paint_tag`, or a tool's tooltip suffix) instead of hiding.
- **Interaction**: `ui.interact(rect, id, sense)` on the painted box; hover paper is `bg_hover`, faded in over
  `motion::DURATION` with `motion::ease`. Every icon-only control has a tooltip (`on_hover_text(label)`), which egui
  paints in the theme as a menu (`theme::popups`).
- **Boxes** go through `modal` (backdrop, Escape and a press on the backdrop close it); state only through `app.store`.
- **Own additions** (not ported from the Electron app) are marked `// Own (owner request <date>)`.

## Tokens

### Colours (`app.theme`, tokens.css)

| Field | Dark | Light | Use |
| --- | --- | --- | --- |
| `background` | `#1a1a1c` | `#f6f6f6` | the window, the main area, field paper in the settings |
| `canvas_bg` | `#1e1e1e` | `#ffffff` | the canvas |
| `grid_line` | `#303030` | `#00000014` | the canvas grid |
| `bg` | `#2c2c2e` | `#ffffff` | paper of menus, boxes, sheets, chosen segments |
| `bg_elevated` | `#3a3a3c` | `#f6f6f6` | notice, secondary buttons, the sub-tab bar |
| `bg_hover` | `#ffffff0f` | `#0000000d` | hover paper |
| `bg_active` | `#ffffff1a` | `#00000014` | pressed paper |
| `fg` | `#f5f5f7` | `#1d1d1f` | text |
| `fg_muted` | `#ebebf599` | `#3c3c4399` | hints, unchosen tabs, captions |
| `fg_subtle` | `#ebebf54d` | `#3c3c434d` | the faintest text |
| `border` | `#54545880` | `#0000001f` | rules, menu and floating borders |
| `border_strong` | `#ffffff24` | `#0000002e` | dialog borders, settings buttons, tags |
| `accent` | `#0a84ff` | `#007aff` | primary, lit menu row, focus border, switch on, pressed tool |
| `accent_soft` | `#0a84ff33` | `#007aff1f` | accent tints |
| `accent_text` | `accent` | `accent` | text in the accent on paper: a sheet's actions, links (`accent_text()`) |
| `destructive` | `#ff453a` | `#ff3b30` | danger text, failures |
| `warning` | `#ff9f0a` | `#ff9500` | "Indisponível" |
| `success` | `#30d158` | `#34c759` | done states |
| `sidebar_bg` / `sidebar_fg` | `#2c2c2e8c` / `#f5f5f7` | `#e9e9eb9e` / `#1d1d1f` | the sidebar |
| `sidebar_hover` / `sidebar_active` / `sidebar_border` | `#ffffff0f` / `#ffffff1c` / `#ffffff1a` | `#0000000d` / `#00000014` / `#0000001a` | sidebar rows and rules |
| `rope` | `#ffffff54` | `#00000044` | links between cards |
| `link_active` | `accent` | `accent` | a link while a request through it is pending and 1.5 s after anything crosses it, and the frames of its ends (`link_active()`) |
| `terminal_paper` | `#1a1a1e` | `#ffffff` | terminal cards |
| `card_rim` | `#ffffff14` | `#00000014` | the .5 px rim around every card on the canvas |
| `note_paper` / `note_ink` | `#fff9c4` / `#5d4037` | same | sticky notes |
| `glass_rgb` / `glass_highlight` | `44,44,46` / `#ffffff24` | `255,255,255` / `#ffffffb3` | `glass` |
| `icon` / `icon_soft` / `icon_softer` | `fg` at `d9` / `cc` / `b3` | same | glyphs of floating controls |
| `paper` | `#1a1a1c` | `#f6f6f6` | the window with no material behind it |

Also: `BACKDROP` (`#0000008c`, under a modal box), `FIELD_BORDER` (`#76768040`, settings fields in both themes).

The default theme is `theme::ORKESTRI` (dark base), made of the logo's colours in `brand.rs`; docs/themes.md
("Built-in themes") says what it is for. Text in the accent is `accent_text()`, never `accent`: Orkestri's accent
carries white text and is too deep to read as text on its paper.

### Type scale (`ui::type_`, `(font, line)`)

Geist (static 100/400/500/600/700 instances) and Cascadia Mono. Paint with
`let (font, line) = type_::BODY; draw::text(ui, x, top, line, text, font, color, Align2::LEFT_TOP, None)`.

| Token | Size / weight / line | Uses |
| --- | --- | --- |
| `HEADING` | 18 / 600 / 25.2 | empty-state title |
| `SHEET_TITLE` | 17 / 600 / 21.25 | a sheet head's title |
| `SHEET_CANCEL`, `SHEET_ACTION` | 17 / 500 / 24.29, 15 / 500 / 21.43 | a sheet head's Cancel and action |
| `TITLE` | 14 / 600 / 19.6 | dialog titles |
| `BODY` | 13 / 400 / 18.2 | the body text (72 uses) |
| `BODY_MEDIUM`, `BODY_STRONG` | 13 / 500, 13 / 600 / 18.2 | tabs, leading names, popover headings |
| `LABEL`, `LABEL_MEDIUM` | 12 / 400, 12 / 500 / 16.8 | card and sheet labels |
| `UI`, `UI_MEDIUM` | 11.375 / 400, 500 / 16.25 | canvas chrome: menu rows, toast, card titles |
| `BUTTON`, `BUTTON_PLAIN` | 11.5 / 500, 400 / 16.1 | primary; confirm-box buttons |
| `SMALL`, `SMALL_MEDIUM` | 11 / 400, 500 / 15.4 | hints, counts, feet (59 uses) |
| `SETTINGS_BUTTON` | 11 / 600 / 16.25 | `.ork-settings-button` |
| `SECTION` | 11 / 500, spacing .275, upper case / 16.25 | settings section titles |
| `SIDEBAR_HEADING` | 11 / 600, spacing .275, upper case / 15.4 | the sidebar's h2 |
| `COMPACT` | 10.4 / 500 / 14.86 | small sheet buttons |
| `TAG`, `COUNT` | 10 / 400 / 14, 10 / 700 / 15 | tags, badge counts |
| `MICRO` | 9.75 / 400 / 13 | terminal card title |
| `MONO`, `MONO_NUMBER` | mono 11 / 15.4, mono 12 / 16.8 | code and paths; stepper and zoom numbers |

### Spacing (`ui::space`)

Two scales, because two were measured. The canvas chrome and the sidebar are on ×0.8125 of a 4 px grid:
`HAIR 1.625`, `XXS 3.25`, `XS 4.875`, `S 6.5`, `M 8.125`, `L 9.75`, `XL 13`, `XXL 16.25`, `X3 19.5`, `X4 26`, `X5 32.5`
(gaps in a tool bar 4.875, inside a tool group 1.625, glass padding 4.875 × 6.5). Settings, dialogs and sheets use whole
px: `PANEL = [2, 4, 6, 8, 12, 16]` (settings column padding 16, row gap 12, section item gap 6.5). Use the scale of the
surface you build on.

### Radii (`ui::radius`)

`CHECK 2` · `SMALL 4` (`.ork-checkbox`, select list row) · `MENU_ROW 4.125` · `FIELD 6` (settings fields, selects,
steppers, icon buttons) · `MENU 6.125` (menus, floating boxes, sidebar rows) · `SEGMENT 7` · `BUTTON 8` (primary,
settings lists) · `NODE 8.125` (cards, sheet-head buttons) · `TABS 9` · `TOAST 9.75` · `DIALOG 10` · `SHEET 12.125` ·
`TOOL 13`. Pills and glass take `height / 2`.

### Elevation (`ui::elevation`, painted by `ui::shadow(ui, rect, radius, &layers)` before the box)

| Token | Layers (`0 dy blur spread #000000aa`) | Use |
| --- | --- | --- |
| `GLASS` | `.5 1.5 0 1a`, `6 20 0 14` | `glass` paints it itself |
| `FLOATING` | `4 6 -1 1a`, `2 4 -2 1a` | menus, floating boxes, toast, link pill |
| `node(t)` | `3 18 0 52` dark / `24` light | cards, the notice |
| `raised(t)` | `8 36 0 75` dark / `3d` light | selected card, ConfirmDialog, settings boxes |
| `SHEET` | `25 50 -12 40` | a sheet's paper |
| `KNOB` | `1 3 0 4d` | a switch's knob |
| `SEGMENT` | `1 2 0 1f` | the chosen segment of a tab pill |
| `LIFTED` | `20 60 0 26` | a card while dragged |

### Opacity (`ui::opacity`)

`DISABLED .45` (any disabled control, whole paint, `faded(ui, disabled)`), `SELECT_DISABLED .7` (a native select),
`MENU_OFF .5` (a menu row that cannot be chosen, a sheet action not yet allowed), `UNAVAILABLE .35` (the glyph of an
unavailable tool).

### Motion (`ui::motion`)

`DURATION .15 s` with `ease` = cubic-bezier(.4, 0, .2, 1) for hover paper, tool hover and the switch knob
(`ctx.animate_bool_with_time_and_easing(id, on, DURATION, ease)`); `bezier(x1, y1, x2, y2, t)` for other CSS curves.
The sidebar slides on a critically damped spring of rate 21.3/s (`shell/slide.rs`), the canvas tilt on `spring`. A
toast stays `TOAST = 4 s`. The introduction keeps its own CSS timings (`shell/onboarding.rs`).

### Icons (`ui::icon`)

Lucide, stroke `2`: `TOOL 16.25` in a 26 px tool, `MENU 13` in menu and sidebar rows, `SMALL 11.375` in small chrome
buttons and close crosses. `ui::glyph(app, ui, name, at, size, color)`; the glyph lands on the pixel grid as Chromium
puts an svg (`Glyphs::paint_on` for one inside a translated box). Colour: `icon` on glass, `fg_muted` at rest elsewhere,
`fg` on hover, `accent` when pressed, white on a lit menu row.

## Components

| Component | When | Call |
| --- | --- | --- |
| Glass pill | any control floating over the canvas | `ui::glass(ui, rect, &app.theme)` |
| Tool | a 26 px round button on glass (pressed, unavailable) | `ui::tool(app, ui, rect, Some(glyph), label, pressed, unavailable)` |
| Tool bar | a row of tools, separators, groups, link tools | `let mut bar = Bar::new(at, true); bar.tool(..); bar.separator(app, ui); bar.group(true)` |
| Card tool bar | a card's contextual bar on glass | `ui::pill(app, ui, &mut slot, \|app, ui, bar\| ..)` |
| Button | Primary (main action), Secondary (Cancelar), Danger (Excluir) | `ui::button(app, ui, id, Rect::from_min_size(at, ui::button_size(ui, label, Kind::Primary)), label, Kind::Primary, on)` |
| Any other button | a custom paper / font (sheet bodies) | `ui::plain_button(ui, id, rect, radius, fill, border, label, font, ink, on)` |
| Settings button | a 23 px bordered button in a settings row | `ui::settings_button(app, ui, rect, text, disabled, id)` |
| Icon button | a 28 px icon or character button (settings lists) | `ui::icon_button(app, ui, rect, Face::Icon(name, 11.0), disabled, label, id)` |
| Menu | every context menu and option list | `ui::open_menu(app, key, at)` once, then each frame `ui::menu(app, ui, key, &[Item::row(text, v).icon(g), Item::separator(), Item::sub(..), Item::row(..).danger()])` |
| Modal box | anything that asks before going on | `ui::modal(ui, id, width, BACKDROP, \|ui, rect\| height)` |
| Confirm | a yes/no question (deleting) | `ui::confirm(app, ui, id, title, body, go, cancel)` → `Some(true / false)` |
| Sheet | a form box: paper + head | `ui::paper(ui, rect, t.bg); ui::head(app, ui, id, rect, &Head { .. })` → `(cancel, save)` |
| Focus ring | the button with the keyboard as a box opens | `ui::ring(ui, rect, radius)` |
| Segmented tabs | equal tabs in a sheet | `ui::tabs(app, ui, id, rect, &labels, chosen)` → `Option<usize>` |
| Sub-tabs | the second tab row of the settings | `ui::subtabs(app, ui, &mut flow, &tabs, selected, base)` |
| Field | a one-line field in a box | `ui::field(app, ui, id, rect, radius::FIELD, 8.0, &mut text, type_::BODY.0, placeholder, max, focus)` |
| Settings field / area | the settings' 26 px field, 8-row mono area | `ui::settings_input(app, ui, rect, &mut text, placeholder, id, limit)`, `ui::textarea(..)` |
| Switch | an on/off preference | `ui::switch(app, ui, rect 38×22, on, disabled, id)` → `Out::Toggle(v)` |
| Check box | a list of choices (16 px) / a browser check box (13 px) | `ui::checkbox(app, ui, rect, on, disabled, id)`, `ui::native_checkbox(&t, ui, id, at, hit, &mut on, enabled)` |
| Select | one of a few options | `ui::select(app, ui, rect, value, &options, disabled, id)` → `Out::Pick(v)` |
| Stepper | a number with − / + and a sideways drag | `ui::stepper(app, ui, rect, &Step::new(v, "px").limits(1.0, 8.0, 24.0), id)` → `Out::Set(v)`; `ui::number_drag` alone |
| Settings page | a titled section of rows of label + hint + controls | `let mut f = Flow::new(l, r, y); ui::section(app, ui, &mut f, Some(title)); ui::row(app, ui, &mut f, label, hint, unavailable, vec![Ctl::Switch { .. }])` |
| List row | a bordered line of a settings list | `ui::list_item(app, ui, rect)` (`li_height(text, control)`) |
| Tag / badge | "Indisponível" | `ui::paint_tag(app, ui, x, top, text)` (`tag_width`) |
| Floating box | a popover beside its opener | `ui::toggle(ui, id, opener)` on press; `if let Some(a) = ui::opened(ui, id) { ui::floating(app, ui, id, rect, a, \|app, ui, r\| ..) }` |
| Toast | a short confirmation at the foot | `ui::toast(app, ui, text)` |
| Spinner | something loads or downloads (never a console window or a frozen frame) | `ui::spinner(ui, centre, size, ink)` (the quit layer's at 20, the store's at 12 and 16) |
| Notice | a refused action | automatic: set by `app.store` when a change is refused |
| Text block | wrapped text | `ui::lines(ui, left, top, width, line, text, font, color)` → height; `ui::centred(..)` |

Not exposed yet (private to their modules, to be lifted into the kit when a second screen needs them): the sidebar's
workspace / group / folder rows and its count badge (`shell.rs`), the shell's round Lucide icon button and 19.5 px small
button (`shell.rs`), the window caption buttons, the link-count badge (inside `Bar::link_tools`).

## Duplicates to merge later

Found while extracting; the kit points at the first one of each line. Not merged now: other agents are editing these
files.

- Round tool: `cards::tools::tool` (kit) and `shell::tool` (size and colour parameters, no pressed/unavailable).
- Icon button: `settings::controls::icon_button` (kit, own icons), `shell::icon_button` and `shell::small_button`
  (private, Lucide), `drawing/toolbar.rs` `button` (svg).
- Switch: `settings::controls::switch` (kit: measured, disabled knob), `dialog::switch`, `cards/terminal/dialog.rs`
  `Ui::switch`.
- Select: `settings::controls::select` (kit, native list), `shell::select` (opens `crate::menu`),
  `cards/terminal/dialog.rs` `Ui::select`.
- Field: `dialog::input` / `field` (kit), `settings::controls::input` (other border, kept as `settings_input`),
  `cards/terminal/dialog.rs` `Ui::input`.
- Segmented tabs: `dialog::tabs` (kit), `settings::controls::subtabs`, `cards/terminal/dialog.rs` `tabs`, the tabs drawn
  inline in `partituras/mod.rs` (score box).
- Sheet head: `dialog::head` (kit), `cards/terminal/dialog.rs` `head`; `floors::sheet_head` only wraps the kit's.
- Dialog box: `dialog::confirm`'s box and `settings::dialog` paint the same paper (radius 10, `border_strong`, `raised`);
  `settings/customize.rs` paints it inline again.
- Primary button: drawn inline twice (`main.rs` empty window, `shell::empty`); use `ui::button(.., Kind::Primary, ..)`.
- Shadows: `draw::outer_shadow` (kit's `shadow`: the exact CSS outer shadow) against `egui::epaint::Shadow` written
  inline (dialog.rs, shell notice and toast, partituras, settings, onboarding, the terminal dialog) and
  `cards::tools::shadow` (egui's, spread as a shrink). Same CSS values, slightly different blur.
- Wrapping: `dialog::wrap` / `lines` (kit) and `settings::controls::lines` / `para` (same code), `cards/terminal.rs`
  `wrapped`, `shell/onboarding.rs` `lines_of`.
- Colour mix: `settings::controls::lerp` and `Color32::lerp_to_gamma` (dialog switch); `cards::tools::mix` is
  `gamma_multiply`.
- Disabled: `faded` (kit: the whole control at .45) against per-colour `gamma_multiply(0.45)` in `dialog::switch`,
  `dialog::checkbox`, `shell::select`.
- Glyph painting: `Glyphs::paint` (kit), `settings::icon` (own set, own cache), `canvas/paint.rs` `icon` (own paths),
  `cards/terminal.rs` `paint_glyph` (a pass-through), `cards::tools::text` (a pass-through to `draw::text`).
- `shell::glyph_of_icon` and `cards::terminal::dialog::glyph_of_icon`.

Found bug (not fixed: it would change an existing screen): `settings::controls::select` gives its text
`rect.width() - 22 - ARROW` while `select_width` makes the box `widest + 18 + ARROW`, so the widest option is always cut
with an ellipsis when it is the chosen one (the gallery shows "Gra…" for "Grade").
