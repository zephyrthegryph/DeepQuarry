// Character Setup window. Three vertical regions in the left pane (toolbar /
// tabs / scrollable page); right pane is the character preview + cycle background.
//
// The preview renders as plain <img> tags from base64 PNGs the server flattens
// out of the mannequin (one per cardinal direction) and the background icon.
// No BYOND map control, no ByondUi, no icon-size race — CSS scales the source
// pixels with image-rendering: pixelated. See /datum/preferences/proc/render_preview.

import {
  Activity,
  type ReactNode,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { ActionContext, useBackend, useWindowMessages } from 'tgui/backend';
import { type EmbeddedBackend, EmbeddedContext } from 'tgui/embedded';
import { sendAct } from 'tgui/events/act';
import { configAtom, gameDataAtom, store } from 'tgui/events/store';
import { previewImage } from 'tgui/interfaces/common/previewImage';
import { Window } from 'tgui/layouts';
import { Box, Button, Section, Stack, Tabs } from 'tgui-core/components';
import { createLogger } from '../../../logging';
import { CategoryPage, FULL_HEIGHT_EDITORS } from './CategoryPage';
import { ColorToolsContext, slotColors, slotOf } from './colors';
import type { EditorDataCache, EditorStaticCache } from './editors';
import { labelForCategory } from './labels';
import {
  createPreviewFrames,
  PREVIEW_RESEND_AFTER_MS,
  reportPreviewImage,
} from './previewFrames';
import type {
  CharacterPreviewAssets,
  CharacterSetupData,
  PrefCategory,
} from './types';

const logger = createLogger('prefs');

/// A page that fills the window (a full-height editor) is not scrolled by the window.
const isFullHeight = (page: PrefCategory) =>
  page.groups.some((g) =>
    g.items.some((i) => i.type === 'editor' && FULL_HEIGHT_EDITORS.has(i.key)),
  );

const createSession = () => {
  const cachedStructureVersion = 0;
  const categoryCache: Record<string, PrefCategory> = {};
  /// Tabs whose cached page predates the latest structure version: shown, but asked for again.
  const staleCategories = new Set<string>();
  const editorStaticCache: EditorStaticCache = {};
  const editorStaticVersions: Record<string, number | string> = {};
  const editorDataCache: EditorDataCache = {};
  /// Widget values and preview frames persist across updates: the server sends values for
  /// the categories it is answering for, and the preview only when it changed.
  const valuesCache: Record<string, unknown> = {};
  const colorLinksCache: Record<string, string> = {};
  /// The tabs whose prefetch has been requested ("owner|structure version|tab"): one tab per request, so no answer is huge.
  const prefetchRequested = new Set<string>();
  /// Tabs the server said have no page (gone_categories): never shown, selected or asked for again, until the structure changes.
  const goneCategories = new Set<string>();

  return {
    cachedStructureVersion,
    categoryCache,
    staleCategories,
    editorStaticCache,
    editorStaticVersions,
    editorDataCache,
    valuesCache,
    colorLinksCache,
    prefetchRequested,
    goneCategories,
    preview: createPreviewFrames(),
  };
};

/// The tabs to show: the server's index without the ones it said are gone.
export const visibleTabs = (index: string[], gone: ReadonlySet<string>) =>
  index.filter((category) => !gone.has(category));

/// The entries of a per-editor payload that the server answered (not null).
const answered = <T extends object>(payload: T | null | undefined) =>
  Object.fromEntries(
    Object.entries(payload ?? {}).filter(([, value]) => value != null),
  ) as { [K in keyof T]?: NonNullable<T[K]> };

/// The tabs mounted (hidden) as soon as their page and editor data have arrived, so opening one costs no render: the
/// two long pages. Any other tab joins them once it has been opened, and then stays mounted.
export const PRELOAD_TABS = ['appearance', 'loadout'];

/// Whether a page can be mounted now: every editor on it has its data (a prefetch answers data and catalogs together).
export const pageReady = (
  page: PrefCategory | undefined,
  data: EditorDataCache,
) =>
  !!page &&
  page.groups.every((group) =>
    group.items.every(
      (item) => item.type !== 'editor' || data[item.key] !== undefined,
    ),
  );

/// Renders the BG image at the back and stacks the four direction sprites
/// (SOUTH top, NORTH, EAST, WEST bottom) in the center column at 1/3 of the
/// container width. Image-rendering: pixelated keeps the 32-px source crisp
/// when CSS scales it up.
const PreviewPane = ({
  assets,
  version,
}: {
  assets: CharacterPreviewAssets;
  version: number;
}) => {
  const directions: Array<
    keyof Pick<CharacterPreviewAssets, 'south' | 'north' | 'east' | 'west'>
  > = ['south', 'north', 'east', 'west'];
  return (
    <Box
      style={{
        width: '100%',
        height: '100%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      <Box
        style={{
          position: 'relative',
          aspectRatio: '3 / 4',
          maxWidth: '100%',
          maxHeight: '100%',
          height: '100%',
          // Wider sprites (dogborgs) render at the same pixel scale as a
          // human, which means a 64x32 chassis overflows the 32-wide center
          // column. Clip at the preview pane edge so the bleed never reaches
          // the main prefs content next door.
          overflow: 'hidden',
        }}
      >
        {assets.bg && (
          // Tiled background (3 cols × 4 rows of the 32-px source icon),
          // matching the original BYOND screen_loc "1,1 to 3,4" fill_rect.
          // A stretched single tile was the previous look; this restores the
          // 12-tile grid the BG was designed for.
          <Box
            style={{
              position: 'absolute',
              inset: 0,
              backgroundImage: `url('data:image/png;base64,${assets.bg}')`,
              backgroundRepeat: 'repeat',
              backgroundSize: '33.33% 25%',
              imageRendering: 'pixelated',
            }}
          />
        )}
        <Box
          style={{
            position: 'absolute',
            top: 0,
            left: '33.33%',
            width: '33.33%',
            height: '100%',
            display: 'flex',
            flexDirection: 'column',
          }}
        >
          {directions.map((dir) => (
            <Box
              key={dir}
              style={{
                flex: 1,
                minHeight: 0,
                display: 'flex',
                alignItems: 'flex-end',
                justifyContent: 'center',
                // Wider sprites (dogborgs) overflow horizontally rather than
                // shrink vertically — without this they'd render at half the
                // visual height of an organic mannequin.
                overflow: 'visible',
              }}
            >
              {assets[dir] && (
                <img
                  src={previewImage(assets[dir] ?? '')}
                  alt=""
                  onError={(e) =>
                    reportPreviewImage(
                      dir,
                      'failed',
                      e.currentTarget,
                      assets[dir] ?? '',
                      version,
                    )
                  }
                  onLoad={(e) => {
                    // The server bakes the body size into the sprite; keep it. A slot holds the largest body
                    // (PREVIEW_MAX_SCALE x 32 px tall), so a normal body is that fraction of it and a bigger one fills more.
                    const img = e.currentTarget;
                    img.style.height = `${(100 * img.naturalHeight) / (32 * PREVIEW_MAX_SCALE)}%`;
                    reportPreviewImage(
                      dir,
                      'loaded',
                      img,
                      assets[dir] ?? '',
                      version,
                    );
                  }}
                  style={{
                    height: `${100 / PREVIEW_MAX_SCALE}%`,
                    width: 'auto',
                    imageRendering: 'pixelated',
                  }}
                />
              )}
            </Box>
          ))}
        </Box>
      </Box>
    </Box>
  );
};

/// The largest body size (RESIZE_HUGE): a slot is tall enough for it, so every size shows at its true scale.
const PREVIEW_MAX_SCALE = 2;

/// The window's two columns: the editor (about 75%) and the character preview on the right (about 25%). Marked
/// keep-columns so the narrow layout (styles/kit/narrow.scss) leaves it side by side: the columns are proportional
/// and a window smaller than its declared size (the screen is narrower than 1500) is still wide enough for both.
export const CharacterSetupColumns = ({
  main,
  side,
}: {
  main: ReactNode;
  side: ReactNode;
}) => (
  <Stack fill className="keep-columns">
    <Stack.Item grow={3} basis={0}>
      {main}
    </Stack.Item>
    <Stack.Item grow={1} basis={0}>
      {side}
    </Stack.Item>
  </Stack>
);

/// An update may cover a different category or an earlier edit. Only a matching
/// value confirms an edit. Linked colors report their slot separately.
export const reconcileDraft = (
  draft: Record<string, unknown>,
  values: Record<string, unknown>,
  links?: Record<string, string>,
) => {
  let result = draft;
  for (const [key, wanted] of Object.entries(draft)) {
    const actual = values[key];
    if (
      actual === wanted ||
      (typeof wanted === 'boolean' && actual === Number(wanted)) ||
      (links?.[key] && links[key] === wanted)
    ) {
      if (result === draft) result = { ...draft };
      delete result[key];
    }
  }
  return result;
};

// Survives editor remounts inside the document. A delayed result for a
// previous visit to this character must not resolve a new edit.
let editId = 0;

export const CharacterSetup = () => {
  const backend = useContext(EmbeddedContext);
  const { data } = useBackend<CharacterSetupData>();
  const owner = data.catalog_cache_key ?? '';
  return (
    <CharacterEditor
      key={JSON.stringify([backend?.id, owner])}
      owner={owner}
      data={data}
      backend={backend}
    />
  );
};

// Each slot owns its form buffers, catalogs and preview subscription. A slot
// change remounts the editor, while tab switches keep its controls mounted.
const CharacterEditor = ({
  owner,
  data,
  backend,
}: {
  owner: string;
  data: CharacterSetupData;
  backend: EmbeddedBackend | null;
}) => {
  const [session] = useState(createSession);
  const {
    categoryCache,
    staleCategories,
    editorStaticCache,
    editorStaticVersions,
    editorDataCache,
    valuesCache,
    colorLinksCache,
    prefetchRequested,
    goneCategories,
    preview,
  } = session;
  const source = backend?.store ?? store;
  // useBackend creates a closure for embedded calls on every render. The
  // catalog effects need a stable sender while patches are arriving.
  const act = useMemo(
    () =>
      backend
        ? (action: string, payload?: Record<string, unknown>) =>
            backend.send(`act/${action}`, payload)
        : sendAct,
    [backend],
  );
  const [draft, setDraft] = useState<Record<string, unknown>>({});
  const edits = useRef(new Map<string, number>());
  const [declined, setDeclined] = useState<string>();
  const controls = useMemo<typeof sendAct>(
    () =>
      (action, payload = {}) => {
        if (
          action !== 'update_preference' ||
          typeof payload.key !== 'string' ||
          !['string', 'number', 'boolean'].includes(typeof payload.value)
        ) {
          act(action, payload);
          return;
        }
        const key = payload.key;
        const edit = ++editId;
        edits.current.set(key, edit);
        setDeclined(undefined);
        setDraft((prev) => ({ ...prev, [key]: payload.value }));
        act(action, owner ? { ...payload, owner, edit } : payload);
      },
    [act, owner],
  );
  useWindowMessages((type, result) => {
    if (
      type !== 'preference/result' ||
      !result ||
      result.owner !== owner ||
      result.generation !== source.get(configAtom).window?.generation ||
      edits.current.get(result.key) !== result.edit
    )
      return;
    edits.current.delete(result.key);
    if (!result.accepted) {
      setDeclined(result.key);
      return;
    }
    // A successful choice may be canonicalized by DM or linked to a
    // colour slot. A subsequent authoritative snapshot owns the value.
    setDraft((prev) => {
      if (!Object.hasOwn(prev, result.key)) return prev;
      const next = { ...prev };
      delete next[result.key];
      return next;
    });
  });
  useEffect(() => {
    const confirmed = data.current_values;
    if (!confirmed) return;
    setDraft((prev) => reconcileDraft(prev, confirmed, data.color_links));
  }, [data.current_values, data.color_links]);
  const pending = Object.keys(draft).length;
  const structureVersion = data.structure_version ?? 1;
  if (session.cachedStructureVersion !== structureVersion) {
    // A new structure (a species or taur change rebuilt the pages) arrives as patches for the tabs it touched. The
    // pages already held stay on screen and are replaced in place, so a change never blanks the tab being edited;
    // a tab not patched yet is asked for again when it is opened.
    session.cachedStructureVersion = structureVersion;
    for (const key of Object.keys(categoryCache)) staleCategories.add(key);
    prefetchRequested.clear();
    goneCategories.clear();
  }
  for (const category of data.gone_categories ?? []) {
    if (!goneCategories.has(category)) {
      logger.log(
        `tab ${category} has no page (the server says it is gone): dropped`,
      );
    }
    goneCategories.add(category);
    delete categoryCache[category];
    staleCategories.delete(category);
  }
  for (const category of data.pref_categories ?? []) {
    categoryCache[category.category] = category;
    staleCategories.delete(category.category);
  }
  for (const [key, page] of Object.entries(data.category_patch ?? {})) {
    categoryCache[key] = page;
    staleCategories.delete(key);
  }
  // The server sends null for an editor it did not answer for: the window keeps what it has.
  const staticPatch = answered(data.editor_static_patch);
  Object.assign(editorStaticCache, staticPatch);
  for (const key of Object.keys(staticPatch)) {
    editorStaticVersions[key] = data.editor_versions?.[key] ?? 1;
  }
  Object.assign(editorDataCache, answered(data.editor_data));
  Object.assign(valuesCache, data.current_values ?? {});
  Object.assign(colorLinksCache, data.color_links ?? {});
  // The frames are kept as each message is stored (below), not only when a render happens to see one: a render
  // that skips a message would lose the only one that carried them. This covers the message being rendered.
  preview.takePreviewFrames(data);

  // One list per server index and gone set (a new array every render would restart the effects that depend on it).
  const goneKey = [...goneCategories].join('|');
  const serverIndex = data.category_index;
  const categoryIndex = useMemo(
    () =>
      visibleTabs(
        serverIndex ?? Object.keys(categoryCache),
        new Set(goneKey ? goneKey.split('|') : []),
      ),
    [serverIndex, goneKey],
  );
  const values = pending ? { ...valuesCache, ...draft } : valuesCache;
  const slots = slotColors(values);
  const links = pending ? { ...colorLinksCache } : colorLinksCache;
  if (pending) {
    // Show linked parts in the draft palette even before DM has recomputed
    // their resolved hex values. A direct pick detaches the part locally.
    for (const key of Object.keys(links)) {
      if (Object.hasOwn(draft, key)) links[key] = slotOf(draft[key]) ?? '';
      const slot = slotOf(links[key]);
      if (slot) values[key] = slots[slot];
    }
  }
  const previewAssets = preview.heldPreviewFrames();
  const [selected, setSelected] = useState<string | null>(
    () => data.open_category ?? categoryIndex[0] ?? null,
  );
  const colorTools = {
    slots,
    links,
    glow: editorDataCache.color_glow?.levels,
  };
  const requestedAt = useRef<Record<string, number>>({});
  const loggedMounted = useRef(new Set<string>());
  // Keep the frames of every message as it is stored, rendered or not, and ask for them again when this window
  // was announced a version it never received (see previewFrames.ts).
  useEffect(
    () =>
      source.sub(gameDataAtom, () => {
        const next = source.get(gameDataAtom) as CharacterSetupData;
        if ((next.catalog_cache_key ?? '') === owner)
          preview.takePreviewFrames(next);
      }),
    [source, preview, owner],
  );
  useEffect(() => {
    const timer = setInterval(() => {
      if (preview.previewResendDue(Date.now())) {
        act('resend_preview');
      }
    }, PREVIEW_RESEND_AFTER_MS);
    return () => clearInterval(timer);
  }, [act, preview]);
  const selectCategory = (category: string) => {
    if (
      category === selected &&
      categoryCache[category] &&
      !staleCategories.has(category)
    )
      return;
    setSelected(category);
    requestedAt.current[category] = performance.now();
    act('select_category', {
      category,
      force_catalogs: !categoryCache[category] || staleCategories.has(category),
    });
  };

  // Land on the first available category once data arrives. Without this, the initial
  // poll with empty `categories` locks `selected = null` and the tab strip renders
  // unhighlighted until the user clicks something.
  useEffect(() => {
    if (!selected && categoryIndex.length > 0) {
      setSelected(data.open_category ?? categoryIndex[0]);
    } else if (selected && !categoryIndex.includes(selected)) {
      // The tab went away (a play-mode change, or the server said it has no page): the server's open tab, else the first one.
      setSelected(
        data.open_category && categoryIndex.includes(data.open_category)
          ? data.open_category
          : (categoryIndex[0] ?? null),
      );
    }
  }, [categoryIndex, data.open_category, selected]);

  const selectedPage = selected ? categoryCache[selected] : undefined;
  const activeEditorVersions =
    selected === data.open_category ? (data.editor_versions ?? {}) : {};
  const missingEditorCatalog =
    !!selectedPage &&
    selectedPage.groups.some((group) =>
      group.items.some(
        (item) =>
          item.type === 'editor' &&
          activeEditorVersions[item.key] !== undefined &&
          editorStaticVersions[item.key] !== activeEditorVersions[item.key],
      ),
    );

  useEffect(() => {
    if (!selected || selected !== data.open_category) return;
    if (goneCategories.has(selected)) return;
    if (!selectedPage || missingEditorCatalog) {
      act('select_category', {
        category: selected,
        force_catalogs: true,
      });
    }
  }, [act, data.open_category, missingEditorCatalog, selected, selectedPage]);

  // How long a tab took from the click to its page (the log is where "the Loadout tab is slow" gets measured).
  useEffect(() => {
    if (!selected || !selectedPage) return;
    const asked = requestedAt.current[selected];
    if (asked === undefined) return;
    delete requestedAt.current[selected];
    logger.log(
      `tab ${selected} ready in ${Math.round(performance.now() - asked)} ms (${missingEditorCatalog ? 'catalogs still pending' : 'complete'})`,
    );
  }, [selected, selectedPage, missingEditorCatalog]);

  // A tab with no page after a while is asked for again (and the wait logged), so a lost answer cannot leave it on
  // "Loading category..." for good.
  useEffect(() => {
    if (!selected || selectedPage || goneCategories.has(selected)) return;
    let tries = 0;
    const timer = setInterval(() => {
      tries++;
      logger.warn(
        `tab ${selected} still has no page after ${tries * 2} s; asking again (server active tab ${data.open_category ?? 'none'})`,
      );
      requestedAt.current[selected] ??= performance.now();
      act('select_category', { category: selected, force_catalogs: true });
      if (tries >= 10) clearInterval(timer);
    }, 2000);
    return () => clearInterval(timer);
  }, [act, selected, selectedPage, data.open_category]);

  // Once the first page has its catalogs, ask for every other tab in the background, one at a time (the next after
  // the last one's page has arrived), so later switches render from this cache at once and no answer is huge.
  const [prefetching, setPrefetching] = useState<string | null>(null);
  useEffect(() => {
    if (!prefetching) return;
    if (categoryCache[prefetching] && !staleCategories.has(prefetching)) {
      setPrefetching(null);
      return;
    }
    const timer = setTimeout(() => setPrefetching(null), 3000);
    return () => clearTimeout(timer);
  }, [prefetching, selectedPage, data.structure_version, data.category_patch]);
  useEffect(() => {
    if (prefetching || !selectedPage) return;
    // Ask for Looks first. A slow optional catalog on the current tab
    // must not block the rest of the editor.
    const next = [
      ...PRELOAD_TABS.filter((c) => categoryIndex.includes(c)),
      ...categoryIndex,
    ].find(
      (c) =>
        c !== selected &&
        (!categoryCache[c] || staleCategories.has(c)) &&
        !prefetchRequested.has(`${owner}|${structureVersion}|${c}`),
    );
    if (!next) return;
    const timer = setTimeout(() => {
      prefetchRequested.add(`${owner}|${structureVersion}|${next}`);
      act('prefetch_categories', { category: next });
      setPrefetching(next);
    }, 250);
    return () => clearTimeout(timer);
  }, [
    act,
    owner,
    structureVersion,
    selected,
    selectedPage,
    missingEditorCatalog,
    prefetching,
    categoryIndex,
  ]);

  // The tabs kept mounted: the one shown, every tab opened before, and the long ones once their data is here (hidden, so
  // their render happens in the background and a switch only shows them).
  const visited = useRef(new Set<string>());
  if (selected) visited.current.add(selected);
  const mountedTabs = categoryIndex.filter(
    (category) =>
      !!categoryCache[category] &&
      (category === selected ||
        visited.current.has(category) ||
        (PRELOAD_TABS.includes(category) &&
          pageReady(categoryCache[category], editorDataCache))),
  );
  useEffect(() => {
    for (const category of mountedTabs) {
      if (category === selected || loggedMounted.current.has(category))
        continue;
      loggedMounted.current.add(category);
      logger.log(`tab ${category} mounted in the background`);
    }
  });

  return (
    <ActionContext.Provider value={controls}>
      <Window
        hideStatus
        width={1500}
        height={900}
        // A fixed size: no fitting to the tab on show, no resize handles, no maximize button.
        autoFit={false}
        scrollbars={false}
      >
        <Window.Content>
          <CharacterSetupColumns
            main={
              <Stack fill vertical>
                <Stack.Item>
                  <Box
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: '0.333em',
                      padding: '0.167em 0',
                    }}
                  >
                    <Button icon="folder-open" onClick={() => act('load')}>
                      Load
                    </Button>
                    <Button icon="copy" onClick={() => act('copy')}>
                      Copy
                    </Button>
                    {data.persistence === 'memory' ? (
                      <Box color="label">Session only</Box>
                    ) : data.persistence === 'unreadable' ? (
                      <Box color="bad">
                        Save unreadable. Writes blocked to protect your
                        characters.
                      </Box>
                    ) : (
                      data.persistence && (
                        <>
                          <Button
                            icon="floppy-disk"
                            disabled={pending > 0 || !owner}
                            onClick={() => act('save', { owner })}
                          >
                            {data.persistence === 'failed'
                              ? 'Retry save'
                              : 'Save'}
                          </Button>
                          {data.persistence === 'failed' ? (
                            <Box color="bad">
                              Save failed. Changes are in memory only.
                            </Box>
                          ) : (
                            data.saved_notification &&
                            !pending && <Box color="good">Saved</Box>
                          )}
                        </>
                      )
                    )}
                    {pending > 0 && (
                      <>
                        <Box color="label">
                          {declined && Object.hasOwn(draft, declined)
                            ? 'Edit declined. Your draft is still shown.'
                            : pending +
                              (pending === 1 ? ' edit' : ' edits') +
                              ' awaiting confirmation'}
                        </Box>
                        <Button
                          onClick={() => {
                            edits.current.clear();
                            setDraft({});
                            setDeclined(undefined);
                          }}
                          tooltip="Show the last values received. Sent edits may still apply."
                        >
                          Show server values
                        </Button>
                      </>
                    )}
                    {backend && (
                      <Button
                        icon="xmark"
                        style={{ marginLeft: 'auto' }}
                        onClick={() => backend.send('close')}
                      >
                        Close
                      </Button>
                    )}
                  </Box>
                </Stack.Item>
                <Stack.Item>
                  <Tabs fluid>
                    {categoryIndex.map((category) => (
                      <Tabs.Tab
                        key={category}
                        selected={category === selected}
                        onClick={() => selectCategory(category)}
                      >
                        {labelForCategory(category)}
                      </Tabs.Tab>
                    ))}
                  </Tabs>
                </Stack.Item>
                <Stack.Item grow>
                  {mountedTabs.map((category) => {
                    const page = categoryCache[category];
                    const fullHeight = isFullHeight(page);
                    return (
                      <Activity
                        key={category}
                        mode={category === selected ? 'visible' : 'hidden'}
                      >
                        <Section fill fitted scrollable={!fullHeight}>
                          <Box
                            p={0.5}
                            style={{ height: fullHeight ? '100%' : 'auto' }}
                          >
                            <ColorToolsContext.Provider value={colorTools}>
                              <CategoryPage
                                page={page}
                                staticData={editorStaticCache}
                                values={values}
                                editorData={editorDataCache}
                                fillHeight={fullHeight}
                              />
                            </ColorToolsContext.Provider>
                          </Box>
                        </Section>
                      </Activity>
                    );
                  })}
                  {!selectedPage && (
                    <Section fill fitted>
                      <Box p={2} color="label">
                        Loading category...
                      </Box>
                    </Section>
                  )}
                </Stack.Item>
              </Stack>
            }
            side={
              <Stack fill vertical>
                <Stack.Item grow>
                  <Section fill fitted>
                    {Object.keys(previewAssets).length === 0 ? (
                      <Box p={2} color="label">
                        Loading preview…
                      </Box>
                    ) : (
                      <PreviewPane
                        assets={previewAssets}
                        version={preview.heldPreviewVersion()}
                      />
                    )}
                  </Section>
                </Stack.Item>
                <Stack.Item>
                  {(pending > 0 ||
                    (data.character_preview_version ?? 0) >
                      preview.heldPreviewVersion()) &&
                    !!previewAssets.south && (
                      <Box textAlign="center" color="label">
                        Last received preview
                      </Box>
                    )}
                  <Button
                    fluid
                    icon="arrows-rotate"
                    onClick={() => act('cycle_background')}
                  >
                    Cycle Background
                  </Button>
                </Stack.Item>
              </Stack>
            }
          />
        </Window.Content>
      </Window>
    </ActionContext.Provider>
  );
};
