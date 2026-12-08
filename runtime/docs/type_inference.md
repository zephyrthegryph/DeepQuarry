# Single-type inference (which locations only ever hold one kind of value)

The question (user, 2026-12-07): can we work out the type of the things that are only ever assigned one type? This file
describes the whole-program analysis that answers it on the real game image, gives the numbers, and sets out what the
native-code generator could do with them.

The rule for using the answer (user, 2026-12-07): **no asserts, no runtime checks, no deoptimisation.** A kind is used only
where static analysis proves every write. Anything an escape hatch can reach is unknown. Writes by a run-time name are
handled by bounding them statically: from the code where the names can be enumerated, otherwise by a proposed game change
(section 6). The store check in section 9 is a test tool behind a test-only cargo feature. **The shipped runtime contains no
such check and nothing depends on it.**

Code: `crates/type-infer` (`lattice.rs`, `hier.rs`, `model.rs`, `interp.rs`, `report.rs`, `table.rs`, `declared.rs`, and
`check.rs` under the `check` feature). The test-only hooks are in `crates/bvm/src/infercheck.rs` and the `infer_note!`
macro (bvm feature `infer-check`), and in `crates/bworld/src/infercheck.rs` (bworld feature `infer-check`). Tool:
`target/<profile>/type-infer`.

```
type-infer <image.dmb|.img> [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--source REPO_ROOT]
                            [--dump PROC_PATH] | --check-table FILE
```

`--profile` weights the report by a boot profile (`BVM_PROFILE_STACKS`, `tools/boot_profile_run.sh <tag> <examples>
profile`). `--source` compares the result with the declared types in the DM source. `--dump` prints a proc's
instructions. `TYPE_INFER_TRACE=1` lists slow proc analyses, and `TYPE_INFER_OPTIME=<proc path>` times each opcode of one
proc.

## 1. Answer in one paragraph

On `fluffstation.test.dmb` (132 485 procs, 53 321 types, 8.0 M instructions), **nothing about type fields, globals or
parameters can be proven today.** The reason is the engine itself. 126 sites write `D.vars[name] = value` with a name and a
receiver the code computes (relations, ownership, presets, params, per-type tables, stats, the state serialiser, traits,
the SQL reader, ...). Any one of them can write any value into any variable of any object, and each would have to be
bounded on its own. Locals (29 %), returns (82 %) and `.` (98.5 %) are single-kind today, because they are flow-local.
If every by-name site were limited to the variable names the program spells as literals (the game change proposed in
section 6), 25 % of fields (6 960), 37 % of globals and 22 % of parameters would be single-kind, and 4 929 fields never
null. Weighted by a boot, the gain stays small: 4.1 % of field reads, 4.4 % of local/argument reads proven number-only, and
7.4 % of arithmetic with both operands proven numbers. Precision is held down by three more things: list elements are
not followed, wide dynamic dispatch merges the arguments of every same-name target, and receivers come from values
nobody follows. A typed or unboxed field layout would not pay for itself on these numbers (section 11).

## 2. What a location can hold (the lattice)

A set of kinds, as bits (`lattice.rs`): null, number, text, object, list, type path, proc, resource, instance (a map-style
prototype value), built default (`Value::Hidden`), an object's `vars` list, and `global.vars`. Some kinds carry one detail:

- **object:** its class. Two classes join to their nearest common ancestor; `any` means unknown.
- **type path:** the type, meaning a path at or below it, joined the same way.
- **bound `vars` list:** the object's class.
- **text:** the one literal it can be, or "a literal" (two different literals joined), or any text.
- **proc:** the one proc it can be, "a proc the program names" (`PROC_REF`), or any proc.

"Unknown" (opaque) is every kind except the two `vars` lists. Those join the opaque set only after one of them escapes
into something the analysis does not follow (section 4).

**Locations:**

- **Type fields:** one location per *family*, the type that first declares the var plus its name. Override values on
  subtypes are joined into it. A `var/global` field is its global.
- **Globals and builtin vars:** builtin vars are pinned opaque.
- **Per proc:** return, `src`, `.`, every parameter and every local.

**Single kind** means one kind besides null, so "number or null" and "list or null" count as single. The report keeps
"number" and "number or null" apart.

## 3. How it runs

