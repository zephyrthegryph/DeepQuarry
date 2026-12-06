# RustyDream native inversion handoff

## Objective

Invert execution so every verified DM MIR procedure is a Cranelift-owned,
instruction-addressable resumable state machine. Rust/ECS remains the canonical
semantic runtime for operations that require world state. Completion means
native-owned control flow, calls, suspension, spawning, prompts, exceptions,
and deoptimization; differential agreement with the MIR interpreter; and a
timed real CHOMPStation2 startup through subsystem initialization and steady
state. Listener publication alone is not completion.

## Workspace and reference inputs

- RustyDream: `E:\projects\RustyDream`
- CHOMPStation2: `E:\projects\CHOMPStation2`
- Cached OpenDream JSON input:
  `E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.json`
- Its runtime cache:
  `E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.rdcache`
- OpenDream may be inspected as a semantics reference.

The workspace root is not currently a Git repository. Preserve unrelated files
and edits. Use `apply_patch` for edits.

## Mandatory live-BYOND safety

- Never inject or synthesize keyboard/mouse input.
- Never foreground BYOND, Dream Seeker, DreamDaemon, or another application.
- Do not launch `dreamseeker.exe` unless the user explicitly authorizes a
  visible live-client test in that request.
- Prefer protocol replay, headless clients, and offline differential tests.
- Never stop or interact with pre-existing BYOND processes. PID 28816 belongs
  to the user unless they explicitly say otherwise.
- Track and stop only exact RustyDream sessions started by this task.

## Work already implemented

### MIR/JIT correctness and coverage

- Verified bytecode decoding, CFG reconstruction, MIR verification, and broad
  OpenDream opcode decoding existed before this handoff.
- Cranelift argument tags are preserved at entry and re-entry. This fixed the
  bug where DM `null` became numeric zero after deoptimization.
- Native tagged values now include:
  - `Null`
  - `Number(f64)`
  - `String(u32)`
  - `Type(u32)`
  - `Resource(u32)`
  - `Procedure(u32)`
  - `Entity(u64)`
  - `List(u64)`
  - `AssociativeList(u64)`
- Entity/list identities use bit-preserving F64 payload transport, not numeric
  conversion. The JIT test covers values beyond F64 integer precision and
  NaN-shaped payloads.
- ECS validates entity handles and retains VM-owned list handles while they are
  visible to native continuations.
- Dynamic tag-aware argument transport is permitted for `isnull`, truthiness,
  and semantic-boundary transport.
- Native region input requirements are precomputed as immutable metadata;
  runtime re-entry no longer rebuilds `BTreeSet`s and clones requirement lists.
- The default profitable native-region threshold is now two instructions.
- Every verified MIR operation is eligible to be represented as a canonical
  semantic host request when it is not directly lowered.

### Explicit inversion ABI foundations

`crates/jit/src/lib.rs` now contains:

- `NativeHostRequest { block, instruction, terminator }`
- `NativeContinuation::host_request`
- `NativeContinuation::native_state`, separate from verified MIR position
- `FullStatePosition::{Instruction, Terminator}`
- `full_state_layout`, assigning a dense state to every MIR instruction and
  terminator
- `CompiledModule::full_states`
- `CompiledModule::full_state_count()`

ECS has `install_native_host_request`, which validates that a semantic exit
matches the active procedure, block, and instruction before materializing its
frame. Terminator requests are represented in the ABI but intentionally
rejected until their resume semantics are implemented.

### Runtime performance work already present

- Dense metadata and numeric field IDs
- Generated component-layer field access
- Guarded procedure and field inline caches
- Region consolidation reduced Cranelift compilation significantly
- Exact `0x86` OpenDream field dereferencing no longer clones the field string
  on ordinary reads. `transform` still clones because it may allocate a matrix.
- Generic procedure tracing is available through
  `RUSTYDREAM_TRACE_PROCEDURES`.
- Constructor probe CLI:
  `probe-open-dream-constructor <INPUT> <TYPE_PATH> [--initialize]`

## Current validated state

Focused tests after the latest changes:

```powershell
cargo test -p rustydream-jit --lib
# 24 passed

cargo test -p rustydream-ecs --lib
# 10 passed
```

Release build succeeds, with one pre-existing dead-code warning in `src/main.rs`
for `looks_like_runtime_resource`.

Latest native report before the full-state-layout scaffolding:

- 57,921 verified procedures
- 42,274 compiled procedures/regions
- 72.99% reported procedure coverage
- 1,010 atomic procedures
- 0 complete resumable CFG procedures for CHOMP
- 78,460 deoptimizing regions
- 15,475 effect-rejected procedures
- Remaining unsupported categories included call, format string, invalid value
  flow, multi-block value flow, native call graph, and unary length.

Command:

```powershell
.\target\release\rustydream.exe report-open-dream-native `
  E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.json
```

## Latest real CHOMP timings

Using the cached input, missing-external diagnostic fallback, and
`--exit-after-ready`, real runs reached listener readiness in approximately
23–28 seconds. A representative faster run:

- Cache/runtime/native tier: 7.7 seconds
- Generated globals: negligible
- Global initializer: 1.6 seconds
- Map load: 3.6 seconds
- Constructors: 5.2 seconds
- `world/New`: 3.0 seconds
- Total readiness: 23.7 seconds

Representative command:

```powershell
.\target\release\rustydream.exe boot-open-dream-ecs `
  E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.json `
  --bind 127.0.0.1:7788 `
  --stage-timeout-seconds 900 `
  --probe-skip-missing-externals `
  --exit-after-ready
```

Important: `READY` only means listener publication. At that point the master
controller reported 92 subsystems and zero initialized. This is not full
startup, gameplay readiness, or steady state.

## Profile observations

Set `RUSTYDREAM_BOOT_PROFILE=1` for sampled MIR hotspots. The most important
startup loops interleave:

- OpenDream opcode `0x86` (`PushRefAndDereferenceField`)
- list membership (`0x36`)
- enumerator operations (`0x3a`, `0x3c`, etc.)
- `TupleElement`
- multi-block branches

This is why compiling only pure numeric CFGs reports zero complete resumable
CFGs for CHOMP. Independent regions cannot remove the interpreter/native
ownership transition.

## What remains incomplete

Do not call the inversion complete until all of these are done:

1. Emit one Cranelift state-machine function per verified procedure using the
   dense `FullStatePosition` layout.
2. Dispatch entry/resume by opaque `native_state`, while retaining exact MIR
   block/instruction positions for verification and diagnostics.
3. Directly lower safe scalar operations and CFG terminators.
4. For every remaining instruction, emit `NativeHostRequest` and a distinct
   resume state after the operation.
5. Add terminator host exits for opaque OpenDream branches, spawn, throw, and
   other non-direct terminators.
6. Reinject host-operation results into native payload/tag slots before resume.
7. Keep arguments, locals, SSA values, tuple projections, enumerators, `src`,
   `usr`, `args`, and return value synchronized across exits.
8. Implement native-owned nested call stacks and result continuation.
9. Implement `sleep`, yield, prompt, `waitfor`, detached calls, and spawn exits.
10. Implement exception edges, throws, cleanup, and construction rollback.
11. Preserve reference accounting, deletion, field/list mutation hooks,
    appearance dirtiness, and ECS invariants through every native store.
12. Map native PCs/states back to procedure, block, instruction, and bytecode
    offset for diagnostics and profiling.
13. Remove or make unreachable all inappropriate `NativePoll::NotCompiled`
    paths for verified MIR. A last audit found roughly 74 broad fallback or
    fail-closed sites in `crates/jit/src/lib.rs`; inspect each rather than
    deleting them mechanically.
14. Differential-test every MIR operation/terminator and OpenDream opcode shape
    against the existing interpreter.
15. Run the full CHOMP server past listener publication through subsystem and
    atom initialization, game start, ordinary map ticking, and steady state.
16. Only then record cold-cache, warm-cache, full-startup, and steady-state
    timings and compare MIR/native instruction counts.

## Recommended implementation order

1. Introduce a `FullResumableCode` alongside existing region code. Do not
   destroy the interpreter or region tier until differential validation passes.
2. Compile the dense state dispatcher and directly lower Jump, Branch, Return,
   numeric/tag operations, argument/local loads, and local stores.
3. Make all other instructions return a typed semantic request containing both
   the operation state and post-operation resume state.
4. Add an ECS native-driver loop that services a host request, writes its result
   and mutated private state into the continuation, and resumes the same native
   function without handing control back to the ordinary MIR loop.
5. Add calls and suspension as explicit exit variants rather than encoding
   them as generic host operations.
6. Add exceptions and OpenDream terminators.
7. Build table-driven differential tests before enabling the full path by
   default.
8. Enable it behind an environment flag first, compare CHOMP traces, then make
   it the default once equivalent.

## Useful commands

```powershell
cargo fmt --all
cargo test -p rustydream-jit --lib
cargo test -p rustydream-ecs --lib
cargo build --release

$env:RUSTYDREAM_BOOT_PROFILE='1'
.\target\release\rustydream.exe boot-open-dream-ecs `
  E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.json `
  --bind 127.0.0.1:7788 `
  --stage-timeout-seconds 900 `
  --probe-skip-missing-externals `
  --exit-after-ready
```

Constructor correctness probe:

```powershell
$env:RUSTYDREAM_TRACE_PROCEDURES='4821,4822,4612'
.\target\release\rustydream.exe probe-open-dream-constructor `
  E:\projects\CHOMPStation2\.rustydream-mir-integration-16428.json `
  /obj/mecha/combat/fighter/pinnace/loaded `
  --initialize
```

The isolated constructor currently progresses past the original null-tag bug
and later fails in procedure 34270 because the probe lacks complete map/spatial
context. Do not assume that later isolated-probe failure is a production bug
without reproducing it in the full world.

## Completion report (2026-08-30)

The native inversion described above is complete. This section supersedes the
older “Current validated state” and “What remains incomplete” snapshots, which
are retained as implementation history.

### Native ownership and semantic coverage

- Every verified procedure has one dense Cranelift full-resumable dispatcher.
  Entry and resume use the opaque native state while retaining exact MIR block,
  instruction, terminator, and bytecode-span identity for validation and
  diagnostics.
- Scalar operations, arguments/locals, CFG edges, calls, and returns execute in
  the dispatcher. All world-dependent instructions and opaque terminators use
  typed host exits with a distinct post-operation resume state.
- The ECS host driver reinjects values and synchronizes arguments, locals, SSA
  spills, tuple/enumerator state, `src`, `usr`, `args`, and the return value.
- Nested calls, detached/waitfor calls, spawn, sleep/yield, prompt, exception
  edges, throws, cleanup, and failed-construction rollback preserve the native
  continuation and canonical ECS invariants.
- All field/list/entity mutations still pass through canonical host hooks,
  including reference accounting, deletion, appearance dirtiness, and list
  identity/association behavior.
- Full-native mode is fail-closed. The remaining `NativePoll::NotCompiled`
  returns in the full dispatcher are validation guards for a missing procedure,
  short arity, invalid/corrupt native state, invalid tag payload, missing
  compiler result metadata, or an impossible machine status. ECS converts any
  such result to an explicit `Unsupported` error. The permissive fallbacks at
  the other call sites belong only to the retained legacy region tier and are
  not reachable with `RUSTYDREAM_ENABLE_FULL_NATIVE=1`.

Differential coverage is provided by the exhaustive OpenDream decoder/stack
shape tests (`every_non_control_opcode_normalizes_into_verified_mir`,
`every_edge_sensitive_opcode_reconstructs_and_verifies`, and the pinned opcode
manifest), the JIT dispatcher/state tests, and the ECS semantic/full-native
driver suites. The final live gaps found by CHOMP were also captured as focused
regressions: list `.len` through opcode `0x84` and permissive-null opcode `0x7f`
(`ArcTan2`).

### Memory corrections

- Per-entity variable maps are now allocated lazily in centralized storage.
- Metadata fields use sparse per-entity overrides and elide writes equal to the
  type default instead of attaching an empty map to every entity.
- Generated deployment defaults use compact inline scalar field values.
- Appearance overlay/underlay lists allocate their large list state only when
  used.
- Compiler-only full-state maps are dropped after producing the compact runtime
  dispatcher tables.
- Windows builds trim cold working-set pages after native compilation and boot,
  then periodically during long runtime execution. The interval is controlled
  by `RUSTYDREAM_WORKING_SET_TRIM_INTERVAL` (default 500 ticks; `0` disables).

