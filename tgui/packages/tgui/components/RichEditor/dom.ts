/**
 * The editor's surface: markup to a contenteditable DOM and back. Pure DOM code (no React, no selection), so it is tested under happy-dom.
 *
 * The DOM is only ever the editing view. Every block element carries the source it was read from (data-raw), the canonical form that
 * source had (data-sig) and the blank lines after it (data-after); reading the DOM back gives a block's source again while its
 * content still has that canonical form, so an untouched block never changes (blocks.ts). Whatever the browser makes of typing,
 * pasting and Enter is normalised on the way back: only a small set of tags and styles is understood, everything else is read as its text.
 */

import {
  type Block,
  type BlockBody,
  canonBlock,
  type Doc,
  defaultAfter,
  parseDoc,
  serializeDoc,
  TONES,
  type Tone,
} from './blocks';
import {
  type Dialect,
  dialectFormats,
  type Fmt,
  type InlineNode,
  parseInline,
  type Run,
  runsToString,
  serializeInline,
} from './inline';

export type EditMode = {
  tier: 'basic' | 'advanced';
  multiline: boolean;
  dialect: Dialect;
  /** Article titles by id: what a link without a label shows. */
  titles?: Map<string, string>;
};

const BREAK = '\u0001';
const FMT_TAG: Record<Fmt, string> = { b: 'b', i: 'i', u: 'u', s: 's' };

// ---- inline: nodes to DOM ----

function appendInline(parent: Node, nodes: InlineNode[], mode: EditMode) {
  const doc = parent.ownerDocument as Document;
  for (const n of nodes) {
    if (n.t === 'text') {
      parent.appendChild(doc.createTextNode(n.s));
    } else if (n.t === 'fmt') {
      const e = doc.createElement(FMT_TAG[n.f]);
      appendInline(e, n.c, mode);
      parent.appendChild(e);
    } else {
      const a = doc.createElement('a');
      a.className = 'RichEditor__link';
      a.setAttribute('data-id', n.id);
      if (n.label !== null) a.setAttribute('data-label', n.label);
      a.setAttribute('contenteditable', 'false');
      const title = mode.titles?.get(n.id);
      if (mode.titles && !title) a.classList.add('RichEditor__link--dead');
      a.textContent = n.label ?? title ?? n.id;
      parent.appendChild(a);
    }
  }
}

function fillInline(el: Element, text: string, mode: EditMode) {
  appendInline(el, parseInline(text, mode.dialect), mode);
  if (!el.firstChild)
    el.appendChild((el.ownerDocument as Document).createElement('br'));
}

/** The form a string has after one trip through the editor: what a block's signature is made of. */
export function normInline(text: string, d: Dialect): string {
  return serializeInline(parseInline(text, d), d);
}

// ---- inline: DOM to runs ----

const BLOCKISH = new Set([
  'DIV',
  'P',
  'H1',
  'H2',
  'H3',
  'H4',
  'H5',
  'H6',
  'UL',
  'OL',
  'LI',
  'BLOCKQUOTE',
  'TABLE',
  'TR',
  'TD',
  'TH',
  'HR',
  'PRE',
]);

function formatsOf(el: Element, allowed: Fmt[]): Fmt[] {
  const found: Fmt[] = [];
  const tag = el.tagName;
  if (tag === 'B' || tag === 'STRONG') found.push('b');
  if (tag === 'I' || tag === 'EM') found.push('i');
  if (tag === 'U' || tag === 'INS') found.push('u');
  if (tag === 'S' || tag === 'STRIKE' || tag === 'DEL') found.push('s');
  const style = (el as HTMLElement).style;
  if (style) {
    const weight = style.fontWeight;
    if (weight === 'bold' || weight === 'bolder' || Number(weight) >= 600)
      found.push('b');
    if (/^italic$/.test(style.fontStyle)) found.push('i');
    const deco = `${style.textDecorationLine ?? ''} ${style.textDecoration ?? ''}`;
    if (deco.includes('underline')) found.push('u');
    if (deco.includes('line-through')) found.push('s');
  }
  return found.filter((f) => allowed.includes(f));
}

type Lines = { lines: Run[][]; cur: Run[] };

