import * as z from 'zod/mini';
import { chatSession } from './log';
import { chatRenderer } from './renderer';
import type { SerializedMessage } from './types';

/**
 * The sequence numbers of the messages shown, for the duplicate check: the most recent SEEN_KEPT only (a resent copy arrives within moments),
 * not every message of the session, which grew without end and made each message's check a scan of all of them.
 */
const SEEN_KEPT = 4096;
const seen = new Set<number>();
const seenOrder: number[] = [];
let lastSequence: number | null = null;
// The server can only replay its last CHAT_HISTORY_SIZE entries.
const HISTORY_SIZE = 500;

/** Records `sequence` as shown, forgetting the oldest past SEEN_KEPT. */
export function markSeen(sequence: number): void {
  seen.add(sequence);
  seenOrder.push(sequence);
  if (seenOrder.length > SEEN_KEPT) seen.delete(seenOrder.shift()!);
  lastSequence = Math.max(lastSequence ?? -1, sequence);
}

/** The sequence number of the last message shown, or null before any: a moved chat window asks the server for what follows (chat/ready). */
export function lastShownSequence(): number | null {
  return lastSequence;
}

/** Stored history and server replay can arrive in either order. The same
 * sequence in another connection still denotes a different line. */
export function mergeStoredLines(messages: SerializedMessage[], archive = false) {
  const session = chatSession();
  return messages.filter(({ chatSession, chatSequence }) => {
    if (
      !session ||
      session !== chatSession ||
      typeof chatSequence !== 'number' ||
      !Number.isSafeInteger(chatSequence) ||
      chatSequence < 0
    )
      return true;
    if (seen.has(chatSequence)) return false;
    if (!archive) markSeen(chatSequence);
    return true;
  });
}

/** How many sequence numbers the duplicate check holds (tests). */
export function seenCount(): number {
  return seen.size;
}

const messageSchema = z.object({
  sequence: z.int().check(z.nonnegative()),
  content: z.any(),
});

type ChatMessage = z.infer<typeof messageSchema>;

function pushMessage(message: ChatMessage): void {
  markSeen(message.sequence);
  const line = {
    ...message.content,
    chatSequence: message.sequence,
    chatSession: chatSession(),
  };
  chatRenderer.processBatch([line], {
    doArchive: true,
  });
}

export function chatMessage(payload: string): void {
  let message: ChatMessage;
  try {
    const parsed = JSON.parse(payload);
    message = messageSchema.parse(parsed);
  } catch (err) {
    console.error(err);
    return;
  }

  if (seen.has(message.sequence)) {
    return;
  }

  if (lastSequence === null) {
    pushMessage(message);
    return;
  }

  // A late replay cannot lower the high-water mark. A window floated
  // longer than the history ring cannot request its overwritten entries.
  const expected = lastSequence + 1;
  if (message.sequence > expected && message.sequence - expected < HISTORY_SIZE) {
    for (let req = expected; req < message.sequence; req++) {
      Byond.sendMessage('chat/resend', req);
    }
  }

  pushMessage(message);
}
