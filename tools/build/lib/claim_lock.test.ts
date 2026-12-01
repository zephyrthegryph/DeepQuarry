// Tests for the shared claim protocol (lib/claim_lock.ts). Run with `bun test tools/build/lib/claim_lock.test.ts`.
import { afterEach, beforeEach, expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { claimDir, reapDir, releaseDirIfMine, tryDirLock } from './claim_lock';

let tmp = '';
beforeEach(() => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dq-claim-'));
});
afterEach(() => fs.rmSync(tmp, { recursive: true, force: true }));

test('a claim is atomic: the second claimer fails and the first holder record is untouched', () => {
  const dir = path.join(tmp, 'slot.1');
  expect(claimDir(dir, { owner: 'a' })).toBe(true);
  expect(claimDir(dir, { owner: 'b' })).toBe(false);
  expect(fs.readFileSync(path.join(dir, 'owner'), 'utf-8')).toBe('a');
  expect(fs.readdirSync(tmp).filter((n) => n.startsWith('.claim.'))).toEqual([]);
});

test('a reaper repeats its judgement under the guard and leaves a slot that is alive again', () => {
  const dir = path.join(tmp, 'slot.1');
  claimDir(dir, { owner: 'x' });
  let calls = 0;
  expect(reapDir(dir, () => (calls++ > 0))).toBe(false); // first look dead is not enough: the re-check under the guard decides
  expect(fs.existsSync(dir)).toBe(true);
  expect(reapDir(dir, () => true)).toBe(true);
  expect(fs.existsSync(dir)).toBe(false);
  fs.mkdirSync(`${dir}.reap`);
  claimDir(dir, { owner: 'y' });
  expect(reapDir(dir, () => true)).toBe(false); // the guard is held by someone else
  expect(fs.existsSync(dir)).toBe(true);
});

test('a holder releases only a directory that is still its own', () => {
  const dir = path.join(tmp, 'slot.1');
  claimDir(dir, { owner: 'new holder' });
  expect(releaseDirIfMine(dir, () => false)).toBe(false);
  expect(fs.existsSync(dir)).toBe(true);
  expect(releaseDirIfMine(dir, () => true)).toBe(true);
});

test('a dir lock: an alive holder is never broken, a dead one is, and a reaped holder cannot release its successor', () => {
  const dir = path.join(tmp, 'registry.lock');
  const a = tryDirLock(dir, 60_000);
  expect(a).not.toBeNull();
  expect(tryDirLock(dir, 60_000)).toBeNull(); // pid alive and recently touched: never broken
  fs.writeFileSync(path.join(dir, 'owner.json'), JSON.stringify({ token: 'dead', pid: 2147480000 }));
  const b = tryDirLock(dir, 60_000);
  expect(b).not.toBeNull();
  a?.release(); // a was replaced: its token is no longer in the owner record
  expect(fs.existsSync(dir)).toBe(true);
  b?.release();
  expect(fs.existsSync(dir)).toBe(false);
});
