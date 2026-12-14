import { afterEach, describe, expect, it, mock } from 'bun:test';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react';
import inventory from './prefs_tab_inventory.json';

const sent: [string, Record<string, unknown> | undefined][] = [];
mock.module('../../../../../events/act', () => ({
  sendAct: (action: string, payload?: Record<string, unknown>) =>
    sent.push([action, payload]),
}));

const { PreferencesTab } = await import('./PreferencesTab');
const { buildRows, SECTIONS } = await import('./model');

afterEach(() => {
  cleanup();
  sent.length = 0;
});

type Entry = {
  kind: string;
  action?: string;
  pref?: string;
  key?: string;
  mechanic?: string;
  actions?: string[];
  rows: string[];
  merged_into?: string[];
  moved_to?: string;
  belly_sides?: string[];
};
const entries = inventory.entries as Entry[];

const prefs = {
  digestable: 1,
  devourable: 1,
  resizable: 1,
  feeding: 1,
  absorbable: 1,
  digest_leave_remains: 0,
  allowmobvore: 1,
  allowtemp: 1,
  permit_healbelly: 1,
  show_vore_fx: 1,
  can_be_drop_prey: 1,
  can_be_drop_pred: 0,
  can_be_afk_prey: 1,
  can_be_afk_pred: 1,
  latejoin_vore: 1,
  latejoin_prey: 1,
  no_spawnpred_warning: 0,
  no_spawnprey_warning: 1,
  no_spawnpred_warning_time: 15,
  no_spawnprey_warning_time: 10,
  no_spawnpred_warning_save: 0,
  no_spawnprey_warning_save: 1,
  allow_spontaneous_tf: 0,
  step_mechanics_active: 1,
  pickup_mechanics_active: 1,
  strip_mechanics_active: 1,
  contaminate_worn_items: 1,
  noisy: 0,
  liq_rec: 0,
  liq_giv: 0,
  liq_apply: 1,
  autotransferable: 1,
  noisy_full: 0,
  allow_mind_transfer: 0,
  drop_vore: 1,
  slip_vore: 1,
  stumble_vore: 1,
  throw_vore: 1,
  phase_vore: 1,
  food_vore: 1,
  consume_liquid_belly: 0,
  digest_pain: 1,
  eating_privacy_global: 0,
  vore_death_privacy: 1,
  allow_mimicry: 1,
  capture_crystal: 1,
  borg_petting: 0,
  soulcatcher_allow_capture: 1,
  soulcatcher_allow_transfer: 0,
  soulcatcher_allow_takeover: 0,
  soulcatcher_allow_deletion: 0,
  max_voreoverlay_alpha: 200,
  dropdown_preferences: { strip_active: 1, selective_active: 'Digest' },
};

const adult = { visible_tummies: true, micro_pickup: false };

const condition = { k: 'size_rel', n: 0, a: 'larger', p: 0 };
const menu = {
  kinds: [
    {
      id: 'size_rel',
      label: 'Their size',
      args: [
        { id: 'smaller', label: 'is smaller than mine' },
        { id: 'larger', label: 'is larger than mine' },
      ],
      amounts: [50, 100],
      amount_mode: 1,
    },
  ],
  species: ['Human', 'Teshari'],
  caps: { rules: 8, global_rules: 8, conditions: 4, species: 8 },
};

/// One mechanic of each the inventory names, as the server sends them: devour carries two rules.
const mechanics = entries
  .filter((e) => e.kind === 'mechanic')
  .map((e) => ({
    id: e.mechanic as string,
    name: `Mechanic ${e.mechanic}`,
    group: e.mechanic === 'devour' ? 'vore' : 'body',
    setting: 1,
    can_ask: e.mechanic !== 'drop_vore',
    rules:
      e.mechanic === 'devour'
        ? [
            {
              verdict: 0,
              sentence: 'Refuse when their size is larger than mine.',
              conditions: [condition],
            },
            {
              verdict: 1,
              sentence: 'Allow when they are a player.',
              conditions: [{ k: 'actor_kind', n: 0, a: 'player', p: 0 }],
            },
          ]
        : [],
  }));

const rules = {
  global_rules: [],
  mechanics,
  menu,
  partners: [{ id: '[0x1]', name: 'Alex', allow: false, block: false }],
  lists: {
    allow: [
      { name: 'Pin Tester', legacy: false },
      { name: 'Sam Twin', legacy: false },
      { name: 'Sam Twin', legacy: false },
    ],
    block: [{ name: 'Old Name', legacy: true }],
    cap: 50,
  },
  tested: {
    partner: '[0x1]',
    mechanic: 'devour',
    role: 0,
    allowed: false,
    lines: ['Your side: a rule of this mechanic decided: Refuse when x.'],
  },
};

const backupKeys = entries
  .filter((e) => e.kind === 'pref')
  .map((e) => e.key as string);
