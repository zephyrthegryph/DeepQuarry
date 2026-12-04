/**
 * The one way a tgui page tells the server something failed. Every surface (a window's content, a script error, a
 * chunk, a message handler, a chat line) reports here; the server writes them under the `tgui_error` log context.
 */
export type UiErrorKind =
  | 'render'
  | 'chunk'
  | 'script'
  | 'handler'
  | 'prepare'
  | 'chat-message'
  /** The page could not mount its React root (tgui/mount.ts). */
  | 'mount'
  /** A promise rejection nobody caught. */
  | 'rejection';

/** What the page did about it. */
export type UiErrorOutcome = 'retried' | 'error-screen' | 'continued';

export type UiError = {
  kind: UiErrorKind;
  /** The window, interface or view it happened in. */
  name: string;
  error: unknown;
  component?: string | null;
  outcome: UiErrorOutcome;
};

const MAX_STACK = 3000;
const MAX_COMPONENT = 1200;
/** The same failure inside this long is counted, not sent again. */
export const REPORT_DEDUPE_MS = 10000;
const RATE_WINDOW_MS = 60000;
const RATE_LIMIT = 30;
/** The last breadcrumbs a failure report carries as its trail. */
const TRAIL_LENGTH = 14;
/** Breadcrumb messages one page may send: they are lifecycle, a handful per page. */
const CRUMB_MESSAGE_LIMIT = 40;

type Channel = (report: Record<string, unknown>) => void;

// A native window's messages go to its tgui datum; the column page sets its own (it has no datum).
let channel: Channel = (report) => Byond.sendMessage('wm/error', report);

/** How this page reaches the server. */
export function setErrorChannel(next: Channel) {
  channel = next;
}

let crumbMessages = 0;

const recent = new Map<string, { at: number; repeats: number }>();
let rateStart = 0;
let rateCount = 0;
let dropped = 0;

/** The text of anything thrown. */
export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function reportUiError(report: UiError) {
  const now = Date.now();
  const message = errorText(report.error);
  const key = `${report.kind}|${report.name}|${report.outcome}|${message}`;
  const seen = recent.get(key);
  if (seen && now - seen.at < REPORT_DEDUPE_MS) {
    seen.repeats++;
    return;
  }
  if (now - rateStart >= RATE_WINDOW_MS) {
    rateStart = now;
    rateCount = 0;
  }
  if (rateCount >= RATE_LIMIT) {
    dropped++;
    return;
  }
  rateCount++;
  for (const [old, entry] of recent) {
    if (now - entry.at >= REPORT_DEDUPE_MS) recent.delete(old);
  }
  recent.set(key, { at: now, repeats: 0 });
  try {
    channel({
      window: Byond.windowId,
      document: Byond.documentId,
      trail: crumbTrail(),
      kind: report.kind,
      name: report.name,
      outcome: report.outcome,
      message: message.slice(0, MAX_STACK),
      stack:
        report.error instanceof Error
          ? report.error.stack?.slice(0, MAX_STACK)
          : undefined,
      component: report.component?.slice(0, MAX_COMPONENT),
      repeats: seen?.repeats || undefined,
      dropped: dropped || undefined,
    });
    dropped = 0;
  } catch (failure) {
    // The reporter must never be what breaks the page.
    console.error('could not report a tgui error', failure);
  }
}

/** The page's latest breadcrumbs as one line: a failure says how far the page got. */
function crumbTrail(): string | undefined {
  const crumbs = Byond.crumbs;
  if (!crumbs?.length) return undefined;
  return crumbs
    .slice(-TRAIL_LENGTH)
    .map((c) => `${c.stage}@${c.at}${c.detail ? `(${c.detail})` : ''}`)
    .join(' ');
}

/**
 * Records a page lifecycle step (script start, DOMContentLoaded, root mounted, first render, ready sent, a column window opened
 * or closed) and reports every step not yet reported, as one message. They go to the server's tgui log with the window id and
 * document, so a page that went wrong can be followed without seeing it.
 */
export function reportBreadcrumb(stage: string, detail?: string) {
  Byond.crumb?.(stage, detail);
  flushBreadcrumbs();
}

/** Sends the breadcrumbs the page has not reported yet. */
export function flushBreadcrumbs() {
  const unsent = Byond.crumbs?.filter((crumb) => !crumb.sent);
  if (!unsent?.length) return;
  for (const crumb of unsent) crumb.sent = true;
  if (crumbMessages >= CRUMB_MESSAGE_LIMIT) return;
  crumbMessages++;
  try {
    channel({
      window: Byond.windowId,
      document: Byond.documentId,
      kind: 'breadcrumb',
      crumbs: unsent.map((c) => [c.stage, c.at, c.detail]),
    });
  } catch (failure) {
    console.error('could not report tgui breadcrumbs', failure);
  }
}

/** Forgets what was sent: a test's fresh start. */
export function resetErrorReports() {
  crumbMessages = 0;
  recent.clear();
  rateStart = 0;
  rateCount = 0;
  dropped = 0;
}

/** Runs one incoming message's handlers: a throw is reported, and the next message still runs. */
export function guardedDispatch(type: string, dispatch: () => void) {
  try {
    dispatch();
  } catch (error) {
    console.error(`handler for "${type}" failed`, error);
    reportUiError({ kind: 'handler', name: type, error, outcome: 'continued' });
  }
}

/**
 * Reports every uncaught script error and unhandled promise rejection; the page's existing handlers still run after it.
 * A rejection is reported once, as one: helpers.js also turns it into an error, which is not reported again.
 */
export function installErrorReporting(name: string) {
  const previous = window.onerror;
  window.onerror = (message, url, line, column, error) => {
    if (!(typeof message === 'string' && message.startsWith(REJECTION_PREFIX))) {
      reportUiError({
        kind: 'script',
        name,
        error: error ?? `${message} at ${url}:${line}:${column}`,
        outcome: Byond.strictMode ? 'error-screen' : 'continued',
      });
    }
    return previous ? previous(message, url, line, column, error) : false;
  };
  const previousRejection = window.onunhandledrejection;
  window.onunhandledrejection = function (this: unknown, event) {
    reportUiError({
      kind: 'rejection',
      name,
      error: event.reason ?? 'unhandled rejection',
      outcome: 'continued',
    });
    return previousRejection?.call(window, event);
  };
}

/** helpers.js starts the message of the error it makes from a rejection with this. */
const REJECTION_PREFIX = 'UnhandledRejection';
