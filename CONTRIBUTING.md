# Contributing to Orkestri

Thanks for helping. Orkestri is under the [MIT License](LICENSE); what you contribute is under it too. Changes reach `main` only through pull requests: `main` is protected, nobody pushes to it
directly, and every pull request is reviewed by the maintainer before it is merged (squashed into one commit).

## How to send a change

1. Fork the repository and clone your fork.
2. Make a branch for one change: `git switch -c fix/link-color` (`feat/...`, `fix/...`, `docs/...`).
3. Make the change. Read [`orkestri-rs/DEVELOPING.md`](orkestri-rs/DEVELOPING.md) first: where things are, how to add a
   setting, a backend method or a screen element, and how to check it.
4. Check it:
   ```
   cd orkestri-rs
   cargo test --workspace --exclude ork-core
   CARGO_TARGET_DIR=target/core cargo test -p ork-core
   ```
   A change you can see on screen: run the app (`tools/shot.sh`, in DEVELOPING.md) and attach a screenshot to the pull
   request.
5. Push the branch to your fork and open a pull request against `main`. Fill in the template: what changed, why, and how
   you checked it.

Keep a pull request to one change. A large or new feature: open an issue first, so we agree on it before you build it.

## Commit messages

One line, a type in brackets, then a short description:

```
[fix] link pill stays inside the window
[feat] slash menu lists the agent's skills
```

Types: `feat`, `fix`, `docs`, `test`, `build`, `perf`, `style`, `refactor`, `chore`, `ci`, `remove`. No emoji.

## Rules of the code

- Build screens from the design system ([`orkestri-rs/DESIGN.md`](orkestri-rs/DESIGN.md)), so they look like the rest.
- A new backend method goes in `crates/desktop/src/contract.rs` with its tests.
- Extensions and themes: a change to what they can do updates [`docs/store.md`](orkestri-rs/docs/store.md) and
  [`docs/themes.md`](orkestri-rs/docs/themes.md) in the same pull request.
- Never commit secrets, signing keys or personal data, and never point a test run at your real profile (copy its `data`
  folder first).

## Reporting a bug

Open an issue with what you did, what you expected, what happened, the version (Settings, About) and a screenshot when
it shows on screen.
