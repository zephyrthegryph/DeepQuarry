/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { WindowGeometryStore } from './geometryStore';
export { usableStoredGeometry } from './geometryStore';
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
let dragSequence = 0;
let dragOrigin: Point;
let moved = false;
/** The column's screen rect, measured as the drag began, and whether the page is showing its drop hint now. */
let columnRect: Rect | null = null;
let hintShown = false;
let screenOffset: Point = [0, 0];
let screenOffsetPromise: Promise<Point> | undefined;
let screenOffsetKnown = false;
let dragPointOffset: Point;
let resizeMatrix: Point;
let initialSize: Point;
let resizeOrigin: Point;
let resizeMoved = false;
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

/** The player resized this window in this session (a resize drag), or a saved size says they did. */
let userSized = false;
// A prompt's position belongs to the interface, its size only to this invocation.
let sizeGeneration: number | undefined;
export function windowUserSized(): boolean {
  return (
    userSized ||
    (sizeGeneration === undefined &&
      !!geometries.current(windowKey, ratioNow())?.sized)
  );
}

const geometries = new WindowGeometryStore(
  typeof window.BroadcastChannel === 'function'
    ? new window.BroadcastChannel('tgui-window-geometry')
    : undefined,
);
let opening = 0;
let activeGeneration: number | undefined;
let requestedPosition: Point | undefined;

// One route can be ahead of its layout, including when storage replies
// before the JS module arrives. Only consume that read for the same opening.
let prepared:
  | {
      key: string;
      generation?: number;
      result: ReturnType<WindowGeometryStore['prepare']>;
    }
  | undefined;
export function prepareWindowGeometry(key?: string, generation?: number) {
  if (!key) return;
  const result = geometries.prepare(key);
  prepared = { key, generation, result };
  return result;
}

