// A button of a stat panel tab sends its message through the stat panel window's own channel (useWindowSend): the panel is a window of the right-hand
// column's page, so a bare Byond.sendMessage would reach the page itself and not the window, and the server would never see the click.
import { useWindowSend } from 'tgui/backend';

/** `act(name, params)`: sends the tab's `type` message ("Abilities-Act", "Inspect-Act") with `{ act: name, ...params }` through the panel window's channel. */
export function useStatAct(
  type: string,
): (name: string, params?: Record<string, unknown>) => void {
  const send = useWindowSend();
  return (name, params = {}) => send(type, { act: name, ...params });
}
