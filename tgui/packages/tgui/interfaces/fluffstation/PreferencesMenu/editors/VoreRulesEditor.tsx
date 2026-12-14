// The pieces of the Preferences tab that edit /datum/preference_editor/vore_rules: a list of ordered rules (a mechanic's, or the
// ones for every mechanic), the allow and block lists, and the tester. The tab itself (prefsTab/PreferencesTab.tsx) places them.
// A rule is built from dropdowns only (the condition menu comes from the server); the server validates every rule it is sent
// and writes the vore save, so these components keep no copy of the rules. Which rule is being edited, and the draft, belong to
// the caller (the tab keeps them by rule list key), so nothing a data update re-renders can drop an open form.

import { useEffect, useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Box, Button, Dropdown, Icon, Tooltip } from 'tgui-core/components';
import { createLogger } from '../../../../logging';
import type {
  PrefEditorVoreRules,
  PrefRuleRow,
} from '../../../generated/_schemas';

type Menu = PrefEditorVoreRules['menu'];
type Kind = Menu['kinds'][number];
type Condition = PrefRuleRow['conditions'][number];
export type Draft = { verdict: number; conditions: Condition[] };
/// The open form of a rule list: the rule's place in the list (0 for a new one) and the draft as typed so far.
export type RuleEdit = { index: number; draft: Draft };
export type Send = (action: string, params?: Record<string, unknown>) => void;

/// The rule list key of the rules for every mechanic (PREF_RULES_GLOBAL).
export const GLOBAL_KEY = 'all';
const VERDICTS = [
  { value: 0, displayText: 'Refuse' },
  { value: 1, displayText: 'Allow' },
  { value: 2, displayText: 'Ask' },
];
const ROLES = [
  { value: 0, displayText: 'Any role' },
  { value: 1, displayText: 'I am the prey' },
  { value: 2, displayText: 'I am the predator' },
];

const blankCondition = (kind: Kind): Condition => ({
  k: kind.id,
  n: 0,
  a: kind.id === 'actor_species' ? [] : (kind.args[0]?.id ?? null),
  p: kind.amount_mode === 2 ? (kind.amounts[0] ?? 100) : 0,
});

/// The rules panel's trace (info and above reach the server's tgui log): when a list or a form opens, closes or remounts.
export const rulesLog = createLogger('prefs.rules');

export const ruleCount = (n: number) => `${n} ${n === 1 ? 'rule' : 'rules'}`;

const percent = (value: number) => ({ value, displayText: `${value}%` });

const ConditionRow = (props: {
  condition: Condition;
  menu: Menu;
  onChange: (next: Condition) => void;
  onRemove: () => void;
}) => {
  const { condition, menu, onChange, onRemove } = props;
  const kind = menu.kinds.find((entry) => entry.id === condition.k);
  if (!kind) return null;
  const species = Array.isArray(condition.a) ? (condition.a as string[]) : [];
  return (
    <Box className="PrefsRuleEditor__condition">
      <Dropdown
        width="13em"
        menuWidth="13em"
        selected={String(condition.n ? 1 : 0)}
        displayText={condition.n ? 'It is not true that' : 'It is true that'}
        options={[
          { value: 0, displayText: 'It is true that' },
          { value: 1, displayText: 'It is not true that' },
        ]}
        onSelected={(v) => onChange({ ...condition, n: Number(v) })}
      />
      <Dropdown
        width="11em"
        menuWidth="11em"
        selected={kind.id}
        displayText={kind.label}
        options={menu.kinds.map((entry) => ({
          value: entry.id,
          displayText: entry.label,
        }))}
        onSelected={(v) => {
          const next = menu.kinds.find((entry) => entry.id === v);
          if (next) onChange({ ...blankCondition(next), n: condition.n });
        }}
      />
      {kind.args.length > 0 && (
        <Dropdown
          width="15em"
          menuWidth="15em"
          selected={String(condition.a)}
          displayText={
            kind.args.find((arg) => arg.id === condition.a)?.label ?? '?'
          }
          options={kind.args.map((arg) => ({
            value: arg.id,
            displayText: arg.label,
          }))}
          onSelected={(v) => onChange({ ...condition, a: String(v) })}
        />
      )}
      {kind.amount_mode > 0 && (
        <Dropdown
          width="8.5em"
          menuWidth="8.5em"
          selected={String(condition.p)}
          displayText={
            condition.p
              ? `${condition.p}%`
              : kind.amount_mode === 1
                ? 'exactly'
                : '?'
          }
          options={[
            ...(kind.amount_mode === 1
              ? [{ value: 0, displayText: 'exactly' }]
              : []),
            ...kind.amounts.map(percent),
          ]}
          onSelected={(v) => onChange({ ...condition, p: Number(v) })}
        />
      )}
      {kind.id === 'actor_species' && (
        <>
          {species.map((name) => (
            <Button
              key={name}
              icon="times"
              onClick={() =>
                onChange({ ...condition, a: species.filter((s) => s !== name) })
              }
            >
              {name}
            </Button>
          ))}
          {species.length < menu.caps.species && (
            <Dropdown
              width="10em"
              menuWidth="12em"
              selected=""
              displayText="Add a species"
              options={menu.species
                .filter((name) => !species.includes(name))
                .map((name) => ({ value: name, displayText: name }))}
              onSelected={(v) =>
                onChange({ ...condition, a: [...species, String(v)] })
              }
            />
          )}
        </>
      )}
      <Button
        icon="trash"
        color="bad"
        compact
        tooltip="Remove"
        onClick={onRemove}
      />
    </Box>
  );
};

