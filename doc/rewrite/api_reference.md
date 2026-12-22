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
| Same space, the deck above or below, a distance across levels, what lies past an edge | `SSmapping.level_identity()`, `deck_above()`, `same_space()`, `displacement()`, `edge_kind()`, `edge_target()`; on one deck through a seam `exterior_deck_dist()`, `exterior_view()` | 13 |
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

A parameter carries its type immediately after the name, e.g. `wire /*: text|null */ = null`. The generator propagates this contract to the constructor argument and the generated field. The default expression stays unchanged. A compiled procedure or verb reference uses `/proc` (`schema_callable()`), a type path uses `path`, and a resource literal may satisfy `/file` (`schema_file()`). A member name supplied by `PROC_REF()` uses `text`.
Need: a reusable capability (`powered()`, `cover()`, `swarming`): a body of entries, or one with its own code.
Defined: `code/defines/engine/declare/markers.dm:41`, `CAPABILITY_TYPE` at `code/defines/engine/declare/markers.dm:43`
Example: `CAPABILITY_TYPE(swarming, CAP_SWARMING, /datum/capability/swarming, key = NONE)`, `code/content/behaviours/swarming.dm:9`

For exact derived outputs, `drawn_from(COVER_OPEN)` and `ui_from(COVER_OPEN)` accept capability keys. Declare all affected outputs for each specified key. Keys without a declared mask still invalidate all presentation.

The declaration generator infers holder masks from absolute `on_holder_preinit`, `on_holder_init` and `on_holder_destroy` overrides on declared capability types. Existing explicit masks take precedence. Set `state_type = /datum/cap_data/x` to generate `cap_data_type()` and the typed `x_state(A, create = TRUE)` for constructor x. Pass FALSE for a read without allocation. Use the record's tracked setters for observable state. See `code/domains/atmos/gas_watch.dm`.

Declare prerequisites and exclusions as `requires_caps = list(CAP_X)` and `conflicts_caps = list(CAP_Y)`. Requirements come from the final type table or the same grant expansion. Exclusions also check live grants. Use `configure(changes, reset = list("param"))` to restore a capability parameter's declared default. A reset cannot rename a selector or supply the parameter twice.

`capability_matches(holder, required, excluded, running)` takes lists of capability ids. Running means a live winning activation. `capability_delta(candidates, required, excluded, running, previous, revision)` filters an existing spatial or system membership list. Pass null first, then the returned "current" alist. The "entered", "exited" and "changed" lists contain weak handles. The default revision is the capability generation. Supply a numeric var name to follow a different revision. Resolve with `handle_get()` before use. See `code/engine/declare/activation.dm`.

For repeated reads over one system or registry, own a `/datum/capability_query` from `capability_query(key, required, excluded, running)`. Use a system, a type path or a text membership key such as `get_registry(REGISTRY_MACHINES).store_key()`. Each call to `Q.delta()` returns the same handle lists and the count of candidates checked in `"checked"`. The first call reports existing matches. Later calls visit only members that joined, left or changed capability generation since the last read. Multiple writes to one member produce one net result. The `"current"` alist is live and read-only. Copy it to retain a snapshot. Resolve exit handles defensively since a member may have been deleted. Dispose with `qdel(Q)` or an owning relation. For arbitrary lists, instance keys or custom revisions use `capability_delta()`. See `code/world/kernel/membership.dm` and `code/tests/unit_tests/e1_declare_tests.dm`.

A numeric capability key in `drawn_from()`, `ui_from()`, look layer reads or `output_reads(hook)` selects the affected outputs. Include every affected output for that key. Unlisted keys still invalidate all outputs. See `code/engine/present/outputs.dm`.

Use `analyze sem caps definition CAP_GAS_WATCH`, `complete gas`, `refs gas_watch`, `plan /obj/machinery` and `fields /obj/item w_class` under the same command prefix for editor JSON. See `tools/analyze/README.md`. Explain Type resolves live records and dependency masks. The opt-in census reports inclusive capability costs by operation, definition type and holder type.

`state_batch(holder, writer, arguments, relations = TRUE)` also scopes relation publication. Use only for synchronous writes whose observers can wait until commit. Completed writes publish on a thrown exception. See `code/engine/change/batch.dm`. Explain Type includes the live activation, ownership and derived plan through `explain_capability_plan(holder)` in `code/engine/declare/explain.dm`.

Use `state_transaction(holder, writer, arguments)` for synchronous gameplay changes that can be refused after a write. The writer receives an undo list before its arguments. Register `state_undo(undo, owner, restore, arguments)` before each participant changes. Refusal or exception restores in reverse order inside the publication batch. Keep participants alive and defer external effects until success. Nested work must use the same undo list. See `code/content/economy/accounts.dm`.

For a regional query declare `registry(id, by = REG_Z | REG_AREA)`. Use `registry_levels(id, levels, key)` for multiple decks and `registry_all(id, key, z, area)` for an intersection. Movement, key writes and teardown maintain the index. See `code/engine/lifeforms/registry.dm`.

Use `power_net_updates(ack)` in the machine service. The header carries the next acknowledgment, full refresh flag and inclusive ledger end index. Each ledger row carries ID, presence, available power, load and brownout. Presence zero retires a ledger. Entity and final region pairs follow, with zero for disconnection. Apply both sections before acknowledging. A missing acknowledgment requests a full reconciliation. Use `power_net_reconcile_members(id)` when hydrating a newly watched mirror and `power_net_changes(samples)` only for explicit sample comparisons. Negative test identities stay local.

