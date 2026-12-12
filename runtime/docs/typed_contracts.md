# Typed contracts checked at compile time (design; changes 1 and 2 are built, sections 6 and 7)

The question (coordinator for the user, 2026-12-08): if a declared type on a field, a parameter or a list's elements were a
contract, could a whole-program analysis prove every write against it, and report the sites it cannot, with **no
run-time checks**? This file is the design, what it would report on the test image today, and the game changes it needs,
ranked. The user approved change 1 (bound every by-name write) on 2026-12-08; it is built (section 6). The user approved
change 2 (bound every by-name read) the same day; it is built (section 7). The other changes are still **proposals for the user**.

The analysis is `crates/type-infer` (`runtime/docs/type_inference.md`). Its numbers come from the runs of that file's
section 5 on `fluffstation.test.dmb`.

## 1. What a contract is

| contract | written today as | what it promises |
|---|---|---|
| field | `var/obj/item/x`, `var/list/x`, `var/x as num` (DM declared type) | every value the field ever holds is of that type, or null |
| parameter | `proc/f(obj/item/x)` | every argument every call passes is of that type, or null |
| untyped var or list elements | `SCHEMA(T, var, schema_expr)` (exists: `code/defines/engine/declare/declare.dm:88`, 176 uses) with `num()`, `int()`, `bool()`, `schema_text()`, `schema_path(T)`, `list_of(S)`, `map_of(K, V)` | the value, or every element (key and value), fits the schema |
| return | none (DM has no syntax) | not proposed: a return is checked through the locations it flows into |

Null is always allowed: DM reads a deleted object as null, and every var starts null unless it has a default. "Never null"
is a separate, stronger contract that needs constructor order (type_inference.md section 7).

No new declaration form is needed: the DM types and `SCHEMA` already say all of it. `SCHEMA(T, v, list_of(...))` is the
one way to give list elements a type.

## 2. The check

1. **Solve** the whole program (type_inference.md sections 2 to 6). There is one mode, the game as it is: the what-if
   modes (Limited, Removed) are gone since the by-name writes were bounded in the game (section 6).
2. **Compare** each contract location's proven set with its declared type (`declared::judge`):
   - **agrees**: proven. Nothing to report.
   - **refused** (`OtherKind`, `OtherClass`): the analysis proves a value outside the type reaches the location. The
     report names the location, the declared type, the proven set, and the write sites whose value falls outside (from the
     recording pass: `Event::FieldWrite` per site, and the call sites' arguments; the list stores need a store event,
     which the recording pass does not emit yet).
   - **unprovable** (`Unknown`): something the analysis cannot follow reaches the location. The report gives the cause
     (the root the value traces to, or the unbounded by-name write), which is what a game change would have to remove.
3. **Nothing runs at run time.** A contract that is proven needs no check; one that is refused or unprovable is a report
   line for a person, at build time. The test-only store check (type_inference.md section 9) is how the analysis itself
   is tested, never part of the contract.

