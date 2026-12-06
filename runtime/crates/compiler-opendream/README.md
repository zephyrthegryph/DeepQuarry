# OpenDream compiler adapter

This adapter targets OpenDream revision
`4155cf7f0fa55bc6d8d0eb827a13b64babf8a9ed` (2026-08-22). The source of truth
for the wire schema is `DMCompiler/Json` at that revision. OpenDream does not
promise that its compiler JSON is a stable public API.

The `Metadata.Version` field is OpenDream's hash of its opcode definitions. It
is retained as `Program.compiler.bytecode_version`; bytecode must only be
decoded by an opcode table matching that hash. Procedure `Bytecode` is a
base64-encoded .NET `byte[]` and is decoded into raw bytes. Numeric type,
procedure, global, string, and resource identifiers remain numeric.

`tests/fixtures/minimal.json` follows the exact `DreamCompiledJson` shape at
the pinned revision and covers globals, types, procedures, typed constants,
source mappings, resources, and block-based maps. The complete source JSON is
also retained in program metadata so future fields cannot be silently lost.

`tests/fixtures/arithmetic.json` is actual compiler output generated from the
adjacent `arithmetic.dm` by the pinned source build with:

```text
DMCompiler --no-standard --no-opts arithmetic.dm
```

Its opcode hash is `D1DA3EA63B1FC329D7C203D650F2128E`.
`bytecode_subset.json` was generated the same way and validates arguments,
locals, globals, arithmetic, comparison, a conditional jump, and a direct
global procedure call against actual compiler output.

## Bytecode lowering boundary

Automatic lowering is enabled only when `Metadata.Version` equals the pinned
opcode hash. The validated subset currently covers constants, argument/local/
global reads, local/global writes, arithmetic and comparison operators,
unconditional and false jumps, direct global-procedure calls, and returns.

An unsupported opcode, reference kind, malformed operand, invalid table id, or
jump into the middle of an instruction leaves the IR instruction list empty,
sets `Procedure.lowering_error`, and retains the original bytecode. This avoids
executing a partially translated procedure.

OpenDream `Spawn` describes an inline bytecode region and continuation label;
it is not equivalent to RustyDream's current `spawn(proc_id, argc)` IR operation
and is intentionally rejected. DM `sleep()` is supplied through the standard
library call machinery rather than a stable standalone opcode in this pinned
compiler, so it will be lowered after native/standard call identity is modeled.
