/**
 * The station wiki (code/content/wiki/). The articles are files in folders
 * (an article's path, "Medical/Conditions/Cardiac"). The window is a toolbar
 * (back, forward, up, home, the path as a breadcrumb, search) over one page:
 * the home is the root folder's README and listing, a folder opens on its
 * README and a listing of what it holds, a file opens as the article. There
 * are no icons; a folder is told from a file by its trailing slash. It is
 * drawn with the game's own Section, Button and Input like every other window.
 * The index and every folder's README come once per open as static data; the
 * server sends only the article the reader is on. Back and forward are this
 * window's own history of ids; a page opened from outside (a reference book)
 * lands in it.
 *
 * Article bodies are blocks (wiki.dm's header): paragraphs, headings, lists,
 * callouts, labelled facts, link rows, tables and tabs. Any text may carry
 * inline links, [[id]] or [[id|label]], and **bold**. An article with a
 * colour swatch, or labelled facts near its top, gets an infobox.
 *
 * Everything else is drawn here from the index alone, with no server trip.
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
import {
  type InlineNode,
  inlinePlain,
  parseInline as parseMarkup,
  WIKI_DIALECT,
} from 'tgui/components/WikiMarkup/inline';
import { Tabs } from 'tgui/kit';
import { Window } from 'tgui/layouts';
import {
  Box,
  Button,
  Input,
  Section,
  Stack,
  Tooltip,
} from 'tgui-core/components';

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
  | { k: 'tabs'; tabs: { name: string; blocks: Block[] }[] }
  | { k: 'hr' }
  | { k: 'sp' };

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
  /** Folder path -> README ("" the root, the home page): blocks like an article body (plain text from an older dump). */
  readmes?: Record<string, Block[] | string>;
  /** Article id -> the folder whose README it is: such an article is no file of its own, and opening it opens the folder. */
  readme_of?: Record<string, string>;
  /** Folders that have a README but no files filed in them yet. */
  empty_folders?: string[];
  article: Article | null;
  /** The article id the reader is on; "" is the home. */
  requested: string;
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

/** The folder tree: every article's path, plus folders that have a README but no files yet (`emptyFolders`). */
export function buildTree(
  index: IndexRow[],
  emptyFolders: string[] = [],
): Node {
  const root: Node = {
    name: '',
    key: '',
    children: new Map(),
    articles: [],
    count: 0,
  };
  const walk = (path: string, counted: boolean) => {
    let node = root;
    if (counted) root.count++;
    for (const part of path.split('/')) {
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
      if (counted) child.count++;
      node = child;
    }
    return node;
  };
  for (const row of index) {
    walk(row[2] || 'Uncategorised', true).articles.push(row);
  }
  for (const path of emptyFolders) {
    if (path) walk(path, false);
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

/** A link target ending in "/" names a folder ("Departments/Medical/Conditions/"); its path, or null for an article id. */
export function folderTarget(id: string): string | null {
  return id.endsWith('/') ? id.slice(0, -1) : null;
}

/** Every folder path in the tree (the root, "", included). */
function folderKeys(root: Node): Set<string> {
  const keys = new Set<string>();
  const walk = (node: Node) => {
    keys.add(node.key);
    node.children.forEach(walk);
  };
  walk(root);
  return keys;
}

function sortedChildren(node: Node): Node[] {
  return [...node.children.values()].sort((a, b) =>
    compareSections(a.name, b.name),
  );
}

function sortedArticles(node: Node): IndexRow[] {
  return [...node.articles].sort((a, b) => a[1].localeCompare(b[1]));
}

/** Text with its markup removed, for snippets: links become their labels. */
export function plainText(text: string, titles: Map<string, string>): string {
  return inlinePlain(parseMarkup(text, WIKI_DIALECT), titles);
}

type Ctx = {
  categories?: Map<string, string>;
  titles: Map<string, string>;
  go: (id: string) => void;
  /** Every folder path, so a link to "Some/Folder/" can tell a real folder from a dead one. */
  folders?: Set<string>;
  /** The article the reader is on. */
  current?: string;
};

const FMT_TAG = { b: 'b', i: 'i', u: 'u', s: 's' } as const;

/** Rendered inline markup: links, and bold/italic/underline/strike (nested), in the wiki dialect the editor writes. */
function InlineNodes(props: { nodes: InlineNode[]; ctx: Ctx }) {
  const { ctx } = props;
  return (
    <>
      {props.nodes.map((node, i) => {
        if (node.t === 'text') return <Fragment key={i}>{node.s}</Fragment>;
        if (node.t === 'fmt') {
          const Tag = FMT_TAG[node.f];
          return (
            <Tag key={i}>
              <InlineNodes nodes={node.c} ctx={ctx} />
            </Tag>
          );
        }
        const folder = folderTarget(node.id);
        const title =
          folder !== null
            ? ctx.folders?.has(folder)
              ? folder.split('/').pop() || 'Home'
              : undefined
            : ctx.titles.get(node.id);
        const label = node.label || title || node.id;
        if (!title)
          return (
            <Tooltip key={i} content={`No article: ${node.id}`}>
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
              ctx.go(node.id);
            }}
          >
            {label}
          </a>
        );
      })}
    </>
  );
}

