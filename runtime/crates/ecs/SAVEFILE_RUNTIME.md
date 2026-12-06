# ECS savefile boundary

The ECS VM owns `/savefile` as a host component. Named handles share one
in-memory backing tree; each handle retains its own `cd` and `eof`. Indexed and
current-node `<<`/`>>`, live `cd`/`eof`/`name`/`dir`, sandboxed paths, explicit
flush, and primitive/type/resource-path/list conversion are implemented.

## Object persistence continuation still required

Writing a `DmValue::Entity` intentionally returns `EcsVmError::Savefile`
instead of emitting `SaveValue::ObjectReference`. A reference token would not
match DM object persistence: DM must filter const/tmp/default fields, preserve
graph identity and cycles, invoke the object's `Write(savefile)` procedure, and
allow that procedure to suspend or call arbitrary DM code.

The missing implementation must extend the executor with a savefile
continuation, not a synchronous serialization hook:

1. The output/index operation creates a graph-write job and pushes the
   object's resolved `Write` procedure as an `ExecutionFrame`.
2. A `CallContinuation` variant retains the destination savefile node, object
   identity table, filtered field cursor, and pending nested-object work.
3. Returning or resuming from `Write` continues the graph job before committing
   one `SaveValue` tree. Failure leaves the destination unmodified.
4. Loading performs the inverse staged operation: allocate the saved type,
   restore eligible fields with cycle identity, run its initializer, then push
   `Read(savefile)` and only publish the object after successful completion.

Until that continuation exists, durable object tokens are accepted only when
reading the standalone host format and resolve only to an entity with the exact
live Bevy slot/generation. They are not written by the DM operator path and are
not presented as BYOND/OpenDream-compatible object snapshots.

The current codec is `rustydream-savefile-v1`, not BYOND's binary savefile
format. Exact `ExportText`/`ImportText`, embedded resource bytes, and complete
positional mutation errors for the live `dir` proxy remain separate conformance
work.
