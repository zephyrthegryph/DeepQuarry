// The page helpers (helpers.js, inlined into every tgui page as helpers.min.js) as a page runs them: what leaves the page for BYOND,
// and that the committed minified copy is the one built from this source.
import { afterAll, beforeAll, describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const here = import.meta.dir;
const source = readFileSync(join(here, 'helpers.js'), 'utf8');
const minified = readFileSync(
  join(here, '../../public/helpers.min.js'),
  'utf8',
);

const w = window as any;
const saved: Record<string, unknown> = {};
const KEYS = [
  'Byond',
  'update',
  'onerror',
  'onunhandledrejection',
  '__windowId__',
];

beforeAll(() => {
  for (const key of KEYS) saved[key] = w[key];
  (window as any).happyDOM?.setURL('http://127.0.0.1/index.html');
  Object.defineProperty(navigator, 'userAgent', {
    value: 'Mozilla/5.0 Chrome/130.0.0.0 Safari/537.36',
    configurable: true,
  });
  document.head.innerHTML =
    '<meta id="tgui:windowId" content="browseroutput"/><meta id="tgui:strictMode" content="1"/><meta id="tgui:storagecdn" content=""/>';
  delete w.cef_to_byond;
  new Function(source)();
});
afterAll(() => {
  for (const key of KEYS) w[key] = saved[key];
});

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe('calls to BYOND', () => {
  it('leave one at a time, in order, however many a page makes in one go', async () => {
    const left: { href: string; at: number }[] = [];
    w.Byond.navigate = (href: string) =>
      left.push({ href, at: performance.now() });
    w.Byond.sendMessage('col/page', { type: 'one' });
    w.Byond.sendMessage('col/msg', { wid: 'col-1', type: 'ready' });
    w.Byond.winset('outputwindow.legacy_output_selector', { left: 'x' });
    w.Byond.sendMessage('col/page', { type: 'four' });
    // The first leaves at once, the others each in a task of their own.
    expect(left.length).toBe(1);
    await wait(80);
    // (the page's own early lifecycle line may leave among them)
    const mine = left.filter((c) => !c.href.includes('ns=lifecycle'));
    expect(mine.length).toBe(4);
    expect(mine.map((c) => decodeURIComponent(c.href))).toEqual([
      expect.stringContaining('"type":"one"'),
      expect.stringContaining('"wid":"col-1"'),
      expect.stringContaining('winset?'),
      expect.stringContaining('"type":"four"'),
    ]);
    for (let i = 1; i < left.length; i++) {
      expect(left[i].at).toBeGreaterThan(left[i - 1].at);
    }
    expect(left.length).toBeGreaterThanOrEqual(4);
  });

  it('go out at once when the page has been quiet', async () => {
    const left: string[] = [];
    w.Byond.navigate = (href: string) => left.push(href);
    await wait(30);
    w.Byond.sendMessage('ready');
    expect(left.length).toBe(1);
    await wait(30);
    w.Byond.sendMessage('ready');
    expect(left.length).toBe(2);
  });
});

describe('the inlined copy', () => {
  it('is built from the current helpers.js (run `bun run tgui:setup`)', () => {
    // Names are mangled, strings are not: every message the page sends the server about its own start is in the copy.
    for (const text of [
      'bundle-not-started after ',
      'lifecycle',
      'script-start',
      'dom-content-loaded',
      'asset-held',
      'byond://',
    ]) {
      expect(source).toContain(text);
      expect(minified).toContain(text);
    }
    expect(minified).toContain('navigate');
  });
});

describe('held sync assets', () => {
  // happy-dom drops a script whose fetch fails, so record the insertions instead of querying the body.
  let inserted: string[] = [];
  const scripts = () => inserted;
  const reset = () => {
    document.body.innerHTML = '<div id="x"></div>';
    inserted = [];
    const real = Object.getPrototypeOf(document.body).insertBefore;
    (document.body as any).insertBefore = function (node: any, ref: any) {
      if (node.src) inserted.push(node.src);
      return real.call(this, node, ref);
    };
  };
  const loading = () =>
    Object.defineProperty(document, 'readyState', {
      value: 'loading',
      configurable: true,
    });
  const loaded = () => delete (document as any).readyState;
  it('are injected in order, once, when the page calls releaseHeldAssets and DOMContentLoaded never comes', () => {
    reset();
    loading();
    try {
      w.Byond.loadJs('http://127.0.0.1/held-a.js', true);
      w.Byond.loadJs('http://127.0.0.1/held-b.js', true);
      expect(scripts().filter((u) => u.includes('held-'))).toEqual([]);
      w.Byond.releaseHeldAssets('body-end');
      w.Byond.releaseHeldAssets('body-end');
      const got = scripts().filter((u) => u.includes('held-'));
      expect(got.length).toBe(2);
      expect(got[0]).toContain('held-a.js');
      expect(got[1]).toContain('held-b.js');
    } finally {
      loaded();
    }
  });
  it('are injected by the timeout fallback when nothing else releases them', async () => {
    reset();
    // A fresh copy of the helpers: the release is once per page.
    new Function(source)();
    loading();
    try {
      w.Byond.loadJs('http://127.0.0.1/held-c.js', true);
      expect(scripts().some((u) => u.includes('held-c.js'))).toBe(false);
      await wait(1800);
      expect(scripts().some((u) => u.includes('held-c.js'))).toBe(true);
    } finally {
      loaded();
    }
  });
  it('go straight in once the release has happened', () => {
    reset();
    loading();
    try {
      w.Byond.loadJs('http://127.0.0.1/held-d.js', true);
      expect(scripts().some((u) => u.includes('held-d.js'))).toBe(true);
    } finally {
      loaded();
    }
  });
});
