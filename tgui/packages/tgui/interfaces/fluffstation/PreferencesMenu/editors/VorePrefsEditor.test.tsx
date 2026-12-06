import { afterEach, describe, expect, it, mock } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';

const sent: [string, Record<string, unknown> | undefined][] = [];
mock.module('../../../../events/act', () => ({
  sendAct: (action: string, payload?: Record<string, unknown>) =>
    sent.push([action, payload]),
}));

const { VorePrefsEditor } = await import('./VorePrefsEditor');

afterEach(() => {
  cleanup();
  sent.length = 0;
});

const prefs = {
  digestable: 1,
  devourable: 1,
  resizable: 1,
  feeding: 1,
  absorbable: 1,
  digest_leave_remains: 0,
  allowmobvore: 1,
  allowtemp: 1,
  permit_healbelly: 1,
  show_vore_fx: 1,
  can_be_drop_prey: 0,
  can_be_drop_pred: 0,
  can_be_afk_prey: 1,
  can_be_afk_pred: 1,
  latejoin_vore: 0,
  latejoin_prey: 0,
  no_spawnpred_warning: 0,
  no_spawnprey_warning: 0,
  no_spawnpred_warning_time: 15,
  no_spawnprey_warning_time: 15,
  no_spawnpred_warning_save: 0,
  no_spawnprey_warning_save: 0,
  allow_spontaneous_tf: 0,
  step_mechanics_active: 1,
  pickup_mechanics_active: 1,
  strip_mechanics_active: 1,
  contaminate_worn_items: 1,
  noisy: 0,
  liq_rec: 0,
  liq_giv: 0,
  liq_apply: 1,
  autotransferable: 1,
  noisy_full: 0,
  allow_mind_transfer: 0,
  drop_vore: 1,
  slip_vore: 1,
  stumble_vore: 1,
  throw_vore: 1,
  phase_vore: 1,
  food_vore: 1,
  consume_liquid_belly: 0,
  digest_pain: 1,
  eating_privacy_global: 0,
  vore_death_privacy: 0,
  allow_mimicry: 1,
  soulcatcher_allow_capture: 0,
  soulcatcher_allow_transfer: 0,
  soulcatcher_allow_takeover: 0,
  soulcatcher_allow_deletion: 0,
  max_voreoverlay_alpha: 255,
  dropdown_preferences: { strip_active: 0, selective_active: 'Default' },
};

const spont = {
  active_belly: 'Stomach',
  bellies: [{ name: 'Stomach', display_name: '' }],
  spont_rear: null,
  spont_front: null,
  spont_left: null,
  spont_right: null,
};

const adult = { visible_tummies: true, micro_pickup: false };

describe('the Preferences tab of character setup', () => {
  it('shows the vore preferences and the spontaneous-vore bellies', () => {
    render(<VorePrefsEditor data={{ adult, prefs, spont }} />);
    expect(screen.getByText('Digestion Allowed')).toBeDefined();
    expect(screen.getByText('Spawn Preferences')).toBeDefined();
    expect(screen.getByText('Spontaneous Vore Bellies')).toBeDefined();
    expect(screen.getByText(/Spont Belly Rear/)).toBeDefined();
  });

  it('sends a button through the preferences window, as the Vore Panel action', () => {
    render(<VorePrefsEditor data={{ adult, prefs, spont }} />);
    fireEvent.click(screen.getByText('Digestion Allowed'));
    expect(sent).toEqual([
      [
        'editor_action',
        { editor: 'vore_prefs', action: 'toggle_digest', params: {} },
      ],
    ]);
  });

  it('says so when there is no body to read the preferences from', () => {
    render(
      <VorePrefsEditor data={{ adult, prefs: null, spont: null }} />,
    );
    expect(screen.getByText(/once you have a body/)).toBeDefined();
  });

  it('holds the adult content settings, which need no body', () => {
    render(<VorePrefsEditor data={{ adult, prefs: null, spont: null }} />);
    expect(screen.getByText('Adult content')).toBeDefined();
    expect(screen.getByText('Visible stomach sprites')).toBeDefined();
    fireEvent.click(screen.getByText('Micro pick-up'));
    expect(sent).toEqual([
      [
        'editor_action',
        {
          editor: 'vore_prefs',
          action: 'toggle_adult',
          params: { pref: 'micro_pickup' },
        },
      ],
    ]);
  });
});
