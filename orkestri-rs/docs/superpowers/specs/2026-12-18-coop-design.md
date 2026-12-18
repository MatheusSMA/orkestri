# Orkestri coop: a workspace that runs on another computer

Date: 2026-12-18. Status: outline approved by the owner in chat, this document waiting for review.

## What was asked

Owner, 2026-12-18: "faz um orkestri coop, que posso ter o mesmo orkestri, mas que esteja rodando no meu pc ... e que
possa trabalhar em outro pc com poder do meu aqui, e ter o workspace local também". For the owner and for anyone they
invite ("precisa funcionar geral"). What a guest may do is chosen in the settings, per workspace, up to full control.

Words used here: the **host** is the computer where the workspace lives and its programs run; the **guest** is another
Orkestri that shows it. One Orkestri can be both at once.

## What it must do

1. A workspace of the host appears in the guest's sidebar beside the guest's own, marked as remote.
2. Its terminals, agents, notebooks and files stay on the host. The guest needs nothing but Orkestri.
3. What either side changes appears on the other while both are open.
4. The owner pairs their own computers once and has every workspace with full control.
5. The owner invites a person to one workspace, with the permissions set for that workspace.
6. The owner sees who is connected, changes what they may do, and disconnects them at once.
7. It works on the home network and away from it, with no account.

Out of scope: working while the host is off or Orkestri is closed there, an offline copy of a remote workspace, two
people typing into one note at the same character, voice, and a server of our own.

## Approaches considered

| Approach | For | Against |
|---|---|---|
| **The guest draws the workspace itself, the host runs it (chosen)** | sharp at any zoom, little traffic, local workspaces beside it, permissions can be enforced per action | the most work |
| A video of the host's window | every card works at once | lag, takes over the host's screen, no local workspaces beside it, only all or nothing permissions |
| The phone's web page in a portal | exists today | made for a phone, no real canvas or terminal |

It fits the code because the window already reaches its data through one function (`store::Bridge`: method, arguments,
generation) and draws terminals from one object (`ork_pty::Manager`).

## Parts

New code goes in its own crate and modules. `wire.rs` (1,700 lines) only gains the hand-over of a connection.

| Part | Where | What it does | Depends on |
|---|---|---|---|
| Protocol | `crates/coop/src/protocol.rs` | message types, framing, versions | serde |
| Channel | `crates/coop/src/channel.rs` | the encrypted connection over a WebSocket | `tungstenite`, `snow` |
| Policy | `crates/coop/src/policy.rs` | what each capability allows; what a guest is shown of a document | `serde_json` only |
| Members | `crates/coop/src/members.rs` | invites, members, their secrets, revoking | an interface to storage |
| Host | `crates/app/src/coop/host.rs` | answers guests: document, changes, terminals | the parts above, `Wiring` |
| Guest | `crates/app/src/coop/guest.rs` | keeps the copy of remote workspaces, routes calls | the parts above, `Bridge` |
| Screens | `crates/app/src/coop/ui.rs` | Compartilhar, the invite box, who is connected, Settings › Coop | host, guest |

`crates/coop` knows nothing of egui or of the stores, so the protocol and the permissions are tested without the app.

## Connection

- **Server.** The one Wire already runs on port 7787. A request for `/coop` with an `Upgrade: websocket` header leaves
  `wire.rs` for the coop host before the phone's access code is looked at. The server and the tunnel run when the
  phone access is on **or** something is shared. With phone access off, every phone address answers 404.
- **Ways in, tried in this order:** the home network, the last address that answered, the Cloudflare quick tunnel, an
  overlay network (NetBird, Tailscale). The tunnel's address changes at each start; members learn the new one from the
  sealed beacon Wire already posts, under a coop key of its own.
- **Library.** `tungstenite`, blocking, matches the threads Wire uses. `WebSocket::from_partially_read` takes over a
  connection whose headers were already read. The guest uses its TLS client for the tunnel's `https` address.