function visit(parent: Node, f: Fmt[], st: Lines, d: Dialect) {
  const allowed = dialectFormats(d);
  const kids = [...parent.childNodes];
  kids.forEach((node, idx) => {
    if (node.nodeType === 3) {
      const text = (node.textContent ?? '')
        .replace(/ /g, ' ')
        .replace(/[​﻿]/g, '');
      if (text) st.cur.push({ text, f });
      return;
    }
    if (node.nodeType !== 1) return;
    const el = node as Element;
    const tag = el.tagName;
    if (tag === 'BR') {
      // A <br> that ends a block only holds the caret open; one in the middle is a line break.
      const last = idx === kids.length - 1;
      if (
        !(
          last &&
          (BLOCKISH.has((parent as Element).tagName ?? '') ||
            (parent as Element).hasAttribute?.('data-root'))
        )
      ) {
        st.lines.push(st.cur);
        st.cur = [];
      }
      return;
    }
    if (tag === 'A' && el.hasAttribute('data-id')) {
      st.cur.push({
        text: '',
        f,
        link: {
          id: el.getAttribute('data-id') as string,
          label: el.hasAttribute('data-label')
            ? (el.getAttribute('data-label') as string)
            : null,
        },
      });
      return;
    }
    if (tag === 'SCRIPT' || tag === 'STYLE') return;
    const inner = [...new Set([...f, ...formatsOf(el, allowed)])];
    if (BLOCKISH.has(tag)) {
      if (st.cur.length) {
        st.lines.push(st.cur);
        st.cur = [];
      }
      visit(el, inner, st, d);
      st.lines.push(st.cur);
      st.cur = [];
      return;
    }
    visit(el, inner, st, d);
  });
}

/** The lines of text a container holds: a line break or a block boundary ends a line. */
export function readLines(container: Node, d: Dialect): Run[][] {
  const st: Lines = { lines: [], cur: [] };
  visit(container, [], st, d);
  if (st.cur.length) st.lines.push(st.cur);
  return st.lines;
}

const isBlank = (runs: Run[]) => runs.every((r) => !r.link && !r.text.trim());
const lineText = (runs: Run[], d: Dialect) => runsToString(runs, d);

/** One line of inline markup from an element that must not break (a heading, a cell, a list item). */
function readOneLine(el: Node, d: Dialect): string {
  const lines = readLines(el, d).filter((l) => !isBlank(l));
  return lines
    .map((l) => lineText(l, d))
    .join(' ')
    .trim();
}

// ---- advanced: Doc to DOM ----

function el(
  doc: Document,
  tag: string,
  attrs: Record<string, string> = {},
): HTMLElement {
  const e = doc.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
}

const TONE_LABEL: Record<Tone, string> = {
  info: 'NOTE',
  tip: 'TIP',
  warning: 'WARN',
  danger: 'DANGER',
};

/** The block with every inline string through one editor trip: the canonical form the DOM will give back. */
function normalized(b: BlockBody, d: Dialect): BlockBody {
  const n = (s: string) => normInline(s, d);
  switch (b.k) {
    case 'p':
    case 'h':
      return { ...b, t: n(b.t) };
    case 'note':
      return { ...b, t: n(b.t) };
    case 'ul':
    case 'ol':
      return { k: b.k, items: b.items.map(n) };
    case 'kv':
      return {
        k: 'kv',
        rows: b.rows.map(([a, c]) => [n(a), n(c)] as [string, string]),
      };
    case 'table':
      return {
        k: 'table',
        head: b.head.map(n),
        rows: b.rows.map((r) => r.map(n)),
      };
    case 'hr':
      return b;
  }
}

