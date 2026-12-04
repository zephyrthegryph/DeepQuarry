import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import {
  installErrorReporting,
  reportBreadcrumb,
  reportUiError,
  resetErrorReports,
} from './errors';

const byond = (globalThis as any).Byond;
const realSend = byond.sendMessage;
let sent: { type: string; payload: any }[] = [];

beforeEach(() => {
  sent = [];
  byond.sendMessage = (type: string, payload: unknown) =>
    sent.push({ type, payload });
  byond.crumbs = [];
  byond.crumb = (stage: string, detail?: string) =>
    byond.crumbs.push({ stage, at: 5, detail, sent: false });
  byond.documentId = 'col-1-2.5-3';
  resetErrorReports();
});

afterEach(() => {
  byond.sendMessage = realSend;
  delete byond.crumb;
  delete byond.crumbs;
  delete byond.documentId;
});

describe('breadcrumbs', () => {
  it('sends the ones recorded before the channel was ready, once, with the document', () => {
    byond.crumb('script-start', 'readyState=loading');
    byond.crumb('dom-content-loaded');
    reportBreadcrumb('bundle-start');
    reportBreadcrumb('root-mounted');
    const crumbMessages = sent.filter((m) => m.payload.kind === 'breadcrumb');
    expect(crumbMessages).toHaveLength(2);
    expect(crumbMessages[0].payload.document).toBe('col-1-2.5-3');
    expect(crumbMessages[0].payload.crumbs.map((c: unknown[]) => c[0])).toEqual(
      ['script-start', 'dom-content-loaded', 'bundle-start'],
    );
    expect(crumbMessages[1].payload.crumbs.map((c: unknown[]) => c[0])).toEqual(
      ['root-mounted'],
    );
  });

  it('is bounded per page', () => {
    for (let i = 0; i < 100; i++) reportBreadcrumb(`step-${i}`);
    expect(sent.length).toBeLessThanOrEqual(40);
  });

  it('puts the trail and document on a failure report', () => {
    reportBreadcrumb('bundle-start');
    reportUiError({
      kind: 'mount',
      name: 'column page',
      error: new Error('boom'),
      outcome: 'retried',
    });
    const report = sent.find((m) => m.payload.kind === 'mount')?.payload;
    expect(report.document).toBe('col-1-2.5-3');
    expect(report.trail).toContain('bundle-start');
  });
});

describe('installErrorReporting', () => {
  it('reports an unhandled rejection once, as a rejection', () => {
    const realOnError = window.onerror;
    const realOnRejection = window.onunhandledrejection;
    // helpers.js: a rejection is also passed to onerror with this prefix.
    window.onunhandledrejection = ((e: PromiseRejectionEvent) => {
      window.onerror?.(
        `UnhandledRejection: ${(e.reason as Error).message}`,
        undefined,
        undefined,
        undefined,
        e.reason,
      );
    }) as typeof window.onunhandledrejection;
    window.onerror = () => true;
    try {
      installErrorReporting('test page');
      window.onunhandledrejection?.({
        reason: new Error('nobody caught this'),
      } as PromiseRejectionEvent);
      const errors = sent.filter((m) => m.type === 'wm/error');
      expect(errors).toHaveLength(1);
      expect(errors[0].payload.kind).toBe('rejection');
    } finally {
      window.onerror = realOnError;
      window.onunhandledrejection = realOnRejection;
    }
  });
});
