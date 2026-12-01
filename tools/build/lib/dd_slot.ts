/**
 * TypeScript-native port of the scratchpad `dd-slot.sh` protocol: a
 * machine-wide DreamDaemon concurrency limiter shared by every agent working
 * on this codebase (shell tooling wrapped in `dd-slot.sh`, and now the
 * sharded test runner below). It uses the SAME lock directories, so a
 * shard's DreamDaemon and any shell command someone else wrapped in
 * `dd-slot.sh` throttle against one shared budget instead of two separate
 * ones.
 *
 * Protocol (must stay in sync with the scratchpad's dd-slot.sh):
 * - `DQ_DD_SLOT_COUNT` (default 5) directory locks named `${base}${1..N}`.
 * - The last `DQ_DD_PRIORITY_RESERVED` (default 2) slots are reserved for
 *   callers that pass `priority: true` (DQ_DD_PRIORITY=1 for shell callers).
 * - `DQ_DD_SLOT_BASE` gives the lock directory prefix; with nothing set,
 *   dd-slot.sh falls back to a directory beside the checkout (not shared
 *   across worktrees) -- mirrored here for the same not-shared behavior.
 * - A slot directory holds a `pid` file; a stale lock (owner pid gone, or a
 *   node holder whose `beat` marker was not touched for 10 minutes: a reused
 *   pid) is reclaimed. The slot is created atomically with its `pid` file in
 *   place, reaped under a guard that re-checks, and released only while it is
 *   still ours (lib/claim_lock.ts, the one claim protocol).
 * - An exclusive bench lock directory (`DQ_BENCH_EXCLUSIVE_LOCK`) blocks all
 *   acquisition while held (see lib/bench.ts's acquireBenchExclusiveLock()),
 *   unless it's older than 20 minutes (stale).
 */

import fs from 'node:fs';
import path from 'node:path';
import { claimDir, ownerlessExpired, pidAlive, reapDir, releaseDirIfMine, sweepClaims } from './claim_lock';

const SLOT_COUNT = Number(process.env.DQ_DD_SLOT_COUNT ?? 5);
const PRIORITY_RESERVED = Number(process.env.DQ_DD_PRIORITY_RESERVED ?? 2);
const EXCLUSIVE_MAX_AGE_SECONDS = 1200; // matches dd-slot.sh and lib/bench.ts's default
const POLL_INTERVAL_MS = 2000;

function defaultBaseParent(): string {
  if (process.env.DQ_BENCH_STORE) return path.dirname(process.env.DQ_BENCH_STORE);
  // Not shared across worktrees, same fallback dd-slot.sh uses.
  return path.resolve(__dirname, '..', '..', '..');
}

function slotBase(): string {
  return process.env.DQ_DD_SLOT_BASE ?? path.join(defaultBaseParent(), '.dq-dd-slot-');
}

function exclusiveLockPath(): string {
  return process.env.DQ_BENCH_EXCLUSIVE_LOCK ?? path.join(defaultBaseParent(), '.dq-bench-exclusive');
}

const BEAT_MS = 15_000;
const BEAT_STALE_MS = 600_000;

function slotDead(dir: string): boolean {
  const pidFile = path.join(dir, 'pid');
  if (!fs.existsSync(pidFile)) return ownerlessExpired(dir);
  const pid = Number(fs.readFileSync(pidFile, 'utf-8').trim());
  if (!pidAlive(pid)) return true;
  // a node holder writes `beat` and touches it; a holder that stopped beating on a pid that was reused is dead
  const beat = path.join(dir, 'beat');
  try {
    return Date.now() - fs.statSync(beat).mtimeMs > BEAT_STALE_MS;
  } catch {
    return false; // a shell holder (dd-slot.sh) has no beat marker: its pid is the whole record
  }
}

function exclusiveHeld(): boolean {
  const lock = exclusiveLockPath();
  if (!fs.existsSync(lock)) return false;
  try {
    const started = Number(fs.readFileSync(path.join(lock, 'started'), 'utf-8').trim());
    if (started && Date.now() / 1000 - started > EXCLUSIVE_MAX_AGE_SECONDS) {
      fs.rmSync(lock, { recursive: true, force: true });
      return false;
    }
  } catch {
    // No readable `started` marker: treat the lock as held rather than race it.
  }
  return true;
}

export type DdSlot = {
  /** 1-based slot index, matching the `${base}${index}` directory dd-slot.sh uses. */
  index: number;
  release: () => void;
};

/**
 * A snapshot count of currently-unoccupied slots (stale locks counted as
 * free, same reclaim rule acquireDdSlot() uses), for sizing `dm-test
 * --shards=auto`. This is a point-in-time read, not a reservation -- by the
 * time the sharded runner actually calls acquireDdSlot() for each shard,
 * another process may have taken one; shards beyond what's free just queue
 * for a slot like any acquireDdSlot() caller does, they don't fail.
 */
export function countFreeDdSlots(priority: boolean): number {
  const base = slotBase();
  const top = priority ? SLOT_COUNT : Math.max(SLOT_COUNT - PRIORITY_RESERVED, 1);
  if (exclusiveHeld()) return 0;
  let free = 0;
  for (let i = 1; i <= top; i++) {
    const dir = `${base}${i}`;
    if (!fs.existsSync(dir)) {
      free++;
      continue;
    }
    try {
      if (slotDead(dir)) free++;
    } catch {
      // Unreadable pid file: treat the slot as occupied rather than guess.
    }
  }
  return free;
}

/**
 * Blocks until one machine-wide DreamDaemon slot is held, then returns it.
 * Call `release()` once that slot's DreamDaemon has exited. `priority` mirrors
 * `DQ_DD_PRIORITY=1` for shell callers -- true reaches every slot, false only
 * the non-reserved ones.
 */
export async function acquireDdSlot(priority: boolean): Promise<DdSlot> {
  const base = slotBase();
  const top = priority ? SLOT_COUNT : Math.max(SLOT_COUNT - PRIORITY_RESERVED, 1);
  sweepClaims(path.dirname(`${base}1`), path.basename(base));
  for (;;) {
    if (!exclusiveHeld()) {
      for (let i = 1; i <= top; i++) {
        const dir = `${base}${i}`;
        const token = `${process.pid}-${Date.now()}`;
        let taken = claimDir(dir, { pid: String(process.pid), token, beat: token });
        if (!taken) {
          try {
            if (slotDead(dir) && reapDir(dir, () => slotDead(dir))) taken = claimDir(dir, { pid: String(process.pid), token, beat: token });
          } catch {
            // vanished or unreadable mid-check: leave it for the next poll rather than risk deleting a live slot
          }
        }
        if (!taken) continue;
        const beat = setInterval(() => {
          try {
            const now = new Date();
            fs.utimesSync(path.join(dir, 'beat'), now, now);
          } catch {
            clearInterval(beat);
          }
        }, BEAT_MS);
        beat.unref();
        let released = false;
        return {
          index: i,
          release: () => {
            if (released) return;
            released = true;
            clearInterval(beat);
            try {
              releaseDirIfMine(dir, () => fs.readFileSync(path.join(dir, 'token'), 'utf-8') === token);
            } catch {
              // best-effort: a slower cleanup on Windows shouldn't fail the run
            }
          },
        };
      }
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
  }
}