**Where it would run:** as an `analyze`-style lint over the compiled image, after a build, reporting new refusals against a
baseline (a ratchet, like the repo's other lints): a contract that becomes refused fails; one that becomes proven shrinks
the baseline.

**Precision the check needs and does not have yet:**

- **Class sets.** An object value keeps one class, the nearest common ancestor of what reaches it. A parameter declared
  `/mob/living` that receives a `/mob/living` from one caller and a `/turf` from another is `/atom` to the analysis, and
  is refused even when the `/turf` caller is unreachable or guarded. 41 to 45 of the parameter refusals are of this kind
  (`porta_turret.assess_living(L)` declared `/mob/living`, proven `/atom|null`). Keeping a small set of classes per value
  would separate "a caller passes a `/turf`" (a real refusal) from "joined to `/atom`".
- **Narrowing at the call.** `istype(x, T)` narrows `x` inside the proc that tests it; a caller that tests and then
  passes is followed, but a filter through a list (`for (var/mob/M in L)`) narrows only in the loop variable.
- **Per-site write reports.** The recording pass has the write sites of fields; for parameters it has the call sites, not
  the argument values per site. Adding the argument values to `Event::Call` is a small change.

## 3. What it would report on the test image

From `runtime/docs/type_inference.md` section 10 (declared types found by the source scan; 27 223 vars, the declared
parameter types of every proc header):

| contract | Today (lane 2, before change 1) | Removed (lane 2 what-if: every by-name write bounded, no by-name read leak) |
|---|---:|---:|
| fields proven | 0 | 839 |
| fields refused | 0 | 45 (all `OtherKind`) |
| fields unprovable (declared, unknown) | 7 059 | 6 175 |
| parameters proven | 0 | 29 292 |
| parameters refused | 0 | 1 595 (45 `OtherClass`, 1 550 `OtherKind`) |
| parameters unprovable | 67 890 | 37 003 |
| untyped fields with one proven kind (could be declared) | 0 | 5 865 |
| untyped parameters with one proven kind | 0 | 6 922 |
| fields / parameters / list contents declarable with the proven type | 0 / 0 / 0 | 6 609 / 21 026 / 697 |

**Today the check proves nothing on fields and parameters**: every field is reachable by an unbounded by-name write.
Locals and returns are proven where flow-local reasoning suffices (type_inference.md section 5), but they carry no
declared type to check.

**Refused field examples (Removed):**

- `/datum/language/var/space_chance` declared `/list`, proven a number only.
- `/datum/km_ledger/var/needs_prune`, `/datum/antagonist/var/restricted_jobs`, `/datum/lore/codex/var/keywords`: declared
  `/list`, also hold a number (a flag or count stored in the list var).
- `/datum/op_plan/var/problems`, `provenance`, `/datum/rx_fx/var/seen_ops`: declared `/list`, also hold text (`L += "t"`
  on a null list makes text in DM).
- `/datum/robolimb/var/monitor_styles`, `/datum/decl/emote/var/emote_sound`: declared `/list`, hold text or a sound file.
- `/datum/map/var/default_skybox` declared `/datum/skybox_settings`, also holds a list.
- The `*_static` vars (`/datum/log_category/var/master_static`, `/datum/decl/hierarchy/var/parent_static`, ...): declared
  an object type, hold a list or a path. These may be the analysis joining a static cache's several uses; each needs a look.

**Refused parameter examples (Removed):**

- `OtherClass`, real: `/obj/item/organ/proc/can_butcher(O)` declared `/obj/item`, called with the gibber;
  `/datum/till/proc/ui_act_link_account(A)` declared `/datum/act/op`, called with `/datum/test_op_stub` (a test stub).
- `OtherClass`, from joined classes (section 2): `assess_living(L)`, `splash_turf(T)`, `send_tip(target_mob)`,
  `is_allowed_vent_crawl_item(carried_item)`, all proven `/atom` against a narrower declaration.
- `OtherKind`: 1 550, mostly a parameter declared an object type that also receives a text or number from some caller
  (an id passed where an object is declared, or a list).

## 4. Game changes it needs, ranked by what they unlock (proposals only)

Measured where a run measures it; otherwise the count is the unknown fields and parameters whose value traces to that
source in the Removed run (an upper bound: a location can have several sources, and the report names one).

| rank | change | unlocks | how measured |
|---:|---|---|---|
| 1 | **Bound every by-name write** (type_inference.md section 6, proposals 1 to 4): engine writes through generated direct assignments per entry, decoders and admin edits through `schema_write()` (exists) on a field with a `SCHEMA` or a declared type, same-type copy loops as explicit assignments, test-only writers out of the production image. All or nothing: one unbounded site keeps every field unknown. | 6 989 fields, 23 309 parameters, 2 064 globals become single-kind; 839 fields and 29 292 parameters proven against their declarations | Today against Removed |
| 2 | **Stat census writes** (`stat_template_census_note`, `code/engine/stats/recompute.dm:1429`): the value it records comes from a host result; give the census a declared record type. | up to 14 746 | Removed cause sites |
| 3 | **Kernel work items** (`run_item_members`, `code/world/kernel/work_engine.dm:336`): the members are called with a host result; a declared member list (`SCHEMA(..., list_of(...))`) would type them. | up to 5 042 | Removed cause sites |
| 4 | **Requests and op arguments** (`request_open` `requests.dm:194`, `/datum/act/op/proc/arg` `run.dm:58`, `step_value` `run.dm:103`): answers come back untyped; each `asks()` step already has a prompt type, which could declare the answer's kind. | up to 733 + 477 + 104 | Removed cause sites |
| 5 | **Handle resolution** (`resolve_handle_keyed` `handles.dm:127`, `slot_datum` `slots.dm:147`): a handle resolves to "any datum"; a typed handle (`schema_ref(T)` already names `T`) would give the class. | up to 682 + 673 | Removed cause sites |
| 6 | **`getFlatIcon`** (`icons.dm:147-148`): returns an icon or a list; split the two results. | up to 550 | Removed cause sites |
| 7 | **The declarations themselves**: fix the 45 refused fields (a list var that holds a count, text appended to a null list) and the real parameter refusals. | 45 fields, about 100 parameters | refusals |
| 8 | **List element contracts** where the analysis already proves one kind: 697 list-holding fields and parameters could carry `SCHEMA(..., list_of(...))` today (in the Removed world). | 697 | proven-declarable count |

The ranks after 1 are upper bounds from one run's cause attribution, not separate runs; measuring each needs a run with
that source typed, which is cheap (about 2 minutes) once the change exists.

## 5. What it does not cover

- **Admin tools.** Under change 1 an admin edit goes through `schema_write()`, which refuses a value its schema rejects.
  That is a run-time check, but an existing one at an input boundary, in the game, not in the analysis; the analysis
  takes the schema as the write's type. A var with no schema and no declared type stays untyped, so an admin can still
  write anything into it, and the analysis keeps it unknown.
- **Savefiles and the database.** Same as admin tools: decoders through `schema_write()`.
- **Map files.** `.dmm` overrides are in the image and are joined into the field family (type_inference.md section 4).
- **Natives.** `call_ext` results and the two `_extools_*` fields stay as section 3 of type_inference.md describes.
- **Lists the engine holds by name (ruling 2026-12-12).** A name passed to `ref_many()`, `owns_many()` or `rel_add()` is stored in an
  entry with no receiver, so the by-name census (`field_census::by_name`) reaches every var of that name for any owner, and those
  lists' elements stay untrusted. This is fail-closed by design. That a type's compiled entries run only on its own instances
  (`table_of(T)`) is a contract of the declare engine, not something the analysis proves, and `grant()` and `CAPABILITY_TYPE` already
  apply entries to other holders. Measured on master 03c79b5a373 (`analyze sem typed-locations`): 3 of 378 element locations are
  trusted and 225 are reached by name, the owner known for none of them (ref_many 52, owns_many 46, rel_add 28). Reach by name is the
  sole blocker for almost none of them: 323 have an unproven location, 294 a whole store, 280 an escape and 104 an element store
  (each location may have several). So trusting the entry builders would trust nothing new; the open work is typing those stores in
  the content.

## 6. Built: change 1, every by-name write bounded (lane 3, 2026-12-08)

What exists now:

- **`D.set_var_by_name(name, value)`**, generated (`tools/analyze/src/gens/var_setters.rs`, `code/engine/_generated/var_setters.dm`):
  per type a `switch(name)` over the vars the type itself declares, each branch a direct assignment, `..()` for the rest, the
  `/datum` base returns FALSE. A var declared with an object type takes an instance of it, a type path below it or null; `var/list/x`
  takes a list or null; anything else returns FALSE and writes nothing. Untyped vars take any value. A built-in var is written as
  `src.vars["name"]` with a constant name (the native compiler stores only the built-ins its engine catalog proves). A type with more
  than 400 vars (the `GLOB` holder) is split into part procs. `doc/rewrite/api_reference.md` section 4.
- **Every computed-name write calls it**: view variables (`vars_write`), SDQL, build mode, the particle editor, the map preloader,
  the state decoders and the serializer, the trait, species, DNA and perk copies, and the engine's own writers (relations,
  ownership, weak and shared references, prototypes, stats, params, presets, rolls, per-type tables, derives, variants, profiles,
  adjacency, requests, op `sets()`, `look_from`). An engine writer reports a refusal through `declare_report()`; a boundary writer
  (view variables, the decoders, the map preloader) refuses the edit and says so.
- **The `byname_write` lint** (`tools/analyze/src/lints/byname_write.rs`, hard, no ALLOW, no exceptions): a write
  `X.vars[K] = v` (or `+=`, `|=`, `++`, ...) or `global.vars[K] = v` whose name is not a literal text or `nameof()` fails.
- The one global write by a computed name (`/datum/shared_cache/proc/resolve_store`) is gone: the store global is declared
  `= list()` beside its cache.

**Decision (recorded for the user): the type test in the generated setter is input validation at a boundary, not a run-time
check of the analysis.** Decision 1 approved "admin edits through `schema_write()` on a field with a declared type"; the
generated setter is that check, at the place a value enters by name. The analysis never relies on a test being made at run
time: it reads the setter's branches as ordinary code, where `istype()` narrows the value like any other `istype()`.

