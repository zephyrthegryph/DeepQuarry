/**
 * One claim protocol for every directory-based lock or slot in the build tooling (machine slots, dd slots, the dmbc daemon registry
 * lock, run slots). It is the node side of tools/lib/dq_lock.sh, which does it correctly:
 *
 * - A claim is ATOMIC and never visible without its owner: the directory is staged beside the target as `.claim.<name>.<pid>.<n>`
 *   with its files written first, then renamed onto the target. A rename onto an existing directory fails, so exactly one claimer wins,
 *   and nobody ever sees a taken directory with no owner record (the old mkdir-then-write left a window that a reaper could judge dead).
 * - A reaper never removes on a stale read. It takes the guard `<dir>.reap` (a directory, the same name dq_lock.sh and
 *   dq_machine_slots.sh use; stale after 10 s, it is held for milliseconds), re-reads the owner, and removes only a directory that is
 *   still dead, so a slot another waiter made after the first test is never deleted.
 * - A holder releases only a directory that is still its own: its owner record carries its token (or pid) and the release checks it
 *   under the same guard, so a holder reaped for a stale heartbeat and replaced never deletes its successor's directory.
 * - One grace period for a directory with no owner record (a directory an older script made with mkdir): 30 s.
 */

import fs from 'node:fs';
import path from 'node:path';

export const NO_OWNER_GRACE_MS = 30_000;
const GUARD_STALE_MS = 10_000;
const CLAIM_LEFTOVER_MS = 120_000;
let seq = 0;

export function pidAlive(pid: number): boolean {
  if (!pid || Number.isNaN(pid)) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (err: unknown) {
    return (err as NodeJS.ErrnoException)?.code === 'EPERM'; // it exists, we may not signal it
  }
}

/** Creates `dir` atomically with `files` already inside it. False when `dir` exists (someone else holds it). */
export function claimDir(dir: string, files: Record<string, string>): boolean {
  if (fs.existsSync(dir)) return false;
  const stage = path.join(path.dirname(dir), `.claim.${path.basename(dir)}.${process.pid}.${++seq}`);
  try {
    fs.mkdirSync(stage, { recursive: true });
    for (const [name, text] of Object.entries(files)) fs.writeFileSync(path.join(stage, name), text);
    fs.renameSync(stage, dir);
    return true;
  } catch {
    fs.rmSync(stage, { recursive: true, force: true });
    return false;
  }
}

/** Removes staging directories a dead claimer left beside `parent`'s entries. */
export function sweepClaims(parent: string, namePrefix = ''): void {
  let names: string[] = [];
  try {
    names = fs.readdirSync(parent).filter((n) => n.startsWith(`.claim.${namePrefix}`));
  } catch {
    return;
  }
  for (const n of names) {
    const p = path.join(parent, n);
    try {
      if (Date.now() - fs.statSync(p).mtimeMs > CLAIM_LEFTOVER_MS) fs.rmSync(p, { recursive: true, force: true });
    } catch {
      // raced away
    }
  }
}

/** Runs `fn` while holding the guard `<dir>.reap`. False (fn not run) when another process holds it. */
export function withReapGuard(dir: string, fn: () => void): boolean {
  const guard = `${dir}.reap`;
  try {
    fs.mkdirSync(guard);
  } catch {
    try {
      if (Date.now() - fs.statSync(guard).mtimeMs > GUARD_STALE_MS) fs.rmdirSync(guard);
    } catch {
      // raced away
    }
    return false;
  }
  try {
    fn();
  } finally {
    try {
      fs.rmdirSync(guard);
    } catch {
      // already gone
    }
  }
  return true;
}

/** Waits (up to `ms`) for the guard, then runs `fn`; false (fn not run) when the guard stayed busy. */
export function withReapGuardWait(dir: string, ms: number, fn: () => void): boolean {
  const end = Date.now() + ms;
  for (;;) {
    if (withReapGuard(dir, fn)) return true;
    if (Date.now() >= end) return false;
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
  }
}

/** Removes `dir` when `stillDead()` holds under the guard (re-evaluated there: a first judgement outside the guard decides nothing). */
export function reapDir(dir: string, stillDead: () => boolean, onReap?: () => void): boolean {
  let removed = false;
  withReapGuard(dir, () => {
    if (!fs.existsSync(dir) || !stillDead()) return;
    onReap?.();
    fs.rmSync(dir, { recursive: true, force: true });
    removed = true;
  });
  return removed;
}

/** Removes `dir` when `isMine()` still holds under the guard: a holder never deletes a directory that has been reaped and retaken. */
export function releaseDirIfMine(dir: string, isMine: () => boolean): boolean {
  let removed = false;
  withReapGuardWait(dir, 3000, () => {
    if (!fs.existsSync(dir) || !isMine()) return;
    fs.rmSync(dir, { recursive: true, force: true });
    removed = true;
  });
  return removed;
}

/** A directory with no owner record: dead only once it is older than the one grace period. */
export function ownerlessExpired(dir: string): boolean {
  try {
    return Date.now() - fs.statSync(dir).mtimeMs > NO_OWNER_GRACE_MS;
  } catch {
    return false;
  }
}

// ---- a plain exclusive lock built on the same pieces (registry locks, run slots) -------------------------------------------------

export type DirLock = { release: () => void; touch: () => void };

function readOwnerFile(dir: string): { token: string; pid: number } | null {
  try {
    const f = JSON.parse(fs.readFileSync(path.join(dir, 'owner.json'), 'utf-8'));
    return { token: String(f.token), pid: Number(f.pid) };
  } catch {
    // a lock an older build made: only a `pid` file
    try {
      const pid = Number(fs.readFileSync(path.join(dir, 'pid'), 'utf-8').trim());
      return pid ? { token: '', pid } : null;
    } catch {
      return null;
    }
  }
}

/**
 * Takes `dir` as an exclusive lock, or returns null when a live holder has it. Dead means: its pid is gone, or (a holder whose pid cannot
 * be told from a reused one) nothing touched it for `staleMs`; a holder with a long body calls `touch()`. The stale break goes through
 * the reap guard and removes only the directory it judged.
 */
export function tryDirLock(dir: string, staleMs: number, extraFiles: Record<string, string> = {}): DirLock | null {
  const token = `${process.pid}-${Date.now()}-${++seq}`;
  const files = { ...extraFiles, 'owner.json': JSON.stringify({ token, pid: process.pid, taken: Date.now() }) };
  let taken = claimDir(dir, files);
  if (!taken) {
    const dead = (): boolean => {
      const o = readOwnerFile(dir);
      if (!o) return ownerlessExpired(dir);
      if (!pidAlive(o.pid)) return true;
      try {
        return Date.now() - fs.statSync(dir).mtimeMs > staleMs;
      } catch {
        return false;
      }
    };
    if (dead() && reapDir(dir, dead)) taken = claimDir(dir, files);
  }
  if (!taken) return null;
  let released = false;
  return {
    touch: () => {
      try {
        const now = new Date();
        fs.utimesSync(dir, now, now);
      } catch {
        // best effort
      }
    },
    release: () => {
      if (released) return;
      released = true;
      releaseDirIfMine(dir, () => readOwnerFile(dir)?.token === token);
    },
  };
}
