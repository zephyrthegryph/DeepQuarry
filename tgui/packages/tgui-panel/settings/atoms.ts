import { atom } from 'jotai';
import { SETTINGS_TABS } from './constants';
import type { SettingsState } from './types';

export const defaultSettings: SettingsState = {
  adminMusicVolume: 0.5,
  initialized: false,
  logEnable: true,
  logLimit: 10000,
  logLineCount: 0,
  logRetainRounds: 2,
  storedTypes: {},
  ttsCategories: {},
  ttsVoice: '',
  version: 2,
  view: {
    activeTab: SETTINGS_TABS[0].id,
    visible: false,
  },
};

/**
 * Separate from 'initialized' in settings. This is to keep chat from loading
 * settings prior to settings being ready
 */
export const settingsLoadedAtom = atom(false);
export const settingsAtom = atom(defaultSettings);
export const settingsVisibleAtom = atom(false);
