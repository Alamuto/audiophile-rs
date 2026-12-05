# Prova 3 da R0, partes 2 e 3: busca e download no Soulseek

Busca real e download de um arquivo com o protocolo próprio (`slsk-proto`). Cada mensagem é idêntica,
byte a byte, à do Nicotine+: busca, fila, transferência, abertura de conexão e resposta de busca
comprimida (testes em `crates/slsk-proto/src/pares.rs`).

- Sem porta de escuta (nenhum aviso do firewall): os pares chegam por conexão indireta, pedida pelo
  servidor (ConnectToPeer + PierceFirewall), tanto para resultados quanto para o arquivo.
- Identificação honesta: cliente experimental 177/1. Declara 0 arquivos compartilhados; compartilhar
  entra na R3 (princípio P5).
- No download, escolhe quem tem vaga livre e fila vazia, um arquivo de áudio por usuário (até 6
  candidatos, 45 s cada) e grava em `downloads-prova/`, conferindo o tamanho.

```
cargo run -p slsk-busca --release              # só a busca
cargo run -p slsk-busca --release -- --baixar  # busca e baixa um arquivo
```

Feche o Nicotine+ antes: a mesma conta em dois lugares derruba a outra sessão.
