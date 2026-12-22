/** How close (physical pixels) a dragged window's edge must come to a screen edge to stick to it. */
export const SNAP_DISTANCE = 14;

/**
 * Where a window dragged to `pos` rests: each axis sticks to the screen edge it is within SNAP_DISTANCE of,
 * so a window brought into a corner sticks to both of its edges. `origin` is the screen's top-left (a monitor left of or above the primary has
 * a negative one) and `screen` its size, in the same pixels as `pos`.
 */
export function snapToScreen(
  pos: [number, number],
  size: [number, number],
  screen: [number, number],
  distance = SNAP_DISTANCE,
  origin: [number, number] = [0, 0],
  /** Screen x lines (the right-hand panel's left edge) a window's right edge also sticks to, so it rests flush against them. */
  stops: readonly number[] = [],
  topStops: readonly number[] = [],
): [number, number] {
  const axis = (at: number, length: number, limit: number, from: number) => {
    if (Math.abs(at - from) <= distance) return from;
    const far = from + limit - length;
    return Math.abs(at - far) <= distance ? far : at;
  };
  let x = axis(pos[0], size[0], screen[0], origin[0]);
  // A stop wins over a screen edge only when it is nearer to where the window is.
  let best = Math.min(
    Math.abs(pos[0] - origin[0]),
    Math.abs(pos[0] - (origin[0] + screen[0] - size[0])),
  );
  for (const stop of stops) {
    const left = stop - size[0];
    const gap = Math.abs(pos[0] - left);
    if (gap <= distance && gap < best) {
      x = left;
      best = gap;
    }
  }
  let y = axis(pos[1], size[1], screen[1], origin[1]);
  let nearest = Math.min(
    Math.abs(pos[1] - origin[1]),
    Math.abs(pos[1] - (origin[1] + screen[1] - size[1])),
  );
  for (const stop of topStops) {
    const gap = Math.abs(stop - pos[1]);
    if (gap <= distance && gap < nearest) {
      y = stop;
      nearest = gap;
    }
  }
  return [x, y];
}
