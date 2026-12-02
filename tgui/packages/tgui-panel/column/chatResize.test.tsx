// The chat's top edge (column/Column.tsx): a visible bar over the seam sizes the chat against the entry above it (the stat panel). The
// drag changes the stored height of that entry, stops at the least heights, and the new height is saved with the column's layout.
import './requireContext.testing';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'bun:test';
import {
  act,
  cleanup,
  fireEvent,
  render,
  waitFor,
} from '@testing-library/react';
import { Provider } from 'jotai';
import { store } from '../events/store';

const { Column } = await import('./Column');
const { columnHost } = await import('./host');
const { FIT_MIN, FILL_MIN } = await import('./model');

const byond = (globalThis as any).Byond;
const saved = { sendMessage: byond.sendMessage, winget: byond.winget };
let sent: any[] = [];

beforeAll(() => {
  byond.sendMessage = (type: string, payload: unknown) =>
    sent.push({ type, payload });
  byond.winget = async (id: string, props: unknown) =>
    id === 'rpane.rpanewindow' && props === 'size' ? { x: 600, y: 1000 } : {};
});
afterAll(() => {
  byond.sendMessage = saved.sendMessage;
  byond.winget = saved.winget;
});
afterEach(() => {
  cleanup();
  sent = [];
});

// The host is shared by the column page tests, which find the stat panel and the chat docked: this one leaves them as the page test
// opens them (the chat with the draft it expects).
const update = (name: string, title: string) => ({
  type: 'update',
  payload: {
    config: {
      interface: { name },
      title,
      status: 2,
      user: { name: 'Nick Price', observer: 0 },
    },
    data: name === 'Chat' ? { draft: 'half a sente' } : {},
  },
});

function openBoth() {
  for (const [wid, name, title] of [
    ['col-stat', 'StatPanel', 'Status'],
    ['col-chat', 'Chat', 'Chat'],
  ]) {
    if (columnHost.backends.has(wid)) continue;
    columnHost.receive('col/open', { wid, kind: 'tgui' });
    columnHost.receive('col/msg', { wid, ...update(name, title) });
  }
}

const rect = (top: number, height: number) =>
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

/** Each entry's stored height, by the interface it shows. */
const heights = () =>
  Object.fromEntries(
    columnHost.state.groups.map((g) => [
      columnHost.state.windows[g.active].iface,
      g.height,
    ]),
  );

const CHAT_DRAWN = 600;

const renderColumn = () =>
  render(
    <Provider store={store}>
      <Column />
    </Provider>,
  );

/** Presses the chat's top bar and drags it `dy` px in steps, the pointer captured on the bar as the page does. */
function dragTopBar(page: ReturnType<typeof render>, dy: number) {
  const groups = Array.from(
    page.container.querySelectorAll<HTMLElement>('[data-column-group]'),
  );
  expect(groups).toHaveLength(2);
  // As drawn: the stat panel at its stored height, the chat taking the rest.
  groups[0].getBoundingClientRect = () => rect(0, heights().StatPanel);
  groups[1].getBoundingClientRect = () => rect(heights().StatPanel, CHAT_DRAWN);
  const bar = page.container.querySelector<HTMLElement>(
    '[data-column-grip-top]',
  )!;
  expect(bar).toBeTruthy();
  expect(bar.className).toContain('column-grip--top');
  let captured = -1;
  bar.setPointerCapture = (id: number) => {
    captured = id;
  };
  bar.hasPointerCapture = () => captured >= 0;
  bar.releasePointerCapture = () => {
    captured = -1;
  };
  fireEvent.pointerDown(bar, { button: 0, pointerId: 7, clientY: 500 });
  expect(captured).toBe(7);
  for (let i = 1; i <= 4; i++) {
    fireEvent.pointerMove(bar, { pointerId: 7, clientY: 500 + (dy * i) / 4 });
  }
  fireEvent.pointerUp(bar, { pointerId: 7, clientY: 500 + dy });
  expect(captured).toBe(-1);
}

describe('the chat top resize bar', () => {
  it('sits on the chat only, with the stat panel above it', () => {
    const page = renderColumn();
    act(() => openBoth());
    const bars = page.container.querySelectorAll('[data-column-grip-top]');
    expect(bars).toHaveLength(1);
    expect(bars[0].closest('[data-column-group]')?.className).toContain(
      'column-group--fill',
    );
  });

  it('a drag changes the stat panel entry by the distance, and the chat not at all', () => {
    const page = renderColumn();
    act(() => openBoth());
    const before = heights();
    act(() => dragTopBar(page, 40));
    expect(heights().StatPanel).toBe(before.StatPanel + 40);
    expect(heights().Chat).toBe(before.Chat);
    expect(columnHost.state.groups[0].sized).toBe(true);
    act(() => dragTopBar(page, -25));
    expect(heights().StatPanel).toBe(before.StatPanel + 15);
  });

  it('stops where the chat keeps its least height, and where the entry above keeps its own', () => {
    const page = renderColumn();
    act(() => openBoth());
    const start = heights().StatPanel;
    act(() => dragTopBar(page, 5000));
    // The chat was drawn CHAT_DRAWN tall: it gives all but FILL_MIN.
    expect(heights().StatPanel).toBe(start + CHAT_DRAWN - FILL_MIN);
    act(() => dragTopBar(page, -5000));
    expect(heights().StatPanel).toBe(FIT_MIN);
  });

  it('saves the new height with the column layout', async () => {
    const page = renderColumn();
    act(() => openBoth());
    sent = [];
    act(() => dragTopBar(page, 60));
    const height = heights().StatPanel;
    expect(columnHost.state.saved.StatPanel).toMatchObject({
      height,
      sized: true,
    });
    await waitFor(
      () => {
        const save = sent.find(
          (m) => m.type === 'col/page' && m.payload.type === 'WM-Save',
        );
        expect(save).toBeTruthy();
        expect(JSON.parse(save.payload.payload.layout).StatPanel.height).toBe(
          height,
        );
      },
      { timeout: 3000 },
    );
  });
});
