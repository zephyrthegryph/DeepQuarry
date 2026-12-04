/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { CHAT_SETTINGS } from './fixed';

let resendTimer: ReturnType<typeof setTimeout> | undefined;

/** Sets the page font size and sends the stat panel its font size and tab style (the fixed look; there is nothing to change it). */
export function applyPanelLook(): void {
  const { fontSize, statTabsStyle } = CHAT_SETTINGS;
  document.body.style.setProperty('font-size', `${fontSize}px`);

  // Sent twice: the stat panel may not be loaded yet at the first (solution from theme.ts).
  const send = () => {
    Byond.command(`.output statbrowser:set_tabs_style ${statTabsStyle}`);
    Byond.command(`.output statbrowser:set_font_size ${fontSize}px`);
  };
  clearTimeout(resendTimer);
  send();
  resendTimer = setTimeout(send, 1500);
}