function blockElement(doc: Document, b: Block, mode: EditMode): HTMLElement {
  const sig = canonBlock(normalized(b, mode.dialect));
  const meta: Record<string, string> = { 'data-k': b.k, 'data-sig': sig };
  if (b.raw !== undefined && b.sig !== undefined) meta['data-raw'] = b.raw;
  if (b.after !== undefined) meta['data-after'] = b.after;
  switch (b.k) {
    case 'p': {
      const e = el(doc, 'p', meta);
      fillInline(e, b.t, mode);
      return e;
    }
    case 'h': {
      const e = el(doc, 'h3', meta);
      fillInline(e, b.t, mode);
      return e;
    }
    case 'note': {
      const e = el(doc, 'blockquote', {
        ...meta,
        'data-tone': b.tone,
        'data-label': TONE_LABEL[b.tone],
      });
      fillInline(e, b.t, mode);
      return e;
    }
    case 'ul':
    case 'ol': {
      const e = el(doc, b.k, meta);
      for (const item of b.items) {
        const li = el(doc, 'li');
        fillInline(li, item, mode);
        e.appendChild(li);
      }
      return e;
    }
    case 'kv': {
      const e = el(doc, 'table', meta);
      const body = el(doc, 'tbody');
      for (const [label, text] of b.rows) {
        const tr = el(doc, 'tr');
        const th = el(doc, 'th');
        fillInline(th, label, mode);
        const td = el(doc, 'td');
        fillInline(td, text, mode);
        tr.append(th, td);
        body.appendChild(tr);
      }
      e.appendChild(body);
      return e;
    }
    case 'table': {
      const e = el(doc, 'table', meta);
      const head = el(doc, 'thead');
      const hr = el(doc, 'tr');
      for (const cell of b.head) {
        const th = el(doc, 'th');
        fillInline(th, cell, mode);
        hr.appendChild(th);
      }
      head.appendChild(hr);
      const body = el(doc, 'tbody');
      for (const row of b.rows) {
        const tr = el(doc, 'tr');
        for (const cell of row) {
          const td = el(doc, 'td');
          fillInline(td, cell, mode);
          tr.appendChild(td);
        }
        body.appendChild(tr);
      }
      e.append(head, body);
      return e;
    }
    case 'hr':
      return el(doc, 'hr', { ...meta, contenteditable: 'false' });
  }
}

/** An empty paragraph the caret can rest in: after a block that has no room below it, or in an empty document. Never written out. */
function pad(doc: Document): HTMLElement {
  const p = el(doc, 'p', { 'data-k': 'p', 'data-pad': '1' });
  p.appendChild(doc.createElement('br'));
  return p;
}

export function renderDoc(root: HTMLElement, docModel: Doc, mode: EditMode) {
  const doc = root.ownerDocument;
  root.replaceChildren();
  root.setAttribute('data-lead', docModel.lead);
  for (const b of docModel.blocks) root.appendChild(blockElement(doc, b, mode));
  const last = docModel.blocks[docModel.blocks.length - 1];
  if (!last || last.k !== 'p') root.appendChild(pad(doc));
}

// ---- advanced: DOM to Doc ----

function withMeta(body: BlockBody, source: Element): Block {
  const block: Block = body;
  const raw = source.getAttribute('data-raw');
  const sig = source.getAttribute('data-sig');
  if (raw !== null && sig !== null && sig === canonBlock(body)) {
    block.raw = raw;
    block.sig = sig;
  }
  const after = source.getAttribute('data-after');
  if (after !== null) block.after = after;
  return block;
}

function readTone(e: Element): Tone {
  const t = e.getAttribute('data-tone') as Tone | null;
  return t && TONES.includes(t) ? t : 'info';
}

function cellsOf(row: Element, d: Dialect): string[] {
  return [...row.children]
    .filter((c) => c.tagName === 'TD' || c.tagName === 'TH')
    .map((c) => readOneLine(c, d));
}

function readTable(e: Element, d: Dialect): BlockBody | null {
  const rows = [...e.querySelectorAll('tr')];
  if (!rows.length) return null;
  const kind = e.getAttribute('data-k');
  if (kind === 'kv') {
    return {
      k: 'kv',
      rows: rows.map((r) => {
        const cells = cellsOf(r, d);
        return [cells[0] ?? '', cells.slice(1).join(' ')] as [string, string];
      }),
    };
  }
  const width = Math.max(...rows.map((r) => cellsOf(r, d).length));
  const fix = (cells: string[]) => [
    ...cells,
    ...Array(Math.max(0, width - cells.length)).fill(''),
  ];
  const all = rows.map((r) => fix(cellsOf(r, d)));
  return { k: 'table', head: all[0], rows: all.slice(1) };
}

const HEADING = /^H[1-6]$/;
const STRUCTURE = new Set([
  'P',
  'DIV',
  'H1',
  'H2',
  'H3',
  'H4',
  'H5',
  'H6',
  'UL',
  'OL',
  'BLOCKQUOTE',
  'TABLE',
  'HR',
]);

