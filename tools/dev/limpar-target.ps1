# Uso (na pasta audiophile-rs):  pwsh -File tools/dev/limpar-target.ps1 [-Dias 2] [-SemDebug] [-Simular]
#
# O cache de compilação (target/) cresce sem parar: o Cargo guarda cada versão compilada em
# target/<perfil>/build/<pacote>/<hash>/ e target/<perfil>/deps, e uma mudança de dependência ou de flag
# cria um hash novo sem apagar o velho. Em 14/12/2026 eram ~105 GB, quase tudo versões antigas.
#
# Apaga só o que o Cargo refaz sozinho:
#  - em build/<pacote>/: as versões (pastas de hash) não usadas há mais de -Dias dias, mas sempre deixa a
#    mais recente de cada pacote;
#  - target/<perfil>/incremental: o cache incremental inteiro (só acelera recompilar; refeito na hora);
#  - com -SemDebug: target/debug inteiro (a próxima compilação de teste refaz tudo, alguns minutos).
# Nunca mexe fora de target/. -Simular só mostra o que sairia.
param([int]$Dias = 2, [switch]$SemDebug, [switch]$Simular)
$ErrorActionPreference = 'Stop'
$target = Join-Path (Resolve-Path "$PSScriptRoot\..\..") 'target'
if (-not (Test-Path $target)) { Write-Host 'sem target/: nada a limpar'; return }
$limite = (Get-Date).AddDays(-$Dias)
$sair = [System.Collections.Generic.List[string]]::new()
foreach ($perfil in Get-ChildItem $target -Directory) {
    if ($SemDebug -and $perfil.Name -eq 'debug') { $sair.Add($perfil.FullName); continue }
    $inc = Join-Path $perfil.FullName 'incremental'
    if (Test-Path $inc) { $sair.Add($inc) }
    $build = Join-Path $perfil.FullName 'build'
    if (-not (Test-Path $build)) { continue }
    foreach ($pacote in Get-ChildItem $build -Directory) {
        $versoes = @(Get-ChildItem $pacote.FullName -Directory | Sort-Object LastWriteTime -Descending)
        # só o layout novo (build/<pacote>/<hash>); o antigo (build/<pacote>-<hash>) fica
        if ($versoes.Count -lt 2 -or $versoes[0].Name -notmatch '^[0-9a-f]{16}$') { continue }
        $versoes | Select-Object -Skip 1 | Where-Object { $_.LastWriteTime -lt $limite } |
            ForEach-Object { $sair.Add($_.FullName) }
    }
}
$total = 0L
foreach ($p in $sair) {
    $b = (Get-ChildItem $p -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
    $total += [int64]$b
    if (-not $Simular) { Remove-Item $p -Recurse -Force -ErrorAction SilentlyContinue }
}
$verbo = if ($Simular) { 'sairiam' } else { 'liberados' }
Write-Host ("{0} pastas, {1:N1} GB {2}" -f $sair.Count, ($total / 1GB), $verbo)
