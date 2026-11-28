# RAM benchmark: Rust Orkestri against Electron Orkestri

2026-11-18, one machine, one session. The reason for the rewrite is memory, so this measures memory only.
Protocol (RAM, idle): private bytes per group, 60 s settle, then one sample a second for 60 s.

## Scene

The scene of the earlier numbers: one workspace with 1 note, 3 PowerShell shells and 2 ropes (note to shell A, shell A
to shell B). It is built by the Electron smoke group `orkestri/test/smoke/ram-bench-smoke.cjs` through the bridge; the
data folder of that run is the seed of every Rust run (`target/bench/seed`, same files on disk), with the working
folders pointed at each run's own profile home and `hardwareAcceleration` set per mode. Every run uses a new throwaway
profile, deleted after the run. No portal is in the scene, so no WebView2 process exists in any run.

## Method

- `tools/bench.sh <electron|gpu|cpu> <n>` ran one of them (removed with the Electron app; in git history before
  tag `electron-final`); `tools/ram.ps1` samples it.
- Electron Orkestri: this worktree's sources (`npm --prefix orkestri run build`, Electron 44.5.1), started by
  `node orkestri/desktop/launch.cjs --smoke --ram-bench` exactly as every smoke group runs: throwaway profile
  `profiles/orkestri-next-smoke-<time>`, window created hidden (`show: false`), core `dist/orkestri-core`. Sampling
  starts when the group has written `ram-bench-ready` (the three shells show their prompt).
- Rust Orkestri: release `dist/orkestri/Orkestri.exe` from `tools/pack.ps1` (no `inspection` feature), started with
  `ORK_DATA=<copy of the seed>` and `ORK_OFFSCREEN=1` (window shown far off screen and inactive, as `tools/shot.sh`;
  window material on, default scale). `gpu` = preference on (glow, OpenGL on the GPU); `cpu` = preference off (wgpu on
  WARP). Sampling starts when the process starts; the 60 s settle covers the shells' start.
- Measured: private bytes (`PrivateMemorySize64`, committed memory) of the root process and every descendant, by parent
  process id. Shells and their console hosts (`powershell`, `conhost`, `OpenConsole` and everything below them) are
  counted apart and left out, as in the earlier numbers. Electron's figure includes its own core (`orkestri-core.exe`
  and `node.exe`); the Rust core runs inside `Orkestri.exe`.
- Order alternated per round: Electron, Rust GPU, Rust CPU, five rounds. A run's value is the median of its 60 samples;
  the result is the median of the five run values. Raw samples: `target/bench/<kind>-<n>.json` (not committed).
- Machine: Windows 11 Pro build 26200, Intel i9-11900KF (8 cores), 31.8 GB RAM, NVIDIA GeForce RTX 4070 SUPER (driver
  32.0.16.1664) plus three virtual display adapters, display scale 150%. Other agents were building and running their
  own debug apps on the machine during the session (not idle, as the protocol asks).

## Results (MB, private bytes, shells excluded)

| Run | Electron Orkestri | Rust, hardware acceleration on (GPU) | Rust, off (CPU, WARP) |
| --- | ---: | ---: | ---: |
| 1 | 432.5 | 224.4 | 136.6 |
| 2 | 437.6 | 223.7 | 137.1 |
| 3 | 292.2 | 212.2 | 136.8 |
| 4 | 409.6 | 209.5 | 136.7 |
| 5 | 422.1 | 224.2 | 136.5 |
| **Median** | **422.1** | **223.7** | **136.7** |
| Min to max | 292.2 to 437.6 | 209.5 to 224.4 | 136.5 to 137.1 |
| Interquartile range | 84.1 | 13.5 | 0.4 |
| Processes counted | 6 (7 in run 1) | 1 | 1 |

Within a run the value is flat: every Rust run and Electron runs 2 to 5 vary by less than 5 MB over their 60 samples
(Electron run 1 peaked at 509.3 once, median 432.5).

Electron per process (run 5, last sample; roles inferred from size, not from the command lines): renderer 232.0,
browser 80.5, GPU 61.1, a utility 13.4, `node.exe` (core
runtime) 21.4, `orkestri-core.exe` 12.6. Run 3's renderer held 103.5 instead of 224 to 250 in the other runs, which is
the whole of its lower total; why was not looked into.

The shells (3 PowerShell and their console hosts) took 192 to 243 MB in every run of every kind, more than the whole
Rust app.