/** The blocks the DOM now holds, as a document. */
export function readDoc(root: HTMLElement, d: Dialect): Doc {
  const blocks: Block[] = [];
  let pending: Node[] = [];
  const add = (b: Block | null) => {
    if (b) blocks.push(b);
  };
  const paragraphs = (container: Node, meta?: Element) => {
    const lines = readLines(container, d).filter((l) => !isBlank(l));
    lines.forEach((l, i) => {
      const body: BlockBody = { k: 'p', t: lineText(l, d).trim() };
      add(meta && i === 0 ? withMeta(body, meta) : body);
    });
  };
  const flush = () => {
    if (!pending.length) return;
    const holder = root.ownerDocument.createElement('div');
    for (const n of pending) holder.appendChild(n.cloneNode(true));
    pending = [];
    paragraphs(holder);
  };
  const handle = (e: Element) => {
    const tag = e.tagName;
    const k = e.getAttribute('data-k');
    if (tag === 'HR' || k === 'hr') return add(withMeta({ k: 'hr' }, e));
    if (k === 'h' || HEADING.test(tag)) {
      const t = readOneLine(e, d);
      return t ? add(withMeta({ k: 'h', t }, e)) : undefined;
    }
    if (tag === 'UL' || tag === 'OL') {
      const items: string[] = [];
      for (const li of e.querySelectorAll('li')) {
        // A nested list's items are listed after their parent's text, flat.
        const clone = li.cloneNode(true) as Element;
        for (const nested of clone.querySelectorAll('ul, ol')) nested.remove();
        const t = readOneLine(clone, d);
        if (t) items.push(t);
      }
      return items.length
        ? add(withMeta({ k: tag === 'UL' ? 'ul' : 'ol', items }, e))
        : undefined;
    }
    if (tag === 'BLOCKQUOTE' || k === 'note') {
      const t = readOneLine(e, d);
      return t
        ? add(withMeta({ k: 'note', t, tone: readTone(e) }, e))
        : undefined;
    }
    if (tag === 'TABLE') {
      const body = readTable(e, d);
      return body ? add(withMeta(body, e)) : undefined;
    }
    // A paragraph, or a wrapper the browser made around blocks.
    if ([...e.children].some((c) => STRUCTURE.has(c.tagName))) {
      for (const c of [...e.childNodes]) {
        if (
          c.nodeType === 1 &&
          (STRUCTURE.has((c as Element).tagName) ||
            (c as Element).hasAttribute('data-k'))
        ) {
          flush();
          handle(c as Element);
        } else pending.push(c);
      }
      return flush();
    }
    paragraphs(e, k === 'p' || tag === 'P' ? e : undefined);
  };
  for (const node of [...root.childNodes]) {
    if (
      node.nodeType === 1 &&
      (BLOCKISH.has((node as Element).tagName) ||
        (node as Element).hasAttribute('data-k'))
    ) {
      flush();
      handle(node as Element);
    } else if (node.nodeType === 1 && (node as Element).tagName === 'BR') {
      flush();
    } else pending.push(node);
  }
  flush();
  return { lead: root.getAttribute('data-lead') ?? '', blocks };
}

// ---- block operations ----

export type BlockOp =
  | { type: 'plain' }
  | { type: 'heading' }
  | { type: 'list'; k: 'ul' | 'ol' }
  | { type: 'note'; tone: Tone }
  | { type: 'table' }
  | { type: 'facts' }
  | { type: 'rule' };

const textOf = (b: BlockBody): string => {
  switch (b.k) {
    case 'p':
    case 'h':
    case 'note':
      return b.t;
    case 'ul':
    case 'ol':
      return b.items.join(' ');
    case 'kv':
      return b.rows.map((r) => r.join(' ')).join(' ');
    case 'table':
      return [b.head, ...b.rows].flat().join(' ');
    case 'hr':
      return '';
  }
};

