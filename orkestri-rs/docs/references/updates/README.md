# The "O que há de novo" panel (Own, 2026-11-19)

Captures of the Rust app's update panel (`crates/app/src/whats_new.rs`), not of the original Maestri: it was built from
the design-system kit and is still to be matched to the owner's screenshot of the original's panel (ROADMAP.md item 1).

Made by the local update test of 2026-11-19: `tools/pack.ps1 -Features inspection` built 0.1.0, `tools/release.ps1
-Version 0.1.1` built and signed 0.1.1 (test notes), `OrkestriSetup.exe /S --root target/updates-root` installed 0.1.0
with an `update-config.json` pointing at a feed served from 127.0.0.1, and the installed app ran off screen at scale 1
(1280x800), driven and captured with `ork-inspect`. 07 and 08 are the refusals of a feed whose archive had one byte
changed and of one whose manifest was edited after signing.
