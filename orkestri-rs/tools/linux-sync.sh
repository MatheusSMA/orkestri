#!/usr/bin/env bash
# Own (owner request 2026-11-27, BUGS #353): the Linux build runs in WSL (Ubuntu-24.04) on a copy of this checkout in
# the Linux home, as cargo is slow on /mnt/c. Run inside WSL: `bash /mnt/c/.../orkestri-rs/tools/linux-sync.sh [cargo args]`
# copies the sources over (no build output) and runs cargo there (default: check the workspace).
set -euo pipefail
src="$(cd "$(dirname "$0")/.." && pwd)"
dst="$HOME/orkestri-rs"
mkdir -p "$dst"
rsync -a --delete --exclude target --exclude 'target-*' --exclude dist --exclude android/build --exclude android/libs --exclude .git "$src/" "$dst/"
cd "$dst"
source "$HOME/.cargo/env"
if [ $# -eq 0 ]; then set -- check --workspace --message-format short; fi
cargo "$@"
