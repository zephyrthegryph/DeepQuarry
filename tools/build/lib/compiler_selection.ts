import { failedCompileOutcome, observedCompileOutcome, type CompileOutcome } from './compile_outcome';
/** One build entry point for BYOND, native compilation and isolated shadow checks. */
import { retryWhileAdmissionExpired } from './admission_retry';
import { devCompilerDir, privateCompilerBuild, privateDmbcProfile } from './dmbc_cache';
import { slotsStatus, withSlot } from './machine_slots';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import { availableParallelism } from 'node:os';
import path from 'node:path';
import Juke from '../juke/index.js';
import { classifyResourceReport } from './shadow_resources';
import { captureShadowOutputPair } from './shadow_output';
import { sharedCompilerConfiguration } from './shared_compiler_configuration';
import type { ByondCompilationResult, DreamMakerOptions, PreparedDreamMaker } from './byond';
import { conventionalOutput, createNativeRequestDirectory, parseCompileResult, readNativeResult, withCompiledOutput, type CompiledOutput, type NativePairOutput } from './native_pair';

import { withSharedCompileRoot } from './compile_root';
import { bindCompilerInvocation, compilerInvocation, type CompilerInvocation } from './compiler_invocation';
import { dmbcBinOverride, sharedDmbcExe } from './dmbc_cache';
import { enterDaemonScope } from './dmbc_daemons';
import { byondProvenance, nativeProvenance, observedExecutable } from './compiler_provenance';

type CompilerMode = 'byond' | 'native' | 'shadow';
const structuralCategories = ['type_set', 'type_headers', 'variable_defaults', 'procedure_table', 'procedure_flags', 'globals', 'strings_by_use', 'bytecode', 'other'];
export type ShadowAdmission = { status: 'parity' | 'invalid_report' | 'incomplete' | 'differences'; reason: string };
/** Issued configuration prerequisites do not authenticate compilation inputs. */
/** Compile workers per native request: DMB_WORKERS, else NATIVE_WORKERS, else half the available CPUs up to the daemon limit of 8. */
export function nativeWorkers(): string {
  const workers = process.env.DMB_WORKERS ?? process.env.NATIVE_WORKERS ?? String(Math.max(1, Math.min(8, Math.floor(availableParallelism() / 2))));
  if (!/^[1-9][0-9]*$/.test(workers) || !Number.isSafeInteger(Number(workers))) {
    throw new Error('DMB_WORKERS (or NATIVE_WORKERS) must be a positive integer.');
  }
  return workers;
}

