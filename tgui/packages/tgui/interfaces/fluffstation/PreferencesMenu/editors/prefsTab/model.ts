// The Preferences tab of character setup as data: its sections and one row per option, built from the vore preferences
// (/datum/preference_editor/vore_prefs), the consent settings and rules (/datum/preference_editor/vore_rules) and the
// character preferences filed on the tab (the "backup" group). PreferencesTab.tsx draws the rows; this file decides what
// each row says, which control it has and what it sends. Every action and key here is the one the old tab sent: the
// server is unchanged. prefs_tab_inventory.json lists every control the tab ever offered and the tests check each one has
// a row here.

import { capitalize } from 'tgui-core/string';
import type { PrefEditorVoreRules } from '../../../../generated/_schemas';
import {
  selectiveModeModel,
  stripModeModel,
} from '../../../../VorePanel/constants';
import type { SegmentedOption } from '../../controls';
import { labelForGroup, labelForKey } from '../../labels';
import type { PrefCategory, PrefWidgetItem } from '../../types';

export type SectionId =
  | 'consent'
  | 'people'
  | 'prey'
  | 'pred'
  | 'spontaneous'
  | 'size'
  | 'soulcatcher'
  | 'spawn'
  | 'effects'
  | 'privacy'
  | 'backup'
  | 'other';

/// The sections in the order the list shows them. A section with no rows is left out of the list.
export const SECTIONS: { id: SectionId; title: string }[] = [
  { id: 'consent', title: 'Consent' },
  { id: 'people', title: 'People' },
  { id: 'prey', title: 'As prey' },
  { id: 'pred', title: 'As predator' },
  { id: 'spontaneous', title: 'Spontaneous' },
  { id: 'size', title: 'Size and handling' },
  { id: 'soulcatcher', title: 'Soulcatcher' },
  { id: 'spawn', title: 'Spawning' },
  { id: 'effects', title: 'Sounds and effects' },
  { id: 'privacy', title: 'Privacy' },
  { id: 'backup', title: 'Backup and resleeving' },
  { id: 'other', title: 'Other' },
];

export const sectionTitle = (id: SectionId) =>
  SECTIONS.find((s) => s.id === id)?.title ?? id;

export type Mechanic = PrefEditorVoreRules['mechanics'][number];

export type Control =
  | { kind: 'switch'; checked: boolean; onToggle: () => void }
  | {
      kind: 'segmented';
      value: string;
      options: SegmentedOption[];
      onSelect: (value: string) => void;
    }
  | {
      kind: 'dropdown';
      value: string;
      options: [string, string][];
      onSelect: (value: string) => void;
    }
  | {
      kind: 'number';
      value: number;
      min: number;
      max: number;
      step: number;
      unit?: string;
      onCommit: (value: number) => void;
    }
  /// A consent mechanic: its Yes / Ask / No setting and the link to its rules.
  | { kind: 'consent'; mechanic: Mechanic; onSelect: (value: string) => void }
  /// The rules checked for every mechanic: only the link to them.
  | { kind: 'rules' }
  /// A tool that is a block of its own (a name list, the tester), drawn full width.
  | { kind: 'block'; block: 'allow' | 'block' | 'tester' }
  /// A character preference that is not on/off: its own widget.
  | { kind: 'widget'; item: PrefWidgetItem };

export type Row = {
  /// Stable id: the inventory names rows by it.
  id: string;
  section: SectionId;
  /// A plain heading the row is filed under inside its section (the consent groups), or none.
  heading?: string;
  /// A positive noun label that never changes with the value.
  label: string;
  /// The old tooltip, kept as the row's help.
  help?: string;
  control: Control;
  /// Why the row is off: set while the setting that governs it is off. The row is shown disabled, never hidden.
  off?: string;
  /// The server actions (or preference keys) the row's control sends, as "editor:action" / "pref:key".
  sends: string[];
};

export type Senders = {
  vorePrefs: (action: string, params?: Record<string, unknown>) => void;
  voreRules: (action: string, params?: Record<string, unknown>) => void;
  pref: (key: string, value: unknown) => void;
};

