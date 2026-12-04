import { useBackend } from 'tgui/backend';
import { Button, Section, Stack } from 'tgui-core/components';
import type { BellyData, GeneralPrefData } from '../types';
import { VoreUserPreferencesAesthetic } from '../VoreUserGeneralTabs/VoreUserPreferencesAesthetic';
/**
 * Subtemplate of VoreBellySelectionAndCustomization
 */
export const VoreUserGeneral = (props: {
  general_pref_data?: GeneralPrefData;
  editMode: boolean;
  our_bellies: BellyData[];
  presets: string;
}) => {
  const { act } = useBackend();
  const {
    general_pref_data,
    editMode,
    our_bellies,
    presets,
  } = props;

  return (
    <Section fill>
      <Stack vertical fill>
        {!!general_pref_data && (
          <>
            <Stack.Item grow>
              <VoreUserPreferencesAesthetic
                editMode={editMode}
                active_belly={general_pref_data.active_belly}
                belly_rub_target={general_pref_data.belly_rub_target}
                aestethicMessages={general_pref_data.aestethic_messages}
                our_bellies={our_bellies}
                vore_sprite_color={general_pref_data.vore_sprite_color}
                vore_sprite_multiply={general_pref_data.vore_sprite_multiply}
                vore_icon_options={general_pref_data.vore_icon_options}
                presets={presets}
              />
            </Stack.Item>
          </>
        )}
        <Stack.Divider />
        <Stack.Item>
          <Section>
            <Stack>
              <Stack.Item basis="49%">
                <Button fluid icon="save" onClick={() => act('saveprefs')}>
                  Save Prefs
                </Button>
              </Stack.Item>
              <Stack.Item basis="49%" grow>
                <Button fluid icon="undo" onClick={() => act('reloadprefs')}>
                  Reload Prefs
                </Button>
              </Stack.Item>
            </Stack>
            <Stack mt={1}>
              <Stack.Item basis="49%">
                <Button
                  fluid
                  icon="droplet"
                  onClick={() => act('check_belly_liquid')}
                >
                  Check Belly Liquid
                </Button>
              </Stack.Item>
              <Stack.Item basis="49%" grow>
                <Button
                  fluid
                  icon="right-left"
                  onClick={() => act('transfer_liquid')}
                >
                  Transfer Liquid
                </Button>
              </Stack.Item>
            </Stack>
            <Stack mt={1}>
              <Stack.Item basis="49%">
                <Button
                  fluid
                  icon="broom"
                  tooltip="Clears vore effects that linger after you left a belly."
                  onClick={() => act('fix_vore_effects')}
                >
                  Fix Vore Effects
                </Button>
              </Stack.Item>
              <Stack.Item basis="49%" grow>
                <Button
                  fluid
                  icon="print"
                  tooltip="Prints your belly messages into chat for copying."
                  onClick={() => act('print_belly_settings')}
                >
                  Print Belly Settings
                </Button>
              </Stack.Item>
            </Stack>
          </Section>
        </Stack.Item>
      </Stack>
    </Section>
  );
};
