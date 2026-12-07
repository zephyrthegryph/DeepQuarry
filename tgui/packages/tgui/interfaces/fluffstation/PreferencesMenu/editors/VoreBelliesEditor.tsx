// The Bellies tab of character setup (/datum/preference_editor/vore_bellies): the slot's bellies, edited in the tab with the Vore Panel's own
// tabs (VorePanelTabs) in setup mode. Their buttons send the panel's own actions through the creator's editor_action, and the panel's
// questions (delete a belly, reset its messages) are asked for this window. Each edit is saved to the slot as it is made.

import { useBackend } from 'tgui/backend';
import { NoticeBox, Stack } from 'tgui-core/components';
import { EmptyState } from '../../../common/EmptyState';
import type { Data } from '../../../VorePanel/types';
import {
  type VoreAct,
  VoreActContext,
} from '../../../VorePanel/VorePanelElements/voreAct';
import { VoreSetupContext } from '../../../VorePanel/VorePanelElements/voreSetup';
import { VorePanelTabs } from '../../../VorePanel/VorePanelMainTabs/VorePanelTabs';
import type { EditorProps } from './index';

export const VoreBelliesEditor = ({
  data,
  staticData,
}: EditorProps<'vore_bellies'>) => {
  const { act } = useBackend();
  const send: VoreAct = (action, payload) =>
    act('editor_action', {
      editor: 'vore_bellies',
      action,
      params: payload ?? {},
    });
  const { panel, slot, in_round } = data;

  if (!panel) {
    return (
      <EmptyState>
        This character slot has no vore save to load its bellies from.
      </EmptyState>
    );
  }

  // The panel's window data, as the Vore Panel's own window gets it: its per-push data and its static lists (the tab's catalog).
  const panelData = {
    vore_words: {},
    min_belly_name: 2,
    max_belly_name: 40,
    ...staticData,
    ...panel,
  } as unknown as Data;

  return (
    <Stack fill vertical>
      <Stack.Item>
        <NoticeBox info>
          The bellies of slot {slot}: each edit is saved to the slot as you make
          it. Saving in game overwrites this: the Vore Panel&apos;s Save in a
          round writes your body&apos;s bellies to the slot.
          {in_round
            ? ' Your body in the round keeps its bellies until you load them from the slot in game.'
            : ''}
        </NoticeBox>
      </Stack.Item>
      {/* A narrow window stacks the list over the editor (styles/kit/narrow.scss): the tab scrolls, as the page is not scrolled. */}
      <Stack.Item grow style={{ overflowY: 'auto', minHeight: 0 }}>
        <VoreActContext.Provider value={send}>
          <VoreSetupContext.Provider value>
            <VorePanelTabs data={panelData} />
          </VoreSetupContext.Provider>
        </VoreActContext.Provider>
      </Stack.Item>
    </Stack>
  );
};
