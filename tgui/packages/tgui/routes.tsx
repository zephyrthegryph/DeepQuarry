/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { Provider, useAtomValue } from 'jotai';
import {
  type ComponentType,
  lazy,
  type ReactNode,
  Suspense,
  useContext,
  useEffect,
  useState,
} from 'react';
import { Button } from 'tgui-core/components';
import {
  type EmbeddedBackend,
  EmbeddedContext,
  setActiveEmbedded,
} from './embedded';
import { commandNoticeAtom, staleGenerationAtom } from './events/snapshot';
import { backendStateAtom, configAtom, store } from './events/store';
import { registerInterfacePreparer } from './interfacePreparation';
import {
  LoadingScreen,
  SnapshotRetry,
} from './interfaces/common/LoadingScreen';
import { EscapeMenu } from './interfaces/EscapeMenu';
import { LateChoices } from './interfaces/LateChoices';
import { LobbyMenu } from './interfaces/LobbyMenu';
import { MediaPlayer } from './interfaces/MediaPlayer';
import { Window } from './layouts';
import { profileStartup } from './profiling/hooks';
import { ReloadBoundary } from './ReloadBoundary';
import { revealIfUnclaimed } from './reveal';

// EAGER interfaces — kept in the main bundle, never lazy-split. These are the
// interfaces the DM side opens with `open(preinitialized = TRUE)` (the lobby menu
// and the media player): persistent windows shown at login on a manually-initialized
// window. That open path doesn't re-initialize and can deliver its "update" before a
// lazily-fetched chunk has arrived, so a split version renders empty (just the Layout
// background). Bundling them eagerly removes the chunk-fetch dependency entirely.
// Resolved by name below, BEFORE the lazy context.
const EAGER_INTERFACES: Record<string, ComponentType<any>> = {
  EscapeMenu, // Keyboard navigation should never wait for an interface download.
  LobbyMenu,
  LateChoices,
  MediaPlayer,
};

// Lazy context: every interface ENTRY module is emitted as its own async chunk and
// only fetched when an interface of that name is actually opened. `.keys()` is still
// resolved synchronously at build time (the context map is static; only the *load*
// is deferred), so we keep the original fluffstation→root path-fallback search.
//
// The regex matches ONLY routable entry shapes — `./Name.(tsx|jsx)`,
// `./Name/index.(tsx|jsx)`, and the `./fluffstation/` variants (exactly what the
// path-builders below request) — and EXCLUDES the eager interfaces above so they
// aren't also emitted as (unused) chunks. Nested submodules (e.g.
// `./PreferencesMenu/preferences/X.tsx`, everything under `./fluffstation/`) are
// excluded too, so they bundle INTO the entry chunk that statically imports them,
// making each interface chunk self-contained (one chunk per opened interface, no
// dependency closure for the DM side to track).
const requireInterface = require.context(
  './interfaces',
  true,
  /^\.\/(?!.*\.test\.)(?!(?:fluffstation\/)?(?:EscapeMenu|LobbyMenu|LateChoices|MediaPlayer)(?:\/index)?\.(?:tsx?|jsx?)$)(fluffstation\/)?[^/]+(\/index)?\.(tsx?|jsx?)$/,
  'lazy',
);

const availableKeys = new Set<string>(requireInterface.keys());

type RoutingErrorProps = {
  type: 'notFound' | 'missingExport' | 'unknown';
  name: string;
  /** What failed, for `unknown`. */
  message?: string;
  reload?: () => void;
};

export function RoutingErrorWindow(props: RoutingErrorProps) {
  const { type, name, message, reload } = props;

  return (
    <Window>
      <Window.Content scrollable>
        {type === 'notFound' && (
          <div>
            Interface <b>{name}</b> was not found.
          </div>
        )}
        {type === 'missingExport' && (
          <div>
            Interface <b>{name}</b> is missing an export.
          </div>
        )}
        {type === 'unknown' && (
          <div>
            <div>
              {name} failed: {message ?? 'an unknown error has occurred.'}
            </div>
            {reload && <Button onClick={reload}>Reload</Button>}
          </div>
        )}
      </Window.Content>
    </Window>
  );
}

// Displays an empty Window with scrollable content
function SuspendedWindow() {
  return (
    <Window>
      <Window.Content scrollable />
    </Window>
  );
}

// Never claim native geometry for a transient opening snapshot or a chunk fetch.
// Only a stalled request needs a separate surface for close/retry.
function SlowOpen({ children }: { children: ReactNode }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), 1500);
    return () => clearTimeout(timer);
  }, []);
  return slow ? children : null;
}