export function windowPositionSaved() {
  return !!geometries.current(windowKey, ratioNow())?.pos;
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
export function setWindowKey(
  key: string,
  fitGeneration?: number,
  generation?: number,
): void {
  if (
    key !== windowKey ||
    fitGeneration !== sizeGeneration ||
    generation !== activeGeneration
  ) {
    activeGeneration = generation;
    opening++;
    lastSentWinset = {};
    if (resizing || dragging) {
      document.removeEventListener('mousemove', resizeMoveHandler);
      document.removeEventListener('mouseup', resizeEndHandler);
      document.removeEventListener('mousemove', dragMoveHandler);
      document.removeEventListener('mouseup', dragEndHandler);
      resizing = dragging = false;
      pendingWinset = {};
    }
    // A pooled window page serves one interface after another: that the player sized the last one says nothing of this one.
    userSized = false;
  }
  windowKey = key;
  sizeGeneration = fitGeneration;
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
export function resizeWindowBy(
  deltaWidthCss: number,
  deltaHeightCss: number,
): void {
  const [width, height] = getWindowSize();
  const next: Point = [
    Math.max(
      Math.round(120 * ratioNow()),
      Math.round(width + deltaWidthCss * ratioNow()),
    ),
    Math.max(
      Math.round(50 * ratioNow()),
      Math.round(height + deltaHeightCss * ratioNow()),
    ),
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
  requestedPosition = vec;
  const byondPos = vecAdd(vec, screenOffset);
  pendingWinset.pos = `${byondPos[0]},${byondPos[1]}`;
  scheduleWinset();
}

function setWindowSizeBatched(vec: Point): Point {
  const frame = fitWorkArea(getWindowPosition(), vec);
  if (frame.moved) {
    setWindowPositionBatched(frame.pos);
  }
  vec = frame.size;
  pendingWinset.size = `${vec[0]}x${vec[1]}`;
  scheduleWinset();
  return vec;
}

/** The largest side a recalled window keeps (physical px), whatever monitor it was sized on. */
const MAX_WINDOW_SIDE = 8000;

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

// Moving a window never replaces a manual size with an auto-fit or monitor clamp.
export async function storeWindowGeometry(
  position = getWindowPosition(),
  requestedSize?: Point,
): Promise<void> {
  const key = windowKey;
  const dpr = ratioNow();
  const previous = geometries.current(key, dpr);
  const manual = requestedSize ?? (previous?.sized ? previous.size : undefined);
  const geometry = {
    pos: position,
    size: manual ?? getWindowSize(),
    sized: !!manual,
    dpr,
  };
  const writing = geometries.save(key, geometry);
  Byond.sendMessage('wm/geometry', {
    generation: store.get(configAtom).window?.generation,
    size: geometry.size.map(Math.round),
    pos: geometry.pos.map(Math.round),
  });
  await writing;
}

type RecallOptions = Partial<{
  pos: Point;
  size: Point;
  locked: BooleanLike;
  scale: BooleanLike;
  sizing: 'content' | 'persistent' | 'prompt' | 'fixed';
}>;

// Recall window geometry from local storage and apply it
export async function recallWindowGeometry(
  options: RecallOptions = {},
): Promise<ResolvedWindowGeometry> {
  const key = windowKey;
  const token = opening;
  const pending = prepared;
  prepared = undefined;
  const read =
    pending?.key === key && pending.generation === activeGeneration
      ? pending.result
      : geometries.prepare(key);
  // Keep a slow read alive for the next opening without blocking first paint.
  if (!geometries.synchronized(key)) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    await Promise.race([
      read,
      new Promise<void>((resolve) => {
        timer = setTimeout(resolve, 48);
      }),
    ]);
    clearTimeout(timer);
  }
  if (windowKey !== key || token !== opening) return {};
  const geometry = geometries.current(key, ratioNow());
  if (geometry) {
    logger.log('recalled geometry:', geometry);
  }
  // options.pos is assumed to already be in display-pixels
  let pos = geometry?.pos || options.pos;
  const savedSize =
    options.sizing === 'fixed' ||
    (options.sizing === 'persistent' && !geometry?.sized)
      ? undefined
      : sizeGeneration === undefined || userSized
        ? geometry?.size
        : undefined;
  let size = savedSize || options.size;
  // Convert size from css-pixels to display-pixels
  if (!savedSize && options.scale && size) {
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
    size = fitWorkArea(getScreenOrigin(), size).size;
    resolved.size = size;
  }
  // Set window position
  if (pos) {
    pos = fitWorkArea(pos, size ?? getWindowSize()).pos;
    const nativePos = vecAdd(pos, screenOffset);
    resolved.pos = [nativePos[0], nativePos[1]];
    // Set window position at the center of the screen.
  } else if (size) {
    const centeredPos = vecAdd(
      vecScale(areaAvailable, 0.5),
      vecScale(size, -0.5),
      getScreenOrigin(),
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

  let active = true;
  let timer: ReturnType<typeof setTimeout>;
  const offsetQuery = Byond.winget(Byond.windowId, 'pos').then((pos): Point => {
    // A fresh hidden browser can return an empty position. A stale or
    // non-finite measurement would break every future reveal in this shell.
    if (
      !active ||
      !Number.isFinite(pos?.x) ||
      !Number.isFinite(pos?.y) ||
      !windowPosition.every(Number.isFinite)
    )
      return screenOffset;
    screenOffset = [pos.x - windowPosition[0], pos.y - windowPosition[1]];
    screenOffsetKnown = true;
    logger.debug('screen offset', screenOffset);
    return screenOffset;
  });
  const timeout = new Promise<Point>((resolve) => {
    timer = setTimeout(() => resolve(screenOffset), 50);
  });
  screenOffsetPromise = Promise.race([
    offsetQuery.catch((error): Point => {
      logger.error('failed to query screen offset', error);
      return screenOffset;
    }),
    timeout,
  ]).then((offset) => {
    active = false;
    clearTimeout(timer);
    if (!screenOffsetKnown) {
      // A slow or failed query is not a measurement: the zero offset stands in
      // for now, and the query is asked again on the next use.
      screenOffsetPromise = undefined;
    }
    return offset;
  });
  return screenOffsetPromise;
}

/** Fit stored, dragged and auto-sized windows in physical screen pixels. */
export function fitWorkArea(
  pos: Point,
  requested: Point,
  origin = getScreenOrigin(),
  available = getScreenSize(),
) {
  const size: Point = [...requested];
  const next: Point = [...pos];
  for (let i = 0; i < 2; i++) {
    const limit = Math.floor(available[i]) || MAX_WINDOW_SIDE;
    size[i] = Math.max(1, Math.min(Math.round(requested[i]), limit));
    const start = Math.round(origin[i]);
    next[i] = Math.max(
      start,
      Math.min(Math.round(pos[i]), start + limit - size[i]),
    );
  }
  return { pos: next, size, moved: next[0] !== pos[0] || next[1] !== pos[1] };
}

/** The reveal may have grown after recall or moved under the pointer. */
export function fitNativeFrame(
  frame: ResolvedWindowGeometry,
): ResolvedWindowGeometry {
  if (!frame.size) return frame;
  const pos = frame.pos
    ? (vecSubtract(frame.pos, screenOffset) as Point)
    : getWindowPosition();
  const fitted = fitWorkArea(pos, frame.size);
  return {
    size: fitted.size,
    pos: vecAdd(fitted.pos, screenOffset) as Point,
  };
}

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
  requestedPosition = undefined;
  dragging = true;
  moved = false;
  dragOrigin = [event.screenX, event.screenY];
  const sequence = ++dragSequence;
  columnRect = null;
  hintShown = false;
  mainBounds()
    .then(measureColumn)
    .then((column) => {
      if (dragging && sequence === dragSequence && column) {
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
  if (!moved) return;
  void storeWindowGeometry(requestedPosition);
  dockIfOverPanel([event.screenX * ratioNow(), event.screenY * ratioNow()]);
}

/** Only the seam between the map and the column accepts a dock. */
const SEAM_ZONE_CSS = 24;

export function pointerOverDock(
  column: Rect | null,
  pointer: [number, number],
  ratio: number,
): boolean {
  if (!column || column.w <= 0 || column.h <= 0) return false;
  const zone = SEAM_ZONE_CSS * ratio;
  return (
    pointer[0] >= column.x - zone &&
    pointer[0] <= column.x + Math.min(zone, column.w) &&
    pointer[1] >= column.y &&
    pointer[1] <= column.y + column.h
  );
}

/** The column page chooses the insertion index from the same screen point as the hint. */
async function dockIfOverPanel(pointer: [number, number]): Promise<void> {
  const shell = store.get(configAtom)?.window;
  if (!shell?.dockable) return;
  const column = columnRect ?? (await measureColumn(await mainBounds()));
  if (shell.generation !== store.get(configAtom)?.window?.generation) return;
  if (!pointerOverDock(column, pointer, ratioNow())) {
    logger.log('drop outside the panel', pointer);
    return;
  }
  Byond.sendMessage('wm/dropped', {
    generation: shell.generation,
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

/** Tells the column page where the dragged window would land (a point), or that there is no landing (null). Sent only on a change of shown or hidden, and on each new point. */
function sendDropHint(point: { x: number; y: number } | null): void {
  if (!point && !hintShown) return;
  hintShown = !!point;
  Byond.sendMessage('wm/drophint', {
    pointer: point,
    generation: store.get(configAtom).window?.generation,
  });
}

/** While a drag runs: shows the page's drop hint only while the window may dock and the pointer is over the panel, else takes it down. */
function updateDropHint(pointer: [number, number]): void {
  if (
    !store.get(configAtom)?.window?.dockable ||
    !pointerOverDock(columnRect, pointer, ratioNow())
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
  if (!moved) {
    const dx = event.screenX - dragOrigin[0];
    const dy = event.screenY - dragOrigin[1];
    if (Math.hypot(dx, dy) < 4) return;
    moved = true;
  }
  const pos = snapToScreen(
    vecSubtract(
      [event.screenX * ratioNow(), event.screenY * ratioNow()],
      dragPointOffset,
    ) as Point,
    heldSize,
    getScreenSize(),
    undefined,
    getScreenOrigin(),
  );
  // Only the place moves. When the window no longer has the size the drag began with (the system rescaled it on a monitor of another
  // density), its size is put back in the same transaction.
  const frame = dragFrame(pos, heldSize, getWindowSize());
  setWindowPositionBatched(fitWorkArea(pos, heldSize).pos);
  updateDropHint([event.screenX * ratioNow(), event.screenY * ratioNow()]);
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
    if (document.documentElement.dataset.tguiAutofit !== 'off')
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
export async function measureMapArea(): Promise<Rect | null> {
  const main = await mainBounds();
  if (!main) return null;
  return mapRect(main.client, await measureColumn(main));
}

export async function centerOverMap(
  size: Point,
  measurement = measureMapArea(),
): Promise<Point | null> {
  // A missing winget response must not strand a keyboard-opened menu.
  const area = await Promise.race([
    measurement,
    new Promise<null>((resolve) => setTimeout(() => resolve(null), 100)),
  ]);
  if (!area) return null;
  await setupDrag();
  const origin = getScreenOrigin();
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
    requestedPosition = undefined;
    resizing = true;
    resizeOrigin = [event.screenX, event.screenY];
    resizeMoved = false;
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
  if (!resizeMoved) {
    userSized = sizedBeforeResize;
    return;
  }
  void storeWindowGeometry(requestedPosition, size);
}

// Move the window while resizing
function resizeMoveHandler(event: MouseEvent): void {
  if (!resizing) {
    return;
  }
  event.preventDefault();
  // Use pointer travel, independent of the native frame lagging or being
  // repositioned by the work-area clamp. Leave the other axis unchanged.
  const delta = vecMultiply(
    resizeMatrix,
    vecScale(
      vecSubtract([event.screenX, event.screenY], resizeOrigin),
      ratioNow(),
    ),
  );
  if (!resizeMoved && Math.abs(delta[0]) <= 3 && Math.abs(delta[1]) <= 3)
    return;
  resizeMoved = true;
  size = vecAdd(initialSize, delta) as Point;
  // Sane window size values
  size[0] = Math.max(size[0], resizeMin[0]);
  size[1] = Math.max(size[1], resizeMin[1]);
  size = setWindowSizeBatched(size);
}
