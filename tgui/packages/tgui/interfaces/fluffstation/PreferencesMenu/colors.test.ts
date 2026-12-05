import { describe, expect, it } from 'bun:test';
import * as colors from './colors';
import { isSlotName, paletteRows, slotColors, slotOf } from './colors';

describe('palette slots', () => {
  it('knows a slot name from a hex', () => {
    expect(isSlotName('primary')).toBe(true);
    expect(isSlotName('extra2')).toBe(true);
    expect(isSlotName('#ffffff')).toBe(false);
    expect(isSlotName('')).toBe(false);
  });
  it('reads the slots from the values, each as a hex', () => {
    const slots = slotColors({ palette_primary: '#AABBCC' });
    expect(slots.primary).toBe('#aabbcc');
    expect(slots.extra2).toBe('#000000');
  });
});

describe('palette rows', () => {
  const slots = slotColors({
    palette_primary: '#111111',
    palette_secondary: '#222222',
  });
  it('lists all five slots with their colours and names', () => {
    const rows = paletteRows(slots, '#999999', null, true);
    expect(rows.map((r) => r.slot)).toEqual([
      'primary',
      'secondary',
      'tertiary',
      'extra1',
      'extra2',
    ]);
    expect(rows[0].color).toBe('#111111');
    expect(rows[0].label).toBe('Primary (skin)');
    expect(rows.some((r) => r.selected)).toBe(false);
  });
  it('selects the linked slot of a field that can link', () => {
    const rows = paletteRows(slots, '#111111', 'secondary', true);
    expect(rows.filter((r) => r.selected).map((r) => r.slot)).toEqual([
      'secondary',
    ]);
  });
  it('selects the slot whose colour a copying field shows', () => {
    const rows = paletteRows(slots, '#222222', null, false);
    expect(rows.filter((r) => r.selected).map((r) => r.slot)).toEqual([
      'secondary',
    ]);
  });
  it('reads a stored link as a slot or nothing', () => {
    expect(slotOf('tertiary')).toBe('tertiary');
    expect(slotOf('#ffffff')).toBeNull();
    expect(slotOf(undefined)).toBeNull();
  });
});

describe('no paint mode', () => {
  it('has no brush in the colour tools or the palette', () => {
    const tools = Object.keys(colors.ColorToolsContext as object);
    expect(tools).not.toContain('brush');
    const names = Object.keys(colors);
    expect(names.some((n) => /brush|paint/i.test(n))).toBe(false);
  });
});

describe('glow levels', () => {
  it('reads a level as a whole number from 0 to 100', () => {
    expect(colors.glowLevel({ eyes_color: 60 }, 'eyes_color')).toBe(60);
    expect(colors.glowLevel({ eyes_color: 140 }, 'eyes_color')).toBe(100);
    expect(colors.glowLevel({ eyes_color: -5 }, 'eyes_color')).toBe(0);
    expect(colors.glowLevel({ eyes_color: 33.6 }, 'eyes_color')).toBe(34);
  });
  it('is 0 for a colour with no level', () => {
    expect(colors.glowLevel({}, 'hair_color')).toBe(0);
    expect(colors.glowLevel(undefined, 'hair_color')).toBe(0);
    expect(colors.glowLevel({ hair_color: 50 }, undefined)).toBe(0);
  });
  it('keeps a palette slot\'s level under its own key', () => {
    expect(colors.glowSlotKey('primary')).toBe('slot:primary');
    expect(colors.glowLevel({ 'slot:extra1': 45 }, colors.glowSlotKey('extra1'))).toBe(45);
  });
  it('names the colour fields that can glow, and not the palette slots or the gradient', () => {
    expect(colors.GLOW_PREF_KEYS.eyes_color).toBe(true);
    expect(colors.GLOW_PREF_KEYS.wing_color3).toBe(true);
    expect(colors.GLOW_PREF_KEYS.palette_primary).toBeUndefined();
    expect(colors.GLOW_PREF_KEYS.grad_color).toBeUndefined();
  });
});
