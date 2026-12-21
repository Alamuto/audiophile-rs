# Apaga o que passou de N dias em <raiz>\perfis, tmp e capturas (nunca amostras, salvo -Tudo).
# Uso: pwsh -File tools/dev/limpar-testes.ps1 [-Dias 7] [-Simular] [-Tudo]
param([int]$Dias = 7, [switch]$Simular, [switch]$Tudo)
$ErrorActionPreference = 'Stop'
$raiz = if ($env:AUDIOPHILE_TESTES) { $env:AUDIOPHILE_TESTES } else { 'C:\Users\Alamuto\Documents\projeto audiofilo\testes' }
$raiz = [IO.Path]::GetFullPath($raiz).TrimEnd('\')
if (-not (Test-Path -LiteralPath $raiz)) { "Sem pasta de testes: $raiz"; return }
$subs = @('perfis', 'tmp', 'capturas'); if ($Tudo) { $subs += 'amostras' }
$corte = (Get-Date).AddDays(-$Dias); $total = 0
foreach ($s in $subs) {
  $base = Join-Path $raiz $s
  if (-not (Test-Path -LiteralPath $base)) { continue }
  foreach ($i in Get-ChildItem -LiteralPath $base -Force | Where-Object { $_.LastWriteTime -lt $corte }) {
    $cheio = [IO.Path]::GetFullPath($i.FullName)
    if (-not $cheio.StartsWith($base + '\', [StringComparison]::OrdinalIgnoreCase)) { continue }
    if ($i.Attributes -band [IO.FileAttributes]::ReparsePoint) { "Pulado (link): $cheio"; continue }
    $tam = if ($i.PSIsContainer) { (Get-ChildItem -LiteralPath $cheio -Recurse -Force -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum } else { $i.Length }
    $total += [long]$tam
    ('{0}{1}  {2:N1} MB' -f $(if ($Simular) { '[simular] ' } else { 'apaga ' }), $cheio, ($tam / 1MB))
    if (-not $Simular) { Remove-Item -LiteralPath $cheio -Recurse -Force }
  }
}
('Total {0}: {1:N1} MB' -f $(if ($Simular) { 'a liberar' } else { 'liberado' }), ($total / 1MB))
