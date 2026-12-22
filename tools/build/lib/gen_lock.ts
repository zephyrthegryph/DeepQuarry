import fs from 'node:fs';
import path from 'node:path';
import { tryDirLock } from './claim_lock';

// A second watcher, prewarm or manual build should check the completed record before
// queueing on the machine-wide compiler. The record and generated files belong to one checkout.
async function withGate<T>(record: string, waiting: () => void, run: () => Promise<T>): Promise<T> {
  const dir = path.resolve(record + '.lock');
  fs.mkdirSync(path.dirname(dir), { recursive: true });
  let announced = false;
  for (;;) {
    const held = tryDirLock(dir, 6 * 3600_000);
    if (held) {
      try {
        return await run();
      } finally {
        held.release();
      }
    }
    if (!announced) waiting();
    announced = true;
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}

// The gate serializes admission and all writers. An admitted compiler retains
// only a reader claim while compiling. A writer keeps the gate while draining
// readers, so a continuous stream of prewarms cannot starve a generator.
let reader = 0;
type Drain = () => Promise<void>;
export async function withGenerationCheck<T>(
  record: string, waiting: () => void, run: (drain: Drain) => Promise<T>,
): Promise<T> {
  return withGate(record, waiting, async () => {
    const dir = path.resolve(record + '.readers');
    return run(async () => {
      if (!fs.existsSync(dir)) return;
      let announced = false;
      for (const name of fs.readdirSync(dir)) {
        if (!/^\d+-\d+$/.test(name)) continue;
        const claim = path.join(dir, name);
        while (fs.existsSync(claim)) {
          // Reuse the build lock's dead owner detection and guarded release.
          const recovered = tryDirLock(claim, 6 * 3600_000);
          if (recovered) {
            recovered.release();
            break;
          }
          if (!announced) waiting();
          announced = true;
          await new Promise((resolve) => setTimeout(resolve, 100));
        }
      }
    });
  });
}

export function withGenLock<T>(record: string, waiting: () => void, run: () => Promise<T>): Promise<T> {
  return withGenerationCheck(record, waiting, async (drain) => {
    await drain();
    return run();
  });
}

export async function withGenerationReader<T>(
  record: string, waiting: () => void, validate: (drain: Drain) => Promise<void>, compile: () => Promise<T>,
): Promise<T> {
  const lease = await withGenerationCheck(record, waiting, async (drain) => {
    await validate(drain);
    const dir = path.resolve(record + '.readers');
    fs.mkdirSync(dir, { recursive: true });
    const held = tryDirLock(path.join(dir, process.pid + '-' + ++reader), 6 * 3600_000);
    if (!held) throw new Error('Could not reserve generated inputs for compilation');
    return held;
  });
  try {
    return await compile();
  } finally {
    lease.release();
  }
}