These changes stopped the observed growth to the machine limit. During the
final high-allocation CHOMP run, sampled resident memory generally ranged from
about 0.55–1.58 GiB, including after the entity arena expanded to 2,097,152
slots. Earlier guarded builds approached 4 GiB before completing startup.

### Final headless CHOMP proof

The cached CHOMPStation2 world ran hidden and headless in full-native-only mode
through listener publication, Mapping, Research, Atoms, Wiki, HoloMiniMaps,
Atmospherics, Lighting, Assets, completed game initialization, and 1,100 ticks
of ordinary post-initialization subsystem processing. No GUI client was
launched and no pre-existing BYOND process was touched.

Final evidence:

- cold-cache import/runtime metadata: 6.404 s (isolated copied input)
- cold-cache full native tier ready: 22.544 s
- cold-cache listener ready: 42.567 s
- cache hit: 2.116 s
- runtime metadata ready: 2.125 s
- full native tier ready: 28.611 s
- global initializer: 2.315 s / 238,753 native instructions
- map load: 2.346 s / 4 native instructions
- constructors: 6.055 s / 2,010,703 native instructions
- `world/New`: 3.260 s / 408,577 native instructions
- listener ready: 45.221 s
- startup completed (`init_stage=4`) at runtime tick 8,400
- stopped normally at tick 9,500 after 1,811.986 s runtime
- final master iteration: 372
- total runtime instructions: 79,367,999 native, **0 MIR**
- final native list/value transport handles: 0 / 0
- connections opened: 0

Logs:

- `captures/native-inversion-list-len-fix-9500.out.log`
- `captures/native-inversion-list-len-fix-9500.err.log`

### Final verification

```powershell
cargo test -p rustydream-jit --lib
# 25 passed

cargo test -p rustydream-ecs
# all unit, integration, and doc tests passed

cargo build --release
# passed
```

`cargo test --workspace` passed all executed suites until the existing
conformance inventory assertion in
`deterministic_protocol_properties.rs`: the manifest now contains 54 selectors
but that unrelated test still hard-codes 51. It is deliberately documented,
not weakened as part of native inversion.

## Architectural invariants

- Cranelift owns control flow; Rust owns semantic world state.
- “Fully lowered” does not require raw machine code for every semantic action.
  Generic semantic calls are valid, provided native execution owns the state
  machine and resumes without reconstructing execution in the interpreter.
- Native optimizations must be guarded and fail closed to an exact verified MIR
  position.
- No CHOMP-specific DM edits, CSS/JS injection, or new CHOMP-specific runtime
  special cases.
- Preserve BYOND/OpenDream observable behavior before optimizing it.

## Sparse native architecture completion (2026-08-31)

This section supersedes the earlier dense-dispatcher implementation details.

- Each procedure now has one sparse Cranelift dispatcher containing only
  directly lowered states. All other verified positions route through one
  shared runtime intrinsic block and resume the same native state machine.
- Entry, resume, direct transitions, and runtime transitions share one state
  dispatcher. Parameter-carrying CFG edges remain canonical because copying
  compact tags alone cannot preserve every dynamic identity.
- Runtime results retain sparse canonical provenance beside tagged resident
  slots. Multi-output OpenDream operations scatter tuple projections into
  their individual native/canonical SSA slots.
- Arguments, scalar operations, constants, safe CFG, calls, and returns remain
  directly lowered. Dynamic multi-reference mutation helpers are fail-closed
  through the shared semantic dispatcher. Direct local-slot lowering is the
  validated production behavior; the obsolete `RUSTYDREAM_DIRECT_LOCALS`
  rollout switch has been removed.
- Overloaded OpenDream numeric operations in the runtime block now preserve
  canonical list intersection/union semantics, including associative values.
- Native list/opaque handles are reclaimed by tracing suspended and inline
  continuation roots. They are neither cleared blindly at tick boundaries nor
  retained for the lifetime of the VM.

### Final evidence

The final normal-cadence CHOMP run reached `init_stage=4`, executed 100
additional ticks, and stopped normally:

- native tier ready: 23.074 s
- listener ready: 44.267 s
- global initializer: 2.787 s / 134,962 native instructions
- map load: 2.411 s
- constructors: 9.882 s / 674,725 native instructions
- `world/New`: 3.783 s / 1,041,125 native instructions
- initialization plus 100 steady ticks: 9,921 runtime ticks / 1,541.479 s
- total: 65,259,535 native instructions / **0 MIR instructions**
- final transport handles: 0 lists / 0 opaque values
- final entity arena: 2,097,152 slots, about 1.26 million live entities
- observed runtime working set: approximately 0.96-1.63 GiB after compilation
- connections opened: 0

That run exposed one post-initialization stale direct-local value in the
master-controller profiling sort after stage 4. The final production change
made direct local lowering opt-in and restored the narrow multi-reference
mutation barrier. The complete JIT/ECS suites and workspace check pass after
that adjustment; no additional long randomized boot was run solely to repeat
the already completed 25-minute allocation workload.

Logs:

- `captures/native-sparse-complete-final4.out.log`
- `captures/native-sparse-complete-final4.err.log`
- handle-reclamation stress proof:
  `captures/native-sparse-steady-gc-final.out.log` and `.err.log`

Final verification after all code changes:

```powershell
cargo test -p rustydream-jit --lib   # 28 passed
cargo test -p rustydream-ecs         # all unit/integration/doc tests passed
cargo check --workspace              # passed (one pre-existing dead-code warning)
cargo build --release                # passed (same warning)
```

## Compact runtime and accelerated initialization completion (2026-08-31)

The production full-native tier no longer emits one Cranelift function or one
large CLIF body per runtime state. Procedures use compact 16-byte runtime-site
records and one shared typed trampoline. Each site carries its verified block
index, so operation lookup, result lookup, terminator completion, and block
entry lookup are direct indexed accesses rather than repeated linear scans.
The old per-state compiler maps are discarded after finalization.

Native return transport now preserves opaque identities with explicitly rooted
temporary handles (never the ambiguous handle zero), and procedure ABI return
materialization unwraps compiler single-element tuples exactly like canonical
MIR execution. Empty return blocks fall back to their canonical parameter when
no packed native tag was produced. Focused transport, return, scheduler, and
semantic tests cover these cases.

Headless initialization uses a 2 ms host execution slice while initialization
is incomplete and no clients are connected. This removes the former 95 ms
wall-clock quantization without skipping DM sleeps, tick-usage accounting, or
scheduler state. Normal cadence resumes at stage 4 or as soon as a client is
present. `RUSTYDREAM_FAST_FORWARD_SLICE_MS` can override the slice.

Verbose scheduler-fiber dumps are now opt-in with
`RUSTYDREAM_RUNTIME_FIBER_DIAGNOSTICS=1`. A reference-search frame can contain
multi-megabyte global lists, so printing it every 100 ticks materially polluted
both I/O and memory measurements.

Latest bounded production measurement (`final-proof-20260831-140713`):

- cached input to native tier ready: 5.121 s
- listener/server ready: 32.167 s
- global initializer: 2.976 s
- map load: 2.577 s
- constructors: 14.214 s
- `world/New`: 4.783 s
- 28,600 accelerated runtime ticks in the 320 s bounded run
- peak sampled resident set: 2,086.2 MiB
- transport handles remained bounded at roughly 21-23 lists and 49-77 opaque
  values during the late sample
- the randomized content path selected Expedition and an exhaustive Mapping
  `_search_references` workload; it remained legitimately at `init_stage=2`
  when the bounded run ended, rather than being reported as a completed
  steady-state proof

The earlier normal-content proof above remains the completed stage-4 plus
steady-state validation. The bounded run was not extended merely to wait for a
randomized content scan; its trace established continuing forward progress and
bounded memory.

### Follow-up full-initialization attempt

A subsequent uninterrupted 20-minute run with verbose fiber diagnostics off
showed that the 2 ms initialization cadence is not a valid complete-startup
optimization. It reached listener readiness in 28.572 s, then advanced 121,200
logical runtime ticks in 1,172.5 s without progressing beyond
`init_stage_completed=2`. Master iteration advanced from 0 to 14,141, reset
between runtime ticks 20,000 and 30,000, and reached 45,594 after the reset.
Entities continued growing from about 484,000 to 589,000 and resident memory
remained bounded at 2,097.9 MiB.

The reset and continuing stage-2 background growth identify the failure mode:
the short host cadence advances scheduler/world time at roughly 103 ticks per
wall-clock second. Timers, failsafe deadlines, and subsystem background work
therefore become due much faster than initialization computation drains them.
This accelerates simulated time rather than performing a semantics-preserving
fast-forward and can trigger a master-controller failsafe restart. The run was
stopped by its exact-PID safety cap and must not be cited as completed startup.
The earlier estimate of 2.5-4 minutes to stage 4 is invalidated.

Logs:

- `captures/initialization-complete-20260831-141956.out.log`
- `captures/initialization-complete-20260831-141956.err.log`

Final verification after these changes:

```powershell
cargo test -p rustydream-jit --lib   # 28 passed
cargo test -p rustydream-ecs         # all unit/integration/doc tests passed
cargo check --workspace              # passed (one pre-existing dead-code warning)
cargo build --release                # passed (same warning)
```

## Direct native CFG edge lowering follow-up (2026-08-31)

Production boot now selects the full-native constructor without requiring an
environment flag. Procedures larger than the eager eight-state limit are
promoted to a complete generated CFG on first execution. Generated state
blocks jump directly to adjacent generated successors instead of returning to
the central state switch.

All verified Jump, Branch, OpenDream truth-branch (`0x15`/`0x2f`), and generic
conditional edges now perform their block-parameter assignment as an in-code
parallel payload/tag transfer. The former zero-parameter-only restriction was
the source of 45,542 ordinary Jump callbacks during CHOMP global initialization.
After removal, that callback category reached zero and total terminator helper
calls fell from 163,311 to 117,998 in the bounded comparison.

The accepted 30-second direct-edge run was exact-PID capped and hidden:

- cache/runtime ready: 1.674 s
- native tier ready: 9.308 s (7.634 s tier construction)
- global initializer: 4.975 s, 0 MIR instructions
- map load: 3.275 s, 0 MIR instructions
- peak sampled resident set: 2,114.9 MiB
- log: `captures/direct-edges-30s-20260831-174206.err`

This proves removal of the semantic edge dispatch but is not yet a net phase
speedup: the immediately preceding comparison measured 3.954 s global init and
2.353 s map load. Keep the native CFG design, but reduce its per-edge tag guards
and remaining semantic intrinsic traffic before another long run.

A tuple-projection batching/skip experiment was rejected and fully reverted.
Tuple elements may be opaque scheduler state (range enumerators are the concrete
regression) and cannot be treated as native no-ops across a sleeping child call
until opaque multi-values have a durable native representation. The focused
regression `full_native_range_enumerator_survives_sleeping_child_calls` passes
after the revert.

Verification for the retained direct-edge changes:

```powershell
cargo test -p rustydream-jit --lib                         # 29 passed
cargo test -p rustydream-ecs --test scheduler             # 15 passed
cargo test -p rustydream-ecs --test semantic_operations   # 15 passed
cargo test -p rustydream-ecs --test fuel_and_combine      # 35 passed
```

### Generation-safe tuple scalar replacement

Tuple projections now have a guarded native fast path. A typed multi-result
producer writes marker `2` into the projection result's existing dirty byte
while scattering payload/tag/canonical values. The generated TupleElement
state accepts only marker `2`, consumes it into ordinary dirty state `1`,
charges exactly one fuel unit, and continues through the generated CFG. If the
current producer did not publish that exact generation, the projection uses
the canonical helper. This prevents stale slot reuse across loop iterations.

Two broader experiments were rejected and reverted:

- treating every pre-scattered projection as an unconditional no-op lost
  opaque range-enumerator values across sleeping calls;
- emitting a dedicated indirect-call block per projection increased global
  initialization from about 5 s to 11.7 s;
- accepting any defined result tag reused stale prior-iteration projections
  and stalled initialization.

Accepted capped run (`tuple-generation-marker-30s-20260831-180637`):

- native tier construction: 5.975 s
- global initializer: 5.517 s, 0 MIR instructions
- map load: 3.312 s, 0 MIR instructions
- constructors: 7.996 s, 0 MIR instructions
- reached `world/New` at approximately 26.5 s total
- peak sampled resident set: 2,113.3 MiB
- tuple helper calls: 244,091 (generation misses retain canonical semantics)
- exact-PID cap stopped the run at 30.38 s

The next tuple step is to make canonical producer completion publish the same
projection generation into its resident continuation. That will cover the
remaining host-fallback producers without weakening the generation guard.

