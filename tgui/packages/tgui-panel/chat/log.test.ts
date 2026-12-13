import { describe, expect, it } from 'bun:test';
import { chatMessage, lastShownSequence, mergeStoredLines } from './handlers';
import { claimLogLoad, setChatSession } from './log';
import { serializeMessage } from './model';

describe('the stored chat log and the server history', () => {
  it('merges delayed storage and replay once in either order', () => {
    setChatSession('conn-1');
    expect(claimLogLoad()).toBe(true);
    expect(claimLogLoad()).toBe(false);
    const base = (lastShownSequence() ?? -1) + 1;
    const line = (chatSequence: number, chatSession = 'conn-1') =>
      serializeMessage({
        type: 'info',
        createdAt: 100,
        roundId: 3,
        html: 'identical text',
        chatSequence,
        chatSession,
      });
    const deliver = (sequence: number) =>
      chatMessage(JSON.stringify({ sequence, content: line(sequence) }));
    deliver(base);
    const previous = line(base, 'conn-0');
    const next = line(base + 1);
    expect(mergeStoredLines([line(base), next], true)).toEqual([next]);
    expect(mergeStoredLines([previous, line(base), next])).toEqual([
      previous,
      next,
    ]);
    expect(mergeStoredLines([next])).toEqual([]);
    deliver(base + 2);
    deliver(base + 1);
    expect(lastShownSequence()).toBe(base + 2);
  });
});
