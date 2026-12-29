# Coop: a workspace that runs on another computer

One Orkestri (the host) runs the workspace: its terminals, agents, notebooks, files and pages. Another Orkestri (the
guest) shows it beside its own workspaces and works in it. Nothing of it runs on the guest.

## Use

- **The Computers box:** the monitor button by the workspaces' heading, or Settings › Wire › Coop › "Computadores". It
  draws this computer and each one connected to it, with what is opened there from here, who comes in from it (and which
  workspace they are in), and which others it is connected to, by name.
- **Another computer of yours, on the same network:** open that box on both; each shows the other. "Conectar" on one, and
  both show the same six digits: confirm on both. Each side ticks whether the other may open all its workspaces, with full
  control. They stay paired, away from home too when cloudflared is there (the box offers to install it).
- **Another computer of yours, elsewhere:** "Copiar link" in the same box, and paste it in that box over there.
- **Someone else:** right-click a workspace › "Compartilhar…", choose what they may do, "Copiar link". A link
  works once, for 24 hours; each time a box opens it has a new one, and one that was never copied ends with the box. The
  same box changes what a person may do, or disconnects them.
- The host must be on, with Orkestri open. The guest connects again by itself.
- "Sair deste computador" (right-click the remote workspace) forgets the host.

## Permissions, per workspace

| Permission | What it allows |
|---|---|
| Só ver | The canvas, notes, terminal screens, cell results, pictures |
| Canvas e notas | Move, create and edit notes, texts, lists, drawings, connections |
| Terminais | Type, open and close terminals: **any command on the host** |
| Notebooks | Edit and run cells: **any Python on the host** |
| Arquivos | Read and write inside the workspace's folder |
| Portais | See and use the pages, **signed in with the host's accounts** |
| Controle total | All of it, and what has no permission of its own |

A blurred card stays closed to everyone but full control. A card with a path outside the app (an external note, a file in
a checklist) is made only by full control.

## What is shown how

- Drawn by the guest: terminals, notes, texts, lists, notebooks, file trees, drawings, connections.
- As a picture: files that are images, albums, and pages (live, with mouse and keyboard, with "Portais" or full control).
  A page opens on the host when someone looks at it, even with its card off the screen, another workspace open or the
  window minimised, and closes a minute after nobody does. A resting one shows "Acordar". On a Linux host, and with the
  Servo engine, a page shows only while its card is on the host's screen.
- A workspace that rests has a moon in the guest's list, open there or not (BUGS #666). Its menu rests and wakes it with
  full control; a terminal that is off has the moon in "Mostrar Terminais", and a press on it turns it on ("Terminais").
- A terminal in manual mode that asks to open another (BUGS #669) shows its popup on the guest too, while the workspace is
  open there; "Terminais" may answer. The guest sees the program's name, never the command line or the folder.
- Copy and paste use the guest's own clipboard. A picture or file (up to 20 MB) pasted or dropped on a terminal, its chat,
  a note, a checklist or the canvas is handed over to the workspace's folder on the host and its path there is used:
  "Terminais" for a terminal and its chat, full control for the rest. Both computers need 0.1.181.
- Text selected with the mouse in a terminal is copied to the guest at once, whatever "Copiar texto ao selecionar" says: a
  drag is never sent to the program there (Claude Code, Codex), which would copy it to the host's clipboard.
- A note's pictures show on the guest when they are in the workspace's folder on the host (both on 0.1.182); others show
  their name.
- A terminal has one size for everybody: the one of the last computer to use it (typing or pressing in it; a wider place,
  as the simple view, takes it at once). Where it does not fit it is drawn smaller. It takes "Terminais".
- Responsibilities and their panels (BUGS #673): between the owner's computers (full control), Settings › Agentes ›
  Responsabilidades sends one, or only the chosen mod, to a connected computer, lists what another has, brings one here and
  picks the mod its terminals show there. It is kept where it goes, for every workspace. The same id, else the same name, is
  the same one: other contents are replaced only after a question, and no panel made there is lost. A terminal there may be
  given one that only the guest has: it goes there first, and one of the same name there is used as it is. Both on 0.1.198.
- The simple view of a shared workspace (on or off, pages, panes) is each computer's own, kept with its access.
- `@` in a terminal lists what it is linked to on the host, by name; a blurred card is left out.
- In the sidebar (the workspaces and the simple view's list) they stand under the name of their computer, after this one's;
  a press on it folds them away (preference `coopFolded`, by which computer it is, not its name).
  Two computers of one name are two, the second with "(2)"; the right-click "Renomear" gives one a name on this
  computer only (preference `coopNames`). The simple view lists a workspace not opened yet with "Abrir".
  A filter lists them all together.
- As a name only: extension windows, bots and any other kind.

## The Lead

The Lead of the computer in front of you sees and commands the terminals of your other connected ones (BUGS #674): it
asks that computer itself (`ask` with the key `lead`), so no workspace has to be open here. Only a computer given whole,
with full control, answers; full control of one workspace is not enough. It is logged there as what else a guest does,
except looking. See `docs/superpowers/specs/2026-12-29-lead-24-7-design.md`.

## How it travels

Port 7787 (or 17787, 27787, 37787 when it does not open: Windows sets ports aside for WSL, Docker and Hyper-V; the link says
which, and a guest looks on the others by itself), path `/coop`: a WebSocket with a Noise channel inside (`NNpsk0_25519_ChaChaPoly_BLAKE2s`), so the tunnel never
reads it. Addresses tried: the local network, the last one that worked, Cloudflare's quick tunnel, an overlay network. With
phone access (Wire) off, every other path of the port answers 404.

While the Computers box is open, and only then, a computer says its name, its id (a digest) and its port by UDP broadcast
(47787 to 47790) and answers who asks to pair (`crates/coop/src/near.rs`), never through the tunnel. That channel is made
with a public secret, so the digits, which come from the channel's hash and a number of each side (the asker's committed
first), are what tells that nobody stands in between. Links are handed over only after both people agreed.

Code: `crates/coop` (protocol, permissions in `policy.rs`, host, guest), `crates/app/src/coop` (the app's side),
`crates/pty/src/watch.rs` (a terminal seen from elsewhere). A new desktop method must be listed in `policy.rs` or a test
fails. The log of who did what is `<profile>/coop/log.txt`.
