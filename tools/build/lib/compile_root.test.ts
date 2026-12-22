import { afterEach, beforeEach, expect, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { copyBackOutputs, copyFileRetrying, daemonCompile, LINK_ROOT_SUFFIX, lastDaemonMarker, lastUseMarker, poolRootName, releaseCompileRoot, removeLink, rootKey, rootPreference, sharedRootEnabled, syncCompileRoot, variantKey, withSharedCompileRoot } from './compile_root';
import { slotOrder } from './machine_slots';

const made: string[] = [];
function temp(name: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `root-${name}-`));
  made.push(dir);
  return dir;
}
function worktree(name: string, files: Record<string, string>): string {
  const dir = temp(name);
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
    fs.writeFileSync(path.join(dir, file), text);
  }
  return dir;
}
// The machine-slot layer reads process.env, not the env a caller passes, so a test that wants no slot wait must switch slots off
// for the process; otherwise it queues behind another lane's real dmb_root_<stem> slot and times out.
let savedSlots: string | undefined;
beforeEach(() => {
  savedSlots = process.env.MACHINE_SLOTS;
  process.env.MACHINE_SLOTS = '0';
});
afterEach(() => {
  if (savedSlots === undefined) delete process.env.MACHINE_SLOTS;
  else process.env.MACHINE_SLOTS = savedSlots;
  // Test cleanup only: the roots hold no link by then (each test releases them), and these are temp directories.
  for (const dir of made.splice(0)) {
    try { for (const entry of fs.readdirSync(dir)) { const p = path.join(dir, entry); if (fs.lstatSync(p).isSymbolicLink()) removeLink(p); } } catch { /* ignore */ }
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('variant keys are the manifest stem and the feature is on by default', () => {
  expect(variantKey('E:/x/fluffstation.dme')).toBe('fluffstation');
  expect(variantKey('E:/x/fluffstation.test.dme')).toBe('fluffstation.test');
  // One compile root per project: the game, test and bench manifests are variants of one session.
  expect(rootKey('E:/x/fluffstation.dme')).toBe('fluffstation');
  expect(rootKey('E:/x/fluffstation.test.dme')).toBe('fluffstation');
  expect(rootKey('E:/x/fluffstation.bench.dme')).toBe('fluffstation');
  expect(sharedRootEnabled({})).toBe(true);
  expect(sharedRootEnabled({ SHARED_ROOT: '0' })).toBe(false);
});

test('a root becomes a view of the worktree: input dirs linked, root files copied, tooling and dotfiles left out', () => {
  const wt = worktree('a', { 'fluffstation.dme': '#include "code/a.dm"', 'code/a.dm': 'A', 'icons/gen/x.dmi': 'I', 'tools/t.ts': 'T', 'node_modules/m.js': 'M', '.git': 'gitdir', 'palette.dmm': 'P', 'old.dmb': 'OUT' });
  const root = path.join(temp('root'), 'fluffstation');
  const report = syncCompileRoot(wt, root, path.join(wt, 'fluffstation.dme'));
  expect(report.linked.sort()).toEqual(['code', 'icons']);
  expect(fs.readFileSync(path.join(root, 'code/a.dm'), 'utf8')).toBe('A');
  expect(fs.readFileSync(path.join(root, 'icons/gen/x.dmi'), 'utf8')).toBe('I');
  expect(fs.readFileSync(path.join(root, 'fluffstation.dme'), 'utf8')).toBe('#include "code/a.dm"');
  expect(fs.existsSync(path.join(root, 'palette.dmm'))).toBe(true);
  for (const absent of ['tools', 'node_modules', '.git', 'old.dmb']) expect(fs.existsSync(path.join(root, absent))).toBe(false);
  // Idempotent: nothing changes the second time, and an unchanged file keeps its stamp.
  const stamp = fs.statSync(path.join(root, 'fluffstation.dme')).mtimeMs;
  const again = syncCompileRoot(wt, root, path.join(wt, 'fluffstation.dme'));
  expect(again).toEqual({ linked: [], unlinked: [], copied: [], removed: [] });
  expect(fs.statSync(path.join(root, 'fluffstation.dme')).mtimeMs).toBe(stamp);
  releaseCompileRoot(root);
});

test('re-pointing to another worktree never touches either worktree, and content-equal root files keep their stamp', () => {
  const a = worktree('a', { 'fluffstation.dme': 'dme', 'code/a.dm': 'from A', 'palette.dmm': 'same', 'extra.dmm': 'only A' });
  const b = worktree('b', { 'fluffstation.dme': 'dme', 'code/a.dm': 'from B', 'palette.dmm': 'same' });
  const root = path.join(temp('root'), 'fluffstation');
  syncCompileRoot(a, root, path.join(a, 'fluffstation.dme'));
  const stamp = fs.statSync(path.join(root, 'palette.dmm')).mtimeMs;
  const report = syncCompileRoot(b, root, path.join(b, 'fluffstation.dme'));
  expect(report.linked).toEqual(['code']);
  expect(report.removed).toEqual(['extra.dmm']);
  expect(fs.readFileSync(path.join(root, 'code/a.dm'), 'utf8')).toBe('from B');
  expect(fs.statSync(path.join(root, 'palette.dmm')).mtimeMs).toBe(stamp);
  // Both worktrees are intact, including through a write into the root's view of B.
  expect(fs.readFileSync(path.join(a, 'code/a.dm'), 'utf8')).toBe('from A');
  expect(fs.readFileSync(path.join(b, 'code/a.dm'), 'utf8')).toBe('from B');
  expect(releaseCompileRoot(root)).toEqual(['code']);
  expect(fs.readFileSync(path.join(a, 'code/a.dm'), 'utf8')).toBe('from A');
  expect(fs.readFileSync(path.join(b, 'code/a.dm'), 'utf8')).toBe('from B');
  expect(fs.existsSync(path.join(root, 'code'))).toBe(false);
});

test('a real directory where a link belongs is an error, never cleared', () => {
  const wt = worktree('a', { 'fluffstation.dme': 'dme', 'code/a.dm': 'A' });
  const root = path.join(temp('root'), 'fluffstation');
  fs.mkdirSync(path.join(root, 'code'), { recursive: true });
  fs.writeFileSync(path.join(root, 'code', 'precious.txt'), 'keep');
  expect(() => syncCompileRoot(wt, root, path.join(wt, 'fluffstation.dme'))).toThrow('real file or directory');
  expect(fs.readFileSync(path.join(root, 'code', 'precious.txt'), 'utf8')).toBe('keep');
  expect(() => removeLink(path.join(root, 'code'))).toThrow('not a link');
});

test('outputs are copied back only after success, replacing the worktree files atomically', async () => {
  const wt = worktree('a', { 'fluffstation.dme': 'dme', 'code/a.dm': 'A', 'fluffstation.dmb': 'OLD', 'fluffstation.rsc': 'OLDRSC' });
  const roots = temp('roots');
  const env = { COMPILE_ROOTS: roots, MACHINE_SLOTS: '0' } as NodeJS.ProcessEnv;
  const manifest = path.join(wt, 'fluffstation.dme');
  const compile = async (run: { root: string; relativeManifest: string }) => {
    expect(run.relativeManifest).toBe('fluffstation.dme');
    expect(fs.readFileSync(path.join(run.root, 'code/a.dm'), 'utf8')).toBe('A');
    fs.writeFileSync(path.join(run.root, 'fluffstation.dmb'), 'NEW');
    fs.writeFileSync(path.join(run.root, 'fluffstation.dmb-delta'), 'PATCH');
    fs.writeFileSync(path.join(run.root, 'fluffstation.rsc'), 'NEWRSC');
    fs.writeFileSync(path.join(run.root, 'fluffstation.dmb-pair.json'), '{"pair":"1"}');
    return { code: 0 };
  };
  const failed = await withSharedCompileRoot(wt, manifest, (r: { code: number }) => r.code === 0, async (run) => { fs.writeFileSync(path.join(run.root, 'fluffstation.dmb'), 'BAD'); return { code: 1 }; }, undefined, env);
  expect(failed?.result.code).toBe(1);
  expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb'), 'utf8')).toBe('OLD');
  const ok = await withSharedCompileRoot(wt, manifest, (r: { code: number }) => r.code === 0, compile, undefined, env);
  expect(ok?.result.code).toBe(0);
  expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb'), 'utf8')).toBe('NEW');
  expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb-delta'), 'utf8')).toBe('PATCH');
  expect(fs.readFileSync(path.join(wt, 'fluffstation.rsc'), 'utf8')).toBe('NEWRSC');
  expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb-pair.json'), 'utf8')).toBe('{"pair":"1"}');
  // The root holds no link once the compile is over, and the worktree still has its sources.
  expect(fs.readdirSync(path.join(roots, `fluffstation${LINK_ROOT_SUFFIX}`)).filter((name) => fs.lstatSync(path.join(roots, `fluffstation${LINK_ROOT_SUFFIX}`, name)).isSymbolicLink())).toEqual([]);
  expect(fs.readFileSync(path.join(wt, 'code/a.dm'), 'utf8')).toBe('A');
  // An identical receipt means nothing is copied the next time.
  expect(copyBackOutputs(path.join(roots, `fluffstation${LINK_ROOT_SUFFIX}`), wt, 'fluffstation')).toEqual([]);
});

test('a link is released even when the compile throws, and sharing does not apply off the worktree root or when disabled', async () => {
  const wt = worktree('a', { 'fluffstation.dme': 'dme', 'code/a.dm': 'A', 'sub/other.dme': 'x' });
  const roots = temp('roots');
  const env = { COMPILE_ROOTS: roots, MACHINE_SLOTS: '0' } as NodeJS.ProcessEnv;
  await expect(withSharedCompileRoot(wt, path.join(wt, 'fluffstation.dme'), () => true, async () => { throw new Error('boom'); }, undefined, env)).rejects.toThrow('boom');
  expect(fs.existsSync(path.join(roots, 'fluffstation', 'code'))).toBe(false);
  expect(fs.readFileSync(path.join(wt, 'code/a.dm'), 'utf8')).toBe('A');
  expect(await withSharedCompileRoot(wt, path.join(wt, 'sub/other.dme'), () => true, async () => 1, undefined, env)).toBeUndefined();
  expect(await withSharedCompileRoot(wt, path.join(wt, 'fluffstation.dme'), () => true, async () => 1, undefined, { ...env, SHARED_ROOT: '0' })).toBeUndefined();
});

test('a lock file (*.lk) in the worktree is never copied into the root, and a stale one in the root is never deleted', () => {
  const wt = worktree('lk', { 'fluffstation.dme': 'x', 'fluffstation.rsc.lk': 'held', 'code/a.dm': 'A' });
  const root = temp('lk-root');
  fs.writeFileSync(path.join(root, 'old.rsc.lk'), 'held by a world');
  const report = syncCompileRoot(wt, root, path.join(wt, 'fluffstation.dme'));
  expect(report.copied).toEqual(['fluffstation.dme']);
  expect(fs.existsSync(path.join(root, 'fluffstation.rsc.lk'))).toBe(false);
  expect(fs.existsSync(path.join(root, 'old.rsc.lk'))).toBe(true);
  for (const entry of fs.readdirSync(root)) { const p = path.join(root, entry); if (fs.lstatSync(p).isSymbolicLink()) removeLink(p); }
});

test('a busy file is retried briefly, then fails with a clear message', () => {
  const dir = temp('busy');
  const from = path.join(dir, 'a'); const to = path.join(dir, 'b');
  fs.writeFileSync(from, 'data');
  let calls = 0;
  const flaky = (a: string, b: string) => { if (++calls < 3) throw Object.assign(new Error('busy'), { code: 'EBUSY' }); fs.copyFileSync(a, b); };
  copyFileRetrying(from, to, 5, 1, flaky);
  expect(calls).toBe(3);
  expect(fs.readFileSync(to, 'utf8')).toBe('data');
  const always = () => { throw Object.assign(new Error('busy'), { code: 'EBUSY' }); };
  expect(() => copyFileRetrying(from, path.join(dir, 'c'), 3, 1, always)).toThrow(/stayed busy.*3 attempts.*never delete lock files/);
  const other = () => { throw Object.assign(new Error('nope'), { code: 'ENOENT' }); };
  let n = 0;
  expect(() => copyFileRetrying(from, path.join(dir, 'd'), 3, 1, (a, b) => { n++; other(); })).toThrow('nope');
  expect(n).toBe(1);
});

test('copy back skips an archive the worktree already holds and the root carries the link marker', () => {
  const wt = worktree('arch', { 'fluffstation.dme': 'dme', 'fluffstation.dmb': 'OLD', 'fluffstation.rsc': 'SAMERSC' });
  const root = path.join(temp('arch-root'), `fluffstation${LINK_ROOT_SUFFIX}`);
  fs.mkdirSync(root, { recursive: true });
  const receipt = (dmb: string) => JSON.stringify({ version: 1, id: dmb, dmb_bytes: dmb.length, dmb_hash: dmb, rsc_bytes: 7, rsc_hash: 'h' });
  fs.writeFileSync(path.join(wt, 'fluffstation.dmb-pair.json'), receipt('old'));
  fs.writeFileSync(path.join(root, 'fluffstation.dmb'), 'NEWPROGRAM');
  fs.writeFileSync(path.join(root, 'fluffstation.rsc'), 'SAMERSC');
  fs.writeFileSync(path.join(root, 'fluffstation.dmb-pair.json'), receipt('new'));
  // The root's archive would differ in content if it were copied; only the receipt says it is the same archive.
  expect(copyBackOutputs(root, wt, 'fluffstation')).toEqual(['fluffstation.dmb', 'fluffstation.dmb-pair.json']);
  expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb'), 'utf8')).toBe('NEWPROGRAM');
  expect(fs.readFileSync(path.join(wt, 'fluffstation.rsc'), 'utf8')).toBe('SAMERSC');
  syncCompileRoot(wt, root, path.join(wt, 'fluffstation.dme'));
  expect(fs.existsSync(path.join(root, '.dmb-link-outputs'))).toBe(true);
});

test('root N of a key keeps the link suffix last, and the most recently used free root is preferred', () => {
  expect(poolRootName('fluffstation', 1, LINK_ROOT_SUFFIX)).toBe(`fluffstation${LINK_ROOT_SUFFIX}`);
  expect(poolRootName('fluffstation', 2, LINK_ROOT_SUFFIX)).toBe(`fluffstation-r2${LINK_ROOT_SUFFIX}`);
  expect(poolRootName('fluffstation', 3)).toBe('fluffstation-r3');
  const roots = temp('roots');
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 3)).toEqual([1, 2, 3]);
  const mark = (index: number, at: number) => {
    const marker = lastUseMarker(roots, poolRootName('fluffstation', index, LINK_ROOT_SUFFIX));
    fs.writeFileSync(marker, 'x');
    fs.utimesSync(marker, at, at);
  };
  mark(1, 1000);
  mark(3, 2000);
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 3)).toEqual([3, 1, 2]);
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2)).toEqual([1, 2]);
  // The slot layer tries the preferred numbers first and every other number after them, never one out of range.
  expect(slotOrder(3, () => [3, 9, 3, 0])).toEqual([3, 1, 2]);
  expect(slotOrder(2)).toEqual([1, 2]);
});