- **Known limit.** Cloudflare offers quick tunnels for testing, with no uptime promise. The guest reconnects by itself
  (1, 2, 4, 8, then every 15 seconds). The channel does not know which way it came in, so a relay could replace the
  tunnel later without touching the rest.

## Encryption and identity

The home network is plain HTTP and the tunnel is opened by Cloudflare, so the channel is encrypted between the two
Orkestris whichever way it goes.

- Noise `NNpsk0_25519_ChaChaPoly_BLAKE2s` (`snow`), the member's 32-byte secret as the pre-shared key. Both sides prove
  they hold it; recorded traffic cannot be read later even if the secret leaks. Messages over 65,519 bytes are split.
- An **invite** is a link: `orkestri://coop/<base64url of { version, id, secret, name of the host, addresses, beacon
  key }>`. It works once and for 24 hours.
- On first use the host creates a **member** with a new secret, sends it through the encrypted channel and destroys the
  invite. A link read later by someone else opens nothing.
- Secrets are kept in files of the profile, not in `preferences.json`, which agents and extensions can read. On Windows
  they are sealed with DPAPI; on Linux the file is mode 600.
- Ten failed handshakes from one address in ten minutes refuse it for the rest of them, as Wire does.

## Permissions

Set per workspace, with a default for new invites. A member may have its own setting for a workspace.

| Capability | Allows |
|---|---|
| Ver (always) | the canvas, notes, lists, notebook results and **the terminals' screens** |
| Canvas e notas | create, move, edit, connect and delete notes, texts, lists, drawings and groups |
| Terminais | type into terminals, start, stop and create them, give them roles |
| Notebooks | edit and run cells |
| Arquivos | read and write files in the workspace's folder |
| **Controle total** | all of the above, floors, archiving and the workspace's own settings |

Presets in the box: **Só ver** (default), **Escolher o que pode**, **Controle total**. Terminais, Notebooks and Controle
total show: "Quem tem isso consegue rodar qualquer comando neste computador, não só neste workspace." Só ver says that
the terminals' screens are visible and may show passwords or keys.

Rules the host enforces, whatever the guest's program does:

- **Denied unless listed.** Each method of the contract maps to one capability. A method with no entry is refused, and a
  test fails when the contract gains a method nobody classified.
- **By content, not only by name.** `node.create`, `node.patch`, `node.duplicate` and `node.deleteMany` are judged by the
  kind of card and the fields touched: a patch of a terminal's `command`, shell, folder, environment or remote settings
  needs Terminais; a card that starts a program needs Controle total.
- **Never remote, even with Controle total:** preferences, data and backups, profiles, updates, accounts, Git hosts, the
  clipboard, system dialogs, revealing files in Explorer, other workspaces. A paired own computer also lists and creates
  workspaces.
- **What is sent is filtered.** Each kind has a list of the fields a guest gets. Environment variables, SSH settings,
  API client secrets, bot tokens, portal logins and resume commands never leave. A kind with no list goes as its name
  and size.
- Every change by a member is written to a log with who, when and what (kept 30 days).

Protection of the guest: the host is not trusted either. Nothing in a remote document starts a program, opens a page or
reads a file on the guest. Paths in it are never opened locally; pictures come through the channel.

## The document

1. On connecting, the host sends the list of workspaces the member may see, then each one opened, filtered.
2. The guest keeps that copy in memory. `workspace.list` answers local workspaces plus the copies, so the sidebar and the
   canvas need no second path. Workspace, card and terminal ids are prefixed when they arrive (`coop:<host>:<id>`) and
   stripped on the way back, so they never meet a local one, even in a copied profile.
3. A call that names a remote workspace goes to the guest module, any other goes to the desktop as today.
4. **The window never waits for the network.** Reads are answered from the copy. Changes are applied to the copy at once
   and sent in order, each with the generation it was made against.
5. The host applies a change with the same call its own window makes, so the host's screen, its agents and other guests
   see it. It sends every guest the new document as a difference (JSON Patch) with its generation.
6. A refused or outdated change is undone by the next document, with a short notice. Two people moving the same card:
   the last one wins.

