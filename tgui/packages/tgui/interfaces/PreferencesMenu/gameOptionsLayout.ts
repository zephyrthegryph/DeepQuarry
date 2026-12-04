// How the Game options window arranges the game preferences: one tab per category, in a fixed order, and on a tab one panel per group
// of settings that belong together (display, windows, music, chat, ...). The features name their own category and group
// (preferences/features/base.tsx); this decides the order and drops what a search does not match.

/** The tabs, left to right. A category not listed follows them alphabetically. */
export const TAB_ORDER = ['Interface', 'Sound', 'Adult content', 'Admin'];

/** The panels, top to bottom, on whichever tab they sit. A group not listed follows them alphabetically. */
export const GROUP_ORDER = [
  'Display',
  'Viewport',
  'Windows',
  'Controls',
  'Advanced',
  'Music and media',
  'Volume',
  'Alerts',
  'Chat',
  'Visibility and interaction',
];

export type OptionEntry<T> = {
  name: string;
  category: string;
  group: string;
  item: T;
};
export type OptionGroup<T> = { group: string; items: T[] };
export type OptionTab<T> = { category: string; groups: OptionGroup<T>[] };

const rank = (order: string[], name: string): number => {
  const at = order.indexOf(name);
  return at < 0 ? order.length : at;
};

const byOrder = (order: string[]) => (a: string, b: string) =>
  rank(order, a) - rank(order, b) || a.localeCompare(b);

/**
 * The tabs, their panels and the entries in each (by name), for the entries whose name has `search` in it (all when empty). A tab
 * or panel with nothing left is dropped.
 */
export function arrangeOptions<T>(
  entries: OptionEntry<T>[],
  search = '',
): OptionTab<T>[] {
  const needle = search.trim().toLowerCase();
  const tabs = new Map<string, Map<string, OptionEntry<T>[]>>();
  for (const entry of entries) {
    if (needle && !entry.name.toLowerCase().includes(needle)) continue;
    const groups = tabs.get(entry.category) ?? new Map();
    const list = groups.get(entry.group) ?? [];
    list.push(entry);
    groups.set(entry.group, list);
    tabs.set(entry.category, groups);
  }
  return [...tabs.keys()].sort(byOrder(TAB_ORDER)).map((category) => {
    const groups = tabs.get(category)!;
    return {
      category,
      groups: [...groups.keys()].sort(byOrder(GROUP_ORDER)).map((group) => ({
        group,
        items: groups
          .get(group)!
          .sort((a, b) => a.name.localeCompare(b.name))
          .map((entry) => entry.item),
      })),
    };
  });
}
