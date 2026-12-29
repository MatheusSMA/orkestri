# Wire app

Orkestri Wire is the phone app: one page (`crates/app/src/wire.html`, compiled into the exe) served by the small HTTP
server in `crates/app/src/wire.rs` (port 7787, access code in a cookie, home network or the Cloudflare tunnel). No
framework, no build step.

## Same codebase

The phone never edits files or stores of its own. Every change it makes is a batch of ops sent to `POST /api/ops`,
and each op runs on the window's thread through the same store call the desktop canvas makes for it:

| op | fields | store call |
|----|--------|------------|
| `create` | `id` (a new UUID), `kind`, `x`, `y` | `cards::create` + `node.create` (as the canvas's `create`) |
| `move` | `id`, `x`, `y` | `node.setFrame` |
| `delete` | `id` | `node.deleteMany` |
| `duplicate` | `id`, `temp`, `x`, `y` | `node.duplicate`, a note or a terminal as on the desktop (the answer maps `temp` to the new id) |
| `link` / `unlink` | `a`, `b` | `canvas::ends::connect` / `connection.delete` |
| `rename` | `id`, `name` | `note.rename` (a note) or `node.patch` `name` |
| `note` | `id`, `text` | `note.write` (+ `autoName`, + the open editor reread) |
| `power` | `on`, `id` (a terminal's card; left out: the whole workspace) | `terminal.reload` / `terminal.unload`, `workspace.setUnloaded` |
| `mode` | `id`, `auto` | `node.patch` of a terminal's `isManager`: automatic (opens terminals on its own) or manual (asks) |
| `items` | `id`, `items` | `node.patch` of a checklist's `items` |

Anything else is refused. `check` in `wire.rs` validates each op against the workspace as the earlier ops left it
(cards exist, ids and kinds whitelisted, places are finite numbers, texts bounded); a refused op does not stop the rest.
So a change to how the desktop makes, links or edits a card reaches the phone with no phone code.

## Endpoints

- `GET /api/workspaces`: `{ workspaces: [{ id, name, active, cards, host, offline }], kinds: [{ kind, name, w, h }], version }`.
  `kinds` is what the phone's "Criar" sheet offers (`PHONE_KINDS`, minus kinds of modules that are off).
- `GET /api/workspace?id=&etag=`: the workspace's cards (`id, kind, x, y, w, h, z, title` plus per kind: `term`
  for a terminal, `text` for a note, a text, a portal's url, a folder's path, `items` for a checklist), its links
  between two cards (`id, a, b`), `generation` and `etag`. With the current `etag` it answers `{ unchanged: true }`.
  One of another computer (`host` in the list, BUGS #658) is opened by being asked for: `{ opening: true }` until it comes,
  and it closes 60 s after the last ask (`GET /api/terminals?ws=<id>` counts as one).
- `POST /api/ops`: `{ workspace, ops: [...] }` → `{ ids, errors: [{ at, error }], snapshot }`.
- `GET /api/terminals`: every terminal with `workspaceId`, `state` (`ask` while a question waits on its screen,
  else working / ready / fresh / idle / stopped), `label`, `question` and the last lines of its screen (`tail`).
  Also `card` (its card's id), `by` (the terminal that recruited it, while linked: the list folds it in there) and `off`;
  `GET /api/workspaces` gives `off` for one that rests (BUGS #666, #668). A terminal in manual mode that asks to open
  another (`recruits.rs`, BUGS #669) is in state `ask` with that question, answered by `/api/choose` as any other.
- `POST /api/logout`: forgets the code cookie.
- `POST /api/upload?name=`: the raw bytes of a photo or file (30 MB at most), saved as `<profile>/wire/arquivos/<ms>-<name>` (cleared after 7 days, or oldest first past 300 MB: `prune`)
  (name kept to letters, digits, `.-_`); answers `{ path }`.
- `POST /api/voice`: a WAV (the page decodes any recording and resamples it to 16 kHz mono) heard by the desktop's
  dictation (`voice::transcribe`); `{ text }`, 409 while the voice pack is not downloaded.
- `GET /api/lead`: the talk with the Lead, each round with `acts` (`{ n, words, text, asks, bad }`). `POST /api/lead/state`
  (`{ always }`, `{ drop: note }`, `{ act: n, yes }`, or nothing): 24/7, what it follows, and the answer to what it asks.
- `GET /api/tree`: the Lead's `@` tree (`lead::tree`): rows `{ depth, key, label, side, tag, kids, agent, color }`, every
  workspace and terminal unfolded (the page folds them).
- `/api/terminals` gives each terminal's `color` (its icon's) and `agent` `antigravity` too.
- `GET/POST /api/groups`: the phone's groups of terminals `[{ id, name, terms, open }]` (`<profile>/wire/grupos.json`),
  the whole list each time; the canvas does not know them.
- `/api/send` also takes `parts`: `text`, a mention (`agent`, `note`, `portal`, `item`, `group` with `name`, typed as
  the composer's tag) and `image`/`file` with a `path` from `/api/upload` only.
- `/api/workspaces` lists `presets` (`id, name, agent`) and op `create` of a terminal takes `preset`; `/api/terminals`
  gives each terminal's `agent` (`claude`, `codex`, `shell`); `/api/screen` leaves out the agent's input box.
- `/api/choose` takes `text` for a choice that takes words ("Type something."): typed into it before Enter.
- `POST /api/diag`: the canvas' last touches when a zoom button is pressed right after a gesture (a frozen canvas), appended to `<profile>/wire/diag.log` (200 KB at most).
- Unchanged: `/api/lead`, `/api/tap`, `/api/type`, `/api/shot`, `/api/ping`.

## How the page syncs

The page keeps the snapshot it was given (`base`) and the edits not yet in it (`inflight`, then `pending`). What it
draws is `base` with those edits applied on top, so an edit shows at once. Edits wait 500 ms (a note's typing, a
checklist's ticks and a card's moves fold into their latest), then leave as one batch; the bar's pill shows
"N no celular", "Enviando…", "No PC". Every 2 s the page polls only what the screen shown needs; a snapshot that left
before the last batch was applied is dropped, so a poll never undoes an edit.

## Cards of any kind (extensions)

A kind the page has no drawing for (an extension's card, the coming `docker` and `ssh` cards) still shows: a card with
its title, its kind's name and a text body. The body is `body_of` in `wire.rs`: the card's own fields that read as
words (text, numbers, the size of a list), one `name: value` a line, 600 characters at most. It runs on every poll,
so it reads nothing outside the snapshot. `orkestri see` is not used for it: it answers per linked terminal and, for
many kinds, takes a picture of the canvas or runs a program (git, adb), too slow to run every 2 s for every card.

To give a kind its own phone look:

1. In `card()` in `wire.rs`, add an arm for the kind that puts what the phone needs into the card (as `checklist`
   puts `items`); add live data in `live()` if it is not in the node (as a terminal's screen).
2. In `wire.html`, add a branch for the kind in `cardInner` (the canvas card) and, for a screen of its own, a section
   and a renderer like `renderList`; `openCard` picks the screen.
3. A change the phone makes to it is a new op: add it to `Op`, `check` and `apply` in `wire.rs`, calling the store
   call the desktop card uses, and to `applyOp` in the page (the same change on the page's copy).

## Testing

`cargo test -p orkestri --bin Orkestri wire` covers the snapshot builder and the ops check. Live: start a dev
Orkestri with `ORK_WIRE_PORT=7797` and Wire on in its `preferences.json`, take the cookie from `/?k=<code>`, then use
the API with curl, or open the page at phone size in headless Chrome (`--remote-debugging-port`, touch emulation).
`/#canvas`, `/#lead` and `/#settings` open that tab.

## Android app

`android/` is the phone app: plain Java with the SDK's tools, no Gradle (`bash android/build.sh` makes
`android/build/orkestri-wire.apk`, version from `version.json`; `tools/release.ps1` builds it and publishes it as
`OrkestriWire.apk`). It shows the PC's own page in a WebView, so the page stays the one codebase; the app adds only what a
page cannot do:

- Pairing (`Pair.java`, the page's `#s-pair` look: `Style.java` has its colours, Geist and buttons): "Ler QR code" rises
  a card with the camera (Camera2 + ZXing core, `Scanner.java`) in a rounded square under `QrFrame`; "Colar link do QR"
  (Settings › Wire copies it on the PC); "Digitar o código" asks every address of the phone's /24 on port 7787
  (`Wire.find`), home only; or a link shared to the app. `Wire.java` keeps the code, the tunnel's address and the home one (`lan`); each start, and each network change,
  it tries home first (`/api/ping`), else the tunnel. `/api/ping` answers `public`, the tunnel's address now, which the
  app saves while home, as the tunnel gets a new one each time Orkestri starts. When none answers, the wait screen
  lists why for each address (`Wire.why`, from `Wire.cause`: DNS, no answer, refused, TLS, HTTP status) and, for a name
  the network's DNS does not find, points to Android's Private DNS (BUGS #545).
- Away from home after a restart (BUGS #417): each new tunnel address is posted to ntfy.sh (public, no account) by
  `wire.rs` `beacon`, on topic `orkestri-wire-<first 16 bytes of SHA-256("orkestri-wire-topic:" + CODE) in hex>`, as
  base64(nonce 12 bytes + AES-256-GCM of the address with key SHA-256("orkestri-wire-key:" + CODE)), again every 6 h
  (ntfy keeps a message 12 h). When neither saved address answers, `Wire.reach` polls
  `https://ntfy.sh/<topic>/json?poll=1&since=all`, opens the newest message and tries that address. Settings › Wire
  "Abrir com o computador" puts Orkestri in the user's `Run` key (Linux: `~/.config/autostart/orkestri.desktop`), so
  Wire is up again after a restart. Checked: the Rust seal opened by the Java code, a post and poll on ntfy.sh.
- `window.OrkestriApp` (the page checks it as `app`): `haptic(name)` (`Haptics.java`, the page's `buzz` names), `vibrate(json)`, `recStart()`/`recStop()` (16 kHz mono WAV handed
  back to `wireAudio(base64)`, as the page's microphone is refused on plain http), `scan()`, `forget()`, `flags(json)`
  (the page's warning switches). The phone's back button calls `wireBack()`.
- File pickers: "Tirar foto" writes to the app's cache through its own provider (`Shots.java`), not the gallery.
- `WatchService`: while paired and a warning switch is on, a foreground service polls `/api/terminals` every 4 s and,
  with the app not in front, notifies a question (its `choices`, up to 3, are buttons posting `/api/choose` through
  `ChoiceReceiver`) or a terminal that stopped working.

Testing: `emulator -avd <avd>`, `adb install -r android/build/orkestri-wire.apk`, then pair a dev Orkestri with
`adb shell am start -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT "'http://10.0.2.2:<port>/?k=<code>'" -n com.orkestri.wire/.MainActivity`
(the emulator reaches the PC at 10.0.2.2).
