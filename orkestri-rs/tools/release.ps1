# Own (owner request 2026-11-19): a release of Orkestri that reaches every installed app.
#   powershell -File orkestri-rs/tools/release.ps1 [-Version 0.2.0]     builds and signs it, publishes nothing
#   powershell -File orkestri-rs/tools/release.ps1 -Publish             publishes what was built (builds it first if needed)
# Reads the version of orkestri-rs/version.json (the one the app and the setup carry), or sets it with -Version; builds
# dist/orkestri and dist/OrkestriSetup.exe (pack.ps1); packs and signs the update the apps fetch (ork-release pack:
# orkestri-<v>.tgz and latest.json, with the notes of the section "## <v>" of RELEASE_NOTES.md and RELEASE_NOTES.pt-BR.md) into dist/release-<v>;
# prints the gh commands that publish it to the public repository the apps read (updates.rs FEED_URL), and runs them
# with -Publish. The private key stays at -Key, outside every repository; nothing here prints it.
# -Notes, -Target, -Dist and -Features are for tests (another notes file, cargo target, output folder, cargo features).
param(
    [string]$Version = '',
    [string]$Key = "$env:USERPROFILE\.orkestri\release-signing\private.key",
    [string]$Notes = '',
    [string]$Target = 'target/pack',
    [string]$Dist = 'dist',
    [string]$Features = '',
    [switch]$Publish
)
$ErrorActionPreference = 'Stop'
$rs = Split-Path $PSScriptRoot
Set-Location $rs
$repo = 'MatheusSMA/orkestri-releases'
$package = Join-Path $rs 'version.json'
if (-not $Notes) { $Notes = Join-Path $rs 'RELEASE_NOTES.md' }
if (-not (Test-Path $Key)) { throw "No release key at $Key" }

