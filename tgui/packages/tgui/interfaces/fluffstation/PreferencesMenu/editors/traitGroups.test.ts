import { expect, it } from 'bun:test';
import { traitGroups } from './traitGroups';

const catalog = Object.fromEntries(
  [
    'Brute Resist, Major',
    'Brute Resist',
    'Brute Resist, Minor',
    'Addiction - Coffee',
    'Addiction - Nicotine',
    'Autohiss (Unathi)',
    'Xenochimera: Autohiss (Tajaran)',
    'Minor loneliness vulnerability',
    'Major loneliness vulnerability',
    'Slowdown, Extreme',
    'Slowdown',
    'Slowdown, Major',
  ].map((name, n) => [String(n), { name, cost: n, desc: '', category: 0 }]),
);

it('orders tiers by severity, retains paths and separates species variants', () => {
  const groups = traitGroups(Object.keys(catalog), ['0', '1'], catalog);
  expect(groups[0].choices.map((c) => c.path)).toEqual(['2', '1', '0']);
  expect(groups[1].multiple).toBe(true);
  expect(groups[1].choices.map((c) => c.label)).toEqual(['Coffee', 'Nicotine']);
  expect(groups.slice(2).map((g) => g.name)).toEqual([
    'Autohiss',
    'Xenochimera: Autohiss',
    'Loneliness Vulnerability',
    'Slowdown',
  ]);
  expect(groups.at(-1)?.choices.map((c) => c.label)).toEqual([
    'Standard',
    'Major',
    'Extreme',
  ]);
});

it('never pulls hidden choices from the full metadata table', () => {
  expect(traitGroups(['3'], [], catalog)[0].choices.map((c) => c.path)).toEqual(
    ['3'],
  );
});

it('shows only the distinct part of a variant alongside its group', () => {
  const names = [
    'Allergen Reaction: Increased Intensity',
    'Metabolism, Slow',
    'Liver of Iron',
    'High Strength',
    'Minor loneliness vulnerability',
    'Radiation Resistance',
    'Radiation Immunity',
    'Allergy Reaction: Hives',
  ];
  const entries = Object.fromEntries(
    names.map((name) => [name, { name, cost: 0, desc: '', category: 0 }]),
  );
  expect(
    traitGroups(names, [], entries).flatMap((group) =>
      group.choices.map((c) => c.label),
    ),
  ).toEqual([
    'Increased Intensity',
    'Slow',
    'Iron',
    'High',
    'Minor',
    'Standard',
    'Immunity',
    'Hives',
  ]);
});
