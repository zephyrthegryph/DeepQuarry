#!/usr/bin/env bash
# `client << 'file.wav'` on DreamDaemon (runtime/docs/net-threads.md "Sounds"). Run through the test_world machine slot;
# prints the 0x006d frames the synthetic client read. DreamDaemon hidden on loopback 17996.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$HERE}
LOG=$HERE/sound_file_dd.log; rm -f "$LOG"
node $HERE/../../tools/run_dd.js "$HERE/sound_file_dd.dmb" "$LOG" --cap-s 60 > "$OUT/dd.out" 2>&1 &
DDJS=$!
for i in $(seq 1 120); do grep -q "port=17996" "$LOG" 2>/dev/null && break; sleep 0.25; done; sleep 0.5
timeout 20 "$HERE/../../target/lane/rd-headless-bootstrap.exe" 127.0.0.1:17996 --linger-ms 3000 > "$OUT/sf_client.out" 2>&1
wait $DDJS
grep "type=0x006d" "$OUT/sf_client.out"
grep -v "^Logging\|^World opened\|^Welcome\|^connected\|^Logged" "$LOG"
rm -f "$LOG"