function Inline(props: { text?: string | null; ctx: Ctx }) {
  if (!props.text) return null;
  return (
    <InlineNodes
      nodes={parseMarkup(props.text, WIKI_DIALECT)}
      ctx={props.ctx}
    />
  );
}

// Treatment strength is beneficial. Risk and aggravation have the opposite scale.
export function wikiTone(note?: string | null, tone?: string | null) {
  const level = note?.trim().toLowerCase();
  switch (level) {
    case 'self-resolving':
      return 'good';
    case 'stable until treated':
    case 'rarely present':
      return 'grey';
    case 'slow progression':
    case 'sometimes present':
      return 'yellow';
    case 'steady progression':
    case 'often present':
      return 'orange';
    case 'rapid progression':
    case 'almost always present':
      return 'bad';
    case 'strong':
    case 'high':
      return tone === 'good' || (level === 'strong' && !tone) ? 'good' : 'bad';
    case 'moderate':
    case 'medium':
    case 'moderate aggravation':
    case 'likely':
      return 'average';
    case 'mild':
    case 'low':
      return tone === 'good' || (level === 'mild' && !tone) ? 'grey' : 'good';
    case 'severe':
    case 'severe aggravation':
    case 'very likely':
      return 'bad';
    case 'mild aggravation':
    case 'uncommon':
      return 'orange';
    case 'rare':
      return 'grey';
    default:
      return tone;
  }
}

function gradeStyle(value: string, context = '') {
  const beneficial = /strength|benefit|efficacy|effectiveness|potency/i.test(context);
  const risk = /danger|severity|risk|harm/i.test(context);
  const grade = value.trim().toLowerCase();
  let tone = wikiTone(value);
  if (beneficial && grade === 'high') tone = 'good';
  if (beneficial && grade === 'low') tone = 'grey';
  if (risk && grade === 'mild') tone = 'good';
  if (risk && grade === 'strong') tone = 'bad';
  return tone ? { color: 'var(--color-' + tone + ')' } : undefined;
}

export function groupWikiLinks(items: Link[], categories?: Map<string, string>) {
  const groups = new Map<string, Link[]>();
  const singles: Link[] = [];
  if (items.length <= 8 || !categories) return { singles: items, groups };
  const label = (item: Link) => item.id && categories.get(item.id);
  for (const item of items) {
    const category = label(item);
    if (!category) continue;
    const bucket = groups.get(category);
    if (bucket) bucket.push(item);
    else groups.set(category, [item]);
  }
  for (const [category, group] of groups) {
    if (group.length < 5) groups.delete(category);
  }
  for (const item of items) {
    if (!groups.has(label(item) || '')) singles.push(item);
  }
  if (singles.length > 12) {
    groups.set('More entries', singles.splice(8));
  }
  return { singles, groups };
}

