import { focusMap } from '../../focus';
import { logger } from '../../logging';
import { profileTransition } from '../../profiling/transitions';
import { suspendRenderer } from '../../renderer';
import { resetReveal, traceAlpha } from '../../reveal';
import {
  configAtom,
  resetStore,
  store,
  suspendedAtom,
  suspendingAtom,
} from '../store';
import { retireShell } from './navigation';
import { cancelPendingResume } from './update';

/// --------- Handlers ------------------------------------------------------///

let cancelRetry: (() => void) | undefined;

/** Resets all state and refocuses byond window */
export function suspend(payload?: { generation?: number } | null): void {
  retireShell(payload?.generation);
  if (payload?.generation !== store.get(configAtom)?.window?.generation) return;
  cancelRetry?.();
  cancelPendingResume();
  profileTransition('browser-suspend-received');
  suspendRenderer();
  resetStore();
  // Release the reveal claim: a pooled window may be reused for a different
  // interface next open, which might rely on the route-level fallback reveal.
  resetReveal();

  store.set(configAtom, (prev) => ({
    ...prev,
    title: '',
    status: 1,
  }));
  store.set(suspendingAtom, false);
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

/// --------- Helpers -------------------------------------------------------///

const TWO_SECONDS = 2000;

/** Signals Byond to dismiss the window */
export function suspendStart(): void {
  cancelRetry?.();
  const generation = store.get(configAtom)?.window?.generation;
  store.set(suspendingAtom, true);

  logger.log(`suspending (${Byond.windowId})`);
  // Hide at once: DM's reply (suspend()) can take seconds under tick overrun,
  // and it still does the state reset when it arrives.
  Byond.winset(Byond.windowId, { 'is-visible': false });
  profileTransition('browser-suspend-optimistic-hide');
  // A pooled shell may be reacquired before the server answers. Bind both
  // the initial request and any already-queued timer callback to this lease.
  const check = () => {
    if (
      store.get(configAtom)?.window?.generation !== generation ||
      store.get(suspendedAtom)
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
