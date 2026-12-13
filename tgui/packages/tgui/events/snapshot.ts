import { atom, type createStore } from 'jotai';
import {
  configAtom,
  gameDataAtom,
  gameStaticDataAtom,
  sharedAtom,
} from './store';
import type { Config } from './types';

type Store = ReturnType<typeof createStore>;

export type Snapshot = {
  generation?: number;
  revision?: number;
  config?: Partial<Config>;
  data?: Record<string, unknown>;
  static_data?: Record<string, unknown>;
  shared?: Record<string, string>;
};

// One cursor per browser store, including each independently docked window.
// Keep it through suspension so a delayed snapshot cannot reclaim the shell.
const cursorAtom = atom<{
  generation: number;
  revision: number;
  waiting: boolean;
  requestedAt?: number;
} | null>(null);

export function acceptSnapshot(
  store: Store,
  snapshot: Snapshot,
  refresh: (generation: number) => void,
): boolean {
  const { generation, revision, config } = snapshot;
  const current = store.get(cursorAtom);
  // Preview backends have no acquired DM window.
  if (generation === undefined && revision === undefined) return !current;
  if (
    generation === undefined ||
    revision === undefined ||
    !Number.isSafeInteger(generation) ||
    !Number.isSafeInteger(revision) ||
    generation < 1 ||
    revision < 1
  )
    return false;
  const full =
    config?.window?.generation === generation && !!config.interface?.name;
  if ((config?.window || config?.interface) && !full) return false;
  if (current && generation < current.generation) return false;
  const same = current?.generation === generation;
  if (same && revision <= current.revision) return false;
  // Slim pushes contain no interface identity. A gap may have skipped a
  // catalog or permission update. Retain the last complete view until resync.
  if (
    !full &&
    (!same || current.waiting || revision !== current.revision + 1)
  ) {
    // Retry on continuing traffic after a lost request. There is no timer
    // attached to the browser, so closing a window cancels recovery for free.
    const now = performance.now();
    if (!same || !current.waiting || now - (current.requestedAt ?? 0) >= 2000) {
      store.set(cursorAtom, {
        generation,
        revision,
        waiting: true,
        requestedAt: now,
      });
      refresh(generation);
    }
    return false;
  }
  store.set(cursorAtom, { generation, revision, waiting: false });
  return true;
}

// One transaction per accepted publication. A subscriber can never read
// new permissions or a new title paired with another character's records.
export const installSnapshotAtom = atom(
  null,
  (get, set, snapshot: Snapshot) => {
    const { config, data, static_data, shared } = snapshot;
    const previous = get(configAtom);
    const changed =
      !!config?.window &&
      (previous.window?.generation !== config.window.generation ||
        previous.interface?.name !== config.interface?.name);
    const next: Record<string, unknown> = {};
    if (shared) {
      for (const [key, value] of Object.entries(shared)) {
        next[key] = value === '' ? undefined : JSON.parse(value);
      }
    }
    if (config)
      set(configAtom, { ...(changed ? {} : previous), ...config } as Config);
    if (data || changed) set(gameDataAtom, { ...data });
    if (static_data || changed) set(gameStaticDataAtom, { ...static_data });
    if (shared || changed)
      set(sharedAtom, { ...(changed ? {} : get(sharedAtom)), ...next });
  },
);