export type TabData = {
  /// /datum/vore_look/proc/get_preference_data(): null while there is no body to read it from.
  prefs: Record<string, unknown> | null;
  spont: {
    active_belly: string | null;
    bellies: Record<string, unknown>[];
    spont_rear: string | null;
    spont_front: string | null;
    spont_left: string | null;
    spont_right: string | null;
  } | null;
  adult: { visible_tummies: boolean; micro_pickup: boolean } | null;
  rules: PrefEditorVoreRules | null;
  /// The character preferences the tab holds (the backup group, and any other group filed on the tab).
  widgets: { group: string; item: PrefWidgetItem }[];
  values: Record<string, unknown>;
};

/// Plain headings for the consent groups (/datum/pref_mechanic/var/group).
export const CONSENT_HEADINGS: Record<string, string> = {
  vore: 'Being eaten',
  spontaneous: 'Spontaneous and away',
  size: 'Size and handling',
  body: 'Body and mind',
  liquids: 'Liquids',
  spawn: 'Spawning',
  soulcatcher: 'Soulcatcher',
  capture: 'Capture and petting',
};

/// The old toggle's tooltip of each mechanic, kept as the help of its consent row.
export const MECHANIC_HELP: Record<string, string> = {
  devour: 'Whether others can devour you.',
  digest:
    "For those who don't like being digested: it can make you undigestable.",
  absorb: "Lets preds know whether you prefer or don't prefer to be absorbed.",
  feed: 'Whether you can be fed to or by others vorishly.',
  heal: "For those who don't like healbelly used on them as a mechanic.",
  mob_vore: "For those who don't like being eaten by mobs.",
  belly_temp:
    "For those who don't want to be affected by belly temperature, as temperature can be deadly.",
  spont_prey:
    'Spontaneous, environment related vore as prey, including drop-noms, teleporters, etc.',
  spont_pred:
    'Spontaneous, environment related vore as a predator, including drop-noms, teleporters, etc.',
  afk_prey:
    'Vore interactions as prey while you are disconnected or inactive for a period of time.',
  afk_pred:
    'Vore interactions as pred while you are disconnected or inactive for a period of time.',
  drop_vore:
    'Allows for dropnom spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  slip_vore:
    'Allows for slip related spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  stumble_vore:
    'Allows for stumble related spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  throw_vore:
    'Allows for throw related spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  phase_vore:
    'Allows for phasing related spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  food_vore:
    'Allows for food related spontaneous vore to occur. You still need spontaneous vore pred and/or prey enabled.',
  resize: 'Whether others can resize you.',
  step: 'Whether you participate in size-based step mechanics: both stepping on others and getting stepped on.',
  pickup:
    'Allows macros to pick you up into their hands, and you to pick up micros.',
  transform:
    'Spontaneous or environment related transformation as a victim, such as via chemicals.',
  mind_transfer:
    'Mind transfer interactions as a victim, such as mind-binder or dominate pred/prey.',
  mimicry: 'Allows some creatures to mimic your appearance.',
  consume_liquid: 'Allows you to consume reagents produced by bellies.',
  reagents_receive:
    'Allowing or preventing others from giving you liquids from their vore organs.',
  reagents_give:
    'Allowing or preventing others from taking liquids from your vore organs.',
  reagents_apply:
    'Allowing or preventing vorgans from applying liquids to you.',
  strip:
    'Your predator must have this setting enabled in their belly modes to strip your gear; without it they will not, even with this on.',
  affect_worn:
    'Your predator must have this setting enabled in their belly modes to contaminate or digest your worn gear; without it they will not, even with this on.',
  latejoin_pred:
    'Late join vore spawnpoint: latejoiners can spawn as your prey.',
  latejoin_prey: 'Late join preds spawning on you.',
  soul_capture: 'Allowing or preventing vorgans from soulcatching you.',
  soul_transfer:
    'Allowing or preventing soulcatchers from transferring your soul to sleevemates or MMIs.',
  soul_takeover:
    'Allowing or preventing giving body control to captured souls. Both parties need it enabled to function.',
  soul_delete:
    'Allowing or preventing soulcatchers from deleting your soul. WARNING! Deletion will round remove you.',
  soul_delete_instant:
    'Deletion of your soul without additional request. WARNING! Deletion will round remove you.',
  capture_crystal: 'Allows capture crystals to catch you.',
  borg_petting: 'Allows others to pet you when you are a cyborg.',
};