$text = [IO.File]::ReadAllText($package)
$current = [regex]::Match($text, '"version":\s*"([^"]+)"').Groups[1].Value
if ($Version -and $Version -ne $current) {
    if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Bad version: $Version" }
    [IO.File]::WriteAllText($package, ([regex]'"version":\s*"[^"]+"').Replace($text, "`"version`": `"$Version`"", 1))
    "version $current -> $Version (version.json)"
} else {
    $Version = $current
}

$out = [IO.Path]::GetFullPath((Join-Path $rs "$Dist/release-$Version"))
$notesFile = Join-Path $out "notes-$Version.md"
$notesPtFile = Join-Path $out "notes-$Version.pt-BR.md"
$assets = @('latest.json', "orkestri-$Version.tgz", 'OrkestriSetup.exe', "Orkestri-$Version-portable.zip", 'OrkestriWire.apk', 'latest-linux.json', 'Orkestri-x86_64.AppImage') | ForEach-Object { Join-Path $out $_ }
if (Test-Path (Join-Path $out 'latest.json')) {
    if (-not $Publish) { throw "$out exists: a version is packed once (-Publish publishes it)" }
} else {
    # The notes: the section "## <version>" up to the next "## ", in RELEASE_NOTES.md and (BUGS #158) in Portuguese.
    # The app's "what's new" panel splits them: the parts ### New, ### Fixes and ### Extensions of bullets (an
    # extension's as "- <id>: <one line>"), or a plain bullet list; lines indented under a bullet go on it.
    function Get-Section($file) {
        $all = [IO.File]::ReadAllText($file) -replace "`r`n", "`n"
        $section = [regex]::Match($all, "(?ms)^## $([regex]::Escape($Version))(?![\d.])[^\n]*\n(.*?)(?=^## |\z)")
        if (-not $section.Success -or -not $section.Groups[1].Value.Trim()) { throw "No notes for $Version in $file (a section '## $Version')" }
        $part = ''
        foreach ($l in $section.Groups[1].Value -split "`n") {
            if ($l -match '^###\s+(.*?)\s*$') {
                $part = $Matches[1]
                if ($part -notin 'New', 'Fixes', 'Extensions') { throw "Notes of $Version in ${file}: '### $part' is not a part (### New, ### Fixes, ### Extensions)" }
            } elseif ($l -match '^[-*+]\s') {
                if ($part -eq 'Extensions' -and $l -notmatch '^[-*+]\s+`?[A-Za-z0-9][A-Za-z0-9._-]*`?:\s*\S') { throw "Notes of $Version in ${file}: '$l' is not '- <id>: <one line>'" }
            } elseif ($l.Trim() -and $l -notmatch '^\s') {
                throw "Notes of $Version in ${file}: '$l' is neither a bullet nor a part heading"
            }
        }
        $section.Groups[1].Value.Trim() + "`n"
    }
    $en = Get-Section $Notes
    $pt = Get-Section ([IO.Path]::ChangeExtension($Notes, '.pt-BR.md'))
    & "$PSScriptRoot/pack.ps1" -Target $Target -Dist $Dist -Features $Features
    $env:CARGO_TARGET_DIR = $Target
    cargo build --release -p ork-desktop --bin ork-release
    if ($LASTEXITCODE) { throw 'ork-release not built' }
    Remove-Item env:CARGO_TARGET_DIR
    New-Item -ItemType Directory -Force $out | Out-Null
    [IO.File]::WriteAllText($notesFile, $en)
    [IO.File]::WriteAllText($notesPtFile, $pt)
    # Signed with the private key; refused unless the key built into the app verifies it.
    & "$Target/release/ork-release.exe" pack "$Dist/orkestri" $out $Version $Key $notesFile $notesPtFile
    if ($LASTEXITCODE) { throw 'the update was not packed' }
    Copy-Item "$Dist/OrkestriSetup.exe" (Join-Path $out 'OrkestriSetup.exe')
    Copy-Item "$Dist/Orkestri-portable.zip" (Join-Path $out "Orkestri-$Version-portable.zip")
    # Own (BUGS #339): the Android app (android/build.sh), the same name each release so the page's link stays.
    $bash = @("$env:ProgramFiles\Git\bin\bash.exe", 'bash') | Where-Object { $_ -eq 'bash' -or (Test-Path $_) } | Select-Object -First 1
    & $bash ($rs.Replace('\', '/') + '/android/build.sh')
    if ($LASTEXITCODE) { throw 'the Android app was not built' }
    Copy-Item (Join-Path $rs 'android/build/orkestri-wire.apk') (Join-Path $out 'OrkestriWire.apk')
    # Own (BUGS #353): the Linux AppImage (tools/appimage.sh), signed into latest-linux.json. Own (BUGS #460): built in a
    # container on the build server over ssh (tools/appimage-remote.sh), no more in WSL on this PC.
    & $bash ($rs.Replace('\', '/') + '/tools/appimage-remote.sh')
    if ($LASTEXITCODE) { throw 'the Linux AppImage was not built' }
    Copy-Item (Join-Path $rs 'dist/Orkestri-x86_64.AppImage') (Join-Path $out 'Orkestri-x86_64.AppImage')
    & "$Target/release/ork-release.exe" pack-file (Join-Path $out 'Orkestri-x86_64.AppImage') $out $Version $Key $notesFile $notesPtFile
    if ($LASTEXITCODE) { throw 'the Linux update was not packed' }
    $assets | ForEach-Object { '{0,12:N0}  {1}' -f (Get-Item $_).Length, $_ }
}

$create = @('repo', 'create', $repo, '--public', '--add-readme', '--description', 'Orkestri: the installer and the signed updates the app checks')
$release = @('release', 'create', "v$Version", '--repo', $repo, '--title', "Orkestri $Version", '--notes-file', $notesFile, '--latest') + $assets
$line = { param($a) 'gh ' + (($a | ForEach-Object { if ($_ -match '[\s"]') { '"' + $_ + '"' } else { $_ } }) -join ' ') }
if (-not $Publish) {
    ''
    'Not published. To publish, run this again with -Publish, or by hand:'
    '  ' + (& $line $create) + '    # once: the public repository (a README gives it the first commit a release tag needs)'
    '  ' + (& $line $release)
    return
}
cmd /c "gh repo view $repo >nul 2>nul"
if ($LASTEXITCODE) {
    gh @create
    if ($LASTEXITCODE) { throw "$repo not created" }
}
gh @release
if ($LASTEXITCODE) { throw "v$Version not published" }
# The feed as the apps read it: the latest release's latest.json, through GitHub's redirect.
$feed = "https://github.com/$repo/releases/latest/download/latest.json"
$got = Join-Path $out 'feed-check.json'
# GitHub's redirect to the newest release lags a little behind the publish: asked again for up to a minute.
$answered = $false
foreach ($try in 1..12) {
    curl.exe --silent --show-error --fail --location --output $got "${feed}?t=$try$(Get-Random)"
    if (-not $LASTEXITCODE -and (Get-FileHash $got).Hash -eq (Get-FileHash $assets[0]).Hash) { $answered = $true; break }
    Start-Sleep -Seconds 5
}
if (-not $answered) { throw "The feed $feed does not answer this release yet" }
"published: $feed answers $Version"
# BUGS #421: the older releases' folders go once this one is published (they are on GitHub; ~100 MB each).
Get-ChildItem (Split-Path $out) -Directory -Filter 'release-*' | Where-Object { $_.FullName -ne $out } | Remove-Item -Recurse -Force
