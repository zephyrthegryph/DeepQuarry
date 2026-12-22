/**
 * Machine-wide counting semaphores for the heavy steps every worktree runs (DM compiles, test worlds, cargo builds): the TypeScript side of tools/machine_slots.sh. It uses the SAME directories and file formats, so a slot taken here
 * and a slot taken by a shell command throttle against one budget. Keep the two in sync; machine_slots.test.ts runs both.
 *
 * Layout under `MACHINE_SLOTS_DIR` (default E:/fluff-cache/slots, else ~/.cache/fluff/slots), one directory per class:
 * - `slot.N/owner`: a held slot (created atomically with its owner record: tools/build/lib/claim_lock.ts). key=value lines: kind, pid, winpid, worktree, label, target (CARGO_TARGET_DIR, read by tools/disk_budget.sh), started, priority. The
 *   file's mtime is the holder's heartbeat, touched every 15 s while it holds the slot.
 * - `queue/P-T-PID`: a waiter. P is 0 for a compiler lane (or SLOT_PRIORITY=0) and 1 for everyone else, T the arrival time (13
 *   digits), so priority 0 jumps the queue and the rest go in arrival order. A waiter takes a slot only when first.
 * - `events.tsv`: one line per release: time, class, slot, worktree, label, waited seconds, held seconds.
 * A holder or waiter is dead when its pid is gone, when its pid is alive but its recorded `start=` (the process start time from
 * /proc/<pid>/stat, written where /proc exists) differs, so the pid was reused (the holder rule of tools/lib/lockfile.sh), or when its
 * heartbeat is older than SLOTS_STALE_SEC (default 600). The start time is compared only where this process can read it (/proc on
 * Linux; a Windows node cannot read an MSYS /proc). A dead slot is removed by the next waiter, so a crashed run never blocks the queue.
 *
 * Counts (an env var overrides each; 0 turns that class off; MACHINE_SLOTS=0 turns all of it off): dm_compile SLOTS_DM_COMPILE=2
 * (DreamMaker and native compiles; native slot N is compile root N, tools/build/lib/compile_root.ts),
 * test_world SLOTS_TEST_WORLD=2, cargo SLOTS_CARGO=1. dm_compile and cargo are never held while waiting for another class.
 */

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { claimDir, ownerlessExpired, reapDir, releaseDirIfMine, sweepClaims } from './claim_lock';

export type SlotClass = 'dm_compile' | 'test_world' | 'cargo' | (string & {});

/**
 * Test worlds the machine hosts at once: two, because the machine is also the user's desktop (2026-10-19) and peak RAM per world is not yet
 * measured. SLOTS_TEST_WORLD raises it for everyone. A full-suite run (roleCap) may hold all of them; other callers hold at most
 * focusedTestWorlds(), so raising the default to 4 later would give only the suite four. Same numbers as slots_default_test_world() in
 * machine_slots.sh.
 */
export function defaultTestWorlds(_cpus: number = os.cpus().length): number {
  return 2;
}

/** Test worlds a caller that is not a full-suite run may hold at once (SLOTS_TEST_WORLD_FOCUSED, default 2). */
export function focusedTestWorlds(): number {
  const n = Number(process.env.SLOTS_TEST_WORLD_FOCUSED);
  return Number.isInteger(n) && n >= 1 ? n : 2;
}

/**
 * What a caller may hold of a class once its role is known (same rule as slots_role_cap() in machine_slots.sh). Only test_world has roles, and only
 * while SLOTS_TEST_WORLD is unset (setting it is choosing one limit for all): a full-suite run (SLOTS_SUITE=1 or opts.suite) may hold every slot,
 * the merge reserve included; any other caller holds at most focusedTestWorlds().
 */
export function roleCap(cls: SlotClass, usable: number, max: number, suite: boolean): number {
  if (cls !== 'test_world' || (process.env.SLOTS_TEST_WORLD ?? '') !== '') return usable;
  return suite ? max : Math.min(usable, focusedTestWorlds());
}

function isSuite(opts?: { suite?: boolean }): boolean {
  return opts?.suite ?? process.env.SLOTS_SUITE === '1';
}

/** dm_compile 2: two worktrees compile at once, each in its own compile root; a third gains nothing at the daemon's 8 workers
 * (tools/dmb/doc/retained_frontend.md, "Several worktrees compiling at once"). */