export function shadowSnapshotContract(): { status: 'incomplete'; reason: string } {
  return { status: 'incomplete', reason: 'Shared source/resource closure and complete implicit compiler configuration remain unissued; shared compilation snapshot is unproven' };
}
function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}
function count(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}
/** Strict shadow parity; this does not admit a historical divergence baseline. */
export function classifyShadowReport(value: unknown, snapshot: string): ShadowAdmission {
  const invalid = (reason: string): ShadowAdmission => ({ status: 'invalid_report', reason });
  if (!object(value) || value.schema_version !== 1 || value.snapshot_id !== snapshot) return invalid('unsupported schema or mismatched comparison snapshot');
  if (typeof value.traversal_complete !== 'boolean' || typeof value.tool_complete !== 'boolean' || typeof value.complete !== 'boolean' || (value.semantic_coverage !== 'complete' && value.semantic_coverage !== 'incomplete')) return invalid('missing comparison completion fields');
  if (!count(value.total_discrepancies) || !count(value.unexplained_discrepancies) || value.unexplained_discrepancies > value.total_discrepancies || !object(value.categories) || !object(value.uncovered)) return invalid('missing or invalid discrepancy/coverage counts');
  let total = 0;
  for (const category of structuralCategories) {
    if (!object(value.categories[category])) return invalid(`missing category ${category}`);
  }
  for (const category of Object.values(value.categories)) {
    if (!object(category) || !count(category.discrepancy_count)) return invalid('invalid category count');
    total += category.discrepancy_count;
    if (!Number.isSafeInteger(total)) return invalid('category total exceeds exact numeric range');
  }
  if (total !== value.total_discrepancies) return invalid('category counts disagree with total');
  let uncovered = 0;
  for (const coverage of Object.values(value.uncovered)) {
    if (!object(coverage) || !count(coverage.occurrence_count)) return invalid('invalid uncovered count');
    uncovered += coverage.occurrence_count;
    if (!Number.isSafeInteger(uncovered)) return invalid('coverage total exceeds exact numeric range');
  }
  if (value.complete !== (value.semantic_coverage === 'complete') || (value.complete && uncovered !== 0)) return invalid('semantic coverage fields contradict uncovered evidence');
  if (!value.traversal_complete || !value.tool_complete || !value.complete) return { status: 'incomplete', reason: `comparison coverage incomplete (${uncovered} uncovered occurrences)` };
  if (total !== 0 || value.unexplained_discrepancies !== 0) return { status: 'differences', reason: `${total} structural discrepancies (${value.unexplained_discrepancies} unexplained)` };
  return { status: 'parity', reason: 'complete named structural comparison with zero discrepancies' };
}
export type CompilerExecutor = (executable: string, args: string[], options?: { throw?: boolean; cwd?: string }) => Promise<{ code: number | null; combined: string; signal?: string | null }>;
/** True when a cargo toolchain is on PATH, so `build.sh dmbc` can produce the native compiler. */
function cargoAvailable(): boolean {
  const names = process.platform === 'win32' ? ['cargo.exe', 'cargo.cmd'] : ['cargo'];
  for (const dir of (process.env.PATH ?? '').split(path.delimiter)) {
    for (const name of names) if (dir && fs.existsSync(path.join(dir, name))) return true;
  }
  return false;
}
/**
 * DM_COMPILER selects the backend: `native` (default; tools/dmb), `dreammaker` (alias `byond`) or `shadow`.
 * Unset means native when a dmbc binary exists or cargo can build one; otherwise it fails (no silent DreamMaker fallback; set DM_COMPILER=dreammaker explicitly).
 * CI pins `dreammaker` for the production compile check.
 */
export function compilerMode(): CompilerMode {
  const mode = process.env.DM_COMPILER;
  if (mode === undefined || mode === '') {
    if (process.env.NATIVE_COMPILER || nativeCompilerPath() || cargoAvailable()) return 'native';
    throw new Error('DM_COMPILER is unset and no native compiler is available (no dmbc binary, NATIVE_COMPILER or cargo). Install cargo or run `build.sh dmbc`; set DM_COMPILER=dreammaker to use DreamMaker explicitly.');
  }
  if (mode === 'dreammaker') return 'byond';
  if (mode !== 'byond' && mode !== 'native' && mode !== 'shadow') {
    throw new Error(`Unknown DM_COMPILER=${mode}; expected native, dreammaker (alias byond) or shadow.`);
  }
  return mode;
}
/** Checkout root the default native paths resolve against. */
function nativeRoot(): string {
  return path.resolve(process.env.CHECKOUT_BUILD_ROOT ?? process.cwd());
}
/**
 * NATIVE_COMPILER, else DMBC_BIN, else the machine-wide shared build (`build.sh dmbc`, lib/dmbc_cache.ts). Never a
 * per-worktree binary: a different executable is a different compiler identity and would start its own 8 GB daemon.
 */
export function nativeCompilerPath(): string | undefined {
  if (process.env.NATIVE_COMPILER) return process.env.NATIVE_COMPILER;
  const override = dmbcBinOverride();
  if (override) return override;
  const built = sharedDmbcExe('dmbc');
  return fs.existsSync(built) ? built : undefined;
}
/** NATIVE_ENGINE_TEMPLATE, else the committed template fixture. */
export function nativeTemplatePath(): string | undefined {
  if (process.env.NATIVE_ENGINE_TEMPLATE) return process.env.NATIVE_ENGINE_TEMPLATE;
  const fixture = path.join(nativeRoot(), 'tools/dmb/fixtures/native_template.bin');
  return fs.existsSync(fixture) ? fixture : undefined;
}
/** True when native is selected without an explicit executable: `build.sh dmbc` supplies it. */
export function nativeDefaultCompiler(): boolean {
  return compilerMode() === 'native' && !process.env.NATIVE_COMPILER;
}
function nativeNoDaemon(): boolean {
  const value = process.env.NATIVE_NO_DAEMON ?? '0';
  if (value !== '0' && value !== '1') throw new Error('NATIVE_NO_DAEMON must be 0 or 1.');
  return value === '1';
}
/**
 * A native compiler failure fails the build; DreamMaker is not run in its place. Fallback is opt-in: DM_COMPILER_FALLBACK=1 (or
 * DM_COMPILER_STRICT=0 explicitly). A silent fallback once hid a native compile failure on master behind a green DreamMaker build.
 */
