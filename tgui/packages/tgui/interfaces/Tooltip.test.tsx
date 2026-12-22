import { expect, test } from 'bun:test';
import { act, render } from '@testing-library/react';
import { gameDataAtom, store } from 'tgui/events/store';
import { Tooltip } from './Tooltip';

test('pagehide closes a map hover even if the old map size arrives later', async () => {
  const saved = {
    winset: Byond.winset,
    winget: Byond.winget,
    data: store.get(gameDataAtom),
  };
  const visible: boolean[] = [];
  let finish!: (v: { x: number; y: number }) => void;
  const metrics = new Promise<{ x: number; y: number }>((resolve) => {
    finish = resolve;
  });
  Byond.winget = (() => metrics) as typeof Byond.winget;
  Byond.winset = ((_id: string, props: Record<string, boolean>) => {
    visible.push(props['is-visible']);
  }) as typeof Byond.winset;
  store.set(gameDataAtom, {
    visible: 1,
    control: 'mapwindow.tooltip',
    title: 'Chair',
    theme: 'midnight',
    cursor_params: 'icon-x=0;icon-y=12;screen-loc=7:0,5:12',
    screen_loc: '',
    view_w: 15,
    view_h: 15,
    tile_size: 32,
    revision: 1,
  });
  const view = render(<Tooltip />);
  try {
    await act(async () => {
      window.dispatchEvent(new Event('pagehide'));
      finish({ x: 480, y: 480 });
      await metrics;
    });
    expect(visible).toContain(false);
    expect(visible).not.toContain(true);
  } finally {
    view.unmount();
    store.set(gameDataAtom, saved.data);
    Byond.winset = saved.winset;
    Byond.winget = saved.winget;
  }
});
