# ProgramImage: format and the second producer

Crate `runtime/crates/image` (package `rustydream-image`). The image is the one
input of the runtime. It is symbolic: no field is a `.dmb` table offset.

```
dmbc .dmb ------------> from_dmb    --+
dmbc pre-link units --> from_units  --+--> ProgramImage --> bvm interpreter / JIT
```

`from_dmb` is implemented (`src/from_dmb.rs`). `from_units` lives in dmbc
(`tools/dmb/crates/dmbc/src/cold/prepared/image.rs`, `PreparedCold::to_image`, written by
`dmbc compile --emit-image FILE`), so the dependency points from the compiler to this small data
crate and the runtime never depends on dmbc. This note says what it supplies, how it gets each field
without a link step, and (section 5) what is still produced only by the `.dmb` path. Both producers
share one bytecode decoder (`src/decode.rs`, trait `Resolver`), and `rustydream image-diff A B`
(`src/canon.rs`) compares two images with ids and table order ignored.

## 1. Shape

`ProgramImage` (`src/lib.rs`) holds: `header`, `strings`, `types`, `procs`,
`globals`, `resources`, `instances`, `world`, `map`. Tables are vectors; an id
(`src/ids.rs`) is an index into one of them (`StrId`, `TypeId`, `ProcId`,
`GlobalId`, `ResId`, `InstId`, `ContentsId`). Ids are image-local: a producer
may number entries in any order. Every entry carries the symbol that identifies
it (path, name, content hash), which is what makes a producer-independent
comparison possible.

* Strings are raw bytes, interned (equal bytes, one `StrId`). `StringInterner`.
* Code is `Vec<Insn>`; `Insn { opcode, operands }` with BYOND's opcode numbers
  (`tools/dmb/src/opcodes.txt`). Operand shapes follow the opcode's shape
  string; `src/code.rs` documents each `Operand`, `VarRef`, `Const`, `Value`.
* Branch targets are instruction indices into the same proc (`code.len()` is
  "past the end"), never word offsets.
* Save and load: `ProgramImage::save/load`, magic `RDIMAGE\0`, `IMAGE_VERSION`,
  bincode body. A different version is refused.

## 2. Where a `.dmb` field goes (what `from_dmb` does)

Every field of `src/model.rs` has rustdoc naming its `.dmb` source. The
non-obvious resolutions:

| Image | `.dmb` |
|---|---|
| `Const::Type{tag,ty}` | value tag 8/9/10/11/32/36/39/40/59/63/89 with payload = class id (tag 8: mob-table id, resolved through the mob record to its class) |
| `Const::Primitive(tag)` | tags 36/39/40/59 with payload 0 (`/savefile`, `/file`, `/list`, `/client`) |
| `Const::Hidden(token)` | tag 62: value built by an initializer proc; token only identifies equal initializer expressions |
| `Operand::Str` | the first word of `Format` (0x02), `OutputFormat` (0x04), `DbgFile` (0x84) |
| `Operand::Proc` | `CallGlob` (0x30) operand 1, `CallGlobalArgList` (0xcd) operand 0 |
| every other `u` word | `Operand::Word` (argument counts, modes, masks, source line) |
| `VarRef::Global(GlobalId)` | `Variable::Global(VarID)`; `GlobalDef` takes name and default from the variable record, `flags` from the variable footer |
| `ProcDef.owner`, `is_verb` | derived from the class verb/proc lists and the world proc list; unlisted procs are `Generated` |
| `ProcDef.params[i].source_proc` | the proc-reference table entry that an `in <expr>` argument source (kind 0x40) indexes |
| `Instance` | instance record; `kind` 8 goes through the mob table to the class |
| `MapGrid` | grid runs (turf, area, contents list, copies), the shared content lists, the map-object table |

## 3. What a pre-link producer (`from_units`) must supply

