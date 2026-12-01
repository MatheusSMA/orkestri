# Own (owner request 2026-12-01, BUGS #460): the Linux build's machine, a container on the build server (was WSL's
# Ubuntu-24.04 on the owner's PC). tools/appimage-remote.sh builds it once and runs tools/appimage.sh in it.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends build-essential clang curl ca-certificates file pkg-config rsync \
    libasound2-dev libayatana-appindicator3-dev libdbus-1-dev libegl1-mesa-dev libgl1-mesa-dev libgtk-3-dev libjavascriptcoregtk-4.1-dev \
    libsoup-3.0-dev libssl-dev libwayland-dev libwebkit2gtk-4.1-dev libx11-dev libxcursor-dev libxdo-dev libxi-dev libxkbcommon-dev libxrandr-dev \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
