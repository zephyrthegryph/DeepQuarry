/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { storage } from 'common/storage';
import type { BooleanLike } from 'tgui-core/react';
import { vecAdd, vecMultiply, vecScale, vecSubtract } from 'tgui-core/vector';
import { mainBounds, measureColumn } from 'tgui-panel/layout/geometry';
import type { Rect } from 'tgui-panel/layout/model';
import { configAtom, store } from './events/store';
import { centeredIn, dragFrame, mapRect } from './floatPlacement';
import {
  measureMinSize,
  RESTORE_FLOOR,
  resizeLimit,
} from './layouts/fitWindow';
import { createLogger } from './logging';
import { snapToScreen } from './snap';

export type Point = [number, number];
type GeometryPayload = Partial<{
  pos: string;
  size: string;
}>;

const logger = createLogger('drag');
/**
 * The page's pixel density now. It changes when the window is dragged onto a monitor of another scale; a value read once at load made
 * every later position and size wrong by that factor, so a window was resized by dragging.
 */
const ratioNow = () => window.devicePixelRatio || 1;
let windowKey = Byond.windowId;
let dragging = false;
let resizing = false;
/** Screen x lines the dragged window's right edge sticks to (the right-hand panel's left edge), set while a drag runs. */
let columnStops: number[] = [];
/** The column's screen rect, measured as the drag began, and whether the page is showing its drop hint now. */
let columnRect: Rect | null = null;
let hintShown = false;
let screenOffset: Point = [0, 0];
let screenOffsetPromise: Promise<Point> | undefined;
let screenOffsetKnown = false;
let dragPointOffset: Point;
let resizeMatrix: Point;
let initialSize: Point;
/** The size the window had when the drag began (the page's measure), and the native size winget gave for it: a drag keeps both. */
let heldSize: Point = [0, 0];
let heldNative: string | undefined;
let driftLogged = false;
let size: Point;
/** The smallest the window may be dragged to (physical px): what its content needs, measured as the resize drag began. */
let resizeMin: Point = [150, 50];
/** Whether the window was the player's own size before this resize drag began: a click on a grip that moved nothing keeps it. */
let sizedBeforeResize = false;

export type ResolvedWindowGeometry = Partial<{
  pos: Point;
  size: Point;
}>;

type StoredWindowGeometry = {
  pos: Point;
  size?: Point;
  /** The player resized this window: its size is theirs, and auto-fit (layouts/fitWindow.ts) leaves it alone. */
  sized?: boolean;
  /** The pixel density the geometry was saved at: physical px of another density mean something else now. */
  dpr?: number;
};

/**
 * What a saved geometry is allowed to restore (physical px, `dpr` now). A size is the player's only when they resized the window
 * (`sized`): an automatic fit's size is never kept, so a size measured before the content arrived, at another scale or squeezed
 * by a transient state cannot come back. A kept size under the window floor (RESTORE_FLOOR) is discarded, as is everything saved
 * at another pixel density. Null when nothing is left to restore.
 */
export function usableStoredGeometry(
  stored: StoredWindowGeometry | null | undefined,
  dpr: number,
): StoredWindowGeometry | null {
  if (!stored || !Array.isArray(stored.pos) || !Array.isArray(stored.size)) {
    return null;
  }
  if (stored.dpr !== undefined && Math.abs(stored.dpr - dpr) > 0.01) {
    return null;
  }
  const finite = (v: Point) => v.every((n) => Number.isFinite(n));
  if (!finite(stored.pos)) return null;
  const sizeOk =
    !!stored.sized &&
    finite(stored.size) &&
    stored.size[0] >= RESTORE_FLOOR[0] * dpr &&
    stored.size[1] >= RESTORE_FLOOR[1] * dpr;
  // Without a size of the player's own the window opens at its fitted or declared size; only where it sat is kept.
  return {
    pos: stored.pos,
    size: sizeOk ? stored.size : undefined,
    sized: sizeOk,
    dpr: stored.dpr,
  };
}

/** The player resized this window in this session (a resize drag), or a saved size says they did. */
let userSized = false;
export function windowUserSized(): boolean {
  return userSized || !!geometryCache.get(windowKey)?.sized;
}