Inputs: dmbc's `PreparedCold` (`tools/dmb/crates/dmbc/src/cold/prepared.rs:7`),
which owns `frozen: FrozenBatch` (`dmbc/src/symbolic.rs:231`: `units`,
`tables`, `helpers`, `initializers`), `projection: ClassProjection`
(`dmbc/src/class_projection.rs:74`), `symbols: Arc<SymbolTable>`
(`dm-ir/src/symbols.rs:57`, `SymbolId` to text), `startup: StartupFacts`
(`dmbc/src/startup.rs:23`) and `modified` (modified-type instances).

The unit of code is `FrozenUnit` (`dmbc/src/symbolic.rs:16`), built from
`LoweredUnit` (`dmbc/src/lowering.rs:321`) whose `code.procedure` is a
`SymbolicProc` (`dm-codegen-byond/src/lib.rs:225`: `Vec<Item>`, `Item::Label`
or `Item::Instruction{opcode, operands: Vec<Word>}`). After freezing, a proc's
code is `SymbolicCode` (`dm-ir/src/symbolic.rs:106`): the encoded words plus
relocation sites `(offset, SymRef, encoding)`.

### 3.1 Code: `Word` / relocation to `Operand`

Walk the words with `byond_dmb::bytecode::decode`, then pair each operand with
its relocation (the decoder grammar is the same one `restored::validate`
uses, `dm-codegen-byond/src/encoder_restored.rs:24`).

| Symbolic form | Image |
|---|---|
| `Word::Immediate(n)` | `Operand::Word(n)` |
| `Word::SourceFile(origin)` | `Operand::Str` of the file name the current occurrence supplies for that origin ordinal (`SymRef::SourceFile`, `dm-ir/src/symbolic.rs:9`) |
| `Word::SourceLine(origin)`, `SymRef::LineDelta` | `Operand::Word(line)`; absolute line = first-line base of the occurrence + delta |
| `Word::Reference(SymRef::String(id))` | `Operand::Str(intern(symbols.text(id)))` |
| `Word::Reference(SymRef::Proc{owner,name,occurrence})` / `Verb{..}` / `ArgumentSource{..}` | `Operand::Proc(ProcId)` of the proc keyed `(owner, name, occurrence, namespace)`; a `ArgumentSource` is the generated helper proc of that parameter |
| `Word::Branch(LabelId)` | `Operand::Target(index of the instruction the label precedes)` |
| `Word::Value(ValueWord::Null)` | `Const::Null` |
| `ValueWord::Number(bits)` | `Const::Number(bits)` |
| `ValueWord::String(id)` | `Const::Str` |
| `ValueWord::Resource(content_hash)` | `Const::Resource(ResId)` for the resource with that content id |
| `ValueWord::ClassPath{path, tag}` | `Const::Type{tag, ty}` where `ty` is the type with that path |
| `ValueWord::PrimitiveType(p)` | `Const::Primitive(p.tag())` (`lib.rs:74`: List 40, Savefile 36) |
| `ValueWord::FileType` | `Const::Primitive(39)` |
| `ValueWord::ProcPath(SymRef)` | `Const::Proc(ProcId)` |
| `ValueWord::Instance(id)` | `Const::Instance(InstId)` of the modified-type instance `id` |
| `VariableWord::Field/StaticField(id)` | `VarRef::Field(StrId)` |
| `VariableWord::Global(SymRef::VariableSlot(id) / Var{owner,name} / BuiltinGlobalVars / ProcedureStatic)` | `VarRef::Global(GlobalId)`; `BuiltinGlobalVars` is `Const::GlobalVars(0)` in values and the global `vars` slot in accessors |
| `VariableWord::StaticProc/StaticVerb(SymRef)` | `VarRef::StaticProc/StaticVerb(ProcId)` |
| `DynamicProc/DynamicVerb(id)` | `VarRef::DynamicProc/DynamicVerb(StrId)` |
| remaining `VariableWord` | same-named `VarRef` |

`SymRef::ConstantList(hash)` is a shared constant list row. The image has no
list-literal constant; the producer must expand the row into the instructions
that build it, or add an image table (decision for the compiler lane; no
`.dmb` code in the game uses a list word as an operand, only initializer procs
build lists).

### 3.2 Procs