function LinkRow(props: { block: { t: string; items: Link[] }; ctx: Ctx }) {
  const { block, ctx } = props;
  const { singles, groups } = groupWikiLinks(block.items, ctx.categories);
  const chip = (item: Link, i: number) => {
    const live = !!item.id && ctx.titles.has(item.id);
    const level = wikiTone(item.note, item.tone);
    const tone = level ? ` StationWiki__chip--${level}` : '';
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
  };
  const strength = block.t.match(/\(([^()]+)\)$/)?.[1];
  const tone = strength
    ? wikiTone(strength, block.items[0]?.tone)
    : wikiTone(block.t);
  return (
    <>
      <div
        className="StationWiki__rowLabel"
        style={tone ? { color: 'var(--color-' + tone + ')' } : undefined}
      >
        <Inline text={block.t} ctx={ctx} />
      </div>
      <div className="StationWiki__rowItems">
        {singles.map(chip)}
        {Array.from(groups, ([category, links]) => (
          <details key={[ctx.current, block.t, category].join(':')}>
            <summary className="StationWiki__group">
              {category} ({links.length})
            </summary>
            <div className="StationWiki__rowItems">{links.map(chip)}</div>
          </details>
        ))}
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
          label: <span style={gradeStyle(tab.name, 'severity')}>{tab.name}</span>,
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
            <td style={gradeStyle(text, label)}>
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
          <p
            key={i}
            className="StationWiki__p"
            style={{ whiteSpace: 'pre-line' }}
          >
            <Inline text={block.t} ctx={ctx} />
          </p>,
        );
        break;
      case 'sp':
        out.push(
          <div key={i} className="StationWiki__sp" style={{ height: '1em' }} />,
        );
        break;
      case 'hr':
        out.push(<hr key={i} className="StationWiki__hr" />);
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
            <span className="StationWiki__calloutLabel">{callout.label}</span>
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
        const content = (
          <List key={i} className="StationWiki__list">
            {block.items.map((item, j) => (
              <li key={j}>
                <Inline text={item} ctx={ctx} />
              </li>
            ))}
          </List>
        );
        out.push(
          block.items.length > 12 ? (
            <details key={props.articleId + ':' + i}>
              <summary className="StationWiki__group">
                Show list ({block.items.length})
              </summary>
              {content}
            </details>
          ) : (
            content
          ),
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
                      <td key={c} style={gradeStyle(cell, block.head[c])}>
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

/** A folder key as a path: "Medical/Drugs" -> "/Medical/Drugs". */
export function shellPath(key: string): string {
  return `/${key}`;
}

/** The path above the page: each part opens that folder. */
function Breadcrumb(props: {
  path: string;
  openSection: (key: string) => void;
}) {
  const parts = props.path.split('/').filter(Boolean);
  return (
    <Box className="StationWiki__path" nowrap>
      <Button
        compact
        color="transparent"
        className="StationWiki__crumb"
        onClick={() => props.openSection('')}
      >
        /
      </Button>
      {parts.map((part, i) => {
        const key = parts.slice(0, i + 1).join('/');
        return (
          <Fragment key={key}>
            {i > 0 ? '/' : null}
            <Button
              compact
              color="transparent"
              className="StationWiki__crumb"
              onClick={() => props.openSection(key)}
            >
              {part}
            </Button>
          </Fragment>
        );
      })}
    </Box>
  );
}

/** One listing row: a folder ("Name/", with its file count) or a file (with its summary). */
function ListRow(props: {
  folder?: boolean;
  name: string;
  note?: string | null;
  current?: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      fluid
      color="transparent"
      selected={props.current}
      className="StationWiki__row"
      onClick={props.onClick}
    >
      <span
        className={
          props.folder
            ? 'StationWiki__name StationWiki__name--folder'
            : 'StationWiki__name'
        }
      >
        {props.name}
      </span>
      {props.note ? (
        <span className="StationWiki__note">{props.note}</span>
      ) : null}
    </Button>
  );
}

/** How many file rows a folder shows before "show all". */
const LISTING_FILES = 60;

/** A folder's contents: `..`, its subfolders, then its files. */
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
      {props.withUp && node.key !== '' ? (
        <ListRow
          folder
          name="../"
          onClick={() => props.openSection(parentKey(node.key))}
        />
      ) : null}
      {children.map((child) => (
        <ListRow
          key={child.key}
          folder
          name={`${child.name}/`}
          note={`${child.count} file${child.count === 1 ? '' : 's'}`}
          onClick={() => props.openSection(child.key)}
        />
      ))}
      {shown.map((row) => (
        <ListRow
          key={row[0]}
          name={row[1]}
          note={row[3] ? plainText(row[3], ctx.titles) : null}
          current={row[0] === ctx.current}
          onClick={() => ctx.go(row[0])}
        />
      ))}
      {shown.length < articles.length ? (
        <Button
          fluid
          color="transparent"
          className="StationWiki__row"
          onClick={() => setAll(true)}
        >
          Show all {articles.length} files
        </Button>
      ) : null}
    </div>
  );
}

