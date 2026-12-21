# Questionário da R11 (2.0)

As etapas da R11 foram feitas sem parar. Onde o plano deixava dúvida, valeu a opção marcada com ★ (a mais segura) e ela
ficou anotada aqui. Nada disto impede testar a prévia: responda só o que quiser mudar.

| # | Assunto | O que foi feito (★) | Outra opção |
|---|---|---|---|
| 1 | Compressão do catálogo | ★ Deflate, em Rust puro. A seção 3 dizia zstd, que traria uma biblioteca em C para o Android | zstd, uns 10% menor |
| 2 | ID das músicas | ★ Um ID próprio, que continua o mesmo se o arquivo mudar de pasta ou de formato. O número do banco do PC é reaproveitado quando uma música sai | - |
| 3 | Sem espaço para a cópia do banco | ★ O app não migra e avisa; sem a cópia não há volta | Migrar mesmo assim |
| 4 | Last.fm e ListenBrainz | ★ O que toca no celular entra no histórico do PC, mas **não** é enviado a esses serviços | O PC envia também o que tocou no celular |
| 5 | Estrelas dadas no celular | ★ Continuam só no celular, como na 1.1. O "Amei" vai para o PC | Mandar as estrelas também |
| 6 | Espaço livre no celular | ★ As baixadas param quando sobraria menos de 1 GB livre, mesmo sem limite escolhido | Outra folga |
| 7 | Músicas ouvidas sem data | ★ Contagens antigas, sem dia, valem como se fossem de um ano atrás: contam, mas pouco | Contar igual às novas, ou ignorar |
| 8 | Arquivo no celular que o PC não tem mais igual | ★ Fica no celular. "Tirar mesmo assim" manda para uma pasta de versões, apagada depois de 30 dias | Apagar direto |
| 9 | Aparelho novo | ★ Começa com as 200 mais ouvidas e as "Amei", sem perguntar | Começar sem nada baixado |
| 10 | Baixar pelo relay | ★ Nunca em massa, nem com "Sincronizar agora". Uma música escolhida à mão também espera o caminho direto | Deixar o que for escolhido à mão |
| 11 | Relay próprio | ★ As mesmas regras do público: só ouvir, até 96 kbps | No próprio, liberar a qualidade cheia e as baixadas |
| 12 | Endereço do relay próprio | ★ Só `https://`: o certificado também ajuda o caminho direto a funcionar | Aceitar `http://` com IP, mais fácil de montar |
| 13 | Espaço das conversões no PC | ★ 10 GB, ajustável de 2 a 20 | Outro padrão |
