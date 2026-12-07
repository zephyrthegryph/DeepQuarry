// The pieces of the Preferences tab that edit /datum/preference_editor/vore_rules: a list of ordered rules (a mechanic's, or the
// ones for every mechanic), the allow and block lists, and the tester. The tab itself (prefsTab/PreferencesTab.tsx) places them.
// A rule is built from dropdowns only (the condition menu comes from the server); the server validates every rule it is sent
// and writes the vore save, so these components keep no copy of the rules.

import { useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Box, Button, Dropdown } from 'tgui-core/components';
import type {
  PrefEditorVoreRules,
  PrefRuleRow,
} from '../../../generated/_schemas';

type Menu = PrefEditorVoreRules['menu'];
type Kind = Menu['kinds'][number];
type Condition = PrefRuleRow['conditions'][number];
type Draft = { verdict: number; conditions: Condition[] };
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
    <Box
      style={{
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        gap: '0.3em',
        marginBottom: '0.3em',
      }}
    >
      <Dropdown
        width="9em"
        menuWidth="9em"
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
          width="12em"
          menuWidth="12em"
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
          width="7em"
          menuWidth="7em"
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
        tooltip="Remove this condition"
        onClick={onRemove}
      />
    </Box>
  );
};

const RuleEditor = (props: {
  menu: Menu;
  initial: Draft;
  onSave: (draft: Draft) => void;
  onCancel: () => void;
}) => {
  const { menu, initial, onSave, onCancel } = props;
  const [draft, setDraft] = useState<Draft>(initial);
  const complete = draft.conditions.every(
    (c) => c.k !== 'actor_species' || (Array.isArray(c.a) && c.a.length > 0),
  );
  return (
    <Box
      style={{
        padding: '0.4em',
        margin: '0.3em 0',
        border: '1px solid rgba(255,255,255,0.2)',
        borderRadius: '0.2em',
      }}
    >
      <Box mb={0.4}>
        <Dropdown
          width="7em"
          menuWidth="7em"
          selected={String(draft.verdict)}
          displayText={
            VERDICTS.find((v) => v.value === draft.verdict)?.displayText
          }
          options={VERDICTS}
          onSelected={(v) => setDraft({ ...draft, verdict: Number(v) })}
        />
        <Box as="span" ml={0.5} color="label">
          when all of these hold:
        </Box>
      </Box>
      {draft.conditions.map((condition, index) => (
        <ConditionRow
          // The conditions have no id of their own: their place in the draft is their identity.
          key={index}
          condition={condition}
          menu={menu}
          onChange={(next) =>
            setDraft({
              ...draft,
              conditions: draft.conditions.map((c, i) =>
                i === index ? next : c,
              ),
            })
          }
          onRemove={() =>
            setDraft({
              ...draft,
              conditions: draft.conditions.filter((_, i) => i !== index),
            })
          }
        />
      ))}
      <Box>
        {draft.conditions.length < menu.caps.conditions && (
          <Button
            icon="plus"
            onClick={() =>
              setDraft({
                ...draft,
                conditions: [
                  ...draft.conditions,
                  blankCondition(menu.kinds[0]),
                ],
              })
            }
          >
            Add condition
          </Button>
        )}
        <Button
          icon="check"
          color="good"
          disabled={!draft.conditions.length || !complete}
          onClick={() => onSave(draft)}
        >
          Save rule
        </Button>
        <Button icon="times" onClick={onCancel}>
          Cancel
        </Button>
      </Box>
    </Box>
  );
};

/// One list of rules (a mechanic's, or the ones for every mechanic): the rules as sentences, with edit, order and delete, and a form to add.
export const RuleList = (props: {
  listKey: string;
  rules: PrefRuleRow[];
  cap: number;
  menu: Menu;
  send: Send;
}) => {
  const { listKey, rules, cap, menu, send } = props;
  // Which rule is being edited: its place in the list, 0 for a new one, null for none.
  const [editing, setEditing] = useState<number | null>(null);
  const save = (index: number, draft: Draft) => {
    send('rule_save', {
      key: listKey,
      index,
      rule: { v: draft.verdict, c: draft.conditions },
    });
    setEditing(null);
  };
  return (
    <Box>
      {rules.map((rule, i) => {
        const index = i + 1;
        if (editing === index) {
          return (
            <RuleEditor
              key={rule.sentence + index}
              menu={menu}
              initial={{ verdict: rule.verdict, conditions: rule.conditions }}
              onSave={(draft) => save(index, draft)}
              onCancel={() => setEditing(null)}
            />
          );
        }
        return (
          <Box
            key={rule.sentence + index}
            style={{
              display: 'flex',
              flexWrap: 'wrap',
              alignItems: 'center',
              gap: '0.2em',
            }}
          >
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
              tooltip="Check this rule earlier"
              onClick={() =>
                send('rule_move', { key: listKey, index, delta: -1 })
              }
            />
            <Button
              icon="arrow-down"
              compact
              disabled={index === rules.length}
              tooltip="Check this rule later"
              onClick={() =>
                send('rule_move', { key: listKey, index, delta: 1 })
              }
            />
            <Button
              icon="pen"
              compact
              tooltip="Edit this rule"
              onClick={() => setEditing(index)}
            />
            <Button
              icon="trash"
              compact
              color="bad"
              tooltip="Delete this rule"
              onClick={() => send('rule_remove', { key: listKey, index })}
            />
          </Box>
        );
      })}
      {editing === 0 ? (
        <RuleEditor
          menu={menu}
          initial={{ verdict: 0, conditions: [blankCondition(menu.kinds[0])] }}
          onSave={(draft) => save(0, draft)}
          onCancel={() => setEditing(null)}
        />
      ) : (
        <Button
          icon="plus"
          compact
          disabled={rules.length >= cap}
          tooltip={rules.length >= cap ? 'This list is full.' : undefined}
          onClick={() => setEditing(0)}
        >
          Add a rule
        </Button>
      )}
    </Box>
  );
};

/// One of the allow and block lists: characters, added from the characters here now (a dropdown) and removed with a button. A list
/// keeps each character's player with its name on the server, so two characters of one name are two rows; an old entry kept only a
/// name and is marked to be re-added.
export const NameList = (props: {
  listKey: 'allow' | 'block';
  data: PrefEditorVoreRules;
  send: Send;
}) => {
  const { listKey, data, send } = props;
  const names = data.lists[listKey];
  return (
    <Box>
      <Box color="label" mb={0.3}>
        {names.length} of {data.lists.cap}.
        {names.some((entry) => entry.legacy) &&
          ' An entry marked "needs re-adding" was saved with its name only and never matches: remove it and add the character again.'}
      </Box>
      {names.map((entry, i) => (
        <Box
          // A list may hold two characters of one name: the place is the identity.
          key={i}
          style={{ display: 'flex', alignItems: 'center' }}
        >
          <Box style={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
            {entry.name}
            {!!entry.legacy && (
              <Box as="span" color="average" ml={0.5}>
                (needs re-adding)
              </Box>
            )}
          </Box>
          <Button
            icon="trash"
            compact
            color="bad"
            tooltip="Remove from the list"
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
