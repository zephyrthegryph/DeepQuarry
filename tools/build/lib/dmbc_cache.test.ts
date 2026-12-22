import { afterEach, beforeEach, describe, expect, setDefaultTimeout, test } from 'bun:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  analyzerChangesMissingFromCurrent,
  cargoProfileArgs,
  privateCompilerBuild,
  publishedDmbcProfile,
  currentIsCommit,
  devCompilerDir,
  privateDmbcProfile,
  dmbcCacheKey,
  dmbcVersionDir,
  mayAdvanceCurrent,
  publishableCommit,
  pinnedDmbcVersion,
  pruneDmbcVersions,
  publishDmbcVersion,
  readCurrentDmbcVersion,
  staleCargoArtifactSignature,
  unpinDmbcVersion,
} from './dmbc_cache';

// The history tests run a dozen git processes each: seconds on a loaded machine.
setDefaultTimeout(60_000);

const SUFFIX = process.platform === 'win32' ? '.exe' : '';
let tmp: string;
let bin: string;

function pair(name: string, bytes: string): string {
  const dir = path.join(tmp, name).split(path.sep).join('/');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(`${dir}/dmbc${SUFFIX}`, `dmbc:${bytes}`);
  fs.writeFileSync(`${dir}/dmbd${SUFFIX}`, `dmbd:${bytes}`);
  return dir;
}

beforeEach(() => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dmbc-cache-'));
  bin = path.join(tmp, 'bin').split(path.sep).join('/');
  fs.mkdirSync(bin, { recursive: true });
});

afterEach(() => {
  unpinDmbcVersion(bin);
  fs.rmSync(tmp, { recursive: true, force: true });
});

describe('immutable shared compiler versions', () => {
  test('a publication never rewrites a version a compile may be running', () => {
    const v1 = publishDmbcVersion(pair('built1', 'one'), bin);
    expect(readCurrentDmbcVersion(bin)).toBe(v1);
    const exe1 = `${dmbcVersionDir(bin, v1)}/dmbc${SUFFIX}`;
    const before = fs.readFileSync(exe1, 'utf8');
    const stat1 = fs.statSync(exe1);
    const v2 = publishDmbcVersion(pair('built2', 'two'), bin);
    expect(v2).not.toBe(v1);
    expect(readCurrentDmbcVersion(bin)).toBe(v2);
    expect(fs.readFileSync(exe1, 'utf8')).toBe(before);
    expect(fs.statSync(exe1).mtimeMs).toBe(stat1.mtimeMs);
  });

  test('the next compile runs the latest version: nothing is pinned for the life of a process', () => {
    const v1 = publishDmbcVersion(pair('built1', 'one'), bin);
    expect(pinnedDmbcVersion(bin)).toBe(v1);
    const v2 = publishDmbcVersion(pair('built2', 'two'), bin);
    expect(pinnedDmbcVersion(bin)).toBe(v2);
  });

  test('the same bytes publish to the same version and republishing them is a no-op', () => {
    const a = publishDmbcVersion(pair('a', 'same'), bin);
    const b = publishDmbcVersion(pair('b', 'same'), bin);
    expect(b).toBe(a);
    expect(fs.readdirSync(`${bin}/v`)).toEqual([a]);
  });

  test('a half-written version is never current and a missing pointer reads as the legacy layout', () => {
    expect(readCurrentDmbcVersion(bin)).toBeNull();
    fs.writeFileSync(`${bin}/current`, '0123456789abcdef\n');
    expect(readCurrentDmbcVersion(bin)).toBeNull();
  });

  test('pruning keeps the current version and the newest few, and removes stale temporary directories', () => {
    const ids: string[] = [];
    for (let i = 0; i < 6; i++) {
      ids.push(publishDmbcVersion(pair(`b${i}`, `v${i}`), bin));
      const t = new Date(Date.now() - (10 - i) * 60_000);
      fs.utimesSync(dmbcVersionDir(bin, ids[i]), t, t);
    }
    const stale = `${bin}/v/.tmp-dead-1-1`;
    fs.mkdirSync(stale, { recursive: true });
    const old = new Date(Date.now() - 3600_000);
    fs.utimesSync(stale, old, old);
    const removed = pruneDmbcVersions(2, bin);
    const left = fs.readdirSync(`${bin}/v`).sort();
    expect(left).toContain(ids[5]);
    expect(left).not.toContain('.tmp-dead-1-1');
    expect(left.length).toBe(3);
    expect(removed).toBe(4);
  });

  test('pruning leaves the current version and the one just superseded by default, and drops the per-key pointers an earlier layout wrote', () => {
    const v1 = publishDmbcVersion(pair('p1', 'one'), bin);
    const v2 = publishDmbcVersion(pair('p2', 'two'), bin);
    const v3 = publishDmbcVersion(pair('p3', 'three'), bin);
    fs.mkdirSync(`${bin}/by-key`, { recursive: true });
    fs.writeFileSync(`${bin}/by-key/k`, v1);
    for (const [i, id] of [v1, v2, v3].entries()) fs.utimesSync(dmbcVersionDir(bin, id), new Date(Date.now() - (10 - i) * 60_000), new Date(Date.now() - (10 - i) * 60_000));
    pruneDmbcVersions(undefined, bin);
    expect(fs.readdirSync(`${bin}/v`).sort()).toEqual([v2, v3].sort());
    expect(fs.existsSync(`${bin}/by-key`)).toBe(false);
  });
});

