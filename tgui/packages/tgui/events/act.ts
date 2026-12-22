import { logger } from '../logging';
import { profileAction } from '../profiling/hooks';
import { pageTime } from './latency';
import { sendByondMessage } from './sendMessage';
import { trackCommand } from './snapshot';
import { configAtom, store, suspendedAtom, suspendingAtom } from './store';

// Per browser document. The transport also carries the acquisition number so
// a late chunk or duplicated command cannot be applied to the next occupant.
let sequence = 0;

/**
 * Sends an action to `ui_act` on `src_object` that this tgui window
 * is associated with.
 */
export function sendAct(
  action: string,
  payload: Record<string, unknown> = {},
): void {
  // Validate that payload is an object
  const isObject =
    typeof payload === 'object' && payload !== null && !Array.isArray(payload);
  if (!isObject) {
    logger.error(`Payload for act() must be an object, got this:`, payload);
    return;
  }

  const config = store.get(configAtom);
  const shell = config?.window;
  if (shell?.native_shell && shell.generation !== undefined) {
    if (config.opening || store.get(suspendedAtom) || store.get(suspendingAtom))
      return;
    payload = {
      ...payload,
      ...trackCommand(
        store,
        shell.generation,
        ++sequence,
        (generation) => Byond.sendMessage('snapshot/resync', { generation }),
        payload,
      ),
    };
  }
  if (
    Byond.windowId === 'lobby_browser' &&
    (action === 'late_join' ||
      action === 'game_options' ||
      action === 'character_setup')
  ) {
    payload = { request: ++sequence, started: pageTime() };
  }
  const stringifiedPayload = JSON.stringify(payload);
  if (process.env.NODE_ENV === 'development') {
    profileAction(action, stringifiedPayload.length);
  }
  sendByondMessage(`act/${action}`, payload);
}