const geometryCache = new Map<string, StoredWindowGeometry | null>();
const geometryRequestCache = new Map<
  string,
  Promise<StoredWindowGeometry | null>
>();

async function readStoredGeometry(
  key: string,
): Promise<StoredWindowGeometry | null> {
  const query = storage.get(key).then((value) => {
    const geometry = usableStoredGeometry(
      value as StoredWindowGeometry | undefined,
      ratioNow(),
    );
    geometryCache.set(key, geometry);
    return geometry;
  });
  const timeout = new Promise<null>((resolve) => {
    setTimeout(() => resolve(null), 500);
  });
  return Promise.race([query, timeout]);
}

/** Begin the asynchronous storage lookup before the interface route mounts. */
export function prepareWindowGeometry(
  key: string | undefined,
): Promise<StoredWindowGeometry | null> | undefined {
  if (!key || geometryCache.has(key)) {
    return undefined;
  }
  let request = geometryRequestCache.get(key);
  if (!request) {
    request = readStoredGeometry(key).finally(() => {
      geometryRequestCache.delete(key);
    });
    geometryRequestCache.set(key, request);
  }
  return request;
}

let winsetRaf: number | undefined;
let pendingWinset: GeometryPayload = {};
let lastSentWinset: GeometryPayload = {};

/** Expends all stored winset calls in a single call. */
function flushWinset(): void {
  winsetRaf = undefined;

  const payload: GeometryPayload = {};
  if (pendingWinset.pos && pendingWinset.pos !== lastSentWinset.pos) {
    payload.pos = pendingWinset.pos;
  }
  if (pendingWinset.size && pendingWinset.size !== lastSentWinset.size) {
    payload.size = pendingWinset.size;
  }

  pendingWinset = {};

  if (payload.pos || payload.size) {
    Byond.winset(Byond.windowId, payload);
    lastSentWinset = { ...lastSentWinset, ...payload };
  }
}

function scheduleWinset(): void {
  if (winsetRaf !== undefined) {
    return;
  }
  winsetRaf = requestAnimationFrame(flushWinset);
}

function flushWinsetNow(): void {
  if (winsetRaf !== undefined) {
    cancelAnimationFrame(winsetRaf);
    winsetRaf = undefined;
  }
  flushWinset();
}

// Set the window key
export function setWindowKey(key: string): void {
  if (key !== windowKey) {
    // A pooled window page serves one interface after another: that the player sized the last one says nothing of this one.
    userSized = false;
  }
  windowKey = key;
}

// Get window position
export function getWindowPosition(): Point {
  return [window.screenLeft * ratioNow(), window.screenTop * ratioNow()];
}

/** Native-coordinate position observable without a BYOND winget round trip. */
export function getNativeWindowPosition(): Point {
  return vecAdd(getWindowPosition(), screenOffset) as Point;
}

// Get window size
export function getWindowSize(): Point {
  return [window.innerWidth * ratioNow(), window.innerHeight * ratioNow()];
}

/** Grow the window by `deltaCss` CSS pixels of height, keeping its width. */
export function growWindowHeight(deltaCss: number): void {
  const [width, height] = getWindowSize();
  const next = Math.round(height + deltaCss * ratioNow());
  logger.log(
    `fit: growing window ${height} -> ${next} (native px, ratio ${ratioNow()})`,
  );
  setWindowSizeBatched([width, next]);
}

/** Auto-fit: changes the window's height by a CSS-px delta (either sign); never marks the size as the player's. */
export function resizeWindowHeightBy(deltaCss: number): void {
  const [width, height] = getWindowSize();
  const next = Math.max(
    Math.round(50 * ratioNow()),
    Math.round(height + deltaCss * ratioNow()),
  );
  logger.log(`fit: window height ${height} -> ${next} (native px)`);
  setWindowSizeBatched([width, next]);
}

