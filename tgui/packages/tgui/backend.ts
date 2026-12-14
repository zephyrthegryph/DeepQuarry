import { createContext, useContext, useEffect, useRef } from 'react';
import { EmbeddedContext } from './embedded';
import { sendAct } from './events/act';
import { backendStateAtom, sharedAtom, store } from './events/store';
import type { BackendState, TypedAct } from './events/types';

/** Override command handling within a form without changing its surface or store. */
export const ActionContext = createContext<typeof sendAct | null>(null);

// One dispatcher per browser bridge. A replaced bridge has its own handlers
// even when the same JS module remains mounted through the transition.
const nativeListeners = new WeakMap<
  typeof Byond.subscribe,
  Set<(type: string, payload: unknown) => void>
>();

/**
 * Reactive backend state hook. Please use a type to define what the data is
 * intended to be, e.g.:
 *
 * ```ts
 * type Data = {
 *  username: string;
 * };
 *
 * const { data } = useBackend<Data>();
 *
 * console.log(data.username); // You'll get type safety here
 * ```
 *
 * Pass the window's generated actions type second to check act() against the DM ops:
 * `useBackend<Data, APCActions>()` (import type { APCActions } from './generated/APC').
 */
export function useBackend<
  TData extends Record<string, unknown>,
  TActions = undefined,
>(): BackendState<TData, TActions> {
  // Embedded in the right-hand column's page: this window's own store and channel (embedded.ts).
  const embedded = useContext(EmbeddedContext);
  const state = (embedded?.store ?? store).get(backendStateAtom);

  const override = useContext(ActionContext);
  const act: typeof sendAct = embedded
    ? (action: string, payload: Record<string, unknown> = {}) =>
        embedded.send(`act/${action}`, payload)
    : sendAct;
  return {
    act: (override ?? act) as TypedAct<TActions>,
    ...state,
    data: state.data as TData,
  };
}

/**
 * A tuple that contains the state and a setter function for it.
 */
type StateWithSetter<T> = [T, (nextState: T) => void];

/**
 * Allocates state in the Jotai store without sharing it with other clients.
 *
 * Use it when you want to have a stateful variable in your component
 * that persists between renders, but will be forgotten after you close
 * the UI.
 *
 * It is a lot more performant than `setSharedState`.
 *
 * @param key Key which uniquely identifies this state in Zustand store.
 * @param initialState Initializes your global variable with this value.
 * @deprecated Use useState and useEffect when you can. Pass the state as a prop.
 */
export const useLocalState = <TState>(
  key: string,
  initialState: TState,
): StateWithSetter<TState> => {
  const owner = useContext(EmbeddedContext)?.store ?? store;
  const sharedStates = owner.get(sharedAtom);
  const sharedState = key in sharedStates ? sharedStates[key] : initialState;

  return [
    sharedState,
    (nextState) => {
      owner.set(sharedAtom, (prev) => ({
        ...prev,
        [key]: nextState,
      }));
    },
  ];
};

/**
 * Allocates state on Jotai store, and **shares** it with other clients
 * in the game.
 *
 * Use it when you want to have a stateful variable in your component
 * that persists not only between renders, but also gets pushed to other
 * clients that observe this UI.
 *
 * This makes creation of observable UIs easier.
 *
 * @param key Key which uniquely identifies this state in Jotai store.
 * @param initialState Initializes your global variable with this value.
 */
export const useSharedState = <TState>(
  key: string,
  initialState: TState,
): StateWithSetter<TState> => {
  const embedded = useContext(EmbeddedContext);
  const sharedStates = (embedded?.store ?? store).get(sharedAtom);
  const sharedState = key in sharedStates ? sharedStates[key] : initialState;

  return [
    sharedState,
    (nextState) => {
      const message = {
        key,
        value:
          JSON.stringify(
            typeof nextState === 'function'
              ? nextState(sharedState)
              : nextState,
          ) || '',
      };
      if (embedded) {
        embedded.send('setSharedState', message);
      } else {
        Byond.sendMessage({ type: 'setSharedState', ...message });
      }
    },
  ];
};

/**
 * Every message the server sends this window, for an interface with a
 * protocol of its own (the stat panel: update_verbs, update_stat, ...), in
 * its own native window or embedded in the right-hand column alike.
 */
export function useWindowMessages(
  handler: (type: string, payload: any) => void,
): void {
  const embedded = useContext(EmbeddedContext);
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    let live = true;
    const listener = (type: string, payload: unknown) => {
      if (live) latest.current(type, payload);
    };
    if (embedded) {
      embedded.listeners.add(listener);
      return () => {
        live = false;
        embedded.listeners.delete(listener);
      };
    }
    // Dream Seeker does not unsubscribe callbacks. Keep a single dispatcher
    // per document so re-opening or switching a character drops the old closures.
    const bridge = Byond.subscribe;
    let listeners = nativeListeners.get(bridge);
    if (!listeners) {
      const channel = new Set<(type: string, payload: unknown) => void>();
      Byond.subscribe((type, payload) => {
        if (Byond.subscribe !== bridge) return;
        for (const receive of channel) receive(type, payload);
      });
      nativeListeners.set(bridge, channel);
      listeners = channel;
    }
    listeners.add(listener);
    return () => {
      live = false;
      listeners.delete(listener);
    };
  }, [embedded]);
}

/** Sends a message of this window's own protocol (not an act), native or embedded alike. */
export function useWindowSend(): (
  type: string,
  payload?: Record<string, unknown>,
) => void {
  const embedded = useContext(EmbeddedContext);
  return embedded
    ? embedded.send
    : (type, payload = {}) => Byond.sendMessage(type, payload);
}