test('concurrent compiles of two worktrees take two roots, each a view of its own worktree; a third waits for a free one', async () => {
  const slotsDir = temp('slots');
  const saved = { dir: process.env.MACHINE_SLOTS_DIR, count: process.env.SLOTS_DM_COMPILE, poll: process.env.SLOTS_POLL_SEC, prio: process.env.SLOT_PRIORITY };
  process.env.MACHINE_SLOTS = '1';
  process.env.MACHINE_SLOTS_DIR = slotsDir;
  process.env.SLOTS_DM_COMPILE = '2';
  process.env.SLOT_PRIORITY = '1';
  try {
    const roots = temp('roots');
    const env = { COMPILE_ROOTS: roots } as NodeJS.ProcessEnv;
    const trees = ['a', 'b', 'c'].map((name) => worktree(name, { 'fluffstation.dme': `dme ${name}`, 'code/a.dm': name.toUpperCase() }));
    const seen: { tree: number; root: string; source: string; at: number }[] = [];
    let open = 0;
    let most = 0;
    const gates: (() => void)[] = [];
    const compile = (tree: number) => async (run: { root: string }) => {
      open++;
      most = Math.max(most, open);
      seen.push({ tree, root: path.basename(run.root), source: fs.readFileSync(path.join(run.root, 'code/a.dm'), 'utf8'), at: Date.now() });
      await new Promise<void>((resolve) => gates.push(resolve));
      fs.writeFileSync(path.join(run.root, 'fluffstation.dmb'), `OUT ${tree}`);
      open--;
      return { code: 0 };
    };
    const runs = trees.map((wt, tree) => withSharedCompileRoot(wt, path.join(wt, 'fluffstation.dme'), (r: { code: number }) => r.code === 0, compile(tree), () => {}, env));
    const until = async (cond: () => boolean) => { for (let i = 0; i < 400 && !cond(); i++) await new Promise((r) => setTimeout(r, 25)); expect(cond()).toBe(true); };
    await until(() => seen.length === 2);
    // Two run at once, in different roots, each seeing its own worktree's source; the third is queued for a compile slot.
    expect(new Set(seen.map((entry) => entry.root)).size).toBe(2);
    for (const entry of seen) expect(entry.source).toBe('ABC'[entry.tree]);
    await new Promise((r) => setTimeout(r, 300));
    expect(seen.length).toBe(2);
    gates.shift()!();
    await until(() => seen.length === 3);
    expect(seen[2].source).toBe('ABC'[seen[2].tree]);
    while (gates.length) gates.shift()!();
    const results = await Promise.all(runs);
    expect(results.every((r) => r?.result.code === 0)).toBe(true);
    expect(most).toBe(2);
    // Each worktree got its own output back; no root holds a link afterwards.
    trees.forEach((wt, tree) => {
      expect(fs.readFileSync(path.join(wt, 'fluffstation.dmb'), 'utf8')).toBe(`OUT ${tree}`);
    });
    for (const name of fs.readdirSync(roots).filter((entry) => !entry.endsWith('.last-compile') && !entry.endsWith('.last-daemon'))) {
      expect(fs.readdirSync(path.join(roots, name)).filter((entry) => fs.lstatSync(path.join(roots, name, entry)).isSymbolicLink())).toEqual([]);
    }
    expect(fs.readdirSync(roots).filter((name) => !name.endsWith('.last-compile') && !name.endsWith('.last-daemon')).sort()).toEqual([`fluffstation${LINK_ROOT_SUFFIX}`, `fluffstation-r2${LINK_ROOT_SUFFIX}`]);
    // The last-use marker lives beside each root, never inside it (a new name there would change the root's folder listing).
    for (const name of [`fluffstation${LINK_ROOT_SUFFIX}`, `fluffstation-r2${LINK_ROOT_SUFFIX}`]) {
      expect(fs.existsSync(lastUseMarker(roots, name))).toBe(true);
      expect(fs.readdirSync(path.join(roots, name)).some((entry) => entry.includes('last-compile'))).toBe(false);
    }
  } finally {
    process.env.MACHINE_SLOTS = '0';
    for (const [key, value] of [['MACHINE_SLOTS_DIR', saved.dir], ['SLOTS_DM_COMPILE', saved.count], ['SLOTS_POLL_SEC', saved.poll], ['SLOT_PRIORITY', saved.prio]] as const) {
      if (value === undefined) delete process.env[key]; else process.env[key] = value;
    }
  }
});

