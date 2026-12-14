// The right-hand column's page as the client loads it (happy-dom): the stat panel and the chat dock as tgui windows, a
// docked interface renders from its own messages, drops are judged in the page, and nothing logs an error.
import './requireContext.testing';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'bun:test';
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { Provider } from 'jotai';
import { store } from '../events/store';
import { userDataAtom } from '../game/atoms';

const { Column } = await import('./Column');
const { columnHost } = await import('./host');
const { bus } = await import('../events/listeners');
const { lastShownSequence } = await import('../chat/handlers');

const byond = (globalThis as any).Byond;
const saved = {
  sendMessage: byond.sendMessage,
  winget: byond.winget,
  error: console.error,
};
let sent: any[] = [];
let errors: unknown[][] = [];

/** The main window and the column as BYOND reports them: a 2000x1000 client area, the column its right 600 px. */
async function winget(id: string, props: unknown) {
  if (id === 'mainwindow') {
    return {
      pos: { x: 0, y: 0 },
      'outer-size': { x: 2000, y: 1000 },
      size: { x: 2000, y: 1000 },
      'inner-size': { x: 2000, y: 1000 },
      'is-maximized': false,
    };
  }
  // The page's address (reconnect.tsx polls it): none in a test.
  if (props === 'url') {
    return '';
  }
  if (id === 'rpane.rpanewindow' && props === 'size') {
    return { x: 600, y: 1000 };
  }
  return {};
}

beforeAll(() => {
  byond.sendMessage = (type: string, payload: unknown) =>
    sent.push({ type, payload });
  byond.winget = winget;
  console.error = (...args: unknown[]) => {
    errors.push(args);
  };
});
afterAll(() => {
  byond.sendMessage = saved.sendMessage;
  byond.winget = saved.winget;
  console.error = saved.error;
});
afterEach(() => {
  cleanup();
  sent = [];
});

const msg = (type: string, payload: unknown) => ({ type, payload });

/** The server opens the stat panel as a docked tgui window (stat_panel_window.dm): a column window whose first update names it. */
function openStatPanel() {
  if (!columnHost.backends.has('col-stat')) {
    columnHost.receive('col/open', { wid: 'col-stat', kind: 'tgui' });
  }
  columnHost.receive('col/msg', {
    wid: 'col-stat',
    ...msg('update', {
      config: {
        interface: { name: 'StatPanel' },
        title: 'Status',
        status: 2,
        user: { name: 'Nick Price', observer: 0 },
      },
      static_data: { initial_status: ['Map: Southern Cross'] },
      data: {},
    }),
  });
}

/** The server opens the chat as a docked tgui window (chat_ui.dm), after the stat panel, with the draft it kept. */
function openChat(draft = '') {
  if (columnHost.backends.has('col-chat')) return;
  columnHost.receive('col/open', { wid: 'col-chat', kind: 'tgui' });
  columnHost.receive('col/msg', {
    wid: 'col-chat',
    ...msg('update', {
      config: {
        interface: { name: 'Chat' },
        title: 'Chat',
        status: 2,
        user: { name: 'Nick Price', observer: 0 },
      },
      data: { draft },
    }),
  });
}

function renderPage() {
  return render(
    <Provider store={store}>
      <Column />
    </Provider>,
  );
}