function nativeStrict(): boolean {
  const value = process.env.DM_COMPILER_STRICT;
  if (value !== undefined && value !== '0' && value !== '1') throw new Error('DM_COMPILER_STRICT must be 0 or 1.');
  const fallback = process.env.DM_COMPILER_FALLBACK ?? '0';
  if (fallback !== '0' && fallback !== '1') throw new Error('DM_COMPILER_FALLBACK must be 0 or 1.');
  if (value !== undefined) return value === '1';
  return fallback !== '1';
}
/** Include backend configuration and actual binaries in derived-build admission. */
export function compilerCacheIdentity(): string {
  const mode = compilerMode();
  if (mode === 'byond') return mode;
  const noDaemon = nativeNoDaemon();
  const strict = mode === 'native' && nativeStrict();
  const hash = createHash('sha256');
  hash.update(mode);
  const resolved: Record<string, string | undefined> = {
    NATIVE_COMPILER: nativeCompilerPath(),
    NATIVE_ENGINE_TEMPLATE: nativeTemplatePath(),
    DMB_INSPECT: process.env.DMB_INSPECT,
  };
  for (const variable of Object.keys(resolved)) {
    const value = resolved[variable] ?? '';
    hash.update(variable);
    hash.update(value);
    if (value) {
      try { hash.update(fs.readFileSync(value)); }
      catch { hash.update('<unavailable>'); }
    }
  }
  hash.update(nativeWorkers());
  // Unset and explicit zero preserve the existing default configuration identity.
  if (noDaemon) hash.update('NATIVE_NO_DAEMON=1');
  // A prior automatic BYOND fallback cannot satisfy a native-only request.
  if (strict) hash.update('DM_COMPILER_STRICT=1');
  return hash.digest('hex');
}
/** Produce an immutable RustyDream release directory without publishing a DMB. */
export async function compileNativeBundle(dme: string, options: DreamMakerOptions, directory: string) {
  const [compiler, args] = nativeCommand(dme, options);
  args.push('--native-bundle', path.resolve(directory));
  await Juke.exec(compiler, args);
}

