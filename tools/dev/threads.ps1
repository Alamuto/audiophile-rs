param([string]$Exe, [string[]]$Argumentos, [int]$Assentar = 15, [int]$Janela = 20)
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Th {
  [DllImport("kernel32.dll")] public static extern IntPtr OpenThread(uint a, bool h, uint id);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] public static extern int GetThreadDescription(IntPtr h, out IntPtr d);
  [DllImport("kernel32.dll")] public static extern IntPtr LocalFree(IntPtr p);
  public static string Nome(uint id) {
    IntPtr h = OpenThread(0x0800, false, id);
    if (h == IntPtr.Zero) return "?";
    IntPtr d; string s = "";
    if (GetThreadDescription(h, out d) >= 0 && d != IntPtr.Zero) { s = Marshal.PtrToStringUni(d); LocalFree(d); }
    CloseHandle(h); return s;
  }
}
"@
$p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -PassThru
Start-Sleep -Seconds $Assentar
$p.Refresh()
$a = @{}
foreach ($t in $p.Threads) { try { $a[$t.Id] = $t.TotalProcessorTime.TotalMilliseconds } catch {} }
Start-Sleep -Seconds $Janela
$p.Refresh()
$linhas = @()
foreach ($t in $p.Threads) {
    try {
        $d = $t.TotalProcessorTime.TotalMilliseconds - ($a[$t.Id] -as [double])
        $linhas += [pscustomobject]@{ Id = $t.Id; Pct = [math]::Round(100.0 * $d / ($Janela * 1000), 3); Nome = [Th]::Nome([uint32]$t.Id) }
    } catch {}
}
"threads: $($p.Threads.Count)"
$linhas | Sort-Object Pct -Descending | Select-Object -First 10 | Format-Table -AutoSize | Out-String
$linhas | Group-Object Nome | Sort-Object Count -Descending | Select-Object -First 12 Count, Name | Format-Table -AutoSize | Out-String
Stop-Process -Id $p.Id -Force

