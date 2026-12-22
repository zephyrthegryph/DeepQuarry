import { storage } from 'common/storage';
import type { Point } from './drag';
import { RESTORE_FLOOR } from './layouts/fitWindow';
import { createLogger } from './logging';

const logger = createLogger('window-geometry');

export type StoredWindowGeometry = {
  pos: Point;
  size?: Point;
  /** The player resized this window: its size is theirs, and auto-fit (layouts/fitWindow.ts) leaves it alone. */
  sized?: boolean;
  /** The pixel density the geometry was saved at: physical px of another density mean something else now. */
  dpr?: number;
};

// The client saves physical pixels. Restore the logical footprint at the current
// density, then clamp it to the current monitor only for display.
export function usableStoredGeometry(
  stored: StoredWindowGeometry | null | undefined,
  dpr: number,
): StoredWindowGeometry | null {
  const pair = (point: unknown): point is Point =>
    Array.isArray(point) && point.length === 2 && point.every(Number.isFinite);
  if (!stored || !pair(stored.pos)) return null;
  const source = stored.dpr ?? dpr;
  if (!Number.isFinite(source) || source <= 0) return null;
  const convert = ([x, y]: Point): Point => [
    Math.round((x * dpr) / source),
    Math.round((y * dpr) / source),
  ];
  const pos = convert(stored.pos);
  if (!pair(pos)) return null;
  const size =
    stored.sized && pair(stored.size) ? convert(stored.size) : undefined;
  const sized =
    pair(size) &&
    size[0] >= RESTORE_FLOOR[0] * dpr &&
    size[1] >= RESTORE_FLOOR[1] * dpr;
  return { pos, size: sized ? size : undefined, sized, dpr };
}

type Frame = StoredWindowGeometry | null;

/** Coalesce reads for one opening, never cache a miss for the lifetime of a
 * pooled browser. A drag or reset wins over a read already in flight. */
export class WindowGeometryStore {
  private reads = new Map<string, Promise<Frame>>();
  private latest = new Map<string, Frame>();
  private writes = new Map<string, Promise<void>>();
  constructor(private channel?: BroadcastChannel) {
    if (channel)
      channel.onmessage = ({ data }) => {
        if (typeof data?.key === 'string') this.accept(data.key, data.frame);
      };
  }

  private accept(key: string, frame: Frame) {
    this.latest.set(key, frame);
    this.reads.delete(key);
  }

  current(key: string, dpr: number) {
    return usableStoredGeometry(this.latest.get(key), dpr);
  }

  // A pooled menu can reuse a confirmed read while the channel keeps it
  // synchronized. A cold read, timeout or browser without a channel must wait.
  synchronized(key: string) {
    return !!this.channel && this.latest.has(key);
  }

  prepare(key: string): Promise<Frame> {
    const pending = this.reads.get(key);
    if (pending) return pending;
    if (this.writes.has(key))
      return Promise.resolve(this.latest.get(key) ?? null);
    let timer: ReturnType<typeof setTimeout>;
    const deadline = new Promise<undefined>((resolve) => {
      timer = setTimeout(() => resolve(undefined), 1000);
    });
    const query = storage
      .get(key)
      .then((value) => value ?? null)
      .catch((error) => {
        logger.warn('Failed to read saved window geometry', error);
        return undefined;
      });
    const request = Promise.race([query, deadline])
      .then((value) => {
        if (this.reads.get(key) === request && value !== undefined)
          this.latest.set(key, value);
        return this.latest.get(key) ?? null;
      })
      .finally(() => {
        clearTimeout(timer);
        if (this.reads.get(key) === request) this.reads.delete(key);
      });
    this.reads.set(key, request);
    return request;
  }

  save(key: string, frame: Frame): Promise<void> {
    this.accept(key, frame);
    this.channel?.postMessage({ key, frame });
    const write = (this.writes.get(key) ?? Promise.resolve())
      .then(() => (frame ? storage.set(key, frame) : storage.remove(key)))
      .catch((error) => logger.warn('Failed to persist window geometry', error))
      .finally(() => {
        if (this.writes.get(key) === write) this.writes.delete(key);
      });
    this.writes.set(key, write);
    return write;
  }
}