describe('the column page', () => {
  it('renders the chat in its window, the stat panel docked above it, and a docked PDA from its own messages', async () => {
    errors = [];
    const page = renderPage();
    act(() => openStatPanel());
    act(() => openChat('half a sente'));
    // Its own protocol: the verbs it is sent reach its store through its window.
    act(() => {
      columnHost.receive('col/msg', {
        wid: 'col-stat',
        ...msg('init_verbs', { verblist: [['IC', 'Say', 'say']] }),
      });
    });
    const groups = () =>
      Array.from(page.container.querySelectorAll('[data-column-group]'));
    expect(groups()).toHaveLength(2);
    // The stat panel (the real StatPanel interface) docks first; the chat fills the rest below.
    // The resident routes render from the first payload without a chunk or tab request.
    expect(groups()[0].textContent).toContain('Status');
    expect(groups()[0].textContent).toContain('Map: Southern Cross');
    expect(groups()[1].querySelector('.ChatTabs')).toBeTruthy();
    act(() => {
      columnHost.receive('col/msg', {
        wid: 'col-stat',
        ...msg('update_stat', { global_data: ['Round Time: 2'] }),
      });
    });
    expect(groups()[0].textContent).toContain('Round Time: 2');
    await waitFor(
      () =>
        expect(
          groups()[0].querySelector('.EmbeddedInterface .stat-root'),
        ).toBeTruthy(),
      { timeout: 5000 },
    );
    // Its views are its own tab row, as in a native window.
    expect(groups()[0].querySelector('.stat-views')?.textContent).toContain(
      'Status',
    );
    // The chat (the real Chat interface, the tgui-panel chat inside): its tab row and its input, filling the rest below.
    await waitFor(
      () =>
        expect(
          groups()[1].querySelector('.EmbeddedInterface .ChatTabs'),
        ).toBeTruthy(),
      { timeout: 5000 },
    );
    const input =
      groups()[1].querySelector<HTMLInputElement>('[data-chat-input]');
    expect(input).toBeTruthy();
    expect(groups()[1].className).toContain('column-group--fill');
    // It starts with the draft the server kept, and asks for what it has not shown.
    expect(input!.value).toBe('half a sente');
    act(() => input!.focus());
    expect(sent.filter((m) => m.type === 'open')).toHaveLength(1);
    act(() => input!.blur());
    // The real page bus can receive the welcome before telemetry has supplied
    // the player, so no saved log can have finished loading yet.
    act(() => {
      bus.dispatch({
        type: 'chat/message',
        payload: JSON.stringify({
          sequence: (lastShownSequence() ?? -1) + 1,
          content: { html: '<span class="notice">Welcome to the station</span>' },
        }),
      });
    });
    expect(groups()[1].querySelector('.Chat')?.textContent).toContain(
      'Welcome to the station',
    );
    // Replay is already underway before telemetry allows storage to load.
    expect(
      sent.filter(
        (m) => m.payload?.wid === 'col-chat' && m.payload.type === 'chat/ready',
      ),
    ).toHaveLength(1);
    act(() => store.set(userDataAtom, { ckey: 'nick', token: '' }));
    await waitFor(
      () =>
        expect(
          sent
            .filter((m) => m.payload?.wid === 'col-chat')
            .map((m) => m.payload.type),
        ).toContain('chat/ready'),
      { timeout: 6000 },
    );
    // A docked PDA: opened by the server, named and drawn from its own update.
    act(() => columnHost.receive('col/open', { wid: 'col-7', kind: 'tgui' }));
    // Opening the transport must not insert an empty frame above the chat.
    expect(groups()).toHaveLength(2);
    act(() => {
      columnHost.receive('col/msg', {
        wid: 'col-7',
        ...msg('update', {
          config: { interface: { name: 'Pda' }, title: 'PDA', status: 2 },
          data: {
            owner: 'Nick Price',
            ownjob: 'Site Manager',
            idInserted: 1,
            idLink: 'Nick Price, Site Manager',
            useRetro: 0,
            touch_silent: 0,
            cartridge_name: '',
            stationTime: '14:07',
            app: {
              name: 'Main Menu',
              icon: 'home',
              template: 'pda_main_menu',
              has_back: 0,
              is_home: 1,
            },
            categories: [],
            apps: {},
            pai: 0,
            notifying: {},
          },
        }),
      });
    });
    await waitFor(() =>
      expect(page.container.querySelector('.EmbeddedInterface')).toBeTruthy(),
    );
    // The real PDA, drawn from its own data (its header shows the owner).
    await waitFor(
      () => expect(page.container.textContent).toContain('Nick Price'),
      { timeout: 5000 },
    );
    // Its act goes out on its own window id.
    act(() => {
      columnHost.backends.get('col-7')?.send('act/select', { app: 'notes' });
    });
    expect(sent.at(-1)).toEqual({
      type: 'col/msg',
      payload: { wid: 'col-7', type: 'act/select', payload: { app: 'notes' } },
    });
    expect(
      sent.filter((m) => m.payload?.wid === 'col-7').map((m) => m.payload.type),
    ).toContain('ready');
    // Its float and close buttons are on its header.
    const pda = groups().find((g) => g.textContent?.includes('PDA'))!;
    expect(pda.querySelectorAll('.Button').length).toBeGreaterThanOrEqual(3);
    expect(errors).toEqual([]);
    act(() => columnHost.receive('col/close', { wid: 'col-7' }));
    expect(groups().some((g) => g.textContent?.includes('PDA'))).toBe(false);
  });
});