/** A folder: its README, then what is in it. */
function FolderView(props: {
  node: Node;
  readme?: Block[] | string;
  ctx: Ctx;
  openSection: (key: string) => void;
}) {
  const { node, readme } = props;
  return (
    <>
      <div className="StationWiki__readme">
        {Array.isArray(readme) && readme.length ? (
          <Blocks
            blocks={readme}
            ctx={props.ctx}
            articleId={`readme:${node.key}`}
          />
        ) : typeof readme === 'string' && readme ? (
          <Inline text={readme} ctx={props.ctx} />
        ) : (
          <i>No README in this folder.</i>
        )}
      </div>
      <div className="StationWiki__dock">
        <Listing
          node={node}
          ctx={props.ctx}
          openSection={props.openSection}
          withUp
        />
      </div>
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
        No file matches "{query.trim()}".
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
          <Button
            fluid
            color="transparent"
            key={row[0]}
            selected={i === cursor}
            className="StationWiki__result"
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
          </Button>
        );
      })}
    </>
  );
}

/** The window's content, from the data and an `act`, so it renders without a backend. */
export const StationWikiContent = (props: {
  data: Data;
  act: (action: string, payload?: object) => void;
  /** The folder to open on (null: the page the data names). */
  initialSection?: string | null;
  /** Told where the reader is whenever it changes: a folder (section, "" the root) or an article (id). */
  onLocation?: (where: { section: string | null; id: string }) => void;
}) => {
  const { act, data } = props;
  const index = data.index || [];
  const readmes = data.readmes || {};
  const readmeOf = data.readme_of || {};
  const article = data.article;
  const tree = useMemo(
    () => buildTree(index, data.empty_folders),
    [index, data.empty_folders],
  );
  // Every linkable id: the listed files, and the articles that became a folder's README (a link to one opens the folder).
  const categories = useMemo(() => {
    const map = new Map<string, string>();
    for (const [id, , path] of index) {
      const category = path?.split('/').pop();
      if (category) {
        map.set(
          id,
          /^(alcoholic )?drinks$/i.test(category) ? 'Assorted drinks' : category,
        );
      }
    }
    return map;
  }, [index]);
  const titles = useMemo(() => {
    const map = new Map(
      index.map((row) => [row[0], row[1]] as [string, string]),
    );
    for (const [id, folder] of Object.entries(data.readme_of || {})) {
      if (!map.has(id)) map.set(id, folder.split('/').pop() || 'Home');
    }
    return map;
  }, [index, data.readme_of]);
  const folders = useMemo(() => folderKeys(tree), [tree]);
  const [query, setQuery] = useState('');
  const [cursor, setCursor] = useState(0);
  /** Visited pages, oldest first; "" is the home (the root folder). */
  const [history, setHistory] = useState<string[]>([]);
  const [pos, setPos] = useState(-1);
  /** A folder shown instead of the article ("" is the root; null: the article). */
  const [section, setSection] = useState<string | null>(
    props.initialSection ?? null,
  );
  const pending = useRef<string | null>(null);
  const scroller = useRef<HTMLDivElement>(null);

  const requested = data.requested || '';
  // The server's article is the reader's: a page opened from outside joins the history.
  useEffect(() => {
    if (!requested) return;
    // An article that is a folder's README is read as that folder.
    if (readmeOf[requested] !== undefined) {
      pending.current = null;
      setSection(readmeOf[requested]);
      return;
    }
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
    const folder = folderTarget(id);
    if (folder !== null) {
      openSection(folder);
      return;
    }
    if (readmeOf[id] !== undefined) {
      openSection(readmeOf[id]);
      return;
    }
    if (id === requested) {
      setSection(null);
      setQuery('');
      return;
    }
    const next = [...history.slice(0, pos + 1), id];
    visit(id, next.length - 1, next);
  };
  const canBack = section !== null ? !!article : pos > 0 || !!article;
  const back = () => {
    if (section !== null) setSection(null);
    else if (pos > 0) visit(history[pos - 1], pos - 1, history);
    else openSection('');
  };
  const forward = () =>
    pos < history.length - 1 && visit(history[pos + 1], pos + 1, history);
  const openSection = (key: string) => {
    setSection(key);
    setQuery('');
  };
  const ctx: Ctx = { categories, titles, go, folders, current: requested };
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

  // The home is the root folder: no article requested, no folder picked.
  const homeShown = section === null && !article && !requested;
  const sectionKey = section !== null ? section : homeShown ? '' : null;
  const sectionNode = sectionKey !== null ? findNode(tree, sectionKey) : null;
  /** The folder an article is filed in: its listing docks under the article as a folder's does under its README. */
  const articleNode =
    article && !sectionNode
      ? findNode(tree, article.path || 'Uncategorised')
      : null;
  const factsAt = article && !sectionNode ? infoboxFacts(article) : -1;
  const hasInfobox =
    !!article && !sectionNode && (!!article.swatch || factsAt >= 0);
  const bodyBlocks =
    article && factsAt >= 0
      ? article.blocks.filter((_, i) => i !== factsAt)
      : (article?.blocks ?? []);
  const here = sectionNode ? sectionNode.key : (article?.path ?? '');
  const searching = !!query.trim();
  const atHome = !!sectionNode && sectionNode.key === '';
  useEffect(() => {
    props.onLocation?.({ section: sectionKey, id: requested });
  }, [sectionKey, requested]);
  const title = searching
    ? 'Search'
    : sectionNode
      ? atHome
        ? 'Station Wiki'
        : `${shellPath(sectionNode.key)}/`
      : (article?.title ?? 'Not found');

  return (
    <Stack vertical fill>
      <Stack.Item>
        <Section className="StationWiki__bar">
          <Stack align="center">
            <Stack.Item>
              <Button
                icon="arrow-left"
                disabled={!canBack}
                onClick={back}
                tooltip="Back"
              />
              <Button
                icon="arrow-right"
                disabled={pos >= history.length - 1}
                onClick={forward}
                tooltip="Forward"
              />
              <Button
                selected={atHome && !searching}
                onClick={() => openSection('')}
                tooltip="Home: the root folder"
              >
                Home
              </Button>
            </Stack.Item>
            <Stack.Item grow basis={0} minWidth={0}>
              <Breadcrumb path={here} openSection={openSection} />
            </Stack.Item>
            <Stack.Item
              basis="30%"
              minWidth="9em"
              onKeyDown={onSearchKey}
            >
              <Input
                fluid
                placeholder="Search every file..."
                value={query}
                onChange={setQuery}
                onEnter={() => {
                  const row = results[cursor];
                  if (row) go(row[0]);
                }}
                onEscape={() => setQuery('')}
              />
            </Stack.Item>
          </Stack>
        </Section>
      </Stack.Item>
      <Stack.Item grow basis={0} minHeight={0}>
        <Section
          fill
          scrollable
          ref={scroller}
          title={title}
          buttons={
            sectionNode && !searching ? (
              <Box color="label">
                {sectionNode.count} file
                {sectionNode.count === 1 ? '' : 's'}
              </Box>
            ) : undefined
          }
        >
          <div
            className={
              !searching
                ? 'StationWiki__body StationWiki__body--docked'
                : 'StationWiki__body'
            }
          >
            {searching ? (
              <SearchResults
                results={results}
                query={query}
                cursor={cursor}
                ctx={ctx}
              />
            ) : sectionNode ? (
              <FolderView
                node={sectionNode}
                readme={readmes[sectionNode.key]}
                ctx={ctx}
                openSection={openSection}
              />
            ) : article ? (
              <>
                <div className="StationWiki__page">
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
                </div>
                {articleNode ? (
                  <div className="StationWiki__dock">
                    <Listing
                      node={articleNode}
                      ctx={ctx}
                      openSection={openSection}
                      withUp
                    />
                  </div>
                ) : null}
              </>
            ) : (
              <div className="StationWiki__callout StationWiki__callout--danger">
                <span className="StationWiki__calloutLabel">DANGER</span>
                <div>
                  No such file: "{requested}".{' '}
                  <Button compact onClick={() => openSection('')}>
                    Home
                  </Button>
                </div>
              </div>
            )}
          </div>
        </Section>
      </Stack.Item>
    </Stack>
  );
};

export const StationWiki = () => {
  const { act, data } = useBackend<Data>();
  return (
    <Window
      width={1200}
      height={840}
      sizing="persistent"
      title="Station Wiki"
      hideStatus
    >
      <Window.Content>
        <StationWikiContent data={data} act={act} />
      </Window.Content>
    </Window>
  );
};
