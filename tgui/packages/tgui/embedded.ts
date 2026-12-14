/**
 * Embedded interfaces (doc/rewrite/proposals/window_system.md section 12):
 * one page (the right-hand column) hosts several tgui interfaces at once.
 * Each embedded window has its own jotai store and its own way to talk to
 * the server; `useBackend`, `useLocalState`, `useSharedState` and `act` read
 * them from this context, so an interface renders the same embedded as in its
 * own native window, with no change to the interface.
 */
import { createStore } from 'jotai';
import { createContext } from 'react';
import { installChunkPublicPath } from './chunkPublicPath';
import {
  acceptSnapshot,
  cancelRecovery,
  commandResult,
  installSnapshotAtom,
  releaseCommands,
  type Snapshot,
} from './events/snapshot';
import { configAtom, resetStore, suspendedAtom } from './events/store';
import type { Config } from './events/types';

type Store = ReturnType<typeof createStore>;

export type EmbeddedBackend = {
  /** The window id the server knows this interface by. */
  id: string;
  store: Store;
  /** Sends a message for this window (`act/<name>`, `setSharedState`, ...). */
  send: (type: string, payload?: Record<string, unknown>) => void;
  /** Every message the server sends this window, for interfaces with a protocol of their own (useWindowMessages). */
  listeners: Set<(type: string, payload: unknown) => void>;
};

/** Set inside an embedded window; null in a native tgui window. */
export const EmbeddedContext = createContext<EmbeddedBackend | null>(null);

let active: EmbeddedBackend | null = null;

/**
 * The embedded window the player last pressed: what helpers called outside
 * React (event handlers such as ComplexModal's modalOpen) act on. Null in a
 * native window, where the global store and channel are the only ones.
 */
export function activeEmbedded(): EmbeddedBackend | null {
  return active;
}

export function setActiveEmbedded(backend: EmbeddedBackend | null): void {
  active = backend;
}

/** A fresh backend for window `id`: nothing to show until its first update. */
export function createEmbeddedBackend(
  id: string,
  send: EmbeddedBackend['send'],
): EmbeddedBackend {
  const store = createStore();
  store.set(suspendedAtom, false);
  return { id, store, send, listeners: new Set() };
}

/** Detach a retired column document, including callbacks held outside React. */
export function disposeEmbeddedBackend(backend: EmbeddedBackend) {
  if (active === backend) active = null;
  cancelRecovery(backend.store);
  releaseCommands(backend.store);
  backend.listeners.clear();
  backend.store.set(suspendedAtom, Date.now());
  resetStore(backend.store);
  backend.store.set(configAtom, {} as Config);
}

// Use the native snapshot contract for every column window. A stale
// publication cannot update the store or reach interface-specific listeners.
export function applyEmbeddedMessage(
  backend: EmbeddedBackend,
  type: string,
  payload: unknown,
): void {
  if (type === 'command/result') commandResult(backend.store, payload);
  if (type === 'update' && payload && typeof payload === 'object') {
    const snapshot = payload as Snapshot;
    const { store } = backend;
    if (
      !acceptSnapshot(store, snapshot, (generation) =>
        backend.send('snapshot/resync', { generation }),
      )
    )
      return;
    installChunkPublicPath(snapshot.config?.chunk_base_url);
    store.set(installSnapshotAtom, snapshot);
  }
  for (const listener of backend.listeners) {
    listener(type, payload);
  }
}
