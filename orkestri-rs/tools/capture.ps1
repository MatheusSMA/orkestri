# Captures the largest visible window of the process whose executable is -Path (not the desktop) to a PNG.
# Screen copy, so what is behind a translucent window shows as on screen. Run: capture.ps1 -Path <exe> -Out <png>
param([Parameter(Mandatory)][string]$Path, [Parameter(Mandatory)][string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public delegate bool Enum(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Enum f, IntPtr p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static RECT Find(uint pid) {
    RECT best = new RECT(); long area = 0;
    EnumWindows((h, p) => { uint w; GetWindowThreadProcessId(h, out w); RECT r;
      if (w == pid && IsWindowVisible(h) && DwmGetWindowAttribute(h, 9, out r, 16) == 0 && (long)(r.R - r.L) * (r.B - r.T) > area) {
        area = (long)(r.R - r.L) * (r.B - r.T); best = r; SetForegroundWindow(h); }
      return true; }, IntPtr.Zero);
    return best;
  }
}
'@
[void][Win]::SetProcessDPIAware()
$process = Get-Process | Where-Object { $_.Path -eq $Path } | Select-Object -First 1
if (-not $process) { throw "No process for $Path" }
$r = [Win]::Find([uint32]$process.Id)
Start-Sleep -Milliseconds 300
$bitmap = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.CopyFromScreen($r.L, $r.T, 0, 0, $bitmap.Size)
$graphics.Dispose(); $bitmap.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png); $bitmap.Dispose()
"$Out $($r.R - $r.L)x$($r.B - $r.T)"
