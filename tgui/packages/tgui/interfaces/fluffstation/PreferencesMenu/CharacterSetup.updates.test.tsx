// The character setup window across server updates: an editor's local state (the rules panel's open "Add a rule" form and the rule
// being edited) survives a data update, a structure patch and a prefetch answer, and a tab the server says has no page is dropped and
// never asked for again.
import { afterEach, describe, expect, it, mock } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  cleanup,
  fireEvent,
  render,
  act as rtlAct,
  screen,
} from '@testing-library/react';
import { useAtomValue } from 'jotai';

const sent: [string, Record<string, unknown> | undefined][] = [];
mock.module('../../../events/act', () => ({
  sendAct: (action: string, payload?: Record<string, unknown>) =>
    sent.push([action, payload]),
}));
const { backendStateAtom, gameDataAtom, store } = await import(
  'tgui/events/store'
);
const { CharacterSetup, visibleTabs } = await import('./CharacterSetup');

/// Re-renders on every store change, as the routed window does.
const Host = () => {
  useAtomValue(backendStateAtom, { store });
  return <CharacterSetup />;
};

afterEach(() => {
  cleanup();
  sent.length = 0;
});

const fixture = () =>
  JSON.parse(
    readFileSync(
      resolve(
        import.meta.dir,
        '../../__fixtures__/windows/PreferencesMenu.vore_rules.json',
      ),
      'utf8',
    ),
  );

const deliver = (payload: Record<string, unknown>) =>
  rtlAct(async () => {
    store.set(gameDataAtom, payload);
  });

/// The updates a window gets while a tab is open: plain data (a preview push), a structure patch of the open tab (a species change), and
/// a prefetch answer for another tab.
const updates = (base: Record<string, any>) => {
  const page = base.pref_categories[0];
  const copy = <T,>(x: T): T => JSON.parse(JSON.stringify(x));
  return [
    {
      ...base,
      pref_categories: undefined,
      editor_data: copy(base.editor_data),
    },
    {
      ...base,
      pref_categories: undefined,
      structure_version: 2,
      category_patch: { preferences: copy(page) },
      editor_data: copy(base.editor_data),
    },
    {
      ...base,
      pref_categories: undefined,
      structure_version: 2,
      category_patch: {
        identity: {
          category: 'identity',
          groups: [
            {
              group: 'name',
              items: [
                {
                  type: 'widget',
                  key: 'real_name',
                  label: 'Name',
                  widget: 'text',
                  props: {},
                },
              ],
            },
          ],
        },
      },
    },
  ];
};

const conditionRows = () => screen.queryAllByText('Their size').length;

describe('the character setup across updates', () => {
  it('keeps the open "Add a rule" form and what was put in it', async () => {
    const base = fixture();
    store.set(gameDataAtom, base);
    render(<Host />);
    // The Preferences tab opens a consent row's rules inline.
    fireEvent.click(screen.getAllByText(/^\d+ rules?$/)[0]);
    fireEvent.click(screen.getAllByText('Add a rule')[0]);
    fireEvent.click(screen.getByText('Condition'));
    expect(document.querySelector('.PrefsRuleEditor')).toBeTruthy();
    const rows = conditionRows();
    expect(rows).toBeGreaterThan(0);
    for (const payload of updates(base)) {
      await deliver(payload);
      expect(document.querySelector('.PrefsRuleEditor')).toBeTruthy();
      expect(conditionRows()).toBe(rows);
    }
  });

  it('keeps the rule being edited and its changes', async () => {
    const base = fixture();
    store.set(gameDataAtom, base);
    const { container } = render(<Host />);
    fireEvent.click(screen.getByText('2 rules'));
    const pen = container.querySelector('.fa-pen')?.closest('.Button');
    expect(pen).toBeTruthy();
    fireEvent.click(pen as Element);
    expect(document.querySelector('.PrefsRuleEditor')).toBeTruthy();
    fireEvent.click(screen.getByText('Condition'));
    const rows = conditionRows();
    for (const payload of updates(base)) {
      await deliver(payload);
      expect(document.querySelector('.PrefsRuleEditor')).toBeTruthy();
      expect(conditionRows()).toBe(rows);
    }
  });

  it('drops a tab the server says has no page, opens the first, and never asks for it again', async () => {
    const base = fixture();
    store.set(gameDataAtom, {
      ...base,
      open_category: 'identity',
      category_index: ['identity', 'preferences', 'game'],
    });
    render(<Host />);
    fireEvent.click(screen.getByText('Game'));
    expect(
      sent.some(([a, p]) => a === 'select_category' && p?.category === 'game'),
    ).toBe(true);
    await deliver({
      ...base,
      open_category: 'identity',
      category_index: ['identity', 'preferences', 'game'],
      gone_categories: ['game'],
    });
    expect(screen.queryByText('Game')).toBeNull();
    sent.length = 0;
    await rtlAct(async () => {
      await new Promise((r) => setTimeout(r, 2300));
    });
    expect(sent.filter(([, p]) => p?.category === 'game')).toEqual([]);
  });

  it('lists only the tabs that are not gone', () => {
    expect(visibleTabs(['identity', 'game'], new Set(['game']))).toEqual([
      'identity',
    ]);
  });
});
