import { atom, type createStore } from 'jotai';
import { latestCommandTimingAtom, measureCommand } from './latency';
import {
  configAtom,
  gameDataAtom,
  gameStaticDataAtom,
  sharedAtom,
} from './store';
import { materializePublication } from './publication';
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
  if (!same) releaseCommands(store);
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
    if (config) {
      const nextConfig = { ...(changed ? {} : previous), ...config } as Config;
      // DM booleans arrive as 0/1. Normalize only the host capabilities,
      // preserving undefined when a preview supplied no such constraint.
      if (config.window) {
        nextConfig.window = { ...config.window };
        for (const key of ['closable', 'floatable', 'collapsible'] as const) {
          if (config.window[key] !== undefined)
            nextConfig.window[key] = !!config.window[key];
        }
      }
      set(configAtom, nextConfig);
    }
    if (data || changed)
      set(
        gameDataAtom,
        materializePublication(
          get(configAtom).interface?.name,
          changed ? {} : get(gameDataAtom),
          data ?? {},
        ),
      );
    if (static_data || changed) set(gameStaticDataAtom, { ...static_data });
    if (shared || changed)
      set(sharedAtom, { ...(changed ? {} : get(sharedAtom)), ...next });
  },
);

// The callback lives only in the browser. A synchronous dispatch that the
// transport declines to send must roll back just like a server refusal.
type Settlement = 'published' | 'cancelled' | 'refused' | 'expired';
export type Settle = (result: Settlement) => void;
// An enumerable symbol survives a middleware spread but is omitted by JSON.
const receipt = Symbol('ui receipt');
type Observed = { [receipt]?: { settle?: Settle } };
export function dispatchOptimistic(
  act: (action: string, payload: Record<string, unknown>) => void,
  action: string,
  payload: Record<string, unknown>,
  settle: Settle,
) {
  const pending: Observed = { [receipt]: { settle } };
  try {
    act(action, { ...payload, ...pending });
  } finally {
    pending[receipt]?.settle?.('cancelled');
  }
}
type Deadline = {
  until: number;
  started: number;
  settle?: Settle;
  after?: number;
};

// Keep no copy of the gameplay payload. A timeout
// requests a read-only view, even if the command may already have run.
type Commands = {
  generation: number;
  deadlines: Map<number, Deadline>;
  refresh: (generation: number) => void;
  timer?: ReturnType<typeof setTimeout>;
  noticeTimer?: ReturnType<typeof setTimeout>;
};
const commands = new WeakMap<Store, Commands>();
export const commandNoticeAtom = atom<string | null>(null);

export function releaseCommands(store: Store) {
  const batch = commands.get(store);
  if (!batch) return;
  commands.delete(store);
  for (const pending of batch.deadlines.values()) pending.settle?.('cancelled');
  batch.deadlines.clear();
  store.set(latestCommandTimingAtom, null);
  clearTimeout(batch.timer);
  clearTimeout(batch.noticeTimer);
  store.set(commandNoticeAtom, null);
}

function notice(store: Store, batch: Commands, text: string) {
  store.set(commandNoticeAtom, text);
  clearTimeout(batch.noticeTimer);
  batch.noticeTimer = setTimeout(() => {
    if (commands.get(store) === batch) store.set(commandNoticeAtom, null);
  }, 4000);
}

function recoverView(store: Store, batch: Commands) {
  const cursor = store.get(cursorAtom);
  if (!cursor || cursor.generation !== batch.generation || cursor.waiting)
    return;
  store.set(cursorAtom, { ...cursor, waiting: true });
  awaitSnapshot(store, batch.generation, batch.refresh);
  batch.refresh(batch.generation);
}

