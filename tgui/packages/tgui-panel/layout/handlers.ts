import { fitChatBrowser } from './geometry';

let settle: ReturnType<typeof setTimeout> | undefined;

/**
 * The server seated the column page's pane, or reports where it is
 * (chat/layout): the page sizes its browser to the pane, again once it
 * settles.
 */
export function chatLayout(_payload: unknown) {
  fitChatBrowser('layout');
  clearTimeout(settle);
  settle = setTimeout(() => fitChatBrowser('layout-settled'), 600);
}
