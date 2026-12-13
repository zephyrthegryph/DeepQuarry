import { expect, test } from 'bun:test';
import { createStore } from 'jotai';
import { applyEmbeddedMessage, createEmbeddedBackend } from '../embedded';
import { acceptSnapshot, installSnapshotAtom } from './snapshot';
import {
  backendStateAtom,
  configAtom,
  gameDataAtom,
  sharedAtom,
} from './store';
import type { Config } from './types';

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
  update(full(3, 6));
  update(full(3, 6));
  update(full(3, 5));
  update(full(2, 99));
  update({ data: { old: 1 } });
  expect(backend.store.get(gameDataAtom)).toEqual({ count: 6 });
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
