import { afterEach, beforeEach, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { mayAdvanceCurrent, publishableCommit } from './dmbc_cache';

// publishableCommit's ancestry answers (one `git merge-base` per question instead of `--is-ancestor`, which walked all of
// master's history when the answer was no). The history is built with commit and update-ref only.
let root: string;
const git = (...args: string[]): string => {
  const r = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: root, encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr}`);
  return r.stdout.trim();
};
const commit = (file: string, text: string): string => {
  fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
  fs.writeFileSync(path.join(root, file), text);
  git('add', '-A');
  git('commit', '-q', '-m', `${file}=${text}`);
  return git('rev-parse', 'HEAD');
};

let c1: string, c2: string, ahead: string, aheadCompiler: string, diverged: string;
beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), 'dmbc-ancestry-'));
  git('init', '-q', '-b', 'master');
  c1 = commit('tools/dmb/Cargo.lock', 'one');
  c2 = commit('README.md', 'two');
  ahead = commit('README.md', 'three'); // a lane's own commit; compiler sources as master's
  aheadCompiler = commit('tools/dmb/Cargo.lock', 'four'); // a lane that changed the compiler
  git('update-ref', 'refs/heads/master', c2);
  // a commit on no path of master: c1's child with other compiler sources
  const tree = git('rev-parse', `${aheadCompiler}^{tree}`);
  diverged = git('commit-tree', tree, '-p', c1, '-m', 'diverged');
}, 180_000); // a dozen git processes: seconds on a loaded machine
afterEach(() => {
  fs.rmSync(root, { recursive: true, force: true });
});

test('a commit in master publishes as itself', () => {
  expect(publishableCommit(root, c1, 'master')).toBe(c1);
  expect(publishableCommit(root, c2, 'master')).toBe(c2);
}, 180_000);

test('a lane ahead of master with master compiler sources publishes as master; with its own compiler changes not at all', () => {
  expect(publishableCommit(root, ahead, 'master')).toBe(c2);
  expect(publishableCommit(root, aheadCompiler, 'master')).toBeNull();
  expect(publishableCommit(root, diverged, 'master')).toBeNull();
}, 180_000);

test('current moves forward only along master', () => {
  const bin = path.join(root, 'bin');
  fs.mkdirSync(bin);
  fs.writeFileSync(path.join(bin, 'current.commit'), `${c1}\n`);
  expect(mayAdvanceCurrent(root, c2, bin, 'master')).toBe(true); // a descendant of the recorded commit
  expect(mayAdvanceCurrent(root, ahead, bin, 'master')).toBe(true); // records master, a descendant
  fs.writeFileSync(path.join(bin, 'current.commit'), `${c2}\n`);
  expect(mayAdvanceCurrent(root, c1, bin, 'master')).toBe(false); // behind current
  expect(mayAdvanceCurrent(root, ahead, bin, 'master')).toBe(true); // records c2 itself
  fs.writeFileSync(path.join(bin, 'current.commit'), `${diverged}\n`); // a dead current: replaced from master's sources
  expect(mayAdvanceCurrent(root, c2, bin, 'master')).toBe(true);
}, 180_000);
