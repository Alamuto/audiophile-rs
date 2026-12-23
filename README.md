<p align="center">
  <img src="docs/marca/audiophile-512.png" width="96" alt="Ícone do Audiophile">
</p>

<h1 align="center">Audiophile</h1>

<p align="center">
  Player para quem coleciona música sem perda, com o Soulseek embutido e um app de celular que conversa com o
  computador. Escrito em Rust (GPUI) e Kotlin (Compose). Software livre, GPL-3.0-or-later.
</p>

<p align="center">
  <a href="https://github.com/Alamuto/audiophile-releases/releases/latest"><b>⬇ Baixar (Windows e Android)</b></a>
  &nbsp;·&nbsp; <a href="https://github.com/Alamuto/audiophile-releases/blob/main/docs/GUIA.md">Guia de uso</a>
  &nbsp;·&nbsp; <a href="#english">English</a>
</p>

---

Para **usar** o Audiophile, baixe os pacotes prontos em
[audiophile-releases](https://github.com/Alamuto/audiophile-releases): lá estão o `.zip` do Windows, o `.apk` do
Android, os SHA-256 e o guia de instalação. Este repositório é o **código-fonte**.

## O que tem aqui

| Pasta | O que é |
|---|---|
| `crates/ui-desktop` | O app do Windows (GPUI): telas, configurações, instalador por usuário, ícone |
| `crates/engine` | O núcleo: biblioteca, fila, esteira, migração, atualizações, instalação |
| `crates/core-audio` | Decodificação, DSP e saída (WASAPI exclusivo, bit-perfect), gapless e crossfade |
| `crates/core-library`, `core-store`, `core-model` | Varredura, tags e capas; SQLite com busca de texto (FTS5); os tipos comuns |
| `crates/core-meta` | Metadados: MusicBrainz, Wikidata, AcoustID, letras, scrobbling |
| `crates/core-pipeline` | A esteira: ranqueamento da busca, verificação (FLAC falso), importação, conversão e ReplayGain |
| `crates/slsk-proto`, `slsk-net`, `slsk-client` | Cliente Soulseek escrito do zero |
| `crates/sync`, `crates/mobile-ffi` | Pareamento, canal com os aparelhos (iroh), sincronização e streaming; o núcleo exposto ao Android (UniFFI) |
| `crates/feedback` | Trilha de passos, limpeza do que é pessoal e envio dos relatos (PC e celular) |
| `crates/i18n` | Traduções (Fluent), 25 idiomas |
| `android/` | O app do celular (Kotlin, Jetpack Compose, Media3, Android Auto) |
| `design/tokens.toml` | Design system: cores, tipografia, movimento; o Android é gerado a partir dele |
| `vendor/gpui-pre-windows` | GPUI com ajustes para o Windows (Apache-2.0) |
| `tools/` | Empacotamento e assinatura, build do Android em Docker, i18n, receptor de feedback (Cloudflare Worker), matriz de paridade |
| `docs/` | [Índice](docs/LEIA-ME.md): [o que vem a seguir](docs/AFAZERES.md), [o registro dos lançamentos](docs/SHIP.md), design system, testes, plugins e o arquivo das fases |

## Compilar

### Windows (app do computador)

Precisa de Windows 10/11 x64, do [Rust](https://rustup.rs) (o `rust-toolchain.toml` fixa a versão, o rustup
baixa sozinho) e das ferramentas de build do Visual Studio (MSVC).

Para experimentar sem tocar nos seus dados, use um perfil portátil:

```powershell
cargo run --release -p ui-desktop -- --portatil C:\caminho\perfil-de-teste
```

Sem `--portatil`, o app abre a sua biblioteca de verdade e atualiza o banco, e uma versão mais antiga pode não abrir
mais esse banco. A linha de comando (`audiophile.exe`) usa outra opção: `--dados PASTA`.

Testes e a verificação completa antes de enviar (ver [docs/TESTES.md](docs/TESTES.md)):

```powershell
python -X utf8 tools/dev/testes.py
pwsh -File tools/dev/antes-de-enviar.ps1
```

O pacote de uma versão:

```powershell
pwsh tools/release/empacotar.ps1
```

O pacote sai em `dist/` (zip, SHA-256 e assinatura Ed25519, que precisa da chave do projeto), sem caminhos da máquina de quem compilou.

### Android

O núcleo em Rust é compilado para Android e o app é montado num contêiner Docker (`tools/android/`):

```bash
docker build -t audiophile-android tools/android
bash tools/android/docker.sh          # núcleo + APK de depuração
bash tools/android/docker.sh release  # APK de lançamento
```

O `Dockerfile` parte de uma imagem base com o SDK do Android e o Gradle (`auxio-build`). Se você não a tiver,
troque o `FROM` por uma imagem com JDK 21, o Android SDK e o NDK. O APK de lançamento é assinado com a chave
apontada por `AUDIOPHILE_ASSINATURA`; sem ela, usa a chave de depuração.

## Contribuir

Issues e pull requests são bem-vindos. Antes de mandar código, rode o `antes-de-enviar.ps1` acima. Textos da
interface passam pelo `tr!` (Rust) ou `tr` (Kotlin) e vão para os catálogos com `python tools/i18n/extrair.py`.

## Licença

[GPL-3.0-or-later](LICENSE). Você pode usar, estudar, modificar e redistribuir. Quem distribuir uma versão
modificada precisa manter a mesma licença e oferecer o código.

---

## English

**Audiophile** is a player for people who collect lossless music, with Soulseek built in and a phone app that
talks to the computer. It is written in Rust (GPUI) and Kotlin (Compose) and is free software under
GPL-3.0-or-later.

- **Download** the Windows and Android builds, with their SHA-256 and the user guide, from
  [audiophile-releases](https://github.com/Alamuto/audiophile-releases/releases/latest).
- **Build on Windows:** install [Rust](https://rustup.rs) and the MSVC build tools, then run
  `cargo run --release -p ui-desktop` (add `-- --portatil <folder>` to use a throwaway
  profile; without it, the app opens and upgrades your real library).
- **Test:** `python -X utf8 tools/dev/testes.py`; before sending code, `pwsh -File tools/dev/antes-de-enviar.ps1`.
- **Android:** `docker build -t audiophile-android tools/android`, then `bash tools/android/docker.sh`
  (debug) or `bash tools/android/docker.sh release`.
- The table above maps the folders; most code comments and docs are in Portuguese.

Issues and pull requests are welcome.
