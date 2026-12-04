import { storage } from 'common/storage';
import { gameAtom } from 'tgui-panel/game/atoms';
import { CHAT_SETTINGS } from 'tgui-panel/settings/fixed';
import { store } from '../events/store';
import {
  chatLoadedAtom,
  chatPagesAtom,
  chatPagesRecordAtom,
  currentPageIdAtom,
  scrollTrackingAtom,
} from './atoms';
import { saveLogMark } from './log';
import { serializeMessage, unreadAfterBatch } from './model';
import { chatRenderer } from './renderer';
import type { SerializedMessage } from './types';

chatRenderer.events.on(
  'batchProcessed',
  (countByType: Record<string, number>) => {
    // Use this flag to workaround unread messages caused by
    // loading them from storage. Side effect of that, is that
    // message count can not be trusted, only unread count.
    if (store.get(chatLoadedAtom)) {
      updateMessageCount(countByType);
    }
  },
);

function updateMessageCount(countByType: Record<string, number>): void {
  const pagesRecord = store.get(chatPagesRecordAtom);
  const added = unreadAfterBatch(
    store.get(chatPagesAtom),
    pagesRecord,
    store.get(currentPageIdAtom),
    store.get(scrollTrackingAtom),
    countByType,
    CHAT_SETTINGS.hideImportantInAdminTab,
  );
  if (!Object.keys(added).length) return;
  const draft = { ...pagesRecord };
  for (const pageId in added) {
    draft[pageId] = {
      ...draft[pageId],
      unreadCount: draft[pageId].unreadCount + added[pageId],
    };
  }
  store.set(chatPagesRecordAtom, draft);
}

export function saveChatToStorage(): void {
  const game = store.get(gameAtom);

  if (!game.databaseBackendEnabled) {
    const fromIndex = Math.max(
      0,
      chatRenderer.messages.length - CHAT_SETTINGS.persistentMessageLimit,
    );

    const messages = chatRenderer.messages
      .slice(fromIndex)
      .map((message) => serializeMessage(message));

    storage.set('chat-messages', messages);
    // With the log, the last message it holds: the next chat window asks the server for what follows (chat/log.ts).
    saveLogMark();
    storage.set(
      'chat-messages-archive',
      chatRenderer.archivedMessages.map((message) => serializeMessage(message)),
    );
  }
}

export function rebuildRoundTracking(archived: SerializedMessage[]) {
  const storedRounds: number[] = [];
  const storedLines: number[] = [];

  let lastId: number | null = null;
  let line = 0;

  for (const msg of archived) {
    const id = msg.roundId ?? 0;
    if (id !== lastId) {
      storedRounds.push(id);
      storedLines.push(line);
      lastId = id;
    }
    line++;
  }

  return { storedRounds, storedLines, lastId };
}
