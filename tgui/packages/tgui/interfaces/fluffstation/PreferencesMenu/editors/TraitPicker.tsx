// FluffAdd — Trait picker UI. Three columns (positive/neutral/negative), point + max-trait
// budget header, blood color swatch, click-to-add from the pool, click-to-remove from the
// selected list.

import { useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import {
  Box,
  Button,
  ColorBox,
  Input,
  Section,
  Stack,
} from 'tgui-core/components';
import type { PrefEditorTraitPickerStatic } from '../../../generated/_schemas';
import type { EditorProps } from './index';

const send = (
  act: ReturnType<typeof useBackend>['act'],
  action: string,
  params: Record<string, unknown>,
) => act('editor_action', { editor: 'trait_picker', action, params });

const COLUMN_COLOR: Record<'pos' | 'neu' | 'neg', string> = {
  pos: 'good',
  neu: 'label',
  neg: 'bad',
};

export const TraitPicker = ({
  data: d,
  staticData: s,
}: EditorProps<'trait_picker'>) => {
  const { act } = useBackend();
  const [search, setSearch] = useState('');

  if (!s) return null;

  const pointsRemaining = d.starting_trait_points - d.points_used;
  const traitsRemaining = d.max_traits - d.total_traits;

  return (
    // The page fills the window: the budget header keeps its height and the three columns share the rest, each scrolling by itself.
    <Box style={{ height: '100%', display: 'flex', flexDirection: 'column' }}>
      <Box
        mb={1}
        px={1}
        py={0.5}
        style={{
          flex: '0 0 auto',
          backgroundColor: 'rgba(255,255,255,0.05)',
          borderRadius: '0.167em',
        }}
      >
        <Stack align="center">
          <Stack.Item grow>
            <Box fontSize="1.1em">
              <Box inline color={pointsRemaining < 0 ? 'bad' : 'good'} bold>
                {pointsRemaining}
              </Box>{' '}
              points left ({d.points_used}/{d.starting_trait_points} spent) ·{' '}
              <Box inline color={traitsRemaining < 0 ? 'bad' : 'good'} bold>
                {traitsRemaining}
              </Box>{' '}
              trait slots left ({d.total_traits}/{d.max_traits})
            </Box>
          </Stack.Item>
          <Stack.Item>
            <Stack inline align="center">
              <Stack.Item>Blood:</Stack.Item>
              <Stack.Item>
                <ColorBox color={d.blood_color} />
              </Stack.Item>
              <Stack.Item>
                <Button
                  icon="palette"
                  onClick={() => send(act, 'set_blood_color', {})}
                >
                  {d.blood_color}
                </Button>
              </Stack.Item>
            </Stack>
          </Stack.Item>
        </Stack>
        <Box mt={1}>
          <Input
            fluid
            placeholder="Search traits…"
            value={search}
            onChange={(v) => setSearch(v)}
          />
        </Box>
      </Box>
      <Box
        style={{
          flex: '1 1 0',
          minHeight: 0,
          display: 'grid',
          gridTemplateColumns: 'repeat(3, minmax(0, 1fr))',
          gridTemplateRows: 'minmax(0, 1fr)',
          gap: '0.5em',
        }}
      >
        <Box style={{ minWidth: 0, minHeight: 0, height: '100%' }}>
          <TraitColumn
            label="Positive"
            categoryKey="pos"
            available={s.positive_traits}
            selected={d.pos_traits}
            allTraits={s.all_traits}
            search={search}
          />
        </Box>
        <Box style={{ minWidth: 0, minHeight: 0, height: '100%' }}>
          <TraitColumn
            label="Neutral"
            categoryKey="neu"
            available={s.neutral_traits}
            selected={d.neu_traits}
            allTraits={s.all_traits}
            search={search}
          />
        </Box>
        <Box style={{ minWidth: 0, minHeight: 0, height: '100%' }}>
          <TraitColumn
            label="Negative"
            categoryKey="neg"
            available={s.negative_traits}
            selected={d.neg_traits}
            allTraits={s.all_traits}
            search={search}
          />
        </Box>
      </Box>
    </Box>
  );
};

const TraitColumn = ({
  label,
  categoryKey,
  available,
  selected,
  allTraits,
  search,
}: {
  label: string;
  categoryKey: 'pos' | 'neu' | 'neg';
  available: string[];
  selected: string[];
  allTraits: PrefEditorTraitPickerStatic['all_traits'];
  search: string;
}) => {
  const { act } = useBackend();
  const selectedSet = new Set(selected);
  const lcSearch = search.trim().toLowerCase();
  const matches = (path: string) => {
    if (!lcSearch) return true;
    const meta = allTraits[path];
    if (!meta) return false;
    return (
      meta.name.toLowerCase().includes(lcSearch) ||
      meta.desc.toLowerCase().includes(lcSearch)
    );
  };
  const color = COLUMN_COLOR[categoryKey];

  return (
    <Section fill scrollable title={label}>
      <Box>
        <Box mb={0.25} bold color={color} fontSize="1.1em">
          Selected
        </Box>
        {selected.length === 0 && (
          <Label italic mb={0.5} fontSize="1.05em">
            None
          </Label>
        )}
        {selected.map((path) => {
          const meta = allTraits[path];
          if (!meta) return null;
          return (
            <TraitRow
              key={path}
              meta={meta}
              action="remove_trait"
              categoryKey={categoryKey}
              path={path}
              icon="times"
              iconColor="bad"
            />
          );
        })}
        <Box mt={0.75} mb={0.25} bold color={color} fontSize="1.1em">
          Available
        </Box>
        {available
          .filter((path) => !selectedSet.has(path) && matches(path))
          .map((path) => {
            const meta = allTraits[path];
            if (!meta) return null;
            return (
              <TraitRow
                key={path}
                meta={meta}
                action="add_trait"
                categoryKey={categoryKey}
                path={path}
                icon="plus"
                iconColor={color}
              />
            );
          })}
      </Box>
    </Section>
  );
};

const TraitRow = ({
  meta,
  action,
  categoryKey,
  path,
  icon,
  iconColor,
}: {
  meta: { name: string; desc: string; cost: number; category: number };
  action: 'add_trait' | 'remove_trait';
  categoryKey: 'pos' | 'neu' | 'neg';
  path: string;
  icon: string;
  iconColor: string;
}) => {
  const { act } = useBackend();
  const [open, setOpen] = useState(false);
  const costStr =
    meta.cost === 0 ? '0' : meta.cost > 0 ? `+${meta.cost}` : `${meta.cost}`;
  return (
    <Box mb={0.25} fontSize="1.15em">
      <Box style={{ display: 'flex', alignItems: 'center', gap: '0.333em' }}>
        <Button
          compact
          icon={icon}
          color={iconColor}
          onClick={() =>
            send(act, action, {
              category: categoryKey,
              trait_path: path,
            })
          }
        />
        <Box
          style={{
            cursor: 'pointer',
            flex: 1,
            minWidth: 0,
            display: 'flex',
            alignItems: 'baseline',
            gap: '0.333em',
          }}
          onClick={() => setOpen((v) => !v)}
        >
          <Box
            bold
            style={{
              flex: 1,
              minWidth: 0,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {meta.name}
          </Box>
          <Label style={{ flex: '0 0 auto' }}>({costStr})</Label>
        </Box>
      </Box>
      {open && (
        <Label fontSize="1em" pl={3} pr={1}>
          {meta.desc}
        </Label>
      )}
    </Box>
  );
};
