# FluffStation API reference

The practical catalogue of **what to use**. For every need there is one form or system: its signature, the file that defines it, a real example, and what it
replaces or bans. If a need is listed here, use the listed form; do not write a second way to do it.

- The design and the reasons are in [final_api.html](final_api.html) (the approved API and migration plan). This file is the quick reference to what is on master today.
  Where the two disagree, this file is checked against the code and `final_api.html` is the intent; fix whichever is wrong in the same commit.
- [../../AGENTS.md](../../AGENTS.md) says how to work in the repo (build, lanes, tests, ratchets). This file says which form to write.
- Everything here was derived from the code on master. `python3 tools/ci/check_docs_truth.py` (run by `bash tools/ci/check_ratchets.sh`) verifies it:
  every `Defined:` citation must point at a file and line that still contain the form's name, every other `path:line` citation must still be inside its
  file, every name in a **Banned** table must still be a banned name, and every **Landing** entry's probe must still find nothing in the code.
  When you rename or move a form, the checker fails until this file is updated. That is the point.

## How to read an entry

```
#### `form(signature)`
Need: the need it serves.
Defined: `path:line`            (the line where the form is defined; the checker finds the name within a few lines of it)
Example: real code, then the call site `path:line`.
Replaces / bans: what it replaced; which names are hard-banned because of it.
Notes: pitfalls.
```

- **Status.** An entry in the body is on master and usable. A **Landing** entry (section 19) is designed or in flight and **is not usable**: do not write it, stub it
  or invent it. Its probe tells the checker when it has landed so this file gets updated.
- Paths are repo-relative. `FORM(...)` in capitals is a macro, lower case is a proc or a CAPABILITIES entry.
- A form that is listed in the **Banned** tables is rejected by a hard lint (`[lint.legacy_forms.lists] banned` in `tools/ci/lint_scopes.toml`). Do not write it, and do not
  annotate it with `ALLOW`.

## Before you add a system

Adding a second way to do something that already has a way is the main source of rot in this codebase (see section 18, which lists the overlaps that exist today
and which lane removes each). Before you write a new helper, system, cache, lazy path, timer, relation, storage form, queue, watch or reference form:

1. **Search this reference** (section 2 is the need-to-form index) and `git grep` the repo for the need. If a form is listed, use it.
2. **Extend the existing system** instead of adding a sibling. A missing option on `after()`, a new `STAT`, a new part for `op()`, a new `/datum/metrics_source`,
   a new serial kind, a new `HEAT_SOURCE_*`, a new registry: these are all extensions. Say in the commit which form you extended.
3. If the need is genuinely new and **world-level** (state or periodic work that belongs to no one object), it is a `/datum/system` declared with `SYSTEM_DEF(x)`
   (section 10). Give it `needs`, a `phase`, `work_every()` items in `reactions()`, and an `api.dm` that other folders call. Do not add a global list, a `process()`, a
   hand-rolled loop, a second scheduler or a second queue.
4. A new per-object mechanism (a cache, a lazy record, a copy-on-write scheme, a time table, a reference token) is a **design change**: write it up in `doc/rewrite/`,
   name which entry in section 18 it replaces, and get it agreed. Section 18 exists to make the number of these go down.
5. **Update this reference in the same commit** as the form: add the entry (with `Defined:`), move anything it replaces to the Banned tables, and run
   `python3 tools/ci/check_docs_truth.py`. A form that is not in this file does not exist for the next author.
6. Add the matching lint or ratchet (section 16) in the commit that lands a replacement, and convert the callers in that commit.

## 2. Need-to-form index

| Need | Use | Section |
|---|---|---|
| Declare what a type does | `CAPABILITIES(T)` block of entries | 3 |
| How big or how heavy a mob is, or how much larger it is than another | `get_effective_size()`, `get_effective_weight()`, `size_over()` | 13 |
| A number or flag composed from several sources | `STAT` + `hold()` / `contributes()` / `factors()` | 4 |
| A var that other code reacts to | any var read by reactive code; write through the generated `set_<v>()` | 4 |
| A rare per-instance value on a base type | `owns_one(lazy = TRUE)` state datum, `burn_of(A).set_fuel(5)` (a `sparse()` slot is the old form) | 6 |
| A rate limit or "how long since" | `COOLDOWN_*` / `STAMP` + `ELAPSED` (subtype), `cooldowns()` / `stamps()` (base type) | 4 |
| A table shared by all instances of a type | `per_type()`, a type trait, `variants()` | 4 |
| A keyed global cache | `DECLARE_SHARED_CACHE` + `CACHED()` | 4 |
| Starting contents, owned children | `owns_one` / `owns_many` with `starts =` | 5, 6 |
| A value computed from the instance's place or params before init | `preset()` | 5 |
| Constructor arguments | `param()` and `make()` | 5 |
| Code that ran after `..()` in `Initialize()` | `setup(PROC_REF(x))` | 5 |
| Work after init or after a delay from init | `after_init()` | 5 |
| A non-owning link to another thing | `ref_one` / `ref_many` / `links`, written with `rel_set` | 6 |
| A weak reference to store | `ref_one(weak = TRUE)` or `handle_of()` / `handle_get()` | 6 |
| Delete something | `qdel()`; consequences in `on_destroy(force)` | 6 |
| Do something later | `after(owner, delay, then(...))`; repeat with `every(...)` | 7 |
| Long work that yields | `job()` | 7 |
| A world-level state or periodic job | `SYSTEM_DEF(x)` + `/datum/system` | 10 |
| React to a click, drag or hover | `click_on()` / `drag_onto()` / `hover()` in `CAPABILITIES` | 8 |
| Let others refuse or change an event | `ACTION()` + `ACT_ATTEMPT`, `extend(... needs / instead / adjusts)` | 8 |
| React after something happened | `on_notice()`, `PUBLISH()`, `on_change()` | 8 |
| A player, AI or admin choice | `op(key, name, parts...)` with `needs()`, `asks()`, `wait()`, `then()` | 9 |
| A refusal | a requirement (`needs(req_*())`), never a boolean and never a message at the head of an effect | 9 |
| Ask a player a question | `asks()` in an op; `ask_steps()` for an admin verb; `ask_admin()` for an admin tool | 9, 11 |
| What a thing looks like | `draw(datum/look/look)` | 11 |
| A window | `interface("Name")` + `ui_data(datum/act/eval/A)` + `op(..., ui_act(...))` | 11 |
| A verb | `verb_entry()` / `grant()`; admin verbs `ADMIN_VERB` | 11 |
| Tell a player something | `to_chat()`, `visible_message()`, `says(MSG(...))` on an op | 11 |
| A sound, a spark | `play_sfx()`, `fx_sparks()` | 11 |
| Read the database or a URL | `sql_ask()`, `sql_write()`, `http_ask()` | 10 |
| A spawn table | `loot(table = ...)` + `loot_spawn()` | 12 |
| A build ladder | `construction(start(), stage(), dismantle())` | 12 |
| Hurt or heal | `receive_damage()` / `deal_damage()` (objects), `injure()` / `mend()` (mobs) | 13 |
| Temperature | `get_temperature()`, `add_heat()`, `heat_add()` / `heat_set()` | 13 |
| Gas | `/datum/gas_mixture` handle API, `gas_sample()`, `gas_release()` | 13 |
| Power | `set_power_supply()`, `use_power_oneoff()`, `power_net_*` | 13 |
| Reagents | `/datum/reagents` (`add_reagent`, `trans_to_holder`) | 13 |
| Move a thing into a holder or slot | `move_into()`; plain moves `forceMove()` | 6, 13 |
| Talk to Rust | the domain's `*_api.dm`, `native_read()` / `native_write()`; never a raw `vg_*` in content | 14 |
| A list, pick, typecache, text, time helper | section 15 | 15 |
| A unit test | `/datum/unit_test` with `Run()`, run with `tools/focused_test.sh` | 16 |

## 3. Declaring a type

One inheriting block per type. The block is read from source by `analyze gen declare`; nothing runs it.

#### `CAPABILITIES(T)`
Need: declare a type's entries (ops, relations, timers, hooks, look, interface, stats) in one indented block.
Defined: `code/defines/engine/declare/markers.dm:30`
Example: `CAPABILITIES(/obj/machinery/media/jukebox)` then indented `interface("Jukebox", ...)` and `op("volume", ...)` lines, `code/content/machinery/jukebox.dm:35`
Replaces / bans: the `capabilities()`, `relations()`, `ownership()` table procs, `OM_FIELD`, every `DECLARE_*` macro (all Banned, section 17).
Notes: one entry per line, indented under the header. A subtype's block adds to its parent's; re-declaring the same form replaces the parent's entry.

#### `CAPABILITIES_PART(T, feature)`
Need: contribute entries to a type whose root `CAPABILITIES(T)` is in another file.
Defined: `code/defines/engine/declare/markers.dm:35`
Example: `CAPABILITIES_PART(T, feature)` after the root block; merged root first, then parts sorted by feature name.
Replaces / bans: none.
Notes: the root block is required.

#### `section(name, "doc")`
Need: group the entries of one type's block under a name.
Defined: `code/defines/engine/declare/markers.dm:66`
Example: `section(admin, "The admin actions of the Edit Player panel: rights, messages, moving, banning, muting")`, `code/content/admin/edit_player_panel.dm:42`
Replaces / bans: `BUNDLE`.
Notes: expands to nothing. Sharing entries between types is a capability or a plain proc returning entries, not a section.

#### `CAPABILITY_DEF(name, cap_id, params...)` and `CAPABILITY_TYPE(name, cap_id, type, params...)`
Need: a reusable capability (`powered()`, `cover()`, `swarming`): a body of entries, or one with its own code.
Defined: `code/defines/engine/declare/markers.dm:41`, `CAPABILITY_TYPE` at `code/defines/engine/declare/markers.dm:43`
Example: `CAPABILITY_TYPE(swarming, CAP_SWARMING, /datum/capability/swarming, key = NONE)`, `code/content/behaviours/swarming.dm:9`
Replaces / bans: `capabilities()` table proc.
Notes: shared capabilities live in `code/library/capabilities/` and `code/library/`.

#### `configure(changes, variant = null)`
Need: a subtype changes an inherited entry without redeclaring it.
Defined: `code/engine/declare/entries.dm:260`
Example: `configure(uses_power(idle = 45))`, `code/content/admin/magnetic_console_panel.dm:14`
Replaces / bans: none.
Notes: names only what changes; a null argument is inherited.

#### `STATIC_ENTRY(kind)`, `static_table_of(type)`, `static_built_of(T, kind)`
Need: entries that are read without an instance (loot tables, map resolvers, type-trait kinds, transformation rules), built the first time a type is asked for.
Defined: `code/defines/engine/declare/markers.dm:40`; `static_table_of` at `code/engine/declare/static_entries.dm:53` (the `static_tables` shared cache at `code/engine/declare/static_entries.dm:50`), `static_built_of` at `code/engine/declare/static_entries.dm:89`
Example: `STATIC_ENTRY(atom_rules)`, `code/content/atom/atom_rules.dm:14`
Replaces / bans: `DECLARE_LOOT`, `MAP_RESOLVER`, `MAP_RESOLVER_VARS`, lazily built rule caches; the `static_entries` system and its setup pass (`static_entries_build`, `static_entries_ensure`, `SSstatic_entries.tables_by_type`) are gone.
Notes: the kind's engine sets `static_kind = TRUE` (`code/engine/declare/static_entries.dm:23`) and makes what a type reads from its table's entry in `static_build()`, kept on the table. A kind read as a whole names `static_root` (transformations: `/transformation`, compiled by `xform_ensure()`); an entry of it outside the root is a declaration error. A declaration error is reported when the block compiles (first use); `static_every_block_compiles` compiles every block.

## 4. State

### Tracked vars

Tracking is automatic. A var that reactive code reads (a draw, a stat, a requirement, a hop) or that is written through `set_<v>()` gets a generated setter.
Do not declare `TRACKED(...)`; it is hard-banned outside the generated file.

