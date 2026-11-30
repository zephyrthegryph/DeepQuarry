/**
 * Prewarm on publish. A new compiler version means a new daemon with no session, so the first compile after `current` moves
 * used to be cold (about 100 s for whoever compiled next). Instead the new version is published as a CANDIDATE
 * (`<bin>/next`, lib/dmbc_cache.ts `stageDmbcVersion`): every compile keeps resolving `current`, so the old daemon keeps serving
 * its warm sessions, while a child build compiles master's tree with the candidate compiler and leaves a session in the
 * candidate's daemon. Only then does `current` move (`promoteDmbcVersion`): the swap is immediate for new requests, the old daemon
 * (now superseded) drains and exits, and nobody waits for a cold build.
 *
 * What is prewarmed is what the shared daemon will be asked for: the variants compiled in the last six hours by published compilers
 * (the tail of the compile-stats every compile appends to), most recent first, both when both were used (the production and the
 * unit-test variant share one compile root, hence one session that keeps a state per variant); with no recent record, the unit-test
 * variant, which every focused run and post-push check compiles. Prewarm is skipped, and `current` moves at once as before, when it
 * is switched off (`DQ_DMBC_PREWARM=0`), the machine lacks the memory for a second session next to the old daemon's, or another
 * process is already prewarming. A second variant is warmed only while the memory still allows it.
 *
 * Since 2026-11-30 focused runs and post-push checks compile through the shared daemon (before, they ran one-shot), so the warm-up
 * leaves a daemon session of the candidate that their next compile hits. A caller that sets `DQ_NATIVE_NO_DAEMON=1` by hand still
 * prewarms with a one-shot compile: no session is left, but everything a one-shot compile reuses is keyed by the compiler image
 * (lowering, expansion and map memos, the stored patch base, directive plan and tree), so without it the next compile after a
 * publish relowered the whole program (tools/dmb/doc/retained_frontend.md, "Why builds are slow").
 */
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { dmbcVersionDir, promoteDmbcVersion } from './dmbc_cache';

export type PrewarmVariant = 'production' | 'test';

const LOCK_STALE_MS = 30 * 60 * 1000;
const RECENT_MS = 6 * 3600 * 1000;
/** Free physical memory a prewarm needs: the reserve the daemon keeps plus one cold session's growth. */
const NEED_BYTES = (8 + 12) * 1_000_000_000;

export function prewarmEnabled(env: NodeJS.ProcessEnv = process.env): boolean {
  return (env.DQ_DMBC_PREWARM ?? '1') !== '0';
}

export function daemonStateDir(env: NodeJS.ProcessEnv = process.env): string {
  if (env.DMB_DAEMON_DIR) return env.DMB_DAEMON_DIR;
  if (process.platform === 'win32' && fs.existsSync('E:/dq-cache')) return 'E:/dq-cache/dmb-daemon';
  return path.join(os.homedir(), '.cache', 'dq', 'dmb-daemon');
}

/** The variant the last compile recorded in the stats, when that was recent; null otherwise (`recentVariants`' first). */
export function lastVariant(stateDir: string = daemonStateDir(), now: number = Date.now()): PrewarmVariant | null {
  return recentVariants(stateDir, now)[0] ?? null;
}

/**
 * The variants compiled in the last six hours, most recent first, each once. Compiles a private daemon or a development build
 * served (an experiment's own namespace, a compiler lane's build: `origin` in the record) are not what the shared compiler serves
 * and are passed over; records written before `origin` existed count.
 */
export function recentVariants(stateDir: string = daemonStateDir(), now: number = Date.now()): PrewarmVariant[] {
  let text: string;
  try {
    const file = `${stateDir}/compile-stats.jsonl`;
    const size = fs.statSync(file).size;
    const fd = fs.openSync(file, 'r');
    try {
      const length = Math.min(size, 64 * 1024);
      const buffer = Buffer.alloc(length);
      fs.readSync(fd, buffer, 0, length, size - length);
      text = buffer.toString('utf8');
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return [];
  }
  const found: PrewarmVariant[] = [];
  const lines = text.split('\n').filter((line) => line.trim().startsWith('{'));
  for (let i = lines.length - 1; i >= 0 && found.length < 2; i--) {
    try {
      const record = JSON.parse(lines[i]);
      if (typeof record.variant !== 'string' || typeof record.at_ms !== 'number' || record.error) continue;
      if (now - record.at_ms > RECENT_MS) break;
      const origin = record.origin;
      if (origin && (origin.namespace || origin.provenance === 'development')) continue;
      const variant: PrewarmVariant | null = /^deepquarry\.test\.dme$/i.test(record.variant)
        ? 'test'
        : /^deepquarry\.dme$/i.test(record.variant)
          ? 'production'
          : null;
      if (variant && !found.includes(variant)) found.push(variant);
    } catch {
      // a torn first line of the window
    }
  }
  return found;
}

/** `DQ_DMBC_PREWARM_NEED_GB` overrides the free memory required (default 8 GB reserve + 12 GB for a cold session). */
export function prewarmNeedBytes(env: NodeJS.ProcessEnv = process.env): number {
  const gb = Number(env.DQ_DMBC_PREWARM_NEED_GB);
  return Number.isFinite(gb) && gb > 0 ? gb * 1_000_000_000 : NEED_BYTES;
}

export function enoughMemoryToPrewarm(free: number = os.freemem(), need: number = prewarmNeedBytes()): boolean {
  return free >= need;
}

/** Take the machine-wide prewarm lock (one prewarm at a time). A lock older than half an hour is a crashed holder and is replaced. */
export function acquirePrewarmLock(binDir: string, now: number = Date.now()): (() => void) | null {
  const file = `${binDir}/prewarm.lock`;
  const token = `${process.pid} ${now}\n`;
  try {
    fs.writeFileSync(file, token, { flag: 'wx' });
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'EEXIST') return null;
    let age = 0;
    try {
      age = now - fs.statSync(file).mtimeMs;
    } catch {
      return null;
    }
    if (age < LOCK_STALE_MS) return null;
    fs.writeFileSync(file, token);
  }
  return () => {
    try {
      if (fs.readFileSync(file, 'utf8') === token) fs.rmSync(file, { force: true });
    } catch {
      // already gone
    }
  };
}

