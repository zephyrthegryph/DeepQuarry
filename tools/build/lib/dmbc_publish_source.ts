/**
 * The one source tree the published compiler is built from (tools/dmb/README.md "Build profiles", "The publish build").
 *
 * A publish build used to compile each worktree's own copy of the sources into the one shared target (E:/fluff-cache/dmb-build). Cargo
 * decides freshness by file mtimes, and every worktree's files have their own checkout times: a build from another worktree either
 * recompiled every workspace crate (newer mtimes) or, with older mtimes, took the previous worktree's artifacts as fresh for changed
 * sources (the stale-artifact retry in build.ts caught only the cases that failed to compile). rustc's incremental state is per crate path
 * too. So the publish build copies the committed compiler sources (the HEAD blobs under PUBLISH_SOURCE_ROOTS) into one fixed directory
 * and builds there: a file is written only when its blob changed (a one-line edit rewrites one file, so cargo and the incremental cache
 * redo only what that file reaches), a file HEAD no longer has is deleted, and every other file keeps its mtime.
 *
 * Only committed blobs are copied: a checkout with uncommitted compiler sources builds privately in its own tree and never gets here.
 */
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** The trees the compiler build reads: its workspace, the analyzer it embeds and the runtime image crate (dmbc_inputs.ts lists the files). */
export const PUBLISH_SOURCE_ROOTS = ['tools/dmb', 'tools/analyze', 'runtime'];

/**
 * Where the publish sources live, under the cache root (DMBC_PUBLISH_SRC to move it). The name matches none of the "clearly a cache" patterns
 * (dmb-*, dm-*, run-*, ...) of tools/disk_budget.sh: a copy of that script from before it ran origin/master's manifest calls a directory
 * its own manifest lacks unknown, and removes an unknown one only when its name looks like a cache, so an old checkout reports this one
 * instead of deleting it (it removed the old dmb-build-src twice on 2026-12-09).
 */
export function publishSourceDir(): string {
  if (process.env.DMBC_PUBLISH_SRC) return path.resolve(process.env.DMBC_PUBLISH_SRC).split(path.sep).join('/');
  if (process.platform === 'win32' && fs.existsSync('E:/fluff-cache')) return 'E:/fluff-cache/publish-src';
  return path.join(os.homedir(), '.cache', 'fluff', 'publish-src').split(path.sep).join('/');
}

const MANIFEST = '.blobs.json';

export type SyncResult = { written: string[]; removed: string[]; files: number; seconds: number };

function git(root: string, args: string[], input?: Buffer): Buffer {
  const r = spawnSync('git', args, { cwd: root, input, maxBuffer: 1 << 30, windowsHide: true });
  if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr?.toString().trim()}`);
  return r.stdout;
}

/**
 * Makes `mirror` hold exactly HEAD's files under PUBLISH_SOURCE_ROOTS of `root`. Writes changed blobs, deletes files HEAD dropped, leaves
 * the rest untouched (mtime included). A missing or unreadable manifest rewrites every file once.
 */
export function syncPublishSources(root: string, mirror: string = publishSourceDir(), roots: string[] = PUBLISH_SOURCE_ROOTS): SyncResult {
  const started = Date.now();
  const want = new Map<string, string>();
  for (const entry of git(root, ['-c', 'core.quotepath=off', 'ls-tree', '-r', '-z', 'HEAD', '--', ...roots]).toString('utf8').split('\0')) {
    if (!entry) continue;
    const tab = entry.indexOf('\t');
    const [mode, type, blob] = entry.slice(0, tab).split(' ');
    if (type !== 'blob' || mode === '120000') continue; // a submodule or a link is not a source file
    want.set(entry.slice(tab + 1), blob);
  }
  let have: Record<string, string> = {};
  try {
    have = JSON.parse(fs.readFileSync(path.join(mirror, MANIFEST), 'utf8'));
  } catch {
    // no record of what the mirror holds (first use, or a sync that died before writing it): start from an empty tree, so no file a
    // build script would list (analyze's build.rs discovers its lint modules by directory) is left over
    have = {};
    for (const r of roots) fs.rmSync(path.join(mirror, r), { recursive: true, force: true });
  }
  const written: string[] = [];
  const removed: string[] = [];
  const stale = [...want].filter(([file, blob]) => have[file] !== blob || !fs.existsSync(path.join(mirror, file)));
  if (stale.length) {
    // One `git cat-file --batch` for every changed blob: "<id> blob <size>\n<bytes>\n" per object, in request order.
    const out = git(root, ['cat-file', '--batch'], Buffer.from(`${stale.map(([, blob]) => blob).join('\n')}\n`));
    let at = 0;
    for (const [file] of stale) {
      const nl = out.indexOf(10, at);
      const header = out.subarray(at, nl).toString('utf8').split(' ');
      if (header[1] !== 'blob') throw new Error(`git cat-file: ${header.join(' ')} for ${file}`);
      const size = Number(header[2]);
      const bytes = out.subarray(nl + 1, nl + 1 + size);
      at = nl + 1 + size + 1;
      const full = path.join(mirror, file);
      fs.mkdirSync(path.dirname(full), { recursive: true });
      fs.writeFileSync(full, bytes);
      written.push(file);
    }
  }
  for (const file of Object.keys(have)) {
    if (want.has(file)) continue;
    fs.rmSync(path.join(mirror, file), { force: true });
    removed.push(file);
  }
  fs.mkdirSync(mirror, { recursive: true });
  fs.writeFileSync(path.join(mirror, MANIFEST), JSON.stringify(Object.fromEntries(want)));
  return { written, removed, files: want.size, seconds: (Date.now() - started) / 1000 };
}
