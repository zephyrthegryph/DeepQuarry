// The round trip the server's log shows for the right-hand column, in the order the log shows it: the page is up and says `ready`,
// the server then sends the column windows it queued while the page loaded (col/open for each, then the page's own col/init, then
// col/open again for the same windows with new documents), and each window is answered with its updates. Every window must mount,
// answer with `col/msg {wid, type: ready}`, take its interface from its first update, and answer a ping; and the page must tell the
// server each step (the breadcrumbs the server's tgui.log is written from).
import './requireContext.testing';
import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { setErrorChannel } from 'tgui/errors';

const { bus } = await import('../events/listeners');
const { columnHost, sendPage } = await import('./host');

const byond = (globalThis as any).Byond;
const saved = { sendMessage: byond.sendMessage, crumb: byond.crumb };
let sent: any[] = [];
const stages: string[] = [];

beforeEach(() => {
  // The column page's channel, as index.tsx sets it before anything else runs.
  setErrorChannel((report) => sendPage('WM-Error', report));
  sent = [];
  stages.length = 0;
  byond.crumbs = [];
  byond.sendMessage = (type: string, payload: unknown) =>
    sent.push({ type, payload });
  byond.crumb = (stage: string, detail?: string) => {
    stages.push(detail ? `${stage} ${detail}` : stage);
    byond.crumbs.push({ stage, at: 0, detail, sent: false });
  };
});
afterEach(() => {
  byond.sendMessage = saved.sendMessage;
  byond.crumb = saved.crumb;
  setErrorChannel((report) => byond.sendMessage('wm/error', report));
  columnHost.disconnect();
});

/** One message from the server, through the panel's own listeners (events/listeners.ts), as the page receives it. */
const server = (type: string, payload?: unknown) =>
  bus.dispatch({ type, payload } as any);

const readyFor = (wid: string) =>
  sent.filter(
    (m) =>
      m.type === 'col/msg' &&
      m.payload.wid === wid &&
      m.payload.type === 'ready',
  );

const pageReports = (kind: string) =>
  sent.filter(
    (m) =>
      m.type === 'col/page' &&
      m.payload.type === 'WM-Error' &&
      m.payload.payload.kind === kind,
  );

const update = (iface: string) => ({
  config: {
    interface: { name: iface },
    title: iface,
    status: 2,
    user: { name: 'Nick Price', observer: 0 },
  },
  data: {},
});

describe('the column round trip in the logged order', () => {
  it('mounts each window of both column documents and answers ready for each', () => {
    // 17:33:00 the server opened both windows (queued, the page not yet ready); at 17:33:02 it flushed them, then reopened them.
    server('col/open', {
      wid: 'col-1',
      kind: 'tgui',
      document: 'col-1-977.75-1',
    });
    server('col/open', {
      wid: 'col-2',
      kind: 'tgui',
      document: 'col-2-977.75-2',
    });
    expect(readyFor('col-1')).toHaveLength(1);
    expect(readyFor('col-2')).toHaveLength(1);
    server('col/init', { saved: '' });
    server('col/open', {
      wid: 'col-1',
      kind: 'tgui',
      document: 'col-1-995.5-3',
    });
    server('col/open', {
      wid: 'col-2',
      kind: 'tgui',
      document: 'col-2-995.5-4',
    });
    // The reopened window answers again, for the document it now holds.
    expect(readyFor('col-1')).toHaveLength(2);
    expect(readyFor('col-2')).toHaveLength(2);
    expect(stages).toContain('column-mount col-1 tgui col-1-995.5-3');
    expect(stages).toContain('column-ready-sent col-2 col-2-995.5-4');
    // Every step reached the server's channel as a breadcrumb report of its own (tgui.log).
    expect(pageReports('breadcrumb').length).toBeGreaterThanOrEqual(4);
    expect(columnHost.backends.has('col-1')).toBe(true);
    expect(columnHost.backends.has('col-2')).toBe(true);
  });

  it('takes the interface of each window from its first update and answers the server ping', () => {
    server('col/open', {
      wid: 'col-1',
      kind: 'tgui',
      document: 'col-1-995.5-3',
    });
    server('col/open', {
      wid: 'col-2',
      kind: 'tgui',
      document: 'col-2-995.5-4',
    });
    server('col/msg', {
      wid: 'col-1',
      document: 'col-1-995.5-3',
      type: 'update',
      payload: update('StatPanel'),
    });
    server('col/msg', {
      wid: 'col-2',
      document: 'col-2-995.5-4',
      type: 'update',
      payload: update('Chat'),
    });
    expect(columnHost.windowOf('col-1')?.iface).toBe('StatPanel');
    expect(columnHost.windowOf('col-2')?.iface).toBe('Chat');
    sent = [];
    server('col/msg', {
      wid: 'col-1',
      document: 'col-1-995.5-3',
      type: 'ping',
      payload: {},
    });
    const reply = sent.find(
      (m) => m.type === 'col/msg' && m.payload.type === 'ping/reply',
    );
    expect(reply?.payload.wid).toBe('col-1');
  });

  it('keeps answering after a handler of the server messages throws', () => {
    server('col/open', { wid: 'col-1', kind: 'tgui', document: 'col-1-1-1' });
    // A message the page cannot make sense of is reported, and the next one still runs.
    expect(() => server('col/msg', null)).not.toThrow();
    server('col/open', { wid: 'col-2', kind: 'tgui', document: 'col-2-1-2' });
    expect(readyFor('col-2')).toHaveLength(1);
  });
});
