import { afterEach, describe, expect, it } from 'bun:test';
import { fitChatBrowser, prepareMapSplit, startMapSplitDrag } from './geometry';

const byond = (globalThis as any).Byond;
const before = { winget: byond.winget, winset: byond.winset };
afterEach(() => {
  Object.assign(byond, before);
});

describe('column geometry while the host is delayed', () => {
  it('keeps the newest fit and ignores a late, stale geometry reply', async () => {
    const applied: unknown[] = [];
    byond.winset = (_id: string, value: unknown) => applied.push(value);
    let release!: (value: unknown) => void;
    byond.winget = (id: string) =>
      id === 'output_browser'
        ? new Promise((resolve) => {
            release = resolve;
          })
        : Promise.resolve({ x: 600, y: 900 });
    const old = fitChatBrowser('old');
    byond.winget = async () => ({ x: 475, y: 575 });
    await fitChatBrowser('new');
    release({ x: 500, y: 900 });
    await old;
    expect(applied).toEqual([{ pos: '0,0', size: '475x575' }]);
  });

  it('leaves the anchored pane alone at fractional display scale', async () => {
    const ratio = Object.getOwnPropertyDescriptor(window, 'devicePixelRatio');
    const applied: unknown[] = [];
    byond.winset = (_id: string, value: unknown) => applied.push(value);
    byond.winget = async () => ({
      x: Math.round(window.innerWidth * 1.25),
      y: Math.round(window.innerHeight * 1.25),
    });
    try {
      Object.defineProperty(window, 'devicePixelRatio', {
        configurable: true,
        value: 1.25,
      });
      await fitChatBrowser('start');
      await fitChatBrowser('start-settled');
      expect(applied).toEqual([]);
    } finally {
      if (ratio) Object.defineProperty(window, 'devicePixelRatio', ratio);
      else Reflect.deleteProperty(window, 'devicePixelRatio');
    }
  });

  it('coalesces hover and drag probes and never replays a drag after blur', async () => {
    let release!: (value: unknown) => void;
    let calls = 0;
    const applied: unknown[] = [];
    byond.winset = (...args: unknown[]) => applied.push(args);
    byond.winget = (id: string) => {
      calls++;
      return id === 'mainwindow'
        ? new Promise((resolve) => {
            release = resolve;
          })
        : Promise.resolve({ x: 1000, y: 700 });
    };
    const target = document.createElement('div');
    target.setPointerCapture = () => {};
    target.hasPointerCapture = () => false;
    const hover = prepareMapSplit();
    startMapSplitDrag(
      {
        currentTarget: target,
        button: 0,
        pointerId: 7,
        screenX: 450,
        screenY: 25,
        stopPropagation: () => {},
      } as any,
      (value) => applied.push(value),
    );
    target.dispatchEvent(
      new PointerEvent('pointermove', { pointerId: 7, screenX: 500 }),
    );
    expect(target.style.transform).toBe('translateX(50px)');
    window.dispatchEvent(new Event('blur'));
    expect(target.style.transform).toBe('');
    release({ pos: { x: 0, y: 0 }, size: { x: 1000, y: 700 } });
    await hover;
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(calls).toBe(2);
    expect(applied).toEqual([]);
  });
});
