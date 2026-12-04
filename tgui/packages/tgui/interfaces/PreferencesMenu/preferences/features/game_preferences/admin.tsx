import {
  CheckboxInput,
  type Feature,
  FeatureColorInput,
  type FeatureToggle,
} from '../base';

export const CHAT_ATTACKLOGS: FeatureToggle = {
  name: 'Attack Log Messages',
  category: 'Admin',
  group: 'Chat',
  description: 'Show attack logs.',
  component: CheckboxInput,
};

export const CHAT_PRAYER: FeatureToggle = {
  name: 'Chat Prayers',
  category: 'Admin',
  group: 'Chat',
  description: 'Show prayers.',
  component: CheckboxInput,
};

export const SOUND_ADMINHELP: FeatureToggle = {
  name: 'Adminhelp Sound',
  category: 'Admin',
  group: 'Alerts',
  description: 'Enables playing the bwoink when a new adminhelp is sent.',
  component: CheckboxInput,
};

export const CHAT_RADIO: FeatureToggle = {
  name: 'Radio Chatter',
  category: 'Admin',
  group: 'Chat',
  description: 'Completely enable/disable hearing any radio anywhere.',
  component: CheckboxInput,
};

export const CHAT_RLOOC: FeatureToggle = {
  name: 'Remote LOOC Chat',
  category: 'Admin',
  group: 'Chat',
  description: 'Hear LOOC from anywhere.',
  component: CheckboxInput,
};

export const CHAT_ADSAY: FeatureToggle = {
  name: 'Living Deadchat',
  category: 'Admin',
  group: 'Chat',
  description: 'Enables seeing deadchat when not observing.',
  component: CheckboxInput,
};

export const ooccolor: Feature<string> = {
  name: 'OOC Color',
  category: 'Admin',
  group: 'Chat',
  description:
    'The color your OOC messages will be. Set to #010000 to use default',
  component: FeatureColorInput,
};
