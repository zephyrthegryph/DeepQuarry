import { describe, expect, it } from 'bun:test';
import { enterSubmits } from './enterSubmits';

describe('enterSubmits', () => {
  it('Enter submits a single-line entry, with or without Shift', () => {
    expect(enterSubmits({ key: 'Enter', shiftKey: false }, false)).toBe(true);
    expect(enterSubmits({ key: 'Enter', shiftKey: true }, false)).toBe(true);
  });
  it('Enter submits a multi-line entry; Shift+Enter is a new line', () => {
    expect(enterSubmits({ key: 'Enter', shiftKey: false }, true)).toBe(true);
    expect(enterSubmits({ key: 'Enter', shiftKey: true }, true)).toBe(false);
  });
  it('other keys never submit', () => {
    expect(enterSubmits({ key: 'a', shiftKey: false }, false)).toBe(false);
    expect(enterSubmits({ key: 'Escape', shiftKey: false }, true)).toBe(false);
  });
});
