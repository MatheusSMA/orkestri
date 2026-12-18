# Coop: a workspace that runs on another computer

One Orkestri (the host) runs the workspace: its terminals, agents, notebooks, files and pages. Another Orkestri (the
guest) shows it beside its own workspaces and works in it. Nothing of it runs on the guest.

## Use

- **Another computer of yours:** Settings › Wire › Coop › "Parear meu outro PC" makes a link. On the other computer, the
  button by the workspaces' heading (or "Colar link" in the same settings) takes it. It sees every workspace, with full
  control.
- **Someone else:** right-click a workspace › "Compartilhar…", choose what they may do, "Criar link de convite". A link
  works once, for 24 hours. The same box changes what a person may do, or disconnects them.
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
| Controle total | All of it, and the pages (they may be signed in as the host's owner) |

A blurred card stays closed to everyone but full control. A card with a path outside the app (an external note, a file in
a checklist) is made only by full control.

## What is shown how

- Drawn by the guest: terminals, notes, texts, lists, notebooks, file trees, drawings, connections.
- As a picture: files that are images, albums, and pages (live, with mouse and keyboard; full control only, and only while
  the page is open on the host).
- As a name only: extension windows, bots and any other kind.

## How it travels

Port 7787, path `/coop`: a WebSocket with a Noise channel inside (`NNpsk0_25519_ChaChaPoly_BLAKE2s`), so the tunnel never
reads it. Addresses tried: the local network, the last one that worked, Cloudflare's quick tunnel, an overlay network. With
phone access (Wire) off, every other path of the port answers 404.

Code: `crates/coop` (protocol, permissions in `policy.rs`, host, guest), `crates/app/src/coop` (the app's side),
`crates/pty/src/watch.rs` (a terminal seen from elsewhere). A new desktop method must be listed in `policy.rs` or a test
fails. The log of who did what is `<profile>/coop/log.txt`.
