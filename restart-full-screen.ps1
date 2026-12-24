# restart-full-screen.ps1 -Exe PATH -Out DIR
# Starts the demo with a window file that says the window was closed full
# screen, as after quitting from full screen lyrics, and reports whether the
# window has its frame. Then with the file saying it was not, as the control.
param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
}
"@
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
"screen $($screen.Width)x$($screen.Height)"
function Test-Start([string]$Name, [string]$Data) {
  $p = Start-Process -FilePath $Exe -ArgumentList '--demo', '--demo-data', "`"$Data`"" -PassThru -RedirectStandardError "$Out\$Name.err.txt"
  $h = [IntPtr]::Zero
  foreach ($i in 1..60) { Start-Sleep -Milliseconds 500; $p.Refresh(); if ($p.HasExited) { break }; if ($p.MainWindowHandle -ne 0) { $h = $p.MainWindowHandle; break } }
  if ($h -eq [IntPtr]::Zero) { "$Name NO WINDOW exited=$($p.HasExited)"; Get-Content "$Out\$Name.err.txt" -Tail 20; return }
  Start-Sleep -Seconds 8
  $r = New-Object W+R; [W]::GetWindowRect($h, [ref]$r) | Out-Null
  $style = [W]::GetWindowLongW($h, -16)
  $framed = ($style -band 0x00040000) -ne 0
  "{0}: style {1:X8} framed={2} window {3},{4} {5}x{6}" -f $Name, $style, $framed, $r.L, $r.T, ($r.Rt - $r.L), ($r.B - $r.T)
  $b = New-Object Drawing.Bitmap $screen.Width, $screen.Height
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save("$Out\$Name.png"); $g.Dispose(); $b.Dispose()
  [W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  if (-not $p.WaitForExit(15000)) { "$Name did not exit on close; stopped"; Stop-Process -Id $p.Id -Force; Start-Sleep 1 }
  "  saved: " + (([regex]::Matches((Get-Content -Raw "$Data\cache\demo-window.ron"), 'fullscreen:\w+,maximized:\w+') | ForEach-Object Value) -join ' ')
}
foreach ($titlebar in $true, $false) {
  foreach ($full in 'true', 'false') {
    $name = "titlebar-$titlebar-saved-full-screen-$full"
    $data = Join-Path $env:RUNNER_TEMP $name
    New-Item -ItemType Directory -Force "$data\config", "$data\cache", "$data\state" | Out-Null
    "{`"custom_titlebar`": $("$titlebar".ToLower())}" | Set-Content -Encoding ascii "$data\config\settings.json"
    "{`n    `"window`": `"(normal_geometry:(outer_position_pixels:Some((x:20.0,y:20.0)),scale_factor:1.0,inner_size_points:(x:800.0,y:600.0),zoom_factor:Some(1.0)),fullscreen:$full,maximized:false)`",`n}" | Set-Content -Encoding ascii "$data\cache\demo-window.ron"
    Copy-Item "$data\cache\demo-window.ron" "$data\state\app.ron"
    Test-Start $name $data | Tee-Object -Append "$Out\report.txt"
    if ($full -eq 'true') { Test-Start "$name-again" $data | Tee-Object -Append "$Out\report.txt" }
  }
}
