// The Abilities tab's buttons: text only (no picture next to an ability) and the name wraps instead of being cut off.
import { afterEach, describe, expect, it, mock } from 'bun:test';
import { cleanup, fireEvent, render } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { EmbeddedContext, type EmbeddedBackend } from 'tgui/embedded';
import { AbilitiesTab } from './AbilitiesTab';
import type { AbilitiesData, AbilityEntry } from './abilities';

afterEach(cleanup);

const LONG =
  'Toggle the internal generator of the heavy exploration hardsuit helmet lamp';

const entry = (
  ref: string,
  name: string,
  extra: Partial<AbilityEntry> = {},
): AbilityEntry => ({
  ref,
  id: `Items/${ref}`,
  name,
  desc: `${name} desc`,
  category: 'Items',
  cost: null,
  cooldown: 0,
  toggled: null,
  channel: null,
  refusal: null,
  slot: null,
  ...extra,
});

const data = (abilities: AbilityEntry[]): AbilitiesData => ({
  abilities,
  resources: [],
  slots: 9,
});

describe('AbilitiesTab', () => {
  it('shows each ability as text with no picture', () => {
    const { container } = render(
      <AbilitiesTab
        data={data([entry('a', 'Toggle Flashlight', { slot: 1 })])}
        receivedAt={Date.now()}
      />,
    );
    expect(container.querySelectorAll('.abilities__button').length).toBe(1);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('.abilities__icon')).toBeNull();
    expect(container.querySelector('.abilities__name')?.textContent).toBe(
      'Toggle Flashlight',
    );
    expect(container.querySelector('.abilities__slot')?.textContent).toBe('1');
  });

  it('holds the whole of a long name for the page to wrap', () => {
    const { container } = render(
      <AbilitiesTab
        data={data([entry('a', LONG), entry('b', 'Short')])}
        receivedAt={Date.now()}
      />,
    );
    const names = [...container.querySelectorAll('.abilities__name')].map(
      (node) => node.textContent,
    );
    expect(names).toEqual([LONG, 'Short']);
  });

  it('has no slot badge for an ability without a hotkey', () => {
    const { container } = render(
      <AbilitiesTab
        data={data([entry('a', 'Plain power')])}
        receivedAt={Date.now()}
      />,
    );
    expect(container.querySelector('.abilities__slot')).toBeNull();
  });
});

describe('a click on an ability', () => {
  it('goes through the stat panel window own channel, not the page', () => {
    // The panel is a window of the right-hand column's page: a bare Byond.sendMessage would reach the page, and the server would never see the click.
    const send = mock(() => {});
    const page = mock(() => {});
    const original = Byond.sendMessage;
    Byond.sendMessage = page;
    try {
      const backend = { id: 'statpanel', send } as unknown as EmbeddedBackend;
      const { container } = render(
        <EmbeddedContext.Provider value={backend}>
          <AbilitiesTab
            data={data([entry('ref-1', 'Toggle Flashlight')])}
            receivedAt={Date.now()}
          />
        </EmbeddedContext.Provider>,
      );
      const button = container.querySelector('.abilities__button');
      expect(button).not.toBeNull();
      fireEvent.click(button as Element);
      expect(send).toHaveBeenCalledWith('Abilities-Act', {
        act: 'use',
        ref: 'ref-1',
      });
      expect(page).not.toHaveBeenCalled();
    } finally {
      Byond.sendMessage = original;
    }
  });

  it('in a native window goes out as the window own message', () => {
    const page = mock(() => {});
    const original = Byond.sendMessage;
    Byond.sendMessage = page;
    try {
      const { container } = render(
        <AbilitiesTab
          data={data([entry('ref-2', 'Plain power')])}
          receivedAt={Date.now()}
        />,
      );
      fireEvent.click(container.querySelector('.abilities__button') as Element);
      expect(page).toHaveBeenCalledWith('Abilities-Act', {
        act: 'use',
        ref: 'ref-2',
      });
    } finally {
      Byond.sendMessage = original;
    }
  });
});

describe('the name style', () => {
  it('wraps: no ellipsis and no nowrap on .abilities__name', () => {
    const css = readFileSync(join(import.meta.dir, 'statpanel.scss'), 'utf8');
    const rule = css.match(/\.abilities__name\s*\{([^}]*)\}/);
    expect(rule).not.toBeNull();
    const body = rule?.[1] ?? '';
    expect(body).not.toContain('nowrap');
    expect(body).not.toContain('ellipsis');
    expect(body).toContain('overflow-wrap');
    expect(css).not.toContain('.abilities__icon');
  });
});
