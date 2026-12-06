# rustydream-ir

The serialized boundary between compilers and the RustyDream runtime. It is
intentionally independent of OpenDream's JSON schema. Unknown compiler values
may be retained as `Constant::Raw` while the translator is being expanded.

Schema changes must increment `SCHEMA_VERSION`; consumers should reject newer
versions they do not understand.

The control-flow-oriented successor to the legacy instruction stream is
specified in [MIR.md](MIR.md). Its decoder and verifier cover the complete
pinned OpenDream opcode table, including edge-specific stack reconstruction,
spawn, enumeration, and exception flow. It does not yet replace the VM's
legacy instruction stream.

## Normalized call and host-operation contracts

Instructions consume stack arguments in source order: the first argument is
deepest and the last argument is on top. `call_ex` has operands
`[dispatch_kind, dispatch_value, argument_source, count]`. Dispatch kinds are
`global` (procedure id), `virtual` or `parent` (procedure name), and `dynamic`
(`null`; the callee is supplied by the runtime call site). Argument sources are:

- `positional`: pop `count` values.
- `keyed`: pop `count * 2` alternating key/value entries. A null key denotes a
  positional argument, matching the pinned OpenDream runtime.
- `arglist`: pop one associative list; `count` is always one.
- `implicit`: copy the current frame's arguments and pop nothing; `count` is
  always zero.

`host_call [name, argc]` pops `argc` values using the same source-order rule
and pushes the host result (normally null). The currently normalized effects
and their exact arity are:

| Name | Arity | Stack values |
| --- | ---: | --- |
| `output` | 2 | recipient, value |
| `browse` | 3 | recipient, body, options |
| `browse_resource` | 3 | recipient, resource, filename |
| `output_control` | 3 | recipient, value, control |
| `link` | 2 | recipient, URL |
| `ftp` | 3 | recipient, file, suggested name |
| `locate_coord` | 3 | x, y, z |
| `locate` | 2 | value, container |
| `get_step` | 2 | atom, direction |
| `get_dir` | 2 | origin, destination |

`host_call_typed ["prompt", 3, type_mask]` pops recipient, message, title and
pushes the eventual prompt result. Suspension while awaiting client input is a
VM/host concern; the compiler IR does not encode OpenDream's numeric opcode or
stack-delta representation.

## Control-flow stack contracts

`boolean_and [target]` and `boolean_or [target]` pop the left operand. AND
restores that exact value and jumps when it is falsey; OR restores it and jumps
when it is truthy. Otherwise execution falls through with the value removed so
the right operand can become the expression result.

`switch_case [target]` pops the case value and switch value; a match jumps with
both removed, while a miss restores only the switch value. `switch_range` does
the same after popping upper bound, lower bound, then switch value.
`switch_float [constant,target]` and `switch_string [constant,target]` pop one
switch value, jump with it removed on a typed equality match, and restore it on
a miss or type mismatch.

`try_begin [local_id,target]` establishes a handler which stores the thrown DM
value into the named local before entering `target`. `try_begin_no_value
[target]` discards the value. `try_end` removes the innermost handler and
`throw` pops and raises one DM value. VM errors are not automatically DM thrown
values; that policy belongs to the VM exception model.
