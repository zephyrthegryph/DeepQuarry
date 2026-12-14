import { afterEach, describe, expect, it } from 'bun:test';
import { DOCK_SAVE_MAX } from '../column/model';
import { LayoutPreference } from './persistence';

const alice = 'a'.repeat(32);
const bob = 'b'.repeat(32);
const key = `fluff-column-${alice}`;
const layout = (height: number, dock = true) =>
  JSON.stringify({ Chat: { group: 'chat', height, dock } });

afterEach(() => window.localStorage.removeItem(key));

describe('local column preferences', () => {
  it('restores an unsynced resize only for the same account and unchanged server layout', () => {
    new LayoutPreference(alice, layout(200)).remember(layout(451));
    expect(new LayoutPreference(alice, layout(200)).restore().Chat.height).toBe(
      451,
    );
    expect(new LayoutPreference(bob, layout(200)).restore().Chat.height).toBe(
      200,
    );
    expect(new LayoutPreference(alice, layout(300)).restore().Chat.height).toBe(
      300,
    );
    expect(
      new LayoutPreference(undefined, layout(200)).restore().Chat.height,
    ).toBe(200);
  });

  it('does not turn a stale local placement into a pop-out', () => {
    new LayoutPreference(alice, layout(200)).remember(layout(451, false));
    expect(
      new LayoutPreference(alice, layout(200)).restore().Chat,
    ).toMatchObject({ dock: true, height: 451 });
  });

  it('falls back on invalid storage or an oversized layout', () => {
    window.localStorage.setItem(key, '{');
    const preference = new LayoutPreference(alice, layout(200));
    preference.remember('x'.repeat(DOCK_SAVE_MAX + 1));
    expect(preference.restore().Chat.height).toBe(200);
    expect(window.localStorage.getItem(key)).toBe('{');
  });
});
