import { expect, test } from 'bun:test';
import { parseTooltipCursor } from './tooltipCursor';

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
