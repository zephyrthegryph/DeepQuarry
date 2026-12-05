// The raw wiki-markup editor's text operations: each takes the text and the selection and returns the new text and selection.
export type Sel = { text: string; start: number; end: number };

const lineStart = (t: string, i: number) => t.lastIndexOf('\n', i - 1) + 1;
const lineEnd = (t: string, i: number) => {
  const n = t.indexOf('\n', i);
  return n < 0 ? t.length : n;
};

/** Wraps the selection in `left`/`right` (takes them off again when they are already there); with no selection, puts the caret between. */
export function wrap(s: Sel, left: string, right = left): Sel {
  const { text, start, end } = s;
  const inner = text.slice(start, end);
  if (
    start >= left.length &&
    text.startsWith(left, start - left.length) &&
    text.startsWith(right, end)
  ) {
    const t =
      text.slice(0, start - left.length) +
      inner +
      text.slice(end + right.length);
    return { text: t, start: start - left.length, end: end - left.length };
  }
  if (
    inner.startsWith(left) &&
    inner.endsWith(right) &&
    inner.length >= left.length + right.length
  ) {
    const core = inner.slice(left.length, inner.length - right.length);
    return {
      text: text.slice(0, start) + core + text.slice(end),
      start,
      end: start + core.length,
    };
  }
  return {
    text: text.slice(0, start) + left + inner + right + text.slice(end),
    start: start + left.length,
    end: end + left.length,
  };
}

const MARK = /^(#{1,6} |[-*] |\d+[.)] |> \[![a-z]+\] |> )/;

/**
 * Sets the line marker of every line in the selection: `prefix` is the marker (a function of the line number for numbered lists). A line
 * that has the same marker loses it; one with another marker has it replaced.
 */
export function linePrefix(
  s: Sel,
  prefix: (n: number) => string,
  same: RegExp,
): Sel {
  const from = lineStart(s.text, s.start);
  const to = lineEnd(s.text, s.end);
  const lines = s.text.slice(from, to).split('\n');
  const all = lines.every((l) => same.test(l));
  const out = lines.map((l, i) => {
    const bare = l.replace(MARK, '');
    return all ? bare : prefix(i + 1) + bare;
  });
  const body = out.join('\n');
  return {
    text: s.text.slice(0, from) + body + s.text.slice(to),
    start: from,
    end: from + body.length,
  };
}

export const heading = (s: Sel) => linePrefix(s, () => '## ', /^## /);
export const bullet = (s: Sel) => linePrefix(s, () => '- ', /^- /);
export const numbered = (s: Sel) => linePrefix(s, (n) => `${n}. `, /^\d+\. /);
export const note = (s: Sel, tone?: string) => {
  const p = tone && tone !== 'info' ? `> [!${tone}] ` : '> ';
  return linePrefix(s, () => p, new RegExp(`^${p.replace(/[[\]!]/g, '\\$&')}`));
};

/** Inserts a block on lines of its own after the caret's line, with a blank line round it. */
export function block(s: Sel, md: string, caretAt?: number): Sel {
  const at = lineEnd(s.text, s.end);
  const before = s.text.slice(0, at);
  const after = s.text.slice(at);
  const lead =
    before === '' || before.endsWith('\n\n')
      ? ''
      : before.endsWith('\n')
        ? '\n'
        : '\n\n';
  const trail =
    after.startsWith('\n\n') || after === ''
      ? ''
      : after.startsWith('\n')
        ? '\n'
        : '\n\n';
  const text = before + lead + md + trail + after;
  const pos = before.length + lead.length;
  const caret = pos + (caretAt ?? md.length);
  return { text, start: caret, end: caret };
}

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

/** Tab: two spaces (the selection is replaced). */
export function tab(s: Sel): Sel {
  const t = `${s.text.slice(0, s.start)}  ${s.text.slice(s.end)}`;
  return { text: t, start: s.start + 2, end: s.start + 2 };
}

/** The `[[` just typed before `pos`: returns its position, else -1. */
export const openerAt = (text: string, pos: number) =>
  text.slice(Math.max(0, pos - 2), pos) === '[[' ? pos : -1;

/** Writes a link: `[[id|Title]]` in place of the selection (its text is the label), or after a typed `[[`. */
export function link(s: Sel, id: string, title: string, typed: boolean): Sel {
  if (typed) {
    const ins = `${id}|${title}]]`;
    const t = s.text.slice(0, s.start) + ins + s.text.slice(s.start);
    const caret = s.start + ins.length;
    return { text: t, start: caret, end: caret };
  }
  const label = s.text.slice(s.start, s.end) || title;
  const ins = `[[${id}|${label}]]`;
  const t = s.text.slice(0, s.start) + ins + s.text.slice(s.end);
  const caret = s.start + ins.length;
  return { text: t, start: caret, end: caret };
}
