/**
 * The Menu page: what skin.dmf's native menu bar did that nothing else does.
 * Reconnect and ping are in the chat box, quitting is the window's close
 * button, the chat is a window of the right-hand column, the chat log export is in
 * the chat settings (Export), and the web links are gone.
 */
export type MenuItem = { icon?: string; label: string; command: string };

export const GAME_ITEMS: MenuItem[] = [
  { icon: 'expand', label: 'Fit viewport', command: 'fit-viewport' },
  { icon: 'clock', label: 'Active playtime', command: 'active-playtime' },
  {
    icon: 'code-branch',
    label: 'Server revision',
    command: 'show-server-revision',
  },
  { icon: 'list', label: 'Changelog', command: 'changelog' },
];

/** Round commands that left the verb panel. (Return to lobby and Quit round are in the escape menu, where a ghost or the dead find them.) */
export const ROUND_ITEMS: MenuItem[] = [
  { label: 'Who is online', command: 'who' },
  { label: 'Vote', command: 'vote' },
  { label: 'Round info', command: 'check-round-info' },
  { label: 'Observe', command: 'observe' },
  { label: 'Cancel camera view', command: 'cancel-camera-view' },
  { label: 'Character Directory', command: 'character-directory' },
];

const conditional = new Set([
  'vote',
  'observe',
  'cancel-camera-view',
  'check-round-info',
  'active-playtime',
]);

export function menuSections(available: readonly string[]) {
  const shown = ({ command }: MenuItem) =>
    !conditional.has(command) || available.includes(command);
  return [
    { name: 'Game', items: GAME_ITEMS.filter(shown) },
    { name: 'Round', items: ROUND_ITEMS.filter(shown) },
  ];
}

/** Runs a client command after our own focus handling. */
export function run(command: string) {
  setTimeout(() => Byond.command(command), 0);
}

/** Every command the page can send, for the test. */
export function allCommands(): string[] {
  return [
    ...GAME_ITEMS.map((item) => item.command),
    ...ROUND_ITEMS.map((item) => item.command),
  ];
}
