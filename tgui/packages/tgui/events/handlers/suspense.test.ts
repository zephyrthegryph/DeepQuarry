import { expect, it, spyOn } from 'bun:test';
import { configAtom, store, suspendedAtom, suspendingAtom } from '../store';
import { suspend, suspendStart } from './suspense';

it('binds suspend retries and replies to one acquisition of a pooled window', () => {
  const initial = store.get(configAtom);
  const hidden = store.get(suspendedAtom);
  const send = spyOn(Byond, 'sendMessage').mockImplementation(() => {});
  const winset = spyOn(Byond, 'winset').mockImplementation(() => {});
  let retry = () => {};
  const interval = spyOn(globalThis, 'setInterval').mockImplementation(((
    callback: () => void,
  ) => {
    retry = callback;
    return 0;
  }) as typeof setInterval);
  const replace = (generation: number) =>
    store.set(configAtom, {
      ...initial,
      window: { ...initial.window, generation },
    });
  try {
    replace(7);
    store.set(suspendedAtom, false);
    suspendStart();
    retry();
    const calls: readonly (readonly unknown[])[] = send.mock.calls;
    expect(calls.filter(([type]) => type === 'suspend')).toEqual([
      ['suspend', { generation: 7 }],
      ['suspend', { generation: 7 }],
    ]);
    replace(8);
    expect(store.get(suspendingAtom)).toBe(false);
    const sent = send.mock.calls.length;
    const applied = winset.mock.calls.length;
    retry();
    suspend({ generation: 7 });
    expect(send.mock.calls.length).toBe(sent);
    expect(winset.mock.calls.length).toBe(applied);
    expect(store.get(suspendedAtom)).toBe(false);
    expect(store.get(configAtom).window.generation).toBe(8);
  } finally {
    store.set(suspendedAtom, Date.now());
    store.set(configAtom, initial);
    store.set(suspendedAtom, hidden);
    interval.mockRestore();
    winset.mockRestore();
    send.mockRestore();
  }
});
