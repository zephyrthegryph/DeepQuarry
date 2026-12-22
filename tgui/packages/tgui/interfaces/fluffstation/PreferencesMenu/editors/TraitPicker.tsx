import { useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import {
  Box,
  Button,
  Dropdown,
  Input,
  Section,
  Stack,
} from 'tgui-core/components';
import type { PrefEditorTraitPickerStatic } from '../../../generated/_schemas';
import type { EditorProps } from './index';
import { type TraitChoice, traitGroups } from './traitGroups';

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
  const selectedSet = new Set(selected);
  const query = search.trim().toLowerCase();
  const groups = useMemo(
    () => traitGroups(available, selected, allTraits),
    [available, selected, allTraits],
  );
  const color = COLUMN_COLOR[categoryKey];

  return (
    <Section fill scrollable title={label}>
      {['Selected', 'Available'].map((heading) => (
        <Box key={heading}>
          <Box mt={0.5} mb={0.25} bold color={color} fontSize="1.1em">
            {heading}
          </Box>
          {heading === 'Selected' && !selected.length && (
            <Label italic>None</Label>
          )}
          {groups.map((group) => {
            const picked = group.choices.filter((c) => selectedSet.has(c.path));
            const selectedRows = heading === 'Selected';
            // Stackable variants stay available until the last one is picked.
            // Show each selection separately so removal always has one target.
            if (selectedRows && (group.multiple || picked.length > 1)) {
              return picked.map((choice) => (
                <TraitRow
                  key={choice.path}
                  name={allTraits[choice.path].name}
                  choices={[choice]}
                  current={choice.path}
                  allTraits={allTraits}
                  category={categoryKey}
                />
              ));
            }
            if (
              selectedRows ? !picked.length : !group.multiple && picked.length
            )
              return null;
            const choices = selectedRows
              ? group.choices
              : group.choices.filter(({ path }) => !selectedSet.has(path));
            if (!choices.length) return null;
            const match =
              !selectedRows &&
              query &&
              !group.name.toLowerCase().includes(query)
                ? choices.find(({ path }) =>
                    [allTraits[path].name, allTraits[path].desc].some((text) =>
                      text.toLowerCase().includes(query),
                    ),
                  )
                : choices[0];
            if (!match) return null;
            return (
              <TraitRow
                key={group.name}
                name={
                  choices.length === 1
                    ? allTraits[choices[0].path].name
                    : group.name
                }
                choices={choices}
                current={selectedRows ? picked[0]?.path : undefined}
                suggested={match.path}
                allTraits={allTraits}
                category={categoryKey}
              />
            );
          })}
        </Box>
      ))}
    </Section>
  );
};

const TraitRow = ({
  name,
  choices,
  current,
  suggested,
  allTraits,
  category,
}: {
  name: string;
  choices: TraitChoice[];
  current?: string;
  suggested?: string;
  allTraits: PrefEditorTraitPickerStatic['all_traits'];
  category: keyof typeof COLUMN_COLOR;
}) => {
  const { act } = useBackend();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<string>();
  const choice =
    choices.find((c) => c.path === (current ?? draft)) ??
    choices.find((c) => c.path === suggested) ??
    choices[0];
  const { cost, desc } = allTraits[choice.path];
  const costText = (value: number) => (value > 0 ? '+' + value : String(value));
  return (
    <Box mb={0.25} fontSize="1.15em">
      <Box style={{ display: 'flex', alignItems: 'center', gap: '0.333em' }}>
        <Button
          compact
          icon={current ? 'times' : 'plus'}
          color={current ? 'bad' : COLUMN_COLOR[category]}
          onClick={() =>
            send(act, current ? 'remove_trait' : 'add_trait', {
              category,
              trait_path: choice.path,
            })
          }
        />
        <Box
          bold
          style={{
            cursor: 'pointer',
            flex: 1,
            minWidth: 0,
            overflowWrap: 'anywhere',
            whiteSpace: 'normal',
          }}
          onClick={() => setOpen((v) => !v)}
        >
          {name}
        </Box>
        {choices.length > 1 && (
          <Box
            className="TraitPicker__variant"
            style={{ flex: '0 1 45%', minWidth: 0 }}
          >
            <Dropdown
              fluid
              menuWidth="20em"
              selected={choice.path}
              displayText={choice.label}
              options={choices.map(({ path, label }) => ({
                value: path,
                displayText: (
                  <span
                    style={{ whiteSpace: 'normal', overflowWrap: 'anywhere' }}
                  >
                    {label + ' (' + costText(allTraits[path].cost) + ')'}
                  </span>
                ),
              }))}
              onSelected={(value) => {
                const path = String(value);
                if (!current) setDraft(path);
                else if (path !== current)
                  send(act, 'replace_trait', {
                    category,
                    previous: current,
                    trait_path: path,
                  });
              }}
            />
          </Box>
        )}
        <Label style={{ flex: '0 0 auto' }}>({costText(cost)})</Label>
      </Box>
      {open && (
        <Label
          fontSize="1em"
          pl={3}
          pr={1}
          style={{ whiteSpace: 'normal', overflowWrap: 'anywhere' }}
        >
          {desc}
        </Label>
      )}
    </Box>
  );
};