const DEFAULTS: Record<string, number> = { dm_compile: 2, test_world: defaultTestWorlds(), cargo: 1 };
const HEARTBEAT_MS = Number(process.env.SLOTS_HEARTBEAT_SEC ?? 15) * 1000;
const POLL_MS = Number(process.env.SLOTS_POLL_SEC ?? 3) * 1000;

export function slotsDir(): string {
  if (process.env.MACHINE_SLOTS_DIR) return process.env.MACHINE_SLOTS_DIR;
  if (process.platform === 'win32' && fs.existsSync('E:/fluff-cache')) return 'E:/fluff-cache/slots';
  return path.join(os.homedir(), '.cache', 'fluff', 'slots');
}

/** How many of a class may run at once on this machine; 0 = no limit. */
export function slotCapacity(cls: SlotClass): number {
  if (process.env.MACHINE_SLOTS === '0') return 0;
  let val = process.env[`SLOTS_${cls.toUpperCase()}`];
  if (val === undefined || val === '') return DEFAULTS[cls] ?? 1;
  const n = Number(val);
  return Number.isInteger(n) && n >= 0 ? n : 1;
}

/**
 * Slots kept free for priority 0 callers, the compiler lanes (same rule as slots_usable() in machine_slots.sh): a caller with priority 1 may hold only
 * the first (capacity - reserve) slots. SLOTS_MERGE_RESERVE_<CLASS> or SLOTS_MERGE_RESERVE; default 1 for test_world with at
 * least 3 slots, else 0.
 */
export function usableSlots(cls: SlotClass, max: number, prio: number): number {
  if (prio === 0) return max;
  const raw = process.env[`SLOTS_MERGE_RESERVE_${cls.toUpperCase()}`] ?? process.env.SLOTS_MERGE_RESERVE;
  let reserve = raw !== undefined && raw !== '' ? Number(raw) : cls === 'test_world' && max >= 3 ? 1 : 0;
  if (!Number.isInteger(reserve) || reserve < 0) reserve = 0;
  return max - Math.min(reserve, max - 1);
}

