#!/usr/bin/env bash
# Checks $DIST/OrkestriSetup.exe (tools/pack.ps1) on a throwaway root, never the real install: install, the installed app
# starts (off screen) and makes its data beside the app folder, a running app blocks the setup, upgrade keeps the data,
# uninstall keeps the data by default. With --root the setup names itself "Orkestri (teste)" and puts the shortcuts under
# the root; the uninstall entry it writes in HKCU is removed by the uninstall (and again at the end, whatever happens).
# DIST: the -Dist folder pack.ps1 wrote (default dist).
set -uo pipefail
cd "$(dirname "$0")/.."
DIST="${DIST:-dist}"
export MSYS_NO_PATHCONV=1 # Git Bash would turn /S into S:/ and the setup would open its window
ROOT="$PWD/target/installer-root"
W="$(cygpath -w "$ROOT")"
APP="$W\\orkestri-next"
KEY='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Orkestri (teste)'
ps() { powershell -NoProfile -Command "$1" | tr -d '\r'; }
kill_app() { ps "Get-Process | Where-Object { \$_.Path -like '$APP\\*' } | Stop-Process -Force" || true; }
cleanup() { kill_app; ps "Remove-Item -LiteralPath '$KEY' -Recurse -ErrorAction SilentlyContinue" || true; }
trap cleanup EXIT
FAILS=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; FAILS=$((FAILS + 1)); fi; }

rm -rf "$ROOT"
echo "== install"
timeout 60 "$DIST/OrkestriSetup.exe" /S --root "$W"; RC=$?; check "install exits 0 (got $RC)" '[ $RC -eq 0 ]'
check "app folder" '[ -f "$ROOT/orkestri-next/Orkestri.exe" ] && [ -f "$ROOT/orkestri-next/bin/orkestri.exe" ] && [ -f "$ROOT/orkestri-next/third-party/geist/OFL.txt" ]'
check "app files equal dist/orkestri" 'diff -r "$DIST/orkestri" "$ROOT/orkestri-next" >/dev/null'
check "uninstall.exe in the root" '[ -f "$ROOT/uninstall.exe" ]'
check "no data made by the setup" '[ ! -e "$ROOT/profiles" ]'
for place in "Start Menu" Desktop; do
  LNK="$W\\shortcuts\\$place"
  GOT="$(ps "\$f = (New-Object -ComObject Shell.Application).NameSpace('$LNK').ParseName('Orkestri (teste).lnk'); \$f.GetLink.Path + '|' + \$f.ExtendedProperty('System.AppUserModel.ID')")"
  check "$place shortcut: $GOT" '[ "$GOT" = "$APP\\Orkestri.exe|br.matheus.orkestri.next" ]'
done
REG="$(ps "\$k = Get-ItemProperty -LiteralPath '$KEY'; '{0}|{1}|{2}|{3}|{4}|{5}|{6}|{7}' -f \$k.DisplayName, \$k.DisplayVersion, \$k.Publisher, \$k.InstallLocation, \$k.UninstallString, \$k.NoModify, \$k.NoRepair, [int](\$k.EstimatedSize -gt 1000)")"
VERSION="$(sed -n 's/.*"version": "\(.*\)".*/\1/p' version.json)"
check "uninstall entry: $REG" '[ "$REG" = "Orkestri (teste)|$VERSION|Matheus|$W|\"$W\\uninstall.exe\" --root \"$W\"|1|1|1" ]'

echo "== the installed app starts"
ORK_OFFSCREEN=1 powershell -NoProfile -Command "Start-Process -FilePath '$APP\\Orkestri.exe' -WorkingDirectory '$APP'"
for i in $(seq 1 40); do [ -d "$ROOT/profiles/orkestri-next/data" ] && break; sleep 0.25; done
sleep 3
ALIVE="$(ps "@(Get-Process Orkestri -ErrorAction SilentlyContinue | Where-Object { \$_.Path -eq '$APP\\Orkestri.exe' -and \$_.MainWindowHandle -ne 0 }).Count")"
check "running with a window after 3 s ($ALIVE)" '[ "$ALIVE" = 1 ]'
check "data made by the app beside the app folder" '[ -d "$ROOT/profiles/orkestri-next/data" ]'
echo "== the setup refuses while it runs"
echo stale > "$ROOT/orkestri-next/stale.txt"
timeout 60 "$DIST/OrkestriSetup.exe" /S --root "$W" 2>/dev/null; RC=$?; check "setup exits 2 (got $RC)" '[ $RC -eq 2 ]'
check "app folder untouched" '[ -f "$ROOT/orkestri-next/stale.txt" ]'
kill_app
sleep 1

echo "== upgrade keeps the data"
echo keep > "$ROOT/profiles/orkestri-next/data/keep.txt"
timeout 60 "$DIST/OrkestriSetup.exe" /S --root "$W"; RC=$?; check "reinstall exits 0 (got $RC)" '[ $RC -eq 0 ]'
check "app folder replaced" '[ ! -e "$ROOT/orkestri-next/stale.txt" ] && diff -r "$DIST/orkestri" "$ROOT/orkestri-next" >/dev/null'
check "no staging folders left" '[ -z "$(ls -d "$ROOT"/orkestri-next.* 2>/dev/null)" ]'
check "data kept" '[ "$(cat "$ROOT/profiles/orkestri-next/data/keep.txt")" = keep ]'

echo "== uninstall keeps the data"
timeout 60 "$ROOT/uninstall.exe" /S --root "$W"; RC=$?; check "uninstall exits 0 (got $RC)" '[ $RC -eq 0 ]'
sleep 5 # uninstall.exe is deleted by cmd once it has ended
check "app folder gone" '[ ! -e "$ROOT/orkestri-next" ]'
check "shortcuts gone" '[ ! -e "$ROOT/shortcuts" ]'
check "uninstall.exe gone" '[ ! -e "$ROOT/uninstall.exe" ]'
check "uninstall entry gone" '[ "$(ps "Test-Path -LiteralPath '"'"'$KEY'"'"'")" = False ]'
check "data kept" '[ "$(cat "$ROOT/profiles/orkestri-next/data/keep.txt")" = keep ]'
check "root left with the data only" '[ "$(ls "$ROOT")" = profiles ]'

rm -rf "$ROOT"
echo "$FAILS failed"
[ "$FAILS" -eq 0 ]
