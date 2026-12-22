import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Button, NoticeBox, Stack } from 'tgui-core/components';
import type { VorePanelActions } from '../generated/VorePanel';
import type { Data } from './types';
import { VoreSetupContext } from './VorePanelElements/voreSetup';
import { VoreInsidePanel } from './VorePanelMainTabs/VoreInsidePanel';
import { VorePanelTabs } from './VorePanelMainTabs/VorePanelTabs';

/**
 * There are three main sections to this UI.
 *  - The Inside Panel, where all relevant data for interacting with a belly you're in is located.
 *  - The soulcatcher, which allows to capture prey after digestion to entrap them.
 *  - The Belly Selection Panel, where you can select what belly people will go into and customize the active one.
 *  - User Preferences, where you can adjust all of your vore preferences on the fly.
 *
 * The tabs are VorePanelTabs, which the character creator's Bellies tab shows too (setup mode: the slot's bellies, no window of their own).
 */

export const VorePanel = () => {
  const { act, data } = useBackend<Data, VorePanelActions>();

  const { inside, unsaved_changes, setup } = data;

  return (
    <Window hideStatus width={1200} height={880} theme="abstract">
      <Window.Content>
        <VoreSetupContext.Provider value={!!setup}>
          <Stack fill vertical>
            <Stack.Item>
              {(!setup && unsaved_changes && (
                <NoticeBox danger>
                  <Stack>
                    <Stack.Item basis="90%">
                      Warning: Unsaved Changes!
                    </Stack.Item>
                    <Stack.Item>
                      <Button icon="save" onClick={() => act('saveprefs')}>
                        Save Prefs
                      </Button>
                    </Stack.Item>
                    <Stack.Item>
                      <Button
                        icon="download"
                        onClick={() => {
                          act('saveprefs');
                          act('exportpanel');
                        }}
                      >
                        Save Prefs & Export Selected Belly
                      </Button>
                    </Stack.Item>
                  </Stack>
                </NoticeBox>
              )) ||
                ''}
            </Stack.Item>
            {!setup && (
              <Stack.Item
                basis={inside?.desc?.length || 0 > 500 ? '30%' : '20%'}
              >
                <VoreInsidePanel inside={inside} />
              </Stack.Item>
            )}
            <Stack.Item grow>
              <VorePanelTabs data={data} />
            </Stack.Item>
          </Stack>
        </VoreSetupContext.Provider>
      </Window.Content>
    </Window>
  );
};