const norm = (p: string): string =>
  p
    .toLowerCase()
    .replace(/\\/g, '/')
    .replace(/^\/([a-z])\//, '$1:/')
    .replace(/\/+$/, '');

function worktree(): string {
  return process.env.SLOT_WORKTREE ?? process.env.CHECKOUT_BUILD_ROOT ?? process.cwd();
}

/** Is this worktree a compiler or light lane slot (pool-c1/pool-c2, pool-light), or declared one with LANE_POOL_CLASS? (_slots_is_lane in machine_slots.sh) */
function isLane(top: string, kind: 'compiler' | 'light'): boolean {
  if (process.env.LANE_POOL_CLASS === kind) return true;
  const base = norm(top).split('/').pop() ?? '';
  return kind === 'compiler' ? /^pool-c[0-9]/.test(base) : base === 'pool-light';
}

/** A compiler lane goes to the front of every queue (priority 0). */
function priorityOf(top: string): number {
  if (process.env.SLOT_PRIORITY !== undefined && process.env.SLOT_PRIORITY !== '') return Number(process.env.SLOT_PRIORITY);
  return isLane(top, 'compiler') ? 0 : 1;
}

/** Slots beyond the cap a caller may hold: a compiler lane gets one extra cargo slot (_slots_extra). */
function extraSlots(cls: SlotClass, top: string): number {
  if (cls !== 'cargo' || !isLane(top, 'compiler')) return 0;
  const n = Number(process.env.SLOTS_COMPILER_EXTRA_CARGO ?? '1');
  return Number.isInteger(n) && n >= 0 ? n : 1;
}

/** A light lane never compiles DM or runs a test world (_slots_refuse_light). */
function refuseLight(cls: SlotClass, top: string): void {
  if ((cls === 'dm_compile' || cls === 'test_world') && isLane(top, 'light')) {
    throw new Error(`REFUSED: ${top} is a light lane: it never runs a DM compile or a test world (${cls}). Lease a general lane (tools/lane_pool.sh lease <branch>) for work that needs the game build.`);
  }
}

function readFields(file: string): Record<string, string> {
  const out: Record<string, string> = {};
  try {
    for (const line of fs.readFileSync(file, 'utf-8').split(/\r?\n/)) {
      const i = line.indexOf('=');
      if (i > 0) out[line.slice(0, i)] = line.slice(i + 1);
    }
  } catch {
    // gone or unreadable: no fields
  }
  return out;
}

function mtimeSec(file: string): number {
  try {
    return Math.floor(fs.statSync(file).mtimeMs / 1000);
  } catch {
    return 0;
  }
}

function pidAlive(pid: number): boolean {
  if (!pid || Number.isNaN(pid)) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (err: unknown) {
    // EPERM: it exists, we may not signal it.
    return (err as NodeJS.ErrnoException)?.code === 'EPERM';
  }
}

/** The process start token tools/lib/lockfile.sh records (field 22 of /proc/<pid>/stat), or '' where there is no readable /proc. */
export function procStart(pid: number): string {
  try {
    const stat = fs.readFileSync(`/proc/${pid}/stat`, 'utf-8');
    const fields = stat.slice(stat.lastIndexOf(') ') + 2).trim().split(/\s+/);
    return fields.length >= 20 ? fields[19] : '';
  } catch {
    return '';
  }
}

/** Is the process that wrote this owner or queue file gone (or its pid reused), or its heartbeat stale? */
function isDead(file: string): boolean {
  if (!fs.existsSync(file)) return true;
  const f = readFields(file);
  const stale = Number(process.env.SLOTS_STALE_SEC ?? 600);
  if (Date.now() / 1000 - mtimeSec(file) > stale) return true;
  // A bash holder's own pid is an MSYS pid; its winpid is the Windows one this process can signal. A node holder has both equal.
  const pid = Number(f.kind === 'bash' && process.platform === 'win32' ? f.winpid : (f.winpid || f.pid));
  if (!pid) return false;
  if (!pidAlive(pid)) return true;
  // pid reuse: the recorded start time is checked where /proc is readable (it is the MSYS or Linux pid's own record)
  if (f.start && f.pid) {
    const now = procStart(Number(f.pid));
    if (now && now !== f.start) return true;
  }
  return false;
}

function reap(dir: string, log?: (m: string) => void): void {
  let queue: string[] = [];
  try {
    queue = fs.readdirSync(path.join(dir, 'queue'));
  } catch {
    // no queue yet
  }
  for (const q of queue) {
    const f = path.join(dir, 'queue', q);
    if (isDead(f)) fs.rmSync(f, { force: true });
  }
  sweepClaims(dir);
  let slots: string[] = [];
  try {
    slots = fs.readdirSync(dir).filter((n) => /^slot\.\d+$/.test(n));
  } catch {
    return;
  }
  for (const s of slots) {
    const sd = path.join(dir, s);
    const owner = path.join(sd, 'owner');
    // One claim protocol (claim_lock.ts, tools/lib/lockfile.sh): the judgement is repeated under the reap guard, so a slot another waiter
    // made after the first look is never removed. A slot taken by the claim has its owner from the first moment; a directory with no
    // owner is an older script's mkdir and is dead only after the single 30 s grace (the same rule as machine_slots.sh).
    const dead = (): boolean => (fs.existsSync(owner) ? isDead(owner) : ownerlessExpired(sd));
    if (!dead()) continue;
    const f = readFields(owner);
    reapDir(sd, dead, () => log?.(`== machine slots: reclaiming a dead slot (${sd}: ${f.worktree} pid ${f.pid} ${f.label})`));
  }
}

function who(dir: string, max: number): string {
  let out = '';
  const now = Math.floor(Date.now() / 1000);
  for (let i = 1; i <= max; i++) {
    const f = readFields(path.join(dir, `slot.${i}`, 'owner'));
    if (f.pid) out += ` [slot.${i}: ${f.worktree} '${f.label}' pid ${f.pid}, held ${now - Number(f.started || now)}s]`;
  }
  return out || ' nobody';
}

export type HeldSlot = {
  cls: string;
  index: number;
  /** Seconds spent in the queue. */
  waited: number;
  release: () => void;
};

/** A focused run (tools/focused_test.sh) sets FOCUSED_WORLD_REGISTRY: the first slot it holds starts the clock of its wall-clock cap
 * (time queued for a slot is not run time). tools/run_guard.js reads the file's mtime. */
function markRunning(): void {
  const dir = process.env.FOCUSED_WORLD_REGISTRY;
  if (!dir) return;
  try {
    const f = path.join(dir, '.running');
    if (!fs.existsSync(f)) { fs.mkdirSync(dir, { recursive: true }); fs.writeFileSync(f, `${Math.floor(Date.now() / 1000)}\n`); }
  } catch { /* best effort */ }
}

/** While a run waits in a queue it holds FOCUSED_WORLD_REGISTRY/.waiting.<pid>.<n>: tools/run_guard.js does not count that time against the
 * run's wall-clock cap (same rule as _slots_mark_waiting in machine_slots.sh). Returns a function that removes the marker. */
let waitSeq = 0;
function markWaiting(): () => void {
  const dir = process.env.FOCUSED_WORLD_REGISTRY;
  if (!dir) return () => {};
  const f = path.join(dir, `.waiting.${process.pid}.${++waitSeq}`);
  try {
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(f, `${Math.floor(Date.now() / 1000)}\n`);
  } catch {
    // best effort
  }
  return () => {
    try {
      fs.rmSync(f, { force: true });
    } catch {
      // best effort
    }
  };
}

const held = new Set<HeldSlot>();
let queueSeq = 0;
let exitHooked = false;

/**
 * Waits for a slot of `cls`, prints who holds the slots while it waits, and returns the slot (call `release()` when the step is
 * done). Resolves to null at once when the class is switched off (capacity 0) or the slot directory cannot be created: a missing
 * limiter must not stop a build.
 */
export async function acquireSlot(cls: SlotClass, label: string, log: (m: string) => void = (m) => console.log(m), opts?: SlotOptions): Promise<HeldSlot | null> {
  return (await acquireSlotGroup(cls, 1, label, log, opts))[0] ?? null;
}

/**
 * `order`: the slot numbers to try, best first, each time the caller reaches the head of the queue (default 1..usable). A caller whose
 * slot number selects a resource (tools/build/lib/compile_root.ts: slot N of dm_compile is compile root N) uses it to prefer the
 * resource that is warm. Numbers outside 1..usable are ignored; numbers it leaves out are tried after it, in order.
 */
export type SlotOptions = { suite?: boolean; order?: (usable: number) => number[] };
export function slotOrder(usable: number, order?: (usable: number) => number[]): number[] {
  const all = Array.from({ length: Math.max(usable, 0) }, (_, i) => i + 1);
  if (!order) return all;
  const picked = order(usable).filter((i, at, list) => Number.isInteger(i) && i >= 1 && i <= usable && list.indexOf(i) === at);
  return [...picked, ...all.filter((i) => !picked.includes(i))];
}

/** A parent that took the slots for its worlds as a group sets SLOTS_PREHELD=<class,...>: those worlds do not queue again. */
function preheld(cls: SlotClass): boolean {
  return (process.env.SLOTS_PREHELD ?? '').split(',').includes(cls);
}

/** The suite cap (same rule as slots_suite_cap() in machine_slots.sh): the most test worlds a priority-1 group may take.
 * SLOTS_SUITE_MAX_WORLDS=N caps at N (0 = off); unset means 1 while another run is queued for the class, else no cap. New acquisitions only. */
export function suiteCap(cls: SlotClass, prio: number): number | null {
  if (cls !== 'test_world' || prio === 0) return null;
  const raw = process.env.SLOTS_SUITE_MAX_WORLDS;
  if (raw !== undefined && /^\d+$/.test(raw)) return Number(raw) >= 1 ? Number(raw) : null;
  try {
    const dir = path.join(slotsDir(), cls, 'queue');
    for (const q of fs.readdirSync(dir)) if (!isDead(path.join(dir, q))) return 1;
  } catch {
    // no queue directory: nobody waits
  }
  return null;
}

/** The most worlds this caller's role may hold at once, before the suite cap (a fairness cap on how many it takes NOW; the shards beyond it take
 * their own slots as they boot): the shard count a whole-tier run plans for. 0 when the class is off or a parent holds the slots. */
export function slotRoleSize(cls: SlotClass, want: number, opts?: { suite?: boolean }): number {
  const max = slotCapacity(cls);
  if (max <= 0 || preheld(cls)) return 0;
  return Math.min(want, roleCap(cls, usableSlots(cls, max, priorityOf(worktree())), max, isSuite(opts)));
}

/** How many slots a group that wants `want` of `cls` gets: the wish, clamped to the class capacity (a group larger than the budget
 * could never be satisfied). 0 when the class is off or the slots are held by a parent. */
export function slotGroupSize(cls: SlotClass, want: number, opts?: { suite?: boolean }): number {
  const max = slotCapacity(cls);
  if (max <= 0 || preheld(cls)) return 0;
  const prio = priorityOf(worktree());
  return Math.min(want, roleCap(cls, usableSlots(cls, max, prio), max, isSuite(opts)), suiteCap(cls, prio) ?? Infinity);
}

/**
 * Waits until `want` slots of `cls` can be held together (clamped to the capacity) and returns them. One queue entry for the whole
 * group: the head of the queue takes slots as they free up and returns nothing until it has all of them, and only the head ever holds
 * a part, so two groups cannot each hold a part of the budget and wait on each other. Each slot is released on its own, so a sharded
 * run hands one back as its world finishes. Returns [] when the class is off.
 */
export async function acquireSlotGroup(cls: SlotClass, want: number, label: string, log: (m: string) => void = (m) => console.log(m), opts?: SlotOptions): Promise<HeldSlot[]> {
  refuseLight(cls, worktree());
  const max = slotCapacity(cls);
  if (max <= 0 || preheld(cls)) return [];
  const prio = priorityOf(worktree());
  const usable = roleCap(cls, usableSlots(cls, max, prio), max, isSuite(opts)) + extraSlots(cls, worktree());
  want = Math.min(Math.max(want, 1), usable, suiteCap(cls, prio) ?? Infinity);
  const dir = path.join(slotsDir(), cls);
  try {
    fs.mkdirSync(path.join(dir, 'queue'), { recursive: true });
  } catch {
    log(`== machine slots: cannot create ${dir}; running without a ${cls} limit`);
    return [];
  }
  const top = worktree();
  const queued = Math.floor(Date.now() / 1000);
  // The sequence keeps two waits of one process (two compiles started by one build) apart; the shell never parses the name.
  const name = `${prio}-${String(queued).padStart(13, '0')}-${process.pid}-${++queueSeq}`;
  const queueFile = path.join(dir, 'queue', name);
  const start = procStart(process.pid);
  const identity = `kind=node\npid=${process.pid}\n${start ? `start=${start}\n` : ''}winpid=${process.pid}\nworktree=${top}\nlabel=${label}\n${process.env.CARGO_TARGET_DIR ? `target=${process.env.CARGO_TARGET_DIR}\n` : ''}`;
  fs.writeFileSync(queueFile, `${identity}queued=${queued}\n${want > 1 ? `group=${want}\n` : ''}`);
  // Polling also spends time checking the queue and process liveness.
  // Measure elapsed time even when a busy machine delays the timer.
  const waitStart = performance.now();
  let last = -30;
  const taken: HeldSlot[] = [];
  const endWait = markWaiting();
  try {
  for (;;) {
    reap(dir, log);
    let order: string[] = [];
    try {
      order = fs.readdirSync(path.join(dir, 'queue')).sort();
    } catch {
      // queue vanished: recreated below
    }
    // Small requests are not starved (machine_slots.sh _slots_single_may_go): a single slot may pass groups still within their
    // patience; a group takes slots only when it can take them all at once, or, past its patience, whatever is free.
    const waited = Math.floor((performance.now() - waitStart) / 1000);
    const patience = Number(process.env.SLOTS_GROUP_PATIENCE_SEC ?? 120);
    const nowS = Math.floor(Date.now() / 1000);
    let mayGo = order[0] === name;
    if (!mayGo && want === 1) {
      mayGo = true;
      for (const q of order) {
        if (q === name) break;
        const f = readFields(path.join(dir, 'queue', q));
        if (!f.group || nowS - Number(f.queued || nowS) >= patience) {
          mayGo = false;
          break;
        }
      }
    }
    if (mayGo && want > 1 && taken.length === 0) {
      let free = 0;
      for (let i = 1; i <= usable; i++) if (!fs.existsSync(path.join(dir, `slot.${i}`))) free++;
      if (free < want) {
        if (waited >= patience && free >= 1) want = free;
        else mayGo = false;
      }
    }
    if (mayGo) {
      for (const i of slotOrder(usable, opts?.order)) {
        if (taken.length >= want) break;
        const sd = path.join(dir, `slot.${i}`);
        const owner = path.join(sd, 'owner');
        const started = Math.floor(Date.now() / 1000);
        // atomic: the owner record is in the directory from the moment the slot exists
        if (!claimDir(sd, { owner: `${identity}started=${started}\npriority=${prio}\n` })) continue;
        markRunning();
        fs.rmSync(queueFile, { force: true });
        const beat = setInterval(() => {
          try {
            const now = new Date();
            fs.utimesSync(owner, now, now);
          } catch {
            clearInterval(beat);
          }
        }, HEARTBEAT_MS);
        beat.unref();
        let released = false;
        const slot: HeldSlot = {
          cls,
          index: i,
          waited,
          release: () => {
            if (released) return;
            released = true;
            clearInterval(beat);
            held.delete(slot);
            const now = Math.floor(Date.now() / 1000);
            try {
              fs.appendFileSync(path.join(slotsDir(), 'events.tsv'), `${now}\t${cls}\t${i}\t${top}\t${label}\t${started - queued}\t${now - started}\n`);
            } catch {
              // the log is best-effort
            }
            // only a slot that is still this holder's: one reaped for a stale heartbeat and retaken belongs to its new holder
            releaseDirIfMine(sd, () => {
              const f = readFields(owner);
              return f.pid === String(process.pid) && f.started === String(started) && f.kind === 'node';
            });
          },
        };
        held.add(slot);
        if (!exitHooked) {
          exitHooked = true;
          process.on('exit', () => {
            for (const s of [...held]) s.release();
          });
        }
        taken.push(slot);
      }
      if (taken.length >= want) {
        fs.rmSync(queueFile, { force: true });
        const which = taken.map((t) => t.index).join(',');
        log(waited > 0 ? `== machine slots: ${cls} slot ${which} of ${max} after ${waited}s in the queue` : `== machine slots: ${cls} slot ${which} of ${max}`);
        return taken;
      }
    }
    if (waited - last >= 30) {
      last = waited;
      let pos = '?';
      let total = 0;
      try {
        const names = fs.readdirSync(path.join(dir, 'queue')).sort();
        total = names.length;
        pos = String(names.indexOf(name) + 1);
      } catch {
        // gone
      }
      log(`== machine slots: ${cls}: waiting ${waited}s${want > 1 ? ` for a group of ${want}, holding ${taken.length}` : ''}, place ${pos} of ${total} in the queue (at most ${max} at once on this machine; priority 0 goes first). Held by:${who(dir, max)}`);
    }
    try {
      const now = new Date();
      fs.utimesSync(queueFile, now, now);
    } catch {
      fs.mkdirSync(path.join(dir, 'queue'), { recursive: true });
      fs.writeFileSync(queueFile, `${identity}queued=${queued}\n`);
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
  }
  } finally {
    endWait();
  }
}

/** Runs `fn` while holding a slot of `cls`. */
export async function withSlot<T>(cls: SlotClass, label: string, fn: () => Promise<T>, log?: (m: string) => void, opts?: SlotOptions): Promise<T> {
  const slot = await acquireSlot(cls, label, log, opts);
  try {
    return await fn();
  } finally {
    slot?.release();
  }
}

/** For the tests and `bun tools/build/lib/machine_slots.ts`: the same table `machine_slots.sh status` prints. */
export function slotsStatus(classes: string[] = ['dm_compile', 'test_world', 'cargo']): string {
  const now = Math.floor(Date.now() / 1000);
  const lines: string[] = [];
  for (const cls of classes) {
    const max = slotCapacity(cls);
    lines.push(`${cls}: at most ${max} at once${max === 0 ? ' (limit off)' : ''}`);
    const dir = path.join(slotsDir(), cls);
    for (let i = 1; i <= Math.max(max, 1); i++) {
      const f = readFields(path.join(dir, `slot.${i}`, 'owner'));
      if (f.pid) lines.push(`  slot.${i}: ${f.worktree} '${f.label}' pid ${f.pid}, held ${now - Number(f.started || now)}s`);
    }
    try {
      for (const q of fs.readdirSync(path.join(dir, 'queue')).sort()) {
        const f = readFields(path.join(dir, 'queue', q));
        lines.push(`  waiting ${q}: ${f.worktree} '${f.label}' pid ${f.pid}`);
      }
    } catch {
      // no queue
    }
  }
  return lines.join('\n');
}

/** `git rev-parse --show-toplevel` of a directory, for callers that do not run under build.sh (CHECKOUT_BUILD_ROOT). */
export function toplevelOf(cwd: string): string {
  const r = spawnSync('git', ['rev-parse', '--show-toplevel'], { windowsHide: true, cwd, encoding: 'utf-8' });
  return r.status === 0 ? r.stdout.trim() : cwd;
}
