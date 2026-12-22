// FluffAdd — Renders a single category page.
//
// Layout strategy:
//  - Page level: CSS grid, one column when narrow and two when two ~26em panels fit
//    (sizes in em, so the theme font and display scale decide, never more than two).
//  - Major editors span all columns via `gridColumn: '1 / -1'`.
//  - Inside each group, widgets pack as a sub-grid auto-fit minmax(220, 1fr).
//  - Group containers are tight `fitted` Sections so the padding tax is paid
//    once at the page level, not nested at every group.
//  - No collapse/expand. Every group renders its content; long-form widgets
//    (longtext) have been compacted (TextArea height 3em) so they don't
//    dominate vertical space.

import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { Box, Button, Section, Tooltip } from 'tgui-core/components';
import type { EditorDataCache, EditorStaticCache } from './editors';
import { PrefEditor } from './editors/PrefEditor';
import { PreferencesTab } from './editors/prefsTab/PreferencesTab';
import { LooksPage, looksHasBody } from './LooksPage';
import { labelForGroup, labelForKey } from './labels';
import { PageExtrasContext } from './PageExtras';
import { isInlineWidget, PrefWidget, resolveWidget } from './PrefWidget';
import { type SwitcherEntry, TextSwitcher } from './TextSwitcher';
import type {
  PrefCategory,
  PrefGroup,
  PrefGroupItem,
  PrefWidgetItem,
} from './types';

type Props = {
  page: PrefCategory;
  staticData?: EditorStaticCache;
  values: Record<string, unknown>;
  editorData: EditorDataCache;
  /// When true, this page hosts a full-height editor (e.g. loadout). Skip the
  /// grid layout and let the editor own the container directly.
  fillHeight?: boolean;
};

/// Editors that fill their page and manage their own internal scrolling: the page gets the full height of the window
/// instead of its content's height, and its other groups, if any, are handed to the editor as extras (PageExtrasContext).
export const FULL_HEIGHT_EDITORS = new Set<string>([
  'loadout',
  'mind_body',
  'faction_affiliations',
  'trait_picker',
  'vore_bellies',
]);

/// Editors whose own UI is wide enough that a half-column grid cell can't
/// host them comfortably. Groups containing one of these get
/// `gridColumn: '1 / -1'` so they fill the full content width.
const FULL_WIDTH_EDITORS = new Set<string>([
  'trait_picker',
  'occupation',
  'organs',
  'body_markings',
  'flavor',
  'language',
]);

export const CategoryPage = ({
  page,
  staticData,
  values,
  editorData,
  fillHeight,
}: Props) => {
  if (page.category === 'appearance' && looksHasBody(page)) {
    return (
      <LooksPage
        page={page}
        staticData={staticData}
        values={values}
        editorData={editorData}
      />
    );
  }

  // The Preferences tab is one page of its own: the vore preferences, the consent rules and the backup settings as rows.
  if (page.category === 'preferences') {
    return (
      <PreferencesTab page={page} values={values} editorData={editorData} />
    );
  }

  if (fillHeight) {
    // The one big editor fills the page; the page's other groups (the Loadout tab's suit sensors and NIF) go to it as extras.
    const fillGroup =
      page.groups.find((g) =>
        g.items.some(
          (i) => i.type === 'editor' && FULL_HEIGHT_EDITORS.has(i.key),
        ),
      ) ?? page.groups[0];
    const extras = page.groups.filter((g) => g !== fillGroup);
    return (
      <Box style={{ height: '100%' }}>
        <PageExtrasContext.Provider
          value={
            extras.length > 0
              ? extras.map((group, gi) => (
                  <Box key={`${gi}-${group.group}`} mt={0.5}>
                    <GroupBlock
                      group={group}
                      staticData={staticData}
                      values={values}
                      editorData={editorData}
                    />
                  </Box>
                ))
              : null
          }
        >
          <GroupBlock
            group={fillGroup}
            staticData={staticData}
            values={values}
            editorData={editorData}
            fillHeight
          />
        </PageExtrasContext.Provider>
      </Box>
    );
  }

  const below = new Map<string, (typeof page.groups)[number]>();
  for (const [parent, child] of [
    ['species', 'blood'],
    ['speech_verbs', 'directory'],
  ]) {
    const section = page.groups.find((g) => g.group === child);
    if (section && page.groups.some((g) => g.group === parent)) {
      below.set(parent, section);
    }
  }
  const nested = new Set(below.values());
  return (
    <Box
      style={{
        display: 'grid',
        // One column when narrow, two when there is room for two ~26em panels, never more.
        gridTemplateColumns:
          'repeat(auto-fit, minmax(min(100%, max(26em, calc(50% - 0.25em))), 1fr))',
        gap: '0.5em',
        alignItems: 'start',
      }}
    >
      {page.groups
        .filter((g) => !nested.has(g))
        .map((group, gi) => {
          const attached = below.get(group.group);
          const containsFullWidthEditor = group.items.some(
            (i) => i.type === 'editor' && FULL_WIDTH_EDITORS.has(i.key),
          );
          return (
            <Box
              key={`${gi}-${group.group}`}
              style={
                containsFullWidthEditor ? { gridColumn: '1 / -1' } : undefined
              }
            >
              <GroupBlock
                group={group}
                staticData={staticData}
                values={values}
                editorData={editorData}
              />
              {attached && (
                <Box mt={0.5}>
                  <GroupBlock
                    group={attached}
                    staticData={staticData}
                    values={values}
                    editorData={editorData}
                  />
                </Box>
              )}
            </Box>
          );
        })}
    </Box>
  );
};