const pathBuilders: Array<(name: string) => string> = [
  // fluffstation/ is searched first for fork-only interfaces.
  (name) => `./fluffstation/${name}.tsx`,
  (name) => `./fluffstation/${name}.jsx`,
  (name) => `./fluffstation/${name}/index.tsx`,
  (name) => `./fluffstation/${name}/index.jsx`,
  // Root interfaces (canonical location for all non-fluffstation-only UIs).
  (name) => `./${name}.tsx`,
  (name) => `./${name}.jsx`,
  (name) => `./${name}/index.tsx`,
  (name) => `./${name}/index.jsx`,
];

// Resolve an interface name to its context module id (synchronous — keys are known
// at build time), honoring the same precedence as the old eager loader.
function resolveInterfacePath(name: string): string | null {
  for (const build of pathBuilders) {
    const path = build(name);
    if (availableKeys.has(path)) {
      return path;
    }
  }
  return null;
}

// Cache the lazy component per interface name so React.lazy's identity is stable
// across re-renders (otherwise React would unmount/remount and re-fetch every time).
const componentCache = new Map<string, ComponentType>();
const moduleCache = new Map<string, Promise<any>>();
const resolvedComponentCache = new Map<string, ComponentType>();

/** A page can supply interfaces it already imports without making every
 * floating TGUI window load that page's components. */
export function registerResidentInterface(name: string, view: ComponentType) {
  resolvedComponentCache.set(name, view);
}

function loadInterfaceModule(name: string, path: string): Promise<any> {
  const cached = moduleCache.get(name);
  if (cached) return cached;
  const loadStarted = performance.now?.() ?? Date.now();
  profileStartup('chunk_load_started', name, { path });
  const load = (attempt: number): Promise<any> =>
    requireInterface(path).catch((error) => {
      // Development cache publication and BYOND's browse_rsc registration happen
      // on different native paths. A request can very occasionally reach Chromium
      // between them. Retry a ChunkLoadError while the pooled shell is still hidden
      // instead of mounting a permanent routing-error window.
      if (attempt >= 2 || error?.name !== 'ChunkLoadError') throw error;
      return new Promise((resolve) => window.setTimeout(resolve, 50)).then(() =>
        load(attempt + 1),
      );
    });
  const pending = load(1).then((module) => {
    const loadFinished = performance.now?.() ?? Date.now();
    const resource = findChunkResource(loadStarted, loadFinished);
    const resourceEnd = resource?.responseEnd;
    profileStartup('chunk_load_finished', name, {
      path,
      resource_ms: rounded(resource?.duration),
      request_queue_ms: rounded(
        resource ? Math.max(0, resource.fetchStart - loadStarted) : undefined,
      ),
      ttfb_ms: rounded(
        resource
          ? Math.max(0, resource.responseStart - resource.requestStart)
          : undefined,
      ),
      download_ms: rounded(resourceDownloadDuration(resource)),
      post_resource_ms: rounded(
        resourceEnd === undefined
          ? undefined
          : Math.max(0, loadFinished - resourceEnd),
      ),
      transfer_bytes: resource?.transferSize,
      encoded_bytes: resource?.encodedBodySize,
      decoded_bytes: resource?.decodedBodySize,
      cache_hit: resource ? resource.transferSize === 0 : undefined,
    });
    return module;
  });
  moduleCache.set(name, pending);
  return pending;
}

function rounded(value?: number): number | undefined {
  return value === undefined ? undefined : Math.round(value * 10) / 10;
}

function resourceDownloadDuration(
  resource?: PerformanceResourceTiming,
): number | undefined {
  if (!resource) return undefined;
  // Chromium may expose responseStart=0 for a force-cache hit while responseEnd
  // remains an absolute performance timestamp. Treat that as zero transfer,
  // rather than reporting the page age as a multi-minute download.
  if (resource.transferSize === 0 && resource.responseStart === 0) return 0;
  if (
    resource.responseStart <= 0 ||
    resource.responseEnd < resource.responseStart
  ) {
    return undefined;
  }
  return Math.max(0, resource.responseEnd - resource.responseStart);
}

function findChunkResource(
  loadStarted: number,
  loadFinished: number,
): PerformanceResourceTiming | undefined {
  const resources = performance.getEntriesByType(
    'resource',
  ) as PerformanceResourceTiming[];
  return resources
    .filter(
      (entry) =>
        entry.initiatorType === 'script' &&
        entry.startTime >= loadStarted - 1 &&
        entry.responseEnd <= loadFinished + 1,
    )
    .sort((left, right) => right.responseEnd - left.responseEnd)[0];
}

