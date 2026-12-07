import { Box, Button } from 'tgui-core/components';
import { useVoreAct } from '../../VorePanelElements/voreAct';

/// The spontaneous-vore sides, as the setter names them (/datum/vore_look/proc/set_spont_belly).
export const SPONT_SIDES = [
  ['rear', 'Rear'],
  ['front', 'Front'],
  ['left', 'Left'],
  ['right', 'Right'],
] as const;

/**
 * Which spontaneous-vore sides go into this belly. A side turned on here is taken from whichever belly had it; turned off, it is on no
 * belly ("Current Selected" clears it: that side then uses whichever belly is selected). The server keeps one belly name per side
 * (set_spont_belly), so a side is on one belly at most.
 */
export const BellySpontSides = (props: {
  editMode: boolean;
  bellyName: string;
  sides: string[];
}) => {
  const { editMode, bellyName, sides } = props;
  const act = useVoreAct();
  if (!editMode) {
    const on = SPONT_SIDES.filter(([side]) => sides.includes(side));
    return (
      <Box>{on.length ? on.map(([, label]) => label).join(', ') : '-'}</Box>
    );
  }
  return (
    <Box style={{ display: 'flex', flexWrap: 'wrap', gap: '0.15em' }}>
      {SPONT_SIDES.map(([side, label]) => {
        const on = sides.includes(side);
        return (
          <Button
            key={side}
            m={0}
            selected={on}
            data-spont={side}
            onClick={() =>
              act('set_spont_belly', {
                attribute: side,
                val: on ? 'Current Selected' : bellyName,
              })
            }
          >
            {label}
          </Button>
        );
      })}
    </Box>
  );
};
