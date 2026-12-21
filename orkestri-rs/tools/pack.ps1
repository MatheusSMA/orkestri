# Builds the release Orkestri.exe and the `orkestri` command (ork-core) and lays out dist/orkestri as the app expects:
# Orkestri.exe, bin/orkestri.exe (desktop_host.rs layout: the command terminals find by name) and the licences of what
# the app embeds (fonts, glyphs, texts and artwork are compiled in), then dist/OrkestriSetup.exe, the installer that embeds
# that folder (INSTALL.md). Run: powershell -File orkestri-rs/tools/pack.ps1
# -Target names the cargo target dir (default target/pack); the command builds in <Target>-core, because Orkestri.exe and
# orkestri.exe differ only in case and cannot share a folder. -Dist names the output folder (default dist).
# -Features adds cargo features to Orkestri.exe (`inspection` for a test build driven by ork-inspect; never a release).
param([string]$Target = 'target/pack', [string]$Dist = 'dist', [string]$Features = '')
$ErrorActionPreference = 'Stop'
$rs = Split-Path $PSScriptRoot
Set-Location $rs
$env:CARGO_TARGET_DIR = $Target
# The paths of this machine (user name, folders) stay out of the binaries: rustc writes source paths into panic messages.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
# Own (BUGS #628): the C runtime is linked in (crt-static), so a fresh Windows without the Visual C++ Redistributable
# runs the app, the command and the installer (it said "VCRUNTIME140.dll was not found").
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$cargoHome=cargo --remap-path-prefix=$rustup=rustup --remap-path-prefix=$(Split-Path $rs)=src"
cargo build --release -p orkestri @(if ($Features) { '--features', $Features })
if ($LASTEXITCODE) { throw 'Orkestri.exe not built' }
$env:CARGO_TARGET_DIR = "$Target-core"
cargo build --release -p ork-core --bin orkestri
if ($LASTEXITCODE) { throw 'orkestri.exe not built' }
Remove-Item env:CARGO_TARGET_DIR
$out = [IO.Path]::GetFullPath((Join-Path $rs "$Dist/orkestri"))
# The folder is replaced whole: never under an app that runs from it (it would lose bin/ and keep a broken exe).
if (Get-Process | Where-Object { $_.Path -like "$out\*" }) { throw "Orkestri runs from $out; close it or pass -Dist" }
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force "$out/bin", "$out/third-party/geist", "$out/third-party/lucide" | Out-Null
Copy-Item "$Target/release/Orkestri.exe" "$out/Orkestri.exe"
Copy-Item "$Target-core/release/orkestri.exe" "$out/bin/orkestri.exe"
$third = Join-Path $rs 'third-party'
Copy-Item "$third/geist/OFL.txt" "$out/third-party/geist/OFL.txt"
Copy-Item "$third/lucide/LICENSE" "$out/third-party/lucide/LICENSE"
# Signing (needs a code-signing certificate; not done) goes here for the app, before the setup embeds it:
#   signtool sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /f <cert.pfx> /p <password> $out/Orkestri.exe $out/bin/orkestri.exe
# The installer: crates/setup/build.rs embeds every file under ORK_SETUP_PAYLOAD.
$env:CARGO_TARGET_DIR = $Target
$env:ORK_SETUP_PAYLOAD = $out
cargo build --release -p ork-setup
if ($LASTEXITCODE) { throw 'OrkestriSetup.exe not built' }
Remove-Item env:CARGO_TARGET_DIR, env:ORK_SETUP_PAYLOAD
$setup = Join-Path $rs "$Dist/OrkestriSetup.exe"
Copy-Item "$Target/release/OrkestriSetup.exe" $setup
# ...and here for the installer itself: signtool sign (same options) $setup
# The portable zip (BUGS #137): Orkestri\app is the app folder; its data goes to Orkestri\profiles beside it
# (desktop_host.rs layout), and a folder not named orkestri-next never updates itself.
$stage = Join-Path $rs "$Dist/portable"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force "$stage/Orkestri" | Out-Null
Copy-Item -Recurse $out "$stage/Orkestri/app"
$readme = "Orkestri portatil: abra app\Orkestri.exe. Seus dados ficam na pasta profiles, ao lado de app.`r`n" +
    "Para atualizar, troque a pasta app pela do zip novo e mantenha profiles.`r`n`r`n" +
    "Portable Orkestri: open app\Orkestri.exe. Your data goes to the profiles folder beside app.`r`n" +
    "To update, replace the app folder with the new zip's and keep profiles.`r`n"
[IO.File]::WriteAllText("$stage/Orkestri/LEIA-ME.txt", $readme)
$zip = Join-Path $rs "$Dist/Orkestri-portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $stage Orkestri
if ($LASTEXITCODE) { throw 'Orkestri-portable.zip not made' }
Remove-Item -Recurse -Force $stage
'{0,10:N0}  {1}' -f (Get-Item $setup).Length, $setup
'{0,10:N0}  {1}' -f (Get-Item $zip).Length, $zip
Get-ChildItem -Recurse -File $out | ForEach-Object { '{0,10:N0}  {1}' -f $_.Length, $_.FullName.Substring($out.Length + 1) }