const noStyle = (v: unknown) =>
  ['', 'none', 'null'].includes(
    String(v ?? '')
      .trim()
      .toLowerCase(),
  );

/// Rows that only mean something while another setting is on: hidden until it is
/// (the setting itself stays saved). Keys are savefile keys.
export const DEPENDENT_ROWS: Record<
  string,
  (values: Record<string, unknown>) => boolean
> = {
  hair_color: (v) =>
    !['bald', ''].includes(
      String(v.hair_style_name ?? '')
        .trim()
        .toLowerCase(),
    ),
  grad_color: (v) => !noStyle(v.grad_style_name),
  facial_color: (v) =>
    !['shaved', ''].includes(String(v.facial_style_name ?? '').toLowerCase()),
  ear_secondary_style: (v) => !noStyle(v.ear_style),
  secondary_ears_alpha: (v) => !noStyle(v.ear_secondary_style),
  ears_color1: (v) => !noStyle(v.ear_style),
  ears_color2: (v) => !noStyle(v.ear_style),
  ears_color3: (v) => !noStyle(v.ear_style),
  ears_alpha: (v) => !noStyle(v.ear_style),
  tail_color1: (v) => !noStyle(v.tail_style),
  tail_color2: (v) => !noStyle(v.tail_style),
  tail_color3: (v) => !noStyle(v.tail_style),
  tail_alpha: (v) => !noStyle(v.tail_style),
  wing_color1: (v) => !noStyle(v.wing_style),
  wing_color2: (v) => !noStyle(v.wing_style),
  wing_color3: (v) => !noStyle(v.wing_style),
  wing_alpha: (v) => !noStyle(v.wing_style),
};

/// Groups whose text prefs share one editor, chosen from a button list.
const SWITCHER_GROUPS = new Set(['speech_verbs', 'records', 'ooc_notes']);

const switchOrder: Record<string, string[]> = {
  ooc_notes: [
    'ooc_notes',
    'ooc_notes_favs',
    'ooc_notes_likes',
    'ooc_notes_maybes',
    'ooc_notes_dislikes',
  ],
  speech_verbs: [
    'custom_say',
    'custom_whisper',
    'custom_ask',
    'custom_exclaim',
    'vore_taste',
    'vore_smell',
  ],
  records: ['gen_record', 'med_record', 'sec_record'],
};

const isTextWidget = (item: PrefWidgetItem) =>
  ['text', 'longtext'].includes(resolveWidget(item));