/** Auto-fit: changes the window's width and height by CSS-px deltas (either sign) in one resize; never marks the size as the player's. */
export function resizeWindowBy(deltaWidthCss: number, deltaHeightCss: number): void {
  const [width, height] = getWindowSize();
  const next: Point = [
    Math.max(Math.round(120 * ratioNow()), Math.round(width + deltaWidthCss * ratioNow())),
    Math.max(Math.round(50 * ratioNow()), Math.round(height + deltaHeightCss * ratioNow())),
  ];
  logger.log(
    `fit: window size ${width}x${height} -> ${next[0]}x${next[1]} (native px)`,
  );
  setWindowSizeBatched(next);
}

// Set window position
export function setWindowPosition(vec: Point): void {
  const byondPos = vecAdd(vec, screenOffset);
  Byond.winset(Byond.windowId, {
    pos: `${byondPos[0]},${byondPos[1]}`,
  });
}

function setWindowPositionBatched(vec: Point): void {
  const byondPos = vecAdd(vec, screenOffset);
  pendingWinset.pos = `${byondPos[0]},${byondPos[1]}`;
  scheduleWinset();
}

function setWindowSizeBatched(vec: Point): void {
  pendingWinset.size = `${vec[0]}x${vec[1]}`;
  scheduleWinset();
}

/** The largest side a recalled window keeps (physical px), whatever monitor it was sized on. */
const MAX_WINDOW_SIDE = 8000;

// Get screen position
function getScreenPosition(): Point {
  return [0 - screenOffset[0], 0 - screenOffset[1]];
}

/** The top-left of the screen this window is on (its available area), in the pixels window.screenLeft uses. */
function getScreenOrigin(): Point {
  const screen = window.screen as Screen & {
    availLeft?: number;
    availTop?: number;
  };
  return [
    (screen.availLeft ?? 0) * ratioNow(),
    (screen.availTop ?? 0) * ratioNow(),
  ];
}

// Get screen size
function getScreenSize(): Point {
  return [
    window.screen.availWidth * ratioNow(),
    window.screen.availHeight * ratioNow(),
  ];
}

/**
 * Moves an item to the top of the recents array, and keeps its length
 * limited to the number in `limit` argument.
 *
 * Uses a strict equality check for comparisons.
 *
 * Returns new recents and an item which was trimmed.
 */
export function touchRecents(
  recents: string[],
  touchedItem: string,
  limit = 50,
): [string[], string | undefined] {
  const nextRecents: string[] = [touchedItem];
  let trimmedItem: string | undefined;
  for (let i = 0; i < recents.length; i++) {
    const item = recents[i];
    if (item === touchedItem) {
      continue;
    }
    if (nextRecents.length < limit) {
      nextRecents.push(item);
    } else {
      trimmedItem = item;
    }
  }
  return [nextRecents, trimmedItem];
}

// Store window geometry in local storage
export async function storeWindowGeometry(): Promise<void> {
  logger.log('storing geometry');
  const geometry = {
    pos: getWindowPosition(),
    size: getWindowSize(),
    sized: windowUserSized(),
    dpr: ratioNow(),
  };
  geometryCache.set(windowKey, geometry);
  storage.set(windowKey, geometry);
  // A popped-out window's size is kept by the column page too (saved with its layout), so the next pop out opens at it.
  Byond.sendMessage('wm/geometry', {
    size: geometry.size.map(Math.round),
    pos: geometry.pos.map(Math.round),
  });
  // Update the list of stored geometries
  const [geometries, trimmedKey] = touchRecents(
    (await storage.get('geometries')) || [],
    windowKey,
  );
  if (trimmedKey) {
    storage.remove(trimmedKey);
  }
  storage.set('geometries', geometries);
}

type RecallOptions = Partial<{
  pos: Point;
  size: Point;
  locked: BooleanLike;
  scale: BooleanLike;
}>;

