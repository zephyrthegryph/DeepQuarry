import { LabeledList, Section } from 'tgui-core/components';
import { capitalize } from 'tgui-core/string';
import type { BellyData } from '../../../../VorePanel/types';
import { VorePanelEditDropdown } from '../../../../VorePanel/VorePanelElements/VorePanelEditDropdown';

export type SpontBellyData = {
  active_belly: string | null;
  bellies: Pick<BellyData, 'name' | 'display_name'>[];
  spont_rear: string | null;
  spont_front: string | null;
  spont_left: string | null;
  spont_right: string | null;
};

const SIDES = [
  ['rear', 'Spont Belly Rear'],
  ['front', 'Spont Belly Front'],
  ['left', 'Spont Belly Left'],
  ['right', 'Spont Belly Right'],
] as const;

/** Which belly a spontaneously eaten prey goes into, per side. */
export const VoreUserPreferencesSpontBellies = (props: {
  spont: SpontBellyData;
}) => {
  const { spont } = props;
  const locationNames = [
    ...spont.bellies.map((belly) => belly.display_name || belly.name),
    'Current Selected',
  ];
  const selected = spont.active_belly && capitalize(spont.active_belly);

  return (
    <Section title="Spontaneous Vore Bellies">
      <LabeledList>
        {SIDES.map(([side, label]) => (
          <LabeledList.Item key={side} label={label}>
            <VorePanelEditDropdown
              searchInput
              action="set_spont_belly"
              subAction={side}
              icon="crosshairs"
              editMode
              options={locationNames}
              entry={spont[`spont_${side}`] || `Current Selected (${selected})`}
            />
          </LabeledList.Item>
        ))}
      </LabeledList>
    </Section>
  );
};