const RuleEditor = (props: {
  menu: Menu;
  draft: Draft;
  onChange: (draft: Draft) => void;
  onSave: () => void;
  onCancel: () => void;
}) => {
  const { menu, draft, onChange, onSave, onCancel } = props;
  const complete = draft.conditions.every(
    (c) => c.k !== 'actor_species' || (Array.isArray(c.a) && c.a.length > 0),
  );
  return (
    <Box className="PrefsRuleEditor">
      <Box className="PrefsRuleEditor__head">
        <Dropdown
          width="7em"
          menuWidth="7em"
          selected={String(draft.verdict)}
          displayText={
            VERDICTS.find((v) => v.value === draft.verdict)?.displayText
          }
          options={VERDICTS}
          onSelected={(v) => onChange({ ...draft, verdict: Number(v) })}
        />
        <Box as="span" color="label">
          when
        </Box>
        <Box style={{ flex: 1 }} />
        {draft.conditions.length < menu.caps.conditions && (
          <Button
            icon="plus"
            compact
            onClick={() =>
              onChange({
                ...draft,
                conditions: [
                  ...draft.conditions,
                  blankCondition(menu.kinds[0]),
                ],
              })
            }
          >
            Condition
          </Button>
        )}
        <Button
          icon="check"
          compact
          color="good"
          tooltip="Save"
          disabled={!draft.conditions.length || !complete}
          onClick={onSave}
        />
        <Button icon="times" compact tooltip="Cancel" onClick={onCancel} />
      </Box>
      {draft.conditions.map((condition, index) => (
        <ConditionRow
          // The conditions have no id of their own: their place in the draft is their identity.
          key={index}
          condition={condition}
          menu={menu}
          onChange={(next) =>
            onChange({
              ...draft,
              conditions: draft.conditions.map((c, i) =>
                i === index ? next : c,
              ),
            })
          }
          onRemove={() =>
            onChange({
              ...draft,
              conditions: draft.conditions.filter((_, i) => i !== index),
            })
          }
        />
      ))}
    </Box>
  );
};

/// The draft a form starts from: the rule as saved, or a new rule of one condition.
export const startDraft = (menu: Menu, rule?: PrefRuleRow): Draft =>
  rule
    ? { verdict: rule.verdict, conditions: rule.conditions }
    : { verdict: 0, conditions: [blankCondition(menu.kinds[0])] };

/// One list of rules (a mechanic's, or the ones for every mechanic): the rules as sentences, with edit, order and delete, and a form to
/// add. The open form (`edit`) is the caller's: an update that re-renders or remounts this list keeps it.
export const RuleList = (props: {
  listKey: string;
  rules: PrefRuleRow[];
  cap: number;
  menu: Menu;
  send: Send;
  edit: RuleEdit | null;
  onEdit: (edit: RuleEdit | null, why: string) => void;
}) => {
  const { listKey, rules, cap, menu, send, edit, onEdit } = props;
  useEffect(() => {
    rulesLog.info(`list ${listKey} mounted (${rules.length} rules)`);
    return () => rulesLog.info(`list ${listKey} unmounted`);
  }, [listKey]);
  const save = (index: number, draft: Draft) => {
    send('rule_save', {
      key: listKey,
      index,
      rule: { v: draft.verdict, c: draft.conditions },
    });
    onEdit(null, 'saved');
  };
  const form = (index: number) =>
    edit && (
      <RuleEditor
        menu={menu}
        draft={edit.draft}
        onChange={(draft) => onEdit({ index, draft }, 'typed')}
        onSave={() => save(index, edit.draft)}
        onCancel={() => onEdit(null, 'cancelled')}
      />
    );
  return (
    <Box>
      {rules.map((rule, i) => {
        const index = i + 1;
        if (edit?.index === index) {
          return <Box key={rule.sentence + index}>{form(index)}</Box>;
        }
        return (
          <Box key={rule.sentence + index} className="PrefsRule">
            <Box color="label" width="1.5em">
              {index}.
            </Box>
            <Box style={{ flex: '1 1 14em', minWidth: '10em' }}>
              {rule.sentence}
            </Box>
            <Button
              icon="arrow-up"
              compact
              disabled={index === 1}
              tooltip="Earlier"
              onClick={() =>
                send('rule_move', { key: listKey, index, delta: -1 })
              }
            />
            <Button
              icon="arrow-down"
              compact
              disabled={index === rules.length}
              tooltip="Later"
              onClick={() =>
                send('rule_move', { key: listKey, index, delta: 1 })
              }
            />
            <Button
              icon="pen"
              compact
              tooltip="Edit"
              onClick={() =>
                onEdit({ index, draft: startDraft(menu, rule) }, 'edit')
              }
            />
            <Button
              icon="trash"
              compact
              color="bad"
              tooltip="Delete"
              onClick={() => send('rule_remove', { key: listKey, index })}
            />
          </Box>
        );
      })}
      {edit?.index === 0 ? (
        form(0)
      ) : (
        <Button
          icon="plus"
          compact
          disabled={rules.length >= cap}
          tooltip={rules.length >= cap ? `${cap}/${cap}` : undefined}
          onClick={() => onEdit({ index: 0, draft: startDraft(menu) }, 'add')}
        >
          Add a rule
        </Button>
      )}
    </Box>
  );
};