function scheduleCheck(store: Store, batch: Commands) {
  if (batch.timer !== undefined) return;
  let next = Infinity;
  for (const deadline of batch.deadlines.values())
    next = Math.min(next, deadline.until);
  if (!Number.isFinite(next)) return;
  batch.timer = setTimeout(
    () => {
      if (commands.get(store) !== batch) return;
      batch.timer = undefined;
      const now = Date.now();
      let lost = false;
      for (const [request, deadline] of batch.deadlines) {
        if (deadline.until <= now) {
          batch.deadlines.delete(request);
          deadline.settle?.('expired');
          lost = true;
        }
      }
      if (lost) {
        notice(
          store,
          batch,
          'No confirmation received. Check the latest values before retrying.',
        );
        recoverView(store, batch);
      }
      scheduleCheck(store, batch);
    },
    Math.max(0, next - Date.now()),
  );
}

export function trackCommand(
  store: Store,
  generation: number,
  request: number,
  refresh: (generation: number) => void,
  payload?: object,
) {
  let batch = commands.get(store);
  if (batch?.generation !== generation) {
    releaseCommands(store);
    batch = { generation, refresh, deadlines: new Map() };
    commands.set(store, batch);
  }
  // Bound memory even for sustained held controls during a disconnect.
  if (batch.deadlines.size >= 64) {
    const oldest = batch.deadlines.keys().next().value;
    if (oldest !== undefined) {
      const old = batch.deadlines.get(oldest);
      batch.deadlines.delete(oldest);
      old?.settle?.('expired');
    }
  }
  const observer = (payload as Observed | undefined)?.[receipt];
  const settle = observer?.settle;
  if (observer) observer.settle = undefined;
  batch.deadlines.set(request, {
    settle,
    until: Date.now() + 3000,
    started: performance.now(),
  });
  scheduleCheck(store, batch);
  return { __window_generation: generation, __window_request: request };
}

export function commandResult(store: Store, payload: unknown) {
  if (!payload || typeof payload !== 'object') return;
  const { generation, request, state, revision } = payload as Record<
    string,
    unknown
  >;
  const batch = commands.get(store);
  if (
    !batch ||
    generation !== batch.generation ||
    typeof request !== 'number' ||
    !batch.deadlines.has(request)
  )
    return;
  const pending = batch.deadlines.get(request)!;
  if (pending.after !== undefined) return;
  if (state === 'waiting') {
    // The server received this action and is awaiting e.g. a prompt.
    if (pending.until === Infinity) return;
    pending.until = Infinity;
  } else if (
    state === 'committed' ||
    state === 'cancelled' ||
    state === 'refused'
  ) {
    // DM issues the receipt before the coalesced UI push. Keep the optimistic
    // edit until that publication arrives, including when several edits share it.
    if (
      pending.settle &&
      state === 'committed' &&
      typeof revision === 'number' &&
      revision >= (store.get(cursorAtom)?.revision ?? 0)
    ) {
      pending.after = revision;
      pending.until = Date.now() + 3000;
      scheduleCheck(store, batch);
    } else {
      batch.deadlines.delete(request);
      pending.settle?.(state === 'committed' ? 'published' : state);
    }
    if (state === 'refused')
      notice(store, batch, 'Action declined by the server.');
  } else return;
  measureCommand(
    store,
    batch.generation,
    request,
    state,
    pending.started,
    () => commands.get(store) === batch,
  );
  // The result includes the latest revision already published by the
  // server. This also finds a lost final patch in an otherwise quiet view.
  if (
    typeof revision === 'number' &&
    revision > (store.get(cursorAtom)?.revision ?? 0)
  )
    recoverView(store, batch);
}

// Both column and floating windows install through this boundary.
export function publishSnapshot(store: Store, snapshot: Snapshot) {
  store.set(installSnapshotAtom, snapshot);
  const batch = commands.get(store);
  if (
    !batch ||
    batch.generation !== snapshot.generation ||
    !snapshot.data ||
    !snapshot.revision
  )
    return;
  for (const [id, pending] of batch.deadlines) {
    if (pending.after === undefined || snapshot.revision <= pending.after)
      continue;
    batch.deadlines.delete(id);
    pending.settle?.('published');
  }
}
