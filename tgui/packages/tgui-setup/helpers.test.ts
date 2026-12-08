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
      'document-parsed',
      'calls-deferred',
      'byond://',
    ]) {
      expect(source).toContain(text);
      expect(minified).toContain(text);
    }
    expect(minified).toContain('navigate');
  });
});

describe('the page start', () => {
  // happy-dom drops a script whose fetch fails, so record the insertions instead of querying the body. Each insertion
  // records whether #react-root was in the document at that moment: a bundle injected without it is React error 299.
  let inserted: { src: string; root: boolean }[] = [];
  let left: string[] = [];
  const bundles = () => inserted.filter((n) => n.src.includes('held-'));
  const freshPage = () => {
    document.body.innerHTML = '<div id="x"></div>';
    inserted = [];
    left = [];
    const real = Object.getPrototypeOf(document.body).insertBefore;
    (document.body as any).insertBefore = function (node: any, ref: any) {
      if (node.src) {
        inserted.push({
          src: node.src,
          root: document.getElementById('react-root') !== null,
        });
      }
      return real.call(this, node, ref);
    };
    Object.defineProperty(document, 'readyState', {
      value: 'loading',
      configurable: true,
    });
    // A fresh copy of the helpers, as the page's head runs them: the start is once per page.
    new Function(source)();
    // This copy's own record: an older copy's timers must not write into it.
    const mine: string[] = [];
    left = mine;
    w.Byond.navigate = (href: string) => mine.push(href);
  };
  const parsed = () => delete (document as any).readyState;
  const parseRoot = () => {
    const root = document.createElement('div');
    root.id = 'react-root';
    document.body.appendChild(root);
  };

  it('waits for the parsed document: no bundle and no call to BYOND leaves while the parser is on the page', async () => {
    freshPage();
    try {
      // The page's assets script, then the parser still working through the body over several tasks
      // (the script-start report fires from a timer meanwhile: a navigation then cut the body off).
      w.Byond.loadJs('http://127.0.0.1/held-a.js', true);
      w.Byond.loadJs('http://127.0.0.1/held-b.js', true);
      w.Byond.sendMessage('early', { n: 1 });
      await wait(40);
      expect(bundles()).toEqual([]);
      expect(left).toEqual([]);
      expect(w.Byond.crumbs.map((c: any) => c.stage)).toContain(
        'calls-deferred',
      );
      // The parser reaches #react-root, then the body-end script.
      parseRoot();
      w.Byond.documentParsed('body-end');
      w.Byond.documentParsed('body-end');
      w.Byond.sendMessage('ready');
      expect(bundles().map((n) => n.src.slice(-9))).toEqual([
        'held-a.js',
        'held-b.js',
      ]);
      expect(bundles().every((n) => n.root)).toBe(true);
      await wait(60);
      const calls = left.map((h) => decodeURIComponent(h));
      // All of them, in the order made: the early message, the page's script-start report (a timer), then ready.
      expect(calls.length).toBe(3);
      expect(calls[0]).toContain('type=early');
      expect(calls[1]).toContain('ns=lifecycle');
      expect(calls[2]).toContain('type=ready');
    } finally {
      parsed();
    }
  });

  it('a page without the body-end script starts when readyState leaves loading', () => {
    freshPage();
    w.Byond.loadJs('http://127.0.0.1/held-c.js', true);
    expect(bundles()).toEqual([]);
    parseRoot();
    parsed();
    document.dispatchEvent(new Event('readystatechange'));
    expect(bundles().map((n) => n.src.slice(-9))).toEqual(['held-c.js']);
    expect(bundles()[0].root).toBe(true);
  });

  it('goes straight in once the document is parsed', () => {
    freshPage();
    parsed();
    w.Byond.documentParsed('body-end');
    w.Byond.loadJs('http://127.0.0.1/held-d.js', true);
    w.Byond.sendMessage('late');
    expect(bundles().map((n) => n.src.slice(-9))).toEqual(['held-d.js']);
    expect(left.length).toBe(1);
  });
});
