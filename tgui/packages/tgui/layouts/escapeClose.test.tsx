// Escape closes the focused window (layouts/Window.tsx EscapeCloses); a text field takes its own Escape first.
(globalThis as any).__TGUI_WINDOW_GEOMETRY_MANIFEST__ ??= {};

import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, render } from '@testing-library/react';
import { KeyEvent } from 'tgui-core/events';

const { configAtom, store, suspendedAtom } = await import('../events/store');
const { resetReveal } = await import('../reveal');
const { startKeyPassthrough, stopKeyPassthrough } = await import('../hotkeys');
const { Window, escapeClosesWindow } = await import('./Window');

const saved = {
  winset: Byond.winset,
  winget: Byond.winget,
  send: Byond.sendMessage,
};
let listening = false;
afterEach(() => {
  cleanup();
  if (listening) stopKeyPassthrough();
  listening = false;
  Byond.winset = saved.winset;
  Byond.winget = saved.winget;
  Byond.sendMessage = saved.send;
  store.set(suspendedAtom, Date.now());
  resetReveal();
});

const key = (code: number, init: KeyboardEventInit = {}, type = 'keydown') =>
  new KeyEvent(
    new KeyboardEvent(type, { keyCode: code, cancelable: true, ...init }),
    type as 'keydown',
  );

describe('escapeClosesWindow', () => {
  it('closes on a plain Escape press', () => {
    expect(escapeClosesWindow(key(27), true)).toBe(true);
  });
  it('does nothing for another key, a release, a held key or a modified press', () => {
    expect(escapeClosesWindow(key(13), true)).toBe(false);
    expect(escapeClosesWindow(key(27, {}, 'keyup'), true)).toBe(false);
    expect(escapeClosesWindow(key(27, { ctrlKey: true }), true)).toBe(false);
    const held = new KeyEvent(
      new KeyboardEvent('keydown', { keyCode: 27 }),
      'keydown',
      true,
    );
    expect(escapeClosesWindow(held, true)).toBe(false);
  });
  it('leaves the key to a control that took it, and to a window that cannot close', () => {
    const taken = key(27);
    taken.event.preventDefault();
    expect(escapeClosesWindow(taken, true)).toBe(false);
    expect(escapeClosesWindow(key(27), false)).toBe(false);
  });
});

const config = () =>
  ({
    interface: { name: 'Probe', layout: '' },
    title: 'Probe',
    status: 2,
    user: { name: 'Nick', observer: 0 },
    window: {
      key: 'Probe-main',
      size: [400, 300],
      fancy: true,
      locked: false,
      scale: false,
      prewarmed: false,
      generation: 1,
      native_shell: true,
      docked: false,
      float_at: null,
      dockable: false,
    },
    client: { ckey: 'n', address: '', computer_id: '', profiling: false },
  }) as any;

function open(canClose = true, fitted = false) {
  const sent: string[] = [];
  const sets: Record<string, unknown>[] = [];
  Byond.winset = ((_id: string, props: Record<string, unknown>) =>
    sets.push(props)) as any;
  Byond.winget = (async () => ({})) as any;
  Byond.sendMessage = ((type: string) => sent.push(type)) as any;
  store.set(suspendedAtom, false);
  store.set(configAtom, config());
  startKeyPassthrough();
  listening = true;
  const view = render(
    <Window title="Probe" width={400} height={300} canClose={canClose} fitted={fitted}>
      <Window.Content>
        <input data-testid="field" />
        <span>body</span>
      </Window.Content>
    </Window>,
  );
  return { sent, sets, view };
}

// A press and its release: the page's key state would read a second press without one as the key held.
const press = (target: Element, code = 27) =>
  act(() => {
    for (const type of ['keydown', 'keyup']) {
      target.dispatchEvent(
        new KeyboardEvent(type, {
          keyCode: code,
          bubbles: true,
          cancelable: true,
        }),
      );
    }
  });

describe('Escape in a window', () => {
  it('closes the window like its close button', () => {
    const { sent, sets } = open();
    press(document.body);
    expect(sent).toContain('suspend');
    expect(sets.some((s) => s['is-visible'] === false)).toBe(true);
  });

  it('does not close a window that cannot be closed', () => {
    const { sent } = open(false);
    press(document.body);
    expect(sent).not.toContain('suspend');
  });

  it('never closes a fitted window (the lobby, the chat, the side panel have no frame of their own)', () => {
    const { sent, view } = open(true, true);
    press(document.body);
    expect(sent).not.toContain('suspend');
    expect(view.getByText('body')).toBeTruthy();
  });

  it('does not close it from a text field: the field takes the key first', () => {
    const { sent, view } = open();
    press(view.getByTestId('field'));
    expect(sent).not.toContain('suspend');
    // The field blurred; the next press, on the page, closes.
    press(document.body);
    expect(sent).toContain('suspend');
  });
});
