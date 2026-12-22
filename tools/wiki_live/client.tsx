// The live viewer's page: the real StationWikiContent behind a small backend shim, and the wiki's text editor beside it.
// `open` loads an article from the dump (wiki/articles/<n>.json) instead of asking a server; the address bar's hash is the page.
// Each page has an Edit tab (the game's rich editor on the page's markup), a Rendered tab (the window as the game draws it, with the edited
// text in it, live) and a Split of the two. A save writes the page's string in the game source (api.ts) and the page shows it at once.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { wikiBlocks } from '../../tgui/packages/tgui/components/WikiMarkup';
import { Tabs } from '../../tgui/packages/tgui/components/WikiMarkup/ui';
import { StationWikiContent } from '../../tgui/packages/tgui/interfaces/StationWiki';
import { EditPane, type Entry, isDirty, type Source } from './editor';
import { NavBar } from './nav';
import { type Made, NewItem } from './newitem';
import { parseRoute, type Route, routeHash } from './route';

type IndexRow = [string, string, string, string];
type Meta = {
  index: IndexRow[];
  readmes: Record<string, unknown[]>;
  /** Article id -> the folder whose README it is (a link to one opens the folder). */
  readme_of?: Record<string, string>;
  /** Folder -> the generated article after its README text, and how many blocks of the README that tail is. */
  readme_generated?: Record<string, { id: string; blocks?: number }>;
  empty_folders?: string[];
  generated?: string;
};
type Article = {
  id: string;
  title: string;
  blocks: unknown[];
  [k: string]: unknown;
};
type Payload = { requested: string; article: Article | null };
type View = 'edit' | 'rendered' | 'split';
type Target = { id: string } | { folder: string };

const BASE = 'wiki/';
const cache = new Map<string, Payload>();

async function loadMeta(): Promise<Meta> {
  const r = await fetch(`${BASE}wiki.json`);
  if (!r.ok) throw new Error(`wiki.json: ${r.status}`);
  return r.json();
}

async function loadArticle(meta: Meta, id: string): Promise<Payload> {
  const hit = cache.get(id);
  if (hit) return hit;
  const n = meta.index.findIndex((row) => row[0] === id);
  let payload: Payload = { requested: id, article: null };
  if (n >= 0) {
    const r = await fetch(`${BASE}articles/${n}.json`);
    if (r.ok) payload = await r.json();
  }
  cache.set(id, payload);
  return payload;
}

const targetOf = (route: Route): Target =>
  route.kind === 'article'
    ? { id: route.id }
    : { folder: route.kind === 'folder' ? route.path : '' };
const keyOf = (t: Target) => ('id' in t ? `id:${t.id}` : `folder:${t.folder}`);
const targetOfKey = (k: string): Target =>
  k.startsWith('id:') ? { id: k.slice(3) } : { folder: k.slice(7) };

async function editorRequest(path: string, init?: RequestInit) {
  try {
    return await fetch(path, init);
  } catch {
    throw new Error(
      `Can't reach the local wiki editor at ${location.origin}. Check that it's running and retry. Any open drafts are still in this tab.`,
    );
  }
}

async function fetchSource(t: Target): Promise<Source> {
  const query =
    'id' in t
      ? `id=${encodeURIComponent(t.id)}`
      : `folder=${encodeURIComponent(t.folder)}`;
  const r = await editorRequest(`/api/source?${query}`);
  const body = await r.json();
  if (!r.ok) throw new Error(body.error ?? `HTTP ${r.status}`);
  return body as Source;
}

const sameBlocks = (a: unknown[], b: unknown[]) =>
  a.length === b.length && JSON.stringify(a) === JSON.stringify(b);

/**
 * A folder's README blocks with `text` in place of the folder's own text: the generated tail the dump holds after that
 * text (a department's Led by and Jobs rows) stays. The dump says how many blocks the tail is (`tailBlocks`), so the tail
 * survives whatever text the dump was made from; an older dump without the count falls back to matching the opened text.
 */
function readmeWith(
  dump: unknown[] | undefined,
  openedText: string,
  text: string,
  tailBlocks: number | undefined,
): unknown[] {
  let tail: unknown[] = [];
  if (dump && tailBlocks !== undefined) {
    tail = tailBlocks > 0 ? dump.slice(-tailBlocks) : [];
  } else if (dump) {
    const old = wikiBlocks(openedText);
    if (sameBlocks(dump.slice(0, old.length), old))
      tail = dump.slice(old.length);
    else
      console.warn(
        'wiki_live: README tail dropped: the opened text no longer matches the dump',
      );
  }
  return [...wikiBlocks(text), ...tail];
}