**What it found.** Three declarations held values outside their type, each seen as a refusal at boot or in a test, each fixed:
`/datum/reagents.my_atom` (an `/atom`) was given the hose socket datum (the socket's buffer now has no holder atom);
`/datum/sense_sub.gas` (a `/datum/gas_mixture`) held a weak handle (now untyped, as every weak var is); a test fixture.

**What it does not buy yet.** On the test image the analysis still proves no field, global or parameter (type_inference.md
section 5): a by-name **read** `D.vars[k]` with a name it cannot bound may return the `vars` list itself (`D.vars["vars"]`), so a
`vars` list reaches ordinary values (about 600 such reads), escapes into what the analysis does not follow, and every store into
an unfollowed list is then a possible field write. `global.vars` escapes the same way. The next change is the read side:
`D.get_var_by_name(name)` with no `vars` branch, and the same lint for reads. That is a new proposal, not part of decision 1.
(Built as change 2: section 7.)

## 7. Built: change 2, every by-name read bounded (lane 4, 2026-12-09)

What exists now:

- **`D.get_var_by_name(name)`, `D.initial_var_by_name(name)`, `D.saved_var_by_name(name)`, `global_var_by_name(name)`**,
  generated (`tools/analyze/src/gens/var_getters.rs`, `code/engine/_generated/var_getters.dm`): one proc on `/datum` (`/client`
  is a datum to the compiler) and one global proc. Each first returns what a missing variable reads (null, FALSE for
  `issaved`) when the name is `"vars"`, then reads through the host (`vars[name]`, `initial(vars[name])`, `issaved(vars[name])`,
  `global.vars[name]`). `doc/rewrite/api_reference.md` section 4.
- **Every computed-name read calls them** (525 sites in 191 files, converted mechanically: `R.vars[K]`, `initial(R.vars[K])`,
  `issaved(R.vars[K])`, `global.vars[K]`), and every use of a `vars` list as a value is gone: aliases (`var/list/L = D.vars`),
  copies (`vars.Copy()`), `vars.Find(k)` (now `k in D.vars`), `json_encode(vars)` (a name -> value list built through the reader),
  locals and parameters named `vars` (the state decoders' `saved`). `map_resolver(vars = ...)` is renamed `reads =`.
- **The `byname_read` lint** (`tools/analyze/src/lints/byname_read.rs`, hard, no ALLOW, no lists): a `vars[K]` read whose name
  is not a literal text or `nameof()`, or a `vars` list used as anything but `k in X.vars` / `for(k in X.vars)` /
  `NAMEOF(D, vars)`, fails. The generated files are the only place the host's read is written.
- **The analysis proves the bound from the guard** (`runtime/crates/type-infer`): `x == "t"` / `x != "t"` on a slot is a fact
  (`Narrow::Text`); its failing branch for `"vars"` makes the slot any text but `"vars"` (`lattice::NOT_VARS`), and a computed
  `vars[x]` or `global.vars[x]` read with such a key no longer joins the `vars` list. No assert, no run-time check: the guard is
  game code the analysis reads like any `istype()`.
- **The other two leaks are closed**: `global.vars` (the global reader; `vars lists escape: false, global.vars escapes: false`
  in both runs; the image lists `global.vars` itself as a global named `vars`, so the guarded read's aggregate leaves that one
  out, and a key that cannot be `"vars"` (no text, or one known other text) is bounded like a guarded one) and the `/sound` `operator:=` copy, a built-in proc that iterates `vars`: it no longer reaches a `vars` list
  (with no escape its by-name write is bounded like any other), and it is now the source of 58 unknown fields, not of every field.
- **The table keys same-named globals apart** (`ProgramImage::global_keys`): the statics of several procs share a name
  (`data`, `made`, `pristine`, ...); with them proven, keying by name alone joined them and the store check reported 24
  violations. Each is now `<name>#<n>`.

**Decision (recorded for the user): one guarded host read, not a switch per type.** The first build generated the proposal as
written: per type a `switch(name)` with one branch per declared variable, `..()` up the chain. Measured (a micro-benchmark with
the human chain's branch counts, 2/74/37/88/157/15/50; ns per read, loop included; DreamDaemon / bworld):

| read | `D.vars[k]` inline | switch per type | guarded reader |
|---|---:|---:|---:|
| a leaf var, first case | 435 / 382 | 843 / 481 | 852 / 2 387 |
| a leaf var, last case | 498 / 377 | 1 378 / 1 275 | 932 / 2 707 |
| a `/datum` var (6 calls up) | 554 / 344 | 6 786 / 8 281 | 893 / 2 470 |
| an `/atom`-level var, last case | 388 / 357 | 8 617 / 9 312 | 1 761 (noise) / 2 442 |
| a direct field read, for scale | 492 / 130 | | |

DreamDaemon compares the cases one at a time, so a base var read from a deep type cost 15-20 times the inline read; the boot
profile spent 4.4 % of its samples in the switch readers. The guarded reader costs an inline read plus one call (about
0.4 us more) on DreamDaemon. The analysis gets the same bound either way: a computed read reaches the receiver's variables
through one aggregate location in both.

**bworld (RustyDream) cost.** A `vars[name]` read in a short call built the object's `vars` list again on every call (the list
dies with the frame; 420 names copied: about 6 us). `bvm` now keeps one freed `vars` list per type and reuses it
(`ListStore::take_vars_spare`, `crates/bvm/src/list.rs`): 2.2-2.8 us. Still about 7 times the inline read; the readers are
3.56 % of the profiled bworld boot's samples (4.0 s of 112.5 s; the switch readers were 4.35 %): `pool_release` 0.89 s,
`refresh_settle_created` 0.52 s, `def_freeze_digest` 0.35 s, `look_cache_key` 0.32 s, `datum_signature` 0.27 s. The next step is a fused read in bworld that does not make the list
(`GetSrcField vars` + index), not a change to the game.

**Built (lane 5): the fused read.** `fastcode.rs` decodes `vars[k]` on `src` with `k` an argument or local (`GetSrcField vars`
then `ListGet`) as one instruction, `SrcVarsGet` (`Vm::op_src_vars_get`; AOT fast tag 49, `aot-gen` runs it as a jump to the
interpreter). It answers from the type's shared name index (`SharedIndex::contains`, `crates/bvm/src/list.rs`) and reads the
field (`Vm::vars_get_fused`, `crates/bvm/src/vars.rs`) without making the list; a name the type does not have raises the same
`undefined variable` error as the list path, and a non-text key or a `world` receiver falls back to the list. It covers
`get_var_by_name` (1.06 M calls in the boot); `initial(vars[name])` and `issaved(vars[name])` keep the list path (95 k calls).
Micro benchmark (`runtime/bench/micro/bench.dm`, row `D.by_name(k)`: the guard plus `vars[k]`, 5 runs each, net of the empty
loop): 1 803.9 ns before, 733.1 ns after (2.5 times faster; the inline read `x=D.a` is 91.6 ns). Boot: the sampled profile
(one instruction in 64) puts the four readers at 3.88 s of 125.7 s (3.08 %) before and 4.61 s of 114.7 s (4.02 %) after, with
the same call counts (1 155 091 and 1 153 866). The profile does not resolve the change: the readers are a few fixed-length
instruction runs, so which of their instructions the 1-in-64 cadence times depends on the phase, and removing one instruction
moves it (the timed `GetVar` samples in the readers went from 55 674 to 77 815 for the same calls). The micro row is the
measurement; the boot share is reported, not claimed.

**Hot sites with a name known when the code is generated: none that matter.** The hot callers read names from tables built at
run time (the pool's reset plan, the definition digest, the lifecycle scan, the look-cache key's names, the ownership tables);
the one family that passes a name it knows (`rel_set(src, nameof(x), v)`, from code and from `declare.dm`) is 0.15 % of the
profiled boot. None was converted to a direct read: there is no static name at those sites to generate it from.

**What it buys** (`fluffstation.test.dmb` of this lane, `runtime/tools/type_infer_runs.sh`; type_inference.md section 5):

| | lane 3 (writes bounded) | lane 4 (reads bounded) |
|---|---:|---:|
| fields with one kind | 0 | 1 837 of 27 781 (6.6 %) |
| globals with one kind | 0 | 2 975 of 4 792 (62.1 %), the same with lists followed |
| parameters with one kind | 0 | 0 |
| store check (violations) | 0 | 0 (110.1 M stores checked) |

**Parameters are still 0.** The cause is no longer `vars`: `call(owning_source(), delegate_no)(arguments)`
(`/datum/tgui_modal/boolean/on_answer`, `code/library/ui/tgui/modal.dm:350`) calls a proc named at run time, so its arguments
may reach any proc's parameters (in the first bounded run, 133 909 unknown fields and parameters traced to it). Bounding `call()` by a computed name is
the next change (a proposal: the delegate is a `PROC_REF`, so a declared proc-ref type would give its target set).


## 8. Built: change 3, calls of a proc named at run time (lane 5, 2026-12-09)

**The question.** Parameters were 0 of 117 374 with one kind after change 2. A `call(obj, name)(...)` / `call(name)(...)` whose
target the analysis cannot bound writes its arguments into every proc it might reach (a wide group of all procs), and its result is
unknown, so every parameter of every proc was unknown.

**Census** (every `call()` in `code/`, by how the name is produced; 398 sites): a `PROC_REF()` / `TYPE_PROC_REF()` /
`GLOBAL_PROC_REF()` constant at the call 28; a literal name 12; a name built from a literal beginning 14 (13 are
`"set_[name]"` / `"__setter_[name]"` setter calls; one is `call("/proc/[name]")`, the admin's Call Proc); an expression 344 (a
proc value held in a field, a list or a parameter, the engine's callbacks: `after()`, `every()`, requests, jobs, sequences,
pipelines, transformations, machine parts; and the open ones, where the name is text from outside the program: the admin's Call
Proc and SDQL `CALL` (`WrapAdminProcCall`, `SDQL_function_blocking`), the NTSL interpreter (`CallProc`, `RunFunction`), the
topic dispatcher's `source`). The producers of proc values were the other leak: `text2path()` (115 sites) and `typesof()` of
a computed text may yield any proc, so a value made by either could reach every proc through `call()`.

**What is built.**

- **Proc values are born bounded.** `text2path()` is called only in `code/host/helpers/text2type.dm`: `text2type(text)`
  returns a type path or null (two-argument `ispath()` tests narrow the value), `path_text_exists(text)` only says whether a
  path exists; the 115 sites call them. `typesof()` of a text is only a literal proc or verb branch: `callHook()` reads two
  closed tables (`hook_type_of()`, `hook_procs_of()`, one literal `typesof("/hook/x/proc")` per hook) instead of
  `typesof("[hook_path]/proc")`. The analysis gives `typesof()` of types and literal branches the procs the program names
  (`ANY_TAKEN`; a literal branch marks its procs named, `hier::typesof_literal_prefixes`), `text2path()` of a literal type text a
  path only, and the host's `verbs` lists the named procs. A value that may still be any proc is traced to where it was made
  (`any-proc source`, `takes a proc value`).
- **The `open_call` lint** (`tools/analyze/src/lints/open_call.rs`, hard, no ALLOW, no lists): `text2path()` outside its home
  file, `typesof()` of a text that is not a literal `"/type/proc"` branch, and a `call()` name built with no literal beginning
  (`"[name]"`, `"/proc/[name]"`) fail. The admin's Call Proc of a global proc, the one call by a name the program cannot spell,
  goes through `admin_global_proc(name)` beside `text2type()`, and the lint's `admin_proc` rule fails a call of it anywhere but
  `code/content/admin/callproc/callproc.dm`. The typed-fields census (`analyze sem fields`) reads `text2type()`'s result as it read
  `text2path()`'s (a path or null).
- **Calls by a proc value are followed to the procs it can be.** A proc value is one proc, a set of up to 32
  (`lattice::PSET`: `PROC_REF(a)` joined with `PROC_REF(b)` stays that pair) or any named proc; a call by it reaches those
  procs, narrowed to the receiver's class when it is known.
- **A built name is bounded by its literal beginning.** A text made from a template keeps the literal before its first slot
  (`lattice::PFX`), so `call(D, "set_[name]")` reaches only the procs named `set_*` of `D`'s class, followed like any call; a
  literal name reaches only the procs some literal spells.
- **A type proc's `src` is only an object of its type.** Writing a receiver into a type proc's `src` keeps only its object part
  narrowed to the owner (the host refuses any other receiver). Before, a joined receiver carried texts and lists into `src`, so
  `src.vars` in `/sound/proc/operator:=` read as any type's `vars` and its by-name copy wrote every field of every type.
- **The dead delegates are gone.** `tgui_modal`'s `delegate` / `delegate_no` (`call(owning_source(), delegate)`,
  `modal.dm:350`, the site section 7 named) were never set by any caller; the parameters and the calls are removed, and a
  plain modal leaves its answer to its window's own action as it always did.

**What it buys** (`fluffstation.test.dmb` of this lane, `runtime/tools/type_infer_runs.sh`, lists followed):

| location | before the lane (master) | after | ceiling (every open call left out) |
|---|---:|---:|---:|
| type fields, one kind | 1 837 of 27 781 (6.6 %) | **1 998** of 27 779 (7.2 %) | 2 315 |
| globals, one kind | 2 975 of 4 792 (62.1 %) | **3 072** (64.1 %) | 3 086 |
| params, one kind | 0 of 117 374 | **0** of 117 370 | 23 873 (20.3 %) |
| locals, one kind | 52 045 (31.7 %) | 55 501 (33.9 %); lists followed 57 307 (35.0 %) | 66 228 (40.4 %) |
| returns, one kind | 122 103 (84.1 %) | 132 683 (91.4 %); lists followed 132 711 | 133 207 (91.8 %) |

(Rows without lists followed unless marked; "before" is master at the start of the lane, run the same way.) The store check
(`explore` with `--features infer-check`, `BVM_INFER_CHECK_TABLE` = this run's table, the focus-list boot, 11 tests, all passed):
**112 043 266 stores checked, 0 violating locations.**

**Weighted by the boot** (the focus-list boot with `boot_profile=1`, as in type_inference.md section 8; "before" is lane 4's table
there, the same boot and the same parameter; this lane's totals 27.3 M field reads, 72.9 M local/arg reads, 9.5 M arithmetic, 1.7 M
calls):

| what (share of the boot's executions) | before (lane 4) | after |
|---|---:|---:|
| field reads, single kind | 1.5 % | **8.5 %** |
| field reads, receiver class known | 13.6 % | **38.0 %** |
| local/arg reads, number only | 4.4 % | 4.9 % |
| field writes to one single-kind field | 10.3 % | 10.4 % |
| arithmetic, both operands number only | 18.7 % | 15.0 % |
| calls with one target | 1.5 % | **70.2 %** |
| calls with the receiver class known | 3.0 % | **75.9 %** |
| dynamic calls | | 0.0 % |

Calls by a proc value now reach the procs the value can be, so the boot's hot calls (`after()`, `every()`, the op engine's handlers)
have one target. The arithmetic share fell from 18.7 % to 15.0 % on nearly the same total (9.6 M then, 9.5 M now): not investigated
in this lane; the store check above holds for every location either way.

**Parameters are still 0, and why.** With every open call left out (an experiment build, not kept, that dropped the
arguments of the calls the analysis cannot bound; never a result), parameters are 23 873 of 117 378 (20.3 %), fields 2 315,
locals 40.4 %, returns 91.8 %: that is what bounding the remaining calls is worth. Leaving out only the admin, SDQL and NTSL
calls changes nothing: 591 other sites still call by a name the analysis sees as unknown, each with an unknown receiver,
so each reaches every proc. Their names are not text: they are proc values held in fields and lists (`work_item.run_when`,
`connect_range.connections`, `rule.effect_proc`, a request's handler, an `ask_sequence`'s `proc_ref`, the pathfinders' cost
procs), unknown because the value reached them through a join the analysis does not split: `request_open()` writes every named
argument of every `open_request()` into the request's fields through one `set_var_by_name(name, value)` (all requests' fields
take the join of all their arguments), a list read from a host list (`flist()`, `splittext()`) is any value, and an unknown value
may be text. The analysis must treat an unknown name as possibly any text, because some are (`topic_dispatch.dm:51` takes its
`source` from the request).

**Built after (lane 5, its own landing): named arguments bound one by one.** DM compiles `f(a, b = x)` to a package (an assoc list
whose keys are positions 1, 2, ... and literal names) and an arglist call. The analysis used to join every value of the package into
every parameter of every target, so a named argument reached every parameter. Now (`interp.rs`, `PackKey`, `Interp::last_pack`) a
package the instruction before the call built, whose keys are all known (a whole-number constant or one literal text), is bound entry by
entry: a position to that parameter, a name to the parameter of that name, an entry naming no parameter to the target's extra
arguments; a package with any other key, a list made elsewhere and a call through a wide group keep the join. Of the arglist call
analyses, 85 to 88 % are bound (`type-infer: arglist calls bound entry by entry`, 144 327 of 170 115 with lists followed).

| run | fields | globals | params | locals | returns |
|---|---:|---:|---:|---:|---:|
| before (lists followed) | 1 998 | 3 072 | 0 | 57 307 | 132 711 |
| after (lists followed) | 1 998 | 3 072 | 0 | 57 307 | 132 711 |
| ceiling, open calls left out, before | 2 315 | 3 086 | 23 873 | 66 228 | 133 207 |
| ceiling, open calls left out, after | 2 319 | 3 086 | **24 558** | 66 272 | 133 233 |

It changes no count on its own: the 591 open calls still write an unknown value into every parameter. Under the ceiling it adds 685
parameters (26 987 after without lists followed; that run was not made before). It is what lets a request's fields be passed as named arguments (change 4
below). The store check on its table: 116 698 914 stores checked, **0** violating locations (the focus-list boot, 11 tests passed).
The boot-weighted table is unchanged (calls with one target 70.2 %, field reads with one kind 8.5 %).

**Built after (lane 5, its own landing): change 4, request fields not written by name.** `open_request(owner, T, handler, a = x, b = y)`
now expands to `request_open(request_new(owner, T)?.request_set(a = x, b = y), handler)` (`code/defines/engine/kernel.dm`):
`request_new()` makes the request and links its owner, `request_set()` sets its fields, `request_open()` opens it, and `valid` is
`open_request_valid()`'s own argument, never a field. `request_set()` is generated per request type that declares fields
(`tools/analyze/src/gens/request_fields.rs`, `code/engine/_generated/request_fields.dm`): one named parameter per field (the parent's,
then its own), each written by its own statement. A field a request type declares a relation goes through `rel_set()` (the run-time
`own_table_of()` test stays, for a relation a subtype declares); a field with an object or list type takes a value of that type or reports
it through `declare_report()`, as `set_var_by_name()` did; any other field is a plain write. An unknown field is BYOND's own `bad arg name`
error at the call (the test `kernel_request_ends` catches it), where `request_open()` used to CRASH by hand. The two builders with a field
list made at run time (`asks()` steps, `run.dm`; ask sequences, `sequence.dm`) call `request_set(arglist(fields))`, so their package is
still joined; every `open_request()` written in code is bound field by field by the named-argument binding above. `request_fields.dm` is
build output, exempt from the ownership lint like `var_setters.dm` (`tools/ci/lint_scopes.toml`): it writes what `set_var_by_name()`
wrote. 42 `valid =` sites in 20 files moved to `open_request_valid()`.

| run (lists followed) | fields | globals | params | locals | returns | open call sites |
|---|---:|---:|---:|---:|---:|---:|
| before (binding landed) | 1 998 of 27 779 | 3 072 | 0 of 117 370 | 57 307 | 132 711 | 598 |
| after | 1 999 of 27 781 | 3 072 | 0 of 129 978 | 57 264 | 132 856 | 597 |

(Parameters grow by the generated `request_set()` procs' 12 608. Open call sites are the `DynamicCall` rows of `today.byname.tsv`: a
`call()` whose proc value may be text or a lost proc, so it reaches every proc.) It changes no proven count, and it was not expected to on
its own: the join it removes was one of several, and the next ones are now the first unknowns (`today.txt` cause table): a by-name read
of a holder's cell (`runs_on_cell.dm:67`, 103 930 locations reached first), a derived var's callback (`derived.dm:594`, 38 357), a
layout PROC_REF that may be a list (`placement.dm:36`, 18 875), a preference's deserialized value (`_preference.dm:396`, 8 768).
**Why parameters stay 0 whatever is closed first:** one open call whose arguments are unknown writes them into every parameter of
every proc, so parameters move only when the last open site is bounded or guarded, not site by site. Closing sites statically
(change 5) shrinks the set the guard (change 6) has to cover; the guard is what moves parameters. Store check on its table: 109 397 341 stores checked, **0** violating locations (the focus-list boot, 11 tests passed). Tests: the request tests (`kernel_request_*`, `prompt_window_*_confirm`, `cancel_is_silent`, the `ar/` and `fwg3_ask/` asks) pass on DreamDaemon (7 named) and bworld (22).


**Next (proposals, not built).**

1. **Split the request fields.** Built: change 4 above.
2. **Type the callback slots.** The engine's callback fields (`run_when`, `handler`, `proc_ref`, `effect_proc`, ...) declared
   with a proc-ref schema (`SCHEMA(T, v, proc_ref())`) and written only through their setters let the analysis seed them as
   proc values, never text: a name read from one is bounded by its proc set.
3. **The one open boundary.** Built: change 6, section 9 (the guard checks declared object and list types; an untyped parameter takes anything, and an admin passes arguments only to a proc the code takes as a value). The admin's Call Proc, SDQL `CALL` and NTSL calls go through one generated, guarded dispatcher:
   per declaring type a `switch(name)` with one branch per proc, each checking every argument against the parameter's declared
   type (an untyped parameter takes only null from an open call) before a direct call. The analysis follows each branch like any
   call, so an open call no longer reaches every parameter. Cost: the generated file is about the size of `var_setters.dm`, and an
   admin can no longer pass a value to an untyped parameter through Call Proc (the refusal names the parameter).

**Decisions (recorded for the user).** The census and the measured ceiling show the remaining work is the three proposals above,
not more conversions at call sites: every remaining site's name is a proc value the analysis loses through a join, not a text.
The guarded dispatcher (proposal 3) was not built in this lane: by itself it moves nothing (leaving the admin calls out changes no
count), and its guard changes what an admin can call. No assert or run-time check was added; `text2type()` is the one new
boundary, a type test the analysis reads like any `istype()`.

## 9. Built: change 6, the guarded call boundary (lane 6, 2026-12-10)

**The question.** Section 8 ended with parameters at 0 because every call whose proc is named at run time (a handler in a field, a
list or a parameter; the admin's Call Proc, SDQL, NTSL) wrote unknown arguments into every parameter of every proc. Proposal 3 there:
one guarded dispatch path whose guard the analysis can trust.

**What is built.**

- **One dispatch path** (`code/engine/kernel/named_calls.dm`): `call_named(D, name, ...)`, `call_named_list(D, name, L)`,
  `call_global_named(path, L)` (a global proc held as a value: a reaction's global handler, `rx_call_reaction()`), and the admin's
  `call_named_admin()` / `call_global_admin()`. The guard admits a name only when the code takes a proc of that name as a value (a
  `PROC_REF()` and kin, a literal `call()`/`hascall()` name: the generated `callable_procs()`), a proc or verb path only when the code writes
  it as a value (`callable_paths()`), and each argument only when it fits its parameter's declared object or list type (null always
  fits; an untyped parameter takes anything). Anything else is a `CRASH` (a logged runtime), never a silent coerce or a dropped argument.
  The `open_call` lint's `unguarded` rule rejects a raw `call(x, name)` by a computed name (hard, no ALLOW); its `guarded` rule counts the
  game's guarded calls under a shrink-only ceiling (188).
- **The admin's calls** (Call Proc, SDQL `CALL`): any proc of the receiver with no arguments; with arguments only a proc the code takes as a
  value, each argument checked. A call with arguments to any other proc is refused, the admin told why, and `log_admin()` records it: never
  run with its arguments dropped (the ruling).
- **The tables are the code's own values.** `tools/analyze/src/gens/callable_procs.rs` writes them from the procs the model sees taken as
  values, in 1024 bucket part procs (a lookup builds only its key's bucket; a compiled proc's lists count to 65 535). A map's own types sit under its `USE_MAP_*`
  define; `world` and host-declared procs (`/mob/proc/Login`) have no rows (no literal names them). A test-only global's initializer is
  declared under `#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)` so the model (which parses without `UNIT_TESTS`) sees it, and the
  generator puts the rows of such lines in the test section.
- **What the guard runs into when switched on**, fixed at the source, not admitted: a proc path is told from a name by `istext()`
  (`ispath()` is false for a proc path); a proc name a datum held as data is a proc reference (`bolts(drop = PROC_REF(drop_bolts))`, the
  human look builders, `fill_layer(datum/act/op/A)` typed as the op its look rows are read with); test-only globals declared as above.
  Engine-entered procs (the host's roots; `New(loc)`'s first parameter is `turf|null`) are modelled as entered by the host, not called.
- **The analysis follows the guard** (`runtime/crates/type-infer/src/guard.rs`, `Interp::guarded_call`): it reads the two tables from the
  generated part procs' bytecode and models a guarded call at its site as a call of exactly the procs the tables allow for the name
  and receiver, each argument narrowed to its parameter's declared type (and null). The dispatch procs' own `call()` is never followed.

**What it measured** (`fluffstation.test.dmb` of this lane, `runtime/tools/type_infer_runs.sh` seeded with the typed-locations sidecar,
lists followed; the seed is why fields are not comparable with section 8's unseeded runs):

| location | single kind |
|---|---:|
| type fields | 10 693 of 27 803 (38.5 %) |
| globals | 3 256 of 4 795 (67.9 %) |
| params | **0** of 130 199 |
| locals | 60 645 of 163 993 (37.0 %) |
| returns | 134 306 of 145 660 (92.2 %) |

Guarded call sites: 358 through the guard, 5 bounded without it (their name is known at the site), 353 rely on it. The admin's calls:
type procs 48 565 take arguments (taken as values), 76 215 run only with none; global procs 545 and 20 335.

**Why parameters are still 0.** One raw call was left outside the guard: `rx_call_reaction()`'s global handler,
`call(R.handler)(arglist(list(E) + rest))` (`code/engine/actions/reactions.dm`), a call by a proc value with no receiver, which section 8's
rules treated as bounded by where proc values are born. The analysis cannot bound `R.handler` there (a reaction's handler field is a join
of every reaction's handler), so the call reaches every proc through a wide call group, and its arguments (any value) reach every
parameter: 146 640 locations are first unknown there (`today-nolists.txt`, `ArglistParam`), against 1 829 at the next site. It now goes
through `call_global_named()`, guarded like the rest, and the analysis models it like `call_named_list()` with no receiver.

**What the guard costs** (the focus-list boot on bworld with `boot_profile=1`, `runtime/tools/boot_profile_run.sh`, this lane's
`fluffstation.test.dmb`; times are under the profiler, which inflates small procs): `named_call_admit()` takes 10.2 s inclusive of the
boot's 145.4 s profiled (7.0 %) over 549 064 calls, about 19 µs a call; of that `named_call_refusal()` is 9.5 s and the argument checks
3.2 s. The tables are built once, on the first call: 2.3 s for all part procs together. The calls come from a few dispatchers: the
constructor setup rows (`ctor_setup_rows()`, 3.8 s), atom init (`InitAtomInert()`, 2.1 s), the global initializers (1.1 s),
`setup_run_hooks()` (0.9 s) and `per_type_bind()` (0.8 s). Unprofiled, the same boot completes its initializations in 141.9 s (wall
204 s).

The guard now works the tables' answer out once per (receiver type, name) or proc path (`named_call_signature()`, a static cache:
the tables and the types are fixed while the world runs), and `call_named()` / `call_named_list()` call `named_call_admit()` only to
refuse; a call checks its arguments only when the proc has a typed parameter. The same boot, before and after (profiled, so small procs
are inflated): admission and tables 10.2 s of 145.4 s (7.0 %) before, 6.1 s of 110.2 s (5.6 %) after. Of the 6.1 s, 2.5 s is the
one-time build of the two tables (`callable_paths()` 1.7 s, built on the first global initializer, and `callable_procs()` 0.9 s), and
the rest is the cached lookup (`named_call_signature()` 4.9 s inclusive over 547 562 calls) and the typed-argument checks (1.2 s over
270 423 calls). By caller: the global initializers 1.7 s (the table build), `ctor_setup_rows()` 1.5 s, `per_type_bind()` 0.9 s,
`InitAtomInert()` 0.7 s, `setup_run_hooks()` 0.5 s. A generated dispatch for the setup rows (the handlers are fixed per type) would
remove those callers' share; not done here.

**Built after (lane 6, the same landing): change 9, proc-ref slots, and the guard's remaining cost.** A generated per-type dispatch
would have predicted rows the engine assembles at run time, a second path (the ruling). Instead the names those rows hold are proven
where they are written. `PROC_SLOT(p)` (`code/defines/engine/planned_calls.dm`) on the first lines of a proc declares its parameter `p` a
proc-ref slot: `setup()`'s `handler`, `per_type()`'s `build`, `adjacency()`'s `connects` and `changed`, `call_output()`'s `proc_name`. The
`proc_slots` lint (`tools/analyze/src/lints/proc_slots.rs`, hard, no ALLOW) proves that every call gives a slot a `PROC_REF()` /
`TYPE_PROC_REF()` / `GLOBAL_PROC_REF()` literal, null, or the calling proc's own slot (generated `CAPABILITIES` blocks included); that
no call passes it through `arglist()`; that the slot proc never writes its slot; and that no code takes a slot proc as a value. The
procs that call by such a name write `PLANNED_CALL(target, name)` (a plain `call()`: no guard, no lookup, no argument check, not counted
under the `guarded` ceiling), and only in the files `PLANNED_HOMES` names (`open_call` rule `planned`). The generator lists them
(`planned_dispatchers()`; a proc that also makes a raw `call()` is left out, so the analysis never mistakes that call for a planned one)
and, when the slot is the dispatcher's own parameter (`call_output()`), `slot_dispatchers()` with its position. `runtime/crates/type-infer`
bounds a plan dispatcher's call by the callable names on the receiver's class, with its arguments as given (`Guard::planned`), and models
a slot dispatcher's call at each of its call sites by the literal the site gives (`Interp::slot_site_call`). Nothing is checked at run
time to make a slot provable.

Two more changes cut the guard's own cost. The global initializers run from a generated `init_all_globals()`, one direct call each in
`typesof()` order (`GLOBAL_INIT_STEP()`), so boot no longer builds the path table at all; and the two tables are built per bucket on
demand (`callable_procs(key)`: 1024 bucket procs, a lookup builds only its key's bucket), so a boot that looks up a few hundred names
never builds the other rows.

| the same profiled boot (`boot_profile_run.sh`, focus list) | admission and tables | the dispatch procs' own frames |
|---|---:|---:|
| the guard as first switched on | 10.2 s of 145.4 s | (not measured) |
| one cached lookup per call | 6.1 s of 110.2 s | 4.6 s |
| direct global initializers, bucketed tables, slots on the entry constructors | 1.38 s of 123.7 s | 0.67 s |
| and `call_output()`, `adjacency()` as slots | **0.90 s** of 196.4 s | 0.30 s |
| the second batch below (pinned to 2 cores) | **0.87 s** of 162.3 s | 0.26 s |

The last boot ran on a loaded machine (196 s profiled for the same 127 s of CPU), which inflates every figure, the guard's included.
What remains is `hook_call()` (0.32 s), `build_type_list()` (0.32 s, a builder reached through a shared cache, so its name is not a
slot) and `op_pure_call()` (0.09 s): 44 386 guarded calls where the boot made 547 562.

The second batch (lane 6, written by reading, measured once at its end) takes the 245 by-name calls the solve still left dynamic, bucket
by bucket. `safe_call()`'s `proc_ref` is a slot (its 75 rows traced to its `arglist()`), and so are the review flows' steps
(`run_review_step(step)`); the three sites whose step name arrives as prompt data call `safe_call_named()`, through the guard.
`/datum/callback`'s `New(thingtocall, proctocall)` and `INVOKE_ASYNC` take slots, the sorts' comparator, the priority queue's, the
shared cache's builder, the A* searches' turf procs, `map_resolver()`'s resolver, `map_resolve_later()`'s and `loot()`'s hook likewise.
Where the slot is stored for later the var is a **slot field**: its slot proc assigns it from the slot (`delegate = proctocall`, `sorter.cmp
= cmp` through a typed local), the lint refuses any other write, and the generated `set_var_by_name()` refuses it by name, so the
dispatcher reading it (`Invoke()`, `miss()`, the sorts) needs no guard. A type's `New()` is a slot proc of its own type (`New@<type>`),
judged at each `new` of it, a var initializer's included. The pathfinding searches no longer call by name at all: their
`adjacency_call` / `heuristic_call` vars and the context datum were never set at run time, so each `search()` names its fixed proc (121
rows). The slot dispatchers' generated row gives the slot, the receiver and the arguments passed (`"<slot>:<receiver>:<args>"`), so
`Interp::slot_site_call` calls the slot's procs on the right object with the right arguments. Left guarded: `then()`'s handler (its
tables of handlers keyed by event: `container_events[event_path]`, `experiment_events[...]`), `type_list()`'s builder (reached through
the shared cache's `arglist()`), and the truly external names (admin Call Proc, NTSL, SDQL, topic). `loot_decl.hook` and
`map_resolver_info.resolver` are filled from entry arguments, not from a slot, so they are not slot fields and stay writable by name.
After the batch the solve leaves 101 by-name calls dynamic (from 245); 68 of them trace to `with_actor()`'s `arglist(args.Copy(4))`,
the new first unknown. The guard's cost barely moved (the boot's guarded calls are `hook_call()`'s `then()` handlers).

**Built after (lane 6, the same landing): change 7, a capability's callback field is a closed set of procs.** `fabricator.dm`'s
`run.build_time = build_time ? call_named(M, build_time, D) : D.construction_time` was an unproven store (`typed_stores` baseline
row 4715): `build_time` is a capability parameter (`fabricator(build_time = PROC_REF(design_build_time))`), written by name by the
constructor (`cap_construct()` through `set_var_by_name()`), so it could hold any value, and the guarded call's result was unknown.
`tools/analyze/src/sem/cap_callbacks.rs` finds a capability's **callback fields**: a field the capability's own procs pass as the name of
`call_named()` / `call_named_list()`, given only `PROC_REF()`s or nothing by every constructor call, never assigned elsewhere (a named
argument or a store into an unrelated typed local is not an assignment; the generated setters are the boundary itself) and not
overridden by a subtype. The generated by-name setter (`gens/var_setters.rs`) then takes only those names
(`if(istext(value) && (value in list("design_build_time")))`), so neither the constructor nor an admin's edit can store another, and the
typed-fields census reads a guarded call by such a field as returning what the definitions of those names declare
(`Census::callback_return`). Both definitions, `/obj/machinery/autolathe` and `/obj/machinery/rnd/production`
`design_build_time()`, compute `(construction_time * lathe_time_factor ...) ** rate` of numbers and are declared `as num`; no
reachable definition returns a non-number, so no `isnum()` was added. The store is proven by the declarations, and the baseline row goes
(unproven 5 162 to 5 161). `knows` (`knows_design`) is the same kind of field and gets the same setter.

**Built after (lane 6, the same landing): change 8, typed request setters.** Change 4's `request_set()` kept `set_var_by_name()`'s
run-time type tests, and the strict census never trusts a parameter, so the stores it made were proven only where the test narrowed
them: 343 sidecar rows that the by-name write had kept were lost. Now `request_set()`'s parameters are typed as their fields are
(`mob/answerer = null`, `timeout = null as num|null`, `body = null as text|null`, `list/costs = null`) and each store is a plain
assignment (a relation still goes through `rel_set()`). The strict census trusts a parameter (`typed_locations::ParamStatic`) when
every definition of the proc name declares it alike, its default fits, no call can reach it unseen (the name is not taken as a value
(the guard checks only object and list types), not a verb, a built-in override or an operator), and every call the census sees gives it
a proven value by name or by position (a name whose definitions place their parameters differently, as each request type's
`request_set()` does, is trusted only through named arguments); a parameter the body stores into or loops over is not trusted.
The two builders whose field list is made at run time call the by-name boundary `request_set_by_name(fields)` (`requests.dm`), never
`request_set(arglist(fields))`.

| typed-locations sidecar (`analyze sem typed-locations --with-tests`) | before | after |
|---|---:|---:|
| fields proven | 11 170 of 21 789 | **11 380** |
| `/datum/prompt` fields | 81 | **186** |
| `/datum/request`, `/datum/io`, `radial_menu` fields | 0, 2, 14 | 3, 5, 15 |
| locals | 16 180 | 16 248 |
| returns | 579 of 1 030 | 580 of 1 032 |
| params (counted, not written) | 0 of 80 575 | **11 363** of 89 295 |

The prompt fields recover 105 of the rows; the rest of the 343 stay unproven because some caller passes a value the census cannot
prove (an untyped local, a by-name read), and the census now names that caller instead of a run-time test hiding it.

## 10. Built: the then() and with_actor() slots (lane 6, 2026-12-11)

The batch after section 9 takes the two guarded callers it left. **`then()` and `adjusts_with()` take a proc-ref slot**, so
`hook_call()` is a planned dispatcher: a `GLOBAL_PROC_REF` runs as `PLANNED_CALL_GLOBAL`, a `CAP_PROC()` as `PLANNED_CALL(A.cap, ...)` and
a `PROC_REF` as `PLANNED_CALL(A.holder, ...)`, each bounded by type-infer by the callable names on the holder's or the capability's class.
`CAP_PROC(x)` stays the one way to name a capability proc; the `proc_slots` lint takes it as a literal and refuses any hand-built
`"cap:"` text (rule `cap_name`). The tables of handlers keyed by event (`container_events`, `experiment_events`, the material
container's and the proximity monitor's) now hold built `then()` parts, not names, so every `then()` call site gives a literal.
**`with_actor(actor, target, proc_ref, list/call_args)`** has a slot and explicit forwarded arguments (`@n` in the slot dispatcher row:
`arglist()` of list parameter n), so `call_on_owner()`'s name is known; a callback goes through `with_actor_callback()`. The prompt steps
are `ask_call(PROC_REF(x))` records, and `ask_sequence_begin()`'s, `ask_steps()`'s and `ask_admin()`'s `on_done` / `on_stop` are slots.
Tests call BYOND's built-in mouse procs through global `test_input_<Proc>()` helpers (the native compiler cannot take a
`TYPE_PROC_REF(/atom, Click)`).

| measured once at the end | before (section 9) | after |
|---|---:|---:|
| by-name calls the solve leaves dynamic (`today-nolists`, `DynamicCall` rows) | 101 | **97** |
| guarded call sites that rely on the guard (type-infer) | 217 | **212** |
| `open_call` guarded ceiling (`lint_scopes.toml`) | 188 | **183** |
| guard overhead in the profiled boot (admission and tables) | 0.87 s of 162.3 s | **0.35 s** of 91.1 s |
| the dispatch procs' own frames | 0.26 s | 0.12 s |
| params proven, without / with tests (`typed-locations`) | - / 15 417 of 93 483 | 9 074 of 90 424 / **16 415** of 95 062 |

`hook_call()` no longer appears among the guard's callers; what remains is `build_type_list()` (0.17 s, reached through the shared
cache's `arglist()`), `op_pure_call()` (0.06 s) and `stat_call()` (0.03 s). The 68 dynamic calls that traced to `with_actor()`'s
`arglist(args.Copy(4))` are bounded now; 66 of the 97 left trace to **`deferred_run()`'s `arglist(call_args)`** (`code/engine/time/handles.dm`,
a stored deferred-call spec), the new first unknown, which is also the largest first-unknown site of the whole solve (117 860 locations).
Left as they were, on purpose: `lookup_read_binding.rebind` and `lazy_field_write` (3 and 2 dynamic calls) read their proc names from
tables (`spec[...]`, `row[...]`), not from a slot, and `loot_decl.hook` / `map_resolver_info.resolver` are filled from entry arguments.
The analyzer's one unparsed proc body (`/datum/benchmark/map_plan_cost/Run()`, `new row[1](at)`, the same on master) now makes the
turf through a local.

## 11. Proposal (not built): proc gates and proc contributions as their own declaration forms

`op_pure_call()` (a condition: `when()`, `not()` / `all_of()` / `any_of()`, a hook's gate, a stat contribution's gate) and `stat_call()`
(a contribution's value, a formula, a `factors()` argument) are the last engine callers of the guard in the boot (0.06 s and 0.03 s of
it, section 10). They stay guarded because their name is not a slot: one field holds a var name (`nameof(v)`), a stat id or a proc name
(`PROC_REF(x)`), all three text or number, and the kind is told apart at run time (`CG_VAR` / `CG_PROC`, `CV_VAR` / `CV_PROC`: is the text
one of the holder's vars?). A slot needs every value at every site to be a proc reference, so the field cannot be one as it is.

The split: a proc is given through a form of its own, and the plain form takes only var names and ids. `when(PROC_REF(x))` becomes
`when_proc(PROC_REF(x))` (or `when(proc = PROC_REF(x))`), `contributes(..., value = PROC_REF(x))` becomes `contributes(..., value_proc =
PROC_REF(x))`, and `STAT(..., formula =)` is already proc-only. Each proc form opens with `PROC_SLOT()`, its entry keeps the name in a field
of its own, and the plan row records the kind at build time, so `op_pure_call()` / `stat_call()` read a planned name and call it with
`PLANNED_CALL(holder, name)`, bounded by type-infer like `hook_call()`. A codemod rewrites the sites from the kind the run-time test
picks today (a `PROC_REF()` literal is a proc; `nameof()` a var), and the `proc_slots` lint then refuses a `PROC_REF()` in the plain form.
Cost: one more form per family in `api_reference.md` and a sweep of every `when()` / `contributes()` site; gain: the boot's last guarded
engine calls go, and the condition evaluator loses its two vars scans per proc gate.

## 12. Built: deferred_run() gone, type_list() slots, the guard's table-driven callers (lane 6, 2026-12-11)

**`deferred_call()` / `deferred_run()` are deleted** (their two API-only assertions with them, as ruled); the wake and world-watch tests
take a `/datum/callback`. **`type_list(D, proc_ref, post)` takes proc-ref slots** (`PROC_SLOT(post)`, `PROC_SLOT(proc_ref)`) and builds its
own miss in `build_type_list()` with `PLANNED_CALL` / `PLANNED_CALL_GLOBAL`, so the `type_lists` shared cache has **no builder**:
`DECLARE_SHARED_CACHE(type_lists, null, SC_NEVER)`, filled through `recall(key)` / `keep(key, value)`, and `miss()` / `miss_int()` refuse a
null builder. A slot dispatcher row merges a global branch's argument positions into the row a receiver branch made (`2:1:1`).

Three callers of the guard read their proc names from tables, not slots; each is now a direct call:
- `rebind_global()` (`lookup_reads.dm`) calls a global chain's getter link through **`lookup_chain_call(D, name)`**, generated in `reads.dm`
  from each call link's receiver type (`GlobalStep.on`): an `istype()` branch per receiver type and a direct `R.getter()`.
- `lazy_field_read()` reads a weak reference field as `weak_get()` of its handle (what its generated accessor returns).
- The station alert console registers its alarm handler with `PROC_REF(update_console_icon)` (it was a bare string the guard refused).

`op_pure_call()` / `stat_call()` stay guarded (section 11 is the proposal).

Found and fixed on the way (each at its cause):
- **The analyzer's model store kept a fixed file's parse errors.** `update()` carried the base's error list over unchanged, so a file
  edited to a parse error and back still reported it. A patch now carries the errors its parse raised in its own file
  (`model_store::Patch`), and a patched file's old errors are dropped before its new ones join (model engine `model-v5`); the
  regression test is `tools/analyze/tests/model_store_errors.rs`.
- **Two Menu tests predated the Nov 6 applicability rule** (a generic type match hides its row, FAILS_HIDDEN): with an empty hand a
  single-item row is in the hidden view, not greyed. The tests now assert that (`single_item_menus_hide_without_an_item`,
  `cell_item_menu_hides_without_an_item`), as `round2_menu_refusal_restore/status_display` does; `combat_mode_living_stance_defaults`
  expects "Use <held>" for an item default (Nov 7, `op_menu_label()`).
- **A first use of a static entry inside a requirement tripped the purity guard.** `loot_decl_for()` builds the table on first use, and
  its owned rows are `rel_set()` on the new declaration; `static_built_of()` now builds with the purity depth cleared (construction of
  shared data, not a condition's write).
- **A stat with no var left cached Menu rows stale.** `stat_recompute()` publishes such a stat by its key only; it now marks the rows
  that read it (`op_menu_key_changed()`, which `state_changed()` uses too).
- **The mass driver's and pod console's `id` is a text tag**, as every map and keyed driver, door and button sets it; the multitool
  asks for text.
- **By-name census cost.** `field_census::by_name`'s two fixed points swept every parameter edge per round (225 s of a gen pass);
  they are worklists now, with byte-identical `var_getters.dm` / `var_setters.dm`.

| measured once at the end (2026-12-12, master 3aaea43bb99) | before (section 10) | after |
|---|---:|---:|
| by-name calls the solve leaves dynamic (`today-nolists`, `DynamicCall` rows) | 97 | **94** |
| guarded call sites that rely on the guard (type-infer) | 212 of 216 | **206** of 210 |
| `open_call` guarded ceiling (`lint_scopes.toml`) | 183 | **179** |
| guard overhead in the profiled boot (admission and tables) | 0.35 s of 91.1 s | not measured (no boots authorised) |
| the dispatch procs' own frames | 0.12 s | not measured (no boots authorised) |
| params proven, without / with tests (`typed-locations`) | 9 074 of 90 424 / 16 415 of 95 062 | 9 075 of 90 457 / **16 422** of 95 098 |
| fields proven, with tests (`typed-locations`) | 13 120 of 24 182 | 13 139 of 24 182 |

The `guarded_names` lint (`tools/analyze/src/lints/guarded_names.rs`, hard, no baseline) sees the names that reach the guard: of 206
guarded calls in the source, 0 have the name written at the call, 5 take it through parameters that written names reach, and **201 are
fed only from stores** (a local, a list, a field, a declaration table, or a name built at run time), which it does not judge.
