import { binaryInsertWith } from 'common/collections';
import { type ReactNode, useState } from 'react';
import { useBackend } from 'tgui/backend';
import {
  Box,
  Button,
  Input,
  Section,
  Stack,
  Tabs,
  Tooltip,
} from 'tgui-core/components';
import type { PreferencesMenuActions } from '../generated/PreferencesMenu';
import type { PreferencesMenuData } from './data';
import features from './preferences/features';
import { FeatureValueInput } from './preferences/features/base';

type PreferenceChild = {
  name: string;
  children: ReactNode;
};

const binaryInsertPreference = (
  collection: PreferenceChild[],
  value: PreferenceChild,
) => binaryInsertWith(collection, value, (child) => child.name);

function sortPref(k: [string, PreferenceChild[]]) {
  k[1].sort((a, b) => a.name.localeCompare(b.name));
  return k;
}

const sortByName = (array: [string, PreferenceChild[]][]) =>
  array.map((k, _) => sortPref(k)).sort((a, b) => a[0].localeCompare(b[0]));

export const GamePreferencesPage = (props) => {
  const { act, data } = useBackend<
    PreferencesMenuData,
    PreferencesMenuActions
  >();

  const gamePreferences: Record<string, PreferenceChild[]> = {};

  for (const [featureId, value] of Object.entries(
    data.character_preferences?.game_preferences ?? {},
  )) {
    const feature = features[featureId];

    let nameInner: ReactNode = feature?.name || featureId;

    if (feature?.description) {
      nameInner = (
        <Box
          as="span"
          style={{
            borderBottom: '2px dotted rgba(255, 255, 255, 0.8)',
          }}
        >
          {nameInner}
        </Box>
      );
    }

    let name: ReactNode = (
      <Stack.Item grow pr={2} basis={0} ml={2}>
        {nameInner}
      </Stack.Item>
    );

    if (feature?.description) {
      name = (
        <Tooltip content={feature.description} position="bottom-start">
          {name}
        </Tooltip>
      );
    }

    const child = (
      <Stack align="center" key={featureId} pb={2}>
        {name}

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
    );

    const entry = {
      name: feature?.name || featureId,
      children: child,
    };

    const category = feature?.category || 'ERROR';

    gamePreferences[category] = binaryInsertPreference(
      gamePreferences[category] || [],
      entry,
    );
  }

  const [search, setSearch] = useState<string>('');
  const [searchVisible, setSearchVisible] = useState(false);
  const [selectedCategory, setSelectedCategory] = useState<string>('');

  // For some reason, typescript thinks that this call to filter() can change the shape of the array
  const gamePreferenceEntries: [string, ReactNode[]][] = sortByName(
    Object.entries(gamePreferences),
  )
    .map(([category, preferences]): [string, ReactNode[]] => [
      category,
      preferences
        .filter(
          (entry) =>
            !search || entry.name.toLowerCase().includes(search.toLowerCase()),
        )
        .map((entry) => entry.children),
    ])
    .filter((item): item is [string, ReactNode[]] => item[1].length !== 0);

  // The tab on show: the chosen one, or the first while the chosen one has no result for the search.
  const activeEntry =
    gamePreferenceEntries.find(([category]) => category === selectedCategory) ??
    gamePreferenceEntries[0];
  const activeCategory = activeEntry?.[0];
  const activeChildren = activeEntry?.[1];

  return (
    <>
      {!gamePreferenceEntries.length && (
        <Section title="No Results">No results found.</Section>
      )}
      <Box position="absolute" right={4} top={4} style={{ zIndex: '100' }}>
        {searchVisible && (
          <Input width={16} value={search} onChange={(val) => setSearch(val)} />
        )}
        <Button
          selected={searchVisible}
          icon="magnifying-glass"
          tooltip="Search"
          tooltipPosition="bottom"
          onClick={() => {
            setSearchVisible(!searchVisible);
            setSearch('');
          }}
        />
      </Box>
      <Stack vertical fill>
        <Stack.Item>
          <Tabs fluid>
            {gamePreferenceEntries.map(([category]) => (
              <Tabs.Tab
                key={category}
                selected={category === activeCategory}
                onClick={() => setSelectedCategory(category)}
              >
                {category}
              </Tabs.Tab>
            ))}
          </Tabs>
        </Stack.Item>
        <Stack.Item grow basis={0} overflowY="auto" fontSize={1.5}>
          <Section fill title={activeCategory}>
            {activeChildren}
          </Section>
        </Stack.Item>
      </Stack>
    </>
  );
};
