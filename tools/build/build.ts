#!/usr/bin/env node

/**
 * Build script for /tg/station 13 codebase.
 *
 * This script uses Juke Build, read the docs here:
 * https://github.com/stylemistake/juke-build
 */

import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { compileNativeBundle } from './lib/compiler_selection';
import { compilerFlight, compilerRevision } from './lib/compiler_flight';
import { type DirLock, tryDirLock } from './lib/claim_lock';
import { publishSourceDir, syncPublishSources } from './lib/dmbc_publish_source';
import { execLowPriority } from './lib/low_priority';
import { pruneStaleRunCopies, runCopyBase } from './lib/run_copies';
import Juke from './juke/index.js';
import { assertBuildRoot } from './lib/build_root';
import { bun, bunRoot } from './lib/bun';
import { runAnalyzeTests } from './lib/analyze_test_cache';
import { computeCompileHash } from './lib/compile_hash';
import { pairIsByondOutput } from './lib/compiler_stamp';
import { acquireDdSlot, countFreeDdSlots } from './lib/dd_slot';
import { claimFreePort, shouldRetryBoot } from './lib/free_port';
import { acquireSlot, acquireSlotGroup, type HeldSlot, slotCapacity, slotRoleSize, withSlot } from './lib/machine_slots';
import { measuredDurations, neverRan, packShards, parseRunLog, readDurations, recordDurations, type SalvagedRun, suiteStalenessParams } from './lib/suite_runner';
import { seedFromMainCheckout } from './lib/seed';
import { withGenerationCheck, withGenerationReader } from './lib/gen_lock';
import { gitTreeKey, readKeyRecord, runCaptured, writeKeyRecord } from './lib/tree_key';
import { generateVerdigrisBindings } from './lib/verdigris_bindings';
import {
  BALANCE_RESULTS_FILE,
  BALANCE_RUNS_DIR,
  type BalanceRun,
  type BalanceWorldDocument,
  balanceFailures,
  compareBalance,
  formatBalanceChanges,
  readBalanceResults,
} from './lib/balance';
import {
  acquireBenchExclusiveLock,
  BENCH_RUNS_DIR,
  benchRunsDir,
  benchStoreDir,
  type BenchIteration,
  type BenchRun,
  compareRuns,
  findBaselineRun,
  formatComparison,
  formatNumber,
  type LoadContext,
  listRuns,
  LoadSampler,
  type ProcessSample,
  ProcessSampler,
  type ProcessSummary,
  readJson,
  resolveRun,
  runIdentity,
  summarize,
  TEST_RUNS_DIR,
  type TestRun,
  testHotspots,
  testRunRecord,
  type UnitTestEntry,
  waitForDreamDaemonsToDrain,
  type WorldBenchDocument,
  writeJson,
} from './lib/bench';
import { loadNormalResume, loadSuiteResume, verifyResumeAcquiredPair } from './lib/normal_suite_resume';
import { suiteBatches, exactSuiteUnion, bindSuitePlan, sameSuiteRuntime, suiteRowSucceeded, type RuntimeIdentity, type IssuedSuiteInventory } from './lib/normal_suite_plan';
import { renderReport } from './lib/bench_report';
import { checkVerdigrisAbi, DreamDaemon, DreamMaker, NamedVersionFile } from './lib/byond';
import { prependDefines } from './lib/tgs';
import { compileLive, compilerMode, nativeDefaultCompiler } from './lib/compiler_selection';
import { currentCompiledOutput, NativeAcquisitionError, withCompiledOutput, type CompiledOutput } from './lib/native_pair';
import { beginCompilerReceipt, CompilerProvenanceError, type CompilerProvenance } from './lib/compiler_provenance';
import { MAP_BOUNDS_FILE, writeMapBounds } from './lib/map_bounds';
import { archiveRuntimeLogs, type RuntimeLogArchive } from './lib/runtime_log_archive';
import { captureFocusedCompiledOutput, loadFocusedCompiledOutput, type CapturedCompiledRun } from './lib/focused_compiled_run';
import { copyWritableRuntimePair } from './lib/runtime_pair_copy';

import {
  checkVerdigrisProvenance,
  installVerdigrisLibrary,
} from './lib/verdigris_provenance';
import {
  dropVerdigris,
  restoreVerdigris,
  storeVerdigris,
  verdigrisCacheDir,
  verdigrisCacheKey,
} from './lib/verdigris_cache';
import { cargoWithIceRetry as runCargoWithIceRetry } from './lib/cargo_ice';
import { analyzerChangesMissingFromCurrent, cachedDmbcDir, cargoProfileArgs, privateCompilerBuild, privateDmbcProfile, publishedDmbcProfile, currentIsCommit, devCompilerDir, dmbcBinOverride, dmbcCacheDir, dmbcCacheKey, dmbcCacheKeyOnce, mayAdvanceCurrent, pruneDmbcVersions, publishDmbc, publishDmbcVersion, stageDmbcVersion, sharedDmbcBinDir, sharedDmbcBuildTarget, sharedDmbcExe, staleCargoArtifactSignature, storeDmbc } from './lib/dmbc_cache';
import { planPrewarm, runPrewarmBuild, warmAndPromote, type PrewarmDecision } from './lib/dmbc_prewarm';

// Every build runs below normal priority, and so does everything it starts (DreamMaker, DreamChecker, dmbc and its daemon, cargo and
// rustc inherit it): the machine is also the user's desktop, and lanes running beside a game lagged it badly (2026-10-19).
// BUILD_PRIORITY=normal keeps the old behaviour.
if (process.env.BUILD_PRIORITY !== 'normal') {
  try {
    os.setPriority(os.constants.priority.PRIORITY_BELOW_NORMAL);
  } catch {
    // best effort
  }
}

export const TGS_MODE = process.env.CBT_BUILD_MODE === 'TGS';

/** `cargo <args>` under the machine-wide cargo slot (lib/machine_slots.ts, tools/machine_slots.sh): by default one cargo build at a
 * time on the machine, compiler lanes first, instead of a dozen worktrees fighting over the cores. SLOTS_CARGO=N changes it. */
const cargoExec = (args: string[], options?: any) =>
  withSlot('cargo', `cargo ${args.slice(0, 2).join(' ')}`, () => cargoWithIceRetry(args, options), (m) => Juke.logger.info(m));

/** One cargo run under the lane incremental policy (lib/cargo_ice.ts): the profile decides, a rustc panic deletes the target's incremental
 * directories and retries once. */
const cargoWithIceRetry = (args: string[], options?: any): Promise<void> =>
  runCargoWithIceRetry(args, options, {
    kind: 'lane',
    exec: async (a, env, cwd) => {
      const r = await Juke.exec('cargo', a, { ...options, env, cwd, throw: false });
      return { code: r.code, combined: r.combined ?? '' };
    },
    warn: (m) => Juke.logger.warn(m),
  });

export const DME_NAME = 'fluffstation';

/** DreamChecker inside `dm` runs only where its verdict is required: DREAMCHECKER_ENABLE=1, CI, or by request. */
function dreamCheckerWanted(): boolean {
  const explicit = process.env.DREAMCHECKER_ENABLE;
  if (explicit !== undefined && explicit !== '') return explicit !== '0';
  return !!process.env.CI && process.env.CI !== '0' && process.env.CI !== 'false';
}

/** The standalone SpacemanDMM binary runs DreamChecker only when asked (DREAMCHECKER_STANDALONE=1); otherwise `analyze dreamchecker`
 * runs the same checks in process, with the same output and exit code, in seconds (doc/rewrite/proposals/lean_unified.md). */
function dreamCheckerStandalone(): boolean {
  return process.env.DREAMCHECKER_STANDALONE === '1';
}

/** What runs DreamChecker: the analyze binary (in process) or, with DREAMCHECKER_STANDALONE=1, the standalone binary if found. */
function dreamCheckerCommand(): string | null {
  if (!dreamCheckerStandalone()) return fs.existsSync(ANALYZE_BIN) ? ANALYZE_BIN : null;
  return findDreamChecker();
}

function findDreamChecker(): string | null {
  const candidates = [
    process.env.DREAMCHECKER_EXE,
    'dreamchecker',
    process.env.USERPROFILE
      ? `${process.env.USERPROFILE}\\SpacemanDMM\\dreamchecker.exe`
      : null,
  ].filter((candidate): candidate is string => !!candidate);

  for (const candidate of candidates) {
    const probe = spawnSync(candidate, ['--version'], {
      windowsHide: true,
      stdio: 'ignore',
      shell: candidate === 'dreamchecker',
    });
    if (!probe.error && probe.status === 0) {
      return candidate;
    }
  }
  return null;
}

assertBuildRoot(import.meta.url);
Juke.chdir('../..', import.meta.url);

// Worktree guard. Many agents build in parallel git worktrees with
// byte-identical build.ts; Bun's shared runtime transpiler cache has been
// observed resolving one worktree's invocation to another checkout, silently
// overwriting the wrong fluffstation.dmb. The entry scripts disable that cache
// and export CHECKOUT_BUILD_ROOT (derived by the shell, not by Bun); refuse to run
// unless the root we chdir'd into is the invoking worktree's toplevel.
{
  const real = (p: string) => fs.realpathSync.native(path.resolve(p)).toLowerCase();
  const scriptRoot = path.resolve(path.dirname(process.argv[1] ?? '.'), '../..');
  if (process.env.BUILD_TRACE_LAUNCH) {
    const times = ['BUILD_TRACE_LAUNCH', 'BUILD_SHELL_START', 'BUILD_ROOT_READY', 'BUILD_BUN_START']
      .map(key => Number(process.env[key]?.replace(',', '.')) * 1000);
    times.push(Date.now());
    console.log('Launcher ms (shell, checkout, bootstrap, Bun + imports)', times.slice(1)
      .map((end, i) => end && times[i] ? Math.round(end - times[i]) : 'unknown').join(' '));
  }
  const expected = process.env.CHECKOUT_BUILD_ROOT || scriptRoot;
  // build.sh derived CHECKOUT_BUILD_ROOT from git itself (CHECKOUT_BUILD_ROOT_FROM_GIT names the same path): no second git start for it.
  const fromGit = process.env.CHECKOUT_BUILD_ROOT_FROM_GIT && process.env.CHECKOUT_BUILD_ROOT_FROM_GIT === process.env.CHECKOUT_BUILD_ROOT;
  const top = fromGit ? null : spawnSync('git', ['rev-parse', '--show-toplevel'], { windowsHide: true, cwd: expected, encoding: 'utf-8' });
  const toplevel = fromGit ? expected : top && top.status === 0 ? top.stdout.trim() : expected;
  const roots = { cwd: process.cwd(), argv: scriptRoot, CHECKOUT_BUILD_ROOT: expected, git: toplevel };
  const distinct = new Set(Object.values(roots).map(real));
  if (distinct.size !== 1) {
    console.error('build.ts: repo root mismatch, refusing to build the wrong checkout:');
    for (const [k, v] of Object.entries(roots)) console.error(`  ${k}: ${v}`);
    console.error('  (stale Bun transpiler cache? run via tools/build/build.sh, or set BUN_RUNTIME_TRANSPILER_CACHE_PATH=0)');
    process.exit(1);
  }
}

export const DefineParameter = new Juke.Parameter({
  type: 'string[]',
  alias: 'D',
});

export const PortParameter = new Juke.Parameter({
  type: 'string',
  alias: 'p',
});

export const DmVersionParameter = new Juke.Parameter({
  type: 'string',
});

export const CiParameter = new Juke.Parameter({ type: 'boolean' });

export const WarningParameter = new Juke.Parameter({
  type: 'string[]',
  alias: 'W',
});

export const NoWarningParameter = new Juke.Parameter({
  type: 'string[]',
  alias: 'I',
});

export const DmMapsIncludeTarget = new Juke.Target({
  executes: async () => {
    const folders = [
      ...Juke.glob('_maps/map_files/**/modular_pieces/*.dmm'),
      ...Juke.glob('_maps/RandomRuins/**/*.dmm'),
      ...Juke.glob('_maps/RandomZLevels/**/*.dmm'),
      ...Juke.glob('_maps/shuttles/**/*.dmm'),
      ...Juke.glob('_maps/templates/**/*.dmm'),
    ];
    const content = `${folders
      .map((file) => file.replace('maps/', ''))
      .map((file) => `#include "${file}"`)
      .join('\n')}\n`;
    fs.writeFileSync('_maps/templates.dm', content);
  },
});

// regenerate .dmi files from their PNG + .dmi.toml sources before the DM compile: every DMI has editable PNG + TOML sources, and
// this target repacks them into icons/gen/ when stale.
//
// The repack runs inside the compiler (`dmbc steps icons`, dm-buildsteps/src/icons.rs): stat fingerprints against
// icons/gen/.icons-record.json decide what to look at, so a build where nothing changed reads no file; an output whose input hash
// changed, or whose bytes are missing, differ from the recorded hash or fail the PNG check, is regenerated with the pinned encoder
// (the same bytes on every machine) and written atomically. tools/icon_repack/build_step.py is the fallback for a compiler that
// predates the native repack (it answers exit 10, "work to do").
// The machine-wide store of generated icon outputs the repack reads and adds to (ICON_CACHE, default <TOOLS_CACHE_ROOT or E:/fluff-cache>/
// icons-cas on Windows, `off` elsewhere and to disable it; tools/ci/disk_budget.toml [cache.icons-cas] bounds it). The step itself has no
// default, so only a build writes the store.
const sharedIconRoot = (): string => {
  const env = process.env.ICON_CACHE;
  if (env) return env;
  const root = process.env.TOOLS_CACHE_ROOT || 'E:/fluff-cache';
  return process.platform === 'win32' && fs.existsSync(root) ? `${root}/icons-cas` : 'off';
};
export const IconRepackTarget = new Juke.Target({
  dependsOn: () => (analyzeStandalone() ? [] : [DmbcTarget]),
  executes: async () => {
    const t0 = Date.now();
    const roots = ['icons', 'maps'];
    if (fs.existsSync(stepsExe())) {
      // The step watches this pid and exits when the build dies; Windows does not kill child processes with their parent.
      const check = await runSteps('icon-repack', ['icons', '--output', 'icons/gen', ...roots], { BUILD_PID: String(process.pid), ICON_CACHE: sharedIconRoot() });
      if (check.status === 0) {
        Juke.logger.info(check.out.trim());
        return;
      }
      if (check.status === 1 || check.status === 2) {
        Juke.logger.error(check.out.trim());
        throw new Juke.ExitCode(1);
      }
      if (check.status !== 10) Juke.logger.warn(`icon-repack: the native step failed (exit ${check.status}): ${check.out.trim()}; repacking in Python`);
      else Juke.logger.info(`${check.out.trim()} (this compiler predates the native repack: repacking in Python)`);
    }
    // The wall time is logged beside the repack's own figure: a gap between them is time outside the repack (27 October: 231 s against a
    // 9.7 s repack, from a synchronous target beside it blocking the event loop; see VerdigrisBindingsCheckTarget).
    await Juke.exec('python3', [
      '-m', 'tools.icon_repack.build_step',
      '--output', 'icons/gen',
      ...roots,
    ], {
      // The repack watches this pid and exits (with its worker pool) when the build
      // dies; Windows does not kill child processes with their parent.
      env: { ...process.env, BUILD_PID: String(process.pid) },
      windowsHide: true,
    });
    Juke.logger.info(`icon-repack: wall ${((Date.now() - t0) / 1000).toFixed(1)}s (process start to exit)`);
  },
});

// remove all generated DMI files in icons/gen/. Use this when you
// want to force a full repack on the next build (e.g. after hash corruption).
export const CleanIconsTarget = new Juke.Target({
  executes: async () => {
    Juke.logger.info('Removing icons/gen/');
    Juke.rm('icons/gen', { recursive: true });
  },
});

// Width/height of every .dmm, so map templates aren't parsed at boot just to
// learn their size (doc/rewrite/fixes.md Q2). DM falls back to parsing when an
// entry is missing or the file's size changed.
export const MapBoundsTarget = new Juke.Target({
  inputs: ['maps/**/*.dmm'],
  outputs: [MAP_BOUNDS_FILE],
  executes: async () => {
    // A fresh worktree has no bounds yet: take the main checkout's. DM re-parses any template whose recorded file
    // size no longer matches, and any map the seed lacks, so a seed from another branch stays correct.
    const seededFrom = seedFromMainCheckout(process.cwd(), MAP_BOUNDS_FILE);
    if (seededFrom) {
      Juke.logger.info(`map-bounds: seeded ${MAP_BOUNDS_FILE} from ${seededFrom} (DM re-parses templates whose size differs)`);
      return;
    }
    const count = writeMapBounds(['maps']);
    Juke.logger.info(`Wrote bounds for ${count} maps to ${MAP_BOUNDS_FILE}`);
  },
});

// validate that every .dm file under code/ is reachable from fluffstation.dme through the transitive #include graph (an aggregator's
// files count; a commented-out `// #include "x.dm"` is an intentional disable; code/tests/unit_tests/ compiles only in the test
// manifest), so missing includes fail here rather than as silently uncompiled code. Native (`dmbc steps validate`,
// tools/dmb/crates/dm-buildsteps/src/validate.rs): it reads the manifest, the listing of code/ and the include lines of each file it
// reaches, kept by stat, so a run after an edit reads one file (well under a second). WIP_TREE_OK / ALLOW_UNREACHABLE_DM only warn.
export const ValidateDmeTarget = new Juke.Target({
  // Generates code/engine/_generated first (GenTarget, defined below: hence the function form).
  dependsOn: () => [GenTarget],
  executes: async () => {
    const result = await runSteps('validate-dme', ['validate']);
    const out = result.out.trim();
    if (result.status !== 0) {
      if (out) console.log(out);
      throw new Juke.ExitCode(1);
    }
    if (out) Juke.logger.info(out);
  },
});

// build the in-tree verdigris Rust FFI cdylib before the
// server runs. Produces verdigris.dll (Windows) / libverdigris.so (Linux)
// at the repo root, where DreamDaemon loads it via the generated vg_* bindings (cave-gen
// + vendored auxmos atmos). The compiled lib is a gitignored per-platform
// artifact, so the build is responsible for producing it.
//
// onlyWhen gates on cargo being on PATH: DM-only contributors without rustup
// can't build the lib (they warn-skip and run with whatever lib is present —
// atmos/cave-gen FFI simply isn't available without it). inputs/outputs
// dirty-checks the ~minute cargo build against the Rust sources so untouched
// rebuilds no-op. Source paths are enumerated rather than `verdigris/**` so
// the (un-gitignored-by-Glob) verdigris/target/ build dir doesn't count as
// input and force a perpetual rebuild.
const VERDIGRIS_LIB =
  process.platform === 'win32' ? 'verdigris.dll' : 'libverdigris.so';
const VERDIGRIS_RUST_TARGET =
  process.platform === 'win32'
    ? 'i686-pc-windows-msvc'
    : 'i686-unknown-linux-gnu';
const VERDIGRIS_PROVENANCE = `${VERDIGRIS_LIB}.provenance.json`;
// Provenance checking (lib/verdigris_provenance.ts) proves a library was built
// from this checkout's Rust inputs. It needs the Rust build to embed
// VERDIGRIS_SOURCE_HASH (an input hash the build would pass in), which the crates
// do not do yet, so it is opt-in: VERDIGRIS_PROVENANCE_MODE=1. Off, the target behaves as before.
const VERDIGRIS_PROVENANCE_ENFORCED = process.env.VERDIGRIS_PROVENANCE_MODE === '1';
const verdigrisProvenanceMismatch = (): string | null =>
  VERDIGRIS_PROVENANCE_ENFORCED
    ? checkVerdigrisProvenance(process.cwd(), VERDIGRIS_LIB, VERDIGRIS_RUST_TARGET, process.env.RUSTFLAGS || '')
    : null;

// generated DM bindings for verdigris (doc/rewrite/rust_core.md §9).
// `verdigris-bindings` rewrites code/__defines/verdigris/_bindings.dm and
// verdigris/ffi/src/abi.rs from the #[auxmacros::bind] functions. Every DM and
// DLL build runs the check first and fails when either file is stale.
export const VerdigrisBindingsTarget = new Juke.Target({
  executes: () => {
    const written = generateVerdigrisBindings(process.cwd(), false);
    Juke.logger.info(
      written.length ? `verdigris bindings: wrote ${written.join(', ')}` : 'verdigris bindings: up to date',
    );
  },
});

// The bindings check reads every Rust source and every DM file (20-120 s on a loaded machine). It is skipped when nothing it
// reads has changed since it last passed here: the Rust sources and the generated files by content. The DM side only checks that the
// types a component names exist and picks `proc/` or an override: a DM change that alters that is caught by the compile (a second
// `proc/` is an error) and by CI, which always runs the full check. The DM file list used to be in the key too, but an added file can do
// nothing an edit inside a file cannot, and edits were never in it: it only made every master that added a .dm file regenerate the
// same output (7 of the last 14 train batches on 31 October, 19-122 s each, before the gates).
// data/verdigris-bindings-check.json holds the key; FULL_CHECKS=1 forces the full check.
const verdigrisBindingsCheckKey = (): string => {
  const hash = createHash('sha256').update('vg-bindings-check-v2|');
  const rs: string[] = [];
  const walk = (dir: string, keep: (name: string) => boolean, out: string[]) => {
    if (!fs.existsSync(dir)) return;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (entry.name === 'target' || entry.name.startsWith('target-') || entry.name === 'node_modules') continue;
      const full = `${dir}/${entry.name}`;
      if (entry.isDirectory()) walk(full, keep, out);
      else if (keep(entry.name)) out.push(full);
    }
  };
  walk('verdigris', (n) => n.endsWith('.rs') || n === 'Cargo.toml', rs);
  walk('code/__defines/verdigris', (n) => n.endsWith('.dm'), rs);
  for (const file of rs.sort()) {
    hash.update(file);
    hash.update(fs.readFileSync(file));
  }
  return hash.digest('hex');
};
const VERDIGRIS_BINDINGS_CHECK_RECORD = 'data/verdigris-bindings-check.json';
// The shared store of generated bindings by check key (VG_BINDINGS_CACHE, default E:/fluff-cache/vg-bindings; `off` disables it).
// An entry is the generator's output files for that key; a worktree with the same key copies them in instead of regenerating.
const VG_BINDINGS_OUTPUTS = [
  'code/__defines/verdigris/_bindings.dm',
  'code/__defines/verdigris/_bindings_types.dm',
  'code/__defines/verdigris/_component_schemas.dm',
  'verdigris/ffi/src/abi.rs',
];
const sharedBindingsRoot = (): string | null => {
  const env = process.env.VG_BINDINGS_CACHE;
  if (env === 'off') return null;
  if (env) return env;
  return fs.existsSync('E:/fluff-cache') ? 'E:/fluff-cache/vg-bindings' : null;
};
const sharedBindingsDir = (key: string): string | null => {
  const root = sharedBindingsRoot();
  return root ? `${root}/${key.slice(0, 32)}` : null;
};
const restoreSharedBindings = (key: string): boolean => {
  const dir = sharedBindingsDir(key);
  if (!dir || !fs.existsSync(`${dir}/complete`)) return false;
  try {
    for (const rel of VG_BINDINGS_OUTPUTS) {
      const src = `${dir}/${rel.replace(/\//g, '__')}`;
      if (!fs.existsSync(src)) continue; // optional output (component schemas) absent for this key
      const want = fs.readFileSync(src);
      if (fs.existsSync(rel) && fs.readFileSync(rel).equals(want)) continue;
      fs.mkdirSync(rel.slice(0, rel.lastIndexOf('/')), { recursive: true });
      fs.writeFileSync(rel, want);
      Juke.logger.info(`verdigris bindings: restored ${rel} from the shared store`);
    }
    fs.utimesSync(`${dir}/complete`, new Date(), new Date());
    Juke.logger.info(`verdigris bindings: inputs match a shared check (${dir}); not regenerated`);
    return true;
  } catch (e) {
    Juke.logger.warn(`verdigris bindings: shared store entry ${dir} unusable (${e}); regenerating`);
    return false;
  }
};
const storeSharedBindings = (key: string): void => {
  const dir = sharedBindingsDir(key);
  if (!dir) return;
  try {
    const tmp = `${dir}.tmp-${process.pid}`;
    fs.mkdirSync(tmp, { recursive: true });
    for (const rel of VG_BINDINGS_OUTPUTS) if (fs.existsSync(rel)) fs.copyFileSync(rel, `${tmp}/${rel.replace(/\//g, '__')}`);
    fs.writeFileSync(`${tmp}/complete`, new Date().toISOString());
    if (fs.existsSync(dir)) fs.rmSync(tmp, { recursive: true, force: true });
    else fs.renameSync(tmp, dir);
  } catch (e) {
    Juke.logger.warn(`verdigris bindings: could not store the shared entry (${e})`);
  }
};

export const VerdigrisBindingsCheckTarget = new Juke.Target({
  executes: async () => {
    const full = !!process.env.CI || process.env.FULL_CHECKS === '1';
    const key = full ? null : verdigrisBindingsCheckKey();
    if (key) {
      // A fresh worktree takes the main checkout's passing record; it only counts when its key equals ours.
      const seededFrom = seedFromMainCheckout(process.cwd(), VERDIGRIS_BINDINGS_CHECK_RECORD);
      if (seededFrom) Juke.logger.info(`verdigris bindings: seeded the check record from ${seededFrom} (used only if its key matches)`);
      try {
        if (JSON.parse(fs.readFileSync(VERDIGRIS_BINDINGS_CHECK_RECORD, 'utf-8')).key === key) {
          Juke.logger.info('verdigris bindings: inputs unchanged since the last passing check; skipped');
          return;
        }
      } catch {
        // no record yet
      }
      // Shared across worktrees by the same key (28 October: each train worktree regenerated the same bindings, ~49 s on the
      // precheck's and the DreamChecker batch's critical path, at every master that added or removed a .dm file).
      if (restoreSharedBindings(key)) {
        fs.mkdirSync('data', { recursive: true });
        fs.writeFileSync(VERDIGRIS_BINDINGS_CHECK_RECORD, JSON.stringify({ key, checkedAt: new Date().toISOString(), sharedFrom: sharedBindingsDir(key) }));
        return;
      }
    }
    // The bindings are build output, not committed: write whatever is missing or out of date. The generator reads every DM file
    // (minutes on a loaded machine) synchronously; run in this process it blocked Bun's event loop, so the targets beside it (icon-repack:
    // "231 s" for a 10 s repack on 27 October) could not even see their children exit. A child process keeps them running in parallel.
    // VG_BINDINGS_INPROC=1 runs it in this process as before.
    const t0 = Date.now();
    if (process.env.VG_BINDINGS_INPROC === '1') {
      const written = generateVerdigrisBindings(process.cwd(), false);
      if (written.length) Juke.logger.info(`verdigris bindings: wrote ${written.join(', ')}`);
    } else {
      Juke.logger.info('verdigris bindings: inputs changed; regenerating in a child process');
      await Juke.exec(process.execPath, ['tools/build/lib/verdigris_bindings.ts']);
    }
    Juke.logger.info(`verdigris bindings: regenerated in ${((Date.now() - t0) / 1000).toFixed(1)}s`);
    if (key) {
      fs.mkdirSync('data', { recursive: true });
      // The generator writes verdigris/ffi/src/abi.rs, one of the key's own inputs: the key after it ran is the one the next run
      // computes, so it is the one recorded (the key before it ran made the next run regenerate again), and both are shared.
      const after = verdigrisBindingsCheckKey();
      fs.writeFileSync(VERDIGRIS_BINDINGS_CHECK_RECORD, JSON.stringify({ key: after, checkedAt: new Date().toISOString() }));
      storeSharedBindings(key);
      if (after !== key) storeSharedBindings(after);
    }
  },
});

// Shared content-addressed cache of built libraries (lib/verdigris_cache.ts), so a
// fresh worktree copies the DLL instead of compiling the Rust workspace.
const verdigrisAbi = (): string | undefined => {
  try {
    return /#define VERDIGRIS_ABI "([0-9a-f]+)"/.exec(
      fs.readFileSync('code/__defines/verdigris/_bindings.dm', 'utf-8'),
    )?.[1];
  } catch {
    return undefined;
  }
};
let verdigrisPendingStore: { cache: string; key: string; commit: string } | null = null;
// The cargo profile the library in the checkout root was built with. `release` (thin LTO, full debug info) is production, CI, the
// server and benchmarks; `lane` (verdigris/Cargo.toml [profile.lane]: no LTO, line-table debug info, incremental, optimised enough
// for gas simulations in tests) is what test targets load in a lane. A sidecar records the profile so a lane DLL is never taken
// for a production one, and the shared cache keys the profile too.
type VerdigrisProfile = 'release' | 'lane' | 'server';
const VERDIGRIS_PROFILE_STAMP = `${VERDIGRIS_LIB}.profile`;
/** Test targets: `lane` unless CI, enforced provenance or VERDIGRIS_PROFILE=release asks for production. */
const verdigrisTestProfile = (): VerdigrisProfile => {
  const want = process.env.VERDIGRIS_PROFILE;
  if (VERDIGRIS_PROVENANCE_ENFORCED) return 'release';
  if (want === 'release' || want === 'lane') return want;
  return process.env.CI ? 'release' : 'lane';
};
/** The local test server (tools/test_server.sh sets VERDIGRIS_PROFILE=server): `server` (verdigris/Cargo.toml [profile.server]: opt-level 3,
 * no LTO, incremental) so a Rust edit rebuilds in minutes; anything else, and any enforced-provenance or CI build, stays `release`. */
const verdigrisServerProfile = (): VerdigrisProfile =>
  !VERDIGRIS_PROVENANCE_ENFORCED && !process.env.CI && process.env.VERDIGRIS_PROFILE === 'server' ? 'server' : 'release';
