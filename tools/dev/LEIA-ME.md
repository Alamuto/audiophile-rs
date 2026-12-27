# Ferramentas de trabalho (fora do app)

Scripts de teste e de apoio. Como testar (pastas, regras, o que rodar antes de enviar) está em
[`docs/TESTES.md`](../../docs/TESTES.md). Nenhum guarda segredo. Rode com o PowerShell (os `.ps1`) ou `python -X utf8` (os `.py`).

| Arquivo | Para quê |
|---|---|
| `antes-de-enviar.ps1` | **Antes de cada envio ao GitHub**: fmt, clippy, testes afetados e o modo rápido da bancada; para no que falhar. |
| `testes.py` | Os testes de código, com os programas rodando juntos, em `target\testes`; `--afetados origin/main` roda só o que mudou. |
| `so-loopback.py`, `vigia_portas.py` | Provam que testes, exemplos e bancada só escutam no loopback (no código e rodando). |
| `limpar-target.ps1` | Apaga do cache de compilação as versões velhas, que o Cargo refaz sozinho. |
| `icone_app.py` | Gera o ícone do app (.ico e PNG) a partir do desenho de `docs/marca/`. |
| `firewall-testes.ps1` | Antigo, não é mais preciso (os testes ficam no loopback). Pede administrador; `-Desfazer` tira as regras que criou. |
| `bancada.py` | A bancada da interface ([`docs/BANCADA.md`](../../docs/BANCADA.md)): árvore e ações por nome, sem janela ou no app de verdade pelo canal; varredura e aleatório em muitos cenários; relatório em `testes\relatorios`. Só existe no build com a feature `bancada`. |
| `bancada-celular.py`, `bancada-emulador.py` | A bancada do app Android ([`docs/BANCADA-CELULAR.md`](../../docs/BANCADA-CELULAR.md)): na JVM do Docker (telas, toques, sorteios) e no emulador (sistema, rede, som, uso longo). |
| `sem-bancada-no-pacote.py` | Prova que a bancada não vai ao zip do PC nem ao APK (features dos builds, scripts de pacote e, com `--exe`, o binário). Roda no `antes-de-enviar` e no CI. |
| `gpui_remendos.py` | As nossas mudanças na GPUI comparadas com o original; `--para VERSAO --saida PASTA` as leva para uma versão nova ([`docs/GPUI.md`](../../docs/GPUI.md)). |
| `perfil.ps1`, `limpar-testes.ps1` | Perfil de teste em `testes\perfis\AAAA-MM-DD-assunto` e limpeza do que ficou velho. Lugar padrão e regras: [`docs/TESTES.md`](../../docs/TESTES.md). |
| `captura.ps1` | Abre o app e salva um PNG da janela (PrintWindow, ciente de DPI). `-Exe target\release\audiophile_desktop.exe -Saida x.png -Espera 6 -Argumentos '--portatil','PERFIL','--abrir','abas'`. O parâmetro não pode se chamar `$Args`; ele separa argumentos por espaço (aspas dentro de `--arquivo`). `--abrir` só existe no build com a feature `bancada`. |
| `captura_pid.ps1` | Igual, numa janela já aberta (por PID). |
| `medir.ps1` | CPU/memória do app por N segundos (medidas sempre em build release). |
| `soak.ps1`, `threads.ps1` | Teste longo (memória, handles, threads, CPU a cada 30 s em CSV) e contagem de threads. |
| `feedback.ps1` | Lista os relatos que chegaram ao repositório privado; com `-Numero N`, mostra um e baixa o registro. |
| `ed.py` | Edição exata de texto que respeita CRLF/LF do arquivo (muitos arquivos são CRLF). |
| `icones.py` | Copia ícones Lucide para o `ui-desktop` e os lista em `assets.rs` (ajuste os caminhos no topo). |
| `folha.py`, `a11y.py` | Monta folha de capturas; lê a árvore de acessibilidade (AccessKit). |
| `cargo run -p slsk-client --example palco` | Servidor Soulseek falso e uma pessoa que compartilha uma pasta, para testar o app sem a rede de verdade (comandos no topo do arquivo). |
| `retrato.py` | "Retrato" de um perfil (hash de cada tabela do banco e de cada arquivo) para provar que `migrar desfazer` devolve tudo igual. |
| `registro.py` | Nada de ação, tarefa ou operação por fora do registro (docs/REGISTRO.md); roda no `antes-de-enviar.ps1` e na CI |
| `moldes.py` | Tira do código as mensagens de erro que o registro reconhece; `--conferir` no `antes-de-enviar.ps1` e na CI |
| `registro-prova.py` | Clica no app do PC pela bancada e confere o registro: origem, resultado e nenhum nome |
| `i18n_lotes/` | Tradução em lotes (R8.10): `conferir.py` confere um lote contra a fonte (chaves, `{aN}`, linhas), `auditar.py` procura português esquecido, `juntar_todos.py` passa os lotes para `tools/i18n/extrair.py --juntar`. |
