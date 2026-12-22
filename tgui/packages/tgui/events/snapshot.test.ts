import { expect, spyOn, test } from 'bun:test';
import { createStore } from 'jotai';
import { applyEmbeddedMessage, createEmbeddedBackend } from '../embedded';
import { latestCommandTimingAtom } from './latency';
import {
  acceptSnapshot,
  awaitSnapshot,
  cancelRecovery,
  commandNoticeAtom,
  commandResult,
  dispatchOptimistic,
  publishSnapshot,
  installSnapshotAtom,
  releaseCommands,
  staleGenerationAtom,
  trackCommand,
} from './snapshot';
import {
  backendStateAtom,
  configAtom,
  gameDataAtom,
  sharedAtom,
} from './store';
import type { Config } from './types';

test('command latency records a second frame only while the owner is current', () => {
  const owner = createStore();
  const callbacks: FrameRequestCallback[] = [];
  const raf = spyOn(globalThis, 'requestAnimationFrame').mockImplementation(
    (cb) => callbacks.push(cb),
  );
  try {
    const receipt = (request: number) => {
      trackCommand(owner, 4, request, () => {});
      commandResult(owner, {
        generation: 4,
        request,
        state: 'committed',
        revision: 0,
      });
    };
    receipt(31);
    expect(owner.get(latestCommandTimingAtom)).toBeNull();
    callbacks.shift()!(performance.now());
    expect(owner.get(latestCommandTimingAtom)).toBeNull();
    callbacks.shift()!(performance.now());
    const sample = owner.get(latestCommandTimingAtom)!;
    expect(sample.request).toBe(31);
    expect(sample.totalMs).toBeGreaterThanOrEqual(sample.receiptMs);
    receipt(32);
    callbacks.shift()!(performance.now());
    releaseCommands(owner);
    callbacks.shift()!(performance.now());
    expect(owner.get(latestCommandTimingAtom)).toBeNull();
  } finally {
    raf.mockRestore();
    releaseCommands(owner);
  }
});

function full(generation: number, revision: number) {
  return {
    generation,
    revision,
    config: {
      window: { generation },
      interface: { name: 'LateChoices' },
      title: 'Join Game',
    } as Config,
    data: { count: revision },
  };
}

test('one publication swaps identity, catalog, data and shared state together', () => {
  const store = createStore();
  store.set(installSnapshotAtom, {
    ...full(1, 1),
    static_data: { oldCatalog: 1 },
    shared: { private: '42' },
  });
  const states: unknown[] = [];
  store.sub(backendStateAtom, () => {
    const state = store.get(backendStateAtom);
    states.push([state.config.window.generation, state.data, state.shared]);
  });
  store.set(installSnapshotAtom, full(2, 1));
  expect(states).toEqual([[2, { count: 1 }, {}]]);
  expect(store.get(sharedAtom)).toEqual({});
});

test('out of order pushes request one resync without resetting the last visible data', () => {
  const sent: unknown[] = [];
  const backend = createEmbeddedBackend('status', (type, data) =>
    sent.push([type, data]),
  );
  const update = (payload: unknown) =>
    applyEmbeddedMessage(backend, 'update', payload);
  let observed = 0;
  backend.listeners.add(() => observed++);
  update(full(3, 1));
  update({ generation: 3, revision: 2, data: { count: 2 } });
  update({ generation: 3, revision: 4, data: { count: 4 } });
  update({ generation: 3, revision: 5, data: { count: 5 } });
  expect(sent).toEqual([['snapshot/resync', { generation: 3 }]]);
  expect(backend.store.get(gameDataAtom)).toEqual({ count: 2 });
  expect(backend.store.get(staleGenerationAtom)).toBe(3);
  update(full(3, 6));
  update(full(3, 6));
  update(full(3, 5));
  update(full(2, 99));
  update({ data: { old: 1 } });
  expect(backend.store.get(gameDataAtom)).toEqual({ count: 6 });
  expect(backend.store.get(staleGenerationAtom)).toBeUndefined();
  expect(observed).toBe(3);
  update(full(4, 1));
  update({ generation: 3, revision: 7, data: { stale: true } });
  expect(backend.store.get(configAtom).window.generation).toBe(4);
  expect(backend.store.get(gameDataAtom)).toEqual({ count: 1 });
});