function nativeCommand(dme: string, options: DreamMakerOptions, artifacts?: string, invocation?: CompilerInvocation): [string, string[]] {
  // The native CLI has no equivalent version selector. Never turn a successful
  // native process into silent policy loss. Warning policy maps to dmbc flags.
  const unsupported = [
    options.namedDmVersion != null ? 'namedDmVersion' : null,
  ].filter((value): value is string => value !== null);
  if (unsupported.length) {
    throw new Error(`Native compiler does not support requested DreamMaker options: ${unsupported.join(', ')}.`);
  }
  const configuredExecutable = nativeCompilerPath();
  // The compile accepts only the one pinned engine template and the compiler carries it (`include_bytes!`), so the client passes
  // no template and no bootstrap flag: nothing ties a compiler version to a tree's copy of the file, and one latest compiler
  // serves every checkout. (Analysis commands still take an explicit --engine-template.)
  if (!configuredExecutable) {
    throw new Error('Native compiler requires NATIVE_COMPILER, or the shared build (E:/fluff-cache/dmb-bin, DMBC_BIN overrides; run `tools/build/build.sh dmbc`).');
  }
  // Resolve path-bearing configuration in the caller's cwd, before the child
  // switches to its captured namespace. PATH commands stay explicitly unobserved.
  const executable = path.isAbsolute(configuredExecutable) || /[\\/]/.test(configuredExecutable)
    ? fs.realpathSync.native(path.resolve(configuredExecutable)) : configuredExecutable;
  const workers = nativeWorkers();
  // Existing stage events stream through Juke while the child is running, so
  // an external watchdog retains the last observed stage even without a result.
  const args = ['compile', invocation?.relativeManifest ?? path.resolve(dme), '--progress', '--workers', workers];
  if (nativeNoDaemon()) args.push('--no-daemon');
  for (const define of options.defines ?? []) args.push(`-D${define}`);
  if (options.warningsAsErrors) args.push('--warnings-as-errors');
  for (const code of options.ignoreWarningCodes ?? []) args.push('--ignore-warning', code);
  if (artifacts) args.push('--artifact-directory', artifacts, '--output-store', path.join(artifacts, 'store'), '--record-inputs', path.join(artifacts, 'inputs'), '--exact-inputs', '--no-cache');
  return [executable, args];
}
class NativeResultError extends Error {}
class CompilerReplaced extends NativeResultError {}
const issuedNativeOutputs = new WeakMap<NativePairOutput, {
  configuration: NonNullable<NonNullable<NativePairOutput['publicationProof']>['target_configuration']> | undefined;
  compiler: Readonly<{ executable: string; sha256: string | null }>;
}>();
export function currentNativeTargetConfiguration(output: NativePairOutput) {
  const issued = issuedNativeOutputs.get(output);
  if (!issued) throw new Error('Native target configuration requires current compiler-issued output.');
  const { configuration, compiler } = issued;
  if (!configuration) throw new Error('Native output has no issued target configuration receipt.');
  if (!compiler.sha256 || observedExecutable(compiler.executable).sha256 !== compiler.sha256) {
    throw new Error('Native target configuration executable identity is unavailable or changed.');
  }
  return { configuration, compiler };
}
function verifyInBackground(executable: string, args: string[], dme: string, pair: string) {
  const directory = path.resolve(path.dirname(dme), '.dmbc', 'verification');
  try {
    fs.mkdirSync(directory, { recursive: true });
    const log = path.join(directory, `${pair}-${Date.now()}-${process.pid}.log`);
    const fd = fs.openSync(log, 'wx');
    try {
      const child = spawn(executable, [...args, '--verify', `--verify-pair=${pair}`], {
        detached: true, windowsHide: true, stdio: ['ignore', fd, fd],
      });
      child.on('error', error => Juke.logger.warn(`Verification could not start: ${error}`));
      child.unref();
      Juke.logger.info(`Background verification log: ${log}`);
    } finally {
      fs.closeSync(fd);
    }
  } catch (error) {
    Juke.logger.warn(`Could not schedule background verification: ${error}`);
  }
}
/** One explicitly requested live reload. No ordinary build may consume a
 * delta as a pair. Keep its output in the same checkout as the host. */
export async function compileLive(dme: string, options: DreamMakerOptions, base: string, execute: CompilerExecutor = Juke.exec): Promise<void> {
  if (!/^\d+:\d+:\d+:[0-9a-f]{32}$/.test(base) || compilerMode() !== 'native' || nativeNoDaemon()) {
    throw new Error('Live reload requires a valid image receipt and the native daemon');
  }
  const [executable, args] = nativeCommand(dme, options);
  args.push('--live-base', base);
  if (process.env.NATIVE_OUTPUT_STORE) args.push('--output-store', path.resolve(process.env.NATIVE_OUTPUT_STORE));
  const scope = enterDaemonScope(nativeRoot(), executable);
  try {
    const result = await withSlot('dm_compile', `live ${dme}`, () => execute(executable, args, { throw: false }), (m) => Juke.logger.info(m));
    if (result.code !== 0 || result.signal) throw new Juke.ExitCode(result.code || 1, result.signal ?? null);
  } finally {
    scope?.release();
  }
}

