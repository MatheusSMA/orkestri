# Orkestri on Linux

Orkestri runs on Linux as an AppImage: one file, no install.

## Running it

1. Download `Orkestri-x86_64.AppImage` from the latest release:
   `https://github.com/MatheusSMA/orkestri-releases/releases/latest/download/Orkestri-x86_64.AppImage`
2. `chmod +x Orkestri-x86_64.AppImage`
3. `./Orkestri-x86_64.AppImage`

Needs x86_64 and glibc 2.39 or newer (Ubuntu 24.04, Fedora 40, Debian 13 and later), on X11 or Wayland with
Vulkan or OpenGL drivers. It needs WebKitGTK 4.1 for the portals (`libwebkit2gtk-4.1-0` on Ubuntu/Debian,
`webkit2gtk4.1` on Fedora; GNOME desktops have it; the AppImage says how to install it when it is missing) and
`libxkbcommon-x11` (`libxkbcommon-x11-0`). Orkestri runs on X11 (XWayland on a Wayland desktop): its portals' pages are
X11 child windows over their cards. A trackpad's pinch needs X.Org or XWayland 21.1 or newer. Distributions without FUSE: `./Orkestri-x86_64.AppImage --appimage-extract-and-run`.

The profile (workspaces, settings, terminals' home) lives in `~/.local/share/orkestri/profiles/orkestri-next`
(`$XDG_DATA_HOME` when set). Updates replace the AppImage file itself: Settings › Atualizações downloads the signed
`latest-linux.json` release and swaps the file on the next start.

## What uses system programs

Each feature calls a program the distribution provides; without it only that feature is missing.

| Feature | Program (Debian/Ubuntu package) |
|---|---|
| Downloads, voice models, bots | `curl`, `tar` |
| Open links and folders | `xdg-open` (`xdg-utils`) |
| File and folder pickers, confirmations | `zenity` or `kdialog` |
| Clipboard images | `xclip` (X11) or `wl-clipboard` (Wayland) |
| Notifications | `notify-send` (`libnotify-bin`) |
| Trash | `gio` (`libglib2.0-bin`) |
| Video backdrops | `ffmpeg` |
| Dictation (microphone) | `parec` (`pulseaudio-utils`) or `arecord` (`alsa-utils`) |
| Spoken replies | `paplay`/`aplay`; system voice: `spd-say` or `espeak-ng` |
| Bot tokens kept in the keyring | `secret-tool` (`libsecret-tools`); else a 0600 file in `~/.local/share/orkestri/secrets` |
| Keep awake while agents work | `systemd-inhibit` |
| Screen control (`orkestri computer`) | `xdotool`, `wmctrl`, `import` (ImageMagick) on X11; `grim` on Wayland |
| Bring the running window forward | `wmctrl` |

## Not on Linux yet

- A portal's page is hidden while its card is cut by the canvas's edge or a menu covers it (a window cannot be drawn
  under a menu); the agents' page pictures (`orkestri portal screenshot`) are not taken.
- Native window cards (another app's window on the canvas).
- The tray icon and "close to tray".
- The color profile of the display (colors are drawn as sRGB).

## Building

The Linux build runs in a Docker container on the build server, reached over ssh from this Windows checkout:

- `bash tools/appimage-remote.sh` (Git Bash) sends the sources to the ssh host `orkestri-build` (`~/.ssh/config`, or
  `ORK_LINUX_HOST`) under `~/11docker/containers/orkestri-build`, builds the image from `tools/linux-build.Dockerfile`
  once, runs `tools/appimage.sh` in it (rustup, cargo's cache and the target kept in the volume `orkestri-root`) and
  brings `dist/Orkestri-x86_64.AppImage` back.
- `tools/release.ps1` runs it, signs the AppImage into `latest-linux.json` (`ork-release pack-file`) and publishes
  both with the Windows assets.
- `bash tools/linux-sync.sh [cargo args]` still runs cargo in WSL (Ubuntu-24.04) on a copy in `~/orkestri-rs`, for a
  quick check on this PC (default: check the workspace).