- **Within a proc** (`interp.rs`): flow-sensitive. Each basic block runs from the joined state of its predecessors: the
  stack, the Cache/CacheKey registers, locals, arguments, `.` and the iteration register. `istype`, `isnull`, truth tests,
  `ismob` and the other `is*` tests narrow the variable they test on each branch. A proc with `try` is re-run until its
  catch state settles.
- **Between procs** (`model.rs`): flow-insensitive locations with reader lists and a worklist. A proc is analysed again when
  a location it read grows. That includes a location that grew during the proc's own run, before it was registered as a
  reader. The store check found that case.
- **Calls:** each call enters every target with `src` and the arguments, and reads the targets' returns.
  - **Dispatch** (`hier.rs`, `Procs::targets`): the definition `find_proc` finds on the receiver's chain, plus every
    definition below the receiver's class.
  - **`..()`:** goes to the parent chain's definition.
  - **`call()` by proc value, path or name:** a single literal resolves. A `PROC_REF` value reaches the procs the program
    names. Anything else reaches every proc (today).
  - **Wide calls:** a call with more than 64 targets goes through one shared group per target set (`WideGroup`). The
    call writes its arguments into the group's slots, the slots forward to every member, and every member's return feeds
    the group. This bounds the cost; it is no less precise than entering each target, since each member gets exactly
    what the call passed.
- **Operators:** an object operand of `+`, `-`, ..., `+=` runs the object's `operator*` procs with the other operand.
  Otherwise the host does the arithmetic and keeps no reference.
- **Host behaviour** (`model.rs`):
  - **Builtin vars:** pinned opaque. That covers what the host writes: the appearance copy, `animate`, matrix fields,
    `callee`.
  - **Host-called procs are roots** with opaque parameters (`New(loc)` gets a turf or null):
    - every verb;
    - every `/world` and `/client` proc;
    - the hook names: `New`, `Del`, `Login`, `Logout`, `Topic`, `Move`, `Enter*`, `Exit*`, `Cross*`, `Uncross*`, `Bump`,
      the mouse procs, `Stat`, `Error`, `Read`, `Write`, `Export`, `Import`, `IsBanned`, `Reboot`, the config procs;
    - the native callbacks `react`, `handle_owner_label`, `air_template`, `byondapi_stack_trace`;
    - every `operator*`.
  - **Native writes:** the Verdigris natives write `_extools_pointer_gasmixture` and `_extools_generation_gasmixture`
    (number or null). Those fields are seeded with that and listed as the one `NativeWrite` site.
  - **Host operations with no rule of their own:** results from a table of result kinds, otherwise opaque. Only a native
    call (`call_ext`) or a call can keep a reference to an argument.
- **Not followed:**
  - list elements: an element read is opaque, and a value stored into a list escapes (section 4);
  - savefile reads, `json_decode`, `params2list` and `text2path`: their results are opaque;
  - `initial()`: opaque;
  - a `for (x in L)` variable: an element.

**Cost on the test image:**

| step | time |
|---|---|
| load | 4 s |
| today fixpoint | 40 s (206 589 proc analyses) |
| recording pass for the report | 35 s |
| limited fixpoint | 31 s |
| source scan | 4 s |

About 2 minutes end to end, single-threaded. The 40 s fixpoint is under the minute the brief set, though not by much. Two
instructions have no rule: `CallExt` (520 sites, opaque result) and `CallExtArgList` (2).

## 4. Escape hatches, counted

| hatch | sites | what it reaches |
|---|---:|---|
| `D.vars[name] = v`, name computed (`VarsByName`) | 126 | every field of the receiver's class (in practice any class: every field) |
| `D.vars[name] = v`, name always a literal (`VarsByLiteralName`) | 9 | the fields whose name some literal spells |
| `L[k] = v` into a list that may be a `vars` list (`UntrackedListByName`) | 20 817 | every field and global (see below) |
| `call()` by computed proc, path or name (`DynamicCall`) | 618 | every proc (today) |
| `x.name = v` with `x` of unknown class (`UnknownReceiverWrite`) | 50 298 | every field named `name` |
| native writes a DM var (`NativeWrite`) | 1 | the two `_extools_*` fields |
| savefile `>>` / `Read` (`Savefile` roots) | 36 locations | opaque values |
| `json_decode`, `params2list`, `text2path` (`Decode` roots) | 114 locations | opaque values |
| `call()(arglist(L))`, `new T(arglist)`, named arguments (`ArglistParam` roots) | 6 588 locations | opaque parameters |
| admin VV edits, SDQL, buildmode | part of the 126 | every field |
| `.dmm` overrides | in the image | joined into the field family as override defaults |
| `initial()` | opaque | |
| `for (x in L)` variables | element reads | opaque |
| `istype` narrowing | used as a refinement within a proc | |