const verdigrisBuiltProfile = (): string | null => {
  try {
    return fs.readFileSync(VERDIGRIS_PROFILE_STAMP, 'utf-8').trim();
  } catch {
    return null;
  }
};
// A library with no stamp predates profiles and is a release build.
const verdigrisProfileMismatch = (profile: VerdigrisProfile): boolean =>
  fs.existsSync(VERDIGRIS_LIB) && (verdigrisBuiltProfile() ?? 'release') !== profile;
const verdigrisCacheHit = (profile: VerdigrisProfile): boolean => {
  verdigrisPendingStore = null;
  const cache = verdigrisCacheDir();
  if (!cache) return false;
  const k = verdigrisCacheKey(
    process.cwd(),
    VERDIGRIS_RUST_TARGET,
    process.env.RUSTFLAGS || '',
    VERDIGRIS_PROVENANCE_ENFORCED ? 'provenance' : '',
    profile,
  );
  if ('bypass' in k) {
    Juke.logger.info(`verdigris cache: bypassed (${k.bypass})`);
    return false;
  }
  const sidecars = VERDIGRIS_PROVENANCE_ENFORCED ? [VERDIGRIS_PROVENANCE] : [];
  if (restoreVerdigris(cache, k.key, VERDIGRIS_LIB, sidecars, profile)) {
    const abi = verdigrisAbi();
    const abiOk = !abi || fs.readFileSync(VERDIGRIS_LIB).includes(Buffer.from(abi, 'latin1'));
    if (abiOk && !verdigrisProvenanceMismatch()) {
      fs.writeFileSync(VERDIGRIS_PROFILE_STAMP, `${profile}\n`);
      Juke.logger.info(`verdigris cache: hit ${k.key} ${profile} (${cache})`);
      return true;
    }
    Juke.logger.warn(`verdigris cache: entry ${k.key} fails the ABI/provenance check; dropping it and rebuilding`);
    dropVerdigris(cache, k.key);
    fs.rmSync(VERDIGRIS_LIB, { force: true });
  } else {
    Juke.logger.info(`verdigris cache: miss ${k.key} (${profile}); building and storing`);
  }
  verdigrisPendingStore = { cache, key: k.key, commit: k.commit };
  return false;
};
const storeVerdigrisBuild = (built: string, profile: VerdigrisProfile): void => {
  const pending = verdigrisPendingStore;
  if (!pending) return;
  verdigrisPendingStore = null;
  try {
    const files = [VERDIGRIS_LIB, built.replace(/\.dll$/, '.pdb')];
    if (VERDIGRIS_PROVENANCE_ENFORCED) files.push(VERDIGRIS_PROVENANCE);
    storeVerdigris(pending.cache, pending.key, pending.commit, files, {
      target: VERDIGRIS_RUST_TARGET,
      rustflags: process.env.RUSTFLAGS || '',
      abi: verdigrisAbi() || null,
    }, profile);
    Juke.logger.info(`verdigris cache: stored ${pending.key} (${profile})`);
  } catch (error) {
    Juke.logger.warn(`verdigris cache: store failed: ${error instanceof Error ? error.message : error}`);
  }
};

/** The verdigris library target for a profile chosen when the target runs. */
const makeVerdigrisTarget = (chooseProfile: () => VerdigrisProfile) => new Juke.Target({
  dependsOn: [VerdigrisBindingsCheckTarget],
  onlyWhen: () => {
    const profile = chooseProfile();
    const mismatch = verdigrisProvenanceMismatch();
    // DM-only work (agents in worktrees, CI lint jobs) can reuse a prebuilt
    // library instead of compiling the whole Rust workspace.
    if (process.env.PREBUILT_VERDIGRIS === '1' && fs.existsSync(VERDIGRIS_LIB)) {
      if (mismatch) {
        Juke.logger.error(
          `verdigris: prebuilt ${VERDIGRIS_LIB} is unsafe to reuse: ${mismatch}. `
            + 'Copy its matching provenance sidecar or rebuild in this checkout.',
        );
        throw new Juke.ExitCode(1);
      }
      Juke.logger.info(`verdigris: PREBUILT_VERDIGRIS=1 — using existing ${VERDIGRIS_LIB}`);
      // Warn now (before a long compile); DreamDaemon() refuses to boot on it.
      try {
        checkVerdigrisAbi();
      } catch {
        Juke.logger.warn('verdigris: the prebuilt library does not match this tree; test/bench/server worlds will refuse to boot.');
      }
      return false;
    }
    if (verdigrisCacheHit(profile)) return false;
    const probe = spawnSync('cargo', ['--version'], {
      windowsHide: true,
      stdio: 'ignore',
      shell: true,
    });
    const cargoOk = !probe.error && probe.status === 0;
    if (!cargoOk) {
      if (mismatch && fs.existsSync(VERDIGRIS_LIB)) {
        Juke.logger.error(
          `verdigris: cargo not found and ${VERDIGRIS_LIB} cannot be used: ${mismatch}. `
            + 'Install Rust or copy a matching library and provenance sidecar.',
        );
        throw new Juke.ExitCode(1);
      }
      if (fs.existsSync(VERDIGRIS_LIB)) {
        Juke.logger.info(
          `verdigris: cargo not found — using existing ${VERDIGRIS_LIB}`,
        );
      } else {
        Juke.logger.warn(
          `verdigris: cargo not found and ${VERDIGRIS_LIB} is missing. `
            + 'Atmos/cave-gen FFI will fail at runtime — install rustup '
            + `(see verdigris/README.md) or obtain a prebuilt ${VERDIGRIS_LIB}.`,
        );
      }
      return false;
    }
    if (mismatch) Juke.logger.info(`verdigris: rebuilding ${VERDIGRIS_LIB} because ${mismatch}`);
    return true;
  },
  inputs: [
    'verdigris/Cargo.toml',
    'verdigris/Cargo.lock',
    'verdigris/core/**/Cargo.toml',
    'verdigris/core/**/build.rs',
    'verdigris/core/**/*.rs',
    'verdigris/domains/**/Cargo.toml',
    'verdigris/domains/**/build.rs',
    'verdigris/domains/**/*.rs',
    'verdigris/gen/**/Cargo.toml',
    'verdigris/gen/**/build.rs',
    'verdigris/gen/**/*.rs',
    'verdigris/gen/layout/src/station_layout/*.json',
    'verdigris/ffi/**/Cargo.toml',
    'verdigris/ffi/**/build.rs',
    'verdigris/ffi/**/*.rs',
    'verdigris/verdigris/**/Cargo.toml',
    'verdigris/verdigris/**/build.rs',
    'verdigris/verdigris/**/*.rs',
    'verdigris/tools/**/Cargo.toml',
    'verdigris/tools/**/build.rs',
    'verdigris/tools/**/*.rs',
  ],
  // With provenance enforced, a mismatched file can have a newer mtime than every
  // source (for example a copied DLL), so force Juke to run even when its
  // timestamp check would pass.
  outputs: () =>
    !VERDIGRIS_PROVENANCE_ENFORCED
      ? (verdigrisProfileMismatch(chooseProfile()) ? [] : [VERDIGRIS_LIB])
      : verdigrisProvenanceMismatch()
        ? []
        : [VERDIGRIS_LIB, VERDIGRIS_PROVENANCE],
  executes: async () => {
    const profile = chooseProfile();
    const built = `${process.env.CARGO_TARGET_DIR || 'verdigris/target'}/${VERDIGRIS_RUST_TARGET}/${profile}/${VERDIGRIS_LIB}`;
    if (!VERDIGRIS_PROVENANCE_ENFORCED) {
      await cargoExec(['build', ...(profile === 'release' ? ['--release'] : ['--profile', profile]), '--target', VERDIGRIS_RUST_TARGET], { cwd: 'verdigris' });
      fs.copyFileSync(built, VERDIGRIS_LIB);
      fs.writeFileSync(VERDIGRIS_PROFILE_STAMP, `${profile}\n`);
      storeVerdigrisBuild(built, profile);
      return;
    }
    const rustflags = process.env.RUSTFLAGS || '';
    const cargoOptions = { cwd: 'verdigris' };
    // Restored source files can retain old timestamps while Cargo keeps newer
    // rlibs. Clean local crates when provenance is stale, preserving cached
    // third-party dependencies.
    if (verdigrisProvenanceMismatch()) {
      const localCrates = ['vg-core', 'vg-gas', 'vg-heat', 'vg-layout', 'vg-power', 'vg-ffi', 'auxmacros', 'auxcallback', 'verdigris'];
      await cargoExec(['clean', '--release', '--target', VERDIGRIS_RUST_TARGET, ...localCrates.flatMap((c) => ['-p', c])], cargoOptions);
    }
    await cargoExec(['build', '--release', '--target', VERDIGRIS_RUST_TARGET], cargoOptions);
    try {
      installVerdigrisLibrary(process.cwd(), built, VERDIGRIS_LIB, VERDIGRIS_RUST_TARGET, rustflags);
    } catch (error) {
      if (!(error instanceof Error) || !error.message.includes('lacks generated exports')) throw error;
      // Cargo can report a cached release artifact as fresh after source files
      // are restored across worktrees. Rebuild the FFI crate once from scratch.
      Juke.logger.warn(`verdigris: ${error.message}; rebuilding the FFI crate`);
      await cargoExec(['clean', '-p', 'vg-ffi', '--release', '--target', VERDIGRIS_RUST_TARGET], cargoOptions);
      await cargoExec(['build', '--release', '--target', VERDIGRIS_RUST_TARGET], cargoOptions);
      installVerdigrisLibrary(process.cwd(), built, VERDIGRIS_LIB, VERDIGRIS_RUST_TARGET, rustflags);
    }
    fs.writeFileSync(VERDIGRIS_PROFILE_STAMP, 'release\n');
    storeVerdigrisBuild(built, 'release');
  },
});

/** Production, CI, the server and benchmarks: always the `release` profile. */
export const VerdigrisTarget = makeVerdigrisTarget(() => 'release');
/** Test targets: the `lane` profile by default (verdigrisTestProfile). */
/** The server target: `release` unless VERDIGRIS_PROFILE=server (verdigrisServerProfile). */
export const VerdigrisServerTarget = makeVerdigrisTarget(verdigrisServerProfile);
export const VerdigrisLaneTarget = makeVerdigrisTarget(verdigrisTestProfile);

// the analyze lint engine (tools/analyze, doc: tools/analyze/README.md). One Rust
// binary replaces tools/ci's Python lints and check_grep.sh. Like verdigris it is built when its
// sources are newer than the binary (inputs/outputs dirty-check; the target dir is excluded by
// enumerating sources). `lint`/`analyze` run it; DM-only work that has no cargo can reuse a
// prebuilt binary (ANALYZE_NO_BUILD=1 in tools/ci/analyze.sh does the same for the shell).
const ANALYZE_DIR = process.env.CARGO_TARGET_DIR
  ? `${process.env.CARGO_TARGET_DIR}`
  : 'tools/analyze/target';
// Cargo profile for the analyzer: `release` (CI, the push gate; ANALYZE_BUILD_PROFILE=release) or `dev-fast`
// (local default: incremental, no LTO; an edit under tools/analyze/src rebuilds in about 10 s, not 2 minutes).
const ANALYZE_PROFILE = process.env.ANALYZE_BUILD_PROFILE || (process.env.CI ? 'release' : 'dev-fast');
const analyzeCargoArgs = (): string[] => ['build', '--profile', ANALYZE_PROFILE, '--manifest-path', 'tools/analyze/Cargo.toml'];
const ANALYZE_BIN = `${ANALYZE_DIR}/${ANALYZE_PROFILE}/${process.platform === 'win32' ? 'analyze.exe' : 'analyze'}`;

// The analyze binary is cached by content outside the worktrees (ANALYZE_BIN_CACHE, default
// E:/fluff-cache/analyze-bin on Windows, else ~/.cache/fluff/analyze-bin; `off` disables it), keyed by a
// hash of the engine's sources, so a fresh worktree copies the binary instead of a 2 minute cargo
// build. `<bin>.key` records which sources the binary in the target dir was built from.
const analyzeCacheDir = (): string | null => {
  // ANALYZE_CACHE once named this cache too, but the analyzer reads it as its lint-cache directory: set to the binary cache it filled
  // that directory with lint files. It is the analyzer's alone now.
  const env = process.env.ANALYZE_BIN_CACHE;
  if (process.env.ANALYZE_CACHE && /analyze-bin/.test(process.env.ANALYZE_CACHE)) {
    Juke.logger.warn("ANALYZE_CACHE points at the binary cache; it moves the analyzer's lint cache. Use ANALYZE_BIN_CACHE for binaries.");
  }
  if (env === 'off' || env === '0') return null;
  if (env) return path.resolve(env);
  if (process.platform === 'win32' && fs.existsSync('E:/')) return 'E:/fluff-cache/analyze-bin';
  return path.join(os.homedir(), '.cache', 'fluff', 'analyze-bin');
};
// A cargo target dir shared by several worktrees (ANALYZE_TARGET=<dir>) is OFF by default, and must stay off. Cargo names a path
// package's artifacts and fingerprints by its path relative to the workspace, not by where the checkout is, so every worktree
// builds into the same files, and it judges "fresh" by file mtime: a worktree whose sources are older than the artifact another
// worktree just built (a different branch, a merge) links THAT worktree's library, fails to compile ("cannot find a module in
// analyze_core") or, worse, builds and caches a binary from someone else's sources under this worktree's source key. Each worktree
// builds in its own tools/analyze/target; the compiled dependencies are shared through sccache, and finished binaries through
// the content-addressed cache below.
const analyzeSharedTargetDir = (): string | null => {
  const env = process.env.ANALYZE_TARGET;
  if (!env || env === 'off' || env === '0') return null;
  return path.resolve(env);
};
const analyzeWalk = (dir: string): string[] => {
  const out: string[] = [];
  let entries: fs.Dirent[] = [];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const entry of entries) {
    const full = `${dir}/${entry.name}`;
    if (entry.isDirectory()) out.push(...analyzeWalk(full));
    else out.push(full);
  }
  return out;
};
const analyzeSourceKey = (): string => {
  const hash = createHash('sha256').update(`analyze-v2|${ANALYZE_PROFILE}|${process.platform}|${process.arch}|`);
  const files = [
    'tools/analyze/Cargo.toml',
    'tools/analyze/Cargo.lock',
    'tools/analyze/build.rs',
    // Every file under src/ (not only .rs) and fixtures/ (include_str! embeds them), so no source change can reuse a stale binary.
    ...analyzeWalk('tools/analyze/src'),
    ...analyzeWalk('tools/analyze/fixtures'),
    // The vendored parser (tools/analyze/vendor) is compiled into the binary too.
    ...analyzeWalk('tools/analyze/vendor'),
  ]
    .map((f) => f.replace(/\\/g, '/'))
    .sort();
  for (const file of files) {
    hash.update(file);
    hash.update('|');
    try {
      // CRLF and LF checkouts of the same source share a binary.
      hash.update(fs.readFileSync(file, 'utf-8').replace(/\r\n/g, '\n'));
    } catch {
      hash.update('<missing>');
    }
    hash.update('|');
  }
  return hash.digest('hex').slice(0, 32);
};
let analyzePendingKey: string | null = null;

// One program: the analysis engine is linked into the native compiler, and the analyze binary is that compiler under the name
// `analyze` (it runs `dmbc analyze`, which the compiler's resident daemon serves; tools/dmb/crates/dmbc/src/daemon/analysis.rs).
// ANALYZE_STANDALONE=1 builds the separate tools/analyze binary instead (a lint author's 10 s incremental loop; the gates and CI
// use the compiler).
const analyzeStandalone = (): boolean => process.env.ANALYZE_STANDALONE === '1';

/** Points ANALYZE_BIN at the compiler: a hard link (a copy where links fail) plus `<bin>.target` naming the compiler itself. */
// Another checkout task can repoint the shared analyze.exe while this
// build waits. Keep generation, its cache key and the compiler on one image.
let generationCompiler: string | undefined;
function linkAnalyzeToCompiler(): void {
  // The compiler this build runs: DMBC_BIN, else NATIVE_COMPILER (named on purpose: the prewarm of a candidate compiler sets it to the
  // candidate, which was built from this very tree), else the published one.
  const named = process.env.NATIVE_COMPILER;
  const chosen = dmbcBinOverride() || (named && (path.isAbsolute(named) || /[\\/]/.test(named)) ? path.resolve(named) : undefined);
  // A checkout whose committed analyzer changes the published compiler lacks would lint with the published analyzer, not its own: refuse
  // loudly (a private build covers uncommitted changes; a named compiler is chosen on purpose). The prewarm of a new compiler used to fail
  // here: `current` is still the old compiler while the tree already has the new analyzer, so the warm-up exited 1 and the first real
  // compile on the new compiler was cold.
  if (!chosen && !privateCompilerBuild()) {
    const missing = analyzerChangesMissingFromCurrent(process.cwd());
    if (missing.length) {
      Juke.logger.error(
        `analyze: this checkout's analyzer differs from the published compiler's (${missing.length} file(s): ${missing.slice(0, 3).join(', ')}${missing.length > 3 ? ', ...' : ''}); ` +
          'the lints would run the published analyzer, not this tree\'s. Run with ANALYZE_STANDALONE=1 (builds this tree\'s tools/analyze) until the change is on master and published.',
      );
      throw new Juke.ExitCode(1);
    }
  }
  const compiler = path.resolve(chosen || sharedDmbcExe('dmbc'));
  generationCompiler = compiler;
  if (!fs.existsSync(compiler)) {
    Juke.logger.warn(`analyze: the compiler ${compiler} is missing; the lint engine cannot run`);
    return;
  }
  const stat = fs.statSync(compiler);
  const key = `compiler|${compiler}|${stat.size}|${stat.mtimeMs}`;
  const keyFile = `${ANALYZE_BIN}.key`;
  if (fs.existsSync(ANALYZE_BIN) && fs.existsSync(keyFile) && fs.readFileSync(keyFile, 'utf-8').trim() === key) return;
  fs.mkdirSync(path.dirname(ANALYZE_BIN), { recursive: true });
  const tmp = `${ANALYZE_BIN}.${process.pid}.tmp`;
  try {
    fs.linkSync(compiler, tmp);
  } catch {
    fs.copyFileSync(compiler, tmp);
  }
  try {
    try {
      fs.renameSync(tmp, ANALYZE_BIN);
    } catch (error) {
      // The current file can be another link of a compiler image a daemon still runs. Windows
      // refuses to replace a running image through any of its links, but lets it be renamed:
      // move it aside and put the new one in its place. Earlier leftovers go when nothing runs them.
      const dir = path.dirname(ANALYZE_BIN);
      for (const name of fs.readdirSync(dir)) {
        if (/^analyze\.exe\.replaced-\d+-\d+$/.test(name)) {
          try {
            fs.rmSync(path.join(dir, name), { force: true });
          } catch {
            // still running
          }
        }
      }
      fs.renameSync(ANALYZE_BIN, `${ANALYZE_BIN}.replaced-${process.pid}-${Date.now()}`);
      fs.renameSync(tmp, ANALYZE_BIN);
      Juke.logger.info(`analyze: ${ANALYZE_BIN} was in use; moved it aside`);
    }
  } catch (error) {
    fs.rmSync(tmp, { force: true });
    throw new Error(`analyze: could not replace ${ANALYZE_BIN} (still running?): ${error instanceof Error ? error.message : error}`);
  }
  fs.writeFileSync(`${ANALYZE_BIN}.target`, compiler);
  fs.writeFileSync(keyFile, key);
  Juke.logger.info(`analyze: runs the compiler ${compiler} (dmbc analyze)`);
}

export const AnalyzeBuildTarget = new Juke.Target({
  dependsOn: () => (analyzeStandalone() ? [] : [DmbcTarget]),
  onlyWhen: () => {
    if (!analyzeStandalone()) {
      linkAnalyzeToCompiler();
      return false;
    }
    fs.rmSync(`${ANALYZE_BIN}.target`, { force: true });
    const key = analyzeSourceKey();
    analyzePendingKey = key;
    const keyFile = `${ANALYZE_BIN}.key`;
    const current = fs.existsSync(ANALYZE_BIN) && fs.existsSync(keyFile) ? fs.readFileSync(keyFile, 'utf-8').trim() : null;
    if (current === key) return false;
    const cache = analyzeCacheDir();
    const cached = cache ? `${cache}/${key}/${path.basename(ANALYZE_BIN)}` : null;
    if (cached && fs.existsSync(cached)) {
      fs.mkdirSync(path.dirname(ANALYZE_BIN), { recursive: true });
      // The existing executable can be a hard link to the running compiler.
      // Replace the directory entry without writing through that link.
      const tmp = `${ANALYZE_BIN}.${process.pid}.tmp`;
      try {
        fs.copyFileSync(cached, tmp);
        fs.renameSync(tmp, ANALYZE_BIN);
      } finally {
        fs.rmSync(tmp, { force: true });
      }
      fs.writeFileSync(keyFile, key);
      Juke.logger.info(`analyze cache: hit ${key} (${cache})`);
      return false;
    }
    const probe = spawnSync('cargo', ['--version'], { windowsHide: true, stdio: 'ignore', shell: true });
    const cargoOk = !probe.error && probe.status === 0;
    if (!cargoOk) {
      if (!fs.existsSync(ANALYZE_BIN)) {
        Juke.logger.warn(`analyze: cargo not found and ${ANALYZE_BIN} is missing; the lint engine cannot run. Install rustup (see verdigris/README.md).`);
      }
      return false;
    }
    if (cache) Juke.logger.info(`analyze cache: miss ${key}; building and storing`);
    return true;
  },
  executes: async () => {
    // Build into one shared target dir (cargo's own lock serialises concurrent worktrees and
    // different sources rebuild incrementally), then copy the binary to this worktree's path.
    const shared = analyzeSharedTargetDir();
    if (shared) {
      fs.mkdirSync(shared, { recursive: true });
      Juke.logger.info(`analyze: building in shared target ${shared} (waits on cargo's lock if another build is running)`);
      const cargoEnv = { ...process.env, CARGO_TARGET_DIR: path.resolve(shared) };
      await cargoExec(analyzeCargoArgs(), { env: cargoEnv });
      const built = path.join(path.resolve(shared), ANALYZE_PROFILE, path.basename(ANALYZE_BIN));
      fs.mkdirSync(path.dirname(ANALYZE_BIN), { recursive: true });
      const tmpBin = `${ANALYZE_BIN}.${process.pid}.tmp`;
      fs.copyFileSync(built, tmpBin);
      fs.renameSync(tmpBin, ANALYZE_BIN);
    } else {
      await cargoExec(analyzeCargoArgs());
    }
    const key = analyzePendingKey;
    if (!key) return;
    fs.writeFileSync(`${ANALYZE_BIN}.key`, key);
    const cache = analyzeCacheDir();
    if (!cache) return;
    try {
      const dir = `${cache}/${key}`;
      fs.mkdirSync(dir, { recursive: true });
      // Copy then rename, so a concurrent reader never sees a half-written binary.
      const tmp = `${dir}/.${process.pid}.tmp`;
      fs.copyFileSync(ANALYZE_BIN, tmp);
      fs.renameSync(tmp, `${dir}/${path.basename(ANALYZE_BIN)}`);
      Juke.logger.info(`analyze cache: stored ${key}`);
    } catch (error) {
      Juke.logger.warn(`analyze cache: store failed: ${error instanceof Error ? error.message : error}`);
    }
  },
});

// The generated DM and TypeScript (`analyze gen`: code/engine/_generated/*.dm, code/_generated/reads.dm,
// tgui/packages/tgui/interfaces/generated/*.d.ts) are not committed; every target that compiles or
// lints DM runs this first. `analyze gen` rewrites only the files whose text changed (so an unchanged
// tree keeps its mtimes and the .dmb caches hold) and caches its parse per file in data/analyze-cache:
// about 3 s warm, 18 s cold. It fails on a generator diagnostic (a bad declaration) or a generated
// file missing from fluffstation.dme. SKIP_GEN=1 skips it (the files must already exist); with no analyze binary the step fails unless ALLOW_STALE_GEN=1.
// fluffstation.dme is generated (from the .dm files on disk and the ordering spec tools/build/dme_spec.txt): every target that compiles
// or lints DM writes it first, so adding, moving or deleting a file never needs a hand edit of the manifest. The file stays committed
// (DreamMaker, DreamChecker and CI read it); `gen_dme.py --check` (tools/ci/check_ratchets.sh) fails when the committed one is stale.
// DME_GEN=0 leaves the manifest alone (tools/ci/dme_order_equiv.sh compiles a reference order with it).
// The build runs the compiler's native generator (`dmbc steps manifest`, tools/dmb/crates/dm-buildsteps): the manifest, the test
// tree's include lists and the mapping manifest in one process, byte for byte what tools/build/gen_dme.py, gen_test_includes.py and
// gen_mapping_dme.py write (tools/build/native_steps_parity.py proves it). It keeps each file's facts by stat, so an edit costs a
// directory walk and a read of the edited file (about 0.2 s); there is no separate skip key. It runs in two calls, `steps dme`
// (fluffstation.dme and the test lists) then `steps mapping`, so `analyze gen` can start once the manifest is final (see GenTarget).
/** The compiler executable that runs the build steps (`dmbc steps ...`). */
// Manifest steps and generation must use the same pinned tool as compilation.
const stepsExe = (): string => {
  const named = process.env.NATIVE_COMPILER;
  return path.resolve(dmbcBinOverride() || (named && path.isAbsolute(named) ? named : sharedDmbcExe('dmbc')));
};
const runSteps = async (label: string, args: string[], env?: NodeJS.ProcessEnv): Promise<{ status: number | null; out: string }> => {
  const exe = stepsExe();
  if (!fs.existsSync(exe)) {
    Juke.logger.error(`${label}: the compiler ${exe} is missing; the build steps run inside it (build the dmbc target)`);
    throw new Juke.ExitCode(1);
  }
  const result = await runCaptured(exe, ['steps', ...args], { drainMs: 50, ...(env ? { env: { ...process.env, ...env } } : {}) });
  if (result.error) {
    Juke.logger.error(`${label}: could not run ${exe} steps: ${result.error.message}`);
    throw new Juke.ExitCode(1);
  }
  // A compiler built before `dmbc steps` existed (an old DMBC_BIN) answers with its command-line usage.
  if (result.status !== 0 && /expected analyze, compile/.test(result.out)) {
    Juke.logger.error(`${label}: ${exe} predates \`dmbc steps\`; rebuild it from this tree (build.sh dmbc) or unset DMBC_BIN`);
    throw new Juke.ExitCode(1);
  }
  return result;
};
/** The manifest generation (`steps dme`, then `steps mapping`), once per build process: DmeTarget and GenTarget share it, so
 * `analyze gen` can run beside the mapping generator (GenTarget). `manifestSettled` resolves once fluffstation.dme is final for this
 * build (`steps dme` has finished, or the generation was skipped or failed); only that step writes it. `force` runs the generation
 * again (after `analyze gen` rewrote generated files the mapping step reads). */
let dmeGeneration: Promise<boolean> | null = null;
let manifestSettled: Promise<boolean> = Promise.resolve(true);
const generateDme = (force = false): Promise<boolean> => {
  if (dmeGeneration && !force) return dmeGeneration;
  let settle: (ready: boolean) => void = () => {};
  manifestSettled = new Promise<boolean>((resolve) => {
    settle = resolve;
  });
  const previous = dmeGeneration ? dmeGeneration.catch(() => false) : Promise.resolve(false);
  dmeGeneration = previous.then(() => runDmeGeneration(force, () => settle(true))).then(
    (ran) => { settle(true); return ran; },
    (error) => { settle(false); throw error; },
  );
  return dmeGeneration;
};
/** Resolves true when the generation ran, false when skipped. Calls `settled` once fluffstation.dme will not change again. */
async function runDmeGeneration(_force: boolean, settled: () => void = () => {}): Promise<boolean> {
  if (process.env.DME_GEN === '0') {
    Juke.logger.warn(`dme: DME_GEN=0, not regenerating ${DME_NAME}.dme`);
    return false;
  }
  const t0 = Date.now();
  const report = (what: string, result: { status: number | null; out: string }): void => {
    const out = result.out.trim();
    if (result.status !== 0) {
      if (out) console.log(out);
      Juke.logger.error(`dme: ${what} failed; fix tools/build/dme_spec.txt (or the include it names)`);
      throw new Juke.ExitCode(1);
    }
    if (out) Juke.logger.info(out);
  };
  report('generating fluffstation.dme', await runSteps('dme', ['dme']));
  settled(); // the mapping step reads fluffstation.dme and writes only the mapping manifest and its stubs
  // fluffstation.mapping.dme is fluffstation.dme plus the variant stubs: regenerate it with the manifest so the two never drift.
  report('generating fluffstation.mapping.dme', await runSteps('dme', ['mapping']));
  Juke.logger.info(`dme: generated in ${((Date.now() - t0) / 1000).toFixed(2)} s`);
  return true;
}
export const DmeTarget = new Juke.Target({
  dependsOn: () => (analyzeStandalone() ? [] : [DmbcTarget]),
  executes: async () => {
    await generateDme();
  },
});

