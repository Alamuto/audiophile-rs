# Roteiro do aceite (o vídeo)

O ensaio automático (`crates/engine/tests/ensaio.rs`) prova que as peças se encaixam, mas usa um Soulseek de
mentira, um celular de mentira e nenhuma internet. Este roteiro é o que só dá para ver no mundo real: a sua
conta, o seu celular, o 4G, o carro e o seu PC. Ele é o aceite de verdade: grave o vídeo seguindo a ordem
abaixo. Cada passo diz o que fazer e o que deve acontecer.

## Como anotar um problema

- Durante a gravação, fale **"problema"** e diga o que esperava. Não precisa parar o vídeo.
- Depois, passe para a tabela do fim deste arquivo: o minuto do vídeo, a tela, o que esperava e o que
  aconteceu. Se der, anexe o **pacote de diagnóstico** (Configurações › Sistema › Pacote de
  diagnóstico › **Exportar**; abre o Explorer com o `.zip`): logs, configuração e contagens do banco, sem senhas,
  tokens, chaves e e-mails. Confira antes de mandar a alguém.
- Algo deu muito errado no meio? **Configurações › Migração › Desfazer o último** devolve o perfil e o Windows
  ao ponto de volta (os apps antigos voltam a funcionar como antes).

## Antes de gravar

- Feche o Audiophile antigo, o Dopamine e o Nicotine+ (não desinstale nada).
- No celular: o app novo instalado, o Auxio Plus pode ficar.
- Tenha à mão: a senha do Soulseek (é você que digita, nunca eu) e o celular carregado.

## O roteiro

| # | Passo | O que fazer | O que deve acontecer |
|---|---|---|---|
| 1 | Instalar | Abra o app novo pela pasta de compilação. Configurações › Sistema › **Instalar neste PC** | O app fecha e reabre de `%LOCALAPPDATA%\Programs\Audiophile`; aparece no Menu Iniciar e em "Aplicativos instalados". O "Iniciar com o Windows" passa a apontar para lá (questionário R8, itens 10 e 13) |
| 2 | Simular a migração | Configurações › Migração › **Simular** | A lista do que viria, item por item, com o motivo de cada descarte. A última simulação deu 44 importados, 5 juntados, 0 falhas |
| 3 | Trazer | **Trazer** | Guarda um ponto de volta, traz uso, playlists, pedidos e configurações e recomeça. Suas playlists, o "amei", as mais tocadas e o histórico de pedidos aparecem (item 1 da R8) |
| 4 | Trocar os apps | **Trocar os apps** | O Nicotine+ para de entrar sozinho; o app novo inicia com o Windows no lugar do Audiophile antigo e entra no "Abrir com" (item 2) |
| 5 | Sua conta do Soulseek | Configurações › Soulseek: entre com a sua conta | Conecta; seus amigos, salas e compartilhamentos vêm do Nicotine+ |
| 6 | Baixar no PC | Busque um álbum que você não tem, baixe | Download → verificação → importação → Opus nos prontos, com os estados na Esteira |
| 7 | Parear o celular de verdade | Aparelhos › **Parear um aparelho**; no celular, leia o código | O celular aparece; permita |
| 8 | Pedido do celular (casa) | No celular, peça um álbum | Busca, escolha (se pedir), download, conversão; chega ao celular e fica "no celular" (ensaio, passo 1) |
| 9 | Fora de casa | Desligue o Wi-Fi do celular (4G) e peça outro álbum | O pedido chega ao PC pelo relay e o álbum chega quando o celular sincronizar (16.8, passo 12; só dá para ver aqui) |
| 10 | Sem rede | Modo avião, peça algo, volte | O pedido espera na fila do celular e vai ao reconectar (ensaio, passo 3) |
| 11 | Melhorar | No celular, num álbum em 16 bits: "Procurar versão melhor" | Os candidatos aparecem; escolha um. A versão antiga vai para `_substituidos` e o celular fica só com a nova (ensaio, passo 8) |
| 12 | Completar | Num álbum com faixa faltando: "Completar o álbum" | A faixa que falta é pedida e entra na pasta do álbum (passo 10) |
| 13 | Apagar | No celular, apague um álbum que não quer (com confirmação) | Some do PC (vai para a lixeira, 30 dias) e do celular na sincronização seguinte (passo 9) |
| 14 | No carro | Conecte ao Android Auto | Navegar, tocar, capas aparecendo (questionário R7, 44a) |
| 15 | Abrir com | Com o app aberto, dê dois cliques num FLAC no Explorer | O arquivo toca na janela aberta; não abre uma segunda janela (questionário R8, 8a). Com 3 faixas selecionadas e "Abrir": as 3 viram a fila, a primeira tocando (R9, item 4) |
| 16 | Revogar | Aparelhos: revogue o celular | A próxima ação do celular é recusada (passo 13); pareie de novo para continuar |
| 17 | Uso normal | Use como no dia a dia por alguns dias: tocar, playlists, letras, rádio, Soulseek | O que incomodar, anote |

**Atualizações:** o app procura em `github.com/Alamuto/audiophile-releases` (público, só os pacotes). Enquanto
nenhuma versão for publicada lá, "Procurar agora" diz que não há nada; isso não é defeito.

## Problemas anotados

| Minuto | Tela | O que esperava | O que aconteceu |
|---|---|---|---|
| | | | |
