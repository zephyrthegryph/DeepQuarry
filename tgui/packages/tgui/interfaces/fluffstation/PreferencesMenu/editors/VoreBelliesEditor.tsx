// The Bellies tab of character setup (/datum/preference_editor/vore_bellies): the slot's bellies and the buttons that open the Vore Panel
// on the creator's belly setup body, save its edits to the slot or discard them. The bellies are edited in the Vore Panel (setup mode).

import { useBackend } from 'tgui/backend';
import { Box, Button, NoticeBox, Section, Stack } from 'tgui-core/components';
import { EmptyState } from '../../../common/EmptyState';
import type { EditorProps } from './index';

export const VoreBelliesEditor = ({ data }: EditorProps<'vore_bellies'>) => {
  const { act } = useBackend();
  const send = (action: string) =>
    act('editor_action', { editor: 'vore_bellies', action, params: {} });
  const { bellies, open, unsaved, in_round, slot } = data;

  return (
    <Section
      title={`Bellies of slot ${slot} (${bellies.length})`}
      buttons={
        <Button icon="pen-to-square" onClick={() => send('open')}>
          Edit bellies
        </Button>
      }
    >
      <Stack vertical>
        {!!unsaved && (
          <Stack.Item>
            <NoticeBox danger>
              <Stack align="center">
                <Stack.Item grow>Unsaved belly changes</Stack.Item>
                <Stack.Item>
                  <Button icon="save" onClick={() => send('save')}>
                    Save to slot
                  </Button>
                </Stack.Item>
                <Stack.Item>
                  <Button icon="undo" onClick={() => send('discard')}>
                    Discard
                  </Button>
                </Stack.Item>
              </Stack>
            </NoticeBox>
          </Stack.Item>
        )}
        <Stack.Item>
          {bellies.length ? (
            <Box>{bellies.join(', ')}</Box>
          ) : (
            <EmptyState>
              No bellies saved: the character starts with a Stomach.
            </EmptyState>
          )}
        </Stack.Item>
        <Stack.Item color="label">
          Edit bellies opens the Vore Panel on this slot&apos;s bellies.
          {open
            ? ' Unsaved edits are saved when you close character setup or load another slot.'
            : ''}
        </Stack.Item>
        <Stack.Item color="average">
          Saving in game overwrites this: the Vore Panel&apos;s Save in a round
          writes your body&apos;s bellies to the slot.
          {in_round
            ? ' Your body in the round keeps its bellies until you load them from the slot in game.'
            : ''}
        </Stack.Item>
      </Stack>
    </Section>
  );
};