// Recall window geometry from local storage and apply it
export async function recallWindowGeometry(
  options: RecallOptions = {},
  preapplied?: ResolvedWindowGeometry,
): Promise<ResolvedWindowGeometry> {
  // The server's pre-applied geometry is where this interface was last revealed, not where the player left it: a window moved or sized
  // after its reveal would come back there. What the player kept (usableStoredGeometry) wins; the pre-applied one stands only without.
  if (preapplied) {
    const kept =
      geometryCache.get(windowKey) ??
      (await prepareWindowGeometry(windowKey)) ??
      geometryCache.get(windowKey) ??
      null;
    if (!kept) {
      // The server has already applied this exact native geometry while the
      // pooled shell was hidden. Preserve the normal scale/drag initialization,
      // but skip persistent storage and coordinate recomputation.
      if (!options.scale) {
        document.body.style.zoom = `${100 / window.devicePixelRatio}%`;
        document.documentElement.style.setProperty(
          '--scaling-amount',
          window.devicePixelRatio.toString(),
        );
      } else {
        document.body.style.zoom = '';
        document.documentElement.style.setProperty('--scaling-amount', null);
      }
      await setupDrag();
      return preapplied;
    }
    logger.log('kept geometry wins over the pre-applied one', {
      kept,
      preapplied,
    });
  }
  let geometry = geometryCache.get(windowKey);
  if (geometry === undefined) {
    geometry =
      (await prepareWindowGeometry(windowKey)) ??
      geometryCache.get(windowKey) ??
      null;
    geometryCache.set(windowKey, geometry);
  }
  if (geometry) {
    logger.log('recalled geometry:', geometry);
  }
  // options.pos is assumed to already be in display-pixels
  let pos = geometry?.pos || options.pos;
  let size = geometry?.size || options.size;
  // Convert size from css-pixels to display-pixels
  if (!geometry?.size && options.scale && size) {
    size = [size[0] * ratioNow(), size[1] * ratioNow()];
  }

  if (!options.scale) {
    document.body.style.zoom = `${100 / window.devicePixelRatio}%`;
    document.documentElement.style.setProperty(
      '--scaling-amount',
      window.devicePixelRatio.toString(),
    );
  } else {
    document.body.style.zoom = '';
    document.documentElement.style.setProperty('--scaling-amount', null);
  }

  // Wait until screen offset gets resolved
  await setupDrag();
  const areaAvailable = getScreenSize();
  const resolved: ResolvedWindowGeometry = {};
  // Resolve window size without mutating the native window yet. Size,
  // position, and visibility are committed together by revealWindow().
  if (size) {
    // Only a sanity cap: the window may have been sized on a larger second
    // monitor, and window.screen is just the monitor this page is on.
    size = [
      Math.min(MAX_WINDOW_SIDE, size[0]),
      Math.min(MAX_WINDOW_SIDE, size[1]),
    ];
    resolved.size = size;
  }
  // Set window position
  if (pos) {
    // Constraint window position if monitor lock was set in preferences.
    if (size && options.locked) {
      pos = constraintPosition(pos, size)[1];
    }
    const nativePos = vecAdd(pos, screenOffset);
    resolved.pos = [nativePos[0], nativePos[1]];
    // Set window position at the center of the screen.
  } else if (size) {
    const centeredPos = vecAdd(
      vecScale(areaAvailable, 0.5),
      vecScale(size, -0.5),
      vecScale(screenOffset, -1.0),
    );
    const nativePos = vecAdd(centeredPos, screenOffset);
    // Native window positions are integral. Sending half-pixels for odd window
    // sizes makes a subsequent winget verification disagree forever after the
    // client rounds them.
    resolved.pos = [Math.round(nativePos[0]), Math.round(nativePos[1])];
  }
  return resolved;
}

// Setup draggable window
export function setupDrag(): Promise<Point> {
  if (screenOffsetPromise) {
    return screenOffsetPromise;
  }
  // Calculate screen offset caused by the windows taskbar
  const windowPosition = getWindowPosition();

  const offsetQuery = Byond.winget(Byond.windowId, 'pos').then((pos): Point => {
    screenOffset = [pos.x - windowPosition[0], pos.y - windowPosition[1]];
    screenOffsetKnown = true;
    logger.debug('screen offset', screenOffset);
    return screenOffset;
  });
  const timeout = new Promise<Point>((resolve) => {
    setTimeout(() => resolve(screenOffset), 500);
  });
  screenOffsetPromise = Promise.race([
    offsetQuery.catch((error): Point => {
      logger.error('failed to query screen offset', error);
      return screenOffset;
    }),
    timeout,
  ]).then((offset) => {
    if (!screenOffsetKnown) {
      // A slow or failed query is not a measurement: the zero offset stands in
      // for now, and the query is asked again on the next use.
      screenOffsetPromise = undefined;
    }
    return offset;
  });
  return screenOffsetPromise;
}

