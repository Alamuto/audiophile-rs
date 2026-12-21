# Libera no Firewall do Windows os programas de teste de target\testes (o firewall só aceita regra por programa, não
# por pasta), para ele não perguntar a cada compilação. Só entrada e só da rede local. Rode depois de
# tools/dev/testes.py; ele pede a permissão de administrador uma vez.
#
#   pwsh tools/dev/firewall-testes.ps1            cria ou atualiza as regras
#   pwsh tools/dev/firewall-testes.ps1 -Desfazer  tira todas elas
param([switch]$Desfazer)
$ErrorActionPreference = 'Stop'
$grupo = 'Audiophile (testes)'
$eu = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $eu.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    if ($Desfazer) { $a += '-Desfazer' }
    $p = Start-Process (Get-Process -Id $PID).Path -Verb RunAs -ArgumentList $a -Wait -PassThru -WindowStyle Hidden
    exit $p.ExitCode
}
Get-NetFirewallRule -Group $grupo -ErrorAction SilentlyContinue | Remove-NetFirewallRule
if ($Desfazer) { exit 0 }
$raiz = (Resolve-Path (Join-Path $PSScriptRoot '..\..\target')).Path
$programas = @(Get-ChildItem (Join-Path $raiz 'testes') -Filter *.exe | ForEach-Object FullName)
foreach ($p in $programas) {
    New-NetFirewallRule -DisplayName "Audiophile teste: $(Split-Path $p -Leaf)" -Group $grupo -Direction Inbound `
        -Action Allow -Program $p -Profile Private, Public -RemoteAddress LocalSubnet | Out-Null
}