// `analyze gen` reads the gitignored `_bindings.dm` (the reads generator follows calls into the vg_* binds: without it
// `rust_push(nameof(vg_entity))` is missing from three generated reads), so it runs after the bindings are current, never beside them.
//
// It runs BESIDE the mapping half of the manifest generation (generateDme), not after all of it: on an edit build the two took
// 3-4 s and 5 s back to back (2026-11-28). What each reads of the other, and how the result stays what the serial order gave:
// - `analyze gen` reads fluffstation.dme (a generated file the manifest lacks is an error) and keys its skip record on it, so it
//   starts only once the manifest is final (`manifestSettled`: gen_dme.py done). Starting it beside gen_dme.py too and redoing it
//   when the manifest changed cost an added or deleted file a second whole analyze gen (62 s against 41 s serial, 2026-11-28).
//   The manifest's bytes are still compared before and after; a difference (nothing else writes it) runs analyze gen again, and
//   the record is written only after that check.
// - gen_mapping_dme.py reads the generated DM (its declared types). If `analyze gen` rewrote a file while the generators ran, the
//   generation runs again (forced) once gen is done, so the mapping manifest never reads a half-written or older generated file.
//   gen_dme.py follows no generated file's includes (they are `file` lines) and gen_test_includes.py scans only code/tests.
const GEN_RECORD = 'data/analyze-gen.json';
// A different compiler can regenerate this checkout while the current build
// queues for its manifest slot. Acquire in slot -> generator order everywhere.
let refreshGeneration: ((drain: () => Promise<void>) => Promise<void>) | undefined;
async function withCurrentGeneration<T>(compile: () => Promise<T>): Promise<T> {
  if (!refreshGeneration) return compile();
  const refresh = refreshGeneration;
  return withGenerationReader(GEN_RECORD, () => Juke.logger.info('compile: waiting for checkout generation'), refresh, compile);
}
const manifestBytes = (): string => {
  try {
    return createHash('sha256').update(fs.readFileSync(`${DME_NAME}.dme`)).digest('hex');
  } catch {
    return 'missing';
  }
};
export const GenTarget = new Juke.Target({
  dependsOn: [AnalyzeBuildTarget, VerdigrisBindingsCheckTarget],
  executes: async () => {
    const dme = generateDme();
    dme.catch(() => undefined); // awaited on every path below; this only keeps an early throw here from leaving it unhandled
    if (process.env.SKIP_GEN === '1') {
      Juke.logger.warn('gen: SKIP_GEN=1, not regenerating code/engine/_generated');
      await dme;
      return;
    }
    const generator = generationCompiler ?? ANALYZE_BIN;
    if (!fs.existsSync(generator)) {
      // The generated reads and declarations on disk may come from another branch: compiling them would build a world whose
      // generated code disagrees with its source, and that shows up only as odd runtime behaviour. So this is an error unless
      // the caller opts in by name.
      const onDisk = fs.existsSync('code/engine/_generated/declare.dm');
      await dme;
      if (onDisk && process.env.ALLOW_STALE_GEN === '1') {
        Juke.logger.warn(`gen: no analyze binary (${ANALYZE_BIN}); ALLOW_STALE_GEN=1, compiling the generated files already on disk, which may be stale`);
        return;
      }
      Juke.logger.error(
        onDisk
          ? `gen: no analyze binary (${ANALYZE_BIN}), so code/engine/_generated cannot be regenerated and the copy on disk may be stale. Install cargo (the analyze-build target builds it), or set ALLOW_STALE_GEN=1 to compile the files on disk anyway.`
          : 'gen: the generated DM is missing and the analyze engine cannot be built (install cargo, see verdigris/README.md)',
      );
      throw new Juke.ExitCode(1);
    }
    const started = Date.now();
    if (!(await manifestSettled)) throw new Juke.ExitCode(1);
    await withGenerationCheck(GEN_RECORD, () => Juke.logger.info('gen: waiting for generation in this checkout before rechecking inputs'), async (drain) => {
      const waited = Date.now() - started;
      if (waited >= 500) Juke.logger.info(`gen: manifest and checkout wait ${(waited / 1000).toFixed(1)} s`);
      // Skipped when nothing `analyze gen` reads or writes changed since it last passed here (lib/tree_key.ts): the DM trees (the
      // generated output and _bindings.dm are ignored files there, keyed by stat), the manifest, the lint scopes, the analyzer's
      // sources and binary, and the TypeScript it writes. FULL_CHECKS / CI always run it.
      const useCache = !process.env.FULL_CHECKS && !process.env.CI;
      const genPaths = ['code', 'interface', 'maps', `${DME_NAME}.dme`, 'tools/ci/lint_scopes.toml', 'tools/analyze/src', 'tools/analyze/Cargo.toml', 'tgui/packages/tgui/interfaces/generated'];
      // Generated outputs legitimately change during the run. Keep a separate source key
      // so a save during generation cannot certify old output under the newer source.
      const sourcePaths = [...genPaths, ':(exclude)code/engine/_generated', ':(exclude)code/_generated', ':(exclude)tgui/packages/tgui/interfaces/generated'];
      const sourceKey = () => gitTreeKey(process.cwd(), 'analyze-gen-inputs', sourcePaths, [generator]);
      const currentKey = () => gitTreeKey(process.cwd(), 'analyze-gen-v2', genPaths, [generator]);
      let approved: string | null = null;
      const generate = async () => {
        const passStart = Date.now();
        type GenRun = { skipped: true } | { skipped: false; ok: boolean; source: string | null };
        let attempts = 0;
        let rewrites = 0;
        const runOnce = async (): Promise<GenRun> => {
          if (useCache && !attempts) {
            const key = await currentKey();
            if (key && readKeyRecord(GEN_RECORD) === key) {
              approved = key;
              Juke.logger.info(`gen: inputs unchanged since the last run (key ${key.slice(0, 12)}, ${Date.now() - passStart} ms); skipped`);
              return { skipped: true };
            }
          }
          // Awaited, not spawnSync: a synchronous spawn blocked Bun's event loop for the whole run, stalling every target beside it.
          const command = generationCompiler ? ['analyze', 'gen'] : ['gen'];
          // The gate blocks new admissions, while existing readers pin the
          // generated files. Prove those outputs in place before draining.
          // A stale check cannot authorize a build or write a generation.
          if (useCache && generationCompiler && fs.existsSync(GEN_RECORD + '.readers')
              && fs.readdirSync(GEN_RECORD + '.readers').some(name => /^\d+-\d+$/.test(name))) {
            const source = await sourceKey();
            if (source) {
              const checked = await runCaptured(generator, [...command, '--check']);
              if (checked.status === 0 && !checked.error) {
                Juke.logger.info('gen: generated outputs verified alongside active readers');
                return { skipped: false, ok: true, source };
              }
            }
          }
          const waiting = Date.now();
          await drain();
          if (Date.now() - waiting >= 500) Juke.logger.info(`gen: reader drain ${((Date.now() - waiting) / 1000).toFixed(1)} s`);
          const source = await sourceKey();
          const attempt = ++attempts;
          const t0 = Date.now();
          const result = await runCaptured(generator, command);
          const lines = result.out.split(/\r?\n/).filter((l) => l && !l.startsWith('fresh '));
          const written = lines.filter((l) => l.startsWith('wrote '));
          rewrites += written.length;
          Juke.logger.info(`gen: attempt ${attempt} exited ${result.status} in ${((Date.now() - t0) / 1000).toFixed(1)} s (${written.length} writes)`);
          for (const line of lines) if (result.status !== 0 || !line.startsWith('wrote ')) console.log(line);
          if (result.error) console.error(result.error);
          return { skipped: false, ok: !result.error && result.status === 0, source };
        };
        // A generation that raced an editor save cannot authorize a subsequent
        // compile. Re-run the complete manifest -> declarations -> mapping chain
        // under the same checkout lock, including after a failed stale pass.
        for (let round = 0; ; round++) {
          if (round === 3) {
            Juke.logger.error('gen: source or manifest changed on three consecutive passes. No generation published.');
            throw new Juke.ExitCode(1);
          }
          if (round) await generateDme(true);
          const before = manifestBytes();
          const priorWrites = rewrites;
          const run = await runOnce();
          const dmeRan = await dme;
          if (manifestBytes() !== before) {
            Juke.logger.info('gen: manifest changed during generation, retrying');
            continue;
          }
          if (run.skipped) return;
          if (rewrites !== priorWrites && dmeRan) {
            await generateDme(true);
            if (manifestBytes() !== before) continue;
          }
          if (run.source) {
            const after = run.ok ? await currentKey() : null;
            if (run.source !== await sourceKey()) {
              Juke.logger.info('gen: source changed during generation, retrying from the new revision');
              continue;
            }
            approved = after;
            if (after && useCache) writeKeyRecord(GEN_RECORD, after);
          }
          if (!run.ok) {
            Juke.logger.error('gen: `analyze gen` failed (see the diagnostics above)');
            throw new Juke.ExitCode(1);
          }
          break;
        }
        Juke.logger.info(`gen: ${rewrites} generated file write(s) in ${((Date.now() - passStart) / 1000).toFixed(1)} s`);
      };
      await generate();
      refreshGeneration = async (drainReaders) => {
        if (approved && approved === await currentKey()) return;
        await drainReaders();
        Juke.logger.info('gen: checkout changed before compiler admission, regenerating under lock');
        await generateDme(true);
        await generate();
      };
    });
  },
});

// `tools/build/build.sh analyze` runs every engine lint (what tools/ci/check_ratchets.sh and
// tools/ci/check_grep.sh wrap); extra arguments go to `analyze check` (e.g. --lint scheduler).
// Only compiled Rust harnesses are cached; every gate runs every harness again (tools/build/lib/analyze_test_cache.md).
export const AnalyzeTestTarget = new Juke.Target({
  executes: async ({ args }) => {
    await runAnalyzeTests({
      root: process.cwd(),
      testArgs: args || [],
      // Without sccache: through it the test build linked rlibs of the vendored dreammaker crates as staticlibs (E0462, E0786).
      env: { CARGO_BUILD_RUSTC_WRAPPER: '', RUSTC_WRAPPER: '' },
      buildSlot: (action) => withSlot('cargo', 'analyze tests compile', action, (message) => Juke.logger.info(message)),
      log: (message) => Juke.logger.info(message),
    });
  },
});

export const AnalyzeTarget = new Juke.Target({
  dependsOn: [GenTarget], // some lints read the generated DM (sem/reads)
  executes: async ({ args }) => {
    if (!fs.existsSync(ANALYZE_BIN)) {
      Juke.logger.warn('analyze: no binary, skipping the engine lints');
      return;
    }
    await Juke.exec(ANALYZE_BIN, ['check', ...(args || [])]);
  },
});

// A fresh worktree copies the compiler from the shared content-addressed cache (lib/dmbc_cache.ts) instead of
// running cargo; a build with inputs that differ from HEAD bypasses it and stores nothing.
let dmbcPendingStore: { cache: string; key: string; commit: string } | null = null;
// A candidate compiler staged by a cache hit, to be warmed and promoted by the target's executes.
let dmbcStaged: { id: string; plan: Extract<PrewarmDecision, { variant: unknown }> } | null = null;
// Everyone runs `current`, the latest compiler, resolved per compile. A checkout therefore builds the compiler only when its tree is
// ahead of `current` (the commit that set it is an ancestor of HEAD) and the shared cache has no entry for its sources; a checkout
// behind or equal to `current` has nothing to do. A checkout whose compiler sources are dirty builds privately (see below).
const dmbcCacheHit = (): boolean => {
  dmbcPendingStore = null;
  dmbcStaged = null;
  if (privateCompilerBuild()) return false;
  const cache = dmbcCacheDir();
  if (!cache) return false;
  const k = dmbcCacheKeyOnce(process.cwd());
  if ('bypass' in k) {
    Juke.logger.info(`dmbc cache: bypassed (${k.bypass})`);
    return false;
  }
  if (currentIsCommit(k.commit) || !mayAdvanceCurrent(process.cwd(), k.commit)) {
    Juke.logger.info('dmbc: this tree is not ahead of the current compiler; using it');
    return true;
  }
  try {
    const dir = cachedDmbcDir(cache, k.key);
    if (dir) {
      Juke.logger.info(`dmbc cache: hit ${k.key} (${cache})`);
      const binDir = sharedDmbcBinDir();
      const forTree = { root: process.cwd(), commit: k.commit };
      const plan = planPrewarm(binDir);
      if (!('skipped' in plan)) {
        // Stage it as a candidate and warm it first (the target's `executes` does that, then promotes it to current).
        const id = stageDmbcVersion(dir, binDir, forTree);
        if (id) {
          dmbcStaged = { id, plan };
          return false;
        }
        plan.release();
      } else {
        Juke.logger.info(`dmbc prewarm skipped: ${plan.skipped}`);
      }
      publishDmbcVersion(dir, binDir, forTree);
      pruneDmbcVersions();
      return true;
    }
  } catch (error) {
    Juke.logger.warn(`dmbc cache: restore failed (${error instanceof Error ? error.message : error}); building`);
  }
  Juke.logger.info(`dmbc cache: miss ${k.key}; building and storing`);
  dmbcPendingStore = { cache, key: k.key, commit: k.commit };
  return false;
};
const storeDmbcBuild = (): void => {
  const pending = dmbcPendingStore;
  if (!pending) return;
  dmbcPendingStore = null;
  try {
    const built = `${sharedDmbcBuildTarget()}/${publishedDmbcProfile()}`;
    storeDmbc(pending.cache, pending.key, pending.commit, `${built}/dmbc${process.platform === 'win32' ? '.exe' : ''}`, `${built}/dmbd${process.platform === 'win32' ? '.exe' : ''}`);
    Juke.logger.info(`dmbc cache: stored ${pending.key}`);
  } catch (error) {
    Juke.logger.warn(`dmbc cache: store failed: ${error instanceof Error ? error.message : error}`);
  }
};
/** The publish lock (dmb-bin/publish.lock, beside the pointers it guards): one publish build at a time rewrites the publish sources,
 * builds, stages and promotes. A held lock whose process is gone is broken by the next taker. */
