/**
 * One resident dmbc daemon for the whole machine, plus the registry used when a caller opts into a namespace.
 *
 * Every native compile goes through the one shared compiler binary (lib/dmbc_cache.ts `sharedDmbcExe`), so every worktree
 * has the same compiler identity and talks to the same generation endpoint: one daemon serves all checkouts, keeping one
 * retained session per project root (the daemon bounds them by DMB_DAEMON_MEMORY_BUDGET_GB, evicts the least recently
 * used project, exits after DMB_DAEMON_IDLE_EXIT_SECS idle, and exits when its roots are gone). The old per-worktree
 * namespace default is gone: it multiplied an 8 GB daemon per checkout, and only daemons this file registered were ever
 * evicted. Daemons never replace each other: the endpoint is keyed by the compiler image, so a client talks only to the daemon
 * of its own version, a development build (anything not under `<bin>/v/<current>`) runs in a private namespace chosen by dmbc
 * itself, and a daemon leaves only for idleness, memory, or (a superseded published version) having no client left. There is no
 * machine-wide cap and no newcomer-retires-incumbent rule on the daemon side.
 *
 * `DMB_DAEMON_NAMESPACE` set by the caller still isolates that caller (a benchmark or an experiment build). Such a
 * namespace is bookkept here under `DMBC_DAEMON_DIR` (default E:/fluff-cache/dmb-daemon/ns, else ~/.cache/fluff/dmb-daemon/ns):
 * - `<ns>.json`: {namespace, root, lastUsed}, written when a compile in that namespace starts and ends.
 * - `<ns>.lease.<pid>`: one per running compile; live while the pid is alive and the heartbeat (mtime) is under 15 minutes.
 * Before a compile starts, if more namespaces are registered than the cap, the least recently used ones with no live lease are
 * asked to retire (`dmbc --daemon-retire`, which drains running builds first).
 */
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { tryDirLock } from './claim_lock';

const LEASE_STALE_MS = 15 * 60 * 1000;
const LEASE_BEAT_MS = 60 * 1000;
const LOCK_STALE_MS = 15 * 60 * 1000; // a holder whose pid is alive keeps its lock this long without touching it
/** A caller-namespace daemon used within this long is never retired for the count: retirement is for idleness and memory. */
const NAMESPACE_MIN_IDLE_MS = 10 * 60 * 1000;
/** Memory a cold compile of a fresh namespace grows by (matches the daemon's cold growth default), and the reserve the shared daemon keeps free. */
const COLD_GROWTH_BYTES = 12e9;
function freeReserveBytes(): number {
  const gb = Number(process.env.DMB_DAEMON_FREE_RESERVE_GB ?? '12');
  return (Number.isFinite(gb) && gb >= 0 ? gb : 12) * 1e9;
}
/**
 * Memory-aware cap: a caller namespace that would start a cold session while free memory is under reserve + growth makes the
 * shared daemon shed its sessions (every game/test alternation then recompiles in full). Idle caller namespaces are retired
 * first, whatever their recency, least recently used first, until the new one fits; busy ones (live lease) are kept.
 */
export function memoryShortfallBytes(freeBytes: number = os.freemem()): number {
  return Math.max(0, freeReserveBytes() + COLD_GROWTH_BYTES - freeBytes);
}

export function daemonRegistryDir(): string {
  if (process.env.DMBC_DAEMON_DIR) return process.env.DMBC_DAEMON_DIR;
  if (process.platform === 'win32' && fs.existsSync('E:/fluff-cache')) return 'E:/fluff-cache/dmb-daemon/ns';
  return path.join(os.homedir(), '.cache', 'fluff', 'dmb-daemon', 'ns');
}

export function maxResidentDaemons(): number {
  const raw = process.env.DMBC_MAX_DAEMONS ?? '2';
  if (!/^[0-9]+$/.test(raw)) throw new Error('DMBC_MAX_DAEMONS must be a non-negative integer.');
  return Number(raw);
}

/** The namespace a compile uses: the caller's override, else none (the one machine-wide daemon). */
export function effectiveNamespace(): string | undefined {
  return process.env.DMB_DAEMON_NAMESPACE || undefined;
}

function pidAlive(pid: number): boolean {
  if (!pid || Number.isNaN(pid)) return false;
  try { process.kill(pid, 0); return true; }
  catch (error) { return (error as NodeJS.ErrnoException)?.code === 'EPERM'; }
}

function log(message: string): void {
  try { process.stderr.write(`dmbc daemons: ${message}\n`); } catch { /* logging only */ }
}

