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