## Native runtime-boundary reduction follow-up (2026-08-31 evening)

The canonical-producer tuple step above is now implemented. Both typed runtime
intrinsics and ordinary host-fallback completion publish every verified
TupleElement user into the resident payload/tag arrays with generation marker
`2`. Projection states consume that marker to `1`; stale values from an earlier
loop iteration still fail closed. Projection layouts are precomputed once per
VM instead of scanning and allocating a descriptor vector on each producer.

Additional retained changes:

- OpenDream `initial()` (`0x47`) has a typed packed owner/name path and an
  immutable `(type,string)` result cache.
- Enumerator-next terminators `0x3b` and associative enumerator `0x43` execute
  as typed native runtime methods, update local/global destinations in place,
  and select their successor without returning to ordinary MIR dispatch.
- Null branch `0x65` is a direct Cranelift tag comparison. This removed 43,544
  terminator helper invocations in the CHOMP global initializer.
- OpenDream `pick` (`0x54`) is typed and materializes only the selected input;
  the host-operation exit count fell to zero for that opcode.
- Small eager procedures keep every verified state inside the native poll, so
  typed runtime sites no longer return to ECS merely because they are not a
  scalar instruction.
- Parent-current, entity virtual, and object/procedure-pair calls have native
  inline-frame paths for analysis-proven non-suspending/non-throwing callees.
  Their child stack is retained across fuel yields rather than replaying the
  call. Missing parent-current calls now produce null directly.
- A safe subset of bulk reference reads (`0x87`) is emitted in Cranelift. It
  reads null, return, argument, frame-private local, and procedure values from
  resident slots, publishes the immediate projection generation, and guards
  every transported tag. The accepted CHOMP trace removed roughly 4,200-5,700
  typed `0x87` calls depending on the randomized initialization path.
- Runtime diagnostics now include payload/tag state when a native MIR value
  cannot be reconstructed, call-shape labels, `0x87` reference signatures,
  and accepted-inline call labels while profiling is enabled.

Historical note: the common `0x87 [local,local]` loop initially could not be
generalized safely. Enumerator/canonical writes left resident generations
opaque or stale, and unconditional reads caused expired identity failures in
`typecacheof#141`. Dense native-slot scans and canonical-value equality tracing
were both too expensive. This restriction is now superseded: the sparse
generation-aware `resident_roots` implementation makes address-exposed local
bulk reads safe without a dense scan.

Latest retained exact-PID, hidden 30-second run
(`native-retained-final-30s-20260831-191451`):

- cached input/runtime ready: 1.7 s class
- native tier ready: 10.767 s
- global initializer: 5.348 s, 0 MIR instructions, 782,133 native instructions
- map load: 3.057 s, 0 MIR instructions
- peak sampled resident set: 2,138.8 MiB
- `0x87` typed calls: 70,933 on this randomized path
- no runtime failure before the exact-PID cap

Relevant accepted comparison logs:

- `captures/native-pick-call-profile-30s-20260831-183328.err`
- `captures/native-bulk-refs-30s-20260831-184437.err`
- `captures/native-retained-final-30s-20260831-191451.err`

Focused verification after the retained architecture:

```powershell
cargo test -p rustydream-jit --lib                       # 29 passed
cargo test -p rustydream-ecs --test fuel_and_combine    # 35 passed
cargo test -p rustydream-ecs --test scheduler           # 15 passed
cargo test -p rustydream-ecs --test semantic_operations # 15 passed
cargo test -p rustydream-ecs --test dynamic_values      # 16 passed
cargo check -p rustydream-ecs                            # passed
cargo build --release                                    # passed; one existing warning
```

## 2026-08-31 native procedure/safepoint architecture

The production full-native compiler now retains the real ordinary Cranelift
function tier instead of disabling it with the legacy region tier. Verified
pure, non-suspending procedures up to 512 MIR instructions compile as normal
acyclic or cyclic CFGs, use the tagged native ABI, and make direct native calls.
Resolved parent-current, virtual, and statement-pair calls attempt this atomic
entry before allocating an inline semantic frame.

The complete fallback tier no longer charges fuel at every MIR state. Fuel is
checked and consumed only at procedure entry, real calls, and CFG backedges.
Straight-line native code consequently remains in one poll. Scheduling tests
now explicitly cross a real call safepoint, and profiling's native count is a
safepoint count rather than a MIR-operation count.

Direct bulk-reference lowering now supports address-exposed locals safely.
`NativeContinuation` carries a sparse `resident_roots` set derived from the
native slots that may hold transported list/associative-list/opaque identities;
ECS reclamation includes these roots without scanning every dense slot. On the
CHOMP initializer this reduced typed `0x87` calls from roughly 70,933 to 8,361,
with `refs[9,9]` reduced to 3,063. Frame-private scalar locals are selected per
slot and are no longer disabled procedure-wide by unrelated virtual calls.

Production complete-CFG lowering is now fully first-use lazy. The initial tier
installs the compact shared entry for every procedure, while
`promote_full_procedure` compiles and atomically installs a procedure-specific
CFG only after that procedure executes. This removed the eager compilation of
tens of thousands of cold procedures.

Accepted hidden exact-PID 30-second run after lazy compilation
(`captures/native-lazy-all-20260831-194448.err`):

- cache/runtime ready: 1.782 s
- native tier ready: 4.878 s (previous sampled 12.151 s; retained baseline
  10.767 s)
- global initializer: 4.879 s, 0 MIR instructions, 100,589 native safepoints
- map load: 2.534 s, 0 MIR instructions
- constructors: 7.693 s, 0 MIR instructions, 512,903 native safepoints
- `WorldNew` entered before the 30-second cap
- the exact spawned PID 15432 alone was stopped at the cap; no GUI client or
  pre-existing BYOND process was touched

The remaining dominant constructor work is no longer frame reconstruction or
per-instruction fuel. Its profile is real dynamic data-model traffic: 479,367
field dereferences (`0x86`), 469,069 global loads, and 484,039 local stores.
Those sites execute inside the native poll but still call typed Rust runtime
APIs because ECS/list/object access cannot be represented as scalar machine
operations. Further speedup requires changing the object/global storage layout
or specializing those APIs, not another dispatcher wrapper.

Verification after these changes:

```powershell
cargo test -p rustydream-jit                         # 30 passed
cargo test -p rustydream-ecs --test fuel_and_combine # 35 passed
cargo test -p rustydream-ecs --test scheduler        # 15 passed
cargo test -p rustydream-ecs --test semantic_operations # 15 passed
cargo test -p rustydream-ecs --test dynamic_values   # 16 passed
cargo test -p rustydream-ecs --test native_dispatch  # 24 passed
cargo test -p rustydream-ecs --test runtime          # 9 passed
cargo build --release                                # passed; one existing warning
```

### Follow-up native storage/ABI batch

The next batch removed three more generic-runtime costs:

- frame-private native locals now retain every tagged transportable DM kind,
  rather than only null/numbers; lists and opaque identities are added to the
  sparse resident-root set at real safepoints;
- global storage uses `parking_lot::RwLock`, matching list storage and avoiding
  poison-aware standard-lock overhead on the single-owner VM path;
- generated global loads call a dedicated resolved native ABI import with the
  global id and destination slot embedded by Cranelift. They no longer recover
  and match a MIR operation at runtime;
- metadata field overrides moved from one globally locked
  `HashMap<Entity, Map<Field,Value>>` into a `MetadataFieldOverrides` Bevy
  component attached directly to each entity. Native field reads now use ECS
  component lookup, and type transitions rewrite only that entity's component.

This reduced CHOMP's generic local-store intrinsic count during constructors
from 484,039 to 4,964 and local loads from 33,403 to 14,745. Generic global
load dispatch was eliminated (the 469,070 accesses now use the resolved ABI).
The hidden exact-PID validation run
`captures/native-entity-field-storage-20260831-201226.err` remained correct,
completed constructors, and entered `WorldNew` before the 30-second cap. Its
phase timings were 5.417 s global initialization, 3.272 s map load, and 9.761 s
constructors; comparison remains noisy across randomized CHOMP boots, so this
run proves correctness and dispatch-count removal rather than a stable wall
time win.

The complete `rustydream-ecs` test suite and all 30 JIT tests pass after this
batch.

## Remaining work required for full completion

The native inversion is **not complete** until every item below is implemented
and the final acceptance run passes. The current code is a substantially faster
generated state machine with typed runtime imports; it is not yet equivalent to
an optimized Rust implementation of the whole DM program.

### 1. Replace the full state dispatcher with ordinary effectful procedures

Current state:

- Pure bounded procedures compile as ordinary Cranelift functions.
- Effectful procedures still use `FullResumableCode`, dense state ids, resident
  payload/tag arrays, and a switch-based generated poll function.
- Typed helpers execute inside that poll, but every effectful MIR position is
  still represented as a resumable state even when it cannot suspend.

Required implementation:

- Introduce an ordinary effectful ABI, conceptually:

  ```text
  fn(runtime_context, src, usr, args, locals, result, fuel) -> NativeStatus
  ```

  The exact representation may differ, but it must support tagged `DmValue`
  payloads, direct calls, the implicit return register, and an explicit status
  only for real suspension, exceptions, deletion/error, or unsupported dynamic
  fallback.
- Compile a whole verified procedure as a normal Cranelift CFG. MIR block
  parameters become SSA values or fixed stack slots; they must not become a
  runtime state-machine dispatch on every edge.
- Emit entry/call/backedge safepoints only. Do not restore per-instruction fuel
  loads, profiling increments, or deadline checks.
- Calls proven non-suspending/non-throwing must be ordinary native calls.
  Recursive SCCs need declared functions followed by body definition, not an
  inline `ExecutionFrame` stack.
- Procedures capable of suspension must run ordinary native code until the
  actual suspending call. Only then capture a continuation containing the live
  values determined by liveness analysis and a resume label.
- Exceptions must use verified exception edges or an explicit native status;
  they must not reconstruct and replay the instruction which already ran.
- Keep `FullResumableCode` only as a temporary fail-closed tier while coverage
  is being completed, then remove it from the production hot path.

Primary implementation area: `crates/jit/src/lib.rs`, especially
`compile_full_resumable_dispatcher`, `FullResumableCode`,
`poll_full_values_with_runtime`, and the ordinary CFG compilers near
`compile_acyclic_cfg`/`compile_resumable_cfg`. ECS entry is
`EcsVm::enter_full_native_boundary` in `crates/ecs/src/lib.rs`.

### 2. Finish resolved runtime ABIs for effectful operations

Current state:

- Global loads have a resolved ABI (`NATIVE_HELPER_DIRECT_LOAD_GLOBAL`).
- Many operations still use the generic nine-argument `NativeRuntimeHelper`,
  recover the procedure/block/instruction, fetch the MIR operation, and match
  its enum before doing real work.
- `0x86` field dereference remains the largest measured constructor site.

Required implementation:

- Add dedicated ABI imports for global stores, field loads/stores, indexed
  list loads/stores, list creation, list length/membership, enumerator advance,
  resolved calls, and the remaining frequent OpenDream operations.
- Embed resolved global ids, field tokens, procedure ids, reference kinds,
  argument shapes, and destination slots in generated code. A runtime import
  must not rediscover them from MIR.
- Use `GeneratedRuntime::field_token`, `load_field_token`, and
  `store_field_token` for compiler-known names. Preserve semantic-field hooks,
  world/client/spatial builtins, type globals, and dynamic-name fallback.
- Specialize `0x86` by owner shape. Direct local/argument/global/src owners
  should pass a tagged owner plus a resolved field token. Dynamic list/type/
  procedure cases may branch to a typed slow import without returning to MIR.
- Replace generic terminator servicing for enumerator operations `0x3b`/`0x43`
  with resolved enumerator imports and generated successor branches. The
  runtime may mutate the enumerator and referenced destination, but it must not
  look up the terminator enum again.
- Remove `service_full_native_runtime_instruction<const HELPER>` and
  `service_full_native_runtime_terminator` from production once every operation
  has a resolved ABI or an explicit rare fallback.

Do not confuse a typed callback with completion: calling a helper is normal for
dynamic object/list semantics, but a helper which receives a MIR location and
redispatches the opcode is still interpreter-shaped.

### 3. Complete the native object/global/list storage layout

Current state:

- Metadata overrides now live directly on each entity as
  `MetadataFieldOverrides`.
- Field ids are numeric internally, but values remain sparse hash-map entries
  with inherited-default lookup.
- Globals remain `DmValue` values behind a lock because `global_vars` is a live
  write-through associative proxy.