One `ProcDef` per `FrozenUnit` whose `identity.effective` is true
(`UnitIdentity{owner, name, namespace, occurrence}`, `lowering.rs:180`), plus one
per helper (`FrozenBatch.helpers`, argument-source and initializer helpers) and
per `FrozenInitializer` (`symbolic.rs:237`).

* `owner`: `Global` when `identity.owner` is the root `/`, else `Type` of the
  type with that path; helpers and initializers are `Generated`.
* `is_verb`: `identity.namespace == Namespace::Verb`.
* `path`, `name`: from `identity.owner` + `identity.name` (symbol text);
  `desc`, `category`, `flags_*`, `src_kind`, `src_param`: from
  `ProcedureMetadata` (`dm-ir/src/declarations.rs:134`, its `settings` tree)
  and `PreparedAbi.layout` (`dmbc/src/procedure_policy.rs:42`).
* `params`: `FrozenFrame.argument_names`, `argument_type_flags`
  (`symbolic.rs:42`) and `PreparedAbi.argument_sources` for `value_source` and
  `source_proc`; `default` from the signature default expression (`Const`, or
  `Hidden` when it needs code).
* `locals`: `FrozenFrame.local_names` (one `LocalDef` per slot; defaults are
  `Const::Null` unless the slot is a static, which becomes a `GlobalDef`).
* `source`: `debug_origins` (`FrozenUnitMetadata.debug_origins`).
* `code`: section 3.1.

Order: `ProcDef` order is free; type `procs`/`verbs` lists carry the observable
order (next section).

### 3.3 Types

From `ClassProjection` (`class_projection.rs:74`):

* `types`: `projection.types` (`TypeProjection{path, parent}`, line 45), in the
  order the writer emits classes (the `.dmb` class order; `typesof()` order).
* `procs`/`verbs` per type: `projection.procedure_membership` (line 94) and
  `chains` (`ProcedureChain{owner, name, verb, entries}`, line 67), i.e. the
  definition order for BYOND membership.
* `var_decls`: `fields` with `role == Declaration`
  (`FieldProjection{owner, declaring_owner, name, wire_flags, shared, value}`, line 55).
* `var_defaults`: `fields` with `role == Assignment`; a `DefaultValue` that
  needs code (lists, `new`) becomes `Const::Hidden(token)` with the type's
  `initializer` proc built from the matching `FrozenInitializer`.
* `builtin_overrides` and the dedicated builtin fields (`name`, `desc`, `icon`,
  `icon_state`, `dir`, `flags`, `layer_bits`, `transform`, `color_matrix`,
  `maptext*`, `suffix`, `text`): the fields with `intrinsic == true`, folded
  the way the class writer folds them (`dmbc` composition; the same code that
  fills `Class` in `tools/dmb/src/dmb_records.rs:72`).
* `mob`: from the mob projection of the types that descend from `/mob`.

### 3.4 Globals and initialisation order

`GlobalDef` per shared slot: `projection.shared_slot_order` (line 82) for
globals, `projection.procedure_statics` (`ProcedureStaticProjection{identity,
wire_flags, value}`) for static locals (`flags` = `wire_flags & 3`).
`world.global_init` is the proc built from the initializers in
`FrozenBatch.initializers` in `projection.runtime_writes` order
(`(usize, InitializerIdentity)`); that order is the run order of the global and
static initializers, and the image keeps it as the instruction order of that
one proc.

### 3.5 World, resources, instances, map

* `world`: `StartupFacts` (`startup.rs:23`) holds the world declarations the
  writer reads (`world.name`, `fps`/`tick_lag`, `mob`, `turf`, `area`, `view`,
  hub fields, `icon_size`); each maps to the `WorldSettings` field of the same
  name (its rustdoc names the `.dmb` word).
* `resources`: every `SymRef::Resource(content_hash)` seen in code, class
  `icon` values and the world skin; `id` = the content hash's `.rsc` id,
  `kind` and `path` from the resource inventory the build already has.
