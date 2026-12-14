// The Inspect tab's logic (InspectTab.tsx): the subtitle, chips and portrait scale, so all of it is tested without
// BYOND. The server side is code/content/examine/inspect_panel.dm.

/** A body chip; `op` names the body op it is a button for (a dislocated joint's relocation). */
export type Chip = { label: string; state: string; tone: string; op?: string | null };

export type Worn = { slot: string; name: string; ref: string };

/** One row of the Actions list (inspect_actions.dm inspect_action_rows()): an op the player can pick, or a refused one with the reason. */
export type OpRow = {
  id: string;
  name: string;
  desc?: string | null;
  enabled: boolean;
  reason?: string | null;
  /** The shortcuts that reach it: "Click", "Alt-click", "Alt+right-click", a bound key. */
  keys?: string[];
};

/** A row a requirement hid (staff only): the op and the requirement that hid it. */
export type HiddenRow = { id: string; name: string; hidden_by: string };

/** What the server sends for the Inspect tab (inspect_panel.dm payload()). */
export type InspectData = {
  target: string;
  kind?: string | null;
  role?: string | null;
  distance?: string | null;
  description?: string[];
  notes?: [string, string][];
  worn?: Worn[];
  body?: Chip[];
  portrait?: string | null;
  flavor?: string | null;
  show_flavor?: boolean;
  has_ooc?: boolean;
  primary?: { id: string; name: string } | null;
  ops?: OpRow[];
  body_ops?: OpRow[];
  staff?: { id: string; name: string }[];
  staff_target?: number | string;
  hidden?: HiddenRow[] | null;
};

/** The shortcut line of a row: its keys joined, or null when nothing but the list reaches it. */
export const opKeysText = (keys?: string[] | null): string | null =>
  keys && keys.length > 0 ? keys.join(' · ') : null;

/** The hover text of a row: why it is refused, else its description. */
export const opHint = (row: OpRow): string | undefined =>
  (!row.enabled && row.reason) || row.desc || undefined;

/** The rows to draw, available ones first, each group keeping the server's order. */
export const orderedOps = (ops?: OpRow[] | null): OpRow[] => {
  const rows = ops ?? [];
  return [...rows.filter((row) => row.enabled), ...rows.filter((row) => !row.enabled)];
};

/** "KIND · ROLE · DISTANCE", whichever parts the server sent. */
export const inspectSubtitle = (
  kind?: string | null,
  role?: string | null,
  distance?: string | null,
): string =>
  [kind, role, distance]
    .filter((part): part is string => !!part)
    .map((part) => part.toUpperCase())
    .join(' · ');

/** The chip text: "R ARM: MISSING". */
export const chipText = (chip: Chip): string => `${chip.label}: ${chip.state}`;

/** The chip tones the stylesheet knows; anything else reads as plain info. */
export const chipTone = (tone: string): 'danger' | 'warning' | 'info' =>
  tone === 'danger' || tone === 'warning' ? tone : 'info';

/** The largest the portrait is drawn, in css pixels, on either side. */
export const PORTRAIT_BUDGET = 160;

/**
 * The whole-number scale a w x h picture is drawn at: as large as fits the budget, never fractional, so pixels stay
 * square and the aspect ratio is kept. At least 1.
 */
export const portraitScale = (
  w: number,
  h: number,
  budget: number = PORTRAIT_BUDGET,
): number => {
  const side = Math.max(w, h);
  if (!(side > 0)) return 1;
  return Math.max(1, Math.floor(budget / side));
};
