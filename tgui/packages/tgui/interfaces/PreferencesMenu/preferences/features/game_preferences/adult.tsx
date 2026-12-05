import { CheckboxInput, type FeatureToggle } from '../base';

// Vorey sounds

export const VISIBLE_TUMMIES: FeatureToggle = {
  name: 'Visible Stomach Sprites',
  category: 'Adult content',
  group: 'Visibility and interaction',
  description: 'Enable Seeing the various stomach sprites.',
  component: CheckboxInput,
};
