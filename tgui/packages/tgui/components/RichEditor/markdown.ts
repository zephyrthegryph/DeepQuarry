// Markdown-style typing for the wiki markup: the rules that turn what is typed (or pasted) into the wiki's own forms. Storage stays wiki
// markup, so each rule here is a rewrite into it: `_i_` into `*i*`, `[label](page)` into `[[id|label]]`, `# ` into a heading block.
import type { BlockBody, Tone } from './blocks';
import type { LinkRow } from './links';

export type Edit = { from: number; to: number; text: string };

/** A page id from what a markdown link names: an id, or a page title (case-insensitive); anything else stays as typed (a dead link). */
export function resolveTarget(
  target: string,
  rows?: readonly LinkRow[],
): string {
  const t = target.trim();
  if (!rows) return t;
  if (rows.some((r) => r[0] === t)) return t;
  const lc = t.toLowerCase();
  return (
    rows.find((r) => r[1].toLowerCase() === lc)?.[0] ??
    rows.find((r) => r[0].toLowerCase() === lc)?.[0] ??
    t
  );
}

const MD_LINK = /\[([^[\]|]+)\]\(([^()|]+)\)/;
const UNDER = /(^|[^\w_])_([^\s_](?:[^_\n]*[^\s_])?)_(?![\w_])/g;

function linkText(
  label: string,
  target: string,
  rows?: readonly LinkRow[],
): string {
  const id = resolveTarget(target, rows);
  const title = rows?.find((r) => r[0] === id)?.[1];
  return title && title.toLowerCase() === label.trim().toLowerCase()
    ? `[[${id}]]`
    : `[[${id}|${label.trim()}]]`;
}

/**
 * The rules completed by what was just typed, from the text before the caret (`typed` characters were inserted last): markdown links
 * `[label](page)` (to wiki links) and `_italic_` (to the wiki's `*italic*`). One edit that replaces the text from the first match to the
 * caret, or null when the typed text completes nothing.
 */
export function inlineRule(
  before: string,
  rows?: readonly LinkRow[],
  typed = 1,
): Edit | null {
  const floor = Math.max(0, before.length - typed);
  const found: Edit[] = [];
  for (const m of before.matchAll(new RegExp(MD_LINK.source, 'g'))) {
    const end = m.index + m[0].length;
    if (end > floor)
      found.push({ from: m.index, to: end, text: linkText(m[1], m[2], rows) });
  }
  for (const m of before.matchAll(UNDER)) {
    const end = m.index + m[0].length;
    if (end > floor)
      found.push({
        from: m.index + m[1].length,
        to: end,
        text: `*${m[2]}*`,
      });
  }
  if (!found.length) return null;
  found.sort((x, y) => x.from - y.from);
  const first = found[0].from;
  let text = '';
  let at = first;
  for (const e of found) {
    if (e.from < at) continue;
    text += before.slice(at, e.from) + e.text;
    at = e.to;
  }
  text += before.slice(at);
  return { from: first, to: before.length, text };
}

const HEADING = /^#{1,3} (.*)$/;
const BULLET = /^[-*] (.*)$/;
const NUMBER = /^\d+[.)] (.*)$/;
const CALLOUT = /^> \[!(tip|warning|danger|info)\] ?(.*)$/;
const QUOTE = /^> (.*)$/;

/** The block a paragraph's text turns into when it starts with a markdown block marker (`# `, `- `, `* `, `1. `, `> `, `> [!tip] `), else null. */
export function typedBlock(t: string): BlockBody | null {
  let m = HEADING.exec(t);
  if (m) return { k: 'h', t: m[1] };
  m = CALLOUT.exec(t);
  if (m) return { k: 'note', t: m[2], tone: m[1] as Tone };
  m = QUOTE.exec(t);
  if (m) return { k: 'note', t: m[1], tone: 'info' };
  m = BULLET.exec(t);
  if (m) return { k: 'ul', items: [m[1]] };
  m = NUMBER.exec(t);
  if (m) return { k: 'ol', items: [m[1]] };
  return null;
}

/** Pasted markdown as wiki markup: `#`/`###` headings, `*` bullets, `_italic_` and `[label](page)` links; the rest is wiki markup already. */
export function markdownToWiki(
  text: string,
  rows?: readonly LinkRow[],
): string {
  return text
    .split('\n')
    .map((line) =>
      line
        .replace(/^#{1,3} /, '## ')
        .replace(/^\* /, '- ')
        .replace(
          new RegExp(MD_LINK.source, 'g'),
          (_m, label: string, target: string) => linkText(label, target, rows),
        )
        .replace(
          /(^|[^\w_])_([^\s_](?:[^_\n]*[^\s_])?)_(?![\w_])/g,
          (_m, pre: string, inner: string) => `${pre}*${inner}*`,
        ),
    )
    .join('\n');
}

/** The shortcuts, for the help popover: what is typed, and what it makes. */
export const SHORTCUTS: readonly [string, string][] = [
  ['# , ## , ### ', 'Heading'],
  ['- or * ', 'Bullet list'],
  ['1. ', 'Numbered list'],
  ['> ', 'Note'],
  ['> [!tip] ', 'Callout (also [!warning], [!danger], [!info])'],
  ['---', 'Horizontal rule'],
  [': Label | text', 'Fact row'],
  ['| a | b |  then Enter', 'Table'],
  ['**bold**', 'Bold'],
  ['*italic* or _italic_', 'Italic'],
  ['__underline__', 'Underline'],
  ['~~strike~~', 'Strikethrough'],
  ['[[page]] or [[page|label]]', 'Link to a page'],
  ['[label](page)', 'Link (a page id or title)'],
  ['[[', 'Search for a page to link'],
  ['Backspace right after', 'Undo the conversion'],
];
