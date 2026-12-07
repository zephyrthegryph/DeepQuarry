import { useEffect, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Button, Icon, NoticeBox, Stack, Tabs } from 'tgui-core/components';
import { EmptyState } from '../common/EmptyState';
import type { VorePanelActions } from '../generated/VorePanel';
import type { Data } from './types';
import { VoreSetupContext } from './VorePanelElements/voreSetup';
import { VoreBellySelectionAndCustomization } from './VorePanelMainTabs/VoreBellySelectionAndCustomization';
import { VoreInsidePanel } from './VorePanelMainTabs/VoreInsidePanel';
import { VoreSoulcatcher } from './VorePanelMainTabs/VoreSoulcatcher';
import { VoreUserGeneral } from './VorePanelMainTabs/VoreUserGeneral';
import { VoreContentsPreyPanel } from './VoreSelectedBellyTabs/VoreContentsPreyPanel';

/**
 * There are three main sections to this UI.
 *  - The Inside Panel, where all relevant data for interacting with a belly you're in is located.
 *  - The soulcatcher, which allows to capture prey after digestion to entrap them.
 *  - The Belly Selection Panel, where you can select what belly people will go into and customize the active one.
 *  - User Preferences, where you can adjust all of your vore preferences on the fly.
 */

export const VorePanel = () => {
  const { act, data } = useBackend<Data, VorePanelActions>();

  const {
    active_tab,
    active_vore_tab,
    persist_edit_mode,
    inside,
    our_bellies,
    selected,
    soulcatcher,
    abilities,
    show_pictures,
    icon_overflow,
    prey_abilities,
    intent_data,
    host_mobtype,
    unsaved_changes,
    vore_words,
    general_pref_data,
    min_belly_name,
    max_belly_name,
    presets,
    setup,
  } = data;

  const [editMode, setEditMode] = useState(!!persist_edit_mode);

  useEffect(() => {
    if (active_tab === 1 && !inside?.ref) {
      act('change_tab', { tab: 0 });
    }
  }, [inside?.ref]);

  const tabs: (React.JSX.Element | null | undefined)[] = [];

  tabs[0] = our_bellies && selected && host_mobtype && (
    <VoreBellySelectionAndCustomization
      activeVoreTab={active_vore_tab}
      our_bellies={our_bellies}
      selected={selected}
      show_pictures={show_pictures}
      host_mobtype={host_mobtype}
      icon_overflow={icon_overflow}
      vore_words={vore_words}
      toggleEditMode={setEditMode}
      editMode={editMode}
      persist_edit_mode={persist_edit_mode}
      minBellyName={min_belly_name}
      maxBellyName={max_belly_name}
      presets={presets}
    />
  );
  tabs[1] =
    !setup && inside ? (
      <VoreContentsPreyPanel
        inside={inside}
        prey_abilities={prey_abilities}
        intent_data={intent_data}
        show_pictures={show_pictures}
        icon_overflow={icon_overflow}
      />
    ) : undefined;
  tabs[2] = our_bellies && soulcatcher && abilities && (
    <VoreSoulcatcher
      our_bellies={our_bellies}
      soulcatcher={soulcatcher}
      abilities={abilities}
      toggleEditMode={setEditMode}
      editMode={editMode}
      persist_edit_mode={persist_edit_mode}
    />
  );
  tabs[3] =
    !setup && general_pref_data && our_bellies ? (
      <VoreUserGeneral
        general_pref_data={general_pref_data}
        our_bellies={our_bellies}
        editMode={editMode}
        presets={presets}
      />
    ) : undefined;

  return (
    <Window
      width={1030}
      height={760}
      theme="abstract"
      title={setup ? 'Vore Panel: character setup' : undefined}
    >
      <Window.Content>
        <VoreSetupContext.Provider value={!!setup}>
          <Stack fill vertical>
            {!!setup && (
              <Stack.Item>
                <NoticeBox info>
                  <Stack align="center">
                    <Stack.Item grow>
                      Character setup: the bellies of your character slot.
                      Saving in game overwrites this (the Vore Panel&apos;s Save
                      in a round writes your body&apos;s bellies to the slot).
                    </Stack.Item>
                    {!!unsaved_changes && (
                      <>
                        <Stack.Item>
                          <Button icon="save" onClick={() => act('saveprefs')}>
                            Save to slot
                          </Button>
                        </Stack.Item>
                        <Stack.Item>
                          <Button
                            icon="undo"
                            onClick={() => act('reloadprefs')}
                          >
                            Discard
                          </Button>
                        </Stack.Item>
                      </>
                    )}
                  </Stack>
                </NoticeBox>
              </Stack.Item>
            )}
            <Stack.Item>
              {(!setup && unsaved_changes && (
                <NoticeBox danger>
                  <Stack>
                    <Stack.Item basis="90%">
                      Warning: Unsaved Changes!
                    </Stack.Item>
                    <Stack.Item>
                      <Button icon="save" onClick={() => act('saveprefs')}>
                        Save Prefs
                      </Button>
                    </Stack.Item>
                    <Stack.Item>
                      <Button
                        icon="download"
                        onClick={() => {
                          act('saveprefs');
                          act('exportpanel');
                        }}
                      >
                        Save Prefs & Export Selected Belly
                      </Button>
                    </Stack.Item>
                  </Stack>
                </NoticeBox>
              )) ||
                ''}
            </Stack.Item>
            {!setup && (
              <Stack.Item
                basis={inside?.desc?.length || 0 > 500 ? '30%' : '20%'}
              >
                <VoreInsidePanel inside={inside} />
              </Stack.Item>
            )}
            <Stack.Item>
              <Tabs>
                <Tabs.Tab
                  selected={active_tab === 0}
                  onClick={() => act('change_tab', { tab: 0 })}
                >
                  Bellies
                  <Icon name="list" ml={0.5} />
                </Tabs.Tab>
                {!!inside?.ref && (
                  <Tabs.Tab
                    selected={active_tab === 1}
                    onClick={() => act('change_tab', { tab: 1 })}
                  >
                    Inside
                    <Icon name="person-shelter" ml={0.5} />
                  </Tabs.Tab>
                )}
                <Tabs.Tab
                  selected={active_tab === 2}
                  onClick={() => act('change_tab', { tab: 2 })}
                >
                  Soulcatcher
                  <Icon name="ghost" ml={0.5} />
                </Tabs.Tab>
                {!setup && (
                  <Tabs.Tab
                    selected={active_tab === 3}
                    onClick={() => act('change_tab', { tab: 3 })}
                  >
                    General
                    <Icon name="user-circle" ml={0.5} />
                  </Tabs.Tab>
                )}
              </Tabs>
            </Stack.Item>
            <Stack.Item grow>
              {tabs[active_tab] || (
                <EmptyState>This tab's data has not arrived yet.</EmptyState>
              )}
            </Stack.Item>
          </Stack>
        </VoreSetupContext.Provider>
      </Window.Content>
    </Window>
  );
};
