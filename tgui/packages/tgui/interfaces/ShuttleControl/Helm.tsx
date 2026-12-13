import { useEffect, useMemo, useRef, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { focusWindow } from 'tgui/focus';
import { listenForKeyEvents } from 'tgui/hotkeys';
import { Button, Section } from 'tgui-core/components';
import type { ShuttleControlActions } from '../generated/ShuttleControl';
import {
  blend,
  type Pose,
  type Chart,
  chartData,
  flightKeys,
  vector,
} from './pilot';
import type { Data } from './types';

function Radar({ chart }: { chart: Chart }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef<Pose | null>(null);
  const last = useRef(0);
  useEffect(() => {
    const g = canvas.current?.getContext('2d');
    if (!g) return;
    const [cx, cy, z] = chart.center;
    const target = {
      x: cx + chart.offset[0],
      y: cy + chart.offset[1],
      z,
      angle: chart.heading,
    };
    const start = performance.now();
    const from = shown.current ?? target;
    const duration = Math.max(25, Math.min(240, start - last.current));
    last.current = start;
    let frame = 0;
    const draw = (now: number) => {
      const t = Math.min(1, Math.max(0, (now - start) / duration));
      const pose = blend(from, target, t);
      shown.current = pose;
      const ox = pose.x - cx,
        oy = pose.y - cy;
      g.fillStyle = '#081721';
      g.fillRect(0, 0, 520, 520);
      g.save();
      g.translate(260 - ox * 8, 260 + oy * 8);
      for (let i = 0; i < chart.cells.length; i++) {
        const mark = chart.cells[i];
        const x = (i % 65) - 32,
          y = Math.floor(i / 65) - 32;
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
      g.save();
      g.translate(260, 260);
      g.rotate(pose.angle);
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
      g.fillText('N ↑', 12, 20);
      for (const [x, y, name] of chart.marks) {
        const px = (x - cx - ox) * 8 + 260,
          py = (cy + oy - y) * 8 + 260;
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
      if (t < 1 && from !== target) frame = requestAnimationFrame(draw);
    };
    draw(start);
    return () => cancelAnimationFrame(frame);
  }, [chart]);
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
  const flying = data.shuttle_state === 'in_transit';
  const pilot = !!(flying && helm.manual && !helm.occupied && chart);
  const reversible =
    !!helm.reversible && !!chart && chart.center[2] === chart.dock[2];
  const local = reversible && !travel;
  useEffect(() => {
    if (!flying) setTravel(false);
  }, [flying]);
  useEffect(() => {
    if (!pilot) return;
    const held = new Set<string>();
    let timer: number | undefined;
    function publish() {
      send.current('helm_axes', vector(held));
    }
    function release() {
      window.clearInterval(timer);
      timer = undefined;
      if (!held.size) return;
      held.clear();
      setPressed([]);
      publish();
    }
    focusWindow();
    const off = listenForKeyEvents((key) => {
      const e = key.event;
      const code = 'Key' + String.fromCharCode(key.code);
      if (!flightKeys.some((k) => k === code) && key.code !== 32) return;
      const down = !key.isUp();
      if (down && (e.altKey || e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      if (e.repeat) return;
      if (key.code === 32) {
        if (down) {
          release();
          send.current('helm_control', { command: 'brake' });
        }
        return;
      }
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
          <div>Waiting for navigation data…</div>
        )}
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            color: '#a7beca',
          }}
        >
          <span style={{ color: '#42d9ce' }}>■ Ship</span>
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
                      ? 'Docked'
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
        <Section title="Berth">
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
                ? act('helm_control', { command: local ? 'return' : 'dock' })
                : act('helm_launch')
            }
          >
            {flying ? 'Dock' : 'Undock'}
          </Button>
          <Button
            fluid
            color="bad"
            disabled={!data.can_force || !!helm.occupied}
            onClick={() => act('force')}
          >
            Force launch
          </Button>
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
            Hold to thrust or turn. Release to coast. Space brakes.
          </div>
        </Section>
      </div>
    </div>
  );
}
