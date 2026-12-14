import { atom, type createStore } from 'jotai';
import { profileTransition } from '../profiling/transitions';
import { configAtom, store, suspendedAtom, suspendingAtom } from './store';

type Store = ReturnType<typeof createStore>;

type WindowTiming = {
  generation: number;
  request: number;
  state: string;
  receiptMs: number;
  frameMs: number;
  totalMs: number;
};

// Keep only the last numeric result per store. No gameplay payload, title,
// character data or action arguments are retained by the instrumentation.
export const latestCommandTimingAtom = atom<WindowTiming | null>(null);
export const latestOpenTimingAtom = atom<WindowTiming | null>(null);

function record(
  owner: Store,
  kind: 'command' | 'open',
  generation: number,
  request: number,
  state: string,
  receiptMs: number,
  current: () => boolean,
) {
  if (typeof requestAnimationFrame !== 'function') return;
  const received = performance.now();
  // The first callback is before paint. The second is a presentation
  // opportunity, not a claim that Dream Seeker displayed the frame.
  requestAnimationFrame(() => {
    if (!current()) return;
    requestAnimationFrame(() => {
      if (!current()) return;
      const frameMs = performance.now() - received;
      const sample = {
        generation,
        request,
        state,
        receiptMs,
        frameMs,
        totalMs: receiptMs + frameMs,
      };
      owner.set(
        kind === 'command' ? latestCommandTimingAtom : latestOpenTimingAtom,
        sample,
      );
      const config = owner.get(configAtom);
      if (config.client?.profiling) {
        profileTransition(
          `${kind}-frame`,
          { ...sample, interface: config.interface?.name },
          true,
        );
      }
    });
  });
}

export function measureCommand(
  owner: Store,
  generation: number,
  request: number,
  state: string,
  started: number,
  current: () => boolean,
) {
  record(
    owner,
    'command',
    generation,
    request,
    state,
    performance.now() - started,
    current,
  );
}

// Each browser document has a different performance origin. Align just the
// cross-document click with the shared epoch, then use local monotonic time.
export function pageTime() {
  return Number.isFinite(performance.timeOrigin)
    ? Math.round(performance.timeOrigin + performance.now())
    : Date.now();
}

export type NavigationStamp = { request: number; started: number };
let opening: (NavigationStamp & { generation: number }) | undefined;

export function trackOpen(generation: number, stamp: NavigationStamp) {
  if (
    !Number.isSafeInteger(stamp.request) ||
    stamp.request < 1 ||
    !Number.isSafeInteger(stamp.started) ||
    stamp.started < 1
  )
    return;
  opening = { ...stamp, generation };
}

export function measureOpen(generation?: number) {
  if (!opening || opening.generation !== generation) return;
  const { request, started } = opening;
  opening = undefined;
  record(
    store,
    'open',
    generation,
    request,
    'revealed',
    Math.max(0, pageTime() - started),
    () =>
      store.get(configAtom).window?.generation === generation &&
      !store.get(suspendedAtom) &&
      !store.get(suspendingAtom),
  );
}

export function retireTiming(generation?: number) {
  if (generation === undefined || (opening && opening.generation <= generation))
    opening = undefined;
  store.set(latestOpenTimingAtom, null);
}