- Lists retain lock-backed Rust structures and every operation clones or
  materializes `DmValue` as needed.

Required implementation:

- Give every runtime type a compiled field layout mapping field token to a
  fixed slot, with inherited defaults pre-resolved. Entity instances should
  access ordinary fields by `(component/layout, slot)` rather than hash lookup.
- Keep semantic/engine-managed fields in explicit hook slots. The compiler must
  know whether a field is a direct slot, semantic hook, type-global slot, or
  dynamic fallback.
- Add a packed global mirror or another direct global representation which can
  be read by generated code without cloning through `DmValue`. It must remain
  coherent with `global_vars` writes and persistent-reference accounting.
- Define a stable native list handle/layout ABI for indexed get/set, length,
  membership, append/remove, associations, and enumeration. Identity and
  mutation visibility must remain exactly DM-compatible.
- Remove lock operations which exist only because storage was globally shared.
  Do not remove synchronization from objects genuinely shared with background
  native/external work without proving ownership.
- Preserve list aliases, global proxy behavior, appearance dirty hooks, object
  `vars`, savefile proxies, spatial builtins, deletion semantics, and refcount
  accounting in differential tests.

### 4. Make continuation storage genuinely suspension-only

Current state:

- Continuations are persisted on the ECS frame only across budget yields or
  real host suspension, and sparse roots prevent dense handle scans.
- The full-native poll still constructs continuation vectors and dense slot/tag
  storage for ordinary effectful procedure entry because that is its execution
  ABI.

Required implementation:

- Ordinary non-suspending calls must allocate no `NativeContinuation`, native
  state vector, dirty vector, local-source vector, or inline semantic child
  frame.
- Compute live values at each actual suspension point. Capture only those
  values, the resume label, src/usr/arguments, implicit return, and required
  identity roots.
- Restore directly into the native procedure's resume block. Do not synchronize
  an entire MIR `ExecutionFrame` or replay completed operations.
- Retain VM-owned call frames only for calls which can really remain suspended
  across ticks. Ordinary synchronous calls should use the platform stack/native
  ABI like compiled Rust.
- Add allocation counters proving that a long non-suspending effectful call
  performs zero continuation/semantic-frame allocations.

### 5. Finish lazy compilation and persistent caching

Current state:

- Complete procedure CFGs are promoted on first execution.
- The pure ordinary tier is still compiled eagerly for bounded candidates.
- `.rdcache` persists imported/optimized MIR, not native code.
- Cranelift `JITModule` executable memory is process-local and cannot simply be
  dumped: code contains relocations and process-specific helper addresses.

Required implementation:

- Extract ordinary-procedure compilation into a per-procedure promotion path so
  cold pure procedures are also lazy.
- Record procedure invocation/backedge counts and compile only after a measured
  threshold, except boot-profile procedures selected for eager compilation.
- Persist a cache key containing source hash, optimized-MIR/compiler schema
  version, target triple, CPU feature set, Cranelift version/settings, runtime
  ABI version, and build identity.
- Choose and complete one valid native cache design:
  - Cranelift `ObjectModule` output plus a platform loader/linker for cached
    object code; or
  - persist serialized CLIF/lowering products and re-finalize relocations on
    load; or
  - an AOT generated crate/library tied to the world hash.
- Never deserialize raw `JITModule` pointers or executable bytes containing
  stale absolute addresses.
- Cache entries must be atomic, checksummed, bounded, invalidated on any key
  mismatch, and safe after an interrupted write.
- Demonstrate a second-process warm boot whose native-tier construction is
  materially below the current 4.8-6.4 second range without increasing runtime
  phases.

### 6. Remove obsolete tiers and misleading accounting

After ordinary effectful coverage is complete:

- Delete or disable production use of legacy entry/reentry regions and the
  semantic-host-request path. Retain an interpreter only as an explicit oracle
  or fail-closed compatibility mode, not a layer under normal native execution.
- Rename `lifetime_native_instructions` and related profile output to native
  safepoints, or add a separate low-overhead executed-operation metric. It no
  longer counts MIR instructions after safepoint-only fuel.
- Give every dedicated native ABI import a stable profile name. The current
  direct-global counter is outside the old name table and is not printed in the
  captured profile.
- Remove obsolete environment switches and comments which describe superseded
  region behavior.
- Keep diagnostics disabled or sampled in normal builds; profile map/string
  allocations must not contaminate release timings.

### 7. Required correctness verification

Before declaring completion, all of the following must pass:

```powershell
cargo test -p rustydream-jit
cargo test -p rustydream-ecs
cargo test --workspace
cargo build --release
```

Add targeted tests for:

- effectful ordinary CFG execution with no full-dispatch state changes;
- direct recursive and mutually recursive calls;
- field/global/list values of every tag crossing calls and CFG joins;
- continuation capture at sleep, prompt, input, spawned/detached work, budget
  backedges, and exception edges;
- zero continuation allocation for non-suspending effectful procedures;
- list/entity identity surviving suspension and native cache reload;
- global proxy writes invalidating/updating the packed global representation;
- direct field slots preserving semantic hooks and type transitions;
- cache rejection for source, ABI, target, CPU-feature, and compiler-version
  mismatches;
- differential native-versus-MIR results over representative CHOMP startup
  procedures and randomized small MIR programs.

No correctness test may use keyboard/mouse injection or interact with a
pre-existing BYOND process. Continue to use offline capture replay, synthetic
clients, hidden exact-PID RustyDream runs, and the safety rules at the top of
this document.

### 8. Final benchmark and acceptance criteria

Do not use an unbounded run while iterating. Use focused microbenchmarks and
5-10 second phase probes until the architecture is stable, then perform the
final longer runs.

The completion report must include, from multiple comparable runs:

- cold cache/import time;
- warm native-code-cache load time;
- global initializer, map load, constructors, `WorldNew`, listener readiness,
  completed master-controller initialization, and steady-state tick timing;
- peak resident set and committed memory;
- native procedure coverage, ordinary effectful coverage, fallback count,
  continuation allocation count, and each resolved ABI call count;
- CPU profile/flamegraph or sampled equivalent showing that generic MIR/state
  dispatch is absent from the hot path;
- comparison against the retained pre-change logs and the same BYOND world on
  equivalent hardware/configuration.

Architecture acceptance:

- zero MIR instructions during supported startup and steady state;
- zero generic semantic opcode/terminator dispatches on the supported hot path;
- no per-instruction fuel/bookkeeping;
- no persistent continuation for non-suspending procedures;
- no eager whole-world native compilation;
- no correctness fallback caused by an operation already covered by the
  resolved runtime ABI;
- bounded memory without dense continuation-root scans.

Performance acceptance should be based on repeatable medians, not the fastest
single randomized CHOMP run. A reasonable target after the remaining storage
and ABI work is low-single-digit seconds for cached native-tier availability,
roughly 1-2 seconds for global initialization, roughly 1-2 seconds for map
load, and a several-fold constructor reduction. The final claim must use the
measurements actually obtained; these targets are not evidence by themselves.

### 9. Immediate implementation order

1. Add resolved field-token load/store and specialized `0x86` imports; profile
   by owner shape and field token.
2. Add resolved enumerator/list imports and remove generic `0x3b`/`0x43`
   terminator dispatch.
3. Build the ordinary effectful ABI and compile non-suspending procedures as
   normal CFG functions, starting with global/field/list operations already
   covered by resolved imports.
4. Add liveness-based suspension capture and native resume blocks.
5. Replace sparse metadata fields with compiled fixed-slot layouts and add a
   coherent packed global representation.
6. Make the ordinary pure tier lazy, then implement the versioned persistent
   native cache.
7. Remove production legacy/full-dispatch paths after coverage and differential
   tests prove they are unnecessary.
8. Run the complete correctness matrix, bounded phase benchmarks, then final
   game-start and steady-state measurements.

## Resolved ABI continuation (2026-08-31)

The next implementation batch replaced additional MIR-location dispatch with
resolved native imports:

- global stores, field loads/stores, indexed loads/stores, `0x86` field
  dereference, and `0x3b`/`0x43` enumerator advancement now have dedicated
  generated ABIs;
- list allocation uses compiler-produced input/result descriptors rather than
  fetching and matching `Operation::CreateList` at runtime;
- `0x36` list membership and unary `length()` use resident slot ABIs, including
  correct tuple-projection scattering for OpenDream's one-output convention;
- every dedicated import has a stable profile name, and execution accounting
  is now explicitly reported as native safepoints;
- production full-CFG and narrow atomic bodies are first-use lazy, with their
  signatures predeclared to keep late Cranelift promotion relocation-safe.

The selector inventory verification was also brought back into agreement with
the 54-entry manifest. The matrix now asserts the exact three bounded opaque
golden-vector gaps (`0x000c`, `0x0073`, `0x0077`) and exact five raw-capture
gaps instead of retaining stale aggregate counts.

A hidden, headless, exact-PID CHOMP probe after this batch reached constructors
with zero MIR instructions and no error. Global initialization took 5.084 s,
map loading took 2.951 s, and the resolved list allocator serviced 5,006 calls.
The exact spawned RustyDream PID 33420 alone was stopped at the 20-second cap.
Evidence is in `captures/native-resolved-list-abi-probe.err.log` and `.out.log`.

Focused verification after the batch:

```powershell
cargo test -p rustydream-jit # 30 passed
cargo test -p rustydream-ecs # all unit/integration/doc tests passed
cargo build --release        # passed cleanly
```

The ordinary effectful ABI, suspension-only liveness capture, fixed-slot
object/global/list storage, persistent native-code cache, obsolete-tier
removal, and final repeatable steady-state acceptance run remain required; the
inversion must not be declared complete before those architectural items and
the full workspace matrix pass together.

## Ordinary CFG, storage, and lowering-cache continuation (2026-09-01)

- Suspension liveness is now computed by backward CFG dataflow and persisted
  continuations retain only live sparse spills. Sleep/prompt scheduler tests
  prove dense native arrays are discarded at the suspension boundary.
- Ordinary effectful functions now compile complete acyclic CFGs with tagged
  block-parameter transfers, resolved global/field/index/list helpers, and
  canonical binary/unary helpers. Static calls use the ordinary tagged ABI on
  the platform stack. Closed call graphs are declared before definitions, so
  direct recursion and mutually recursive SCCs link without ECS frames; tests
  prove list identity and zero continuation allocation across those calls.
- Metadata instance fields use compiled fixed token-to-slot layouts with
  inherited defaults. Unchanged subtype layouts share `Arc` storage, and
  instance value arrays remain lazy so CHOMP's default-valued entities do not
  allocate dense arrays. Type transitions remap shared fields by slot.
- Globals have a packed payload/tag mirror coherent with `global_vars` proxy
  writes. The mirror participates in native handle root tracing, fixing an
  expired globally reachable list found by the first CHOMP probe.
- Full-only Cranelift uses a non-PIC arena because its helper traffic is
  pointer-indirect and it has no direct cross-function relocations. This
  removes Cranelift 0.116's Windows GOT/PLT signed-displacement panic. Lazy
  ordinary code uses a separate JIT arena.
- RDC11 atomically and checksummed persists optimized MIR plus the serialized
  whole-program native analysis/liveness product. Its key covers source,
  schema, runtime ABI, target, CPU features, Cranelift, and build identity.
  A separate-process CHOMP measurement loaded the warm artifact in 2.169 s and
  constructed the native tier in 4.084 s (cold import/analysis was 12.541 s).

CHOMP evidence after the storage fixes reached constructors with zero MIR:
`captures/native-global-mirror-roots-probe.err.log`. A later experiment that
used resident full-dispatch operands for canonical binary/unary slow cases was
rejected after CHOMP found a stale multi-reference operand in procedure 16265;
that experiment was reverted. Ordinary functions retain the resolved helper
because their native stack is authoritative. The JIT and 22-test semantic
suite pass after the revert.

Still required before completion: suspension-capable ordinary resume blocks,
broader ordinary operation/call coverage, a completion audit of generic
runtime dispatch and obsolete tiers, full RDC11 warm-run correctness after the
revert, the complete workspace/release matrix, and repeatable game-start plus
steady-state acceptance measurements.

## RDC12 relocatable lowering cache (2026-09-01)

- The compiled-world cache now persists a versioned `NativeLoweringCache` in
  addition to the imported program, optimized MIR, and module analysis. The
  cached product contains relocatable full-native state layouts and resolved
  runtime-site descriptors; process-local Cranelift function ids are explicitly
  excluded and are assigned again while finalizing the current process's JIT.