const takeDmbcPublishLock = async (): Promise<DirLock> => {
  const lock = `${sharedDmbcBinDir()}/publish.lock`;
  fs.mkdirSync(path.dirname(lock), { recursive: true });
  let said = false;
  for (;;) {
    const held = tryDirLock(lock, 6 * 3600_000);
    if (held) return held;
    if (!said) {
      Juke.logger.info(`dmbc: waiting for the publish lock ${lock} (another checkout is publishing the compiler)`);
      said = true;
    }
    await new Promise((resolve) => setTimeout(resolve, 2000));
  }
};
export const DmbcTarget = new Juke.Target({
  // An explicit compiler is never rebuilt here; a shared-cache hit needs no cargo.
  onlyWhen: () => !process.env.NATIVE_COMPILER && !dmbcBinOverride() && !dmbcCacheHit(),
  // No inputs/outputs: `dmbcCacheHit` already decides by the content key of the sources. The shared `current` pointer is rewritten
  // by every checkout's publish (same id), so an mtime comparison against it skipped the build of a newer compiler ("up to date")
  // and master's compiler changes were never published. Cargo is incremental, so a dirty tree's private build is cheap.
  executes: async () => {
    if (dmbcStaged) {
      const staged = dmbcStaged;
      dmbcStaged = null;
      const binDir = sharedDmbcBinDir();
      await warmAndPromote(staged.plan, binDir, staged.id, (variant) => runPrewarmBuild(process.cwd(), binDir, staged.id, variant), (message) => Juke.logger.info(message));
      pruneDmbcVersions();
      return;
    }
    // Cargo builds in a private target and the result is published as an immutable version (lib/dmbc_cache.ts publishDmbcVersion):
    // a compile that is running keeps the version it started with. Sweep the aside copies the old in-place publication left.
    const binDir = sharedDmbcBinDir();
    for (const entry of fs.existsSync(binDir) ? fs.readdirSync(binDir) : []) {
      if (!entry.includes('.old-')) continue;
      try {
        fs.rmSync(`${binDir}/${entry}`);
      } catch {
        // still running under a daemon; try again on the next build
      }
    }
    // One cargo build at a time machine-wide; the slot script queues and reclaims crashed holders.
    const slots = 'tools/machine_slots.sh';
    // Compiler development (uncommitted compiler sources, or DMBC_PROFILE asking for a profile `current` is not) builds this checkout's
    // tree into a private target and publishes nothing. The published compiler is built from the one publish source tree (HEAD's compiler
    // sources copied into dmbc_publish_source.ts's mirror, a changed file rewritten and nothing else touched) into the one shared target,
    // with the published profile (dev-fast; release in CI): a one-line edit recompiles what that file reaches, incrementally, whichever
    // worktree publishes. The publish lock keeps two publishers from rewriting the mirror under each other's build.
    const privateBuild = privateCompilerBuild();
    const profile = privateBuild ? privateDmbcProfile() : publishedDmbcProfile();
    const flight = privateBuild
      ? await compilerFlight(devCompilerDir(), profile, path.join(devCompilerDir(), profile, process.platform === 'win32' ? 'dmbc.exe' : 'dmbc'), () => compilerRevision(process.cwd(), profile))
      : null;
    const publishLock = privateBuild ? null : await takeDmbcPublishLock();
    try {
      if (flight?.joined) {
        Juke.logger.info('dmbc: joined an identical private compiler build');
        return;
      }
      let manifest = 'tools/dmb/Cargo.toml';
      if (!privateBuild) {
        const src = publishSourceDir();
        const sync = syncPublishSources(process.cwd(), src);
        Juke.logger.info(`dmbc: publish sources ${src}: ${sync.written.length} file(s) written, ${sync.removed.length} removed of ${sync.files} (${sync.seconds.toFixed(1)} s)${sync.written.length && sync.written.length <= 5 ? `: ${sync.written.join(', ')}` : ''}`);
        manifest = `${src}/tools/dmb/Cargo.toml`;
      }
      const cargo = ['cargo', 'build', ...cargoProfileArgs(profile), '-p', 'dmbc', '--manifest-path', manifest];
      const target = privateBuild ? devCompilerDir() : sharedDmbcBuildTarget();
      const cargoStarted = Date.now();
      const runCargo = (args: string[], extraEnv: Record<string, string> = {}) =>
        fs.existsSync(slots)
          ? // WAIT_CALLER_WINPID: the waiter leaves the queue when this build is gone (a bash started by a native process sees PPID 1), so it never
            // starts cargo minutes later with no console, which opened a visible bash.exe window (tools/lib/lockfile.sh "the caller watch")
            Juke.exec('bash', [slots, 'run', 'cargo', '--label', 'dmbc', '--', ...args], { env: { ...process.env, CARGO_TARGET_DIR: target, WAIT_CALLER_WINPID: String(process.pid), ...extraEnv }, throw: false })
          : Juke.exec(args[0], args.slice(1), { env: { ...process.env, CARGO_TARGET_DIR: target, ...extraEnv }, throw: false });
      let result = await runCargo(cargo);
      // A running Windows daemon may permit rename but deny unlink. Only
      // displace the private target we hold the build lock for, and only on
      // Cargo's explicit unlink error for that exact file.
      if (privateBuild && process.platform === 'win32' && result.code !== 0) {
        const binary = path.resolve(target, profile, 'dmbc.exe');
        const denied = /failed to remove file `([^`]+)`\s+Caused by:\s+Access is denied\. \(os error 5\)/i.exec(result.combined ?? '');
        if (denied && path.resolve(denied[1]).toLowerCase() === binary.toLowerCase()) {
          const old = binary + '.running-' + process.pid + '-' + Date.now();
          fs.renameSync(binary, old);
          try {
            result = await runCargo(cargo);
          } finally {
            if (!fs.existsSync(binary)) fs.renameSync(old, binary);
            else {
              try { fs.unlinkSync(old); } catch { Juke.logger.info(`Previous daemon image still in use at ${old}`); }
            }
          }
        }
      }
      if (result.code !== 0 && staleCargoArtifactSignature(result.combined ?? '', !privateBuild)) {
        // The one shared target is written by builds of different checkouts and revisions. A compile error that says a method or item
        // that exists in the source is missing ("no method named evict_to_budget") is stale incremental or fingerprint state, not a
        // code error: drop the workspace crates' artifacts and the incremental cache and build once more, non-incrementally.
        Juke.logger.warn('dmbc: the cargo build failed with a stale-artifact signature; cleaning the workspace crates and retrying once');
        const meta = spawnSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', manifest], { windowsHide: true, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, env: { ...process.env, CARGO_TARGET_DIR: target } });
        let names: string[] = [];
        try {
          names = (JSON.parse(meta.stdout).packages as { name: string }[]).map((pkg) => pkg.name);
        } catch {
          // no metadata: the incremental directory removal below still applies
        }
        fs.rmSync(`${target}/${profile}/incremental`, { recursive: true, force: true });
        if (names.length) await runCargo(['cargo', 'clean', ...cargoProfileArgs(profile), '--manifest-path', manifest, ...names.flatMap((n) => ['-p', n])]);
        result = await runCargo(cargo, { CARGO_INCREMENTAL: '0' });
      }
      if (result.code !== 0) throw new Error(`dmbc: cargo build failed (exit ${result.code})`);
      Juke.logger.info(`dmbc: cargo build (${profile}) took ${((Date.now() - cargoStarted) / 1000).toFixed(0)} s, the wait for the cargo slot included`);
      if (privateBuild) {
        flight?.publish();
        Juke.logger.info(`dmbc: private compiler build at ${target}/${profile} (profile ${profile}; not published; this checkout runs it)`);
        return;
      }
      const published = dmbcCacheKey(process.cwd());
      const builtDir = `${sharedDmbcBuildTarget()}/${profile}`;
      if ('bypass' in published) {
        publishDmbc(builtDir);
      } else {
        const binDir = sharedDmbcBinDir();
        const forTree = { root: process.cwd(), commit: published.commit };
        const plan = planPrewarm(binDir);
        const id = 'skipped' in plan ? null : stageDmbcVersion(builtDir, binDir, forTree);
        if (!('skipped' in plan) && id) {
          // The staged copy is ours: the target may be rebuilt by the next publisher from here on, so store first, then free the lock
          // for the prewarm (a game compile with the new compiler, minutes) instead of making every other publisher wait through it.
          storeDmbcBuild();
          publishLock?.release();
          await warmAndPromote(plan, binDir, id, (variant) => runPrewarmBuild(process.cwd(), binDir, id, variant), (message) => Juke.logger.info(message));
        } else {
          if (!('skipped' in plan)) plan.release();
          else Juke.logger.info(`dmbc prewarm skipped: ${plan.skipped}`);
          publishDmbc(builtDir, forTree);
        }
      }
      storeDmbcBuild();
    } finally {
      flight?.release();
      publishLock?.release();
    }
    pruneDmbcVersions();
  },
});

// DreamDaemon security for test, bench and run worlds. -trusted makes BYOND show a
// "Proceed with trusted mode?" dialog for any .dmb path it hasn't been told to
// trust, which hangs headless runs in new worktrees forever. DD_SECURITY=safe
// runs without it (safe mode still allows files and DLLs inside the world folder).
// Every world defaults to safe, including the local run target: -trusted shows a modal
// "Proceed with trusted mode?" dialog that halts unattended runs. Set DD_SECURITY=trusted
// to opt back in for a run that really needs it.
const ddSecurityFlag = (fallback = 'safe') => `-${process.env.DD_SECURITY || fallback}`;

export const DmTarget = new Juke.Target({
  parameters: [
    DefineParameter,
    DmVersionParameter,
    WarningParameter,
    NoWarningParameter,
  ],
  dependsOn: ({ get }) => [
    get(DefineParameter).includes('ALL_MAPS') && DmMapsIncludeTarget,
    nativeDefaultCompiler() && DmbcTarget,
    IconRepackTarget, // regenerate .dmi from PNG+TOML before DM compile
    ValidateDmeTarget, // fail fast if any code/ .dm is missing from the DME
    VerdigrisBindingsCheckTarget, // _bindings.dm must match the Rust binds
    GenTarget, // DreamChecker runs beside DreamMaker below (it used to run first, ~45 s on its own)
    MapBoundsTarget, // boot reads template sizes from data/map_template_bounds.json
  ],
  inputs: [
    '_maps/map_files/generic/**',
    'maps/**/*.dm',
    'maps/**/*.dmm',
    'code/**',
    'html/**',
    'icons/**',
    'interface/**',
    'sound/**',
    'tgui/public/tgui.html',
    `${DME_NAME}.dme`,
    NamedVersionFile,
  ],
  outputs: ({ get }) => {
    if (compilerMode() !== 'byond') return []; // Native worlds require this invocation's exact pair result.
    if (get(DmVersionParameter)) {
      return []; // Always rebuild when dm version is provided
    }
    // A native build publishes the same file names; only a pair stamped as DreamMaker output counts as up to date.
    if (!pairIsByondOutput(`${DME_NAME}.dmb`)) return [];
    return [`${DME_NAME}.dmb`, `${DME_NAME}.rsc`];
  },
  executes: async ({ get }) => {
    // Production build: no DEBUG (no runtime line numbers, ~56 MB less at world
    // load; doc/rewrite/init_and_turfs.md §0.5). Pass -D DEBUG to get them back.
    // DreamChecker lints the same tree while DreamMaker compiles it. Either failing fails the target, and a
    // DreamChecker failure deletes the fresh .dmb so the next run cannot skip this target as up to date.
    // SpacemanDMM's DreamChecker has no incremental mode: it always parses and checks the whole tree (2+ minutes, competing
    // with the compile for every core). A local dm/server/test build therefore skips it; the merge gates, the push script
    // and CI run it (DREAMCHECKER_ENABLE=1 does it for one build). doc/testing.md "DreamChecker policy".
    const checker = dreamCheckerWanted() ? dreamCheckerCommand() : null;
    if (!dreamCheckerWanted()) {
      Juke.logger.info('dreamchecker skipped for this local build (it checks the whole tree every time); CI runs it, or set DREAMCHECKER_ENABLE=1');
    } else if (!checker) {
      Juke.logger.info(
        dreamCheckerStandalone()
          ? 'dreamchecker not found on PATH, DREAMCHECKER_EXE, or ~/SpacemanDMM — skipping DM lint (install via tools/ci/install_spaceman_dmm.sh)'
          : `dreamchecker: ${ANALYZE_BIN} is missing — skipping DM lint (build it with tools/build/build.sh analyze-build)`,
      );
    }
    const compile = () => withCurrentGeneration(() =>
      DreamMaker(`${DME_NAME}.dme`, {
        defines: ['CBT', ...get(DefineParameter)],
        warningsAsErrors: get(WarningParameter).includes('error'),
        ignoreWarningCodes: get(NoWarningParameter),
        namedDmVersion: get(DmVersionParameter),
      }));
    const check = () => (checker ? runDreamChecker().then(() => Juke.logger.info('dream-checker: passed')) : Promise.resolve());
    // DREAMCHECKER_AFTER=1 (the merge gates set it): DreamChecker starts when the compile has finished, not beside it. On a loaded
    // machine the two peaks together (the compiler daemon's 9-25 GB and DreamChecker's whole-tree parse) ended in "memory allocation
    // failed" inside DreamChecker; the gate's production compile is not its critical path, so the extra minutes cost nothing there.
    const sequential = process.env.DREAMCHECKER_AFTER === '1';
    let results: PromiseSettledResult<unknown>[];
    if (sequential) {
      const made = await Promise.allSettled([compile()]);
      const checked = await Promise.allSettled([check()]);
      results = [checked[0], made[0]];
    } else {
      results = await Promise.allSettled([check(), compile()]);
    }
    if (results[0].status === 'rejected') {
      fs.rmSync(`${DME_NAME}.dmb`, { force: true });
      Juke.logger.error('dream-checker failed (see above); the .dmb was removed');
      throw results[0].reason;
    }
    if (results[1].status === 'rejected') throw results[1].reason;
  },
});

/** Isolated macro and native image stress benchmark. Requires an explicit external output directory. */
export const CompilerVariantsTarget = new Juke.Target({
  dependsOn: process.env.DMBC_STATION_MATRIX === '1'
    ? [IconRepackTarget, ValidateDmeTarget, VerdigrisBindingsCheckTarget, GenTarget, MapBoundsTarget]
    : [],
  executes: async () => {
    await Juke.exec('python', ['-B', 'tools/build/bench_compiler_variants.py']);
  },
});

/** `prewarm --prewarm-variant=production|test`: compile one variant and nothing else (lib/dmbc_prewarm.ts runs it with the candidate compiler). */
export const PrewarmVariantParameter = new Juke.Parameter({ type: 'string' });
/** RUSTYDREAM_BUNDLE must name a new output directory outside the source tree. */
const makeNativeBundleTarget = (ready: boolean) => new Juke.Target({
  parameters: [PrewarmVariantParameter, DefineParameter],
  dependsOn: () => [ready && TguiTarget, IconRepackTarget, ValidateDmeTarget, VerdigrisBindingsCheckTarget, GenTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    const directory = process.env.RUSTYDREAM_BUNDLE;
    const relative = directory && path.relative(process.cwd(), directory);
    if (!directory || !path.isAbsolute(directory) || fs.existsSync(directory) || !relative ||
      (!relative.startsWith('..' + path.sep) && !path.isAbsolute(relative))) {
      throw new Error('Set RUSTYDREAM_BUNDLE to a new absolute directory outside this checkout');
    }
    const variant = get(PrewarmVariantParameter) ?? 'production';
    if (!['production', 'test', 'full'].includes(variant)) throw new Error('Unknown bundle variant');
    const defines = variant === 'production' ? ['CBT'] : [...TEST_DEFINES];
    if (variant === 'full') defines.push('CITESTING_FULL_MAP');
    await withCurrentGeneration(() => compileNativeBundle(
      `${DME_NAME}.dme`, { defines: [...defines, ...get(DefineParameter)], warningsAsErrors: false }, directory,
    ));
  },
});

export const NativeBundleTarget = makeNativeBundleTarget(false);
// A UI rebuild must finish before the compiler captures the browser assets.
export const NativeReadyTarget = makeNativeBundleTarget(true);

export const PrewarmTarget = new Juke.Target({
  parameters: [PrewarmVariantParameter],
  dependsOn: [IconRepackTarget, ValidateDmeTarget, VerdigrisBindingsCheckTarget, GenTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    const variant = get(PrewarmVariantParameter) === 'test' ? 'test' : 'production';
    Juke.logger.info(`prewarm: compiling the ${variant} variant`);
    // Keep a benchmark's acknowledged base and chained edits independent
    // of ordinary dm-test publication in the same checkout.
    const testManifest = process.env.DMBC_BENCHMARK_OUTPUT === '1'
      ? `${DME_NAME}.test.bench.dme`
      : `${DME_NAME}.test.dme`;
    const liveBase = process.env.DMBC_LIVE_BASE;
    if (liveBase && variant === 'test') {
      const dme = testManifest;
      await withSlot(
        `native_${createHash('sha1').update(path.resolve(dme).toLowerCase()).digest('hex').slice(0, 12)}`,
        `live test compile ${dme}`,
        () => withCurrentGeneration(() => {
          writeDerivedDme(dme);
          return compileLive(dme, { defines: [...TEST_DEFINES, ...get(DefineParameter)] }, liveBase);
        }),
        (m) => Juke.logger.info(m),
      );
      return;
    }
    if (liveBase && variant === 'production') {
      await withCurrentGeneration(() => compileLive(`${DME_NAME}.dme`, { defines: ['CBT'], warningsAsErrors: false }, liveBase));
      return;
    }
    if (variant === 'test') {
      await compileDerived(testManifest, get, TEST_DEFINES);
    } else {
      await withCurrentGeneration(() => DreamMaker(`${DME_NAME}.dme`, { defines: ['CBT'], warningsAsErrors: false }));
    }
  },
});

// ---------------------------------------------------------------------------
// Unit tests, benchmarks and their records. doc/testing.md is the user guide;
// lib/bench.ts holds the storage, statistics and comparison logic.

export const RunsParameter = new Juke.Parameter({ type: 'number' });
export const WarmupParameter = new Juke.Parameter({ type: 'number' });
export const ScenarioParameter = new Juke.Parameter({ type: 'string[]', alias: 's' });
export const ArgParameter = new Juke.Parameter({ type: 'string[]' });
export const ProfileParameter = new Juke.Parameter({ type: 'boolean' });
export const LabelParameter = new Juke.Parameter({ type: 'string' });
/** `dm-test --shards=N`: boots N DreamDaemon worlds instead of one.
 * `--shards=0` means "auto": size it from currently-free dd-slots (see
 * pickAutoShardCount()). Omitted, it defaults to defaultShardCount() (cores
 * minus one, capped at 4); `--shards=1` is the single-world mode. See
 * doc/testing.md "Sharded runs". */
export const NormalPlanSha256Parameter = new Juke.Parameter({ type: 'string', name: 'normal-plan-sha256' });
export const NormalPlanParameter = new Juke.Parameter({ type: 'string' });
export const NormalResumeParameter = new Juke.Parameter({ type: 'string' });
export const NormalResumeSha256Parameter = new Juke.Parameter({ type: 'string', name: 'normal-resume-sha256' });
export const NormalBatchesParameter = new Juke.Parameter({ type: 'number' });
export const SuiteBatchesParameter = new Juke.Parameter({ type: 'number' });
export const SuiteResumeParameter = new Juke.Parameter({ type: 'string' });
export const SuiteResumeSha256Parameter = new Juke.Parameter({ type: 'string', name: 'suite-resume-sha256' });
/** Explicit historical generation replay; never current-source compile reuse. */
export const FocusedCompiledOutputParameter = new Juke.Parameter({ type: 'string', name: 'focused-compiled-output' });
export const FocusedCompiledOutputSha256Parameter = new Juke.Parameter({ type: 'string', name: 'focused-compiled-output-sha256' });
export const SuiteCompiledOutputParameter = new Juke.Parameter({ type: 'string', name: 'suite-compiled-output' });
export const SuiteCompiledOutputSha256Parameter = new Juke.Parameter({ type: 'string', name: 'suite-compiled-output-sha256' });
export const ShardsParameter = new Juke.Parameter({ type: 'number' });
/** `dm-test --exhaustive`: shorthand for `--tier=all`. */
export const ExhaustiveParameter = new Juke.Parameter({ type: 'boolean' });
/** `dm-test --profile-tests`: write BYOND's proc profile for each test to
 * data/logs/<run>/profile/<test>.json (see test_write_profile()). */
export const ProfileTestsParameter = new Juke.Parameter({ type: 'boolean' });

/** Sizes `dm-test --shards=0` (auto) from a snapshot of currently-free
 * dd-slots (lib/dd_slot.ts) -- "sized by dd-slot availability". Clamped to
 * [2, 6]: below 2 there's nothing to shard, and above 6 per-shard
 * boot/settle overhead and the bin-packer's coarsening returns start to
 * outweigh the extra parallelism for this suite's size. It's a
 * point-in-time read, not a reservation -- by the time each shard actually
 * calls acquireDdSlot(), another process may have taken a slot; shards
 * beyond what's free just queue like any acquireDdSlot() caller does. */
function pickAutoShardCount(): number {
  const priority = process.env.DD_PRIORITY === '1';
  const free = countFreeDdSlots(priority);
  const count = Math.min(Math.max(free, 2), 6);
  Juke.logger.info(`dm-test --shards=0 (auto): ${free} dd-slot(s) free right now -> using ${count} shard(s).`);
  return count;
}
export const BaseParameter = new Juke.Parameter({ type: 'string' });
export const HeadParameter = new Juke.Parameter({ type: 'string' });
export const ThresholdParameter = new Juke.Parameter({ type: 'number' });
export const FailOnRegressionParameter = new Juke.Parameter({ type: 'boolean' });
export const AllParameter = new Juke.Parameter({ type: 'boolean' });
export const RefParameter = new Juke.Parameter({ type: 'string' });
export const ExclusiveParameter = new Juke.Parameter({ type: 'boolean' });

/** Set in a tree with unfinished work to tolerate dangling or missing includes. */
const WIP_TREE = !!(process.env.WIP_TREE_OK || process.env.ALLOW_UNREACHABLE_DM);

/**
 * Writes the manifest for a test or benchmark build. In a WIP tree
 * (WIP_TREE_OK=1), includes whose file no longer exists are dropped with a
 * warning so half-finished work elsewhere doesn't block verification.
 */
function writeDerivedDme(target: string): string {
  let text = fs.readFileSync(`${DME_NAME}.dme`, 'utf-8');
  if (WIP_TREE) {
    const dropped: string[] = [];
    text = text
      .split(/\r?\n/)
      .filter((line) => {
        const match = /^#include "(.+)"/.exec(line.trim());
        if (match && !fs.existsSync(match[1].replace(/\\/g, '/'))) {
          dropped.push(match[1]);
          return false;
        }
        return true;
      })
      .join('\n');
    if (dropped.length) {
      Juke.logger.warn(`WIP_TREE_OK: dropped ${dropped.length} include(s) of missing files:\n${dropped.map((f) => `  ${f}`).join('\n')}`);
    }
  }
  // Do not manufacture a watcher event for every unchanged request.
  if (!fs.existsSync(target) || fs.readFileSync(target, 'utf8') !== text) fs.writeFileSync(target, text);
  return text;
}

// Per-worktree test-sweep result fingerprints; these do not admit compiled outputs.
const DMB_CACHE_DIR = 'data/dmb-cache';

async function compileDerived(dme: string, get: any, defines: string[]): Promise<CompiledOutput> {
  if (compilerMode() !== 'native') return compileDerivedLocked(dme, get, defines, false);
  // Manifest writes belong to the same critical section as admission and
  // publication. Another define set may still be reading the previous bytes.
  return withSlot(
    `native_${createHash('sha1').update(path.resolve(dme).toLowerCase()).digest('hex').slice(0, 12)}`,
    `native compile ${dme}`,
    () => withCurrentGeneration(() => compileDerivedLocked(dme, get, defines, true)),
    (m) => Juke.logger.info(m),
  );
}

async function compileDerivedLocked(dme: string, get: any, defines: string[], native: boolean): Promise<CompiledOutput> {
  const dmeText = writeDerivedDme(dme);
  const allDefines = [...defines, ...get(DefineParameter)];
  const dmVersion = get(DmVersionParameter);
  const dmbFile = dme.replace(/\.dme$/, '.dmb');
  const rscFile = dme.replace(/\.dme$/, '.rsc');
  const cacheFile = `${DMB_CACHE_DIR}/${path.basename(dme)}.hash.json`;
  // The content-hash reuse below is for DreamMaker only. A DM-source fingerprint cannot prove map/resource bytes, FILE_DIR
  // search or negative lookup inputs, the effective compiler identity or the current output pair, and it cannot tell a
  // DreamMaker output from a native one left in the same files. A native build always invokes the compiler, which keeps
  // its own incremental reuse (a rebuild through the resident daemon).
  const hash = native ? undefined : computeCompileHash(dmeText, allDefines, dmVersion);
  if (!native && fs.existsSync(dmbFile) && fs.existsSync(rscFile)) {
    try {
      const cached = JSON.parse(fs.readFileSync(cacheFile, 'utf-8'));
      if (cached.hash === hash) {
        Juke.logger.info(`compileDerived: reusing ${dmbFile} (compile inputs unchanged since ${cached.compiledAt}).`);
        return currentCompiledOutput(dmbFile, false);
      }
    } catch {
      // No cache record yet, or it's unreadable/stale-format: fall through and recompile.
    }
  }
  // The inputs changed (or no record): DreamMaker keeps an existing .rsc rather than repacking it, so a stale
  // one would ship old icons/sounds. Remove it so the compile rebuilds the resource file.
  if (!native) fs.rmSync(rscFile, { force: true });
  // A native build never writes a hash record; drop one a DreamMaker build left so a later DreamMaker build cannot
  // reuse a native pair on the strength of it.
  if (native) fs.rmSync(cacheFile, { force: true });
  let output: CompiledOutput;
  try {
    const compile = () =>
      DreamMaker(dme, {
        defines: allDefines,
        warningsAsErrors: get(WarningParameter).includes('error'),
        ignoreWarningCodes: get(NoWarningParameter),
        namedDmVersion: dmVersion,
      });
    output = await compile();
  } catch (error) {
    // Don't leave a half-built derived dme/rsc lying around after a failed compile.
    // A failed native build leaves the previous published generation and its
    // conventional compatibility files intact. No child launches after failure.
    await removeDerivedArtifacts(native ? dme : dme.replace(/\.dme$/, '.*'));
    try {
      fs.rmSync(cacheFile, { force: true });
    } catch {
      // best-effort
    }
    throw error;
  }
  if (!native) {
    fs.mkdirSync(DMB_CACHE_DIR, { recursive: true });
    writeJson(cacheFile, { hash, defines: allDefines, dmVersion, compiledAt: new Date().toISOString() });
  }
  return output;
}

type WorldRun = {
  compilation: CompilerProvenance | null;
  compilerReceipt: string;
  capturedCompiledOutput?: CapturedCompiledRun['evidence'];
  runtimeIdentity?: RuntimeIdentity;
  clean: boolean;
  cleanText: string | null;
  results: Record<string, UnitTestEntry> | null;
  /** What the world's runtime.log says it finished, when it died before writing `results` (a watchdog kill): per-test pass/fail so far,
   * the test in flight, and how far it got. Null when `results` exists or the log has no test lines. */
  salvaged?: SalvagedRun | null;
  durationSeconds: number;
  process: ProcessSummary | null;
  samples: ProcessSample[];
  /** TRUE when the DreamDaemon watchdog had to force-kill this world for
   * still running past its hard timeout (as opposed to the routine
   * post-completion zombie cleanup) -- see DDResult.killedByWatchdog. Its
   * results are likely missing or incomplete; always logged as an explicit
   * error rather than folded into an ordinary "not clean". */
  killedByWatchdog: boolean;
  daemonExitCode: number | null;
  daemonSignal: string | null;
  daemonReason: string | null;
  daemonError: string | null;
};

/**
 * Boots a compiled test/bench world once and collects what it wrote. The
 * world signals completion by writing data/unit_tests.json; the watchdog
 * reaps daemons that linger afterwards (common on Windows).
 */
async function runTestWorld(
  dmbFile: string,
  dmVersion: string | null,
  worldParams: Record<string, string>,
  sample: boolean,
): Promise<WorldRun> {
  const compiled = currentCompiledOutput(dmbFile, compilerMode() === 'native');
  const compilerReceipt = beginCompilerReceipt('data/compiler-attempts', compiled);
  Juke.logger.info(`Compiler attempt evidence: ${compilerReceipt.file}`);
  Juke.rm('data/logs/ci', { recursive: true });
  Juke.rm('data/unit_tests.json');
  Juke.rm('data/bench/process.json');
  Juke.rm('data/bench/scenarios.json');
  fs.mkdirSync('data/bench', { recursive: true });
  const sampler = sample ? new ProcessSampler('data/bench/process.json') : null;
  // launch_tod: the spawn stamp (deciseconds since midnight UTC, as world.timeofday counts), so a sampled bench world can split its
  // launch into the .dmb load, the global variables and the compiled map (server_phases startup_spawn_to_globals_s and after).
  const launchTod = sample ? { launch_tod: String(Math.round((Date.now() % 86_400_000) / 100)) } : {};
  const declareTables = await ensureDeclareBake(dmbFile, dmVersion, compiled);
  const params = new URLSearchParams({ 'log-directory': 'ci', 'declare-tables': declareTables, ...worldParams, ...launchTod }).toString();
  const started = Date.now();
  let killedByWatchdog = false;
  let runtimeError: string | null = null;
  let runtimeIdentity: RuntimeIdentity | undefined;
  let daemonExitCode: number | null = null;
  let daemonSignal: string | null = null;
  let daemonReason: string | null = null;
  let daemonError: string | null = null;
  try {
    const result = await DreamDaemon(
      {
        dmbFile,
        namedDmVersion: dmVersion,
        watchdogFile: 'data/unit_tests.json',
        onSpawn: (pid) => sampler?.start(pid),
        onPreparedOutput: (dmb) => compilerReceipt.prepared(dmb),
        onRuntimeIdentity: identity => { runtimeIdentity = identity; },
      },
      '-close',
      ddSecurityFlag(),
      '-verbose',
      // A profiled bench also profiles global variable initialisation and the
      // compiled map load, which run before any DM code could start it.
      ...(worldParams.bench_profile ? ['-profile'] : []),
      '-params',
      params,
    );
    killedByWatchdog = !!result.killedByWatchdog;
    daemonExitCode = result.code;
    daemonSignal = result.signal;
    daemonReason = result.watchdogReason ?? null;
  } catch (error) {
    runtimeError = String(error);
    if (error instanceof NativeAcquisitionError || error instanceof CompilerProvenanceError) {
      try { compilerReceipt.finalize({ resultsAvailable: false, killedByWatchdog, error: runtimeError }); }
      catch (finalizationError) {
        Juke.logger.error(`Compiler attempt finalization failed; primary failure preserved: ${finalizationError}`);
      }
      throw error;
    }
    // DreamDaemon exits non-zero even on clean runs; the files below decide.
    // The error is kept for the benchmark diagnostics.
    daemonError = String(error);
  }
  const processSummary = sampler ? sampler.stop() : null;
  let cleanText: string | null = null;
  try {
    cleanText = fs.readFileSync('data/logs/ci/clean_run.lk', 'utf-8');
  } catch {
    // not clean
  }
  let results: Record<string, UnitTestEntry> | null = null;
  try {
    results = JSON.parse(fs.readFileSync('data/unit_tests.json', 'utf-8'));
  } catch {
    // the world died before finishing
  }
  compilerReceipt.finalize({ resultsAvailable: results !== null, killedByWatchdog, error: runtimeError });
  return {
    compilation: compiled.provenance ?? null,
    compilerReceipt: compilerReceipt.file,
    runtimeIdentity,
    clean: cleanText !== null,
    cleanText,
    results,
    durationSeconds: (Date.now() - started) / 1000,
    process: processSummary,
    samples: sampler?.samples ?? [],
    killedByWatchdog,
    daemonExitCode,
    daemonSignal,
    daemonReason,
    daemonError,
  };
}

/** Keep every benchmark boot's outputs before the next boot clears shared paths. */
function saveBenchIterationDiagnostics(runId: string, iteration: number, run: WorldRun): string {
  const dest = `data/bench/iterations/${runId}/iteration${iteration}`;
  fs.mkdirSync(dest, { recursive: true });
  writeJson(`${dest}/runner.json`, {
    duration_seconds: run.durationSeconds,
    clean: run.clean,
    killed_by_watchdog: run.killedByWatchdog,
    daemon_exit_code: run.daemonExitCode,
    daemon_signal: run.daemonSignal,
    daemon_reason: run.daemonReason,
    daemon_error: run.daemonError,
    has_test_results: run.results !== null,
    has_benchmark_results: fs.existsSync('data/bench/scenarios.json'),
  });
  for (const source of ['data/unit_tests.json', 'data/bench/scenarios.json', 'data/bench/process.json']) {
    if (fs.existsSync(source)) fs.copyFileSync(source, `${dest}/${path.basename(source)}`);
  }
  const logSource = 'data/logs/ci';
  if (fs.existsSync(logSource)) {
    fs.cpSync(logSource, `${dest}/logs`, {
      recursive: true,
      filter: (source) => !path.relative(logSource, source).split(path.sep).includes('profiler'),
    });
  }
  return dest;
}

// ---------------------------------------------------------------------------
// Isolated test worlds. Several agents run focused tests at once, from the
// same or different worktrees. Each dm-test world gets its own run slot
// (data/runs/runN, claimed with an atomic mkdir lock that is reclaimed when
// its owner pid is gone), its own copy of the .dmb/.rsc (so a concurrent
// recompile never swaps the binary under a running daemon), its own log
// directory, results file and focus file, and a free TCP port picked by the
// OS. Nothing is written to a shared source file.

function pidAlive(pid: number): boolean {
  if (!pid || Number.isNaN(pid)) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

type RunSlot = { tag: string; dir: string; release: () => void };

/** Claims data/runs/runN for this process. */
function acquireRunSlot(): RunSlot {
  fs.mkdirSync('data/runs', { recursive: true });
  for (let k = 1; k <= 64; k++) {
    const tag = `run${k}`;
    const lock = `data/runs/${tag}.lock`;
    // one claim protocol (lib/claim_lock.ts): the lock is created atomically with its owner record and broken only when its pid is dead,
    // so two claimers never both own one run directory and one never deletes the other's live run
    const held = tryDirLock(lock, 24 * 3600_000, { pid: String(process.pid) });
    if (!held) continue;
    const dir = `data/runs/${tag}`;
    fs.rmSync(dir, { recursive: true, force: true });
    fs.mkdirSync(dir, { recursive: true });
    let released = false;
    const release = () => {
      if (released) return;
      released = true;
      held.release();
    };
    process.on('exit', release);
    return { tag, dir, release };
  }
  Juke.logger.error('No free test run slot under data/runs (64 in use).');
  throw new Juke.ExitCode(1);
}

/** Hard-links `from` to `to` (replacing `to`), falling back to a copy where
 * links aren't possible (another volume, a filesystem without them). */
function linkOrCopy(from: string, to: string): void {
  fs.rmSync(to, { force: true });
  try {
    fs.linkSync(from, to);
  } catch {
    fs.copyFileSync(from, to);
  }
}

// ---------------------------------------------------------------------------
// The declaration bake (code/engine/declare/baked_tables.dm). A world reads its per-type declaration tables from a file the builder wrote
// for its exact image: before the first world of an image boots, one bake world of the same image runs the builder for every type,
// writes data/declare-bake/<image hash>/ and shuts down; every world of that image is then passed the file (world param
// declare-tables) and builds no table. A bake is keyed by the image's hash, so a stale one can never be read, and is made once per image.

/** The SHA-256 (32 hex digits) of a .dmb file's bytes. */
function dmbSha256(dmbFile: string): string {
  return createHash('sha256').update(fs.readFileSync(dmbFile)).digest('hex').slice(0, 32);
}

/**
 * The hash that names an image's bake: the SHA-256 of the .dmb bytes a world of it loads, whether the image is a native pair or a
 * conventional output, so one image has one bake (a native pair's own dmb hash is another function of the same bytes: keyed by it, the
 * pair and the same bytes on disk had two bakes). A pair's SHA-256 is worked out once from the acquired .dmb and remembered beside the
 * bakes (data/declare-bake/pair-keys/<dmb hash>).
 */
async function declareBakeKey(compiled: CompiledOutput): Promise<string> {
  if (compiled.kind !== 'native_pair') return dmbSha256(compiled.dmb);
  const remembered = path.resolve(`data/declare-bake/pair-keys/${compiled.dmbHash}`);
  if (fs.existsSync(remembered)) {
    const key = fs.readFileSync(remembered, 'utf-8').trim();
    if (/^[0-9a-f]{32}$/.test(key)) return key;
  }
  const key = await withCompiledOutput(compiled, Juke.exec, async (dmb) => dmbSha256(dmb));
  fs.mkdirSync(path.dirname(remembered), { recursive: true });
  fs.writeFileSync(remembered, `${key}\n`);
  return key;
}

/** The bakes this process made or is making, by file: concurrent callers (the shards of one run) share one bake world. */
const declareBakesMade = new Map<string, Promise<string>>();

/**
 * The bake of `compiled`, made by a bake world when this image has none yet; throws when the bake world fails or reports a problem.
 * Every launcher of a world calls this first and passes the file as the world param declare-tables (runHostedWorld() in lib/byond.ts
 * refuses a world started without it); a sharded run calls it once before it takes its shards' slots.
 */
async function ensureDeclareBake(dmbFile: string, dmVersion: string | null, compiled: CompiledOutput, options: { linkFrom?: string } = {}): Promise<string> {
  const final = path.resolve(`data/declare-bake/${await declareBakeKey(compiled)}`);
  let made = declareBakesMade.get(final);
  if (!made) {
    made = makeDeclareBake(final, dmbFile, dmVersion, compiled, options);
    declareBakesMade.set(final, made);
    made.catch(() => declareBakesMade.delete(final));
  }
  return made;
}

/**
 * Whether the bake directory `dir` holds its three files (index.json, records.jsonl, sigs.jsonl; code/engine/declare/baked_tables.dm). A
 * bake is renamed into place whole, but the disk budget evicts file by file (tools/ci/disk_budget.toml), so a bake missing one is made
 * again. The world checks the line counts against the index when it reads them.
 */
function declareBakeComplete(dir: string): boolean {
  return ['index.json', 'records.jsonl', 'sigs.jsonl'].every(name => fs.existsSync(path.join(dir, name)));
}

async function makeDeclareBake(final: string, dmbFile: string, dmVersion: string | null, compiled: CompiledOutput, options: { linkFrom?: string }): Promise<string> {
  if (declareBakeComplete(final)) return final;
  const partial = `${final}.${process.pid}.partial`;
  fs.rmSync(partial, { recursive: true, force: true });
  fs.mkdirSync(partial, { recursive: true });
  Juke.logger.info(`declaration bake: building every table of this image once (${path.basename(final)})`);
  const started = Date.now();
  // The guard focus names a test that does not exist: were the bake world ever to go on past world/New, it would run nothing.
  const run = await runIsolatedTestWorld(dmbFile, dmVersion, { 'declare-bake': partial }, ['/datum/unit_test/declare_bake_world_runs_no_tests'],
    { compiledOutput: compiled, label: 'declaration bake', linkFrom: options.linkFrom, watchdogTimeoutMs: 10 * 60 * 1000 });
  const index = path.join(partial, 'index.json');
  if (!fs.existsSync(index)) {
    printLogTails(run.logDir, 60);
    Juke.logger.error('declaration bake: the bake world wrote no tables (see its log above)');
    throw new Juke.ExitCode(1);
  }
  const problems = (JSON.parse(fs.readFileSync(index, 'utf-8')).problems ?? []) as string[];
  if (problems.length) {
    for (const problem of problems.slice(0, 40)) Juke.logger.error(`declaration bake: ${problem}`);
    fs.rmSync(partial, { recursive: true, force: true });
    throw new Juke.ExitCode(1);
  }
  fs.rmSync(final, { recursive: true, force: true }); // an incomplete directory of the same name (no index) never stays
  fs.renameSync(partial, final);
  Juke.logger.info(`declaration bake: made in ${((Date.now() - started) / 1000).toFixed(1)} s, world included (${path.basename(final)})`);
  return final;
}

/** Default hard timeout for a focused run; the full suite keeps lib/byond.ts's 120 minutes. */
const FOCUSED_TIMEOUT_MINUTES = Number(process.env.FOCUS_TIMEOUT_MINUTES) || 15;

type IsolatedRun = WorldRun & { logDir: string; rawLogs?: RuntimeLogArchive; inventory?: IssuedSuiteInventory };

/**
 * Boots `dmbFile` in its own run slot (see above). `focus` lists test type
 * paths to run (passed through the test-focus world param); null runs the
 * whole suite. Always returns; a hung world is killed at the hard timeout
 * and reported as killedByWatchdog.
 */
async function runIsolatedTestWorld(
  dmbFile: string,
  dmVersion: string | null,
  worldParams: Record<string, string>,
  focus: string[] | null,
  options: { watchdogTimeoutMs?: number; sampler?: ProcessSampler; label?: string; linkFrom?: string; worldSlot?: HeldSlot | null; compiledOutput?: CompiledOutput; issueInventory?: boolean; exactBatch?: boolean; onPreparedOutput?: (dmb: string) => void; capturedRun?: CapturedCompiledRun } = {},
): Promise<IsolatedRun> {
  const compiled = options.compiledOutput ?? currentCompiledOutput(dmbFile, compilerMode() === 'native');
  const compilerReceipt = beginCompilerReceipt('data/compiler-attempts', compiled);
  if (options.capturedRun) {
    // Early replay evidence survives failed boots/missing test result files.
    fs.writeFileSync(`${compilerReceipt.file}.captured-output.json`, `${JSON.stringify(options.capturedRun.evidence, null, 2)}\n`, { flag: 'wx' });
  }
  Juke.logger.info(`Compiler attempt evidence: ${compilerReceipt.file}`);
  // Compile once per focused run (tools/focused_test.sh): world 0 issues an explicit capture of the pair it just compiled
  // (lib/focused_compiled_run.ts) to FOCUSED_CAPTURE_OUT, with its SHA256 beside it; the later worlds of the same run replay it
  // with --focused-compiled-output instead of a second full native compile (28 October: the daemon's sessions were evicted by its
  // memory budget in 49 of 64 runs, so every extra world paid 50-111 s for a byte-identical pair).
  const captureOut = process.env.FOCUSED_CAPTURE_OUT;
  if (captureOut && !options.capturedRun && compiled.kind !== 'conventional') {
    try {
      // pin a frozen copy of the compile receipt: world 0 finalizes its own receipt when its world ends, which would break the pin
      const frozenReceipt = path.resolve(`${captureOut}.receipt.json`);
      fs.copyFileSync(compilerReceipt.file, frozenReceipt, fs.constants.COPYFILE_EXCL);
      const capture = captureFocusedCompiledOutput(frozenReceipt, compiled, path.resolve(dmbFile), path.resolve(dmbFile.replace(/\.dmb$/, '.rsc')));
      const text = `${JSON.stringify(capture, null, 2)}\n`;
      fs.writeFileSync(captureOut, text, { flag: 'wx' });
      fs.writeFileSync(`${captureOut}.sha256`, `${createHash('sha256').update(text).digest('hex')}\n`, { flag: 'wx' });
      Juke.logger.info(`focused capture: wrote ${captureOut} for the run's other worlds`);
    } catch (error) {
      Juke.logger.warn(`focused capture: not written (${error instanceof Error ? error.message : error}); the other worlds compile their own`);
    }
  }
  // Every world reads its declaration tables from its image's bake (code/engine/declare/baked_tables.dm): made here, once per image, by a
  // bake world (the one world started with declare-bake, which builds them).
  const declareTables = worldParams['declare-bake'] ? null : await ensureDeclareBake(dmbFile, dmVersion, compiled, options);
  const slot = acquireRunSlot();
  const base = dmbFile.replace(/\.dmb$/, '');
  // The copy is named for this process as well as the slot. Slot names are reused, and a previous occupant's file can still be
  // held (its DreamDaemon closing its handles, a scanner holding it) when removeDerivedArtifacts() gives up after 5 s and leaves
  // it behind: copying onto that name failed with EBUSY (copyfile fluffstation.test.dmb -> fluffstation.test.run2.dmb). A name no
  // earlier run used cannot be held by one; leftovers of dead processes are pruned (and any that stay locked are logged).
  pruneStaleRunCopies(base, pidAlive, (m) => Juke.logger.warn(m));
  const runBase = runCopyBase(base, slot.tag, process.pid);
  const logDir = `data/logs/${slot.tag}`;
  const rawLogs: RuntimeLogArchive = {};
  let logDirectoryCleared = false;
  let worldSpawned = false;
  const resultsFile = `${slot.dir}/unit_tests.json`;
  const inventoryFile = `${slot.dir}/normal_inventory.json`;
  let runtimeIdentity: RuntimeIdentity | undefined;
  const receiptOutcome = { resultsAvailable: false, killedByWatchdog: false, error: null as string | null };
  let escapedFailure = false;
  try {
    fs.rmSync(logDir, { recursive: true, force: true });
    logDirectoryCleared = true;
    // DreamDaemon keeps icons made at runtime in <world>.dyn.rsc beside the
    // .dmb. Run slots are reused, so without this a world inherited the last
    // one's cache, possibly from another build ("failed to write new icon").
    fs.rmSync(`${runBase}.dyn.rsc`, { force: true });
    if (compiled.kind === 'native_pair') {
      // DreamDaemon acquires this exact generation and owns independent writable
      // copies until the hosted child closes; conventional paths are not read.
    } else if (options.linkFrom) {
      // Each world owns a writable archive; DD can mutate it during hosting.
      copyWritableRuntimePair({ dmb: `${options.linkFrom}.dmb`, rsc: `${options.linkFrom}.rsc` }, runBase);
    } else {
      copyWritableRuntimePair(compiled, runBase);
    }
    // Generated spritesheets and the asset caches go to a directory per run
    // slot (SPRITESHEET_DIR): worlds in one worktree -- a sharded run, or two
    // focused runs -- otherwise write the same data/spritesheets files at once.
    const spritesheetDir = `data/spritesheets/${slot.tag}/`;
    fs.mkdirSync(spritesheetDir, { recursive: true });
    const params: Record<string, string> = {
      'log-directory': slot.tag,
      'unit-tests-file': resultsFile,
      'spritesheet-dir': spritesheetDir,
      ...(declareTables ? { 'declare-tables': declareTables } : {}),
      ...worldParams,
    };
    if (options.issueInventory) params['test-inventory-file'] = inventoryFile;
    if (options.exactBatch) params['test-exact-automatic-rows'] = '1';
    if (focus) {
      const focusFile = `${slot.dir}/focus.txt`;
      fs.writeFileSync(focusFile, `${focus.join('\n')}\n`);
      // A normal suite partition must retain normal-mode semantics. In
      // particular, the unknown-focus sentinel must see no focused request.
      params[options.exactBatch ? 'test-select' : 'test-focus'] = focusFile;
    }
    let portClaim = await claimFreePort();
    let port = portClaim.port;
    Juke.logger.info(
      `Test world ${slot.tag}${options.label ? ` (${options.label})` : ''}: ${runBase}.dmb on port ${port}, logs in ${logDir}.`,
    );
    const started = Date.now();
    let killedByWatchdog = false;
    let daemonExitCode: number | null = null;
    let daemonSignal: string | null = null;
    let daemonReason: string | null = null;
    let daemonError: string | null = null;
    // At most SLOTS_TEST_WORLD (default: a third of the CPUs) test worlds boot at once on the machine; the run slot above is per
    // worktree. A sharded run passes the slot it took with the rest of its group (worldSlot), so no shard queues while another holds one.
    const worldSlot = options.worldSlot !== undefined ? options.worldSlot : await acquireSlot('test_world', `test world ${slot.tag}${options.label ? ` (${options.label})` : ''}`, (m) => Juke.logger.info(m));
    try {
      for (let attempt = 1; ; attempt++) {
      const attemptStart = Date.now();
      daemonError = null;
      // boot_profile=1 (WORLD_PARAMS): the world logs its own launch-to-world/New time from launch_tod, and DreamDaemon profiles
      // global variable initialisation and the compiled map load too (they run before any DM code could start the profiler).
      // BYOND numbers are 32-bit floats, so the stamp is deciseconds since midnight UTC (what world.timeofday counts), not epoch time.
      // The bake world prints the same split of its own start (baked_tables.dm, declare_bake_world()).
      if (params.boot_profile || params['declare-bake']) params.launch_tod = String(Math.round((Date.now() % 86_400_000) / 100));
      try {
      const result = await DreamDaemon(
        {
          dmbFile: `${runBase}.dmb`,
          compiledOutput: compiled.kind === 'native_pair' ? compiled : { ...compiled, dmb: path.resolve(`${runBase}.dmb`), rsc: path.resolve(`${runBase}.rsc`) },
          namedDmVersion: dmVersion,
          runtimeLibrary: options.capturedRun?.runtimeLibrary,
          watchdogFile: resultsFile,
          watchdogCleanFile: `${logDir}/finished_run.lk`,
          stallFile: `${logDir}/tests.log`,
          watchdogTimeoutMs: options.watchdogTimeoutMs ?? (focus ? FOCUSED_TIMEOUT_MINUTES * 60 * 1000 : undefined),
          onSpawn: (pid) => { worldSpawned = true; options.sampler?.start(pid); },
          onPreparedOutput: (dmb) => { options.capturedRun?.verifyHosted(dmb); options.onPreparedOutput?.(dmb); compilerReceipt.prepared(dmb); },
          watchdogMaximumMs: options.issueInventory || options.exactBatch || options.capturedRun ? 300_000 : undefined,
          onRuntimeIdentity: identity => { runtimeIdentity = identity; },
        },
        String(port),
        '-close',
        ddSecurityFlag(),
        '-verbose',
        ...(params.boot_profile ? ['-profile'] : []),
        '-params',
        new URLSearchParams(params).toString(),
      );
      killedByWatchdog = !!result.killedByWatchdog;
      receiptOutcome.killedByWatchdog = killedByWatchdog;
      daemonExitCode = result.code;
      daemonSignal = result.signal;
      daemonReason = result.watchdogReason ?? null;
      } catch (error) {
        receiptOutcome.error = String(error);
        if (error instanceof NativeAcquisitionError || error instanceof CompilerProvenanceError) throw error;
        // DreamDaemon exits non-zero even on clean runs; the files below decide.
        daemonError = String(error);
      }
      // A world that died within seconds with no results and no clean marker never booted: its port was taken by another
      // world between the pick and the bind. Claim another port and launch again.
      if (!shouldRetryBoot(Date.now() - attemptStart, fs.existsSync(resultsFile), fs.existsSync(`${logDir}/clean_run.lk`), attempt)) break;
      portClaim.release();
      portClaim = await claimFreePort();
      Juke.logger.info(`Test world ${slot.tag} died at boot (attempt ${attempt}); retrying on port ${portClaim.port} (was ${port}).`);
      port = portClaim.port;
      }
    } finally {
      portClaim.release();
      worldSlot?.release();
    }
    options.capturedRun?.verifyRetained();
    let cleanText: string | null = null;
    try {
      cleanText = fs.readFileSync(`${logDir}/clean_run.lk`, 'utf-8');
    } catch {
      // not clean
    }
    let results: Record<string, UnitTestEntry> | null = null;
    try {
      results = JSON.parse(fs.readFileSync(resultsFile, 'utf-8'));
    } catch {
      // the world died before finishing
    }
    receiptOutcome.resultsAvailable = results !== null;
    let salvaged: SalvagedRun | null = null;
    if (results === null) {
      // The world died before writing its results (a watchdog kill): what its log says it finished is still a result.
      try {
        const parsed = parseRunLog(fs.readFileSync(`${logDir}/runtime.log`, 'utf-8'));
        if (Object.keys(parsed.results).length || parsed.inFlight) salvaged = parsed;
      } catch {
        // no log either
      }
    }
    const inventory = options.issueInventory ? JSON.parse(fs.readFileSync(inventoryFile, 'utf8')) as IssuedSuiteInventory : undefined;
    const processSummary = options.sampler ? options.sampler.stop() : null;
    return {
      compilation: compiled.provenance ?? null,
      compilerReceipt: compilerReceipt.file,
      capturedCompiledOutput: options.capturedRun?.evidence,
      inventory, runtimeIdentity,
      clean: cleanText !== null,
      cleanText,
      results,
      salvaged,
      durationSeconds: (Date.now() - started) / 1000,
      process: processSummary,
      samples: options.sampler?.samples ?? [],
      killedByWatchdog,
      daemonExitCode,
      daemonSignal,
      daemonReason,
      daemonError,
      logDir,
      rawLogs,
    };
  } catch (error) {
    escapedFailure = true;
    receiptOutcome.error = String(error);
    throw error;
  } finally {
    try {
      try {
        if (!logDirectoryCleared) throw new Error('world log directory was not cleared; refusing stale evidence');
        Object.assign(rawLogs, archiveRuntimeLogs(logDir, worldSpawned ? `${runBase}.log` : null), { worldSpawned });
        Juke.logger.info(`Runtime raw logs: ${rawLogs.manifest} SHA256 ${rawLogs.sha256} complete=${rawLogs.complete}`);
      } catch (error) {
        Object.assign(rawLogs, { complete: false, error: String(error) });
        Juke.logger.error(`Runtime raw log archival failed: ${error}`);
      }
      try { compilerReceipt.finalize(receiptOutcome); }
      catch (error) {
        if (!escapedFailure) throw error;
        Juke.logger.error(`Compiler attempt finalization failed; primary failure preserved: ${error}`);
      }
    } finally {
      try {
        await removeDerivedArtifacts(`${runBase}.dmb`);
        await removeDerivedArtifacts(`${runBase}.rsc`);
        await removeDerivedArtifacts(`${runBase}.dyn.rsc`);
      } finally { slot.release(); }
    }
  }
}

