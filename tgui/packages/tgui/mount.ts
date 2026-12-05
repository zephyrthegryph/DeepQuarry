/**
 * Mounting a page's React root without leaving it grey. A page script can run before the parser has reached `#react-root`
 * (an asset added from script runs as soon as it arrives), and `createRoot(null)` then throws at the top of the bundle,
 * after which nothing on the page ever mounts. A page entry mounts through here instead: the root element is looked up when
 * the page is parsed, made if it is truly absent, a failed mount is reported and shown, and it is tried again.
 */
import type { ReactNode } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { reportBreadcrumb, reportUiError } from './errors';

export const ROOT_ID = 'react-root';
export const MOUNT_RETRY_MS = 1000;
export const MOUNT_ATTEMPTS = 5;
export const FALLBACK_ID = 'MountFallback';

/** The page's root element: the one in the markup, else (the parsed document has none) one made here, and logged. */
export function ensureRootElement(name: string): HTMLElement {
  const found = document.getElementById(ROOT_ID);
  if (found) return found;
  reportBreadcrumb('root-missing', `readyState=${document.readyState}`);
  const made = document.createElement('div');
  made.id = ROOT_ID;
  (document.body ?? document.documentElement).appendChild(made);
  reportUiError({
    kind: 'mount',
    name,
    error: new Error(
      `#${ROOT_ID} was not in the document (readyState ${document.readyState}); made one`,
    ),
    outcome: 'continued',
  });
  return made;
}

/** A visible note in place of a grey page, so a failed mount is seen and can be reported by a player. */
export function showMountFallback(name: string, message: string) {
  let note = document.getElementById(FALLBACK_ID);
  if (!note) {
    note = document.createElement('div');
    note.id = FALLBACK_ID;
    note.setAttribute(
      'style',
      'position:fixed;left:0;right:0;top:0;padding:8px;z-index:2147483647;' +
        'background:#400;color:#fff;font:12px monospace;white-space:pre-wrap',
    );
    (document.body ?? document.documentElement).appendChild(note);
  }
  note.textContent = `${name} could not start (${message}). Trying again.`;
}

export function clearMountFallback() {
  document.getElementById(FALLBACK_ID)?.remove();
}

export type GuardedRoot = {
  render(node: ReactNode): void;
  /** Whether the React root exists. */
  mounted(): boolean;
};

/**
 * The page's one React root. `render()` creates it on first use; a failure is reported (kind `mount`), shown, and tried again
 * with the latest node every MOUNT_RETRY_MS, up to MOUNT_ATTEMPTS times.
 */
export function createGuardedRoot(name: string): GuardedRoot {
  let root: Root | null = null;
  let latest: ReactNode = null;
  let firstRender = true;
  let attempts = 0;
  let retrying = false;

  const attempt = (): boolean => {
    try {
      if (!root) {
        root = createRoot(ensureRootElement(name));
        reportBreadcrumb('root-mounted');
      }
      root.render(latest);
      if (firstRender) {
        firstRender = false;
        reportBreadcrumb('first-render');
        requestAnimationFrame(() => reportBreadcrumb('first-paint'));
      }
      clearMountFallback();
      return true;
    } catch (error) {
      attempts++;
      const giveUp = attempts >= MOUNT_ATTEMPTS;
      reportUiError({
        kind: 'mount',
        name,
        error,
        outcome: giveUp ? 'error-screen' : 'retried',
      });
      showMountFallback(
        name,
        error instanceof Error ? error.message : String(error),
      );
      return false;
    }
  };

  const schedule = () => {
    if (retrying || attempts >= MOUNT_ATTEMPTS) return;
    retrying = true;
    setTimeout(() => {
      retrying = false;
      if (!attempt()) schedule();
    }, MOUNT_RETRY_MS);
  };

  return {
    render(node) {
      latest = node;
      if (!attempt()) schedule();
    },
    mounted: () => root !== null,
  };
}
