import { type ReactNode, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Box, Button, Input, Section, Stack, Tabs } from 'tgui-core/components';
import type { PreferencesMenuActions } from '../generated/PreferencesMenu';
import type { PreferencesMenuData } from './data';
import { clientOptionEntries } from './clientOptions';
import { arrangeOptions, type OptionEntry } from './gameOptionsLayout';
import features from './preferences/features';
import { FeatureValueInput } from './preferences/features/base';

export const GamePreferencesPage = (props: {
  /** The active tab is held by the window. */
  category: string;
  setCategory: (category: string) => void;
}) => {
  const { category: selectedCategory, setCategory: setSelectedCategory } =
    props;
  const { act, data } = useBackend<
    PreferencesMenuData,
    PreferencesMenuActions
  >();

  const entries: OptionEntry<ReactNode>[] = Object.entries(
    data.character_preferences?.game_preferences ?? {},
  )
    // A hot-reloaded panel can still receive the retired keys from the previous game image.
    .filter(([key]) => key !== 'UI_style' && key !== 'ui_scale')
    .map(([featureId, value]) => {
      const feature = features[featureId];
      const name = feature?.name || featureId;
      return {
        name,
        category: feature?.category || 'ERROR',
        group: feature?.group || 'Other',
        item: (
          <Stack align="center" key={featureId} py={0.5}>
            <Stack.Item grow basis={0} pr={2}>
              {name}
            </Stack.Item>
            <Stack.Item grow basis={0}>
              {(feature && (
                <FeatureValueInput
                  feature={feature}
                  featureId={featureId}
                  value={value}
                  act={act}
                />
              )) || (
                <Box as="b" color="red">
                  ...is not filled out properly!!!
                </Box>
              )}
            </Stack.Item>
          </Stack>
        ),
      };
    });

  entries.push(...clientOptionEntries((tool) => act('open_tool', { tool })));

  const [search, setSearch] = useState<string>('');
  const [searchVisible, setSearchVisible] = useState(false);

  const tabs = arrangeOptions(entries, search);
  // The tab on show: the chosen one, or the first while the chosen one has no result for the search.
  const active =
    tabs.find((tab) => tab.category === selectedCategory) ?? tabs[0];

  return (
    <Stack vertical fill>
      <Stack.Item>
        <Stack align="center">
          <Stack.Item grow>
            <Tabs fluid>
              {tabs.map((tab) => (
                <Tabs.Tab
                  key={tab.category}
                  selected={tab.category === active?.category}
                  onClick={() => setSelectedCategory(tab.category)}
                >
                  {tab.category}
                </Tabs.Tab>
              ))}
            </Tabs>
          </Stack.Item>
          {searchVisible && (
            <Stack.Item>
              <Input
                width={14}
                autoFocus
                value={search}
                onChange={(val) => setSearch(val)}
              />
            </Stack.Item>
          )}
          <Stack.Item>
            <Button
              selected={searchVisible}
              icon="magnifying-glass"
              onClick={() => {
                setSearchVisible(!searchVisible);
                setSearch('');
              }}
            />
          </Stack.Item>
        </Stack>
      </Stack.Item>
      <Stack.Item grow basis={0} overflowY="auto">
        {active ? (
          <Stack vertical>
            {active.groups.map((group) => (
              <Stack.Item key={group.group}>
                <Section title={group.group}>{group.items}</Section>
              </Stack.Item>
            ))}
          </Stack>
        ) : (
          <Section title="No Results">No results found.</Section>
        )}
      </Stack.Item>
    </Stack>
  );
};
