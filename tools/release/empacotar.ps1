# R8.8: monta o pacote de uma versão para publicar (não publica nada).
#   pwsh tools/release/empacotar.ps1            -> dist/Audiophile-<versão>-windows-x64.zip
# O zip leva audiophile-desktop.exe e audiophile.exe; o SHA-256 vai para o .sha256 ao lado e para a tela.
# No GitHub, o "digest" de cada arquivo do release já traz o SHA-256 que o app confere.
param([switch]$SemCompilar)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path (Split-Path $PSScriptRoot)
Set-Location $raiz
# L4 (docs/SHIP.md): os caminhos desta máquina (usuário, pastas) não vão para o binário publicado; o build do
# pacote usa uma pasta própria para não invalidar o cache do dia a dia
$env:CARGO_TARGET_DIR = Join-Path $raiz 'target\pacote'
# (CARGO_ENCODED_RUSTFLAGS: a raiz tem espaço no nome, e o RUSTFLAGS separa por espaço)
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$raiz=.", "--remap-path-prefix=$env:USERPROFILE\.cargo=~/.cargo",
    "--remap-path-prefix=$env:USERPROFILE\.rustup=~/.rustup") -join [char]0x1f
# o código C das dependências (cc) leva o __FILE__ inteiro; o MSVC corta o começo com /d1trimfile
$env:CFLAGS = "/d1trimfile:$env:USERPROFILE\"
$env:CXXFLAGS = $env:CFLAGS
if (-not $SemCompilar) { cargo build --release -p ui-desktop -p engine --bins }
$versao = (Select-String Cargo.toml -Pattern '^version = "(.+)"' | Select -First 1).Matches[0].Groups[1].Value
$dist = Join-Path $raiz 'dist'
$dentro = Join-Path $dist 'Audiophile'
Remove-Item $dentro -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dentro | Out-Null
Copy-Item target\pacote\release\audiophile-desktop.exe, target\pacote\release\audiophile.exe $dentro
$zip = Join-Path $dist "Audiophile-$versao-windows-x64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $dentro -DestinationPath $zip -CompressionLevel Optimal
$sha = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
"$sha  $(Split-Path $zip -Leaf)" | Set-Content "$zip.sha256" -Encoding ascii
Remove-Item $dentro -Recurse -Force
"$zip`n$sha`n$([math]::Round((Get-Item $zip).Length / 1MB, 1)) MB"
