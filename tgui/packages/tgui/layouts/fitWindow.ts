/**
 * Content-fit sizing for small modal windows (alerts, text/list/number/key prompts).
 *
 * A prompt's height can't be guessed from the message length: wrapping depends on
 * the font, the window width and the DPI scale. Instead the window measures the
 * content's natural height and grows to show all of it. The measurement is taken
 * with the content's height released from the window (see measureNaturalBottom), so
 * the window's own size cannot change it and growing cannot feed back into it. The
 * window only ever grows, so the requested size stays a lower bound.
 */

/** Sub-pixel layout noise below this never triggers a resize. */
export const FIT_TOLERANCE = 1;

/** How far (CSS px) past the current window bottom the content reaches; 0 when it fits. */
export function fitOverflow(
  contentBottom: number,
  windowInnerHeight: number,
): number {
  const over = contentBottom - windowInnerHeight;
  return over > FIT_TOLERANCE ? Math.ceil(over) : 0;
}

/**
 * Lowest point (viewport CSS px) the window needs for `root` at its natural height,
 * including root's bottom margin.
 *
 * `root` normally has a definite height tied to the window (calc(100% - 1rem)), which
 * makes fill/stretched children follow the window. While measuring, its height is
 * released to auto so percentage heights and flex growth resolve to content size, and
 * scroll containers (long lists) are collapsed so they never ask the window to grow.
 * Everything is restored before returning, within the same synchronous task, so
 * nothing paints and no resize is observed.
 */
export function measureNaturalBottom(root: HTMLElement): number {
  const savedHeight = root.style.height;
  const collapsed: [HTMLElement, string][] = [];
  root.style.height = 'auto';
  for (const el of root.querySelectorAll<HTMLElement>('*')) {
    const style = getComputedStyle(el);
    if (style.overflowY === 'auto' || style.overflowY === 'scroll') {
      collapsed.push([el, el.style.maxHeight]);
      el.style.maxHeight = '0px';
    }
  }
  try {
    const margin = Number.parseFloat(getComputedStyle(root).marginBottom) || 0;
    return root.getBoundingClientRect().bottom + margin;
  } finally {
    root.style.height = savedHeight;
    for (const [el, maxHeight] of collapsed) {
      el.style.maxHeight = maxHeight;
    }
  }
}

/** The shortest a fitted window is made (CSS px): a title bar and a line or two. */
export const FIT_MIN_HEIGHT = 120;
/** A fit smaller than this (CSS px) is not worth a resize: layout noise, a blinking line. */
export const FIT_STEP = 8;

/**
 * How far (CSS px, either sign) the window's inner height should change to fit content that wants `want`: clamped to
 * [min, max], and 0 when the change is under FIT_STEP.
 */
export function fitTarget(
  want: number,
  inner: number,
  limits: { min?: number; max: number },
): number {
  const target = Math.min(
    limits.max,
    Math.max(limits.min ?? FIT_MIN_HEIGHT, Math.ceil(want)),
  );
  const delta = target - inner;
  return Math.abs(delta) < FIT_STEP ? 0 : delta;
}

/** The window content and its padded root, or null when the window cannot be fitted (no content, a map view, autoFit off). */
function fitRoot(
  scope: Document | Element,
): { content: HTMLElement; root: HTMLElement } | null {
  const content = scope.querySelector<HTMLElement>('.Window__content');
  if (!content) return null;
  // A window that keeps its size (autoFit={false}: a camera or map view).
  if (content.closest('[data-autofit="off"]')) return null;
  // A map or embedded browser control fills whatever space it is given: there is no content size to fit to.
  if (content.querySelector('.ByondUi, .NanoMap, [class*="Map__"]'))
    return null;
  const root =
    content.querySelector<HTMLElement>(':scope > .Window__contentPadding') ??
    content;
  return { content, root };
}

/**
 * Runs `measure` with every scroll box and fill layout under `root` released to its content (`rootCss` added to the
 * root), then restores every style in the same task, so nothing paints.
 */
