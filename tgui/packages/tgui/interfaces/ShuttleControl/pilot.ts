export const flightKeys = [
  'KeyQ',
  'KeyW',
  'KeyE',
  'KeyA',
  'KeyS',
  'KeyD',
] as const;

export function vector(held: Set<string>) {
  const down = (key: string) => Number(held.has('Key' + key));
  return {
    lateral: down('D') - down('A'),
    forward: down('W') - down('S'),
    turn: down('E') - down('Q'),
  };
}

export type Chart = {
  center: [number, number, number];
  offset: [number, number];
  heading: number;
  spin: number;
  blocked: boolean;
  velocity: [number, number];
  width: number;
  cells: string;
  hull: [number, number][];
  marks: [number, number, string][];
  dock: [number, number, number];
};

export function chartData(raw: string | null): Chart | null {
  if (!raw) return null;
  try {
    const c = JSON.parse(raw);
    return Number.isInteger(c?.width) &&
      c.width >= 65 &&
      c.width <= 255 &&
      c.width % 2 === 1 &&
      typeof c.cells === 'string' &&
      c.cells.length === c.width * c.width &&
      Array.isArray(c.center) &&
      c.center.length === 3 &&
      Array.isArray(c.offset) &&
      c.offset.length === 2 &&
      Array.isArray(c.velocity) &&
      c.velocity.length === 2 &&
      Array.isArray(c.dock) &&
      c.dock.length === 3 &&
      [...c.center, ...c.offset, ...c.velocity, c.heading, c.spin].every(
        Number.isFinite,
      ) &&
      Array.isArray(c.hull) &&
      Array.isArray(c.marks)
      ? c
      : null;
  } catch {
    return null;
  }
}

export type Pose = { x: number; y: number; z: number; angle: number };
// Match the clockwise local-to-world rotation used by flight.rs, then invert Y for canvas.
export function screenDelta(dx: number, dy: number, heading: number) {
  const c = Math.cos(heading),
    s = Math.sin(heading);
  return [dx * c - dy * s, -dx * s - dy * c];
}

// Extrapolate at most one instrument interval plus a little network jitter.
// A blocked hull and a lost feed must never keep drifting across the chart.
export const predictionMs = 320;
export function predict(chart: Chart, ageMs: number): Pose {
  const dt = chart.blocked
    ? 0
    : Math.min(predictionMs, Math.max(0, ageMs)) / 1000;
  return {
    x: chart.center[0] + chart.offset[0] + chart.velocity[0] * dt,
    y: chart.center[1] + chart.offset[1] + chart.velocity[1] * dt,
    z: chart.center[2],
    angle: chart.heading + chart.spin * dt,
  };
}

export function blend(from: Pose, to: Pose, t: number): Pose {
  if (
    from.z !== to.z ||
    t >= 1 ||
    Math.hypot(from.x - to.x, from.y - to.y) > 12
  )
    return to;
  const delta = to.angle - from.angle;
  return {
    x: from.x + (to.x - from.x) * t,
    y: from.y + (to.y - from.y) * t,
    z: to.z,
    angle: from.angle + Math.atan2(Math.sin(delta), Math.cos(delta)) * t,
  };
}
