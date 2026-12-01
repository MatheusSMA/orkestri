#!/usr/bin/env bash
# Own (owner request 2026-11-27, BUGS #353): the Linux AppImage. Runs in the build container (tools/appimage-remote.sh,
# BUGS #460; WSL's Ubuntu-24.04 before), or on any Ubuntu 24.04 with the packages of tools/linux-build.Dockerfile:
#   bash /mnt/c/.../orkestri-rs/tools/appimage.sh
# Builds the release app and `orkestri` command on the Linux copy (tools/linux-sync.sh), lays them out as the app
# expects (the command in bin/ beside the app), and packs dist/Orkestri-x86_64.AppImage in this checkout (one name for
# every release, so the download link stays).
# appimagetool is downloaded once into ~/.cache/orkestri.
set -euo pipefail
src="$(cd "$(dirname "$0")/.." && pwd)"
bash "$src/tools/linux-sync.sh" build --release -q -p orkestri -p ork-core
built="$HOME/orkestri-rs/target/release"
dir="$(mktemp -d)/Orkestri.AppDir"
mkdir -p "$dir/usr/lib/orkestri/bin"
install -m755 "$built/Orkestri" "$dir/usr/lib/orkestri/Orkestri"
install -m755 "$built/orkestri" "$dir/usr/lib/orkestri/bin/orkestri"
cp "$src/crates/app/assets/orkestri-taskbar.png" "$dir/orkestri.png"
ln -s orkestri.png "$dir/.DirIcon"
cat > "$dir/orkestri.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Orkestri
Comment=A canvas where coding agents work together
Exec=Orkestri %U
Icon=orkestri
Categories=Development;
Terminal=false
StartupWMClass=Orkestri
EOF
cat > "$dir/AppRun" <<'EOF'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
# Own (BUGS #372): the portals' pages need the system's WebKitGTK 4.1; without it Orkestri cannot start: say how to get it.
if ! ldconfig -p 2>/dev/null | grep -q 'libwebkit2gtk-4.1.so.0'; then
    msg="Orkestri needs WebKitGTK 4.1. Install it: Ubuntu/Debian: sudo apt install libwebkit2gtk-4.1-0 | Fedora: sudo dnf install webkit2gtk4.1 | Arch: sudo pacman -S webkit2gtk-4.1"
    echo "$msg" >&2
    (zenity --error --text="$msg" || kdialog --error "$msg" || notify-send Orkestri "$msg") 2>/dev/null
    exit 1
fi
exec "$here/usr/lib/orkestri/Orkestri" "$@"
EOF
chmod +x "$dir/AppRun"
tool="$HOME/.cache/orkestri/appimagetool"
if [ ! -x "$tool" ]; then
    mkdir -p "$(dirname "$tool")"
    curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod +x "$tool"
fi
mkdir -p "$src/dist"
out="$src/dist/Orkestri-x86_64.AppImage"
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream "$dir" "$out" >/dev/null
rm -rf "$(dirname "$dir")"
echo "$out"
