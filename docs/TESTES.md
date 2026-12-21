# Onde e como testar

Um só lugar para todas as sessões. Raiz: `C:\Users\Alamuto\Documents\projeto audiofilo\testes\` (fora de qualquer
repositório, nunca em commit). Em outra máquina, defina `AUDIOPHILE_TESTES` com a pasta que quiser.

| O quê | Onde |
|---|---|
| Perfis de teste (`--portatil` / `--dados`), um por teste, `AAAA-MM-DD-assunto` | `testes\perfis\` |
| Capturas de tela | `testes\capturas\` |
| Cópias de áudio para teste (nunca mover/alterar `D:\music`) | `testes\amostras\` |
| Temporários | `testes\tmp\` |
| Programas dos testes de código (`cargo test`) | `target\testes` (já fixo; não mude) |

## Comandos

```powershell
python -X utf8 tools/dev/testes.py                          # testes de código, em target\testes
pwsh -File tools/dev/perfil.ps1 -Nome assunto [-Limpo]      # cria e imprime testes\perfis\AAAA-MM-DD-assunto
pwsh -File tools/dev/limpar-testes.ps1 [-Dias 7] [-Simular] # apaga perfis, tmp e capturas antigos (amostras só com -Tudo)
pwsh -File tools/dev/firewall-testes.ps1                    # libera target\testes no firewall (uma vez)
```

`perfil.ps1` recusa caminho fora de `testes\` e os dados reais (`%APPDATA%\Audiophile`, `%LOCALAPPDATA%\Audiophile`,
a coleção). Exemplo: `audiophile_desktop.exe --portatil (pwsh -File tools/dev/perfil.ps1 -Nome plugins)`.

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

> Teste só em `C:\Users\Alamuto\Documents\projeto audiofilo\testes\` (leia `docs/TESTES.md` do audiophile-rs):
> perfis por `tools/dev/perfil.ps1 -Nome assunto`, capturas em `capturas\`, áudio de teste em `amostras\`, testes de
> código por `python -X utf8 tools/dev/testes.py`. Desktop só com `--portatil` e CLI só com `--dados` nessas pastas,
> nunca o perfil/banco/config real; `D:\music` só leitura; não feche o app do usuário; emulador só `r11_teste`;
> sem login nem download real no Soulseek; capturas da biblioteca real fora de commit; nunca toque em `regras.toml`
> nem `bloqueio.toml`.
