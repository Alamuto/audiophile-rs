# Cria (e imprime) a pasta de perfil de um teste: <raiz>\perfis\AAAA-MM-DD-assunto
# Uso: pwsh -File tools/dev/perfil.ps1 -Nome assunto [-Limpo]
# A raiz vem de AUDIOPHILE_TESTES; o padrão é "projeto audiofilo\testes" na máquina do autor.
# Recusa qualquer caminho fora da raiz e os dados reais (APPDATA, LOCALAPPDATA, coleção).
param([Parameter(Mandatory)][string]$Nome, [switch]$Limpo)
$ErrorActionPreference = 'Stop'
$raiz = if ($env:AUDIOPHILE_TESTES) { $env:AUDIOPHILE_TESTES } else { 'C:\Users\Alamuto\Documents\projeto audiofilo\testes' }
$raiz = [IO.Path]::GetFullPath($raiz).TrimEnd('\')
if ($Nome -notmatch '^[A-Za-z0-9._-]+$' -or $Nome -match '^\.+$') { throw "Nome inválido: use letras, números, . _ -" }
$perfis = Join-Path $raiz 'perfis'
$alvo = [IO.Path]::GetFullPath((Join-Path $perfis ((Get-Date -Format 'yyyy-MM-dd') + '-' + $Nome)))
function Dentro($p, $base) { $p.StartsWith($base.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase) }
if (-not (Dentro $alvo $perfis)) { throw "Recusado: $alvo fica fora de $perfis" }
$reais = @("$env:APPDATA\Audiophile", "$env:LOCALAPPDATA\Audiophile", 'D:\music') | Where-Object { $_ }
foreach ($r in $reais) {
  $r = [IO.Path]::GetFullPath($r)
  if ($alvo -eq $r -or (Dentro $alvo $r) -or (Dentro $r $alvo)) { throw "Recusado: $alvo toca dados reais ($r)" }
}
if ($Limpo -and (Test-Path $alvo)) { Remove-Item -LiteralPath $alvo -Recurse -Force }
New-Item -ItemType Directory -Force -Path $alvo | Out-Null
$alvo