* `instances`: `PreparedCold.modified` (`CapturedModifiedInstance`,
  `lower_resolver.rs`) for modified types; map placements come from the map
  parser's instance records: `Instance{kind, ty, init}` with `init` the
  override proc.
* `map`: the map loader's grid (`dimensions`, runs, content lists, objects)
  exactly as `dm-link` assigns them before id numbering.

### 3.6 Equivalence check

`from_units(units)` and `from_dmb(link(units))` must produce equal images up to
id numbering. Compare with a canonicalising walk (resolve every id to its
symbol); `verify_round_trip` in `from_dmb.rs` shows how an id is resolved back.

## 4. Not representable

See the "Could not represent" list in `STATUS.md` (kept current with the code).

## 5. `from_units` as built: sources, normalisations, and what is open

How each produced field is obtained without `dm-link` table assignment or the `.dmb` writer:

* **Code.** `SymbolicCode::link` is called with a closure of our own that numbers each relocation site
  with a producer-local reference number (starting at 1; sites for source lines and files return the line
  or an interned file text). The words are then decoded by the same decoder `from_dmb` uses, and each
  number is resolved back to the symbol it stood for (`Resolver`). Debug instructions are dropped when
  the build has no `DEBUG` (`tables.strips_debug_ops()`), exactly as the writer does, and then a proc has
  no `source`.
* **Engine template.** The compiler's own input (`native_template.bin`, a `.dmb`-format blob) is read with
  the `.dmb` reader once; its types, procs, variables and world are the base image, and the source program
  is added on top. A source reference to an engine proc or variable is found by the engine's fixed position
  (`tables.index(key)` below the template's table length): a template constant, not a link assignment.
* **Procs.** One `ProcDef` per frozen unit, argument-source helper and initializer; path, display name,
  description, category, source kind/parameter and flags come from `PreparedAbi.layout`
  (`encoded_flags()`), parameters from `FrozenFrame`, owner from the class and world membership lists
  (`ClassProjection.procedure_membership`, source entries first, then the engine's, as the writer extends
  them).
* **Globals.** Created on first use from the shared declaration (`ClassProjection.fields`,
  `procedure_statics`): name, `wire_flags & 3`, default.
* **World and header.** The `/world` intrinsic fields are projected with `world_projection::project` (the same
  directive list the writer applies) and applied to `WorldSettings`; header flags and the compatibility line
  come from the per-proc `BytecodeFeatures` and the directives.

Normalisations (a `.dmb` table offset has no meaning in the image, so `from_dmb` drops it):

* `ParamDef.value_source` of a helper source (kind `0x40`) keeps only the kind byte; the proc-reference
  table position is the `.dmb`'s, and `source_proc` names the helper.
* `ImageHeader.flags` has `0x4000_0000` cleared (it selects the wide table ABI of the encoding).
* A client path value (tag 59) is `Const::Primitive(59)`: the writer binds it to payload 0.

Compared by `image-diff` with a written reason (`src/canon.rs` module docs): the string table itself
(a `.dmb` carries engine strings no field reaches), the numeric token of a `Hidden` initializer value.

### Fields that existed only after linking, and where they come from now

| Field | Where it comes from without linking |
|---|---|
| table positions in code | symbolic relocation references (`SymRef`), resolved to image ids |
| proc-reference position of an argument source | `ArgumentSource::Helper{argument}` names the helper by key |
| `world.default_mob` (a mob-table id in the `.dmb`) | the type path of the `/world` `mob` directive |
| initializer order | `projection.runtime_writes` order, already the order of `FrozenBatch.initializers` |
| engine proc and variable ids | fixed template positions (see above) |

### Open (each is a diff category; `dmbc --emit-image` prints the list when it writes the file)

See `runtime/docs/STATUS.md` for the current counts and the exact next steps.

Open (2026-12-06, exact list and counts in STATUS.md): type headers, var declarations/defaults/builtin overrides and mob rows of source types, type order, map-instance init procs, instances, resources, the map, 370 linker-added globals, header flags and the compat line, the world client script. Everything else (procs, heads, code, strings by content) is produced and equal.
