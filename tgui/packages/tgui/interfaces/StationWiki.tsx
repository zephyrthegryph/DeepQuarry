/**
 * The station wiki (code/content/wiki/), drawn as a terminal. The articles
 * are files in folders (an article's path, "Medical/Conditions/Cardiac");
 * the window is a prompt (`wiki:/medical $`), a folder opens on its README
 * and an `ls -l` style listing, a file opens as the article, and a search
 * box works like a prompt. There are no icons: folders, files and callouts
 * are told apart by their permission string, a trailing slash and a label.
 * The index and every folder's README come once per open as static data;
 * the server sends only the article the reader is on. Back and forward are
 * this window's own history of ids; a page opened from outside (a reference
 * book) lands in it.
 *
 * Article bodies are blocks (wiki.dm's header): paragraphs, headings, lists,
 * callouts, labelled facts, link rows, tables and tabs. Any text may carry
 * inline links, [[id]] or [[id|label]], and **bold**. An article with a
 * colour swatch, or labelled facts near its top, gets an infobox.
 *
 * Everything else is drawn here from the index alone, with no server trip:
 * the prompt's path, a folder's listing, the root listing under the front
 * page and the `ls` list under an article.
 */

import {
  Fragment,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { useBackend } from 'tgui/backend';
import { Tabs } from 'tgui/kit';
import { Window } from 'tgui/layouts';
import { Box, Input, Tooltip } from 'tgui-core/components';

/** One index row: id, title, path ("Medical/Conditions/Cardiac"), summary. */
type IndexRow = [string, string, string, string];

type Link = {
  id: string | null;
  name: string;
  note?: string | null;
  tone?: string | null;
};

type Block =
  | { k: 'p' | 'h'; t: string }
  | { k: 'note'; t: string; tone?: string }
  | { k: 'ul' | 'ol'; items: string[] }
  | { k: 'kv'; rows: [string, string][] }
  | { k: 'links'; t: string; items: Link[] }
  | { k: 'table'; head: string[]; rows: string[][] }
  | { k: 'tabs'; tabs: { name: string; blocks: Block[] }[] };

type Article = {
  id: string;
  title: string;
  path: string;
  summary?: string | null;
  blocks: Block[];
  swatch?: string | null;
};

type Data = {
  index: IndexRow[];
  /** Folder path ("" is the root) -> its README. */
  readmes?: Record<string, string>;
  article: Article | null;
  requested: string;
  home: string;
};

/** Catch-all sections sort after their siblings so the useful ones come first. */
const SINKS = ['Other', 'Uncategorised', 'Miscellaneous'];
/** Top-level sections in a fixed order; the rest follow alphabetically. */
const TOP_ORDER = ['Welcome'];

export function compareSections(a: string, b: string): number {
  const ta = TOP_ORDER.indexOf(a);
  const tb = TOP_ORDER.indexOf(b);
  if (ta !== tb) return (ta < 0 ? 99 : ta) - (tb < 0 ? 99 : tb);
  const sa = SINKS.includes(a);
  const sb = SINKS.includes(b);
  if (sa !== sb) return sa ? 1 : -1;
  return a.localeCompare(b);
}

/** A callout's label by the note's tone (wiki.dm: good = tip, average = warning, bad = danger, else info). */
const CALLOUTS: Record<string, { kind: string; label: string }> = {
  good: { kind: 'tip', label: 'TIP' },
  green: { kind: 'tip', label: 'TIP' },
  average: { kind: 'warning', label: 'WARN' },
  yellow: { kind: 'warning', label: 'WARN' },
  orange: { kind: 'warning', label: 'WARN' },
  bad: { kind: 'danger', label: 'DANGER' },
  red: { kind: 'danger', label: 'DANGER' },
};
const INFO_CALLOUT = { kind: 'info', label: 'NOTE' };

export function calloutOf(tone?: string | null) {
  return (tone && CALLOUTS[tone]) || INFO_CALLOUT;
}

type Node = {
  name: string;
  key: string;
  children: Map<string, Node>;
  articles: IndexRow[];
  /** Articles in this node and every node under it. */
  count: number;
};

export function buildTree(index: IndexRow[]): Node {
  const root: Node = {
    name: '',
    key: '',
    children: new Map(),
    articles: [],
    count: 0,
  };
  for (const row of index) {
    let node = root;
    root.count++;
    for (const part of (row[2] || 'Uncategorised').split('/')) {
      const key = node.key ? `${node.key}/${part}` : part;
      let child = node.children.get(part);
      if (!child) {
        child = {
          name: part,
          key,
          children: new Map(),
          articles: [],
          count: 0,
        };
        node.children.set(part, child);
      }
      child.count++;
      node = child;
    }
    node.articles.push(row);
  }
  return root;
}

function findNode(root: Node, key: string): Node | null {
  if (key === '') return root;
  let node: Node | undefined = root;
  for (const part of key.split('/')) {
    node = node?.children.get(part);
    if (!node) return null;
  }
  return node;
}

function sortedChildren(node: Node): Node[] {
  return [...node.children.values()].sort((a, b) =>
    compareSections(a.name, b.name),
  );
}

function sortedArticles(node: Node): IndexRow[] {
  return [...node.articles].sort((a, b) => a[1].localeCompare(b[1]));
}

/** Inline text: [[id]] / [[id|label]] links and **bold**. */
export function parseInline(
  text: string,
): (
  | { kind: 'text'; text: string }
  | { kind: 'bold'; text: string }
  | { kind: 'link'; id: string; label: string | null }
)[] {
  const out: ReturnType<typeof parseInline> = [];
  const re = /\[\[([^\]|]+)(?:\|([^\]]*))?\]\]|\*\*([^*]+)\*\*/g;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last)
      out.push({ kind: 'text', text: text.slice(last, m.index) });
    if (m[3] !== undefined) out.push({ kind: 'bold', text: m[3] });
    else out.push({ kind: 'link', id: m[1], label: m[2] ?? null });
    last = re.lastIndex;
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) });
  return out;
}