function liveLeases(dir: string, namespace: string): number {
  let live = 0;
  for (const name of fs.readdirSync(dir)) {
    if (!name.startsWith(`${namespace}.lease.`)) continue;
    const file = path.join(dir, name);
    const pid = Number(name.slice(`${namespace}.lease.`.length));
    let fresh = false;
    try { fresh = Date.now() - fs.statSync(file).mtimeMs < LEASE_STALE_MS; } catch { /* raced away */ }
    if (pidAlive(pid) && fresh) live++;
    else try { fs.unlinkSync(file); } catch { /* raced away */ }
  }
  return live;
}

function withLock<T>(dir: string, body: () => T): T {
  // The one claim protocol (claim_lock.ts): atomic claim with an owner record, a stale break only for a dead pid (an alive holder's lock is
  // never broken while it works: its body can run several 15 s retire calls), release only while the lock is still ours.
  const lock = path.join(dir, 'registry.lock');
  const deadline = Date.now() + 30_000;
  for (;;) {
    const held = tryDirLock(lock, LOCK_STALE_MS);
    if (held) {
      try { return body(); } finally { held.release(); }
    }
    if (Date.now() > deadline) return body(); // never block a build on bookkeeping
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
  }
}

function writeEntry(dir: string, namespace: string, root: string): void {
  fs.writeFileSync(path.join(dir, `${namespace}.json`), JSON.stringify({ namespace, root, lastUsed: Date.now() }));
}

function readEntries(dir: string): { namespace: string; root: string; lastUsed: number }[] {
  const entries = [];
  for (const name of fs.readdirSync(dir)) {
    if (!name.endsWith('.json')) continue;
    try {
      const entry = JSON.parse(fs.readFileSync(path.join(dir, name), 'utf8'));
      if (typeof entry.namespace === 'string' && typeof entry.lastUsed === 'number') entries.push(entry);
    } catch { /* torn write: ignore */ }
  }
  return entries;
}

function retire(executable: string, namespace: string): string {
  const result = spawnSync(executable, ['--daemon-retire'], {
    env: { ...process.env, DMB_DAEMON_NAMESPACE: namespace, DMB_DAEMON_AUTOSTART: '0' },
    encoding: 'utf8', timeout: 15_000, windowsHide: true,
  });
  if (result.status === 0) return result.stdout.trim() || 'retiring';
  return `failed (${(result.stderr || result.error?.message || `status ${result.status}`).trim()})`;
}

export type DaemonScope = { namespace: string | undefined; release(): void };

/** Roots whose daemon is never evicted for the cap: `DMBC_KEEP_ROOTS` is a ';'-separated list (default none). */
function keptRoot(root: string): boolean {
  const raw = process.env.DMBC_KEEP_ROOTS ?? '';
  const norm = (p: string) => path.resolve(p).replace(/\\/g, '/').toLowerCase();
  return raw.split(';').filter(Boolean).some((keep) => norm(keep) === norm(root));
}

/**
 * Enter the compile's daemon scope. Every native dmbc spawn goes through here. Without a caller namespace the compile uses
 * the one machine-wide daemon and there is nothing to bookkeep (the daemon caps and retires itself). With a namespace it takes
 * a lease and evicts least-recently-used idle namespaces beyond the cap. Never throws: bookkeeping failure only loses the cap.
 */
/** Git for Windows' bash.exe from PATH (never System32's WSL launcher or a WindowsApps alias); undefined when there is none. */
export function gitBashPath(envPath: string = process.env.PATH ?? ''): string | undefined {
  for (const dir of envPath.split(path.delimiter)) {
    if (!dir || /[\\/]windows[\\/]system32/i.test(dir) || /WindowsApps/i.test(dir)) continue;
    const candidate = path.join(dir, 'bash.exe');
    if (fs.existsSync(candidate)) return candidate;
  }
  return undefined;
}

/**
 * The disk budget (tools/disk_budget.sh, tools/ci/disk_budget.toml) is enforced whenever a compile enters a daemon scope, i.e. whenever a
 * dmbc daemon may start: detached, and the script itself throttles to once per 10 minutes, so a compile never waits for it. Never throws.
 */
function enforceDiskBudget(root: string): void {
  if (process.env.DISK_BUDGET === 'off') return;
  try {
    const script = path.join(path.resolve(root), 'tools', 'disk_budget.sh');
    if (!fs.existsSync(script)) return;
    // The script's own throttle (enforce.stamp, 10 minutes), checked here first so nine compiles of ten start nothing at all.
    const cache = (process.env.TOOLS_CACHE_ROOT ?? 'E:/fluff-cache').replace(/[\\/]+$/, '');
    const stamp = path.join(process.env.DISK_STATE ?? path.join(cache, 'disk-budget'), 'enforce.stamp');
    try {
      if (Date.now() - fs.statSync(stamp).mtimeMs < 10 * 60_000) return;
    } catch { /* no stamp yet: the enforcement is due */ }
    const args = [script, 'enforce', '--quiet', '--throttle', '10'];
    // The enforcement outlives the build, so it is started through tools/lib/detach_process.sh: on Windows that gives it a hidden console of
    // its own. Neither node's `detached: true` (no console: bash's first native child, git, then opens one, a visible window under
    // Windows Terminal) nor `conhost --headless` (it exits early and takes the script with it) works. The bash that runs detach_process is an
    // ordinary child sharing this build's console, and returns at once.
    const detach = path.join(path.resolve(root), 'tools', 'lib', 'detach_process.sh');
    const bash = process.platform === 'win32' ? gitBashPath() : 'bash';
    if (!bash) return;
    const child = fs.existsSync(detach)
      ? spawn(bash, ['-c', 'source "$1"; shift; detach_process /dev/null bash "$@"', 'detach_process', detach, ...args], { stdio: 'ignore', windowsHide: true })
      : spawn(bash, args, { stdio: 'ignore', windowsHide: true });
    child.on('error', () => { /* no bash on PATH: the lease and release hooks still enforce */ });
    child.unref();
  } catch { /* housekeeping only */ }
}

