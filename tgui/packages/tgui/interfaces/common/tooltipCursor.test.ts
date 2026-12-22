import { expect, test } from 'bun:test';
import { parseTooltipCursor, tooltipBounds } from './tooltipCursor';

test('native tooltip anchors survive URL encoding and zero pixels', () => {
  const native = parseTooltipCursor('icon-x=0;icon-y=12;screen-loc=7:0,5:12');
  expect(native).toEqual({
    left: 7,
    top: 5,
    enteredX: 0,
    enteredY: 12,
    iconX: 0,
    iconY: 12,
  });
  expect(parseTooltipCursor('left=1&screen-loc=7%3A0%2C5%3A12')).toEqual(
    native,
  );
});

test('missing or malformed anchors never place the last tooltip again', () => {
  expect(parseTooltipCursor('icon-x=7')).toBeNull();
  expect(parseTooltipCursor('screen-loc=CENTER,2')).toBeNull();
  expect(parseTooltipCursor('screen-loc=1,2')?.top).toBe(2);
});

test('hover controls stay clear of the pointer even at every map edge', () => {
  const map = { w: 1100, h: 900, renderedW: 900, renderedH: 900, cols: 15, rows: 15, tile: 32 };
  for (let left = 1; left <= 15; left++) {
    for (let top = 1; top <= 15; top++) {
      const cursor = { left, top, enteredX: 31, enteredY: 0, iconX: 1, iconY: 20 };
      const b = tooltipBounds(cursor, map, 320, 130, 10)!;
      const x = 100 + (left - 1 + 31 / 32) * 60;
      const y = (16 - top) * 60;
      expect(b.x >= 0 && b.y >= 0 && b.x + b.w <= map.w && b.y + b.h <= map.h).toBe(true);
      expect(b.x >= x + 10 || b.x + b.w <= x - 10 || b.y >= y + 10 || b.y + b.h <= y - 10).toBe(true);
      expect(tooltipBounds(cursor, map, 1200, 1000, 10)).toBeNull();
    }
  }
});