/// The consent mechanics a master mechanic governs, with the line that says why they are off.
const GOVERNED: { masters: string[]; rows: string[]; why: string }[] = [
  {
    masters: ['devour'],
    rows: [
      'mech:digest',
      'mech:absorb',
      'mech:heal',
      'mech:mob_vore',
      'mech:belly_temp',
      'mech:strip',
      'mech:affect_worn',
      'mech:reagents_apply',
      'mech:afk_prey',
      'selective_mode',
      'autotransfer',
      'leave_remains',
      'digest_pain',
    ],
    why: '"Be eaten" is set to No under Consent, so these do not come up.',
  },
  {
    masters: ['spont_prey', 'spont_pred'],
    rows: [
      'mech:drop_vore',
      'mech:slip_vore',
      'mech:stumble_vore',
      'mech:throw_vore',
      'mech:phase_vore',
      'mech:food_vore',
    ],
    why: 'Spontaneous prey and spontaneous predator are both set to No, so these do not come up.',
  },
  {
    masters: ['soul_capture'],
    rows: [
      'mech:soul_transfer',
      'mech:soul_takeover',
      'mech:soul_delete',
      'mech:soul_delete_instant',
    ],
    why: '"Be captured by a soulcatcher" is set to No, so these do not come up.',
  },
  {
    masters: ['latejoin_pred'],
    rows: ['prey_autoaccept', 'prey_autoaccept_time', 'prey_autoaccept_keep'],
    why: '"Let latejoiners spawn as your prey" is set to No under Consent, so these do not come up.',
  },
  {
    masters: ['latejoin_prey'],
    rows: ['pred_autoaccept', 'pred_autoaccept_time', 'pred_autoaccept_keep'],
    why: '"Let latejoiners spawn as your predator" is set to No under Consent, so these do not come up.',
  },
];

/// The old Vore Panel field that mirrors a mechanic's setting (true only for Yes), for when the rules are not here.
const MECHANIC_PREF_FIELD: Record<string, string> = {
  devour: 'devourable',
  spont_prey: 'can_be_drop_prey',
  spont_pred: 'can_be_drop_pred',
  soul_capture: 'soulcatcher_allow_capture',
  latejoin_pred: 'latejoin_vore',
  latejoin_prey: 'latejoin_prey',
};

/// A mechanic is off when it is set to No and has no rules of its own (a rule could still allow it for someone).
const mechanicOff = (data: TabData, id: string) => {
  const mechanic = data.rules?.mechanics.find((m) => m.id === id);
  if (mechanic) return mechanic.setting === 0 && mechanic.rules.length === 0;
  const field = MECHANIC_PREF_FIELD[id];
  return !!data.prefs && !!field && !data.prefs[field];
};

/// The consent setting choices of a mechanic: Ask only where the mechanic can ask (pref_can_ask()).
export const consentOptions = (mechanic: Mechanic): SegmentedOption[] => [
  ['1', 'Yes'],
  ...(mechanic.can_ask ? ([['2', 'Ask']] as SegmentedOption[]) : []),
  ['0', 'No'],
];

const SPONT_SIDES = [
  ['rear', 'Belly for prey from behind'],
  ['front', 'Belly for prey from the front'],
  ['left', 'Belly for prey from the left'],
  ['right', 'Belly for prey from the right'],
] as const;

/// Friendlier labels for the character preferences on the tab (the server's display_label is the fallback).
const PREF_LABELS: Record<string, { label: string; help?: string }> = {
  auto_backup_implant: {
    label: 'Backup implant at spawn',
    help: 'Spawn with a backup implant.',
  },
  resleeve_lock: {
    label: 'Resleeve lock',
    help: 'Only you can be resleeved into the body record made when you spawn.',
  },
  resleeve_scan: {
    label: 'Body scan at spawn',
    help: 'Saves a body record for resleeving shortly after you spawn.',
  },
  mind_scan: {
    label: 'Mind scan at spawn',
    help: 'Saves a mind backup for resleeving shortly after you spawn.',
  },
};

/// Which section a character preference group of the tab goes to.
const PREF_GROUP_SECTION: Record<string, SectionId> = { backup: 'backup' };