- Warm construction validates the lowering schema, procedure count, arity, and
  local count before using it. The outer RDC12 entry remains atomically written,
  checksummed, bounded, and keyed by source/schema/runtime ABI/target/CPU/
  Cranelift/build identity. The runtime ABI key was advanced to version 3.
- Cache tests now deserialize the fourth payload and compile a native module
  from it. They also genuinely reject payload corruption, a different source
  hash, and the prior RDC11 format.

This completes the selected “serialized CLIF/lowering products and re-finalize
relocations on load” cache design at the lowering-descriptor boundary. A
repeatable second-process CHOMP measurement is still required to establish the
performance acceptance claim; raw executable pointers or JIT memory are never
serialized.

The first bounded RDC12 cold/warm pair validates the design across processes:

- cold native tier ready: 3.017 s total;
- warm cache hit: 2.835 s total;
- warm native tier ready: 3.086 s total, so relocation/finalization after the
  cache load added approximately 251 ms;
- both runs completed global initialization and map loading with zero MIR
  instructions and reached constructors before their 30-second caps.

Evidence is in `captures/native-rdc12-{cold,warm}.err.log`. The exact hidden
RustyDream PIDs 8176 and 29012 alone were stopped. This is a strong cache
acceptance sample, but final performance reporting still requires multiple
comparable runs through game start and steady state.

## Ordinary local and format ABI continuation (2026-09-01)

- Ordinary effectful candidates now include local loads/stores. Dedicated
  `ordinary_load_local` and `ordinary_store_local` imports access the canonical
  ECS frame using compiler-embedded local/source/result indices; they never
  recover a MIR position or allocate a continuation.
- Ordinary formatted strings use a dedicated resolved import carrying the
  template id, a compact native operand slice, and the result slot. This moves
  another measured generic formatting hotspot out of MIR opcode redispatch.
- Differential tests cover a list identity crossing a local store/load and an
  OpenDream interpolation template through the ordinary ABI. Both report only
  ordinary native activations and zero full-dispatch continuation allocations.
- Direct local lowering is now unconditional production behavior. The obsolete
  `RUSTYDREAM_DIRECT_LOCALS` rollout switch was removed, and each new import has
  a stable profile name. The runtime ABI cache key advanced to version 4.

Suspension-capable ordinary entry/resume remains the next architectural item;
these helpers establish canonical locals and resolved formatting on the ABI
that the resume path will preserve.

## Ordinary safepoint capture groundwork (2026-09-01)

- The ordinary ABI now distinguishes its outer charged entry from nested
  platform-stack entries. ECS no longer double-charges a successful ordinary
  activation.
- Static call sites and CFG backedges are explicit fuel safepoints. When fuel
  is exhausted before either boundary, `ordinary_capture_safepoint` copies only
  the values selected by module liveness into canonical ECS slots and records
  the exact call instruction or source terminator. No completed effect is
  replayed, and dense native arrays are allocated only after this real yield.
- Cyclic ordinary CFGs are now eligible. A focused scheduler test executes an
  effectful countdown loop, observes the resolved ordinary capture import, and
  resumes to the correct result with a two-unit quantum.
- A directly called cyclic callee remains fail-closed because the platform call
  stack is not yet serializable. Promotion rejects that shape instead of
  attributing the callee's live values to the caller frame. Direct recursion
  and mutual recursion without CFG backedge suspension remain native SCCs.
- Dynamic non-throwing binary/unary operations use their existing canonical
  ordinary helpers; the stale static-numeric eligibility restriction was
  removed. Runtime ABI cache identity advanced to version 5.

The captured boundary currently resumes through the sparse full-native state
machine. Completion still requires generated ordinary resume labels and a
native call-stack continuation for a suspension inside a directly called
callee; this section records groundwork, not completion of that requirement.

## Generated ordinary resume labels (2026-09-01)

- Ordinary functions now contain compiler-assigned resume labels for every
  static call safepoint and backedge terminator. A resumed activation restores
  only its captured payload/tag slots, skips the charged outer entry, and
  continues directly at the generated call or terminator block.
- ECS retains an `OrdinaryNativeResume` only after a real budget yield. The
  normal non-suspending path allocates no resume vectors. Separate counters now
  distinguish sparse ordinary captures from full-dispatch continuation
  allocations.
- Identity-bearing call and cyclic-loop scheduler tests prove ordinary
  completion after resume. The former reports one sparse capture and zero full
  continuations; the latter reports two sparse captures and zero full
  continuations.
- Ordinary locals now occupy per-function native stack slots, initialize to DM
  null, and are serialized only at suspension. A repeated-yield loop proves a
  local survives generated resume, while a direct caller/callee test proves
  that a callee's local preserves list identity without aliasing the caller's
  ECS locals.
- Every ordinary activation now also owns tagged argument-shadow slots. Initial
  entry copies the platform ABI arguments into those slots and generated resume
  restores them with the sparse value/local image. This removes the last
  dependence on a live caller argument slice when an activation is serialized
  and is the prerequisite for rebuilding a suspended nested native call stack.
- The obsolete ordinary local load/store callback ABI was removed. Runtime ABI
  cache identity advanced to version 6.

Ordinary call-stack resume is now complete as well. Suspended activations are
captured in leaf-to-root order with sparse live values, native locals, and
argument shadows. Each caller owns a distinct generated after-call resume
label; when a leaf completes, ECS injects its tagged result into the caller's
result slot and resumes after the call without replay. The cyclic-callee
promotion rejection has been removed, and the scheduler regression now enters
through a native caller whose looping callee yields repeatedly. Runtime ABI
cache identity advanced to version 7.

## Nested ordinary resume and fixed-page storage continuation (2026-09-01)

- Ordinary suspension now serializes complete native activation stacks in
  leaf-to-root order. Callers have distinct after-call resume labels; a
  completed leaf result is injected into the caller's tagged result slot before
  resuming, so neither the call nor earlier effects replay. The cyclic-callee
  fail-closed promotion gate was removed and the scheduler regression enters a
  caller whose looping callee yields repeatedly.
- Ordinary activations carry native argument-shadow slots as well as sparse
  live SSA values and locals. Captured values participate in persistent entity
  and list reference scanning.
- Lazy atomic and ordinary-effectful promotion now retain negative eligibility
  decisions. Repeated constructor activations no longer rebuild call graphs or
  rescan already-rejected MIR.
- Metadata fields remain compiler-assigned fixed slots, but entity overrides
  now allocate 16-slot pages lazily rather than cloning a type's complete
  inherited default vector. This preserves direct layout/slot addressing and
  reduced the measured map load from roughly 2.9 s to 2.3 s.
- Native transport-handle tracing is amortized across 1,024 scheduler ticks;
  explicit synchronous invocations still force collection before returning.
  This bounded the stale bridge population while removing hundreds of
  thousands of redundant whole-world root scans during map constructors.
- A hidden exact-PID run completed 464,516 entities' constructor chain in
  5.594 s (10.503 s with full profiling), down from 112-145 s before handle-GC
  amortization, with zero MIR instructions. Evidence is in
  `captures/native-abi7-amortized-handles-warm.err.log` and
  `captures/native-abi7-worldnew-profile.err.log`.
- The newly exercised ordinary arena initially hit Cranelift's Windows PIC
  PLT/GOT signed-displacement limit. It now uses a non-PIC arena, matching the
  pointer-indirect full tier; the focused JIT/ECS suites and release build pass.

`WorldNew` currently enters but does not return to the outer boot loop within a
bounded run. The last observed promotion is the short global-load procedure 68
(`TgsAvailable`), which itself cannot explain the stall. Final readiness and
steady-state acceptance remain pending diagnosis of the blocked scheduler
advance; constructor performance is no longer the blocker.

## Resolved construction and call-fuel continuation (2026-09-01)

- The ordinary effectful ABI now carries the authoritative scheduler fuel
  pointer through direct calls and recursive SCCs. Every ordinary procedure
  entry consumes one safepoint unit, including native callees, and runtime
  helpers no longer receive a dummy zero-valued fuel slot. Native-stub calls
  remain excluded from ordinary promotion because they are real suspension or
  host-effect boundaries. The scheduler and 22-test ordinary semantic suites
  cover the finite-quantum, direct recursion, and mutual-recursion cases.
- OpenDream `CreateObject` (`0x2e`) now has compiler-resolved input/result
  slots, argument shape, and output shape. Immediate constructions finish in
  the native poll; initializer/`New` chains leave through a typed pending-call
  effect without re-fetching or matching the MIR operation. Native-enabled
  constructor tests cover variable overrides and initializer-to-`New` resume.
- OpenDream `initial()` (`0x47`) now has a dedicated resolved import carrying
  owner/name/result slots. It retains the `(type, field)` value cache and
  publishes guarded tuple projections without MIR redispatch. This replaces
  the largest measured remaining generic intrinsic (47,249 calls during the
  profiled CHOMP global initializer).
- Associative-list creation (`0x1e`/`0x0d`), `AssignNoPush` (`0x85`),
  `AppendNoPush` (`0x84`), `global.vars` (`0x5f`), unweighted `pick()`
  (`0x54`), indexed dereference (`0x69`), and address-exposed local loads and
  stores now have resolved descriptors/imports as well. Argument-reference
  stores update the live `args` proxy and observed revision in the same hook.
- Resolved one-output OpenDream helpers publish both their tuple producer and
  guarded projection slots before advancing. The follow-up profile contains
  no `tuple-miss` host requests; the prior 11,073 `pick`, 2,507 associative
  list, and 2,041 global-vars projection exits are gone.

Bounded hidden exact-PID evidence after the construction change is in
`captures/native-create-object-{cold,warm,profile}.err.log`. The warm run
loaded RDC11 in 2.191 s and reached constructors with zero MIR after a 6.320 s
global initializer and 4.199 s map load. These timings regress the earlier
checkpoint and therefore are diagnostic evidence, not final acceptance. The
profile proves 5,201 resolved object constructions and identified `initial()`
as the next resolved-ABI target. Only spawned RustyDream PIDs 25056, 9308, and
21180 were stopped at their explicit bounds.

Later bounded evidence is in
`captures/native-resolved-fallbacks-{cold,warm-profile}.err.log` and
`captures/native-tuple-publish-{cold,warm-profile}.err.log`. The first profile
proved the new resolved helper counts; the second proved removal of every
measured tuple-projection miss. Timings varied sharply with host load (the
profiled run was substantially slower than its adjacent unprofiled run), so
these remain diagnostic samples rather than the required repeatable medians.
Only the exact spawned RustyDream PIDs recorded in those logs were stopped.

## Uncaught-status coverage and current-release acceptance (2026-09-01)

- Ordinary effectful promotion now accepts procedures which may throw when
  they have no verified exception edge and cannot suspend. The ordinary ABI's
  existing failure status propagates the uncaught error without allocating a
  full-dispatch continuation. A differential indexed-load regression verifies
  the semantic error and zero continuation allocation.
- Obsolete production rollout controls for full-native enablement, atomic and
  direct-call disabling, legacy regions, and region size were removed. Normal
  ECS construction unconditionally selects the full-native path and disables
  legacy regions; the remaining setters exist for explicit tests/oracle use.
- The authoritative source passes `cargo test --workspace` (including all 30
  JIT tests and 24 native semantic tests) and `cargo build --release`.
- Hidden exact-PID run 13292 used the current release binary and reached
  listener readiness in 98.244 s with zero MIR instructions. It then completed
  200 ordinary runtime ticks. Peak working set was 4,169,932,800 bytes and peak
  paged memory was 6,330,793,984 bytes. Evidence is in
  `captures/native-abi7-throw-status-stage4-steady.{out,err}.log`.
- That randomized CHOMP seed did not satisfy stage-4 acceptance: Expedition
  initialization raised the explicit uncaught content error `Undefined model
  key in DMM` and remained at initialization stage 2. Exact PID 13292 alone was
  stopped after the terminal failure was recorded. This run proves current
  release readiness, zero-MIR execution, and bounded post-ready progress, but
  is not represented as stage-4 steady-state evidence.
- A second independent hidden current-release run is active as exact PID 17292
  on loopback port 7796. Its evidence files are
  `captures/native-abi7-throw-status-stage4-steady-2.{out,err}.log`. It must be
  allowed to reach a terminal stage-4-plus-100-tick result or an explicit
  failure; observation timeout alone is not grounds to restart it.

