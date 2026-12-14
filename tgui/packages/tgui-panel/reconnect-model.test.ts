import { describe, expect, it } from 'bun:test';
import {
  MEDIA_PANEL_RECONNECT_OFFSET,
  Reconnector,
  reconnectDelay,
} from './reconnect-model';

function setup(
  firstDelayOffset?: number,
  canReconnect?: () => Promise<boolean>,
) {
  let clock = 0;
  const timers: { at: number; fn: () => void; id: number }[] = [];
  let nextId = 1;
  const calls: string[] = [];
  const logs: string[] = [];
  const r = new Reconnector({
    now: () => clock,
    setTimer: (fn, ms) => {
      const id = nextId++;
      timers.push({ at: clock + ms, fn, id });
      return id;
    },
    clearTimer: (id) => {
      const i = timers.findIndex((t) => t.id === id);
      if (i >= 0) timers.splice(i, 1);
    },
    reconnect: () => calls.push('reconnect'),
    log: (m) => logs.push(m),
    onChange: () => {},
    firstDelayOffset,
    canReconnect,
  });
  function advance(ms: number) {
    const end = clock + ms;
    for (;;) {
      timers.sort((a, b) => a.at - b.at);
      const t = timers[0];
      if (!t || t.at > end) break;
      timers.shift();
      clock = t.at;
      t.fn();
    }
    clock = end;
  }
  return { r, calls, logs, advance, timers };
}

describe('reconnectDelay', () => {
  it('backs off 2s, 5s, 10s then 15s', () => {
    expect([1, 2, 3, 4, 5, 9].map(reconnectDelay)).toEqual([
      2000, 5000, 10000, 15000, 15000, 15000,
    ]);
  });
});

describe('Reconnector', () => {
  it('reconnects on the backoff schedule while down', () => {
    const { r, calls, advance } = setup();
    r.setDown(true);
    advance(1999);
    expect(calls.length).toBe(0);
    advance(1);
    expect(calls.length).toBe(1);
    advance(5000);
    expect(calls.length).toBe(2);
    advance(10000);
    advance(15000);
    advance(15000);
    expect(calls.length).toBe(5);
    expect(r.getState().attempt).toBe(5);
  });

  it('stops and resets once the connection is back', () => {
    const { r, calls, advance, timers } = setup();
    r.setDown(true);
    advance(2000);
    r.setDown(false);
    expect(timers.length).toBe(0);
    advance(60000);
    expect(calls.length).toBe(1);
    expect(r.getState().active).toBe(false);
    expect(r.getState().attempt).toBe(0);
  });

  it('cancel stops until the connection has come back', () => {
    const { r, calls, advance } = setup();
    r.setDown(true);
    advance(2000);
    r.cancel();
    r.setDown(true);
    advance(60000);
    expect(calls.length).toBe(1);
    r.setDown(false);
    r.setDown(true);
    advance(2000);
    expect(calls.length).toBe(2);
  });

  it('waits for admission without queuing retries into a cold login', async () => {
    let ready = false;
    const { r, calls, advance } = setup(undefined, async () => ready);
    r.setDown(true);
    advance(2000);
    await Promise.resolve();
    for (let i = 0; i < 160; i++) {
      advance(1000);
      await Promise.resolve();
    }
    expect(calls).toHaveLength(0);
    expect(r.getState().attempt).toBe(0);
    ready = true;
    advance(1000);
    await Promise.resolve();
    expect(calls).toHaveLength(1);
    r.setDown(false);
    advance(15000);
    expect(calls).toHaveLength(1);
  });

  it('discards a late readiness result after restoration or cancellation', async () => {
    for (const cancel of [false, true]) {
      const { r, calls, advance } = setup(undefined, async () => true);
      r.setDown(true);
      advance(2000);
      if (cancel) r.cancel();
      else r.setDown(false);
      await Promise.resolve();
      expect(calls).toHaveLength(0);
    }
  });

  it('logs every attempt', () => {
    const { r, logs, advance } = setup();
    r.setDown(true);
    advance(7000);
    expect(logs.filter((l) => l.startsWith('reconnect attempt')).length).toBe(
      2,
    );
  });

  it('the media panel page fires 1 s after the chat page, attempt for attempt', () => {
    const chat = setup();
    const media = setup(MEDIA_PANEL_RECONNECT_OFFSET);
    chat.r.setDown(true);
    media.r.setDown(true);
    const fired = (s: ReturnType<typeof setup>) => {
      const at: number[] = [];
      for (let t = 0; t < 40000; t += 100) {
        const before = s.calls.length;
        s.advance(100);
        if (s.calls.length > before) at.push(t + 100);
      }
      return at;
    };
    const chatAt = fired(chat);
    const mediaAt = fired(media);
    expect(chatAt).toEqual([2000, 7000, 17000, 32000]);
    expect(mediaAt).toEqual([3000, 8000, 18000, 33000]);
  });
});
