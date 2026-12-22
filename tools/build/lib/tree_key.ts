// A cheap "did anything under these paths change?" key from git, for the build's skip-when-unchanged records (fluffstation.dme
// generation, `analyze gen`, validate-dme). Walking and stat-ing the ~8k .dm files in Bun took 1.5-16 s on a loaded machine (and
// blocked the event loop); git keeps those stats in its index and answers in well under a second.
//
// The key is: the index entries of the paths (`git ls-files -s`: blob ids), `git status` of the paths with untracked AND ignored files listed one
// by one (ignored build output such as code/engine/_generated counts), and the size and mtime of every file that status lists (so an
// edit to an already-modified or ignored file changes the key). Extra files (a binary outside git, say) are keyed by size and mtime.
// A file whose content is unchanged but was touched is not listed by status, so it keeps the key, which is the point.
// Returns null when git is unavailable: callers then run their step as if the key had changed.
import { execFile, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';

const git = (cwd: string, args: string[]): Promise<string | null> =>
  new Promise((resolve) => {
    // --no-optional-locks: status must not take index.lock (another git command may run in this worktree).
    // A cache hint must not hold the checkout's generation lock indefinitely.
    // Resolve on the deadline even if a pipe's close notification never arrives.
    const child = execFile('git', ['--no-optional-locks', ...args], { cwd, encoding: 'utf-8', maxBuffer: 256 * 1024 * 1024, windowsHide: true }, (err, stdout) => {
      clearTimeout(deadline);
      resolve(err ? null : stdout);
    });
    const deadline = setTimeout(() => {
      console.warn(`tree_key: git ${args[0]} exceeded 10s, skipping this cache lookup`);
      resolve(null);
      if (child.exitCode === null) child.kill();
    }, 10_000);
  });

const statOf = (file: string): string => {
  try {
    const st = fs.statSync(file);
    return `${st.size}:${st.mtimeMs}`;
  } catch {
    return 'missing';
  }
};

// A `git status --porcelain=v1 -z` token is `XY path`; a rename's second token is its bare old path, which is stat-ed too (harmless).

export const gitTreeKey = async (
  root: string,
  label: string,
  paths: string[],
  extraFiles: string[] = [],
  // false: an ignored file counts by presence only (gen_dme.py leaves ignored build output out of the manifest, so the bindings
  // generator rewriting _bindings.dm must not make it run again).
  statIgnored = true,
): Promise<string | null> => {
  const [tree, status] = await Promise.all([
    git(root, ['ls-files', '-s', '--', ...paths]),
    git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all', '--ignored=traditional', '--', ...paths]),
  ]);
  if (tree === null || status === null) return null;
  const hash = createHash('sha256').update(`tree-key-v1|${label}|`).update(tree).update('\0|').update(status).update('\0|');
  for (const t of status.split('\0')) {
    if (!t) continue;
    const p = t.length > 3 && t[2] === ' ' ? t.slice(3) : t;
    if (!statIgnored && t.startsWith('!! ')) continue;
    hash.update(`${p}=${statOf(`${root}/${p}`)}\n`);
  }
  for (const f of extraFiles) hash.update(`extra ${f}=${statOf(f)}\n`);
  return hash.digest('hex');
};

/** The key stored in a record file by writeKeyRecord, or null. */
export const readKeyRecord = (file: string): string | null => {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf-8')).key ?? null;
  } catch {
    return null;
  }
};

export const writeKeyRecord = (file: string, key: string): void => {
  fs.mkdirSync(file.replace(/[/\\][^/\\]*$/, ''), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ key, checkedAt: new Date().toISOString() }));
};

/** Async spawn with captured output (spawnSync blocks Bun's event loop, so every target beside it stalls for its whole run).
 * Resolves when the process EXITS, then gives its pipes a moment to drain; it does not wait for the pipes to close. A child may
 * leave something running that inherited those pipes (`analyze gen` starting the resident compiler daemon did), and waiting for
 * the close then meant waiting for that process: a build sat in `gen` for half an hour until the idle daemon left. */
export const runCaptured = (
  cmd: string,
  args: string[],
  opts: { cwd?: string; env?: NodeJS.ProcessEnv; drainMs?: number } = {},
): Promise<{ status: number | null; out: string; error?: Error }> =>
  new Promise((resolve) => {
    const { drainMs = 500, ...spawnOpts } = opts;
    let stdout = '';
    let stderr = '';
    let settled = false;
    const finish = (status: number | null, error?: Error) => {
      if (settled) return;
      settled = true;
      child.stdout?.destroy();
      child.stderr?.destroy();
      const out = `${stdout}${stderr}`;
      resolve(error ? { status: null, out, error } : { status, out });
    };
    const child = spawn(cmd, args, { ...spawnOpts, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    child.stdout?.setEncoding('utf-8').on('data', (chunk: string) => { stdout += chunk; });
    child.stderr?.setEncoding('utf-8').on('data', (chunk: string) => { stderr += chunk; });
    child.on('error', (error) => finish(null, error));
    let exitStatus: number | null = null;
    child.on('exit', (code, signal) => {
      exitStatus = code ?? (signal ? 1 : 0);
      setTimeout(() => finish(exitStatus), drainMs);
    });
    child.on('close', (code, signal) => finish(code ?? exitStatus ?? (signal ? 1 : 0)));
  });