/// The text prefs of a switcher group as entries of one editor.
const SwitcherGroup = ({
  group,
  widgets,
  values,
}: {
  group: string;
  widgets: PrefWidgetItem[];
  values: Record<string, unknown>;
}) => {
  const { act } = useBackend();
  const order = switchOrder[group];
  const rank = (item: PrefWidgetItem) =>
    order.includes(item.key) ? order.indexOf(item.key) : order.length;
  const entries: SwitcherEntry[] = widgets
    .filter((w) => w.key !== 'autohiss' && isTextWidget(w))
    .sort((a, b) => rank(a) - rank(b))
    .map((item) => ({
      key: item.key,
      label: labelForKey(item.key, item.label),
      tooltip: help[item.key],
      value: String(
        (Object.hasOwn(values, item.key) ? values[item.key] : item.value) ?? '',
      ),
      defaultText: item.props?.default_text as string | undefined,
      maxLength: item.props?.max_length as number | undefined,
      short: item.widget === 'text',
    }));
  const hiss = widgets.find((item) => item.key === 'autohiss');
  return (
    <TextSwitcher
      entries={entries}
      onCommit={(key, value) => act('update_preference', { key, value })}
      buttonsBelow
      formatted={group === 'ooc_notes'}
      actions={
        hiss ? (
          <InlineWidget item={hiss} values={values} />
        ) : group === 'ooc_notes' ? (
          <Button
            compact
            icon="up-right-from-square"
            tooltip="As others see it"
            onClick={() => act('inspect_ooc_notes')}
          >
            Preview
          </Button>
        ) : undefined
      }
    />
  );
};

/// Widget rows inside a single group: a two-column grid (label, control) sized in em so it
/// follows the theme font and the display scale. The label column fits the longest label up to
/// a cap and wraps beyond it, so a long label never pushes the control out of the panel.
export const WidgetGrid = ({
  widgets,
  values,
}: {
  widgets: PrefWidgetItem[];
  values: Record<string, unknown>;
}) => {
  const shown = widgets.filter(
    (item) => DEPENDENT_ROWS[item.key]?.(values) ?? true,
  );
  const inline = shown.filter(isInlineWidget);
  const rows = shown.filter((item) => !isInlineWidget(item));
  return (
    <Box>
      {rows.length > 0 && (
        <Box
          style={{
            display: 'grid',
            gridTemplateColumns:
              'minmax(min(100%, 6em), max-content) minmax(0, 1fr)',
            columnGap: '0.75em',
            rowGap: '0.3em',
            alignItems: 'center',
          }}
        >
          {rows.map((item) => (
            <WidgetRow key={item.key} item={item} values={values} />
          ))}
        </Box>
      )}
      {inline.length > 0 && (
        <Box
          mt={rows.length > 0 ? 0.5 : 0}
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            columnGap: '0.75em',
            rowGap: '0.4em',
          }}
        >
          {inline.map((item) => (
            <InlineWidget key={item.key} item={item} values={values} />
          ))}
        </Box>
      )}
    </Box>
  );
};

const help: Record<string, string> = {
  size_multiplier:
    'Changes your body size relative to your species’ normal size. 1 is normal size.',
  weight_vr: 'Your starting body weight. Enter pounds.',
  weight_gain:
    'How quickly your character gains weight from digestion. Higher values increase the gain.',
  weight_loss:
    'How quickly your character loses weight through activities such as exercise. Higher values increase the loss.',
  offset_override:
    'Disables the horizontal centering adjustment for odd and even sprite widths when resizing.',
  med_record:
    'Medical history, allergies and other information for medical staff.',
  sec_record: 'Security history and relevant incidents for security staff.',
  gen_record: 'Describe your work history, qualifications and employment.',
};

const PreferenceLabel = ({ item }: { item: PrefWidgetItem }) => (
  <>
    {labelForKey(item.key, item.label)}:
    {help[item.key] && (
      <Tooltip content={help[item.key]}>
        <span style={{ cursor: 'help' }}> (?)</span>
      </Tooltip>
    )}
  </>
);

/// A short control with its label beside it, flowing in a line with the others.
const InlineWidget = ({
  item,
  values,
}: {
  item: PrefWidgetItem;
  values: Record<string, unknown>;
}) => (
  <Box style={{ display: 'inline-flex', alignItems: 'center', gap: '0.5em' }}>
    <Label>
      <PreferenceLabel item={item} />
    </Label>
    <PrefWidget
      item={{
        ...item,
        value: Object.hasOwn(values, item.key) ? values[item.key] : item.value,
      }}
    />
  </Box>
);

