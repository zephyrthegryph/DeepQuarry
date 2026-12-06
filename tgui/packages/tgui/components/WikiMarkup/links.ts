/** The wiki link picker's search: an index of [id, title, path, summary] rows, best match first. */

export type LinkRow = readonly [string, string, string, string];

export function searchLinks(
  index: readonly LinkRow[],
  query: string,
  limit = 8,
): LinkRow[] {
  const q = query.trim().toLowerCase();
  if (!q) return index.slice(0, limit);
  const scored: [number, LinkRow][] = [];
  for (const row of index) {
    const [id, title, path, summary] = row;
    const t = title.toLowerCase();
    const i = id.toLowerCase();
    let score = -1;
    if (t === q || i === q) score = 0;
    else if (t.startsWith(q)) score = 1;
    else if (t.includes(q)) score = 2;
    else if (i.includes(q)) score = 3;
    else if (path.toLowerCase().includes(q)) score = 4;
    else if (summary.toLowerCase().includes(q)) score = 5;
    if (score >= 0) scored.push([score, row]);
  }
  scored.sort((a, b) => a[0] - b[0] || a[1][1].localeCompare(b[1][1]));
  return scored.slice(0, limit).map((s) => s[1]);
}
