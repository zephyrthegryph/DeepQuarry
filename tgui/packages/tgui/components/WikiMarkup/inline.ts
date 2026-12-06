/**
 * Inline markup: the formatting inside one line of text, in one of two dialects of the same language.
 *
 *   wiki   **bold**  *italic*  __underline__  ~~strike~~  [[id]] / [[id|label]]   (the station wiki and, later, paperwork)
 *   chat   +bold+    |italic|  _underline_                                        (what the say/emote path renders today:
 *                                                                                  GLOB.speech_toppings, encode_html_emphasis())
 *
 * Text is never HTML. Parsing is total: a marker that has no partner stays in the text exactly as written, so
 * nothing is ever dropped, and `serializeInline(parseInline(x))` gives `x` back for every `x` the dialect writes itself.
 */

export type Fmt = 'b' | 'i' | 'u' | 's';

export type InlineNode =
  | { t: 'text'; s: string }
  | { t: 'fmt'; f: Fmt; c: InlineNode[] }
  | { t: 'link'; id: string; label: string | null };

export type Dialect = {
  name: 'wiki' | 'chat';
  /** nested: markers pair up with proper nesting (markdown-like). sequence: one regex pass per marker, in order (the chat's). */
  mode: 'nested' | 'sequence';
  /** In the order the parser tries them (nested: longest first). */
  markers: { f: Fmt; m: string }[];
  /** A marker must touch non-space text on its inner side (nested dialects). */
  flanking: boolean;
  /** [[id|label]] links are part of the dialect. */
  links: boolean;
};

export const WIKI_DIALECT: Dialect = {
  name: 'wiki',
  mode: 'nested',
  markers: [
    { f: 'b', m: '**' },
    { f: 's', m: '~~' },
    { f: 'u', m: '__' },
    { f: 'i', m: '*' },
  ],
  flanking: true,
  links: true,
};

/** The chat's markers, in the server's order (GLOB.speech_toppings: "|" = "i", "+" = "b", "_" = "u"). */
export const CHAT_MARKERS: Record<string, string> = {
  '|': 'i',
  '+': 'b',
  _: 'u',
};

/** The chat dialect for the server's marker table (delimiter -> tag), or the say box's defaults. */
export function chatDialect(
  markers: Record<string, string> = CHAT_MARKERS,
): Dialect {
  const out: Dialect['markers'] = [];
  for (const [m, tag] of Object.entries(markers)) {
    if (tag === 'b' || tag === 'i' || tag === 'u' || tag === 's')
      out.push({ f: tag, m });
  }
  return {
    name: 'chat',
    mode: 'sequence',
    markers: out,
    flanking: false,
    links: false,
  };
}

/** The formats a dialect can write, in toolbar order. */
export function dialectFormats(d: Dialect): Fmt[] {
  const order: Fmt[] = ['b', 'i', 'u', 's'];
  return order.filter((f) => d.markers.some((m) => m.f === f));
}

export const FMT_ORDER: Fmt[] = ['b', 'i', 'u', 's'];

const LINK_AT = /\[\[([^\]|]+)(?:\|([^\]]*))?\]\]/y;

const isSpace = (c: string | undefined) => c === undefined || /\s/.test(c);

// ---- parse ----

export function parseInline(text: string, d: Dialect): InlineNode[] {
  if (d.mode === 'sequence') return parseSequence(text, d);
  return parseNested(text, 0, null, d).nodes;
}

type Parsed = { nodes: InlineNode[]; end: number; closed: boolean };

function pushText(nodes: InlineNode[], s: string) {
  if (!s) return;
  const last = nodes[nodes.length - 1];
  if (last && last.t === 'text') last.s += s;
  else nodes.push({ t: 'text', s });
}

function parseNested(
  s: string,
  from: number,
  closer: string | null,
  d: Dialect,
): Parsed {
  const nodes: InlineNode[] = [];
  let i = from;
  while (i < s.length) {
    if (d.links && s.startsWith('[[', i)) {
      LINK_AT.lastIndex = i;
      const m = LINK_AT.exec(s);
      if (m) {
        nodes.push({ t: 'link', id: m[1], label: m[2] ?? null });
        i += m[0].length;
        continue;
      }
    }
    if (closer && i > from && s.startsWith(closer, i) && !isSpace(s[i - 1])) {
      return { nodes, end: i + closer.length, closed: true };
    }
    const marker = d.markers.find((m) => s.startsWith(m.m, i));
    if (marker) {
      const after = s[i + marker.m.length];
      let opened = false;
      if (!isSpace(after)) {
        const inner = parseNested(s, i + marker.m.length, marker.m, d);
        if (inner.closed && inner.nodes.length) {
          nodes.push({ t: 'fmt', f: marker.f, c: inner.nodes });
          i = inner.end;
          opened = true;
        }
      }
      if (!opened) {
        pushText(nodes, marker.m);
        i += marker.m.length;
      }
      continue;
    }
    pushText(nodes, s[i]);
    i += 1;
  }
  return { nodes, end: i, closed: false };
}