test('a worktree goes back to the root its daemon session lives in; one-shot compiles keep off other worktrees\' session roots', () => {
  const roots = temp('roots');
  const name = (index: number) => poolRootName('fluffstation', index, LINK_ROOT_SUFFIX);
  const write = (file: string, worktree: string, at: number) => {
    fs.writeFileSync(file, `${worktree}\n${new Date(at * 1000).toISOString()}\n`);
    fs.utimesSync(file, at, at);
  };
  const server = 'E:/projects/dq-wt/test-server';
  // The test server's daemon compile warmed root 1; since then a lane's one-shot compile used root 1 and another root 2.
  write(lastDaemonMarker(roots, name(1)), server, 1000);
  write(lastUseMarker(roots, name(1)), 'E:/projects/dq-wt/pool-1', 3000);
  write(lastUseMarker(roots, name(2)), 'E:/projects/dq-wt/pool-2', 2000);
  // Recency alone (no worktree) would send the next compile to root 1.
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2)).toEqual([1, 2]);
  // The test server's next daemon compile goes back to its session's root, whoever compiled there since (case and slashes aside).
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2, server, true)).toEqual([1, 2]);
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2, 'e:\\projects\\dq-wt\\TEST-SERVER', true)).toEqual([1, 2]);
  // A lane's one-shot compile takes the root no session lives in, though root 1 was used more recently.
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2, 'E:/projects/dq-wt/pool-3', false)).toEqual([2, 1]);
  // A lane goes back to the root it compiled in last, unless that is another worktree's session root and a free one exists.
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2, 'E:/projects/dq-wt/pool-2', false)).toEqual([2, 1]);
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 2, 'E:/projects/dq-wt/pool-1', false)).toEqual([1, 2]);
  // Two session roots of other worktrees: the one whose daemon compile is older (its session most likely released) first.
  write(lastDaemonMarker(roots, name(2)), 'E:/projects/dq-wt/pool-5', 1500);
  write(lastUseMarker(roots, name(3)), 'E:/projects/dq-wt/pool-4', 500);
  expect(rootPreference(roots, 'fluffstation', LINK_ROOT_SUFFIX, 3, 'E:/projects/dq-wt/pool-3', true)).toEqual([3, 1, 2]);
  // The daemon switch: NATIVE_NO_DAEMON=1 is a one-shot compile.
  expect(daemonCompile({})).toBe(true);
  expect(daemonCompile({ NATIVE_NO_DAEMON: '1' })).toBe(false);
});

test('a daemon compile leaves the session marker beside its root, a one-shot compile only the last-use marker', async () => {
  const roots = temp('roots');
  const wt = worktree('a', { 'fluffstation.dme': 'dme', 'code/a.dm': 'A' });
  const compile = async (_run: { root: string }) => ({ code: 0 });
  await withSharedCompileRoot(wt, path.join(wt, 'fluffstation.dme'), (r: { code: number }) => r.code === 0, compile, () => {}, { COMPILE_ROOTS: roots, NATIVE_NO_DAEMON: '1' } as NodeJS.ProcessEnv);
  const name = poolRootName('fluffstation', 1, LINK_ROOT_SUFFIX);
  expect(fs.existsSync(lastUseMarker(roots, name))).toBe(true);
  expect(fs.existsSync(lastDaemonMarker(roots, name))).toBe(false);
  await withSharedCompileRoot(wt, path.join(wt, 'fluffstation.dme'), (r: { code: number }) => r.code === 0, compile, () => {}, { COMPILE_ROOTS: roots } as NodeJS.ProcessEnv);
  expect(fs.readFileSync(lastDaemonMarker(roots, name), 'utf8').split('\n')[0]).toBe(path.resolve(wt));
});
