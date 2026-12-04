import { storage } from 'common/storage';
import DOMPurify from 'dompurify';
import { useAtom, useAtomValue } from 'jotai';
import { useEffect } from 'react';
import type { UserData } from 'tgui-panel/game/types';
import { store } from '../events/store';
import { gameAtom } from '../game/atoms';
import { CHAT_SETTINGS } from '../settings/fixed';
import {
  chatLoadedAtom,
  lastRoundIDAtom,
  storedLinesAtom,
  storedRoundsAtom,
} from './atoms';
import { rebuildRoundTracking, saveChatToStorage } from './helpers';
import { claimLogLoad, logLoadedNow, registerLogLoader } from './log';
import { createMessage } from './model';
import { chatRenderer } from './renderer';
import type { SerializedMessage } from './types';

// Tags that may introduce script execution or navigation vectors.
const FORBID_TAGS = ['a', 'iframe', 'link', 'script', 'style', 'video'];

// DOMPurify config used when sanitizing stored/archived chat HTML.
// FORBID_ATTR strips inline event handlers and data-component attributes so
// persisted untrusted HTML cannot trigger the renderer's component-injection
// path (renderer.tsx processBatch). DOMPurify already strips on* handlers by
// default; listing FORBID_ATTR here provides defence-in-depth.
const SANITIZE_CONFIG: Parameters<typeof DOMPurify.sanitize>[1] = {
  FORBID_TAGS,
  FORBID_ATTR: ['data-component', 'style'],
};

/** Hands the renderer the chat's fixed limits (settings/fixed.ts). */
function applyChatSettings(
  roundId: number | null,
  databaseBackendEnabled: boolean,
): void {
  chatRenderer.setVisualChatLimits(
    CHAT_SETTINGS.visibleMessageLimit,
    CHAT_SETTINGS.combineMessageLimit,
    CHAT_SETTINGS.combineIntervalLimit,
    CHAT_SETTINGS.logEnable,
    CHAT_SETTINGS.logLimit,
    CHAT_SETTINGS.storedTypes,
    roundId,
    CHAT_SETTINGS.prependTimestamps,
    CHAT_SETTINGS.hideImportantInAdminTab,
    CHAT_SETTINGS.interleave,
    CHAT_SETTINGS.interleaveColor,
    databaseBackendEnabled,
    CHAT_SETTINGS.ttsVoice,
    CHAT_SETTINGS.ttsCategories,
  );
}

