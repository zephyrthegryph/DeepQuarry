#!/usr/bin/env bash
# Kick and reconnect on DreamDaemon (runtime/docs/net-threads.md "Logout, reconnect, bans"). Run through the test_world
# machine slot; OUT=<dir> for the client output (default: here; DreamDaemon logs to login_route_dd.log beside the dmb). DreamDaemon hidden on loopback 17992. A synthetic client logs in
# and stays 3 s (the probe kicks it after 1 s); a second logs in and leaves after 1 s.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); OUT=${OUT:-$HERE}
BIN=$HERE/../../target/lane/rd-headless-bootstrap.exe
LOG=$HERE/login_route_dd.log; rm -f "$LOG"
node $HERE/../../tools/run_dd.js "$HERE/login_route_dd.dmb" "$LOG" --cap-s 60 > "$OUT/dd.out" 2>&1 &
DDJS=$!
for i in $(seq 1 120); do grep -q "port=17992" "$LOG" 2>/dev/null && break; sleep 0.25; done; sleep 0.5
timeout 20 "$BIN" 127.0.0.1:17992 --linger-ms 3000 > "$OUT/lr_first.out" 2>&1
echo "first client exit $?"
timeout 20 "$BIN" 127.0.0.1:17992 --linger-ms 1000 > "$OUT/lr_second.out" 2>&1
echo "second client exit $?"
sleep 1
grep -E "\|" "$LOG"
wait $DDJS
