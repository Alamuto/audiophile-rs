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
