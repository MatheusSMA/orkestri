#!/usr/bin/env bash
# Own (owner request 2026-12-01, BUGS #460: "colocar esse ubuntu na minha ssh ... como um container"): the Linux AppImage
# built in a container on the build server instead of WSL. Run from Git Bash: `bash tools/appimage-remote.sh`.
# The server is the ssh host `orkestri-build` (~/.ssh/config), or ORK_LINUX_HOST; its folder is
# ~/11docker/containers/orkestri-build, beside the server's other containers. Sends the sources (no build output),
# builds the image once (tools/linux-build.Dockerfile), runs tools/appimage.sh in it (rustup, cargo's cache and the
# target kept in the volume `orkestri-root`) and brings dist/Orkestri-x86_64.AppImage back here.
set -euo pipefail
src="$(cd "$(dirname "$0")/.." && pwd)"
host="${ORK_LINUX_HOST:-orkestri-build}"
tar -C "$src" --exclude=./target --exclude='./target-*' --exclude=./dist --exclude='./dist-*' --exclude=./android/build --exclude=./android/libs --exclude=./.git --exclude=./relay -czf - . \
    | ssh "$host" 'rm -rf ~/11docker/containers/orkestri-build/src && mkdir -p ~/11docker/containers/orkestri-build/src && tar -C ~/11docker/containers/orkestri-build/src -xzf -'
ssh "$host" 'cd ~/11docker/containers/orkestri-build/src && docker build -q -t orkestri-linux-build -f tools/linux-build.Dockerfile tools >/dev/null \
    && docker run --rm -v orkestri-root:/root -v "$HOME/11docker/containers/orkestri-build/src:/src" orkestri-linux-build \
       bash -c "bash /src/tools/appimage.sh && chown -R $(id -u):$(id -g) /src/dist"'
mkdir -p "$src/dist"
scp -q "$host:11docker/containers/orkestri-build/src/dist/Orkestri-x86_64.AppImage" "$src/dist/Orkestri-x86_64.AppImage"
echo "$src/dist/Orkestri-x86_64.AppImage"
