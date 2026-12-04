import { storage } from 'common/storage';
import { useAtom } from 'jotai';
import { useEffect } from 'react';
import { settingsAtom, settingsLoadedAtom } from './atoms';
import { startSettingsMigration } from './migration';
import type { SettingsState } from './types';

/** Custom hook that handles loading and updating settings from storage. */
export function useSettings() {
  const [settings, setSettings] = useAtom(settingsAtom);

  const [loaded, setLoaded] = useAtom(settingsLoadedAtom);

  /** Load and migrate settings */
  useEffect(() => {
    if (loaded) return;

    async function fetchSettings(): Promise<void> {
      try {
        const storedSettings = await storage.get('panel-settings');
        console.log('Loaded panel settings from storage:', storedSettings);
        startSettingsMigration(storedSettings);
      } catch (error) {
        console.error('Failed to load panel settings:', error);
      } finally {
        // Mark loaded only after migration has run so consumers never see
        // loaded===true while settings are still at their defaults.
        setLoaded(true);
      }
    }

    fetchSettings();
  }, []);

  function storeSettings(update: SettingsState): void {
    setSettings(update);
    console.log('Updated panel settings:', update);
    storage.set('panel-settings', update);
  }

  /** Updates any set of keys. Offers type safety based on the selection */
  function updateSettings<TKey extends keyof SettingsState>(
    update: Record<TKey, SettingsState[TKey]>,
  ): void {
    const newSettings: SettingsState = {
      ...settings,
      ...update,
    };

    storeSettings(newSettings);
  }

  function toggleInObject<
    TObject extends Record<string, boolean>,
    TKey extends keyof TObject,
  >(object: TObject, key: TKey): TObject {
    return {
      ...object,
      [key]: !object[key],
    };
  }

  return { settings, updateSettings, toggleInObject };
}