/** Initializes the chat and periodically saves its log back to local storage */
export function useChatPersistence() {
  const game = useAtomValue(gameAtom);

  const [loaded, setLoaded] = useAtom(chatLoadedAtom);

  /** Sets the chat's fixed limits and marks the chat ready */
  useEffect(() => {
    if (loaded) return;
    applyChatSettings(game.roundId, game.databaseBackendEnabled);
    setLoaded(true);
  }, [loaded]);

  /** Follows the round and the log backend, which can change after the first load */
  useEffect(() => {
    if (!loaded) return;
    applyChatSettings(game.roundId, game.databaseBackendEnabled);
  }, [game.roundId, game.databaseBackendEnabled]);

  /** Periodically saves the chat log */
  useEffect(() => {
    let saveInterval: NodeJS.Timeout;

    if (loaded) {
      saveInterval = setInterval(() => {
        // Whichever page shows the chat (the column, or its floating window) keeps the stored log.
        if (!game.databaseBackendEnabled) {
          saveChatToStorage();
        }
      }, CHAT_SETTINGS.saveInterval * 1000);
    }

    return () => clearInterval(saveInterval);
  }, [loaded]);

  /** Update our round ID information */
  useEffect(() => {
    if (!loaded) return;

    const lastMessage =
      chatRenderer.messages.at(-1) || chatRenderer.archivedMessages.at(-1);
    if (!lastMessage?.roundId) return;

    const lastId = store.get(lastRoundIDAtom);
    if (lastId !== lastMessage.roundId) {
      const storedRounds = store.get(storedRoundsAtom) + 1;
      const storedLines = store.get(storedLinesAtom);
      store.set(lastRoundIDAtom, lastMessage.roundId);
      store.set(storedRoundsAtom, storedRounds);
      store.set(storedLinesAtom, [
        ...storedLines,
        chatRenderer.getStoredMessages() - 1,
      ]);
    }
  }, [loaded, chatRenderer.messages.length]);

  useEffect(() => {
    async function loadStoredLog(): Promise<void> {
      let messages: SerializedMessage[] = [];

      if (game.userData?.token) {
        messages = await loadChatFromDBStorage(game.userData);
      } else {
        messages = await loadChatFromStorage();
      }

      if (messages) {
        handleMessages(messages);
      }
    }

    async function fetchChat() {
      if (!loaded || !game.userData) {
        return;
      }
      registerLogLoader(loadStoredLog);
      // Once per page: a chat window that docks again remounts here, and its lines are still on the page (chat/log.ts).
      if (claimLogLoad()) {
        await loadStoredLog();
      }

      chatRenderer.onStateLoaded();
      logLoadedNow();
    }

    fetchChat();
  }, [loaded, game.userData]);

  async function loadChatFromStorage(): Promise<SerializedMessage[]> {
    const [messages, archived] = await Promise.all([
      storage.get('chat-messages'),
      storage.get('chat-messages-archive'),
    ]);

    if (archived) {
      for (const msg of archived) {
        if (msg.html) {
          msg.html = DOMPurify.sanitize(msg.html, SANITIZE_CONFIG);
        }
      }
      const { storedRounds, storedLines, lastId } =
        rebuildRoundTracking(archived);

      store.set(lastRoundIDAtom, lastId);
      store.set(storedRoundsAtom, storedRounds.length);
      store.set(storedLinesAtom, storedLines);

      chatRenderer.archivedMessages = archived;
      if (
        CHAT_SETTINGS.logRetainRounds > 0 &&
        storedRounds.length > CHAT_SETTINGS.logRetainRounds
      ) {
        chatRenderer.archivedMessages = chatRenderer.archivedMessages.slice(
          storedLines[storedRounds.length - CHAT_SETTINGS.logRetainRounds],
        );
      }
    }

    return messages;
  }

  async function loadChatFromDBStorage(
    userData: UserData,
  ): Promise<SerializedMessage[]> {
    const messages: SerializedMessage[] = [];

    await new Promise<void>((resolve) => {
      fetch(
        `${game.chatlogApiEndpoint}/api/logs/${userData.ckey}/${CHAT_SETTINGS.persistentMessageLimit}`,
        {
          method: 'GET',
          headers: {
            Accept: 'application/json',
            Authorization: `Bearer ${userData.token}`,
            'Content-Type': 'application/json',
          },
        },
      )
        .then((response) => response.json())
        .then((json) => {
          json.forEach(
            (obj: {
              msg_type: string | null;
              text_raw: string;
              created_at: number;
              round_id: number;
            }) => {
              const msg: SerializedMessage = {
                type: obj.msg_type ? obj.msg_type : '',
                html: obj.text_raw,
                createdAt: obj.created_at,
                roundId: obj.round_id,
              };

              messages.push(msg);
            },
          );
          resolve();
        })
        .catch(() => {
          resolve();
        });
    });

    return messages;
  }

  function handleMessages(messages: SerializedMessage[]): void {
    for (const message of messages) {
      if (message.html) {
        message.html = DOMPurify.sanitize(message.html, SANITIZE_CONFIG);
      }
    }

    const batch = [
      ...messages,
      createMessage({
        type: 'internal/reconnected',
      }),
    ];

    chatRenderer.processBatch(batch, {
      prepend: true,
    });

    console.log(`Restored chat with ${messages.length} messages`);
  }
}
