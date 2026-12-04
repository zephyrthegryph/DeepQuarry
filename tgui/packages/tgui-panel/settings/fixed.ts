import { MESSAGE_TYPES } from '../chat/constants';

/**
 * What the chat panel's settings used to hold, as the fixed values the chat runs on: there is no settings panel, nothing is
 * stored, and a player's old saved choices are not read. Chat limits, the log, the message types kept, TTS and the
 * stat panel's look all take these.
 */
export const CHAT_SETTINGS = {
  /** The page font size (px); the stat panel follows it. */
  fontSize: 13,
  /** The chat's line height. */
  lineHeight: 1.2,
  combineIntervalLimit: 5,
  combineMessageLimit: 5,
  hideImportantInAdminTab: false,
  interleave: false,
  interleaveColor: '#909090',
  logEnable: true,
  logLimit: 10000,
  logRetainRounds: 2,
  persistentMessageLimit: 1000,
  prependTimestamps: false,
  /** How often (seconds) the chat log is saved to storage. */
  saveInterval: 10,
  showReconnectWarning: true,
  statTabsStyle: 'default',
  ttsCategories: {} as Record<string, boolean>,
  ttsVoice: '',
  visibleMessageLimit: 2500,
  /** Every message type is kept. */
  storedTypes: Object.fromEntries(
    MESSAGE_TYPES.map((def) => [def.type, true]),
  ) as Record<string, boolean>,
} as const;
