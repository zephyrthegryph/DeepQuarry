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
import { createEmbeddedBackend, EmbeddedContext } from 'tgui/embedded';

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

describe('native character setup', () => {
  it('keeps a local choice while another tab is being delivered', async () => {
    const data = {
      open_category: 'appearance',
      category_index: ['appearance', 'identity'],
      catalog_cache_key: 'native-owner',
      current_values: { animations_toggle: 0 },
    };
    const appearance = {
      category: 'appearance',
      groups: [
        {
          group: 'style',
          items: [
            {
              type: 'widget',
              key: 'animations_toggle',
              widget: 'boolean',
              props: {},
            },
            { type: 'editor', key: 'body_markings' },
          ],
        },
      ],
    };
    store.set(gameDataAtom, { ...data, category_patch: { appearance } });
    render(<Host />);
    const toggle = () =>
      screen.getByText('Animate').closest('[role=switch]') as HTMLElement;
    fireEvent.click(toggle());
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    expect(screen.getByText(/awaiting confirmation/)).toBeTruthy();
    await deliver({
      ...data,
      category_patch: { identity: { category: 'identity', groups: [] } },
    });
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    await deliver({ ...data, current_values: { animations_toggle: 1 } });
    expect(screen.queryByText(/awaiting confirmation/)).toBeNull();
  });
});

describe('embedded character setup', () => {
  it('shows picks while the server is stalled, retains conflicting edits and scopes previews by character', async () => {
    const backend = createEmbeddedBackend('preferences', (type, payload) =>
      sent.push([type, payload]),
    );
    const EmbeddedHost = () => {
      useAtomValue(backendStateAtom, { store: backend.store });
      return (
        <EmbeddedContext.Provider value={backend}>
          <CharacterSetup />
        </EmbeddedContext.Provider>
      );
    };
    const page = {
      category: 'appearance',
      groups: [
        {
          group: 'style',
          items: [
            {
              type: 'widget',
              key: 'animations_toggle',
              widget: 'boolean',
              props: {},
            },
            { type: 'editor', key: 'body_markings' },
          ],
        },
      ],
    };
    const data = {
      open_category: 'appearance',
      category_index: ['appearance', 'identity'],
      catalog_cache_key: 'owner-a',
      character_preview_version: 2,
      current_values: { animations_toggle: 0 },
    };
    const deliver = (patch: Record<string, unknown>) =>
      backend.store.set(gameDataAtom, { ...data, ...patch });
    deliver({
      category_patch: {
        appearance: page,
        identity: { category: 'identity', groups: [] },
      },
      character_preview_assets: { south: 'abc' },
    });
    const { container } = render(<EmbeddedHost />);
    const toggle = () =>
      screen.getByText('Animate').closest('[role=switch]') as HTMLElement;
    fireEvent.click(toggle());
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    expect(sent).toContainEqual([
      'act/update_preference',
      {
        key: 'animations_toggle',
        value: true,
        owner: 'owner-a',
        edit: expect.any(Number),
      },
    ]);
    expect(screen.getByText(/awaiting confirmation/)).toBeTruthy();
    const edit = sent.find(
      ([action]) => action === 'act/update_preference',
    )?.[1];
    const reply = (owner: string) =>
      rtlAct(async () => {
        for (const receive of backend.listeners)
          receive('preference/result', { ...edit, owner, accepted: false });
      });
    await reply('different-owner');
    expect(screen.queryByText(/Edit declined/)).toBeNull();
    await reply('owner-a');
    expect(screen.getByText(/Edit declined/)).toBeTruthy();
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    await rtlAct(async () => {
      deliver({});
    });
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    fireEvent.click(screen.getByText('Show server values'));
    expect(toggle().getAttribute('aria-checked')).toBe('false');
    fireEvent.click(toggle());
    await rtlAct(async () => {
      deliver({ current_values: { animations_toggle: 1 } });
    });
    expect(screen.queryByText(/awaiting confirmation/)).toBeNull();
    expect(toggle().getAttribute('aria-checked')).toBe('true');
    await rtlAct(async () => {
      deliver({
        character_preview_version: 3,
        character_preview_assets: { south: 'fresh' },
      });
      deliver({ character_preview_version: 3 });
    });
    expect(
      container.querySelector('img[src="data:image/png;base64,fresh"]'),
    ).toBeTruthy();
    fireEvent.click(toggle());
    await rtlAct(async () => {
      deliver({ catalog_cache_key: 'owner-b' });
    });
    expect(screen.queryByText(/awaiting confirmation/)).toBeNull();
    expect(
      container.querySelector('img[src="data:image/png;base64,fresh"]'),
    ).toBeNull();
    expect(screen.queryByText('Animate')).toBeNull();
    fireEvent.click(screen.getByText('Close'));
    expect(sent.at(-1)?.[0]).toBe('close');
  });
});

it('offers a slot-specific retry only for failed writes and protects unreadable saves', async () => {
  const base = {
    ...fixture(),
    catalog_cache_key: 'slot',
    saved_notification: true,
  };
  store.set(gameDataAtom, { ...base, persistence: 'failed' });
  render(<Host />);
  expect(screen.queryByText('Saved')).toBeNull();
  fireEvent.click(screen.getByText('Retry save'));
  expect(sent).toContainEqual(['save', { owner: 'slot' }]);
  await deliver({ ...base, persistence: 'unreadable' });
  expect(screen.queryByText('Retry save')).toBeNull();
  expect(screen.getByText(/Writes blocked/)).toBeTruthy();
  await deliver({ ...base, persistence: 'memory' });
  expect(screen.queryByText('Save')).toBeNull();
  await deliver({ ...base, persistence: 'available' });
  expect(screen.getByText('Saved')).toBeTruthy();
});
