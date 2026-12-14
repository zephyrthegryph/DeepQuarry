import { expect, it, spyOn } from 'bun:test';
import { createStore } from 'jotai';
import { latestOpenTimingAtom, measureOpen, pageTime } from '../latency';
import { acceptSnapshot, installSnapshotAtom } from '../snapshot';
import {
  configAtom,
  gameDataAtom,
  gameStaticDataAtom,
  sharedAtom,
  store,
  suspendedAtom,
  suspendingAtom,
} from '../store';
import type { Config } from '../types';
import { openShell, reserveShell } from './navigation';
import { disposeDocument, suspend, suspendStart } from './suspense';
import { update } from './update';

it('opens an offered shell without world data, accepts revision one and retires delayed replies', () => {
  const saved = store.get(configAtom);
  const hidden = store.get(suspendedAtom);
  const id = Byond.windowId;
  const change = (name: string) => Object.assign(Byond, { windowId: name });
  const send = spyOn(Byond, 'sendMessage').mockImplementation(() => {});
  const winset = spyOn(Byond, 'winset').mockImplementation(() => {});
  try {
    change('tgui-window-2');
    store.set(configAtom, {} as Config);
    store.set(suspendedAtom, Date.now());
    store.set(gameDataAtom, { oldCharacter: 1 });
    store.set(gameStaticDataAtom, { oldCatalog: 1 });
    store.set(sharedAtom, { private: 1 });
    openShell('late_join');
    expect(store.get(suspendedAtom)).toBeTruthy();
    // The cold inline offer arrives before the queued server standby.
    Byond.lobbyShell = { generation: 1, layout: 'standard', scale: 1 };
    openShell('character_setup');
    expect(store.get(suspendedAtom)).toBeTruthy();
    const callbacks: FrameRequestCallback[] = [];
    const raf = spyOn(globalThis, 'requestAnimationFrame').mockImplementation(
      (cb) => callbacks.push(cb),
    );
    try {
      openShell({ route: 'late_join', request: 7, started: pageTime() - 25 });
      measureOpen(2);
      expect(store.get(latestOpenTimingAtom)).toBeNull();
      measureOpen(1);
      callbacks.shift()!(performance.now());
      expect(store.get(latestOpenTimingAtom)).toBeNull();
      callbacks.shift()!(performance.now());
      expect(store.get(latestOpenTimingAtom)?.request).toBe(7);
      expect(store.get(latestOpenTimingAtom)?.receiptMs).toBeGreaterThanOrEqual(
        25,
      );
    } finally {
      raf.mockRestore();
    }
    expect(store.get(suspendedAtom)).toBeFalse();
    expect(Byond.lobbyShell).toBeUndefined();
    expect(store.get(gameDataAtom)).toEqual({});
    expect(store.get(gameStaticDataAtom)).toEqual({});
    expect(store.get(sharedAtom)).toEqual({});
    const config = store.get(configAtom);
    expect(config.opening).toBe(1);
    expect(config.status).toBe(2);
    expect(config.interface.name).toBe('LateChoices');
    expect(send.mock.calls.length).toBe(0);
    const snapshot = {
      config: { ...config, opening: 0 },
      generation: 1,
      revision: 1,
      data: { jobs: ['Doctor'] },
    } as unknown as Parameters<typeof update>[0];
    // The cursor belongs to one document. Exercise it in an isolated store,
    // as the process-wide test store also serves unversioned fixture pages.
    const documentStore = createStore();
    documentStore.set(installSnapshotAtom, { config });
    expect(acceptSnapshot(documentStore, snapshot, () => {})).toBeTrue();
    store.set(installSnapshotAtom, snapshot);
    expect(store.get(gameDataAtom)).toEqual({ jobs: ['Doctor'] });
    openShell('late_join');
    expect(store.get(gameDataAtom)).toEqual({ jobs: ['Doctor'] });
    suspend({ generation: 1 });
    expect(store.get(configAtom).client).toBeUndefined();
    expect(store.get(gameDataAtom)).toEqual({});
    reserveShell({ generation: 1, layout: 'standard', scale: 1 });
    openShell('late_join');
    expect(store.get(suspendedAtom)).toBeTruthy();
    change('tgui-window-1');
    reserveShell({ generation: 2, layout: 'standard', scale: 1 });
    openShell('character_setup');
    const editor = store.get(configAtom);
    expect(editor.window.size).toEqual([1500, 900]);
    suspendStart();
    const delayed = { ...snapshot, config: editor, generation: 2 };
    update(delayed);
    expect(store.get(gameDataAtom)).toEqual({});
    suspend({ generation: 2 });
    update(delayed);
    expect(store.get(suspendedAtom)).toBeTruthy();
    reserveShell({ generation: 3, layout: 'standard', scale: 1 });
    openShell('game_options');
    expect(store.get(configAtom).window.size).toEqual([560, 520]);
    suspend({ generation: 3 });
    reserveShell({ generation: 4, layout: 'standard', scale: 1 });
    suspend({ generation: 4 });
    // A delayed or duplicated standby must not bring back a refused frame.
    reserveShell({ generation: 4, layout: 'standard', scale: 1 });
    openShell('character_setup');
    expect(store.get(suspendedAtom)).toBeTruthy();
    reserveShell({ generation: 5, layout: 'standard', scale: 1 });
    openShell('character_setup');
    expect(store.get(configAtom).window.generation).toBe(5);
    suspend({ generation: 5 });
  } finally {
    store.set(configAtom, saved);
    store.set(suspendedAtom, hidden);
    change(id);
    winset.mockRestore();
    send.mockRestore();
  }
});

