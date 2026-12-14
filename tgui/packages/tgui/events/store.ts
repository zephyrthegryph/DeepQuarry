import { atom, createStore } from 'jotai';
import type { Config } from './types';

export const chunkingAtom = atom<Record<string, any>>({});
export const configAtom = atom<Config>({} as Config);
export const debugLayoutAtom = atom(false);
export const gameDataAtom = atom<Record<string, any>>({});
export const gameStaticDataAtom = atom<Record<string, any>>({});
export const kitchenSinkAtom = atom(false);
export const sharedAtom = atom<Record<string, any>>({});
export const suspendedAtom = atom<number | false>(Date.now()); // Start as suspended
export const suspendingAtom = atom(false);

export const backendStateAtom = atom((get) => ({
  config: get(configAtom),
  // Dynamic data wins over static data on a shared key: it is the fresher
  // value (static data resends only on open, ready or a full update).
  data: {
    ...get(gameStaticDataAtom),
    ...get(gameDataAtom),
  },
  debug: {
    debugLayout: get(debugLayoutAtom),
    kitchenSink: get(kitchenSinkAtom),
  },
  outgoingPayloadQueues: get(chunkingAtom),
  shared: get(sharedAtom),
  staticData: get(gameStaticDataAtom),
  suspended: get(suspendedAtom),
  suspending: get(suspendingAtom),
}));

export const store = createStore();

export function resetStore(owner = store) {
  owner.set(chunkingAtom, {});
  owner.set(gameDataAtom, {});
  owner.set(gameStaticDataAtom, {});
  owner.set(sharedAtom, {});
}
