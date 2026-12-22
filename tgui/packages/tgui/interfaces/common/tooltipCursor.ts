/** The native mouse payload may have crossed a URL-encoded Topic boundary.
 * Screen coordinates alone suffice for anchored sprites without icon pixels. */
export function parseTooltipCursor(raw: string) {
  const params = new URLSearchParams(raw.replaceAll(';', '&'));
  const loc = params.get('screen-loc');
  if (!loc) return null;
  const match = /^(-?\d+)(?::(-?\d+))?,(-?\d+)(?::(-?\d+))?$/.exec(loc);
  if (!match) return null;
  const [, left, dx, top, dy] = match;
  const enteredX = Number(dx ?? 0);
  const enteredY = Number(dy ?? 0);
  return {
    left: Number(left),
    top: Number(top),
    enteredX,
    enteredY,
    iconX: Number(params.get('icon-x') ?? enteredX),
    iconY: Number(params.get('icon-y') ?? enteredY),
  };
}

/** Follow the pointer, flipping only when the box would cross the map edge. */
export function tooltipBounds(
  cursor: NonNullable<ReturnType<typeof parseTooltipCursor>>,
  map: { w: number; h: number; renderedW: number; renderedH: number; cols: number; rows: number; tile: number },
  width: number, height: number, gap: number,
) {
  const tw = map.renderedW / map.cols;
  const th = map.renderedH / map.rows;
  const left = (map.w - map.renderedW) / 2 + (cursor.left - 1) * tw;
  const top = (map.h - map.renderedH) / 2 + (map.rows - cursor.top) * th;
  const x = left + (cursor.enteredX * tw) / map.tile;
  const y = top + th - (cursor.enteredY * th) / map.tile;
  if (!(x >= 0 && y >= 0 && x <= map.w && y <= map.h)) return null;
  const w = Math.min(width, map.w);
  const h = Math.min(height, map.h);
  const below = Math.ceil(y + gap);
  const above = Math.floor(y - gap - h);
  const right = Math.ceil(x + gap);
  const west = Math.floor(x - gap - w);
  const px = Math.max(0, Math.min(right + w <= map.w ? right : west, map.w - w));
  const py = Math.max(0, Math.min(below + h <= map.h ? below : above, map.h - h));
  if (below + h <= map.h || above >= 0 || right + w <= map.w || west >= 0)
    return { x: px, y: py, w, h };
  return null;
}
