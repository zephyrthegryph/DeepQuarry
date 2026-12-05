/**
 * Column layout for the prompt windows that list many choices (ListInputModal, CheckboxInput, BitfieldInput): a long list
 * flows into columns, filled top to bottom then left to right, and the window grows wider with each, so the whole list
 * shows without a scrollbar. A short list stays one column. Scrolling is the last resort, when even a window as wide as the
 * screen allows cannot hold the list.
 */

/** Rows a column fills before the next column starts: the list's height past this reads as a tall, narrow strip. */
export const COLUMN_ROWS = 16;
/** The narrowest and widest a column is made (CSS px): a long label wraps in its column rather than widening every column. */
export const COLUMN_MIN_WIDTH = 140;
export const COLUMN_MAX_WIDTH = 360;
/** The share of the screen a window may take (the same 90% as layouts/Window.tsx). */
export const SCREEN_SHARE = 0.9;

export type ColumnInput = {
  /** How many entries the list holds. */
  count: number;
  /** The widest entry (CSS px), its own padding and icon included. */
  itemWidth: number;
  /** One row's height (CSS px), the gap between rows included. */
  rowHeight: number;
  /** The window's width and height around the list (CSS px). */
  chromeW: number;
  chromeH: number;
  screenW: number;
  screenH: number;
  /** Rows a column fills before the next starts (COLUMN_ROWS). */
  preferredRows?: number;
};

export type ColumnPlan = {
  cols: number;
  /** Rows in the tallest column. */
  rows: number;
  /** One column's width (CSS px). */
  colWidth: number;
  /** The window width the columns want (CSS px): meaningful for more than one column. */
  width: number;
  /** Even the widest allowed window cannot show every row: the list scrolls. */
  scrolls: boolean;
};

/** How many columns a list of `count` entries takes, and how the window sizes around them. */
export function planColumns(input: ColumnInput): ColumnPlan {
  const {
    count,
    rowHeight,
    chromeW,
    chromeH,
    screenW,
    screenH,
    preferredRows = COLUMN_ROWS,
  } = input;
  const colWidth = Math.min(
    COLUMN_MAX_WIDTH,
    Math.max(COLUMN_MIN_WIDTH, Math.ceil(input.itemWidth)),
  );
  const maxCols = Math.max(
    1,
    Math.floor((screenW * SCREEN_SHARE - chromeW) / colWidth),
  );
  const fitRows = Math.max(
    1,
    Math.floor((screenH * SCREEN_SHARE - chromeH) / rowHeight),
  );
  const rowsWanted = Math.max(1, Math.min(preferredRows, fitRows));
  const cols = Math.min(maxCols, Math.max(1, Math.ceil(count / rowsWanted)));
  const rows = Math.max(1, Math.ceil(count / cols));
  return {
    cols,
    rows,
    colWidth,
    width: cols * colWidth + chromeW,
    scrolls: rows > fitRows,
  };
}

/** The rows `count` entries take in `cols` columns. */
export function rowsFor(count: number, cols: number): number {
  return Math.max(1, Math.ceil(count / Math.max(1, cols)));
}

/** The entry a left or right arrow reaches from `index` in a column-major grid of `rows` rows (wrapping across the ends); `index` itself with one column. */
export function stepAcrossColumns(
  index: number,
  count: number,
  rows: number,
  direction: 1 | -1,
): number {
  if (count <= 0 || rows >= count) return index;
  const next = index + direction * rows;
  if (next >= 0 && next < count) return next;
  const row = index % rows;
  if (direction > 0) return row;
  // Left from the first column: the last column's entry in this row, or the one above it when that column is shorter.
  let last = row + rows * Math.floor((count - 1 - row) / rows);
  if (last >= count) last -= rows;
  return Math.max(0, last);
}

/** The screen's usable size (CSS px). */
export function screenSize(): [number, number] {
  return [
    window.screen?.availWidth || 1920,
    window.screen?.availHeight || 1080,
  ];
}

let measureContext: CanvasRenderingContext2D | null | undefined;

/** The width (CSS px) of the widest of `labels` in the page's own font, plus `extra` for what surrounds the text. */
export function widestLabel(labels: string[], extra = 0): number {
  if (measureContext === undefined) {
    measureContext = document.createElement('canvas').getContext('2d');
  }
  const ctx = measureContext;
  const style = getComputedStyle(document.body);
  const font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  // Without a canvas (a test page) every character takes a typical monospace 0.6 em.
  const em = Number.parseFloat(style.fontSize) || 12;
  let widest = 0;
  for (const label of labels) {
    let width = label.length * em * 0.6;
    if (ctx) {
      ctx.font = font;
      width = ctx.measureText(label).width;
    }
    widest = Math.max(widest, width);
  }
  return Math.ceil(widest + extra);
}