/// Every row of the tab, in section order.
export const buildRows = (data: TabData, send: Senders): Row[] => {
  const rows: Row[] = [];
  const prefs = data.prefs;
  const flag = (key: string) => !!prefs?.[key];
  const voreSwitch = (
    id: string,
    section: SectionId,
    label: string,
    help: string,
    action: string,
    field: string,
  ) =>
    rows.push({
      id,
      section,
      label,
      help,
      control: {
        kind: 'switch',
        checked: flag(field),
        onToggle: () => send.vorePrefs(action),
      },
      sends: [`vore_prefs:${action}`],
    });

  // Consent: one row per mechanic, grouped by its group, the rules for every mechanic first.
  if (data.rules) {
    rows.push({
      id: 'rules:all',
      section: 'consent',
      label: 'Rules for every mechanic',
      help: 'Rules checked before any mechanic’s own, for every mechanic.',
      control: { kind: 'rules' },
      sends: [
        'vore_rules:rule_save',
        'vore_rules:rule_remove',
        'vore_rules:rule_move',
      ],
    });
    for (const mechanic of data.rules.mechanics) {
      rows.push({
        id: `mech:${mechanic.id}`,
        section: 'consent',
        heading: CONSENT_HEADINGS[mechanic.group] ?? capitalize(mechanic.group),
        label: mechanic.name,
        help: MECHANIC_HELP[mechanic.id],
        control: {
          kind: 'consent',
          mechanic,
          onSelect: (value) =>
            send.voreRules('set_setting', {
              mechanic: mechanic.id,
              setting: Number(value),
            }),
        },
        sends: [
          'vore_rules:set_setting',
          'vore_rules:rule_save',
          'vore_rules:rule_remove',
          'vore_rules:rule_move',
        ],
      });
    }
    // People: the allow and block lists and the tester.
    rows.push(
      {
        id: 'list:allow',
        section: 'people',
        label: 'Allow list',
        help: 'Characters a rule can ask about ("they are on my allow list"). Add one who is here now.',
        control: { kind: 'block', block: 'allow' },
        sends: ['vore_rules:name_add', 'vore_rules:name_remove'],
      },
      {
        id: 'list:block',
        section: 'people',
        label: 'Block list',
        help: 'Characters a rule can ask about ("they are on my block list"). Add one who is here now.',
        control: { kind: 'block', block: 'block' },
        sends: ['vore_rules:name_add', 'vore_rules:name_remove'],
      },
      {
        id: 'tester',
        section: 'people',
        label: 'Test against a character',
        help: 'Pick a character who is here now and a mechanic: this shows what your settings and rules would answer, and why. They are never told.',
        control: { kind: 'block', block: 'tester' },
        sends: ['vore_rules:test'],
      },
    );
  }

  if (prefs) {
    const dropdowns = (prefs.dropdown_preferences ?? {}) as {
      strip_active?: number;
      selective_active?: string;
    };
    // As prey.
    rows.push({
      id: 'selective_mode',
      section: 'prey',
      label: 'Selective belly mode',
      help: selectiveModeModel.tooltip,
      control: {
        kind: 'segmented',
        value: String(dropdowns.selective_active ?? 'Default'),
        options: Object.entries(selectiveModeModel.data).map(
          ([value, entry]) => [value, entry.displayText],
        ),
        onSelect: (value) =>
          send.vorePrefs('switch_selective_mode_pref', { val: value }),
      },
      sends: ['vore_prefs:switch_selective_mode_pref'],
    });
    voreSwitch(
      'autotransfer',
      'prey',
      'Auto-transfer between bellies',
      'Whether belly auto-transfer mechanics can move you.',
      'toggle_autotransferable',
      'autotransferable',
    );
    voreSwitch(
      'leave_remains',
      'prey',
      'Leave remains',
      'Your predator must have this setting enabled in their belly modes to allow remains to show up; if they do not, they will not leave your remains behind, even with this on.',
      'toggle_leaveremains',
      'digest_leave_remains',
    );
    voreSwitch(
      'digest_pain',
      'prey',
      'Digestion pain messages',
      'Pain messages show when being digested.',
      'toggle_digest_pain',
      'digest_pain',
    );

    // Spontaneous: which belly a spontaneously eaten prey goes into, per side.
    if (data.spont) {
      const spont = data.spont;
      const active = spont.active_belly && capitalize(spont.active_belly);
      const bellies = spont.bellies.map((belly) =>
        String(belly.display_name || belly.name),
      );
      const options: [string, string][] = [
        ...bellies.map((name): [string, string] => [name, name]),
        ['Current Selected', 'Selected belly'],
      ];
      for (const [side, label] of SPONT_SIDES) {
        rows.push({
          id: `spont_${side}`,
          section: 'spontaneous',
          label,
          help: `Which belly a prey caught by spontaneous vore from this side goes into. "Selected belly" is the one picked in the Vore Panel${active ? ` (now ${active})` : ''}.`,
          control: {
            kind: 'dropdown',
            value: spont[`spont_${side}`] || 'Current Selected',
            options,
            onSelect: (value) =>
              send.vorePrefs('set_spont_belly', {
                attribute: side,
                val: value,
              }),
          },
          sends: ['vore_prefs:set_spont_belly'],
        });
      }
    }

    // Size and handling.
    rows.push({
      id: 'size_strip',
      section: 'size',
      label: 'Size stripping',
      help: stripModeModel.tooltip,
      control: {
        kind: 'segmented',
        value: String(dropdowns.strip_active ?? 0),
        options: [
          ['0', 'Nothing'],
          ['1', 'Equipment'],
          ['2', 'Equipment and underwear'],
        ],
        onSelect: (value) =>
          send.vorePrefs('switch_strip_mode_pref', { val: Number(value) }),
      },
      sends: ['vore_prefs:switch_strip_mode_pref'],
    });

    // Spawning: auto-accepting a latejoiner, both ways.
    const autoAccept = (
      who: 'prey' | 'pred',
      field: 'no_spawnpred_warning' | 'no_spawnprey_warning',
      action: string,
      timeAction: string,
      timeParam: string,
      keepAction: string,
      noun: string,
    ) => {
      voreSwitch(
        `${who}_autoaccept`,
        'spawn',
        `Auto-accept latejoin ${noun}`,
        `Accepts a latejoiner's request to spawn as your ${noun === 'prey' ? 'prey' : 'predator'} on its own, after the delay below, instead of asking you.`,
        action,
        field,
      );
      rows.push({
        id: `${who}_autoaccept_time`,
        section: 'spawn',
        label: `Latejoin ${noun} auto-accept delay`,
        help: 'Seconds before the request is accepted for you.',
        control: {
          kind: 'number',
          value: Number(prefs[`${field}_time`] ?? 15),
          min: 0,
          max: 30,
          step: 5,
          unit: 's',
          onCommit: (value) =>
            send.vorePrefs(timeAction, { [timeParam]: value }),
        },
        sends: [`vore_prefs:${timeAction}`],
      });
      voreSwitch(
        `${who}_autoaccept_keep`,
        'spawn',
        `Keep latejoin ${noun} auto-accept between rounds`,
        'Saves the auto-accept and its delay with the character; without it they reset every round.',
        keepAction,
        `${field}_save`,
      );
    };
    autoAccept(
      'prey',
      'no_spawnpred_warning',
      'toggle_no_latejoin_vore_warning',
      'adjust_no_latejoin_vore_warning_time',
      'new_pred_time',
      'toggle_no_latejoin_vore_warning_persists',
      'prey',
    );
    autoAccept(
      'pred',
      'no_spawnprey_warning',
      'toggle_no_latejoin_prey_warning',
      'adjust_no_latejoin_prey_warning_time',
      'new_prey_time',
      'toggle_no_latejoin_prey_warning_persists',
      'predators',
    );

    // Sounds and effects: Vore FX governs the overlay opacity, so it comes first.
    voreSwitch(
      'vore_fx',
      'effects',
      'Vore FX',
      "Whether a predator's belly may change your HUD and fullscreen overlays. Off, you never see their FX settings.",
      'toggle_fx',
      'show_vore_fx',
    );
    rows.push({
      id: 'overlay_alpha',
      section: 'effects',
      label: 'Overlay opacity limit',
      help: 'Sets the maximum opacity of vore overlays, so that you can always have them be transparent if you want.',
      control: {
        kind: 'number',
        value: Number(prefs.max_voreoverlay_alpha ?? 255),
        min: 0,
        max: 255,
        step: 1,
        onCommit: (value) =>
          send.vorePrefs('set_max_voreoverlay_alpha', { val: value }),
      },
      off: flag('show_vore_fx')
        ? undefined
        : 'Vore FX is off, so there are no overlays to limit.',
      sends: ['vore_prefs:set_max_voreoverlay_alpha'],
    });
    voreSwitch(
      'hunger_noises',
      'effects',
      'Hunger noises',
      'Audible hunger noises.',
      'toggle_noisy',
      'noisy',
    );
    voreSwitch(
      'belching',
      'effects',
      'Belching while full',
      'Belching while full.',
      'toggle_noisy_full',
      'noisy_full',
    );

    // Privacy.
    voreSwitch(
      'eating_privacy',
      'privacy',
      'Subtle eating messages',
      'Sets the default for your bellies announcing ingesting or expelling prey: on, the messages are subtle; off, loud. Overwritten by belly-specific preferences if set.',
      'toggle_global_privacy',
      'eating_privacy_global',
    );
    voreSwitch(
      'death_privacy',
      'privacy',
      'Vore death privacy',
      'On, your vore deaths are not announced to ghosts.',
      'toggle_death_privacy',
      'vore_death_privacy',
    );
  }

  // The adult content settings are the player's own preferences: they need no body.
  if (data.adult) {
    const adult = data.adult;
    rows.push(
      {
        id: 'visible_tummies',
        section: 'effects',
        label: 'Visible stomach sprites',
        help: 'Enable seeing the various stomach sprites.',
        control: {
          kind: 'switch',
          checked: !!adult.visible_tummies,
          onToggle: () =>
            send.vorePrefs('toggle_adult', { pref: 'visible_tummies' }),
        },
        sends: ['vore_prefs:toggle_adult:visible_tummies'],
      },
      {
        id: 'micro_pickup',
        section: 'size',
        label: 'Pick up micros with help',
        help: 'Whether your help action (combat mode off) tries to pick up a micro, or to pet, hug or help them. It does not turn off the pick-up mechanics: that is "Be picked up, or pick others up" under Consent.',
        control: {
          kind: 'switch',
          checked: !!adult.micro_pickup,
          onToggle: () =>
            send.vorePrefs('toggle_adult', { pref: 'micro_pickup' }),
        },
        sends: ['vore_prefs:toggle_adult:micro_pickup'],
      },
    );
  }

  // The character preferences filed on the tab, in the same row form.
  for (const { group, item } of data.widgets) {
    const value = Object.hasOwn(data.values, item.key)
      ? data.values[item.key]
      : item.value;
    const named = PREF_LABELS[item.key];
    const section = PREF_GROUP_SECTION[group] ?? 'other';
    const isSwitch = item.widget === 'boolean';
    rows.push({
      id: `pref:${item.key}`,
      section,
      heading: section === 'other' && group ? labelForGroup(group) : undefined,
      label: named?.label ?? labelForKey(item.key, item.label),
      help: named?.help,
      control: isSwitch
        ? {
            kind: 'switch',
            checked: !!value,
            onToggle: () => send.pref(item.key, !value),
          }
        : { kind: 'widget', item: { ...item, value } },
      sends: [`pref:${item.key}`],
    });
  }

  // A row governed by a master that is off is shown disabled with the reason.
  for (const rule of GOVERNED) {
    if (!rule.masters.every((id) => mechanicOff(data, id))) continue;
    for (const row of rows) {
      if (rule.rows.includes(row.id)) row.off = rule.why;
    }
  }

  // Keep section order, then the order the rows were made in.
  const order = new Map(SECTIONS.map((s, i) => [s.id, i]));
  return rows
    .map((row, i) => ({ row, i }))
    .sort(
      (a, b) =>
        (order.get(a.row.section) ?? 99) - (order.get(b.row.section) ?? 99) ||
        a.i - b.i,
    )
    .map(({ row }) => row);
};

/// Whether a row matches a search: every word of it appears in the row's label, help, heading or section name.
export const rowMatches = (row: Row, query: string) => {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const text = [row.label, row.help, row.heading, sectionTitle(row.section)]
    .filter(Boolean)
    .join(' ')
    .toLowerCase();
  return words.every((word) => text.includes(word));
};

/// The widget items of the tab's character preference groups (every group but the editors').
export const tabWidgets = (page: PrefCategory) =>
  page.groups.flatMap((group) =>
    group.items
      .filter((item): item is PrefWidgetItem => item.type === 'widget')
      .map((item) => ({ group: group.group, item })),
  );
