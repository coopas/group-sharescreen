#!/bin/sh
# Roda um teste em uma rede de mentira, sem internet e sem tocar na rede do computador:
#   tests/rede-ruim.sh uma_ruim_nao_estraga_a_outra
# "boa" é livre; "ruim" passa 1,5 Mbps, ou o que estiver em RITMO. TESTE escolhe o arquivo. O servidor atende em 10.9.9.1, que não muda nunca.
set -eu
eu=$(realpath "$0")
cd "$(dirname "$eu")/.."
PERFIL=${PERFIL:-}
if [ "${DENTRO:-}" != 1 ]; then
    t=${TESTE:-adaptacao}
    cargo test -q -p prova $PERFIL --test "$t" --no-run
    exe=$(cargo test -p prova $PERFIL --test "$t" --no-run --message-format=json 2>/dev/null |
        grep "\"name\":\"$t\"" | grep -o '"executable":"[^"]*"' | tail -1 | cut -d'"' -f4)
    DENTRO=1 EXE="$exe" exec unshare -r -n -m "$eu" "$@"
fi
mount -t tmpfs t /run
ip link set lo up
ip addr add 10.9.9.1/32 dev lo
n=1
for r in boa ruim; do
    ip netns add $r
    ip link add ${r}0 type veth peer name eth0 netns $r
    ip addr add 10.9.$n.1/24 dev ${r}0
    ip link set ${r}0 up
    ip -n $r link set lo up
    ip -n $r addr add 10.9.$n.2/24 dev eth0
    ip -n $r link set eth0 up
    ip -n $r route add 10.9.9.1 dev eth0
    n=$((n + 1))
done
tc qdisc add dev ruim0 root tbf rate "${RITMO:-1500kbit}" burst 16kb latency 200ms
exec "$EXE" --ignored --nocapture "$@"
