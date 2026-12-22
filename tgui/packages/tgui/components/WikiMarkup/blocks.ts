/**
 * Block markup: the line-based language of wiki.dm's header (wiki_markup_blocks), as an editable document.
 *
 *   a blank line ends a paragraph; each extra blank line adds a blank line of space; the lines of one paragraph keep their line breaks
 *   ## heading                    - bullet                 1. numbered step
 *   > note                        > [!tip|warning|danger|info] callout
 *   : Label | text                a fact row (neighbouring rows are one fact table)
 *   | a | b |  then  |---|---|    a table (the separator line makes the row above it the header)
 *   ---                           a horizontal rule
 *
 * `## `, `- `, `> `, `1. ` are what wiki_markup_blocks() parses today. The callout tones, fact rows, tables and the rule are additions
 * that need the DM parser (code/content/wiki/wiki.dm) and the window to learn them; the inline additions are in inline.ts.
 *
 * A document keeps the exact source of every block (`raw`) and the blank lines after it (`after`). A block that has not been edited
 * is written back as it was read, so saving a page changes only what its author changed; an edited block is written in the
 * canonical form below. Markup this grammar does not know is read as paragraph text and kept as text.
 */

export type Tone = 'info' | 'tip' | 'warning' | 'danger';
export const TONES: Tone[] = ['info', 'tip', 'warning', 'danger'];
/** wiki.dm's note tone for each callout (the plain note is "label"). */
export const TONE_VALUE: Record<Tone, string> = {
  info: 'label',
  tip: 'good',
  warning: 'average',
  danger: 'bad',
};

export type BlockBody =
  | { k: 'p'; t: string }
  | { k: 'h'; t: string }
  | { k: 'ul' | 'ol'; items: string[] }
  | { k: 'note'; t: string; tone: Tone }
  | { k: 'kv'; rows: [string, string][] }
  | { k: 'table'; head: string[]; rows: string[][] }
  | { k: 'hr' };

export type Block = BlockBody & {
  /** The block's source as read, and the canonical form it had then: the source is written back while the block still has that form. */
  raw?: string;
  sig?: string;
  /** What followed the block in the source (its line break and any blank lines). */
  after?: string;
};

export type Doc = {
  /** Blank lines before the first block (or the whole text when it has no block). */
  lead: string;
  blocks: Block[];
};

const NUMBERED = /^\d+[.)]\s+/;
const TONE_TAG = /^\[!(tip|warning|danger|info)\]\s*/;
const SEPARATOR_CELL = /^:?-{2,}:?$/;

type Kind = 'h' | 'ul' | 'ol' | 'note' | 'kv' | 'tr' | 'hr' | null;

function kindOf(line: string): Kind {
  if (line.startsWith('## ')) return 'h';
  if (line.startsWith('- ')) return 'ul';
  if (line.startsWith('> ')) return 'note';
  if (NUMBERED.test(line)) return 'ol';
  if (line === '---') return 'hr';
  if (line.startsWith(': ')) return 'kv';
  if (line.startsWith('|')) return 'tr';
  return null;
}

/** Splits on the `|` that are not inside a [[link|label]]. */
export function splitCells(text: string): string[] {
  const cells: string[] = [];
  let cur = '';
  let depth = 0;
  for (let i = 0; i < text.length; i++) {
    if (text.startsWith('[[', i)) {
      depth += 1;
      cur += '[[';
      i += 1;
    } else if (text.startsWith(']]', i) && depth > 0) {
      depth -= 1;
      cur += ']]';
      i += 1;
    } else if (text[i] === '|' && depth === 0) {
      cells.push(cur);
      cur = '';
    } else cur += text[i];
  }
  cells.push(cur);
  return cells;
}

export function tableCells(line: string): string[] {
  let body = line.trim();
  if (body.startsWith('|')) body = body.slice(1);
  const cells = splitCells(body);
  if (cells.length > 1 && cells[cells.length - 1].trim() === '') cells.pop();
  return cells.map((c) => c.trim());
}

const isSeparator = (line: string) => {
  const cells = tableCells(line);
  return cells.length > 0 && cells.every((c) => SEPARATOR_CELL.test(c));
};