/** Applies a block operation to the block at `index` (null: the end of the document). Returns the new document and the block the caret goes to. */
export function applyBlockOp(
  docModel: Doc,
  index: number | null,
  op: BlockOp,
): { doc: Doc; caret: number } {
  const blocks = [...docModel.blocks];
  const at = index === null || index >= blocks.length ? -1 : index;
  const cur = at >= 0 ? blocks[at] : null;
  const t = cur ? textOf(cur) : '';
  const strip = (b: BlockBody): Block => ({ ...b });
  let made: Block[];
  let replace = true;
  switch (op.type) {
    case 'plain':
      made =
        cur && (cur.k === 'ul' || cur.k === 'ol')
          ? cur.items.map((i) => strip({ k: 'p', t: i }))
          : [strip({ k: 'p', t })];
      break;
    case 'heading':
      made = [strip(cur?.k === 'h' ? { k: 'p', t } : { k: 'h', t })];
      break;
    case 'list':
      if (cur && (cur.k === 'ul' || cur.k === 'ol'))
        made = [
          strip(cur.k === op.k ? { k: 'p', t } : { k: op.k, items: cur.items }),
        ];
      else made = [strip({ k: op.k, items: [t] })];
      if (cur && (cur.k === 'ul' || cur.k === 'ol') && cur.k === op.k)
        made = cur.items.map((i) => strip({ k: 'p', t: i }));
      break;
    case 'note':
      made = [
        strip(
          cur?.k === 'note' && cur.tone === op.tone
            ? { k: 'p', t }
            : { k: 'note', t, tone: op.tone },
        ),
      ];
      break;
    case 'table':
      replace = false;
      made = [
        strip({ k: 'table', head: ['Column 1', 'Column 2'], rows: [['', '']] }),
      ];
      break;
    case 'facts':
      replace = false;
      made = [strip({ k: 'kv', rows: [['Label', '']] })];
      break;
    case 'rule':
      replace = false;
      made = [strip({ k: 'hr' })];
      break;
  }
  if (!replace || !cur) {
    blocks.splice(at < 0 ? blocks.length : at + 1, 0, ...made);
    const caret = at < 0 ? blocks.length - made.length : at + 1;
    return { doc: relink({ lead: docModel.lead, blocks }), caret };
  }
  // The replaced block's own `after` stays with the last block that takes its place.
  const after = cur.after;
  blocks.splice(at, 1, ...made);
  const lastNew = at + made.length - 1;
  if (after !== undefined) blocks[lastNew] = { ...blocks[lastNew], after };
  return { doc: relink({ lead: docModel.lead, blocks }), caret: at };
}

/** New blocks get the separator rule for their neighbours (an edited block keeps its own). */
export function relink(d: Doc): Doc {
  d.blocks.forEach((b, i) => {
    // A block that was last has nothing after it; one that now has a neighbour needs its separator.
    if (i < d.blocks.length - 1 && (b.after === undefined || b.after === ''))
      b.after = defaultAfter(b, d.blocks[i + 1]);
  });
  return d;
}

export type TablePos = { block: number; row: number; col: number };

/** Which block, row and column of the editor's DOM holds `node`. */
export function tablePosition(
  root: HTMLElement,
  node: Node | null,
): TablePos | null {
  let cell: Element | null =
    node && node.nodeType === 1
      ? (node as Element)
      : (node?.parentElement ?? null);
  while (
    cell &&
    cell !== root &&
    cell.tagName !== 'TD' &&
    cell.tagName !== 'TH'
  )
    cell = cell.parentElement;
  if (!cell || cell === root) return null;
  const row = cell.parentElement as HTMLTableRowElement;
  const table = row.closest('table') as Element;
  const rows = [...table.querySelectorAll('tr')];
  return {
    block: [...root.children].indexOf(table),
    row: rows.indexOf(row),
    col: [...row.children].indexOf(cell),
  };
}

export type TableOp =
  | 'row-below'
  | 'col-right'
  | 'row-delete'
  | 'col-delete'
  | 'table-delete';

