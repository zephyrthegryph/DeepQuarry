# RustyDream MIR

MIR is the verified semantic boundary between compiler inputs and execution
backends. OpenDream bytecode and a future source frontend are separate inputs.
Raw byte streams and source syntax do not belong in MIR; fully decoded,
verified DM-specific operations may remain until a portable normalization is
defined for them.

## Current OpenDream lowering

`rustydream-compiler-opendream::translate_mir_slice` performs four fail-closed
steps:

1. Decode pinned OpenDream bytes into typed decoded operations with byte spans.
2. Find leaders from entry, all normal and exceptional targets, spawn bodies,
   and terminator fallthroughs.
3. Propagate edge-specific operand-stack shapes and reject underflow or
   inconsistent merges.
4. Replace incoming stack slots with block parameters, emit MIR values, and run
   the procedure and module verifiers.

The decoder covers all 150 assigned opcodes in the pinned OpenDream table,
including compact variable-width forms and all 17 encoded reference kinds.
Portable arithmetic, constants, places, and direct calls use dedicated MIR
operations. Remaining DM-specific behavior uses `Operation::OpenDream`, whose
typed operands, explicit SSA inputs, and tuple output arity preserve its exact
stack contract without treating bytes as an opaque instruction blob.

Short-circuit operations, switch cases, null/reference jumps, enumeration,
spawn, and exception handling are control flow rather than ordinary
instructions. Their successors carry independent stack arguments. Active
`try` regions add explicit unwind edges containing the preserved pre-try stack
and optional exception local.

## Core model

- A procedure owns basic blocks and has one explicit entry block.
- A basic block owns parameters, instructions, and exactly one terminator.
- A block may additionally carry its active verified exception-unwind edge.
- Every instruction result has a unique `ValueId` and a `ValueType`.
- Mutable locations are represented by `Place`, separate from loaded values.
- Stack values crossing CFG edges become explicit edge arguments and block
  parameters.
- Every operation retains its original OpenDream byte span.
- Module tables bound string, type, resource, global, and procedure references.

The current `ValueType::Dynamic` is a compatibility top type, not an absence of
verification. Later abstract interpretation can refine it into unions without
changing control-flow representation.

## Example

The real DM procedure:

```dm
/proc/fixture_flow(value)
    var/local_value = value * 2
    if (local_value > 3)
        g = local_value
    return fixture_increment(g)
```

currently prints as:

```text
proc @fixture_flow#1(args=1, locals=1) {
  bb0(): // byte 0
    %0 = Load { place: Argument(0) };
    %1 = Constant { value: Number(2.0) };
    %2 = Binary { operation: Multiply, lhs: %0, rhs: %1 };
    Store { place: Local(0), value: %2 };
    Discard { value: %2 };
    %3 = Load { place: Local(0) };
    %4 = Constant { value: Number(3.0) };
    %5 = Binary { operation: Greater, lhs: %3, rhs: %4 };
    Branch { condition: %5, when_true: bb1, when_false: bb2 }

  bb1(): // byte 27
    %6 = Load { place: Local(0) };
    Store { place: Global(0), value: %6 };
    Discard { value: %6 };
    Jump { target: bb2 }

  bb2(): // byte 37
    %7 = Load { place: Global(0) };
    %8 = Call { target: Global(0), arguments: [%7] };
    Return { value: %8 }
}
```

The debug printer includes exact byte ranges; they are omitted above where they
would distract from the semantic shape.

## Verified invariants

The verifier currently rejects:

- duplicate or missing blocks;
- duplicate result values;
- uses before definition within a block;
- unknown branch targets;
- wrong edge/block-parameter arity;
- incompatible edge argument types;
- malformed OpenDream tuple results and tuple projections;
- malformed result/result-type pairs;
- out-of-range arguments and locals;
- out-of-range globals and constant-table references; and
- calls to missing procedures.

The OpenDream lifting pass additionally rejects unknown opcodes, malformed or
truncated operands, invalid byte targets, stack underflow, incompatible
edge-specific stack heights at merges, invalid table IDs, and invalid
exception destinations.

## Intended expansion

The MIR vocabulary should grow around semantic concepts rather than OpenDream
opcode names:

- general `Place` construction for fields, indexes, `src`, globals, and special
  runtime properties;
- calls with positional, named, arglist, parent, virtual, dynamic, and native
  targets;
- explicit allocation, deletion, enumeration, exceptions, and suspension;
- typed world effects and continuations;
- union/refined value types; and
- lowering into a compact interpreter bytecode, Wasm, or native code.

Peephole and bulk OpenDream operations can later normalize into portable MIR
when useful. Until then, their verified `OpenDream` form is the lossless MIR
boundary and remains executable without reconstructing operand bytes.