const WidgetRow = ({
  item,
  values,
}: {
  item: PrefWidgetItem;
  values: Record<string, unknown>;
}) => {
  return (
    <Box
      style={{
        display: 'contents',
      }}
    >
      <Label
        style={{
          maxWidth: '14em',
          overflowWrap: 'anywhere',
        }}
      >
        <PreferenceLabel item={item} />
      </Label>
      <Box style={{ minWidth: 0 }}>
        <PrefWidget
          item={{
            ...item,
            value: Object.hasOwn(values, item.key)
              ? values[item.key]
              : item.value,
          }}
        />
      </Box>
    </Box>
  );
};

const GroupBlock = ({
  group,
  staticData,
  values,
  editorData,
  fillHeight,
}: {
  group: PrefGroup;
  staticData?: EditorStaticCache;
  values: Record<string, unknown>;
  editorData: EditorDataCache;
  fillHeight?: boolean;
}) => {
  const listed = Object.hasOwn(values, 'show_in_directory')
    ? values.show_in_directory
    : group.items.find(
        (i) => i.type === 'widget' && i.key === 'show_in_directory',
      );
  const visible =
    typeof listed === 'object' && listed && 'value' in listed
      ? listed.value
      : listed;
  const widgets = group.items.filter(
    (i): i is PrefWidgetItem =>
      i.type === 'widget' &&
      (group.group !== 'directory' ||
        !!visible ||
        i.key === 'show_in_directory'),
  );
  const editors = group.items.filter((i) => i.type === 'editor');
  const switched = SWITCHER_GROUPS.has(group.group)
    ? widgets.filter((w) => isTextWidget(w) || w.key === 'autohiss')
    : [];
  const plain = widgets.filter((w) => !switched.includes(w));
  const hasTitle = !!group.group;

  // Full-height editor pages (Loadout, Mind & Body) MUST fill the panel. Render the editor(s)
  // directly in a height:100% container even when the group carries a title — a titled, non-fill
  // Section (the path below) has no height:100% and collapses the editor to its content height,
  // which left the loadout catalog filling only ~half the window (the paper-doll column height).
  // These pages are single-editor by design, so dropping the redundant group frame is fine.
  if (fillHeight) {
    return (
      <Box style={{ height: '100%' }}>
        {editors.map((item, idx) => (
          <EditorBlock
            key={`editor:${item.key}-${idx}`}
            item={item}
            editorData={editorData}
            staticData={staticData}
          />
        ))}
      </Box>
    );
  }

  // Bare-frame mode: no group title and no widgets — just render the editors
  // directly. Used by groups that only carry an editor.
  if (!hasTitle && widgets.length === 0) {
    return (
      <Box>
        {editors.map((item, idx) => (
          <EditorBlock
            key={`editor:${item.key}-${idx}`}
            item={item}
            editorData={editorData}
            staticData={staticData}
          />
        ))}
      </Box>
    );
  }

  return (
    <Section title={hasTitle ? labelForGroup(group.group) : null}>
      {group.group === 'flavor' &&
        editors.map((item, idx) => (
          <Box
            key={`editor:${item.key}-${idx}`}
            mb={plain.length > 0 ? 0.5 : 0}
          >
            <EditorBlock
              item={item}
              editorData={editorData}
              staticData={staticData}
            />
          </Box>
        ))}
      {switched.length > 0 && (
        <SwitcherGroup group={group.group} widgets={switched} values={values} />
      )}
      {plain.length > 0 && (
        <Box mt={switched.length > 0 ? 0.5 : 0}>
          <WidgetGrid widgets={plain} values={values} />
        </Box>
      )}
      {group.group !== 'flavor' &&
        editors.map((item, idx) => (
          <Box
            key={`editor:${item.key}-${idx}`}
            mt={widgets.length > 0 ? 0.5 : 0}
          >
            <EditorBlock
              item={item}
              editorData={editorData}
              staticData={staticData}
            />
          </Box>
        ))}
    </Section>
  );
};

const EditorBlock = ({
  item,
  editorData,
  staticData,
}: {
  item: PrefGroupItem;
  editorData: EditorDataCache;
  staticData?: EditorStaticCache;
}) => {
  if (item.type !== 'editor') return null;
  return (
    <Box style={{ height: '100%' }}>
      <PrefEditor
        editorKey={item.key}
        editorData={editorData}
        staticData={staticData}
      />
    </Box>
  );
};
