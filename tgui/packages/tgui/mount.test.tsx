import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { cleanup } from '@testing-library/react';
import { resetErrorReports } from './errors';
import {
  createGuardedRoot,
  FALLBACK_ID,
  MOUNT_ATTEMPTS,
  MOUNT_RETRY_MS,
  ROOT_ID,
} from './mount';

const byond = (globalThis as any).Byond;
const realSend = byond.sendMessage;
const realError = console.error;
const realTimeout = globalThis.setTimeout;
let sent: { type: string; payload: any }[] = [];

/** What helpers.js gives the page: a crumb recorder. */
function installCrumbs() {
  byond.crumbs = [];
  byond.crumb = (stage: string, detail?: string) =>
    byond.crumbs.push({ stage, at: 1, detail, sent: false });
}

function reports(kind: string) {
  return sent
    .filter((m) => m.type === 'wm/error' && m.payload.kind === kind)
    .map((m) => m.payload);
}

function stages(): string[] {
  return sent
    .filter((m) => m.payload?.kind === 'breadcrumb')
    .flatMap((m) => m.payload.crumbs.map((c: unknown[]) => c[0]));
}

beforeEach(() => {
  sent = [];
  document.body.innerHTML = '';
  console.error = () => {};
  byond.sendMessage = (type: string, payload: unknown) =>
    sent.push({ type, payload });
  installCrumbs();
  resetErrorReports();
});

afterEach(() => {
  cleanup();
  console.error = realError;
  byond.sendMessage = realSend;
  globalThis.setTimeout = realTimeout;
  delete byond.crumb;
  delete byond.crumbs;
});

describe('createGuardedRoot', () => {
  it('mounts into the existing root and reports the lifecycle', () => {
    document.body.innerHTML = `<div id="${ROOT_ID}"></div>`;
    const root = createGuardedRoot('test page');
    root.render(<p id="hello">hello</p>);
    expect(root.mounted()).toBe(true);
    expect(reports('mount')).toEqual([]);
    expect(stages()).toEqual(
      expect.arrayContaining(['root-mounted', 'first-render']),
    );
  });

  it('makes the root when the parsed page has none, and says so', () => {
    const root = createGuardedRoot('test page');
    root.render(<p>hello</p>);
    expect(root.mounted()).toBe(true);
    expect(document.getElementById(ROOT_ID)).not.toBeNull();
    const [report] = reports('mount');
    expect(report.name).toBe('test page');
    expect(report.outcome).toBe('continued');
    expect(report.message).toContain(ROOT_ID);
    expect(stages()).toContain('root-missing');
  });

  it('shows a fallback and retries when the mount throws, then recovers', () => {
    const timers: (() => void)[] = [];
    // @ts-expect-error test double
    globalThis.setTimeout = (fn: () => void, ms: number) => {
      expect(ms).toBe(MOUNT_RETRY_MS);
      timers.push(fn);
      return 0;
    };
    const realGet = document.getElementById.bind(document);
    // createRoot refuses anything that is not an element: the production failure.
    document.getElementById = ((id: string) =>
      id === ROOT_ID ? ({} as HTMLElement) : realGet(id)) as typeof realGet;
    const root = createGuardedRoot('test page');
    root.render(<p>hello</p>);
    expect(root.mounted()).toBe(false);
    expect(reports('mount')[0].outcome).toBe('retried');
    expect(realGet(FALLBACK_ID)?.textContent).toContain('could not start');
    expect(timers).toHaveLength(1);

    document.getElementById = realGet;
    document.body.innerHTML = `<div id="${ROOT_ID}"></div>`;
    timers.shift()?.();
    expect(root.mounted()).toBe(true);
    expect(realGet(FALLBACK_ID)).toBeNull();
  });

  it('gives up after its attempts with an error-screen outcome', () => {
    const timers: (() => void)[] = [];
    // @ts-expect-error test double
    globalThis.setTimeout = (fn: () => void) => {
      timers.push(fn);
      return 0;
    };
    const realGet = document.getElementById.bind(document);
    document.getElementById = ((id: string) =>
      id === ROOT_ID ? ({} as HTMLElement) : realGet(id)) as typeof realGet;
    try {
      const root = createGuardedRoot('test page');
      root.render(<p>hello</p>);
      for (let i = 0; i < MOUNT_ATTEMPTS * 2 && timers.length; i++) {
        timers.shift()?.();
      }
      const outcomes = reports('mount').map((r) => r.outcome);
      expect(outcomes.at(-1)).toBe('error-screen');
      expect(timers).toHaveLength(0);
    } finally {
      document.getElementById = realGet;
    }
  });
});
