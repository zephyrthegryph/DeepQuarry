import { CheckboxInput, type FeatureToggle } from '../base';

export const screentips_optin: FeatureToggle = {
  name: 'Screentips',
  category: 'Interface',
  group: 'Windows',
  description:
    'Show what clicking and alt-clicking would do to the thing under your mouse.',
  component: CheckboxInput,
};

export const ui_scale: FeatureToggle = {
  name: 'UI scaling',
  category: 'Interface',
  group: 'Display',
  description: 'If UIs should scale up to match your monitor scaling.',
  component: CheckboxInput,
};

export const TGUI_ENABLE_SPELLCHECK: FeatureToggle = {
  name: 'Spellcheck',
  category: 'Interface',
  group: 'Windows',
  description: 'Enables spellchecking on TGUI text areas.',
  component: CheckboxInput,
};

export const windowflashing: FeatureToggle = {
  name: 'Window flashing',
  category: 'Interface',
  group: 'Windows',
  description: `
    When toggled, some important events will make your game icon flash on your
    task tray.
  `,
  component: CheckboxInput,
};

export const BORDERLESS_FULLSCREEN: FeatureToggle = {
  name: 'Borderless fullscreen',
  category: 'Interface',
  group: 'Display',
  description:
    'Puts the game window in borderless fullscreen on the monitor it is on.',
  component: CheckboxInput,
};
