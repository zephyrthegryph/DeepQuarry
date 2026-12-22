import {
  CheckboxInput,
  type FeatureNumericData,
  type FeatureValueProps,
  type FeatureNumeric,
  FeatureSliderInput,
  type FeatureToggle,
} from '../base';

function MusicGain(
  props: FeatureValueProps<number, number, FeatureNumericData>,
) {
  return (
    <FeatureSliderInput
      {...props}
      value={Math.round(Number(props.value) * 100)}
      serverData={{ minimum: 0, maximum: 100, step: 1 }}
      handleSetValue={(percent) => props.handleSetValue(percent / 100)}
    />
  );
}

export const SOUND_MIDI: FeatureNumeric = {
  name: 'Admin MIDIs',
  category: 'Sound',
  group: 'Music and media',
  description: 'Volume of music and sounds played by admins.',
  component: MusicGain,
};

export const SOUND_LOBBY: FeatureNumeric = {
  name: 'Lobby music',
  category: 'Sound',
  group: 'Music and media',
  description: 'Volume of the lobby soundtrack.',
  component: MusicGain,
};

export const sound_instruments: FeatureNumeric = {
  name: 'Instruments volume',
  category: 'Sound',
  group: 'Music and media',
  description: 'Volume of instruments.',
  component: FeatureSliderInput,
};

export const SOUND_MENTORHELP: FeatureToggle = {
  name: 'Mentorhelp Pings',
  category: 'Sound',
  group: 'Alerts',
  description: 'Enable hearing mentorhelp pings.',
  component: CheckboxInput,
};

export const media_volume: FeatureNumeric = {
  name: 'Jukebox Volume',
  category: 'Sound',
  group: 'Music and media',
  description: 'The percentage volume of the Jukebox from 0% to 100%.',
  component: FeatureSliderInput,
};