test('a slim first publication and a mismatched full configuration cannot claim a window', () => {
  const store = createStore();
  const sent: number[] = [];
  const request = (generation: number) => sent.push(generation);
  expect(
    acceptSnapshot(store, { generation: 2, revision: 3 }, request),
  ).toBeFalse();
  expect(
    acceptSnapshot(store, { ...full(1, 4), generation: 2 }, request),
  ).toBeFalse();
  expect(sent).toEqual([2]);
  expect(acceptSnapshot(store, full(2, 4), request)).toBeTrue();
});

test('quiet windows recover missing first frames and gaps without replaying commands', () => {
  const owner = createStore();
  const sent: number[] = [];
  const request = (generation: number) => sent.push(generation);
  const scheduled: { callback: () => void; delay: number }[] = [];
  const timeout = spyOn(globalThis, 'setTimeout').mockImplementation(((
    callback: () => void,
    delay: number,
  ) => {
    scheduled.push({ callback, delay });
    return 0;
  }) as typeof setTimeout);
  try {
    awaitSnapshot(owner, 1, request);
    awaitSnapshot(owner, 1, request);
    expect(scheduled).toHaveLength(1);
    expect(scheduled[0].delay).toBe(2000);
    scheduled.shift()!.callback();
    expect(sent).toEqual([1]);
    expect(acceptSnapshot(owner, full(1, 1), request)).toBeTrue();
    scheduled.shift()!.callback();
    expect(sent).toEqual([1]);
    expect(
      acceptSnapshot(owner, { generation: 1, revision: 4 }, request),
    ).toBeFalse();
    scheduled.shift()!.callback();
    expect(sent).toEqual([1, 1, 1]);
    awaitSnapshot(owner, 2, request);
    scheduled.shift()!.callback();
    expect(acceptSnapshot(owner, full(1, 5), request)).toBeFalse();
    cancelRecovery(owner, 1);
    scheduled.shift()!.callback();
    expect(sent).toEqual([1, 1, 1, 2]);
    cancelRecovery(owner, 2);
    scheduled.shift()!.callback();
    expect(sent).toEqual([1, 1, 1, 2]);
    awaitSnapshot(owner, 3, request);
    for (const delay of [2000, 4000, 8000, 16000, 30000]) {
      const job = scheduled.shift()!;
      expect(job.delay).toBe(delay);
      job.callback();
    }
    expect(scheduled).toHaveLength(0);
  } finally {
    cancelRecovery(owner);
    timeout.mockRestore();
  }
});

test('a delayed result belongs to the original view and command only', () => {
  const owner = createStore();
  const reads: number[] = [];
  const refresh = (generation: number) => reads.push(generation);
  acceptSnapshot(owner, full(1, 1), refresh);
  trackCommand(owner, 1, 1, refresh);
  const response = { generation: 1, request: 1, revision: 1 };
  commandResult(owner, { ...response, state: 'waiting' });
  commandResult(owner, { ...response, state: 'refused' });
  expect(owner.get(commandNoticeAtom)).toContain('declined');
  commandResult(owner, { ...response, state: 'committed', revision: 3 });
  expect(reads).toEqual([]);
  acceptSnapshot(owner, full(2, 1), refresh);
  expect(owner.get(commandNoticeAtom)).toBeNull();
  trackCommand(owner, 2, 1, refresh);
  commandResult(owner, { ...response, state: 'refused' });
  expect(owner.get(commandNoticeAtom)).toBeNull();
  commandResult(owner, {
    ...response,
    generation: 2,
    revision: 2,
    state: 'committed',
  });
  expect(reads).toEqual([2]);
  acceptSnapshot(owner, full(2, 3), refresh);
  releaseCommands(owner);
});

