# Antes de cada envio ao GitHub (regra do usuário, docs/TESTES.md): formatação, clippy, os testes de código que o
# envio pode quebrar, a prova de que a bancada não vai aos pacotes e o modo rápido das bancadas (docs/BANCADA.md). Para no primeiro que falhar.
#
#   pwsh -File tools/dev/antes-de-enviar.ps1 [-Base origin/main] [-Tudo] [-SemBancada]
#
# -Base: o que já está no GitHub (padrão: origin/main, depois de um `git fetch`). -Tudo: todos os testes de código,
# não só os afetados. -SemBancada: só quando o envio não toca em código (texto, documentos).
param([string]$Base = "origin/main", [switch]$Tudo, [switch]$SemBancada)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
$t0 = Get-Date
function Passo($nome, [scriptblock]$cmd) {
    $t = Get-Date
    Write-Host "== $nome" -ForegroundColor Cyan
    & $cmd
    if ($LASTEXITCODE) {
        Write-Host "FALHOU: $nome (código $LASTEXITCODE). Nada de enviar." -ForegroundColor Red
        exit $LASTEXITCODE
    }
    Write-Host ("   ok em {0:n0} s" -f ((Get-Date) - $t).TotalSeconds)
}
git fetch -q origin 2>$null
$desde = (git merge-base HEAD $Base 2>$null)
if (-not $desde) { $desde = $Base }
Passo "cargo fmt" { cargo fmt --all --check }
# decisão do usuário: a bancada vai ao código aberto, nunca aos pacotes publicados (zip do PC e APK)
Passo "a bancada fora dos pacotes" { python -X utf8 tools/dev/sem-bancada-no-pacote.py }
# testes, exemplos e bancada só no loopback: o firewall do Windows não pergunta nada (docs/TESTES.md)
Passo "só loopback nos testes" { python -X utf8 tools/dev/so-loopback.py }
# um pânico com uma trava na mão não derruba o resto (crates/core-model/src/trava.rs)
Passo "tudo no registro" { python -X utf8 tools/dev/registro.py }
Passo "mensagens do registro em dia" { python -X utf8 tools/dev/moldes.py --conferir }
Passo "regras do juiz da bancada" { python -X utf8 tools/dev/juiz_teste.py }
Passo "travas pelo ajudante" { python -X utf8 tools/dev/travas.py }
Passo "cargo clippy (com a bancada)" { cargo clippy --workspace --exclude gpui-nowplaying --features ui-desktop/bancada -- -D warnings }
if ($Tudo) {
    Passo "testes de código (todos)" { python -X utf8 tools/dev/testes.py --workspace --exclude gpui-nowplaying --so-se-mudou $desde }
} else {
    Passo "testes de código (afetados desde $($desde.Substring(0, [Math]::Min(9, $desde.Length))))" { python -X utf8 tools/dev/testes.py --workspace --exclude gpui-nowplaying --afetados $desde --so-se-mudou $desde }
}
if (-not $SemBancada) {
    Passo "bancada: modo rápido" { python -X utf8 tools/dev/bancada.py rapido }
}
# o celular (docs/BANCADA-CELULAR.md): só quando o envio mexe nele. Precisa do Docker de pé
$doCelular = @(git diff --name-only $desde -- android tools/android crates/mobile-ffi crates/sync crates/i18n 'tools/dev/bancada-celular.py' tools/dev/juiz.py tools/dev/referencia/celular.json) + @(git ls-files --others --exclude-standard -- android crates/mobile-ffi crates/sync)
if (-not $SemBancada -and $doCelular.Count) {
    Passo "celular: testes de unidade" { & "$env:ProgramFiles\Git\bin\bash.exe" tools/android/bancada.sh unidade }
    Passo "celular: modo rápido da bancada" { python -X utf8 tools/dev/bancada-celular.py rapido }
}
Write-Host ("Tudo certo em {0:n0} s: pode enviar." -f ((Get-Date) - $t0).TotalSeconds) -ForegroundColor Green