/**
 * Loads exactly the interface that the backend has just requested while its
 * pooled window remains hidden. Already-resolved interfaces return synchronously,
 * avoiding both a Promise turn and React Suspense's delayed cold retry.
 */
function prepareInterface(name: string): Promise<void> | undefined {
  if (EAGER_INTERFACES[name] || resolvedComponentCache.has(name)) return;
  const path = resolveInterfacePath(name);
  if (!path) return;
  return loadInterfaceModule(name, path)
    .then((esModule) => {
      const Resolved = esModule[name];
      resolvedComponentCache.set(
        name,
        Resolved ||
          (() => <RoutingErrorWindow type="missingExport" name={name} />),
      );
    })
    .catch((error) => {
      moduleCache.delete(name);
      throw error;
    });
}

registerInterfacePreparer(prepareInterface);

function getRoutedComponent(name: string): ComponentType {
  // Eager interfaces are in the main bundle — return them directly, no lazy/Suspense.
  const eager = EAGER_INTERFACES[name];
  if (eager) {
    return eager;
  }

  const resolved = resolvedComponentCache.get(name);
  if (resolved) return resolved;

  const cached = componentCache.get(name);
  if (cached) {
    return cached;
  }

  const path = resolveInterfacePath(name);
  let Routed: ComponentType;

  if (!path) {
    Routed = () => <RoutingErrorWindow type="notFound" name={name} />;
  } else {
    Routed = lazy(async () => {
      const esModule = await loadInterfaceModule(name, path);
      const Resolved = esModule[name];
      if (!Resolved) {
        return {
          default: () => (
            <RoutingErrorWindow type="missingExport" name={name} />
          ),
        };
      }
      return { default: Resolved };
    });
  }

  componentCache.set(name, Routed);
  return Routed;
}

// Interfaces that manage their own window visibility (they winset is-visible
// themselves) and must NOT be auto-revealed by RevealWindow. Currently just the
// Tooltip — a transparent overlay shown/hidden by Tooltip.tsx based on hover state;
// revealing it on mount would flash its host element as an empty box over the map.
const SELF_MANAGED = new Set<string>(['Tooltip']);

// Route-level fallback reveal, run the moment the real interface content mounts
// (AFTER its lazy chunk has loaded). It reveals only interfaces that do NOT manage
// their own geometry — Pane-based UIs, the error/refreshing windows, and any
// interface not rooted in <Window>. A <Window> interface claims the reveal in its
// own effect (which fires first, child-before-parent) and reveals itself only
// after applying geometry, so revealIfUnclaimed() here stands down for it — that's
// what prevents the cold-open flash of the window at default size before it
// resizes. resume() (events/handlers/update.ts) keeps a delayed failsafe reveal.
function RevealWindow({ children }: { children: ReactNode }) {
  const config = store.get(configAtom);
  const interfaceName = config?.interface?.name;
  const generation = config?.window?.generation;
  useEffect(() => {
    profileStartup('content_committed', interfaceName, { source: 'route' });
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        profileStartup('first_paint', interfaceName, { source: 'route' });
      });
    });
    revealIfUnclaimed(generation);
  }, [generation, interfaceName]);
  return <>{children}</>;
}

/** Looked up on each mount, so a reload after a failed chunk fetches it again. */
function RoutedInterface(props: { name: string }) {
  const Routed = getRoutedComponent(props.name);
  const content = <Routed />;
  return SELF_MANAGED.has(props.name) ? (
    content
  ) : (
    <RevealWindow>{content}</RevealWindow>
  );
}

function EmbeddedInterfaceContent(props: { name: string }) {
  const Routed = getRoutedComponent(props.name);
  return <Routed />;
}

/** Forgets a failed load; a resolved interface stays. */
function forgetFailedInterface(name: string) {
  if (resolvedComponentCache.has(name)) return;
  componentCache.delete(name);
  moduleCache.delete(name);
}

/**
 * The window's content boundary (ReloadBoundary): a floating window's error screen must reveal itself, as the content that failed
 * never did; an embedded one has no native window to reveal.
 */
function InterfaceBoundary(props: { name: string; children: ReactNode }) {
  const { name, children } = props;
  const embedded = !!useContext(EmbeddedContext);
  return (
    <ReloadBoundary
      name={name}
      resetKey={name}
      onReload={() => forgetFailedInterface(name)}
      renderError={(message, reload) => {
        const screen = (
          <RoutingErrorWindow
            type="unknown"
            name={name}
            message={message}
            reload={reload}
          />
        );
        return embedded ? screen : <RevealWindow>{screen}</RevealWindow>;
      }}
    >
      {children}
    </ReloadBoundary>
  );
}

