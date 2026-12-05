// How the marking picker groups the catalog. Every marking declares its category on the server
// (/datum/sprite_accessory/marking/var/category, one of the MARKING_CATEGORY_* defines), and the server
// sends the categories in the order the picker lists them. This file only orders: a category is one
// list sorted by name, headed by body region when its markings sit on more than one region; a search
// looks through every category and heads the results by category.

export const ZONE_LABELS: Record<string, string> = {
  head: 'Head',
  torso: 'Chest',
  groin: 'Groin',
  l_arm: 'L arm',
  r_arm: 'R arm',
  l_hand: 'L hand',
  r_hand: 'R hand',
  l_leg: 'L leg',
  r_leg: 'R leg',
  l_foot: 'L foot',
  r_foot: 'R foot',
};

const REGIONS: Array<[string, string[]]> = [
  ['Head', ['head']],
  ['Torso', ['torso', 'groin']],
  ['Arms & hands', ['l_arm', 'r_arm', 'l_hand', 'r_hand']],
  ['Legs & feet', ['l_leg', 'r_leg', 'l_foot', 'r_foot']],
];
const SEVERAL = 'Several regions';
const REGION_ORDER = [...REGIONS.map(([label]) => label), SEVERAL];

/// The one body region a marking sits on, or "Several regions".
export const markingRegion = (bodyParts: string[]): string => {
  const hit = REGIONS.filter(([, zones]) =>
    bodyParts.some((p) => zones.includes(p)),
  );
  return hit.length === 1 ? hit[0][0] : SEVERAL;
};

export type MarkingEntry = {
  key: string;
  name: string;
  category: string;
  body_parts: string[];
};

export type MarkingGroup<T extends MarkingEntry> = {
  /// '' for a group that needs no header (the whole category is one region).
  header: string;
  entries: T[];
};

const byName = (a: MarkingEntry, b: MarkingEntry) =>
  a.name.localeCompare(b.name, undefined, {
    numeric: true,
    sensitivity: 'base',
  });

/// The categories in the server's order with how many entries each holds; a category no entry uses is left
/// out, and one the server did not list (an older server) goes last so nothing disappears.
export const categoryCounts = (
  entries: MarkingEntry[],
  categories: string[],
): Array<[string, number]> => {
  const counts = new Map<string, number>();
  for (const e of entries) {
    counts.set(e.category, (counts.get(e.category) ?? 0) + 1);
  }
  const order = [
    ...categories,
    ...[...counts.keys()].filter((c) => !categories.includes(c)).sort(),
  ];
  return order
    .filter((c) => counts.has(c))
    .map((c) => [c, counts.get(c) ?? 0]);
};

/// Whether an entry matches a search: its name, its category or a body part it covers.
export const markingMatches = (entry: MarkingEntry, search: string) => {
  const lc = search.trim().toLowerCase();
  if (!lc) return true;
  return (
    entry.name.toLowerCase().includes(lc) ||
    entry.category.toLowerCase().includes(lc) ||
    entry.body_parts.some((z) =>
      (ZONE_LABELS[z] ?? z).toLowerCase().includes(lc),
    )
  );
};

/// What the picker lists: with a search, every match headed by category (in category order); without one,
/// the chosen category headed by region (no header when it is all one region). Each group is sorted by name.
export const groupMarkings = <T extends MarkingEntry>(
  entries: T[],
  categories: string[],
  category: string | null,
  search: string,
): Array<MarkingGroup<T>> => {
  if (search.trim()) {
    const matches = entries.filter((e) => markingMatches(e, search));
    return categoryCounts(matches, categories).map(([c]) => ({
      header: c,
      entries: matches.filter((e) => e.category === c).sort(byName),
    }));
  }
  const inCategory = entries.filter((e) => e.category === category);
  const regions = new Map<string, T[]>();
  for (const e of inCategory) {
    const region = markingRegion(e.body_parts);
    regions.set(region, [...(regions.get(region) ?? []), e]);
  }
  const oneRegion = regions.size <= 1;
  return REGION_ORDER.filter((r) => regions.has(r)).map((r) => ({
    header: oneRegion ? '' : r,
    entries: (regions.get(r) ?? []).sort(byName),
  }));
};
