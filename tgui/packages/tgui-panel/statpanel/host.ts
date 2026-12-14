/**
 * The stat panel's store and its message handling, as the StatPanel tgui
 * window hosts them (tgui/interfaces/StatPanel.tsx, docked in the right-hand
 * column or floating): what the server sends the window arrives in
 * `receive`, and what the panel sends goes out through `send`.
 */
import { loadMappings, loadStyleSheet } from 'common/assets';
import { StatStore, validStationLines } from './store';

export type StatHost = {
  store: StatStore;
  /** A message the server sent the stat panel's window. */
  receive: (type: string, payload: any) => void;
  /** The panel is mounted: the server marks it ready and sends its data. */
  ready: () => () => void;
};

export function createStatHost(
  send: (type: string, payload?: Record<string, unknown>) => void,
  initialStatus?: string[],
  generation?: number,
): StatHost {
  const store = new StatStore({
    sendMessage: (type, payload) =>
      send(type, payload as Record<string, unknown> | undefined),
  });
  // Seed the first render before a window message listener can run. Only a live
  // status push confirms that this particular window is subscribed.
  if (initialStatus?.length) {
    store.receive('update_stat', { global_data: initialStatus });
  }
  let receivedStatus = false;
  let statusRevision = 0;
  // Sprite sheets the server sends the panel (asset/stylesheet and asset/mappings messages).
  const assetMap: Record<string, string> = {};
  return {
    store,
    receive(type, payload) {
      if (type === 'asset/stylesheet') {
        loadStyleSheet(payload);
        return;
      }
      if (type === 'asset/mappings') {
        loadMappings(payload, assetMap);
        return;
      }
      if (type === 'update' && !receivedStatus) {
        if (generation !== undefined && payload?.generation !== generation)
          return;
        // The first complete update may arrive after a slim push mounted us.
        // Once subscribed, a repeated opening snapshot must not rewind us.
        store.receive('update_stat', {
          global_data: payload?.static_data?.initial_status,
        });
        return;
      }
      if (type === 'update_stat' && validStationLines(payload?.global_data)) {
        // Each status update is a complete replacement. Gaps can apply
        // immediately, but a delayed packet must never rewind this window.
        if (generation !== undefined || payload.revision !== undefined) {
          if (
            payload.generation !== generation ||
            !Number.isSafeInteger(payload.revision) ||
            payload.revision <= statusRevision
          )
            return;
          statusRevision = payload.revision;
        }
        receivedStatus = true;
      }
      store.receive(type, payload);
    },
    ready() {
      send('Set-Tab', { tab: 'Status' });
      send('Update-Verbs');
      // Login can lose either request independently. Never steal the user's
      // chosen tab, or send a stale request from a window that was redocked.
      const retry = setTimeout(() => {
        if (!receivedStatus && store.state.currentTab === 'Status') {
          send('Set-Tab', { tab: 'Status' });
        }
        if (!store.state.verbs.length) send('Update-Verbs');
      }, 5000);
      return () => clearTimeout(retry);
    },
  };
}