/**
 * The boot gate's verdict (unit_test_boot_gate(), doc/rewrite/boot_gate.md): a world that logged a runtime or a
 * warning before its first test fails the run, and this says so on its own line so the author of a focused run
 * does not take it for their test's failure. Returns whether the boot was clean (true when no report was written).
 */
function reportBootGate(logDir: string): boolean {
  const file = `${logDir}/boot_report.json`;
  if (!fs.existsSync(file)) return true;
  try {
    const report = JSON.parse(fs.readFileSync(file, 'utf-8'));
    if (!report.runtimes && !report.warnings) return true;
    Juke.logger.error(
      `BOOT GATE: the world logged ${report.runtimes} runtime(s) and ${report.warnings} warning(s) before the first test. `
        + `This fails every run until fixed; it is not your test (unless your change runs at boot). See ${file}`
        + (report.runtimes ? ` and ${logDir}/runtime-errors.log` : '')
        + '.',
    );
    for (const line of report.first_warnings || []) console.error(`  boot warning: ${line}`);
    if (report.runtimes && fs.existsSync(`${logDir}/runtime-errors.log`)) {
      console.error(fs.readFileSync(`${logDir}/runtime-errors.log`, 'utf-8').split(/\r?\n/).slice(0, 40).join('\n'));
    }
    return false;
  } catch {
    return true;
  }
}

function printLogTails(logDir = 'data/logs/ci', lineCount = 80): void {
  for (const logFile of [`${logDir}/tests.log`, `${logDir}/runtime.log`, `${logDir}/world.log`]) {
    if (!fs.existsSync(logFile)) continue;
    const lines = fs.readFileSync(logFile, 'utf-8').trim().split(/\r?\n/);
    Juke.logger.error(`Last output from ${logFile}:`);
    console.error(lines.slice(-lineCount).join('\n'));
  }
}


/** Best-effort removal of build copies; DreamDaemon can hold the .rsc briefly. */
async function removeDerivedArtifacts(pattern: string): Promise<void> {
  // A finished world can outlive its compile lock. Never unlink the stable
  // native manifest from underneath the next compile or its verifier.
  if (pattern === `${DME_NAME}.test.dme` && compilerMode() === 'native') return;
  for (let attempt = 0; attempt < 20; attempt++) {
    try {
      Juke.rm(pattern);
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 250));
    }
  }
  Juke.logger.warn(`Could not remove ${pattern}; it will be replaced on the next run.`);
}

/** `dm-test --focus=/datum/unit_test/a,/datum/unit_test/b`: run only these
 * tests. Passed to the world as the test-focus param, so no source file is
 * edited and the compiled .dmb is the same for every focus set. */
export const FocusParameter = new Juke.Parameter({ type: 'string[]' });

function focusedTestNames(get: any): string[] | null {
  // Accepts full paths or bare names (foo_fixture, which is what tools/focused_test.sh passes).
  // `--focus=@file` reads the names from a file, one per line (or comma separated): tools/focused_test.sh
  // passes a long list that way, since a Windows command line stops at 8191 characters.
  const names = (get(FocusParameter) as string[])
    .flatMap((s) => (s.startsWith('@') ? fs.readFileSync(s.slice(1), 'utf-8').split(/[\r\n,]+/) : s.split(',')))
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => (s.startsWith('/datum/unit_test/') ? s : `/datum/unit_test/${s.replace(/^\/+/, '')}`));
  for (const name of names) {
    if (!/^\/datum\/unit_test\/[A-Za-z0-9_/]+$/.test(name)) {
      Juke.logger.error(`--focus: ${name} is not a /datum/unit_test path.`);
      throw new Juke.ExitCode(2);
    }
  }
  return names.length ? names : null;
}

function reportFocus(focus: string[] | null = null): void {
  if (focus) {
    Juke.logger.warn(`Focused unit-test run (${focus.length}, via --focus): ${focus.join(', ')}`);
    return;
  }
  const focusedTests = fs
    .readFileSync('code/tests/unit_tests/test_focus.dm', 'utf-8')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith('TEST_FOCUS('));
  if (focusedTests.length) {
    Juke.logger.warn(`Focused unit-test run (${focusedTests.length}): ${focusedTests.join(', ')}`);
  } else {
    Juke.logger.info('Full unit-test suite selected.');
  }
}

/** Stores a test run under data/test-runs/ and prints its summary. */
function recordTestRun(run: WorldRun, label: string | null, defines: string[]): TestRun | null {
  if (run.killedByWatchdog) {
    Juke.logger.error(
      'Unit-test summary: the DreamDaemon watchdog force-killed this world for running past its hard '
        + `timeout, or for a log that stopped growing (DD_WATCHDOG_MINUTES raises the hard timeout and the stall cap; DD_STALL_MINUTES=0 turns the stall check off). ${run.results ? 'Partial' : 'No'} results were captured.`,
    );
  }
  if (!run.results && run.salvaged) {
    const done = Object.values(run.salvaged.results);
    Juke.logger.error(
      `Unit-test summary: the world died before writing its results; its log shows ${done.filter((t) => t.status === 0).length} passed, `
        + `${done.filter((t) => t.status === 1).length} failed, ${done.filter((t) => t.status === 2).length} skipped so far`
        + `${run.salvaged.position ? ` (it had reached ${run.salvaged.position.index} of ${run.salvaged.position.total})` : ''}; in flight: ${run.salvaged.inFlight ?? 'none'}. Tests after that never ran.`,
    );
    for (const t of done) if (t.status === 1) Juke.logger.error(`FAILED ${t.name}: ${t.message}`);
  }
  if (!run.results) {
    if (!run.killedByWatchdog) Juke.logger.error('Unit-test summary: FAILED, the world exited without writing results.');
    return null;
  }
  recordSweepHashes(run.results);
  recordDurations(measuredDurations(run.results, sweepTestPredicate()));
  const record = testRunRecord(runIdentity(label), label, [...(run.compilation?.orderedDefines ?? defines)], run.clean, run.durationSeconds, run.results, run.compilation, run.runtimeIdentity);
  record.compiler_receipt = run.compilerReceipt;
  if (run.capturedCompiledOutput) Object.assign(record, { captured_compiled_output: run.capturedCompiledOutput });
  writeJson(`${TEST_RUNS_DIR}/${record.id}.json`, record);
  Juke.logger.info(
    `Unit-test summary: ${record.counts.passed} passed, ${record.counts.failed} failed, ${record.counts.skipped} skipped `
      + `in ${Math.round(record.duration_seconds)}s (saved ${TEST_RUNS_DIR}/${record.id}.json).`,
  );
  console.log(testHotspots(run.results, 20));
  for (const name of record.failed) {
    Juke.logger.error(`FAILED ${name}: ${run.results[name].message ?? ''}`);
  }
  return record;
}

// DEBUG (line numbers in runtimes) is off in the production .dmb: it costs
// ~56 MB at world load (doc/rewrite/init_and_turfs.md §0.5). Test, bench and
// autowiki builds turn it back on here; a local dev build can pass -D DEBUG.
const TEST_DEFINES = ['CBT', 'CIBUILDING', 'CITESTING', 'DEBUG'];

// ---------------------------------------------------------------------------
// Domains, tiers and `--affected` (`dm-test --domains=a,b`, `--tier=fast`,
// `--affected`). See doc/testing.md "Domains, tiers and --affected".
//
// This is a lightweight, best-effort classifier: a file/path keyword ->
// domain table, not a hand-maintained per-test registry. It's meant to
// shrink "which tests should I run for this change" from "the whole suite"
// to "probably these", not to be authoritative -- a domain-filtered or
// --affected run is for fast local iteration; CI and the merge-to-master run
// always use --full (no filter at all).

/** Path/filename keyword -> domain, first match wins (most specific first).
 * Checked against both unit-test file paths (to tag a test) and changed
 * source file paths (for --affected). Unmatched -> domain "misc". */
const DOMAIN_PATTERNS: [RegExp, string][] = [
  [/atmos/i, 'atmos'],
  [/\bheat\b|thermal/i, 'heat'],
  [/\bpower\b|reactor|solars?|smes|electric/i, 'power'],
  [/contain(ment|er)/i, 'containment'],
  [/\binteraction\b/i, 'interaction'],
  [/medical|surgery|disease|genetics|\borgan\b|\bbody\b|physiology|stabilisation|diagnosis/i, 'medical'],
  [/vore|belly/i, 'vore'],
  [/\brule/i, 'rules'],
  [/\bstate\b/i, 'state'],
  [/\bmob\b|\blife\b|hibernat/i, 'mobs'],
  [/tgui|\bui_|interface/i, 'ui'],
  [/construction|assembly|\bmech\b/i, 'construction'],
  [/combat|weapon|armor|armour|melee/i, 'combat'],
  [/expedition|flight_operations|generated_station/i, 'expedition'],
  [/material/i, 'materials'],
  [/economy|\bstock\b|contract/i, 'economy'],
];

function classifyDomain(filePath: string): string {
  const normalized = filePath.replace(/\\/g, '/');
  for (const [pattern, domain] of DOMAIN_PATTERNS) {
    if (pattern.test(normalized)) return domain;
  }
  return 'misc';
}

/** The unit-test source files the build includes (`#include`d from
 * code/tests/unit_tests/_unit_tests.dm). A file left out of it declares
 * types the world doesn't have, so the source scans below skip it. */
