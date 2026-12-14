// The Preferences tab of character setup: one line of three section tabs and a search box, then the picked section's rows. Every
// option is one row: a label that never changes, the control showing the state, the old tooltip as its help. The rows come from
// model.ts; the server side is the vore_prefs and vore_rules editors and the character preferences filed on the tab (the backup
// group), unchanged. What is open (the section, a rule list, the rule form being edited and its draft, the search) is this
// component's own state, kept by rule list key, so a data update that re-renders or remounts a list keeps it.

import { Fragment, type ReactNode, useEffect, useMemo, useState } from 'react';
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
  nameCount,
  type RuleEdit,
  RuleList,
  ruleCount,
  rulesLog,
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
  type TabData,
  tabWidgets,
} from './model';

type Props = {
  page: PrefCategory;
  values: Record<string, unknown>;
  editorData: EditorDataCache;
};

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
  // The rule form open in each rule list, by its key: the rule's place and the draft as typed.
  const [edits, setEdits] = useState<Record<string, RuleEdit>>({});
  useEffect(() => {
    rulesLog.info('preferences tab mounted');
    return () => rulesLog.info('preferences tab unmounted');
  }, []);
  const section = present.some((s) => s.id === picked)
    ? picked
    : (present[0]?.id ?? 'consent');
  const query = search.trim();
  const shown = query
    ? rows.filter((row) => rowMatches(row, query))
    : rows.filter((row) => row.section === section);

  const view: View = {
    rules,
    sendRules,
    openRules,
    toggleRules: (key: string) =>
      setOpenRules((open) => {
        rulesLog.info(`list ${key} ${open === key ? 'closed' : 'opened'}`);
        return open === key ? null : key;
      }),
    edits,
    setEdit: (key, edit, why) => {
      // Typing is not traced (one line per keystroke); opening, saving and closing a form are.
      if (why !== 'typed') {
        rulesLog.info(
          `form ${edit ? `opened on ${key} at ${edit.index}` : `closed on ${key}`} (${why})`,
        );
      }
      setEdits((all) => {
        const next = { ...all };
        if (edit) next[key] = edit;
        else delete next[key];
        return next;
      });
    },
  };

  return (
    <Box className="PrefsTab">
      <Box className="PrefsTab__bar">
        <Box className="PrefsTab__navlist">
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
        <Box className="PrefsTab__search">
          <Input
            fluid
            placeholder="Search settings"
            value={search}
            onChange={setSearch}
          />
        </Box>
      </Box>
      {!data.prefs && !query && <EmptyState>No body.</EmptyState>}
      {query ? (
        <SearchResults shown={shown} view={view} />
      ) : (
        <SectionView id={section} shown={shown} view={view} />
      )}
    </Box>
  );
};

type View = {
  rules: TabData['rules'];
  sendRules: ReturnType<typeof useVoreRulesSend>;
  openRules: string | null;
  toggleRules: (key: string) => void;
  edits: Record<string, RuleEdit>;
  setEdit: (key: string, edit: RuleEdit | null, why: string) => void;
};

const Heading = ({ children }: { children: string }) => (
  <Box className="PrefsTab__title">{children}</Box>
);

const SectionView = ({
  id,
  shown,
  view,
}: {
  id: SectionId;
  shown: Row[];
  view: View;
}) =>
  id === 'people' ? (
    <Box className="PrefsTab__people">
      {shown.map((row) => (
        <BlockView key={row.id} row={row} view={view} />
      ))}
    </Box>
  ) : (
    <RowGrid rows={shown} view={view} />
  );

const SearchResults = ({ shown, view }: { shown: Row[]; view: View }) => {
  if (!shown.length) {
    return <EmptyState>No match.</EmptyState>;
  }
  const sections = SECTIONS.filter((s) =>
    shown.some((row) => row.section === s.id),
  );
  return (
    <Box>
      {sections.map((s) => (
        <Box key={s.id} mb={0.5}>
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

/// The rows of one section (or of one section's search matches), under their small headings.
const RowGrid = ({ rows, view }: { rows: Row[]; view: View }) => {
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
        parts.push(
          row.control.kind === 'block' ? (
            <BlockView key="row" row={row} view={view} />
          ) : (
            <RowView key="row" row={row} view={view} />
          ),
        );
        return <Fragment key={row.id}>{parts}</Fragment>;
      })}
    </Box>
  );
};

/// A tool that is a block of its own (a name list with its count, the tester): its label, help as the label's tooltip.
const BlockView = ({ row, view }: { row: Row; view: View }) => {
  const { control } = row;
  if (control.kind !== 'block') return null;
  const count =
    view.rules && control.block !== 'tester'
      ? ` ${nameCount(view.rules, control.block)}`
      : '';
  return (
    <Box className="PrefsTab__block" data-row={row.id}>
      <Tooltip content={row.help} position="top">
        <Box className="PrefsTab__heading">
          {row.label}
          {count}
        </Box>
      </Tooltip>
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
};

const RowView = ({ row, view }: { row: Row; view: View }) => {
  const { control } = row;
  const disabled = !!row.off;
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
        <Tooltip content={row.off ?? row.help} position="top">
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
              onClick={() => view.toggleRules(rulesKey)}
            >
              {ruleCount(ruleRows.length)}
            </Button>
          )}
        </Box>
      </Box>
      {open && view.rules && rulesKey !== null && (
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
            edit={view.edits[rulesKey] ?? null}
            onEdit={(edit, why) => view.setEdit(rulesKey, edit, why)}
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
