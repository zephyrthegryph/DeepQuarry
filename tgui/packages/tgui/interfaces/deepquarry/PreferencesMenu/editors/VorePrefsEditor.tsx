// The Vore tab of character setup: the Vore Panel's preference buttons, sent through the preferences window
// (/datum/preference_editor/vore_prefs). The vore preferences are not stored here: each button's action is the one the Vore
// Panel's button used to send, answered by the Vore Panel's own handler.

import { useMemo } from 'react';
import { useBackend } from 'tgui/backend';
import type { PrefData } from '../../../VorePanel/types';
import { VoreActContext } from '../../../VorePanel/VorePanelElements/voreAct';
import { EmptyState } from '../../../common/EmptyState';
import type { EditorProps } from './index';
import { VoreUserPreferences } from './vorePrefs/VoreUserPreferences';
import {
  type SpontBellyData,
  VoreUserPreferencesSpontBellies,
} from './vorePrefs/VoreUserPreferencesSpontBellies';

export const VorePrefsEditor = ({ data }: EditorProps<'vore_prefs'>) => {
  const { act } = useBackend();
  const send = useMemo(
    () => (action: string, payload?: Record<string, unknown>) =>
      act('dq_editor_action', {
        editor: 'vore_prefs',
        action,
        params: payload ?? {},
      }),
    [act],
  );

  if (!data.prefs) {
    return (
      <EmptyState>
        Vore preferences are available once you have a body to hold them.
      </EmptyState>
    );
  }

  return (
    <VoreActContext.Provider value={send}>
      <VoreUserPreferences prefs={data.prefs as unknown as PrefData} />
      {!!data.spont && (
        <VoreUserPreferencesSpontBellies
          spont={data.spont as unknown as SpontBellyData}
        />
      )}
    </VoreActContext.Provider>
  );
};
