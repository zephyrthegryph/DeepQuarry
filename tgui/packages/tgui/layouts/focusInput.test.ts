import { afterAll, afterEach, beforeAll, describe, expect, it } from 'bun:test';
import { focusPromptInput } from './focusInput';

const globals = globalThis as any;
let savedByond: unknown;

beforeAll(() => {
  savedByond = globals.Byond;
  globals.Byond = { windowId: 'w', winset: () => {} };
});
afterAll(() => {
  globals.Byond = savedByond;
});

describe('focusPromptInput', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('focuses the entry field of a shown prompt', () => {
    document.body.innerHTML = '<div id="r"><button>x</button><textarea id="t"></textarea></div>';
    focusPromptInput(document.getElementById('r'));
    expect(document.activeElement?.id).toBe('t');
  });
  it('falls back to a focus anchor when there is no field', () => {
    document.body.innerHTML = '<div id="r"><button>x</button><div id="a" tabindex="-1"></div></div>';
    focusPromptInput(document.getElementById('r'));
    expect(document.activeElement?.id).toBe('a');
  });
  it('keeps a field that already has focus', () => {
    document.body.innerHTML = '<div id="r"><input id="i1"><input id="i2"></div>';
    document.getElementById('i2')?.focus();
    focusPromptInput(document.getElementById('r'));
    expect(document.activeElement?.id).toBe('i2');
  });
});