test('a missing result requests a snapshot once and never retries input', () => {
  const owner = createStore();
  const reads: number[] = [];
  const refresh = (generation: number) => reads.push(generation);
  const scheduled: (() => void)[] = [];
  const timer = spyOn(globalThis, 'setTimeout').mockImplementation(((
    callback: () => void,
  ) => {
    scheduled.push(callback);
    return 0;
  }) as typeof setTimeout);
  const clock = spyOn(Date, 'now').mockReturnValue(0);
  try {
    acceptSnapshot(owner, full(1, 1), refresh);
    trackCommand(owner, 1, 1, refresh);
    trackCommand(owner, 1, 2, refresh);
    expect(scheduled).toHaveLength(1);
    clock.mockReturnValue(3200);
    scheduled.shift()!();
    expect(reads).toEqual([1]);
    expect(owner.get(commandNoticeAtom)).toContain('No confirmation');
    acceptSnapshot(owner, full(1, 2), refresh);
    releaseCommands(owner);
    for (const callback of scheduled) callback();
    expect(reads).toEqual([1]);
  } finally {
    clock.mockRestore();
    timer.mockRestore();
  }
});

test('setup retains consecutive sparse answers before rendering, isolated by slot and shell', () => {
  const owner = createStore();
  const answer = (
    revision: number,
    patch: Record<string, unknown>,
    generation = 1,
  ) => {
    const snapshot = full(generation, revision);
    snapshot.config.interface.name = 'PreferencesMenu';
    publishSnapshot(owner, {
      ...snapshot,
      data: { catalog_cache_key: 'slot A', structure_version: 1, ...patch },
    });
  };
  answer(1, {
    editor_data: { occupation: { job: 'Doctor' } },
    editor_static_patch: { occupation: { choices: ['Doctor'] } },
    editor_versions: { occupation: 1 },
    current_values: { color: 'red' },
    category_patch: { jobs: {} },
  });
  const first = owner.get(gameDataAtom);
  answer(2, {
    editor_data: { occupation: null, loadout: { items: ['hat'] } },
    current_values: { age: 33 },
  });
  expect(owner.get(gameDataAtom).editor_data).toEqual({
    occupation: { job: 'Doctor' },
    loadout: { items: ['hat'] },
  });
  expect(first.editor_data.loadout).toBeUndefined();
  answer(3, {
    editor_data: { occupation: {} },
    editor_versions: { occupation: 2 },
    current_values: { color: null },
    gone_categories: ['jobs'],
  });
  expect(owner.get(gameDataAtom).editor_data.occupation).toEqual({});
  expect(
    owner.get(gameDataAtom).editor_static_patch.occupation,
  ).toBeUndefined();
  expect(owner.get(gameDataAtom).category_patch.jobs).toBeUndefined();
  expect(owner.get(gameDataAtom).current_values).toEqual({
    age: 33,
    color: null,
  });
  answer(4, { catalog_cache_key: 'slot B' });
  expect(owner.get(gameDataAtom).editor_data).toBeUndefined();
  answer(5, { editor_data: { occupation: {} } });
  answer(1, {}, 2);
  expect(owner.get(gameDataAtom).editor_data).toBeUndefined();
});
test('optimistic commands settle independently on refusal or the first data after commit', () => {
  const owner = createStore();
  const completed: string[] = [];
  const start = full(1, 1);
  acceptSnapshot(owner, start, () => {});
  publishSnapshot(owner, start);
  for (const request of [1, 2, 3]) {
    dispatchOptimistic(
      (_action, payload) => {
        expect(JSON.stringify(payload)).toEqual('{}');
        if (request !== 3)
          trackCommand(owner, 1, request, () => {}, { ...payload });
      },
      'edit',
      {},
      (result) => completed.push(request + result),
    );
  }
  commandResult(owner, {
    generation: 1,
    request: 2,
    state: 'refused',
    revision: 1,
  });
  commandResult(owner, {
    generation: 1,
    request: 1,
    state: 'committed',
    revision: 1,
  });
  publishSnapshot(owner, { generation: 1, revision: 2 });
  expect(completed).toEqual(['3cancelled', '2refused']);
  publishSnapshot(owner, full(1, 3));
  expect(completed).toEqual(['3cancelled', '2refused', '1published']);
  releaseCommands(owner);
});
