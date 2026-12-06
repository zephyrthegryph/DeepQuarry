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
crate and the runtime never depends on dmbc. Sections 1-4 are the design (what each field is and where
it comes from); section 5 is how `from_units` is built and what it is proven equal to. The two producers are
at parity: `rustydream image-diff` reports zero differences on every dmbc fixture that compiles and on the game
test build. `rustydream_image::open::open` loads either a saved image or a `.dmb` (section 6). Both producers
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

> Design as first written. As built (section 5) the type, variable, instance, resource, map and world tables come from the composer's
> own record model instead of being re-derived from `ClassProjection` here; only the code (3.1) and the header facts are read from the units.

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

## 5. `from_units` as built

Two halves; neither assigns a code table position, links a word or writes a `.dmb`.

**Tables from the composer's record model.** The composer (`dmbc/src/composition.rs`) builds the `.dmb`'s record tables
with `compose_records_core`, then encodes them. `compose_model` runs the same function with `model_only`: every
record writer runs (class skeletons, mob rows, members, headers, callback flags, variables, instances, resources,
the map and the world through the non-text stage, procedure heads, argument lists, helpers, initializers) but each
procedure's code list is empty and nothing is linked, validated or encoded. That `Dmb` model is converted by the
`.dmb` reader's own table walk (`from_dmb::from_dmb_model_open`). Types, type order, members, headers, defaults,
mob rows, instance rows, resources (with names from the stage's resource roster, the first alias of each
`(id, kind)` as the `.rsc` carries them), the map, the world and every procedure head are therefore equal to the
`.dmb` image by construction, and a change to a record writer reaches both producers.

**Code from the symbolic units.** Each frozen unit, argument-source helper and initializer is a `Job`. Three passes:

1. *Mentions* (parallel): the distinct `SymRef`s and source file names each body's relocation sites name, in
   first-mention order.
2. *Number and resolve* (one thread, deterministic): each distinct symbol gets a reference number (starting at 1,
   skipping 0xffc0..=0xfff8 so no word looks like a variable modifier) and is resolved once to the image id of its row
   (`tables.index(key)` is the model's table index; types, resources and instances are numbered by it, procedures through the
   model's layout, globals through `OpenImage::global_for_var`, which creates a global on first use as the `.dmb` producer does).
3. *Link and decode* (parallel): `SymbolicCode::link` with a closure that returns the number, the same decoder as
   `from_dmb` (`decode.rs`), against the read-only resolution table. Debug instructions are dropped when the build
   has no `DEBUG` (`tables.strips_debug_ops()`), exactly as the writer does, and then a proc has no `source`.

The header flags and compatibility line the composer reads off the linked words (`world_cpu`, `native_graphics`,
`external`, `debug`, compat) come from each body's `BytecodeFeatures`, applied to the model's header before conversion.

Normalisations (a `.dmb` table offset has no meaning in the image, so `from_dmb` drops it):

* `ParamDef.value_source` of a helper source (kind `0x40`) keeps only the kind byte; the proc-reference
  table position is the `.dmb`'s, and `source_proc` names the helper.
* `ImageHeader.flags` has `0x4000_0000` cleared (it selects the wide table ABI of the encoding).
* A client path value (tag 59) is `Const::Primitive(59)`: the writer binds it to payload 0.

Canonical form (`src/canon.rs`, one place, the image model's comparison; documented in its module docs): ids and table
order are ignored, everything the program can observe is kept in order (list order, grid order, instruction order). The
string table itself is not compared (a `.dmb` carries engine strings no field reaches; every reachable string is compared where
it is used), and a `Hidden` initializer token is compared as the single word `hidden` (it only identifies equal expressions).
No difference is hidden in `image-diff`.

### Fields that existed only after linking, and where they come from now

| Field | Where it comes from without linking |
|---|---|
| table positions in code | symbolic relocation references (`SymRef`), resolved to image ids |
| proc-reference position of an argument source | `ArgumentSource::Helper{argument}` names the helper by key |
| type headers, var declarations/defaults, builtin overrides, mob rows, type order | the composer's record writers (`compose_model`), the linker's class order included |
| map-instance init procs, instances, map, resources | the non-text stage in the same model; their code is the initializers' units |
| linker-added globals (`vars`, statics) | created on first use from the model's variable record |
| header flags and compat line | the model's header, plus each body's `BytecodeFeatures` |
| resource paths | the stage's resource roster (alias text of the first alias of each `(id, kind)`) |

### Checking parity

* Every dmbc fixture: `cargo test --profile dev-fast -p dmbc --test image_parity` (in `tools/dmb`): compiles each `.dme`
  under `tools/dmb/fixtures` with `--emit-image`, loads the `.dmb` through `from_dmb`, and fails on any `canon::diff` difference
  (a fixture the compiler refuses is counted, not compared). `DMB_IMAGE_PARITY_FILTER=substring` runs one.
* Modes: `cargo test --profile dev-fast -p dmbc --test image_emit_modes`: a cached one-shot compile, a daemon compile,
  a daemon session hit, and a compile after an incremental (patched) one all write an image equal to the `.dmb` image
  (an image request never takes the stored-session hit or the patch path; the request compiles the whole program).
* The game: see `STATUS.md` for the exact commands and the last numbers.

## 6. Opening a program

`rustydream_image::open::open(path)` is the one loader the boot path uses: a file that starts with `RDIMAGE\0` is a saved
`ProgramImage` (`ProgramImage::load`), anything else is a `.dmb` read through `from_dmb` (and its sibling `.rsc` for resource names).
A boot with an emitted image therefore needs no `.dmb` and no `.rsc`. `rustydream image-info FILE` runs it and prints the table
counts; `rustydream image-diff A B` accepts either kind for each side.