const App = (props: { meta: Meta }) => {
  const base = props.meta;
  /** Files and folders made in this page, shown at once: the dump does not hold them until it is made again. */
  const [created, setCreated] = useState<{
    pages: IndexRow[];
    folders: string[];
  }>({ pages: [], folders: [] });
  const meta = useMemo<Meta>(() => {
    const have = new Set(base.index.map((r) => r[0]));
    const pages = created.pages.filter((r) => !have.has(r[0]));
    const folders = created.folders.filter(
      (f) => !(f in base.readmes) || !(base.readmes[f] as unknown[]).length,
    );
    if (!pages.length && !folders.length) return base;
    const readmes = { ...base.readmes };
    for (const f of folders) readmes[f] = readmes[f] ?? [];
    return {
      ...base,
      index: [...base.index, ...pages],
      readmes,
      empty_folders: [...new Set([...(base.empty_folders ?? []), ...folders])],
    };
  }, [base, created]);
  const [adding, setAdding] = useState<'file' | 'folder' | null>(null);
  const [addNote, setAddNote] = useState<string | null>(null);
  const [route, setRoute] = useState<Route>(() => parseRoute(location.hash));
  const [payload, setPayload] = useState<Payload | null>(null);
  const [view, setView] = useState<View>('rendered');
  const [entries, setEntries] = useState<Record<string, Entry>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  /** Bumped when the address changes from outside (back button, typed link): the content starts over on that page. */
  const [epoch, setEpoch] = useState(0);
  /** The hash this page set itself, so its own change is not taken for navigation. */
  const own = useRef<string | null>(null);

  const target = useMemo(() => targetOf(route), [route]);
  const key = keyOf(target);
  const keys = useMemo(() => [key], [key]);
  const keysDep = keys.join('\n');

  const setHash = (next: Route) => {
    const hash = routeHash(next);
    if (location.hash === hash) return;
    own.current = hash;
    location.hash = hash;
  };

  useEffect(() => {
    const onHash = () => {
      if (own.current !== null && own.current === location.hash) {
        own.current = null;
        return;
      }
      own.current = null;
      setRoute(parseRoute(location.hash));
      setEpoch((e) => e + 1);
    };
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  }, []);

  // A README article is its folder's page: opening one opens the folder, and the same editor and preview apply.
  useEffect(() => {
    if (route.kind !== 'article') return;
    const folder = meta.readme_of?.[route.id];
    if (folder === undefined) return;
    const next: Route = folder
      ? { kind: 'folder', path: folder }
      : { kind: 'home' };
    setHash(next);
    setRoute(next);
  }, [route, meta]);

  useEffect(() => {
    if (route.kind !== 'article') {
      setPayload({ requested: '', article: null });
      return;
    }
    let live = true;
    const made = created.pages.find((r) => r[0] === route.id);
    if (made && !base.index.some((r) => r[0] === route.id)) {
      setPayload({
        requested: made[0],
        article: {
          id: made[0],
          title: made[1],
          path: made[2],
          summary: made[3] || null,
          blocks: [],
        },
      });
      return;
    }
    loadArticle(base, route.id).then((p) => live && setPayload(p));
    return () => {
      live = false;
    };
  }, [route, base, created]);

  // The source of the page shown, once each, in every view: the rendered page shows the source as it is now, not the
  // dump's copy (which is only as fresh as the last dump), so a reload and a tab switch show the same text.
  const asked = useRef(new Set<string>());
  // Unsaved drafts: the tab says so, and so does a reload.
  const dirtyCount = Object.values(entries).filter(isDirty).length;
  useEffect(() => {
    if (!dirtyCount) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [dirtyCount]);

  const patch = useCallback(
    (k: string, change: Partial<Entry>) =>
      setEntries((all) =>
        all[k] ? { ...all, [k]: { ...all[k], ...change } } : all,
      ),
    [],
  );

  const save = async (key: string) => {
    const entry = entries[key];
    if (!entry) return;
    patch(key, { state: 'saving', confirming: false, message: undefined });
    try {
      const r = await editorRequest('/api/save', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          kind: entry.source.kind,
          key: entry.source.key,
          base: entry.base,
          text: entry.draft,
        }),
      });
      const body = await r.json();
      if (r.ok && body.ok) {
        patch(key, {
          state: 'idle',
          base: body.text,
          draft: body.text,
          message: { tone: 'good', text: `Written to ${body.file}.` },
        });
      } else if (body.current !== undefined) {
        // The file changed under us: the editor now holds the file's text as its base, and the draft is still the author's.
        patch(key, {
          state: 'idle',
          base: body.current,
          message: {
            tone: 'average',
            text: `${body.error} The diff now compares with the file as it is; save again to overwrite it.`,
          },
        });
      } else {
        patch(key, {
          state: 'idle',
          message: { tone: 'bad', text: body.error ?? `HTTP ${r.status}` },
        });
      }
    } catch (e) {
      patch(key, {
        state: 'idle',
        message: { tone: 'bad', text: String(e) },
      });
    }
  };

  const reload = useCallback(async (key: string, initial = false) => {
    if (initial) {
      if (asked.current.has(key)) return;
      asked.current.add(key);
      setErrors((all) => {
        if (!all[key]) return all;
        const next = { ...all };
        delete next[key];
        return next;
      });
    }
    try {
      const source = await fetchSource(targetOfKey(key));
      const text = source.text ?? '';
      setEntries((all) => ({
        ...all,
        [key]: {
          source,
          base: text,
          draft: text,
          opened: text,
          state: 'idle',
        },
      }));
    } catch (e) {
      const text = String((e as Error).message ?? e);
      if (initial) {
        asked.current.delete(key);
        setErrors((all) => ({ ...all, [key]: text }));
      } else {
        patch(key, { message: { tone: 'bad', text } });
      }
    }
  }, [patch]);

  useEffect(() => {
    for (const key of keysDep.split('\n')) {
      if (key) void reload(key, true);
    }
  }, [keysDep, reload]);

  const act = (action: string, args?: { id?: string }) => {
    if (action !== 'open' || !args?.id) return;
    const next: Route = { kind: 'article', id: args.id };
    setHash(next);
    setRoute(next);
  };

  const onLocation = (where: { section: string | null; id: string }) => {
    let next: Route | null = null;
    if (where.section === '') next = { kind: 'home' };
    else if (where.section !== null)
      next = { kind: 'folder', path: where.section };
    else if (where.id) next = { kind: 'article', id: where.id };
    if (!next) return;
    setHash(next);
    // The reader's place is this page's state too: a tab switch remounts the window and the editor edits what is shown.
    setRoute((cur) =>
      routeHash(cur) === routeHash(next as Route) ? cur : (next as Route),
    );
  };

  useEffect(() => {
    const title =
      route.kind === 'article'
        ? (meta.index.find((row) => row[0] === route.id)?.[1] ?? route.id)
        : 'Station Wiki';
    document.title = `${dirtyCount ? '* ' : ''}${title} - Station Wiki`;
  }, [route, meta, dirtyCount]);

  // Render only a payload that matches the route: a stale article from the last page would pull a freshly mounted
  // window off the folder it was opened on.
  const current: Payload | null =
    route.kind !== 'article'
      ? { requested: '', article: null }
      : payload && payload.requested === route.id
        ? payload
        : null;

  // The window's data, with the text being edited (or saved) in place of what the dump holds.
  const data = useMemo(() => {
    if (!current) return null;
    const out: Record<string, unknown> = {
      index: meta.index,
      readmes: meta.readmes,
      readme_of: meta.readme_of,
      empty_folders: meta.empty_folders,
      ...current,
    };
    for (const [k, entry] of Object.entries(entries)) {
      if (entry.source.text === null) continue;
      if (k.startsWith('folder:')) {
        const path = k.slice('folder:'.length);
        out.readmes = {
          ...(out.readmes as Record<string, unknown[]>),
          [path]: readmeWith(
            meta.readmes[path],
            entry.opened,
            entry.draft,
            meta.readme_generated?.[path]?.blocks,
          ),
        };
      } else if (current.article && k === `id:${current.article.id}`) {
        const blocks =
          entry.source.kind === 'generated'
            ? [
                ...current.article.blocks,
                ...(entry.draft.trim() ? wikiBlocks(entry.draft) : []),
              ]
            : wikiBlocks(entry.draft);
        out.article = { ...current.article, blocks };
      }
    }
    return out;
  }, [current, entries, meta]);

  // Every id a link can name: the index, and the folder READMEs that are articles (labelled with the folder's name).
  const linkRows = useMemo<IndexRow[]>(() => {
    const have = new Set(meta.index.map((r) => r[0]));
    const extra: IndexRow[] = Object.entries(meta.readme_of ?? {})
      .filter(([id]) => !have.has(id))
      .map(([id, folder]) => [
        id,
        folder.split('/').pop() || folder,
        folder,
        '',
      ]);
    return [...meta.index, ...extra];
  }, [meta]);
  const anyDirty = keys.some((k) => entries[k] && isDirty(entries[k]));
  const title =
    'id' in target
      ? (meta.index.find((r) => r[0] === target.id)?.[1] ?? target.id)
      : target.folder === ''
        ? 'Home'
        : `${target.folder}/`;
  const rendered = data && (
    <StationWikiContent
      key={epoch}
      data={data as never}
      act={act}
      onLocation={onLocation}
      initialSection={route.kind === 'folder' ? route.path : null}
    />
  );
  const pane = (k: string, heading: string, name: string, compact: boolean) => {
    const e = entries[k] ?? null;
    return (
      <EditPane
        key={k}
        title={name}
        heading={heading}
        compact={compact}
        entry={e}
        error={errors[k] ?? null}
        links={linkRows}
        onDraft={(draft) =>
          patch(k, { draft, confirming: false, message: undefined })
        }
        onRevert={() =>
          e &&
          patch(k, { draft: e.base, confirming: false, message: undefined })
        }
        onAskSave={() => patch(k, { confirming: true })}
        onCancelSave={() => patch(k, { confirming: false })}
        onSave={() => save(k)}
        onReload={() => reload(k, !e)}
      />
    );
  };
  const edit = pane(key, 'Edit', title, false);

  const go = (next: Route) => {
    setHash(next);
    setRoute((cur) => (routeHash(cur) === routeHash(next) ? cur : next));
  };
  // Pages (and folders) with unsaved drafts: they survive leaving the page, and are listed in the Edit tab's bar.
  const unsaved = Object.entries(entries)
    .filter(([, e]) => isDirty(e))
    .map(([k]) => ({
      label: k.startsWith('id:')
        ? (meta.index.find((r) => r[0] === k.slice(3))?.[1] ?? k.slice(3))
        : `${k.slice(7) || 'Home'}/`,
      to: (k.startsWith('id:')
        ? { kind: 'article', id: k.slice(3) }
        : k.slice(7)
          ? { kind: 'folder', path: k.slice(7) }
          : { kind: 'home' }) as Route,
    }));

  const here =
    route.kind === 'folder'
      ? route.path
      : route.kind === 'article'
        ? (meta.index.find((r) => r[0] === route.id)?.[2] ?? '')
        : '';
  const made = (m: Made, note: string) => {
    setAdding(null);
    setAddNote(note);
    if (m.kind === 'file') {
      setCreated((c) => ({
        ...c,
        pages: [...c.pages, [m.id, m.title, m.path, m.summary]],
      }));
      go({ kind: 'article', id: m.id });
    } else {
      setCreated((c) => ({ ...c, folders: [...c.folders, m.path] }));
      go({ kind: 'folder', path: m.path });
    }
    setView('edit');
  };

  return (
    <div className="wikiEdit">
      <Tabs>
        {(['edit', 'rendered', 'split'] as View[]).map((id) => (
          <Tabs.Tab key={id} selected={view === id} onClick={() => setView(id)}>
            {id === 'edit'
              ? `Edit${anyDirty ? ' *' : ''}`
              : id === 'rendered'
                ? 'Rendered'
                : 'Split'}
          </Tabs.Tab>
        ))}
        {dirtyCount > 1 ? (
          <span className="wikiEdit__state wikiEdit__state--average">
            {dirtyCount} pages with unsaved changes
          </span>
        ) : null}
      </Tabs>
      <div className="wikiEdit__newbar">
        <button type="button" onClick={() => setAdding('file')}>
          + New file
        </button>
        <button type="button" onClick={() => setAdding('folder')}>
          + New folder
        </button>
        {addNote && <span className="wikiEdit__hint">{addNote}</span>}
      </div>
      {adding && (
        <NewItem
          key={adding + here}
          kind={adding}
          folder={here}
          idTaken={(id) =>
            meta.index.some((r) => r[0] === id) || id in (meta.readme_of ?? {})
          }
          folderTaken={(p) =>
            p in meta.readmes || (meta.empty_folders ?? []).includes(p)
          }
          onDone={made}
          onCancel={() => setAdding(null)}
        />
      )}
      <div className={`wikiEdit__body wikiEdit__body--${view}`}>
        {view !== 'rendered' && (
          <div className="wikiEdit__pane">
            {view === 'edit' && (
              <NavBar
                route={route}
                index={linkRows}
                go={go}
                unsaved={unsaved}
              />
            )}
            <div className="wikiEdit__editpane">{edit}</div>
          </div>
        )}
        {view !== 'edit' && <div className="wikiEdit__pane">{rendered}</div>}
      </div>
    </div>
  );
};

const mount = document.getElementById('root') as HTMLElement;
loadMeta()
  .then((meta) => {
    mount.className = 'theme wikiPage';
    createRoot(mount).render(<App meta={meta} />);
  })
  .catch((e) => {
    mount.textContent = `The wiki dump could not be loaded: ${e}`;
  });