/** `variants`: what to warm, in order (the most recently compiled first). */
export type PrewarmDecision = { variants: PrewarmVariant[]; release: () => void } | { skipped: string };

/** Decide whether to prewarm now and, if so, take the lock. */
export function planPrewarm(binDir: string, env: NodeJS.ProcessEnv = process.env): PrewarmDecision {
  if (!prewarmEnabled(env)) return { skipped: 'DQ_DMBC_PREWARM=0' };
  // A caller that set DQ_NATIVE_NO_DAEMON=1 prewarms with a one-shot compile (the child inherits it): it leaves no session, but the
  // image-keyed disk state every later one-shot compile reuses (see the module comment).
  const oneShot = env.DQ_NATIVE_NO_DAEMON === '1';
  // A daemon compile that may not start the candidate's daemon cannot warm it.
  if (!oneShot && env.DMB_DAEMON_AUTOSTART === '0') return { skipped: 'DMB_DAEMON_AUTOSTART=0' };
  // With no recent record, warm the unit-test variant: every focused run and post-push check compiles it, and they are most compiles.
  const recent = recentVariants(daemonStateDir(env));
  const variants: PrewarmVariant[] = recent.length ? recent : ['test'];
  if (!enoughMemoryToPrewarm(os.freemem(), prewarmNeedBytes(env))) return { skipped: `under ${(prewarmNeedBytes(env) / 1e9).toFixed(0)} GB of free memory (${(os.freemem() / 1e9).toFixed(1)} GB free)` };
  const release = acquirePrewarmLock(binDir);
  if (!release) return { skipped: 'another prewarm is running' };
  return { variants, release };
}

/**
 * Compile `variant` of the checkout at `root` with the candidate compiler (`<bin>/v/<id>`), through the ordinary build so it uses
 * the shared compile root and leaves its session in the candidate's daemon. Resolves with the child's exit code; never rejects.
 */
export function runPrewarmBuild(root: string, binDir: string, id: string, variant: PrewarmVariant, timeoutMs = 20 * 60 * 1000): Promise<number> {
  const exe = `${dmbcVersionDir(binDir, id)}/dmbc${process.platform === 'win32' ? '.exe' : ''}`;
  const logDir = `${path.dirname(binDir)}/dmb-prewarm`;
  fs.mkdirSync(logDir, { recursive: true });
  const log = fs.openSync(`${logDir}/${id}-${variant}.log`, 'w');
  return new Promise((resolve) => {
    const child = spawn('bash', ['tools/build/build.sh', 'prewarm', `--prewarm-variant=${variant}`], {
      cwd: root,
      env: { ...process.env, DQ_COMPILER: 'native', DQ_NATIVE_COMPILER: exe, DQ_DREAMCHECKER: '0' },
      stdio: ['ignore', log, log],
      windowsHide: true,
    });
    const timer = setTimeout(() => child.kill(), timeoutMs);
    child.on('error', () => {
      clearTimeout(timer);
      resolve(-1);
    });
    child.on('exit', (code) => {
      clearTimeout(timer);
      resolve(code ?? -1);
    });
  });
}

/**
 * Warm the candidate, variant by variant, then make it current whatever happened (a failed warm-up costs only the cold compile it was
 * meant to save). A later variant is warmed only after the earlier one succeeded and while `enoughMemory()` still holds.
 */
export async function warmAndPromote(
  decision: { variants: PrewarmVariant[]; release: () => void },
  binDir: string,
  id: string,
  warm: (variant: PrewarmVariant) => Promise<number>,
  log: (message: string) => void = () => {},
  enoughMemory: () => boolean = () => enoughMemoryToPrewarm(),
): Promise<{ code: number; seconds: number; warmed: PrewarmVariant[] }> {
  const started = Date.now();
  let code = -1;
  const warmed: PrewarmVariant[] = [];
  try {
    for (const [index, variant] of decision.variants.entries()) {
      if (index > 0 && (code !== 0 || !enoughMemory())) {
        log(`dmbc prewarm: ${variant} not warmed (${code !== 0 ? 'the earlier warm-up failed' : 'not enough free memory'})`);
        break;
      }
      log(`dmbc prewarm: building a ${variant} session with candidate ${id} while the current daemon keeps serving`);
      code = await warm(variant);
      if (code === 0) warmed.push(variant);
    }
  } catch (error) {
    log(`dmbc prewarm failed: ${error instanceof Error ? error.message : error}`);
  } finally {
    promoteDmbcVersion(binDir, id);
    decision.release();
  }
  const seconds = (Date.now() - started) / 1000;
  log(`dmbc prewarm: ${code === 0 ? `sessions ready (${warmed.join(', ')})` : `warm-up exited ${code}`} after ${seconds.toFixed(0)}s; ${id} is now current`);
  return { code, seconds, warmed };
}
