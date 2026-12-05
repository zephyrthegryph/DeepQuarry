import { describe, expect, test } from 'bun:test';
import {
  chipText,
  chipTone,
  inspectSubtitle,
  opHint,
  opKeysText,
  orderedOps,
  portraitScale,
} from './inspect';

describe('inspectSubtitle', () => {
  test('joins the parts it was given, upper case', () => {
    expect(inspectSubtitle('Human', 'Site Manager', 'Adjacent')).toBe(
      'HUMAN · SITE MANAGER · ADJACENT',
    );
  });
  test('leaves out missing parts', () => {
    expect(inspectSubtitle('Object', null, '3 tiles')).toBe('OBJECT · 3 TILES');
    expect(inspectSubtitle()).toBe('');
  });
});

describe('chips', () => {
  test('text is label and state', () => {
    expect(chipText({ label: 'R ARM', state: 'MISSING', tone: 'danger' })).toBe(
      'R ARM: MISSING',
    );
  });
  test('unknown tones read as info', () => {
    expect(chipTone('danger')).toBe('danger');
    expect(chipTone('warning')).toBe('warning');
    expect(chipTone('whatever')).toBe('info');
  });
});

describe('portraitScale', () => {
  test('scales by whole multiples that fit the budget', () => {
    expect(portraitScale(32, 32)).toBe(5);
    expect(portraitScale(32, 64)).toBe(2);
    expect(portraitScale(64, 32, 200)).toBe(3);
  });
  test('never below 1 and never fractional', () => {
    expect(portraitScale(500, 500)).toBe(1);
    expect(portraitScale(0, 0)).toBe(1);
  });
});

describe('actions', () => {
  const open = { id: 'open', name: 'Open', enabled: true, keys: ['Click'] };
  const weld = {
    id: 'weld',
    name: 'Weld shut',
    enabled: false,
    reason: 'needs a welder',
    desc: 'Seal it.',
  };
  const turn = { id: 'turn', name: 'Rotate', enabled: true, keys: [] };
  test('available rows come first, each group in the order sent', () => {
    expect(orderedOps([weld, open, turn]).map((row) => row.id)).toEqual([
      'open',
      'turn',
      'weld',
    ]);
    expect(orderedOps(undefined)).toEqual([]);
  });
  test('the shortcut line joins the keys, none when there are none', () => {
    expect(opKeysText(['Alt-click', 'V'])).toBe('Alt-click · V');
    expect(opKeysText([])).toBeNull();
    expect(opKeysText(undefined)).toBeNull();
  });
  test('a refused row hovers its reason, an open one its description', () => {
    expect(opHint(weld)).toBe('needs a welder');
    expect(opHint({ ...open, desc: 'Open it.' })).toBe('Open it.');
    expect(opHint(open)).toBeUndefined();
  });
});
