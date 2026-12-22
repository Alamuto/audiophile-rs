# Ferramentas de trabalho (fora do app)

Scripts usados nas fases R4–R8 para conferir o app à mão. Vieram do scratchpad das sessões; nenhum guarda
segredo. Rode com o PowerShell (os `.ps1`) ou `python -X utf8` (os `.py`).

| Arquivo | Para quê |
|---|---|
| `antes-de-enviar.ps1` | **Antes de cada envio ao GitHub**: fmt, clippy, testes afetados e o modo rápido da bancada; para no que falhar. |
| `bancada.py` | A bancada da interface ([`docs/BANCADA.md`](../../docs/BANCADA.md)): árvore e ações por nome, sem janela ou no app de verdade pelo canal; varredura e aleatório em muitos cenários; relatório em `testes\relatorios`. Substitui `clicar.ps1` e as capturas por coordenada. Só existe no build com a feature `bancada`. |
| `sem-bancada-no-pacote.py` | Prova que a bancada não vai ao zip do PC nem ao APK (features dos builds, scripts de pacote e, com `--exe`, o binário). Roda no `antes-de-enviar` e no CI. |
| `perfil.ps1`, `limpar-testes.ps1` | Perfil de teste em `testes\perfis\AAAA-MM-DD-assunto` e limpeza do que ficou velho. Lugar padrão e regras: [`docs/TESTES.md`](../../docs/TESTES.md). |
| `captura.ps1` | Abre o app e salva um PNG da janela (PrintWindow, ciente de DPI). `-Exe target\release\audiophile_desktop.exe -Saida x.png -Espera 6 -Argumentos '--portatil','PERFIL','--abrir','abas'`. O parâmetro não pode se chamar `$Args`; ele separa argumentos por espaço (aspas dentro de `--arquivo`). |
| `captura_pid.ps1` | Igual, numa janela já aberta (por PID). |
| `clicar.ps1` | Abre o app e executa passos (clique, tecla, captura). Cliques sintéticos às vezes não chegam ao GPUI: na dúvida, conferência interativa fica com o usuário. |
| `medir.ps1` | CPU/memória do app por N segundos (medidas sempre em build release). |
| `soak.ps1`, `threads.ps1` | Teste longo (memória, handles, threads, CPU a cada 30 s em CSV) e contagem de threads. |
| `feedback.ps1` | Lista os relatos que chegaram ao repositório privado; com `-Numero N`, mostra um e baixa o registro. |
| `ed.py` | Edição exata de texto que respeita CRLF/LF do arquivo (muitos arquivos são CRLF). |
| `icones.py` | Copia ícones Lucide para o `ui-desktop` e os lista em `assets.rs` (ajuste os caminhos no topo). |
| `folha.py`, `a11y.py` | Monta folha de capturas; lê a árvore de acessibilidade (AccessKit). |
| `cargo run -p slsk-client --example palco` | Servidor Soulseek falso e uma pessoa que compartilha uma pasta, para testar o app sem a rede de verdade (comandos no topo do arquivo). |
| `retrato.py` | "Retrato" de um perfil (hash de cada tabela do banco e de cada arquivo) para provar que `migrar desfazer` devolve tudo igual. |
| `i18n_lotes/` | Tradução em lotes (R8.10): `conferir.py` confere um lote contra a fonte (chaves, `{aN}`, linhas), `auditar.py` procura português esquecido, `juntar_todos.py` passa os lotes para `tools/i18n/extrair.py --juntar`. |