const page = {
  category: 'preferences',
  groups: [
    {
      group: '',
      items: [
        {
          type: 'editor',
          key: 'vore_prefs',
          sort_order: 10,
          display_name: null,
        },
        {
          type: 'editor',
          key: 'vore_rules',
          sort_order: 11,
          display_name: null,
        },
      ],
    },
    {
      group: 'backup',
      items: backupKeys.map((key) => ({
        type: 'widget',
        key,
        label: key,
        widget: 'boolean',
        props: {},
        value: false,
      })),
    },
  ],
} as const;

const values = {
  auto_backup_implant: false,
  resleeve_lock: true,
  resleeve_scan: true,
  mind_scan: false,
};

const editorData = (over: Record<string, any> = {}): any => ({
  vore_prefs: { prefs, adult, ...over.vore_prefs },
  vore_rules: over.vore_rules === undefined ? rules : over.vore_rules,
});

const renderTab = (data = editorData()) =>
  render(
    <PreferencesTab page={page as any} values={values} editorData={data} />,
  );

const noop = {
  vorePrefs: () => undefined,
  voreRules: () => undefined,
  pref: () => undefined,
};
const modelRows = () =>
  buildRows(
    {
      prefs,
      adult,
      rules: rules as any,
      widgets: page.groups[1].items.map((item) => ({
        group: 'backup',
        item: item as any,
      })),
      values,
    },
    noop,
  );

/// The section list entry of a section.
const nav = (title: string) =>
  within(document.querySelector('.PrefsTab__navlist') as HTMLElement).getByText(
    title,
  );

/// Every row id the tab shows, gathered by picking each section in the list.
const shownRowIds = () => {
  const ids = new Set<string>();
  const list = within(
    document.querySelector('.PrefsTab__navlist') as HTMLElement,
  );
  for (const s of SECTIONS) {
    const button = list.queryByText(s.title);
    if (!button) continue;
    fireEvent.click(button);
    for (const el of document.querySelectorAll('[data-row]')) {
      ids.add(el.getAttribute('data-row') as string);
    }
  }
  return ids;
};

describe('the Preferences tab inventory (prefs_tab_inventory)', () => {
  it('has a row for every control the old tab offered', () => {
    const rows = modelRows();
    const byId = new Map(rows.map((row) => [row.id, row]));
    for (const entry of entries) {
      for (const id of entry.rows) {
        const row = byId.get(id);
        expect(row, `${JSON.stringify(entry)} has row ${id}`).toBeDefined();
        if (!row) continue;
        if (entry.merged_into) {
          // An old toggle of the same stored field as a mechanic: the mechanic's setting is its one control.
          expect(row.control.kind).toBe('consent');
          expect(row.sends).toContain('vore_rules:set_setting');
        } else if (entry.kind === 'vore_action') {
          expect(row.sends).toContain(`vore_prefs:${entry.action}`);
        } else if (entry.kind === 'adult') {
          expect(row.sends).toContain(`vore_prefs:toggle_adult:${entry.pref}`);
        } else if (entry.kind === 'pref') {
          expect(row.sends).toContain(`pref:${entry.key}`);
        } else {
          for (const action of entry.actions ?? []) {
            expect(row.sends).toContain(`vore_rules:${action}`);
          }
        }
      }
    }
  });

  it('shows every one of those rows on the page', () => {
    renderTab();
    const ids = shownRowIds();
    const missing = entries
      .flatMap((entry) => entry.rows)
      .filter((id) => !ids.has(id));
    expect(missing).toEqual([]);
  });

  it('sends each switch row as the action it names', () => {
    for (const row of modelRows()) {
      if (row.control.kind !== 'switch') continue;
      cleanup();
      sent.length = 0;
      renderTab();
      fireEvent.change(screen.getByPlaceholderText('Search settings'), {
        target: { value: row.label },
      });
      const el = document.querySelector(
        `[data-row="${row.id}"] [role="switch"]`,
      );
      expect(el, row.id).not.toBeNull();
      fireEvent.click(el as Element);
      expect(sent.length, row.id).toBe(1);
      const [action, payload] = sent[0];
      const declared = row.sends[0];
      if (declared.startsWith('pref:')) {
        expect(action).toBe('update_preference');
        expect(payload?.key).toBe(declared.slice(5));
      } else {
        expect(action).toBe('editor_action');
        const [editor, name, pref] = declared.split(':');
        expect(payload?.editor).toBe(editor);
        expect(payload?.action).toBe(name);
        if (pref) expect(payload?.params).toEqual({ pref });
      }
    }
  });
});

