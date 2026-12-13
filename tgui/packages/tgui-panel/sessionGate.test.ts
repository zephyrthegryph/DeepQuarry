import { afterEach, expect, it } from 'bun:test';
import { sessionGate } from './sessionGate';

const origin = 'http://127.0.0.1:18715';
const asset = [
  { src: origin + '/2c/asset.2c836002225a9b44114199ff24081f11.js' },
];
const url = origin + '/session.json';
afterEach(() => window.localStorage.removeItem('last-reconnect:' + url));

it('keeps stale pages from ejecting a live login even without shared storage', async () => {
  let players = 1;
  const request = async () =>
    Response.json({ accepting: 1, phase: 1, revision: 31, players });
  const oldPage = sessionGate(asset, request);
  expect(await oldPage?.()).toBe(false);
  players = 0;
  expect(await oldPage?.()).toBe(true);
  window.localStorage.clear();
  players = 1;
  expect(await oldPage?.()).toBe(false);
});

it('only probes the loopback asset helper and keeps ordinary BYOND retries', async () => {
  expect(
    sessionGate([{ src: 'https://example.test/2c/asset.2c83.js' }]),
  ).toBeUndefined();
  const ordinary = sessionGate(
    asset,
    async () => new Response('', { status: 404 }),
  );
  expect(await ordinary?.()).toBe(true);
});

it('suppresses retries through shutdown and boot, then admits just one page', async () => {
  let accepting: number | null = 1;
  const urls: string[] = [];
  const request = async (target: string) => {
    urls.push(target);
    if (accepting === null) throw new Error('asset helper stopped');
    return Response.json({ accepting, phase: accepting, revision: 5 });
  };
  const chat = sessionGate(asset, request);
  const media = sessionGate(asset, request);
  accepting = null;
  expect(await chat?.()).toBe(false);
  accepting = 0;
  expect(await chat?.()).toBe(false);
  accepting = 1;
  expect(await chat?.()).toBe(true);
  expect(await media?.()).toBe(false);
  expect(new Set(urls)).toEqual(new Set([url]));
});
