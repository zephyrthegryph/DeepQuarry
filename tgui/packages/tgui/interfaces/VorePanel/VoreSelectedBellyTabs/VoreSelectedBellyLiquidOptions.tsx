import { useMemo } from 'react';
import { Label } from 'tgui/components/Label';
import { Box, Button, LabeledList, Section, Stack } from 'tgui-core/components';
import { liquidToTooltip, reagentToColor } from '../constants';
import type { BellyLiquidData } from '../types';
import { VorePanelEditCheckboxes } from '../VorePanelElements/VorePanelEditCheckboxes';
import { VorePanelEditSwitch } from '../VorePanelElements/VorePanelEditSwitch';
import { useVoreAct } from '../VorePanelElements/voreAct';
import { LiquidOptionsLeft } from './LiquidTab/LiquidOptionsLeft';
import { LiquidOptionsRight } from './LiquidTab/LiquidOptionsRight';

export const VoreSelectedBellyLiquidOptions = (props: {
  editMode: boolean;
  bellyLiquidData: BellyLiquidData;
  presets: string;
}) => {
  const act = useVoreAct();

  const { editMode, bellyLiquidData, presets } = props;
  const { show_liq, liq_gen_resources, liq_interacts } = bellyLiquidData;

  // Copy before sorting — sorting in place would mutate backend state during
  // render.
  const sortedReagents = useMemo(
    () =>
      [...liq_interacts.current_reagents].sort((a, b) => a.volume - b.volume),
    [liq_interacts.current_reagents],
  );

  return (
    <Stack vertical fill>
      <Stack.Item>
        <Section
          title="Liquid Options"
          fill
          buttons={
            <Stack align="center">
              <Stack.Item>
                <Button.Confirm
                  color="red"
                  tooltip="Clear this belly's liquids."
                  confirmContent="Confirm Purge?"
                  onClick={() =>
                    act('liq_set_attribute', { attribute: 'b_liq_purge' })
                  }
                >
                  Purge Liquids
                </Button.Confirm>
              </Stack.Item>
              <Stack.Item>
                <VorePanelEditSwitch
                  action="liq_set_attribute"
                  subAction="b_show_liq"
                  editMode={editMode}
                  active={!!show_liq}
                  tooltip={
                    'These are the settings for liquid bellies, every belly has a liquid storage.'
                  }
                />
              </Stack.Item>
            </Stack>
          }
        >
          {!!show_liq && (
            <Stack fill vertical>
              <Stack.Item>
                <LabeledList>
                  <LabeledList.Item label="Liquid Addons">
                    <VorePanelEditCheckboxes
                      editMode={editMode}
                      options={liq_interacts.liq_reagent_addons}
                      action="liq_set_attribute"
                      subAction="b_liq_reagent_addons"
                      tooltipList={liquidToTooltip}
                      tooltip='Liquid production modes to apply as soon as "Produce Liquids" is turned on.'
                    />
                  </LabeledList.Item>
                </LabeledList>
              </Stack.Item>
              <Stack.Item mt="5px">
                <Stack fill>
                  <Stack.Item basis="49%" grow>
                    <LiquidOptionsLeft
                      editMode={editMode}
                      liquidInteract={liq_interacts}
                      presets={presets}
                    />
                  </Stack.Item>
                  <Stack.Item basis="49%" grow>
                    <LiquidOptionsRight
                      editMode={editMode}
                      liquidInteract={liq_interacts}
                    />
                  </Stack.Item>
                </Stack>
              </Stack.Item>
            </Stack>
          )}
        </Section>
      </Stack.Item>
      <Stack.Item>
        <Section
          buttons={
            <Stack>
              <Stack.Item>
                <Label>{`Nutrition / Power: ${liq_gen_resources.toFixed()} %`}</Label>
              </Stack.Item>
            </Stack>
          }
          title="Current Liquids"
        >
          <LabeledList>
            {sortedReagents.map((reagent) => (
              <LabeledList.Item key={reagent.name} label={reagent.name}>
                <Box color={reagentToColor[reagent.name]}>
                  {reagent.volume} u
                </Box>
              </LabeledList.Item>
            ))}
            {!!liq_interacts.current_reagents.length && <LabeledList.Divider />}
            <LabeledList.Item label="Total volume">
              {liq_interacts.total_volume} u
            </LabeledList.Item>
          </LabeledList>
        </Section>
      </Stack.Item>
    </Stack>
  );
};
