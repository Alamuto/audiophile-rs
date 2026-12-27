# Onde e como testar

Um só lugar para todas as sessões. Raiz: a pasta `testes\` ao lado do repositório (`..\testes\`, fora de qualquer
repositório, nunca em commit). Para usar outra, defina `AUDIOPHILE_TESTES`.

| O quê | Onde |
|---|---|
| Perfis de teste (`--portatil` / `--dados`), um por teste, `AAAA-MM-DD-assunto` | `testes\perfis\` |
| Capturas de tela | `testes\capturas\` |
| Cópias de áudio para teste (nunca mover/alterar `D:\music`) | `testes\amostras\` |
| Temporários | `testes\tmp\` (a bancada usa `testes\tmp\bancada\`) |
| Relatórios da bancada (JSON + HTML) | `testes\relatorios\` |
| Programas dos testes de código (`cargo test`) | `target\testes` (já fixo; não mude) |

## Comandos

```powershell
python -X utf8 tools/dev/testes.py                          # testes de código, em target\testes
pwsh -File tools/dev/perfil.ps1 -Nome assunto [-Limpo]      # cria e imprime testes\perfis\AAAA-MM-DD-assunto
pwsh -File tools/dev/limpar-testes.ps1 [-Dias 7] [-Simular] # apaga perfis, tmp e capturas antigos (amostras só com -Tudo)
python -X utf8 tools/dev/so-loopback.py                     # testes, exemplos e bancada só no loopback (abaixo)
pwsh -File tools/dev/antes-de-enviar.ps1                    # ANTES DE CADA ENVIO (abaixo)
python -X utf8 tools/dev/bancada.py rapido|completo         # a bancada da interface (docs/BANCADA.md)
python -X utf8 tools/dev/bancada-celular.py rapido|completo # a do app Android, na JVM (docs/BANCADA-CELULAR.md)
python -X utf8 tools/dev/bancada-emulador.py sistema|rede|som|casos|horas   # a mesma, no emulador
python -X utf8 tools/dev/bancada.py galeria                 # folha com as capturas (docs/BANCADA.md)
python -X utf8 tools/dev/bancada.py app / canal arvore      # o app inteiro (build próprio com a feature bancada)
python -X utf8 tools/dev/sem-bancada-no-pacote.py            # prova que a bancada não vai aos pacotes publicados
```

## Antes de cada envio ao GitHub (regra do usuário)

Toda sessão roda `pwsh -File tools/dev/antes-de-enviar.ps1` antes de cada `git push`, e só envia se ele terminar
com "Tudo certo". Ele roda, nesta ordem, e para no primeiro que falhar: `cargo fmt --check`, `cargo clippy` (com
a feature da bancada), os testes de código dos pacotes afetados desde `origin/main` (e dos que dependem deles;
`-Tudo` roda todos) e o modo rápido da bancada (~1 min). Envio só de texto: `-SemBancada`. A CI roda o mesmo modo
rápido num job à parte; o modo completo (também no workflow manual `bancada-completo`) roda uma vez
antes de versões x.y (2.5, 3.0); numa versão menor (2.4.1) bastam o `antes-de-enviar` e os cenários ligados à mudança
(`bancada.py varrer --cenario A --cenario B`).

`perfil.ps1` recusa caminho fora de `testes\` e os dados reais (`%APPDATA%\Audiophile`, `%LOCALAPPDATA%\Audiophile`,
a coleção). Exemplo: `audiophile_desktop.exe --portatil (pwsh -File tools/dev/perfil.ps1 -Nome plugins)`.

## Só loopback (o firewall do Windows não pergunta)

Programa novo que escuta em todas as interfaces (`0.0.0.0`, `::`) faz o Firewall do Windows abrir uma janela, e cada
compilação de teste é um programa novo. Por isso testes, exemplos e bancada só escutam em `127.0.0.1` / `::1`; o app
de verdade continua em todas as interfaces (pares do Soulseek e celular chegam de fora). A escolha é explícita:

- Soulseek (`slsk-net`): `Opcoes::escuta` (o app: `UNSPECIFIED`; os testes: `LOCALHOST`). Pelo `slsk-client`, a
  interface `127.0.0.1` na config (testes, exemplo `palco`, bancada) prende a escuta ao loopback.
- Aparelhos (`sync`): `Rede::Loopback` em todos os testes (`Rede::Local` escuta em todas, para o CLI `aparelho --local`
  falar com um PC de outra máquina). `Rede::Fixo` já recebe o endereço. Fora de `Internet`, `Local` e
  `Laboratorio`, o portmapper do iroh (UPnP/NAT-PMP, que abre UDP em todas as interfaces) fica desligado.
- Bancada (sem janela, `app`, galeria): `Motor::usar_rede_aparelhos(Rede::Loopback)`, então "ligar aparelhos" fica
  no loopback; e o Soulseek do perfil da bancada tem a interface `127.0.0.1`, sem mapear porta.
- Exceção: o teste `laboratorio` de `sync/tests/ipv6.rs` (`#[ignore]`, só pelo `tools/rede/ipv6.sh`, no Linux) põe cada
  papel numa rede de mentira separada e precisa de todas as interfaces (`Rede::Laboratorio` e o relay em `0.0.0.0`).

