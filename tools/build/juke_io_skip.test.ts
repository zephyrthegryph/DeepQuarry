import { expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import * as Juke from './juke/index.js';

// Runs one target through the real runner (as build.ts does) and returns whether its `executes` ran.
const runOne = async (target: any): Promise<boolean> => {
  const argv = process.argv;
  const runner = (Juke as any).runner;
  runner.workers = [];
  process.argv = [argv[0], 'build.ts'];
  try {
    runner.configure({ targets: [target], default: target });
    await runner.start();
  } finally {
    process.argv = argv;
  }
  return ran;
};
let ran = false;

// A target with inputs and no outputs always runs, so its inputs are never globbed (the native `dm` target's code/** walk).
test('no outputs: inputs are not evaluated and the target runs', async () => {
  let inputsEvaluated = 0;
  ran = false;
  const target = new (Juke as any).Target({
    name: 'io-skip-no-outputs',
    inputs: () => {
      inputsEvaluated++;
      return ['does/not/matter/**'];
    },
    executes: () => {
      ran = true;
    },
  });
  expect(await runOne(target)).toBe(true);
  expect(inputsEvaluated).toBe(0);
});

// With outputs the mtime comparison is unchanged: up to date skips, a newer input runs.
test('outputs: an up-to-date target skips and a newer input reruns it', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'jukeio-'));
  const input = path.join(root, 'in.txt');
  const output = path.join(root, 'out.txt');
  try {
    fs.writeFileSync(input, 'a');
    fs.writeFileSync(output, 'b');
    const old = new Date(Date.now() - 60_000);
    fs.utimesSync(input, old, old);
    const make = () =>
      new (Juke as any).Target({
        name: 'io-skip-outputs',
        inputs: [input],
        outputs: [output],
        executes: () => {
          ran = true;
        },
      });
    ran = false;
    expect(await runOne(make())).toBe(false);
    const later = new Date(Date.now() + 60_000);
    fs.utimesSync(input, later, later);
    ran = false;
    expect(await runOne(make())).toBe(true);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
