import { useBackend } from 'tgui/backend';
import { Button, LabeledList, Section } from 'tgui-core/components';
import type { PdaActions, PdaData } from '../generated/Pda';

/** The PDA's settings page: theme, touch sounds, the cartridge, ID and pen ejects, and the reset button. */
export const PDASettings = (props) => {
  const { act, data } = useBackend<PdaData, PdaActions>();

  const { idInserted, idLink, cartridge_name, touch_silent, pen } = data;

  return (
    <Section title="Settings">
      <LabeledList>
        <LabeledList.Item label="R.E.T.R.O Mode">
          <Button icon="cog" onClick={() => act('Retro')}>
            Retro Theme
          </Button>
        </LabeledList.Item>
        <LabeledList.Item label="Touch Sounds">
          <Button
            icon="cog"
            selected={!touch_silent}
            onClick={() => act('TouchSounds')}
          >
            {touch_silent ? 'Disabled' : 'Enabled'}
          </Button>
        </LabeledList.Item>
        {!!cartridge_name && (
          <LabeledList.Item label="Cartridge">
            <Button icon="eject" onClick={() => act('Eject')}>
              {cartridge_name}
            </Button>
          </LabeledList.Item>
        )}
        {!!idInserted && (
          <LabeledList.Item label="ID Card">
            <Button icon="eject" onClick={() => act('Authenticate')}>
              {idLink}
            </Button>
          </LabeledList.Item>
        )}
        {!!pen && (
          <LabeledList.Item label="Pen">
            <Button icon="eject" onClick={() => act('RemovePen')}>
              Remove pen
            </Button>
          </LabeledList.Item>
        )}
        <LabeledList.Item label="Reset">
          <Button icon="power-off" onClick={() => act('ResetPda')}>
            Reset PDA
          </Button>
        </LabeledList.Item>
      </LabeledList>
    </Section>
  );
};
