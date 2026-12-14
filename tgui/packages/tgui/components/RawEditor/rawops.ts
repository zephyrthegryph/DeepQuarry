// The raw editor's text operations: each takes the text and the selection and returns the new text and selection.
// Ported from the wiki's live editor (tools/wiki_live/rawops.ts), kept to the operations any markup dialect needs.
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

/** Sets the line marker of every line in the selection; a line that already has it loses it, one with another marker (`other`) has it replaced. */
export function linePrefix(
  s: Sel,
  prefix: (n: number) => string,
  same: RegExp,
  other?: RegExp,
): Sel {
  const from = lineStart(s.text, s.start);
  const to = lineEnd(s.text, s.end);
  const lines = s.text.slice(from, to).split('\n');
  const all = lines.every((l) => same.test(l));
  const out = lines.map((l, i) => {
    const bare = l.replace(other ?? same, '');
    return all ? bare : prefix(i + 1) + bare;
  });
  const body = out.join('\n');
  return {
    text: s.text.slice(0, from) + body + s.text.slice(to),
    start: from,
    end: from + body.length,
  };
}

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

/** Puts `md` in place of the selection, caret after it. */
export function insert(s: Sel, md: string): Sel {
  const t = s.text.slice(0, s.start) + md + s.text.slice(s.end);
  const caret = s.start + md.length;
  return { text: t, start: caret, end: caret };
}

/** Tab: two spaces (the selection is replaced). */
export const tab = (s: Sel): Sel => insert(s, '  ');
