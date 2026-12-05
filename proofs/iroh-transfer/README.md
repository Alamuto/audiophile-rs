# Prova 4 da R0: aparelhos que se acham pela chave pública (iroh)

**Pergunta:** dois aparelhos conseguem se achar e trocar dados sabendo só a chave pública um do outro,
direto quando a rede deixa e por relay quando não deixa?

**Resposta: sim.** Ressalva: o relay público gratuito é lento demais para ser a reserva de verdade.

## Resultados (04/12/2026, iroh 1.6, dois pontos nesta máquina)

| Teste | Resultado |
|---|---|
| Conectar só pela chave pública (sem IP, sem porta) | **654 ms**. O primeiro caminho foi o relay e a conexão migrou sozinha para o caminho direto |
| 1 GB pelo caminho direto | **5,5 s = 181 MB/s** (1,4 Gbit/s), RTT 0,1 ms |
| Conferência BLAKE3 do 1 GB | idêntica nos dois lados |
| 20 MB forçados pelo relay público (`--relay`) | íntegro (BLAKE3 idêntico), mas **0,1 MB/s (1 Mbit/s)**, com RTT inflando até 9 s |

## O que isso significa

- **Caminho direto:** é o caso comum, em casa e na maioria das redes móveis com furo de NAT. A vazão
  sobra para qualquer álbum, inclusive em FLAC.
- **Relay:** funciona e chega íntegro, mas o relay gratuito da n0 (nos EUA) limita a vazão. Pelo relay
  público, um álbum Opus de 60 MB levaria uns 8 minutos.

**R-D12, decidida pelo usuário em 04/12/2026: opção 3, relay público padrão, sem VPS** (álbuns inteiros
não são baixados fora de casa). As opções avaliadas:
- Opção 1: o `iroh-relay` (código aberto) numa VPS barata no Brasil. Custa alguns dólares por mês e
  rende a vazão da VPS.
- Opção 2: relay dedicado pago da n0.
- Opção 3: aceitar o relay público como reserva lenta.

O app funciona nas três; muda só a velocidade quando o furo de NAT falha.

## Lado do celular (04/12/2026, na prova 5)

PC → emulador Android só pela chave: 1,1 s para conectar (relay, depois direto), 300 MB em 35 s
(8,5 MB/s, teto da rede do emulador), BLAKE3 igual. O receptor roda em `crates/mobile-ffi`.

## A fazer na R5/R6

- Pareamento por QR code com a chave.
- Permissões por aparelho.
- Retomada de transferência interrompida.

## Como rodar

```
cargo run -p iroh-transfer --release -- local --mb 1000          # medição nesta máquina
cargo run -p iroh-transfer --release -- local --mb 20 --relay
cargo run -p iroh-transfer --release -- receber                  # num aparelho: mostra a chave
cargo run -p iroh-transfer --release -- enviar <chave> --mb 200  # no outro
```