function withReleased<T>(
  content: HTMLElement,
  root: HTMLElement,
  rootCss: string,
  measure: () => T,
  collapseScrollers = false,
): T {
  const saved: [HTMLElement, string][] = [];
  const release = (el: HTMLElement, css: string) => {
    saved.push([el, el.style.cssText]);
    el.style.cssText += css;
  };
  const scrollTop = content.scrollTop;
  release(root, `;height:auto !important;min-height:0 !important${rootCss}`);
  for (const el of root.querySelectorAll<HTMLElement>('*')) {
    const style = getComputedStyle(el);
    const scroller = style.overflowY === 'auto' || style.overflowY === 'scroll';
    // Percentage and flex heights resolve against a parent that is no longer fixed; a scroll box shows all it holds.
    if (scroller && collapseScrollers) {
      // The least the content needs: a scroll box can be dragged down to nothing, it holds no fixed height of its own.
      release(
        el,
        ';overflow:hidden !important;max-height:0 !important;min-height:0 !important;height:0 !important;flex:none !important',
      );
    } else if (scroller) {
      release(
        el,
        ';overflow:visible !important;max-height:none !important;height:auto !important;flex-basis:auto !important' +
          // A fill section's scroll box is stretched absolutely over its section (top: 0; bottom: 0): in flow it takes its content's size.
          (style.position === 'absolute'
            ? ';position:relative !important;inset:auto !important'
            : ''),
      );
    } else if (style.height.endsWith('%') || el.style.height.endsWith('%')) {
      release(el, ';height:auto !important');
    }
  }
  try {
    content.scrollTop = 0;
    return measure();
  } finally {
    for (let k = saved.length - 1; k >= 0; k--) {
      saved[k][0].style.cssText = saved[k][1];
    }
    content.scrollTop = scrollTop;
  }
}

/** The space (CSS px) beside the content root across the window: its left offset from `originLeft` plus the padding and margin on its right. */
function sideSpace(
  content: HTMLElement,
  root: HTMLElement,
  originLeft: number,
): number {
  const left = root.getBoundingClientRect().left - originLeft;
  const pad = Number.parseFloat(getComputedStyle(content).paddingRight) || 0;
  const margin = Number.parseFloat(getComputedStyle(root).marginRight) || 0;
  return left + pad + margin;
}

/**
 * Auto-fit for every window (doc/tgui_preview.md "Window fit"): the inner height (CSS px, the viewport the window must
 * have; for a docked window, the height below `originTop`, its column entry's top) at which the content shows whole
 * with no space left under it, laid out at window width `widthCss` (the current width when omitted), or null when the
 * window cannot be measured. Every scroll box and fill layout is released to its content, so the result is the height
 * the whole content wants; the caller clamps it to the screen and the window's limits.
 */
export function measureFitHeight(
  scope: Document | Element = document,
  originTop = 0,
  widthCss?: number,
  originLeft = 0,
): number | null {
  const found = fitRoot(scope);
  if (!found) return null;
  const { content, root } = found;
  const width =
    widthCss === undefined
      ? ''
      : `;width:${Math.max(0, widthCss - sideSpace(content, root, originLeft))}px !important;flex:none !important`;
  return withReleased(content, root, width, () => {
    const box = root.getBoundingClientRect();
    const pad = Number.parseFloat(getComputedStyle(content).paddingBottom) || 0;
    const margin = Number.parseFloat(getComputedStyle(root).marginBottom) || 0;
    return Math.ceil(box.top + box.height + margin + pad - originTop);
  });
}

/**
 * The window widths (CSS px) the content wants: `max` with nothing wrapped (every line at its full length), `min` with
 * everything wrapped as far as it goes (the widest word, button or fixed-size element). Derived from the content: a
 * fill layout takes the width of what is in it. Null when the window cannot be measured.
 */
export function measureFitWidth(
  scope: Document | Element = document,
  originLeft = 0,
): { max: number; min: number } | null {
  const found = fitRoot(scope);
  if (!found) return null;
  const { content, root } = found;
  const side = sideSpace(content, root, originLeft);
  const at = (w: string) =>
    withReleased(
      content,
      root,
      `;width:${w} !important;flex:none !important;max-width:none !important`,
      () => Math.ceil(root.getBoundingClientRect().width + side),
    );
  return { max: at('max-content'), min: at('min-content') };
}

/** The narrowest a fitted window is made (CSS px). */
export const FIT_MIN_WIDTH = 240;