const escapeRe = (m: string) => m.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function parseSequence(text: string, d: Dialect): InlineNode[] {
  let nodes: InlineNode[] = text ? [{ t: 'text', s: text }] : [];
  for (const marker of d.markers) {
    nodes = applyMarker(nodes, marker, d);
  }
  return nodes;
}

function applyMarker(
  nodes: InlineNode[],
  marker: { f: Fmt; m: string },
  d: Dialect,
): InlineNode[] {
  const out: InlineNode[] = [];
  const e = escapeRe(marker.m);
  for (const node of nodes) {
    if (node.t === 'fmt') {
      out.push({ t: 'fmt', f: node.f, c: applyMarker(node.c, marker, d) });
      continue;
    }
    if (node.t !== 'text') {
      out.push(node);
      continue;
    }
    // The server's own pattern: the marker, one or more characters (no line break), the marker again, non-greedy.
    const re = new RegExp(`${e}(.+?)${e}`, 'g');
    let last = 0;
    for (let m = re.exec(node.s); m; m = re.exec(node.s)) {
      pushText(out, node.s.slice(last, m.index));
      out.push({ t: 'fmt', f: marker.f, c: [{ t: 'text', s: m[1] }] });
      last = m.index + m[0].length;
    }
    pushText(out, node.s.slice(last));
  }
  return out;
}

// ---- runs: the flat form the editor's DOM reads and writes ----

/** One stretch of text with the set of formats on it, or one link. */
export type Run = {
  text: string;
  f: Fmt[];
  link?: { id: string; label: string | null };
};

export function nodesToRuns(
  nodes: InlineNode[],
  f: Fmt[] = [],
  out: Run[] = [],
): Run[] {
  for (const n of nodes) {
    if (n.t === 'text') out.push({ text: n.s, f });
    else if (n.t === 'link')
      out.push({ text: '', f, link: { id: n.id, label: n.label } });
    else nodesToRuns(n.c, f.includes(n.f) ? f : [...f, n.f], out);
  }
  return out;
}

const sameFmt = (a: Fmt[], b: Fmt[]) =>
  a.length === b.length && a.every((x) => b.includes(x));

/** Merges neighbours with the same formats. */
export function normalizeRuns(runs: Run[]): Run[] {
  const merged: Run[] = [];
  for (const r of runs) {
    if (!r.link && !r.text) continue;
    const prev = merged[merged.length - 1];
    if (prev && !prev.link && !r.link && sameFmt(prev.f, r.f))
      prev.text += r.text;
    else merged.push({ ...r, f: [...r.f] });
  }
  return merged;
}

export function runsToString(runs: Run[], d: Dialect): string {
  const list = normalizeRuns(runs);
  const marker = (f: Fmt) => d.markers.find((m) => m.f === f)?.m ?? '';
  const emit = (rs: Run[], level: number): string => {
    if (level >= FMT_ORDER.length) {
      return rs.map((r) => (r.link ? linkText(r.link) : r.text)).join('');
    }
    const f = FMT_ORDER[level];
    const m = marker(f);
    let out = '';
    let i = 0;
    while (i < rs.length) {
      const on = !!m && rs[i].f.includes(f);
      let j = i;
      while (j < rs.length && (!!m && rs[j].f.includes(f)) === on) j += 1;
      const inner = emit(rs.slice(i, j), level + 1);
      if (!on) out += inner;
      else if (!d.flanking) out += `${m}${inner}${m}`;
      else {
        // A marker must touch text on its inner side: spaces at the edges of the group go outside it.
        const parts = /^(\s*)([\s\S]*?)(\s*)$/.exec(inner) as RegExpExecArray;
        out += parts[2] ? `${parts[1]}${m}${parts[2]}${m}${parts[3]}` : inner;
      }
      i = j;
    }
    return out;
  };
  return emit(list, 0);
}

export function linkText(link: { id: string; label: string | null }): string {
  return link.label === null
    ? `[[${link.id}]]`
    : `[[${link.id}|${link.label}]]`;
}

export function serializeInline(nodes: InlineNode[], d: Dialect): string {
  return runsToString(nodesToRuns(nodes), d);
}

/** Text with its formatting markers removed (links become their labels, then their ids). */
export function inlinePlain(
  nodes: InlineNode[],
  titles?: Map<string, string>,
): string {
  return nodes
    .map((n) =>
      n.t === 'text'
        ? n.s
        : n.t === 'link'
          ? (n.label ?? titles?.get(n.id) ?? n.id)
          : inlinePlain(n.c, titles),
    )
    .join('');
}