describe('a native window dropped on the column', () => {
  const answered = () =>
    sent.filter((m) => m.type === 'col/page' && m.payload.type === 'WM-Drop');

  it('docks at the exact list index the drop point falls at, judged in the page', async () => {
    const page = renderPage();
    act(() => openStatPanel());
    act(() => openChat());
    // Whatever an earlier test docked is closed but the stat panel and the chat.
    act(() => {
      for (const wid of [...columnHost.backends.keys()].filter(
        (w) => w !== 'col-stat' && w !== 'col-chat',
      )) {
        columnHost.receive('col/close', { wid });
      }
    });
    // The column fills the page (its screen rect: x 1400-2000, y 0-1000 at ratio 1): the stat panel 0-400, the chat 403-1000.
    const entries = Array.from(
      page.container.querySelectorAll<HTMLElement>('[data-column-group]'),
    );
    expect(entries).toHaveLength(2);
    const place = (node: HTMLElement, top: number, height: number) => {
      node.getBoundingClientRect = () =>
        ({
          top,
          height,
          bottom: top + height,
          left: 0,
          right: 600,
          width: 600,
          x: 0,
          y: top,
        }) as DOMRect;
    };
    place(entries[0], 0, 400);
    place(entries[1], 403, 597);
    const dropAt = async (y: number) => {
      sent = [];
      columnHost.receive('col/drop-check', {
        wid: 'tgui-window-3',
        x: 1500,
        y,
      });
      await waitFor(() => expect(answered()).toHaveLength(1));
      return answered()[0].payload.payload;
    };
    // Above the stat panel's middle: first in the list.
    expect(await dropAt(100)).toEqual({ wid: 'tgui-window-3', index: 0 });
    // Below the stat panel's middle, above the chat's: between them.
    expect(await dropAt(300)).toEqual({ wid: 'tgui-window-3', index: 1 });
    // Below the chat's middle: last.
    expect(await dropAt(900)).toEqual({ wid: 'tgui-window-3', index: 2 });
    // The drop hint names the index the drop at the same point uses, shows none outside the column, and clears on null.
    for (const y of [100, 300, 900]) {
      const index = (await dropAt(y)).index;
      columnHost.receive('col/drop-hint', { x: 1500, y });
      await waitFor(() => expect(columnHost.hint).toBe(index));
    }
    columnHost.receive('col/drop-hint', { x: 300, y: 500 });
    await waitFor(() => expect(columnHost.hint).toBeNull());
    columnHost.receive('col/drop-hint', { x: 1500, y: 100 });
    await waitFor(() => expect(columnHost.hint).toBe(0));
    columnHost.receive('col/drop-hint', null);
    await waitFor(() => expect(columnHost.hint).toBeNull());
  });

  it('does nothing for a drop over the map', async () => {
    columnHost.receive('col/drop-check', {
      wid: 'tgui-window-3',
      x: 300,
      y: 500,
    });
    // The check measures the column, then answers nothing for a point outside it; the log line is profiling-only.
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(sent.some((m) => m.payload?.type === 'WM-Log')).toBe(false);
    expect(answered()).toHaveLength(0);
  });
});

describe('reordering the column', () => {
  it('keeps every entry mounted: the stat panel is the same page node after a move', async () => {
    const page = renderPage();
    act(() => openStatPanel());
    act(() => openChat());
    const groups = () =>
      Array.from(
        page.container.querySelectorAll<HTMLElement>('[data-column-group]'),
      );
    await waitFor(
      () => expect(groups()[0].querySelector('.stat-root')).toBeTruthy(),
      { timeout: 5000 },
    );
    const stat = groups()[0];
    const body = stat.querySelector('.stat-root');
    const statId = stat.dataset.columnGroup!;
    act(() =>
      columnHost.dispatch({ type: 'moveGroup', group: statId, index: 2 }),
    );
    // The list order changed: the stat panel is now last.
    expect(groups().at(-1)?.dataset.columnGroup).toBe(statId);
    // It moved; it was not unmounted and drawn again from its loading state.
    expect(groups().at(-1)).toBe(stat);
    expect(stat.querySelector('.stat-root')).toBe(body);
  });
});