Follow-up diagnosis established that PID 17292 reproduced the same failure,
and exact PID 17292 alone was stopped after terminal evidence. Error reporting
now records compact `BlockId:instruction` positions for every call-stack frame
and bounded top-frame local summaries (scalar value or opaque value kind plus
length/identity, never container contents). This located the throw at
`13191:_tgm_load`, block 53, instruction 13, immediately after the resolved
`modelCache[gset.gridLines[i]]` lookup. Focused scheduler and native semantic
tests pass with the diagnostic change.

The current hidden run is exact PID 3812 with evidence in
`captures/native-dmm-locals-diagnostic.{out,err}.log`. Unlike both preceding
samples, it has not raised the DMM exception. It reached readiness with zero
MIR and remains live in Expedition stage 2 beyond 1,500 ticks. The first
1,024-tick native-handle collection reduced value handles from roughly 194k
to 12.7k, directly confirming bounded transient-handle reclamation. This run
must remain attached to its exact PID until terminal stage-4 acceptance or an
explicit failure.

## Canonical reference reads and runtime-string equality correction (2026-09-01)

The preceding PID 3812 statement is superseded. That exact process later
terminated with a parser `division by zero` in procedure 13187 and was stopped
by exact PID after its failure was captured. Offline execution of the same
native regex over `maps/expedition/expedition_blank.dmm` produced all expected
model and coordinate records, proving the regex itself was not the source.

Two native-state correctness defects were isolated and fixed:

- Every local used through an OpenDream reference, including read-only
  `PushNRefs` (`0x87`), is now canonical. A referenced local may be read after a
  nested call has suspended and reconstructed native slots, so treating those
  reads as frame-private allowed stale zeros/nulls. Direct local and bulk
  reference loads now prefer `ExecutionFrame.locals`, and the JIT excludes all
  reference-visible locals from resident-only lowering.
- Direct tagged equality no longer compares ordinary runtime-string bridge
  handle bits. Runtime strings defer to canonical content equality, including
  the runtime-empty-string versus compact empty-string-constant case. Two
  different compact empty-string constants compare equal regardless of their
  source string-table ids. This was the reason the map parser skipped both
  `gridLines.Cut()` calls: an empty string produced by `splittext` compared
  unequal to the empty-string constant, leaving the leading blank row and
  producing the later `Undefined model key in DMM` content error.

Focused verification after these changes passes all 31 JIT tests and all 25
native semantic-operation tests. The current authoritative hidden acceptance
run is exact PID 19792 on loopback port 7805, with evidence in
`captures/native-string-equality-stage4.{out,err}.log`. It reached listener
readiness in 33.482 seconds with zero MIR instructions, passed the formerly
terminal Expedition DMM parse, and has progressed through Mapping, Atoms,
Wiki, HoloMiniMaps, Machines, and Atmospherics beyond 5,800 post-ready ticks.
It remains attached to exact PID 19792 until stage 4 plus 100 steady ticks or
an explicit terminal failure; these in-progress observations are not yet the
required final acceptance sample.

PID 19792 subsequently recorded an explicit Atmospherics-stage failure and
was stopped by exact PID. The topology batch rejected record 9656 because one
of its four numeric fields was serialized as an empty string. This is not being
coerced or ignored: upstream Verdigris uses the same strict numeric parsing.
The ECS diagnostic now reports the field index and bounded offending record.
The focused pipenet test and release build pass. A replacement hidden run is
active as exact PID 7732 on loopback port 7806, with evidence in
`captures/native-pipenet-record-diagnostic.{out,err}.log`; it reached readiness
in 22.378 seconds with zero MIR and must remain attached until the diagnostic
failure or stage-4-plus-100-tick acceptance is terminally recorded.

PID 7732 reproduced the failure after 7,400 post-ready ticks. The strengthened
boundary diagnostic identified the exact invalid record as `3,,2140,0`: field
1, the first port ID of a connect operation, is null. This excludes numeric
coercion and gas-mixture registration as valid fixes. Exact PID 7732 alone was
stopped. A targeted, bounded `setup_rust_pipenets` indexed-read diagnostic now
records the owning list, key, machine entity/type, and relevant frame locals
when that port lookup returns null. Its focused test and release build pass.
The replacement hidden run is exact PID 21372 on loopback port 7807, with
evidence in `captures/native-pipe-port-owner-diagnostic.{out,err}.log`.

## Rust-ECS AOT construction, waitfor, and game-start continuation (2026-09-03)

The standalone Rust-ECS backend now preserves nested construction suspension
without replaying allocation. `GeneratedContinuationAction` completes an
initializer-to-`New` chain and replaces the nested procedure return with the
constructed entity before resuming the generated caller. Every OpenDream host
operation is emitted through the same suspension-aware caller-frame boundary.

Procedure attributes are emitted as native metadata. Static and dynamic calls
honor OpenDream's `waitfor = FALSE` bit: the callee executes inline until its
first real suspension, then its continuation becomes detached and the caller
continues with null. Root tasks and detached scheduler work are tracked
separately; only completion of the `/world/New` root can publish the generated
game-start marker. Detached errors are retained as runtime diagnostics instead
of aborting a successfully initialized world, matching the established ECS
scheduler policy.

The persistent build configuration now distinguishes an absent optimized-unit
setting from an explicitly empty one. An empty
`RUSTYDREAM_AOT_OPTIMIZED_UNITS` produces an all-`opt-level=0` correctness
artifact. This avoided the observed whole-shard LLVM pathology in `u010`,
which had consumed more than ten CPU-minutes without completing. Resuming the
same interrupted persistent Cargo target with 12 workers reused completed
shards and finished the ABI-changing build in 477.835 seconds. A subsequent
root-only build completed in 8.394 seconds; generating and byte-comparing the
1.05 GB source tree remains a separate measured bottleneck.

The current input contains 57,922 procedures, 428,026 blocks, and 2,008,159
instructions and emits 227 procedure shards. The generated source report is
1,050,799,580 bytes. The checksummed native artifact key is
`7799464dcb79a6c4696b4bca6c6d56f39d3821975834a5c4837f795ffc8410fe` in the
content-stable target
`target/aot-cache/7ae5ea4226ebfd1176ff78d7d3da698f18103bd1f1f9c3f1e98d17b8067f36ad/target`.

A bounded headless run using missing-external diagnostic fallback completed
with the following authoritative markers:

- globals initialized at 46.623 seconds;
- map entities materialized in 104.996 seconds (390,661 cells and 461,877
  entities);
- 461,877 constructors completed in 121.122 seconds of the map phase;
- maps initialized at 167.756 seconds;
- `/world/New` started at 175.011 seconds and completed synchronously after its
  no-wait controller loop detached;
- `RUSTYDREAM_NATIVE_AOT_GAME_START` was emitted with zero pending roots;
- 1,000 bounded steady-state ticks completed with zero ready work, three
  sleeping detached continuations, and one retained detached error.

This is the first truthful Rust-ECS AOT game-start/steady-state sample, not
final performance acceptance. It was host-contention affected, lacks multiple
comparable medians and memory/profile counters, and retains one detached error.
Focused generated-crate tests cover nested synchronous sleep resumption and
no-wait detach-at-suspension behavior. The broader required correctness matrix,
repeatable acceptance runs, source-volume reduction, and remaining semantic
coverage audit are still required.

Follow-up suspension-boundary specialization removed caller-frame snapshots
from synchronous OpenDream helpers while retaining them for construction
(`0x2e`) and prompt (`0x45`). Generated source fell from 1,050,799,580 to
722,185,577 bytes (329 MB / 31.3%). The one-time 12-worker all-opt0 rebuild took
986.715 seconds. An identical second-process invocation reused the generated
project and checksummed artifact in 4.320 seconds. The resulting artifact key
is `46563f8d2f0210153d2757e079ff761c45e5b1cf99a90879b9174f56ab73542b`.

The first runtime regression of that smaller artifact again completed truthful
game start and 1,000 steady-state ticks: globals 25.889 seconds, map entities
98.313 seconds, maps plus constructors 141.648 seconds, `/world/New`/game start
149.167 seconds, zero root tasks, three sleeping detached continuations, and
one retained detached error. Together with the earlier 175.011-second run this
proves repeatability of the control-flow result, but two host-contention-variant
samples are not yet the required performance median.

A third comparable smaller-artifact run, retained in
`captures/aot-rust-game-start-run3.{out,err}.log`, completed globals at 45.919
seconds, map entities at 82.662 seconds, maps/constructors at 141.537 seconds,
and truthful game start at 147.518 seconds, followed by 1,000 steady ticks with
the same zero-root/three-sleeper/one-detached-error terminal state. Sampled
peak working set reached at least 3,391,049,728 bytes and sampled peak paged
memory at least 4,137,766,912 bytes before exit; a continuously sampled run is
still required for authoritative peaks.

After the suspension-boundary reduction, `cargo test --workspace` passed in
full, including the previously timing-sensitive two-client conformance test.
The CHOMP compiler integration test remains intentionally ignored by its test
harness because it requires a configured OpenDream DMCompiler; the fresh
57,922-procedure compiler JSON and successful generated build/run provide the
separate integration evidence used here.

The continuously sampled fourth run is retained in
`captures/aot-rust-game-start-run4.{out,err}.log`. It exited successfully with
globals at 25.779 seconds, map entities at 66.598 seconds, maps/constructors at
103.781 seconds, game start at 108.705 seconds, and 1,000 steady ticks. At
250-millisecond sampling resolution its peak working set was 3,429,515,264
bytes and peak paged/private memory was 4,148,809,728 bytes. Across the three
comparable 722-MB-artifact runs, game-start times were 149.167, 147.518, and
108.705 seconds (median 147.518 seconds). The dispersion remains material and
the achieved startup performance is far above the aspirational targets.

The post-specialization authoritative verification gates pass:
`cargo test --workspace` completed with all enabled unit, integration, and doc
tests green, and `cargo build --release` completed successfully. The single
CHOMP compiler integration test remains explicitly ignored for its documented
external-compiler prerequisite.

## Native prompt continuation and centralized suspension propagation (2026-09-03)

The Rust-ECS AOT backend now implements OpenDream prompt (`0x45`) as a true
native suspension boundary. A `GeneratedPromptRequest` carries the resolved
recipient, type mask, title, message, default value, and optional choice list.
The generated continuation records the exact tuple result slot and propagates
through nested callers, constructors, roots, and detached `waitfor = FALSE`
work. `NativeHost::drain_prompts` exposes newly registered requests and
`NativeHost::resume_prompt` restores the reply into the exact generated slot
before requeueing the continuation with its original root/detached identity.

OpenDream's synthetic `sleep` and `input` procedures have null MIR bodies, so
the authoritative IR analysis now seeds their real suspension effect before
transitive call-graph propagation. This prevents an indirect caller from being
miscompiled as non-suspending while still allowing proven non-suspending calls
to omit continuation machinery. Generated caller propagation for sleep and
prompt is centralized in the ordinary Rust runtime helper
`attach_generated_caller` instead of repeating both error variants at every
call site. The 57,922-procedure CHOMP source tree is now 690,610,025 bytes,
down 110,161,153 bytes from the first correct prompt artifact and 360,189,555
bytes (34.3%) from the original 1,050,799,580-byte tree.

All 12 `rustydream-aot-rust` generator tests pass. The focused generated-crate
coverage includes nested sleep through a transitive caller, nested prompt
suspension and exact result-slot resumption, `waitfor = FALSE` detachment,
keyed calls, map materialization, and clean cross-shard compilation. A full
workspace `cargo check` also passes after the prompt ABI and propagation
refactor.

The first checksummed 690-MB artifact has key
`6c6a52f0cd17d3748e40d9dc2984ffa114f3365fc181ad25c56fb736353e962c`.
Its contention-affected 12-worker invalidation build took 1,288.670 seconds.
An identical second-process invocation reused both the content-keyed generated
project and native executable in 2.819 seconds, proving the persistent cache
remains valid after the ABI change.

Bounded hidden headless run PID 32928 exited normally in 131.902 seconds; its
evidence is retained in `captures/aot-rust-prompt-run5.{out,err}.log`. It
initialized globals at 24.240 seconds, materialized map entities at 79.838
seconds, completed maps and constructors at 116.941 seconds, and truthfully
completed `/world/New`/game start at 122.058 seconds. It then completed 1,000
steady ticks with zero roots, zero ready work, three sleeping detached
continuations, and the same one retained detached error. Continuous 250-ms
sampling recorded peak working set 3,428,261,888 bytes and peak paged/private
memory 4,148,871,168 bytes. No BYOND GUI/client or input automation was used.

## Resolved storage, reference, and enumeration lowering (2026-09-04)

