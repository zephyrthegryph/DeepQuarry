#!/usr/bin/env bash
# A game login on bworld (runtime/docs/net-threads.md "Game login"): the game image boots with the port open on loopback,
# then a client logs in and stays LINGER_S seconds: the synthetic client (rd-headless-bootstrap), or with CLIENT=seeker a
# real Dream Seeker started minimized on byond://127.0.0.1:$PORT and closed by this script (nothing drives mouse or keys;
# RUSTYDREAM_PACKET_TRACE=all prints every frame of the connection to world.err). Run from the worktree root after
# `tools/build/build.sh dm` built fluffstation.dmb, through the test_world machine slot:
#   bash tools/machine_slots.sh run test_world --label game-login -- bash runtime/tools/game_login_attempt.sh <out-dir>
# CLIENT_ARGS: more arguments for the synthetic client (`--auto-browser-callbacks --tgui-act ready` readies the lobby mob).
# Logs: <out>/world.out (world.log), <out>/world.err (net trace, gaps), <out>/client.out (server frames the client read).
set -u
out="$1"; mkdir -p "$out"
PORT=${PORT:-17995}; LINGER_S=${LINGER_S:-160}
T=runtime/target/lane
rsc="$(pwd -W 2>/dev/null || pwd)/fluffstation.rsc"
BWORLD_RSC="$rsc" "$T/examples/mkimg.exe" fluffstation.dmb "$out/game.img" > /dev/null || exit 1
BWORLD_RSC="$rsc" BWORLD_PORT=$PORT BWORLD_CLIENT_KEY=${KEY:-Netlanetest} BWORLD_CLIENT_AUTHENTICATE=0 BWORLD_NET_TRACE=1 RUSTYDREAM_PACKET_TRACE=${CLIENT:+all} \
  BWORLD_TIMEOUT=${WORLD_S:-500} timeout 540 "$T/examples/explore.exe" "$out/game.img" > "$out/world.out" 2> "$out/world.err" &
W=$!
t0=$(date +%s)
# The game's "Initializations complete" goes to chat, not world.log: the client connects INIT_S seconds after the start (the
# world keeps running its init meanwhile; a client that comes early waits in the lobby as on DreamDaemon).
until [ $(( $(date +%s) - t0 )) -ge ${INIT_S:-300} ]; do
  kill -0 $W 2>/dev/null || { echo "world ended before the client came"; break; }
  sleep 1
done
echo "init: $(( $(date +%s) - t0 )) s"
if [ "${CLIENT:-headless}" = seeker ]; then
  powershell.exe -NoProfile -Command "\$p = Start-Process -FilePath 'D:\\Program Files (x86)\\BYOND516\\bin\\dreamseeker.exe' -ArgumentList 'byond://127.0.0.1:$PORT' -WindowStyle Minimized -PassThru; \$p.Id" > "$out/ds.pid" 2>&1
  echo "dream seeker pid $(tr -dc 0-9 < "$out/ds.pid")"
  sleep "$LINGER_S"
  DSPID=$(tr -dc 0-9 < "$out/ds.pid")
  [ -n "$DSPID" ] && powershell.exe -NoProfile -Command "Stop-Process -Id $DSPID -Force -ErrorAction SilentlyContinue"
  echo "dream seeker closed"
else
  timeout $(( LINGER_S + 30 )) "$T/rd-headless-bootstrap.exe" 127.0.0.1:$PORT --linger-ms $(( LINGER_S * 1000 )) ${CLIENT_ARGS:-} > "$out/client.out" 2>&1
  echo "client exit $?"
fi
# The world ends at its own cap (WORLD_S) and prints its report (gaps, runtime error sites).
wait $W 2>/dev/null
rm -f "$out/game.img"
grep -c . "$out/client.out"
