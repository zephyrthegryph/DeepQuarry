# Savefile compatibility audit

Audit target: the retained OpenDream source in
`.tmp-opendream/OpenDreamRuntime`, inspected 2026-08-27. This matrix describes
observable runtime behavior; it does not imply that OpenDream's JSON container
or RustyDream's `rustydream-savefile-v1` container is BYOND's binary format.

| DM-visible behavior | OpenDream reference | RustyDream status |
|---|---|---|
| `/savefile` construction bypasses `New`; first argument is filename, second timeout is currently ignored; null/empty filename creates a temporary file | `Objects/Types/DreamObjectSavefile.cs`, constructor and `Initialize` | Missing at the DM object boundary. `Savefile::open` requires an explicit sandbox root and filename. No temporary-savefile constructor yet. |
| Two handles for the same filename share an in-memory root | `DreamObjectSavefile.SavefileDirectories` and `Initialize` | Missing. Each standalone handle owns a snapshot. A world-level handle registry is required. |
| `cd` accepts absolute/relative paths, creates absent nodes, and resets `eof` | `CurrentPath`, `SeekTo(..., true)`, `SetVar("cd")` | Represented by `set_current_dir`; bounded traversal above root is rejected. |
| Indexed access requires a text key | `OperatorIndex` / `OperatorIndexAssign` | Host API accepts `&str`; VM must reject/coerce non-text exactly before calling it. |
| `savefile[key] << value` is index assignment; `savefile[key] >> target` is indexed read | `DMOpcodeHandlers.OutputReference` / `Input` | Represented by `write` and `read_dm_index`; compiler/VM reference assignment wiring remains missing. |
| `savefile << value` writes the current node; `savefile >> target` reads it and sets `eof` | `OperatorOutput` / `OperatorInput` | Represented by `write_current` / `input_current`. VM operator dispatch remains missing. |
| Index `"."` assignment writes the current node | `OperatorIndexAssign` | Represented by `write_current`; the VM must select it for `"."`. |
| Missing indexed read creates directory nodes and returns null | `GetSavefileValue` calling `SeekTo(index, true)`; directories deserialize to null | `read_dm_index` conforms. Plain `read` intentionally remains a non-mutating host query for NEWSFILE-style probes. |
| Replacing a node value retains existing child nodes | `SetSavefileValue` merges old keys into the new serialized value | Flat value-plus-directory representation preserves descendants. Covered by conformance tests. |
| `eof` becomes true after current-node input; assigning `cd` resets it; assigning `-1` clears the current value while retaining children | `OperatorInput`, `CurrentPath`, `SetVar("eof")` | Represented by `eof`, `set_eof`, and current-node methods. |
| `dir` is a live list of direct names; enumeration is sorted; add/remove/rename mutate the tree; `Cut` errors | `SavefileDirList` in `DreamList.cs` | Sorted snapshot, add, subtree remove, and subtree rename are represented. A live DM list proxy, 1-based index mutation, and exact errors remain missing. |
| Writes are queued for end-of-tick flush; explicit `Flush()` writes immediately; shutdown closes/flushed handles | `SavefilesToFlush`, `FlushAllUpdates`, native `Flush`, `EntryPoint.cs` | Explicit atomic `flush` exists. World tick scheduling, close, and shared-handle coordination remain missing. |
| Primitive, type, resource bytes, lists/assoc lists, and objects serialize | `SerializeDreamValue` / `DeserializeJsonValue` | Primitive/type/resource-path/list/assoc categories exist. Embedded resource bytes and DM object snapshot semantics do not. Object-reference tokens are a RustyDream boundary, not OpenDream behavior. |
| Saving an object skips const/tmp/default fields, calls `Write(savefile)`; loading creates its type, restores vars, runs init, then `Read(savefile)` | object branches of `SerializeDreamValue` / `DeserializeJsonValue` | Missing and blocking ECS integration. Requires generated field metadata, durable references, constructor scheduling, proc dispatch, and reentrant savefile access. |
| `ExportText(path,file)` temporarily seeks, recursively emits BYOND-like text, restores `cd`, and optionally writes a file/resource | `DreamProcNativeSavefile.cs` | Not compatible. RustyDream `export_text`/`import_text` are explicitly tagged JSON for one value. Exact text grammar and file/resource target semantics remain blockers. |
| OpenDream savefiles are JSON and explicitly reject BYOND savefiles | `Initialize` parse error text | RustyDream uses a different versioned JSON envelope. Neither is evidence of BYOND binary compatibility. |

## Exact DM/ECS integration blockers

1. The generated type/runtime factory must special-case `/savefile`, suppress
   ordinary `New`, accept filename/timeout constructor arguments, and own
   temporary/shared backing handles.
2. MIR place/index handling must recognize savefile objects. `<<` and `>>`
   need the OpenDream special cases before general output/input dispatch, and
   `>>` must assign the resulting value into the right-hand reference.
3. The runtime needs property plumbing for computed `cd`, `eof`, `name`, and a
   live `/list` proxy for `dir`; these cannot be ordinary generated fields.
4. `DmValue` conversion must distinguish sequential list entries from assoc
   entries whose associated value is DM null. Resource values require embedded
   bytes/metadata, not only logical resource paths.
5. Object persistence requires an ECS snapshot policy: saved-variable metadata,
   const/tmp/default filtering, graph/cycle identity, `Write` callbacks during
   serialization, type allocation plus initialization, and `Read` callbacks
   during deserialization. A durable object-reference token alone is not this
   behavior.
6. Savefile mutation/flush must join the world tick and shutdown scheduler, and
   all handles for a canonical filename must share coherent state.
7. Exact BYOND `ExportText`/`ImportText`, binary codec, path corner cases, and
   `dir` list indexing require differential evidence before compatibility can
   be claimed.
