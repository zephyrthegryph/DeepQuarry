import { focusMap } from '../../focus';
import { logger } from '../../logging';
import { profileTransition } from '../../profiling/transitions';
import { suspendRenderer } from '../../renderer';
import { resetReveal, traceAlpha } from '../../reveal';
import { retireTiming } from '../latency';
import { cancelRecovery, releaseCommands } from '../snapshot';
import {
  configAtom,
  resetStore,
  store,
  suspendedAtom,
  suspendingAtom,
} from '../store';
import type { Config } from '../types';
import { ownsLobbyFrame, retireShell } from './navigation';
import { cancelPendingResume } from './update';

/// --------- Handlers ------------------------------------------------------///

let cancelRetry: (() => void) | undefined;

/** Resets all state and refocuses byond window */
export function suspend(payload?: { generation?: number } | null): void {
  const released =
    ownsLobbyFrame(payload?.generation) && store.get(suspendedAtom);
  retireShell(payload?.generation);
  if (payload?.generation === store.get(configAtom).window?.generation)
    retireTiming(payload?.generation);
  if (payload?.generation !== undefined)
    cancelRecovery(store, payload.generation);
  const current = store.get(configAtom).window?.generation;
  if (payload?.generation !== current) {
    // A refusal or close can beat a dropped first snapshot. Remember the
    // released generation even if this shell never painted its local frame.
    if (
      store.get(suspendedAtom) &&
      payload?.generation &&
      payload.generation > (current ?? 0)
    ) {
      store.set(configAtom, {
        window: { generation: payload.generation, native_shell: 1 },
      } as Config);
    }
    return;
  }
  cancelRetry?.();
  profileTransition('browser-suspend-received');
  if (!released) releaseFrame();
}

function releaseFrame() {
  cancelPendingResume();
  suspendRenderer();
  releaseCommands(store);
  resetStore();
  // Release the reveal claim: a pooled window may be reused for a different
  // interface next open, which might rely on the route-level fallback reveal.
  resetReveal();

  store.set(
    configAtom,
    (prev) =>
      ({
        // Retain only the acquisition tombstone. Client identity, chatlog token,
        // title and user details belong to the released interface.
        window: {
          generation: prev.window?.generation,
          native_shell: prev.window?.native_shell,
        },
      }) as Config,
  );
  store.set(suspendedAtom, Date.now());

  if (store.get(configAtom)?.window?.native_shell) {
    // Leave reusable native shells transparent as well as hidden. On their
    // next use DreamSeeker can run its first-show placement while alpha is 0,
    // before final geometry is confirmed and the shell becomes opaque.
    traceAlpha(0, 'suspend');
    Byond.winset(Byond.windowId, { alpha: 0 });
  }
  Byond.winset(Byond.windowId, { 'is-visible': false });
  profileTransition('browser-suspend-hide-sent');

  focusMap();
}

/** The browser decides whether an idle shell is hidden. A late audit must
 * not suppress a reserved frame that has opened in the meantime. */
export async function auditIdle({ generation }: { generation: number }) {
  const idle = () =>
    !!store.get(suspendedAtom) &&
    (store.get(configAtom).window?.generation ?? 0) <= generation;
  if (!idle()) return;
  const visible = await Byond.winget(Byond.windowId, 'is-visible').catch(
    () => undefined,
  );
  if (!idle() || !(visible === true || visible === 'true')) return;
  logger.log('Idle pooled shell was visible, hiding it', generation);
  Byond.winset(Byond.windowId, { alpha: 0, 'is-visible': false });
}

/** Navigation/disconnect tears down this document without requesting a game close. */
export function disposeDocument() {
  cancelRetry?.();
  cancelPendingResume();
  cancelRecovery(store);
  retireShell(Number.MAX_SAFE_INTEGER);
  retireTiming();
  store.set(suspendedAtom, Date.now());
  store.set(configAtom, {} as Config);
  releaseCommands(store);
  resetStore();
}

/// --------- Helpers -------------------------------------------------------///

const TWO_SECONDS = 2000;

/** Signals Byond to dismiss the window */
export function suspendStart(): void {
  cancelRetry?.();
  const generation = store.get(configAtom)?.window?.generation;
  cancelRecovery(store, generation);
  releaseCommands(store);
  store.set(suspendingAtom, true);

  logger.log(`suspending (${Byond.windowId})`);
  // Dedicated lobby documents may receive another display intent before
  // the close acknowledgement. Erase private data before allowing reuse.
  const released = ownsLobbyFrame(generation);
  if (released) {
    retireTiming(generation);
    releaseFrame();
  } else {
    Byond.winset(Byond.windowId, { 'is-visible': false });
    focusMap();
  }
  profileTransition('browser-suspend-optimistic-hide');
  // A pooled shell may be reacquired before the server answers. Bind both
  // the initial request and any already-queued timer callback to this lease.
  const check = () => {
    if (
      store.get(configAtom)?.window?.generation !== generation ||
      (!released && store.get(suspendedAtom))
    )
      cancel();
  };
  const send = () => {
    check();
    if (cancelRetry === cancel) Byond.sendMessage('suspend', { generation });
  };
  const timer =
    generation === undefined ? undefined : setInterval(send, TWO_SECONDS);
  const unwatchConfig = store.sub(configAtom, check);
  const unwatchSuspended = store.sub(suspendedAtom, check);
  const cancel = () => {
    if (cancelRetry !== cancel) return;
    cancelRetry = undefined;
    if (timer !== undefined) clearInterval(timer);
    unwatchConfig();
    unwatchSuspended();
    store.set(suspendingAtom, false);
  };
  cancelRetry = cancel;
  send();
}