function includedUnitTestFiles(): string[] {
  const dir = 'code/tests/unit_tests';
  const text = fs.readFileSync(`${dir}/_unit_tests.dm`, 'utf-8');
  const files: string[] = [];
  for (const match of text.matchAll(/^\s*#include\s+"([^"]+\.dm)"/gm)) {
    const file = `${dir}/${match[1].replace(/\\/g, '/')}`;
    if (fs.existsSync(file)) files.push(file);
  }
  return files;
}

/** Every declared unit-test type, the file it's declared in, and its
 * inferred domain -- a source scan (see enumerateUnitTestTypes()'s doc), not
 * a world boot. */
function enumerateUnitTestsWithDomain(): { name: string; file: string; domain: string }[] {
  // Bare `/datum/unit_test/foo` lines and `/datum/unit_test/foo/Run()` definitions.
  const TYPE_DECL = /^(\/datum\/unit_test\/[A-Za-z0-9_/]+?)(?:\/Run\(\))?$/;
  const out: { name: string; file: string; domain: string }[] = [];
  const seen = new Set<string>();
  for (const file of includedUnitTestFiles()) {
    const domain = classifyDomain(file);
    for (const line of fs.readFileSync(file, 'utf-8').split(/\r?\n/)) {
      const match = TYPE_DECL.exec(line.trim());
      if (!match || seen.has(match[1])) continue;
      seen.add(match[1]);
      out.push({ name: match[1], file, domain });
    }
  }
  return out;
}

/** Files changed since the merge-base with master (falls back to the working
 * tree's own uncommitted changes if there's no `master` ref to diff
 * against -- e.g. a shallow clone). */
function changedFiles(): string[] {
  const run = (args: string[]) => spawnSync('git', args, { windowsHide: true, encoding: 'utf-8', cwd: process.cwd() });
  const base = run(['merge-base', 'master', 'HEAD']);
  if (base.status === 0) {
    const diff = run(['diff', '--name-only', base.stdout.trim()]);
    if (diff.status === 0) return diff.stdout.split(/\r?\n/).filter(Boolean);
  }
  const status = run(['status', '--porcelain']);
  if (status.status === 0) {
    return status.stdout
      .split(/\r?\n/)
      .filter(Boolean)
      .map((line) => line.slice(3).trim());
  }
  return [];
}

/** Domains touched by files changed since master (or the working tree, as a
 * fallback -- see changedFiles()). Empty only when nothing changed or git
 * itself is unavailable; the caller falls back to the full suite in that case
 * rather than silently running nothing. */
function affectedDomains(): Set<string> {
  const domains = new Set<string>();
  for (const file of changedFiles()) domains.add(classifyDomain(file));
  return domains;
}

export const DomainsParameter = new Juke.Parameter({ type: 'string[]' });
export const TierParameter = new Juke.Parameter({ type: 'string' });
export const AffectedParameter = new Juke.Parameter({ type: 'boolean' });
export const IncrementalParameter = new Juke.Parameter({ type: 'boolean' });

const SWEEP_HASH_CACHE_FILE = `${DMB_CACHE_DIR}/sweep-hashes.json`;

/**
 * Sweep tests eligible for `--incremental` skipping, mapped to the source
 * paths that determine their outcome. A sweep NOT in this map is never
 * skipped. This starts EMPTY on purpose, not as a placeholder:
 *
 * Every sweep here iterates `subtypesof()`/`typesof()` of some root and
 * reads `initial()` var values (or property-provider-derived values) per
 * type. That means its true input set is "every file that declares a
 * subtype of the root, anywhere in the tree" -- for lifecycle_sandbox
 * that's any /atom/movable subtype; a first
 * attempt at scoping all_clothing_shall_be_valid to
 * code/modules/clothing/ and property_type_values_valid to
 * code/datums/properties/ turned out to be exactly this mistake:
 * /obj/item/clothing subtypes (and the vars property providers read) are
 * declared all over the tree (cult items, changeling powers, holiday
 * events, ...), so hashing only those folders would have silently skipped
 * a sweep after a change to a file outside them -- a false skip that hides
 * a real regression, the one thing "any doubt -> recheck" exists to
 * prevent. Getting this right needs a real type -> declaring-file map (a
 * source-level index, or a boot-time dump), not a hand-curated folder
 * list; that hasn't been built yet. Add an entry here only once you have
 * one for that sweep's actual type universe -- until then this map stays
 * empty and `--incremental` runs the sweeps in full, same as `--full`.
 */
const SWEEP_INCREMENTAL_SCOPE: Record<string, string[]> = {};

/** Content hash of every file under any of `paths` (a file, or a directory
 * walked recursively via Juke.glob), sorted for a stable result. */
function hashPaths(paths: string[]): string {
  const files = new Set<string>();
  for (const p of paths) {
    if (fs.existsSync(p) && fs.statSync(p).isFile()) {
      files.add(p);
      continue;
    }
    for (const f of Juke.glob(`${p.replace(/\/$/, '')}/**/*`)) {
      if (fs.statSync(f).isFile()) files.add(f);
    }
  }
  const hash = createHash('sha256');
  for (const f of [...files].sort()) {
    hash.update(f);
    hash.update(fs.readFileSync(f));
  }
  return hash.digest('hex');
}

type SweepHashCache = Record<string, string>;

function readSweepHashCache(): SweepHashCache {
  try {
    return readJson<SweepHashCache>(SWEEP_HASH_CACHE_FILE);
  } catch {
    return {};
  }
}

/** Eligible sweeps whose scope is byte-identical to the last passing run's
 * (per readSweepHashCache()) -- safe to skip under `--incremental`. Never
 * called for `--full`/no-flag/master runs; those always run everything. */
function incrementalSkips(): Set<string> {
  const cache = readSweepHashCache();
  const skip = new Set<string>();
  for (const [name, paths] of Object.entries(SWEEP_INCREMENTAL_SCOPE)) {
    const hash = hashPaths(paths);
    if (cache[name] === hash) skip.add(name);
  }
  if (skip.size) {
    Juke.logger.info(`--incremental: skipping ${skip.size} sweep(s) with unchanged inputs: ${[...skip].join(', ')}.`);
  }
  return skip;
}

/** After a run, records the current input hash for every eligible sweep that
 * ACTUALLY RAN this time (skipped ones keep their existing stored hash) and
 * passed -- a failed or skipped sweep's hash is left alone, so a real
 * failure keeps demanding a rerun next time rather than being masked by a
 * stale "unchanged" hash. */
function recordSweepHashes(results: Record<string, UnitTestEntry>): void {
  const cache = readSweepHashCache();
  let changed = false;
  for (const [name, paths] of Object.entries(SWEEP_INCREMENTAL_SCOPE)) {
    const entry = results[name];
    if (!entry || entry.status !== 0) continue; // didn't run, or didn't pass
    cache[name] = hashPaths(paths);
    changed = true;
  }
  if (changed) {
    fs.mkdirSync(DMB_CACHE_DIR, { recursive: true });
    writeJson(SWEEP_HASH_CACHE_FILE, cache);
  }
}

type TestTier = 'normal' | 'all' | 'exhaustive' | 'e0';

/** `--tier=`: `normal` (the default: every integration merge), `all` (normal
 * plus the exhaustive whole-type sweeps: CI and nightly), `exhaustive`
 * (only those sweeps) or `e0` (only the E0 proofs, which cannot pass until
 * the engines land: no other tier runs them, doc/testing.md "The E0 proofs").
 * The older names still work: fast = normal,
 * full = all, sweep = exhaustive. `--exhaustive` is shorthand for `--tier=all`.
 * The world does the filtering (the test-tier world param against each
 * test's `tier` var); a --focus run ignores the tier and runs what it names. */
function resolveTier(get: any): TestTier {
  if (get(ExhaustiveParameter)) return 'all';
  const raw = ((get(TierParameter) as string | null) ?? 'normal').toLowerCase();
  const aliases: Record<string, TestTier> = {
    normal: 'normal', fast: 'normal', all: 'all', full: 'all', exhaustive: 'exhaustive', sweep: 'exhaustive', e0: 'e0',
  };
  const tier = aliases[raw];
  if (!tier) {
    Juke.logger.error(`--tier=${raw}: expected normal, all, exhaustive or e0.`);
    throw new Juke.ExitCode(2);
  }
  return tier;
}

/** A predicate over unit-test type paths for a var declared in test type
 * bodies, by source scan: the nearest `<varName> = ...` line in the type's own
 * body or its closest ancestor test type's body decides, mirroring DM var
 * inheritance (so a `.../representative` subtype that sets the var back under
 * its parent wins). `isTrue` maps the declared value text to the answer; a type
 * with no declaration up its chain gets `fallback`. */
function declaredVarPredicate(varName: string, isTrue: (value: string) => boolean, fallback = false): (name: string) => boolean {
  const TYPE_DECL = /^\/datum\/unit_test\/[A-Za-z0-9_/]+$/;
  const VAR_LINE = new RegExp(`^\\s+${varName}\\s*=\\s*([A-Za-z0-9_]+)`);
  const declared = new Map<string, boolean>();
  for (const file of includedUnitTestFiles()) {
    let current: string | null = null;
    for (const line of fs.readFileSync(file, 'utf-8').split(/\r?\n/)) {
      const trimmed = line.trimEnd();
      if (TYPE_DECL.test(trimmed)) {
        current = trimmed;
        continue;
      }
      if (/^\S/.test(trimmed)) {
        current = null;
        continue;
      }
      const match = current ? VAR_LINE.exec(trimmed) : null;
      if (match && current) declared.set(current, isTrue(match[1]));
    }
  }
  return (name: string) => {
    for (let path = name; path.length > '/datum/unit_test'.length; path = path.slice(0, path.lastIndexOf('/'))) {
      const value = declared.get(path);
      if (value !== undefined) return value;
    }
    return fallback;
  };
}

/** Whether a unit-test type is in the exhaustive tier (its `tier` var). */
function exhaustiveTestPredicate(): (name: string) => boolean {
  return declaredVarPredicate('tier', (v) => v === 'TEST_TIER_EXHAUSTIVE');
}

/** Whether a unit-test type is a sweep test (`is_sweep_test`): it runs in every
 * shard and slices its own work through sweep_types()/sweep_owns(). */
function sweepTestPredicate(): (name: string) => boolean {
  return declaredVarPredicate('is_sweep_test', (v) => v === 'TRUE' || v === '1');
}

/** Whether a unit-test type is an E0 proof (its `tier` var is TEST_TIER_E0). */
function e0TestPredicate(): (name: string) => boolean {
  return declaredVarPredicate('tier', (v) => v === 'TEST_TIER_E0');
}

/** The E0 proofs belong to the `e0` tier alone: `all` does not include them. */
function tierIncludes(tier: TestTier, exhaustive: boolean, e0 = false): boolean {
  if (e0) return tier === 'e0';
  if (tier === 'e0') return false;
  if (tier === 'all') return true;
  return exhaustive ? tier === 'exhaustive' : tier === 'normal';
}

/** World params every dm-test world gets: the tier, and --profile-tests. */
function testWorldParams(get: any): Record<string, string> {
  const params: Record<string, string> = { 'test-tier': resolveTier(get) };
  if (get(ProfileTestsParameter)) params['test-profile'] = '1';
  // `tools/focused_test.sh --bless`: snapshot tests write their current rows over the recorded files
  // (code/tests/unit_tests/snapshot_files.dm) instead of failing.
  if (process.env.SNAPSHOT_BLESS === '1') {
    params['snapshot-bless'] = '1';
    Juke.logger.warn('SNAPSHOT_BLESS=1: snapshot tests rewrite their recorded files; review the diff before committing.');
  }
  // tools/focused_test.sh: one slice of a sweep per focused world (FOCUS_SHARD=index/count, 0-based; the sweep tests ask
  // sweep_owns()), and extra world params (WORLD_PARAMS=key=value&key=value). A sharded dm-test run sets its own shard params after this, so they win there.
  const slice = /^(\d+)\/(\d+)$/.exec(process.env.FOCUS_SHARD ?? '');
  if (slice) {
    params['shard-index'] = slice[1];
    params['shard-count'] = slice[2];
  }
  for (const pair of (process.env.WORLD_PARAMS ?? '').split('&')) {
    const eq = pair.indexOf('=');
    if (eq > 0) params[pair.slice(0, eq)] = pair.slice(eq + 1);
  }
  return params;
}

/** Resolves --domains/--affected/--incremental into an explicit test
 * selection (null = no filter), and reports what it picked. The tier is not
 * a selection: the world filters it (see resolveTier()). `--domains=a,b`
 * keeps only tests in those domains; `--affected` unions in every domain
 * touched by changed files. `--incremental` additionally drops eligible
 * sweeps whose inputs are unchanged since their last passing run (see
 * SWEEP_INCREMENTAL_SCOPE). CI and the merge-to-master run never pass these. */
function resolveTestSelection(get: any): string[] | null {
  const explicitDomains = new Set(get(DomainsParameter) as string[]);
  const affected = get(AffectedParameter) as boolean;
  const incremental = get(IncrementalParameter) as boolean;
  if (!explicitDomains.size && !affected && !incremental) return null;

  const domains = new Set(explicitDomains);
  if (affected) {
    const touched = affectedDomains();
    if (!touched.size) {
      Juke.logger.warn('--affected: no changed files found against master; running the whole tier.');
    }
    for (const d of touched) domains.add(d);
  }

  const skips = incremental ? incrementalSkips() : null;
  const all = enumerateUnitTestsWithDomain();
  const selected = all
    .filter((t) => (domains.size ? domains.has(t.domain) : true))
    .filter((t) => !skips?.has(t.name))
    .map((t) => t.name);

  Juke.logger.info(
    `Test selection: ${domains.size ? `domains=${[...domains].join(',')}` : 'all domains'}`
      + `${incremental ? ', incremental' : ''} -> ${selected.length}/${all.length} test(s).`,
  );
  return selected;
}

// ---------------------------------------------------------------------------
// Sharded dm-test (`dm-test --shards=N`): one compile, N DreamDaemon worlds,
// merged into one result. See doc/testing.md "Sharded sweeps".

/**
 * Type-sweep tests, excluded from the bin-packer below: sweep_types()
 * already spreads each one's cost evenly across every shard's world, so
 * pinning one to a single shard (as if it were a normal test) would both
 * double-count its historical duration in that shard's load estimate and
 * under-count it everywhere else. They are found by source scan
 * (sweepTestPredicate(), each test's `is_sweep_test` var), so there is no
 * hand-kept list to fall out of sync.
 */

const SHARD_DIR = 'data/test-shards';

/** Every `/datum/unit_test/...` type declared under code/tests/unit_tests,
 * by scanning source (a bare `/datum/unit_test/foo` line, not a proc/var
 * line under it) rather than booting a world -- used to seed shard
 * assignment for tests with no historical duration yet (new tests, or a
 * fresh checkout with no data/test-runs/ history). */
function enumerateUnitTestTypes(): string[] {
  // A bare `/datum/unit_test/foo` line, or a `/datum/unit_test/foo/Run()`
  // definition (plenty of tests have only the latter). Types that aren't
  // tests (abstract parents) are harmless: the world skips them.
  const TYPE_DECL = /^(\/datum\/unit_test\/[A-Za-z0-9_/]+?)(?:\/Run\(\))?$/;
  const names = new Set<string>();
  for (const file of includedUnitTestFiles()) {
    for (const line of fs.readFileSync(file, 'utf-8').split(/\r?\n/)) {
      const match = TYPE_DECL.exec(line.trim());
      if (match) names.add(match[1]);
    }
  }
  return [...names];
}

/** Greedy bin-packing of every known non-sweep test onto `shardCount`
 * shards by measured duration, heaviest first onto the currently lightest
 * shard. The durations come from the shared history (lib/suite_runner.ts,
 * under E:/fluff-cache, so a fresh pool worktree has them too), then from this
 * worktree's last 30 stored runs for what the history lacks. A test with no
 * record weighs the median of the known ones. */
function assignTestShards(shardCount: number, selection: Set<string> | null, tier: TestTier): string[][] {
  const durations = readDurations();
  const shared = durations.size;
  const isSweep = sweepTestPredicate();
  // Each test's newest recorded duration, from the last 30 runs: the newest
  // run alone is often a focused run of a handful of tests, or a normal-tier
  // run that never ran the exhaustive tests an `--tier=all` run has to place.
  const runs = listRuns(TEST_RUNS_DIR);
  for (let i = runs.length - 1; i >= Math.max(runs.length - 30, 0); i--) {
    let run: TestRun;
    try {
      run = readJson<TestRun>(runs[i]);
    } catch {
      continue;
    }
    for (const [name, entry] of Object.entries(run.tests)) {
      if (!durations.has(name) && !isSweep(name) && entry.status !== 2 && entry.duration_ds) durations.set(name, entry.duration_ds);
    }
  }
  // Only test types the source scan finds: a run record also holds synthetic
  // entries (the harness's own checks), which no world could run.
  const known = new Set<string>();
  for (const name of enumerateUnitTestTypes()) {
    if (!isSweep(name)) known.add(name);
  }
  if (selection) for (const name of [...known]) if (!selection.has(name)) known.delete(name);
  const isExhaustive = exhaustiveTestPredicate();
  const isE0 = e0TestPredicate();
  for (const name of [...known]) if (!tierIncludes(tier, isExhaustive(name), isE0(name))) known.delete(name);
  const DEFAULT_WEIGHT_DS = 5; // ~0.5s: most non-sweep tests are quick; used only when there is no history at all
  const { shards, loads, unknown } = packShards([...known], shardCount, durations, DEFAULT_WEIGHT_DS);
  Juke.logger.info(
    `dm-test: shard balance by measured time: ${known.size - unknown}/${known.size} tests have a duration (${shared} in the shared history); `
      + `projected load per shard ${loads.map((l) => `${Math.round(l / 10)}s`).join('/')}.`,
  );
  return shards;
}

type ShardRun = WorldRun & { index: number; logDir: string };

/** Boots one shard's world through runIsolatedTestWorld(): its own run slot
 * (data/runs/runN lock + directory), .dmb/.rsc copy, free TCP port, log
 * directory and results file, so N shards -- and anyone else's test worlds in
 * the same worktree -- never share a path or port. A machine-wide dd-slot
 * (lib/dd_slot.ts) is also taken when DD_SLOT_BASE configures a shared
 * DreamDaemon budget; without one, the dd-slot fallback is per-worktree with
 * only two non-priority slots, which would serialize a 4-shard run. */
/** The per-shard DreamDaemon watchdog backstop, in minutes. Each shard does
 * roughly 1/shardCount of the work (sweeps self-divide via sweep_types(),
 * other tests are bin-packed), so the backstop scales down with shard count --
 * sqrt rather than linear, since boot overhead and a still-heavy slice don't
 * shrink that fast. A whole-tier run (no --focus/--select/--affected) gets a
 * much larger base: the normal tier on 4 shards took up to 34 min per shard on
 * a contended machine (2026-10-04), past the old 23 min default. Floored at 12
 * minutes; DD_WATCHDOG_MINUTES (lib/byond.ts) overrides it. */
function shardWatchdogMinutes(shardCount: number, wholeTier: boolean): number {
  const base = wholeTier ? 120 : 45;
  return Math.max(base / Math.sqrt(shardCount), 12);
}

async function runShardWorld(
  dmbFile: string,
  dmVersion: string | null,
  shardIndex: number,
  shardCount: number,
  testsFile: string,
  priority: boolean,
  worldParams: Record<string, string>,
  linkFrom: string,
  compiledOutput: CompiledOutput,
  wholeTier: boolean,
  worldSlot: HeldSlot | null | undefined,
): Promise<ShardRun> {
  const tag = `shard${shardIndex}`;
  fs.mkdirSync('data/bench', { recursive: true });
  const sampler = new ProcessSampler(`data/bench/process-${tag}.json`);
  const ddSlot = process.env.DD_SLOT_BASE ? await acquireDdSlot(priority) : null;
  const shardWatchdogMs = Math.round(shardWatchdogMinutes(shardCount, wholeTier) * 60 * 1000);
  try {
    const run = await runIsolatedTestWorld(
      dmbFile,
      dmVersion,
      {
        'shard-index': String(shardIndex),
        'shard-count': String(shardCount),
        'shard-tests': testsFile,
        ...worldParams,
      },
      null,
      { watchdogTimeoutMs: shardWatchdogMs, sampler, label: `${tag} of ${shardCount}`, linkFrom, compiledOutput, worldSlot },
    );
    return { ...run, index: shardIndex };
  } finally {
    ddSlot?.release();
  }
}

function statusPriority(status: number): number {
  if (status === 1) return 2; // failed: always wins
  if (status === 0) return 0; // passed: loses to anything else recorded
  return 1; // skipped
}

/** Merges every shard's results into one summary. A sweep test's entries
 * (one per shard, each its own slice) sum durations/runtimes/tick counts and
 * take the worst status; a non-sweep test should only ever appear in the one
 * shard it was assigned to, but is merged the same defensive way. */
function mergeShardResults(runs: ShardRun[]): {
  results: Record<string, UnitTestEntry>;
  clean: boolean;
  totalCpuSeconds: number;
} {
  const merged: Record<string, UnitTestEntry> = {};
  let clean = true;
  let totalCpuSeconds = 0;
  for (const run of runs) {
    if (!run.clean) clean = false;
    totalCpuSeconds += run.process?.cpu_seconds ?? 0;
    if (!run.results) continue;
    for (const [name, entry] of Object.entries(run.results)) {
      const existing = merged[name];
      if (!existing) {
        merged[name] = { ...entry };
        continue;
      }
      const existingWins = statusPriority(existing.status) >= statusPriority(entry.status);
      merged[name] = {
        status: existingWins ? existing.status : entry.status,
        message: existingWins ? existing.message : entry.message,
        name,
        duration_ds: (existing.duration_ds ?? 0) + (entry.duration_ds ?? 0),
        runtimes: (existing.runtimes ?? 0) + (entry.runtimes ?? 0),
        ticks:
          existing.ticks && entry.ticks
            ? {
                samples: existing.ticks.samples + entry.ticks.samples,
                overruns: existing.ticks.overruns + entry.ticks.overruns,
                max: Math.max(existing.ticks.max, entry.ticks.max),
              }
            : (entry.ticks ?? existing.ticks),
      };
    }
  }
  return { results: merged, clean, totalCpuSeconds };
}

/** Writes a test-name list under a directory private to this process, so two
 * dm-test invocations in one worktree never overwrite each other's lists. */
function writeRunList(name: string, names: string[]): string {
  const dir = `${SHARD_DIR}/${process.pid}`;
  fs.mkdirSync(dir, { recursive: true });
  const file = `${dir}/${name}`;
  fs.writeFileSync(file, names.length ? `${names.join('\n')}\n` : '');
  return file;
}

/** Default `dm-test` shard count: cores minus one (leave one for the rest of
 * the machine), capped at 4 -- past that, per-world boot overhead and the
 * heaviest single test dominate. TEST_SHARDS overrides it. */
function defaultShardCount(): number {
  const env = Number(process.env.TEST_SHARDS);
  if (Number.isInteger(env) && env >= 1) return env;
  return Math.min(Math.max(os.cpus().length - 1, 1), 4);
}

/** The `--shards=N` path for DmTestTarget: compiles once, boots N worlds in
 * parallel on the same .dmb (each in its own run slot and port), and merges
 * their results into one data/test-runs/ record. */
async function runSharded(shardCount: number, get: any): Promise<void> {
  reportFocus();
  const compiledOutput = await compileDerived(`${DME_NAME}.test.dme`, get, TEST_DEFINES);
  const priority = process.env.DD_PRIORITY === '1';
  const tier = resolveTier(get);
  const worldParams = testWorldParams(get);
  const selection = resolveTestSelection(get);
  const selectionSet = selection ? new Set(selection) : null;
  if (selection) worldParams['test-select'] = writeRunList('select.txt', selection);
  // A whole-tier run is the full suite: it may hold every test_world slot (four by default; focused runs and selections hold two,
  // lib/machine_slots.ts roleCap()) and its shards sweep staleness periodically instead of in full at every test end.
  const wholeTier = !selection;
  const groupMax = slotRoleSize('test_world', shardCount, { suite: wholeTier ? true : undefined });
  if (groupMax > 0 && groupMax < shardCount) {
    Juke.logger.info(`dm-test: ${shardCount} shards asked for, but this run may hold only ${groupMax} test_world slot(s): using ${groupMax}.`);
    shardCount = groupMax;
  }
  if (wholeTier || process.env.TEST_STALENESS === 'periodic') {
    const staleness = suiteStalenessParams(process.env, worldParams);
    Object.assign(worldParams, staleness);
    Juke.logger.info(`dm-test: staleness ${worldParams.staleness ?? 'full'}${worldParams['staleness-full-every'] ? `, a full sweep every ${worldParams['staleness-full-every']} tests and after the last one` : ''}.`);
  }
  const assignment = assignTestShards(shardCount, selectionSet, tier);
  // One assignment file for every shard ("path<TAB>shard" per line): a world
  // runs what's assigned to it, and places any test the file doesn't name by
  // a hash of its path (test_shard_of_unlisted()), so none is skipped.
  const assignmentFile = writeRunList(
    `shard-assignment-${shardCount}.txt`,
    assignment.flatMap((names, i) => names.map((name) => `${name}\t${i}`)),
  );
  const testFiles = assignment.map(() => assignmentFile);
  Juke.logger.info(
    `dm-test --shards=${shardCount} --tier=${tier}: `
      + `${assignment.map((a, i) => `shard ${i}: ${a.length} test(s)`).join(', ')}, `
      + `plus every sweep test in the tier in each shard${selection ? ' that matches the selection' : ''}.`,
  );
  const watchdogMinutes = shardWatchdogMinutes(shardCount, wholeTier);
  const started = Date.now();
  // One private copy of the build for this run (a concurrent recompile in this
  // worktree must not swap the binary under running worlds). Each shard then
  // stages independent writable files so runtime archive changes stay private.
  const privateBase = `${DME_NAME}.test.shards-${process.pid}`;
  if (compiledOutput.kind === 'conventional') {
    copyWritableRuntimePair(compiledOutput, privateBase);
  }
  let runs: ShardRun[];
  // The shards' one declaration bake, made before their slots are taken (the bake world takes a test_world slot of its own); each
  // shard's runIsolatedTestWorld() then finds it made.
  await ensureDeclareBake(`${DME_NAME}.test.dmb`, get(DmVersionParameter), compiledOutput);
  // All the shards' test_world slots at once (one queue entry): a shard never waits for a slot while its siblings hold theirs, so two
  // sharded runs cannot each hold part of the budget. A slot goes back as its shard's world ends.
  const worldSlots: (HeldSlot | null)[] = await acquireSlotGroup('test_world', shardCount, `dm-test ${shardCount} shards`, (m) => Juke.logger.info(m), { suite: wholeTier ? true : undefined });

  // [] = the class is off or a parent holds the slots (null: no slot needed). A group smaller than the shard count (the suite cap,
  // SLOTS_SUITE_MAX_WORLDS) leaves the later shards undefined: each takes its own slot, in queue order, when it boots.
  if (worldSlots.length === 0) for (let i = 0; i < shardCount; i++) worldSlots.push(null);
  try {
    runs = await Promise.all(
      Array.from({ length: shardCount }, (_, i) =>
        runShardWorld(
          `${DME_NAME}.test.dmb`,
          get(DmVersionParameter),
          i,
          shardCount,
          testFiles[i],
          priority,
          worldParams,
          privateBase,
          compiledOutput,
          wholeTier,
          worldSlots[i],
        )),
    );
  } finally {
    for (const slot of worldSlots) slot?.release();
    if (compiledOutput.kind === 'conventional') {
      await removeDerivedArtifacts(`${privateBase}.dmb`);
      await removeDerivedArtifacts(`${privateBase}.rsc`);
    }
  }
  const wallSeconds = (Date.now() - started) / 1000;
  for (const run of runs) {
    // What one world costs the machine (the shard count and slot budget are sized from this): peak memory and CPU of the DreamDaemon.
    if (run.process) {
      Juke.logger.info(
        `Shard ${run.index} process: peak ${Math.round(run.process.peak_private_mb)} MB private / ${Math.round(run.process.peak_working_set_mb)} MB working set, `
          + `${Math.round(run.process.cpu_seconds)} CPU-s in ${Math.round(run.process.wall_seconds)}s (${(run.process.cpu_seconds / Math.max(run.process.wall_seconds, 1)).toFixed(2)} cores).`,
      );
    }
  }
  const notRun: Record<number, string[]> = {};
  const isSweepName = sweepTestPredicate();
  for (const run of runs) {
    if (!run.results && run.salvaged) {
      // The world died before writing its results: what its log finished stands as its results, and every assigned test without
      // one is listed as never run (the run is not clean either way).
      run.results = run.salvaged.results as Record<string, UnitTestEntry>;
      notRun[run.index] = neverRan(assignment[run.index], run.salvaged);
    }
    if (run.killedByWatchdog) {
      const done = run.salvaged ? Object.keys(run.salvaged.results).length : 0;
      Juke.logger.error(
        `Shard ${run.index}: the DreamDaemon watchdog force-killed this world for running past its `
          + `${Math.round(watchdogMinutes)}min hard timeout or a stalled log (DD_WATCHDOG_MINUTES raises both; DD_STALL_MINUTES=0 turns the stall check off). `
          + (run.salvaged
            ? `${done} test result(s) were salvaged from its log (${run.salvaged.position ? `it had reached ${run.salvaged.position.index} of ${run.salvaged.position.total}` : 'position unknown'}; `
              + `in flight: ${run.salvaged.inFlight ?? 'none'}); ${notRun[run.index]?.length ?? 0} assigned test(s) never ran.`
            : 'No results were captured.'),
      );
    }
    const missing = notRun[run.index];
    if (missing?.length) {
      const list = `${SHARD_DIR}/${process.pid}/shard${run.index}-never-ran.txt`;
      fs.writeFileSync(list, `${missing.join('\n')}\n`);
      Juke.logger.error(`Shard ${run.index}: ${missing.length} test(s) NEVER RAN (the first of them was running when the world died): ${missing.slice(0, 15).join(', ')}${missing.length > 15 ? ', ...' : ''} (all in ${list}; kept with the shard lists).`);
    }
    if (!run.clean) {
      Juke.logger.error(`Shard ${run.index} (logs in ${run.logDir}) was not clean:`);
      printLogTails(run.logDir, 40);
      reportBootGate(run.logDir);
    }
  }
  const { results, clean, totalCpuSeconds } = mergeShardResults(runs);
  recordSweepHashes(results);
  const recorded = recordDurations(measuredDurations(results, isSweepName));
  if (recorded) Juke.logger.info(`dm-test: ${recorded} test durations in the shared history for the next run's shard balance.`);
  const record = testRunRecord(
    runIdentity(get(LabelParameter)),
    get(LabelParameter),
    [...TEST_DEFINES, ...get(DefineParameter)],
    clean,
    wallSeconds,
    results,
    compiledOutput.provenance ?? null,
  );
  record.compiler_receipts = runs.map((run) => run.compilerReceipt);
  if (Object.keys(notRun).length) Object.assign(record, { never_ran: notRun, salvaged_shards: runs.filter((r) => r.salvaged).map((r) => r.index) });
  writeJson(`${TEST_RUNS_DIR}/${record.id}.json`, record);
  const shardTimes = runs.map((r) => `${Math.round(r.durationSeconds)}s`).join('/');
  // A shard that wrote no results lost every test assigned to it: say so in
  // the summary, so its counts can't read as a complete run.
  const lost = runs.filter((r) => !r.results).map((r) => r.index);
  const partial = runs.filter((r) => notRun[r.index]).map((r) => r.index);
  if (lost.length) {
    Juke.logger.error(
      `Shard(s) ${lost.join(', ')} wrote no results: their assigned tests did not run, and the counts below `
        + 'cover only the other shards.',
    );
  }
  if (partial.length) {
    Juke.logger.error(
      `Shard(s) ${partial.join(', ')} were killed: the counts below include what they finished, and ${partial.reduce((n, i) => n + notRun[i].length, 0)} assigned test(s) never ran.`,
    );
  }
  Juke.logger.info(
    `Unit-test summary (${shardCount} shards, tier ${tier}${lost.length ? `, ${lost.length} SHARD(S) LOST` : ''}${partial.length ? `, ${partial.length} SHARD(S) KILLED` : ''}): `
      + `${record.counts.passed} passed, ${record.counts.failed} failed, `
      + `${record.counts.skipped} skipped in ${Math.round(wallSeconds)}s wall (shards ${shardTimes}) / `
      + `~${Math.round(totalCpuSeconds)}s summed CPU (saved ${TEST_RUNS_DIR}/${record.id}.json).`,
  );
  console.log(testHotspots(results, 20));
  for (const name of record.failed) {
    Juke.logger.error(`FAILED ${name}: ${results[name].message ?? ''}`);
  }
  // Keep this run's shard lists beside its record, so a failure that depends on
  // what else ran in its world can be rerun with the same set of tests
  // (`dm-test --focus=` the shard's list; the world orders tests by priority).
  const keptLists = `${SHARD_DIR}/${record.id}`;
  fs.rmSync(keptLists, { recursive: true, force: true });
  fs.renameSync(`${SHARD_DIR}/${process.pid}`, keptLists);
  if (record.failed.length) Juke.logger.info(`Each shard's test list is kept in ${keptLists}.`);
  await removeDerivedArtifacts(`${DME_NAME}.test.dme`);
  if (!clean) {
    Juke.logger.error('Sharded test run was not clean, exiting');
    throw new Juke.ExitCode(1);
  }
}

/** Sequential normal suite, issued by the compiled runtime, never a source scanner. */
async function runSuiteBatches(get: any, batchSize: number, generalized = false, capturedRun?: CapturedCompiledRun): Promise<void> {
  const tier = resolveTier(get);
  if ((!generalized && tier !== 'normal') || focusedTestNames(get) || get(ShardsParameter) !== undefined && get(ShardsParameter) !== null || get(DomainsParameter)?.length
      || get(AffectedParameter) || get(IncrementalParameter)) throw new Error('batch suites require an unfiltered tier; normal-batches requires normal');
  const resumePath = get(generalized ? SuiteResumeParameter : NormalResumeParameter);
  const resume = resumePath ? (generalized ? loadSuiteResume<IsolatedRun> : loadNormalResume<IsolatedRun>)(resumePath,
    String(get(generalized ? SuiteResumeSha256Parameter : NormalResumeSha256Parameter) ?? ''), batchSize) : null;
  if (resume && resume.plan.tier !== tier) throw new Error('resume tier differs from requested suite');
  if (resume && (JSON.stringify([...TEST_DEFINES, ...get(DefineParameter)]) !== JSON.stringify(resume.checkpoint.compilation.orderedDefines) || compilerMode() !== resume.checkpoint.compilation.requestedBackend || get(DmVersionParameter))) throw new Error('historical resume requires identical ordered defines/backend and no compiler-version override');
  const output = resume?.output ?? capturedRun?.output ?? await compileDerived(`${DME_NAME}.test.dme`, get, TEST_DEFINES);
  const id = runIdentity(generalized ? 'suite-batches' : 'normal-batches');
  const evidenceFile = `data/${generalized ? 'suite' : 'normal-suite'}/${id.id}-${randomUUID()}.json`;
  const evidence: { schema: number; status: string; compilation: unknown; nativeOutput?: CompiledOutput; batchSize: number; inventory?: IsolatedRun; plan?: { path: string | null; sha256: string | null; eligibleOrder: string[]; observedOrderDiffers: boolean };
    batches: { requested: string[]; run: IsolatedRun }[]; continuation?: unknown; inputClosureAuthenticated: false; selectionProtocol: string; capturedCompiledOutput?: unknown; compilation_performed: boolean; error?: string } = {
    schema: 1, status: 'issuing_inventory', batchSize, capturedCompiledOutput: capturedRun?.evidence, compilation_performed: !resume && !capturedRun, compilation: output.provenance ?? null, nativeOutput: output.kind === 'native_pair' ? output : undefined,
    batches: resume ? [...resume.completed] : [], inputClosureAuthenticated: false,
    selectionProtocol: generalized ? 'suite-select-v1' : 'normal-select-v1',
    continuation: resume ? { checkpoint: resume.checkpointPath, sha256: resume.checkpointSha256, scope: 'historical same compiled generation; current source closure is not authenticated' } : undefined };
  writeJson(evidenceFile, evidence);
  try {
    const issued = resume?.inventory ?? await runIsolatedTestWorld(`${DME_NAME}.test.dmb`, get(DmVersionParameter), { 'test-tier': tier }, null,
      { compiledOutput: output, capturedRun, issueInventory: true, watchdogTimeoutMs: 300_000, label: `${tier} inventory` });
    evidence.inventory = issued; writeJson(evidenceFile, evidence);
    if (!issued.clean || issued.killedByWatchdog || !issued.inventory || !issued.runtimeIdentity) throw new Error(`${tier} runtime inventory admission failed`);
    if (issued.inventory.tier !== tier) throw new Error('runtime issued another suite tier');
    let plan = resume?.plan ?? issued.inventory;
    const previousPath = get(NormalPlanParameter);
    if (previousPath) {
      const expectedHash = get(NormalPlanSha256Parameter);
      const bytes = fs.readFileSync(previousPath);
      const actualHash = createHash('sha256').update(bytes).digest('hex');
      if (!expectedHash || actualHash !== String(expectedHash).toLowerCase()) throw new Error('captured plan SHA256 missing/differs');
      const previous = JSON.parse(bytes.toString('utf8')) as { inventory?: IsolatedRun; batchSize?: number };
      if (!previous.inventory?.inventory || previous.batchSize !== batchSize) throw new Error('captured plan lacks issued inventory or identical batch size');
      plan = bindSuitePlan(issued.inventory, previous.inventory.inventory);
    }
    evidence.plan = { path: previousPath ?? resume?.originalPlan?.path ?? null, sha256: previousPath ? String(get(NormalPlanSha256Parameter)).toLowerCase() : resume?.originalPlan?.sha256 ?? null,
      eligibleOrder: plan.eligible, observedOrderDiffers: JSON.stringify(plan.eligible) !== JSON.stringify(issued.inventory.eligible) };
    const batches = suiteBatches(plan, batchSize);
    evidence.status = 'running'; writeJson(evidenceFile, evidence);
    for (let index = evidence.batches.length; index < batches.length; index++) {
      const requested = batches[index];
      const run = await runIsolatedTestWorld(`${DME_NAME}.test.dmb`, get(DmVersionParameter), { 'test-tier': tier }, requested,
        { compiledOutput: output, capturedRun, exactBatch: true, onPreparedOutput: resume ? (dmb) => verifyResumeAcquiredPair(resume.checkpoint, dmb) : undefined,
          watchdogTimeoutMs: 300_000, label: `${tier} batch${index + 1}/${batches.length}` });
      evidence.batches.push({ requested, run }); writeJson(evidenceFile, evidence);
      if (!sameSuiteRuntime(run.runtimeIdentity, issued.runtimeIdentity)) throw new Error('DreamDaemon identity/security changed');
      if (!run.results || run.killedByWatchdog) throw new Error('batch exited without complete results');
      recordTestRun(run, `${tier}-batch${index + 1}`, get(DefineParameter));
    }
    if (resume) loadSuiteResume<IsolatedRun>(resume.checkpointPath, resume.checkpointSha256, batchSize);
    const union = exactSuiteUnion(plan, evidence.batches.map(({ requested, run }) => ({ requested, results: run.results })));
    if (evidence.batches.some(({ run }) => !run.clean)
        || Object.values(union.tests).some(row => !suiteRowSucceeded(row))
        || union.frameworkFindings.some(row => !suiteRowSucceeded(row))) throw new Error(`${tier} suite contains test/runtime/framework failures`);
    evidence.status = 'passed';
  } catch (error) {
    evidence.status = 'failed'; evidence.error = String(error); throw error;
  } finally {
    try { capturedRun?.verifyRetained(); }
    catch (error) { evidence.status = 'failed'; evidence.error = String(error); throw error; }
    finally { writeJson(evidenceFile, evidence); }
    if (!resume && !capturedRun) await removeDerivedArtifacts(`${DME_NAME}.test.dme`);
  }
}

export const DmTestTarget = new Juke.Target({
  parameters: [
    DefineParameter,
    DmVersionParameter,
    WarningParameter,
    NoWarningParameter,
    LabelParameter,
    FocusParameter,
    ShardsParameter,
    NormalBatchesParameter,
    SuiteBatchesParameter,
    SuiteResumeParameter,
    SuiteResumeSha256Parameter,
    FocusedCompiledOutputParameter,
    FocusedCompiledOutputSha256Parameter,
    SuiteCompiledOutputParameter,
    SuiteCompiledOutputSha256Parameter,
    NormalResumeParameter,
    NormalResumeSha256Parameter,
    NormalPlanParameter,
    NormalPlanSha256Parameter,
    DomainsParameter,
    TierParameter,
    AffectedParameter,
    IncrementalParameter,
    ExhaustiveParameter,
    ProfileTestsParameter,
  ],
  dependsOn: ({ get }) => get(NormalResumeParameter) || get(SuiteResumeParameter) || get(FocusedCompiledOutputParameter) || get(SuiteCompiledOutputParameter) ? [] : [
    get(DefineParameter).includes('ALL_MAPS') && DmMapsIncludeTarget,
    nativeDefaultCompiler() && DmbcTarget,
    IconRepackTarget, // tests boot the world, which uses the .rsc
    ValidateDmeTarget, // catch missing includes before compiling
    VerdigrisLaneTarget, // tests boot the world, which loads the FFI lib
    MapBoundsTarget, // tests boot the world, which reads template bounds
  ],
  executes: async ({ get }) => {
    const normalBatches = get(NormalBatchesParameter);
    const suiteBatchCount = get(SuiteBatchesParameter);
    const suiteCapturedPath = get(SuiteCompiledOutputParameter);
    const suiteCapturedSha = get(SuiteCompiledOutputSha256Parameter);
    if (suiteCapturedSha && !suiteCapturedPath) throw new Error('suite-compiled-output-sha256 requires suite-compiled-output');
    if (suiteCapturedPath && (!suiteCapturedSha || normalBatches == null && suiteBatchCount == null
        || focusedTestNames(get) || get(FocusedCompiledOutputParameter) || get(FocusedCompiledOutputSha256Parameter)
        || get(NormalResumeParameter) || get(NormalResumeSha256Parameter) || get(SuiteResumeParameter) || get(SuiteResumeSha256Parameter)
        || get(NormalPlanParameter) || get(NormalPlanSha256Parameter) || get(DmVersionParameter)
        || get(WarningParameter).length || get(NoWarningParameter).length)) {
      throw new Error('Captured suite output requires a fresh batch inventory, without focus/resume/plan/compiler-policy overrides.');
    }
    const suiteCapturedRun = suiteCapturedPath ? loadFocusedCompiledOutput(suiteCapturedPath, suiteCapturedSha, compilerMode(), [...TEST_DEFINES, ...get(DefineParameter)]) : undefined;
    const capturedPath = get(FocusedCompiledOutputParameter);
    const capturedSha = get(FocusedCompiledOutputSha256Parameter);
    if (capturedSha && !capturedPath) throw new Error('focused-compiled-output-sha256 requires focused-compiled-output');
    if (capturedPath && (!capturedSha || !focusedTestNames(get)?.length || normalBatches != null || suiteBatchCount != null
        || get(NormalResumeParameter) || get(SuiteResumeParameter) || get(NormalPlanParameter)
        || get(DmVersionParameter) || get(WarningParameter).length || get(NoWarningParameter).length
        || get(ShardsParameter) != null && get(ShardsParameter) !== 1)) {
      throw new Error('Captured output requires a pinned focused single-world run, without batch/resume/compiler-policy overrides.');
    }
    const capturedRun = capturedPath ? loadFocusedCompiledOutput(capturedPath, capturedSha, compilerMode(), [...TEST_DEFINES, ...get(DefineParameter)]) : undefined;
    if (suiteBatchCount != null && normalBatches != null) throw new Error('suite-batches and normal-batches are exclusive');
    if (get(SuiteResumeSha256Parameter) && !get(SuiteResumeParameter)) throw new Error('suite-resume-sha256 requires suite-resume');
    if (get(SuiteResumeParameter) && (suiteBatchCount == null || get(NormalResumeParameter) || get(NormalPlanParameter))) throw new Error('suite-resume requires suite-batches and forbids other resume/plan options');
    if (suiteBatchCount != null && get(NormalResumeParameter)) throw new Error('suite-batches requires suite-resume, not normal-resume');
    if (get(NormalResumeSha256Parameter) && !get(NormalResumeParameter)) throw new Error('normal-resume-sha256 requires normal-resume');
    if (get(NormalResumeParameter) && (normalBatches == null || get(NormalPlanParameter))) throw new Error('normal-resume requires normal-batches and forbids normal-plan');
    if (get(NormalPlanSha256Parameter) && !get(NormalPlanParameter)) throw new Error('normal-plan-sha256 requires normal-plan');
    if (get(NormalPlanParameter) && normalBatches == null && suiteBatchCount == null) throw new Error('normal-plan requires a batch runner');
    if (suiteBatchCount != null) {
      if (!Number.isInteger(suiteBatchCount) || suiteBatchCount < 1 || suiteBatchCount > 32) throw new Error('suite-batches must be1..32');
      await runSuiteBatches(get, suiteBatchCount, true, suiteCapturedRun);
      return;
    }
    if (normalBatches !== null && normalBatches !== undefined) {
      if (!Number.isInteger(normalBatches) || normalBatches < 1 || normalBatches > 32) throw new Error('normal-batches must be1..32');
      await runSuiteBatches(get, normalBatches, false, suiteCapturedRun);
      return;
    }
    const focus = focusedTestNames(get);
    // Sharded by default (defaultShardCount()); --shards=1 is the single-world
    // mode, --shards=0 sizes from free dd-slots. A --focus run is one world:
    // it's a handful of tests, so extra boots would only cost time.
    const requestedShards = get(ShardsParameter);
    let shardCount = focus
      ? 1
      : requestedShards === 0
        ? pickAutoShardCount()
        : Math.max(requestedShards ?? defaultShardCount(), 1);
    // More shards than the machine runs test worlds at once would only queue: clamp, so the group of slots can be satisfied.
    const worldBudget = slotCapacity('test_world');
    if (worldBudget > 0 && shardCount > worldBudget) {
      Juke.logger.info(`dm-test: ${shardCount} shards asked for, but at most ${worldBudget} test worlds run at once on this machine (SLOTS_TEST_WORLD): using ${worldBudget}.`);
      shardCount = worldBudget;
    }
    if (shardCount > 1) {
      await runSharded(shardCount, get);
      return;
    }
    reportFocus(focus);
    const compiledOutput = capturedRun?.output ?? await compileDerived(`${DME_NAME}.test.dme`, get, TEST_DEFINES);
    const selection = resolveTestSelection(get);
    const worldParams = testWorldParams(get);
    if (selection) worldParams['test-select'] = writeRunList('select.txt', selection);
    if (!focus) Juke.logger.info(`dm-test: single world, tier ${worldParams['test-tier']}.`);
    const run = await runIsolatedTestWorld(`${DME_NAME}.test.dmb`, get(DmVersionParameter), worldParams, focus, { compiledOutput, capturedRun });
    fs.rmSync(`${SHARD_DIR}/${process.pid}`, { recursive: true, force: true });
    if (!run.clean) {
      printLogTails(run.logDir, run.killedByWatchdog ? 40 : 80);
      reportBootGate(run.logDir);
      // The state guard (unit_test_globals_guard()): globals an earlier test left changed, the usual cause of a
      // failure that shows only in a long run.
      try {
        const leaks = fs.readFileSync(`${run.logDir}/tests.log`, 'utf-8').split(/\r?\n/).filter((l) => l.includes('STATE LEAK'));
        if (leaks.length) {
          Juke.logger.warn(`State guard: ${leaks.length} global(s) left changed by a test (suspects for an order-dependent failure):`);
          console.error(leaks.slice(0, 30).join('\n'));
        }
      } catch {
        // no tests.log
      }
    }
    recordTestRun(run, get(LabelParameter), get(DefineParameter));
    // Native keeps the manifest and pair. DreamMaker may drop the
    // manifest while retaining the pair for content-hash reuse.
    // KEEP_DERIVED_DME=1 (tools/focused_test.sh --split-slow): a second dm-test shares this .dmb and re-reads the
    // derived .dme for its compile-hash check; deleting it under that run would fail its cache hit.
    if (!capturedRun && process.env.KEEP_DERIVED_DME !== '1') await removeDerivedArtifacts(`${DME_NAME}.test.dme`);
    if (!run.clean) {
      Juke.logger.error('Test run was not clean, exiting');
      throw new Juke.ExitCode(1);
    }
    console.log(run.cleanText);
  },
});

/**
 * Runs the suite several times on one build and sorts failures into
 * consistent and flaky. `--runs` defaults to 3.
 */
export const TestRepeatTarget = new Juke.Target({
  parameters: [DefineParameter, DmVersionParameter, WarningParameter, NoWarningParameter, RunsParameter],
  dependsOn: () => [nativeDefaultCompiler() && DmbcTarget, IconRepackTarget, ValidateDmeTarget, VerdigrisLaneTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    const runs = Math.max(get(RunsParameter) ?? 3, 1);
    reportFocus();
    await compileDerived(`${DME_NAME}.test.dme`, get, TEST_DEFINES);
    const outcomes: Record<string, number[]> = {};
    for (let i = 1; i <= runs; i++) {
      Juke.logger.info(`Test repeat ${i}/${runs}`);
      const run = await runTestWorld(`${DME_NAME}.test.dmb`, get(DmVersionParameter), {}, false);
      recordTestRun(run, `repeat${i}of${runs}`, get(DefineParameter));
      for (const [name, result] of Object.entries(run.results ?? {})) {
        (outcomes[name] ??= []).push(result.status);
      }
    }
    // See the matching comment in DmTestTarget: keep the .dmb/.rsc for reuse.
    await removeDerivedArtifacts(`${DME_NAME}.test.dme`);
    const consistent = Object.entries(outcomes).filter(([, s]) => s.length === runs && s.every((v) => v === 1));
    const flaky = Object.entries(outcomes).filter(([, s]) => s.includes(1) && !s.every((v) => v === 1));
    Juke.logger.info(`Across ${runs} runs: ${consistent.length} consistent failure(s), ${flaky.length} flaky test(s).`);
    for (const [name] of consistent) console.log(`  always fails  ${name}`);
    for (const [name, s] of flaky) console.log(`  flaky ${s.filter((v) => v === 1).length}/${s.length}   ${name}`);
    if (consistent.length || flaky.length) throw new Juke.ExitCode(1);
  },
});

/** Prints new, fixed and shared failures between two stored test runs. */
function compareTestRuns(base: TestRun, head: TestRun): { newFailures: string[] } {
  const baseFailed = new Set(base.failed);
  const headFailed = new Set(head.failed);
  const newFailures = head.failed.filter((t) => !baseFailed.has(t));
  const fixed = base.failed.filter((t) => !headFailed.has(t));
  const shared = head.failed.filter((t) => baseFailed.has(t));
  const missing = Object.keys(base.tests).filter((t) => !(t in head.tests));
  const added = Object.keys(head.tests).filter((t) => !(t in base.tests));
  console.log(`Base ${base.id} (${base.counts.failed} failed) -> head ${head.id} (${head.counts.failed} failed)`);
  const section = (title: string, items: string[]) => {
    if (!items.length) return;
    console.log(`${title} (${items.length}):`);
    for (const item of items) console.log(`  ${item}`);
  };
  section('New failures', newFailures);
  section('Fixed', fixed);
  section('Failing in both', shared);
  section('Tests only in base', missing);
  section('Tests only in head', added);
  return { newFailures };
}

export const TestCompareTarget = new Juke.Target({
  parameters: [BaseParameter, HeadParameter],
  executes: async ({ get }) => {
    const base = readJson<TestRun>(resolveRun(TEST_RUNS_DIR, get(BaseParameter) || 'previous'));
    const head = readJson<TestRun>(resolveRun(TEST_RUNS_DIR, get(HeadParameter) || 'latest'));
    if (compareTestRuns(base, head).newFailures.length) throw new Juke.ExitCode(1);
  },
});

/**
 * Runs the suite on another commit (default HEAD, i.e. without your
 * uncommitted changes) in a reusable worktree, then compares it with the
 * latest local test run. Answers "is this failure mine or pre-existing?".
 */
export const TestBaselineTarget = new Juke.Target({
  parameters: [RefParameter, DefineParameter],
  executes: async ({ get }) => {
    const ref = get(RefParameter) || 'HEAD';
    const commit = spawnSync('git', ['rev-parse', '--short=10', ref], { windowsHide: true, encoding: 'utf-8' }).stdout.trim();
    if (!commit) {
      Juke.logger.error(`Unknown git ref '${ref}'.`);
      throw new Juke.ExitCode(1);
    }
    const root = process.cwd();
    const worktree = path.join(os.tmpdir(), `baseline-${commit}`);
    if (!fs.existsSync(worktree)) {
      Juke.logger.info(`Creating baseline worktree for ${ref} (${commit}) at ${worktree}`);
      await Juke.exec('git', ['worktree', 'add', '--detach', worktree, commit]);
    } else {
      Juke.logger.info(`Reusing baseline worktree ${worktree}`);
    }
    // Seed the generated icons so the repack only redoes what differs.
    if (fs.existsSync('icons/gen') && !fs.existsSync(path.join(worktree, 'icons/gen'))) {
      fs.cpSync('icons/gen', path.join(worktree, 'icons/gen'), { recursive: true });
    }
    // Juke.exec() resolves a relative `executable` (via fs.existsSync +
    // path.resolve) against ITS OWN process's cwd, not the `cwd` spawn
    // option -- so a relative script path here would almost always resolve
    // back to THIS worktree's copy (since the same relative path exists
    // here too), run it, and that script's own `cd "$(dirname "$0")"`
    // would then cd right back into this worktree, discarding `cwd:
    // worktree` entirely. The nested build would silently build and test
    // THIS worktree's checkout instead of the baseline commit's -- found by
    // actually running bench-baseline end-to-end and noticing the stored
    // baseline run's commit was this branch's HEAD, not the ref it was
    // supposed to baseline. Always pass an absolute, worktree-rooted path.
    const script = path.join(worktree, process.platform === 'win32' ? 'tools\\build\\build.bat' : 'tools/build/build.sh');
    // Juke's CLI parser treats any bare (non-dash) argv token as the start of
    // a new target, and a long flag's value only registers with `=` in the
    // same token (see doc/testing.md's "Juke options take `=`" note) -- so
    // both the flag and its value must be one token: `--label=x`, `-Dx`, never
    // `--label`, `x` or `-D`, `x` as separate argv entries, or Juke silently
    // tries to run `x` as a second, nonexistent target and the whole nested
    // invocation fails before it does anything.
    const defines = get(DefineParameter).map((d) => `-D${d}`);
    try {
      await Juke.exec(script, ['dm-test', `--label=baseline-${commit}`, ...defines], {
        cwd: worktree,
        shell: process.platform === 'win32',
        env: { ...process.env, CARGO_TARGET_DIR: path.join(root, 'verdigris', 'target') },
      });
    } catch {
      // failures are expected; the record decides
    }
    const baselineRuns = listRuns(path.join(worktree, TEST_RUNS_DIR));
    if (!baselineRuns.length) {
      Juke.logger.error('The baseline run produced no results (compile or boot failure). See the output above.');
      throw new Juke.ExitCode(1);
    }
    const baselineFile = baselineRuns[baselineRuns.length - 1];
    const copied = path.join(TEST_RUNS_DIR, path.basename(baselineFile));
    fs.mkdirSync(TEST_RUNS_DIR, { recursive: true });
    fs.copyFileSync(baselineFile, copied);
    const local = listRuns(TEST_RUNS_DIR).filter((f) => !path.basename(f).includes('baseline-'));
    if (!local.length) {
      Juke.logger.warn('No local test run to compare against; run dm-test first. Baseline saved.');
      return;
    }
    compareTestRuns(readJson<TestRun>(copied), readJson<TestRun>(local[local.length - 1]));
    Juke.logger.info(`Remove the worktree when done: git worktree remove --force ${worktree}`);
  },
});

/** Compile the same image for RustyDream without entering the DreamDaemon boot or bake path. */
export const RustydreamBenchImageTarget = new Juke.Target({
  parameters: [DefineParameter, DmVersionParameter, WarningParameter, NoWarningParameter],
  dependsOn: () => [nativeDefaultCompiler() && DmbcTarget, IconRepackTarget, ValidateDmeTarget, VerdigrisTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    await compileDerived(`${DME_NAME}.bench.dme`, get, [...TEST_DEFINES, 'BENCHMARK']);
  },
});

/**
 * Boots a -DBENCHMARK build and runs scenarios from code/modules/benchmarks/,
 * sampling DreamDaemon's memory and CPU from outside. Each invocation is stored
 * in data/bench/runs/ and compared with the previous run on the same map.
 */
export const BenchTarget = new Juke.Target({
  parameters: [
    DefineParameter, DmVersionParameter, WarningParameter, NoWarningParameter,
    ScenarioParameter, RunsParameter, WarmupParameter, ArgParameter, ProfileParameter, LabelParameter,
    ExclusiveParameter,
  ],
  dependsOn: () => [nativeDefaultCompiler() && DmbcTarget, IconRepackTarget, ValidateDmeTarget, VerdigrisTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    const scenarios = get(ScenarioParameter).flatMap((s) => s.split(','));
    const runs = Math.max(get(RunsParameter) ?? 1, 1);
    const warmup = Math.max(get(WarmupParameter) ?? (runs > 1 ? 1 : 0), 0);
    const worldParams: Record<string, string> = { bench: scenarios.length ? scenarios.join(',') : 'default' };
    if (get(ProfileParameter)) worldParams.bench_profile = '1';
    // The config folder the world reads: config/example is what the server runs (ServerTarget's default).
    if (process.env.BENCH_CONFIG_DIR) worldParams['config-directory'] = process.env.BENCH_CONFIG_DIR;
    for (const arg of get(ArgParameter)) {
      const [key, ...rest] = arg.split('=');
      worldParams[`bench_${key}`] = rest.join('=');
    }
    await compileDerived(`${DME_NAME}.bench.dme`, get, [...TEST_DEFINES, 'BENCHMARK']);
    const identity = runIdentity(get(LabelParameter));
    const wantExclusive = !!get(ExclusiveParameter);
    let exclusiveLock: Awaited<ReturnType<typeof acquireBenchExclusiveLock>> | null = null;
    let drained = false;
    if (wantExclusive) {
      Juke.logger.info(`Acquiring the exclusive bench lock (${benchStoreDir() ? 'shared' : 'local, BENCH_STORE unset'})...`);
      exclusiveLock = await acquireBenchExclusiveLock();
      drained = await waitForDreamDaemonsToDrain(5 * 60 * 1000, 5000, (msg) => Juke.logger.info(msg));
      if (!drained) Juke.logger.warn('Timed out waiting for other DreamDaemons to drain; benchmarking under load anyway.');
    }
    const loadSampler = new LoadSampler();
    loadSampler.start();
    const iterations: BenchIteration[] = [];
    const failures: string[] = [];
    try {
      for (let i = 1; i <= warmup + runs; i++) {
        const isWarmup = i <= warmup;
        Juke.logger.info(`Benchmark iteration ${i}/${warmup + runs}${isWarmup ? ' (warm-up, not counted)' : ''}`);
        // The world writes the flight recorder of each scenario here (code/modules/benchmarks/_benchmark.dm).
        fs.rmSync('data/bench/kernel_ticks', { recursive: true, force: true });
        const run = await runTestWorld(`${DME_NAME}.bench.dmb`, get(DmVersionParameter), worldParams, true);
        const diagnostics = saveBenchIterationDiagnostics(identity.id, i, run);
        let world: WorldBenchDocument;
        try {
          world = readJson<WorldBenchDocument>('data/bench/scenarios.json');
        } catch {
          printLogTails();
          failures.push(
            `iteration ${i}: the world wrote no benchmark results `
              + `(daemon ${run.daemonReason ?? 'unknown'}, exit ${run.daemonExitCode ?? 'unknown'}, `
              + `watchdog ${run.killedByWatchdog ? 'timed out' : 'no'}; diagnostics: ${diagnostics})`,
          );
          continue;
        }
        if (run.killedByWatchdog || run.daemonError) {
          failures.push(`iteration ${i}: DreamDaemon ${run.daemonError ?? run.daemonReason ?? 'failed'}; diagnostics: ${diagnostics}`);
        }
        for (const scenario of Object.values(world.scenarios)) {
          if (scenario.status !== 'passed') {
            failures.push(`iteration ${i}: ${scenario.id} ${scenario.status}: ${scenario.error ?? ''}; diagnostics: ${diagnostics}`);
          }
        }
        const profiles: string[] = [];
        if (fs.existsSync('data/logs/ci/profiler')) {
          const dest = `data/bench/profiles/${identity.id}/iteration${i}`;
          fs.mkdirSync(dest, { recursive: true });
          for (const file of fs.readdirSync('data/logs/ci/profiler')) {
            fs.copyFileSync(`data/logs/ci/profiler/${file}`, `${dest}/${file}`);
            profiles.push(`${dest}/${file}`);
          }
        }
        // The per-tick series (usage, maptick, input cost, top systems) so a regression can be opened tick by tick.
        if (fs.existsSync('data/bench/kernel_ticks')) {
          const dest = `data/bench/profiles/${identity.id}/iteration${i}`;
          fs.mkdirSync(dest, { recursive: true });
          for (const file of fs.readdirSync('data/bench/kernel_ticks')) {
            fs.copyFileSync(`data/bench/kernel_ticks/${file}`, `${dest}/kernel_ticks_${file}`);
            profiles.push(`${dest}/kernel_ticks_${file}`);
          }
        }
        iterations.push({
          ...world,
          iteration: i,
          warmup: isWarmup,
          process: run.process as ProcessSummary,
          process_samples: run.samples,
          profiles,
        });
      }
    } finally {
      exclusiveLock?.release();
    }
    const load: LoadContext = loadSampler.stop(true, wantExclusive && drained);
    await removeDerivedArtifacts('*.bench.*');
    const record: BenchRun = {
      ...identity,
      kind: 'bench',
      label: get(LabelParameter),
      map: iterations[0]?.map ?? 'unknown',
      defines: get(DefineParameter),
      scenarios_requested: scenarios,
      args: get(ArgParameter),
      iterations,
      summary: summarize(iterations),
      failures,
      load,
    };
    const runsDir = benchRunsDir();
    const file = `${runsDir}/${record.id}.json`;
    writeJson(file, record);
    for (const [scenario, metrics] of Object.entries(record.summary)) {
      console.log(`\n${scenario}`);
      for (const [name, stats] of Object.entries(metrics)) {
        const spread = stats.n > 1 ? ` ±${formatNumber(stats.stdev)}` : '';
        console.log(`  ${name.padEnd(40)} ${formatNumber(stats.median).padStart(10)} ${stats.unit}${spread}`);
      }
    }
    Juke.logger.info(
      `Saved ${file} (load: ${load.exclusive ? 'exclusive' : `cpu ${load.cpu_percent}%, +${load.other_dreamdaemon} dd/+${load.other_dm} dm/+${load.cargo_rustc} cargo-rustc`}).`,
    );
    // Prefer the stored baseline for this branch's merge-base with master
    // (see findBaselineRun in lib/bench.ts) over "whatever ran before this",
    // since a fresh worktree otherwise has nothing but its own history.
    const baseline = findBaselineRun(record.map, { label: null });
    if (baseline) {
      console.log(`\nCompared with baseline ${baseline.run.id} (commit ${baseline.commit}${baseline.isMergeBase ? ', the merge-base with master' : ', the nearest master ancestor with a stored run'}):`);
      console.log(formatComparison(compareRuns(baseline.run, record, 5), true));
    } else {
      const sameMap = listRuns(runsDir)
        .map((f) => readJson<BenchRun>(f))
        .filter((r) => r.map === record.map && r.id !== record.id);
      if (sameMap.length) {
        const previous = sameMap[sameMap.length - 1];
        Juke.logger.warn(
          `No stored baseline for this branch's merge-base with master (run 'bench-baseline' to create one). `
          + `Comparing with the previous local run ${previous.id} instead.`,
        );
        console.log(formatComparison(compareRuns(previous, record, 5), true));
      } else {
        Juke.logger.warn(`No stored baseline and no previous run for map '${record.map}' to compare with. Run 'bench-baseline' to create one.`);
      }
    }
    renderReport('data/bench/report.html');
    Juke.logger.info('Report: data/bench/report.html');
    if (failures.length) {
      for (const failure of failures) Juke.logger.error(failure);
      throw new Juke.ExitCode(1);
    }
  },
});

export const BenchCompareTarget = new Juke.Target({
  parameters: [BaseParameter, HeadParameter, ThresholdParameter, FailOnRegressionParameter, AllParameter],
  executes: async ({ get }) => {
    const runsDir = benchRunsDir();
    const headFile = resolveRun(runsDir, get(HeadParameter) || 'latest');
    const head = readJson<BenchRun>(headFile);
    // --base=baseline (or no --base at all) means "this branch's stored
    // master merge-base", the same lookup `bench` itself prints after a run.
    const baseArg = get(BaseParameter);
    let base: BenchRun;
    let baseLabel: string;
    if (!baseArg || baseArg === 'baseline') {
      const baseline = findBaselineRun(head.map);
      if (!baseline) {
        Juke.logger.error(
          `No stored baseline for this branch's merge-base with master and map '${head.map}'. `
          + `Run 'bench-baseline' to create one, or pass --base=<run> to compare against something else.`,
        );
        throw new Juke.ExitCode(1);
      }
      base = baseline.run;
      baseLabel = `${base.id} (commit ${baseline.commit}${baseline.isMergeBase ? ', the merge-base with master' : ', the nearest master ancestor with a stored run'})`;
    } else {
      base = readJson<BenchRun>(resolveRun(runsDir, baseArg));
      baseLabel = base.id;
    }
    if (base.map !== head.map) Juke.logger.warn(`Comparing different maps: ${base.map} vs ${head.map}`);
    const rows = compareRuns(base, head, get(ThresholdParameter) ?? 5);
    console.log(`Base ${baseLabel}\nHead ${head.id}\n`);
    console.log(formatComparison(rows, !get(AllParameter)));
    const regressions = rows.filter((r) => r.verdict === 'regression');
    const improvements = rows.filter((r) => r.verdict === 'improvement');
    const notComparable = rows.filter((r) => r.verdict === 'not_comparable');
    Juke.logger.info(
      `${regressions.length} regression(s), ${improvements.length} improvement(s), ${notComparable.length} not comparable (load), ${rows.length} metrics compared.`,
    );
    if (get(FailOnRegressionParameter) && regressions.length) throw new Juke.ExitCode(1);
  },
});

export const BenchReportTarget = new Juke.Target({
  executes: async () => {
    const { runs, tests } = renderReport('data/bench/report.html');
    Juke.logger.info(`Wrote data/bench/report.html (${runs} benchmark runs, ${tests} test runs).`);
  },
});

/**
 * Runs the medical and combat balance harness (code/tests/balance) in a
 * -DBENCHMARK world, stores the results in data/balance/runs/ and lists what
 * changed since the previous run. `--arg scenarios=ttk,bleedout` runs a subset.
 * doc/balance_baseline.md explains the numbers.
 */
export const BalanceTarget = new Juke.Target({
  parameters: [DefineParameter, DmVersionParameter, WarningParameter, NoWarningParameter, ArgParameter, LabelParameter, ThresholdParameter],
  dependsOn: () => [nativeDefaultCompiler() && DmbcTarget, IconRepackTarget, ValidateDmeTarget, VerdigrisTarget, MapBoundsTarget],
  executes: async ({ get }) => {
    const worldParams: Record<string, string> = { bench: 'balance' };
    for (const arg of get(ArgParameter)) {
      const [key, ...rest] = arg.split('=');
      worldParams[`bench_${key}`] = rest.join('=');
    }
    await compileDerived(`${DME_NAME}.bench.dme`, get, [...TEST_DEFINES, 'BENCHMARK']);
    const identity = runIdentity(get(LabelParameter));
    Juke.rm(BALANCE_RESULTS_FILE);
    await runTestWorld(`${DME_NAME}.bench.dmb`, get(DmVersionParameter), worldParams, false);
    await removeDerivedArtifacts('*.bench.*');
    let world: BalanceWorldDocument;
    try {
      world = readBalanceResults();
    } catch {
      printLogTails();
      Juke.logger.error(`The world wrote no ${BALANCE_RESULTS_FILE}.`);
      throw new Juke.ExitCode(1);
    }
    const failures = balanceFailures(world);
    const record: BalanceRun = { ...identity, kind: 'balance', label: get(LabelParameter), world, failures };
    const previous = listRuns(BALANCE_RUNS_DIR).map((f) => readJson<BalanceRun>(f)).filter((r) => r.world.map === world.map);
    const file = `${BALANCE_RUNS_DIR}/${record.id}.json`;
    writeJson(file, record);
    for (const scenario of Object.values(world.scenarios)) {
      console.log(`${scenario.id.padEnd(12)} ${scenario.status.padEnd(8)} ${Object.keys(scenario.results ?? {}).length} values in ${scenario.duration_seconds ?? '?'}s`);
    }
    Juke.logger.info(`Saved ${file}`);
    if (previous.length) {
      const base = previous[previous.length - 1];
      console.log(`
Changed since ${base.id}:`);
      console.log(formatBalanceChanges(compareBalance(base.world, world, get(ThresholdParameter) ?? 0)));
    }
    if (failures.length) {
      for (const failure of failures) Juke.logger.error(failure);
      throw new Juke.ExitCode(1);
    }
  },
});

/** Diffs two stored balance runs (default: previous against latest). */
export const BalanceCompareTarget = new Juke.Target({
  parameters: [BaseParameter, HeadParameter, ThresholdParameter],
  executes: async ({ get }) => {
    const base = readJson<BalanceRun>(resolveRun(BALANCE_RUNS_DIR, get(BaseParameter) || 'previous'));
    const head = readJson<BalanceRun>(resolveRun(BALANCE_RUNS_DIR, get(HeadParameter) || 'latest'));
    if (base.world.map !== head.world.map) Juke.logger.warn(`Comparing different maps: ${base.world.map} vs ${head.world.map}`);
    const changes = compareBalance(base.world, head.world, get(ThresholdParameter) ?? 0);
    console.log(`Base ${base.id}
Head ${head.id}
`);
    console.log(formatBalanceChanges(changes));
    Juke.logger.info(`${changes.length} balance number(s) changed.`);
  },
});

/**
 * Runs the benchmark for another commit (default `master`) in a reusable
 * worktree, exclusively (to keep the stored numbers meaningful), and stores
 * it so branch worktrees have a baseline to compare against (see
 * findBaselineRun in lib/bench.ts and the `bench` target's automatic
 * comparison). Mirrors TestBaselineTarget above.
 */
export const BenchBaselineTarget = new Juke.Target({
  parameters: [RefParameter, ScenarioParameter, RunsParameter, WarmupParameter, DefineParameter],
  executes: async ({ get }) => {
    const ref = get(RefParameter) || 'master';
    const commit = spawnSync('git', ['rev-parse', '--short=10', ref], { windowsHide: true, encoding: 'utf-8' }).stdout.trim();
    if (!commit) {
      Juke.logger.error(`Unknown git ref '${ref}'.`);
      throw new Juke.ExitCode(1);
    }
    if (!benchStoreDir()) {
      Juke.logger.warn(
        'BENCH_STORE is not set, so this baseline will only be visible from the current worktree. '
        + 'Set BENCH_STORE to a shared directory (see doc/testing.md) so other worktrees on this machine can find it.',
      );
    }
    const root = process.cwd();
    const worktree = path.join(os.tmpdir(), `bench-baseline-${commit}`);
    if (!fs.existsSync(worktree)) {
      Juke.logger.info(`Creating baseline worktree for ${ref} (${commit}) at ${worktree}`);
      await Juke.exec('git', ['worktree', 'add', '--detach', worktree, commit]);
    } else {
      Juke.logger.info(`Reusing baseline worktree ${worktree}`);
    }
    if (fs.existsSync('icons/gen') && !fs.existsSync(path.join(worktree, 'icons/gen'))) {
      fs.cpSync('icons/gen', path.join(worktree, 'icons/gen'), { recursive: true });
    }
    // See the matching comment (and the "found by actually running this end
    // to end" story) in TestBaselineTarget above: the script path must be
    // absolute and worktree-rooted, or Juke.exec silently builds/runs THIS
    // worktree's checkout instead of the worktree passed via `cwd`.
    const script = path.join(worktree, process.platform === 'win32' ? 'tools\\build\\build.bat' : 'tools/build/build.sh');
    // See the matching comment in TestBaselineTarget above: every flag with a
    // value must be one argv token (`--x=y` / `-Dy`), never split across two.
    const defines = get(DefineParameter).map((d) => `-D${d}`);
    const scenarioArgs = get(ScenarioParameter).length ? [`--scenario=${get(ScenarioParameter).join(',')}`] : [];
    const runsArg = get(RunsParameter) != null ? [`--runs=${get(RunsParameter)}`] : [];
    const warmupArg = get(WarmupParameter) != null ? [`--warmup=${get(WarmupParameter)}`] : [];
    try {
      await Juke.exec(
        script,
        ['bench', '--exclusive', `--label=baseline-${commit}`, ...scenarioArgs, ...runsArg, ...warmupArg, ...defines],
        {
          cwd: worktree,
          shell: process.platform === 'win32',
          env: { ...process.env, CARGO_TARGET_DIR: path.join(root, 'verdigris', 'target') },
        },
      );
    } catch {
      // A failing scenario still writes a run; the check below decides.
    }
    // Don't assume the child wrote to the shared store just because
    // BENCH_STORE is set out here: the baseline commit's OWN checkout is
    // what actually builds and runs (that's the whole point), and an older
    // commit's bench.ts may predate the shared-store/--exclusive feature
    // entirely, in which case it silently ignored --exclusive and wrote to
    // its own worktree-local data/bench/runs regardless of our env (found by
    // actually baselining a commit from before this feature existed: the
    // nested run's own log showed a relative "Saved data/bench/runs/..."
    // path and no "Acquiring the exclusive bench lock" line at all). So
    // check both places and identify the right file by its own commit+label
    // fields, not by which directory we expected it in.
    const label = `baseline-${commit}`;
    const store = benchStoreDir();
    const candidateDirs = [path.join(worktree, BENCH_RUNS_DIR), ...(store ? [path.join(store, 'runs')] : [])];
    const matches = candidateDirs
      .flatMap((dir) => listRuns(dir))
      .map((file) => ({ file, run: readJson<BenchRun>(file) }))
      .filter(({ run }) => run.commit === commit && run.label === label)
      .sort((a, b) => a.run.timestamp.localeCompare(b.run.timestamp));
    if (!matches.length) {
      Juke.logger.error('The baseline bench produced no stored run (compile, boot or scenario failure). See the output above.');
      throw new Juke.ExitCode(1);
    }
    const { file: baselineFile } = matches[matches.length - 1];
    // Get it into the shared store if one is configured and it isn't there
    // already (the child may not have understood BENCH_STORE at all, as
    // above; even when it did, copying is a harmless no-op check away).
    if (store) {
      const dest = path.join(store, 'runs', path.basename(baselineFile));
      if (path.resolve(dest) !== path.resolve(baselineFile)) {
        fs.mkdirSync(path.dirname(dest), { recursive: true });
        fs.copyFileSync(baselineFile, dest);
      }
      Juke.logger.info(`Saved baseline to the shared store: ${dest}`);
    } else {
      const dest = path.join(BENCH_RUNS_DIR, path.basename(baselineFile));
      if (path.resolve(dest) !== path.resolve(baselineFile)) {
        fs.mkdirSync(BENCH_RUNS_DIR, { recursive: true });
        fs.copyFileSync(baselineFile, dest);
      }
      Juke.logger.info(`Saved baseline to ${dest}`);
    }
    const record = readJson<BenchRun>(baselineFile);
    Juke.logger.info(`Baseline for ${ref} (${commit}), map ${record.map}: ${Object.keys(record.summary).length} scenario(s) with results.`);
    Juke.logger.info(`Remove the worktree when done: git worktree remove --force ${worktree}`);
  },
});

export const AutowikiTarget = new Juke.Target({
  parameters: [
    DefineParameter,
    DmVersionParameter,
    WarningParameter,
    NoWarningParameter,
  ],
  dependsOn: ({ get }) => [
    get(DefineParameter).includes('ALL_MAPS') && DmMapsIncludeTarget,
    IconRepackTarget,
    VerdigrisTarget, // autowiki boots the world, which loads the FFI lib
  ],
  outputs: ['data/autowiki_edits.txt'],
  executes: async ({ get }) => {
    fs.copyFileSync(`${DME_NAME}.dme`, `${DME_NAME}.test.dme`);
    await DreamMaker(`${DME_NAME}.test.dme`, {
      defines: ['CBT', 'AUTOWIKI', 'DEBUG', ...get(DefineParameter)],
      warningsAsErrors: get(WarningParameter).includes('error'),
      ignoreWarningCodes: get(NoWarningParameter),
      namedDmVersion: get(DmVersionParameter),
    });
    Juke.rm('data/autowiki_edits.txt');
    Juke.rm('data/autowiki_files', { recursive: true });
    Juke.rm('data/logs/ci', { recursive: true });

    const options = {
      dmbFile: `${DME_NAME}.test.dmb`,
      namedDmVersion: get(DmVersionParameter),
    };
    const declareTables = await ensureDeclareBake(options.dmbFile, options.namedDmVersion, currentCompiledOutput(options.dmbFile, compilerMode() === 'native'));
    await DreamDaemon(
      options,
      '-close',
      ddSecurityFlag(),
      '-verbose',
      '-params',
      new URLSearchParams({ 'log-directory': 'ci', 'declare-tables': declareTables }).toString(),
    );
    Juke.rm('*.test.*');
    if (!fs.existsSync('data/autowiki_edits.txt')) {
      Juke.logger.error('Autowiki did not generate an output, exiting');
      throw new Juke.ExitCode(1);
    }
  },
});

// The tgui install is skipped when the lockfile and the authored package.json files are what the last successful install saw: a
// content key (lib/tree_key.ts) kept in tgui/node_modules/.install-key. The old gate compared mtimes, and `git switch` (every
// pool lease and every post-push check) rewrites package.json and bun.lock with a new mtime, so nearly every build re-ran a full
// `bun install` (about 77 s of linking on this machine) for an unchanged lockfile. The Juke `inputs` glob went too: with no outputs it
// never skipped anything and only walked tgui/ synchronously.
const BUN_INSTALL_KEY = 'tgui/node_modules/.install-key';
// The workspace packages' manifests by pathspec glob (never node_modules).
const bunInstallKey = () =>
  gitTreeKey(process.cwd(), 'tgui-install', ['tgui/bun.lock', 'tgui/package.json', ':(glob)tgui/packages/*/package.json']);
export const BunTarget = new Juke.Target({
  parameters: [CiParameter],
  onlyWhen: async () => {
    if (!fs.existsSync('tgui/node_modules')) return true;
    const key = await bunInstallKey();
    if (!key) return true;
    try {
      return fs.readFileSync(BUN_INSTALL_KEY, 'utf-8').trim() !== key;
    } catch {
      // No key yet (an install from before the key): the old mtime gate decides once, and a fresh install records the key.
      try {
        if (fs.statSync('tgui/bun.lock').mtimeMs <= fs.statSync('tgui/node_modules').mtimeMs) {
          fs.writeFileSync(BUN_INSTALL_KEY, key);
          return false;
        }
      } catch {
        // fall through to an install
      }
      return true;
    }
  },
  executes: async () => {
    await bun('install', '--frozen-lockfile', '--ignore-scripts');
    const key = await bunInstallKey();
    if (key) fs.writeFileSync(BUN_INSTALL_KEY, key);
  },
});

export const BiomeInstallTarget = new Juke.Target({
  dependsOn: [BunTarget],
  inputs: ['package.json', 'bun.lock'],
  onlyWhen: () => {
    return Juke.glob('node_modules/@biomejs/**').length === 0;
  },
  executes: () => {
    return bunRoot('install');
  },
});

export const TgFontTarget = new Juke.Target({
  dependsOn: [BunTarget],
  inputs: [
    'tgui/packages/tgfont/**/*.+(js|mjs|svg)',
    'tgui/packages/tgfont/package.json',
  ],
  outputs: [
    'tgui/packages/tgfont/dist/tgfont.css',
    'tgui/packages/tgfont/dist/tgfont.woff2',
  ],
  executes: async () => {
    await Juke.exec('bun', ['run', 'tgfont:build'], {
      cwd: 'tgui/packages/tgfont',
    });
    fs.mkdirSync('tgui/packages/tgfont/static', { recursive: true });
    fs.copyFileSync(
      'tgui/packages/tgfont/dist/tgfont.css',
      'tgui/packages/tgfont/static/tgfont.css',
    );
    fs.copyFileSync(
      'tgui/packages/tgfont/dist/tgfont.woff2',
      'tgui/packages/tgfont/static/tgfont.woff2',
    );
  },
});

// Entry bundles that must always exist after a successful tgui build.
const TGUI_ENTRY_BUNDLES = [
  'tgui/public/tgui.bundle.js',
  'tgui/public/tgui.bundle.css',
  'tgui/public/tgui-panel.bundle.js',
  'tgui/public/tgui-panel.bundle.css',
  'tgui/public/tgui-shared.bundle.js',
];
const TGUI_CHUNK_MANIFEST = 'tgui/public/tgui-chunk-manifest.json';
const TGUI_WINDOW_MANIFEST = 'tgui/public/tgui-window-manifest.json';

// True only if the tgui bundle in public/ is COMPLETE: the entry bundles exist and
// are non-empty, the chunk manifest parses, and every interface chunk it references
// is present and non-empty. The individual *.chunk.* files aren't tracked as Juke
// outputs (they're content-hashed and numerous), so without this check an interrupted
// or corrupt rspack emit — entry bundles written but some interface chunks missing —
// passes the mtime dirty-check forever and silently serves blank/grey UI windows
// (e.g. the lobby) until public/ is wiped by hand.
const tguiBundleComplete = (): boolean => {
  const nonEmpty = (p: string): boolean => {
    try {
      return fs.statSync(p).size > 0;
    } catch {
      return false;
    }
  };
  if (!TGUI_ENTRY_BUNDLES.every(nonEmpty)) {
    return false;
  }
  if (!nonEmpty(TGUI_CHUNK_MANIFEST)) {
    return false;
  }
  if (!nonEmpty(TGUI_WINDOW_MANIFEST)) {
    return false;
  }
  let manifest: Record<string, string[]>;
  try {
    manifest = JSON.parse(fs.readFileSync(TGUI_CHUNK_MANIFEST, 'utf8'));
    const geometry = JSON.parse(
      fs.readFileSync(TGUI_WINDOW_MANIFEST, 'utf8'),
    ) as Record<string, { width: number; height: number; exact: boolean }>;
    if (!Object.keys(geometry).length) return false;
    for (const interfaceName of Object.keys(manifest)) {
      const entry = geometry[interfaceName];
      if (!entry || entry.width <= 0 || entry.height <= 0) return false;
    }
  } catch {
    return false;
  }
  for (const files of Object.values(manifest)) {
    for (const file of files) {
      if (!nonEmpty(`tgui/public/${file}`)) {
        return false;
      }
    }
  }
  return true;
};

const TGUI_OUTPUTS = [
  'tgui/public/tgui.bundle.css',
  'tgui/public/tgui.bundle.js',
  'tgui/public/tgui-panel.bundle.css',
  'tgui/public/tgui-panel.bundle.js',
  'tgui/public/tgui-shared.bundle.js',
  'tgui/public/tgui-chunk-manifest.json',
  'tgui/public/tgui-window-manifest.json',
];
const TGUI_BUILD_KEY = 'tgui/public/.build-key';
// The bundle's sources: the config, the manifests and everything under tgui/packages except node_modules (the generated interface
// types are ignored files there and are keyed by stat).
const tguiSourceKey = () =>
  gitTreeKey(process.cwd(), 'tgui-build', ['tgui/rspack.config.ts', 'tgui/package.json', 'tgui/bun.lock', 'tgui/packages', ':(exclude,glob)**/node_modules/**']);
export const TguiTarget = new Juke.Target({
  dependsOn: [BunTarget, BiomeInstallTarget],
  // No Juke `inputs`: an mtime glob over tgui/packages rebuilt after every `git switch` (new mtimes, same content) and walked the tree
  // synchronously. onlyWhen compares a content key of the sources (lib/tree_key.ts) with the one the last complete build recorded.
  outputs: [
    'tgui/public/tgui.bundle.css',
    'tgui/public/tgui.bundle.js',
    'tgui/public/tgui-panel.bundle.css',
    'tgui/public/tgui-panel.bundle.js',
    // The code both entries share (rspack.config.ts optimization.splitChunks).
    'tgui/public/tgui-shared.bundle.js',
    // Code-split interface chunks are emitted alongside the entry bundles; the
    // manifest maps interface name -> chunk file (consumed by SStgui). Tracking the
    // manifest as an output makes Juke rebuild if it's missing (e.g. a public/ wipe)
    // and keeps it in sync with rspack.config.ts changes. The individual *.chunk.*
    // files are content-id'd and numerous, so they aren't listed literally — instead
    // tguiBundleComplete() validates them (see onlyWhen / executes below).
    'tgui/public/tgui-chunk-manifest.json',
    'tgui/public/tgui-window-manifest.json',
  ],
  // Runs before the mtime dirty-check. If the existing bundle is incomplete (a chunk
  // the manifest references is missing/empty), drop the tracked entry bundles so the
  // mtime check treats the outputs as missing and forces a fresh rebuild — otherwise
  // a half-written bundle is skipped indefinitely and serves broken UI.
  onlyWhen: async () => {
    if (!tguiBundleComplete()) {
      for (const f of TGUI_ENTRY_BUNDLES) {
        try {
          fs.rmSync(f);
        } catch {
          /* already gone */
        }
      }
      return true;
    }
    if (TGUI_OUTPUTS.some((f) => !fs.existsSync(f))) return true;
    const key = await tguiSourceKey();
    try {
      if (key && fs.readFileSync(TGUI_BUILD_KEY, 'utf-8').trim() === key) return false;
    } catch {
      // no key yet: build once and record it
    }
    return true;
  },
  executes: async () => {
    // The inlined page helpers (public/helpers.min.js, ntos-error.min.css) are committed output of tgui-setup: nothing else rebuilt
    // them, so a pinned copy drifted from helpers.js and the pages ran an old one.
    await bun('tgui:setup');
    await bun('tgui:build');
    // Fail loudly instead of silently shipping a broken UI: if rspack returned 0 but
    // the emit is incomplete (a flaky/interrupted build), throw so the build is red
    // and the partial bundle isn't accepted.
    if (!tguiBundleComplete()) {
      throw new Error(
        'tgui build finished but the bundle is incomplete (missing/empty interface '
          + 'chunks). Re-run the build; if it persists, delete '
          + 'tgui/public/*.{bundle,chunk}.* and rebuild.',
      );
    }
    const key = await tguiSourceKey();
    if (key) fs.writeFileSync(TGUI_BUILD_KEY, key);
  },
});

export const TguiTscTarget = new Juke.Target({
  // tsc and biome read tgui/packages/tgui/interfaces/generated/ (analyze gen output); gen rewrites it
  // in the same lint run, so wait for it instead of racing it.
  dependsOn: [BunTarget, GenTarget],
  executes: () => bun('tgui:tsc'),
});

export const TguiTestTarget = new Juke.Target({
  parameters: [CiParameter],
  dependsOn: [BunTarget],
  executes: () => bun('tgui:test'),
});

// The window-size check for the prompt windows and their presets (tools/tgui_preview/prompts.ts, doc/tgui_preview.md): renders them in
// headless Chrome and fails on empty space, cut-off content or clipped text. Needs Chrome or Edge, so it is not part of lint or tgui-test.
export const TguiFitTarget = new Juke.Target({
  dependsOn: [BunTarget],
  executes: () =>
    Juke.exec('bun', ['tools/tgui_preview/prompts.ts'], { cwd: './', shell: true }),
});

export const BiomeCheckTarget = new Juke.Target({
  dependsOn: [BunTarget, BiomeInstallTarget, GenTarget],
  executes: () => bunRoot('tgui:lint'),
});

export const TguiLintTarget = new Juke.Target({
  dependsOn: [BunTarget, BiomeCheckTarget, TguiTscTarget],
});

// DreamChecker needs several GB and aborts ("memory allocation of N bytes failed") when the machine runs short (28 October: OOM with
// 4.4 GB available). Every run waits until DC_MIN_AVAIL_GB (default 10) is available (os.freemem() is the OS's available memory,
// standby cache included), logging the wait each minute; after DC_MEM_WAIT_MIN (default 30) it runs anyway and says so. 0 = no wait.
async function waitForDreamCheckerMemory(): Promise<void> {
  const needGb = Number(process.env.DC_MIN_AVAIL_GB ?? '10');
  if (!(needGb > 0)) return;
  const maxMs = Number(process.env.DC_MEM_WAIT_MIN ?? '30') * 60_000;
  const t0 = Date.now();
  let lastLog = 0;
  for (;;) {
    const availGb = os.freemem() / 2 ** 30;
    if (availGb >= needGb) {
      if (Date.now() - t0 > 1000) Juke.logger.info(`dream-checker: ${availGb.toFixed(1)} GB available after waiting ${Math.round((Date.now() - t0) / 1000)}s`);
      return;
    }
    if (Date.now() - t0 >= maxMs) {
      Juke.logger.warn(`dream-checker: still only ${availGb.toFixed(1)} GB available (< ${needGb} GB) after ${Math.round(maxMs / 60_000)} min; running anyway`);
      return;
    }
    if (Date.now() - lastLog >= 60_000) {
      Juke.logger.info(`dream-checker: waiting for memory: ${availGb.toFixed(1)} GB available, needs ${needGb} GB (DC_MIN_AVAIL_GB)`);
      lastLog = Date.now();
    }
    await new Promise((r) => setTimeout(r, 5000));
  }
}

// run SpacemanDMM dreamchecker before the DM compile if the
// binary is available. Best-effort: if dreamchecker is not on PATH the target
// no-ops with a warning. CI installs it via tools/ci/install_spaceman_dmm.sh;
// local dev can skip it without consequence.
export const DreamCheckerTarget = new Juke.Target({
  dependsOn: [AnalyzeBuildTarget, GenTarget, VerdigrisBindingsCheckTarget], // it lints the generated DM too, and the gitignored verdigris bindings (a stale copy gave a false 'undefined proc vg_world_steps_run')
  inputs: ['code/**/*.dm', 'fluffstation.dme'],
  onlyWhen: () => {
    if (!dreamCheckerCommand()) {
      Juke.logger.info(
        'dreamchecker not found on PATH, DREAMCHECKER_EXE, or ~/SpacemanDMM — skipping DM lint (install via tools/ci/install_spaceman_dmm.sh)',
      );
      return false;
    }
    return true;
  },
  executes: async () => {
    await waitForDreamCheckerMemory();
    await runDreamChecker();
    Juke.logger.info('dream-checker: passed');
  },
});

/** SpacemanDMM's DreamChecker over fluffstation.dme (in process through analyze, or the standalone binary with
 * DREAMCHECKER_STANDALONE=1); throws on any diagnostic it fails on. */
async function runDreamChecker(): Promise<void> {
  const dreamChecker = dreamCheckerCommand();
  if (!dreamChecker) {
    throw new Error('DreamChecker disappeared after dependency detection.');
  }
  if (!dreamCheckerStandalone()) {
    await execLowPriority(dreamChecker, ['dreamchecker', '-e', `${DME_NAME}.dme`]);
    return;
  }
  // DreamChecker 1.11 auto-selects a root-level DME when several are present, so name the production manifest
  // explicitly. It used to move the other root *.dme files away for the run; that renamed fluffstation.test.dme
  // under a parallel test compile (EBUSY on Windows). Nothing is renamed or written now.
  await execLowPriority(dreamChecker, ['-e', `${DME_NAME}.dme`]);
}

export const TguiStationTarget = new Juke.Target({
  dependsOn: [BunTarget],
  executes: () => bun('tgui:station'),
});

export const TguiDevTarget = new Juke.Target({
  dependsOn: [BunTarget],
  executes: ({ args }) => bun('tgui:dev', ...args),
});

export const TguiAnalyzeTarget = new Juke.Target({
  dependsOn: [BunTarget],
  executes: () => bun('tgui:analyze'),
});

export const TguiFix = new Juke.Target({
  dependsOn: [BunTarget],
  executes: () => bunRoot('tgui:fix'),
});

export const TestTarget = new Juke.Target({
  dependsOn: [DmTestTarget, TguiTestTarget],
});

export const LintTarget = new Juke.Target({
  // DreamChecker is off by the user's decision: lint runs TGUI and the analyze engine only (the DreamChecker target stays for explicit use)
  dependsOn: [TguiLintTarget, AnalyzeTarget],
});

export const BuildTarget = new Juke.Target({
  dependsOn: [TguiTarget, DmTarget, VerdigrisTarget], // verdigris FFI lib
});

const ASSET_WEBROOT_LOG = 'data/logs/asset-webroot.log';
const ASSET_WEBROOT_RESTART_MS = 5000;
const ASSET_WEBROOT_RESTART_MAX_MS = 60000;
const ASSET_WEBROOT_BIND_FAILED = 3; // exit code of tools/localhost-asset-webroot-server.py when it cannot bind

/**
 * The local asset webroot (config/example ASSET_TRANSPORT webroot). Every tgui page loads its
 * bundles from it, so it lives as long as the server: a helper that exits is logged with its
 * code and started again, and what it prints goes to ASSET_WEBROOT_LOG.
 */
function startAssetWebroot() {
  let stopped = false;
  let child: ReturnType<typeof spawn> | undefined;
  let delay = ASSET_WEBROOT_RESTART_MS;
  let bindWarned = false;
  fs.mkdirSync('data/logs', { recursive: true });
  const launch = () => {
    const startedAt = Date.now();
    const log = fs.openSync(ASSET_WEBROOT_LOG, 'a');
    child = spawn(
      process.platform === 'win32' ? 'python' : 'python3',
      ['tools/localhost-asset-webroot-server.py'],
      { stdio: ['ignore', log, log], windowsHide: true },
    );
    fs.closeSync(log);
    child.on('error', (error) => {
      Juke.logger.warn(`Could not start the local asset webroot: ${error}`);
    });
    child.on('exit', (code, signal) => {
      if (stopped) return;
      // A helper that ran a while was healthy: start the backoff over.
      if (Date.now() - startedAt > 30000) delay = ASSET_WEBROOT_RESTART_MS;
      if (code === ASSET_WEBROOT_BIND_FAILED) {
        if (!bindWarned) {
          bindWarned = true;
          let detail = '';
          try {
            detail = fs.readFileSync(ASSET_WEBROOT_LOG, 'utf8').trim().split('\n').filter((l) => l.includes('cannot bind')).pop() || '';
          } catch {}
          Juke.logger.warn(
            `The local asset webroot cannot bind its port, so tgui will not load: ${detail || 'see ' + ASSET_WEBROOT_LOG}. Retrying every ${ASSET_WEBROOT_RESTART_MAX_MS / 1000}s at most; change ASSET_CDN_URL in the server config to use another port.`,
          );
        }
      } else {
        Juke.logger.warn(
          `The local asset webroot exited (code ${code}, signal ${signal}); restarting in ${delay / 1000}s. See ${ASSET_WEBROOT_LOG}.`,
        );
      }
      const wait = delay;
      delay = Math.min(delay * 2, ASSET_WEBROOT_RESTART_MAX_MS);
      setTimeout(() => {
        if (!stopped) launch();
      }, wait);
    });
  };
  launch();
  return {
    stop: () => {
      stopped = true;
      child?.kill();
    },
  };
}

// BuildTarget with the server's verdigris profile (VerdigrisServerTarget).
const ServerBuildTarget = new Juke.Target({
  dependsOn: [TguiTarget, DmTarget, VerdigrisServerTarget],
});

export const DeclareBakeDmbParameter = new Juke.Parameter({ type: 'string', name: 'dmb' });

/**
 * The declaration bake of a compiled world already on disk, for a launcher outside this file (runtime/tools: the pair and RustyDream
 * boots, tools/declare_bake.sh): makes it when the image has none yet and prints `DECLARE_TABLES=<file>`, the file to pass as the world
 * param declare-tables. Keyed by the .dmb's own bytes (conventional output).
 */
export const DeclareBakeTarget = new Juke.Target({
  parameters: [DmVersionParameter, DeclareBakeDmbParameter],
  dependsOn: [VerdigrisLaneTarget],
  executes: async ({ get }) => {
    const dmb = get(DeclareBakeDmbParameter) || `${DME_NAME}.test.dmb`;
    if (!fs.existsSync(dmb)) {
      Juke.logger.error(`declare-bake: ${dmb} does not exist (compile it first)`);
      throw new Juke.ExitCode(1);
    }
    const file = await ensureDeclareBake(dmb, get(DmVersionParameter), currentCompiledOutput(dmb, false));
    console.log(`DECLARE_TABLES=${file}`);
  },
});

export const ServerTarget = new Juke.Target({
  parameters: [DmVersionParameter, PortParameter],
  dependsOn: [ServerBuildTarget],
  executes: async ({ get }) => {
    const port = get(PortParameter) || '1337';
    const options = {
      dmbFile: `${DME_NAME}.dmb`,
      namedDmVersion: get(DmVersionParameter),
      playerFacing: true,
    };
    // The bake world runs before the asset webroot starts and before the server takes its port.
    const declareTables = await ensureDeclareBake(options.dmbFile, options.namedDmVersion, currentCompiledOutput(options.dmbFile, compilerMode() === 'native'));
    const webroot = startAssetWebroot();
    try {
      await DreamDaemon(
        options,
        port,
        ddSecurityFlag(),
        '-invisible',
        '-params',
        // dd_log=1: an -invisible world has no console, so the world writes world.log (every runtime) to the round's dd.log.
        // SERVER_CONFIG_DIR picks another config folder (a local copy with AUTO_PROFILE on profiles the boot, for example);
        // WORLD_PARAMS=key=value&key=value adds world params (boot_phase_timers=1 prints the per-phase atom init times).
        `config-directory=${process.env.SERVER_CONFIG_DIR || 'config/example'}&dd_log=1&declare-tables=${encodeURIComponent(declareTables)}${process.env.WORLD_PARAMS ? `&${process.env.WORLD_PARAMS}` : ''}`,
      );
    } finally {
      webroot.stop();
    }
  },
});

export const AllTarget = new Juke.Target({
  dependsOn: [TestTarget, LintTarget, BuildTarget],
});

export const TguiCleanTarget = new Juke.Target({
  executes: async () => {
    Juke.rm('tgui/public/.tmp', { recursive: true });
    Juke.rm('tgui/public/*.map');
    Juke.rm('tgui/public/*.{chunk,bundle,hot-update}.*');
    Juke.rm('tgui/packages/tgfont/dist', { recursive: true });
    Juke.rm('tgui/node_modules', { recursive: true });
    Juke.rm('tgui/packages/*/node_modules', { recursive: true });
  },
});

export const CleanTarget = new Juke.Target({
  dependsOn: [TguiCleanTarget, CleanIconsTarget], // also remove icons/gen/
  executes: async () => {
    Juke.rm('*.{dmb,rsc}');
    Juke.rm('_maps/templates.dm');
  },
});

/**
 * Removes more junk at the expense of much slower initial builds.
 */
export const CleanAllTarget = new Juke.Target({
  dependsOn: [CleanTarget],
  executes: async () => {
    Juke.logger.info('Cleaning up data/logs');
    Juke.rm('data/logs', { recursive: true });
  },
});

export const TgsTarget = new Juke.Target({
  dependsOn: [TguiTarget],
  executes: async () => {
    Juke.logger.info('Prepending TGS define');
    prependDefines('TGS');
  },
});

if (process.env.BUILD_TRACE_LAUNCH) console.log('Launcher ms to Juke setup', Date.now() - Number(process.env.BUILD_TRACE_LAUNCH) * 1000);
Juke.setup({ file: import.meta.url }).then(async (code) => {
  // We're using the currently available quirk in Juke Build, which
  // prevents it from exiting on Windows, to wait on errors.
  // Only a person at a terminal waits: a script or agent running bin/*.cmd gets the exit code.
  if (code !== 0 && process.argv.includes('--wait-on-error') && process.stdin.isTTY && process.stdout.isTTY) {
    Juke.logger.error('Please inspect the error and close the window.');
    return;
  }

  if (TGS_MODE) {
    // workaround for ESBuild process lingering
    // Once https://github.com/privatenumber/esbuild-loader/pull/354 is merged and updated to, this can be removed
    setTimeout(() => process.exit(code), 10000);
  } else {
    // A forced exit can truncate compiler diagnostics still queued by
    // the wrapper on Windows. Wait for prior pipe writes on both streams.
    await Promise.all([process.stdout, process.stderr].map(stream =>
      new Promise<void>(resolve => stream.write('', () => resolve())),
    ));
    process.exit(code);
  }
});

export default TGS_MODE ? TgsTarget : BuildTarget;
