// FluffAdd — Flavor text editor: a button list of the entries (General/Face/Body, or Default + each robot module), one text
// area beside it, and the text as examine prints it below.

import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { Button } from 'tgui-core/components';
import { type SwitcherEntry, TextSwitcher } from '../TextSwitcher';
import type { EditorProps } from './index';

const send = (
  act: ReturnType<typeof useBackend>['act'],
  action: string,
  params: Record<string, unknown>,
) => act('editor_action', { editor: 'flavor', action, params });

export const FlavorTextEditor = ({
  data: d,
  staticData: s,
}: EditorProps<'flavor'>) => {
  const { act } = useBackend();
  const zones = s?.flavor_zones ?? [];
  const robotZones = ['Default', ...(s?.robot_modules ?? [])];
  const mode = d.play_mode ?? 'human';

  if (mode === 'pai') {
    return (
      <Label italic>
        pAIs use the card details on this tab — no body flavor needed.
      </Label>
    );
  }

  const robot = mode === 'robot';
  const shownZones = robot ? robotZones : zones;
  const texts = (robot ? d.flavour_texts_robot : d.flavor_texts) ?? {};
  const entries: SwitcherEntry[] = shownZones.map((z) => ({
    key: z,
    maxLength: 4096, // MAX_MESSAGE_LEN, enforced for both body and module text.
    label: z.charAt(0).toUpperCase() + z.slice(1),
    tooltip: robot
      ? 'Shown when someone examines this robot module.'
      : z.toLowerCase() === 'general'
        ? 'Shown when someone examines your character.'
        : 'Shown when someone examines you and this body area is visible.',
    value: texts[z] ?? '',
  }));
  return (
    <TextSwitcher
      entries={entries}
      onCommit={(zone, text) =>
        robot
          ? send(act, 'set_robot_flavor', { module: zone, text })
          : send(act, 'set_flavor', { zone, text })
      }
      actions={
        robot ? undefined : (
          <Button
            compact
            icon="eye"
            tooltip="As examined"
            onClick={() => act('inspect_flavor')}
          >
            Preview in chat
          </Button>
        )
      }
      formatted
      buttonsBelow
    />
  );
};
