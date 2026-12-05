import { CheckboxInput, type FeatureToggle } from '../base';

export const BrowserDevTools: FeatureToggle = {
  name: 'Browser Dev Tools',
  category: 'Interface',
  group: 'Advanced',
  description:
    'When enabled, you can right click -> inspect to open Microsoft Edge dev tools. BYOND 516+ Only.',
  component: CheckboxInput,
};
