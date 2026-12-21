#!/bin/bash
# O laboratório de IPv6 da conexão direta. Uso (Git Bash, na pasta audiophile-rs):  bash tools/rede/ipv6.sh
#
#   PC ── roteador do PC ── internet (relay) ── roteador do celular ── celular
#
# Tudo de mentira, dentro de um contêiner (nada na rede deste computador muda). Cada roteador tem um firewall com
# estado: deixa sair, e só deixa entrar resposta. O IPv4 só leva o TCP do relay (faz as vezes de um CGNAT que não fura).

# quase tudo aqui passa pelo relay, e por ele só vai Opus 96: 12 KB por segundo
export RITMO=12000 TAMANHO=4000000
. "$(dirname "${BASH_SOURCE[0]}")/comum.sh"

espera " relay .* ok" 30 "sem IPv6 no PC, pelo relay"
v6 pc casa 2a01:1:1:1::7/64; N pc ip -6 route add default via 2a01:1:1:1::1
N cel ping -6 -c1 -W1 2a01:1:1:1::7 >/dev/null 2>&1 && falha "o firewall do PC deixou entrar"
N pc ping -6 -c1 -W1 2a01:2:2:2::9 >/dev/null 2>&1 && falha "o firewall do celular deixou entrar"
echo "ok: de fora, nenhum dos dois roteadores deixa entrar"
espera " direto ipv6 .* ok" 45 "o IPv6 aparece com o app aberto e vira direto, com os dois firewalls fechados"
l=$(wc -l </tmp/cel.txt)
v6 pc casa 2a01:1:1:2::7/64; N pc ip -6 addr del 2a01:1:1:1::7/64 dev casa; N pc ip -6 route replace default via 2a01:1:1:2::1
sleep 3; espera " direto ipv6 .* ok" 90 "o prefixo do PC mudou e o direto voltou"
echo "   pior espera: $(pior $l) ms"
l=$(wc -l </tmp/cel.txt)
for r in rpc rcel; do N $r nft insert rule inet g p meta nfproto ipv6 drop; done
espera " relay .* ok" 40 "o IPv6 morre calado e a conversa segue pelo relay"
sleep 5; echo "   pior espera: $(pior $l) ms; respostas com erro: $(tail -n +$l /tmp/cel.txt | grep -c erro)"
grep -q '"\[2a01' $LAB/cel/pc.json || falha "o celular devia ter um IPv6 guardado"
kill -9 $(do_papel celular); sleep 0.5; echo reabrindo >>/tmp/cel.txt; l=$(wc -l </tmp/cel.txt)
papel cel celular >>/tmp/cel.txt 2>&1 &
espera " ok" 20 "reabrir com o IPv6 guardado e morto não prende: responde pelo relay"
tail -n +$l /tmp/cel.txt | grep -m1 " relay .* ok" | awk '{print "   primeira resposta: " $1 " s depois de abrir"}'
for r in rpc rcel; do N $r nft flush ruleset; done; fw rpc casa rua; fw rcel movel torre
espera " direto ipv6 .* ok" 90 "o IPv6 volta enquanto está no relay e o direto volta sozinho"
echo TUDO CERTO
