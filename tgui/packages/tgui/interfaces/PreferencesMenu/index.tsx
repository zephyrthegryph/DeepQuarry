import { useBackend } from 'tgui/backend';

// The Character window is dispatched through the auto-renderer (CharacterSetup).
import { CharacterSetup } from '../fluffstation/PreferencesMenu/CharacterSetup';
import type { PreferencesMenuActions } from '../generated/PreferencesMenu';
import {
  GamePreferencesSelectedPage,
  type PreferencesMenuData,
  Window,
} from './data';
import { GamePreferenceWindow } from './GamePreferenceWindow';

export const PreferencesMenu = () => {
  const { data } = useBackend<PreferencesMenuData, PreferencesMenuActions>();

  const window = data.window;

  switch (window) {
    case Window.Character:
      return <CharacterSetup />;
    case Window.Game:
      return <GamePreferenceWindow />;
    case Window.Keybindings:
      return (
        <GamePreferenceWindow
          startingPage={GamePreferencesSelectedPage.Keybindings}
        />
      );
  }
};
