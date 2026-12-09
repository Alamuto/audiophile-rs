param([string]$Exe, [string]$Pasta, [string[]]$Argumentos, [string[]]$Passos)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class K {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
[K]::SetProcessDPIAware() | Out-Null
$p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -PassThru
$fim = (Get-Date).AddSeconds(30)
while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $fim) { Start-Sleep -Milliseconds 300; $p.Refresh() }
Start-Sleep -Seconds 4
$h = $p.MainWindowHandle
$r = New-Object K+RECT
function Foto($nome) {
  [K]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.R - $r.L; $a = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap $w, $a
  $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [K]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
  $bmp.Save((Join-Path $Pasta "$nome.png")); $g.Dispose(); $bmp.Dispose()
  "foto $nome"
}
try {
  foreach ($s in $Passos) {
    $t = $s -split ' '
    [K]::SetForegroundWindow($h) | Out-Null
    [K]::GetWindowRect($h, [ref]$r) | Out-Null
    switch ($t[0]) {
      'click' { [K]::SetCursorPos($r.L + [int]$t[1], $r.T + [int]$t[2]); Start-Sleep -Milliseconds 250; [K]::mouse_event(2,0,0,0,0); Start-Sleep -Milliseconds 60; [K]::mouse_event(4,0,0,0,0) }
      'rclick' { [K]::SetCursorPos($r.L + [int]$t[1], $r.T + [int]$t[2]); Start-Sleep -Milliseconds 250; [K]::mouse_event(8,0,0,0,0); Start-Sleep -Milliseconds 60; [K]::mouse_event(16,0,0,0,0) }
      'move' { [K]::SetCursorPos($r.L + [int]$t[1], $r.T + [int]$t[2]) }
      'drag' { [K]::SetCursorPos($r.L + [int]$t[1], $r.T + [int]$t[2]); Start-Sleep -Milliseconds 200; [K]::mouse_event(2,0,0,0,0)
               for ($i=1; $i -le 10; $i++) { $y = [int]$t[2] + ([int]$t[4]-[int]$t[2])*$i/10; [K]::SetCursorPos($r.L + [int]$t[3], $r.T + [int]$y); Start-Sleep -Milliseconds 40 }
               Start-Sleep -Milliseconds 150; [K]::mouse_event(4,0,0,0,0) }
      'wait' { Start-Sleep -Milliseconds ([int]$t[1]) }
      'shot' { Foto $t[1] }
    }
    Start-Sleep -Milliseconds 400
  }
} finally { Stop-Process -Id $p.Id -Force }