export function parseDoc(markup: string): Doc {
  const lines = markup.replace(/\r\n?/g, '\n').split('\n');
  const n = lines.length;
  const trimmed = lines.map((l) => l.trim());
  const kinds: Kind[] = trimmed.map((l) => (l ? kindOf(l) : null));
  // A run of `|` lines is a table only when its second line is a separator; otherwise it is text.
  for (let i = 0; i < n; ) {
    if (kinds[i] !== 'tr') {
      i += 1;
      continue;
    }
    let j = i;
    while (j < n && kinds[j] === 'tr') j += 1;
    if (j - i < 2 || !isSeparator(trimmed[i + 1]))
      for (let k = i; k < j; k++) kinds[k] = null;
    i = j;
  }

  type Span = { block: Block; from: number; to: number };
  const spans: Span[] = [];
  let i = 0;
  while (i < n) {
    if (!trimmed[i]) {
      i += 1;
      continue;
    }
    const kind = kinds[i];
    const from = i;
    let block: BlockBody;
    if (kind === null) {
      const parts: string[] = [];
      while (i < n && trimmed[i] && kinds[i] === null) parts.push(trimmed[i++]);
      block = { k: 'p', t: parts.join('\n') };
    } else if (kind === 'h') {
      block = { k: 'h', t: trimmed[i++].slice(3) };
    } else if (kind === 'hr') {
      i += 1;
      block = { k: 'hr' };
    } else if (kind === 'note') {
      let t = trimmed[i++].slice(2);
      let tone: Tone = 'info';
      const tag = TONE_TAG.exec(t);
      if (tag) {
        tone = tag[1] as Tone;
        t = t.slice(tag[0].length);
      }
      block = { k: 'note', t, tone };
    } else if (kind === 'ul' || kind === 'ol') {
      const items: string[] = [];
      while (i < n && trimmed[i] && kinds[i] === kind) {
        items.push(
          kind === 'ul'
            ? trimmed[i].slice(2)
            : trimmed[i].replace(NUMBERED, ''),
        );
        i += 1;
      }
      block = { k: kind, items };
    } else if (kind === 'kv') {
      const rows: [string, string][] = [];
      while (i < n && trimmed[i] && kinds[i] === 'kv') {
        const cells = splitCells(trimmed[i].slice(2));
        rows.push([cells[0].trim(), cells.slice(1).join('|').trim()]);
        i += 1;
      }
      block = { k: 'kv', rows };
    } else {
      const rows: string[][] = [];
      while (i < n && trimmed[i] && kinds[i] === 'tr')
        rows.push(tableCells(trimmed[i++]));
      block = { k: 'table', head: rows[0], rows: rows.slice(2) };
    }
    spans.push({ block, from, to: i - 1 });
  }

  const doc: Doc = { lead: '', blocks: [] };
  if (!spans.length) {
    doc.lead = markup;
    return doc;
  }
  doc.lead = lines
    .slice(0, spans[0].from)
    .map((l) => `${l}\n`)
    .join('');
  spans.forEach((span, idx) => {
    const next = spans[idx + 1];
    const block = span.block;
    block.raw = lines.slice(span.from, span.to + 1).join('\n');
    block.sig = canonBlock(block);
    block.after = next
      ? `\n${lines
          .slice(span.to + 1, next.from)
          .map((l) => `${l}\n`)
          .join('')}`
      : lines.length > span.to + 1
        ? `\n${lines.slice(span.to + 1).join('\n')}`
        : '';
    doc.blocks.push(block);
  });
  return doc;
}

const flat = (s: string) => s.replace(/\s*\n\s*/g, ' ');

/** The canonical source of a block. */
export function canonBlock(b: BlockBody): string {
  switch (b.k) {
    case 'p':
      return b.t;
    case 'h':
      return `## ${flat(b.t)}`;
    case 'ul':
      return b.items.map((it) => `- ${flat(it)}`).join('\n');
    case 'ol':
      return b.items.map((it, i) => `${i + 1}. ${flat(it)}`).join('\n');
    case 'note':
      return `> ${b.tone === 'info' ? '' : `[!${b.tone}] `}${flat(b.t)}`;
    case 'kv':
      return b.rows
        .map(([label, text]) => `: ${flat(label)} | ${flat(text)}`)
        .join('\n');
    case 'table': {
      const row = (cells: string[]) => `| ${cells.map(flat).join(' | ')} |`;
      return [
        row(b.head),
        row(b.head.map(() => '---')),
        ...b.rows.map(row),
      ].join('\n');
    }
    case 'hr':
      return '---';
  }
}

const REPEATABLE = new Set(['ul', 'ol', 'kv', 'table', 'p']);

/** The blank-line rule for a block with no source of its own: neighbours that would otherwise merge are separated. */
export function defaultAfter(b: Block, next?: Block): string {
  if (!next) return '';
  return b.k === next.k && REPEATABLE.has(b.k) ? '\n\n' : '\n';
}

export function serializeDoc(doc: Doc): string {
  let out = doc.lead;
  doc.blocks.forEach((b, i) => {
    out +=
      b.raw !== undefined && b.sig === canonBlock(b) ? b.raw : canonBlock(b);
    out += b.after ?? defaultAfter(b, doc.blocks[i + 1]);
  });
  return out;
}

/** The block shape StationWiki.tsx renders (wiki_markup_blocks()'s output). */
export type WikiBlock =
  | { k: 'p' | 'h'; t: string }
  | { k: 'note'; t: string; tone: string }
  | { k: 'ul' | 'ol'; items: string[] }
  | { k: 'kv'; rows: [string, string][] }
  | { k: 'table'; head: string[]; rows: string[][] }
  | { k: 'hr' }
  /** One blank line of space: each blank line past the first between two blocks. */
  | { k: 'sp' };

/** wiki_markup_blocks() in TypeScript: the same blocks the game sends for this markup. */
export function wikiBlocks(markup: string): WikiBlock[] {
  const doc = parseDoc(markup);
  const out: WikiBlock[] = [];
  doc.blocks.forEach((b, idx) => {
    // `after` is the block's line break plus the blank lines that follow it: the first blank line only ends the block.
    if (idx > 0) {
      const gap = (doc.blocks[idx - 1].after ?? '').split('\n').length - 2;
      for (let n = 1; n < gap; n++) out.push({ k: 'sp' });
    }
    out.push(blockOf(b));
  });
  return out;
}

function blockOf(b: Block): WikiBlock {
  switch (b.k) {
    case 'p':
    case 'h':
      return { k: b.k, t: b.t };
    case 'note':
      return { k: 'note', t: b.t, tone: TONE_VALUE[b.tone] };
    case 'ul':
    case 'ol':
      return { k: b.k, items: [...b.items] };
    case 'kv':
      return {
        k: 'kv',
        rows: b.rows.map(([a, c]) => [a, c] as [string, string]),
      };
    case 'table':
      return {
        k: 'table',
        head: [...b.head],
        rows: b.rows.map((r) => [...r]),
      };
    default:
      return { k: 'hr' };
  }
}
