param(
    [string]$Exe,
    [string]$Rotulo,
    [int]$Assentar = 15,
    [int]$Janela = 30,
    [string[]]$Argumentos
)
# Mede um processo: tempo até a janela, CPU média (% de um núcleo) numa janela de tempo, memória.
$t0 = Get-Date
$p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -PassThru
$fim = (Get-Date).AddSeconds(30)
while ($p.MainWindowHandle -eq 0 -and (Get-Date) -lt $fim) { Start-Sleep -Milliseconds 50; $p.Refresh() }
$janela_ms = ((Get-Date) - $t0).TotalMilliseconds
Start-Sleep -Seconds $Assentar
$p.Refresh()
$c0 = $p.TotalProcessorTime.TotalMilliseconds
$r0 = Get-Date
Start-Sleep -Seconds $Janela
$p.Refresh()
$c1 = $p.TotalProcessorTime.TotalMilliseconds
$dt = ((Get-Date) - $r0).TotalMilliseconds
$cpu = 100.0 * ($c1 - $c0) / $dt
$ws = $p.WorkingSet64 / 1MB
$priv = $p.PrivateMemorySize64 / 1MB
Stop-Process -Id $p.Id -Force
"{0}: janela em {1:N0} ms; CPU {2:N2}% de um núcleo; RAM {3:N0} MB (privada {4:N0} MB)" -f $Rotulo, $janela_ms, $cpu, $ws, $priv