// `current` is one latest compiler for everyone and only moves forward along history.
describe('current moves forward only', () => {
  const git = (cwd: string, ...args: string[]) => {
    const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr}`);
    return r.stdout.trim();
  };
  function repo(): { root: string; first: string; second: string; side: string } {
    const root = path.join(tmp, 'repo').split(path.sep).join('/');
    fs.mkdirSync(root, { recursive: true });
    git(root, 'init', '-q');
    fs.writeFileSync(`${root}/a`, '1');
    git(root, 'add', '-A');
    git(root, 'commit', '-qm', 'first');
    const first = git(root, 'rev-parse', 'HEAD');
    fs.writeFileSync(`${root}/a`, '2');
    git(root, 'commit', '-qam', 'second');
    const second = git(root, 'rev-parse', 'HEAD');
    git(root, 'switch', '-q', '--detach', first);
    fs.writeFileSync(`${root}/b`, '3');
    git(root, 'add', '-A');
    git(root, 'commit', '-qm', 'side');
    return { root, first, second, side: git(root, 'rev-parse', 'HEAD') };
  }

  test('an older or diverged tree never moves current; a descendant does', () => {
    const { root, first, second, side } = repo();
    const newer = publishDmbcVersion(pair('new', 'new'), bin, { root, commit: second });
    expect(readCurrentDmbcVersion(bin)).toBe(newer);
    expect(currentIsCommit(second, bin)).toBe(true);
    expect(mayAdvanceCurrent(root, first, bin)).toBe(false);
    expect(mayAdvanceCurrent(root, side, bin)).toBe(false);
    publishDmbcVersion(pair('old', 'old'), bin, { root, commit: first });
    publishDmbcVersion(pair('side', 'side'), bin, { root, commit: side });
    expect(readCurrentDmbcVersion(bin)).toBe(newer);
    expect(currentIsCommit(second, bin)).toBe(true);
    // A descendant of the recorded commit advances it.
    git(root, 'switch', '-q', '--detach', second);
    fs.writeFileSync(`${root}/a`, '4');
    git(root, 'commit', '-qam', 'third');
    const third = git(root, 'rev-parse', 'HEAD');
    const newest = publishDmbcVersion(pair('newest', 'newest'), bin, { root, commit: third });
    expect(readCurrentDmbcVersion(bin)).toBe(newest);
    expect(currentIsCommit(third, bin)).toBe(true);
  });

  test('the first publication sets current', () => {
    const { root, first } = repo();
    expect(mayAdvanceCurrent(root, first, bin)).toBe(true);
    const id = publishDmbcVersion(pair('only', 'only'), bin, { root, commit: first });
    expect(readCurrentDmbcVersion(bin)).toBe(id);
  });
});

// `current` must stay on a commit that is in master; a pointer off master is replaced, an unmerged commit never becomes it.
describe('current stays on master', () => {
  const git = (cwd: string, ...args: string[]) => {
    const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr}`);
    return r.stdout.trim();
  };
  const commitFile = (root: string, file: string, text: string, msg: string): string => {
    fs.mkdirSync(path.dirname(`${root}/${file}`), { recursive: true });
    fs.writeFileSync(`${root}/${file}`, text);
    git(root, 'add', '-A');
    git(root, 'commit', '-qm', msg);
    return git(root, 'rev-parse', 'HEAD');
  };
  let saved: string | undefined;
  beforeEach(() => {
    saved = process.env.DMBC_MASTER_REF;
    process.env.DMBC_MASTER_REF = 'master';
  });
  afterEach(() => {
    if (saved === undefined) delete process.env.DMBC_MASTER_REF;
    else process.env.DMBC_MASTER_REF = saved;
  });
  // master: m1 -> m2 -> m3 (m2 and m3 change compiler sources); unmerged: u1 (compiler change on m3); lane: l1 (non-compiler change on m3)
  function repo() {
    const root = path.join(tmp, 'repo').split(path.sep).join('/');
    fs.mkdirSync(root, { recursive: true });
    git(root, 'init', '-q', '-b', 'master');
    const m1 = commitFile(root, 'tools/dmb/Cargo.lock', '1', 'm1');
    const m2 = commitFile(root, 'tools/dmb/Cargo.lock', '2', 'm2');
    const m3 = commitFile(root, 'tools/dmb/Cargo.lock', '3', 'm3');
    git(root, 'switch', '-q', '-c', 'unmerged');
    const u1 = commitFile(root, 'tools/dmb/Cargo.lock', 'unmerged', 'u1');
    git(root, 'switch', '-q', '--detach', m3);
    const l1 = commitFile(root, 'docs.txt', 'x', 'lane');
    git(root, 'switch', '-q', 'master');
    return { root, m1, m2, m3, u1, l1 };
  }
  const recorded = () => fs.readFileSync(`${bin}/current.commit`, 'utf8').trim();

  test('the normal case: current on master advances to a descendant on master and not back', () => {
    const { root, m1, m2, m3 } = repo();
    const v1 = publishDmbcVersion(pair('v1', 'one'), bin, { root, commit: m2 });
    expect(recorded()).toBe(m2);
    const v2 = publishDmbcVersion(pair('v2', 'two'), bin, { root, commit: m3 });
    expect(readCurrentDmbcVersion(bin)).toBe(v2);
    expect(recorded()).toBe(m3);
    expect(mayAdvanceCurrent(root, m1, bin)).toBe(false);
    expect(mayAdvanceCurrent(root, m2, bin)).toBe(false);
    expect(v1).not.toBe(v2);
  });

  test('current behind master moves to master', () => {
    const { root, m1, m3 } = repo();
    publishDmbcVersion(pair('old', 'old'), bin, { root, commit: m1 });
    const fresh = publishDmbcVersion(pair('fresh', 'fresh'), bin, { root, commit: m3 });
    expect(readCurrentDmbcVersion(bin)).toBe(fresh);
    expect(recorded()).toBe(m3);
  });

  test('a dead current (on no branch) is replaced by a checkout at master compiler sources, not by an older one', () => {
    const { root, m2, m3, l1 } = repo();
    fs.writeFileSync(`${bin}/current.commit`, `${'4bfe32aa06'.padEnd(40, 'a')}
`);
    const dead = publishDmbcVersion(pair('dead', 'dead'), bin);
    fs.writeFileSync(`${bin}/current`, `${dead}
`);
    // m2 is in master but its compiler sources are behind m3: it must not replace the dead pointer.
    expect(mayAdvanceCurrent(root, m2, bin)).toBe(false);
    expect(readCurrentDmbcVersion(bin)).toBe(dead);
    // a lane ahead of master with master's compiler sources replaces it and records master's tip, not its own commit
    expect(publishableCommit(root, l1, 'master')).toBe(m3);
    const fresh = publishDmbcVersion(pair('fresh', 'fresh'), bin, { root, commit: l1 });
    expect(readCurrentDmbcVersion(bin)).toBe(fresh);
    expect(recorded()).toBe(m3);
  });

  test('a current ahead on an unmerged branch is replaced by master, and the unmerged commit cannot publish', () => {
    const { root, m3, u1 } = repo();
    fs.writeFileSync(`${bin}/current.commit`, `${u1}
`);
    const stuck = publishDmbcVersion(pair('stuck', 'stuck'), bin);
    fs.writeFileSync(`${bin}/current`, `${stuck}
`);
    // a checkout of the unmerged branch descends from the recorded commit but is not in master and differs from it
    expect(mayAdvanceCurrent(root, u1, bin)).toBe(false);
    expect(publishableCommit(root, u1, 'master')).toBeNull();
    expect(readCurrentDmbcVersion(bin)).toBe(stuck);
    const fresh = publishDmbcVersion(pair('fresh', 'fresh'), bin, { root, commit: m3 });
    expect(readCurrentDmbcVersion(bin)).toBe(fresh);
    expect(recorded()).toBe(m3);
  });

  test('the first publication still needs a commit that is in master', () => {
    const { root, m3, u1 } = repo();
    expect(mayAdvanceCurrent(root, u1, bin)).toBe(false);
    expect(mayAdvanceCurrent(root, m3, bin)).toBe(true);
  });

  test('the cache key: an uncommitted input bypasses it, a non-input edit leaves it', () => {
    const { root } = repo();
    const clean = dmbcCacheKey(root);
    expect('key' in clean).toBe(true);
    fs.writeFileSync(`${root}/docs.txt`, 'edited');
    expect(dmbcCacheKey(root)).toEqual(clean);
    fs.writeFileSync(`${root}/tools/dmb/Cargo.lock`, 'edited');
    const dirty = dmbcCacheKey(root);
    expect('bypass' in dirty && dirty.bypass).toContain('tools/dmb/Cargo.lock');
  });
});

