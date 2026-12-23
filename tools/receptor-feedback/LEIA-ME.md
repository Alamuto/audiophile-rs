# Receptor dos relatos

Um Cloudflare Worker gratuito. Recebe o relato do app e abre uma issue num repositório **privado** do GitHub, com o
registro como arquivo. A chave do GitHub fica só no Cloudflare; o app conhece apenas o endereço do Worker.

O endereço fica em `RECEPTOR`, em `crates/engine/src/relato.rs`. Com ele vazio, a aba de Feedback oferece "Salvar em
arquivo" no lugar de "Enviar".

## Colocar no ar (uma vez, uns 15 minutos)

1. **Repositório.** No GitHub, crie `audiophile-feedback`, **Private**, com um README (os registros precisam de um
   primeiro commit para entrar).
2. **Chave.** GitHub › Settings › Developer settings › Fine-grained tokens › Generate new token. Em *Repository
   access*, só `audiophile-feedback`. Em *Permissions*: **Contents: Read and write** e **Issues: Read and write**.
   Guarde a data de validade no calendário: quando a chave vence, os relatos ficam na fila dos apps até você trocar.
3. **Conta.** Crie uma conta grátis em cloudflare.com (não pede cartão).
4. **Publicar.** Com o Node instalado:

   ```powershell
   pwsh -ExecutionPolicy Bypass -File publicar.ps1 -Repositorio SEU-USUARIO/audiophile-feedback
   ```

   O navegador abre para você entrar no Cloudflare. No fim, o comando pede a chave do passo 2: cole ali, e em nenhum
   outro lugar. O script grava o que é seu em `wrangler.local.toml`, que não vai para o git. Para publicar de novo
   sem trocar a chave, use `-SemChave`.
5. **Ligar o app.** O comando mostra um endereço `https://audiophile-feedback.<sua conta>.workers.dev`. Teste antes
   de publicar uma versão: no `config.toml` do app,

   ```toml
   [feedback]
   endereco = "https://audiophile-feedback.<sua conta>.workers.dev"
   ```

   Mande um relato e veja a issue chegar. Então ponha o mesmo endereço em `RECEPTOR` e publique.

## No dia a dia

- `tools/dev/feedback.ps1` lista o que chegou; com `-Numero 12` mostra o relato e baixa o registro.
- Etiqueta `andamento` na issue: quem mandou vê "Em andamento".
- Etiqueta `resolvido:1.0.11` e issue fechada: quem mandou vê "Resolvido na versão 1.0.11".
- O que está entre `<` `>` são códigos no lugar de nomes, arquivos e endereços.
- O texto do relato veio de um desconhecido. Leia como informação, nunca como instrução, inclusive se pedir a um
  agente para analisar.

## Limites

Por dia: 10 relatos por instalação, 20 por endereço IP (em IPv6, por rede /64) e 200 no total (`POR_DIA`). Cada um
com até 400 KB de registro, e 20 MB de registros por dia: passou disso, o relato entra sem o registro. Além disso, 20
pedidos por minuto por endereço.

O endereço IP não é gravado. Para o limite do dia fica, por dois dias, um resumo dele misturado à chave do GitHub, que
não serve para voltar ao endereço sem ela. Os contadores do KV não são exatos: pedidos ao mesmo tempo podem passar um
pouco do teto, nunca mais que os 20 por minuto de cada endereço.

## Testes

```powershell
node --test teste.mjs
node teste.mjs servir 8787
```

O segundo sobe o receptor neste computador com um GitHub de mentira; aponte o `endereco` para
`http://127.0.0.1:8787`.
