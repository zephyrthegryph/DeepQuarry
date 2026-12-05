import { storage } from 'common/storage';
import { smoothMerge } from 'common/type-safety';
import { setMusicVolume } from '../audio/handlers';
import { MESSAGE_TYPES } from '../chat/constants';
import { store } from '../events/store';
import { defaultSettings, settingsAtom } from './atoms';
import { type SettingsState, settingsSchema } from './types';

function normalizeStoredTypes(
  storedTypes: Record<string, boolean> | undefined,
): Record<string, boolean> {
  const result: Record<string, boolean> = {};

  for (const typeDef of MESSAGE_TYPES) {
    const value = storedTypes?.[typeDef.type];
    result[typeDef.type] = value === null || value === undefined ? true : value;
  }

  return result;
}

/** A bit of a chunky procedural function. Handles imported and loaded settings */

export function startSettingsMigration(next: SettingsState): void {
  // No stored settings found, initialize with defaults
  if (!next) {
    const initialized: SettingsState = {
      ...defaultSettings,
      storedTypes: normalizeStoredTypes(defaultSettings.storedTypes),
      initialized: true,
    };
    storage.set('panel-settings', initialized);
    store.set(settingsAtom, initialized);
    console.log('Initialized settings with defaults.');
    return;
  }

  const draftSettings = smoothMerge({
    source: next,
    target: defaultSettings,
    schema: settingsSchema,
  });
  draftSettings.initialized = true;
  draftSettings.view = defaultSettings.view; // Preserve view state
  // Keys the schema no longer has (a stored `theme`, the removed font, limit and
  // highlight settings) are dropped by smoothMerge, and the save below no longer carries them.
  draftSettings.version = defaultSettings.version;

  setMusicVolume(draftSettings.adminMusicVolume);
  store.set(settingsAtom, draftSettings);
  console.log('Migrated panel settings:', draftSettings);

  storage.set('panel-settings', draftSettings);
}
