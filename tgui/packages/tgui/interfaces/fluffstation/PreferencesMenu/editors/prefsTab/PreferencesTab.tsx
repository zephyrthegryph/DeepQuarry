// The Preferences tab of character setup: one page, a section list with a search box on the left (a row of chips when
// narrow), the picked section on the right. Every option is one row: a label that never changes, the control showing the
// state, the old tooltip as help. The rows come from model.ts; the server side is the vore_prefs and vore_rules editors and
// the character preferences filed on the tab (the backup group), unchanged. What is open (the section, a mechanic's rules,
// the search) is this component's own state, so a data update keeps it.

import { Fragment, type ReactNode, useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { Box, Button, Input, Tooltip } from 'tgui-core/components';
import { EmptyState } from '../../../../common/EmptyState';
import {
  SearchableDropdown,
  Segmented,
  SliderBox,
  Switch,
} from '../../controls';
import { PrefWidget } from '../../PrefWidget';
import type { PrefCategory } from '../../types';
import type { EditorDataCache } from '../index';
import {
  GLOBAL_KEY,
  NameList,
  RuleList,
  ruleCount,
  Tester,
  useVoreRulesSend,
} from '../VoreRulesEditor';
import {
  buildRows,
  consentOptions,
  type Row,
  rowMatches,
  SECTIONS,
  type SectionId,
  type Senders,
  sectionTitle,
  type TabData,
  tabWidgets,
} from './model';

type Props = {
  page: PrefCategory;
  values: Record<string, unknown>;
  editorData: EditorDataCache;
};

const NO_BODY =
  'Vore preferences are available once you have a body to hold them.';

export const PreferencesTab = ({ page, values, editorData }: Props) => {
  const { act } = useBackend();
  const sendRules = useVoreRulesSend();
  const send: Senders = useMemo(
    () => ({
      vorePrefs: (action, params) =>
        act('editor_action', {
          editor: 'vore_prefs',
          action,
          params: params ?? {},
        }),
      voreRules: sendRules,
      pref: (key, value) => act('update_preference', { key, value }),
    }),
    [act, sendRules],
  );
  const vorePrefs = editorData.vore_prefs;
  const rules = editorData.vore_rules ?? null;
  const data: TabData = {
    prefs: vorePrefs?.prefs ?? null,
    spont: vorePrefs?.spont ?? null,
    adult: vorePrefs?.adult ?? null,
    rules,
    widgets: tabWidgets(page),
    values,
  };
  const rows = buildRows(data, send);
  const present = SECTIONS.filter((s) =>
    rows.some((row) => row.section === s.id),
  );

  const [picked, setPicked] = useState<SectionId>('consent');
  const [search, setSearch] = useState('');
  const [openRules, setOpenRules] = useState<string | null>(null);
  const section = present.some((s) => s.id === picked)
    ? picked
    : (present[0]?.id ?? 'consent');
  const query = search.trim();
  const shown = query
    ? rows.filter((row) => rowMatches(row, query))
    : rows.filter((row) => row.section === section);

  const view = {
    rows,
    rules,
    sendRules,
    openRules,
    toggleRules: (key: string) =>
      setOpenRules((open) => (open === key ? null : key)),
  };

  return (
    <Box className="PrefsTab">
      <Box className="PrefsTab__layout">
        <Box className="PrefsTab__nav">
          <Input
            fluid
            placeholder="Search settings"
            value={search}
            onChange={setSearch}
          />
          <Box className="PrefsTab__navlist" mt={0.4}>
            {present.map((s) => (
              <Button
                key={s.id}
                className="PrefsTab__navitem"
                selected={!query && s.id === section}
                onClick={() => {
                  setSearch('');
                  setPicked(s.id);
                }}
              >
                {s.title}
              </Button>
            ))}
          </Box>
        </Box>
        <Box className="PrefsTab__main">
          {query ? (
            <SearchResults shown={shown} query={query} view={view} />
          ) : (
            <SectionView
              id={section}
              shown={shown}
              view={view}
              noBody={!data.prefs}
            />
          )}
        </Box>
      </Box>
    </Box>
  );
};

type View = {
  rows: Row[];
  rules: TabData['rules'];
  sendRules: ReturnType<typeof useVoreRulesSend>;
  openRules: string | null;
  toggleRules: (key: string) => void;
};

const Heading = ({ children }: { children: string }) => (
  <Box className="PrefsTab__title">{children}</Box>
);

const SectionView = ({
  id,
  shown,
  view,
  noBody,
}: {
  id: SectionId;
  shown: Row[];
  view: View;
  noBody: boolean;
}) => (
  <Box>
    <Heading>{sectionTitle(id)}</Heading>
    {id === 'consent' && (
      <Box color="label" mb={0.5}>
        Each mechanic has a setting, and rules that are checked in order above
        it: the first rule whose conditions all hold decides.
        <br />
        With no rule deciding, the setting applies. The rules for every mechanic
        are checked before any mechanic's own.
      </Box>
    )}
    {noBody && id !== 'backup' && id !== 'other' && (
      <Box mb={0.5}>
        <EmptyState>{NO_BODY}</EmptyState>
      </Box>
    )}
    <RowGrid rows={shown} view={view} />
  </Box>
);

const SearchResults = ({
  shown,
  query,
  view,
}: {
  shown: Row[];
  query: string;
  view: View;
}) => {
  if (!shown.length) {
    return (
      <Box>
        <Heading>Search</Heading>
        <EmptyState>No setting matches "{query}".</EmptyState>
      </Box>
    );
  }
  const sections = SECTIONS.filter((s) =>
    shown.some((row) => row.section === s.id),
  );
  return (
    <Box>
      {sections.map((s) => (
        <Box key={s.id} mb={0.75}>
          <Heading>{s.title}</Heading>
          <RowGrid
            rows={shown.filter((row) => row.section === s.id)}
            view={view}
          />
        </Box>
      ))}
    </Box>
  );
};

/// The rows of one section (or of one section's search matches), under their headings, with the line saying why governed
/// rows are off once above the first of them.
const RowGrid = ({ rows, view }: { rows: Row[]; view: View }) => {
  const said = new Set<string>();
  let heading: string | undefined;
  return (
    <Box className="PrefsTab__rows">
      {rows.map((row) => {
        const parts: ReactNode[] = [];
        if (row.heading && row.heading !== heading) {
          parts.push(
            <Box key="h" className="PrefsTab__wide PrefsTab__heading">
              {row.heading}
            </Box>,
          );
        }
        heading = row.heading;
        if (row.off && !said.has(row.off)) {
          said.add(row.off);
          parts.push(
            <Box key="off" className="PrefsTab__wide" color="average">
              {row.off}
            </Box>,
          );
        }
        parts.push(<RowView key="row" row={row} view={view} />);
        return <Fragment key={row.id}>{parts}</Fragment>;
      })}
    </Box>
  );
};

const RowView = ({ row, view }: { row: Row; view: View }) => {
  const { control } = row;
  const disabled = !!row.off;
  if (control.kind === 'block') {
    return (
      <Box className="PrefsTab__wide PrefsTab__block" data-row={row.id}>
        <Box bold>{row.label}</Box>
        {row.help && (
          <Box color="label" mb={0.3}>
            {row.help}
          </Box>
        )}
        {view.rules &&
          (control.block === 'tester' ? (
            <Tester data={view.rules} send={view.sendRules} />
          ) : (
            <NameList
              listKey={control.block}
              data={view.rules}
              send={view.sendRules}
            />
          ))}
      </Box>
    );
  }
  const rulesKey =
    control.kind === 'consent'
      ? control.mechanic.id
      : control.kind === 'rules'
        ? GLOBAL_KEY
        : null;
  const ruleRows =
    control.kind === 'consent'
      ? control.mechanic.rules
      : control.kind === 'rules'
        ? (view.rules?.global_rules ?? [])
        : [];
  const open = rulesKey !== null && view.openRules === rulesKey;
  return (
    <>
      <Box
        className="PrefsTab__row"
        data-row={row.id}
        style={{ opacity: disabled ? 0.6 : 1 }}
      >
        <Tooltip content={row.help} position="top">
          <Label className="PrefsTab__label">{row.label}</Label>
        </Tooltip>
        <Box className="PrefsTab__control">
          <RowControl row={row} disabled={disabled} />
          {rulesKey !== null && (
            <Button
              compact
              color="transparent"
              icon={open ? 'chevron-up' : 'chevron-down'}
              disabled={disabled}
              tooltip={open ? 'Hide the rules' : 'Show and edit the rules'}
              onClick={() => view.toggleRules(rulesKey)}
            >
              {ruleCount(ruleRows.length)}
            </Button>
          )}
        </Box>
      </Box>
      {open && view.rules && (
        <Box className="PrefsTab__wide PrefsTab__rules">
          <RuleList
            listKey={rulesKey}
            rules={ruleRows}
            cap={
              rulesKey === GLOBAL_KEY
                ? view.rules.menu.caps.global_rules
                : view.rules.menu.caps.rules
            }
            menu={view.rules.menu}
            send={view.sendRules}
          />
        </Box>
      )}
    </>
  );
};

const RowControl = ({ row, disabled }: { row: Row; disabled: boolean }) => {
  const { control } = row;
  switch (control.kind) {
    case 'switch':
      return (
        <Switch
          checked={control.checked}
          onToggle={control.onToggle}
          disabled={disabled}
          tooltip={row.help}
        />
      );
    case 'segmented':
      return (
        <Segmented
          options={control.options}
          value={control.value}
          onSelect={control.onSelect}
          disabled={disabled}
        />
      );
    case 'dropdown':
      return (
        <Box style={{ width: '16em', maxWidth: '100%' }}>
          <SearchableDropdown
            options={control.options}
            value={control.value}
            onSelect={control.onSelect}
          />
        </Box>
      );
    case 'number':
      return (
        <Box style={{ width: '11em', maxWidth: '100%' }}>
          {disabled ? (
            <Label>
              {control.value}
              {control.unit ?? ''}
            </Label>
          ) : (
            <SliderBox
              serverValue={control.value}
              min={control.min}
              max={control.max}
              step={control.step}
              onCommit={control.onCommit}
            />
          )}
        </Box>
      );
    case 'consent':
      return (
        <Segmented
          options={consentOptions(control.mechanic)}
          value={String(control.mechanic.setting)}
          disabled={disabled}
          onSelect={control.onSelect}
        />
      );
    case 'widget':
      return <PrefWidget item={control.item} />;
    default:
      return null;
  }
};