/** Text with its markup removed, for snippets: links become their labels. */
export function plainText(text: string, titles: Map<string, string>): string {
  return parseInline(text)
    .map((part) =>
      part.kind === 'link'
        ? part.label || titles.get(part.id) || part.id
        : part.text,
    )
    .join('');
}

type Ctx = {
  titles: Map<string, string>;
  go: (id: string) => void;
  /** The article the reader is on. */
  current?: string;
};

function Inline(props: { text?: string | null; ctx: Ctx }) {
  const { text, ctx } = props;
  if (!text) return null;
  return (
    <>
      {parseInline(text).map((part, i) => {
        if (part.kind === 'text')
          return <Fragment key={i}>{part.text}</Fragment>;
        if (part.kind === 'bold') return <b key={i}>{part.text}</b>;
        const title = ctx.titles.get(part.id);
        const label = part.label || title || part.id;
        if (!title)
          return (
            <Tooltip key={i} content={`No article: ${part.id}`}>
              <span className="StationWiki__deadLink">{label}</span>
            </Tooltip>
          );
        return (
          <a
            key={i}
            className="StationWiki__link"
            href="#"
            onClick={(e) => {
              e.preventDefault();
              ctx.go(part.id);
            }}
          >
            {label}
          </a>
        );
      })}
    </>
  );
}

function LinkRow(props: { block: { t: string; items: Link[] }; ctx: Ctx }) {
  const { block, ctx } = props;
  return (
    <>
      <div className="StationWiki__rowLabel">
        <Inline text={block.t} ctx={ctx} />
      </div>
      <div className="StationWiki__rowItems">
        {block.items.map((item, i) => {
          const live = !!item.id && ctx.titles.has(item.id);
          const tone = item.tone ? ` StationWiki__chip--${item.tone}` : '';
          const body = (
            <>
              <span className="StationWiki__chipName">{item.name}</span>
              {item.note ? (
                <span className="StationWiki__chipNote">
                  <Inline text={item.note} ctx={ctx} />
                </span>
              ) : null}
            </>
          );
          return live ? (
            <button
              type="button"
              key={`${item.id}-${i}`}
              className={`StationWiki__chip StationWiki__chip--live${tone}`}
              onClick={() => ctx.go(item.id as string)}
            >
              {body}
            </button>
          ) : (
            <span
              key={`${item.id}-${i}`}
              className={`StationWiki__chip${tone}`}
            >
              {body}
            </span>
          );
        })}
      </div>
    </>
  );
}