For preferences, `save_preferences(TRUE)` queues immutable player JSON when supported. Explicit saves and reopening a path wait for publication. A failed publication after durable staging leaves a recoverable file. An edit still waiting in memory can be lost on a process crash.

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
Notes: the kind's engine sets `static_kind = TRUE` (`code/engine/declare/static_entries.dm:23`) and makes what a type reads from its table's entry in `static_build()`, kept on the table. A kind read as a whole names `static_root` (transformations: `/transformation`, compiled by `xform_ensure()`); an entry of it outside the root is a declaration error. A declaration error is reported when the block compiles; after boot the atoms system's table warm-up job (`table_warm_start()`, `code/world/systems/atoms_api.dm:45`) reads every type's baked declaration table (`declare_tables_read_some()`, `code/engine/declare/baked_tables.dm:544`) and compiles the static table of every atom type, so a later first init (a generated station's) reads tables and builds none; `static_every_block_compiles` compiles every block.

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

#### Complete type contracts

The full typing gate runs `analyze sem fields --require-contracts --examples 0`.
It checks declarations and proof obligations for fields, parameters, call arguments, locals and returns.
For collections, specify the element or key and value types. A bare `as /list` leaves the result schema
open. Use a checked result such as `/*returns: list(text)*/` on the declaring proc when DM cannot express
the schema. The declaration covers its overrides. To inspect migration candidates add
`--return-collections results.tsv --field-contracts fields.tsv --parameters parameters.tsv --locals locals.tsv`.
Review candidates against the implementations. A blank result suggestion means the analyzer could not
infer one schema. This gate has no accepted findings file and cannot be reset by updating lint baselines.

#### Typed field stores (the `typed_stores` lint)
Need: know that every value a typed field holds is of its declared kind (the var editor, save and load, RustyDream's typed fields).
Defined: `typed_stores` at `tools/analyze/src/lints/typed_stores.rs:1` (the judgement: `tools/analyze/src/sem/field_census.rs`)
Example: `var/obj/item/circuitboard/circuit` stored from an untyped proc return is `unproven`; `circuit = /obj/item/circuitboard` is `refused`
Replaces / bans: a new unproven or refused store into a field with a contract (a declared type, or an initializer that fixes a kind): the lint is a shrink-only ratchet over `tools/ci/typed_stores_baseline.txt`, with no ALLOW. Never add an `istype()` or other run-time check only to pass it.
Notes: fix a finding by typing the value's source: an `as` return on the proc (`proc/f() as /obj/item`, `as num`, `as text`), a typed parameter, a declared field, `var/list/T` or a `//: list(...)` / `//: alist(K = V)` annotation on the list; an `istype()` the code already makes narrows a local. A number or text field declares its kind on its line: `var/x = 0 as num`, `var/label = "" as text` (`as num|null` / `as text|null` when null is stored; never after a call initializer, which DreamMaker reads as the call's return type); `analyze sem annotate-as [--apply]` writes the clause where the initializer and every store agree, and `analyze sem annotate-kinds [--apply]` declares a field with no kind on its line (`as num|null`, `as text|null`, `//: path|null`, a union) where every store, the maps' edits included, is of known kinds. `analyze sem annotate-returns [--objects] [--apply]` writes an `as` return (`as /obj/item`, `as num`, `as text`, `as /list`) on a proc with none where the strict census proves every definition's returns, overrides included, of that one kind (`tools/analyze/src/sem/field_census/annotate_returns.rs`). A field that takes two kinds is a union annotation (`var/water_depth = 0 //: num|text`, `//: path /obj/mecha|list(path /obj/mecha)`): a store fits when it fits one alternative, a read is any of them, and a store the rule cannot type is judged by the initializer as before (the annotation adds refusals only). A type path and the object made from it are two fields (`x_type` and `x`: `var/cell_type = /obj/item/cell //: path /obj/item/cell|null` beside `var/obj/item/cell/cell`, the object an `owns_one(..., starts = nameof(cell_type))`), never one var holding both. Generated files and tests are not judged; `set_var_by_name()` is the by-name boundary. `analyze sem fields` prints the census behind it. Design: `doc/rewrite/proposals/typed_fields.md`.

#### Parameter contracts

For a procedure independent of the element type, bind it with `list/items /*: list(T) */`. A second `list(T)` parameter takes the same element type. An individual `item /*: T */` follows the first list's element contract. For example `/proc/next_in_list(element /*: T */, list/L /*: list(T) */) /*returns: element(L)*/` works for both numbers and references. The analyzer substitutes the first list's element type at each direct call and checks the linked arguments against it. For a copy or permutation that preserves the element type, declare `as /list /*returns: list(T)*/`. The result carries the first generic list parameter's element type at direct calls. A scalar or result `T` without a list binder is invalid. Concrete fields and functions operating on a specific kind still use that kind. The `E` rows of `--parameters` report element schema evidence found at callers.

The generated by-name writer uses `value /*: field(name) */` for the argument whose type follows the selected field. The analyzer resolves a literal or `nameof` argument against the receiver's declaration. A dynamic name remains unproven at the call site and goes through the generated writer's checks. This form is reserved for generated writers. The lazy state writer uses `field(/datum/example_state,field)` to supply the state type when the receiver is a holder. The generated state setter uses `field(field)` on the state itself. `ACTION` marker arguments also support inline annotations such as `list/items /*: list(/atom/movable) */`. The generator carries the contract to the action parameter and its copy on the notice. On an entry helper, write a single inline contract after `ENTRY_SLOTS` or `OP_PART_SLOTS` to type every expanded positional slot.

Use `analyze sem fields --with-tests --require-parameter-contracts` to check both declarations and resolved call arguments. For Verdigris bindings, put `/// @dm-signature (src_ref: /datum/gas_mixture, gas_id: num) -> num` on the Rust bind. Names are the DM names (reserved names append `_ref`). Give each collection an element or key/value contract, for example `list(num)` or `list(/turf=num)`. A homogeneous result can use `-> list(num)`, `-> list(text)` or `-> list(path)`. The generator checks parameter order, emits the DM declaration with the element contract and passes the original values to the native call. The signature describes the values carried by `HostValue`, which the ABI alone cannot distinguish.

Declare numbers and strings with `amount as num`, `label as text`, or `name_or_index as text|num`. Use `obj/item/I` for an item instance. When DM needs a class for member resolution but the value is a type path, write `turf/N /*: path /turf */`. The annotation immediately follows the parameter name, before a default. It uses the field annotation grammar and supplies the parameter's value contract to the analyzer for calls and reads in the body. Keep verb input filters intact. Run `analyze sem fields --parameters params.tsv` to inspect declarations and resolved arguments.

A procedure family has one result contract at the declaration. Prefer native DM clauses such as `as num`, `as text|null`, `as /obj/item` and `as /list`. Use `as null` for an effect that returns no value across all overrides. For a type path or a heterogeneous union DM cannot spell, place the field type expression after the parameter list on the same line, e.g. `/proc/item_path() /*returns: path /obj/item*/` or `/proc/description() /*returns: text|list(text)*/`. When the caller supplies the result type, use `/*returns: param(input)*/` for an unchanged argument, optionally followed by fixed alternatives inside the comment such as `param(input)|text`. For a factory, an istype-guarded lookup or a direct locate, pair the native upper bound with `as /datum /*returns: instance(requested_path)*/`. A computed tag keeps that base type. For a positional list lookup, use `/*returns: element(L)*/` to project the key type of the supplied list. For a cached path lookup, use `/*returns: path_default(source, cache, fallback)*/`. The caller supplies both path-keyed maps and the fallback. The result includes the associated values of both maps plus the fallback. For an argument-dependent named read use `/*returns: field(holder,key)*/`. For the result of a guarded proc dispatch use `/*returns: call(target,name)*/` or `/*returns: global(proc_path)*/`. Use `/*returns: dispatch(target,name)*/` for planned dispatchers that can invoke an explicit global proc path or a named member of the given receiver. A computed key stays unresolved until its type can be established. The op argument reader uses `/*returns: op_arg(name)*/` to project the actual `perform_op(with = list(...))` values for a `takes()` key referenced in a wait callback. Each argument position is inherited by overrides and its type is substituted at a direct positional call. The analyzer checks value returns and assignments to the implicit result `.` against the inherited declaration. Use `analyze sem annotate-returns --with-tests` to preview inferred clauses and `analyze sem annotate-returns --check --with-tests` to report missing and unproven results. Native clauses carry type metadata and do not coerce the runtime value. An inherited, nullable object reference can have a narrower contract on a subtype. Write the refinement on its null override, e.g. `carrier = null //: /mob/living/silicon/robot|null`. The subtype must be compatible with the original declaration. Reads on a base receiver retain the base type.

#### Local contracts and collection elements

Keep an ordinary local whose type follows from all its assignments. For a local that carries a type path while DM needs a class scope to read an initial value, write `var/datum/typed /*: path /datum */ = child` and `initial(typed.parent_type)`. A local table can declare its keys and values with `var/list/prices /*: list(text = num) */ = list()`. Keep field contracts on the declaration line with `//: list(text = num)`. These use the field annotation grammar in `tools/analyze/src/sem/field_annotation.rs`. A loop declaration with a DM type can filter the iteration, so do not add a type to a loop solely to resolve a diagnostic.

For a record with named columns, use `record(rows = list(list(num|text|list(num)|null)), affected = num, last_insert_id = num|null)`. This is the SQL result contract in `code/engine/io/db.dm`. A literal key selects the matching column type, including binary SQL values represented by byte lists. Named records require every declared key and reject extra keys. The corresponding runtime form is `schema_record(list("rows" = ..., "affected" = num(), ...))` in `code/engine/declare/schema.dm`. Use a map for arbitrary keys.

For a packet with named fields and additional text keys, end the record with a fallback such as `record(command = text|null, * = json)`. The runtime form is `schema_record(list("command" = schema_nullable(schema_text())), schema_json())`. A decimal label such as `record(35 = text|null, * = json)` identifies the string key "35" produced by interpolating an integer. Only these open records allow a nullable field to be absent. Named fields always use their declared types. Every other value must satisfy the fallback type.

Use `nested(num|/turf|null)` for a finite list tree whose leaves are numbers, turfs or null. Declare every permitted leaf type explicitly. Each list member, key and associated value must be a declared leaf or another such list. The outer value must be a list. The runtime validator `schema_nested(leaf)` accepts shared sublists and rejects cycles.

For a fixed-width row, write `list(tuple(text, path|text, num, path|text|null))`. Each position retains its own type when indexed by a literal integer. Schema validation rejects the wrong number of positions and checks each value in order. For raw output of `json_decode` use `json`. This allows null, numbers, text, and recursively nested arrays and text-keyed objects, with no DM references or paths. Use a narrower shape once known. A decoded value can be a scalar, so verify the container shape at untrusted boundaries before indexing. For a file, snapshot or native API that supplies a text-keyed object, use `decode_json_record(text)` in `code/host/helpers/text.dm`. It returns `list(text = json)` and rejects scalars and nonempty arrays using the same error path as malformed JSON. An empty array is accepted because it is how DM encodes an empty table.

Run `analyze sem fields --locals locals.tsv --field-contracts fields.tsv --sites assignments.tsv` to inspect the declaration inventory and the evidence behind missing collection contracts. The last column of the local inventory is a proposed shape from observed writes. Review mutations through aliases and external calls before accepting a proposal. `--require-local-contracts` rejects missing local types, unresolved collection elements and unproven assignments. `--require-field-contracts` also requires complete field declarations including nested collection types.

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
Example: `factors(PROC_REF(factor_table), scale = PROC_REF(factor_scale), rel = nameof(owner))`, `code/content/body/affliction.dm:582`
Replaces / bans: a raw `factors =` var on a converted family (`factors_converted` in `tools/ci/lint_scopes.toml`), `BF_*`, `factor(`.
Notes: `rel` is required. A `factors = alist(...)` data var on a flyweight or prototype read by that type's one entry is final data and stays.

#### `grant(holder, what, source, lasts =, bound =)` and `revoke(holder, what, source)`
Need: give or remove a capability or a verb on one holder for as long as a source holds it.
Defined: `code/engine/declare/activation.dm:158`, `revoke` at `code/engine/declare/activation.dm:342`
Example: `grant(Tar, granted_verb(/mob/living/proc/ventcrawl), Tar)`, `code/content/admin/player_effects.dm:616`
Replaces / bans: `om_grant`, `DECLARE_VERB`.
Notes: `what` is a capability id or `granted_verb(path)`.

#### `cap_activation(holder, cap_id, selector)` and `cap_activation_make(holder, cap_id, selector)`
Need: the type-level activation of a capability on one holder, to reach its state or its `/datum/cap_data`.
Defined: `code/engine/declare/activation.dm:573`, `cap_activation_make` at `code/engine/declare/activation.dm:579`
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

For an existing read-only per-type table, `TYPE_TABLE_DECLARE(T, name, value)` returns a list. A scalar table uses `TYPE_TABLE_DECLARE_AS(T, name, as num, value)` or `as text`. For a type path, leave the clause empty and append `/*returns: path*/` to the declaration line. The contract covers subtype overrides and the cache builder.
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
Notes: keys are text, a type path or a `SHARED_CACHE_UID`; never a number or a ref. Returned lists are shared: copy before writing. Policies: `SC_NEVER`, `SC_ON_NOTICE(path)`, `SC_EXPLICIT`. A table built on first use is an `SC_NEVER` cache (the static tables, the type traits per entry, the transformation table): the analyzer takes an `SC_NEVER` builder as a boot root (`tools/analyze/src/sem/globals.rs`), so what it fills reads like a registry filled at boot. A cache's `misses`, `builds` and `evictions` count only while `engine_counting` is on (`code/engine/kernel/boot_phase.dm:9`: test builds, `-DSHARED_CACHE_STATS`, `-params boot_phase_timers=1`); a release boot makes no shared counter write per lookup. A cache whose value is a pure function of a type path is warmed after boot by the atoms system's table warm-up job where that is bounded by the type count (`table_warm_start()`, `code/world/systems/atoms_api.dm:45`; a type table's memos: `declare_table_memos_make()`, `code/engine/declare/baked_tables.dm:566`).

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
Example: `/datum/capability/swarming/on_holder_init(datum/act/eval/A)` with the generated init mask, `code/content/behaviours/swarming.dm:11`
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

On a pulling link, `pulled_by_mob()` returns a movable because a wheelchair can pull its pusher. Call `release_pull()` on the puller to release either kind. A mob uses its existing stop-pulling verb.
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
Example: `cell_grid(w = nameof(/obj/item/storage::grid_w), h = nameof(/obj/item/storage::grid_h), slot = CONTAINER_SLOT_STORAGE, opens = FALSE)` on `/obj/item/storage`; `cell_grid(w = 1, h = 2, holds = nameof(held_container))` on the hot plate; a right click toggles the window. Pass a door field name as `opens` to gate viewing and placement and close every view when shut. Pair with `access` for take and put ops.
Replaces / bans: the storage capacity model (`max_storage_space`, `storage_slots`, the storage-cost slot capacity and the volume-bar HUD).
Notes: placements live on the thing (`movable_misc` lazy state `grid_cell`, `grid_holder`); occupancy is derived, never stored. Verbs: `cell_grid_place()`, `cell_grid_turn()`, `cell_grid_show()`, `cell_grid_close()`, `cell_grid_refresh()`; footprints `cell_footprint()` (`item_rules(footprint =)` overrides w_class).

#### `rel_set`, `rel_add`, `rel_remove`, `rel_clear`, `rel_take`, `rel_move`
Need: the one write verb set for declared relations; each dispatches on the declared kind (ref, owned, weak, shared).
Defined: `code/engine/declare/relations.dm:428`, `rel_add` at `code/engine/declare/relations.dm:479`
Example: `rel_set(src, nameof(focused_obj), req_thing)`, `code/content/admin/access_viewer.dm:81`
Replaces / bans: `own_set` accessors.
Notes: a raw write to a declared relation var skips the reverse index and the teardown. Many holders onto one target (a pipeline taking its pipes) is `rel_set_many(holders, var_name, target)` (`code/engine/refs/views.dm:314`): what one `rel_set()` per holder leaves, with the partner list's membership read once, one append and one announcement of the partner var.

#### `slot_of(D)`, `handle_of(D)` and `handle_get(h)`: slots and numeric handles
Need: name a datum by a whole number (a table key) or hold a weak handle to it in a var, list, timer or payload.
Defined: `code/engine/refs/slots.dm:62`, `handle_of` at `code/engine/refs/slots.dm:218`, `handle_get` at `code/engine/refs/slots.dm:249`
Example: `slot_of(holder)` in `code/engine/refs/ownership.dm` (the owner stamp); `handle_of(value)` in `capture_value()`, `code/engine/time/handles.dm`.
Replaces / bans: `own_key()`, `own_locate()`, `OWN_KEY()` and `own_key_text` (hard-banned).
Notes: a slot is made on first use and freed with the datum (phase 5), so a table keyed by it is an alist. `slot_datum(slot)` turns it back into the datum. A handle is `slot + 2^19 * generation`, one number under 2^24; a freed slot's generation moves on, and a slot retires after generation 31, so an old handle never names a reused slot. A turf's or client's handle is text. Read paths use `SLOT_KNOWN(D)`, which never makes a slot. `ref_token`/`resolve_token` (the text form) are deleted and banned; `handle_get()` also takes the text of a handle number (a href). A table keyed by a handle is an alist (`ALAZYSET`, `ALAZYACCESS`). A turf's key text is cached per z-level under `HANDLE_TURF_XY(x, y)` (`handle_turf_key_at()`, exact for any level count, x and y below 4096). A level handed out again by any pool is released first with `relation_drop_z(z)` (`code/engine/refs/z_release.dm`), which visits only the level's indexed views and cached handles. The tables' counters (turf caches, slot churn, releases) are `handle_metrics()`, sampled by `/datum/metrics_source/handles`.

#### `engine_forget(D)`
Need: an engine table or queue that holds a datum by reference, or keyed by its slot or its `shared_cache_uid`, drops it when the datum dies.
Defined: `code/engine/refs/forget.dm:37`, the keyed removals in `engine_forget_keys()` at `code/engine/refs/forget.dm:18`
Example: the forgets it runs today, `code/engine/refs/forget.dm`.
Replaces / bans: a forget call added to `destroy_transaction()` by hand.
Notes: runs in the teardown phase, before the slot is released, so `slot_of(D)` is still valid. Every removal in it is idempotent. A queue that holds the datum by reference adds its removal to `engine_forget(D)`; a table keyed by the slot or by `shared_cache_uid` adds it to `engine_forget_keys(slot, uid, holder)` and nowhere else: that is the removal shared with a datum that left without a destroy transaction (RustyDream's bulk retirement of a station's level hands DM only the slots and uids, `region_retire_accepted()` in `code/content/expedition/api.dm`, which calls `engine_forget_slot(id)` (frees the slot) and `engine_forget_keys(0, uid)`). What a retired datum owned outside the level ends through the same removals a destroy uses, never a second path: its native handles, pipe device edges and flow rows through the destroy batch (`retired_native_release()`, `batch_flush()`; a destroyed pipe machine queues its device removal in the open batch with `pipe_device_remove()`, `code/library/lifecycle/batch.dm`), its reaction state through `rx_forget_retired()` (the runtime hands each retired datum's `rx` out as a declared key var; the state half of `rx_teardown()`, `rx_state_end()`, `code/engine/change/state.dm`), pipe device edges through `SSair.rust_remove_devices()` (`code/domains/atmos/rust_pipenets.dm`, called by `batch_flush()`), and heat edges of retired activations through `heat_entries_forget_retired()` (`code/domains/heat/heat_entries.dm`, the record end the edge's `remove()` runs). The draw queue's entries of retired atoms read null (the runtime writes outside references null); `engine_forget_slot(id)` drops the slot's filing row with `draw_unfile_slot(id, null)` (the row half of `draw_unfile()`, `code/engine/change/draw_queue.dm`), and `region_retire_accepted()` drops the retired level's buckets in one step with `draw_forget_level(z)` (an atom still alive in one is filed again where it stands). A level's teardown with nobody on it drops the filed draws of its turfs that are not space yet with `draw_drop_level_turfs(z, kept_type)` (same file; `drop_doomed_draws()` in `code/content/expedition/expedition_controller.dm`, at the start and after each slice): each is replaced unseen and its successor files its own draw. The proximity grid's rows of the level's tracked things (`member_leave()` runs from `on_destroy()`) and its emptied cells go the same way, in `SSproximity.forget_level(z)` (`code/world/systems/proximity.dm`).

#### `slot_leak_report()`
Need: log, by type, every datum something names that was dropped without `qdel()`.
Defined: `code/engine/refs/slots.dm:310`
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
Defined: `code/engine/time/after.dm:173`
Example: `after(shadekin, 10 SECONDS, TYPE_PROC_REF(/mob, death))`, `code/content/admin/player_effects.dm:206`
Replaces / bans: `om_after`, `addtimer`, `spawn` / `sleep` in effects.
Notes: the same `key` on the same owner replaces the pending timer; never store the returned id, use a key. Helpers: `cancel_after` (`code/engine/time/after.dm:69`), `after_pending` (`code/engine/time/after.dm:78`), `after_left`, `after_unique`, `after_if_alive`.
`CLOCK_OWN` pauses with stasis, `CLOCK_WORLD` is real time. An owner taken out of the world (a saved exterior page's movables) holds its world-clock timers with `world_timers_hold(E)` (`code/engine/time/after.dm:107`): one that comes due meanwhile is kept, not run, and `world_timers_release(E)` (`code/engine/time/after.dm:117`) delivers each at once when the owner is back (its own-clock timers pause with `STAT_SUSPENDED`). No timer runs on an object that is not in the world. Datum arguments in `with =` are captured as tokens; a gone argument arrives as null and the call is dropped and logged unless `keeps_dead = TRUE`.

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
Example: `op("link_scanner", tool(TOOL_MULTITOOL), label("Link"), wait(0), then(PROC_REF(multitool_link)))`, `code/content/machinery/adv_med.dm:264`
Replaces / bans: `do_after`, `sleep` in effects; the task engine (gone).
Notes: `then` is also the handler wrapper in `every`, `after_init`, `on_notice` and `on_change`. `wait_until(until =)` is the unbounded form.

#### `job(owner, step, budget = 10, then =, idle_budget = 0)`
Need: long work that must yield the tick, in chunks.
Defined: `code/engine/kernel/jobs.dm:41`

`job_cursor(owner, slice, cursor, one_per_pass = TRUE)` gives the scheduler a boundary between construction stages. `budget` is a percentage of the tick. `idle_budget` (both forms) is the larger share a run takes in a tick with room (`job_room_for_idle()`: the kernel is not shedding and no player's input is queued); the caller decides whether the work may take it (the level teardown passes it only while no player is on the level). While a step runs, `Kernel.current_ticklimit` is the run's limit, so a step that walks a list stops with `KERNEL_OVER_BUDGET`; a pass that reaches its limit with work left yields, and the leftover phase lends the jobs what the tick has spare. `batch_writes = TRUE` scopes a state and relation batch to each individual synchronous slice. Do not defer reads needed by an in-progress step. Immediate mode runs through completion.

Late join equipment uses that cursor in `code/content/mob/new_player/new_player.dm`. A job may set `private_join_wear = TRUE` only when it uses ordinary job equipment and its base slots can be worn without a client, mind, location or bank account. Keep custom equip overrides synchronous. A nonempty player loadout always gets first slot choice. The shared outfit declaration produces a per-join `base_wear_plan` in `code/content/outfits/outfit.dm`. Never store a join cursor on the declaration.
Example: `job(src, TYPE_PROC_REF(/datum/map_load, run_step), 20, TYPE_PROC_REF(/datum/map_load, finished))`, `code/content/maps/map_load.dm:125`
Replaces / bans: `stoplag`, `INVOKE_ASYNC`.
Notes: the step is `x(datum/act/timer/A)` and returns `JOB_MORE` or `JOB_DONE`.

#### Scheduler record and the deadline wheel (engine, not written by content)
Need: know what `after` / `every` sit on.
Defined: `/datum/scheduler_record` at `code/engine/time/records.dm:14`; wheel at `code/engine/time/deadlines.dm:13`
Example: not called by content.
Replaces / bans: `om_rec`, `om_sched`, `om_live_sched` (renamed `sched_rec`, `home_scheduler`, `live_scheduler`).
Notes: one wheel deadline per owner; timers are rows in the owner's record. A wheel entry names the record by its handle (`handle_of`), so a torn-down owner's entries resolve to nothing and hold no record. The record names its owner by handle too, read by `sched_resolve()` (`code/engine/time/records.dm`): a slot number, or a turf's text handle through `resolve_handle_keyed()`, so a turf's `after()` and `every()` run; a turf record from before its level or backing slot was released names nobody (its timers never run on the next occupant) and `scheduler_record_of()` replaces it. Keyed timers (`after(key =)`) are `rec.timer_keys`, a lazy field of the same record. The `att*` lists are null until the first behaviour attaches. A latent collapse carries the thing's own-clock timers on its entry (`timers_export()`) and the materialized thing re-arms them (`timers_import()`); a world-clock keyed timer blocks the collapse. Per-entity-frame sequences (mob Life) are `code/engine/kernel/sequence.dm`.

## 8. Events, input and reactions

#### Input: `click_on()`, `double_click_on()`, `drag_onto()`, `drag_over()`, `hover()`, `tooltip()`
Need: react to mouse input. One path: only `code/engine/kernel/entry.dm` overrides BYOND's `Click`, `DblClick`, `MouseDrop` and the other mouse procs; it reads `usr` once and builds a typed `/datum/input_event`.
Defined: `code/engine/lifeforms/input.dm:27`; `input_submit` at `code/engine/kernel/inbox.dm:631`; `input_resolving` at `code/engine/kernel/inbox.dm:637`
Example: `click_on(PROC_REF(dir_clicked))`, `code/content/admin/verbs/buildmode.dm:72`; `drag_onto(PROC_REF(rig_dragged))`, `code/content/clothing/spacesuits/rig/rig.dm:119`
Replaces / bans: any native mouse-proc override (`mouse_override`, hard ban, generated code included).
Notes: handler `x(datum/act/input/A)` with `A.actor`, `A.over`, `A.entered`, `A.params`. `input_resolving()` names the `/datum/input_event` whose resolve() is running now (null from a timer, an AI or server code; an input resolved inside another puts the outer one back): code that must redo "what the player just did" later keeps that event and hands it to `input_submit()` again, which re-runs every requirement (the Ask replay, `code/content/vore/prefs/pref_ask.dm`). `INPUT_FALLTHROUGH` (`code/defines/engine/declare/lifeforms.dm:105`) sends the input on to default handling. A subtype re-declaring the form replaces the parent's entry; override the parent's handler and call `..()` to extend. A plain click on a type that declares its own `double_click_on()` (not its `click_on()` handler again) is held for `INPUT_DOUBLE_CLICK_WINDOW` and dropped when the DblClick on it is taken by that entry, so a double click never does the single click's work too; any other click resolves at once. A real client sends one double click as Click, DblClick, Click: the trailing Click on such a type is dropped as the double click's own (`SSinput.take_double_tail()`). `double_click_on(PROC_REF(x), via = PROC_REF(y))` makes a stand-in (a HUD inventory slot, a cell grid piece) whose `y(mob/actor)` names the atom it stands for: its click is held only when that atom tells a double click apart, and `x` forwards the double click to it.

#### `ACTION(name, fields..., FIXED, notice =)` and `ACT_ATTEMPT(E, token, args)`, `act_done(A)`, `act_cancel(A)`
Use `mended as num` or `label as text` for scalar action fields so the act, notice and parameters carry the same type.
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

For character setup use `/datum/preferences/proc/queue_subject_preview` in `code/content/client/preferences.dm`. Supply a private mannequin with its redraw target or a frozen appearance. Keep generation checks on delivery and let the browser compose the backdrop. See `doc/rewrite/proposals/ui_sync_rendering.md`.

#### `interface("Window", title =, rights =, state =, forwards =)`
Need: declare the tgui window a type opens.
Defined: `code/engine/parts/part.dm:1021`
Example: `interface("AccessViewer", title = "Access Viewer", rights = R_DEBUG)`, `code/content/admin/access_viewer.dm:10`
Replaces / bans: `DECLARE_UI`, `DECLARE_UI_STATE`, `UI_ACT_FORWARD`, `UI_ACT`, `UI_DATA`, `UI_SUBACT` (all banned); `ui_window(mob/user)` (`code/library/sys/ui.dm:53`) survives only for `preinitialized = TRUE` hosts.
Notes: `interface("Foo")` maps to `tgui/packages/tgui/interfaces/<Name>.tsx` or `<Name>/index.tsx` (`tgui/packages/tgui/routes.tsx:51`). `tgui/packages/tgui/interfaces/generated/` is build output; never edit it.

For data that advances without DM writes, use native frame events or an owned `sense_heat()` or `sense_gas()` subscription. Queue changed data with `ui_push_mark(src)`. Use `ui_watch_data()` for dependencies on the viewer. When a key changes the objects a viewer watches, use `ui.watch_data(source, keys, rebind = TRUE)` on that key. A burst of replacements rebuilds subscriptions once at delivery. When the native source affects every open chart, `SStgui.refresh_interface("ShuttleControl")` queues only those viewers. See `code/content/shuttles/shuttle_console.dm` and `code/content/reagents/machinery/hot_plate.dm`. Gameplay windows have no periodic refresh pass.

#### `ui_data(datum/act/eval/A)`
Need: return the window's data (`A.actor` is the viewer, `A.holder` the holder).
Defined: `code/engine/present/outputs.dm:154`
Example: `/datum/access_viewer/ui_data(datum/act/eval/A)`, `code/content/admin/access_viewer.dm:69`
Replaces / bans: `UI_DATA`, `UI_DATA_REPLACE`.
Window publications carry `A.output_window_id` (the receiving shell or null) and `A.output_full` (a fresh baseline on open or recovery). Scope any delivery history to that shell. In the browser use `publishSnapshot` for delivery and `dispatchOptimistic` for optional temporary edits. See [UI synchronization and rendering](proposals/ui_sync_rendering.md).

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
Example: `ADMIN_VERB(change_weather, R_DEBUG|R_EVENT, "Change Weather", "Changes the current weather.", ADMIN_CATEGORY_DEBUG_EVENTS)`, `code/content/admin/verbs/debug.dm:637`
Replaces / bans: `verb_ask`, `rerun_ask`, `client_ask`, `flow_ask`, `DECLARE_VERB`.
Notes: reuse a picker with `asked.ask_child(/datum/ask_sequence/picker/vv_pick, ...)` (`code/content/prompts/sequence.dm:181`). A verb's tab is a `VERB_CAT_*` define.

#### `to_chat(target, html, type =)`, `visible_message(...)`, `says(MSG(x))` and `begins(MSG(x))`
Need: tell a player something; broadcast a sight or sound message; op feedback text.
Defined: `to_chat` at `code/library/ui/tgchat/to_chat.dm:67`, `visible_message` at `code/domains/world_model/atom/atom.dm:446`, `says` at `code/engine/parts/part.dm:820`
Example: `Tar.visible_message(span_danger("[target()] bursts into flames!"))`, `code/content/admin/player_effects.dm:166`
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
Example: `Tar.injure(INJURY_BLUNT, organ_damage, our_organ, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)`, `code/content/admin/player_effects.dm:498`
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
Notes: `return_temperature` at `code/domains/atmos/gasmixtures/gas_mixture.dm:193`, `get_gases` at `code/domains/atmos/gasmixtures/gas_mixture.dm:178`. There is no `set_temperature()` on a mixture.
Gas ids are integers on the wire (`GAS_IDX`, `GAS_ID_*`, `code/defines/content/atmospherics_linda/atmos_gasses.dm:42`).

#### `register_gas_substance(key, display_name, specific_heat, molar_mass, flags, visible_as, recipe, luminosity)`
Need: register a runtime gas once, using a stable lowercase key and physical properties in J/mol/K and kg/mol.
Defined: `code/domains/atmos/gasmixtures/gas_types.dm:80`
Example: `register_gas_substance("lab.mist", "Lab mist", 40, 0.05, XGM_GAS_CONTAMINANT, /datum/gas/water_vapor)`.
Notes: Returns a local index or null for an invalid or conflicting definition. The final four arguments are optional. A visible gas shares a built-in cloud's overlay and visibility threshold. Luminosity ranges from 0 to 3. A nonempty recipe is a player discovery, saved by `/datum/persistent/gas_discoveries`. Use `gas_definition(key)` and `restore_gas_definition(record)` at serialization boundaries. Save the key from `gas_uid(id)`, never a local index or a filter handle.
Replaces / bans: Adding a new compiled gas id for an engineered gas. `GAS_ID_COUNT` counts only the original builtins. `get_gases()` uses type paths for builtins and canonical text for runtime substances. `gas_substance(id)` returns the same metadata layout for both.

#### `gas_filter_mask(gases, exclude, include_flags)`
Need: select species for scrubbers and filters, including future user discoveries.
Defined: `code/domains/atmos/gasmixtures/gas_types.dm:157`
Example: `gas_filter_mask(list(GAS_CO2), include_flags = XGM_GAS_CONTAMINANT)` includes carbon dioxide and every synthetic contaminant.
Replaces / bans: Shifting a bit by a runtime species index. Pass selectors unchanged to transfer/device calls. Zero retains the call's original semantics.

#### `gas_sample(air)` and `read_gas_mixtures(list)`
Need: one call for pressure, temperature, volume, heat capacity and the present species. Use `gas_sample(air)` for a sparse snapshot or `read_gas_levels(mixtures, gases)` for selected species in bulk. The fixed-width `read_gas_mixtures(list)` columns contain builtins only.
Defined: `code/domains/atmos/gas.dm:61`
Example: `var/datum/gas_sample/S = gas_sample(environment)`, `code/content/machinery/air_alarm.dm:473`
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

#### `pipe_step(source, direction)`, `rust_pipe_port_socket(index)`
Need: find a pipe machine's neighbour, and say where its ports open so a dock can pair them.
Defined: `code/domains/atmos/atmospherics.dm:152`; sockets at `code/domains/atmos/rust_pipenets.dm:134`
Example: `for(var/obj/machinery/atmospherics/target in pipe_step(src, node1_dir))`, and `STANDARD_ATMOS_CHOOSE_NODE` (`code/defines/library/construction.dm:85`)
Replaces / bans: `get_step()` in pipe node discovery (in the runtime it walks a dock seam, so a closed hatch decided pipe connectivity).
Notes: a port's turf and socket (open directions, piping layer, `connect_types`) go to Rust with the port itself (`vg_pipe_upsert`); a machine type says where its ports open with `rust_pipe_port_dirs(index)` (an `UP` or `DOWN` end, the upward and downward pipes' vertical ends, packs on its own bit, `VG_PIPE_SOCKET_UP`/`VG_PIPE_SOCKET_DOWN`, and pairs across a vertical seam link; the family takes six bits). The dock transaction (`set_ship_links`, `verdigris/ffi/src/world.rs`) pairs facing ends of one family and layer across each docked face, holds DM's edges across a sealed hull face until it lifts, and splits on undock, abort or deletion; DM hears `NATIVE_NOTICE_PIPE_DOCK` and `SSair.rust_apply_dock_ends()` (`code/domains/atmos/rust_pipenets.dm:304`) marks the paired ends joined, not leaking. See `doc/rewrite/proposals/local_grids.md`.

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
Airborne chemistry uses `vent_vapour_at` and `airborne_species` in `code/domains/world_model/reagents/vapour.dm`. Read the immutable component ratios through `airborne_formula`. Use `XGM_GAS_AEROSOL` for droplets transported without ideal gas pressure. Phase rules live in `code/domains/atmos/ssair.dm`. See `doc/rewrite/proposals/unified_matter.md`.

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
Defined: `add_reagent` at `code/domains/world_model/reagents/holder.dm:178`, `remove_reagent` at `code/domains/world_model/reagents/holder.dm:274`, `trans_to_holder` at `code/domains/world_model/reagents/holder.dm:379`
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
Defined: `code/content/expedition/expedition_controller.dm:526`, `code/content/flight_operations/flight_controller.dm:4`
Example: `SSflight.register_vessel(ship)`, `SSflight.create_plan(vessel, destination)`, `code/content/flight_operations/api.dm:7`
Replaces / bans: `GLOB.expedition_service` and `GLOB.flight_service` (gone).
Notes: expedition sequence `plot_for_vessel`, `generate_site`, `materialize_site`, `release_site` (`code/content/expedition/api.dm:150`). Z-levels come from `load_new_z` (`code/content/maps/map_template.dm:136`). A station's levels and lifecycle have one owner, `/datum/expedition_station` (`code/content/expedition/expedition_station.dm:13`), from `reserve_station()` to `reclaim_station()`: reserved, building, active, closing, detached, reclaimed. An unpublished station is retired with `cancel_station()` / `abort_station()` from any of the first two states; `release_site(site, reason, force)` retires a published one (occupants, closure, detachment, reclamation) and returns FALSE when a protected mob cannot be placed, a flight is inbound or a player-built ship is docked (`force` undocks it and the release is refused until it has left). Levels return to the pool only in `reclaim_station()`, all decks together. Do not add a second count of pending or reserved levels: read `levels_in_use()` and `stack_extending()`. Saving and restoring a station (phase 7 of [generated_station_regions.md](proposals/generated_station_regions.md); RustyDream only, off by default: world param `rustydream-region-persist=1` with `BWORLD_REGION_PERSIST=1` and `BWORLD_REGION_SAVES`): `release_site(site, reason, force, save_as)` asks the runtime's one-region save (`runtime/crates/bworld/src/region_persist.rs`) through `save_station(station, name)` once the station is closing and its protected occupants are off (a player's body is never in a save); the teardown waits for the answer (`/datum/expedition_teardown_job/await_station_save()`) and the deck's bulk retirement is queued only after it (`queue_bulk_retirement(z)`; `retire_level_workers(z, hold_bulk)`), and the answer is `station.save_result`. `restore_station(name)` restores a save onto a fresh reserved level; the station stays `building` (its site, destination, engine slots and native handles are not rebound) until `end_restored_station(station, why, made)` pools it. Outside the runtime every call refuses with `region_persist_refusal()`'s reason, logged, and changes nothing. One deck only (the runtime has no call that groups a station's decks into one region). Do not save a station through the exterior route's page files (`mapping_exterior_disk.dm`): that is the route's DM serializer, a second mechanism.

#### `mob_is_protected(M)`
Need: decide whether a bulk removal (a level wipe, a batched destroy, an evacuation) must spare a mob.
Defined: `code/library/lifecycle/protected.dm:10`
Example: `if(mob_is_protected(M)) continue`, `code/library/lifecycle/batch.dm`
Replaces / bans: a local `M.client` or `M.client || M.ckey || M.mind` test in a wipe or destroy path.
Notes: true for a player's body, connected or not. A held mob has no `z`: find occupants with `get_z(M)` (`SSexpedition.protected_mobs_on(levels)`).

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

### Levels, decks and space (the spatial contract)

The mapping system's queries with explicit physical semantics ([continuous_space.md](proposals/continuous_space.md), step 1). They stand beside the old multi-z helpers
(`HasAbove()`, `GetAbove()`, `GetConnectedZlevels()` in `code/content/multiz/basic.dm`, `touch_map_edge()`); the multi-z helpers now answer from `deck_above()`/`deck_below()` (step 4), so their 170-odd callers follow the logical links; new code that asks "is this
the same place", "what deck is above" or "what lies past this edge" uses these. Nothing is stored: every answer is derived from the facts their own writers keep
(the level links of `link_level_up()`, SSexpedition's sites, the map's `station_levels` and `zlevels`, the overmap sectors, `GLOB.map_templates_loaded`).
Do not add a second table of decks or spaces.

#### `level_identity(z, links =)` (on `SSmapping`) and `/datum/level_identity`
Need: which space (physical coordinate domain), frame and deck a level is, and its elevation, without reading meaning into z numbers.
Defined: `code/world/systems/mapping_api.dm:330`, the record at `code/world/systems/mapping_api.dm:132`
Example: `var/datum/level_identity/here = SSmapping.level_identity(z)`, `code/tests/unit_tests/spatial_contract_tests.dm:21`
Replaces / bans: nothing yet; `AreConnectedZLevels()` and z comparisons stay until their callers move.
Notes: null for a level no map fact names (an empty pooled level). The owner is asked in order (`LEVEL_OWNER_*`): an expedition site, the station's levels, an overmap sector, a backing level of the live exterior route (its space is the route's), a loaded template (the map loader's per-level record, `template_level_name()`: two loads of one template are two spaces, keyed `template:<name>@<bottom level>`), an authored map level. One frame per deck stack, identity transform; `deck` counts from 1 at the bottom through the links, `elevation` is decks above the bottom deck. A made value, never stored. Stable across `relation_drop_z()`. `links` (an alist of lower level = upper level) resolves through that table instead of the live links.

#### `deck_above(z, links =)`, `deck_below(z, links =)`, `deck_stack(z, links =)` (on `SSmapping`)
Need: the deck above or below a level, or the levels of its frame, through the logical links (not `z + 1`).
Defined: `code/world/systems/mapping_api.dm:168`, `deck_below` at `code/world/systems/mapping_api.dm:183`, `deck_stack` at `code/world/systems/mapping_api.dm:271`
Example: `var/up = SSmapping.deck_above(z)`, `code/tests/unit_tests/spatial_contract_tests.dm:10`
Replaces / bans: `z + 1`/`z - 1` and `get_step(T, UP)` for a level's neighbour. `HasAbove()`, `HasBelow()`, `GetAbove()`, `GetBelow()` (`code/content/multiz/basic.dm:22`) and `GetConnectedZlevels()` (`code/content/multiz/basic.dm:43`) are built on it, so they agree on every level; the census lists a raw `get_step(UP)`/`get_step(DOWN)` that leaves the links (`SPATIAL_POLICY_VERTICAL`).
Notes: `deck_above()` is the one place that reads what an entry of `z_links_up` or `deck_links` means. Null for no link or a z outside the world. A loop in a `links` table stops at the first repeat.

#### `link_decks(lower, upper, dx, dy)`, `vertical_turf(T, dir)`, `deck_shift(z, dir)`, `decks_between(za, zb)` (on `SSmapping`), `deck_dz(za, zb)`, `deck_dz_of(A, B)`
Need: two decks joined that are not neighbouring levels or whose origins differ; the turf over or under a turf; which of two levels is higher.
Defined: `code/world/systems/mapping_api.dm:61`, `vertical_turf` at `code/world/systems/mapping_api.dm:216`, `deck_shift` at `code/world/systems/mapping_api.dm:201`, `decks_between` at `code/world/systems/mapping_api.dm:229`, `deck_dz` at `code/world/systems/mapping_api.dm:250`, `deck_dz_of` at `code/world/systems/mapping_api.dm:256`; the table `deck_links` on `/datum/system/mapping` (`code/world/systems/mapping.dm`)
Example: `SSmapping.link_decks(lower, upper, dx, dy)`, `code/tests/unit_tests/exterior_vertical_tests.dm:31` (then `GetAbove()` of x, y on lower is x + dx, y + dy on upper)
Replaces / bans: `locate(T.x, T.y, deck_above(T.z))` for the turf over a turf (write `vertical_turf()` or `GetAbove()`); `A.z < B.z` / `A.z > B.z` to mean "below" / "above" (write `deck_dz()` or `deck_dz_of()`); a multi-deck allocation that must be contiguous levels.
Notes: a link that is "the next level, no shift" stays a `z_links_up` entry (`link_level_up()`); any other is a `deck_links` row `lower = list(upper, dx, dy)`, the cell over lower's x, y being upper's x + dx, y + dy. Each level has one deck above and one below: linking parts the old links; a loop is refused (logged). `level_identity()` gives each deck its `origin_x`/`origin_y` (the sum of the shifts below it) and `displacement()` measures through them. `vertical_turf()` (and so `GetAbove()`/`GetBelow()`) reads only the links, a pure query that requirements may read reactively: from a page of the live exterior route (a backing level, linked to nothing) it is null. Up or down from a page is `edge_target()`'s (the canonical cell one deck up or down, `exterior_route.vertical_cell()`, unresolved while that page is not resident), and a move asks `exterior_vertical_step()`, which requests the page. Gas and heat follow the same table (`push_z_links()` sends `vg_set_z_link_table()`: per level the up and down level and shift), and a cable's up or down end reaches the shifted cell (`power_shape()` sends the shift). A route refuses decks linked with a shift (its canonical cells are each deck's own x, y). The expedition generator takes any free levels for a multi-deck station (`expedition_station_levels()`, a contiguous run first so a contiguous pool builds what it always built) and joins its decks bottom to top with `link_decks()` (`link_station_decks()`, parted by `unlink_station_decks()` on release or retirement, both refreshing the atmos traits; `code/content/expedition/expedition_station.dm`): deck order is the order of `station.levels`, never the level numbers.


#### `same_space(A, B)` and `displacement(A, B)` (on `SSmapping`)
Need: whether two atoms are in one physical space, and B's position from A in tiles and decks.
Defined: `code/world/systems/mapping_api.dm:349`, `displacement` at `code/world/systems/mapping_api.dm:364`
Example: `TEST_ASSERT_NULL(SSmapping.displacement(T, other), "no displacement into another space")`, `code/tests/unit_tests/spatial_contract_tests.dm:76`
Replaces / bans: nothing yet; a `get_dist()` between atoms that may be on different levels is the old form.
Notes: `displacement()` returns `list(dx, dy, decks up)` or null: off the map, an unidentified level, another space, or another frame of the space (no transform between frames is authored yet). Unknown is FALSE / null, never a distance. Two turfs of the live exterior route (its anchor deck and its pages) are one space and one frame: their displacement is the difference of their canonical cells (`cell_delta()`), whatever backing level holds them; past 2^24 cells it saturates and a fourth entry, TRUE, says so.

#### `edge_kind(T, dir)`, `edge_target(T, dir)` (on `SSmapping`) and `SPATIAL_EDGE_*`
Need: what lies across one edge of a turf (continuous, sealed, a portal, mission-governed, a transit link, or unresolved), and the cell a known crossing lands on.
Defined: `code/world/systems/mapping_api.dm:384`, `edge_target` at `code/world/systems/mapping_api.dm:399`, the values at `code/defines/content/map.dm:18`
Example: `SSmapping.edge_kind(corner, WEST)` is `SPATIAL_EDGE_SEALED` on a sealed level, `code/tests/unit_tests/spatial_contract_tests.dm:45`
Replaces / bans: nothing; crossing still goes through `touch_map_edge()` and the movement code until a replacement route lands.
Notes: one resolution for every edge (step 4): `edge_target()` returns `list(kind, turf or null)` and `edge_kind()` is its first entry; the turf is set only for `CONTINUOUS` and `PORTAL` (up and down land on `vertical_turf()`, or from an exterior page on `vertical_cell()`). No value is 0, and only `SPATIAL_EDGE_CONTINUOUS` is a known way through. A world edge with no physical continuation where the map deliberately runs its overmap or randomized transit (`touch_map_edge()`) is `SPATIAL_EDGE_TRANSIT`, a named link whose place its policy picks (never a physical continuation); an expedition site's edge is `MISSION`; any other is `UNRESOLVED`. On the live exterior route the next cell is resolved through the route: `CONTINUOUS` where its page is resident, `UNRESOLVED` where it is not (a page to request, never clear). A cardinal step onto another backing level (a dock seam) is `PORTAL`. Up or down lands on `vertical_turf()` (from a page, on the canonical cell of the deck above or below); with no linked deck (or past a route's top or bottom deck) it is `SEALED`; from a page whose deck above or below is not resident it is `UNRESOLVED`. `spatial_edge_name(kind)` names a value.

#### `spatial_census()` (on `SSmapping`)
Need: run the new queries beside the old helpers over the loaded map and list every disagreement by physical policy.
Defined: `code/world/systems/mapping_census.dm:47`
Example: `var/list/rows /*: list(/datum/spatial_disagreement) */ = SSmapping.spatial_census()`, `code/tests/unit_tests/spatial_contract_tests.dm:28`
Replaces / bans: nothing.
Notes: admin (callproc) or test only, never per tick. Compares `HasAbove()`/`HasBelow()`/`GetAbove()`/`GetBelow()`, the atmos `multiz_levels` traits, `GetConnectedZlevels()`, `get_map_levels()`, expedition `deck_levels`, `touch_map_edge()` (as `legacy_edge_outcome(T)`) and the dock seam rule of `/turf/Adjacent()`. Returns `/datum/spatial_disagreement` rows (`policy` is a `SPATIAL_POLICY_*`) and logs each with `log_world("SPATIAL CENSUS: ...")` plus a summary line.

#### `lease_backing_slot(purpose, span, budget, holder)`, `release_backing_slot(lease, force)` (on `SSmapping`): the backing allocator
Need: finite storage below a level (a range of turfs in a leased level) for something that must not take a whole level: an exterior page.
Defined: `code/world/systems/mapping_backing.dm:80`, `release_backing_slot` at `code/world/systems/mapping_backing.dm:157`, the lease at `code/world/systems/mapping_backing.dm:63`
Example: `SSmapping.lease_backing_slot(purpose, page_size + 2, backing_budget, P, P.key, prefer[1], prefer[2], prefer[3])`, `code/world/systems/mapping_exterior.dm:1315`
Replaces / bans: a level per player, per page or per crossing; `world.increment_max_z()` or `get_empty_zlevel()` called to hold a small area.
Notes: the one mapping-owned allocator ([continuous_space.md](proposals/continuous_space.md), "Relationships" 5). A backing level comes from the map's empty level pool (`using_map.get_empty_zlevel()`), is split into square slots (`relation_slot_split()`) and serves one reservation purpose; a purpose has a level budget and a lease past it returns null (logged, counted), never a new level. A lease carries its slot's incarnation (generation); a stale lease releases nothing. Release checks: a protected mob (`mob_is_protected()`, nested contents included) always refuses it; without `force` anything but bare vacuum refuses it; with `force` unprotected movables are deleted and turfs and areas made vacuum. Then `relation_drop_slot()` clears the slot's relation views and moves its generation on. `release_backing_levels(purpose)` hands a purpose's empty levels back to the pool. `prefer` is a slot wanted on level `prefer_z` (any level when `prefer_z` is 0); `avoid_z` is a level taken only when nothing else has room and the budget is spent (an exterior page avoids its partner page's level one deck over, so the two levels can be linked for the air: `exterior_route.preferred_slot()`). Counters `GLOB.backing_*`, every lease and release logged (`log_mapping`). SSexpedition keeps its own pool and budget. A lease that needs a new level while the kernel runs never builds it in that step: with a `waiter` (`lease_backing_slot(..., waiter)`, the route whose page asks) it returns null and starts (or joins) a `/datum/backing_build` (`backing_build_start()`), a blank `/datum/map_template/backing_level` loaded as a map load job (`/datum/map_load`, its own slices; `map_template.load_finished(M)` reports the slowest step and BYOND's one native growth step, `map_load.native_grow_ms`, counted apart because `world.increment_max_z()` cannot be split; under RustyDream the level grows in slices), and calls the route's `retry_refused()` when the level is ready or the build failed (`backing_level_built()`; a fixed callback, so the proc-ref is named where it is written). `prebuild_backing_level(purpose, span, budget, free_below, why)` starts one ahead when fewer than `free_below` slots are free. Counters `GLOB.backing_builds_started`/`_done`/`backing_build_failures`/`backing_build_waits`/`backing_prebuilds`, `backing_build_step_max_ms`, `backing_build_native_ms`/`_total_ms`.

#### `relation_drop_slot(z, slot)` and `relation_turf_generation(T)`: release discipline for one slot
Need: release one slot of a split level the way `relation_drop_z()` releases a level, so a handle or view taken on the old page never names the next one.
Defined: `code/engine/refs/z_release.dm:136`, `relation_turf_generation` at `code/engine/refs/z_release.dm:123`, `relation_slot_split` at `code/engine/refs/z_release.dm:71`
Example: `var/views = relation_drop_slot(lease.z, lease.slot)`, `code/world/systems/mapping_backing.dm:169`
Replaces / bans: releasing a whole level to recycle part of it.
Notes: a turf handle on a split level carries the level's generation plus 4096 times its slot's (`handle_keyed_of()`, `resolve_handle_keyed()`); splitting releases the level first, so no generation-less handle names a turf of a split level. The views are dropped through the level's turf index (`rel_drop_turfs_in()`), never by walking the slot.

#### `start_exterior_route(type, sync_loads, anchor, size, deck_levels)`, `stop_exterior_route(force)` (on `SSmapping`) and `/datum/exterior_route`
Need: continuous space past a map edge: a deck's edge continues into sparse pages of vacuum leased as they are needed, with a fixed destination on one of them ([continuous_space.md](proposals/continuous_space.md) step 2).
Defined: `code/world/systems/mapping_exterior.dm:2267`, `stop_exterior_route` at `code/world/systems/mapping_exterior.dm:2285`, the route at `code/world/systems/mapping_exterior.dm:459`
Example: when the `CONTINUOUS_EXTERIOR` config flag is on, `start_exterior_route(using_map.exterior_route_type, sync_loads = TRUE)`, `code/world/systems/mapping.dm:67`; the Southern Cross route is `/datum/exterior_route/southern_cross` in `maps/southern_cross/southern_cross_defines.dm`
Replaces / bans: nothing yet: opt-in (config `CONTINUOUS_EXTERIOR`, off by default; with no route the old edge handling is unchanged). Retiring `touch_map_edge()` transit is step 6.
Notes: canonical cells are the anchor deck's x, y; the anchor owns 2..maxx-1 by 2..maxy-1, page (px, py) owns `origin + px * page_size` onward (Euclidean), and the anchor's perimeter and every slot's ring are seams, not places: one canonical cell has at most one live turf (`owner_turf()`, `canonical_of()`). A page is a backing slot (`request_page()`), vacuum at once or, for the platform's page, loaded from an existing authored map (Southern Cross: `maps/expedition/workplaces/Salvage.dmm`, three pages west). Every deck of the anchor's stack (`deck_stack()`, or `deck_levels`) is on the route: each extends past its own edge onto its own pages (a page is keyed by page x, y and deck; `canonical_of()` returns `list(x, y, deck)`); vertical exterior movement stays sealed. Residency (step 5, the next entry): the sweep (`every(5 SECONDS)` while live) admits the pages within `nearby_margin` of a player, records each page's reasons (`EXTERIOR_REASON_*`) and evicts (saves) a page that no pin (player, disconnected body, motion (a fired projectile included), kept step, explicit lease, a player within `keep_margin`, a callback due within `callback_horizon` (`pending_callbacks()`; a turf's own timers are carried with its save, not a pin), a structure joined across a seam) has held for `idle_grace`; occupants, machinery, construction and property are saved with it. Stopping is refused while a protected mob is on a page, and unforced while saves hold content that is not in their files (with a `disk_root` an unforced stop first saves every page that may leave to its file); `force` deletes the pages' and saves' unprotected contents. Admin: `SSmapping.start_exterior_route(/datum/exterior_route/southern_cross)` by callproc.

#### `request_page()`, `evict_page(P, why, now, start)`, `/datum/exterior_page_save`, `generated_cells()` (on `/datum/exterior_route`): streaming pages
Need: exterior pages resident only while something needs them, within a budget, leaving residency saved and coming back exactly (or, never touched, made again from their seed) ([continuous_space.md](proposals/continuous_space.md) step 5).
Defined: `code/world/systems/mapping_exterior.dm:1263`, `evict_page` at `code/world/systems/mapping_streaming.dm:489`, the save at `code/world/systems/mapping_streaming.dm:77`, admission at `code/world/systems/mapping_streaming.dm:286`, `generated_cells` at `code/world/systems/mapping_streaming.dm:181`, `evict_lru` at `code/world/systems/mapping_streaming.dm:351`, the interest set `wanted_pages` at `code/world/systems/mapping_streaming.dm:248`, the joined group `joined_group` at `code/world/systems/mapping_streaming.dm:468`, the coordinate guard `coord_refusal` at `code/world/systems/mapping_streaming.dm:220`, a busy mob `mob_activity` at `code/world/systems/mapping_streaming.dm:227`, the retry `retry_refused` at `code/world/systems/mapping_streaming.dm:385`, a slice fault `work_fault` at `code/world/systems/mapping_streaming.dm:687`, the links at a save's edge `cut_group_links` at `code/world/systems/mapping_streaming.dm:1241`, the slice costs `slice_distribution` at `code/world/systems/mapping_streaming.dm:1548`, the counters line `exterior_streaming_summary` at `code/world/systems/mapping_streaming.dm:1566`
Example: `TEST_ASSERT(R.evict_page(P, "test"), "the page leaves residency")` then `R.request_page(-1, 1, "test")` restores it, `code/tests/unit_tests/exterior_streaming_tests.dm`
Replaces / bans: releasing a page with content (`release_page(P, TRUE)` deletes it; only a stopped route does that); a second save or snapshot form for exterior content; a per-page timer for eviction (the residency sweep evicts).
Notes: a page is admitted by a step, throw or shot that needs it (`request_page()`) or ahead of a player (`nearby_margin`), kept within `keep_margin` (hysteresis), and past `resident_budget` the least recently needed page nothing pins (`needed_at`) is evicted first; with every page pinned the request is refused (the move waits, counted). `evict_page()` refuses (logged, `GLOB.exterior_evict_refusals`) while a pin holds or a protected mob is anywhere on the page (`backing_protected_in()`), else the page leaves the frames and the seam connection at once (`EXTERIOR_PAGE_SAVING`: steps, throws and shots into it hold) and a `job_cursor()` (at once with the route's `sync_loads` or `now`) walks it `EXTERIOR_SLICE_CELLS` cells a slice: movables are set aside (out of the world, held by the save with their identity, own-clock timers and behaviours paused with `STAT_SUSPENDED`), cells that differ from the seed's baseline are recorded (turf type, area, air, `saved_turf_fields`, a floor's flooring, a wall's material keys) and made vacuum, and the slot is released (its incarnation moves on: handles, leases and clicks naming it are refused). Anything protected reaching a page mid-save is put on the deck, never set aside. A page that differs nowhere leaves no save. `request_page()` on a saved page restores it on whatever slot it gets (`EXTERIOR_PAGE_RESTORING`: seed cells, recorded cells, movables, suspension released); with no save, `generated_cells(px, py, deck, page_seed())` makes it (a pure function: vacuum on the base route). Saves live in memory as long as the route; a route with a `disk_root` also writes each to a file (the disk entry below), and past `memory_saves_budget` the oldest whose files hold them leave memory. As jobs, one save or restore runs at a time (`work_queue`, a restore before the waiting saves; a save one slice a kernel pass); a request for a page being saved returns it (not resident: the move waits) and restores it from that save as soon as the save ends (`wanted_back`); a route asked to stop drives every half-done save or restore to its end first (`settle_all_work()`). The air of a page is read when it begins to leave (one step) and written back when it becomes resident. Pages joined across a seam (`joined_group()`: non-vacuum cells on both sides) leave together when nothing pins any of them and come back together (a request for one leases the others, and none becomes resident before all are placed); a group joined to the deck never leaves. Once a group is saved its physical links (`physical_links`: buckles, pulls, grabs, orbits) to anything outside it are cut (logged, `GLOB.exterior_links_cut`); links inside it come back. A recorded cell keeps its area instance (by handle; the area type is the fallback, logged). Set-aside movables' world-clock timers are held (`world_timers_hold()`) and delivered when they come back. An AI mob with no player and no protection pins nothing by its timers (it is saved with its page); one that is busy, mid-action or targeting a player pins it (`EXTERIOR_REASON_ACTIVE`, `mob_activity()`); a drifting movable pins it as motion. A fault in a slice is caught (`GLOB.exterior_work_faults`): a save is rolled back in place, a restore is undone (slot released, save untouched) and retried after `EXTERIOR_RETRY_DELAY` up to `EXTERIOR_RESTORE_RETRIES` times. A request refused for the budget or by the allocator is noted (`refused`) and asked again when a page frees (`GLOB.exterior_budget_retries`). Page coordinates are wide integers (the wide entry below): a page at any coordinate up to about 2^81 is made, exactly; only a coordinate that is not a wide integer is refused (`coord_refusal()`, `GLOB.exterior_coord_refusals`). A turf's timers are carried with its save like a movable's (`carried_timers()`, re-armed by `rearm_timers()` on the restored turf with the time they had left), never a pin. A join built across a seam onto a page while it is being saved is found when the save ends (`check_mid_save_joins()`, `GLOB.exterior_mid_save_joins`) and the page is asked back at once. A mob fighting a client-less protected mob (`mob_is_protected()`) is active. Each slice runs inside the turf edit batch (`GLOB.turf_move_open`, `turf_move_finish()`), so neighbour starlight and edge work runs once per turf a slice; `slice_samples` keeps the last `EXTERIOR_SLICE_SAMPLES` slice costs and `slice_distribution(kind)` gives p50/p90/p99/max. Counters `GLOB.exterior_pages_*`, `exterior_parked`, `exterior_saved_cells`, `exterior_saved_bytes`, `exterior_save_ms`, `exterior_restore_ms`, `exterior_slice_max_ms`, `exterior_group_evictions`, `exterior_world_timers_delivered`, read by `spatial_census()`; each admission, eviction, save, restore, regeneration, refusal, retry and fault logged (`log_mapping`) with key, counts, bytes and ms. After boot the route runs its streaming as jobs (`run_async(why)`, called by SSmapping once the round runs): a request that needs a backing level not built yet waits at the seam like a request for a saving page (the build is a job; `GLOB.exterior_build_waits`) and the route prebuilds the next level when fewer than `prebuild_free_slots` slots are free; the residency sweep is a `job_cursor()` (`start_sweep(now)`, `sweep_slice()`, one sweep at a time, `GLOB.exterior_sweeps`/`_overlapped`/`exterior_sweep_slice_max_ms`); the rim of a change of the resident pages is a job (`queue_rim()`, `rim_slice()`): the seam pairs gathered a page at a time (`seam_links_of()`) and published in one verdigris call (`publish_seams(links)`), then each rim cell's glow, then its starlight, in `EXTERIOR_SLICE_MS` slices. Every streaming step's tick cost is kept by `note_slice(ms, kind, units)` (1 save, 2 restore, 3 sweep, 4 rim, 5 request; `GLOB.exterior_step_max_ms`); a slice that did one unit of work and still took `EXTERIOR_STALL_STEP_MS` (50) is the machine holding the tick, logged and counted apart (`GLOB.exterior_one_unit_stalls`, `_max_ms`), and a backing level build counts its steps over that bar (`map_load.stall_steps`, `GLOB.backing_build_steps`/`_stall_steps`). A request or a change of the resident pages over `EXTERIOR_SLOW_STEP_MS` is logged with its parts. An AI mob set aside keeps its AI home as a place (`S.parked_homes`: a cell of its page, or a canonical offset; `ai_home_of()`, `restore_home()`, falling back to its own cell, `GLOB.exterior_homes_fallen_back`). A ship's landmark (`/obj/effect/shuttle_landmark`, not simulated) is page content (`page_content()`: the generator makes only turfs, so every landmark on a page was put there by play) and leaves and comes back with its page; `landed_again()` reads its landing area again where it stands.

#### `wide_add()`, `wide_sub()`, `wide_cmp()`, `wide_text()`, `wide_parse()`, `wide_cells()` and the route's frames (`frame_of_page()`, `cell_page()`, `page_corner()`, `cell_delta()`): exact far coordinates
Need: a page coordinate of the exterior route past 2^24 (DM numbers are 32-bit floats, exact integers only below 2^24), exact sums, differences, comparisons and keys, and a cell position on a far page.
Defined: `code/world/systems/mapping_wide.dm:79`, `wide_sub` at `code/world/systems/mapping_wide.dm:96`, `wide_cmp` at `code/world/systems/mapping_wide.dm:113`, `wide_text` at `code/world/systems/mapping_wide.dm:124`, `wide_parse` at `code/world/systems/mapping_wide.dm:137`, `wide_cells` at `code/world/systems/mapping_wide.dm:176`, `frame_of_page` at `code/world/systems/mapping_exterior.dm:764`, `cell_page` at `code/world/systems/mapping_exterior.dm:783`, `page_corner` at `code/world/systems/mapping_exterior.dm:787`, `cell_delta` at `code/world/systems/mapping_exterior.dm:792`, the page key `exterior_page_key` at `code/world/systems/mapping_exterior.dm:543`
Example: `var/east_x = wide_add(page_x, 1)` then `R.cell_delta(c, ce)`, `code/tests/unit_tests/exterior_streaming_far_disk_tests.dm`
Replaces / bans: a page coordinate held in a plain number past 2^23; a page key or seed built from `"[px],[py]"` (write `exterior_page_key()`, `wide_text()`); subtracting canonical cells of two pages directly (write `cell_delta()`).
Notes: a wide integer is a plain number while its magnitude is at most 999999, else `list(high, mid, low)` in base 10^6 (each limb exact, the high one below 4 * 10^6), always normalized (`wide_norm()`), so one value has one form and one key. Text is decimal, built from limbs with fixed six-digit groups (`wide_digits6()`, no `"<prefix>[number]"` key loop). A page key is `"lead@px,py,deck"` (`exterior_page_key()`, read back by `exterior_page_key_coords()`, which refuses a wrong lead): the lead (`exterior_page_key_lead()`, below `EXTERIOR_KEY_LEAD_MOD`) changes on every one-page step, because keys that all start alike (`-` west or south of the origin, the fixed high digits of a far coordinate) held BYOND 0.7-1.2 s at every ~980th key kept (`page_keys_do_not_stall`). A canonical cell is `list(x, y, deck, frame)`: frame 0 is the deck's own frame (pages within `near_pages` of the origin, cells below 2^22); a far page is numbered in the frame of its 1000 x 1000 page region (`frame_of_page()`, interned per route, logged), its cells local to the region. `cell_delta(a, b)` is `list(dx, dy, saturated)`: exact whenever the true difference fits a float, else clamped to +-2^24 with `saturated` set; `SSmapping.displacement()` and `exterior_frame_delta()` append TRUE when saturated. Seeds hash the decimal text of every limb (`page_seed()`). The map feed's frame rows (`frame_row()`) carry a page's first cell local to its frame and the frame's base page as limbs; the runtime seam window rebuilds the exact cell in i128 (`base * page_size + local`), so a client on a page at any distance sees across page and region seams.

#### `disk_root`, `disk_write()`, `disk_load()`, `disk_enforce()`, `disk_persist_all()` (on `/datum/exterior_route`): exterior pages on disk
Need: a saved exterior page that survives the route stopping and a world restart, within a size and an age cap.
Defined: `code/world/systems/mapping_exterior_disk.dm:53`, `disk_write` at `code/world/systems/mapping_exterior_disk.dm:607`, `disk_load` at `code/world/systems/mapping_exterior_disk.dm:727`, `disk_enforce` at `code/world/systems/mapping_exterior_disk.dm:138`, `disk_persist_all` at `code/world/systems/mapping_exterior_disk.dm:857`, `disk_open` at `code/world/systems/mapping_exterior_disk.dm:93`, `disk_pressure_refusal` at `code/world/systems/mapping_exterior_disk.dm:679`, `disk_retry_writes` at `code/world/systems/mapping_exterior_disk.dm:689`, `disk_world_timers` at `code/world/systems/mapping_exterior_disk.dm:435`, `disk_subtree` at `code/world/systems/mapping_exterior_disk.dm:401`
Example: `/datum/exterior_route/southern_cross` sets `disk_root = "data/persistent/exterior/"`, `maps/southern_cross/southern_cross_defines.dm`; tests `code/tests/unit_tests/exterior_streaming_far_disk_tests.dm`
Replaces / bans: a second file, savefile or SQL form for exterior content; writing a page anywhere but its save's end.
Notes: the round persistence form (`/datum/persistent`: one JSON document per record under `data/persistent/`, `json_encode()` + `rustg_file_write()`, read with `rustg_file_read()` + `try_parse_json()`); off while `persistence_disabled`. One file a page, `[disk_root][md5(space_id) 12 hex]/[key, "_" for ","].json`, format `EXTERIOR_DISK_FORMAT`; movables are `state_serialize(AM, STATE_FULL)` blobs (the state layer's declared, versioned records) with the timers of the thing and of everything inside it (time left, handler as `{"#proc": path}`, plain arguments, key, clock, and the child id of the thing inside the blob: `disk_subtree()`, re-armed on the same thing of the remade object by `disk_child()`): own-clock ones as paused, world-clock ones (unkeyed or keyed, on the global owner by handle: `disk_world_timers()`) as they stand when the record is written. What does not serialise (a mob or a thing holding one: the state serializer refuses mobs; an argument that is not plain data) is listed in the record's `kept`, logged, counted (`GLOB.exterior_disk_kept`) and its save stays in memory. A failed or capped write keeps the save in memory (`unwritten`, `EXTERIOR_UNWRITTEN_*`; a failed one retried every `EXTERIOR_WRITE_RETRY_DELAY` by `disk_retry_writes()`), and with `unwritten_saves_budget` such saves a request for a page that has no save in memory is refused (`disk_pressure_refusal()`, logged, `GLOB.exterior_disk_backpressure`) and asked again once writes succeed: back-pressure instead of unbounded memory. Written once when a save ends (at most `EXTERIOR_DISK_FILE_MAX` bytes), read on demand when a page with a file and no save is asked for, its movables made in restore slices (`EXTERIOR_WORK_LOAD`); a restored page's file is deleted. Another format is discarded, a corrupt or mismatched file is a failed load (both logged, counted, deleted, the page made from its seed). Caps `disk_budget_bytes` and `disk_max_age_minutes`, oldest first, after every write and at `disk_open()`; the index (`index.json`) is rebuilt from the directory when missing. An unforced stop and the world's shutdown (`/datum/system/mapping/on_shutdown()`) save every page that may leave to its file. Counters `GLOB.exterior_disk_*`. A creature goes to the file not as itself (the state serializer refuses every mob, and a creature's body, AI brain, faction and owned diseases do not round-trip) but as a declared respawn record (`disk_respawn_record()`, `"#respawn" = EXTERIOR_RESPAWN_VERSION`): type, cell, name and real name, the values its `rolls()` gave it, facing, faction when not its type's, each whole-body affliction (type, severity, load) and its AI home; `disk_respawn()` makes the type again through `make_build()` with those values (like a map edit), parks it in the save and logs what is not carried (AI targets, memory and timers, owned datums). Only an alive, unprotected `/mob/living/simple_mob` holding nothing but its type's own empty parts is written so (`disk_respawn_refusal()`); any other mob keeps its page's save in memory, counted (`disk_keep()`, `GLOB.exterior_disk_kept`). Counters `GLOB.exterior_disk_respawns`, `exterior_disk_respawn_failures`. The serializer itself is unchanged for every caller.

#### `exterior_ship_plan(S, destination)`, `exterior_ship_arrival_refusal(S, destination)`, `exterior_ship_plan_end(S, why)`: ships on the exterior route
Need: a DM shuttle's landmark jump onto exterior pages: the pages under its footprint resident before it arrives, and no footprint across a seam.
Defined: `code/world/systems/mapping_exterior.dm:2470`, `exterior_ship_arrival_refusal` at `code/world/systems/mapping_exterior.dm:2477`, `exterior_ship_plan_end` at `code/world/systems/mapping_exterior.dm:2484`, the plan `/datum/exterior_flight_plan` at `code/world/systems/mapping_exterior.dm:2324`
Example: `var/exterior_refusal = exterior_ship_arrival_refusal(shuttle, src)` in `/obj/effect/shuttle_landmark/proc/is_valid()`, `code/content/shuttles/landmarks.dm:99`; test `ship_flight_plan_waits_and_refuses_seams`, `code/tests/unit_tests/exterior_ship_streaming_tests.dm`
Replaces / bans: a timer or poll that waits for a ship's destination pages (the arrival is refused by `is_valid()`, the existing arrival-refusal path, and the jump's own retries or recovery apply); moving a ship's turfs across a seam.
Notes: `short_jump()` and `long_jump()` declare the destination (`exterior_ship_plan()`): the route makes or renews the ship's flight plan (`plan_ship()`: the pages under the footprint at the destination's canonical cell and under its one-cell rim, the deck's own cells skipped; a destination set aside with its page is found through the save) and requests every page that is not resident, so they load during the warmup. The plan is an explicit lease reason (`page_reasons()`) and the sweep admits its pages; it ends on arrival (`attempt_move()`), on `recover_departure()`, or after `EXTERIOR_FLIGHT_PLAN_TTL` (dropped by the sweep, logged). `is_valid()` refuses while a page of the plan is not resident (`GLOB.exterior_ship_waits`) and checks the footprint cell by cell (`owner_turf()` of each hull cell's canonical cell against the turf the translation would use): a cell whose live turf differs crosses a seam and is refused (`GLOB.exterior_ship_seam_refusals`), because a ship moves by turf translation within one level. Every refusal is logged (`log_shuttle`).

#### `exterior_step_target(mover, from, to, dir)`, `exterior_dist(A, B)`, `exterior_seam(A, B)`: the movement seam
Need: a step, a pull or a distance that crosses a page seam behaves as one ordinary step on the canonical grid.
Defined: `code/world/systems/mapping_exterior.dm:84`, `exterior_dist` at `code/world/systems/mapping_exterior.dm:244`, `exterior_seam` at `code/world/systems/mapping_exterior.dm:310`
Example: in `/atom/movable/Move()`, `exterior_step_target(src, oldloc, newloc, direct)`, `code/domains/world_model/atom/atoms_movable.dm:179`; in the pull follow-up, `exterior_dist(src, pulling) > 1`, `code/content/mob/living/living_movement.dm:311`
Replaces / bans: `get_dist()` between a puller and its pullee where either may be on a page.
Notes: `Move()` asks first (one `length(GLOB.exterior_route_levels)` check when no route is live): a cardinal step onto a seam or a foreign cell goes to the cell's one live turf (one Exit/Enter, one Exited/Entered, the usual `Moved()`, drift and pull; the storage z change runs `onTransitZ()` for registries keyed by storage z; no edge, transit or disposal); a step into a page that is not resident requests it and returns `EXTERIOR_STEP_REFUSED`, keeping the step (mover, origin, direction, time) until the page is resident (`resume_pending()`), never as vacuum. A thing put on a seam without a step is caught in `/turf/space/Entered()` (`exterior_seam_catch()`, counted). With no route both distance procs are `get_dist()` / FALSE.

#### `exterior_frame_delta(A, B)`, `exterior_frame_dist()`, `exterior_get_dir()`, `exterior_next_cell()`, `exterior_get_step()`, `exterior_frame_shift()`, `exterior_angle()`: geometry through the seam
Need: a direction, a next cell, a distance or an aim for something that may cross a page seam (a throw, a projectile, a pull or seat link, a sound's range), on the canonical grid instead of raw x, y, z.
Defined: `code/world/systems/mapping_exterior.dm:129`, `exterior_frame_dist` at `code/world/systems/mapping_exterior.dm:145`, `exterior_get_dir` at `code/world/systems/mapping_exterior.dm:164`, `exterior_next_cell` at `code/world/systems/mapping_exterior.dm:175`, `exterior_get_step` at `code/world/systems/mapping_exterior.dm:190`, `exterior_frame_shift` at `code/world/systems/mapping_exterior.dm:215`, `exterior_angle` at `code/world/systems/mapping_exterior.dm:226`, the trajectory's `translate_frame()` at `code/content/movement/position_point_vector.dm:185`
Example: a throw's next cell, `var/next = exterior_next_cell(AM, step_dir, AM)`, `code/content/movement/thrownthing.dm:195`; a projectile re-based after crossing, `exterior_rebase(T)`, `code/content/projectiles/projectile.dm:293`
Replaces / bans: `get_dir()`, `get_step()`, `get_dist()` and `Get_Angle()` between atoms that may be on two levels of one route deck (the callers a crossing exercises are converted; the rest are listed in continuous_space.md step 3).
Notes: `exterior_frame_delta()` is `list(dx, dy)` when A and B are on one route deck (deck or pages), else null: the caller falls back to its raw rule, so off a route and inside one grid nothing changes. `exterior_next_cell(A, dir, mover, request)` is the turf, `EXTERIOR_STEP_REFUSED` (the page is not resident; with `request` and a mover that is not a ghost it is requested first), or `get_step()` off a route. `exterior_frame_shift(from, to)` is how far a coordinate carried in `from`'s level moves when its body lands on `to` (a projectile's pixel trajectory: `/datum/point/vector/translate_frame(dx, dy, z)` keeps angle, speed and sub-tile position). A throw and a projectile that meet a page that is not resident hold (logged) and go on when it is; they are never spent on missing data. Every crossing is counted per kind (`EXTERIOR_KIND_*`: step, throw, projectile, pulled, seated, seat, ghost) in `route.crossings_by_kind` and logged.

#### `exterior_position(A)`, `exterior_level(A)`, `exterior_route.departure_refusal(mover)`: instruments and authored restraints on the route
Need: an instrument (a GPS, a distress call) that names where something is, a level-keyed lookup (`using_map.get_map_levels()`, a level's name) for something that may stand on an exterior page, and the restraints a deck's edge keeps once it is no longer the map's edge (continuous_space.md step 6).
Defined: `code/world/systems/mapping_exterior.dm:289`, `exterior_level` at `code/world/systems/mapping_exterior.dm:302`, `position_of` at `code/world/systems/mapping_exterior.dm:812`, `departure_refusal` at `code/world/systems/mapping_exterior.dm:1064`, `nuke_disk_holds` at `code/content/mob/living/living.dm:477`
Example: a locator's place, `var/list/here = gps_place(curr)` (exterior_position(), else the turf's own x, y, z) and `using_map.get_map_levels(curr_z, long_range)`, and where it sees another unit on its level, `gps_offset(my_turf, gps_turf)` (exterior_frame_delta() through the seams, else the raw offset on one z, null for another level), `code/content/items/devices/gps.dm` (the GPS window and HUD compass, the communicator's GPS and custodial locator in `code/content/items/devices/communicator/helper.dm` use these two); the distress call, `position_text()`, `code/content/items/devices/e_beacon.dm`
Replaces / bans: an instrument reading a page cell's raw `x`, `y`, `z` (backing storage no player can name), or keying a level lookup by a page's backing level.
Notes: `exterior_position(A)` is `list(x text, y text, level)` on the live route (the canonical cell, exact at any distance: frame 0 as `wide_text()`, a far frame as `page:cell` per axis; `level` is the deck's own level, also on a page), else null, where A's own coordinates are the answer. `exterior_level(A)` is that level, or A's own z. On a level placed in the route's space (the next entry) `level` is that level's own z. The route's step asks `departure_refusal()` only for a move from a fixed level's own cell (a deck's or a placed level's) to a cell no fixed level owns (a page's): a body that `nuke_disk_holds()` (a player carrying the disk in a nuclear round, the rule `touch_map_edge()` keeps at the map's edge) is held back with the same message; the step is refused and not kept, logged and counted in `GLOB.exterior_departure_refusals`. The disk itself crosses (decided 2026-12-21): a page counts as its deck's level (`check_nuke_disks()` reads `exterior_level()`), and a page holding a disk, loose or inside something, is pinned (`EXTERIOR_REASON_OBJECTIVE`, `page_reasons()`) and never evicted. When nothing refuses, `departure_offers()` offers a piloted fighter its overmap jump where the map's edge did (`/obj/mecha/combat/fighter/offer_overmap_jump()`, the existing prompt; counted in `GLOB.exterior_departure_offers`). Tracing: each native or heavy streaming step (a save or restore slice, a group's air read, a lease and admission, a rim or sweep slice, the seam publish, the vertical link push) writes a numbered `exterior trace >>` line before it runs (`trace_begin()`, `code/world/systems/mapping_streaming.dm`) and a `trace <<` line with its cost when it took `EXTERIOR_SLOW_STEP_MS` or more (`trace_end()`), so a world that stops logging names the step it stopped in.

#### `exterior_route.place_level(z, deck, ox, oy, name)`, `unplace_level(z, why)`, `fixed_level(z)`, `cell_owned()`: whole levels in the route's space
Need: an authored or generated level (the Southern Cross carrier, an expedition station's decks) beside the route's decks in one space, its edges seams onto the route's pages instead of transit or a mission edge (continuous_space.md step 6).
Defined: `code/world/systems/mapping_exterior_places.dm:20`, `unplace_level` at `code/world/systems/mapping_exterior_places.dm:81`, `site_offset` at `code/world/systems/mapping_exterior_places.dm:105`, `fixed_level` at `code/world/systems/mapping_exterior.dm:719`, `cell_owned` at `code/world/systems/mapping_exterior.dm:723`, the API wrapper `place_exterior_level` at `code/world/systems/mapping_api.dm:413`
Example: `/datum/exterior_route/southern_cross/authored_placements()` (the carrier, `maps/southern_cross/southern_cross_defines.dm`); `place_station_on_route()` from `link_station_decks()`, `code/content/expedition/expedition_station.dm`; tests `exterior/placed_level_sits_in_the_route_space`, `exterior/expedition_station_placed_beside_the_route`, `code/tests/unit_tests/exterior_production_tests.dm`
Replaces / bans: a second route or frame for a level beside the station (one route per world); treating a level beside the decks as backing storage; overmap or randomized transit at the edge of a placed level.
Notes: a placed level owns its cells 2..maxx-1 by 2..maxy-1 at canonical x + ox, y + oy of one route deck in frame 0, as a deck owns its own (`placed_owner()`, `owner_turf()`, `canonical_of()`); it is a fixed level (`fixed_level()`: never backing storage, its own grid answers steps inside it, up and down keep its own deck links), its perimeter is a seam, and no page is made over its cells (`page_wholly_owned()`, `cell_owned()` in the ship plan, the seam pairs and the coupled pages: a page joined to it is joined to "deck" and never leaves alone). `place_level()` refuses (logged, `GLOB.exterior_place_refusals`) a deck, a level placed already, a backing or another route's level, a deck the route lacks, a non-whole offset, and cells overlapping a deck's, another placed level's, a page's or a saved page's; it republishes the frames and seams (`pages_changed()`, `GLOB.exterior_placements`). The runtime's seam window reads it as one frame row whose slot is the whole level (`placed_frame_row()`: ring 1, 1, the square span, incarnation 0). Placements: the carrier north of deck 1, one page clear (`oy = maxy - 2 + page_size`); expedition stations in a row east, site i at `ox = i * (maxx - 2 + page_size)`, deck d on route deck d (decks above the route's top stay their own levels), taken out by `unlink_station_decks()`.

#### `exterior_reach(here, there, target)`, `exterior_oview1(center)`: reach and handholds through the seam
Need: whether a hand reaches across a page seam, and what a body beside a seam can hold on to.
Defined: `code/world/systems/mapping_exterior.dm:306`, `exterior_oview1` at `code/world/systems/mapping_exterior.dm:375`
Example: in `/turf/Adjacent()`, `var/through = exterior_reach(src, T0, target)`, `code/host/adjacent.dm:35`; in `Check_Dense_Object()`, `exterior_oview1(src)`, `code/content/mob/mob_movement.dm:701`
Replaces / bans: `get_dist()`/`oview(1)` adjacency for a turf on a route level.
Notes: null means "not the route's business" (no route, another space, inside one deck's own cells) and the caller's old rule runs. On the canonical grid a reach is one cell with the same border rules as mid-page (`ClickCross()` on both sides, a diagonal through either free cardinal neighbour); a seam turf is never reached. A breach at a seam leads to vacuum (every seam is `/turf/space`). `link_in_range()` (`code/engine/declare/link_state.dm:129`) measures a pull or seat link with `exterior_frame_dist()`, and `playsound()` measures a hearer's range on the canonical grid (`code/content/sound/sound.dm:53`); a sound that respects walls stops at a seam (occlusion is not traced across one).

#### `exterior_view(seen, range, center, see_invisible)`, `exterior_turfs_around(center, r)`, `exterior_deck_dist(A, B)`, `exterior_deck_within(A, B, range)`: sight, hearing, starlight and the one-deck gate through the seam
Need: who sees or hears a place beside a page seam, what a cell's one-tile surroundings are, and a distance gate that must hold across a seam (step 4).
Defined: `code/world/systems/mapping_exterior.dm:431`, `exterior_turfs_around` at `code/world/systems/mapping_exterior.dm:373`, `exterior_deck_dist` at `code/world/systems/mapping_exterior.dm:406`, `exterior_deck_within` at `code/world/systems/mapping_exterior.dm:421`, the route's `view_across()` at `code/world/systems/mapping_exterior.dm:956`
Example: in `dview()`, `. = exterior_view(., range, center, invis_flags)`, `code/host/helpers/view_range.dm:27`; in `hear()` (`code/library/helpers/game.dm:44`), after its `view()`; in `update_starlight()`, `exterior_turfs_around(src)`, `code/content/turfs/space/space.dm`; a pack's leave radius, `var/apart = exterior_deck_dist(L, lead)`, `code/domains/ai/pack/pack.dm:247`
Replaces / bans: `A.z == B.z && get_dist(A, B) <= r` and `A.z != B.z || get_dist(A, B) > r` (write `exterior_deck_within(A, B, r)`, or `exterior_deck_dist()` for the number; with no route both are that raw gate exactly, on the atoms' own z: `code/world/systems/mapping_exterior.dm:376`), `RANGE_TURFS(1, T)`/`orange(T, 1)` for a turf's neighbours where the turf may be beside a seam, a per-caller view fix.
Notes: off a route each is exactly the old form (one `length(GLOB.exterior_route_levels)` check). `exterior_view()` returns BYOND's list unchanged while the window lies inside the center's own grid; beside a seam it drops what the raw cells past that grid hold and adds each canonical cell past it whose live turf is resident and whose canonical line from the center crosses no opaque or unknown cell, with its contents `see_invisible` sees. Darkness is ignored, as `dview()`/`hear()` ignore it. Light sources cross a seam on their own: beside a port the Rust sight walk reads a seam window (`verdigris/core/src/propagate/window.rs`, the grid's one seam set), the reach key gets a fourth section of window offsets and DM keys that reach by turf (`glow_reach[T] = list(dx, dy)`, `glow_seam`, `code/content/lighting/client_shadow.dm`), so the falloff is the window offset's; the route reconsiders the lights either side of a seam when a page comes or goes. Through `dview()` and `hear()` it reaches `visible_message()`, `audible_message()`, `say`, emotes and `get_mobs_in_view()`; `can_see()` (`code/host/helpers/atom_queries.dm:27`) walks `exterior_get_step()`. Counted in `GLOB.exterior_view_crossings`, the first `EXTERIOR_VIEW_TRACE_LIMIT` a round logged. `exterior_turfs_around(center, r = 1)` is `RANGE_TURFS(r)` with a seam neighbour replaced by the real one (r above 1 through `view_cells()`: the teleport scatter of `get_teleport_turfs()` reads it); the turf-change refresh in `code/content/turfs/turf_changing.dm` and starlight read it, and the route refreshes the starlight of the cells either side of a seam when a page comes or goes (`pages_changed()`).

#### `exterior_viewers()`, `exterior_hearers()`, `exterior_seen()`, `exterior_oview()`, `exterior_range()`, `exterior_orange()`, `exterior_in_view()`, `mob_chunks_around_seams()`: gameplay queries through the seam
Need: a message's recipients, an area effect's cells, a target search, a "can I see it" check, or a set of mob chunks around a place that may be beside a page seam (step 4's content conversion).
Defined: `code/host/helpers/view_range.dm:46`, `exterior_hearers` at `code/host/helpers/view_range.dm:56`, `exterior_range` at `code/host/helpers/view_range.dm:80`, `exterior_orange` at `code/host/helpers/view_range.dm:90`, `exterior_seen` at `code/host/helpers/view_range.dm:101`, `exterior_oview` at `code/host/helpers/view_range.dm:111`, `exterior_in_view` at `code/host/helpers/view_range.dm:130`, `mob_chunks_around_seams` at `code/content/mob/mob_chunks.dm:115`
Example: a message's own recipients, `for(var/mob/M in exterior_viewers())`, `code/content/mob/mob.dm:800`; a proximity sensor, `for(var/mob/living/L in exterior_range(range,mainloc))`, `code/content/assembly/proximity.dm:55`; a window's sight check, `exterior_in_view(src_object, src)`, `code/library/ui/tgui/states/default.dm:39`; a turret's cheap look, `mob_chunks_around_seams(here, range)`, `code/content/machinery/portable_turret.dm:430`
Replaces / bans: raw `viewers()`, `hearers()`, `view()`, `oview()`, `range()`, `orange()` and `thing in view()` in gameplay code where the centre may stand beside a seam (every such call in `code/` outside tests, the SDQL wrappers, the expedition and shuttle folders, verb argument filters (`as mob in view()`, `set src in view()`), the camera console and communicator video feeds and the chunk indexes is one of these now); `mob_chunks_around()` for a spatial watch that must see past a seam.
Notes: each is the builtin first (same arguments, in either order and either optional as BYOND takes them, the same list in the same order) and with no live route only that (one `length(GLOB.exterior_route_levels)` check: measured off route at about 1 to 3 us more per call than the builtin, `exterior_seam_helper_cost_off_route`); beside a seam the viewers/hearers/seen/oview forms run the builtin's list through `exterior_view()` (line of sight on the canonical cells), the range forms through `exterior_square()` (`code/host/helpers/view_range.dm:143`: no line of sight, as `range()` asks none; a text range is left as the builtin's). A call with no centre keeps BYOND's `usr` centre and gets no seam part. A loop over the result that reads raw offsets (`T.x - center.x`) or `get_dir()` must use `exterior_frame_delta()` / `exterior_get_dir()` (the circle helpers in `code/library/helpers/game.dm` do). Reach distances go through `exterior_dist()`/`in_range()`/`reach_distance()` (`code/engine/parts/provider.dm:474`), not these. The AI flow field crosses seams on the canonical grid with `flow_walk_seams()` (`code/domains/ai/pack/flowfield.dm:122`, `ai_flow_passable_dir()` at `code/domains/ai/pack/flowfield.dm:47`), chosen once per build so a field with no route on its level is the old walk. The A* searches a route level on the canonical grid with `search_seams()` (`code/host/helpers/pathfinding/astar.dm:244`, cardinal `exterior_get_step()`, `exterior_dist()` estimate, `exterior_pathfinding_adjacency()` at `code/host/helpers/pathfinding/astar.dm:309`), chosen once per search, so a search on any other level is the old one; the path system takes a goal on another level of the start's route deck for the A* only (`code/engine/io/path.dm:37`), and a brain follows such a path step by step, stepping with `seam_step_toward()` (`code/domains/ai/brain/pathing.dm:156`) while the answer is pending or empty (each crossing traced). A pack member's sighting across a seam is traced and counted in `GLOB.ai_seam_sightings`. The camera net keeps its chunks per level (each indexes its own level's raw cells); a camera change near a seam also reaches the real chunk of each canonical cell past it (`seam_chunk_change()`, `code/content/mob/freelook/visualnet.dm:138`, logged).

#### `publish_seams()` (on `/datum/exterior_route`) and `vg_set_seam_links(owner, links)`: the fields across a seam
Need: gas, heat, power and pipes treat two live cells that are canonical neighbours across a page seam as neighbours (step 4).
Defined: `code/world/systems/mapping_exterior.dm:1744`, `seam_links()` at `code/world/systems/mapping_exterior.dm:1659`, `add_vertical_seam_links()` at `code/world/systems/mapping_exterior.dm:1684`, the bind `set_seam_links` in `verdigris/ffi/src/world.rs:652`, the owner and stride at `code/defines/content/map.dm:76`
Example: `var/list/published = vg_set_seam_links(EXTERIOR_SEAM_OWNER, links)`, from `pages_changed()` whenever the resident pages change and from `finish()` with an empty list
Replaces / bans: a second adjacency mechanism for the route; a seam treated as vacuum by the fields.
Notes: the same dock transaction a ship's berth uses (`set_ship_links()`: `Grid::set_connection()` with both cells and faces, then the dock power and pipe passes), under one owner for the whole route, replaced in full on each publish. A list is 8 numbers a pair (x, y, z, face, peer x, y, z, peer face). It returns `list(revision, left out...)`: a pair that would claim a face another connection holds (a ship docked at the hull) is left out and its 1-based index returned, the rest published as one transaction (`Grid::set_connection_yielding()`) and the other connection's faces untouched; the route keeps `seam_yielded` and the residency sweep publishes again while any are left out, so the faces come back once the ship's connection is gone. `list(-1)` for a malformed list or two of the route's own pairs claiming one face (nothing changed, logged); revision 0 means no world. The displaced backing neighbours (a ring, the deck's perimeter) are sealed from the joined cells. A page edge cell with no live neighbour across the seam (no resident page there) is sent unpaired, peer 0, 0, 0, 0 (`add_seam_link()`): verdigris publishes the connection exposed, so that face vents to vacuum for the fields as the ring did, and leads nowhere for every walk that reads the seam window (a light's reach, sight, EMP, radiation, the corner layer's neighbours), which therefore stop at it instead of reading the slot's ring and the next slot's storage. The route keeps `seam_revision`, `seam_faces` (joined pairs) and `seam_open_faces` (unpaired edges); each publish is logged. The corner layer (`verdigris/core/src/propagate/corners.rs`, `around()`) reads a tile's eight neighbours through the same links beside a connection, so a gradient blends across a seam as across floor; the rim job queues the tiles either side of a changed seam for a redraw (`corner_layer_queue()`). Vertical gas links follow the deck links (`vg_set_z_link_table()`, a level and a shift each way); between two decks' pages the route adds a level-wide link where it is right for every slot of both levels (`exterior_route.vertical_links()`, read by `SSair.push_z_links()` through `SSmapping.route_z_links()`, pushed again from `refresh_vertical()` when it changes), and where no level-wide link can carry a pair (two decks' pages on one backing level, which a level cannot link to itself, or slots that disagree) the route publishes vertical seam links in the same list instead (`add_vertical_seam_links()`: each cell of the lower page `UP` 16 with its cell of the upper page `DOWN` 32, skipped when `vertical_link_covers()` finds the level-wide link; counted in `seam_vertical_faces` and logged with each publish). Verdigris reads a published face before the z links for `Up`/`Down` too (`Grid::neighbor()`, `step()`, `link()`; `Grid::base_neighbor()` is the z links' own neighbour, which a vertical face displaces and seals), the field step owns a vertical pair from its lower cell, and air still crosses only through the upper cell's open floor (its `DOWN` mask); `Grid::has_ports_near()` counts planar faces only, so a page with vertical links pays no seam window. Power pairs a cable running `UP` with one running `DOWN` across such a link and pipes pair an `UP` socket with a `DOWN` one (`VG_PIPE_SOCKET_UP`/`VG_PIPE_SOCKET_DOWN`, set by the upward and downward pipes' `rust_pipe_port_dirs()`); a vertical face cuts its stored `UP`/`DOWN` reach (`dock_boundary()`). Tests: verdigris `grid::tests::a_vertical_link_on_one_level_pairs_two_cells_and_nothing_else`, `dock_tests::a_vertical_seam_link_carries_gas_through_an_open_floor_only`, `dock_tests::a_vertical_seam_link_pairs_cable_and_pipe_ends`; DM `exterior/vertical_across_pages/one_backing_level`. Open space on a page shows the page below through `exterior_below()` (GetAbove()/GetBelow() keep reading only the deck links). Adding the bind changed the FFI: every verdigris image must be rebuilt.

#### `exterior_below(T)`, `exterior_below_waits(T)`, `native_emp_falloff_cells(center, ranges)`: open space, blasts, EMP and radiation across a seam
Need: what open space on a page shows below it; a blast, an EMP or a radiation pulse beside a page seam reaching past it as across ordinary floor (step 4).
Defined: `code/world/systems/mapping_exterior.dm:224`, `exterior_below_waits` at `code/world/systems/mapping_exterior.dm:233`, the refresh `refresh_vertical()` at `code/world/systems/mapping_exterior.dm:1551`, `native_emp_falloff_cells` at `code/domains/verdigris/native_api.dm:26`, `z_transparency_refresh()` at `code/content/behaviours/turf_transparency.dm:29`
Example: in `z_transparency_update()`, `var/turf/below_turf = exterior_below(our_turf)`, `code/content/behaviours/turf_transparency.dm`; in `emp_falloff_turfs()`, `native_emp_falloff_cells(center, ranges)`, `code/content/explosions/empulse.dm`
Replaces / bans: `GetBelow()` for what open space shows (GetBelow() stays the deck-link query); `vg_emp_falloff` (gone: it returned a square of offsets on the centre's level); a per-caller seam fix in a blast, EMP or radiation path.
Notes: off a route each is the old form. `exterior_below()` is GetBelow() except on a page cell, where it is the canonical cell of the deck below (`exterior_route.vertical_cell()`), null while that page is not resident; `exterior_below_waits()` says so, and open space then shows nothing and stays open (never pruned to plating) until `refresh_vertical()` shows the page that arrives. `native_emp_falloff_cells()` returns `list(turf, severity, ...)` keyed by the real cell: beside a port the square is read through the seam window (severity by its Chebyshev offset), else the old falloff square. Radiation pulses beside a port walk the same window in Rust (`RadiationField::pulse_window()`, metric `radiation.seam_pulses`) and DM's `trace()` gates targets with `exterior_deck_within()`. Explosions stay a DM flood: with a route live each step is `exterior_get_step()` (checked once per epoch), so a blast crosses a seam and a wall past it shields the same cells. Teleport scatter is `exterior_turfs_around(center, precision)`, a jaunt steps with `exterior_next_cell()`; explicit jump travel is untouched.

#### `exterior_click_refusal(actor, target, arrived)`, `exterior_view_cells(eye, rx, ry)`, `GLOB.exterior_page_frames`: what a client may click and must see
Need: a click on a page revalidated against the page it names, so a stale client reference never acts on the next occupant of a recycled backing slot; and what a client on a page must be shown past a seam instead of the slot's storage neighbours.
Defined: `code/world/systems/mapping_exterior.dm:451`, `exterior_view_cells` at `code/world/systems/mapping_exterior.dm:2299`, the frames at `code/world/systems/mapping_exterior.dm:56`
Example: in the click gate, `if(exterior_click_refusal(actor, target, arrived_time))`, `code/engine/kernel/inbox.dm:158` (the drag gate checks both ends)
Replaces / bans: nothing.
Notes: the refusal is a reason (text, logged, `GLOB.exterior_click_refusals`) or null; the gate turns it into `/datum/msg/input/stale_target`. Refused: another space, backing storage no page holds, a page still loading, a slot whose incarnation moved on, a click that arrived within `EXTERIOR_CLICK_SETTLE` of the page's lease (the client may still show the slot's previous occupant), a seam. What the actor carries is never refused. `exterior_view_cells()` lists `list(dx, dy, turf or null)` for each cell of the window whose live turf is not the backing turf there (null: a page that is not resident, drawn as nothing). `GLOB.exterior_page_frames` holds `EXTERIOR_FRAME_STRIDE` numbers per resident page (`frame_row()`: z, ring x, ring y, span, canonical x and y of its first cell in its own frame, deck, incarnation, the deck's level, then the frame's base page x and y as three wide limbs each; every number exact in a float) for the map feed: it is the one copy of the frames; the runtime reads it by name each map publish and draws a page client's window through it (`runtime/crates/bworld/src/mapnet/seam.rs`; a click through a projected cell comes back with its slot's incarnation and is refused when that moved on).

#### `template_level_name(z)`
Need: which template the map loader loaded onto a level, per level.
Defined: `code/content/maps/map_template.dm:387`, the table `GLOB.template_levels` at `code/content/maps/map_template.dm:384`
Example: in `stack_owner()`, `template_level_name(level)`, `code/world/systems/mapping_api.dm:319`
Replaces / bans: a reverse search of `GLOB.map_templates_loaded` (name -> last z only) for a level's template.
Notes: written only by the loader (`on_map_preload()`), cleared when a level goes back to the empty pool (`cache_empty_zlevel()`). A pooled expedition level keeps its record until reloaded (SSexpedition's site is asked first).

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
| Known numeric or text values from dynamic data, preserving null | `num_or_null(value)` or `text_or_null(value)` | `code/host/helpers/text.dm` |
| Player text | `sanitize()`; names `reject_bad_name()` | `code/host/helpers/text.dm:42` |
| Time constants | `5 SECONDS`, `TICKS` (postfix macros) | `code/defines/engine/time.dm:19` |
| Constants in a global | `GLOBAL_LIST_INIT` / `GLOBAL_DATUM_INIT`, read as `GLOB.x` | `code/defines/host/__globals.dm:40` |
| All live instances of kind X | `REGISTRY_MEMBERS(id)`, declared with `DECLARE_REGISTRY` | `code/defines/engine/registries.dm:23` |
| A holder's contents | `contents_of(atom, type)`, `locate_within()`, `contents_count()` | `code/engine/refs/containment/spatial.dm:78` |
| What is on a tile or in an area | `turf_contents_of_type()`, `locate_on()`, `area_contents_of_type()` | `code/engine/refs/containment/spatial.dm:19` |
| Line-of-sight and range lists | `dview()`, `urange()` | `code/host/helpers/view_range.dm:12` |
| Turfs a viewer sees through the world opacity layer (symmetric shadowcasting in Rust; light uses it) | `sight_view_turfs(center, range)`; a turf whose opacity changes calls `sight_opacity_changed(T)` | `code/domains/verdigris/sight/api.dm:9` |
| A server config entry | `CONFIG_GET(X)`, `CONFIG_GET_NUMBER(foo)` for `number/foo` | `code/defines/host/configuration.dm:2` |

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
Example: `for(var/obj/tool in contents_of(mult_belt))`, `code/content/admin/modify_robot.dm:917`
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
| A pass of calls handed to RustyDream | `RUNTIME_API("station_batch")` (pure computation on one station's snapshot, on workers); `REGION_SCOPE_BATCH` (`code/defines/host/rust_g.dm:61`: a dispatch point's owner calls, any effect, the loop's order) | `station_batch` for numeric station work with no world effects; `REGION_SCOPE_BATCH` only to replace a dispatch point's loop of owner calls. Never a third form. | none |
| Level pools | the map's empty level pool (`get_empty_zlevel()` / `cache_empty_zlevel()`, `maps/~map_system/maps.dm`); SSexpedition's site pool; the backing allocator's slots (`lease_backing_slot()`, `code/world/systems/mapping_backing.dm`) | A whole level for a sector: the map's pool. Storage smaller than a level: a backing slot (it takes its levels from the map's pool, within a purpose budget). Expedition sites: SSexpedition. Never `world.increment_max_z()` directly. | none (expedition keeps its own budget by design) |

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
Use `flight_grid_owner(tile = T)` to resolve a console's backing grid. For constructed ships `flight_grid_jump(ship = S, destination = target)` moves a stopped free-flight frame after validating the entire arrival footprint. Use `flight_grid_deck(ship = S, direction = UP)` or `DOWN` for the connected deck at the current flight position. The local pilot console and mapped ferries use `/datum/shuttle/proc/burn` to allocate directional thrust.
There is one grid configuration: read `SHUTTLE_GRIDS_ENABLED` (`code/defines/content/shuttle.dm`), never a world param; `shuttle-grids=1` and `merchant-grid=1` both select it, and no ship has a branch of its own (the Merchant flies the generic ferry route). A ship's hull is `hull_turfs()` (its areas' turfs; a player-built deck floods its grid from the origin), and `grid_footprint_blocker(origin_at, hull, dx, dy, steps)` (`code/content/shuttles/shuttle.dm`) is the DM mirror of the native sweep's clearance for a berth or a lane; `grid_lane_blocker(berth, hull, dx, dy)` (same file) judges one berth's lane by its signed exterior offset, skipping the cells of the berth's own footprint (a floor-backed berth hides no lane blocker), with the one per-cell rule `grid_cell_blocks(cell)`, the check `start_grid_flight()` traces and `shuttle_grid_berth_clearance` asserts. A berth with no lane out of it (an enclosed hangar: the Exploration Carrier's craft) is the shuttle's `transfer_berth_tag` (same file): `start_base_grid_flight()` leaves and enters it by transfer and flies the lane `(0, -1)` only at the other end of the leg, as escape pods 7 and 8 leave their bays by their Transit corridor (`ESCAPE_POD(..., LAUNCH)` 0); never add a per-ship branch for it.
A player-built ship docks at a generated station through the same generic route and dock transaction (`code/content/shuttles/cutter.dm`): `begin_docking()` jumps the stopped hull to its home pose, reattaches it (`flight_grid_abort`), routes it to the station's port berth (`berth_origin()`, its lane `berth_lane()`) with `flight_grid_corridor()`, and `finish_leg()` docks it with `flight_grid_dock()`; `leave_station()` flies it home the same way. The stay keeps an expedition travel lease; a docked ship is an occupant: `release_site()` refuses while `grid_ships_docked_on(levels)` names one, and a forced release undocks it first, never deleting it. Two free player-built ships lock into one rigid body at the helm's Dock (`lock_to_mate()` finds the meeting faces and calls `flight_grid_lock`) and part at its Return (`unlock_from_parent()`, `flight_grid_unlock`); `flight_grid_root(ship)` names the body a member belongs to, and a member never docks at a station alone.

The host dispatch table is checked against `runtime/docs/flight_contract.md`.
Run `python runtime/tools/gen_flight_api.py` to regenerate the station API,
then `python runtime/tools/test_flight_contract.py` to check the calls.
Standalone probe worlds exercise the positional host ABI directly.

### RustyDream expedition decisions

Use the expedition poll in `code/content/expedition/expedition_controller.dm` to group simultaneous station work. The crew and search procedures in `code/content/generated_station/generated_station_defenders.dm` illustrate the contract. Pass a global procedure reference and a list of argument rows to `RUSTG_CALL(handle)` with `handle = RUNTIME_API("station_batch")`. The first argument is the site's first z-level, shared across its decks. Use finite numeric inputs from one world snapshot. The remaining arguments can include plain datums, machinery, mobs and ordinary numeric lists. The same object or list can occur in several rows of one station. Sharing across stations rejects the batch. Only plain stored fields may be written. See `expedition_relay_tick` in `code/content/generated_station/generated_station_infrastructure.dm` for a machinery example.

For a type method, pass `T, TYPE_PROC_REF(T, method)` and rows of the form `list(station_z, receiver, argument1, ...)`. Only the arguments after the receiver become method parameters. The VM checks the receiver type and resolves overrides before dispatch. A different override rejects the batch so the caller can invoke the live method normally. Explicit `src.field` accesses participate in the same validation and atomic publication as argument fields.

Each worker executes supported compiled DM against private working values and the shared program. Keep collision resolution, damage notices, reactive setters, random draws and other world effects on the owning thread. A fixed-length numeric list permits indexed reads and writes. Associative lists and contents views require the host. The VM validates identity and original values before committing changes in first-use order. Concurrent edits and recycled objects reject the whole ticket. A successful result contains one number for each input row in source order. A null result leaves the whole batch uncommitted. Only then run the same DM procedure serially on still valid rows before applying any effects. Validate object lifetimes and orders when applying the results. No handles or worker state belong in saves.

To overlap computation with other work in the same poll, pass TRUE as the third argument. Keep the returned numeric ticket local. Collect exactly once with the same procedure and the ticket in place of the rows. Submission copies inputs. A reload, invalid ticket or worker failure can invalidate a result, so retain the original rows for serial fallback. Never yield between submission and collection.

A dispatch point that calls owner work in a loop (a drain over due owners) hands RustyDream one pass of it with `REGION_SCOPE_BATCH(GLOBAL_PROC_REF(unit), width, rows, out)` (`code/defines/host/rust_g.dm:61`), only while `REGION_SCOPE_BATCH_ON` (the `rustydream-region-batch=1` world param); otherwise keep the loop as it is. `rows` is a flat list of `width` arguments per call, the first argument naming the owner; `unit` does exactly what one turn of the loop did and returns its result, and the runtime fills `out` (made by the caller) with one result per row, in row order. Keep the loop's bookkeeping (counters, budget checks) outside `unit`, after the batch, and check the budget between batches. Unlike `station_batch`, `unit` is ordinary DM with any effect: the runtime runs the calls in row order (in place, or as region-rooted runs through its group scheduler with `BWORLD_REGION_GROUPS=1`, order kept within a region, a barrier on any escape). Example: `run_world_wakes_batched()` in `code/engine/time/native_wakes.dm:137`.

For RustyDream unit worlds, the optional world parameter `rustydream-heap-owners=1` uses `RUNTIME_API("heap_owners")` in `code/content/admin/view_variables/reference_tracking.dm` to report direct global, object and list holders using the region census. Fiber references are outside the heap scan. An insufficient count still runs the recursive diagnostic.

During expedition initialization, the one-argument form of `RUNTIME_API("grow_level")` accepts a deck count to reserve object, position and preorder capacity. It does not publish cells. A negative reply leaves ordinary growth available. Only the map loader uses the owner, target Z and millisecond budget form to build a level. Use `warm_mob_spawn_types(list_of_paths)` during round setup to share the spawner's first-use preparations for an NPC roster.
