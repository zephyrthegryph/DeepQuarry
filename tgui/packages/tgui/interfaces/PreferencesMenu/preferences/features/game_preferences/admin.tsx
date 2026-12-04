import { CheckboxInput, type FeatureToggle } from '../base';

export const SOUND_ADMINHELP: FeatureToggle = {
  name: 'Adminhelp Sound',
  category: 'Admin',
  group: 'Alerts',
  description: 'Enables playing the bwoink when a new adminhelp is sent.',
  component: CheckboxInput,
};
