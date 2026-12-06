// The Preferences tab of character setup: the Vore Panel's preference buttons, sent through the preferences window
// (/datum/preference_editor/vore_prefs). The vore preferences are not stored here: each button's action is the one the Vore
// Panel's button used to send, answered by the Vore Panel's own handler. Below them are the adult content settings, which are
// the player's own preferences (not the character's).

import { useMemo } from 'react';
import { useBackend } from 'tgui/backend';
import { Box, Section } from 'tgui-core/components';
import type { PrefData } from '../../../VorePanel/types';
import { VoreActContext } from '../../../VorePanel/VorePanelElements/voreAct';
import { EmptyState } from '../../../common/EmptyState';
import { Switch } from '../controls';
import type { EditorProps } from './index';
import { VoreUserPreferences } from './vorePrefs/VoreUserPreferences';
import {
  type SpontBellyData,
  VoreUserPreferencesSpontBellies,
} from './vorePrefs/VoreUserPreferencesSpontBellies';

/// The adult content settings, by the name the server knows them as (GLOB.adult_content_prefs).
const ADULT_SETTINGS = [
  {
    key: 'visible_tummies',
    label: 'Visible stomach sprites',
    tooltip: 'Enable seeing the various stomach sprites.',
  },
  {
    key: 'micro_pickup',
    label: 'Micro pick-up',
    tooltip:
      'Whether your help action (combat mode off) tries to pick up a micro, or to pet, hug or help them. It does not turn off the pick-up mechanics: see the vore preferences above for that.',
  },
] as const;

export const VorePrefsEditor = ({ data }: EditorProps<'vore_prefs'>) => {
  const { act } = useBackend();
  const send = useMemo(
    () => (action: string, payload?: Record<string, unknown>) =>
      act('editor_action', {
        editor: 'vore_prefs',
        action,
        params: payload ?? {},
      }),
    [act],
  );

  return (
    <VoreActContext.Provider value={send}>
      {data.prefs ? (
        <>
          <VoreUserPreferences prefs={data.prefs as unknown as PrefData} />
          {!!data.spont && (
            <VoreUserPreferencesSpontBellies
              spont={data.spont as unknown as SpontBellyData}
            />
          )}
        </>
      ) : (
        <EmptyState>
          Vore preferences are available once you have a body to hold them.
        </EmptyState>
      )}
      <Section title="Adult content">
        <Box
          style={{
            display: 'grid',
            gridTemplateColumns:
              'repeat(auto-fill, minmax(min(100%, 16em), 1fr))',
            gap: '0.35em 1em',
          }}
        >
          {ADULT_SETTINGS.map((setting) => (
            <Switch
              key={setting.key}
              checked={!!data.adult?.[setting.key]}
              label={setting.label}
              tooltip={setting.tooltip}
              onToggle={() => send('toggle_adult', { pref: setting.key })}
            />
          ))}
        </Box>
      </Section>
    </VoreActContext.Provider>
  );
};
