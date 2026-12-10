#!/usr/bin/env bash
# One game login by a real Dream Seeker through rd-proxy, against DreamDaemon or bworld (runtime/docs/net-threads.md
# "Browser windows"): the same capture on both sides, to diff. Run from the worktree root after `tools/build/build.sh dm`
# and the lane's cargo build (rd-proxy, rd-decrypt, bworld examples), through the test_world machine slot:
#   BACKEND=dd|bworld bash tools/machine_slots.sh run test_world --label seeker-capture -- bash runtime/tools/game_seeker_capture.sh <out>
# Loopback only: the server on 17997, the proxy on 17998. Dream Seeker runs in a job object (run_seeker_job.ps1) and the
# whole tree ends with it; DreamDaemon is started hidden and its tree ended by pid. Out: capture.json (rd-proxy),
# server.log, seeker.out. bworld logs in as KEY (default Netlanetest: an unauthenticated login is a guest, and the game
# refuses guests). The whole run stays under the 10-minute cap (bworld: mkimg, about 280 s of boot, the 200 s session).
set -u
out="$1"; mkdir -p "$out"
BACKEND=${BACKEND:-dd}; LINGER_S=${LINGER_S:-200}; SPORT=17997; PPORT=17998
T=runtime/target/lane
if [ "$BACKEND" = dd ]; then
  INIT_S=${INIT_S:-150}
  powershell.exe -NoProfile -Command "\$p = Start-Process -FilePath 'D:\\Program Files (x86)\\BYOND516\\bin\\dreamdaemon.exe' -ArgumentList 'fluffstation.dmb $SPORT -trusted -invisible -logself' -WorkingDirectory '$(pwd -W)' -WindowStyle Hidden -PassThru; \$p.Id" > "$out/server.pid"
  echo "dreamdaemon pid $(tr -dc 0-9 < "$out/server.pid")"
else
  INIT_S=${INIT_S:-280}
  BWORLD_RSC="$(pwd -W 2>/dev/null || pwd)/fluffstation.rsc" "$T/examples/mkimg.exe" fluffstation.dmb "$out/game.img" > /dev/null || exit 1
  BWORLD_RSC="$(pwd -W 2>/dev/null || pwd)/fluffstation.rsc" BWORLD_PORT=$SPORT BWORLD_CLIENT_KEY=${KEY:-Netlanetest} BWORLD_CLIENT_AUTHENTICATE=0 BWORLD_NET_TRACE=1 \
    BWORLD_TIMEOUT=$(( INIT_S + LINGER_S + 40 )) timeout $(( INIT_S + LINGER_S + 80 )) "$T/examples/explore.exe" "$out/game.img" > "$out/server.log" 2> "$out/server.err" &
  W=$!
fi
t0=$(date +%s)
until [ $(( $(date +%s) - t0 )) -ge "$INIT_S" ]; do sleep 1; done
"$T/rd-proxy.exe" --listen 127.0.0.1:$PPORT --upstream 127.0.0.1:$SPORT --output "$out/capture.json" --probe "game-$BACKEND" \
  --duration-seconds $(( LINGER_S + 20 )) > "$out/proxy.out" 2>&1 &
PX=$!
sleep 1
powershell.exe -NoProfile -File runtime/tools/run_seeker_job.ps1 -Url "byond://127.0.0.1:$PPORT" -Seconds "$LINGER_S" > "$out/seeker.out" 2>&1
cat "$out/seeker.out"
wait $PX
tail -2 "$out/proxy.out"
if [ "$BACKEND" = dd ]; then
  DPID=$(tr -dc 0-9 < "$out/server.pid")
  taskkill.exe //PID "$DPID" //T //F > /dev/null 2>&1 || echo "could not end dreamdaemon $DPID"
  cp fluffstation.log "$out/server.log" 2>/dev/null; rm -f fluffstation.log
else
  wait $W 2>/dev/null; rm -f "$out/game.img"
fi
echo "capture done"
