param([string]$Exe, [string[]]$Argumentos, [int]$Minutos = 90, [int]$Passo = 30, [string]$Csv)
# Teste longo: abre o app e anota memória, handles, threads e CPU a cada $Passo segundos.
$p = Start-Process -FilePath $Exe -ArgumentList $Argumentos -PassThru
"t_s,ws_mb,privada_mb,handles,threads,cpu_pct" | Set-Content $Csv
$cpu0 = 0.0; $t0 = Get-Date
$fim = (Get-Date).AddMinutes($Minutos)
while ((Get-Date) -lt $fim) {
    Start-Sleep -Seconds $Passo
    if ($p.HasExited) { "SAIU codigo=$($p.ExitCode)" | Add-Content $Csv; break }
    $p.Refresh()
    $cpu = $p.TotalProcessorTime.TotalSeconds
    $pct = [math]::Round(100.0 * ($cpu - $cpu0) / $Passo, 2); $cpu0 = $cpu
    $t = [int]((Get-Date) - $t0).TotalSeconds
    "$t,$([math]::Round($p.WorkingSet64/1MB,1)),$([math]::Round($p.PrivateMemorySize64/1MB,1)),$($p.HandleCount),$($p.Threads.Count),$pct" | Add-Content $Csv
}
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
"fim" | Add-Content $Csv
