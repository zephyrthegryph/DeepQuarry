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
  cells: string;
  hull: [number, number][];
  marks: [number, number, string][];
  dock: [number, number, number];
};

export function chartData(raw: string | null): Chart | null {
  if (!raw) return null;
  try {
    const c = JSON.parse(raw);
    return c?.cells?.length === 65 * 65 &&
      Array.isArray(c.hull) &&
      Array.isArray(c.marks)
      ? c
      : null;
  } catch {
    return null;
  }
}

export type Pose = { x: number; y: number; z: number; angle: number };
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
