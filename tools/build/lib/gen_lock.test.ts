import { afterAll, expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { withGenLock, withGenerationReader } from './gen_lock';
import { readKeyRecord, writeKeyRecord } from './tree_key';

const scratch = fs.mkdtempSync(path.join(fs.existsSync('E:/fluff-cache') ? 'E:/fluff-cache/test-scratch' : os.tmpdir(), 'gen-lock-'));
afterAll(() => fs.rmSync(scratch, { recursive: true, force: true }));

test('concurrent generators check the completed record before running, including after an input edit', async () => {
  const record = path.join(scratch, 'data', 'gen.json');
  let runs = 0;
  let waits = 0;
  const generate = (key: string) => withGenLock(record, () => waits++, async () => {
    if (readKeyRecord(record) === key) return;
    runs++;
    await Bun.sleep(30);
    writeKeyRecord(record, key);
  });
  await Promise.all([generate('a'), generate('a'), generate('a')]);
  expect(runs).toBe(1);
  expect(waits).toBe(2);
  await Promise.all([generate('b'), generate('c')]);
  expect(runs).toBe(3);
  expect(readKeyRecord(record)).toBe('c');
});

test('failed generation releases the lock, independent checkouts can enter concurrently', async () => {
  const record = path.join(scratch, 'failed.json');
  const waiting = () => { throw new Error('unexpected contention'); };
  await expect(withGenLock(record, waiting, async () => {
    await withGenLock(path.join(scratch, 'other.json'), waiting, async () => {});
    throw new Error('generation failed');
  })).rejects.toThrow('generation failed');
  expect(await withGenLock(record, waiting, async () => true)).toBe(true);
});

test('readers overlap and an incompatible writer drains them even on compiler failure', async () => {
  const record = path.join(scratch, 'readers.json');
  const noop = () => {};
  const events: string[] = [];
  let writer: Promise<void> | undefined;
  await withGenerationReader(record, noop, async () => {}, async () => {
    await expect(withGenerationReader(record, noop, async () => {}, async () => {
      events.push('second');
      throw new Error('failed build');
    })).rejects.toThrow('failed build');
    writer = withGenLock(record, noop, async () => { events.push('write'); });
    await Bun.sleep(30);
    events.push('first finished');
  });
  await writer;
  expect(events).toEqual(['second', 'first finished', 'write']);
});