**`vars` lists escape.** The store check found that a by-name read `D.vars[k]` can return `D.vars` itself: the `vars`
variable is in the list (VV's `init_special_list_names`). A by-name read is therefore modelled as opaque plus the object's
`vars` list. Through the wide call groups that value reaches list stores, so today "a `vars` list escaped" is true.
After that, a store into any list the analysis does not follow may be a by-name write. These are the 20 817
`UntrackedListByName` sites, counted apart from the 126 explicit ones. They only matter while the explicit sites are
unbounded: in the limited run (section 6) they are bounded the same way.

## 5. Results

Counts by kind, today (no game change):

| kind | type fields | globals | params | locals | returns | dot |
|---|---:|---:|---:|---:|---:|---:|
| never written | 0 | 0 | 0 | 0 | 55 | 0 |
| null only | 0 | 0 | 0 | 46 | 73 405 | 126 903 |
| number | 0 | 0 | 0 | 0 | 22 680 | 0 |
| number or null | 0 | 0 | 0 | 22 230 | 1 428 | 1 552 |
| text / text or null | 0 | 0 | 0 | 0 / 6 842 | 1 561 / 1 264 | 0 / 168 |
| one class / or null | 0 | 0 | 0 | 0 / 9 882 | 361 / 191 | 0 / 5 |
| list / list or null | 0 | 0 | 0 | 0 / 8 564 | 6 395 / 373 | 0 / 1 846 |
| type path / or null | 0 | 0 | 0 | 0 / 413 | 112 / 991 | 0 / 8 |
| other single kind / or null | 0 | 0 | 0 | 0 / 37 | 51 / 1 | 0 |
| mixed known kinds | 0 | 0 | 0 | 4 020 | 1 640 | 30 |
| unknown | 27 782 | 4 782 | 105 925 | 111 928 | 21 977 | 1 973 |
| **total** | 27 782 | 4 782 | 105 925 | 163 962 | 132 485 | 132 485 |

The two totals:

| category | locations | single today | single if by-name sites are limited |
|---|---:|---:|---:|
| type fields | 27 782 | 0 (0 %) | 6 960 (25.1 %) |
| globals | 4 782 | 0 (0 %) | 1 772 (37.1 %) |
| params | 105 925 | 0 (0 %) | 22 986 (21.7 %) |
| locals | 163 962 | 48 014 (29.3 %) | 57 963 (35.4 %) |
| returns | 132 485 | 108 813 (82.1 %) | 110 720 (83.6 %) |
| dot | 132 485 | 130 482 (98.5 %) | 131 405 (99.2 %) |

**Never null after construction:** today, 0 fields. Limited:

- 4 929 fields never hold null: no null default, no null write, no object kind.
- 1 215 more are one kind or null where the null is only the declared default.

These counts treat any object-holding field as nullable, because a deleted object reads as null.

**Where unknowns come from today**, by root, counting locations:

| root | locations |
|---|---:|
| host result | 239 919 |
| no recorded root | 133 226 |
| list element | 15 326 |
| operator result | 8 433 |
| `arglist` parameter | 6 588 |
| host parameter | 2 076 |
| frame (`initial`, `callee`) | 957 |
| dynamic call | 178 |
| decode | 114 |
| savefile | 36 |

Today the largest single sources are host results in `priority_queue.dm:42` (`bubble_up`, 75 704 and 17 468 locations,
through wide call groups) and `adjust_brightness` (32 798), then `callHook`'s `arglist` (5 837). Limited:
`adjust_brightness` (26 945), `binarySort` (12 394) and `callHook` (11 933). The
report lists the top 25 for both runs.

## 6. Writes by a run-time name: what bounds them

**What "limited" assumes** (`Mode::Limited`):

- every `vars[name]` write with a computed name reaches only the variables whose name the program spells as a literal
  (a declared name: `nameof(v)` and the engine's tables compile to literals);
- every `call()` by a computed proc value reaches only the procs the program names (`PROC_REF`);
- every `call()` by a computed name reaches only procs whose name is a literal.

The values those sites write still reach those variables. This is what the game change below would make true, and it
is stricter than "the site reaches nothing".

**Enumerable today: almost nothing.**

- 9 sites always use a literal name (`VarsByLiteralName`), and the analysis already limits them.
- For the other 126, the name comes from a list element, a parameter fed by a wide dispatch group, or an engine table.
  The analysis does not follow list elements, so the name is "any text" at the write.
- Receivers are `any` at 117 of the 126 sites (`/datum/dna`, `/datum/dna2/record`, `/datum/status_policy`,
  `/datum/lifeform_plan` and `/mutable_appearance` at the others).

**The 126 sites, by mechanism**, with the boot runs of the hottest site in each group (from `ti-prof`, the boot profile of
this image):

| group | sites (file:line) | boot runs of the hottest site |
|---|---|---:|
| type traits | `type_traits.dm:34` (`apply_args`), `:210` (`set_trait`) | 19 584 |
| ownership, relations, views, members, weak refs | `ownership.dm:166, 205, 270`, `views.dm:283, 526, 536, 568, 586, 933, 1056`, `members.dm:179`, `weak.dm:31, 50`, `relations.dm:569, 630`, `shared.dm:27`, `prototypes.dm:27, 43, 63` | 11 968 |
| stats | `recompute.dm:120, 411`, `vars_write.dm:53` | 3 264 |
| lifeform build (rolls, params, presets, per-type, derives, variants, forms, adjacency, lifecycle) | `rolls.dm:260`, `params.dm:221, 223, 232, 234, 261, 333`, `preset.dm:81`, `per_type.dm:62, 64`, `derives.dm:112`, `variants.dm:52`, `forms.dm:121`, `adjacency.dm:252`, `lifecycle.dm:181`, `capability_def.dm:123`, `profiles.dm:72, 122`, `derived.dm:601` | 3 008 |
| ops and requests | `run.dm:1733`, `requests.dm:211`, `sequence.dm:65, 222` | — |
| state codecs and serialiser (savefile/persistence) | `serializer.dm:473, 489, 522`, `codecs.dm:29, 191`, `content/state/codecs.dm:67, 70` | — |
| SQL reader | `db.dm:243` | — |
| atmos | `atmospherics.dm:84` | 192 |
| species, traits, perks, DNA, resleeving, vore lists | `species.dm:428, 993, 1011`, `trait.dm` (8 sites), `_perk.dm:83`, `dna2.dm:84, 88, 90`, `dna_modifier.dm:54, 56`, `infocore_records.dm:228, 230`, `belly_shared_lists.dm` (4 sites), `look_from.dm:34`, `statuses.dm:129` | 235 |
| items and machines | `edible.dm:212`, `needle.dm:91, 396`, `gun.dm:31`, `mob.dm:1605`, `petrification.dm:176, 251`, `artifact_harvester.dm:273`, `conjure.dm:65` | — |
| admin and debug (VV, SDQL, buildmode, particle editor, memory profiler, rename prompts, map preloader) | `buildmode.dm:461, 468, 930`, `sdql_2.dm:760`, `sdql_2_wrappers.dm:9`, `particle_editor.dm:204`, `memory_profiler.dm:144`, `reruns.dm:44`, `preloader.dm:34`, `preferences.dm:572` | — |
| sound assignment (generated `operator:=`), unit tests (`unit_test.dm:726, 948`, `human_draw.dm:10`, `relations_tests.dm:147`) | | — |

The report lists every site with its receiver, the kind of value it writes and its boot runs. Each explicit site taints
the same 7 318 locations that would otherwise be single-kind. Any one site left unbounded keeps every field unknown, so
the gain comes only when all of them are bounded: the per-site ranking is flat, and the boot runs say which sites matter
most for speed.

**Proposed game changes (for the user to approve; none made):**

1. **One by-name writer.** Every `D.vars[name] = v` in the engine goes through one helper (say `var_write(D, name, v)`)
   that refuses a name its type has not declared writable. The declaration already exists in substance: the names come
   from `nameof()` in `CAPABILITIES` entries (relations, params, presets, per-type tables, stats, traits). A generated
   per-type table of those names, something the analysis can read from the image or from `analyze`'s model, would let the
   analysis bound each write to `(type, declared names)` instead of "any literal".
   - Covers the engine groups above, about 60 sites and every hot one.
   - Gain: the limited column, less what a type-precise bound adds (not measured).
2. **The persistence decoders** (`serializer.dm`, the two `codecs.dm` files, `db.dm:243`) write names read from a
   savefile, JSON or SQL row. Route them through the same helper, so a name outside the declared set is refused.
3. **The admin tools** (VV, SDQL, buildmode, particle editor, rename prompts) edit any variable by design. Either accept
   that an admin edit is outside the proof and route the edit through `var_write` (which refuses undeclared names), or
   leave them as they are. In that case no field the tools can name is ever provable, which is every field.
4. **Content by-name copies** (species and trait `copy_variables`, `apply`/`unapply`, DNA `Clone`, `/sound`
   `operator:=`, belly lists, perks, firemodes) iterate `vars` or a list of names. Each becomes either a list of declared
   names per type (a `var/static/list/copied_vars`), or explicit assignments.
5. **Dynamic calls** (618 sites; `callHook`'s `arglist`, `call(handler)(...)` on computed values): name the targets with
   `PROC_REF` where the value comes from. The limited run already assumes this.

Two totals, from the tables above:

| category | provable today | provable if by-name writes are limited |
|---|---:|---:|
| type fields | 0 | 6 960 |
| globals | 0 | 1 772 |
| params | 0 | 22 986 |

## 7. Null, and what needs constructor order

"Never null after construction" needs to know that a constructor write always runs before the first read. That needs the
constructor order (`New` → `Initialize` → the capability setup), which the analysis does not model. The report separates
the fields that never hold null (no null default and no null write: 4 929, limited) from those that are null only by
default (1 215, limited).

## 8. Weighted by a boot

The profile is `data/boot-profile/ti-prof`: `tools/boot_profile_run.sh ti-prof target/lane/examples profile` on this
image, 1 138 M sampled instructions; 120 592 procs matched by path, file and line. A count spreads a proc's per-opcode
runs evenly over that opcode's sites in the proc.

| what | boot runs (M) | share | limited |
|---|---:|---:|---:|
| GetVar of a field | 59.4 | 25.1 % of GetVar | |
| field read, single kind | 0.1 | 0.2 % | 2.4 M (4.1 %) |
| field read, number only | 0.0 | 0 % | |
| GetVar of a local/argument | 138.8 | 58.7 % of GetVar | |
| local/argument read, number only | 6.2 | 4.4 % | |
| local/argument read, number or null | 8.0 | 5.7 % | |
| SetVar of a field | 7.1 | 10.5 % of SetVar | |
| field write to a single-kind field | 0.0 | 0 % | |
| arithmetic and comparisons, both operands number only | 1.5 of 20.1 | 7.4 % | |
| both operands number or null | 1.9 | 9.3 % | |
| `Call`: one possible target | 0.01 of 4.1 | 0.3 % | |
| one target that cannot sleep | 0.0 | 0 % | |

**Speculative arithmetic checks provably unnecessary:** the 1.5 M boot runs whose two operands are proven numbers. The
generated code's 1.33 M failed checks (AOT lane) are runs where the speculation *missed*. Those operands are, by
definition, not number-only, so this analysis removes none of the failures. It only removes the check on runs that
already pass.

**Hot fields that would be number-only if the by-name sites were limited** (288 such fields; boot reads and writes in M):

| field | M | field | M |
|---|---:|---|---:|
| `/turf/space/var/forced_dirs` | 0.29 | `/datum/type_table/var/entries_items_len` | 0.15 |
| `/turf/space/var/keep_sprite` | 0.29 | `/datum/rx_state/var/look_set_bits` | 0.12 |
| `/turf/open/var/immutable_atmos` | 0.26 | `/datum/stat_contrib/var/rel_declared` | 0.09 |
| `/datum/system/atoms/var/booting` | 0.26 | `/datum/stat_type_info/var/init_needed` | 0.09 |
| `/datum/system/atoms/var/materialize_suppressed` | 0.18 | `/datum/object_pool/var/max_free` | 0.08 |
| `/turf/var/movement_cost` | 0.17 | `/datum/type_table/var/has_cond_scoped` | 0.07 |
| `/datum/var/lifeform_declared` | 0.17 | `/datum/capability/var/output_hooks` | 0.06 |
| `/datum/var/has_declarations` | 0.17 | `/datum/stat_record/var/inited` | 0.06 |

The other 4 of the 20 (all under 0.05 M) are in the report. Today the list is empty.

**Fields that look single-kind but are tainted.** Every one of the 6 960 limited-single fields is unknown today, through
the explicit by-name sites. The hottest are `/turf/var/initial_gas_mix` (a literal text), the `/datum/system/atoms`
flags, `/datum/var/pool_state`, `shared_cache_uid`, `has_declarations` and `lifeform_declared`, and the `/turf/space`
numbers. Their tainting site is any of the 126, since every site reaches every field.

## 9. The store check (test only; the shipped runtime has none)

**What it is.**

- The bvm feature `infer-check` compiles `infer_note!` into the store paths: locals and arguments (`lifetime.rs`), `.`,
  returns, call arguments and globals (`vm.rs`), the fast paths (`fastcode.rs`), replacements (`replace.rs`), and field,
  global and `vars` list writes (`vars.rs`).
- Without the feature the macro expands to nothing, and `infercheck.rs` is not compiled.
- The bworld feature `infer-check` installs type-infer's `check::Checker` at `Runner::new` when `BVM_INFER_CHECK=<image>`
  is set. The checker solves the today model of that image in process and compares every store with the location's
  inferred set, including the object class, path class and `vars` class. At the end of the boot it writes the violating
  locations to `BVM_INFER_CHECK_OUT`.
- Nothing in a normal build, in `aot`, or in the generator reads it.

**Runs.** Both used `explore` built with `--features infer-check`, on `fluffstation.test.dmb`:

| run | stores checked | violations |
|---|---:|---:|
| boot with the focus list (`data/runtime-boot/focus11.txt`, 11 tests, all passed) | 130 112 962 | **0** |
| a 600-test sample of the normal tier (every 13th bworld-passing test of the pool-4 census, one world capped at 540 s; 420 tests ran, 413 passed, 7 failed) | 688 435 628 | **0** |

The first run of the check found five violating locations, all fixed:

- A proc's read of a location that grew during its own analysis (`smes_charge_channel`'s static).
- `D.vars[k]` returning `D.vars` itself (VV special lists).
- A `vars` list passed to `REF()`.
- Two checker bugs: a path inside a joined path class, and the arity of the wound path procs.

A further 573 448 stores per boot have no analysed location: world variables, builtin variables of host objects, and
arguments beyond a proc's declared parameters. These are pinned opaque or are not locations.

## 10. Declared types against inferred kinds

The compiled image keeps no declared var types. `declared.rs` scans the DM source instead: type blocks, path-form
declarations, `var` blocks, skipping proc bodies. It finds 27 223 declarations; 1 140 field families are not found by the
scan. The analysis never reads them.

| comparison | today | limited |
|---|---:|---:|
| declared type agrees with every inferred value | 0 | 834 |
| declared an object type, inferred a different class | 0 | 0 |
| declared an object/list type, inferred another kind | 0 | 39 |
| declared, inferred unknown | 7 059 | 6 186 |
| untyped, single inferred kind | 0 | 5 846 (number 4 085, text 470, text or null 424, number or null 228, null only 201, path 316, ...) |
| untyped, mixed or unknown | 19 583 | 13 737 |

The 39 disagreements fall into three groups:

- **Most are real:** a `var/list/x` that holds text or a number before its first list is made. DM makes `null + "t"` a
  text, so `L += "t"` on a null list stores text. Examples: `/obj/machinery/portable_atmospherics/canister.release_log`,
  `/datum/op_plan.problems`, the `lastattempt` lists of the puzzle crates and doors,
  `/datum/language.space_chance` (declared `/list`, holds a number), and `/obj/item/borg/upgrade.module_flags`.
- **`/icon` vars holding lists:** `pai.holo_icon_*`, `split_icon`, `flat_icon` and `broken_outline` hold
  `list|obj(any)`, from `getFlatIcon`'s opaque result.
- **The analysis' own over-approximation:** list elements joined into a field.

## 11. Plan

**Guards that disappear on today's proof (no game change):**

- **Number checks on locals and arguments** whose reads are number-only: 4.4 % of local/argument reads in the boot
  (6.2 M). A generated body can keep them in an `f32` and skip the tag test on read and on arithmetic.
- **The arithmetic type check** on the 7.4 % of arithmetic runs (1.5 M) whose operands are both proven numbers.
- **Nothing on fields, globals or calls:**
  - no field is proven;
  - devirtualisation finds one target on 0.3 % of `Call` runs;
  - the cannot-sleep fast path on 0 %.

**Typed or unboxed field layout.** Today nothing qualifies. With every by-name site limited, 288 fields are number-only,
and the hottest is read and written 0.29 M times in a boot. An unboxed slot saves a tag test (about a nanosecond) per
access, so well under 10 ms on a roughly 60 s boot. Not worth a layout change, which would also need the generator, the
host's `vars` list, VV and savefiles to know the layout.

**Expected gain** from consuming the table today: the local/argument and arithmetic checks above, about 8 M tag tests in
a boot, so a few ms of a 57 s boot (well under 0.1 %). With the game changes of section 6: about 2.4 M more field reads
of a single kind, still under 0.1 %.

**What would move the numbers**, in order:

1. Bound the 126 by-name sites (section 6). Without that, fields and parameters stay unprovable whatever else improves.
2. Follow list elements per allocation site and field. 15 000 to 21 000 unknown locations root in list elements, and
   the by-name sites' names come from engine tables held in lists.
3. Split wide dispatch groups by receiver class: one `x.New()` on an unknown `x` writes its arguments into every `New`.
4. Keep receiver classes through containers (relations and views return opaque objects).

The generator should not consume the table for fields until (1) is done.

**The table for the generator** (`--table`; `table.rs` writes, parses and looks up):

```
#rustydream-type-infer 1
#image procs=<n> types=<n> instructions=<n> mode=today
F <root type path> <var name> <kind>
G <global name> <kind>
P <proc path> <shape hash, 16 hex> <ordinal among procs of that path> <ret> <src> <dot> <args, comma separated> <locals, comma separated>
```

- **`kind`:** four hex digits of kind bits (section 2), then `;obj=<path|any>`, `;ty=<path|any|primN>` and
  `;vars=<path|any>` when the kind has those bits.
- **Fields:** keyed like the image's field families, the root declaring type plus the name. A field of type `T` is the
  family found by walking `T`'s chain to the first type that declares it.
- **Procs:** keyed by path plus `bvm::aot::shape_hash`, the generator's key, so a stale table never matches a changed
  body.
- **Lookup:** `Table::parse(text)`, then `Table::proc_row(image, proc)` (path and shape). `type-infer --check-table FILE`
  reads a table back.
- **Soundness:** the table holds only the sound ("today") result. The limited result is a what-if and is not written.

## 12. Not verified

- **Production image:** not run. Only `fluffstation.test.dmb`, the game plus the `UNIT_TESTS` code.
- **Store check coverage:** one boot plus 420 of the 8 356 normal-tier tests. Rounds, players, admin tools and
  savefiles were not exercised, so their writes are proven only by the analysis.
- **Builtin variables:** the claim that no builtin variable keeps a reference to a `vars` list (a host list variable
  copies what it is assigned) is a reading of the host code, not a test.
- **Host operations:** "every host operation but `call_ext` and calls keeps no reference to its arguments" likewise.
- **Limited column:** a what-if. It assumes every by-name write reaches only literal-named variables, and every dynamic
  call only named procs. No game change was made to test it.
- **Declared types:** the source scan is line-based. 1 140 field families were not found, and a declaration inside an
  unusual macro may be missed.
- **Wide call groups:** groups of more than 64 targets are not split by receiver class, which costs precision and is not
  a soundness question.
- **Generator:** the table is not consumed yet. The AOT generator is unchanged; only the reader (`table.rs`) exists.
