import { logger } from '../logging';
import { profileAction } from '../profiling/hooks';
import { sendByondMessage } from './sendMessage';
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
      __window_generation: shell.generation,
      __window_request: ++sequence,
    };
  }
  const stringifiedPayload = JSON.stringify(payload);
  if (process.env.NODE_ENV === 'development') {
    profileAction(action, stringifiedPayload.length);
  }
  sendByondMessage(`act/${action}`, payload);
}