/**
 * Constraints window position to safe screen area, accounting for safe
 * margins which could be a system taskbar.
 */
function constraintPosition(pos: Point, size: Point): [boolean, Point] {
  const screenPos = getScreenPosition();
  const screenSize = getScreenSize();
  const nextPos: Point = [pos[0], pos[1]];
  let relocated = false;

  for (let i = 0; i < 2; i++) {
    const leftBoundary = screenPos[i];
    const rightBoundary = screenPos[i] + screenSize[i];
    if (pos[i] < leftBoundary) {
      nextPos[i] = leftBoundary;
      relocated = true;
    } else if (pos[i] + size[i] > rightBoundary) {
      nextPos[i] = rightBoundary - size[i];
      relocated = true;
    }
  }
  return [relocated, nextPos];
}

// Start dragging the window
export function dragStartHandler(event): void {
  heldSize = getWindowSize();
  heldNative = undefined;
  driftLogged = false;
  // A new drag starts from what the window is now, not from what an earlier one sent.
  lastSentWinset = {};
  logger.log('drag start', {
    size: heldSize,
    pos: getWindowPosition(),
    ratio: ratioNow(),
  });
  Byond.winget(Byond.windowId, 'size')
    .then((got) => {
      if (dragging && got && Number.isFinite(got.x) && Number.isFinite(got.y)) {
        heldNative = `${got.x}x${got.y}`;
        logger.log('drag holds native size', heldNative);
      }
    })
    .catch(() => undefined);
  dragging = true;
  // The right-hand panel's left edge is a place to rest against; measured once as the drag begins.
  columnStops = [];
  columnRect = null;
  hintShown = false;
  mainBounds()
    .then((main) => measureColumn(main))
    .then((column) => {
      if (dragging && column) {
        columnStops = [column.x];
        columnRect = column;
      }
    })
    .catch(() => undefined);
  dragPointOffset = vecSubtract(
    [event.screenX * ratioNow(), event.screenY * ratioNow()],
    getWindowPosition(),
  ) as Point;
  // Focus click target
  (event.target as HTMLElement)?.focus();
  document.addEventListener('mousemove', dragMoveHandler);
  document.addEventListener('mouseup', dragEndHandler);
  dragMoveHandler(event);
}

// End dragging the window
function dragEndHandler(event): void {
  logger.log('drag end', {
    size: getWindowSize(),
    held: heldSize,
    ratio: ratioNow(),
  });
  dragMoveHandler(event);
  flushWinsetNow();
  document.removeEventListener('mousemove', dragMoveHandler);
  document.removeEventListener('mouseup', dragEndHandler);
  dragging = false;
  sendDropHint(null);
  storeWindowGeometry();
  dockIfOverPanel([event.screenX * ratioNow(), event.screenY * ratioNow()]);
}

/** How much of a window must lie over the column for it to dock: this share of its area, or of its width. */
export const DOCK_OVERLAP = 0.6;

/**
 * Whether a window at `win` (its own rect, screen pixels) is mostly over
 * the column: at least DOCK_OVERLAP of its area or of its width overlaps
 * `column`. The cursor does not count, so a big window docks only when
 * most of it is in, a small one when it is in.
 */
export function overlapsColumn(column: Rect, win: Rect): boolean {
  if (win.w <= 0 || win.h <= 0) return false;
  const w =
    Math.min(win.x + win.w, column.x + column.w) - Math.max(win.x, column.x);
  const h =
    Math.min(win.y + win.h, column.y + column.h) - Math.max(win.y, column.y);
  if (w <= 0 || h <= 0) return false;
  return (w * h) / (win.w * win.h) >= DOCK_OVERLAP || w / win.w >= DOCK_OVERLAP;
}