export function enterDaemonScope(root: string, executable: string): DaemonScope {
  enforceDiskBudget(root);
  const namespace = effectiveNamespace();
  if (!namespace) {
    delete process.env.DMB_DAEMON_NAMESPACE;
    return { namespace, release() {} };
  }
  let dir: string;
  let lease: string;
  let beat: NodeJS.Timeout | undefined;
  try {
    dir = daemonRegistryDir();
    fs.mkdirSync(dir, { recursive: true });
    lease = path.join(dir, `${namespace}.lease.${process.pid}`);
    withLock(dir, () => {
      fs.writeFileSync(lease, String(Date.now()));
      writeEntry(dir, namespace, path.resolve(root));
      const cap = maxResidentDaemons();
      if (cap === 0) return;
      const others = readEntries(dir).filter((entry) => entry.namespace !== namespace).sort((a, b) => a.lastUsed - b.lastUsed);
      let resident = others.length + 1;
      for (const entry of others) {
        if (resident <= cap) break;
        if (keptRoot(entry.root)) { log(`keeping ${entry.namespace} (${entry.root}): DMBC_KEEP_ROOTS`); continue; }
        if (Date.now() - entry.lastUsed < NAMESPACE_MIN_IDLE_MS) { log(`keeping ${entry.namespace} (${entry.root}): used within the last ${NAMESPACE_MIN_IDLE_MS / 60000} minutes`); continue; }
        if (liveLeases(dir, entry.namespace) > 0) { log(`keeping ${entry.namespace} (${entry.root}): a build is running`); continue; }
        const outcome = retire(executable, entry.namespace);
        log(`evicting idle ${entry.namespace} (${entry.root}) to stay within DMBC_MAX_DAEMONS=${cap}: ${outcome}`);
        if (outcome.startsWith('failed')) continue; // still resident as far as we know: keep it registered
        try { fs.unlinkSync(path.join(dir, `${entry.namespace}.json`)); } catch { /* raced away */ }
        resident--;
      }
      if (cap > 0 && memoryShortfallBytes() > 0) {
        for (const entry of others) {
          if (memoryShortfallBytes() <= 0) break;
          if (!fs.existsSync(path.join(dir, `${entry.namespace}.json`))) continue; // already retired above
          if (liveLeases(dir, entry.namespace) > 0 || keptRoot(entry.root)) continue;
          const outcome = retire(executable, entry.namespace);
          log(`free memory ${(os.freemem() / 1e9).toFixed(1)} GB is under reserve + cold growth: retired idle ${entry.namespace} (${entry.root}): ${outcome}`);
          if (outcome.startsWith('failed')) continue;
          try { fs.unlinkSync(path.join(dir, `${entry.namespace}.json`)); } catch { /* raced away */ }
          resident--;
          break; // the daemon exits asynchronously: one retirement per start, the next start re-checks
        }
        if (memoryShortfallBytes() > 0) log(`warning: free memory is ${(os.freemem() / 1e9).toFixed(1)} GB, under the ${(freeReserveBytes() / 1e9).toFixed(0)} GB reserve plus a cold compile; the shared session may be evicted`);
      }
      if (resident > cap) log(`${resident} daemons resident, cap ${cap}: the rest are busy; the cap is soft until they finish`);
    });
    beat = setInterval(() => { try { const now = new Date(); fs.utimesSync(lease, now, now); } catch { /* lease gone */ } }, LEASE_BEAT_MS);
    beat.unref();
  } catch (error) {
    log(`registry unavailable, resident-daemon cap not enforced: ${error}`);
    return { namespace, release() {} };
  }
  return {
    namespace,
    release() {
      if (beat) clearInterval(beat);
      try { fs.unlinkSync(lease); } catch { /* already gone */ }
      try { withLock(dir, () => writeEntry(dir, namespace, path.resolve(root))); } catch { /* bookkeeping only */ }
    },
  };
}
