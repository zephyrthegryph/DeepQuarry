#!/usr/bin/env bash
# A world's own interface, client.script and hub with a real Dream Seeker (runtime/docs/net-threads.md "Browser windows").
# DreamDaemon hidden on loopback 17990, rd-proxy on 17991 recording to $OUT/interface-ds.json, Dream Seeker started minimized
# on byond://127.0.0.1:17991 in a job object (run_seeker_job.ps1) that ends its whole tree after 30 s. Nothing drives the mouse or keyboard.
# BACKEND=bworld runs the same world on bworld (the lane's examples) instead.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$HERE}
T=$HERE/../../target/lane
LOG=$HERE/interface_dd.log; rm -f "$LOG"
if [ "${BACKEND:-dd}" = bworld ]; then
  # The same world on bworld (BACKEND=bworld): its log is the world's stdout.
  BWORLD_RSC="$HERE/interface_dd.rsc" "$T/examples/mkimg.exe" "$HERE/interface_dd.dmb" "$OUT/interface.img" > /dev/null || exit 1
  BWORLD_RSC="$HERE/interface_dd.rsc" BWORLD_CLIENT_AUTHENTICATE=0 BWORLD_NET_TRACE=1 BWORLD_TIMEOUT=100 \
    timeout 120 "$T/examples/explore.exe" "$OUT/interface.img" > "$LOG" 2> "$OUT/bworld.err" &
else
  node $HERE/../../tools/run_dd.js "$HERE/interface_dd.dmb" "$LOG" --cap-s 120 > "$OUT/dd.out" 2>&1 &
fi
DDJS=$!
for i in $(seq 1 120); do grep -q "port=17990" "$LOG" 2>/dev/null && break; sleep 0.25; done
"$T/rd-proxy.exe" --listen 127.0.0.1:17991 --upstream 127.0.0.1:17990 --output "$OUT/interface-ds.json" --probe interface-ds --duration-seconds 60 > "$OUT/proxy.out" 2>&1 &
PX=$!
sleep 1
powershell.exe -NoProfile -File "$(cygpath -w "$HERE/../../tools/run_seeker_job.ps1")" -Url "byond://127.0.0.1:17991" -Seconds 30 > "$OUT/seeker.out" 2>&1
cat "$OUT/seeker.out"
grep -E "\|" "$LOG"
wait $PX; wait $DDJS
tail -3 "$OUT/proxy.out"
rm -f "$OUT/interface.img"