async function nativeCompile(dme: string, options: DreamMakerOptions, execute: CompilerExecutor, artifacts?: string, invocation?: CompilerInvocation): Promise<{ code: number | null; combined: string; signal?: string | null; output?: NativePairOutput }> {
  const [executable, args] = nativeCommand(dme, options, artifacts, invocation);
  const compilerIdentity = observedExecutable(executable);
  const owned = createNativeRequestDirectory('compile-result');
  const receipt = path.join(owned, 'result.json');
  args.push('--compile-result-file', receipt);
  if (!artifacts && process.env.NATIVE_OUTPUT_STORE) args.push('--output-store', path.resolve(process.env.NATIVE_OUTPUT_STORE));
  // One daemon per compiler version (DMB_DAEMON_NAMESPACE isolates a caller; a development build gets a private namespace from dmbc itself).
  const scope = nativeNoDaemon() ? undefined : enterDaemonScope(nativeRoot(), executable);
  try {
    const result = await execute(executable, args, { throw: false, ...(invocation ? { cwd: invocation.root } : {}) });
    const currentIdentity = observedExecutable(executable);
    if (JSON.stringify(currentIdentity) !== JSON.stringify(compilerIdentity)) throw new CompilerReplaced('Native executable changed during compilation.');
    if (result.code !== 0 || result.signal) return result;
    const outputProject = artifacts ? path.join(artifacts, path.basename(invocation?.relativeManifest ?? dme)) : invocation ? path.join(invocation.root, invocation.relativeManifest) : dme;
    try {
      const output = parseCompileResult(readNativeResult(receipt), executable, outputProject);
      output.provenance = nativeProvenance(output, options.defines ?? [], compilerIdentity);
      issuedNativeOutputs.set(output, { configuration: output.publicationProof?.target_configuration, compiler: Object.freeze({ ...compilerIdentity }) });
      if (!invocation && !artifacts && process.env.DMB_VERIFY_BACKGROUND === '1') {
        const verifyArgs = nativeCommand(dme, options)[1];
        if (process.env.NATIVE_OUTPUT_STORE) verifyArgs.push('--output-store', path.resolve(process.env.NATIVE_OUTPUT_STORE));
        verifyInBackground(executable, verifyArgs, dme, output.pairId);
      }
      return { ...result, output };
    }
    catch (error) { throw new NativeResultError(`Native compile succeeded without an authenticated pair result: ${error}`); }
  } finally {
    scope?.release();
    // Housekeeping cannot turn a successful native publication into a second
    // compiler invocation. Preserve/report a cleanup limitation instead.
    try {
      try { fs.unlinkSync(receipt); } catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error; }
      fs.rmdirSync(owned);
    } catch (error) { Juke.logger.warn(`Native result cleanup preserved ${owned}: ${error}`); }
  }
}
function recordShadowCompileComparison(artifacts: string, native: CompileOutcome, byond: CompileOutcome, error?: unknown) {
  try {
    fs.writeFileSync(path.join(artifacts, 'shadow-compile-comparison.json'), JSON.stringify({
      schema: 1, requestedBackend: 'shadow', actualBackends: ['native', 'byond'],
      fallback: null, inputClosure: shadowSnapshotContract(), native, byond,
      buildExitAgrees: native.buildExit !== null && byond.buildExit !== null
        ? native.buildExit === byond.buildExit : null,
      diagnosticsAgree: native.diagnosticsCaptured && byond.diagnosticsCaptured
        ? JSON.stringify(native.diagnostics) === JSON.stringify(byond.diagnostics) : null,
      ...(error === undefined ? {} : { error: String(error) }),
    }, null, 2));
  } catch (reportError) {
    Juke.logger.warn(`Shadow compile report unavailable: ${reportError}`);
  }
}
/** The compiler daemon's pipe closed under a running request: the daemon died or was stopped (a lane once saw "The pipe has been ended.
 * (os error 109)" when the shared daemon was killed mid-build). Nothing was decided about the source, so the build client runs the request once
 * more against a fresh daemon instead of failing the lane. Only this transport loss is retried; every other failure keeps its status. */