it('can repeatedly close and reopen reserved documents with all world replies withheld', () => {
  const saved = store.get(configAtom);
  const hidden = store.get(suspendedAtom);
  const id = Byond.windowId;
  const send = spyOn(Byond, 'sendMessage').mockImplementation(() => {});
  const winset = spyOn(Byond, 'winset').mockImplementation(() => {});
  try {
    for (const route of [
      'late_join',
      'character_setup',
      'game_options',
    ] as const) {
      const jobs = route === 'late_join';
      const name = jobs ? 'LateChoices' : 'PreferencesMenu';
      Object.assign(Byond, {
        windowId: jobs ? 'tgui-window-2' : 'tgui-window-1',
      });
      disposeDocument();
      Byond.lobbyShell = { generation: 1, layout: 'standard', scale: 1 };
      const started = pageTime();
      send.mockClear();
      const elapsed: number[] = [];
      for (let generation = 1; generation <= 31; generation++) {
        const intent = { route, request: generation, started };
        const before = performance.now();
        openShell(intent);
        elapsed.push(performance.now() - before);
        const config = store.get(configAtom);
        expect(config.interface.name).toBe(name);
        expect(config.window.generation).toBe(generation);
        expect(config.opening).toBe(1);
        expect(store.get(suspendedAtom)).toBeFalse();
        expect(store.get(suspendingAtom)).toBeFalse();
        expect(store.get(gameDataAtom)).toEqual({});
        store.set(gameDataAtom, { private: generation });
        suspendStart();
        expect(store.get(configAtom).client).toBeUndefined();
        expect(store.get(gameDataAtom)).toEqual({});
        openShell(intent);
        expect(store.get(suspendedAtom)).toBeTruthy();
      }
      const cold = elapsed.shift()!;
      elapsed.sort((a, b) => a - b);
      console.info('Local lobby handler ms', route, { cold, p95: elapsed[28] });
      const calls: readonly (readonly unknown[])[] = send.mock.calls;
      expect(calls.length).toBe(31);
      for (let generation = 1; generation <= 31; generation++) {
        expect(calls[generation - 1]).toEqual(['suspend', { generation }]);
        suspend({ generation });
        reserveShell({ generation, layout: 'standard', scale: 1 });
      }
      expect(store.get(suspendingAtom)).toBeFalse();
      openShell({ route, request: 32, started });
      expect(store.get(suspendedAtom)).toBeTruthy();
      reserveShell({ generation: 32, layout: 'standard', scale: 1 });
      openShell({ route, request: 33, started });
      expect(store.get(configAtom).window.generation).toBe(32);
      // Body transfer retires the live view and any still-idle offer.
      store.set(sharedAtom, { priorBody: 1 });
      suspend({ generation: 32 });
      reserveShell({ generation: 33, layout: 'standard', scale: 1 });
      suspend({ generation: 33 });
      openShell({ route, request: 34, started });
      expect(store.get(suspendedAtom)).toBeTruthy();
      expect(store.get(sharedAtom)).toEqual({});
      // Reconnecting needs a fresh document and can restart at generation 1.
      disposeDocument();
      openShell({ route, request: 35, started });
      expect(store.get(suspendedAtom)).toBeTruthy();
      Byond.lobbyShell = { generation: 1, layout: 'standard', scale: 1 };
      openShell({ route, request: 1, started: pageTime() });
      expect(store.get(configAtom).window.generation).toBe(1);
      expect(store.get(gameDataAtom)).toEqual({});
    }
  } finally {
    disposeDocument();
    store.set(configAtom, saved);
    store.set(suspendedAtom, hidden);
    Object.assign(Byond, { windowId: id });
    winset.mockRestore();
    send.mockRestore();
  }
});
