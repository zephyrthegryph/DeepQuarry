import { useEffect, useState } from 'react';
import { Icon, Stack, Tabs } from 'tgui-core/components';
import { EmptyState } from '../../common/EmptyState';
import type { Data } from '../types';
import { useVoreAct } from '../VorePanelElements/voreAct';
import { useVoreSetup } from '../VorePanelElements/voreSetup';
import { VoreContentsPreyPanel } from '../VoreSelectedBellyTabs/VoreContentsPreyPanel';
import { VoreBellySelectionAndCustomization } from './VoreBellySelectionAndCustomization';
import { VoreSoulcatcher } from './VoreSoulcatcher';
import { VoreUserGeneral } from './VoreUserGeneral';

/**
 * The Vore Panel's tabs and the open tab: the belly list and the selected belly's editor, Inside, the soulcatcher and the general settings.
 * The Vore Panel's window shows them under its notices, and the character creator's Bellies tab shows them in setup mode (VoreSetupContext:
 * Bellies and Soulcatcher only) with its actions sent through the creator (VoreActContext). Both pass the panel's own window data.
 */
export const VorePanelTabs = (props: { data: Data }) => {
  const act = useVoreAct();
  const setup = useVoreSetup();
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
    vore_words,
    general_pref_data,
    min_belly_name,
    max_belly_name,
    presets,
  } = props.data;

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
    <Stack fill vertical>
      <Stack.Item>
        <Tabs>
          <Tabs.Tab
            selected={active_tab === 0}
            onClick={() => act('change_tab', { tab: 0 })}
          >
            Bellies
            <Icon name="list" ml={0.5} />
          </Tabs.Tab>
          {!setup && !!inside?.ref && (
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
  );
};