export function droppedDaemonPipe(output: string): boolean {
  return /The pipe has been ended|os error 109|os error 232|broken pipe|connection reset by peer/i.test(output);
}
async function nativeCompileRetryingDroppedPipe<T extends { code: number | null; signal?: string | null; combined: string }>(run: () => Promise<T>): Promise<T> {
  let first: T;
  try {
    first = await retryWhileAdmissionExpired(run, { holders: () => `Compile slot: ${slotsStatus(['dm_compile']).replace(/\s+/g, ' ').trim()}` });
  } catch (error) {
    if (!(error instanceof CompilerReplaced) || !privateCompilerBuild() || process.env.NATIVE_COMPILER) throw error;
    Juke.logger.warn('Compiler replaced by a concurrent build. Discarding receipt and retrying once.');
    return retryWhileAdmissionExpired(run);
  }
  if (first.code === 0 || first.signal || !droppedDaemonPipe(first.combined)) return first;
  Juke.logger.warn('Native compile: the compiler daemon dropped the connection mid-build (it died or was stopped); retrying once against a fresh daemon.');
  return await retryWhileAdmissionExpired(run);
}
export async function selectedCompiler(dme: string, options: DreamMakerOptions, byond: (capturedProject?: string, prepared?: PreparedDreamMaker, invocation?: CompilerInvocation) => Promise<ByondCompilationResult | void>, execute: CompilerExecutor = Juke.exec, prepareByond?: () => Promise<PreparedDreamMaker>, capturedInvocation?: CompilerInvocation): Promise<CompiledOutput> {
  const mode = compilerMode();
  const invocation = bindCompilerInvocation(capturedInvocation, options.defines ?? []);
  const outputProject = invocation ? path.join(invocation.root, invocation.relativeManifest) : dme;
  if (mode === 'byond') {
    const result = await byond(invocation?.relativeManifest, undefined, invocation);
    return { ...conventionalOutput(outputProject), provenance: byondProvenance(mode, options.defines ?? [], result) };
  }
  if (mode === 'native') {
    const strict = nativeStrict();
    // A private compiler has its own daemon namespace. Watching transient
    // junctions there prevents the journal from proving source edits. Use the
    // actual checkout so generators and the compiler see the same paths.
    // A named compiler in this checkout's private target already fixes the
    // namespace. Avoid fingerprinting the compiler source tree to rediscover it.
    const named = process.env.NATIVE_COMPILER;
    const pinnedPrivate = named && path.isAbsolute(named) &&
      path.relative(path.join(devCompilerDir(), privateDmbcProfile(), 'dmbc.exe'), named) === '';
    const watched = !invocation && process.platform === 'win32' && process.env.CHECKOUT_BUILD_ROOT
      && process.env.SHARED_ROOT === undefined && !process.env.COMPILE_ROOTS && (pinnedPrivate || privateCompilerBuild());
    const runLocal = () => nativeCompileRetryingDroppedPipe(() => nativeCompile(dme, options, execute, undefined, invocation));
    // One compile root per variant, viewing this worktree (lib/compile_root.ts), so the resident compiler's session is shared by
    // every worktree. Not for captured invocations (they name their own root) and not when the manifest is not a worktree file.
    const shared = invocation ? undefined : watched
      ? { result: await withSlot('dm_compile', `watched private compile ${dme}`, runLocal, (m) => Juke.logger.info(m)) }
      : await withSharedCompileRoot(
      nativeRoot(), dme, (outcome: { code: number | null; signal?: string | null }) => outcome.code === 0 && !outcome.signal,
      (run) => nativeCompileRetryingDroppedPipe(() => nativeCompile(dme, options, execute, undefined, compilerInvocation(run.root, run.relativeManifest, options.defines ?? []))),
      (message) => Juke.logger.info(message));
    const result = shared ? shared.result : await runLocal();
    if (result.code === 0 && !result.signal) return result.output!;
    // Only the typed compiler internal failure status admits fallback.
    // Setup, transport, source, cancellation and infrastructure failures retain
    // their original error/status and never invoke another compiler.
    if (result.code !== 70 || result.signal) throw new Juke.ExitCode(result.code || 1, result.signal ?? null);
    if (strict) {
      Juke.logger.warn('Native compiler exited 70; DreamMaker fallback disabled by DM_COMPILER_STRICT=1. Diagnostics are above.');
      throw new Juke.ExitCode(70, result.signal ?? null);
    }
    Juke.logger.warn('Native fallback to DreamMaker: native compiler exited 70; diagnostics are above.');
    const fallback = await byond(invocation?.relativeManifest, undefined, invocation);
    return { ...conventionalOutput(outputProject), provenance: byondProvenance(mode, options.defines ?? [], fallback, 'internal_error_70') };
  }
  // Validate native option admission before any BYOND version/preparation child.
  nativeCommand(dme, options, undefined, invocation);
  const preparedByond = prepareByond ? await prepareByond() : undefined;
  const root = path.resolve(process.env.SHADOW_ROOT ?? 'E:/fluff-cache/dmb-shadow');
  fs.mkdirSync(root, { recursive: true });
  const artifacts = fs.mkdtempSync(path.join(root, 'shadow-'));
  const stem = path.basename(outputProject).replace(/\.dme$/i, '');
  const nativeDmb = path.join(artifacts, `${stem}.dmb`);
  const nativeRsc = path.join(artifacts, `${stem}.rsc`);
  try {
    // Native publishes into this private artifact namespace; DreamMaker retains
    // the captured manifest's conventional namespace. Inspect only owned copies.
    const native = await nativeCompile(dme, options, execute, artifacts, invocation);
    fs.writeFileSync(path.join(artifacts, 'native.log'), native.combined);
    // Cancellation ends the request before any comparison compiler or inspector.
    if (native.code === 75 || native.signal) throw new Juke.ExitCode(native.code || 1, native.signal ?? null);
    // Configuration is a prerequisite, not a source/resource closure proof.
    // Preserve rejection evidence even when the reference compiler later fails.
    let configurationPrerequisite;
    try {
      if (native.code !== 0 || !native.output) throw new Error('Native compilation issued no successful output configuration.');
      if (!preparedByond) throw new Error('DreamMaker preparation issued no configuration.');
      configurationPrerequisite = sharedCompilerConfiguration(preparedByond, options.defines ?? [], native.output);
    } catch (error) {
      configurationPrerequisite = { schema: 1, status: 'incomplete', inputClosureAuthenticated: false,
        nativeTargetProfileAuthenticated: false, reason: error instanceof Error ? error.message : String(error) };
    }
    fs.writeFileSync(path.join(artifacts, 'configuration-prerequisite.json'), JSON.stringify(configurationPrerequisite, null, 2));
    let byondResult: ByondCompilationResult | void;
    try {
      byondResult = await byond(invocation?.relativeManifest, preparedByond, invocation);
    } catch (error) {
      const reference = failedCompileOutcome(error);
      const candidate = observedCompileOutcome(native.code, native.combined, native.code, native.signal ?? null);
      // This evidence is diagnostic only. Preserve the exact original failure,
      // even if report publication itself is unavailable.
      recordShadowCompileComparison(artifacts, candidate, reference, error);
      throw error;
    }
    if (native.code !== 0) {
      const reference = (byondResult ? byondResult.outcome : undefined) ?? failedCompileOutcome(undefined);
      recordShadowCompileComparison(artifacts, observedCompileOutcome(native.code, native.combined, native.code, native.signal ?? null), reference);
      Juke.logger.error(`Shadow compiler disagreement: native exited ${native.code}, DreamMaker succeeded. See ${artifacts}.`);
      throw new Juke.ExitCode(1);
    }
    const byondOutput = captureShadowOutputPair(path.resolve(outputProject), artifacts);
    fs.writeFileSync(path.join(artifacts, 'byond-output-capture.json'), JSON.stringify(byondOutput.proof, null, 2));
    const inspector = process.env.DMB_INSPECT;
    if (!inspector) throw new Error('Shadow mode requires DMB_INSPECT for named per-procedure comparison.');
    return await withCompiledOutput(native.output!, execute, async acquiredDmb => {
      const acquiredRsc = acquiredDmb.replace(/\.dmb$/i, '.rsc');
      const report = path.join(artifacts, 'structural-diff.json');
      const expected = byondOutput.dmb;
      // A comparison label identifies this evidence, never proves both compilers
      // consumed the same complete source/resource snapshot. DreamMaker currently
      // returns no authenticated read roster or effective-version receipt.
      const comparisonContext = {
        schema: 'unverified-shadow-comparison-context-v1',
        // Core-issued native observed-demand evidence stays explicitly narrower
        // than shared source/resource closure and cannot admit shadow parity.
        nativeResourceJournalAdmission: native.output!.publicationProof?.resource_journal_admission ?? null,
        project: path.resolve(outputProject), manifestSha256: createHash('sha256').update(fs.readFileSync(outputProject)).digest('hex'),
        capturedInvocation: invocation ?? null,
        requestedDefines: options.defines ?? [], requestedNamedDmVersion: options.namedDmVersion ?? null,
        requestedWarningsAsErrors: options.warningsAsErrors ?? false,
        requestedIgnoredWarningCodes: options.ignoreWarningCodes ?? [],
        nativeCompilerIdentity: compilerCacheIdentity(),
        expectedDmbSha256: createHash('sha256').update(fs.readFileSync(expected)).digest('hex'),
        nativeDmbSha256: createHash('sha256').update(fs.readFileSync(acquiredDmb)).digest('hex'),
      };
      const sourceSnapshot = shadowSnapshotContract();
      const snapshot = createHash('sha256').update(JSON.stringify(comparisonContext)).digest('hex');
      // Invocation metadata is useful evidence but cannot issue snapshot authority.
      // Even a supplied future receipt needs an authenticated producer/consumer
      // protocol before admission; no callback boolean or cast is trusted here.
      fs.writeFileSync(path.join(artifacts, 'source-snapshot-contract.json'), JSON.stringify({ comparisonContext, comparisonLabel: snapshot, sourceSnapshot, configurationPrerequisite, preparedByondCompiler: preparedByond ?? null, byondInvocation: byondResult ? byondResult.invocation : null }, null, 2));
      const inspected = await execute(inspector, ['structural-diff', expected, acquiredDmb, report, snapshot], { throw: false });
      if (inspected.code !== 0) {
        Juke.logger.error(`Shadow comparison failed: inspector exited ${inspected.code}. See ${artifacts}.`);
        throw new Juke.ExitCode(1);
      }
      const resourceReport = path.join(artifacts, 'resource-diff.json');
      const resourceCompared = await execute(inspector, ['rsc-diff', byondOutput.rsc, acquiredRsc, resourceReport, snapshot], { throw: false });
      let resourceAdmission: ReturnType<typeof classifyResourceReport>;
      if (resourceCompared.code !== 0) {
        resourceAdmission = { status: 'incomplete', reason: `resource inspector failed or exceeded its 32MiB entry bound (${resourceCompared.code})` };
      } else {
        try { resourceAdmission = classifyResourceReport(JSON.parse(fs.readFileSync(resourceReport, 'utf8')), snapshot); }
        catch (error) { resourceAdmission = { status: 'invalid_report', reason: String(error) }; }
      }
      fs.writeFileSync(path.join(artifacts, 'resource-admission.json'), JSON.stringify(resourceAdmission, null, 2));
      let admission: ShadowAdmission;
      try { admission = classifyShadowReport(JSON.parse(fs.readFileSync(report, 'utf8')), snapshot); }
      catch (error) { admission = { status: 'invalid_report', reason: String(error) }; }
      const structuralAdmission = admission;
      if (admission.status === 'parity' && resourceAdmission.status !== 'parity') admission = resourceAdmission;
      if (admission.status === 'parity') admission = sourceSnapshot;
      fs.writeFileSync(path.join(artifacts, 'structural-admission.json'), JSON.stringify({ ...admission, structuralAdmission, resourceAdmission, sourceSnapshot, outputCapture: byondOutput.proof }, null, 2));
      if (admission.status !== 'parity') {
        Juke.logger.error(`Shadow ${admission.status}: ${admission.reason}. See ${report}.`);
        throw new Juke.ExitCode(1);
      }
      Juke.logger.info(`Shadow structural parity: ${report}`);
      return { ...conventionalOutput(outputProject), provenance: byondProvenance(mode, options.defines ?? [], byondResult) };
    });
  } finally {
    // Preserve small diagnostics/receipts, remove only this invocation's bulky outputs.
    const store = path.resolve(artifacts, 'store');
    if (path.dirname(store) === path.resolve(artifacts) && path.dirname(path.resolve(artifacts)) === root) {
      try { fs.rmSync(store, { recursive: true, force: true }); }
      catch (error) { Juke.logger.warn(`Shadow store cleanup: ${store}: ${error}`); }
    }
    for (const file of [nativeDmb, nativeRsc, path.join(artifacts, 'byond-captured.dmb'), path.join(artifacts, 'byond-captured.rsc')]) {
      try { if (fs.existsSync(file)) fs.chmodSync(file, 0o666); fs.unlinkSync(file); } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ENOENT') Juke.logger.warn(`Shadow cleanup: ${file}: ${error}`);
      }
    }
  }
}