/**
 * The width (CSS px) a window fits to: its content's unwrapped width, between FIT_MIN_WIDTH and the window's declared
 * width (wider would only spread the content out); wider than declared only when even the fully wrapped content does
 * not fit (a fixed table, a board), up to `screenMax`.
 */
export function fitWidthTarget(
  want: { max: number; min: number },
  declared: number,
  screenMax: number,
): number {
  if (want.min > declared) return Math.min(screenMax, want.min);
  return Math.max(
    Math.min(FIT_MIN_WIDTH, declared),
    Math.min(declared, want.max),
  );
}

/**
 * How far (CSS px, either sign) a window's inner width should change to fit content that wants `want`: the width
 * `fitWidthTarget` gives, and 0 when the change is under FIT_STEP (layout noise never makes the window twitch).
 */
export function fitWidthDelta(
  want: { max: number; min: number },
  declared: number,
  screenMax: number,
  inner: number,
): number {
  const delta = fitWidthTarget(want, declared, screenMax) - inner;
  return Math.abs(delta) < FIT_STEP ? 0 : delta;
}

/**
 * How much each side (CSS px, never negative) a window the player sized must grow to hold its content's minimum (`min`, from
 * measureMinSize), up to `screen`: a window dragged small keeps its size, but never ends up under what its content needs.
 */
export function raiseDelta(
  min: { width: number; height: number } | null,
  inner: [number, number],
  screen: [number, number],
): [number, number] {
  if (!min) return [0, 0];
  const grow = (want: number, have: number, limit: number) => {
    const delta = Math.min(limit, Math.ceil(want)) - have;
    return delta < FIT_STEP ? 0 : delta;
  };
  return [
    grow(min.width, inner[0], screen[0]),
    grow(min.height, inner[1], screen[1]),
  ];
}

/**
 * The smallest a window may be dragged to (CSS px), measured from its rendered content: `width` is the content with every line
 * wrapped as far as it goes (measureFitWidth's min), `height` the content at `widthCss` with every scroll box shrunk to nothing
 * (what is left is what cannot scroll: headers, buttons, fixed rows). Null when the window cannot be measured (a map view).
 */
export function measureMinSize(
  scope: Document | Element = document,
  widthCss?: number,
  originLeft = 0,
): { width: number; height: number } | null {
  const found = fitRoot(scope);
  if (!found) return null;
  const { content, root } = found;
  const widths = measureFitWidth(scope, originLeft);
  if (!widths) return null;
  const at = Math.max(widths.min, widthCss ?? widths.min);
  const side = sideSpace(content, root, originLeft);
  const rootCss = `;width:${Math.max(0, at - side)}px !important;flex:none !important`;
  const height = withReleased(
    content,
    root,
    rootCss,
    () => {
      const box = root.getBoundingClientRect();
      const pad =
        Number.parseFloat(getComputedStyle(content).paddingBottom) || 0;
      const margin =
        Number.parseFloat(getComputedStyle(root).marginBottom) || 0;
      return Math.ceil(box.top + box.height + margin + pad);
    },
    true,
  );
  return { width: widths.min, height };
}

/**
 * The smallest a window is ever dragged to or restored at (CSS px [width, height]) whatever its content measures: below it a
 * window is a sliver nobody can use (a list that scrolls measures near nothing, so its content minimum alone allowed that).
 */
export const RESTORE_FLOOR: [number, number] = [200, 120];

/**
 * The limit one side of a resize drag keeps: the content's `measured` minimum, never below `floor`, never above `screen`, and never
 * above where the window already is (`current`), so starting a drag on a window squeezed under its content's size does not make it jump.
 * All the same unit.
 */
export function resizeLimit(
  measured: number | null | undefined,
  current: number,
  floor: number,
  screen: number,
): number {
  const wanted = Math.min(screen, Math.max(floor, measured ?? 0));
  return Math.min(wanted, Math.max(floor, current));
}

/**
 * The size an opening window is raised to when its content cannot fit in it: each side at least the content's `min` (CSS px), up to
 * `screen`. A size that already holds the content is returned as it is.
 */
export function raiseToContent(
  size: [number, number],
  min: { width: number; height: number } | null,
  screen: [number, number],
): [number, number] {
  if (!min) return size;
  return [
    Math.max(size[0], Math.min(screen[0], min.width)),
    Math.max(size[1], Math.min(screen[1], min.height)),
  ];
}
