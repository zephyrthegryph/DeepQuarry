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
} | null>(null);

export const staleGenerationAtom = atom((get) => {
  const cursor = get(cursorAtom);
  return cursor?.waiting &&
    cursor.generation === get(configAtom).window?.generation
    ? cursor.generation
    : undefined;
});

// A quiet view cannot rely on the next change to repair a lost first
// publication or a missed resync. At most one short backoff chain per store.
// Only read requests are retried. Never replay an act, prompt or save.
const recovery = new WeakMap<
  Store,
  {
    generation: number;
    timer?: ReturnType<typeof setTimeout>;
  }
>();
const retryMs = [2000, 4000, 8000, 16000, 30000];

export function cancelRecovery(store: Store, generation?: number) {
  const job = recovery.get(store);
  if (!job || (generation !== undefined && job.generation !== generation))
    return;
  recovery.delete(store);
  clearTimeout(job.timer);
}

export function awaitSnapshot(
  store: Store,
  generation: number,
  refresh: (generation: number) => void,
) {
  if (!Number.isSafeInteger(generation) || generation < 1) return;
  const current = store.get(cursorAtom);
  if (current && current.generation > generation) return;
  if (
    current?.generation === generation &&
    !current.waiting &&
    !store.get(configAtom).opening
  )
    return;
  if ((recovery.get(store)?.generation ?? 0) >= generation) return;
  cancelRecovery(store);
  const job: { generation: number; timer?: ReturnType<typeof setTimeout> } = {
    generation,
  };
  recovery.set(store, job);
  const schedule = (attempt: number) => {
    job.timer = setTimeout(() => {
      // clearTimeout cannot withdraw callbacks already queued by the browser.
      if (recovery.get(store) !== job) return;
      if (attempt + 1 < retryMs.length) schedule(attempt + 1);
      else recovery.delete(store);
      refresh(generation);
    }, retryMs[attempt]);
  };
  schedule(0);
}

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
  const pending = recovery.get(store);
  if (pending && generation < pending.generation) return false;
  if (pending && generation > pending.generation) cancelRecovery(store);
  const same = current?.generation === generation;
  if (same && revision <= current.revision) return false;
  // Slim pushes contain no interface identity. A gap may have skipped a
  // catalog or permission update. Retain the last complete view until resync.
  if (
    !full &&
    (!same || current.waiting || revision !== current.revision + 1)
  ) {
    if (!same || !current.waiting || !recovery.has(store)) {
      store.set(cursorAtom, {
        generation,
        revision,
        waiting: true,
      });
      awaitSnapshot(store, generation, refresh);
      refresh(generation);
    }
    return false;
  }
  if (full && !config.opening) cancelRecovery(store, generation);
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