Creating and deleting cards, moving and patching are applied ahead of the answer. Links, floors and archiving wait for
the host and appear when it answers, as slow calls already do.

## Terminals

- The host adds `Manager::watch(id)`: under one lock it takes the screen as it is (cells, colours, cursor, modes, up to
  1,000 rows above) and starts the live output after it, so nothing is lost or doubled between the two.
- The guest adds `Manager::attach(id)`: a session with no process, fed by the channel. Terminal drawing, selection,
  search and scrolling then work unchanged. Attached sessions are never harvested, tracked for resume or killed.
- Typing goes to the host as bytes. The host's card sets the size of the terminal in columns and rows; a guest never
  resizes it.
- Only terminals on the guest's screen are streamed. Output is grouped every 30 ms. A guest more than 1 MB behind is sent
  a fresh screen instead of the backlog.

## Cards that cannot be drawn far away

| Kind | First delivery | Later |
|---|---|---|
| notes, texts, lists, drawings, groups, terminals | work | |
| notebook cells | results shown; editing and running in the second | |
| pictures and files | picture shown through the channel | open and save (Arquivos) |
| portals, extension windows, Docker, music, device | a card with the name and "Aberto no computador <nome>" | third delivery: live picture, clicks and typing |

## On screen

- Right click on a workspace: **Compartilhar…** opens a box with the permissions, the invite link (copy, QR) and who has
  access, each with a switch of permission and **Desconectar**.
- **Entrar em um workspace…** beside the new workspace button takes a link. A link pasted there shows the host's name and
  what it allows before connecting.
- Settings › Coop: this computer's name, own computers paired (**Parear meu outro PC**), people, what is shared, the log.
- A remote workspace has a small mark with the host's name. Offline it stays in the list, dimmed, with its last picture
  and "Reconectando…"; nothing can be changed meanwhile.
- Second delivery: each person's pointer with their name and colour, and their initials on the workspace.

## When something fails

| Case | What happens |
|---|---|
| The host closes or sleeps | the workspace dims, the guest tries again by itself; what was not confirmed is dropped and said |
| The connection drops for a moment | the guest reconnects and takes a fresh document and fresh screens |
| A member is removed | the connection closes at once and the secret stops working |
| Permission lowered while connected | applies to the next action; the guest's buttons follow |
| Different versions | the protocol number is compared; the older side is asked to update |
| Port 7787 taken, or no `cloudflared` | the messages Wire already has |

## Deliveries

Each is usable by itself, tested by the owner and published before the next.

1. **Your other computer.** Channel, own-computer pairing, the document both ways, terminals, reconnecting. The complete
   permission check is in from this delivery, though only full access is offered.
2. **Other people.** Invites, the permissions per workspace, who is connected, the log, pointers, notebooks, files.
3. **The rest of the cards.** Portals and extension windows as live pictures with clicks and typing.

## Tests

- **Policy:** a table of every contract method against every capability; patches that try to slip a command into an
  allowed card; documents filtered of each secret field.
- **Channel:** a wrong secret, a used or expired invite, a replayed, cut or oversized message, an older protocol.
- **Document:** random changes from two guests and the host end in the same document on all three.
- **Terminals:** a screen taken in the middle of fast output equals the host's; a slow guest catches up.
- **End to end:** two real Orkestris on this computer with separate profiles and ports (`ORK_WIRE_PORT`), one the host,
  driven by `ork-inspect`: pair, type in a remote terminal, move a card, cut the connection, come back.
- **By the owner:** a second computer at home, then away from home.

## Risks

| Risk | Answer |
|---|---|
| A guest with terminals controls the whole computer | said in the box, off by default, one press to disconnect |
| Screens that expect an immediate answer from the store | found by running the app with a 300 ms delay on every remote call, from the first delivery |
| A large document (notebooks with pictures) on each change | only differences are sent; pictures go apart, once, by their hash |
| The quick tunnel is slow or down | the home network goes first; the channel can take another way in later |