#### Generated `set_<v>()` setters and `TRACKED_UNCHANGED`
Need: change a var that others react to; the write publishes only when someone reads the key.
Defined: `TRACKED_UNCHANGED` at `code/defines/engine/capabilities.dm:31`, the macro `TRACKED` at `code/defines/engine/capabilities.dm:34` (generator-only)
Example: write `X.set_severity(v)`, not `X.severity = v`. `analyze fix --apply` rewrites a raw write.
Replaces / bans: `TRACKED(T, v)` outside generated code, `OM_FIELD*`, `TRACKED_BRIDGED`, `changed()` channels.
Notes: construction (`Initialize()` writing the instance's own var) is not a change and stays raw. Null is different from 0, "" and FALSE. The build writes `TRACKED_TYPED(T, v, P)` (and `TRACKED_STATE_TYPED`, `TRACKED_CHECKED_TYPED`, beside the untyped forms in the same file) for a var with a declared kind, so the setter's argument is declared as the var is: `value as num`, `value as text`, `obj/item/value`, `list/value` (typed_fields.md decision 5); a var DM cannot declare on an argument (a path, a built-in value type, an untyped var) keeps `set_v(value)`.

#### `SETTER(T, V)`
Need: a hand-written setter with side effects.
Defined: `code/defines/engine/capabilities.dm:47`
Example: `SETTER(/datum/affliction, severity)`, `code/content/body/affliction.dm:211`
Replaces / bans: `OM_FIELD_SETTER`.
Notes: the hand-written `set_<V>` must call `tracked_changed(src, nameof(V))`.

#### `TRACKED_DATA(T, V)`
Need: a tracked field on a profile record.
Defined: `code/defines/engine/capabilities.dm:39`
Example: `TRACKED_DATA(/datum/record/appearance, hair_style)`, `code/content/mob/living/carbon/human/profile_records.dm:55`
Replaces / bans: none.
Notes: the setter publishes on the record and on the holder.

#### Field annotations (`//:` on a var's declaration line)
Need: say what DM cannot about a field: a type path (`path /datum/blob_type`), a keyed list's key and value types (`list(text = num)`, `alist(num = /obj/item)`), a union (`path|text|null`), a range or a length (`num min 0 max 10 step 1`, `text max 64`), an enum, a default, or that the field truly holds anything (`any`).
Defined: `tools/analyze/src/sem/field_annotation.rs:1` (the grammar and the table); the one generated table `field_types` at `tools/analyze/src/gens/field_types.rs:1`; checked by the `annotations` lint at `tools/analyze/src/lints/annotations.rs:1`
Example: `var/target_pressure = 101 //: num min 0 max MAX_PUMP_PRESSURE step 1 default 101 checked`, `code/tests/engine/fixtures.dm`
Replaces / bans: `SCHEMA(T, v, ...)` and `TRACKED_SCHEMA(T, v, ...)` (deleted with `/datum/schema_decl` and the per-field `__schema_v()` procs; `SCHEMA` and `TRACKED_SCHEMA` are hard-banned in `legacy_forms`). The `annotations` lint (hard, no baseline, no ALLOW) rejects a malformed annotation, one on a line that declares no field, and one that contradicts the DM declaration (`var/obj/item/x //: text`; on `var/list/x` it is a `list(...)`; on `= 0 as num` it may add a range, never null or another kind). `any` is counted: its rule has a ceiling in `[lint.annotations.ceilings]` that only falls.
Notes: the annotation is the line's comment, so a `//` comment that starts with `:` is always one (`//:text` and `//: txt` fail). Grammar: `type option*`; a type is `num`, `int`, `bool`, `text`, `msg`, `null`, `any`, `path [/base]`, `/T` (an instance), `list[(elem | key = value)]`, `alist(key = value)`, `enum(literal, ...)`, joined with `|` (`any` alone); options are `min N`, `max N`, `step N`, `default literal`, `sanitize plain|name` and `checked` (N: a number or a CONSTANT). `checked` makes the generated tracked setter `TRACKED_CHECKED(T, v)` check each write with `schema_write()`. `analyze gen field_types` compiles every annotation into `field_type_rows()` (test-only fields in `field_type_test_rows()` inside the test guard); `schemas_build()` reads it, and `schema_of()`, `schema_check()` / `schema_write()`, the var editor, the UI types and the ref lints read the schemas it builds. Design: `doc/rewrite/proposals/typed_fields.md` section 11.

#### `D.set_var_by_name(name, value)`
Need: write a variable whose name is only known at run time (view variables, SDQL, build mode, the state decoders, the map loader, a copy loop, a table of var changes).
Defined: `var_setters` at `tools/analyze/src/gens/var_setters.rs:1`
Example: `if(!what.set_var_by_name(attribute, value))`, `code/content/maps/preloader.dm:34`
Replaces / bans: `D.vars[name] = v` (and `+=`, `|=`, ...) with a computed name, rejected by the `byname_write` lint (hard; no ALLOW). A literal name (`D.vars["amount"]`) or `nameof(x)` stays a plain write; the engine's own writers (relations, ownership, stats, params) call `set_var_by_name()` too and report a refusal through `declare_report()`. The vars list is not written by name anywhere else.
Notes: `D.requires_list_by_name(name)` exposes the same non-null list rule for relation initialization and cleanup. Use a fresh list when replacing a starting spec and preserve the emptied list at teardown. The writer is generated per type with one `switch` branch per variable the type declares, each a direct assignment. A var declared with an object type takes an object of that type or null (never a type path: the path is its own `x_type` field); `var/list/x` a list or null (only a list when every other value it gets, its initializer, overrides and every store of its name, is a fresh list: then it is never null and a null write is refused, `NameFacts::refuses_null` in `tools/analyze/src/sem/field_census/by_name.rs`; test `by_name_writer_refuses_null_for_a_never_null_list`); a var declared `as num` / `as text` a number / a text or null; anything else returns FALSE (refused, nothing written), and `var_write_refused()` (`code/engine/declare/schema.dm`) logs the first refusal per type and var (`BY-NAME WRITE:` in the world log). Untyped vars take any value; a built-in var takes any value and is written as `src.vars["name"]` with a constant name (the native compiler stores only the built-ins its engine catalog proves); a static or global var (the `GLOB` globals) has a branch, a const var none. TRUE when written. `vars_write()` (view variables) calls it after the schema, stat, relation and trait branches. It is what lets `runtime/crates/type-infer` bound every by-name write (runtime/docs/typed_contracts.md section 4, change 1).

#### `D.get_var_by_name(name)`, `D.initial_var_by_name(name)`, `D.saved_var_by_name(name)`, `global_var_by_name(name)`
Need: read a variable whose name is only known at run time (view variables, SDQL, the state encoders, map resolvers, a copy loop, a name in a table).
Defined: `var_getters` at `tools/analyze/src/gens/var_getters.rs:1`
Example: `var/value = A.get_var_by_name(name)`, `code/content/maps/map_resolvers.dm:74`
Replaces / bans: `D.vars[name]`, `initial(D.vars[name])`, `issaved(D.vars[name])` and `global.vars[name]` with a computed name, and the vars list used as a value (`var/list/L = D.vars`, `D.vars.Copy()`, `D.vars.Find(k)`, `json_encode(vars)`, a local or param named `vars`), rejected by the `byname_read` lint (hard; no ALLOW, no lists). What stays: `k in D.vars` and `for(var/k in D.vars)` (the names), `D.vars["literal"]`, `D.vars[nameof(x)]` and `NAMEOF(D, vars)`.
Notes: generated beside the setters: one proc on `/datum` (`/client` included) and one global proc, each of which first returns null (FALSE for `saved_var_by_name`) for the name `"vars"`, then the host's by-name read. So a read by name never yields a vars list, and `runtime/crates/type-infer` proves it from that guard (the name past it is any text but `"vars"`) and follows each read like a field read (runtime/docs/typed_contracts.md section 7, change 2). A missing name reads what `vars[name]` read. `global_var_by_name()` reads the real globals (`GLOBAL_REAL_VAR`, `var/global/x` at the root); `GLOB` globals are `GLOB.get_var_by_name(name)`. `sem::reads` does not follow a call into the getters: a handler that reads by name is a `dynamic_read`. Cost (DreamDaemon): about 0.85-0.93 us a read against 0.39-0.55 us for an inline `D.vars[k]` (the call); a per-type `switch` was measured at up to 8 us and dropped. `map_resolver(..., reads = list(...))` (was `vars =`) names the vars a resolver reads.

#### `text2type(text)`, `path_text_exists(text)` and calls by name (the `open_call` lint)
Need: turn a text into a type path (an admin's typed path, a saved type, a config key), ask whether a path text names anything, or call a proc whose name is only known at run time.
Defined: `text2type` at `code/host/helpers/text2type.dm:7`; the lint at `tools/analyze/src/lints/open_call.rs:1`
Example: `var/type_path = text2type(type_text)`, `code/content/admin/verbs/mapping.dm:156`; a bounded built name: `call(D, "set_[name]")(value)`, `code/content/machinery/portable_turret.dm:903`
Replaces / bans: `text2path()` anywhere but `code/host/helpers/text2type.dm` (a path read from text may be a proc); `typesof()` of a text that is not a literal `"/type/proc"` / `"/type/verb"` branch; a `call()` name built with no literal beginning (`call(x, "[name]")`, `call("/proc/[name]")`). The `open_call` lint (hard; no ALLOW, no lists) rejects each.
Notes: `text2type()` returns a type path (`/datum`, `/client`, `/list` and below) or null, never a proc; `path_text_exists()` returns only whether a path (a proc branch included) exists. So every proc value is born from a proc constant (`PROC_REF()` and kin), a verb, or a literal `typesof("/x/proc")`, and `runtime/crates/type-infer` bounds a call by a proc value to the procs those name (one proc, a set of up to 32, or the procs the program names, narrowed to the receiver's class) and a call by a built name to the procs whose name begins with its literal (`"set_"`). The admin's Call Proc takes a global proc by its typed name through `admin_global_proc(name)` (the lint's `admin_proc` rule allows it only in `code/content/admin/callproc/callproc.dm`). A name the code computes goes through `call_named()` and its guard (below; runtime/docs/typed_contracts.md section 9), the admin's Call Proc, SDQL `CALL` and NTSL included.

#### `call_named()`: a call whose proc is named at run time (the guard)
Need: call a proc whose name or path the code computes (a handler held in a field, a list or a parameter: a sequence step, a timer, a callback, a pathfinding cost).
Defined: `call_named` at `code/engine/kernel/named_calls.dm:13`, `call_named_list` at `code/engine/kernel/named_calls.dm:19`, a global proc by its path `call_global_named` at `code/engine/kernel/named_calls.dm:27`, the admin's `call_named_admin` at `code/engine/kernel/named_calls.dm:38` and `call_global_admin` at `code/engine/kernel/named_calls.dm:47` (their entries ask `named_call_admin_refusal()` at `code/engine/kernel/named_calls.dm:57` first); the tables `callable_procs()` / `callable_paths()` are generated by `tools/analyze/src/gens/callable_procs.rs`
Example: `call_named(user, handler, target, params)`, `code/content/keybindings/adapters.dm:82`; `call_named_list(H, builder, builder_args)`, `code/content/mob/living/carbon/human/human_look.dm:170`
Replaces / bans: `call(x, name)(...)` with a name that is not a literal (a text, a built text with a literal beginning, `PROC_REF()`, `TYPE_PROC_REF()`, `GLOBAL_PROC_REF()`, `nameof()`): the `open_call` lint's `unguarded` rule (hard; no ALLOW, no lists; the vendored TGS DMAPI is exempt by path, its `call(dll, function)` being a library call). Its `guarded` rule counts the game's calls through the guard (unit tests, which exercise the guard, are not counted) with a shrink-only ceiling (`[lint.open_call.ceilings]`): a new one is a call by a literal instead. A name built from a literal beginning stays a plain `call(x, "set_[name]")(...)` (setters, `derive_<var>()`, `spend_<var>()`): the guard admits only names the code takes as values, and that form is already bounded by its beginning.
Notes: the guard refuses, with a logged runtime (`CRASH`, never a silent coerce), a name the code never takes as a value (`callable_procs()`: every name a proc reference or a literal `call()`/`hascall()` spells), a proc or verb path the code never writes as a value (`callable_paths()`, `typesof(/T/proc)` branches included), a receiver with no proc of that name, a named argument, and an argument that does not fit its parameter's declared object or list type (null always fits; an untyped parameter takes anything). `runtime/crates/type-infer` reads the two tables from the generated code and models each guarded call at its site with exactly that (`runtime/crates/type-infer/src/guard.rs`), so a computed name no longer reaches every parameter of every proc. An admin's Call Proc and SDQL call any proc of the receiver with no arguments; with arguments, only a proc the code takes as a value, each argument fitting its parameter. Any other call with arguments is refused, never run with its arguments dropped: the admin's feedback names the reason and `log_admin()` records it (the same refusal text as a type mismatch); NTSL calls a bound proc through `call_named_list()`. A global proc held as a value (a reaction's global handler, `rx_call_reaction()`) is called by `call_global_named(path, arguments)`: the path must be one the code writes as a value (`GLOBAL_PROC_REF()`), each argument fitting its parameter; a raw `call(path)(...)` by a value the analysis cannot bound reaches every proc, so it goes through the guard too. A proc path is told from a name by `istext()` (`ispath()` is false for a proc path). A name a datum holds as data is a proc reference too: `bolts(drop = PROC_REF(drop_bolts))`, never `"drop_bolts"`, or the guard refuses it. The tables are built on demand, one bucket of rows per lookup's key (1024 bucket part procs, so a world that looks up a few names never builds the rest); rows of a map's own types sit under that map's `USE_MAP_*` define, `world` and the procs the host declares (`/mob/proc/Login`) have none (no literal can name them), and a test-only global's initializer is declared under `#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)` so the model sees it. Cost: one global proc call, a table lookup and an `istype()` per typed argument per call (runtime/docs/typed_contracts.md section 9). Shared with: `text2type()` and the `open_call` lint (above).

#### `PROC_SLOT()` and `PLANNED_CALL()`: a proc-ref slot and its plan dispatcher (no guard)
Need: call by name, with no per-call lookup or argument check, a proc a declaration named with `PROC_REF()` (a `setup()` handler, a `per_type()` build proc).
Defined: `PROC_SLOT` at `code/defines/engine/planned_calls.dm:5`, `PLANNED_CALL` at `code/defines/engine/planned_calls.dm:10`; the proof is the `proc_slots` lint (`tools/analyze/src/lints/proc_slots.rs`), the dispatcher list `planned_dispatchers()` is generated by `tools/analyze/src/gens/callable_procs.rs`
Example: `PROC_SLOT(handler)` opening `/proc/setup()`, `code/engine/lifeforms/setup.dm:39`; `PLANNED_CALL(A, handler)()`, `code/engine/lifeforms/setup.dm:63`
Replaces / bans: `call_named()` in the plan dispatchers (the entry handlers ran through the guard, the boot's largest share of its cost); `PLANNED_CALL()` outside the plan dispatcher files (`PLANNED_HOMES` in the generator) is the `open_call` lint's `planned` rule (hard).
Notes: `PROC_SLOT(p)` on the first lines of a global proc declares its parameter `p` a proc-ref slot; the `proc_slots` lint (hard, no ALLOW) requires every call of that proc, generated `CAPABILITIES` blocks included, to give the slot a `PROC_REF()` / `TYPE_PROC_REF()` literal, null, or the calling proc's own slot, never an `arglist()`. A plan row built from such an entry then holds a name the code takes as a value, so the dispatcher calls it with `PLANNED_CALL(target, name)`, a plain `call()`: no guard, no table lookup, and not counted against the `open_call` `guarded` ceiling. `runtime/crates/type-infer` reads `planned_dispatchers()` and bounds such a call by the callable names on the receiver's class (`Guard::planned`), with its arguments as given. Never add a run-time check to make a slot provable (runtime/docs/typed_contracts.md section 9, change 9). Also: a type proc's slot (`/datum/callback/New(thingtocall, proctocall)`, `/datum/priority_queue/New(cmp)`: each type's `New()` is judged at its own `new` expressions, var initializers included); `PLANNED_CALL_GLOBAL(path)` for a global proc held in a slot; and a **slot field**, a var its slot proc assigns from the slot (`delegate = proctocall`, `sorter.cmp = cmp` through a typed local): nothing else may write it (the lint) and its generated by-name setter refuses every write, so the dispatcher that reads it (`Invoke()`, the sorts, the priority queue, the shared cache's `miss()`) calls it with no guard. Slot procs include `then()` and `adjusts_with()` (whose handler `hook_call()` calls planned; `CAP_PROC(x)` is the one way to write a capability proc's name, the lint's `cap_name` rule refusing a hand-built `"cap:"` text), `with_actor(actor, target, PROC_REF(x), list(args))` (a callback datum runs under `with_actor_callback()`), and an ask sequence's `ask_call()` steps, `on_done` and `on_stop`, and `type_list(D, TYPE_PROC_REF(T, x), post)` (a miss builds in place through `build_type_list()`, a slot dispatcher, with the shared cache's `recall()` / `keep()` halves of `miss()`, because a miss's `arglist()` would hide the slot); a capability's callback field (`on_wire(cut = PROC_REF(x))`, `sem::cap_callbacks`) may be passed to a slot as it is. A name that arrives as data (a saved handler, an admin's typed proc name) still goes through the guard: `safe_call_named()`, `call_named()`.

#### No `src` outside its owner type (the `src_entry` lint)
Need: know that every proc runs with `src` of its owner type (typed `src` field reads for the AOT lane and the type-infer solve).
Defined: `src_entry` at `tools/analyze/src/lints/src_entry.rs:1` (the judgement: `src_entry_findings` in `tools/analyze/src/sem/field_census.rs`)
Example: `call(target, PROC_REF(on_hit))(A)` is proven (a proc name); `call(target, /datum/a/proc/foo)()` is refused (`call_path`); `grant(user, granted_verb(/mob/living/carbon/human/proc/x), src)` with `user` a `/mob/living/silicon/robot` is refused (`verb_holder`)
Replaces / bans: a proc path called with an object, and a verb given to a holder that is not of its owner type (a hard lint, no baseline, no ALLOW). A global proc path is called without an object (`call(P)(...)`).
Notes: typed_fields.md section 7a, decision 6. A call or grant whose argument the analyzer cannot type is counted in the lint's note, not reported (typing those sources is stages 4 and 5). A top-level `verb_entry(/T/proc/x)` in a type's block is checked against the block's type; one inside a scope that hands it to another holder (`while_slotted()`) is not.

#### Typed field stores (the `typed_stores` lint)
Need: know that every value a typed field holds is of its declared kind (the var editor, save and load, RustyDream's typed fields).
Defined: `typed_stores` at `tools/analyze/src/lints/typed_stores.rs:1` (the judgement: `tools/analyze/src/sem/field_census.rs`)
Example: `var/obj/item/circuitboard/circuit` stored from an untyped proc return is `unproven`; `circuit = /obj/item/circuitboard` is `refused`
Replaces / bans: a new unproven or refused store into a field with a contract (a declared type, or an initializer that fixes a kind): the lint is a shrink-only ratchet over `tools/ci/typed_stores_baseline.txt`, with no ALLOW. Never add an `istype()` or other run-time check only to pass it.
Notes: fix a finding by typing the value's source: an `as` return on the proc (`proc/f() as /obj/item`, `as num`, `as text`), a typed parameter, a declared field, `var/list/T` or a `//: list(...)` / `//: alist(K = V)` annotation on the list; an `istype()` the code already makes narrows a local. A number or text field declares its kind on its line: `var/x = 0 as num`, `var/label = "" as text` (`as num|null` / `as text|null` when null is stored; never after a call initializer, which DreamMaker reads as the call's return type); `analyze sem annotate-as [--apply]` writes the clause where the initializer and every store agree, and `analyze sem annotate-kinds [--apply]` declares a field with no kind on its line (`as num|null`, `as text|null`, `//: path|null`, a union) where every store, the maps' edits included, is of known kinds. `analyze sem annotate-returns [--objects] [--apply]` writes an `as` return (`as /obj/item`, `as num`, `as text`, `as /list`) on a proc with none where the strict census proves every definition's returns, overrides included, of that one kind (`tools/analyze/src/sem/field_census/annotate_returns.rs`). A field that takes two kinds is a union annotation (`var/water_depth = 0 //: num|text`, `//: path /obj/mecha|list(path /obj/mecha)`): a store fits when it fits one alternative, a read is any of them, and a store the rule cannot type is judged by the initializer as before (the annotation adds refusals only). A type path and the object made from it are two fields (`x_type` and `x`: `var/cell_type = /obj/item/cell //: path /obj/item/cell|null` beside `var/obj/item/cell/cell`, the object an `owns_one(..., starts = nameof(cell_type))`), never one var holding both. Generated files and tests are not judged; `set_var_by_name()` is the by-name boundary. `analyze sem fields` prints the census behind it. Design: `doc/rewrite/proposals/typed_fields.md`.

#### The typed-locations sidecar (`analyze sem typed-locations`)
Need: hand the native runtime the declared types it may trust (the type-infer solve, the AOT generator): fields, globals, locals and returns whose every store the rule proves.
Defined: `typed_locations` at `tools/analyze/src/sem/field_census/typed_locations.rs:534`, the `--why` report `why_report` in the same file; the reader `Typed` at `runtime/crates/type-infer/src/typed.rs:24`
Example: `analyze sem typed-locations --with-tests --out typed-locations.tsv`, then `type-infer fluffstation.test.dmb --typed typed-locations.tsv` (seeds the solve: each row caps its location; `--typed-check` solves unseeded and only compares; `runtime/tools/type_infer_runs.sh` does both and its `today.table` is seeded); `--why why.tsv` also writes each declared location left unproven with the first site and reason that keeps it so, after a count of the reasons per class (a reason `a typed location not proven` is a cascade from another unproven location)
Replaces / bans: `declared.rs`'s source scan as a source of declared types for anything the runtime relies on (the scan stays a report).
Notes: typed_fields.md section 7b, decision 7. Only proven rows are written; every row allows null. The census runs in a strict mode to a fixed point: a read trusts only the locations the previous pass proved, a parameter is never trusted (a call by a name the program does not spell passes any value), a typed list's elements are never trusted. A field is also unproven when its by-name or tracked setter body does not prove its store, a `:` or unknown-receiver store names it, or the host writes it (`F["x"] >> v`, `&v`, `v++` into a non-number). Keys: a field by its declaring type and name, a proc by owner, name and ordinal among that owner's definitions of the name. A typed loop variable that filters (`for (var/T/x in L)`) has no row: the image stores every element before the test. Seeded, `type-infer` meets every value written to a row's location with its kind (`Model::caps`, `typed::seed`); the store check on the seeded table is the proof (0 violations, typed_fields.md 7b). It reports each row as agrees, narrows or disjoint (a disjoint row is a bug in the rule or the solve). The sidecar comes from `analyze` until the rule moves into `dmbc` (decision 8).

#### Tracked list mutators: add, include, remove, set_at, clear, insert, swap, cut (all `<verb>_<v>()`)
Need: mutate a list that reactive code reads.
Defined: `tracked_lists` at `tools/analyze/src/gens/tracked_lists.rs:1`
Example: `F.add_items("a")`, `F.remove_items("b")`, `code/tests/unit_tests/tracked_list_tests.dm:12`
Replaces / bans: raw `LAZYADD`, `.Add()`, `v[i] = x` on a tracked list (the `tracked` lint; `analyze fix` rewrites them).
Notes: each returns TRUE when the list changed. A `<v>_version` counter backs copy-on-write holders.

### Lists

#### `LAZYADD`, `LAZYSET`, `LAZYREMOVE`, `LAZYLEN`, `LAZYACCESS`, `LAZYCLEARLIST`
Need: per-instance mutable lists that stay null until used.
Defined: `code/defines/host/_lists.dm:14`, `LAZYSET` at `code/defines/host/_lists.dm:25`, `LAZYLEN` at `code/defines/host/_lists.dm:28`
Example: `LAZYADD(tracers, user)`, `code/content/admin/verbs/debug.dm:102`
Replaces / bans: `var/list/foo = list()` on an instance (`instance_list`, hard ban).
Notes: `LAZYACCESS` evaluates its arguments more than once. A constant shared table is `var/static/list`. `LAZYINITLIST` is in `code/host/helpers/_lists.dm:44`.

### Stats: numbers and flags composed from sources

#### `STAT(T, name, RULE, base =, bounds =, schema =, reapply =, units =, formula =, reads =, virtual =)`
Need: declare a number or flag that is composed from sources (holds, contributions, factor tables).
Defined: `code/defines/engine/declare/markers.dm:56`; rules and options in `code/defines/engine/declare/stats.dm:4`
Example: `STAT(/mob/living, airway, PRODUCT, bounds = list(0, 1))`, `code/content/contracts/ids/body_stats.dm:14`
Replaces / bans: `BF_*`, `factor(`, `DERIVE_ANY/ALL/MIN`, hand-kept override vars.
Notes: rules are ALL, ANY, SUM, PRODUCT, MAX, MIN, TOP, SET, MASK_AND, MASK_OR, FORMULA, SUM_PER_KEY. The effective value is a var (`L.slowdown`) written only by the stat layer.
`virtual = TRUE` has no var and is read with `stat_value()`. The `stat(...)` entry form inside `CAPABILITIES` is **Landing**.

#### `hold(E, stat, value, source, lasts =, key =, priority =, clock =)` and `release(E, stat, source, key =)`
Need: a runtime contribution to a stat from a source, and its removal.
Defined: `code/engine/stats/store.dm:108`, `release` at `code/engine/stats/store.dm:276`
Example: `hold(A, STAT_INVISIBILITY, INVISIBILITY_ABSTRACT, SRC_UNDER_FLOOR)`, `code/content/atom/concealment.dm:8`
Replaces / bans: hand-kept override vars, `EXPIRY_*` on stats.
Notes: `hold_until` (`code/engine/stats/store.dm:112`) and `hold_override` (`code/engine/stats/store.dm:116`) are the timed and overriding forms. A `SUM_PER_KEY` stat needs `key =`.

#### `hold_table(E, source, table, scale =, stacks =, part =)`
Need: place a source's whole table of stat values at once.
Defined: `code/engine/stats/tables.dm:66`
Example: tables are keyed by stat id, `alist(STAT_SLOWDOWN = 1)`; the engine applies each `factors()` entry through it at `code/engine/stats/recompute.dm:925`.
Replaces / bans: `BF_*`, `factor(`.
Notes: normally reached through `factors()` rather than called.

#### `contributes(stat_id, value, priority =, key =, reads =)` and `contributes_to(rel_var, stat_id, ...)`
Need: a static contribution of a type's own state to a stat.
Defined: `code/engine/stats/contributes.dm:118`, `contributes_to` at `code/engine/stats/contributes.dm:121`
Example: `contributes(STAT_HAS_POWER, nameof(anchored))`, `code/content/machinery/jukebox.dm:32`
Replaces / bans: hand-written stat input vars.
Notes: `immune_to(STATUS_X, when =)` (`code/engine/stats/contributes.dm:132`) is the shortcut for a status immunity.

#### `factors(table, scale =, stacks =, rel =, part =)`
Need: a source type's stat table, held on the entity its relation names.
Defined: `code/engine/stats/contributes.dm:125`
Example: `factors(PROC_REF(factor_table), scale = PROC_REF(factor_scale), rel = nameof(owner))`, `code/content/body/affliction.dm:598`
Replaces / bans: a raw `factors =` var on a converted family (`factors_converted` in `tools/ci/lint_scopes.toml`), `BF_*`, `factor(`.
Notes: `rel` is required. A `factors = alist(...)` data var on a flyweight or prototype read by that type's one entry is final data and stays.

#### `grant(holder, what, source, lasts =, bound =)` and `revoke(holder, what, source)`
Need: give or remove a capability or a verb on one holder for as long as a source holds it.
Defined: `code/engine/declare/activation.dm:151`, `revoke` at `code/engine/declare/activation.dm:286`
Example: `grant(Tar, granted_verb(/mob/living/proc/ventcrawl), Tar)`, `code/content/admin/player_effects.dm:603`
Replaces / bans: `om_grant`, `DECLARE_VERB`.
Notes: `what` is a capability id or `granted_verb(path)`.

#### `cap_activation(holder, cap_id, selector)` and `cap_activation_make(holder, cap_id, selector)`
Need: the type-level activation of a capability on one holder, to reach its state or its `/datum/cap_data`.
Defined: `code/engine/declare/activation.dm:528`, `cap_activation_make` at `code/engine/declare/activation.dm:534`
Example: `cap_activation(src, CAP_WRAPPED_SPECIES_FORM, null)` (a read), `cap_activation_make(src, CAP_WRAPPED_SPECIES_FORM, null)` (a write), `code/content/mob/living/carbon/human/species/species_shapeshift.dm:39`
Replaces / bans: a `create` flag on the lookup.
Notes: `cap_activation()` never attaches: a read (a draw, a condition, a getter) uses it and gets null while there is none. A writer that needs the record uses `cap_activation_make()`, which attaches it. A read through the making form takes in everything an attach reads, such as the holder's container ledger, so a draw would redraw on every move.

### Time as a value

Choose by shape; section 18 lists why there are several.

#### `STAMP(D, var, clock)` and `ELAPSED(D, var, clock)`
Need: record "now" in a declared var of a subtype and read how long ago.
Defined: `code/defines/engine/time_now.dm:19`
Example: `STAMP(src, last_refresh, CLOCK_WORLD)`, `code/content/admin/admin_tools.dm:57`
Replaces / bans: `EXPIRY_STAMP`, `STAMP_ELAPSED`, `STAMP_AT`, `STAMP_POINT`, `STAMPED`, `STAMP_CLEAR`, `ELAPSED_SINCE`, `BEFORE`.
Notes: read with the clock the stamp used. The var is a plain var.

#### `TIME_NOW(clock, owner)`, `CLOCK_WORLD`, `CLOCK_OWN`
Need: the one clock read; every time macro is built on it.
Defined: `code/defines/engine/time_now.dm:16`; clocks at `code/defines/engine/capabilities.dm:70`
Example: `payload["signed_at"] = TIME_NOW(CLOCK_WORLD)`, `code/content/contracts/agent_fieldwork.dm:210`
Replaces / bans: `EXPIRY_NOW`, `EXPIRY_AT`, raw `world.time` compares (the `cooldown` lint).
Notes: `CLOCK_OWN` is the owner's timer clock (slows with its domain's rate, stops in stasis).

#### `COOLDOWN_DECLARE`, `COOLDOWN_START`, `COOLDOWN_FINISHED`, `COOLDOWN_RUNNING`, `COOLDOWN_LAPSED`, `COOLDOWN_TIMELEFT`, `COOLDOWN_EXTEND`, `COOLDOWN_RESET`
Need: an end-time rate limit in a var of a subtype.
Defined: `code/defines/engine/cooldowns.dm:16`, `COOLDOWN_START` at `code/defines/engine/cooldowns.dm:22`
Example: `COOLDOWN_START(src, tgui_message_cooldown, 0.5 SECONDS)`, `code/content/admin/verbs/entity_narrate.dm:406`
Replaces / bans: `EXPIRY_DECLARE/SET/EXTEND/CLEAR/ACTIVE/EXPIRED/LEFT/ON_LAPSE`, `LEFT_UNTIL`, `STATIC_EXPIRY_DECLARE`.
Notes: `RUNNING`/`LAPSED` are the strict pair; `FINISHED` is `end < now` and `RUNNING` is `end > now`. The `_OWN` family reads the datum's own clock; use the family you started with.

#### `COOLDOWN_KEYED_DECLARE`, `COOLDOWN_KEYED_START`, `COOLDOWN_KEYED_FINISHED`
Need: cooldowns whose key is data (an ability id).
Defined: `code/defines/engine/cooldowns.dm:57`
Example: `COOLDOWN_KEYED_START(src, changeling_cooldowns, id, cooldown_time)`, `code/content/gamemodes/changeling/state/changeling.dm:97`
Replaces / bans: a var per key.
Notes: starting a key prunes lapsed keys. World clock only.

#### Cooldown and stamp fields of the `cooldowns` lazy state (`STATE_PEEK`, `STATE_SET`)
Need: a rate limit or "how long since" on a **base type**, which holds no var.
Defined: `code/library/atom/states/cooldowns_state.dm:6`
Example: `STATE_SET(src, cooldowns, next_emote, world.time + delay)` and `STATE_PEEK(src, cooldowns, next_emote) < world.time`; a stamp is `STATE_SET(M, cooldowns, last_bumped, TIME_NOW(CLOCK_WORLD, M))`
Replaces / bans: `COOLDOWN_DECLARE` on a base type (the `base_vars` lint), the `cooldown_*` and `stamp_*` table macros (deleted, banned).
Notes: a field is an end time or a start point on a clock, 0 while never set. A write of 0 frees the state. A write publishes nothing, so a draw or stat reading it needs a tracked var that also moves (Landing, section 19).

### Rare per-instance state

#### `lazy_state(feature, /datum/feature_state)` and `owns_one(nameof(v), /datum/v_state, lazy = TRUE)` with `STATE_GET`, `STATE_PEEK`, `STATE_SET`, `STATE_REF`
Need: a rare per-instance value without a var on a base type.
Defined: `STATE_SET` at `code/defines/engine/capabilities.dm:53`; the engine in `code/engine/declare/lazy_state.dm`
Example: `lazy_state(atom_misc, /datum/atom_misc_state)` at `code/domains/world_model/atom/atom.dm:799`; `STATE_SET(src, atom_misc, surface_germs, value)`
Replaces / bans: base-type vars (the `base_vars` ratchet) and the old `sparse()` slots (deleted).
Notes: the fields are the vars of a small state datum. A table-form holder (`lazy_state`) keeps it in an engine table keyed by slot and adds no var; a mob holder (`owns_one(lazy = TRUE)`) owns it in a var. A write of a default value makes nothing. A weak reference field is `ref_one(nameof(f), /type, weak = TRUE)` on the state type, read with `STATE_REF` and written with `STATE_REF_SET`.

### Per-type and shared data

#### `per_type(nameof(v), PROC_REF(build), copy_on_write = FALSE)`
Need: a lazily built read-only table shared by all instances of a type.
Defined: `code/engine/lifeforms/per_type.dm:28`
Example: `per_type(nameof(events), PROC_REF(build_events), copy_on_write = TRUE)`, `code/content/admin/orion_trail_panel.dm:89`
Replaces / bans: an `Initialize()` that built a per-type list.
Notes: with `copy_on_write = TRUE` the var becomes a tracked list and each mutator unshares first (one level deep).

#### `type_trait_of(holder, kind)`, `type_trait_own(holder, kind)`, `set_trait(holder, kind, field, value)`
Need: per-type constant data a domain owns, with a per-holder copy on write.
Defined: `code/engine/declare/type_traits.dm:91`, `type_trait_own` at `code/engine/declare/type_traits.dm:136`, `set_trait` at `code/engine/declare/type_traits.dm:153`
Example: `return type_trait_of(M, ENTRY_USES_POWER)`, `code/content/machinery/machinery_power.dm:51`
Replaces / bans: base-type data vars (the `base_vars` lint).
Notes: a new kind needs a `/datum/type_trait` subtype and `STATIC_ENTRY(kind)` (`code/engine/declare/type_traits.dm:16`).

#### `variants(nameof(var), PROC_REF(table))`
Need: collapse a family of data-only subtypes into one type plus a key-to-vars table.
Defined: `code/engine/lifeforms/variants.dm:14`
Example: `variants(nameof(variant), PROC_REF(variant_table))`, `code/content/clothing/variants/clothing_accessory_gaiter.dm:18`
Replaces / bans: `Initialize()` overrides that called `apply_variant()`.
Notes: the row is applied at preinit; a null, 0 or "" value is skipped. A subtype with its own procs stays a real subtype. Readme: `code/content/variants/README.md`.

#### `DECLARE_SHARED_CACHE(N, BUILDER, POLICY)`, `CACHED(N, key)`, `INVALIDATE_SHARED_CACHE(N)`, `SHARED_CACHE_UID(D)`
Need: a global keyed cache of built values.
Defined: `code/defines/engine/shared_cache.dm:44`, `SHARED_CACHE_UID` at `code/defines/engine/shared_cache.dm:53`, `INVALIDATE_SHARED_CACHE` at `code/defines/engine/shared_cache.dm:59`
Example: `DECLARE_SHARED_CACHE(damage_flavour_declared, GLOBAL_PROC_REF(build_damage_flavour_declared), SC_NEVER)`, `code/content/atom/damage_flavour.dm:56`
Replaces / bans: `var/static/list/..._cache`, `GLOBAL_LIST_*(...cache...)` (the `cache` lint, ceiling 0; typecaches are exempt by name).
Notes: keys are text, a type path or a `SHARED_CACHE_UID`; never a number or a ref. Returned lists are shared: copy before writing. Policies: `SC_NEVER`, `SC_ON_NOTICE(path)`, `SC_EXPLICIT`. A table built on first use is an `SC_NEVER` cache (the static tables, the type traits per entry, the transformation table): the analyzer takes an `SC_NEVER` builder as a boot root (`tools/analyze/src/sem/globals.rs`), so what it fills reads like a registry filled at boot.

#### `derives(nameof(target), PROC_REF(x), from =)` and `starts_as(STATE)`
Need: keep a var equal to a pure function of other tracked vars; computed at init, recomputed when a `from` var is written.
Defined: `code/engine/lifeforms/derives.dm:23`, `starts_as` at `code/engine/lifeforms/derives.dm:20`
Example: `derives(nameof(default_material), PROC_REF(forced_material))`, `code/content/clothing/accessories/hands.dm:148`
Replaces / bans: an `Initialize()` that computed the value.
Notes: `x(target)` must be pure. With no `from` it is computed once at init.

#### `profile(nameof(v), /datum/record/T, fields =)`
Need: a per-instance record of data fields (a profile, a preferences block).
Defined: `code/engine/declare/profiles.dm:21`
Example: `profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_pred" = TRUE))`, `code/content/items/devices/denecrotizer.dm:43`
Replaces / bans: var-by-var copy procs.
Notes: a record holds data only; its procs are the `TRACKED_DATA` setters.

#### `pref_allows(owner, actor, mechanic, role =)` / `pref_allowed()`
Need: ask whether a character's consent preferences (vore, resizing, soulcatcher, capture, ...) allow another character's act.
Defined: `code/content/vore/prefs/pref_allows.dm:12`
Example: `pref_allowed(prey, pred, PREF_DEVOUR)`, `code/content/vore/eating/vore_procs.dm`
Replaces / bans: every raw `vore_prefs.<consent var>` read, `can_*`/`consents` booleans and the `VORE_CONSENT_*` acceptance channels.
Notes: returns null to allow or `PREF_REFUSAL` (never says which rule refused); `pref_allowed()` is the boolean. Two-way mechanics also check the actor's own setting with roles swapped. Mechanic ids are `PREF_*` (`code/defines/content/pref_rules.dm`), declared in `code/content/vore/prefs/pref_mechanics.dm`. Read and write a setting with `pref_setting()`, `pref_set()`, `pref_toggle()` (`code/content/vore/prefs/pref_store.dm:25`); the one stored copy is the `/datum/record/vore_prefs` record. Rules (`code/content/vore/prefs/pref_rule_eval.dm`, `pref_rule_store.dm`): each mechanic has a setting and an ordered list of data rows (a verdict and 1-4 ANDed, optionally negated conditions from the fixed `PRC_*` menu); the first matching rule decides, `PREF_RULES_GLOBAL` rules first, else the setting. Edit with `pref_rule_add()`, `pref_rule_replace()`, `pref_rule_remove()`, `pref_rule_move()`; every row is validated by `pref_rule_clean()` and capped (`PREF_MAX_RULES`, `PREF_MAX_GLOBAL_RULES`, `PREF_MAX_CONDITIONS`). The panel is `/datum/preference_editor/vore_rules` (`code/content/client/preferences/editors/vore_rules.dm`, `VoreRulesEditor.tsx`): dropdown-built rules, rules as sentences (`pref_rule_sentence()`), and a tester (`pref_allows(..., explain = list)`). Allow and block lists are `pref_name_add()` / `pref_name_remove()` (`pref_names.dm`, the "on my list" condition). A setting or verdict of Ask on a mechanic a player starts on purpose asks the owner once (`pref_ask.dm`, a `/datum/prompt/yes_no` request); a yes is a 60 s grant for that player and mechanic, and Ask counts as No for an accidental mechanic (`pref_can_ask()`). A record field is written by name with `record_write(R, field, value)` (`code/engine/declare/profiles.dm:118`); `record_export`/`record_import` are gone.

## 5. Init and construction

The `Initialize()` chain is `/atom`, `/atom/movable`, `/obj`, `/turf` and `/datum/controller/global_vars` (`init_roots`, `tools/ci/lint_scopes.toml:210`; adding one is a design change).
A type's own init code is declared, not overridden. An `Initialize()` override that remains sets per-instance state only and carries
`// ALLOW(init/INSTANCE_STATE|CTOR_ARGS|FRAMEWORK): <reason>`. There is no `preinit()` for atoms, no `LateInitialize()`, no `INITIALIZE_HINT_LATELOAD`.

#### `preset(nameof(v), PROC_REF(gen), from =, when =, overrides =, default =)`
Need: a value computed from the instance's own place or params, set before its init code reads it.
Defined: `code/engine/lifeforms/preset.dm:20`
Example: `preset(nameof(start_x), PROC_REF(start_at_x))`, `code/content/overmap/spacetravel.dm:11`
Replaces / bans: assignments before `..()`.
Notes: the generator reads, never writes. A map-edited or param-given value suppresses the preset. A claim on a resource stays a `setup()` effect.

#### `param(nameof(v), schema, default =, required =, pos =, apply =, keep =, overrides =, early =)` and `make(type, at =, name = value...)`
Need: named, typed constructor arguments set before init.
Defined: `code/engine/lifeforms/params.dm:52`
Example: `param(nameof(overmind), pos = 1)`, `code/content/blob2/blobs/base_blob.dm:28`; `make(/mob/observer/dead, at = M, from_body = M, admin_ghosted = TRUE)`, `code/content/admin/verbs/debug.dm:331`
Replaces / bans: positional constructor arguments and `Initialize(mapload, arg)` overrides.
Notes: `apply = PROC_REF(x)` runs a setter after the capabilities; `early = TRUE` runs it in phase 0, only for a setter the chain reads. An object that needs a body takes it as a param.

#### `setup(PROC_REF(x), with_params =, mapload =, early =)`
Need: the type's own init code that used to follow (or, with `early`, precede) `..()`.
Defined: `code/engine/lifeforms/setup.dm:38`
Example: `setup(PROC_REF(link_magnets))`, `code/content/admin/magnetic_console_panel.dm:13`
Replaces / bans: the part of an `Initialize()` override after `..()`; `early = TRUE` replaces the part before it.
Notes: `mapload = TRUE` gives `x(mapload)` and its return is the init hint (use it for `INITIALIZE_HINT_QDEL`). `early` cannot combine with `with_params` or `mapload`.

#### `keeps_if(PROC_REF(cond), warn =, instead =)`
Need: discard an atom whose init finds a condition false.
Defined: `code/engine/lifeforms/keeps_if.dm:26`
Example: `keeps_if(PROC_REF(off_space))`, `code/content/effects/dark_growth.dm:100`
Replaces / bans: `return INITIALIZE_HINT_QDEL` in an `Initialize()` override.
Notes: the condition reads and never writes. `instead =` runs once, when the instance is discarded.

#### `after_init(delay, then(...))`
Need: work after init has completed, after the map load, or after a delay from init.
Defined: `code/engine/actions/after_init.dm:28`
Example: `after_init(0, then(PROC_REF(join_frequency)))`, `code/content/assembly/signaler.dm:30`
Replaces / bans: `LateInitialize()` and `INITIALIZE_HINT_LATELOAD` (gone).
Notes: the delay is deciseconds, `nameof(var)` or a `PROC_REF`. A bare `new` of a plain datum that declares it is refused; use `make()`. Handler `x(datum/act/timer/A)`.

#### `on_holder_init(datum/act/eval/A)`
Need: capability setup once the holder exists.
Defined: `code/engine/declare/scopes.dm:148`
Example: `/datum/capability/swarming/on_holder_init(datum/act/eval/A)` with `holder_hooks = HOLDER_HOOK_INIT`, `code/content/behaviours/swarming.dm:11`
Replaces / bans: an `Initialize()` override for capability setup.
Notes: order is `on_holder_preinit`, relation init, then `on_holder_init` (`code/engine/declare/relations.dm:185`).

#### Capability runtime state: `capability_runtime(holder)`, `cap_has`, `cap_set`
Need: per-holder runtime bits and data of capabilities.
Defined: `code/engine/declare/capability_tables.dm:7`, `cap_set` at `code/library/capabilities/capabilities.dm:26`
Example: `LAZYSET(capability_runtime(O).data, /datum/material_assembly, assembly)`, `code/content/materials/engineering/material_state.dm:162`
Replaces / bans: none.
Notes: the record sits in a global list keyed by `SHARED_CACHE_UID`. `cap_set` re-derives every output of the holder (Landing: only the outputs that read the bit).

## 6. References, ownership and lifetime

Every datum another datum points at is **owned**, **borrowed** or a **token**. Never store a bare datum reference in a var, list or global that is not a declared relation
(the `stored_refs` and `untyped` lints).

#### `ref_one(var, type, ...)` and `ref_many(...)`
Need: a non-owning link to another entity; cleared when the target dies; the target keeps a reverse index.
Defined: `code/engine/declare/entries.dm:144`, `ref_many` at `code/engine/declare/entries.dm:153`
Example: `ref_one(nameof(paper), /obj/item/paper/admin)`, `code/content/admin/admin.dm:997`
Replaces / bans: the `OWN`/`REL` macros and the `relations()` table proc.
Notes: options `on_other_deleted`, `on_unlink`, `by`, `key`, `starts`, `weak`, `unindexed`. Write with the `rel_*` verbs.

#### `owns_one(var, type, starts =, on_destroy =, ...)` and `owns_many(..., count =)`
Need: an owned child, disposed of by a declared policy when the holder dies; `starts =` builds the initial occupant.
Defined: `code/engine/declare/entries.dm:175`, `owns_many` at `code/engine/declare/entries.dm:192`
Example: `owns_many(nameof(beakers), starts = PROC_REF(make_beakers), on_destroy = ON_DESTROY_CONTAINED)`, `code/content/admin/dartgun_panel.dm:10`
Replaces / bans: `OWN` macros, `ownership()`, ad-hoc `New()` child creation.
Notes: policies `ON_DESTROY_DELETE`, `SPILL`, `PRIVATE_COPY`, `HAND_OVER`, `CONTAINED` (`code/defines/engine/declare/declare.dm:61`). `copy_on_write = TRUE` makes a prototype copy (`code/content/hydroponics/grown.dm:26`). `lazy = TRUE` is the lazy owned state, next entry.

#### `owns_one(var, /datum/state, lazy = TRUE)` with the generated `x_of(holder)`: lazy owned state
Need: rarely used state on a type (a burn, a charge, a special voice). It lives in the vars of a small state datum the holder owns, made on the first write, so an instance that never uses it pays a null var and nothing else.
Defined: `owns_one(..., lazy = TRUE)` at `code/engine/declare/entries.dm:175`; `lazy_state_make()` at `code/engine/declare/lazy_state.dm:21`; the `TRACKED_STATE` setter at `code/defines/engine/capabilities.dm:43`; `x_of()` is generated into `code/engine/_generated/declare.dm` by `lazy_accessors` in `tools/analyze/src/gens/declare.rs`
Example: `owns_one(nameof(burn), /datum/lazy_burn, lazy = TRUE)`, `code/tests/unit_tests/lazy_state_tests.dm:14`
Replaces / bans: `sparse()` slots, `stamps()` / `cooldowns()` tables used as storage, ad-hoc lazy assoc-list stores (being converted by lane `engine/storage-contract`; the old forms are banned in the commit that converts the last caller).
Notes: declare the var (`var/datum/burn_state/burn`) and the entry; the state type is `/datum/<var>_state` (the generator refuses another name), no `starts`, no `copy_on_write`. A read is `STATE_GET(A, burn, fuel)` (`code/defines/engine/capabilities.dm:47`): the field, or the state type's own default (`/datum/burn_state::fuel`) while no state exists; `A` is a var or a path. It allocates nothing. A write is `burn_of(A).set_fuel(5)`: `burn_of()` makes the datum on its first call, owned by the holder (`rel_set`), so it dies with the holder and needs no collection; a write back to the default frees nothing. `burn_clear(A)` ends the feature and deletes the datum. Both are generated global procs, so no proc is added to the holder's type. The state datum's vars are tracked like any other var: a write publishes the var on the state and the holder's `burn` key (`lazy_state_changed()`), so a draw, stat or `on_change()` that reads `A.burn?.fuel` follows it. A write while the holder is being deleted returns a state that belongs to nobody (freed when the caller lets go) and keeps nothing. `GLOB.lazy_states_made` counts the datums made.

#### `links(a_end, b_end, ...)`
Need: a paired relation whose two ends are kept in step.
Defined: `code/engine/declare/entries.dm:219`
Example: `links(/obj/structure/redgate::target, /obj/structure/redgate::target)`, `code/content/awaymissions/redgate.dm:587`
Replaces / bans: the `REL` pair macros.
Notes: `analyze gen declare` rewrites the call to `entry_link()`; calling `links()` directly crashes. A `sparse = TRUE` pair keeps its ends in the holders' records and is written with `LINK_END`.

#### `slot(slot_id, accepts =, capacity =, exposure =, at =, on_destroy =, starts =, fits =, replace =, quantity =)`
Need: a declared place for contained objects, backed by the containment ledger.
Defined: `code/engine/declare/entries.dm:233`
Example: `slot(SLOT_HIDDEN_UPLINK, accepts = /obj/item/uplink/hidden, capacity = 1, on_destroy = ON_DESTROY_DELETE, starts = /obj/item/uplink/hidden)`, `code/content/items/devices/uplink.dm:240`
Replaces / bans: hand-rolled `contents` handling.
Notes: slot changes publish `slot_inserted` / `slot_removed` (`code/engine/refs/containment/notices.dm:2`).

#### `cell_grid(w =, h =, slot =, holds =, opens =)`
Need: a holder players put things into and take them out of: a grid of cells, each thing a rectangle at a placement, refused where it does not fit, shown in a window (HUD when carried, over the holder in the world otherwise).
Defined: `code/library/containers/cell_grid.dm:28`; design `doc/rewrite/proposals/cell_inventory.md`
Example: `cell_grid(w = nameof(/obj/item/storage::grid_w), h = nameof(/obj/item/storage::grid_h), slot = CONTAINER_SLOT_STORAGE, opens = FALSE)` on `/obj/item/storage`; `cell_grid(w = 1, h = 2, holds = nameof(held_container))` on the hot plate; a right click on any holder toggles its window.
Replaces / bans: the storage capacity model (`max_storage_space`, `storage_slots`, the storage-cost slot capacity and the volume-bar HUD).
Notes: placements live on the thing (`movable_misc` lazy state `grid_cell`, `grid_holder`); occupancy is derived, never stored. Verbs: `cell_grid_place()`, `cell_grid_turn()`, `cell_grid_show()`, `cell_grid_close()`, `cell_grid_refresh()`; footprints `cell_footprint()` (`item_rules(footprint =)` overrides w_class).

#### `rel_set`, `rel_add`, `rel_remove`, `rel_clear`, `rel_take`, `rel_move`
Need: the one write verb set for declared relations; each dispatches on the declared kind (ref, owned, weak, shared).
Defined: `code/engine/declare/relations.dm:404`, `rel_add` at `code/engine/declare/relations.dm:434`
Example: `rel_set(src, nameof(focused_obj), req_thing)`, `code/content/admin/access_viewer.dm:81`
Replaces / bans: `own_set` accessors.
Notes: a raw write to a declared relation var skips the reverse index and the teardown. Many holders onto one target (a pipeline taking its pipes) is `rel_set_many(holders, var_name, target)` (`code/engine/refs/views.dm:314`): what one `rel_set()` per holder leaves, with the partner list's membership read once, one append and one announcement of the partner var.

#### `slot_of(D)`, `handle_of(D)` and `handle_get(h)`: slots and numeric handles
Need: name a datum by a whole number (a table key) or hold a weak handle to it in a var, list, timer or payload.
Defined: `code/engine/refs/slots.dm:63`, `handle_of` at `code/engine/refs/slots.dm:208`, `handle_get` at `code/engine/refs/slots.dm:220`
Example: `slot_of(holder)` in `code/engine/refs/ownership.dm` (the owner stamp); `handle_of(value)` in `capture_value()`, `code/engine/time/handles.dm`.
Replaces / bans: `own_key()`, `own_locate()`, `OWN_KEY()` and `own_key_text` (hard-banned).
Notes: a slot is made on first use and freed with the datum (phase 5), so a table keyed by it is an alist. `slot_datum(slot)` turns it back into the datum. A handle is `slot + 2^19 * generation`, one number under 2^24; a freed slot's generation moves on, and a slot retires after generation 31, so an old handle never names a reused slot. A turf's or client's handle is text. Read paths use `SLOT_KNOWN(D)`, which never makes a slot. `ref_token`/`resolve_token` (the text form) are deleted and banned; `handle_get()` also takes the text of a handle number (a href). A table keyed by a handle is an alist (`ALAZYSET`, `ALAZYACCESS`).

#### `engine_forget(D)`
Need: an engine table or queue that holds a datum by reference, or keyed by its slot, drops it when the datum dies.
Defined: `code/engine/refs/forget.dm:13`
Example: the three forgets it runs today, `code/engine/refs/forget.dm`.
Replaces / bans: a forget call added to `destroy_transaction()` by hand.
Notes: runs in the teardown phase, before the slot is released, so `slot_of(D)` is still valid. Every removal in it is idempotent. Add a table's removal to this proc and nowhere else.

#### `slot_leak_report()`
Need: log, by type, every datum something names that was dropped without `qdel()`.
Defined: `code/engine/refs/slots.dm:276`
Example: the call in `world.Reboot()`, `code/engine/kernel/entry.dm`; the test `slots_leak_reported`.
Replaces / bans: the garbage queue's hard-delete as the way to find a stray reference (production never hard-deletes).
Notes: the slot table holds the datums it names, so a dropped one stays in memory until the round ends; `slot_leaks()` lists them. It is one pass on request, never a timer.

#### `ref_one(..., weak = TRUE)` weak relations
Need: a stored weak link that publishes nothing and indexes nothing.
Defined: `code/engine/refs/weak.dm:1`
Example: `ref_one(nameof(holder), /atom, weak = TRUE)`, `code/content/entopics/entopics.dm:66`
Replaces / bans: a plain strong var holding a datum (`stored_refs`).
Notes: the var holds a handle; the generated `v()` reads the datum or null. `on_unlink`, `on_other_deleted` and `by =` are refused with it.

#### `qdel(D, force)` and `on_destroy(force)`
Need: delete with consequences declared, not written in `Destroy()`.
Defined: `qdel` at `code/world/systems/garbage.dm:403`, `on_destroy` at `code/engine/state/lifecycle_hooks.dm:15`
Example: `observe(target_datum, /datum/notice/qdeleting, src, then(PROC_REF(handle_tagged_del)))`, `code/content/admin/tag.dm:13`
Replaces / bans: a `Destroy()` override and `del()` (lint-banned); `QDEL_NULL` and `QDEL_LIST*` are in `code/defines/engine/qdel.dm:62`.
Notes: the destroy transaction (`code/library/lifecycle/transaction.dm:25`) runs fixed phases: guard, unbind, contents, links (`on_destroy`, owned values, relations), teardown of timers and hooks, effects, the core `Destroy()`.
`lifecycle_keep(force)` refuses an unforced qdel. The GC queue is `SYSTEM_DEF(garbage)` (`code/world/systems/garbage.dm:24`).

#### `/datum/notice/borrow_ended` (the borrower hears its target was deleted)
Need: react when a datum you borrow through a relation is deleted, before you are cleared or deleted with it.
Defined: `code/engine/change/lifecycle_notices.dm:14`
Example: `on_notice(/datum/notice/borrow_ended, then(PROC_REF(borrow_ended)))`, `code/engine/parts/run.dm:516` (the waiting op runs its `on_interrupt()`, K8).
Replaces / bans: nothing; `on_unlink = PROC_REF(x)` on the relation still runs for every unlink, this one is only the target's deletion.
Notes: published from relation teardown (phase 4 of the target's destroy transaction) after the borrower's var was cleared; the payload is the borrower's var name (`relation`) and the deleted target's type (`other_type`), never the target. A handler must not touch the target.

#### `/datum/pooled`, `take(type)`, `release()`
Need: recycled transient objects whose vars reset to initial values automatically.
Defined: `code/engine/state/pool.dm:51`, `take` at `code/engine/state/pool.dm:133`, `release` at `code/engine/state/pool.dm:59`
Example: `var/datum/act/eval/E = take(/datum/act/eval)`, `code/library/machine/popup_cover.dm:38`
Replaces / bans: `POOL_DECLARE`.
Notes: never `new` a pooled type; a pooled object refuses an unforced `qdel`; poisoning is on in test builds.

#### `move_into(holder, slot_id, item, actor, ledger_slot, force, log, key, amount)`
Need: the one transfer verb: checks both sides, releases, adopts into a declared owned var or ledger slot, records.
Defined: `code/engine/declare/transfer.dm:51`
Example: `move_into(holster, nameof(holster.holstered), primary)`, `code/content/antagonist/outsider/raider.dm:258`
Replaces / bans: raw `loc` / `contents` writes for owned slots (the `containment` lint).
Notes: a refusal changes nothing and logs `MOVE_INTO: ...`. `force` skips checks but not bookkeeping. To adopt without moving, use `rel_set` / `rel_add`.

## 7. Time: delays, repeats, long work

Effects never sleep. No `spawn`, gameplay `sleep`, `INVOKE_ASYNC`, `do_after`, `addtimer`, `stoplag`. Waiting is a timer, a job, or a `wait()` part on an op.

#### `after(owner, delay, handler, key =, clock = CLOCK_OWN, with =, keeps_dead =)`
Need: a one-shot delayed call owned by a datum.
Defined: `code/engine/time/after.dm:140`
Example: `after(shadekin, 10 SECONDS, TYPE_PROC_REF(/mob, death))`, `code/content/admin/player_effects.dm:203`
Replaces / bans: `om_after`, `addtimer`, `spawn` / `sleep` in effects.
Notes: the same `key` on the same owner replaces the pending timer; never store the returned id, use a key. Helpers: `cancel_after` (`code/engine/time/after.dm:73`), `after_pending` (`code/engine/time/after.dm:85`), `after_left`, `after_unique`, `after_if_alive`.
`CLOCK_OWN` pauses with stasis, `CLOCK_WORLD` is real time. Datum arguments in `with =` are captured as tokens; a gone argument arrives as null and the call is dropped and logged unless `keeps_dead = TRUE`.

#### `every(interval, then(...), when =, members =, phase =, lane =)`
Need: declared periodic work, gated by a condition.
Defined: `code/engine/actions/every.dm:16`
Example: `every(2 SECONDS, then(PROC_REF(mode_step)), when = nameof(mode_running))`, `code/content/admin/game_mode_panel.dm:133`
Replaces / bans: `DECLARE_PERIODIC_WHILE`, `DECLARE_REPEAT`, `PERIODIC_*`, `START_PROCESSING`, the `process()` model.
Notes: `when` takes a var name, a `PROC_REF`, or `all_of()` / `any_of()` / `not()`. It takes parts only and runs on the holder's clock as an activation's timer, the handler `x(datum/act/timer/A)`.
A system's kernel work item is a different engine with its own name: `. += work_every(1 MINUTE, PROC_REF(kick_step), when_proc = PROC_REF(work_ready), lane = LANE_BACKGROUND)` in `reactions()`
(`code/engine/actions/reactions.dm:183`, example `code/content/client/inactivity_service.dm:13`): the handler is a proc-ref slot run as `x(dt)` (or `x(member, dt)` with `members =`),
ordered by `phase`, `after` and `lane`, capped by `budget`, and may return `STEP_YIELD`. The other reaction forms of a system's `reactions()` are `reaction_on_change(reads, PROC_REF(x))`,
`reaction_on_notice(/datum/notice/x, PROC_REF(x))`, `before_op()`, `after_op()` and `on_cross()` (all proc-ref slots); `on_change()` and `on_notice()` are the CAPABILITIES entry forms and take parts only.

#### `wait(t, keeps =, repeats =, after_step =)` and `then(handler, checks =, early =)` (op parts)
Need: an op's timed delay, and the effect that runs when it ends.
Defined: `wait` at `code/engine/parts/part.dm:396`, `then` at `code/engine/actions/hooks.dm:83`
Example: `op("link_scanner", tool(TOOL_MULTITOOL), label("Link"), wait(0), then(PROC_REF(multitool_link)))`, `code/content/machinery/adv_med.dm:283`
Replaces / bans: `do_after`, `sleep` in effects; the task engine (gone).
Notes: `then` is also the handler wrapper in `every`, `after_init`, `on_notice` and `on_change`. `wait_until(until =)` is the unbounded form.

#### `job(owner, step, budget = 10, then =)`
Need: long work that must yield the tick, in chunks.
Defined: `code/engine/kernel/jobs.dm:32`
Example: `job(src, TYPE_PROC_REF(/datum/map_load, run_step), 20, TYPE_PROC_REF(/datum/map_load, finished))`, `code/content/maps/map_load.dm:115`
Replaces / bans: `stoplag`, `INVOKE_ASYNC`.
Notes: the step is `x(datum/act/timer/A)` and returns `JOB_MORE` or `JOB_DONE`.

#### Scheduler record and the deadline wheel (engine, not written by content)
Need: know what `after` / `every` sit on.
Defined: `/datum/scheduler_record` at `code/engine/time/records.dm:14`; wheel at `code/engine/time/deadlines.dm:13`
Example: not called by content.
Replaces / bans: `om_rec`, `om_sched`, `om_live_sched` (renamed `sched_rec`, `home_scheduler`, `live_scheduler`).
Notes: one wheel deadline per owner; timers are rows in the owner's record. A wheel entry names the record by its handle (`handle_of`), so a torn-down owner's entries resolve to nothing and hold no record. Keyed timers (`after(key =)`) are `rec.timer_keys`, a lazy field of the same record. The `att*` lists are null until the first behaviour attaches. A latent collapse carries the thing's own-clock timers on its entry (`timers_export()`) and the materialized thing re-arms them (`timers_import()`); a world-clock keyed timer blocks the collapse. Per-entity-frame sequences (mob Life) are `code/engine/kernel/sequence.dm`.

## 8. Events, input and reactions

#### Input: `click_on()`, `double_click_on()`, `drag_onto()`, `drag_over()`, `hover()`, `tooltip()`
Need: react to mouse input. One path: only `code/engine/kernel/entry.dm` overrides BYOND's `Click`, `DblClick`, `MouseDrop` and the other mouse procs; it reads `usr` once and builds a typed `/datum/input_event`.
Defined: `code/engine/lifeforms/input.dm:27`; `input_submit` at `code/engine/kernel/inbox.dm:631`; `input_resolving` at `code/engine/kernel/inbox.dm:637`
Example: `click_on(PROC_REF(dir_clicked))`, `code/content/admin/verbs/buildmode.dm:72`; `drag_onto(PROC_REF(rig_dragged))`, `code/content/clothing/spacesuits/rig/rig.dm:119`
Replaces / bans: any native mouse-proc override (`mouse_override`, hard ban, generated code included).
Notes: handler `x(datum/act/input/A)` with `A.actor`, `A.over`, `A.entered`, `A.params`. `input_resolving()` names the `/datum/input_event` whose resolve() is running now (null from a timer, an AI or server code; an input resolved inside another puts the outer one back): code that must redo "what the player just did" later keeps that event and hands it to `input_submit()` again, which re-runs every requirement (the Ask replay, `code/content/vore/prefs/pref_ask.dm`). `INPUT_FALLTHROUGH` (`code/defines/engine/declare/lifeforms.dm:105`) sends the input on to default handling. A subtype re-declaring the form replaces the parent's entry; override the parent's handler and call `..()` to extend. A plain click on a type that declares its own `double_click_on()` (not its `click_on()` handler again) is held for `INPUT_DOUBLE_CLICK_WINDOW` and dropped when the DblClick on it is taken by that entry, so a double click never does the single click's work too; any other click resolves at once. A real client sends one double click as Click, DblClick, Click: the trailing Click on such a type is dropped as the double click's own (`SSinput.take_double_tail()`). `double_click_on(PROC_REF(x), via = PROC_REF(y))` makes a stand-in (a HUD inventory slot, a cell grid piece) whose `y(mob/actor)` names the atom it stands for: its click is held only when that atom tells a double click apart, and `x` forwards the double click to it.

#### `ACTION(name, fields..., FIXED, notice =)` and `ACT_ATTEMPT(E, token, args)`, `act_done(A)`, `act_cancel(A)`
Need: a typed world event that others may refuse, take over or modify.
Defined: `ACTION` at `code/defines/engine/declare/markers.dm:54`, `ACT_ATTEMPT` at `code/defines/engine/declare/actions.dm:10`, `act_done` at `code/engine/actions/act.dm:229`
Example: `var/datum/act/attack_self/use = ACT_ATTEMPT(src, attack_self, user)` then `if(ACT_REFUSED_BY(use)) return TRUE` then `act_done(use)`, `code/content/click/item_attack.dm:33`
Replaces / bans: `intercept()`, `OM_EMIT`, `DAMAGE_REACTION`, `om_hook`, `TOPIC_ACTION`.
Notes: `ACT_ATTEMPT` returns an act, `ACT_PASS` (nothing hooked) or a refusal. `ACTION(name, FIXED, notice = /datum/notice/x)` is an event nothing can refuse (`code/library/input/input_notices.dm:5`).

#### `extend(/datum/act/x, needs(...) | instead(...) | adjusts_with(...))`
Need: refuse, take over or modify another type's action or op from your own block.
Defined: `extend` at `code/engine/declare/entries.dm:250`, `instead` at `code/engine/actions/hooks.dm:66`, `adjusts_with` at `code/engine/actions/hooks.dm:72`
Example: `extend(/datum/act/hit, instead(then(PROC_REF(mousetrap_thrown_trigger))))`, `code/content/assembly/mousetrap.dm:70`
Replaces / bans: `intercept()` and `acceptance()` (banned outside the engine).
Notes: an `instead()` with no `then` takes nothing. `adjusts_with(PROC_REF(x))` modifies the act in flight: `x(A)` writes its fields (the constant `adjusts(field, by =, scale =)` form had no content caller and is gone).

#### `on_notice(/datum/notice/x, then(...))` and `observe(source, trigger, listener, parts...)`
Need: react after an event, on the type (`on_notice`) or on one source (`observe`).
Defined: `on_notice` at `code/engine/actions/hooks.dm:102`, `observe` at `code/engine/actions/hooks.dm:165`, `observe_notices` at `code/engine/actions/hooks.dm:211`, `observe_reaction` at `code/engine/change/delivery.dm:90`
Example: `on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))`, `code/content/artifice/telecube.dm:221`
Replaces / bans: `om_hook`.
Notes: `on_op("key", ...)` is sugar for an op-done notice. A reaction trigger (`reaction_on_change(keys, PROC_REF(h))`, `before_op()`, `on_cross()`) observed with a handler is `observe_reaction(source, trigger, listener, PROC_REF(h))` / `unobserve_reaction()`: `observe()` takes only notice and act types. `observe_notices(source, listener, list(/datum/notice/a = then(...), ...))` follows several notices of one source through one grant (one activation, ended by `unobserve()` of any of them): for a listener that always takes and drops the same notices together, such as a light following its holder (`code/content/lighting/overlay_lighting.dm`).

#### `PUBLISH(E, token, args)`
Need: publish a past-tense fact that cannot be refused.
Defined: `code/defines/engine/declare/actions.dm:28`
Example: a notice type is declared with `ACTION(... FIXED, notice = ...)`; publishers call `PUBLISH`.
Replaces / bans: `OM_EMIT`. master's `NOTICE()` is an unrelated log macro (section 11).
Notes: pure fact; do not use it to ask permission.

#### `on_change(cond, ENTER|EXIT|ANY, then(...), at_most =, when =)`
Need: react to a state key or condition changing, batched per drain.
Defined: `code/engine/actions/change.dm:34`
Example: `on_change(nameof(density), ANY, then(PROC_REF(reset_path_repeat)))`, `code/content/admin/magnetic_console_panel.dm:16`
Replaces / bans: `om_changed`, `changed()` channels, `power_change()`-style overrides.
Notes: runs once per drain however many reads changed. A hop path like `nameof(terminal.charge)` watches the relation var and the far var.

#### `PUBLISH_CHANGE(E, key)`
Need: publish a key that is not one var (a tracked setter publishes its own key).
Defined: `code/defines/library/reactions.dm:92`
Example: `PUBLISH_CHANGE(M, MOB_KEY_STATUS)`, `code/content/atom/buckling.dm:90`
Replaces / bans: `state_changed` and the `CHANGE_EXPLICIT/RELATED/RELATION_ADDED/RELATION_REMOVED` channels outside the engine.
Notes: demand-gated by `READERS(E, key)`; an unread key costs one lookup. Engine entry points: `tracked_changed` (`code/engine/change/state.dm:100`), `state_changed` (`code/engine/change/refresh.dm:70`).

## 9. Ops, requirements and prompts

#### `op(key, parts...)`, `needs(...)`, `asks(...)`, `ui_act(...)`
Need: a player, AI or admin choice, with refusals, prompts, waits and effects.
Defined: `op` at `code/engine/parts/part.dm:85`, `needs` at `code/engine/parts/part.dm:380`, `asks` at `code/engine/parts/part.dm:445`, `ui_act` at `code/engine/parts/part.dm:227`
Example: `op("req_all", ui_act("req_all", arg("set_id", num())), then(PROC_REF(ui_act_req_all)))`, `code/content/admin/access_viewer.dm:11`
Replaces / bans: interactions, `DECLARE_INTERACTIONS`, the task engine, `om_ask`, the `/datum/req` flyweights, the `REQ_*` macros.
Notes: a window button is `op(key, ui_act(key, arg(...)), needs(...), asks(...), then(...))`, the action name stays the old string so TSX does not change.

#### `req(...)` and the native `req_*` parts
Need: a refusal. A requirement returns null to allow or a reason; never a boolean, never side effects.
Defined: `code/engine/parts/cond.dm:222`; `req_answer` at `code/engine/parts/answers.dm:20`; `req_empty_hand` at `code/library/requirements/actor_state.dm:6`, `req_access` at `code/library/requirements/actor_state.dm:30`
Example: `extend(/datum/act/equip, needs(req_arm_clearance()))`, `code/content/clothing/gloves/arm_guards.dm:10`
Replaces / bans: `/datum/req`, `requirement_composer()`, the `REQ_*` predicate macros.
Notes: a new requirement is a native `/datum/entry/part/req` in `code/library/requirements/`. A refusal that depends on what an `asks()` step was answered is `req_answer(PROC_REF(x), step = "name")`. The design is `doc/rewrite/proposals/admission.md`.

#### `all_of(...)`, `any_of(...)`, `not(cond, because =)`
Need: compose conditions and requirements into a tree.
Defined: `all_of` at `code/engine/parts/cond.dm:813`, `any_of` at `code/engine/parts/cond.dm:704`, `not` at `code/engine/parts/cond.dm:595`
Example: `every(PROC_REF(magnet_delay), then(PROC_REF(magnet_move_step)), when = all_of(nameof(path_moving), not(nameof(path_stopped))))`, `code/content/admin/magnetic_console_panel.dm:18`
Replaces / bans: `cond_not`, `cond_all`, `cond_any`, `none_of`.
Notes: take a var name, a stat id, a `PROC_REF` or a requirement.

#### `asks(/datum/prompt/kind, fields =, step =, optional =, default =)`
Need: ask a player a typed question inside an op; the handler reads `A.step_value("k")`.
Defined: `code/engine/parts/part.dm:445`; prompt kinds in `code/library/prompts/kinds.dm:14`
Example: `op("edit_memory", ui_act("edit_memory"), asks(/datum/prompt/text, fields = list("question" = "Write new memory"), step = "a2"), then(PROC_REF(ui_act_edit_memory)))`, `code/content/admin/edit_memory_panel.dm:29`
Replaces / bans: `rerun_ask`, `act_ask`, `cast_ask`, raw `input()` / `alert()` for players.
Notes: a cancel that must still proceed is `optional = TRUE, default = v`. Kinds: choice, text, number, yes_no, color, checklist, bitfield, colormatrix, file.

#### `open_request(owner, type, handler, fields...)`, `open_request_valid(owner, type, handler, valid, fields...)` and `request_answer(actor, value, outcome =)`
Need: anything that waits for an answer (a prompt outside an op, an I/O request, a client query), with timeout, cancel and one outcome enum.
Defined: `code/defines/engine/kernel.dm:123`, `open_request_valid` at `code/defines/engine/kernel.dm:125`; `request_new` at `code/engine/kernel/requests.dm:184`, `request_set_by_name` at `code/engine/kernel/requests.dm:199`, `request_open` at `code/engine/kernel/requests.dm:219`, `request_answer` at `code/engine/kernel/requests.dm:457`
Example: `open_request(src, /datum/prompt/choice/admin_restart_replay, PROC_REF(restart_replay_answered), answerer = user.mob, ...)`, `code/content/admin/admin.dm:137`
Replaces / bans: `prompt_flow`, `flow_ask`, `client_ask`, `om_ask`.
Notes: handler `x(datum/act/request/A)`; outcome `REQ_ANSWERED`, `REQ_CANCELLED`, `REQ_TIMED_OUT`. Each field is a named argument of the request type's generated `request_set()` (`tools/analyze/src/gens/request_fields.rs`, `code/engine/_generated/request_fields.dm`: one parameter per field typed as its field is (`turf/goal`, `body as text|null`), each written by its own plain store, a relation through `rel_set()`), so each argument reaches only its own field and the typed-fields census proves the store from the parameter's type; `valid` (a PROC_REF asked when the answer arrives) is `open_request_valid()`'s own argument, never a field. A builder with a field list made at run time (an `asks()` step, an ask sequence) calls `request_open(request_new(owner, type)?.request_set_by_name(fields), handler)`: the by-name boundary, each field written through `set_var_by_name()` (a value outside the field's type refused and reported through `declare_report()`) or `rel_set()`; never `request_set(arglist(fields))`, whose package would reach every parameter. `request_open()` no longer writes fields by name (runtime/docs/typed_contracts.md section 8).

#### `ask_sequence`: `start_ask_sequence`, `question_step`, `ask_child`, `ask_steps`
Need: ask a series of prompts for a tool that is not an op, with a done callback.
Defined: `code/defines/engine/prompts.dm:5`; `ask_child` at `code/content/prompts/sequence.dm:181`, `ask_steps` at `code/content/prompts/sequence.dm:262`, `ask_call` at `code/content/prompts/sequence.dm:94`
Example: `start_ask_sequence(/datum/ask_sequence/pin_value, user, null, list(question_step("type_name", /datum/prompt/choice, ...), ask_call(PROC_REF(value_ask))), PROC_REF(value_entered))`, `code/content/prompts/sequence.dm:4`
Replaces / bans: `flow_ask`, `rerun_ask`, `verb_ask`, `client_ask`, `cast_ask`.
Notes: a step proc is written `ask_call(PROC_REF(x))` (a proc-ref slot; a bare proc reference in `steps` is not a step) and returns `ASK_STOP`, `ASK_WAIT` or `ASK_FINISH`; `on_done` and `on_stop` are proc-ref slots of `ask_sequence_begin()`, `ask_steps()` and `ask_admin()`. An admin verb uses `ask_steps`; an admin tool uses `ask_admin` (section 11).

## 10. Systems, kernel and I/O

#### `SYSTEM_DEF(x)` and `/datum/system`
Need: world-level state and periodic work; one global `SSx` per system. This is the only home for a new world-level mechanism.
Defined: `SYSTEM_DEF` at `code/defines/engine/kernel_timing.dm:52`; `/datum/system` at `code/world/kernel/system.dm:5`
Example: `SYSTEM_DEF(proximity)` with `periodic_runlevels`, `init_stage` and `VAR_PRIVATE/list/cells`, `code/world/systems/proximity.dm:30`
Replaces / bans: `SUBSYSTEM_DEF`, `fire()`, `SS_*` flags, `Recover()`, `world_service`, the Master Controller.
Notes: `needs` is the boot DAG; `phase` is `KERNEL_PHASE_K/S/N/U/D/P/R/G` (`code/defines/engine/kernel.dm:71`, default P); a periodic item is `work_every()` in `reactions()` with a `lane` (`code/defines/engine/scheduler.dm:5`); `roles` limits `join()`.
A system's `preinit()` runs from `New()`. Other folders call only the system's `api.dm` (the `system_boundary` lint). A system that walks a list saves its cursor and returns `STEP_YIELD` when `KERNEL_OVER_BUDGET`. The loop is `code/world/kernel/loop.dm`.

#### `safe_call(proc_ref, args...)`
Need: call something that can fail by design and get a `/datum/result`.
Defined: `code/engine/kernel/safe.dm:21`
Example: `var/datum/result/result = safe_call(PROC_REF(replay))`, `code/content/admin/news.dm:34`
Replaces / bans: raw `try` / `catch` outside the kernel (`silent_catch`).
Notes: the failure is not logged; the caller decides what it means.

#### `sql_ask(owner, query, params, PROC_REF(next), context...)` and `sql_answer_rows(result, error, what)`
Need: a database read whose answer the caller carries on from.
Defined: `code/engine/io/db.dm:73`, `sql_answer_rows` at `code/engine/io/db.dm:81`
Example: `sql_ask(src, "SELECT id FROM erro_player WHERE ckey = :ckey", list("ckey" = ckey), PROC_REF(ban_record_player_checked), bantype, ...)`, `code/content/admin/db_ban/functions.dm:47`
Replaces / bans: `prompt_flow`, `flow_select`, `flow_sql`, `flow_http_get`.
Notes: the callback is `on_done(result, error, context...)` on `owner`; a datum in the context is held weakly. `:name` placeholders only (SQL is parameterised); tables go through `format_table_name()`.

#### `sql_write(query, params)` and `http_ask(owner, url, PROC_REF(next), context...)`
Need: a write nobody reads back; an HTTP GET whose response the caller continues from.
Defined: `sql_write` at `code/engine/io/db.dm:63`, `http_ask` at `code/engine/io/db.dm:89`
Example: `sql_write("UPDATE [format_table_name("erro_player")] AS p ...")`, `code/content/admin/admin_ranks.dm:462`
Replaces / bans: `flow_sql` (no reader), `flow_http_get`.
Notes: the `http_ask` callback gets a `/datum/http_response`, or null on failure.

#### `/datum/io/sql` typed request and `db_query_now`
Need: a typed database read (declared row type); a blocking query only where BYOND itself waits.
Defined: usage header `code/engine/io/db.dm:3`; `db_query_now` at `code/engine/io/db.dm:116`
Example: `open_request(src, /datum/io/sql/permission_outer_admin_exists, PROC_REF(permission_outer_sql_ended), answerer = user, query = permission_query, ckey = .)`, `code/content/admin/permissionedit.dm:170`
Replaces / bans: positional rows.
Notes: `db_query_now` is allowed only for `world/IsBanned`, the boot schema check, boot-only loads and the shutdown flush; no `ALLOW` is accepted.

## 11. Presentation, UI, messages, logs

#### `draw(datum/look/look)` with `look.state`, `look.overlay`, `look.glow`, `look.watch`
Need: describe how an atom looks as a function of tracked state; a tracked write redraws it.
Defined: `/datum/look` at `code/engine/present/appearance_builder.dm:7`, `state` at `code/engine/present/appearance_builder.dm:93`, `overlay` at `code/engine/present/appearance_builder.dm:105`, `watch` at `code/engine/present/appearance_builder.dm:245`
Example: `/obj/effect/blob/draw(datum/look/look)` then `..()` then `look.state("[appearance_state()]")`, `code/content/blob/blob.dm:37`
Replaces / bans: `update_icon(`, `update_icons(`, the `APPEARANCE_*` look forms, raw `add_overlay()` and `overlays +=`.
Notes: a shared overlay set builder can finish its fresh immutable image list with `key_look_images(images)` and a draw can append it with `look.shared_overlays(images)`. Dynamic layers use `look.overlay()`. The builder is reused and keyed, so an identical result churns no overlays. `look_overlay_image(...)` (`code/engine/present/appearance_builder.dm:489`) builds an overlay with plane, colour or flags; `look_cached_image` (`code/engine/present/appearance_builder.dm:918`) is the appearance cache. Cache appearances, not raw `/icon`. Draws never sleep and never write.

#### `interface("Window", title =, rights =, state =, forwards =)`
Need: declare the tgui window a type opens.
Defined: `code/engine/parts/part.dm:1021`
Example: `interface("AccessViewer", title = "Access Viewer", rights = R_DEBUG)`, `code/content/admin/access_viewer.dm:10`
Replaces / bans: `DECLARE_UI`, `DECLARE_UI_STATE`, `UI_ACT_FORWARD`, `UI_ACT`, `UI_DATA`, `UI_SUBACT` (all banned); `ui_window(mob/user)` (`code/library/sys/ui.dm:53`) survives only for `preinitialized = TRUE` hosts.
Notes: `interface("Foo")` maps to `tgui/packages/tgui/interfaces/<Name>.tsx` or `<Name>/index.tsx` (`tgui/packages/tgui/routes.tsx:51`). `tgui/packages/tgui/interfaces/generated/` is build output; never edit it.

For data that advances without DM writes, use `interface("Window", autoupdate = TRUE)` for ordinary monitors. A live instrument may call `ui.set_autoupdate(TRUE, fast = TRUE)` in `ui_opening(mob/user, datum/tgui/ui)`. The two shared passes run every 0.9 and 0.2 game seconds respectively. A window subscribes to only one pass and leaves it on close. See `code/content/shuttles/shuttle_console.dm`.

#### `ui_data(datum/act/eval/A)`
Need: return the window's data (`A.actor` is the viewer, `A.holder` the holder).
Defined: `code/engine/present/outputs.dm:154`
Example: `/datum/access_viewer/ui_data(datum/act/eval/A)`, `code/content/admin/access_viewer.dm:69`
Replaces / bans: `UI_DATA`, `UI_DATA_REPLACE`.
Notes: merged over the capabilities' data under `data["caps"]`. Do not query the database inside it; load with `sql_ask` and show "loading". For data read through another datum or a dynamic callback, override `ui_watch_data(datum/tgui/ui)`, chain `..()` and call `ui.watch_data(source, list(keys...))`. The existing status watch tears the observers down on transfer or close and phase R coalesces pushes. See `code/library/ui/tgui/ui_status.dm` and the airlock wire record in `code/content/machinery/doors/airlock.dm`.

#### `verb_entry(path, login =, when =, hidden =, name =, desc =, on =)` and `granted_verb(path)`
Need: declare a verb a type or capability has; grant one at run time.
Defined: `code/engine/present/verbs.dm:25`
Example: `verb_entry(/mob/living/proc/ventcrawl)`, `code/content/mob/living/carbon/alien/alien_damage.dm:5`; `grant(Tar, granted_verb(...), Tar)` (section 4)
Replaces / bans: `DECLARE_VERB`, `DECLARE_VERB_IF`, `DECLARE_VERB_HIDE`.
Notes: the verb store is the only writer of a verbs list. A gameplay ability is an op, not a verb.

#### `ADMIN_VERB(name, rights, "Name", "desc", category, args...)`, `ask_steps`, `ask_admin`
Need: define an admin verb and ask the admin a chain of questions; ask from an admin tool.
Defined: `ADMIN_VERB` at `code/defines/host/admin_verb.dm:39`, `ask_admin` at `code/content/admin/view_variables/pickers.dm:506`
Example: `ADMIN_VERB(change_weather, R_DEBUG|R_EVENT, "Change Weather", "Changes the current weather.", ADMIN_CATEGORY_DEBUG_EVENTS)`, `code/content/admin/verbs/debug.dm:666`
Replaces / bans: `verb_ask`, `rerun_ask`, `client_ask`, `flow_ask`, `DECLARE_VERB`.
Notes: reuse a picker with `asked.ask_child(/datum/ask_sequence/picker/vv_pick, ...)` (`code/content/prompts/sequence.dm:181`). A verb's tab is a `VERB_CAT_*` define.

#### `to_chat(target, html, type =)`, `visible_message(...)`, `says(MSG(x))` and `begins(MSG(x))`
Need: tell a player something; broadcast a sight or sound message; op feedback text.
Defined: `to_chat` at `code/library/ui/tgchat/to_chat.dm:67`, `visible_message` at `code/domains/world_model/atom/atom.dm:446`, `says` at `code/engine/parts/part.dm:820`
Example: `Tar.visible_message(span_danger("[target()] bursts into flames!"))`, `code/content/admin/player_effects.dm:164`
Replaces / bans: none.
Notes: op feedback is `says(MSG(...))`; world-visible text is `visible_message`; everything else is `to_chat`. Wrap text in `span_*` (`code/defines/host/span.dm:73`). `to_chat` is guarded by `OP_PURE_GUARD`.

#### `play_sfx(atom, SFX_ID, ...)` and `plays(SFX_X, at_start =)`
Need: play a named sound set; the op-part form.
Defined: `play_sfx` at `code/domains/damage/sound_sets.dm:42`, `plays` at `code/engine/parts/part.dm:854`
Example: `play_sfx(src, SFX_ARCADE_ORI_FAIL, ignore_walls = FALSE)`, `code/content/admin/orion_trail_panel.dm:26`
Replaces / bans: raw `playsound(...)` with a literal file.
Notes: an unknown id is a `CRASH`. Use `playsound(T, get_sfx(SFX_X), ...)` only when one shared file must play for everyone.

#### `fx_sparks(atom/where, amount = 3, cardinals = TRUE)`
Need: spark effect.
Defined: `code/content/effects/effect_system.dm:102`
Example: `fx_sparks(src, 3)`, `code/content/anomalies/anomaly.dm:27`
Replaces / bans: hand-rolled spark systems.
Notes: capped by `FX_SPARKS_MAX_LIVE`; returns with no turf.

#### Logging: `log_game`, `log_admin`, `log_attack`, `log_sql`, `WARNING(MSG)`, `NOTICE(MSG)`
Need: write to the right log.
Defined: `WARNING` at `code/host/helpers/logging/_logging.dm:8`, `NOTICE` at `code/host/helpers/logging/_logging.dm:25`, `log_game` at `code/host/helpers/logging/game.dm:2`, `log_admin` at `code/library/helpers/logging/admin.dm:7`
Example: `log_game("AI [holder ? "[holder] ([holder.type])" : "(no holder)"]: [text]")`, `code/domains/ai/brain/actions.dm:16`
Replaces / bans: none.
Notes: use the category helper when one exists, `WARNING()` for a broken invariant (it counts toward the boot gate, so a `WARNING` before the first test fails a focused run). AI tracing: `GLOB.ai_trace_all` or a brain's `traced` var and `/datum/ai_brain/proc/trace(text)`. Never remove existing tracing; add thorough logging for behaviour that is hard to observe.

#### `METRICS_EVENT(kind, category, signature, ckey, message, payload)` and `/datum/metrics_source`
Need: record a framework event, or sample a gauge every 10 s for the admin viewer.
Defined: `code/defines/engine/metrics.dm:39`; `/datum/metrics_source` at `code/content/metrics/metrics_sources.dm:7`
Example: `METRICS_EVENT(METRICS_EVENT_ADMIN_VERB, category, "[src.type]", user.ckey, name, null)`, `code/content/admin/admin.dm:1288`
Replaces / bans: metrics SQL written elsewhere.
Notes: to measure something new add a `/datum/metrics_source` with `collect()`; events come from single framework points only.

## 12. Content declarations

#### `loot(table =, count =, chance =, ...)`, `loot_spawn(path, loc, ...)`, `loot_search(table =, wake_chance =)`, `loot_decl_for(path)`
Need: a spawn table; roll it; a searchable pile.
Defined: `loot` at `code/library/loot/loot_entries.dm:37`, `loot_search` at `code/library/loot/loot_entries.dm:68`, `loot_decl_for` at `code/content/loot/loot.dm:122`, `loot_spawn` at `code/content/loot/loot.dm:280`
Example: `loot(table = list(/obj/item/clothing/head/cueball), chance = 30)`, `code/content/effects/landmarks.dm:126`; `configure(loot_search(table = /loot/mecha/odd_gygax))`, `code/content/structures/loot_pile.dm:21`
Replaces / bans: `DECLARE_LOOT` and the `LOOT_*` rows. Do not hand-roll spawn code.
Notes: a pure table is an abstract `/loot/...` type with its own `CAPABILITIES` block. Both are static entries built on first use; a declaration is checked then for a roll that comes round to itself (`self_roll`). Row constructors: `loot_set`, `loot_sub`, `loot_stack`, `loot_types`.

#### `map_resolver(GLOBAL_PROC_REF(x), reads = list(...))`
Need: a load-time map atom is resolved by a global proc.
Defined: `code/library/maps/map_resolver_entry.dm:24`; `map_resolver_proc` at `code/content/maps/map_resolvers.dm:15`, `map_resolver_info_of` at `code/content/maps/map_resolvers.dm:5`
Example: `map_resolver(GLOBAL_PROC_REF(resolve_instantboom), reads = list("devastation", "flash", "heavyboom", "lightboom"))`, `code/content/effects/explosion.dm:66`
Replaces / bans: `MAP_RESOLVER`, `MAP_RESOLVER_VARS`.
Notes: a static entry; a subtype writes `configure(map_resolver(reads = ...))`. `reads` names the vars the resolver reads with `MAP_VAR` (it was `vars`; renamed because a `vars` value is banned by `byname_read`).

#### `construction(start(...), stage(...), dismantle(...))`
Need: a build / dismantle ladder as declared stages.
Defined: `code/engine/declare/graph.dm:249`
Example: `construction(start(STAGE_FIREDOOR_ASSEMBLY_FRAME), stage(STAGE_FIREDOOR_ASSEMBLY_WIRED, stack(/obj/item/stack/cable_coil, 1), wait(4 SECONDS), then(...)), dismantle(...))`, `code/content/machinery/doors/firedoor_assembly.dm:46`
Replaces / bans: hand-written `attackby` ladders.
Notes: `req_built(stage)` and `req_graph_at` are in `code/engine/parts/graph_ops.dm`. Add refusals with `extend("construction.dismantle", needs(...))`.

#### Icons: `*.png` + `*.dmi.toml`
Need: add or change an icon.
Defined: `tools/icon_repack/repack.py:1`
Example: edit the PNGs and `icons/<name>.dmi.toml`; the build repacks into `icons/gen/`.
Replaces / bans: hand-editing `icons/gen/`.
Notes: dirty-checked, 4 workers (`ICON_WORKERS`). Runtime DMI reads resolve to `icons/gen/`.

#### Changelog stub
Need: one YAML stub per user-visible PR.
Defined: `html/changelogs/example.yml:1`
Example: `html/changelogs/<author>-<branch>.yml` with `author`, `delete-after: true` and `changes: - rscadd: "..."`.
Replaces / bans: none.
Notes: `tools/ci/check_changelogs.sh` hashes `example.yml`; do not edit it.

## 13. Simulation domains

### Damage and health

#### `receive_damage(datum/damage_packet/packet)` and `deal_damage(kind, amount, armor_flag, source, ...)`
Need: deliver typed damage to any atom through one hookable path.
Defined: `receive_damage` at `code/domains/damage/damage_packet.dm:6`, `deal_damage` at `code/domains/damage/damage_packet.dm:114`
Example: `deal_damage(DAMAGE_THERMAL, joules / BURN_ENERGY_PER_INTEGRITY, FIRE, flags = DAMAGE_PACKET_SILENT)`, `code/content/behaviours/burning.dm:148`
Replaces / bans: `apply_damage`, `adjustBruteLoss` and `adjustFireLoss` (gone).
Notes: runs the `/datum/act/hit*` hooks, then `damage_sink()`; override `damage_sink()`, not this proc. A hand-built packet must be `release()`d. Variants: `receive_split`, `receive_explosion`, `receive_emp`, `receive_shock`.

#### `take_damage(damage_amount, damage_type, damage_flag, ...)`
Need: integrity damage on an atom with `uses_integrity`, skipping the hit hooks.
Defined: `code/domains/damage/atom_defense.dm:9`
Example: `take_damage(rand(100, 120) / brute_resist)`, `code/content/blob/blob.dm:26`
Replaces / bans: the old `health` / `maxhealth` model.
Notes: crashes without `uses_integrity`. Use `deal_damage` for damage from a source; `take_damage` only for integrity-internal ticks such as fire or decay.

#### `injure(kind, amount, zone, source, ...)` and `mend(tag, amount, target)`
Need: harm and heal a living mob. Every `/mob/living` has a `/datum/body`; there are no health pools.
Defined: `injure` at `code/domains/body/injury.dm:62`, `mend` at `code/domains/body/injury.dm:251`
Example: `Tar.injure(INJURY_BLUNT, organ_damage, our_organ, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)`, `code/content/admin/player_effects.dm:491`
Replaces / bans: health pools, `apply_damage`, `adjust*Loss`.
Notes: kinds `INJURY_*` and flags `INJURE_*` are in `code/defines/content/body.dm:34`, treatment tags `TREAT_*` at `code/defines/content/body.dm:79`. Numeric body stats are `STAT`s on `/mob/living` read as vars (`L.slowdown`). See `doc/body_architecture.md`.

### Heat

#### `get_temperature()` and `add_heat(joules)`
Need: read an atom's temperature (K); add or remove joules on it.
Defined: `code/domains/heat/heat.dm:28`, `add_heat` at `code/domains/heat/heat.dm:50`
Example: `add_heat(input_energy - useful_energy)`, `code/content/materials/engineering/material_equipment.dm:96`
Replaces / bans: `add_thermal_energy`.
Notes: a mob reads `body_temperature()` (`code/domains/heat/heat_mobs.dm:22`). `add_heat` creates the heat body on first divergence.

#### `heat_add(thing, joules, source)`, `heat_move(from, to, joules, source)`, `heat_set(thing, kelvin, source)`
Need: the booked network API; a reservoir may be a gas mixture, a turf, an atom, `HEAT_SPACE` or a store.
Defined: `code/domains/heat/heat_net.dm:74`, `heat_move` at `code/domains/heat/heat_net.dm:64`, `heat_set` at `code/domains/heat/heat_net.dm:105`
Example: `heat_add(air, joules, HEAT_SOURCE_FIRE)`, `code/content/behaviours/burning.dm:190`
Replaces / bans: any direct write of a mixture's temperature (there is none).
Notes: always pass a `HEAT_SOURCE_*` so the joules are booked. `heat_set` is an authority write (map load, admin, spawn) and the only way to set a mixture's temperature. Mob wrappers: `set_bodytemperature`, `adjust_bodytemperature` (`code/domains/heat/heat_mobs.dm:28`). Persistent flows are `heat_pump` / `heat_link` / `heat_engine` entries (`code/domains/heat/heat_entries.dm:1`).

### Atmospherics and gas

Gas math runs in the Rust arena. `/datum/gas_mixture` is an opaque handle; every call crosses the FFI, so cache reads in hot loops.

#### `/datum/gas_mixture` handle API
Need: read and write gas.
Defined: `code/domains/atmos/gasmixtures/gas_mixture.dm:163`
Example: `return_temperature()`, `return_volume()`, `total_moles()`, `get_moles(id)`, `get_gases()` (one call), `adjust_gas`, `set_moles`, `merge`, `remove`; write temperature with `heat_set(mix, K)`.
Replaces / bans: the DM `gases` assoc list and share / archive math (deleted).
Notes: `return_temperature` at `code/domains/atmos/gasmixtures/gas_mixture.dm:198`, `get_gases` at `code/domains/atmos/gasmixtures/gas_mixture.dm:182`. There is no `set_temperature()` on a mixture.
Gas ids are integers on the wire (`GAS_IDX`, `GAS_ID_*`, `code/defines/content/atmospherics_linda/atmos_gasses.dm:37`).

#### `gas_sample(air)` and `read_gas_mixtures(list)`
Need: the per-frame read cache; one call returns pressure, temperature, volume, heat capacity and every gas.
Defined: `code/domains/atmos/gas.dm:61`
Example: `var/datum/gas_sample/S = gas_sample(environment)`, `code/content/machinery/air_alarm.dm:463`
Replaces / bans: several getter calls per mixture in a loop.
Notes: a snapshot; it does not follow the mixture. Use `S.partial_pressure(id)`.

#### `return_air()`, `assume_air()`, `remove_air()`
Need: get or modify the air at an atom.
Defined: `code/domains/world_model/atom/atom.dm:95`; turf versions at `code/domains/atmos/environmental/linda_turf_tile.dm:159`
Example: `heat_add(loc.return_air(), released_joules, HEAT_SOURCE_REACTION)`, `code/domains/heat/heat_net.dm:30`
Replaces / bans: ZAS / XGM. `xgm_compat.dm` and `tg_infra_compat.dm` are stable compatibility API, not temporary shims.
Notes: DM reads the view pinned at the last `SSair` step plus its own writes; DM writes become ordered commands applied at the next frame (`code/domains/atmos/README.md`).

#### `gas_release(source, into, target_kpa, rate)`, `gas_dump`, `gas_fill`, `gas_touched(air)`
Need: add or move gas safely with the target woken and the pipenet revised.
Defined: `code/domains/atmos/gas.dm:22`
Example: `gas_release(air_contents, holding || loc, release_pressure, release_flow_rate)`, header example at `code/domains/atmos/gas.dm:17`
Replaces / bans: hand-rolled `remove` + `merge` loops.
Notes: after editing a mixture in place call `gas_touched`. `atmos_batch_transfer(list)` (`code/domains/atmos/native_air_api.dm:13`) applies many transfers in one call.

#### `sensed(id =, reading =, bands | bands_from | limits_from =, changed =, air =, strict =, hysteresis =, source =)`
Need: hear a Rust-owned value move to another band, and only that.
Defined: `code/domains/verdigris/sense.dm:18`
Example: `sensed(id = "heat", reading = CH_GAS_TEMPERATURE, bands = list(ARTIFACT_HEAT_BREAK), hysteresis = 50, changed = PROC_REF(heat_band_changed))`, `code/content/xenoarcheaology/artifacts/artifact.dm:27`; handler `x(band, was)`.
Replaces / bans: `gas_level`, `watched(A, WATCH_GAS, ...)`, `COND_BANDS` (all banned). A cell picked as the code goes (a mob's air and its neighbours') is `sense_gas(owner, PROC_REF(x), mixture, CH_GAS_*, levels)` (`code/domains/verdigris/sense.dm`), held with `owns_many` and `qdel`ed to stop.
Notes: `source = SENSE_SOURCE_CHARGE` senses a SMES's stored charge (`code/content/power/smes.dm:98`), the default is a gas channel. `id` names the declaration on the holder (a holder may sense several airs or readings). `limits_from` answers list(levels, stricts) for limits that differ per level or that a player edits (the air alarm: `code/content/machinery/air_alarm.dm:339`). Rust keeps one `ThresholdSet` per (cell, channel) (`verdigris/ffi/src/sense.rs`); DM queues add/remove/forget and sends one `vg_sense_commit` per frame. Each add carries the band DM read, so a change between the read and the arming is still reported. `sensed_relevel(holder, changed)` re-registers after a limit is edited; `sensed_band(holder, changed)` reads the band now.

#### Gas reactions: `/transformation/gas/...`
Need: declare a gas reaction.
Defined: `code/domains/atmos/gasmixtures/reactions.dm:17`
Example: `takes = list(gas(/datum/gas/water_vapor, MOLES_GAS_VISIBLE)), holds = temperature_in(null, WATER_VAPOR_CONDENSATION_POINT)`, `code/domains/atmos/gasmixtures/reactions.dm:34`
Replaces / bans: `datum/gas_reaction`, `init_reqs`, `init_gas_reactions`, `priority_group`.
Notes: `air.react(holder)` walks the rules in declaration order; DM decides stoichiometry and rate, `gas_react(...)` (`code/domains/heat/heat_net.dm:127`) lets Rust settle the heat. The driver is `SYSTEM_DEF(air)` (`code/domains/atmos/ssair.dm:1`, phase N).

### Power, reagents, materials, life, AI

#### `set_power_supply(watts)`, `add_avail(watts)`, `use_power_oneoff`, `power_net_*`
Need: producers book supply; consumers draw; machines bind to the Rust cable network.
Defined: `code/domains/power/supply.dm:21`, `add_avail` at `code/domains/power/supply.dm:13`, `use_power_oneoff` at `code/domains/world_model/machinery.dm:235`, `code/domains/power/power_net_api.dm:5`
Example: `set_power_supply(amount)` writes `native_write(src, NATIVE_PRODUCER_SUPPLY, amount)`, `code/domains/power/supply.dm:26`
Replaces / bans: DM-side powernet math; `use_power(` (deprecated).
Notes: `set_power_supply` is persistent and a repeat is free; `add_avail` is for the next step only. Declare consumption with the `powered(channel)` capability (`code/domains/power/powered.dm:1`). `apc.charge_now()` pulls the exact charge from Rust.

#### `/datum/reagents` holder API
Need: add, remove and move chemicals.
Defined: `add_reagent` at `code/domains/world_model/reagents/holder.dm:154`, `remove_reagent` at `code/domains/world_model/reagents/holder.dm:233`, `trans_to_holder` at `code/domains/world_model/reagents/holder.dm:338`
Example: `beaker.reagents.add_reagent(br.reagent_id, amt_to_actually_dispense)`, `code/content/machinery/biogenerator.dm:185`
Replaces / bans: `chemical_reactions*`, `required_reagents`, `distilling_temp_range` (reaction tables).
Notes: reactions are `/transformation/...` rules (compiled the first time one is asked for; every rule: `xform_all_rules()`, never `GLOB.xform_rules`) settled by `handle_reactions()` (`code/domains/world_model/reagents/holder.dm:142`). Transfers go through `trans_to_holder`; `begin_batch()` / `end_batch()` defer reaction checks across multi-step edits. Never write the shared empty `reagent_list`.

#### Material science
Need: engineered materials that change assembly behaviour.
Defined: `code/content/materials/engineering/material_service.dm:1`
Example: `material_service_event(MATERIAL_EVENT_WORK, rated > 0 ? input_energy / rated : 0)`, `code/content/materials/engineering/material_equipment.dm:61`
Replaces / bans: none.
Notes: `material_service_of(O)` is null until the object is admitted to continuous exposure. See `doc/material_engineering_implementation.md`.

#### Mob life: `life_steps()` and `/datum/sequence/life`
Need: a mob's Life as a kernel sequence of declared steps.
Defined: `code/domains/life/life_steps.dm:22`
Example: `. += seq_step(PROC_REF(life_light), after = list(LIFE_INPUT), ...)`, `code/domains/life/life_steps.dm:28`
Replaces / bans: a monolithic `/mob/living/Life()`.
Notes: per-subtype work goes in `life_type_pre` / `life_type_post`. Each step has a `_due()` proc that must be overridden with it. `seq_step()`'s `handler`, `should_run =` and `rewake =` are proc-ref slots (`PROC_REF()` literals only, the `proc_slots` lint); a fixed rewake is `rewake_in =` (deciseconds). A datum that adds steps to a mob's table (a trait state, `seq_extra_add()`) overrides `/datum/proc/seq_steps(datum/sequence/seq)` (`code/engine/kernel/sequence.dm`), returning null for a sequence it does not serve. The steps run through a switch `analyze gen` writes (`code/engine/_generated/life_dispatch.dm`).

#### AI: `/datum/ai_brain` public API
Need: external code steers a mob's AI.
Defined: `code/domains/ai/brain/public_api.dm:1`
Example: `ai_brain.go_wake()`, `code/content/mob/living/simple_mob/subtypes/animal/alien_animals/catslug/catslug.dm:142`
Replaces / bans: `/datum/ai_holder`.
Notes: behaviours are flyweights (`get_behavior(type)`); per-mob state lives on the brain's `behavior_state_of(type)`. Pack, factions and standings are separate files under `code/domains/ai/`.

### Expeditions, flights, movement

#### `SSexpedition` and `SSflight`
Need: generate, materialize and release expedition sites; own vessels, destinations and flight plans.
Defined: `code/content/expedition/expedition_controller.dm:81`, `code/content/flight_operations/flight_controller.dm:4`
Example: `SSflight.register_vessel(ship)`, `SSflight.create_plan(vessel, destination)`, `code/content/flight_operations/api.dm:7`
Replaces / bans: `GLOB.expedition_service` and `GLOB.flight_service` (gone).
Notes: expedition sequence `plot_for_vessel`, `generate_site`, `materialize_site`, `release_site` (`code/content/expedition/api.dm:98`). Z-levels come from `load_new_z` (`code/content/maps/map_template.dm:136`) and are recycled inside `release_site`.

#### `place_turfs(types, areas, things)` and `place_turfs_async(...)`
Need: build a site after boot (a building, a generated station, a carved cave) as a list of final turfs, in one load.
Defined: `code/content/maps/place_turfs.dm:188`, async at `code/content/maps/place_turfs.dm:196`
Example: `place_turfs(types, things = things, label = "unit test")` with `types[turf] = /turf/simulated/wall`, `code/tests/unit_tests/firstload_place_tests.dm`. The generators move over one at a time (the expedition building first).
Replaces / bans: a `ChangeTurf` per turf, fill-then-carve. Nothing is banned yet.
Notes: runs as a template load does (the kernel is told a map is loading, so air waits; turfs and `things` are created uninitialized; one `atom_init_job` frame initializes them, so adjacency and cable binds flush once). A turf already of its final type is left alone. `things` are plain paths; something that needs arguments is made with `make()` after the frame. The async form reports the new turfs to `then` on `owner`. Counters: `GLOB.turf_change_calls`, `GLOB.place_turfs_replaced`, `GLOB.place_turfs_kept`.

#### The world's x/y size is fixed once Rust is configured: `world_size_admits(T)`
Need: load a map template after boot without renumbering the native tables.
Defined: `code/content/maps/world_size.dm:50`
Example: `map_load` asks `world_size_admits(T)` first; a template wider or taller than the world is refused with a `WARNING` naming it and both sizes, the load fails, and no z-level is allocated (`code/content/maps/map_load.dm`).
Replaces / bans: growing `maxx` or `maxy` after `vg_configure_world()`. `world/proc/increase_max_x` and `increase_max_y` `CRASH` once `GLOB.world_size_fixed` is set.
Notes: the heat field, the gas arena, watches and the power network key a turf by its BYOND ref, its index in a `maxx x maxy` grid, so growing the world renumbers every cell and the tables read the wrong turfs (on a 100x100 world a 256-wide template cooled 8286 of 8713 floors to space temperature). Nothing remaps them. Before Rust is configured `world/New()` grows the world once to hold the largest expedition template (`world_size_grow_for_templates()`), so the test map boots at the size production does. A template that does not fit is a content error: make it fit or raise `world_size_templates_need()`. Never crop it.

#### `forceMove(destination)` and `moveToNullspace()`
Need: change an atom's `loc` with hooks.
Defined: `code/domains/world_model/atom/atoms_movable.dm:454`
Example: `forceMove` crashes on a null destination and routes to `doMove`.
Replaces / bans: raw `loc` writes (the `containment` lint).
Notes: `abstract_move` is for ghosts and effects. For owned slots use `move_into` (section 6).

### Size and weight

#### `get_effective_size(micro)`, `get_effective_weight()`, `size_over(other)`
Need: how big and how heavy a living mob is for any interaction (pick-up, step-on, grab, throw, seat, vent, flap, fall, vore fit, digestion, weighing).
Defined: `get_effective_size` at `code/content/vore/resizing/resize.dm:50`, `get_effective_weight` at `code/content/vore/resizing/resize.dm:67`, `size_over` at `code/content/vore/resizing/resize.dm:73`; unit conversions `MOB_CLASS_SIZE()` and `MOB_EFFECTIVE_CLASS()` at `code/defines/base/mobs.dm:156`
Example: `var/size_diff = M.size_over(src)` (a pick-up needs 0.50), `code/content/vore/resizing/resize.dm:246`; `if(get_effective_weight() > 325)` (a heavy fall), `code/content/multiz/movement.dm:608`
Replaces / bans: reading `size_multiplier` or `mob_size` for an interaction check, a `mob_size < MOB_SMALL ||` clause beside a scale check, and a `weight > N || size_multiplier > M` pair.
Notes: effective size is the character's scale (`size_multiplier`) times the body class (`mob_size` over `MOB_MEDIUM`); a human at scale 1 is 1, a Teshari (`MOB_SMALL`) is 0.5, a human scaled to half is 0.5. Effective weight is the weight pref (`bodyweight` state) times effective size squared. `size_multiplier` stays the drawn scale (icon transform, `resize()`, scale-only effects) and `mob_size` the body class (species, simple mobs, traits); a mob_size-sized number for a formula is `MOB_EFFECTIVE_CLASS(L)`, a threshold for a class is `MOB_CLASS_SIZE(MOB_SMALL)`. The Light/Heavy Frame traits shift the micro (`TRUE`) reading only.
#### `blood_capacity()`
Need: how much blood a human holds when full, for any threshold, fraction, refill, scanner reading or dose.
Defined: `blood_capacity` at `code/domains/body/organs/blood.dm:22`; the vessel follows a scale change in `set_size_multiplier` at `code/domains/body/organs/blood.dm:41` through `rescale_vessel` at `code/domains/body/organs/blood.dm:51`
Example: `if(blood_volume_raw < capacity * species.blood_level_fatal)` with `var/capacity = blood_capacity()`, `code/domains/body/body_clock.dm`
Replaces / bans: reading `species.blood_volume` on a living body (it stays only the species datum's base number), a second cached capacity var.
Notes: the species' `blood_volume` (which already carries the body class: Teshari 400, Unathi 840) times `size_multiplier` (never `get_effective_size()`, which would count the class twice); 0 for a species without blood. A scale change rescales the vessel: `maximum_volume` becomes the new capacity and every reagent in it is multiplied by new over old capacity, so the fill fraction holds. Read it once per call in a loop.
#### `blood_share()`
Need: a blood amount authored for a standard body (a bite, a bleed tick, a regeneration cycle, a spell's blood price, a flat restore) taken as this body's share, so the same drain moves the same percent of the blood at any species and scale.
Defined: `blood_share` at `code/domains/body/organs/blood.dm:34`; `CHEM_REFERENCE_BLOOD` (560) at `code/defines/library/chemistry.dm`
Example: `B.remove_blood(B.blood_share(82))` in `bloodsuck_human_done`, `code/content/mob/living/carbon/human/species/station/station_special_abilities/helpers.dm`; the bleed rates return it once for every wound (`external_bleed_rate`, `internal_bleed_rate`, `code/domains/body/body_clock.dm`).
Replaces / bans: a fixed-unit `remove_blood(n)`, `drip(n)` or vessel `add_reagent(REAGENT_ID_BLOOD, n)` on a living body; a second scaling helper or a cached share.
Notes: `units * blood_capacity() / CHEM_REFERENCE_BLOOD`, 0 without blood; a human at scale 1 gets `units` back. Never for a real container (syringe, blood bag, IV drip, beaker, dialysis): those move true units. What a drinker or collector receives follows the units actually taken: `remove_blood()` and `drip()` return them. An amount already written as a fraction of `blood_capacity()` needs no share.
#### `body_dose_factor()` and `felt_dose()`
Need: a reagent's effect depends on the body that takes it (a body with less blood feels a dose more, one with more less). One factor for every reagent, never a per-reagent `issmall()` clause.
Defined: `body_dose_factor` at `code/domains/world_model/reagents/reagents.dm:253`, `felt_dose` at `code/domains/world_model/reagents/reagents.dm:263`; `CHEM_REFERENCE_BLOOD` and `CHEM_DOSE_FACTOR_MIN/MAX` at `code/defines/library/chemistry.dm`
Example: `var/effective_dose = felt_dose()` in an `affect_ingest`, `code/content/reagents/reagents/content/food/honey.dm`; the `removed` an `affect_*` proc receives is already scaled.
Replaces / bans: `if(issmall(M)) removed *= 2` and `effective_dose *= 2` in a reagent's own effect; a size curve on `get_effective_size()`.
Notes: `on_mob_life()` applies the factor once: `CHEM_REFERENCE_BLOOD` (560, a human at scale 1) over the body's `blood_capacity()`, clamped to 0.5..1.5 (a human at scale 1 x1, a Teshari x1.4, an Unathi x0.667, a human at 0.5 x1.5, at 2 x0.5). Capacity, never current blood, so bleeding does not strengthen medicine; a carbon with no blood capacity is x1. It scales the effect amount and the felt dose; the units leaving the holder, the overdose and the species injury tables use the true amount (`STAT_METABOLISM_MULT` alone sets the rate). The base `affect_ingest`/`affect_touch` move the true units into the blood.

## 14. The Rust boundary

DM holds handles; simulation state lives in Rust (verdigris). `vg_*` binds are generated; content calls its domain's api, never the bind.

#### Generated binds: Rust functions become `vg_*` procs
Need: call Rust from DM.
Defined: `frame_set_tick_lag` at `verdigris/ffi/src/frame.rs:94` (the Rust fn becomes `vg_frame_set_tick_lag`)
Example: `vg_frame_set_tick_lag(world.tick_lag)`, `code/domains/verdigris/system.dm:101`
Replaces / bans: raw `call_ext` (rejected outside its allow list); `vg_*` in content (`banned_outside` in `tools/ci/lint_scopes.toml`).
Notes: to add a bind write the Rust fn with `#[auxmacros::bind]` and run `tools/build/build.sh verdigris-bindings`. The output `code/__defines/verdigris/_bindings.dm` is gitignored. `verdigris_init(VERDIGRIS_ABI)` checks the ABI hash at boot. Wrap binds in a domain `*_api.dm` proc as `code/domains/verdigris/native_api.dm` does.

#### `native_read(E, key, index)` and `native_write(E, key, value, index)`
Need: read or write a Rust-owned component field; `key` is `NATIVE_KEY(code, field)`.
Defined: `native_read` at `code/domains/verdigris/system.dm:464`, `native_write` at `code/domains/verdigris/system.dm:445`
Example: `native_write(serving, NATIVE_APC_STATIC_LOAD, equip_load, 0)`, `code/content/machinery/power_bridge.dm:64`
Replaces / bans: DM mirrors of Rust-owned fields.
Notes: reads are cached per frame by (entity, key). The domain wrapper (`heat_body_*`, `power_net_*`, `atmos_*`) wins where one exists.

#### `vg_frame` and the outbox
Need: the one per-tick call into the simulation; Rust events come back as records.
Defined: `code/domains/verdigris/system.dm:132`
Example: `var/list/box = vg_frame(elapsed, budget)`, `code/domains/verdigris/system.dm:132`
Replaces / bans: `vg_world_tick`, `vg_drain_events`, `vg_world_step`.
Notes: records are `NATIVE_REC_CHANGED` / `NOTICE` / `CROSSED`, delivered as `native_publish_change`, `native_publish_notice` and `native_crossed`. A frame over `NATIVE_SLOW_FRAME_MS` is logged with the Rust phases that grew.

#### Watches: `watched()`, `sense_heat()`
Need: wake DM when a Rust-owned value crosses a level. Five forms exist today (section 18).
Defined: `watched` at `code/domains/heat/watched.dm:45`, `sense_heat` at `code/domains/heat/heat_sense.dm:58`
Example: `rel_set(src, nameof(thermostat_watch), sense_heat(src, PROC_REF(on_thermostat), src, list(limit)))`, `code/content/food/kitchen/cooking_machines/_cooker.dm:191`
Replaces / bans: per-object `on_*_wake()` overrides.
Notes: reactive code (a draw, a stat, a requirement) reads `watched()` or declares `sensed()`; imperative code uses the `*_watch_*` procs. Hold the returned watch with `rel_add` / `rel_set`; cancel with `qdel(watch)`.

## 15. Shared helpers

Macros are in `code/defines/host/` and `code/defines/engine/`; procs in `code/host/helpers/`. Use these; do not write a second helper.

| Need | Use | Defined |
|---|---|---|
| Null-safe per-instance list | `LAZYADD` / `LAZYSET` / `LAZYLEN` | `code/defines/host/_lists.dm:14` |
| Random element with a fallback | `DEFAULTPICK(L, default)` | `code/defines/host/_lists.dm:5` |
| Weighted pick from `list(item = weight)` | `pickweight(L)` (read-only, null-safe) | `code/host/helpers/_lists.dm:226` |
| Take a random element out | `pick_n_take(list)` | `code/host/helpers/_lists.dm:252` |
| "Is this one of these types" | `typecacheof()` into a `var/static/list`, then `is_type_in_typecache()` | `code/host/helpers/_lists.dm:139` |
| "Is every element of this list a `T`" (a boundary storing a typed list) | `list_elements_are(L, /T)`, then store `L.Copy()` | `code/host/helpers/_lists.dm:889` |
| Player text | `sanitize()`; names `reject_bad_name()` | `code/host/helpers/text.dm:42` |
| Time constants | `5 SECONDS`, `TICKS` (postfix macros) | `code/defines/engine/time.dm:19` |
| Constants in a global | `GLOBAL_LIST_INIT` / `GLOBAL_DATUM_INIT`, read as `GLOB.x` | `code/defines/host/__globals.dm:40` |
| All live instances of kind X | `REGISTRY_MEMBERS(id)`, declared with `DECLARE_REGISTRY` | `code/defines/engine/registries.dm:23` |
| A holder's contents | `contents_of(atom, type)`, `locate_within()`, `contents_count()` | `code/engine/refs/containment/spatial.dm:78` |
| What is on a tile or in an area | `turf_contents_of_type()`, `locate_on()`, `area_contents_of_type()` | `code/engine/refs/containment/spatial.dm:19` |
| Line-of-sight and range lists | `dview()`, `urange()` | `code/host/helpers/view_range.dm:12` |
| Turfs a viewer sees through the world opacity layer (symmetric shadowcasting in Rust; light uses it) | `sight_view_turfs(center, range)`; a turf whose opacity changes calls `sight_opacity_changed(T)` | `code/domains/verdigris/sight/api.dm:9` |
| A server config entry | `CONFIG_GET(X)` | `code/defines/host/configuration.dm:2` |

#### `GLOBAL_LIST_INIT(X, v)`, `GLOBAL_DATUM_INIT(X, T, v)`
Need: declare a global.
Defined: `code/defines/host/__globals.dm:40`
Example: `GLOBAL_DATUM_INIT(AdminProcCallHandler, /mob/proccall_handler, new())`, `code/content/admin/callproc/callproc.dm:2`
Replaces / bans: raw `var/global`; `GLOBAL_REAL`, `GLOBAL_RAW`, `GLOBAL_VAR_CONST`; `GLOBAL_LIST_*(...cache...)`.
Notes: do not add a global list of instances; use a registry.

#### `REGISTRY_MEMBERS(id)`, `REGISTRY_COPY(id)`, `DECLARE_REGISTRY(PATH, ID)`
Need: "all live instances of kind X".
Defined: `code/defines/engine/registries.dm:23`, `DECLARE_REGISTRY` at `code/defines/engine/lifecycle_decl.dm:42`
Example: `for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))`, `code/content/admin/admin.dm:21`
Replaces / bans: `GLOB.x += src` lists and `GLOBAL_LIST_BOILERPLATE()` (the `registry` lint).
Notes: membership follows the lifecycle, so nobody adds or removes by hand. `REGISTRY_MEMBERS` is read-only; `REGISTRY_COPY` before anything that may delete members.

#### `contents_of(atom, type)`, `locate_within(atom, type)`, `turf_contents_of_type(T, type)`, `locate_on(T, type)`
Need: read a holder's contents, a tile, or an area without raw `contents` / `loc` reads.
Defined: `code/engine/refs/containment/spatial.dm:78`, `locate_within` at `code/engine/refs/containment/spatial.dm:92`, `turf_contents_of_type` at `code/engine/refs/containment/spatial.dm:19`
Example: `for(var/obj/tool in contents_of(mult_belt))`, `code/content/admin/modify_robot.dm:910`
Replaces / bans: `in X.contents`, `length(contents)`, `locate(...) in` over a raw list (the `spatial` lint, outright ban).
Notes: a justified raw read carries `// ALLOW(spatial): reason`.

## 16. Tests and tooling

#### `/datum/unit_test` with `Run()` and the `TEST_ASSERT*` macros
Need: write a unit test.
Defined: `TEST_ASSERT` at `code/tests/unit_tests/_unit_tests.dm:13`, `TEST_FAIL` at `code/tests/unit_tests/_unit_tests.dm:9`
Example: `TEST_ASSERT(powered(), "Machine is not powered")`, `code/tests/unit_tests/README.md:57`
Replaces / bans: `om_test_begin` / `om_test_end` (gone).
Notes: register a new file in `code/tests/unit_tests/_unit_tests.dm` by hand. `TEST_ASSERT*` returns from `Run()`, so a restore line after a failed assert never runs; use `defer_cleanup`. Test-only code stays behind `#if defined(UNIT_TESTS)`. Never commit a line in `code/tests/unit_tests/test_focus.dm`.

#### `allocate(type, ...)`, `set_global`, `set_var`, `set_config`, `defer_cleanup`
Need: create objects and change shared state in a test with teardown that runs even on failure.
Defined: `allocate` at `code/tests/unit_tests/unit_test.dm:1016`, `set_global` at `code/tests/unit_tests/unit_test.dm:730`, `defer_cleanup` at `code/tests/unit_tests/unit_test.dm:745`
Example: `defer_cleanup(src, PROC_REF(restore_tile), x, y, z, original_type)`, `code/tests/unit_tests/a7_initialization_tests.dm:81`
Replaces / bans: raw global writes in tests (the state guard logs `STATE LEAK`).
Notes: put objects on the test's own block, not at a fixed coordinate.

#### `test_driver_begin()`, `test_time(t)`, `kernel_test_begin()`
Need: make kernel time pass or send input inside a test.
Defined: `test_driver_begin` at `code/tests/driver/driver.dm:133`, `test_time` at `code/tests/driver/driver.dm:209`, `kernel_test_begin` at `code/tests/driver/kernel_clock.dm:36`
Example: `test_driver_begin()`, then `test_time(0.1 SECONDS)`, `code/tests/unit_tests/a4_initialization_tests.dm:122`
Replaces / bans: `sleep` in tests; `om_test_begin`.
Notes: use `test_driver_begin()` for new tests; `kernel_test_*` stays where a file already uses it.

#### `bash tools/focused_test.sh <names>`
Need: run only the tests you touched. Agents never run `build.sh dm-test` (the full suite).
Defined: `tools/focused_test.sh:1`
Example: `bash tools/focused_test.sh belly_damage spritesheets`
Replaces / bans: none.
Notes: capped at `FOCUSED_MAX_MIN` (default 10); never wrap it in `timeout`. An exhaustive test is refused unless `--allow-exhaustive`; run its `/representative`. The same arguments on the same tree twice in two hours are refused. Reference: `doc/testing.md`.

#### `analyze`, `ALLOW(...)`, `check_ratchets.sh`
Need: lint, baseline and fix.
Defined: `tools/analyze/src/cli.rs:500`, `tools/ci/check_ratchets.sh:1`
Example: `bash tools/ci/check_ratchets.sh --changed-only`; `spawn(0) // ALLOW(scheduler): world.Export() is a blocking external call`
Replaces / bans: the old Python lint scripts and allowlist files.
Notes: a site that is right as it is carries an inline `ALLOW(lint): reason` (reason of 20 characters or more, 3 words or more); an annotation no lint used fails the full run. Path exemptions, ceilings and lists live in `tools/ci/lint_scopes.toml`. `analyze baseline --update` drops fixed sites and never adds one. Do not annotate new debt to get under a ceiling.

#### `gen_dme.py`
Need: wire a file into the build.
Defined: `tools/build/gen_dme.py:1`
Example: `python3 tools/build/gen_dme.py`; a new order dependency needs a `before` rule in `tools/build/dme_spec.txt`.
Replaces / bans: hand-editing `fluffstation.dme`.
Notes: every build target that compiles or lints DM regenerates the manifest; commit the result.

#### `bash tools/land.sh` and `bash tools/lane_pool.sh`
Need: land a lane; get a worktree.
Defined: `tools/land.sh:1`, `tools/lane_pool.sh:1`
Example: `LANE_POOL_SIZE=7 bash tools/lane_pool.sh lease <branch> --wait`
Replaces / bans: `git worktree add` by hand.
Notes: see AGENTS.md section 4.

## 17. Banned forms and what replaced them

These names are rejected by a hard lint (`[lint.legacy_forms.lists]` in `tools/ci/lint_scopes.toml`, empty baseline) or by their own hard lint. The checker verifies that every name in the
first column is still a banned name there. Full lists and hints are in that file; `bash tools/ci/legacy_form_counts.sh` is the census.

| Banned | Use instead |
|---|---|
| `om_after` | `after()` (section 7) |
| `gas_level`, `gas_level_rearm_all`, `WATCH_GAS`, `GAS_WATCH_LEVELS_MAX`, `watched_strict_levels`, `COND_BANDS` | `sensed()` (section 14) |
| `om_hook`, `DAMAGE_REACTION`, `OM_EMIT` | `extend(... instead / needs / adjusts)`, `on_notice()`, `observe()` (section 8) |
| `om_ask`, `prompt_flow`, `flow_select`, `flow_sql`, `flow_http_get`, `rerun_ask`, `verb_ask`, `client_ask`, `cast_ask`, `flow_ask` | `asks()`, `ask_steps()`, `ask_admin()`, `sql_ask()`, `http_ask()` (sections 9, 10) |
| `om_grant`, `DECLARE_VERB`, `DECLARE_EMAG` | `grant()`, `verb_entry()` (sections 4, 11) |
| `OM_FIELD`, `TOPIC_ACTION`, `DECLARE_PERIODIC_WHILE`, `DECLARE_REPEAT`, `PERIODIC_PLANTS` | tracked setters, `op(... ui_act ...)`, `every()` |
| `DECLARE_UI`, `UI_ACT`, `UI_DATA`, `UI_SUBACT`, `act_ask`, `ui_act_allowed` | `interface()`, `ui_data(datum/act/eval/A)`, `op(... ui_act ...)`, `asks()` (section 11) |
| `DECLARE_INTERACTIONS`, `acceptance`, `topic_allowed` | `op()`, `needs()`, `extend(/datum/act/equip, needs(...))` (section 9) |
| `ownership()`, `relations()`, `capabilities()`, `world_service` | `CAPABILITIES(T)`, `SYSTEM_DEF(x)` (sections 3, 10) |
| `cond_not`, `cond_all`, `cond_any` | `not()`, `all_of()`, `any_of()` (section 9) |
| `DECLARE_LOOT`, `MAP_RESOLVER`, `MAP_RESOLVER_VARS` | `loot()`, `map_resolver()` (section 12) |
| `EXPIRY_AT`, `EXPIRY_NOW`, `STAMP_ELAPSED`, `STAMP_AT`, `STAMP_POINT`, `STAMPED`, `STAMP_CLEAR`, `ELAPSED_SINCE`, `BEFORE` | `STAMP` / `ELAPSED`, `COOLDOWN_*` (section 4) |
| `TRACKED`, `TRACKED_BRIDGED`, `state_changed`, `CHANGE_EXPLICIT`, `CHANGE_RELATED` | generated setters, `PUBLISH_CHANGE()` (sections 4, 8) |
| `BF_*`, `factor(`, `DERIVE_ANY`, `DERIVE_ALL`, `DERIVE_MIN` | `STAT`, `hold()`, `factors()` (section 4) |
| `init_reqs`, `init_gas_reactions`, `priority_group`, `required_reagents`, `distilling_temp_range` | `/transformation/...` rules (section 13) |
| `vg_*` in content | the domain's `*_api.dm` (section 14) |

Banned without a toml row but enforced elsewhere: `del()`, a `Destroy()` override, `spawn` / `sleep` / `INVOKE_ASYNC` in effects, `LateInitialize()`, `INITIALIZE_HINT_LATELOAD`,
`/datum/weakref`, a raw write to `loc` / `contents`, raw `call_ext`, a native mouse-proc override.

## 18. Duplicate-systems index

Several mechanisms overlap today. For each: which one wins, and the lane that removes the rest. **Do not add another member of any of these families.** If you think you need to,
you are extending the winner, or the design is changing (section 1 of "Before you add a system"). Lane names are from `E:/projects/engine-migration-plan.md` (the S-numbers are its steps) and are *landing*, not usable.

| Family | Members on master | Winner | Removing lane |
|---|---|---|---|
| A rare or timed value on an object | base var; a `cooldowns` lazy state field (`code/library/atom/states/cooldowns_state.dm`); `COOLDOWN_*` and `STAMP` vars (`code/defines/engine/cooldowns.dm:16`); `COOLDOWN_KEYED_*` | Base types hold no var: rare state is `owns_one(lazy = TRUE)` or `lazy_state()`, a base-type time value is a field of the `cooldowns` state, a subtype's own time value is `COOLDOWN_*` / `STAMP`, a data-keyed one is `COOLDOWN_KEYED_*`. Choose by shape, never by a new macro. | `engine/storage-contract` (lazy owned state replaces sparse slots and stamp/cooldown tables used as storage; the time family and `derives()` stay) |
| Copy-on-write | `per_type(copy_on_write)` (`code/engine/lifeforms/per_type.dm:28`); `type_trait_own` (`code/engine/declare/type_traits.dm:136`); `owns_*(copy_on_write)` with `proto_private` (`code/engine/declare/entries.dm:172`); `LIST_STATE` COW (`code/engine/declare/relations.dm:468`) | `per_type(copy_on_write)` for a starting list, `type_trait_own` for per-type data, `owns_*(copy_on_write)` only for prototype objects. No new `LIST_STATE`. | `state/fields` (S3.5: one shared copy-on-write rule) |
| Lazy per-instance records (seven shapes) | `rx` (`code/engine/change/state.dm:14`); `sparse_slots`; `cooldown_table`; type-trait overrides (now rows of `per_type_copies`, `code/engine/lifeforms/per_type.dm`); scheduler `rec.dv`; `capability_runtime` (global list, `code/engine/declare/capability_tables.dm:5`); `rx.stats` | Do not add an eighth. New rare state is a lazy owned state (`owns_one(lazy = TRUE)`) or a `profile` record. | `engine/storage-contract` (each lazy shape becomes an owned state datum) |
| Derived values | `derives()` (`code/engine/lifeforms/derives.dm:23`); `derive()` inside `derived()` (`code/engine/change/derived.dm:104`); `derived_derived` DV rows (`code/engine/state/derived_values.dm:24`); `STAT ... FORMULA` | `derives()` for a derived var, `STAT` for a composed number. Leave `derive()` and the DV rows alone (no content callers). | `engine/demand-refresh` (S2.5: values on read) |
| Weak reference tokens | `handle_of` (`code/engine/refs/slots.dm`); `own_key` (`code/engine/refs/ownership.dm:28`); `REF()` text (`code/engine/refs/ref_text.dm:3`); `SHARED_CACHE_UID` (`code/defines/engine/shared_cache.dm:53`); weak relations (`code/engine/refs/weak.dm:1`) | Store a `ref_token` or a `weak = TRUE` relation. `REF()` is request-local, never stored. `SHARED_CACHE_UID` only inside cache keys. `own_key` is engine-internal and not for new code. | `engine/refs` (S4.1: generational integer handles replace `own_key`, `own_locate` and the text token) |
| Relation stores | views (`code/engine/refs/views.dm:1`); owned (`code/engine/refs/ownership.dm:1`); sparse `link_ends` (`code/engine/declare/link_state.dm:1`); containment ledger (`code/engine/refs/containment/ledger.dm:1`) | Declare through `ref_*` / `owns_*` / `links` / `slot` and write through `rel_*`. | `engine/refs` (S4.5: collapse the stores) |
| Pending-work queues | `GLOB.refresh_queue` (`code/engine/change/refresh.dm:262`); `refresh_push_queue`; `GLOB.stat_marked`; `rx_drain`; `look_effects_due` | Write tracked state and let the engine mark; never queue work by hand. | `engine/demand-refresh` (S2.4: one scheduler with lanes) |
| Watches on Rust state | `watched()` (`code/domains/heat/watched.dm:45`); `world_watch_*` (`code/engine/time/world_watches.dm:47`); `sense_heat` (`code/domains/heat/heat_sense.dm:58`); `gas_dependency_watch` (`code/domains/atmos/gasmixtures/gas_mixture.dm:157`); `sensed` (`code/domains/verdigris/sense.dm:18`); `on_cross` | Reactive code: `watched()` or `sensed()`. Imperative code: the `*_watch_*` procs. Do not add a sixth. | `native/sensing` (S5: `sensed()` / `on_sense()`), after `gas/watch-on-read` |
| Timers | `after()`; `every()`; `after_init()`; `job()`; `wait()` on an op; `COOLDOWN_*` (a var, not a timer) | Delays are `after`, periodic work is `every` with `when =`, yielding work is `job`. | `engine/refs` (S4.7: timer fixes) |
| How big or heavy a mob is | `get_effective_size()` / `get_effective_weight()` (`code/content/vore/resizing/resize.dm:50`); raw `size_multiplier` (drawn scale); raw `mob_size` (body class); `species.micro_size_mod` / `macro_size_mod` (Light/Heavy Frame, folded into `get_effective_size`) | `get_effective_size()` / `get_effective_weight()` / `size_over()` for every interaction check; `size_multiplier` only for the drawn scale and `resize()`; `mob_size` only as the body class that feeds them. | none |
| Appearance caches | `look_cached_image` (`code/engine/present/appearance_builder.dm:918`); the look key `rx.look_key`; `GLOB.overlay_cache` (`code/content/core/global_lists.dm:641`); `set_cached_examine_icon` (`code/host/helpers/icons.dm:342`); `getFlatIcon` (`code/host/helpers/icons.dm:103`) | `draw(look)` with `look_overlay_image` / `look_cached_image`. | none scheduled; do not add a cache |
| Temperature reads and writes | `get_temperature()` (`code/domains/heat/heat.dm:28`); `body_temperature()`; `return_temperature()` on a mixture; `set_bodytemperature` / `adjust_bodytemperature` | Reads: `get_temperature` (`body_temperature` for mobs, `return_temperature` for mixtures). Writes: always `heat_add` / `heat_set` with a `HEAT_SOURCE_*`. | none; the wrappers stay |
| Gas getters | per-call `return_*` / `get_moles`; batched `gas_sample` / `read_gas_mixtures`; `adjust_gas`, `adjust_moles`, `set_gas` (one bind) | `gas_sample` for multi-field reads, `adjust_gas` for writes. `assume_gas` is a stable compatibility shim. | `native/sensing` (S5.3-S5.4: snapshot reads and batched writes) |
| Damage entry points | `receive_damage` / `deal_damage`; `take_damage`; `injure`; `bullet_act`; `ex_act` | Damage from a source: `deal_damage` / `receive_damage`. Integrity-internal ticks: `take_damage`. A mob always sinks into `injure`. | none |
| Ways to place an item | `move_into`; `forceMove`; `abstract_move`; `make(type, at =)` | `move_into` for owned slots, `forceMove` for plain moves. | none |
| Power draw | `use_power` (deprecated); `use_power_oneoff`; `power_draw`; `set_power_supply` / `add_avail` | Consumers: `use_power_oneoff`. Producers: `set_power_supply` (steady), `add_avail` (pulse). | none |
| Asking a question | `asks()`; `ask_steps()`; `ask_admin()`; `open_request(... /datum/prompt/x ...)`; `sql_view` | Choose by call context (section 9). All share `/datum/prompt` types. | none |
| Window opening | `interface()`; `ui_window(mob/user)` (`code/library/sys/ui.dm:53`) | `interface()`. `ui_window` remains only for `preinitialized = TRUE` hosts. | none |
| Random pick | `pickweight` (`code/host/helpers/_lists.dm:226`); `pick_weight` (`code/host/helpers/_lists.dm:854`); `safepick`; `DEFAULTPICK`; `pick_n_take` | `pickweight`. `pick_weight` writes into the caller's list. `DEFAULTPICK(L, null)` replaces `safepick`. | helper cleanup (migrate `pick_weight` callers) |
| Text sanitising | `sanitize` (`code/host/helpers/text.dm:42`); `sanitize_simple`; `sanitize_old`; `strip_html_simple`; `pencode2html` (`code/host/helpers/text.dm:366`); `pencode_to_html` (`code/content/paperwork/paper.dm:862`) | `sanitize()` for free text, `reject_bad_name()` for names. | helper cleanup (`sanitize_old` goes; merge the two pencode procs) |
| Test clocks | `test_driver_begin` (`code/tests/driver/driver.dm:133`); `kernel_test_begin` (`code/tests/driver/kernel_clock.dm:36`) | `test_driver_begin()` for new tests. | none |
| Instance lists | ledger holders; registries; hand-rolled `GLOB.x +=` with an `ALLOW` | Registry. An `ALLOW` is only for ckey-keyed tables that outlive the client. | `registry` ratchet |

## 19. Landing: designed or in flight, not usable

Nothing in this section exists on master. Do not write these forms, stub them, or invent them. Each has a **Probe**: a regular expression the checker runs over `code/`. While the probe finds
nothing the entry is correctly marked landing; the moment it finds something, the checker fails until the entry is moved into the body of this file with a `Defined:` line.
The designs are in `E:/projects/engine-migration-plan.md` and `E:/projects/design-review/*.md`; the lane that lands each is named.

#### Generational reference handles (references)
Landing: the GC queue (`qdel` filter and check queues) becomes the leak counter alone. Slots, handles, the integer reverse index, `engine_forget(D)`, `slot_leak_report()` and the `borrow_ended` notice are on master (section 6). Lane `engine/refs` (S4).
Probe: `gc_leak_counter\(`

#### Demand refresh and the interest system
Landing: `pending` and `owed` bits are separate, draw-only init marks stay lazy, `SYSTEM_DEF(interest)` with per-client chunk sets replaces `refresh_drain_near`, one scheduler with lanes replaces the five queues, values compute on read. API sketch `demand_mark(E, kinds)`, `demand_value(E, node)`, `interest_source_add(source, chunks)`. Lane `engine/demand-refresh` (S1-S2).
Probe: `demand_mark\(|demand_value\(|interest_source_add\(`

#### Gas sensing: `on_sense()` and `read_cells()`
Landing: `on_sense(source, SENSE_x, above / below / band, then(...))` reacts to a sensed value without a holder-declared handler; snapshot reads with `read_cells(list, mask)` and batched writes from `push_to_rust()`. `sensed()` itself is on master. Lane `native/sensing` (S5), after `gas/watch-on-read`.
Probe: `(^|[^a-z_])(on_sense|read_cells)\(`

#### `cap_set` marks only the outputs that read the capability bit
Landing: `cap_set` marks only the outputs that read the bit. Lane `state/observable-sparse` (S3.2). Sparse and time-table writes are not made observable: their callers move to lazy owned state (above), which is observable, and the old forms are deleted.
Probe: `cap_set_marks_outputs\(`

#### The `stat(...)` entry form inside `CAPABILITIES`
Landing: a stat declared as an entry rather than a `STAT` line with a var of its own. AGENTS.md section 3a marks it **new**.
Probe: `^[[:space:]]+stat\(STAT_`

### RustyDream station flight calls

Use the named, typed `flight_*` operations in `code/domains/world_model/flight_api.dm`
for grid admission, drift and shuttle commands. For example, `flight_grid_crossing(departure = oldloc, arrival = newloc, direction = direct)` takes a source-frame direction.
Use `flight_pixel_step(departure = from, end_x = trajectory.x, end_y = trajectory.y, delta_x = trajectory.mpx, delta_y = trajectory.mpy)` to resolve a sub-tile segment before moving across a rotating frame. Commit through Move so admission is rechecked.
The host dispatch table is checked against `runtime/docs/flight_contract.md`.
Run `python runtime/tools/gen_flight_api.py` to regenerate the station API,
then `python runtime/tools/test_flight_contract.py` to check the calls.
Standalone probe worlds exercise the positional host ABI directly.