/**
 * Whether a drop of the window at `win` is worth asking the server about:
 * mostly over the column (overlapsColumn), or always when the column could
 * not be measured (the page then decides).
 */
export function dropNeedsCheck(column: Rect | null, win: Rect): boolean {
  return !column || overlapsColumn(column, win);
}

/** The window's own rect: its place and size (screen pixels). */
function windowRect(): Rect {
  const [x, y] = getWindowPosition();
  const [w, h] = getWindowSize();
  return { x, y, w, h };
}

/**
 * A floating window's titlebar drag ended: when most of the window is over
 * the right-hand column, the server asks the column's page where in its
 * window list the point falls, and docks the window there
 * (doc/rewrite/proposals/window_system.md section 12). A drop anywhere else
 * sends nothing, and a window that may not dock (config.window.dockable
 * false: character setup, the lobby, admin tools) never asks.
 */
async function dockIfOverPanel(pointer: [number, number]): Promise<void> {
  if (!store.get(configAtom)?.window?.dockable) {
    return;
  }
  const column = await measureColumn(await mainBounds());
  if (!dropNeedsCheck(column, windowRect())) {
    logger.log('drop outside the column', pointer);
    return;
  }
  Byond.sendMessage('wm/dropped', {
    pointer: pointInColumn(column, pointer),
  });
}

/**
 * The point the column page judges: the page decides where in its list a
 * point falls, and the window's overlap has already decided, so the point
 * is the pointer held inside the column. The drop and the drop hint send
 * the same point, so they name the same index.
 */
export function pointInColumn(
  column: Rect | null,
  pointer: [number, number],
): { x: number; y: number } {
  const [px, py] = column
    ? [
        Math.min(Math.max(pointer[0], column.x), column.x + column.w),
        Math.min(Math.max(pointer[1], column.y), column.y + column.h),
      ]
    : pointer;
  return { x: Math.round(px), y: Math.round(py) };
}

/** Whether the drop hint is up for a drag now: the column is known and most of the window is over it. */
export function hintWanted(column: Rect | null, win: Rect): boolean {
  return !!column && overlapsColumn(column, win);
}

/** Tells the column page where the dragged window would land (a point), or that there is no landing (null). Sent only on a change of shown or hidden, and on each new point. */
function sendDropHint(point: { x: number; y: number } | null): void {
  if (!point && !hintShown) return;
  hintShown = !!point;
  Byond.sendMessage('wm/drophint', { pointer: point });
}

/** While a drag runs: shows the page's drop hint when the window may dock and most of it is over the column, else takes it down. */
function updateDropHint(win: Rect, pointer: [number, number]): void {
  if (
    !store.get(configAtom)?.window?.dockable ||
    !hintWanted(columnRect, win)
  ) {
    sendDropHint(null);
    return;
  }
  sendDropHint(pointInColumn(columnRect, pointer));
}

// Move the window while dragging
function dragMoveHandler(event: MouseEvent): void {
  if (!dragging) {
    return;
  }
  event.preventDefault();
  const pos = snapToScreen(
    vecSubtract(
      [event.screenX * ratioNow(), event.screenY * ratioNow()],
      dragPointOffset,
    ) as Point,
    heldSize,
    getScreenSize(),
    undefined,
    getScreenOrigin(),
    columnStops,
  );
  // Only the place moves. When the window no longer has the size the drag began with (the system rescaled it on a monitor of another
  // density), its size is put back in the same transaction.
  const frame = dragFrame(pos, heldSize, getWindowSize());
  setWindowPositionBatched(pos);
  updateDropHint({ x: pos[0], y: pos[1], w: heldSize[0], h: heldSize[1] }, [
    event.screenX * ratioNow(),
    event.screenY * ratioNow(),
  ]);
  if (frame.drift) {
    if (!driftLogged) {
      driftLogged = true;
      logger.log('drag: size drifted, restoring', {
        held: heldSize,
        now: getWindowSize(),
        ratio: ratioNow(),
      });
    }
    pendingWinset.size = heldNative ?? frame.size;
    // The window no longer matches what was last sent, so the size goes out even if it equals that.
    lastSentWinset = { ...lastSentWinset, size: undefined };
    scheduleWinset();
  }
}

