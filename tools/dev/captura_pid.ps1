param(
    [string]$Exe,
    [string]$Saida,
    [int]$Espera = 6,
    [string[]]$Argumentos
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Cap {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
[Cap]::SetProcessDPIAware() | Out-Null
$fim0 = (Get-Date).AddSeconds(40); $p = $null
while (-not $p -and (Get-Date) -lt $fim0) { $p = Get-Process audiophile-desktop -ErrorAction SilentlyContinue | ? { $_.Path -like "$Caminho*" -and $_.MainWindowHandle -ne 0 } | Select -First 1; if (-not $p) { Start-Sleep -Milliseconds 400 } }
if (-not $p) { "sem janela"; return }
try {
    $fim = (Get-Date).AddSeconds(30)
    while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $fim) { Start-Sleep -Milliseconds 300; $p.Refresh() }
    Start-Sleep -Seconds $Espera
    $h = $p.MainWindowHandle
    $r = New-Object Cap+RECT
    [Cap]::GetWindowRect($h, [ref]$r) | Out-Null
    $w = $r.R - $r.L; $a = $r.B - $r.T
    $bmp = New-Object System.Drawing.Bitmap $w, $a
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    [Cap]::PrintWindow($h, $dc, 2) | Out-Null
    $g.ReleaseHdc($dc); $g.Dispose()
    $bmp.Save($Saida, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    "ok $w x $a -> $Saida"
} finally {
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
}

