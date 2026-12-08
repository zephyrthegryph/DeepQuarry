#!/usr/bin/env bash
# Mouse hover sequences on one connection (runtime/docs/net-threads.md "Mouse and links"). Run through the test_world
# machine slot; OUT=<dir> for the logs (default: here). DreamDaemon hidden on loopback 17991.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$HERE}
BIN=$HERE/../../target/lane/rd-headless-bootstrap.exe
node $HERE/../../tools/run_dd.js "$HERE/mouse_target_probe.dmb" "$OUT/mouse_target_probe.log" --cap-s 240 > "$OUT/dd.out" 2>&1 &
DDJS=$!
for i in $(seq 1 120); do grep -q "network port 17991" "$OUT/mouse_target_probe.log" 2>/dev/null && break; sleep 0.25; done; sleep 0.5
hexs() { printf '%s' "$1" | xxd -p | tr -d '\n'; }
t() { printf '02%s00' "$(hexs "$1")"; }
cmd() { # op kind payload-u32-hex-le values...
  local op=$1 k=$2 p=$3; shift 3
  local n=$(printf '%02x' $#); local v=""; for x in "$@"; do v+=$(t "$x"); done
  printf '%s00ffff%s%s%s%s' "$op" "$k" "$p" "$n" "$v"
}
A=00000000; B=01000000
seq_() { # label first rest...
  local label=$1; shift
  local first=$1; shift
  local extra=(); for x in "$@"; do extra+=(--then-payload-hex "$x"); done
  timeout 20 "$BIN" 127.0.0.1:17991 --send-type 0x0002 --send-payload-hex "$(cmd 03 01 $B l c "MARK_$label")" --then-payload-hex "$first" "${extra[@]}" --linger-ms 300 > "$OUT/seq_$label.out" 2>&1
}
seq_ same "$(cmd 08 01 $A a b c)" "$(cmd 08 01 $A a2 b2 c2)" "$(cmd 08 01 $A a3 b3 c3)"
seq_ none "$(cmd 08 01 $A a b c)" "$(cmd 08 00 $A n1 n2 n3)" "$(cmd 08 01 $B a4 b4 c4)"
seq_ turf "$(cmd 08 03 01000200 t1 t2 t3)" "$(cmd 08 03 02000200 t4 t5 t6)"
seq_ dragmv "$(cmd 06 01 $A l c p)" "$(cmd 08 01 $B a b c)" "$(cmd 08 01 $B a2 b2 c2)" "$(cmd 05 01 $B u1 u2 u3)"
timeout 20 "$BIN" 127.0.0.1:17991 --send-type 0x0002 --send-payload-hex "$(cmd 03 01 $A l c end)" --linger-ms 150 > /dev/null 2>&1
wait $DDJS
cat "$OUT/dd.out"
