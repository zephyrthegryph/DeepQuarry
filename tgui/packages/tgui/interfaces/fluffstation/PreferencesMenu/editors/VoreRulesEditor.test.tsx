import { afterEach, describe, expect, it, mock } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';

const sent: [string, Record<string, unknown> | undefined][] = [];
mock.module('../../../../events/act', () => ({
  sendAct: (action: string, payload?: Record<string, unknown>) =>
    sent.push([action, payload]),
}));

const { VoreRulesEditor } = await import('./VoreRulesEditor');

afterEach(() => {
  cleanup();
  sent.length = 0;
});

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
    {
      id: 'actor_species',
      label: 'Their species is',
      args: [],
      amounts: [],
      amount_mode: 0,
    },
  ],
  species: ['Human', 'Teshari'],
  caps: { rules: 8, global_rules: 8, conditions: 4, species: 8 },
};
const data = {
  global_rules: [],
  mechanics: [
    {
      id: 'devour',
      name: 'Be eaten',
      group: 'vore',
      setting: 1,
      can_ask: true,
      rules: [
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
      ],
    },
  ],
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

describe('the rules panel of the Preferences tab', () => {
  it('shows each rule as a readable sentence and the tester answer', () => {
    render(<VoreRulesEditor data={data} />);
    expect(
      screen.getByText('Refuse when their size is larger than mine.'),
    ).toBeDefined();
    expect(screen.getByText('Allow when they are a player.')).toBeDefined();
    expect(screen.getByText('Refused')).toBeDefined();
  });

  it('sends the order change of a rule', () => {
    render(<VoreRulesEditor data={data} />);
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

  it('builds a new rule from the menu and sends it as data', () => {
    render(<VoreRulesEditor data={data} />);
    fireEvent.click(screen.getByText(/Every mechanic/));
    fireEvent.click(screen.getAllByText('Add a rule')[0]);
    fireEvent.click(screen.getByText('Save rule'));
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

  it('shows the allow and block lists and removes a name', () => {
    render(<VoreRulesEditor data={data} />);
    expect(screen.getByText('Pin Tester')).toBeDefined();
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

  it('shows two characters of one name as two rows, and marks an old name-only entry', () => {
    render(<VoreRulesEditor data={data} />);
    expect(screen.getAllByText('Sam Twin').length).toBe(2);
    expect(screen.getByText('(needs re-adding)')).toBeDefined();
    expect(screen.getByText(/saved with its name only/)).toBeDefined();
  });
});
