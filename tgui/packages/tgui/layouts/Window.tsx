/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import {
  type ComponentProps,
  type PropsWithChildren,
  type ReactNode,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';
import { UI_DISABLED, UI_INTERACTIVE } from 'tgui/constants';
import { type Box, Button, KeyListener } from 'tgui-core/components';
import type { KeyEvent } from 'tgui-core/events';
import { KEY_ALT, KEY_ESCAPE } from 'tgui-core/keycodes';
import { type BooleanLike, classes } from 'tgui-core/react';
import { decodeHtmlEntities } from 'tgui-core/string';
import { useBackend } from '../backend';
import {
  centerOverMap as centerOverMapPlace,
  measureMapArea,
  dragStartHandler,
  fitNativeFrame,
  type ResolvedWindowGeometry,
  recallWindowGeometry,
  resizeStartHandler,
  resizeWindowBy,
  resizeWindowHeightBy,
  setWindowKey,
  setWindowPosition,
  windowPositionSaved,
  storeWindowGeometry,
  windowUserSized,
} from '../drag';
import { EmbeddedContext } from '../embedded';
import { suspendStart } from '../events/handlers/suspense';
import { configAtom, store } from '../events/store';
import { parseFloatAt, placeUnder } from '../floatPlacement';
import { listenForKeyEvents } from '../hotkeys';
import { createLogger } from '../logging';
import { profileStartup } from '../profiling/hooks';
import { profileTransition } from '../profiling/transitions';
import {
  claimReveal,
  hasRevealed,
  isProfiling,
  revealWindow,
  traceAlpha,
} from '../reveal';
import { getStaticWindowGeometry } from '../windowGeometry';
import { resolveTheme, useConsoleScanlines } from './consoleTheme';
import {
  FIT_MIN_HEIGHT,
  fitTarget,
  fitWidthDelta,
  fitWidthTarget,
  measureFitHeight,
  measureFitWidth,
  measureMinSize,
  raiseToContent,
} from './fitWindow';
import { focusPromptInput } from './focusInput';
import { Layout } from './Layout';
import { TitleBar } from './TitleBar';

const logger = createLogger('Window');
const DEFAULT_SIZE: [number, number] = [400, 600];
let resetPositionSubscribed = false;

let floatDoneSubscribed = false;

/** The column page finished a live drag of this window (it floated with the button down): its place is kept like any other drag's. */
function ensureFloatDoneSubscription(): void {
  if (floatDoneSubscribed) return;
  floatDoneSubscribed = true;
  Byond.subscribeTo('floatdone', (payload) => {
    if (payload?.generation !== store.get(configAtom).window?.generation)
      return;
    logger.log('live float drag done, storing geometry');
    storeWindowGeometry();
  });
}

function ensureResetPositionSubscription(): void {
  if (resetPositionSubscribed) return;
  resetPositionSubscribed = true;
  Byond.subscribeTo('resetposition', () => {
    setWindowPosition([0, 0]);
    void storeWindowGeometry([0, 0]);
  });
}

type Props = Partial<{
  buttons: ReactNode;
  canClose: BooleanLike;
  height: number;
  geometryScope: string;
  /** Persistent windows scroll inside the saved frame. Content follows measurements,
   * prompt refits per opening, fixed ignores saved sizes. Embedded frames belong to the column. */
  sizing: 'persistent' | 'content' | 'prompt' | 'fixed';
  theme: string;
  title: string;
  width: number;
  fitted: boolean;
  /** The page draws the window's frame (the chat): the title bar has no status icon, border or glow of its own. */
  framed: boolean;
  /** An out-of-world window (menu, settings, character setup): never gated by distance or state, so the title bar shows no status eye. */
  hideStatus: boolean;
  /** A prompt: once the window is shown, the keyboard focus goes to its entry field (see focusInput.ts), so Enter submits at once. */
  focusInput: boolean;
  /**
   * Fit the window's height to its content (default on; see fitWindow.ts measureFitHeight): on open and whenever the content
   * changes, clamped to the screen, never after the player resized the window. Off for a window whose content fills
   * whatever it is given (a camera or map view).
   */
  autoFit: boolean;
  /** Refit each new prompt, even if the player resized a previous prompt of this interface. */
  fitPerOpen: boolean;
  /**
   * A window whose content changes shape by tab or page names the one on show here. Each time it changes the window refits its
   * width as well as its height to the new content (and one the player sized is only raised to the content's minimum, never
   * shrunk). Without it the width is fitted on open only.
   */
  fitKey: string;
  /** The shortest the auto-fit may make the window (CSS px of window height). */
  minHeight: number;
  /** Opens centred over the play area (the map pane, not the whole main window or the screen), whatever place was kept for it. */
  centerOverMap: boolean;
  scrollbars: boolean;
}> &
  PropsWithChildren;

/**
 * A tgui window. In its own native window it is the full frame (title bar,
 * geometry, reveal, resize); embedded in the right-hand column's page
 * (EmbeddedInterface) it is only its content, and the column's window manager
 * draws the frame, as it does for the chat and the stat panel.
 */
export function Window(props: Props) {
  return useContext(EmbeddedContext) ? (
    <EmbeddedWindow {...props} />
  ) : (
    <NativeWindow {...props} />
  );
}

function EmbeddedWindow(props: Props) {
  const { theme, children } = props;
  const autoFit = props.sizing
    ? props.sizing === 'content' || props.sizing === 'prompt'
    : props.autoFit !== false;
  const { config } = useBackend();
  // No useConsoleScanlines: it sets a page-wide variable, and the column page keeps its own.
  const showDimmer =
    config.user &&
    (config.user.observer
      ? config.status < UI_DISABLED
      : config.status < UI_INTERACTIVE);
  const readOnly = !!config.user?.observer && config.status < UI_INTERACTIVE;
  return (
    <Layout
      className={classes([
        'Window',
        'Window--embedded',
        readOnly && 'Window--readonly',
      ])}
      theme={theme}
    >
      {/* data-autofit: the column fits a docked entry to its content unless the window keeps its size (Column.tsx). */}
      <div className="Window__rest" data-autofit={autoFit ? undefined : 'off'}>
        {children}
        {showDimmer && <div className="Window__dimmer" />}
      </div>
    </Layout>
  );
}

/**
 * Runs `measure` in the window's own layout, not the narrow one (styles/kit/narrow.scss): the narrow layout is for a window squeezed
 * below what the measures here give.
 */
function inWideLayout<T>(measure: () => T): T {
  const root = document.documentElement;
  const wasNarrow = root.classList.contains('tgui-narrow');
  root.classList.remove('tgui-narrow');
  try {
    return measure();
  } finally {
    if (wasNarrow) root.classList.add('tgui-narrow');
  }
}

/** The opening size (CSS px) a window fits to: its content's width and then its height at that width, clamped to the screen. */
function openingFit(
  declaredWidth: number,
  minHeight?: number,
): [number, number] | null {
  return inWideLayout(() => openingFitIn(declaredWidth, minHeight));
}

/**
 * A window size (physical px) raised to what the rendered content needs at that width (measureMinSize), so no recalled, kept or
 * declared size opens with the content cut off. The size itself when it holds the content or the window cannot be measured.
 */
function raisedToContent(size: [number, number]): [number, number] {
  const dpr = window.devicePixelRatio || 1;
  const css: [number, number] = [size[0] / dpr, size[1] / dpr];
  const min = inWideLayout(() => measureMinSize(document, css[0]));
  const screen: [number, number] = [
    Math.floor((window.screen?.availWidth || 1920) * 0.9),
    Math.floor((window.screen?.availHeight || 1080) * 0.9),
  ];
  const raised = raiseToContent(css, min, screen);
  if (raised[0] === css[0] && raised[1] === css[1]) return size;
  logger.log('raised to its content', { from: css, to: raised, min });
  return [Math.round(raised[0] * dpr), Math.round(raised[1] * dpr)];
}

/** What Escape does in a window: close it, as its close button does, unless the page already took the key. */
export function escapeClosesWindow(key: KeyEvent, canClose: boolean): boolean {
  return (
    canClose &&
    key.isDown() &&
    key.code === KEY_ESCAPE &&
    !key.hasModifierKeys() &&
    !key.repeat &&
    !key.event.defaultPrevented
  );
}

/**
 * Escape closes the focused window. An unconsumed press in a fitted pane can run the configured game macro. A fitted window has no title bar or close button of its own (the lobby, the chat, the side panel
 * sit in a pane of the main window), so Escape never closes it: closing the lobby's pane left the new-player screen blank. A focused input
 * commits buffered changes on blur before the window suspends.
 */
function EscapeCloses({ canClose }: { canClose: boolean }) {
  useEffect(() => {
    if (!canClose) return;
    const closeEditor = (event: KeyboardEvent) => {
      if (
        (event.key !== 'Escape' && event.keyCode !== 27) ||
        event.repeat ||
        event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        event.shiftKey ||
        event.defaultPrevented ||
        !(event.target instanceof HTMLElement) ||
        !event.target.matches('input, textarea, [contenteditable=true]')
      )
        return;
      event.preventDefault();
      event.stopPropagation();
      // Blur first so buffered fields send their edit before the close request.
      event.target.blur();
      suspendStart();
    };
    window.addEventListener('keydown', closeEditor, true);
    return () => window.removeEventListener('keydown', closeEditor, true);
  }, [canClose]);
  useEffect(
    () =>
      listenForKeyEvents((key) => {
        if (!escapeClosesWindow(key, canClose)) return;
        key.event.preventDefault();
        const config = store.get(configAtom);
        // Native focus can arrive before the transparent shell has painted.
        if (
          config.interface?.name === 'EscapeMenu' &&
          config.window?.native_shell &&
          !hasRevealed(config.window.generation)
        )
          return;
        logger.log('escape: closing the window');
        suspendStart();
      }),
    [canClose],
  );
  return null;
}

function openingFitIn(
  declaredWidth: number,
  minHeight?: number,
): [number, number] | null {
  const want = measureFitWidth(document);
  if (!want) return null;
  const screenW = Math.floor((window.screen?.availWidth || 1920) * 0.9);
  const screenH = Math.floor((window.screen?.availHeight || 1080) * 0.9);
  const w = fitWidthTarget(want, declaredWidth, screenW);
  const h = measureFitHeight(document, 0, w);
  if (h === null) return null;
  return [w, Math.min(screenH, Math.max(minHeight ?? FIT_MIN_HEIGHT, h))];
}

function NativeWindow(props: Props) {
  const {
    canClose = true,
    theme,
    title,
    children,
    buttons,
    width: requestedWidth,
    height: requestedHeight,
    geometryScope,
    fitted,
    framed,
    hideStatus,
    focusInput,
    autoFit: legacyFit = true,
    fitPerOpen: legacyPrompt,
    sizing = legacyPrompt ? 'prompt' : legacyFit ? 'content' : 'persistent',
    fitKey,
    minHeight,
    centerOverMap,
    scrollbars = true,
  } = props;

  const autoFit = sizing === 'content' || sizing === 'prompt';
  const fitPerOpen = sizing === 'prompt';
  const { config, suspended, debug } = useBackend();
  const [revealedGeometry, setRevealedGeometry] = useState(false);
  const baseKey =
    config.window?.key ?? config.interface?.name ?? Byond.windowId;
  const geometryKey = geometryScope ? `${baseKey}/${geometryScope}` : baseKey;
  // The width the window opened at for its content (its fitted width, else its declared one). Narrower than that, the
  // player has squeezed it: the page takes the narrow layout (styles/kit/narrow.scss, :root.tgui-narrow).
  const intrinsicWidth = useRef<number | undefined>(undefined);
  useEffect(() => {
    const update = () => {
      const want = intrinsicWidth.current ?? requestedWidth ?? 0;
      document.documentElement.classList.toggle(
        'tgui-narrow',
        want > 0 && window.innerWidth + 4 < want,
      );
    };
    update();
    window.addEventListener('resize', update);
    return () => {
      window.removeEventListener('resize', update);
      document.documentElement.classList.remove('tgui-narrow');
    };
  }, [requestedWidth, revealedGeometry]);
  useConsoleScanlines(resolveTheme(theme));
  const defaultGeometry = getStaticWindowGeometry(config?.interface?.name);
  const width = requestedWidth ?? defaultGeometry?.width;
  const height = requestedHeight ?? defaultGeometry?.height;

  // Native pooled shells are hidden by the server before their payload is sent,
  // so they can apply geometry in the first commit. Legacy windows retain the
  // defensive second commit after the browser itself has issued the hide.
  const [isReadyToRender, setIsReadyToRender] = useState(
    Boolean(config?.window?.native_shell),
  );

  // We need to set the window to be invisible before we can set its geometry
  // Otherwise, we get a flicker effect when the window is first rendered
  useLayoutEffect(() => {
    // Claim during the layout-effect phase, before the route wrapper's passive
    // effect can perform its no-geometry fallback reveal.
    claimReveal();
    // An asset arrival replaces the loading contents of the current frame.
    if (config?.window?.native_shell && hasRevealed(config.window.generation))
      return;
    profileTransition('layout-hide-start');
    if (config?.window?.native_shell) {
      traceAlpha(0, 'layout-hide');
      Byond.winset(Byond.windowId, { alpha: 0 });
    }
    Byond.winset(Byond.windowId, {
      'is-visible': false,
    });
    profileTransition('layout-hide-sent');
    if (!isReadyToRender) setIsReadyToRender(true);
  }, [config?.window?.native_shell]);

  useEffect(ensureFloatDoneSubscription, []);

  const { scale } = config?.window || false;
  // A float out of the column comes with one update (float_at); the next update clears it, and that must not cancel the
  // placement of the reveal already under way. Held here until a reveal uses it.
  const pendingFloat = useRef<string | null>(null);
  if (config.window?.float_at) {
    pendingFloat.current = config.window.float_at;
  }

  useLayoutEffect(() => {
    let cancelled = false;
    if (!suspended && isReadyToRender) {
      const updateGeometry = async () => {
        const started = performance.now();
        profileStartup('geometry_started', config.interface?.name);
        const options = {
          ...config.window,
          size: DEFAULT_SIZE,
          sizing,
        };

        if (width && height) {
          options.size = [width, height];
        }
        setWindowKey(
          geometryKey,
          fitPerOpen ? (config.window?.generation ?? 0) : undefined,
          config.window?.generation,
        );
        const mapArea = centerOverMap && !fitted ? measureMapArea() : undefined;
        // Apply size/position BEFORE revealing — awaited so the window never
        // paints at default geometry first and then resizes (cold-open flicker).
        // try/finally: if the geometry recall throws, the window must STILL
        // reveal — the resume() failsafe only covers previously-suspended
        // windows, so a fresh window would otherwise stay invisible forever.
        let geometry: ResolvedWindowGeometry | undefined;
        try {
          if (!fitted) {
            geometry = await recallWindowGeometry(options);
          }
        } catch (error) {
          logger.error('failed to resolve window geometry', error);
          geometry = options.size ? { size: options.size } : undefined;
        }
        if (cancelled) {
          return;
        }
        // The column's dimensions are a drag preview. Placement uses the actual
        // floating size after fitting, including a previous manual resize.
        const float = pendingFloat.current;
        const anchor = parseFloatAt(float);
        const manual = windowUserSized();
        profileStartup('geometry_finished', config.interface?.name);
        // Every floating reveal is traced (while profiling), not only a pull-out: a saved floating window at login comes this way too.
        floatTrace('reveal-start', {
          iface: config.interface?.name,
          at: float,
          anchor,
          geometry,
          screen: [window.screen.width, window.screen.height],
          dpr: window.devicePixelRatio,
        });
        // Fit before showing (fitWindow.ts): measured at the width being fitted to, whatever the hidden shell's own size, so
        // the window opens at its content's size instead of opening at its declared size and jumping.
        if (autoFit && !fitted && !manual && width) {
          const fitted0 = openingFit(width, minHeight);
          if (fitted0) {
            intrinsicWidth.current = fitted0[0];
            const dpr = window.devicePixelRatio || 1;
            geometry = {
              ...geometry,
              size: [fitted0[0] * dpr, fitted0[1] * dpr],
            };
            logger.log('fit: opening at', fitted0, '(CSS px)');
          }
        }
        if (autoFit && !manual && !fitted && geometry?.size) {
          geometry = { ...geometry, size: raisedToContent(geometry.size) };
        }
        const under =
          anchor && placeUnder(anchor.point, geometry?.size?.[0] ?? 0);
        if (under) geometry = { ...geometry, pos: under };
        if (
          centerOverMap &&
          !under &&
          !windowPositionSaved() &&
          geometry?.size
        ) {
          const centred = await centerOverMapPlace(geometry.size, mapArea);
          if (cancelled) {
            return;
          }
          if (centred) {
            geometry = { ...geometry, pos: centred };
          }
        }
        const frame = geometry && fitNativeFrame(geometry);
        const revealed = await revealWindow(
          config.window?.generation,
          frame,
          false,
          started,
        );
        if (cancelled) return;
        floatTrace('reveal-done', { revealed });
        // The window has its opening size now: auto-fit may start (a fit sent before would be overwritten by the reveal).
        setRevealedGeometry(true);
        if (focusInput) {
          // The page focused its field while the window was hidden, where the browser control takes no focus: do it now it is shown.
          focusPromptInput(restRef.current);
        }
        void floatTraceNative();
        if (float) {
          pendingFloat.current = null;
          // Tells the column page this window is up, so a drag still going on moves it (wm/floated).
          Byond.sendMessage('wm/floated', {
            window: Byond.windowId,
            generation: config.window?.generation,
          });
        }
        if (under) {
          // Remembered, so the next geometry recall (float_at is sent once) keeps it there.
          storeWindowGeometry();
        }
        logger.log('set to visible');
      };

      Byond.winset(Byond.windowId, {
        'can-close': Boolean(canClose),
      });
      logger.log('mounting');

      updateGeometry();
    }
    return () => {
      cancelled = true;
      logger.log('unmounting');
    };
  }, [
    canClose,
    centerOverMap,
    config.interface?.name,
    config.window?.generation,
    geometryKey,
    config.window?.locked,
    fitPerOpen,
    sizing,
    fitted,
    focusInput,
    height,
    isReadyToRender,
    scale,
    suspended,
    width,
  ]);

  const restRef = useRef<HTMLDivElement>(null);

  // The fitKey the window was last fitted to (the width is refitted when it changes).
  const fittedKey = useRef<string | undefined>(fitKey);
  // Auto-fit (fitWindow.ts): the window's height follows its content, on open and as the content changes.
  useLayoutEffect(() => {
    const rest = restRef.current;
    // Read by the render checks (tools/tgui_preview): whether this window fits itself.
    document.documentElement.dataset.tguiAutofit =
      autoFit && !fitted ? 'on' : 'off';
    document.documentElement.dataset.tguiDeclaredWidth = String(width ?? '');
    if (!autoFit || fitted || !rest || suspended || !revealedGeometry) {
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    const fit = () => {
      timer = undefined;
      const screenW = Math.floor((window.screen?.availWidth || 1920) * 0.9);
      const screenH = Math.floor((window.screen?.availHeight || 1080) * 0.9);
      const keyChanged = fitKey !== undefined && fitKey !== fittedKey.current;
      if (windowUserSized()) return;
      // A new tab or page: the width follows its content, and the height is measured at the width it will have.
      let dw = 0;
      if (keyChanged && width) {
        fittedKey.current = fitKey;
        const wantW = inWideLayout(() => measureFitWidth(document));
        if (wantW) {
          dw = fitWidthDelta(wantW, width, screenW, window.innerWidth);
          if (dw !== 0) intrinsicWidth.current = window.innerWidth + dw;
        }
      }
      const at = dw !== 0 ? window.innerWidth + dw : undefined;
      const want = inWideLayout(() => measureFitHeight(document, 0, at));
      if (want === null) return;
      const delta = fitTarget(want, window.innerHeight, {
        min: minHeight,
        max: screenH,
      });
      if (dw !== 0) {
        logger.log('fit: tab', fitKey, { dw, dh: delta });
        resizeWindowBy(dw, delta);
      } else if (delta !== 0) resizeWindowHeightBy(delta);
    };
    const later = () => {
      if (timer === undefined) timer = setTimeout(fit, 60);
    };
    later();
    const resize = new ResizeObserver(later);
    const content = rest.querySelector('.Window__contentPadding') ?? rest;
    resize.observe(content);
    const mutate = new MutationObserver(later);
    mutate.observe(rest, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    return () => {
      resize.disconnect();
      mutate.disconnect();
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [autoFit, fitted, suspended, revealedGeometry, minHeight, width, fitKey]);

  const fancy = config.window?.fancy;
  const dockable = !!config.window?.dockable;

  // Determine when to show dimmer
  const showDimmer =
    config.user &&
    (config.user.observer
      ? config.status < UI_DISABLED
      : config.status < UI_INTERACTIVE);

  // A ghost's view of an op's window is read-only (F3): the server refuses every ui_act from an observer, and the one shared place that shows it is
  // here: every button, input and dropdown in the window renders disabled (Window.scss, .Window--readonly).
  const readOnly = !!config.user?.observer && config.status < UI_INTERACTIVE;

  return suspended ? null : (
    <Layout
      className={classes(['Window', readOnly && 'Window--readonly'])}
      theme={theme}
    >
      <EscapeCloses canClose={!!canClose && !fitted} />
      {!fitted && (
        <TitleBar
          className="Window__titleBar"
          title={title || decodeHtmlEntities(config.title)}
          status={config.status}
          fancy={fancy}
          framed={framed}
          hideStatus={hideStatus || !!config.window?.hide_status}
          onDragStart={dragStartHandler}
          onClose={suspendStart}
          canClose={canClose}
        >
          {buttons}
          {dockable && (
            <Button
              icon="table-columns"
              tooltip="Dock in the side panel"
              tooltipPosition="bottom-start"
              color="transparent"
              onClick={() =>
                // The body height goes with it: the column entry opens as tall as this window was.
                Byond.sendMessage('wm/dock', {
                  generation: config.window?.generation,
                  height: Math.round(
                    restRef.current?.getBoundingClientRect().height ?? 0,
                  ),
                })
              }
            />
          )}
        </TitleBar>
      )}
      <div
        ref={restRef}
        className={classes([
          'Window__rest',
          !fitted && 'Window__restwithTitlebar',
          debug.debugLayout && 'debug-layout',
        ])}
      >
        {!suspended && children}
        {showDimmer && <div className="Window__dimmer" />}
      </div>
      {fancy && scrollbars && !fitted && sizing !== 'fixed' && (
        <>
          <div
            className="Window__resizeHandle__e"
            onMouseDown={resizeStartHandler(1, 0) as any}
          />
          <div
            className="Window__resizeHandle__s"
            onMouseDown={resizeStartHandler(0, 1) as any}
          />
          <div
            className="Window__resizeHandle__se"
            onMouseDown={resizeStartHandler(1, 1) as any}
          />
        </>
      )}
    </Layout>
  );
}

type ContentProps = Partial<{
  className: string;
  fitted: boolean;
  scrollable: boolean;
  vertical: boolean;
}> &
  ComponentProps<typeof Box> &
  PropsWithChildren;

function WindowContent(props: ContentProps) {
  const { className, fitted, children, ...rest } = props;
  const { config } = useBackend();
  const [altDown, setAltDown] = useState(false);

  useEffect(ensureResetPositionSubscription, []);

  const dragStartIfAltHeld = (event) => {
    if (altDown) {
      dragStartHandler(event);
    }
  };

  return (
    <Layout.Content
      onMouseDown={dragStartIfAltHeld}
      className={classes(['Window__content', className])}
      scrollKey={config?.interface?.name}
      {...rest}
    >
      <KeyListener
        onKeyDown={(e: KeyEvent) => {
          if (KEY_ALT === e.code) {
            setAltDown(true);
            logger.log(`alt on ${altDown}`);
          }
        }}
        onKeyUp={(e: KeyEvent) => {
          if (KEY_ALT === e.code) {
            setAltDown(false);
            logger.log(`alt off ${altDown}`);
          }
        }}
      />

      {(fitted && children) || (
        <div className="Window__contentPadding">{children}</div>
      )}
    </Layout.Content>
  );
}

Window.Content = WindowContent;

/**
 * The window place that puts a screen point ("x,y", physical px) on the
 * middle of the window's titlebar, or null when there is no point.
 */
/** One step of a float's reveal, in the server's tgui log: a float that never shows is diagnosed from these. */
function floatTrace(step: string, detail: Record<string, unknown>): void {
  if (!isProfiling()) return;
  Byond.sendMessage('wm/log', {
    float: step,
    window: Byond.windowId,
    ...detail,
  });
}

/** What the client says the window is after the reveal, sampled so a later change shows (trace only: nothing acts on it). */
async function floatTraceNative(): Promise<void> {
  if (!isProfiling()) return;
  let elapsed = 0;
  for (const at of [0, 50, 500, 2000]) {
    await new Promise((resolve) => setTimeout(resolve, at - elapsed));
    elapsed = at;
    try {
      const state = await Byond.winget(Byond.windowId, [
        'is-visible',
        'alpha',
        'pos',
        'size',
        'is-minimized',
      ]);
      floatTrace('native-after-reveal', { after_ms: at, state });
    } catch (error) {
      floatTrace('native-query-failed', { error: String(error) });
    }
  }
}