describe('a lane lints with its own analyzer or is told it cannot', () => {
  const git = (cwd: string, ...args: string[]) => {
    const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, encoding: 'utf8' });
    if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr}`);
    return r.stdout.trim();
  };
  const write = (root: string, file: string, text: string) => {
    fs.mkdirSync(path.dirname(`${root}/${file}`), { recursive: true });
    fs.writeFileSync(`${root}/${file}`, text);
  };
  const commit = (root: string, msg: string): string => {
    git(root, 'add', '-A');
    git(root, 'commit', '-qm', msg);
    return git(root, 'rev-parse', 'HEAD');
  };
  // dmbc depends on the analyzer by path, as tools/dmb/crates/dmbc/Cargo.toml does: its sources are compiler inputs.
  function repo() {
    const root = path.join(tmp, 'lint-repo').split(path.sep).join('/');
    fs.mkdirSync(root, { recursive: true });
    git(root, 'init', '-q', '-b', 'master');
    write(root, 'tools/dmb/Cargo.toml', '[workspace]\n');
    write(root, 'tools/dmb/crates/dmbc/Cargo.toml', '[package]\nname = "dmbc"\n[dependencies]\nanalyze-core = { path = "../../../analyze" }\n');
    write(root, 'tools/dmb/crates/dmbc/src/main.rs', 'fn main() {}\n');
    write(root, 'tools/analyze/Cargo.toml', '[package]\nname = "analyze-core"\n');
    write(root, 'tools/analyze/src/lib.rs', 'pub fn lint() {}\n');
    const published = commit(root, 'published');
    fs.writeFileSync(`${bin}/current.commit`, `${published}\n`);
    return { root, published };
  }

  test('committed analyzer changes the published compiler lacks are named; a test-only file and a non-compiler file are not', () => {
    const { root } = repo();
    git(root, 'switch', '-q', '-c', 'lane');
    write(root, 'tools/analyze/tests/fixture.rs', '#[test] fn t() {}\n');
    write(root, 'docs.txt', 'x');
    commit(root, 'test and docs only');
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual([]);
    write(root, 'tools/analyze/src/lib.rs', 'pub fn lint() { /* changed */ }\n');
    commit(root, 'analyzer change');
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual(['tools/analyze/src/lib.rs']);
  });

  test('nothing is missing once current has the change, or for a checkout behind current', () => {
    const { root, published } = repo();
    write(root, 'tools/analyze/src/lib.rs', 'pub fn lint() { /* newer */ }\n');
    const newer = commit(root, 'newer analyzer, published');
    fs.writeFileSync(`${bin}/current.commit`, `${newer}\n`);
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual([]);
    git(root, 'switch', '-q', '--detach', published);
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual([]);
  });

  test('no recorded current, or one this repository does not have: nothing to compare', () => {
    const { root } = repo();
    fs.writeFileSync(`${bin}/current.commit`, `${'ab'.repeat(20)}\n`);
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual([]);
    fs.rmSync(`${bin}/current.commit`);
    expect(analyzerChangesMissingFromCurrent(root, bin)).toEqual([]);
  });
});

describe('stale cargo artifact signature', () => {
  test('recognizes a missing-method error and an ICE, not a plain type error', () => {
    expect(staleCargoArtifactSignature("error[E0599]: no method named `evict_to_budget` found for struct `Cache`")).toBe(true);
    expect(staleCargoArtifactSignature('error: internal compiler error: encountered incremental compilation error')).toBe(true);
    expect(staleCargoArtifactSignature('error[E0425]: missing function', false)).toBe(false);
    expect(staleCargoArtifactSignature('error[E0425]: missing function\nnote: function exists but is inaccessible')).toBe(false);
    expect(staleCargoArtifactSignature('error: failed to read fingerprint', false)).toBe(true);
    expect(staleCargoArtifactSignature('error[E0308]: mismatched types')).toBe(false);
  });
});

describe('private build profile', () => {
  const saved = { profile: process.env.DMBC_PROFILE, dir: process.env.DMBC_DEV_DIR };
  afterEach(() => {
    for (const [k, v] of [['DMBC_PROFILE', saved.profile], ['DMBC_DEV_DIR', saved.dir]] as const) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
  });

  test('the published profile is dev-fast, release in CI; a private build takes DMBC_PROFILE or the published one', () => {
    expect(publishedDmbcProfile({})).toBe('dev-fast');
    expect(publishedDmbcProfile({ CI: 'true' })).toBe('release');
    expect(privateDmbcProfile({})).toBe('dev-fast');
    expect(privateDmbcProfile({ CI: 'true' })).toBe('release');
    expect(privateDmbcProfile({ DMBC_PROFILE: 'release' })).toBe('release');
    expect(privateDmbcProfile({ DMBC_PROFILE: 'debug' })).toBe('dev-fast');
  });

  test('asking for a profile current is not makes the build private (a compiler benchmark never moves current)', () => {
    const root = path.join(tmp, 'clean');
    fs.mkdirSync(root, { recursive: true });
    spawnSync('git', ['init', '-q'], { cwd: root });
    expect(privateCompilerBuild(root, {})).toBe(false);
    expect(privateCompilerBuild(root, { DMBC_PROFILE: 'dev-fast' })).toBe(false);
    expect(privateCompilerBuild(root, { DMBC_PROFILE: 'release' })).toBe(true);
    expect(privateCompilerBuild(root, { DMBC_PROFILE: 'release', CI: 'true' })).toBe(false);
  });

  test('cargo arguments name the profile', () => {
    expect(cargoProfileArgs('release')).toEqual(['--release']);
    expect(cargoProfileArgs('dev-fast')).toEqual(['--profile', 'dev-fast']);
  });

  test('DMBC_DEV_DIR places the private target', () => {
    process.env.DMBC_DEV_DIR = path.join(tmp, 'lane-target');
    expect(devCompilerDir()).toBe(path.resolve(tmp, 'lane-target').split(path.sep).join('/'));
  });
});
