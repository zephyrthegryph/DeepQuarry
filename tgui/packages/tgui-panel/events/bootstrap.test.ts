import { describe, expect, it } from 'bun:test';
import { PanelBootstrap } from './bootstrap';

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe('panel bootstrap', () => {
  it('uses the same instance on a slow first response and stops on ack', async () => {
    const sent: string[] = [];
    const page = new PanelBootstrap(
      'one',
      (token) => {
        sent.push(token);
        page.ack(token);
      },
      5,
    );
    page.watch();
    page.watch();
    await wait(30);
    expect(sent).toEqual(['one']);
  });

  it('accepts a queued ack before setup and ignores a prior page ack on reload', async () => {
    const sent: string[] = [];
    const page = new PanelBootstrap('one', (token) => sent.push(token), 5);
    page.ack('one');
    page.watch();
    const next = new PanelBootstrap(
      'two',
      (token) => {
        sent.push(token);
        next.ack(token);
      },
      5,
    );
    next.ack('one');
    next.watch();
    await wait(30);
    expect(sent).toEqual(['two']);
  });
});
