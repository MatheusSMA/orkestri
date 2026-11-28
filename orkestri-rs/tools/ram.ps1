# RAM of a running app, for BENCHMARK.md: private bytes of the process tree under -RootPid, sampled once a second for
# -Seconds after -Settle seconds. Shells and their console hosts (powershell, pwsh, cmd, conhost, OpenConsole, and
# everything under them) are counted apart and left out of the app's figure, as the earlier numbers were.
# Writes one JSON with every sample to -Out. Run: powershell -File ram.ps1 -RootPid <pid> -Out <json> [-Settle 60] [-Seconds 60]
param([Parameter(Mandatory)][int]$RootPid, [Parameter(Mandatory)][string]$Out, [int]$Settle = 60, [int]$Seconds = 60, [string]$Label = '')
$ErrorActionPreference = 'Stop'
$shellNames = 'powershell', 'pwsh', 'cmd', 'conhost', 'openconsole'
Start-Sleep -Seconds $Settle
$samples = @()
# The tree, from parent process ids: walked again every 10 samples (at rest it does not change), so one sample stays
# well under a second. Shells take their whole subtree with them.
function Get-Tree {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $children = @{}
  foreach ($p in $all) { if ($p.ProcessId -ne $p.ParentProcessId) { $children[[int]$p.ParentProcessId] += @($p) } }
  $root = $all | Where-Object ProcessId -eq $RootPid
  $tree = @()
  if (-not $root) { return $tree }
  $queue = New-Object System.Collections.Queue
  $queue.Enqueue(@($root, $false))
  while ($queue.Count) {
    $p, $underShell = $queue.Dequeue()
    $isShell = $underShell -or ($shellNames -contains [IO.Path]::GetFileNameWithoutExtension($p.Name).ToLower())
    $tree += [pscustomobject]@{ pid = [int]$p.ProcessId; name = $p.Name; shell = $isShell }
    foreach ($c in $children[[int]$p.ProcessId]) { $queue.Enqueue(@($c, $isShell)) }
  }
  return $tree
}
for ($i = 0; $i -lt $Seconds; $i++) {
  $tick = [Diagnostics.Stopwatch]::StartNew()
  if ($i % 10 -eq 0) { $tree = Get-Tree }
  $live = @{}
  foreach ($p in Get-Process -Id ($tree | ForEach-Object pid) -ErrorAction SilentlyContinue) { $live[$p.Id] = $p.PrivateMemorySize64 }
  if (-not $live.ContainsKey($RootPid)) { break }
  $app = @(); $shells = @()
  foreach ($t in $tree) {
    if (-not $live.ContainsKey($t.pid)) { continue }
    $row = [pscustomobject]@{ pid = $t.pid; name = $t.name; privateMB = [math]::Round($live[$t.pid] / 1MB, 2) }
    if ($t.shell) { $shells += $row } else { $app += $row }
  }
  $samples += [ordered]@{ t = $i; ms = [int]$tick.ElapsedMilliseconds; appMB = [math]::Round(($app | Measure-Object privateMB -Sum).Sum, 2); shellsMB = [math]::Round(($shells | Measure-Object privateMB -Sum).Sum, 2); app = $app; shells = $shells }
  $left = 1000 - $tick.ElapsedMilliseconds
  if ($left -gt 0) { Start-Sleep -Milliseconds $left }
}
$values = $samples | ForEach-Object { $_.appMB } | Sort-Object
$median = if ($values.Count) { $values[[int][math]::Floor(($values.Count - 1) / 2)] } else { $null }
$result = [ordered]@{ label = $Label; rootPid = $RootPid; settle = $Settle; seconds = $Seconds; count = $values.Count; medianAppMB = $median; samples = $samples }
$result | ConvertTo-Json -Depth 6 | Out-File -Encoding utf8 $Out
"{0} median app {1} MB over {2} samples; last: {3}" -f $Label, $median, $values.Count, (($samples[-1].app | ForEach-Object { "$($_.name) $($_.privateMB)" }) -join ', ')
