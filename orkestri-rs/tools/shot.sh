#!/usr/bin/env bash
# Builds the app, starts it at scale 1 (1280x800) with inspection, saves a screenshot, stops it.
# tools/shot.sh <out.png> [extra env, e.g. ORK_DATA=...]. The window opens off screen and inactive.
# Env: TARGET (cargo target dir, default target/app) and PORT (inspection port, default 5719): parallel agents use their own.
set -e
cd "$(dirname "$0")/.."
OUT="$1"; shift
TARGET="${TARGET:-target/app}"; PORT="${PORT:-5719}"
export ORK_INSPECT_ADDR="127.0.0.1:$PORT"
EXE="$(cygpath -w "$PWD/$TARGET/debug/Orkestri.exe")"
stop() { powershell -NoProfile -Command "Get-Process -Name Orkestri -ErrorAction SilentlyContinue | Where-Object { \$_.Path -eq '$EXE' } | Stop-Process -Force" || true; }
stop
CARGO_TARGET_DIR="$TARGET" cargo build -q -p orkestri --features inspection -p ork-inspect
# The `orkestri` command beside the exe (bin/, as the app expects), so terminals find it; built apart, as its name
# differs from Orkestri.exe only in case.
CARGO_TARGET_DIR="$TARGET-core" cargo build -q -p ork-core --bin orkestri
mkdir -p "$TARGET/debug/bin" && cp "$TARGET-core/debug/orkestri.exe" "$TARGET/debug/bin/orkestri.exe"
env EGUI_INSPECTION="$ORK_INSPECT_ADDR" ORK_OFFSCREEN=1 ORK_PPP=1 ORK_NO_MATERIAL=1 "$@" powershell -NoProfile -Command "Start-Process -FilePath '$EXE'"
for i in $(seq 1 40); do "./$TARGET/debug/ork-inspect.exe" resize 1280 800 >/dev/null 2>&1 && break; sleep 0.25; done
sleep 0.5
"./$TARGET/debug/ork-inspect.exe" shot "$(cygpath -w "$OUT")"
[ -n "$KEEP" ] || stop
