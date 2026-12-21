#!/bin/bash
# Estresse de conexão e reconexão: as quedas mais comuns, com música tocando. Uso (Git Bash, na pasta audiophile-rs):
#   bash tools/rede/reconexao.sh [casos]      (sem casos: todos, cada um no seu contêiner, ao mesmo tempo)
#
# O player é o do app no pior caso (60 s de reserva). Cada caso diz em quanto tempo a conversa voltou e se o som parou.
TODOS="elevador tunel troca_de_rede oscila roteador_esquece udp_bloqueado relay_cai pc_reinicia pc_dorme celular_dorme mtu perda os_dois_mudam"
[ -z "$DENTRO" ] && [ $# -eq 0 ] && set -- $TODOS
# pelo relay só vai Opus 96: 12 KB por segundo
[ "$1" = relay_cai ] && export RITMO=12000 TAMANHO=4000000
. "$(dirname "${BASH_SOURCE[0]}")/comum.sh"

caso=$1
# o Android conta ao app que a rede mudou
avisa() { [ -n "$SEM_AVISO" ] || date +%s%N >$LAB/rede; }
rede_do_pc() { v6 pc casa 2a01:1:1:$1::7/64; N pc ip -6 route replace default via 2a01:1:1:$1::1; }
corta() { N rcel nft insert rule inet g p drop; N rcel nft insert rule ip f p drop; }
solta() { N rcel nft flush ruleset; fw rcel movel torre; avisa; }
# o celular numa rede nova: outros endereços, v4 e v6
# (o Android derruba na hora as conexões da rede velha; com RELAY_PRESO=1 a do relay fica presa, o pior caso)
muda() { [ -n "$RELAY_PRESO" ] || { local p=$(N cel ss -Htnp state established dport = :3340 2>/dev/null | grep 203.0.113.1 | grep -o 'pid=[0-9]*' | cut -d= -f2); [ -z "$p" ] || kill $p 2>/dev/null || true; }
  N cel ip addr flush dev movel; v4 cel movel 10.9.0.$1/24; v6 cel movel 2a01:2:2:2::$1/64
  N cel ip route replace default via 10.9.0.1; N cel ip -6 route replace default via 2a01:2:2:2::1; avisa; }
volta() { espera "$1" "$2" "$caso: $3"; }

espera "SOM começou" 30 "$caso: tocando" >/dev/null
[ "$caso" = relay_cai ] || { rede_do_pc 1; espera " direto ipv6 .* ok" 45 "$caso: direto" >/dev/null; }
sleep 4 # a reserva enche
l=$(wc -l </tmp/cel.txt)
case ${caso%_[0-9]} in
  elevador) corta; sleep 10; solta; volta " ok" 15 "10 s sem rede nenhuma" ;;
  tunel) corta; sleep 50; solta; volta " ok" 20 "50 s sem rede nenhuma"; volta " direto .* ok" 60 "de volta ao direto" ;;
  troca_de_rede) muda 77; sleep 0.5; volta " ok" 20 "Wi-Fi para 4G, endereços novos"; volta " direto .* ok" 60 "de volta ao direto" ;;
  oscila) for i in 21 22 23 24 25 26; do muda $i; sleep 3; corta; sleep 1; solta; done; volta " ok" 20 "6 trocas de rede em 24 s"; volta " direto .* ok" 60 "de volta ao direto" ;;
  roteador_esquece) for r in rpc rcel; do N $r conntrack -F 2>/dev/null; done; volta " direto .* ok" 20 "os dois roteadores esquecem a conexão" ;;
  udp_bloqueado) N rcel nft insert rule inet g p meta l4proto udp drop; volta " relay .* ok" 25 "a rede bloqueia UDP: pelo relay"
    solta; volta " direto .* ok" 90 "UDP liberado: direto de novo" ;;
  relay_cai) espera " relay .* ok" 5 x >/dev/null; pkill -x socat; sleep 10
    for n in pc cel; do N $n socat TCP-LISTEN:3340,fork,reuseaddr,bind=127.0.0.1 TCP:203.0.113.1:3340 & done
    volta " ok" 45 "o relay some 10 s, sem direto" ;;
  pc_reinicia) kill -9 $(do_papel pc); sleep 5; papel pc pc >>/tmp/pc.txt 2>&1 &
    sleep 0.5; volta " ok" 40 "o app do PC fecha e abre em 5 s"; volta " direto .* ok" 60 "de volta ao direto" ;;
  pc_dorme) kill -STOP $(do_papel pc); sleep 40; kill -CONT $(do_papel pc); volta " ok" 25 "o PC dorme 40 s" ;;
  celular_dorme) kill -STOP $(do_papel celular); sleep 40; kill -CONT $(do_papel celular); volta " ok" 25 "o Android congela o app 40 s" ;;
  mtu) for r in rpc net; do N $r ip link set rua mtu 1280; done; for r in rpc rcel net; do N $r nft add table inet m; N $r nft add chain inet m o '{ type filter hook output priority 0; }'; N $r nft add rule inet m o icmpv6 type packet-too-big drop; done
    volta " direto .* ok" 25 "pacotes grandes somem sem aviso (MTU 1280)"; sleep 8 ;;
  perda) for r in net; do N $r tc qdisc add dev torre root netem delay 60ms 20ms loss 10%; done; N rcel tc qdisc add dev torre root netem delay 60ms 20ms loss 10%
    volta " ok" 15 "120 ms e 10% de perda"; sleep 25 ;;
  os_dois_mudam) muda 88; rede_do_pc 2; N pc ip -6 addr del 2a01:1:1:1::7/64 dev casa; volta " ok" 25 "os dois trocam de endereço juntos"; volta " direto .* ok" 90 "de volta ao direto" ;;
  *) falha "caso desconhecido: $caso" ;;
esac
sleep 3
[ -z "$VER" ] || tail -n +$l /tmp/cel.txt | grep -v 'SOM reserva'
n=$(tail -n +$l /tmp/cel.txt)
echo "$n" | grep -q "SOM parou" && { echo "$n" | grep "SOM parou"; falha "$caso: o som parou"; }
echo "   $caso: o som não parou; menor reserva $(echo "$n" | awk '/SOM reserva/ {if (m == "" || $3 < m) m = $3} END {print m}') s, maior espera $(echo "$n" | awk '!/SOM/ && $4 > m {m = $4} END {print m + 0}') ms, erros $(echo "$n" | grep -c erro)"