/**
 * The smallest size (physical px) a resize drag may reach: the rendered content's own minimum (a window shrunk under it cuts its
 * content off), never past where the window already is (layouts/fitWindow.ts resizeLimit).
 */
function resizeMinimum(current: Point): Point {
  const ratio = ratioNow();
  let min: { width: number; height: number } | null = null;
  try {
    min = measureMinSize(document, window.innerWidth);
  } catch (error) {
    logger.error('failed to measure the window minimum', error);
  }
  const limit = (
    measured: number | undefined,
    now: number,
    floor: number,
    screen: number,
  ) => Math.round(resizeLimit(measured, now / ratio, floor, screen) * ratio);
  const result: Point = [
    limit(min?.width, current[0], RESTORE_FLOOR[0], window.screen.availWidth),
    limit(min?.height, current[1], RESTORE_FLOOR[1], window.screen.availHeight),
  ];
  logger.log('resize minimum', { content: min, limit: result, ratio });
  return result;
}

/**
 * Where (native pixels) a window of `size` (physical px) sits centred over the play area: the main window's client area left of the
 * right-hand column, kept on the screen. Null when the main window cannot be measured (the caller keeps its own placement).
 */
export async function centerOverMap(size: Point): Promise<Point | null> {
  const main = await mainBounds();
  if (!main) {
    return null;
  }
  const column = await measureColumn(main);
  await setupDrag();
  const origin = getScreenOrigin();
  const area = mapRect(main.client, column);
  const [x, y] = centeredIn(area, size, {
    x: origin[0],
    y: origin[1],
    w: getScreenSize()[0],
    h: getScreenSize()[1],
  });
  logger.log('centred over the map', { area, size, at: [x, y] });
  return vecAdd([x, y], screenOffset) as Point;
}

// Start resizing the window
export const resizeStartHandler =
  (x: number, y: number) =>
  (event: MouseEvent): void => {
    resizeMatrix = [x, y];
    logger.log('resize start', resizeMatrix);
    sizedBeforeResize = userSized;
    userSized = true;
    resizing = true;
    dragPointOffset = vecSubtract(
      [event.screenX * ratioNow(), event.screenY * ratioNow()],
      getWindowPosition(),
    ) as Point;
    initialSize = getWindowSize();
    resizeMin = resizeMinimum(initialSize);
    // Focus click target
    (event.target as HTMLElement)?.focus();
    document.addEventListener('mousemove', resizeMoveHandler);
    document.addEventListener('mouseup', resizeEndHandler);
    resizeMoveHandler(event);
  };

// End resizing the window
function resizeEndHandler(event: MouseEvent): void {
  logger.log('resize end', size);
  resizeMoveHandler(event);
  flushWinsetNow();
  document.removeEventListener('mousemove', resizeMoveHandler);
  document.removeEventListener('mouseup', resizeEndHandler);
  resizing = false;
  // A grip pressed and released without moving is not a size the player chose: the fit keeps following the content.
  if (
    size &&
    Math.abs(size[0] - initialSize[0]) <= 3 &&
    Math.abs(size[1] - initialSize[1]) <= 3
  ) {
    userSized = sizedBeforeResize;
  }
  storeWindowGeometry();
}

// Move the window while resizing
function resizeMoveHandler(event: MouseEvent): void {
  if (!resizing) {
    return;
  }
  event.preventDefault();
  const currentOffset = vecSubtract(
    [event.screenX * ratioNow(), event.screenY * ratioNow()],
    getWindowPosition(),
  );
  const delta = vecSubtract(currentOffset, dragPointOffset);
  // Extra 1x1 area is added to ensure the browser can see the cursor
  size = vecAdd(initialSize, vecMultiply(resizeMatrix, delta), [1, 1]) as [
    number,
    number,
  ];
  // Sane window size values
  size[0] = Math.max(size[0], resizeMin[0]);
  size[1] = Math.max(size[1], resizeMin[1]);
  setWindowSizeBatched(size);
}