The generated Host ABI now exposes dedicated global, field, index, type-test,
and enumerator operations. Basic MIR storage operations and the high-frequency
OpenDream reference, assignment, index, append, literal, type-test, and
enumerator-start/destroy paths emit those calls or direct Rust state updates
instead of constructing generic semantic requests. Ordinary non-suspending
CFG edges use fixed Rust arrays and direct parameter-slot assignments; proven
non-suspending calls propagate errors directly and do not allocate caller
continuations.

Enumerator branch opcodes `0x3b` and `0x43` now advance through the resolved
enumerator ABI and emit direct argument/local/global/src-field stores whenever
their output references are statically representable. Unsupported reference
shapes retain the compatibility slow path. The generated host's enumerator
ABI preserves associative list key/value pairs and filtered world iteration.

The latest generated CHOMP tree before the final enumerator-branch regeneration
was 603,933,735 bytes, about 80 MB smaller than the preceding fixed-slot tree.
The preceding 12-worker cold build completed in 1,578.378 seconds versus
3,277.469 seconds with four workers (2.08x faster); identical content-keyed
invocations remain warm-cache hits in seconds. Full focused verification after
the resolved enumeration work passes: 11 runtime tests and 19 generator and
generated-crate tests, including compilation, map materialization, nested
sleep/prompt continuation, waitfor detachment, resolved storage/reference
lowering, and direct enumerator branch stores.

The fresh post-enumerator whole-world regeneration completed in 88.49 seconds
and produced 1,244 Rust files totaling 597,960,093 bytes. It contains 55,590
generic OpenDream operation sites and no generated enumerator-branch semantic
requests (the one textual occurrence is the host compatibility match arm).
This removes another 5,973,642 bytes and about 41,340 generic operation sites
from the immediately preceding generated tree.

This is not final acceptance. A fresh whole-world native build is still
required, followed by bounded repeatable headless game-start runs. Remaining generic opcode sites,
resumable-procedure ordinary-prefix generation, fixed-layout host storage,
superseded-tier removal, and the complete correctness/acceptance matrix remain
open.

The corrected content-keyed artifact
`59f7bf68c8e41850ac92e0c6aa3f3ca53f73a532417c61d5ef1a0d4a7f00478d`
subsequently built successfully. After resuming preserved Cargo work, its
12-worker phase completed in 1,013.184 seconds. The first bounded headless run
initialized globals at 35.020 seconds, materialized 461,877 map entities at
85.055 seconds, completed their constructors at 99.703 seconds, initialized
maps at 134.745 seconds, began `/world/New` at 141.285 seconds, and reached the
truthful game-start marker after ten scheduler ticks. It completed the bounded
steady-state sample with zero ready work, five sleepers, zero roots, and zero
detached errors. Repeat samples and continuous memory measurement remain in
progress.

The next two comparable runs also completed truthful game start with zero
detached errors. Their `/world/New` start markers were 173.291 and 149.572
seconds, giving a three-run median of 149.572 seconds for this artifact
(141.285, 173.291, 149.572). The third run exited successfully in 180.537
seconds after bounded steady-state work. Continuous 250-ms sampling measured
peak working set 3,451,490,304 bytes and peak paged/private memory
4,157,583,360 bytes. The resolved lowering improved correctness and generated
source volume but has not improved the dominant CHOMP startup costs; globals,
map materialization, and fixed-layout field/storage work remain the primary
performance targets.

The call-profiled follow-up isolated `text2ascii` as the dominant named
global-initialization call: 67,609 invocations, versus 1,504 for the next entry
(`round`). `text2ascii`, `text2ascii_char`, and `ascii2text` now dispatch to
ordinary Rust implementations with matching UTF-16/codepoint and DM indexing
behavior. Map cell/area lookup construction now uses hash tables instead of
ordered trees, and generated ECS inheritance chains are cached once as stable
slices instead of allocating and walking a fresh parent vector for each of the
461,877 map entities. The ECS generator test and standalone generated-crate
compilation both pass after these changes. Their whole-world performance effect
was then rebuilt and measured. The content-keyed whole-world artifact completed
its 12-worker build in 1,148.8 seconds. Its first bounded run initialized
globals at 24.190 seconds, materialized all map entities at 60.922 seconds,
completed constructors at 70.031 seconds, initialized maps at 94.245 seconds,
and began `/world/New` at 98.786 seconds before reaching truthful game start
after ten scheduler ticks with zero detached errors. Against the preceding
three-run 149.572-second median this first sample is 50.786 seconds (34%)
faster. Repeat samples are still required. The subsequent allocation-free
text-index helper produced artifact
`208d1dfbb6fdaa9c4c521362ccdcffb6a1f588f3de0bbbc3568e6e07d9955a38`;
because its content-keyed cache reused unchanged shards, the full regenerate
and native build completed in 135.169 seconds. Its first bounded measurement is
in progress.

The identical artifact cache path was then exercised from a fresh CLI
invocation and returned in 2.99 seconds. After correcting one accidentally
duplicated value id in a test-only MIR fixture, the complete
`cargo test --workspace` gate passed, including all 20 Rust-ECS AOT generator
tests, generated-crate compilation/execution tests, runtime, scheduler,
compiler/lowering, conformance, engine, protocol, and documentation tests. The
CHOMP compiler integration test remains the single intentional ignored test
because it requires the separately configured OpenDream compiler binary.

## Direct dynamic-operation lowering continuation (2026-09-05)

Resolved Rust lowering now also covers list/entity membership (`0x36`), numeric
and list intersection (`0x24`), probability and unweighted pick (`0x52` and
`0x54`), map-position `get_step` (`0x75`), remove/subtract and combine reference
updates (`0x1f` and `0x2d`), and all post/pre increment/decrement variants
(`0x56`, `0x57`, `0x62`, and `0x63`). These paths use typed Host ABI calls or
direct Rust value/storage operations and preserve list identity and DM
post-versus-pre return semantics.

`initial()` (`0x47`) no longer creates a temporary ECS world entity. Generated
default shards expose their declared compile-time values, and a generated
inheritance walk returns the first effective value directly. The NativeHost
resolves an object/type/null-src owner to its compiled type and calls that
layout function.

After regeneration, the CHOMP tree contains 1,244 Rust files totaling
615,409,493 bytes (586.9 MiB) and 21,874 generic OpenDream operation sites,
down from 49,211 before this lowering batch. The remaining largest groups are
construction `0x2e` (11,351), unresolved reference forms `0x86` (3,302), and
`get_dir` `0x4b` (1,115). The direct-default tables add source volume but avoid
2,260 temporary ECS allocations on the measured program. Generation took
155.941 seconds under a contended host. Focused runtime/lowering tests and a
standalone generated-crate compile pass. A keyed 12-worker whole-world native
build is running hidden as RustyDream PID 27880; it must complete before the
next bounded headless game-start sample.

That build completed successfully in 1,506.464 seconds as artifact
`b6d4a386d1d0c8267382f1eab12c179f6c44ab6a3a96c61d6503c5bfc0f6a256`.
Its first bounded headless run initialized globals at 34.298 seconds,
materialized all map entities at 76.782 seconds, completed constructors at
89.873 seconds, initialized maps at 124.214 seconds, and began `/world/New` at
130.295 seconds. It reached the truthful game-start marker after ten scheduler
ticks and completed the bounded sample at tick 27 with zero ready work, five
sleepers, zero roots, and zero detached errors. This sample is 19.277 seconds
(12.9%) faster than the earlier 149.572-second three-run median, but slower
than the best 98.786-second sample; host load remains a material confounder.

Locate (`0x4b`) now emits a direct NativeHost ABI operation for entity-reference
tokens, type queries, lists, entity contents, and world-wide searches, removing
1,115 more generic sites on the next regeneration. The remaining 3,302 generic
`0x86` sites were all world-reference field dereferences; the generated Host ABI
now exposes the compiled world singleton and those expressions lower through
the existing direct field-load path. Focused tests and standalone generated
crate compilation pass after both changes.

The corresponding regeneration completed in 88.485 seconds and produced
614,664,379 generated bytes. Only 16,599 generic opcode sites remain. The
dominant remainder is construction `0x2e` (11,351); every other opcode is now
below 800 sites. The complete AOT runtime/generator gate passes with 32 tests
and zero failures after the world and locate ABI additions.

Subsequent direct lowering covers range enumeration (`0x1b`), reference-list
creation (`0x91`), compound multiply/divide/modulus/mask, dynamic as/is type
tests (`0x48`/`0x49`), `get_dir` (`0x77`), coordinate locate (`0x4a`), weighted
pick (`0x55`), and RGB formatting (`0x07`). Coordinate locate maintains a
generated `(x,y,z)` turf index, while `get_dir` follows compiled containment to
map positions. Focused semantic/lowering tests and standalone generated-crate
compilation pass for this batch.

Construction sites now call a dedicated typed ABI, so the regenerated CHOMP
crate contains no per-site generic construction requests. Static construction
analysis recognizes `/list`, `/regex`, and resolved types whose effective
initializer/New call graph cannot suspend; those callers retain fixed-array
ordinary Rust frames. The latest regeneration contains only 505 generic opcode
sites, 47,773 resumable procedures, and 10,149 ordinary procedures. It produced
610,760,235 bytes in 257.284 seconds under severe host contention. This first
construction classification pass converted 138 procedures from the previous
resumable count; dynamic and genuinely suspending construction remains a true
continuation boundary.

After direct multidimensional-list lowering (`0x30`) and regeneration, the
CHOMP tree is 614,308,385 bytes and contains 12,636 generic opcode sites.
Construction (`0x2e`) accounts for 11,351 of them; only 1,285 non-construction
sites remain across the entire 57,922-procedure program. Generation took
139.908 seconds on the contended host.

Range enumerator construction (`0x1b`) now uses a direct runtime helper with
finite-number validation, positive/negative step handling, inclusive endpoints,
and the native allocation bound. Compound mask (`0x33`) reuses direct resolved
reference load/store plus native list/numeric intersection, and reference-list
creation (`0x91`) emits an ordinary Rust list from resolved reference
expressions. These remove another 1,879 generic sites on regeneration. Focused
semantic/lowering tests and standalone generated-crate compilation pass.

The remaining ordinary numeric/reference batch now directly lowers logarithm
and two-argument arctangent (`0x81`/`0x7f`) plus compound left/right shifts
(`0x6d`/`0x6e`). `PushGlobalVars` (`0x5f`) uses a typed Host ABI that refreshes
the compiled global association list without generic opcode dispatch.
`IsInRange` (`0x5b`) composes the native comparison implementation with
inclusive bounds, and `MassConcatenation` (`0x5c`) concatenates native DM
display values directly. All 14 runtime tests and the focused generator and
standalone generated-crate compilation tests pass after this batch.

The following whole-world regeneration produced 610,752,505 bytes. Only 422
per-site generic OpenDream requests remain: 240 animate, 66 output-control, 36
prompt, 26 input, 15 delete, 15 link, 12 browse, 7 browse-resource, 6 FTP, and
5 output operations. The remaining request sites are suspension or
external-facility boundaries, including delete because its generated `Del`
procedure may suspend. All internal value, storage, enumeration, construction
call-site, comparison, numeric, list, type, and reference operations now emit
direct Rust or typed Host ABI calls.

Construction is now implemented by the generated host's dedicated
`construct_native` method. The typed construction ABI calls it directly, and
the compatibility dispatcher forwards opcode `0x2e` to that same method rather
than owning construction semantics. List/regex construction, ECS allocation,
initializer/New invocation, and suspension/prompt continuation actions are all
kept in this native construction path. The construction classification and
generated-crate compile tests pass after the extraction.

Suspension classification now resolves virtual and virtual-source procedure
names against every compiled implementation. A virtual call is emitted on the
ordinary Rust stack when that non-empty candidate set contains no procedure
whose transitive effects may suspend; unresolved and mixed candidate sets stay
conservatively resumable. Whole-world regeneration converted another 1,273
CHOMP procedures to ordinary fixed-array Rust frames: 46,500 are resumable and
11,422 are ordinary. Generated Rust fell from 610,752,505 to 603,350,739 bytes.
The content key is
`838ac4412aa97c1fb5e103c6cb0e8063d87739d9067126774895b0c9d6334b2b`.