describe('the Preferences tab', () => {
  it('opens on Consent with one row per mechanic and no prose', () => {
    renderTab();
    expect(screen.queryByText(/checked in order/)).toBeNull();
    expect(
      [...document.querySelectorAll('.PrefsTab__navitem')].map(
        (b) => b.textContent,
      ),
    ).toEqual(['Consent', 'People', 'Options']);
    expect(screen.getByText('Rules for every mechanic')).toBeDefined();
    expect(screen.getByText('Mechanic devour')).toBeDefined();
    expect(screen.getAllByText('2 rules').length).toBe(1);
  });

  it('sends a consent setting as the rules editor action', () => {
    renderTab();
    const row = document.querySelector('[data-row="mech:devour"]') as Element;
    fireEvent.click(
      [...row.querySelectorAll('.Button')].find(
        (b) => b.textContent === 'No',
      ) as Element,
    );
    expect(sent).toEqual([
      [
        'editor_action',
        {
          editor: 'vore_rules',
          action: 'set_setting',
          params: { mechanic: 'devour', setting: 0 },
        },
      ],
    ]);
  });

  it('offers Ask only where the mechanic can ask', () => {
    renderTab();
    const askable = document.querySelector(
      '[data-row="mech:devour"]',
    ) as Element;
    const accidental = document.querySelector(
      '[data-row="mech:drop_vore"]',
    ) as Element;
    const labels = (el: Element) =>
      [...el.querySelectorAll('.Button')].map((b) => b.textContent);
    expect(labels(askable)).toContain('Ask');
    expect(labels(accidental)).not.toContain('Ask');
  });

  it('opens one mechanic’s rules at a time, inline under its row', () => {
    renderTab();
    fireEvent.click(screen.getByText('2 rules'));
    expect(
      screen.getByText('Refuse when their size is larger than mine.'),
    ).toBeDefined();
    fireEvent.click(screen.getAllByText('0 rules')[0]);
    expect(
      screen.queryByText('Refuse when their size is larger than mine.'),
    ).toBeNull();
  });

  it('sends the order change of a rule', () => {
    renderTab();
    fireEvent.click(screen.getByText('2 rules'));
    const row = screen.getByText('Refuse when their size is larger than mine.')
      .parentElement as HTMLElement;
    // The row's buttons: earlier, later, edit, delete.
    fireEvent.click(row.querySelectorAll('.Button')[1]);
    expect(sent).toEqual([
      [
        'editor_action',
        {
          editor: 'vore_rules',
          action: 'rule_move',
          params: { key: 'devour', index: 1, delta: 1 },
        },
      ],
    ]);
  });

  it('builds a rule for every mechanic from the menu and sends it as data', () => {
    renderTab();
    const globalRow = document.querySelector(
      '[data-row="rules:all"]',
    ) as Element;
    fireEvent.click(globalRow.querySelector('.Button') as Element);
    fireEvent.click(screen.getByText('Add a rule'));
    fireEvent.click(
      document.querySelector(
        '.PrefsRuleEditor .Button--color--good',
      ) as Element,
    );
    expect(sent).toEqual([
      [
        'editor_action',
        {
          editor: 'vore_rules',
          action: 'rule_save',
          params: {
            key: 'all',
            index: 0,
            rule: { v: 0, c: [{ k: 'size_rel', n: 0, a: 'smaller', p: 0 }] },
          },
        },
      ],
    ]);
  });

  it('keeps the lists and the tester under People', () => {
    renderTab();
    fireEvent.click(nav('People'));
    expect(screen.getAllByText('Sam Twin').length).toBe(2);
    // The count is in the heading; an entry to re-add is a marker, its reason a tooltip.
    expect(screen.getByText('Allow list 3/50')).toBeDefined();
    expect(document.querySelectorAll('[data-legacy]').length).toBe(1);
    expect(screen.queryByText(/needs re-adding/)).toBeNull();
    expect(screen.getByText('Refused')).toBeDefined();
    const row = screen.getByText('Pin Tester').parentElement as HTMLElement;
    fireEvent.click(row.querySelectorAll('.Button')[0]);
    expect(sent).toEqual([
      [
        'editor_action',
        {
          editor: 'vore_rules',
          action: 'name_remove',
          params: { list: 'allow', index: 1 },
        },
      ],
    ]);
  });

  it('finds a row by a word of its help, with its section name', () => {
    renderTab();
    fireEvent.change(screen.getByPlaceholderText('Search settings'), {
      target: { value: 'opacity' },
    });
    expect(screen.getByText('Overlay opacity limit')).toBeDefined();
    expect(
      screen.getByText('Options', { selector: '.PrefsTab__title' }),
    ).toBeDefined();
    // A help-only word: "teleporters" is in the spontaneous prey help, not its label.
    fireEvent.change(screen.getByPlaceholderText('Search settings'), {
      target: { value: 'teleporters' },
    });
    expect(screen.getByText('Mechanic spont_prey')).toBeDefined();
    expect(
      screen.getByText('Consent', { selector: '.PrefsTab__title' }),
    ).toBeDefined();
    fireEvent.change(screen.getByPlaceholderText('Search settings'), {
      target: { value: 'zzzz' },
    });
    expect(screen.getByText('No match.')).toBeDefined();
  });

  it('keeps the open section, rules and search across a data update', () => {
    const view = renderTab();
    fireEvent.click(nav('Options'));
    expect(screen.getByText('Auto-accept latejoin prey')).toBeDefined();
    view.rerender(
      <PreferencesTab
        page={page as any}
        values={values}
        editorData={editorData({
          vore_prefs: { prefs: { ...prefs, no_spawnpred_warning: 1 } },
        })}
      />,
    );
    expect(screen.getByText('Auto-accept latejoin prey')).toBeDefined();
    const row = document.querySelector(
      '[data-row="prey_autoaccept"] [role="switch"]',
    );
    expect(row?.getAttribute('aria-checked')).toBe('true');

    fireEvent.click(nav('Consent'));
    fireEvent.click(screen.getByText('2 rules'));
    view.rerender(
      <PreferencesTab
        page={page as any}
        values={values}
        editorData={editorData()}
      />,
    );
    expect(
      screen.getByText('Refuse when their size is larger than mine.'),
    ).toBeDefined();
  });

  it('labels never change with the value: the control shows the state', () => {
    const offPrefs = Object.fromEntries(
      Object.entries(prefs).map(([k, v]) => [k, typeof v === 'number' ? 0 : v]),
    );
    const labels = (rowPrefs: Record<string, unknown>, on: boolean) =>
      buildRows(
        {
          prefs: rowPrefs,
          adult: { visible_tummies: on, micro_pickup: on },
          rules: rules as any,
          widgets: [],
          values: {},
        },
        noop,
      ).map((row) => row.label);
    expect(labels(offPrefs, false)).toEqual(labels(prefs, true));
  });

  it('shows rows governed by an off master disabled, why as a tooltip, not hidden', () => {
    const devourOff = {
      ...rules,
      mechanics: rules.mechanics.map((m) =>
        m.id === 'devour' ? { ...m, setting: 0, rules: [] } : m,
      ),
    };
    renderTab(editorData({ vore_rules: devourOff }));
    fireEvent.click(nav('Options'));
    expect(screen.queryByText(/"Be eaten" is set to No/)).toBeNull();
    const autotransfer = document.querySelector(
      '[data-row="autotransfer"] [role="switch"]',
    ) as Element;
    expect(autotransfer).not.toBeNull();
    fireEvent.click(autotransfer);
    expect(sent).toEqual([]);
  });

  it('says so when there is no body, and keeps the settings that need none', () => {
    renderTab(
      editorData({
        vore_prefs: { prefs: null },
        vore_rules: null,
      }),
    );
    expect(screen.getAllByText('No body.').length).toBe(1);
    expect(screen.getByText('Pick up micros with help')).toBeDefined();
    expect(screen.getByText('Mind scan at spawn')).toBeDefined();
  });
  it('files the options under small headings in one section', () => {
    renderTab();
    fireEvent.click(nav('Options'));
    const headings = [...document.querySelectorAll('.PrefsTab__heading')].map(
      (h) => h.textContent,
    );
    expect(headings).toEqual([
      'Prey',
      'Size',
      'Privacy',
      'Spawning',
      'Effects',
      'Backup',
    ]);
  });

  it('keeps an open rule form and its draft when an update drops and restores the rules', () => {
    const view = renderTab();
    fireEvent.click(screen.getByText('2 rules'));
    fireEvent.click(screen.getByText('Add a rule'));
    fireEvent.click(screen.getByText('Condition'));
    expect(
      document.querySelectorAll('.PrefsRuleEditor__condition').length,
    ).toBe(2);
    // An answer without the rules unmounts the list; the next one brings it back.
    view.rerender(
      <PreferencesTab
        page={page as any}
        values={values}
        editorData={editorData({ vore_rules: null })}
      />,
    );
    expect(document.querySelector('.PrefsRuleEditor')).toBeNull();
    view.rerender(
      <PreferencesTab
        page={page as any}
        values={values}
        editorData={editorData()}
      />,
    );
    expect(
      document.querySelectorAll('.PrefsRuleEditor__condition').length,
    ).toBe(2);
    expect(sent).toEqual([]);
  });

  it('records the spontaneous bellies as moved to the belly editor, not on the tab', () => {
    const moved = entries.filter((e) => e.moved_to);
    expect(moved.map((e) => [e.action, e.moved_to])).toEqual([
      ['set_spont_belly', 'belly_editor'],
    ]);
    renderTab();
    const ids = shownRowIds();
    expect([...ids].filter((id) => id.startsWith('spont_'))).toEqual([]);
  });
});
