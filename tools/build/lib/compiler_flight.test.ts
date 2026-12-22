import { expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { compilerFlight } from './compiler_flight';

test('only overlapping identical builds with an intact binary can join', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dmb-flight-'));
  const binary = path.join(dir, 'compiler');
  const enter = (rev: string) => compilerFlight(dir, 'test', binary, () => rev);
  try {
    const first = await enter('one');
    const second = enter('one');
    fs.writeFileSync(binary, 'image');
    first.publish();
    first.release();
    const joined = await second;
    expect(joined.joined).toBe(true);
    joined.release();
    const third = await enter('one');
    expect(third.joined).toBe(false);
    const changed = enter('two');
    third.publish();
    third.release();
    const fourth = await changed;
    expect(fourth.joined).toBe(false);
    const failed = enter('two');
    fourth.release();
    const fifth = await failed;
    expect(fifth.joined).toBe(false);
    const replaced = enter('two');
    fifth.publish();
    fs.writeFileSync(binary, 'different image');
    fifth.release();
    const last = await replaced;
    expect(last.joined).toBe(false);
    last.release();
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