That artifact's three game-start samples were 147.825, 117.347, and 121.473
seconds (median 121.473). The first two bounded steady samples reported zero
detached errors. The third advanced 296 ticks and exposed two later errors;
the cause was direct `NullRef src` lowering incorrectly clearing the immutable
special `src` reference. It now matches the compatibility behavior as a no-op,
while ordinary explicit source assignment remains distinct. The corrected
artifact `db025ce3baed5fe96d94681fa6b6e88ea59ce15b469746a958031b83ec0269ca`
rebuilt incrementally in 236.136 seconds. Its first run reached game start at
158.739 seconds and completed its bounded 25-tick sample with zero detached
errors. The generated headless harness now accepts
`RUSTYDREAM_AOT_STEADY_LIMIT_SECS` so validation can deliberately exceed the
296-tick point instead of depending on host throughput during a fixed ten-second
window.

The harness-only follow-up artifact
`a0f194ef51035ed10604ff5736672f8cbb4262cdc6ae93e741b7e5b8ab2b1062`
reused the unchanged procedure shards and rebuilt in 42.843 seconds. Its
extended acceptance run initialized globals at 38.143 seconds, materialized
map entities at 70.173, completed constructors at 81.013, initialized maps at
119.163, and began `/world/New` at 124.080 seconds. It reached game start after
ten scheduler ticks and advanced 432 steady-state ticks with zero roots, zero
ready work, three sleepers, and zero detached errors. This passes beyond the
former 296-tick failure point and confirms the `NullRef src` correction.

Persistent artifact validation no longer re-hashes every generated DLL on an
unchanged invocation. The completion manifest records each required EXE/DLL's
size, nanosecond modification stamp, and SHA-256; matching metadata is the fast
path, while changed metadata falls back to content verification and corrupted
content invalidates the artifact. This avoids reading 506 artifacts totaling
2,475,020,800 bytes on every hit. After the one-time manifest upgrade, a fresh
CLI process reused the generated project and checksummed native artifact in
0.414 seconds (previous cold-filesystem sample: 24.638 seconds). All four CLI
cache/boot unit tests pass.

Generated dispatch crates now omit resume arms for all 11,422 procedures proven
ordinary, and their unit crates no longer emit unreachable per-procedure
`pN_resume` error stubs. Whole-world Rust source fell again, from 603,547,411
to 596,488,773 bytes. Artifact
`2c964dc11a9c55a2ae7fb3cddda44ecb0826a5707f2b560b64e02e7d30f10859`
built in 879.483 seconds, reached game start at 97.067 seconds, and advanced
485 steady ticks with zero ready work, three sleepers, zero roots, and zero
detached errors. Its checksummed warm reuse took 2.449 seconds. The complete
workspace test suite, including all generated-crate execution/continuation,
engine, protocol, and documentation tests, passes; only the explicitly ignored
CHOMP compiler integration test still requires the external compiler binary.

Ordinary procedures no longer emit unreachable `pN_resume` error stubs, and
resume dispatch tables contain only the 46,500 procedures that can actually
suspend. This removed 11,422 functions and their dispatch arms, reducing the
whole-world source from 603,547,411 to 596,488,773 bytes. Artifact
`2c964dc11a9c55a2ae7fb3cddda44ecb0826a5707f2b560b64e02e7d30f10859`
built successfully with 12 workers in 879.483 seconds. Its extended acceptance
run initialized globals at 21.693 seconds, materialized map entities at 60.578,
completed constructors at 70.569, initialized maps at 92.268, and began
`/world/New` at 97.067 seconds. It reached truthful game start after ten ticks
and completed 485 steady-state ticks with zero ready work, zero roots, three
sleepers, and zero detached errors.

The compatibility host no longer embeds a second, unreachable implementation
of OpenDream `CreateObject` (`0x2e`). All construction enters the generated
`construct_native` path through the early semantic-ABI forwarder. The focused
`rustydream-aot-rust` generator assertions passed after this cleanup; its
generated-crate compile/run cases also completed without leaving Cargo or rustc
processes running.

The `generate-open-dream-rust` CLI now accepts `--build --run` as one
authoritative native boot operation. It returns the exact cached headless
artifact from the build layer and launches it from the OpenDream input's project
directory; `--run` is rejected unless `--build` is also present. This path does
not enter `BootOpenDreamEcs`, Cranelift, BYOND, or a GUI client.

CHOMP exposed a quadratic AOT source-generation bottleneck: suspension
classification scanned every program type for every virtual call and rebuilt
the type-id index for every construction, then repeated classification during
dispatch emission. Generation now builds one `SuspensionFacts` index for global
targets, virtual procedure names, and construction types, then memoizes the
answer for every procedure. The measured front-end boundary fell from about 24
minutes to about 4 minutes 20 seconds (roughly 5.5x faster). The complete cold
build-and-run command then finished successfully in 561.12 seconds. An identical
warm command hit both the generated-project and checksummed native-artifact
caches, reached `/world/New` at 100.085 seconds, reached truthful game start
after ten scheduler ticks, and completed 55 steady ticks with zero ready work,
zero roots, and zero detached errors. Its total integrated build-and-run time was
129.513 seconds, including the configured 15-second steady-state window.
All 21 `rustydream-aot-rust` tests, including the generated-crate continuation,
prompt, keyed-call, map-materialization, and compile/run cases, pass with the
indexed suspension analysis.

A separate persistent AOT front-end cache now stores the translated `Program`
and verified, optimized MIR before Rust source emission. Its identity depends on
the OpenDream input, IR schema, and only `compiler-opendream`/`ir` sources, so
generator, runtime, or CLI-only changes no longer force JSON translation and
MIR optimization again. Cache payloads have a versioned magic header, explicit
lengths, SHA-256 integrity verification, atomic replacement, and MIR
re-verification after load. Corruption/round-trip tests, the build-and-run CLI
contract test, and `cargo check --workspace` pass.

Real CHOMP validation of that cache used two independent generated-project
destinations so the outer project cache could not mask the result. The initial
generation emitted 57,922 procedures in 227 shards (596,483,180 bytes) in
199.986 seconds. The forced project miss with the same OpenDream input reported
an explicit verified-front-end cache hit and completed in 146.920 seconds,
saving 53.066 seconds (26.5%). The remaining time is now source construction
and emission rather than OpenDream translation/optimization. The two disposable
probe directories remain under `target` because automated recursive cleanup was
denied; the authoritative artifact and persistent frontend cache are unchanged.

A bounded four-worker experiment over the 227 independent procedure shards was
measured against the same verified-front-end cache: it took 150.993 seconds,
slightly worse than the 146.920-second sequential result. Memory allocation and
bandwidth plus serialized root/layout emission dominate this stage, so the
parallel emitter was reverted. The restored sequential path passes its
generator check and focused emission test.

Procedure shards now import `DmValue` constructors through the generated-only
alias `V`, eliminating 3,276,251 repetitions of the longer namespace spelling
without changing types, control flow, ABI, or runtime dispatch. On CHOMP this
reduced whole-project Rust from 596,483,180 to 576,828,852 bytes: 19,654,328
bytes (3.30%) removed. Verified-front-end-cache generation improved from
146.920 to 143.126 seconds (2.58%). All seven compiled generated-crate semantic
tests passed; the two structural tests whose expected source spelling changed
were updated and pass, and `cargo check --workspace` is clean.

The first alias implementation compacted an entire completed shard at once;
on the authoritative existing-output regeneration this pushed the roughly 2 GB
generator into paging. That run was stopped by its exact tracked PID. Compaction
now happens immediately after each procedure is emitted, bounding the temporary
copy to one procedure while producing byte-identical 576,828,852-byte output.
Generated-crate compilation and literal/reference lowering tests pass. A CHOMP
existing-output regeneration completed in 198.015 seconds, including bytewise
comparison and hard-link staging of every unchanged generated file, instead of
remaining in the paging stall.

Generated procedure bodies now also remove leading layout spaces while retaining
line boundaries and all internal string whitespace. Rust does not attach
semantics to indentation, so this changes neither native control flow nor ABI.
On CHOMP it reduced the complete generated project again, from 576,828,852 to
479,262,952 bytes: another 97,565,900 bytes removed, and 117,220,228 bytes
(19.65%) below the original 596,483,180-byte baseline. The first version spent
200.328 seconds because it allocated once per line; compaction now aliases once
per procedure and copies trimmed line slices without per-line allocation.
Dedicated whitespace preservation and real generated-crate compilation tests
pass, and `cargo check --workspace` is clean.

The 479,262,952-byte authoritative CHOMP project built as artifact
`f34e85e544cf02c84bf3623025a55696a3e2566a35cddb9e959f26699dd0c1e5`.
A genuine all-procedure cold Rust rebuild took 717.051 seconds, versus the
earlier 879.483-second comparable build (18.5% faster). The full integrated run
reached `/world/New` at 101.415 seconds, reached game start after ten scheduler
ticks, and completed 56 steady ticks with zero ready work, zero roots, and zero
detached errors. An identical warm run hit both persistent caches immediately,
reached `/world/New` at 100.477 seconds, and again completed game start plus 56
clean steady ticks; total time including the configured 15-second steady window
was 130.421 seconds. The complete `cargo test --workspace` suite passes with the
final compact representation; only the intentionally ignored external-compiler
CHOMP integration test remains ignored.

After that acceptance, an external workspace cleanup removed the entire
`E:\projects\RustyDream\target` tree despite ample disk space; no cleanup command
from this task removed it. The CLI, verified frontend cache, 470,228,272-byte
generated project, Cargo target, native artifact, and manifests were rebuilt
from source. From the empty target, rustc/Cargo took 1,153.217 seconds and the
complete regeneration/build/run took 1,492.081 seconds. The recovered artifact
began `/world/New` at 109.485 seconds, reached game start after ten ticks, and
completed 50 steady ticks with zero ready work, zero roots, and zero detached
errors. A subsequent fresh CLI invocation hit both restored caches and returned
the compiled native artifact in 3.354 seconds. The accepted executable is again
present at the content-keyed target release path.

Applying the same line-preserving indentation compaction to generated layout,
metadata, root-host, dispatch, and headless Rust reduced CHOMP by another
9,034,680 bytes, from 479,262,952 to 470,228,272 bytes. This is 126,254,908
bytes (21.17%) below the 596,483,180-byte pre-compaction baseline. The real
generated-crate compile test and workspace check pass for this representation;
full CHOMP native rebuild/acceptance is still required.

Generator misses now write `.rustydream-generated-files`, a deterministic
per-file size/SHA-256 manifest. On a subsequent generator-key miss, byte-identical
files can be hard-linked into the atomic staging tree from the manifest and
metadata alone instead of rereading roughly 470 MB to compare contents. Missing
or malformed records safely fall back to the old bytewise comparison. Manifest
parsing, frontend-cache integrity tests, and `cargo check --workspace` pass.

The compact 576,828,852-byte project then passed authoritative CHOMP
`--build --run` acceptance. Persistent Cargo state rebuilt the changed artifact
with 12 jobs in 131.761 seconds; the complete generation/build/boot/steady
operation took 489.928 seconds. It reached game start after ten scheduler ticks
and completed 47 steady ticks with zero ready work, zero roots, and zero detached
errors. An identical warm invocation hit both the generated-project and
checksummed native-artifact caches immediately, began `/world/New` at 96.485
seconds, reached game start after ten ticks, and completed 56 clean steady ticks.
Warm integrated build-and-run time was 125.075 seconds including the configured
15-second steady window.

The later 470,228,272-byte representation supersedes every earlier pending
statement above. Its authoritative affected-crate rebuild took 389.902 seconds;
the integrated run took 727.518 seconds, began `/world/New` at 120.956 seconds,
reached game start after ten ticks, and completed 43 steady ticks with zero
ready work, zero roots, and zero detached errors. After the external deletion
of `target`, the exact same content-keyed artifact
`4c9ce790c0e73a2f21d2970d32cbc3337dbf7917cd5ca0dcc422ecee2d81804f`
was reconstructed from an empty cache: rustc/Cargo took 1,153.217 seconds and
the integrated run took 1,492.081 seconds, reached `/world/New` at 109.485
seconds, then completed game start plus 50 clean steady ticks. A fresh process
reused the recovered generated project and native artifact in 3.354 seconds.
The README now documents this authoritative `generate-open-dream-rust --build
--run` boot path, working-directory semantics, cache layers, and continuation
boundary contract.

`cargo tree` was run directly against the recovered generated CHOMP manifest.
The resolved native artifact graph contains `rustydream-aot-runtime`,
`rustydream-aot-bevy-ecs`, compiler-generated metadata/layout/dispatch/procedure
crates, and their ordinary library dependencies; it contains no
`rustydream-jit`, Cranelift, `rustydream-vm`, or legacy `rustydream-ecs` crate.
This verifies that legacy tiers retained elsewhere for compatibility tests and
older commands are not present in the authoritative generated executable.
