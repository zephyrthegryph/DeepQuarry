import { afterEach, beforeEach, describe, expect, setDefaultTimeout, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { syncPublishSources } from './dmbc_publish_source';

setDefaultTimeout(60_000);

let tmp: string;
let repo: string;
let mirror: string;
const git = (...args: string[]) => {
  const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: repo, encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr}`);
};
const write = (file: string, text: string) => {
  fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
  fs.writeFileSync(path.join(repo, file), text);
};
const commit = () => {
  git('add', '-A');
  git('commit', '-qm', 'c');
};
const old = new Date('2026-01-01T00:00:00Z');

beforeEach(() => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'dmbc-src-'));
  repo = path.join(tmp, 'repo');
  mirror = path.join(tmp, 'mirror');
  fs.mkdirSync(repo);
  git('init', '-q', '-b', 'master');
  write('tools/dmb/Cargo.toml', '[workspace]\n');
  write('tools/dmb/crates/a/src/lib.rs', 'pub fn a() {}\n');
  write('tools/analyze/src/lints/x.rs', 'pub fn x() {}\n');
  write('tools/analyze/src/lints/bin.dat', Buffer.from([0, 1, 2, 255, 10, 13]).toString('latin1'));
  write('code/other.dm', '/datum\n');
  commit();
});
afterEach(() => fs.rmSync(tmp, { recursive: true, force: true }));

describe('the publish source mirror', () => {
  test('holds exactly the committed files of the roots, bytes intact', () => {
    const r = syncPublishSources(repo, mirror, ['tools/dmb', 'tools/analyze']);
    expect(r.written.sort()).toEqual(['tools/analyze/src/lints/bin.dat', 'tools/analyze/src/lints/x.rs', 'tools/dmb/Cargo.toml', 'tools/dmb/crates/a/src/lib.rs']);
    expect(fs.readFileSync(path.join(mirror, 'tools/analyze/src/lints/bin.dat'))).toEqual(fs.readFileSync(path.join(repo, 'tools/analyze/src/lints/bin.dat')));
    expect(fs.existsSync(path.join(mirror, 'code/other.dm'))).toBe(false);
  });

  test('a one-line edit rewrites that file only; every other file keeps its mtime', () => {
    syncPublishSources(repo, mirror, ['tools/dmb', 'tools/analyze']);
    for (const f of ['tools/dmb/Cargo.toml', 'tools/dmb/crates/a/src/lib.rs', 'tools/analyze/src/lints/x.rs']) fs.utimesSync(path.join(mirror, f), old, old);
    write('tools/dmb/crates/a/src/lib.rs', 'pub fn a() { let _ = 1; }\n');
    commit();
    const r = syncPublishSources(repo, mirror, ['tools/dmb', 'tools/analyze']);
    expect(r.written).toEqual(['tools/dmb/crates/a/src/lib.rs']);
    expect(fs.readFileSync(path.join(mirror, 'tools/dmb/crates/a/src/lib.rs'), 'utf8')).toBe('pub fn a() { let _ = 1; }\n');
    expect(fs.statSync(path.join(mirror, 'tools/analyze/src/lints/x.rs')).mtimeMs).toBe(old.getTime());
    expect(fs.statSync(path.join(mirror, 'tools/dmb/crates/a/src/lib.rs')).mtimeMs).toBeGreaterThan(old.getTime());
  });

  test('only committed content: an uncommitted edit in the checkout is not copied', () => {
    syncPublishSources(repo, mirror, ['tools/dmb']);
    write('tools/dmb/Cargo.toml', '[workspace] # dirty\n');
    expect(syncPublishSources(repo, mirror, ['tools/dmb']).written).toEqual([]);
    expect(fs.readFileSync(path.join(mirror, 'tools/dmb/Cargo.toml'), 'utf8')).toBe('[workspace]\n');
  });

  test('a file HEAD dropped is deleted (a build script that lists a directory would find it)', () => {
    syncPublishSources(repo, mirror, ['tools/analyze']);
    git('rm', '-q', 'tools/analyze/src/lints/x.rs');
    commit();
    const r = syncPublishSources(repo, mirror, ['tools/analyze']);
    expect(r.removed).toEqual(['tools/analyze/src/lints/x.rs']);
    expect(fs.existsSync(path.join(mirror, 'tools/analyze/src/lints/x.rs'))).toBe(false);
  });

  test('without its record the mirror starts empty: a stray file is not left in a root', () => {
    fs.mkdirSync(path.join(mirror, 'tools/analyze/src/lints'), { recursive: true });
    fs.writeFileSync(path.join(mirror, 'tools/analyze/src/lints/stray.rs'), 'pub fn stray() {}\n');
    syncPublishSources(repo, mirror, ['tools/analyze']);
    expect(fs.existsSync(path.join(mirror, 'tools/analyze/src/lints/stray.rs'))).toBe(false);
    expect(fs.existsSync(path.join(mirror, 'tools/analyze/src/lints/x.rs'))).toBe(true);
  });
});