/// One of the allow and block lists: characters, added from the characters here now (a dropdown) and removed with a button. A list
/// keeps each character's player with its name on the server, so two characters of one name are two rows; an old entry kept only a
/// name and is marked to be re-added. Its count is in the row's heading (nameCount).
export const NameList = (props: {
  listKey: 'allow' | 'block';
  data: PrefEditorVoreRules;
  send: Send;
}) => {
  const { listKey, data, send } = props;
  const names = data.lists[listKey];
  return (
    <Box>
      {names.map((entry, i) => (
        <Box
          // A list may hold two characters of one name: the place is the identity.
          key={i}
          style={{ display: 'flex', alignItems: 'center' }}
        >
          <Box style={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
            {entry.name}
            {!!entry.legacy && (
              <Tooltip content="Saved by name only: never matches. Remove it and add the character again.">
                <Box as="span" ml={0.5} data-legacy>
                  <Icon name="triangle-exclamation" color="average" />
                </Box>
              </Tooltip>
            )}
          </Box>
          <Button
            icon="trash"
            compact
            color="bad"
            tooltip="Remove"
            onClick={() => send('name_remove', { list: listKey, index: i + 1 })}
          />
        </Box>
      ))}
      {names.length < data.lists.cap && (
        <Dropdown
          width="100%"
          menuWidth="14em"
          selected=""
          displayText="Add a character"
          options={data.partners
            .filter((p) => !p[listKey])
            .map((p) => ({ value: p.id, displayText: p.name }))}
          onSelected={(v) =>
            send('name_add', { list: listKey, partner: String(v) })
          }
        />
      )}
    </Box>
  );
};

/// A name list's count against its cap, for its heading ("2/50").
export const nameCount = (
  data: PrefEditorVoreRules,
  listKey: 'allow' | 'block',
) => `${data.lists[listKey].length}/${data.lists.cap}`;

/// Asks the server what the player's settings and rules would answer a character here now, and shows the answer and why.
export const Tester = (props: { data: PrefEditorVoreRules; send: Send }) => {
  const { data, send } = props;
  const [partner, setPartner] = useState(data.tested?.partner ?? '');
  const [mechanic, setMechanic] = useState(data.tested?.mechanic ?? 'devour');
  const [role, setRole] = useState(data.tested?.role ?? 0);
  const tested = data.tested;
  return (
    <Box>
      <Box style={{ display: 'flex', flexWrap: 'wrap', gap: '0.3em' }}>
        <Dropdown
          width="12em"
          menuWidth="14em"
          selected={partner}
          displayText={
            data.partners.find((p) => p.id === partner)?.name ??
            'Pick a character'
          }
          options={data.partners.map((p) => ({
            value: p.id,
            displayText: p.name,
          }))}
          onSelected={(v) => setPartner(String(v))}
        />
        <Dropdown
          width="12em"
          menuWidth="14em"
          selected={mechanic}
          displayText={
            data.mechanics.find((m) => m.id === mechanic)?.name ?? mechanic
          }
          options={data.mechanics.map((m) => ({
            value: m.id,
            displayText: m.name,
          }))}
          onSelected={(v) => setMechanic(String(v))}
        />
        <Dropdown
          width="11em"
          menuWidth="11em"
          selected={String(role)}
          displayText={ROLES.find((r) => r.value === role)?.displayText}
          options={ROLES}
          onSelected={(v) => setRole(Number(v))}
        />
        <Button
          icon="vial"
          disabled={!partner}
          onClick={() => send('test', { partner, mechanic, role })}
        >
          Test
        </Button>
      </Box>
      {!!tested && (
        <Box mt={0.5}>
          <Box bold color={tested.allowed ? 'good' : 'bad'}>
            {tested.allowed ? 'Allowed' : 'Refused'}
          </Box>
          {tested.lines.map((line) => (
            <Box key={line}>{line}</Box>
          ))}
        </Box>
      )}
    </Box>
  );
};

/// The sender of the rules editor's actions, through the preferences window.
export const useVoreRulesSend = (): Send => {
  const { act } = useBackend();
  return useMemo(
    () => (action, params) =>
      act('editor_action', {
        editor: 'vore_rules',
        action,
        params: params ?? {},
      }),
    [act],
  );
};