function ArticleTabs(props: {
  tabs: { name: string; blocks: Block[] }[];
  ctx: Ctx;
  articleId: string;
}) {
  const [selected, setSelected] = useState(0);
  // A new article starts on its first tab.
  useEffect(() => setSelected(0), [props.articleId]);
  const current = props.tabs[Math.min(selected, props.tabs.length - 1)];
  return (
    <Box className="StationWiki__tabs">
      <Tabs
        tabs={props.tabs.map((tab, i) => ({
          id: `${i}`,
          label: tab.name,
          selected: i === selected,
        }))}
        onSelect={(id) => setSelected(Number(id))}
      />
      <Box className="StationWiki__tabBody">
        {current ? (
          <Blocks
            blocks={current.blocks}
            ctx={props.ctx}
            articleId={props.articleId}
          />
        ) : null}
      </Box>
    </Box>
  );
}

function Facts(props: { rows: [string, string][]; ctx: Ctx }) {
  return (
    <table className="StationWiki__facts">
      <tbody>
        {props.rows.map(([label, text]) => (
          <tr key={label}>
            <th>{label}</th>
            <td>
              <Inline text={text} ctx={props.ctx} />
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Blocks(props: { blocks: Block[]; ctx: Ctx; articleId: string }) {
  const { ctx } = props;
  const out: ReactNode[] = [];
  let rows: ReactNode[] = [];
  // Consecutive link rows share one grid so their labels line up.
  const flush = (key: string) => {
    if (rows.length) {
      out.push(
        <div key={`grid-${key}`} className="StationWiki__grid">
          {rows}
        </div>,
      );
      rows = [];
    }
  };
  props.blocks.forEach((block, i) => {
    if (block.k === 'links') {
      if (block.items.length)
        rows.push(<LinkRow key={i} block={block} ctx={ctx} />);
      return;
    }
    flush(`${i}`);
    switch (block.k) {
      case 'p':
        out.push(
          <p key={i} className="StationWiki__p">
            <Inline text={block.t} ctx={ctx} />
          </p>,
        );
        break;
      case 'h':
        out.push(
          <h3 key={i} className="StationWiki__h">
            <Inline text={block.t} ctx={ctx} />
          </h3>,
        );
        break;
      case 'note': {
        const callout = calloutOf(block.tone);
        out.push(
          <div
            key={i}
            className={`StationWiki__callout StationWiki__callout--${callout.kind}`}
          >
            <span className="StationWiki__calloutLabel">[{callout.label}]</span>
            <div>
              <Inline text={block.t} ctx={ctx} />
            </div>
          </div>,
        );
        break;
      }
      case 'ul':
      case 'ol': {
        const List = block.k;
        out.push(
          <List key={i} className="StationWiki__list">
            {block.items.map((item, j) => (
              <li key={j}>
                <Inline text={item} ctx={ctx} />
              </li>
            ))}
          </List>,
        );
        break;
      }
      case 'kv':
        out.push(<Facts key={i} rows={block.rows} ctx={ctx} />);
        break;
      case 'table':
        out.push(
          <div key={i} className="StationWiki__tableWrap">
            <table className="StationWiki__table">
              <thead>
                <tr>
                  {block.head.map((cell) => (
                    <th key={cell}>{cell}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {block.rows.map((row, j) => (
                  <tr key={j}>
                    {row.map((cell, c) => (
                      <td key={c}>
                        <Inline text={cell} ctx={ctx} />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>,
        );
        break;
      case 'tabs':
        out.push(
          <ArticleTabs
            key={i}
            tabs={block.tabs}
            ctx={ctx}
            articleId={props.articleId}
          />,
        );
        break;
    }
  });
  flush('end');
  return <>{out}</>;
}

/** Search: title matches first (prefix before substring), then section and summary matches. */
export function searchIndex(index: IndexRow[], query: string): IndexRow[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const scored: [number, IndexRow][] = [];
  for (const row of index) {
    const title = row[1].toLowerCase();
    let score = -1;
    if (title.startsWith(q)) score = 0;
    else if (title.includes(q)) score = 1;
    else if (row[2].toLowerCase().includes(q)) score = 2;
    else if (row[3]?.toLowerCase().includes(q)) score = 3;
    if (score >= 0) scored.push([score, row]);
  }
  scored.sort((a, b) => a[0] - b[0] || a[1][1].localeCompare(b[1][1]));
  return scored.slice(0, 200).map((s) => s[1]);
}

/** `text` with the first match of `query` marked. */
function Highlight(props: { text: string; query: string }) {
  const { text, query } = props;
  const q = query.trim().toLowerCase();
  const at = q ? text.toLowerCase().indexOf(q) : -1;
  if (at < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, at)}
      <mark className="StationWiki__mark">{text.slice(at, at + q.length)}</mark>
      {text.slice(at + q.length)}
    </>
  );
}

/** The infobox's facts: the first labelled facts among an article's first three blocks (lifted out of the body). */
export function infoboxFacts(article: Article): number {
  const limit = Math.min(article.blocks.length, 3);
  for (let i = 0; i < limit; i++) if (article.blocks[i].k === 'kv') return i;
  return -1;
}

function Infobox(props: {
  article: Article;
  facts: [string, string][] | null;
  ctx: Ctx;
}) {
  const { article, facts, ctx } = props;
  return (
    <aside className="StationWiki__infobox">
      <div className="StationWiki__infoboxTitle">{article.title}</div>
      {article.swatch ? (
        <div className="StationWiki__infoboxArt">
          <span style={{ color: article.swatch }}>colour {article.swatch}</span>
        </div>
      ) : null}
      {facts ? <Facts rows={facts} ctx={ctx} /> : null}
    </aside>
  );
}

/** The parent folder's key ("" is the root). */
export function parentKey(key: string): string {
  const at = key.lastIndexOf('/');
  return at < 0 ? '' : key.slice(0, at);
}

/** A folder key as a shell path: "Medical/Drugs" -> "/Medical/Drugs". */
export function shellPath(key: string): string {
  return `/${key}`;
}

/** The prompt line: `wiki:/Medical/Drugs $ command`; each part of the path opens that folder. */
function Prompt(props: {
  path: string;
  command: string;
  openSection: (key: string) => void;
}) {
  const parts = props.path.split('/').filter(Boolean);
  return (
    <div className="StationWiki__ps1">
      <span className="StationWiki__user">wiki</span>:
      <button
        type="button"
        className="StationWiki__crumb"
        onClick={() => props.openSection('')}
      >
        /
      </button>
      {parts.map((part, i) => {
        const key = parts.slice(0, i + 1).join('/');
        return (
          <Fragment key={key}>
            {i > 0 ? '/' : null}
            <button
              type="button"
              className="StationWiki__crumb"
              onClick={() => props.openSection(key)}
            >
              {part}
            </button>
          </Fragment>
        );
      })}
      <span className="StationWiki__dollar"> $ </span>
      <span className="StationWiki__cmd">{props.command}</span>
    </div>
  );
}

const DIR_MODE = 'drwxr-xr-x';
const FILE_MODE = '-r--r--r--';

/** One `ls -l` row: a folder (with its file count) or a file (with its summary). */
function ListRow(props: {
  mode: string;
  size?: number | string;
  name: string;
  note?: string | null;
  current?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={`StationWiki__ls${props.current ? ' StationWiki__ls--current' : ''}`}
      onClick={props.onClick}
    >
      <span className="StationWiki__mode">{props.mode}</span>
      <span className="StationWiki__size">{props.size ?? ''}</span>
      <span
        className={
          props.mode === FILE_MODE ? 'StationWiki__file' : 'StationWiki__dir'
        }
      >
        {props.name}
      </span>
      {props.note ? (
        <span className="StationWiki__lsnote">{props.note}</span>
      ) : null}
    </button>
  );
}

/** How many file rows a folder shows before "show all". */
const LISTING_FILES = 60;

/** The `ls -l` of a folder: `..`, its subfolders, then its files. */
function Listing(props: {
  node: Node;
  ctx: Ctx;
  openSection: (key: string) => void;
  limit?: number;
  withUp?: boolean;
}) {
  const { node, ctx } = props;
  const [all, setAll] = useState(false);
  useEffect(() => setAll(false), [node.key]);
  const children = sortedChildren(node);
  const articles = sortedArticles(node);
  const limit = props.limit ?? LISTING_FILES;
  const shown = all ? articles : articles.slice(0, limit);
  return (
    <div className="StationWiki__listing">
      <div className="StationWiki__total">
        total {children.length + articles.length}
      </div>
      {props.withUp && node.key !== '' ? (
        <ListRow
          mode={DIR_MODE}
          name=".."
          onClick={() => props.openSection(parentKey(node.key))}
        />
      ) : null}
      {children.map((child) => (
        <ListRow
          key={child.key}
          mode={DIR_MODE}
          size={child.count}
          name={`${child.name}/`}
          note={
            child.articles.length || child.children.size
              ? sortedArticles(child)
                  .slice(0, 3)
                  .map((row) => row[1])
                  .join(', ')
              : null
          }
          onClick={() => props.openSection(child.key)}
        />
      ))}
      {shown.map((row) => (
        <ListRow
          key={row[0]}
          mode={FILE_MODE}
          name={row[1]}
          note={row[3] ? plainText(row[3], ctx.titles) : null}
          current={row[0] === ctx.current}
          onClick={() => ctx.go(row[0])}
        />
      ))}
      {shown.length < articles.length ? (
        <button
          type="button"
          className="StationWiki__more"
          onClick={() => setAll(true)}
        >
          ... show all {articles.length} files
        </button>
      ) : null}
    </div>
  );
}

/** A folder: `cat README`, then the listing. */
function FolderView(props: {
  node: Node;
  readme?: string;
  ctx: Ctx;
  openSection: (key: string) => void;
}) {
  const { node, readme } = props;
  return (
    <>
      <div className="StationWiki__cmdline">$ cat README</div>
      <div className="StationWiki__readme">
        {readme ? (
          <Inline text={readme} ctx={props.ctx} />
        ) : (
          <i>No README in this folder.</i>
        )}
      </div>
      <div className="StationWiki__cmdline">$ ls -l</div>
      <Listing
        node={node}
        ctx={props.ctx}
        openSection={props.openSection}
        withUp
      />
    </>
  );
}

function SearchResults(props: {
  results: IndexRow[];
  query: string;
  cursor: number;
  ctx: Ctx;
}) {
  const { results, query, cursor, ctx } = props;
  if (!results.length)
    return (
      <div className="StationWiki__empty">
        grep: no file matches "{query.trim()}".
      </div>
    );
  return (
    <>
      <div className="StationWiki__resultCount">
        {results.length === 200 ? '200+' : results.length} match
        {results.length === 1 ? '' : 'es'} (up and down to pick, Enter to open)
      </div>
      {results.map((row, i) => {
        const summary = row[3] ? plainText(row[3], ctx.titles) : '';
        return (
          <button
            type="button"
            key={row[0]}
            className={`StationWiki__result${i === cursor ? ' StationWiki__result--cursor' : ''}${row[0] === ctx.current ? ' StationWiki__result--current' : ''}`}
            onClick={() => ctx.go(row[0])}
          >
            <span className="StationWiki__resultPath">
              {shellPath(row[2])}/
            </span>
            <span className="StationWiki__resultTitle">
              <Highlight text={row[1]} query={query} />
            </span>
            {summary ? (
              <span className="StationWiki__resultSnippet">
                <Highlight text={summary} query={query} />
              </span>
            ) : null}
          </button>
        );
      })}
    </>
  );
}

/** How many sibling files "ls ." lists under an article. */
const RELATED_MAX = 12;

/** Under an article: the other files in its folder. */
function Related(props: {
  article: Article;
  tree: Node;
  ctx: Ctx;
  openSection: (key: string) => void;
}) {
  const node = findNode(props.tree, props.article.path || 'Uncategorised');
  if (!node) return null;
  const siblings = sortedArticles(node).filter(
    (row) => row[0] !== props.article.id,
  );
  if (!siblings.length) return null;
  return (
    <footer className="StationWiki__related">
      <div className="StationWiki__cmdline">$ ls {shellPath(node.key)}</div>
      {siblings.slice(0, RELATED_MAX).map((row) => (
        <ListRow
          key={row[0]}
          mode={FILE_MODE}
          name={row[1]}
          onClick={() => props.ctx.go(row[0])}
        />
      ))}
      {siblings.length > RELATED_MAX ? (
        <button
          type="button"
          className="StationWiki__more"
          onClick={() => props.openSection(node.key)}
        >
          ... open {shellPath(node.key)} ({node.count} files)
        </button>
      ) : null}
    </footer>
  );
}

export const StationWiki = () => {
  const { act, data } = useBackend<Data>();
  const index = data.index || [];
  const readmes = data.readmes || {};
  const article = data.article;
  const tree = useMemo(() => buildTree(index), [index]);
  const titles = useMemo(
    () => new Map(index.map((row) => [row[0], row[1]] as [string, string])),
    [index],
  );
  const [query, setQuery] = useState('');
  const [cursor, setCursor] = useState(0);
  const [history, setHistory] = useState<string[]>([]);
  const [pos, setPos] = useState(-1);
  /** A folder shown instead of the article ("" is the root; null: the article). */
  const [section, setSection] = useState<string | null>(null);
  const pending = useRef<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);

  const requested = data.requested;
  // The server's article is the reader's: a page opened from outside joins the history.
  useEffect(() => {
    if (!requested) return;
    if (pending.current !== null) {
      if (pending.current === requested) pending.current = null;
      return;
    }
    if (history[pos] !== requested) {
      const next = [...history.slice(0, pos + 1), requested];
      setHistory(next);
      setPos(next.length - 1);
      setSection(null);
    }
  }, [requested]);

  // A new page starts at its top.
  useEffect(() => {
    scroller.current?.scrollTo?.(0, 0);
  }, [requested, section, article?.id]);

  const visit = (id: string, newPos: number, newHistory: string[]) => {
    pending.current = id;
    setHistory(newHistory);
    setPos(newPos);
    setSection(null);
    setQuery('');
    act('open', { id });
  };
  const go = (id: string) => {
    if (id === requested) {
      setSection(null);
      setQuery('');
      return;
    }
    const next = [...history.slice(0, pos + 1), id];
    visit(id, next.length - 1, next);
  };
  const back = () => {
    if (section !== null) setSection(null);
    else if (pos > 0) visit(history[pos - 1], pos - 1, history);
  };
  const forward = () =>
    pos < history.length - 1 && visit(history[pos + 1], pos + 1, history);
  const openSection = (key: string) => {
    setSection(key);
    setQuery('');
  };
  const ctx: Ctx = { titles, go, current: requested };
  const results = useMemo(() => searchIndex(index, query), [index, query]);
  useEffect(() => setCursor(0), [query]);

  const onSearchKey = (e: React.KeyboardEvent) => {
    if (!results.length) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setCursor((c) => Math.min(c + 1, results.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setCursor((c) => Math.max(c - 1, 0));
    }
  };

  const sectionNode = section !== null ? findNode(tree, section) : null;
  const factsAt = article && !sectionNode ? infoboxFacts(article) : -1;
  const hasInfobox =
    !!article && !sectionNode && (!!article.swatch || factsAt >= 0);
  const bodyBlocks =
    article && factsAt >= 0
      ? article.blocks.filter((_, i) => i !== factsAt)
      : (article?.blocks ?? []);
  const here = sectionNode ? sectionNode.key : (article?.path ?? '');
  const isHome = !sectionNode && article?.id === data.home;
  const searching = !!query.trim();
  const command = searching
    ? `grep -ri "${query.trim()}"`
    : sectionNode
      ? 'ls'
      : article
        ? `cat "${article.title}"`
        : 'cat ?';
  const upKey = sectionNode ? parentKey(sectionNode.key) : here;
  const canUp = sectionNode ? sectionNode.key !== '' : true;

  return (
    <Window width={980} height={680} title="Station Wiki" theme="hackerman">
      <Window.Content>
        <div className="StationWiki">
          <header className="StationWiki__bar">
            <div className="StationWiki__nav">
              <button
                type="button"
                className="StationWiki__navButton"
                disabled={section === null && pos <= 0}
                onClick={back}
                title="Back"
              >
                [back]
              </button>
              <button
                type="button"
                className="StationWiki__navButton"
                disabled={pos >= history.length - 1}
                onClick={forward}
                title="Forward"
              >
                [fwd]
              </button>
              <button
                type="button"
                className="StationWiki__navButton"
                disabled={!canUp}
                onClick={() => openSection(upKey)}
                title="Up one folder"
              >
                [cd ..]
              </button>
              <button
                type="button"
                className="StationWiki__navButton"
                onClick={() => go(data.home)}
                title="Front page"
              >
                [home]
              </button>
            </div>
            <Prompt path={here} command={command} openSection={openSection} />
            <div className="StationWiki__search" onKeyDown={onSearchKey}>
              <span className="StationWiki__ps1">
                <span className="StationWiki__user">search</span>
                <span className="StationWiki__dollar"> $ </span>
              </span>
              <Input
                fluid
                placeholder="type to search every file..."
                value={query}
                onChange={setQuery}
                onEnter={() => {
                  const row = results[cursor];
                  if (row) go(row[0]);
                }}
                onEscape={() => setQuery('')}
              />
            </div>
          </header>
          <div className="StationWiki__scroll" ref={scroller}>
            <div className="StationWiki__body">
              {searching ? (
                <SearchResults
                  results={results}
                  query={query}
                  cursor={cursor}
                  ctx={ctx}
                />
              ) : sectionNode ? (
                <>
                  <h1 className="StationWiki__title">
                    {sectionNode.key === ''
                      ? '/'
                      : `${shellPath(sectionNode.key)}/`}
                    <span className="StationWiki__titleCount">
                      {sectionNode.count} file
                      {sectionNode.count === 1 ? '' : 's'}
                    </span>
                  </h1>
                  <FolderView
                    node={sectionNode}
                    readme={readmes[sectionNode.key]}
                    ctx={ctx}
                    openSection={openSection}
                  />
                </>
              ) : article ? (
                <>
                  <h1 className="StationWiki__title">{article.title}</h1>
                  {article.summary ? (
                    <div className="StationWiki__summary">
                      <Inline text={article.summary} ctx={ctx} />
                    </div>
                  ) : null}
                  {hasInfobox ? (
                    <Infobox
                      article={article}
                      facts={
                        factsAt >= 0
                          ? (
                              article.blocks[factsAt] as {
                                rows: [string, string][];
                              }
                            ).rows
                          : null
                      }
                      ctx={ctx}
                    />
                  ) : null}
                  <Blocks
                    blocks={bodyBlocks}
                    ctx={ctx}
                    articleId={article.id}
                  />
                  {isHome ? (
                    <>
                      <div className="StationWiki__cmdline">$ cat /README</div>
                      <div className="StationWiki__readme">
                        <Inline text={readmes[''] ?? ''} ctx={ctx} />
                      </div>
                      <div className="StationWiki__cmdline">$ ls -l /</div>
                      <Listing
                        node={tree}
                        ctx={ctx}
                        openSection={openSection}
                      />
                    </>
                  ) : (
                    <Related
                      article={article}
                      tree={tree}
                      ctx={ctx}
                      openSection={openSection}
                    />
                  )}
                </>
              ) : (
                <div className="StationWiki__callout StationWiki__callout--danger">
                  <span className="StationWiki__calloutLabel">[DANGER]</span>
                  <div>
                    cat: "{requested}": no such file.{' '}
                    <button
                      type="button"
                      className="StationWiki__navButton"
                      onClick={() => go(data.home)}
                    >
                      [home]
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>
      </Window.Content>
    </Window>
  );
};