export function applyTableOp(docModel: Doc, pos: TablePos, op: TableOp): Doc {
  const blocks = [...docModel.blocks];
  const b = blocks[pos.block];
  if (!b) return docModel;
  if (op === 'table-delete') {
    blocks.splice(pos.block, 1);
    return relink({ lead: docModel.lead, blocks });
  }
  if (b.k === 'table') {
    const grid = [b.head, ...b.rows].map((r) => [...r]);
    if (op === 'row-below')
      grid.splice(
        pos.row + 1,
        0,
        grid[0].map(() => ''),
      );
    if (op === 'row-delete' && grid.length > 1 && pos.row > 0)
      grid.splice(pos.row, 1);
    if (op === 'col-right')
      for (const [i, r] of grid.entries()) {
        r.splice(pos.col + 1, 0, i === 0 ? `Column ${r.length + 1}` : '');
      }
    if (op === 'col-delete' && grid[0].length > 1)
      for (const r of grid) r.splice(pos.col, 1);
    blocks[pos.block] = {
      k: 'table',
      head: grid[0],
      rows: grid.slice(1),
      after: b.after,
    };
  } else if (b.k === 'kv') {
    const rows = b.rows.map((r) => [...r] as [string, string]);
    if (op === 'row-below') rows.splice(pos.row + 1, 0, ['Label', '']);
    if (op === 'row-delete' && rows.length > 1) rows.splice(pos.row, 1);
    blocks[pos.block] = { k: 'kv', rows, after: b.after };
  }
  return relink({ lead: docModel.lead, blocks });
}

// ---- typed markup ----

const ATOM = '\u0000';
const runsSignature = (runs: Run[]) =>
  runs.map((r) => (r.link ? ATOM : r.text)).join('');
const nodesSignature = (nodes: InlineNode[]): string =>
  nodes
    .map((n) =>
      n.t === 'text' ? n.s : n.t === 'link' ? ATOM : nodesSignature(n.c),
    )
    .join('');

/**
 * True when some line of the editing view holds markup that reads as formatting or a link but is only text there (a pair of markers or a
 * [[link]] has just been typed or pasted). The view is then filled again from its markup, which draws it as it reads.
 */
export function hasLiteralMarkup(root: HTMLElement, d: Dialect): boolean {
  return readLines(root, d).some((line) => {
    if (!line.length) return false;
    const markup = runsToString(line, d);
    return runsSignature(line) !== nodesSignature(parseInline(markup, d));
  });
}

// ---- both tiers: markup <-> DOM ----

/** Fills `root` with the editing view of `markup`. */
export function renderMarkup(
  root: HTMLElement,
  markup: string,
  mode: EditMode,
) {
  const doc = root.ownerDocument;
  root.setAttribute('data-root', '1');
  if (mode.tier === 'advanced') {
    renderDoc(root, parseDoc(markup), mode);
    return;
  }
  root.replaceChildren();
  const d = mode.dialect;
  const lines = mode.multiline
    ? markup.replace(/\r\n?/g, '\n').split('\n')
    : [markup.replace(/\s*[\r\n]+\s*/g, ' ')];
  if (!mode.multiline) {
    const text = lines[0];
    root.setAttribute('data-raw', text);
    root.setAttribute('data-sig', normInline(text, d));
    appendInline(root, parseInline(text, d), mode);
    return;
  }
  for (const line of lines) {
    const row = el(doc, 'div', {
      'data-raw': line,
      'data-sig': normInline(line, d),
    });
    fillInline(row, line, mode);
    root.appendChild(row);
  }
}

/** The markup the editing view holds now. */
export function readMarkup(root: HTMLElement, mode: EditMode): string {
  const d = mode.dialect;
  if (mode.tier === 'advanced') return serializeDoc(readDoc(root, d));
  const keep = (e: Element, now: string) =>
    e.getAttribute('data-sig') === now && e.hasAttribute('data-raw')
      ? (e.getAttribute('data-raw') as string)
      : now;
  if (!mode.multiline) {
    const text = readLines(root, d)
      .map((l) => lineText(l, d))
      .join(' ');
    return keep(root, text);
  }
  const out: string[] = [];
  const rows = [...root.childNodes];
  if (
    rows.length &&
    rows.every((r) => r.nodeType === 1 && (r as Element).tagName === 'DIV')
  ) {
    for (const r of rows as Element[]) {
      const lines = readLines(r, d);
      if (!lines.length) out.push('');
      for (const [i, l] of lines.entries()) {
        out.push(
          i === 0 && lines.length === 1
            ? keep(r, lineText(l, d))
            : lineText(l, d),
        );
      }
    }
  } else {
    for (const l of readLines(root, d)) out.push(lineText(l, d));
  }
  return out.join('\n');
}
