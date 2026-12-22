import { useEffect, useMemo, useRef, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { focusWindow } from 'tgui/focus';
import {
  acquireHotKey,
  listenForKeyEvents,
  releaseHeldKeys,
  releaseHotKey,
} from 'tgui/hotkeys';
import { Box, Button, Section } from 'tgui-core/components';
import type { ShuttleControlActions } from '../generated/ShuttleControl';
import {
  blend,
  type Pose,
  type Chart,
  chartData,
  flightKeys,
  predict,
  predictionMs,
  screenDelta,
  vector,
} from './pilot';
import type { Data } from './types';

function Radar({ chart }: { chart: Chart }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef<Pose | null>(null);
  const terrainRef = useRef<HTMLCanvasElement | null>(null);
  const {
    width,
    cells,
    center: [cx, cy],
  } = chart;
  // Rasterize the padded terrain once per terrain change. Rendering an
  // intermediate turn only transforms the texture and overlays.
  useEffect(() => {
    terrainRef.current ??= document.createElement('canvas');
    const terrain = terrainRef.current;
    if (terrain.width !== width * 8) {
      terrain.width = width * 8;
      terrain.height = width * 8;
    }
    const g = terrain.getContext('2d');
    if (!g) return;
    g.clearRect(0, 0, terrain.width, terrain.height);
    g.save();
    g.translate(terrain.width / 2, terrain.height / 2);
    const radius = (width - 1) / 2;
    for (let i = 0; i < cells.length; i++) {
      const mark = cells[i];
      const x = (i % width) - radius,
        y = Math.floor(i / width) - radius;
      if (mark === ' ' && ((cx + x) % 4 || (cy - y) % 4)) continue;
      g.fillStyle =
        mark === '#'
          ? '#657e8c'
          : mark === '+'
            ? '#a18860'
            : mark === '.'
              ? '#263e50'
              : '#466176';
      const size = mark === ' ' ? 1 : 7;
      g.fillRect(x * 8 - size / 2, y * 8 - size / 2, size, size);
    }
    g.restore();
  }, [width, cells, cx, cy]);
  useEffect(() => {
    const g = canvas.current?.getContext('2d');
    const terrain = terrainRef.current;
    if (!g || !terrain) return;
    const start = performance.now();
    const from = shown.current ?? predict(chart, 0);
    const moving =
      !chart.blocked &&
      (chart.spin !== 0 || chart.velocity.some((v) => v !== 0));
    let frame = 0;
    const draw = (now: number) => {
      const age = Math.max(0, now - start);
      // Correct only the difference between the last rendered pose and this sample.
      // Blending toward a moving target from a fixed point would slow every packet.
      const sample = predict(chart, 0);
      const advanced = predict(chart, age);
      const corrected = blend(from, sample, Math.min(1, age / 80));
      const pose = {
        x: corrected.x + (advanced.x - sample.x),
        y: corrected.y + (advanced.y - sample.y),
        z: sample.z,
        angle: corrected.angle + (advanced.angle - sample.angle),
      };
      shown.current = pose;
      const ox = pose.x - cx,
        oy = pose.y - cy;
      g.fillStyle = '#081721';
      g.fillRect(0, 0, 520, 520);
      g.save();
      g.translate(260, 260);
      g.rotate(-pose.angle);
      g.translate(-ox * 8, oy * 8);
      const half = terrain.width / 2;
      g.drawImage(terrain, -half, -half);
      g.restore();
      g.save();
      g.translate(260, 260);
      g.fillStyle = '#209c99';
      for (const [x, y] of chart.hull) g.fillRect(x * 8 - 4, -y * 8 - 4, 8, 8);
      g.fillStyle = '#e0fffd';
      g.beginPath();
      g.moveTo(0, -14);
      g.lineTo(8, 9);
      g.lineTo(0, 5);
      g.lineTo(-8, 9);
      g.closePath();
      g.fill();
      g.restore();
      g.font = 'bold 12px monospace';
      g.fillStyle = '#b9e1ec';
      g.save();
      g.translate(27, 27);
      g.rotate(-pose.angle);
      g.fillText('↑', -4, -8);
      g.restore();
      g.fillText('N', 23, 31);
      for (const [x, y, name] of chart.marks) {
        const [dx, dy] = screenDelta(x - pose.x, y - pose.y, pose.angle);
        const px = dx * 8 + 260,
          py = dy * 8 + 260;
        if (px < 0 || px > 520 || py < 0 || py > 520) continue;
        g.strokeStyle = '#ffcb70';
        g.strokeRect(px - 5, py - 5, 10, 10);
        const text = name.slice(0, 26);
        const w = g.measureText(text).width;
        const tx = Math.max(6, Math.min(px + 9, 514 - w)),
          ty = Math.max(15, Math.min(py - 9, 512));
        g.fillStyle = '#081721de';
        g.fillRect(tx - 3, ty - 12, w + 6, 16);
        g.fillStyle = '#ffda91';
        g.fillText(text, tx, ty);
      }
      if (age < 80 || (moving && age < predictionMs))
        frame = requestAnimationFrame(draw);
    };
    draw(start);
    return () => cancelAnimationFrame(frame);
  }, [chart, cx, cy]);
  return (
    <canvas
      width={520}
      height={520}
      ref={canvas}
      style={{ width: '100%', maxHeight: '100%', objectFit: 'contain' }}
      aria-label="Nearby terrain, machinery and docking waypoints"
    />
  );
}

export function Helm({ helm }: { helm: NonNullable<Data['helm']> }) {
  const { act, data } = useBackend<Data, ShuttleControlActions>();
  const send = useRef(act);
  send.current = act;
  const [pressed, setPressed] = useState<string[]>([]);
  const [travel, setTravel] = useState(false);
  const chart = useMemo(() => chartData(helm.chart), [helm.chart]);
  const cutter = data.subtemplate === 'Cutter';
  const flying = data.shuttle_state === 'in_transit';
  const ownsKeys = !!helm.manual && !helm.occupied;
  const pilot = !!(flying && ownsKeys && chart);
  const reversible =
    !!helm.reversible && !!chart && chart.center[2] === chart.dock[2];
  const local = reversible && !travel;
  useEffect(() => {
    if (!flying) setTravel(false);
  }, [flying]);
  // Reserve controls during undocking too. The browser may receive a
  // non-cancelable key event, so preventDefault alone cannot own the keys.
  useEffect(() => {
    if (!ownsKeys) return;
    const codes = [...flightKeys.map((code) => code.charCodeAt(3)), 32];
    releaseHeldKeys();
    codes.forEach(acquireHotKey);
    focusWindow();
    return () => codes.forEach(releaseHotKey);
  }, [ownsKeys]);
  useEffect(() => {
    if (!pilot) return;
    const held = new Set<string>();
    let timer: number | undefined;
    function publish() {
      if (held.has('Space')) {
        send.current('helm_control', { command: 'brake' });
      } else {
        send.current('helm_axes', vector(held));
      }
    }
    function release() {
      window.clearInterval(timer);
      timer = undefined;
      if (!held.size) return;
      held.clear();
      setPressed([]);
      publish();
    }
    const off = listenForKeyEvents((key) => {
      const e = key.event;
      const code = key.code === 32 ? 'Space' : `Key${String.fromCharCode(key.code)}`;
      if (!flightKeys.some((k) => k === code) && key.code !== 32) return;
      const down = !key.isUp();
      if (down && (e.altKey || e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      if (e.repeat) return;
      if (held.has(code) === down) return;
      if (down) held.add(code);
      else held.delete(code);
      setPressed([...held]);
      publish();
      if (held.size && timer === undefined)
        timer = window.setInterval(publish, 200);
      if (!held.size) {
        window.clearInterval(timer);
        timer = undefined;
      }
    });
    window.addEventListener('blur', release);
    window.addEventListener('pagehide', release);
    document.addEventListener('visibilitychange', release);
    return () => {
      off();
      window.removeEventListener('blur', release);
      window.removeEventListener('pagehide', release);
      document.removeEventListener('visibilitychange', release);
      release();
    };
  }, [pilot]);
  const degrees = chart
    ? Math.round((chart.heading * 180) / Math.PI + 360) % 360
    : 0;
  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: 'minmax(0,1fr) 208px',
        gap: '10px',
        height: '100%',
      }}
    >
      <div style={{ alignSelf: 'center' }}>
        {chart ? (
          <Radar chart={chart} />
        ) : (
          cutter ? (
            <Section title="Preflight">
              <p>Build a detached deck in space with up to 256 connected tiles.</p>
              <p>
                Fit vector thrusters from the steel construction menu. Click a
                thruster to rotate the exhaust opposite the desired movement.
                Place sideways jets ahead of or behind this console to turn.
              </p>
              <p>
                Install a galaxy navigation console before launch to visit
                expedition stations. Hold Space to brake before jumping.
              </p>
            </Section>
          ) : (
            <div>Waiting for navigation data…</div>
          )
        )}
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            color: '#a7beca',
          }}
        >
          <span style={{ color: '#42d9ce' }}>■ Ship · forward ↑</span>
          <span>■ Structure</span>
          <span style={{ color: '#cbac7a' }}>■ Machinery</span>
          <span style={{ color: '#ffda91' }}>□ Waypoint</span>
        </div>
      </div>
      <div style={{ overflowY: 'auto' }}>
        <Section title="Helm">
          <div
            style={{
              color: chart?.blocked ? '#ffa96a' : '#68dfd0',
              marginBottom: 6,
            }}
          >
            {helm.occupied
              ? 'Helm occupied'
              : chart?.blocked
                ? 'Movement blocked'
                : pilot
                  ? 'Manual flight'
                  : flying
                    ? 'Docking guidance'
                    : data.can_launch
                      ? cutter ? 'Awaiting launch' : 'Docked'
                      : data.shuttle_status}
          </div>
          {chart && (
            <div style={{ fontFamily: 'monospace', lineHeight: '1.6' }}>
              {chart.center.join(' / ')}
              <br />
              HDG {degrees}° · {Math.hypot(...chart.velocity).toFixed(1)} t/s
              <br />
              Turn {((chart.spin * 180) / Math.PI).toFixed(1)}°/s
            </div>
          )}
        </Section>
        <Section title={cutter ? 'Local flight' : 'Berth'}>
          {flying && reversible ? (
            <>
              <Button fluid selected={local} onClick={() => setTravel(false)}>
                {helm.origin}
              </Button>
              <Button fluid selected={!local} onClick={() => setTravel(true)}>
                {helm.destination} · transfer
              </Button>
            </>
          ) : (
            <div>{flying ? helm.destination : helm.origin}</div>
          )}
          <Button
            fluid
            mt={1}
            color="good"
            disabled={flying ? !pilot : !data.can_launch}
            onClick={() =>
              flying
                ? act('helm_control', { command: cutter ? 'brake' : local ? 'return' : 'dock' })
                : act('helm_launch')
            }
          >
            {cutter ? (flying ? 'Dampen' : 'Launch') : flying ? 'Dock' : 'Undock'}
          </Button>
          {!cutter && <Button
            fluid
            color="bad"
            disabled={!data.can_force || !!helm.occupied}
            onClick={() => act('force')}
          >
            Force launch
          </Button>}
          {flying && (
            <Box>
              <Button disabled={!pilot} onClick={() => act('helm_control', { command: 'up' })}>Deck up</Button>
              <Button disabled={!pilot} onClick={() => act('helm_control', { command: 'down' })}>Deck down</Button>
            </Box>
          )}
          {cutter && flying && (
            <>
              <Button fluid disabled={!pilot} onClick={() => act('helm_control', { command: 'dock' })}>
                Lock alongside
              </Button>
              <Button fluid disabled={!pilot} onClick={() => act('helm_control', { command: 'return' })}>
                Release lock
              </Button>
            </>
          )}
        </Section>
        <Section title="Pilot controls">
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(3,1fr)',
              gap: 4,
            }}
          >
            {flightKeys.map((code, i) => (
              <div
                key={code}
                style={{
                  padding: '7px 0',
                  textAlign: 'center',
                  background: pressed.includes(code) ? '#147e80' : '#253b49',
                  color: 'white',
                }}
              >
                {code.slice(-1)} {['↶', '↑', '↷', '←', '↓', '→'][i]}
              </div>
            ))}
          </div>
          <div style={{ marginTop: 8 }}>
            Hold to thrust or turn. Release to coast. Hold Space to dampen.
          </div>
        </Section>
      </div>
    </div>
  );
}
