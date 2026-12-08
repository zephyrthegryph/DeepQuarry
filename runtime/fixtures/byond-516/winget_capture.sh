#!/usr/bin/env bash
# winget with a real Dream Seeker (runtime/docs/net-threads.md "winget"). Run through the test_world machine slot.
# DreamDaemon hidden on loopback 17993, rd-proxy on 17994 recording to $OUT/winget-ds.json, Dream Seeker started minimized
# on byond://127.0.0.1:17994 and closed by this script. Nothing drives the mouse or keyboard.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$HERE}
T=$HERE/../../target/lane
LOG=$HERE/winget_dd.log; rm -f "$LOG"
node $HERE/../../tools/run_dd.js "$HERE/winget_dd.dmb" "$LOG" --cap-s 120 > "$OUT/dd.out" 2>&1 &
DDJS=$!
for i in $(seq 1 120); do grep -q "port=17993" "$LOG" 2>/dev/null && break; sleep 0.25; done
"$T/rd-proxy.exe" --listen 127.0.0.1:17994 --upstream 127.0.0.1:17993 --output "$OUT/winget-ds.json" --probe winget-ds --duration-seconds 60 > "$OUT/proxy.out" 2>&1 &
PX=$!
sleep 1
powershell.exe -NoProfile -Command "\$p = Start-Process -FilePath 'D:\\Program Files (x86)\\BYOND516\\bin\\dreamseeker.exe' -ArgumentList 'byond://127.0.0.1:17994' -WindowStyle Minimized -PassThru; \$p.Id" > "$OUT/ds.pid" 2>&1
echo "dream seeker pid $(cat "$OUT/ds.pid")"
for i in $(seq 1 240); do grep -q "# end" "$LOG" 2>/dev/null && break; sleep 0.25; done
grep -E "\|" "$LOG"
DSPID=$(tr -dc 0-9 < "$OUT/ds.pid")
[ -n "$DSPID" ] && powershell.exe -NoProfile -Command "Stop-Process -Id $DSPID -Force -ErrorAction SilentlyContinue"
wait $PX; wait $DDJS
tail -3 "$OUT/proxy.out"