/** Surface stale data without unmounting a draft, moving focus or changing layout. */
function RefreshNotice() {
  const generation = useAtomValue(staleGenerationAtom);
  const notice = useAtomValue(commandNoticeAtom);
  if (!generation && !notice) return null;
  return (
    <div
      role="status"
      style={{
        position: 'absolute',
        bottom: '0.5rem',
        left: '0.5rem',
        background: '#282619',
        color: '#f8dd96',
        padding: '0.4rem',
        zIndex: 10,
      }}
    >
      {notice || 'Showing the last update. Waiting for fresh data.'}{' '}
      {generation && <SnapshotRetry generation={generation} />}
    </div>
  );
}

export function RoutedComponent() {
  const { suspended, suspending, config, debug } =
    useAtomValue(backendStateAtom);

  // Suspended → render an empty window and DON'T reveal it (it should stay hidden).
  if (suspended || suspending) {
    return <SuspendedWindow />;
  }
  if (config.refreshing) {
    return (
      <SlowOpen key={config.window?.generation}>
        <Window autoFit={false} title="Refreshing">
          <Window.Content>
            <LoadingScreen generation={config.window?.generation} />
          </Window.Content>
        </Window>
      </SlowOpen>
    );
  }

  if (process.env.NODE_ENV !== 'production') {
    if (debug.kitchenSink) {
      const KitchenSink = lazy(async () => {
        const mod = await import('./debug/KitchenSink');
        return { default: mod.KitchenSink };
      });
      return (
        <Suspense fallback={null}>
          <RevealWindow>
            <KitchenSink />
          </RevealWindow>
        </Suspense>
      );
    }
  }

  const name = config?.interface?.name;
  if (!name) {
    return (
      <RevealWindow>
        <RoutingErrorWindow type="notFound" name="(undefined)" />
      </RevealWindow>
    );
  }

  profileStartup('route_requested', name);

  // The bundled job picker already supports interaction before data arrives.
  const pending =
    config.opening && config.window?.native_shell && name !== 'LateChoices';
  const frame = config.window?.native_shell ? (
    <SlowOpen key={config.window.generation}>
      <Window
        hideStatus
        canClose={config.window.closable !== false}
        width={
          config.window.size?.[0] ||
          config.window.default_geometry?.width ||
          420
        }
        height={
          config.window.size?.[1] ||
          config.window.default_geometry?.height ||
          320
        }
        autoFit={false}
        scrollbars={false}
      >
        <Window.Content>
          <LoadingScreen
            generation={pending ? config.window.generation : undefined}
          />
        </Window.Content>
      </Window>
    </SlowOpen>
  ) : null;
  const content = (
    <InterfaceBoundary name={name}>
      <Suspense fallback={frame}>
        {pending ? frame : <RoutedInterface name={name} />}
      </Suspense>
    </InterfaceBoundary>
  );

  return (
    <>
      {content}
      <RefreshNotice />
    </>
  );
}

/**
 * One interface embedded in a page that hosts several (the right-hand
 * column, doc/rewrite/proposals/window_system.md section 12): its own store
 * and channel, its own error boundary (a crash shows the error window in this
 * window only), and no native window to reveal.
 */
export function EmbeddedInterface(props: { backend: EmbeddedBackend }) {
  const { backend } = props;
  return (
    <Provider store={backend.store}>
      <EmbeddedContext.Provider value={backend}>
        <div
          className="EmbeddedInterface"
          onPointerDownCapture={() => setActiveEmbedded(backend)}
        >
          <EmbeddedRoute />
          <RefreshNotice />
        </div>
      </EmbeddedContext.Provider>
    </Provider>
  );
}

function EmbeddedRoute() {
  const { config } = useAtomValue(backendStateAtom);
  const name = config?.interface?.name;
  if (!name) return null;
  if (config.opening)
    return (
      <SlowOpen key={config.window?.generation}>
        <LoadingScreen generation={config.window?.generation} />
      </SlowOpen>
    );
  return (
    <InterfaceBoundary name={name}>
      <Suspense
        fallback={
          <SlowOpen>
            <LoadingScreen />
          </SlowOpen>
        }
      >
        <EmbeddedInterfaceContent name={name} />
      </Suspense>
    </InterfaceBoundary>
  );
}