As provas: `python -X utf8 tools/dev/so-loopback.py` (no `antes-de-enviar` e na CI) recusa bind de teste fora do
loopback e bind do app em todas as interfaces sem a marca `escuta-todas` num comentário; e, rodando, o `testes.py` e
a bancada leem o `netstat -ano` e falham se um programa de `target\` escutar fora do loopback
(`tools/dev/vigia_portas.py`; sozinho, olha uma vez). `firewall-testes.ps1` deixou de ser preciso (o script continua em `tools/dev/`; quem já criou as
regras tira com `-Desfazer`).

## Testes avançados (fora da CI e do envio)

Três técnicas para o que ninguém pensou em testar. O que elas acham vira teste comum, que roda sempre.

**Por modelo** (roda sempre, 0,2 s): `crates/core-audio/tests/fila_modelo.rs` sorteia sequências de pedidos à fila e compara cada passo
com um modelo simples. A que falha sai encurtada, com a semente. Mais do que as 20 mil de sempre:

```powershell
$env:FILA_MODELO = 2000000; cargo test -p core-audio --test fila_modelo     # ~15 s
```

**Fuzzing** (`fuzz/`, com `cargo install cargo-fuzz`): entradas estragadas nos leitores do que vem de fora, guiadas pelo que cada uma
alcança no código. Alvos: `letras`, `playlists`, `etiquetas` (arquivos de música), `ogg_cue`. Compila em ~5 min; depois, por alvo:

```powershell
python -X utf8 fuzz/sementes.py ..\testes\tmp\fuzz       # sementes inventadas, uma pasta por alvo
$env:RUSTC_BOOTSTRAP = 1                                  # as opções de cobertura, sem instalar o Rust noturno
cargo fuzz run -s none --no-trace-compares letras ..\testes\tmp\fuzz\letras -- -max_total_time=300 -timeout=5 -rss_limit_mb=600 -handle_winexcept=0
```

- `-s none`: sem o AddressSanitizer, que aqui pouco acrescenta (o código é Rust seguro). `fuzz/cobertura.c` dá ao ligador do Windows o que
  viria com ele.
- `--no-trace-compares` e `-handle_winexcept=0`: sem os dois, no Windows, um pânico cercado (`sem_panico`) derruba o programa.
- As contas são conferidas (estouro de número é pânico). No app publicado elas dão a volta em silêncio: um valor errado, não uma queda.
- A entrada que falha fica em `fuzz/artifacts/ALVO/`; `cargo fuzz run … ALVO ARQUIVO` a repete.

**Mutação** (com `cargo install cargo-mutants`): troca pedaços do código e vê se algum teste percebe. Só numa árvore à parte
(`git worktree add`), porque `--in-place` mexe nos fontes dela; sem `--in-place` ele copiaria o repositório inteiro.

```powershell
cargo mutants --in-place -p core-model -f crates/core-model/src/chaves.rs --timeout 30
cargo mutants --in-place -p core-audio -f crates/core-audio/src/fila.rs --timeout 30 -- --lib --test fila_modelo -- --skip player::
```

## Regras

- Desktop só com `--portatil PASTA`; CLI só com `--dados PASTA`. Nunca o perfil, o banco ou a config real.
- `D:\music` é só leitura. Teste com cópias em `amostras\`.
- Não feche o app do usuário.
- Emulador Android: só o `r11_teste`; nunca o `auxio_test`.
- Sem login nem download real no Soulseek (use o servidor falso: `cargo run -p slsk-client --example palco`).
- Capturas da biblioteca real nunca vão para commit.
- `regras.toml` e `bloqueio.toml`: intocáveis (não ler, buscar, editar, mover nem apagar).
- O disco C: tem pouco espaço: rode `limpar-testes.ps1` e `limpar-target.ps1` de vez em quando.

## Parágrafo para copiar em pedidos a sessões novas

> Teste só na pasta `testes\` ao lado do repositório (leia `docs/TESTES.md` do audiophile-rs):
> perfis por `tools/dev/perfil.ps1 -Nome assunto`, capturas em `capturas\`, áudio de teste em `amostras\`, testes de
> código por `python -X utf8 tools/dev/testes.py`; antes de cada `git push`, `pwsh -File tools/dev/antes-de-enviar.ps1`
> (para no que falhar); a interface se vê e se aciona pelo nome com `tools/dev/bancada.py` (docs/BANCADA.md). Desktop só com `--portatil` e CLI só com `--dados` nessas pastas,
> nunca o perfil/banco/config real; `D:\music` só leitura; não feche o app do usuário; emulador só `r11_teste`;
> sem login nem download real no Soulseek; capturas da biblioteca real fora de commit; nunca toque em `regras.toml`
> nem `bloqueio.toml`.
