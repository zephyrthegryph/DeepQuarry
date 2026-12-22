// The wiki dialect's text operations and toolbar for the raw editor (components/RawEditor): headings, lists, callouts, tables, fact rows,
// the rule and page links, written into the page's source text. The generic operations (wrap, linePrefix, block) are RawEditor's.
import type { RawTool } from '../RawEditor';
import { block, insert, linePrefix, type Sel, wrap } from '../RawEditor/rawops';

export const CALLOUT_TONES = ['tip', 'warning', 'danger', 'info'] as const;

/** Any line marker of the dialect: a line takes a new one in place of the one it has. */
const MARK = /^(#{1,6} |[-*] |\d+[.)] |> \[![a-z]+\] |> )/;

const lineStart = (t: string, i: number) => t.lastIndexOf('\n', i - 1) + 1;
const lineEnd = (t: string, i: number) => {
  const n = t.indexOf('\n', i);
  return n < 0 ? t.length : n;
};

export const heading = (s: Sel) => linePrefix(s, () => '## ', /^## /, MARK);
export const bullet = (s: Sel) => linePrefix(s, () => '- ', /^- /, MARK);
export const numbered = (s: Sel) =>
  linePrefix(s, (n) => `${n}. `, /^\d+\. /, MARK);
export const note = (s: Sel, tone?: string) => {
  const p = tone && tone !== 'info' ? `> [!${tone}] ` : '> ';
  return linePrefix(
    s,
    () => p,
    new RegExp(`^${p.replace(/[[\]!]/g, '\\$&')}`),
    MARK,
  );
};

export const TABLE = '| Column 1 | Column 2 |\n| --- | --- |\n|  |  |';
export const table = (s: Sel) => block(s, TABLE, 2);
export const facts = (s: Sel) => block(s, ': Label | ', 2);
export const rule = (s: Sel) => block(s, '---');

/** Enter: continues a list or a note, or ends it on an empty item. Null: leave the key to the browser. */
export function enter(s: Sel): Sel | null {
  if (s.start !== s.end) return null;
  const { text, start } = s;
  const from = lineStart(text, start);
  const line = text.slice(from, lineEnd(text, start));
  const m = /^(\s*)(- |\* |(\d+)\. |> (?:\[![a-z]+\] )?)/.exec(line);
  if (!m || start - from < m[0].length) return null;
  if (line.slice(m[0].length).trim() === '') {
    // An empty item: the marker goes, and the list ends.
    const t = text.slice(0, from) + text.slice(from + line.length);
    return { text: t, start: from, end: from };
  }
  const next = m[3]
    ? `${m[1]}${Number(m[3]) + 1}. `
    : m[2].startsWith('> ')
      ? `${m[1]}> `
      : `${m[1]}${m[2]}`;
  const ins = `\n${next}`;
  const t = text.slice(0, start) + ins + text.slice(start);
  return { text: t, start: start + ins.length, end: start + ins.length };
}

/** Writes a link: `[[id|Title]]` in place of the selection (its text is the label). */
export function link(s: Sel, id: string, title: string): Sel {
  return insert(s, `[[${id}|${s.text.slice(s.start, s.end) || title}]]`);
}

/** The syntax the help lists: what is typed, what it makes. */
export const SYNTAX: readonly [string, string][] = [
  ['## Title', 'Heading'],
  ['- item  or  * item', 'Bullet list (Enter continues it)'],
  ['1. item', 'Numbered list'],
  ['> text', 'Note'],
  ['> [!tip] text', 'Callout: [!tip], [!warning], [!danger], [!info]'],
  ['---', 'Horizontal rule'],
  [': Label | text', 'Fact row'],
  ['| a | b |  then  | --- | --- |', 'Table'],
  ['**bold**  *italic*  __underline__  ~~strike~~', 'Inline formats'],
  ['[[page-id]]  [[page-id|label]]', 'Link to a page'],
  ['[[Departments/Medical/Drugs/|label]]', 'Link to a folder (the path ends in /)'],
  ['Ctrl+B / I / U / K', 'Bold, italic, underline, link'],
];

/** The wiki's toolbar. `pickLink` opens the page search for the selection the tool was run on. */
export function wikiTools(pickLink: (s: Sel) => void): RawTool[] {
  const tone = (t: string): RawTool => ({
    key: `note-${t}`,
    label: t,
    title: t === 'info' ? 'Note (> )' : `Callout (> [!${t}] )`,
    run: (s) => note(s, t),
  });
  return [
    {
      key: 'bold',
      label: <b>B</b>,
      title: 'Bold (Ctrl+B)',
      shortcut: 'b',
      run: (s) => wrap(s, '**'),
    },
    {
      key: 'italic',
      label: <i>I</i>,
      title: 'Italic (Ctrl+I)',
      shortcut: 'i',
      run: (s) => wrap(s, '*'),
    },
    {
      key: 'underline',
      label: <u>U</u>,
      title: 'Underline (Ctrl+U)',
      shortcut: 'u',
      run: (s) => wrap(s, '__'),
    },
    {
      key: 'strike',
      label: <s>S</s>,
      title: 'Strikethrough (~~)',
      run: (s) => wrap(s, '~~'),
    },
    'sep',
    { key: 'heading', label: 'H', title: 'Heading (## )', run: heading },
    { key: 'bullet', label: '- list', title: 'Bullet list (- )', run: bullet },
    {
      key: 'numbered',
      label: '1. list',
      title: 'Numbered list (1. )',
      run: numbered,
    },
    'sep',
    ...CALLOUT_TONES.map(tone),
    'sep',
    { key: 'table', label: 'table', title: 'Table', run: table },
    {
      key: 'facts',
      label: 'facts',
      title: 'Fact row (: Label | text)',
      run: facts,
    },
    { key: 'rule', label: 'rule', title: 'Horizontal rule (---)', run: rule },
    {
      key: 'link',
      label: '[[link]]',
      title: 'Link to a page (Ctrl+K)',
      shortcut: 'k',
      run: (s) => {
        pickLink(s);
        return s;
      },
    },
  ];
}
