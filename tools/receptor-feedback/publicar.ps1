# Põe o receptor no ar (ou publica de novo). Quem roda é o dono das contas: o login do Cloudflare abre no
# navegador e a chave do GitHub é pedida pelo próprio wrangler, que não a mostra nem a grava neste computador.
#   pwsh -ExecutionPolicy Bypass -File publicar.ps1 -Repositorio dono/audiophile-feedback
#   ... -SemChave       publica de novo sem pedir a chave
param([string]$Repositorio = "", [switch]$SemChave)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location $PSScriptRoot
$w = 'wrangler@4.176.0'
$cfg = 'wrangler.local.toml'
# uma chave do Cloudflare feita para outra coisa impediria o login; sai só deste processo
Remove-Item Env:CLOUDFLARE_API_TOKEN, Env:CLOUDFLARE_ACCOUNT_ID -ErrorAction SilentlyContinue

function Confirm-Passo([string]$Nome) { if ($LASTEXITCODE) { Write-Host "Parou em: $Nome" -ForegroundColor Red; exit 1 } }
function Get-Espacos {
    $t = (npx --yes $w kv namespace list 2>$null) -join "`n"
    if ($LASTEXITCODE -or $t -notmatch '(?s)\[\s*(\{.*\}\s*)?\]') { return $null }
    , @($Matches[0] | ConvertFrom-Json)
}

if (-not (Test-Path $cfg)) {
    if ($Repositorio -notmatch '^[\w.-]+/[\w.-]+$') { Write-Host 'Diga o repositório: -Repositorio dono/nome' -ForegroundColor Red; exit 1 }
    $t = [IO.File]::ReadAllText("$PSScriptRoot\wrangler.toml") -replace 'TROCAR/audiophile-feedback', $Repositorio
    [IO.File]::WriteAllText("$PSScriptRoot\$cfg", $t)
}

Write-Host '1/4 Conta do Cloudflare' -ForegroundColor Cyan
$e = Get-Espacos
if ($null -eq $e) {
    npx --yes $w login; Confirm-Passo 'login'
    $e = Get-Espacos
    if ($null -eq $e) { Write-Host 'O login não valeu. Rode de novo.' -ForegroundColor Red; exit 1 }
}

Write-Host '2/4 Espaço dos números de relato' -ForegroundColor Cyan
$kv = $e | Where-Object title -eq 'RELATOS' | Select-Object -First 1
if (-not $kv) {
    npx --yes $w kv namespace create RELATOS | Out-Null; Confirm-Passo 'criar o espaço'
    $kv = Get-Espacos | ForEach-Object { $_ } | Where-Object title -eq 'RELATOS' | Select-Object -First 1
    if (-not $kv) { Write-Host 'O espaço não apareceu. Rode de novo.' -ForegroundColor Red; exit 1 }
}
$t = [IO.File]::ReadAllText("$PSScriptRoot\$cfg") -replace '(?m)^id = "[^"]*"', "id = `"$($kv.id)`""
[IO.File]::WriteAllText("$PSScriptRoot\$cfg", $t)

Write-Host '3/4 Publicar' -ForegroundColor Cyan
New-Item -ItemType Directory -Force .wrangler | Out-Null
$saida = "$PSScriptRoot\.wrangler\publicado.ndjson"
Remove-Item $saida -ErrorAction SilentlyContinue
$env:WRANGLER_OUTPUT_FILE_PATH = $saida
npx --yes $w deploy --config $cfg; Confirm-Passo 'publicar'
Remove-Item Env:WRANGLER_OUTPUT_FILE_PATH

if (-not $SemChave) {
    Write-Host '4/4 Cole a chave do GitHub (ela não aparece na tela) e aperte Enter' -ForegroundColor Cyan
    npx --yes $w secret put GITHUB_TOKEN --config $cfg; Confirm-Passo 'guardar a chave'
}
Write-Host 'Pronto. O receptor está no ar.' -ForegroundColor Green