Against Electron Orkestri (same day, same scene): Rust GPU -198.4 MB (-47%), Rust CPU -285.4 MB (-68%). Both gaps are
larger than twice the larger interquartile range (168.2), so they count under the protocol's noise rule; GPU against
CPU (87.0) does too (twice 13.5 = 27.0).

Earlier figures (single runs, different builds, kept for reference): Electron MaestriP 565 MB, WebView2 prototype
379 MB, egui prototype 160 MB (glow). The Rust GPU figure is above the egui prototype's because this app holds the
whole core, stores and terminal screens in its one process and loads more fonts (Segoe UI, Cascadia Mono, Segoe UI
Symbol and Emoji, Segoe Icons, five Geist weights). The prototype's 143 MB empty-window floor was attributed by its
handoff to the OpenGL driver; the CPU mode does not load that driver, which fits its lower figure (not proven).

## What was not measured

- GPU memory (dedicated and shared), working set, CPU time, frame times, start time: not sampled.
- A visible window: Electron ran hidden and Rust off screen; a window on screen at 150% may hold more (back buffers).
- WebView2 with and without `--disable-gpu`: no portal in this scene.
- `hdrshot-egui-backend` (CPU rasteriser for egui 0.37) as the CPU path: not built. It is a rasteriser only; using it
  means replacing eframe's runner (window, events, viewport commands, transparency, inspection) for that mode, while
  wgpu on WARP is a renderer switch inside eframe. `egui_software_backend` 0.0.3 targets egui 0.34 and cannot be used.
- Cold start (needs reboots), longer idle, loaded scenarios (S3 to S7), other scales and themes.
- Rounds were 5, not the protocol's 10, and the machine was not exclusive.

## Modules: everything on against every optional module off (2026-11-19)

Same scene, method and machine as above, Rust only, hardware acceleration on (GPU), five rounds, order alternated per
round. The build is a release build of the working tree of that day (`cargo build --release -p orkestri`, no
`inspection`, in the agent's own target folder; `bin/orkestri.exe` beside it), so its figures are not those of the
2026-11-18 build above. "Off" is the seed with `modules` = every optional module false (drawing, file tree, portals,
bands, floors, routines, partituras) in its preferences. A second scene adds one portal card (address
`http://127.0.0.1:9/`, refused: WebView2 shows its error page) beside the note, three rounds. Each run is
`tools/bench.sh`'s Rust branch with that exe and those edits of the run's data copy; raw samples in
`target/bench-modules/` (not committed).

| Scene | Run | Everything on | Optional modules off |
| --- | --- | ---: | ---: |
| Benchmark scene (1 note, 3 shells, 2 ropes) | 1 / 2 / 3 / 4 / 5 | 230.1 / 229.1 / 215.8 / 231.0 / 227.9 | 231.7 / 227.6 / 229.2 / 228.0 / 230.8 |
| | **Median** (IQR) | **229.1** (8.7) | **229.2** (3.4) |
| Same scene + 1 portal card | 1 / 2 / 3 | 384.2 / 383.6 / 384.2 | 230.0 / 214.5 / 241.9 |
| | **Median** (IQR) | **384.2** (0.7) | **230.0** (27.5) |

MB, private bytes, shells excluded, as above.

- Without a portal the two are the same within noise (+0.1 MB): the optional modules hold no memory of their own while
  they have nothing on the canvas (no thread, no cache; the routine timer is a wake-up of the desktop's worker, not
  memory).
- With a portal on the canvas, on = Orkestri.exe 230.3 plus six WebView2 processes (`msedgewebview2.exe`) 153.9; off = Orkestri.exe alone, the card painting its "Módulo desligado" placeholder and
  no WebView2 environment made. Saving: 154 MB (-40%), more than twice the larger IQR (55.0).
- Not measured: the CPU mode (WARP), a drawing-heavy or file-tree-heavy scene, and the WebView2 processes after a portal
  is switched off while the app runs (they stay until the next start; the settings say so).

## Correction (2026-11-19): the no-GPU figure

The 137 MB of "Rust release, GPU off (WARP)" above was very likely measured before the off-screen window had drawn
anything. Measured again while drawing (cpu-mode agent, same scene, release): the no-GPU mode uses about 460–575 MB
private bytes (software Direct3D allocates its buffers on the first frame), against 206–228 MB with the GPU. Removing
software Direct3D from that mode (own window loop or a surface-less egui-wgpu) is expected to cut about 250 MB; not done.
