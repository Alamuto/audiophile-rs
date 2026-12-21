# A rede de mentira dos roteiros desta pasta (`. comum.sh`): PC, celular, dois roteadores e a internet com o relay.
if [ -z "$DENTRO" ]; then
  R="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -W 2>/dev/null || pwd)"
  export MSYS_NO_PATHCONV=1
  docker run --rm --cpus=16 -v "$R:/src:ro" -v audiophile-rustup:/root/.rustup -v audiophile-cargo:/root/.cargo \
    -v audiophile-linux-target:/target -e CARGO_TARGET_DIR=/target -w /src audiophile-android bash -c '
      . /root/.cargo/env 2>/dev/null
      cargo test --locked -p sync --test ipv6 --no-run --message-format=json 2>/tmp/e >/tmp/j || { tail -40 /tmp/e; exit 1; }
      cp "$(grep -o "\"executable\":\"[^\"]*ipv6-[^\"]*\"" /tmp/j | tail -1 | cut -d\" -f4)" /target/laboratorio-ipv6' || exit 1
  docker image inspect audiophile-rede >/dev/null 2>&1 || docker build -q -t audiophile-rede - >/dev/null <<'F' || exit 1
FROM ubuntu:24.04
RUN apt-get update -qq && apt-get install -y -qq iproute2 nftables socat iputils-ping conntrack procps
F
  dentro() { docker run --rm --init --privileged -e DENTRO=1 -e RITMO -e RESERVA -e SEM_AVISO -e RELAY_PRESO -e RUST_LOG -e VER -v "$R:/src:ro" -v audiophile-linux-target:/target audiophile-rede \
    bash "/src/tools/rede/$(basename "$0")" "$@"; }
  # sem casos: um contêiner só; com casos: um para cada, ao mesmo tempo
  [ $# -eq 0 ] && { dentro; exit $?; }
  T=$(mktemp -d); ruim=0; ids=()
  for c in "$@"; do dentro "$c" >"$T/$c" 2>&1 & ids+=($!); done
  i=0; for c in "$@"; do wait "${ids[$i]}" || ruim=1; i=$((i + 1)); cat "$T/$c"; done
  [ $ruim = 0 ] && echo "TODOS CERTOS" || echo "HOUVE FALHA"; exit $ruim
fi

set -e
export LAB=/tmp/lab; mkdir -p $LAB
N() { local n=$1; shift; ip netns exec "$n" "$@"; }
liga() { # rede A, rede B, nome
  ip link add "$3a" type veth peer name "$3b"; ip link set "$3a" netns "$1" name "$3"; ip link set "$3b" netns "$2" name "$3"
  N "$1" ip link set "$3" up; N "$2" ip link set "$3" up; }
for n in net rpc rcel pc cel; do ip netns add $n; N $n ip link set lo up; N $n sysctl -qw net.ipv6.conf.all.accept_dad=0 net.ipv6.conf.default.accept_dad=0; done
for n in net rpc rcel; do N $n sysctl -qw net.ipv4.ip_forward=1 net.ipv6.conf.all.forwarding=1; done
N cel sysctl -qw net.ipv4.tcp_wmem='4096 16384 16384' # o mesmo, do lado do proxy
liga pc rpc casa; liga rpc net rua; liga cel rcel movel; liga rcel net torre
v4() { N $1 ip addr add $3 dev $2; }
v6() { N $1 ip -6 addr add $3 dev $2 nodad; }
v4 pc casa 192.168.0.2/24; v4 rpc casa 192.168.0.1/24; v4 rpc rua 203.0.113.2/30; v4 net rua 203.0.113.1/30
v4 cel movel 10.9.0.2/24; v4 rcel movel 10.9.0.1/24; v4 rcel torre 198.51.100.2/30; v4 net torre 198.51.100.1/30
v6 rpc rua 2a01:a::2/64; v6 net rua 2a01:a::1/64; v6 rcel torre 2a01:b::2/64; v6 net torre 2a01:b::1/64
v6 rpc casa 2a01:1:1:1::1/64; v6 rpc casa 2a01:1:1:2::1/64; v6 rcel movel 2a01:2:2:2::1/64; v6 cel movel 2a01:2:2:2::9/64
N pc ip route add default via 192.168.0.1; N rpc ip route add default via 203.0.113.1
N cel ip route add default via 10.9.0.1; N rcel ip route add default via 198.51.100.1
N rpc ip -6 route add default via 2a01:a::1; N rcel ip -6 route add default via 2a01:b::1; N cel ip -6 route add default via 2a01:2:2:2::1
N net ip -6 route add 2a01:1:1::/48 via 2a01:a::2; N net ip -6 route add 2a01:2:2::/48 via 2a01:b::2
fw() { # roteador, lado de dentro, lado de fora
  N $1 nft -f - <<F
table ip nat { chain p { type nat hook postrouting priority 100; oifname "$3" masquerade; }; }
table ip f { chain p { type filter hook forward priority 0; meta l4proto udp drop; }; }
table inet g { chain p { type filter hook forward priority 0; policy drop
  ct state established,related accept
  iifname "$2" accept; }; }
F
}
fw rpc casa rua; fw rcel movel torre

T=/target/laboratorio-ipv6
do_papel() { for i in $(pgrep -x laboratorio-ipv); do tr '\0' '\n' </proc/$i/environ | grep -qx "PAPEL=$1" && echo $i; done; }
papel() { PAPEL=$2 TAMANHO=${TAMANHO:-120000000} N $1 $T laboratorio --ignored --nocapture; }
papel net relay >/tmp/relay.txt 2>&1 &
for n in pc cel; do N $n socat TCP-LISTEN:3340,fork,reuseaddr,bind=127.0.0.1 TCP:203.0.113.1:3340 & done
sleep 1
papel pc pc >/tmp/pc.txt 2>&1 &
papel cel celular >/tmp/cel.txt 2>&1 &
trap 'kill $(jobs -p) 2>/dev/null' EXIT
falha() { { echo "FALHOU: $1"; grep -v "SOM reserva" /tmp/cel.txt | tail -25; tail -n 5 /tmp/pc.txt; } >&2; exit 1; }
espera() { # o que tem de aparecer nas linhas novas, segundos, nome
  local de t0=$(date +%s%3N); de=$(wc -l </tmp/cel.txt)
  while [ $(($(date +%s%3N) - t0)) -lt $(($2 * 1000)) ]; do
    tail -n +$((de + 1)) /tmp/cel.txt | grep -q "$1" && { echo "ok: $3, em $(($(date +%s%3N) - t0)) ms"; return; }
    sleep 0.1
  done; falha "$3"; }
pior() { # da linha N em diante, a maior espera
  tail -n +"$1" /tmp/cel.txt | awk '$4 > m {m = $4} END {print m + 0}'; }

