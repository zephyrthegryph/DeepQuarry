# Single-type inference (which locations only ever hold one kind of value)

The question (user, 2026-12-07): can we work out the type of the things that are only ever assigned one type? This file
describes the whole-program analysis that answers it on the real game image, gives the numbers, and sets out what the
native-code generator could do with them. Lane 2 (2026-12-08) asked what list elements, removed by-name writes and typed
receivers and parameters would buy: list elements are followed (section 2a), `Mode::Removed` models a game with no
by-name writes (section 6a), and every result is given for Today, Limited and Removed, with and without lists (section
5). The compile-time contract check built on it is `runtime/docs/typed_contracts.md`.

The rule for using the answer (user, 2026-12-07): **no asserts, no runtime checks, no deoptimisation.** A kind is used only
where static analysis proves every write. Anything an escape hatch can reach is unknown. Writes by a run-time name are
handled by bounding them statically: from the code where the names can be enumerated, otherwise by a proposed game change
(section 6). The store check in section 9 is a test tool behind a test-only cargo feature. **The shipped runtime contains no
such check and nothing depends on it.**

Code: `crates/type-infer` (`lattice.rs`, `hier.rs`, `model.rs`, `interp.rs`, `removed.rs`, `report.rs`, `table.rs`, `declared.rs`, and
`check.rs` under the `check` feature). The test-only hooks are in `crates/bvm/src/infercheck.rs` and the `infer_note!`
macro (bvm feature `infer-check`), and in `crates/bworld/src/infercheck.rs` (bworld feature `infer-check`). Tool:
`target/<profile>/type-infer`.

```
type-infer <image.dmb|.img> [--run today|limited|removed[,nolists]] [--stats-out FILE] [--removed-out FILE]
                            [--table FILE] [--report FILE.md] [--profile STACKS_DIR] [--source REPO_ROOT] [--dump PROC_PATH]
type-infer --combine STATS [--combine STATS ...] [--removed-in FILE] --report FILE.md
type-infer --check-table FILE
```

One process solves one run (a mode, with list elements followed or not: `nolists`) and writes its statistics
(`--stats-out`); `--combine` builds the report over several runs. `bash runtime/tools/type_infer_runs.sh <out> [stacks]`
does the six runs (each capped at 590 s) and the combined report. `--table` is written only by the `today` run (lists
followed), the sound result. `TYPE_INFER_QUICK=<mode>[,nolists]` solves one mode and prints counts per category (a
development aid). `--profile` weights the report by a boot profile (`BVM_PROFILE_STACKS`, `tools/boot_profile_run.sh <tag> <examples>
profile`). `--source` compares the result with the declared types in the DM source. `--dump` prints a proc's
instructions. `TYPE_INFER_TRACE=1` lists slow proc analyses, and `TYPE_INFER_OPTIME=<proc path>` times each opcode of one
proc.

## 1. Answer in one paragraph

On `fluffstation.test.dmb` (132 484 procs, 53 321 types, 8.0 M instructions), **nothing about type fields, globals or
parameters can be proven today**, with or without list elements followed: 126 engine sites write `D.vars[name] = value`
with a computed name, and any one of them can write anything into any variable. Following list elements (section 2a)
proves one element kind for 1 690 local lists today, and in the what-if worlds for 392 field lists and 2 265 returned
lists; it adds 1 463 single-kind locals today and about 300 globals and 250 parameters in the what-ifs. **Removing by-name
writes (`Mode::Removed`, section 6a) buys exactly what limiting them to literal names buys** (section 6): 25 % of fields
(6 989), 43 % of globals and 22 % of parameters single-kind, 839 fields and 29 292 parameters proven against their declared
types. Past that point the unknowns come from the values written (host results, list elements the analysis cannot
follow, operator results), not from the by-name writes. Weighted by a boot, the what-if worlds prove 3.2 % of field reads
single-kind, 9.3 % of field reads with a known receiver class, 18.8 % of calls with one target and 15 % of arithmetic with
both operands numbers (today: 0.3 %, 3.4 %, 0.3 % and 12 %). Wide call groups carry 0.3 % of the boot's calls, so
splitting them by receiver class buys nothing measurable (section 3). A typed or unboxed field layout still would not pay
for itself (section 11).

## 2. What a location can hold (the lattice)

A set of kinds, as bits (`lattice.rs`): null, number, text, object, list, type path, proc, resource, instance (a map-style
prototype value), built default (`Value::Hidden`), an object's `vars` list, and `global.vars`. Some kinds carry one detail:

- **object:** its class. Two classes join to their nearest common ancestor; `any` means unknown.
- **type path:** the type, meaning a path at or below it, joined the same way.
- **bound `vars` list:** the object's class.
- **text:** the one literal it can be, or "a literal" (two different literals joined), or any text.
- **proc:** the one proc it can be, "a proc the program names" (`PROC_REF`), or any proc.
- **list:** the set of list cells it can be (section 2a); the top cell means a list the analysis does not follow.

"Unknown" (opaque) is every kind except the two `vars` lists. Those join the opaque set only after one of them escapes
into something the analysis does not follow (section 4).

**Locations:**

- **Type fields:** one location per *family*, the type that first declares the var plus its name. Override values on
  subtypes are joined into it. A `var/global` field is its global.
- **Globals and builtin vars:** builtin vars are pinned opaque.
- **Per proc:** return, `src`, `.`, every parameter and every local.

**Single kind** means one kind besides null, so "number or null" and "list or null" count as single. The report keeps
"number" and "number or null" apart.

## 2a. List elements (followed since lane 2)

A list value carries a set of **cells** (`AVal::lst`, an interned set of cell ids; `lattice.rs` `Cells`). A cell is one
allocation site, or one proc's `args`. Each cell has two locations: its **items** (`Loc::Items`: what `for (x in L)`,
`L[n]`, `pick(L)` give) and its **values** (`Loc::Values`: what `L[key]` gives in an associative list). The cell sets join
by union; a set of more than 8 cells unifies its members (union-find, `Cells::union`), so a generic helper that sees many
lists merges them into one cell instead of growing without bound.

**Where cells come from** (one per instruction and tag):

- `list(...)`, `new /list`, `list(a = b)` (associative), `alist(...)`, and the result of `+ - & | ^` and `Copy()` on lists;
- built-ins that return a new list, seeded with what the host puts in it: `view`/`range`/`viewers`/`hearers` give
  `/atom`s, `block` gives `/turf`s, `typesof` gives paths, `splittext`/`icon_states`/`flist` give text;
- a proc's `args`: its items alias the parameters and the arguments past the declared ones (`Loc::Extra`), written in
  both directions;
- the named-argument package of a call (`f(a = 1)`, `new T(a = 1)`, `arglist(list(a = 1))`): a cell flagged `PACK`, whose
  values feed the parameters.

**What feeds and reads them** (`interp.rs`, functions `elems`, `store_elem`, `add_into`, `list_proc`):

| form | effect |
|---|---|
| `L[n] = v` (a number key) | items += v; in an associative list items += number, values += v |
| `L[k] = v` (any other key) | items += k, values += v |
| `L[n]`, `L[k]` | items (and values, if the cell can be associative); a non-number key reads values plus null |
| `L += x`, `L \|= x`, `L ^= x`, `L.Add(x)`, `L.Insert(i, x)` | x's items and values, or x itself if not a list |
| `L.Cut()`, `L.Remove()`, `L.Find()`, `L.Swap()`, `L.Join()` | no new elements (`Join` gives text) |
| `L.Copy()`, `L + x`, `L - x`, `L & x`, `L \| x`, `L ^ x` | a new cell with L's elements (and x's) |
| `L.len = n` | items += null |
| `for (x in L)` | x = items (a typed loop narrows to the type); `for (k, v in L)` gives values too |
| `pick(L)`, `min(L)`, `max(L)` | items |
| `locate(T) in L` | an object of T, or null |
| `arglist(L)` | each parameter takes items and values (values only for a `PACK` cell), plus null |

**When a list stops being followed** (its cell joins the top cell, so its elements become unknown and whatever is stored
into it escapes): stored into a list that is not followed, passed to `call_ext` (`NativeCall`), passed to a call with no
known target (`UnfollowedCall`), inside a list that escaped (`Contained`), or stored by name into more than 256 fields at
once (`ByNameStore`: a by-name site no bound narrows; following a list into 27 000 fields cost minutes and bought
nothing). The report counts cells by reason and site.

**Built-in lists, by rule:**

- `contents`, `vis_contents`, `locs`, `vis_locs` are pinned cells holding `/atom` objects; `verbs` holds procs; `screen`
  and `images` hold objects; `overlays`, `underlays`, `filters` hold appearance-like values (anything but a list). A
  store into them escapes the stored value's lists (the host copies, it keeps no list).
- `vars` and `global.vars` are not cells: they keep the `vars` model of section 4 (a by-name read or write).
- `args`: see above.
- Assigning a list to a builtin variable copies it (the host keeps no reference), so the variable keeps its pinned cell.

**Host procs and lists.** A host built-in is assumed not to keep a list it is passed (it reads it and returns); its result
can be any list it was passed (`pick()`-like built-ins with no rule of their own). Only `call_ext` keeps one. This is a
reading of the host code (section 12), not a test.

**What the store check covers.** It checks stores into fields, globals, arguments, locals, `.` and returns; it has no
probe on list element stores. List elements are checked only through what reads them: a local, field or return that
receives `L[i]` or a `for` variable is checked on every store, so a wrong element set shows as a violation there.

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
  - the elements of a list that is not followed (section 2a): opaque;
  - savefile reads, `json_decode`, `params2list` and `text2path`: their results are opaque;
  - `initial()`: opaque.
- **Wide call groups and receiver classes.** A group is keyed by its exact target set, and the target set is what the
  receiver's class decides, so a call on a receiver of a known class already has its own group (or enters its few
  targets directly). Splitting a group further by receiver class would change nothing; what puts a call in a wide group is
  an unknown receiver. Arguments past a member's declared parameters go to that member's `args` (`Loc::Extra`). Weighted
  by the boot, wide calls are 0.3 % of calls in every run (section 8), so the question has no measurable weight.

**Cost on the test image** (one process per run, single-threaded, on a machine shared with other lanes):

| run | fixpoint | proc analyses | recording pass |
|---|---:|---:|---:|
| today | 35 s | 206 597 | 26 s |
| today, lists followed | 87 s | 542 336 | 22 s |
| limited | 34 s | 236 777 | 21 s |
| limited, lists followed | 71 s | 383 695 | 23 s |
| removed | 23 s | 240 224 | 12 s |
| removed, lists followed | 78 s | 412 764 | 14 s |

Load is 6 s and the source scan 4 s; `runtime/tools/type_infer_runs.sh` takes about 15 minutes for all six. Following
lists costs 2.5 times the proc analyses: a list's growth requeues every reader of its elements. Two costs were removed on
the way. A by-name store that reached all 27 000 fields with a fresh list each time (the generated
`declared_static_blocks_part*` procs, 4 s an analysis) now escapes the list instead (`ByNameStore`) and skips a store that
adds nothing; the solve went from 390 s to 90 s. A set id that changed only because its cells were unified no longer
counts as growth. The recording pass of the two what-if runs with lists followed grew three locations (the fixpoint was not
quite reached there); the today runs, whose table is used, reached it. Two instructions have no rule: `CallExt` (1 300
sites, opaque result) and `CallExtArgList` (5).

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

**Followed lists that stop being followed** (cells, section 2a): today 8 988 inside an escaped list, 8 582 stored by name
into every field, 3 178 stored into an unfollowed list, 60 passed to a native; Removed 1 089, 104, 3 032 and 77.

**`vars` lists escape.** The store check found that a by-name read `D.vars[k]` can return `D.vars` itself: the `vars`
variable is in the list (VV's `init_special_list_names`). A by-name read is therefore modelled as opaque plus the object's
`vars` list. Through the wide call groups that value reaches list stores, so today "a `vars` list escaped" is true.
After that, a store into any list the analysis does not follow may be a by-name write. These are the 20 817
`UntrackedListByName` sites, counted apart from the 126 explicit ones. They only matter while the explicit sites are
unbounded: in the limited run (section 6) they are bounded the same way.

## 5. Results

Six runs: Today (sound, no game change), Limited and Removed (what-ifs: the game changes of section 6 and 6a, not made),
each with list elements not followed and followed (`+lists`). "Before and after" the lane's two analysis changes is the
column without and with `+lists`; the receiver-class split of wide groups changes nothing (section 3). Locations are
counted once per field family.

**Single kind** (one kind besides null):

| category | today | today +lists | limited | limited +lists | removed | removed +lists |
|---|---:|---:|---:|---:|---:|---:|
| type fields (27 782) | 0 | 0 | 6 967 (25.1 %) | 6 985 (25.1 %) | 6 971 (25.1 %) | 6 989 (25.2 %) |
| globals (4 781) | 0 | 0 | 1 773 (37.1 %) | 2 064 (43.2 %) | 1 773 (37.1 %) | 2 064 (43.2 %) |
| params (105 925) | 0 | 0 | 23 059 (21.8 %) | 23 306 (22.0 %) | 23 059 (21.8 %) | 23 307 (22.0 %) |
| locals (163 962) | 48 553 (29.6 %) | 50 016 (30.5 %) | 58 573 (35.7 %) | 61 167 (37.3 %) | 58 573 (35.7 %) | 61 166 (37.3 %) |
| returns (132 484) | 108 876 (82.2 %) | 108 902 (82.2 %) | 110 791 (83.6 %) | 111 503 (84.2 %) | 110 791 (83.6 %) | 111 503 (84.2 %) |

**Number only / number or null / unknown:**

| category | today | today +lists | limited | limited +lists | removed | removed +lists |
|---|---:|---:|---:|---:|---:|---:|
| type fields | 0 / 0 / 27 782 | 0 / 0 / 27 782 | 4 212 / 231 / 20 661 | 4 214 / 234 / 20 635 | 4 214 / 231 / 20 659 | 4 216 / 234 / 20 633 |
| globals | 0 / 0 / 4 781 | 0 / 0 / 4 781 | 414 / 15 / 3 001 | 414 / 15 / 2 710 | 414 / 15 / 3 001 | 414 / 15 / 2 710 |
| params | 0 / 0 / 105 925 | 0 / 0 / 105 925 | 3 318 / 1 299 / 60 707 | 3 330 / 1 374 / 59 890 | 3 318 / 1 299 / 60 707 | 3 330 / 1 374 / 59 889 |
| locals | 0 / 22 241 / 111 392 | 0 / 22 461 / 109 551 | 0 / 22 784 / 101 776 | 0 / 23 145 / 98 411 | 0 / 22 784 / 101 776 | 0 / 23 145 / 98 412 |
| returns | 22 680 / 1 429 / 21 913 | 22 680 / 1 440 / 21 886 | 23 094 / 1 560 / 19 670 | 23 103 / 1 578 / 19 133 | 23 094 / 1 560 / 19 670 | 23 103 / 1 578 / 19 133 |
| fields never null (+ null only by default) | 0 | 0 | 4 930 (+1 221) | 4 934 (+1 230) | 4 932 (+1 221) | 4 936 (+1 230) |

**Lists** (section 2a): locations that can hold a followed list / whose lists' elements are one kind / one class of
object. Without `+lists` every list is untracked, so the last two columns are 0 by construction.

| category | today +lists | limited +lists | removed +lists |
|---|---:|---:|---:|
| type fields | 0 / 0 / 0 | 1 037 / 391 / 13 | 1 035 / 392 / 13 |
| globals | 0 / 0 / 0 | 855 / 346 / 0 | 855 / 345 / 0 |
| params | 0 / 0 / 0 | 14 743 / 305 / 25 | 14 743 / 305 / 25 |
| locals | 12 632 / 1 690 / 328 | 13 011 / 2 562 / 475 | 13 009 / 2 553 / 475 |
| returns | 7 906 / 0 / 0 | 8 913 / 2 265 / 1 220 | 8 913 / 2 174 / 1 220 |
| list cells (allocation sites and `args`) | 241 107 | 241 178 | 241 178 |

Today no field, global or parameter can hold a followed list at all: every one is unknown, and an unknown value is an
untracked list. A list's elements come out unknown for the reasons of section 2a, the largest being a list stored in a
field (unknown today) and read back.

**Calls and field reads, weighted by the boot:** section 8.

**Where unknowns come from**, by the root the value traces to (the chain of writes that grew the location; else the first
by-name or unknown-receiver write of an unknown value that reaches it; "no recorded source" when the chain stops at a
write with no recorded origin: a by-name read's aggregate, a wide group's slot, a proc's `args`). A location can have
several sources and the report names one, so a site's count is an upper bound of what typing that site would unlock.

| cause (locations) | today +lists | limited +lists | removed +lists |
|---|---:|---:|---:|
| host result | 103 468 | 141 967 | 134 359 |
| no recorded source | 111 351 | 7 526 | 30 183 |
| list element | 13 473 | 15 521 | 19 481 |
| operator result | 31 840 | 32 237 | 9 827 |
| by-name or unknown-receiver write | 8 708 | 914 | 2 140 |
| other (frame, host parameter, builtin, dynamic call, decode, savefile, `arglist`) | 1 084 | 2 614 | 4 791 |

Top single sources of unknown type fields and parameters (Removed, lists followed):

| site | fields and params |
|---|---:|
| host result, `stat_template_census_note` (`code/engine/stats/recompute.dm:1429`) | 14 746 |
| host result, `run_item_members` (`code/world/kernel/work_engine.dm:336`) | 5 042 |
| host result, `request_open` (`code/engine/kernel/requests.dm:194`) | 733 |
| host result, `resolve_handle_keyed` (`code/engine/time/handles.dm:127`) | 682 |
| literal by-name write, `consume_stockpile` (`generated_station_simulation.dm:109`) | 592 |
| host result, `/datum/act/op/proc/arg` (`code/engine/parts/run.dm:58`) | 477 |
| list element, `dx_exec` (`code/content/client/dx_exec.dm:69`) | 413 |
| host result, `getFlatIcon` (`code/host/helpers/icons.dm:147-148`) | 550 |

Today the fields and parameters trace to `mixOneColor`'s operator result (19 250, through the by-name writes that put it
into every field) and the generated `/sound` `operator:=` copy loop (7 751); the other 105 909 have no recorded source.
That attribution says little: every field is reachable by every one of the 126 by-name sites, and section 6 is the cause.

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

Two totals, from section 5 (lists not followed / followed):

| category | provable today | provable if by-name writes are limited | provable if they are removed (6a) |
|---|---:|---:|---:|
| type fields | 0 | 6 967 / 6 985 | 6 971 / 6 989 |
| globals | 0 | 1 773 / 2 064 | 1 773 / 2 064 |
| params | 0 | 23 059 / 23 308 | 23 059 / 23 309 |

The proposals above use `var_write`; `typed_contracts.md` section 4 proposes the existing `schema_write()` (a setter that
validates against a `SCHEMA`) for the decoders and admin tools instead of a new helper.

### 6a. `Mode::Removed`: no writes by a run-time name (a what-if)

**The assumption:** the game has no by-name var writes. Every engine entry that writes a field today is, instead, a
generated direct assignment of that entry's value to that entry's field. `removed.rs` builds this from the image:

- **The entries.** Every call of an entry constructor is read out of the image with a small symbolic stack, named-argument
  packages included: `owns_one(nameof(x), /T)`, `param(nameof(x))`, `rolls(...)`, `STAT(T, x)` (`T/proc/__stat_x`), ...
  Inside a `CAPABILITIES` block (`__capabilities*` procs), any text argument that names a field of the owner type counts;
  outside a block, only the first positional argument of the known kinds. 2 359 entries name 2 051 field families.
- **The site classes** (`removed::classify`, by proc and file):

| class | sites | how it is modelled |
|---|---|---|
| engine group (relations and ownership, `STAT`, `param`, `preset`, `rolls`, `per_type`, `derives`, `variants`, `profile`, `adjacency`, `look_from`, `edible`, `needle`) | by the proc that does the write (`_own_set`, `stat_store`, `param_write`, `roll_one`, ...) | the value the site writes goes to the fields its group's entries name, and only those. An object value is narrowed to the type the entry declares when it gives one (`owns_one(nameof(x), /T)`: the engine makes a `/T`). |
| bounded | `cap_build` (`/datum/capability`), `lifeform_plan_build` (`/datum/lifeform_plan`), every other explicit site | the literal-named fields of the receiver's class, as in Limited |
| bounded to subtypes | `ask_sequence.put` (`prompts/sequence.dm`) | the literal-named fields declared below `/datum/ask_sequence`: its `sequence_var()` guard refuses the base's own and inherited variables |
| dropped: admin and player edits | `/admin/`, `/debugging/`, `prompts/reruns.dm`, `client/preferences.dm` | no write. Assumed: an admin edit goes through a typed writer of the named field, which refuses a value outside the field's declared type. |
| dropped: decoders | `state/serializer.dm`, `state/codecs.dm`, `io/db.dm`, `maps/preloader.dm` | no write. Assumed: a decoder writes back what was encoded from the same variable, through the same typed writer. |
| dropped: same-type copies | `species.dm`, `dna2.dm`, `dna_modifier.dm`, `infocore_records.dm`, `artifact_harvester.dm`, `belly_shared_lists.dm`, `mob.dm` `item_restore_user_vars`, the generated `/sound` `operator:=` | no write. Assumed: each copy loop becomes explicit assignments `a.x = b.x` of the same type, which the analysis follows like any assignment. |
| dropped: test code | `code/tests/` | no write (test-only code is not in the production image). |
| a store into a list that only might be a `vars` list | every `L[k] = v` where `L` may be an escaped `vars` list | no field: with `vars` read-only outside the sites above, such a store would be a run-time error. |

- **Reads by name** (`D.vars[k]`) still read the fields the site can reach in each mode (an aggregate location, section 4);
  a dropped site's read is unknown.
- **Dynamic calls** are bounded as in Limited (named procs only).
- **What is not modelled:** each engine site's value reaches every field of its group, not only the entry it serves
  (the engine site does not know at the analysis which entry it is serving). A per-entry pairing would need the entry
  tables followed element by element through the engine; the lists of section 2a follow them, but the engine keys them
  by text names, which stay "a literal".

**Result: Removed buys what Limited buys.** Removed and Limited differ by 4 fields and 1 parameter (section 5). Once a
by-name write reaches only the literal-named fields, the fields it reaches are the ones whose values are unknown anyway:
what keeps the remaining 20 633 fields unknown is the values written into them (host results, list elements, operator
results), through ordinary assignments. Narrowing the by-name sites further (to each engine group's fields, or dropping
the decoders and admin tools) removes writes whose values are already joined in from elsewhere. So the user's question
"what would removing by-name writes buy" has the Limited column as its answer, and the next gains have to come from
typing the values (the ranked list in `typed_contracts.md` section 4).

**How each engine group's value is modelled** (the value is what the analysis computes at the engine site, joined over
every entry the site serves):

| group | value written |
|---|---|
| relations and ownership (`owns_*`, `ref_*`, `links`, `slot`, `proto`, `shared`, `gas_*`, `holder_var`) | the object or list the relation stores; an object narrowed to the entry's declared type where the entry gives one (12 entries do) |
| `STAT` | the recomputed stat (a number, or what the stat's procs return) |
| `param` | the named argument's value at the constructor call (`new T(x = v)`), followed through the parameter package |
| `preset` | the value its generator proc returns |
| `rolls` | the rolled value (a pick from the entry's table: the table's elements) |
| `per_type` | the per-type table the builder proc returns (a list) |
| `derives` | the derived value its proc returns |
| `variants` | the variant row's value |
| `profile` | the profile record's field value |
| `adjacency` | the neighbour set (a list of atoms) |
| `look_from`, `edible`, `needle` | the value the site copies (a look field, a bite count, a mode) |

## 7. Null, and what needs constructor order

"Never null after construction" needs to know that a constructor write always runs before the first read. That needs the
constructor order (`New` → `Initialize` → the capability setup), which the analysis does not model. The report separates
the fields that never hold null (no null default and no null write: 4 936 in Removed with lists followed, 4 930 in
Limited) from those that are null only by default (1 230 and 1 221).

## 8. Weighted by a boot

The profile is `data/boot-profile/ti2-prof`: `runtime/tools/boot_profile_run.sh ti2-prof target/lane/examples profile` on
this image (the focus-list boot, 943 M instructions, 194 s). A count spreads a proc's per-opcode runs evenly over that
opcode's sites in the proc. Totals: 45.7 M field reads, 120.3 M local/argument reads, 15.0 M arithmetic and comparisons,
3.4 M calls. Millions of runs, and the share of the total:

| what | today | today +lists | limited | limited +lists | removed | removed +lists |
|---|---:|---:|---:|---:|---:|---:|
| field reads, single kind | 0.14 (0.3 %) | 0.14 (0.3 %) | 1.38 (3.0 %) | 1.48 (3.2 %) | 1.38 (3.0 %) | 1.48 (3.2 %) |
| field reads, number only | 0.02 (0.0 %) | 0.02 (0.0 %) | 0.44 (1.0 %) | 0.44 (1.0 %) | 0.44 (1.0 %) | 0.44 (1.0 %) |
| field reads, receiver class known | 1.54 (3.4 %) | 1.54 (3.4 %) | 4.14 (9.1 %) | 4.26 (9.3 %) | 4.14 (9.1 %) | 4.26 (9.3 %) |
| local/arg reads, number only | 5.73 (4.8 %) | 5.76 (4.8 %) | 7.13 (5.9 %) | 7.17 (6.0 %) | 7.13 (5.9 %) | 7.17 (6.0 %) |
| local/arg reads, number or null | 7.10 (5.9 %) | 7.18 (6.0 %) | 8.84 (7.3 %) | 9.12 (7.6 %) | 8.84 (7.3 %) | 9.12 (7.6 %) |
| field writes to one single-kind field | 0.00 (0 %) | 0.00 (0 %) | 1.28 (21.5 %) | 1.29 (21.7 %) | 1.28 (21.5 %) | 1.29 (21.7 %) |
| arithmetic, both operands number only | 1.80 (12.0 %) | 1.81 (12.1 %) | 2.26 (15.0 %) | 2.26 (15.1 %) | 2.26 (15.0 %) | 2.26 (15.1 %) |
| calls with one target | 0.01 (0.3 %) | 0.01 (0.3 %) | 0.64 (18.8 %) | 0.64 (18.8 %) | 0.64 (18.8 %) | 0.64 (18.8 %) |
| calls with one target that cannot sleep | 0.00 (0 %) | 0.00 (0 %) | 0.05 (1.4 %) | 0.05 (1.4 %) | 0.05 (1.4 %) | 0.05 (1.4 %) |
| calls with the receiver class known | 0.03 (0.9 %) | 0.03 (0.9 %) | 0.68 (20.1 %) | 0.68 (20.1 %) | 0.68 (20.1 %) | 0.68 (20.1 %) |
| calls through a wide group | 0.01 (0.3 %) | 0.01 (0.3 %) | 0.01 (0.3 %) | 0.01 (0.3 %) | 0.01 (0.3 %) | 0.01 (0.3 %) |
| dynamic calls | 0.00 (0 %) | 0.00 (0 %) | 0.00 (0 %) | 0.00 (0 %) | 0.00 (0 %) | 0.00 (0 %) |

A receiver class is known when the receiver is an object of one class other than "any" (or null). Following lists moves
the boot-weighted numbers by at most 0.3 points: the hot code reads fields and locals, and the lists it reads come from
fields that are unknown today. The step from Today to the what-ifs is the by-name bound; Removed adds nothing to Limited.

**Hot number-only fields** in the what-ifs (boot reads and writes): `/datum/var/lifeform_declared` and
`/datum/var/has_declarations` 0.17 M each, `/datum/type_table/var/entries_items_len` 0.15 M, `/turf/open/var/immutable_atmos`
0.12 M, `/datum/stat_contrib/var/rel_declared` and `/datum/stat_type_info/var/init_needed` 0.09 M each,
`/datum/system/atoms/var/materialize_suppressed` and `/datum/object_pool/var/max_free` 0.08 M each. Today the list is
empty.

**Speculative arithmetic checks provably unnecessary:** the 1.8 M boot runs whose two operands are proven numbers. The
generated code's failed checks (AOT lane) are runs where the speculation *missed*. Those operands are, by definition, not
number-only, so this analysis removes none of the failures. It only removes the check on runs that already pass.

The lane-1 profile (`ti-prof`, 1 138 M instructions) ranked the hot limited fields with the `/turf/space` numbers first;
the lane-2 profile (`ti2-prof`, a shorter boot of a newer master) does not reach them as often. Both are focus-list boots,
not rounds.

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
- With `BVM_INFER_CHECK_TABLE=<table>` the checker loads a table written by `type-infer --table` onto the model's locations
  instead of solving (lane 2). That checks what the generator would read (fields, globals, and each proc's return, `.`,
  arguments and locals; not `src`), and keeps the check off the boot's clock: the in-process solve with lists followed
  takes about 90 s.
- Nothing in a normal build, in `aot`, or in the generator reads it.

**Lane 2 run** (the today table with list elements followed, `data/ti2/runs/today.table`; `explore` built with
`--features infer-check`; the focus-list boot):

| run | stores checked | violations |
|---|---:|---:|
| first run, table before the fix below | 112 420 939 | 3 |
| boot with the focus list (`data/runtime-boot/focus11.txt`, 11 tests, all passed), table after the fix | 112 564 767 | **0** |

The three violating locations were the loop variables of `for (var/I in typesof(/x/proc))` in
`/datum/controller/global_vars/Initialize` and `callHook`: `typesof()` of a proc path lists procs, and the new list rule
seeded its elements as paths only. A further 573 530 stores per boot have no analysed location (as in lane 1).

**Lane 1 runs.** Both used `explore` built with `--features infer-check`, on `fluffstation.test.dmb`:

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
declarations, `var` blocks and one-line proc headers (for parameter types), skipping proc bodies. It finds 27 223 var
declarations; 1 140 field families and 5 850 parameters are not found by the scan. The analysis never reads them. This is
the contract check of `typed_contracts.md`: fields / parameters.

| comparison | today | today +lists | limited | limited +lists | removed | removed +lists |
|---|---:|---:|---:|---:|---:|---:|
| declared type agrees with every inferred value | 0 / 0 | 0 / 0 | 839 / 29 219 | 839 / 29 291 | 839 / 29 219 | 839 / 29 292 |
| declared an object type, inferred another class (refused) | 0 / 0 | 0 / 0 | 0 / 41 | 0 / 45 | 0 / 41 | 0 / 45 |
| declared an object or list type, inferred another kind (refused) | 0 / 0 | 0 / 0 | 39 / 1 459 | 45 / 1 550 | 39 / 1 459 | 45 / 1 550 |
| declared, inferred unknown (unprovable) | 7 059 / 67 890 | 7 059 / 67 890 | 6 181 / 37 171 | 6 175 / 37 004 | 6 181 / 37 171 | 6 175 / 37 003 |
| untyped, single inferred kind | 0 / 0 | 0 / 0 | 5 847 / 6 769 | 5 861 / 6 922 | 5 851 / 6 769 | 5 865 / 6 922 |
| untyped, mixed or unknown | 19 583 / 32 148 | 19 583 / 32 148 | 13 736 / 25 379 | 13 722 / 25 226 | 13 732 / 25 379 | 13 718 / 25 226 |
| declarable with the proven type: fields / params / lists with one element kind | 0 / 0 / 0 | 0 / 0 / 0 | 6 589 / 20 801 / 0 | 6 605 / 21 026 / 696 | 6 593 / 20 801 / 0 | 6 609 / 21 026 / 697 |

"Declarable" counts the locations whose proven set is one of number, text, one class of object, list or path (null
allowed): the type an automatic declaration would write. The refused fields fall into the groups lane 1 found: a
`var/list/x` that also holds a number or text (`L += "t"` on a null list makes text in DM: `/datum/op_plan.problems`,
`/datum/language.space_chance`), `/icon` vars holding lists from `getFlatIcon`, and the analysis' own over-approximation (a
static cache joined over several uses). The refused parameters are mostly an object type that some caller passes a text or
number to, and classes joined to a common ancestor (`typed_contracts.md` section 2). Examples of both are in
`typed_contracts.md` section 3.

## 11. Plan

**Guards that disappear on today's proof (no game change):**

- **Number checks on locals and arguments** whose reads are number-only: 4.8 % of local/argument reads in the boot
  (5.8 M). A generated body can keep them in an `f32` and skip the tag test on read and on arithmetic.
- **The arithmetic type check** on the 12 % of arithmetic runs (1.8 M) whose operands are both proven numbers.
- **Element checks on 1 690 local lists** whose elements are one kind (328 of one class): a `for (x in L)` over them
  needs no type test on `x`.
- **Nothing on fields, globals or calls:** no field is proven; devirtualisation finds one target on 0.3 % of calls; the
  cannot-sleep fast path on 0 %.

**Typed or unboxed field layout.** Today nothing qualifies. In the what-if worlds about 4 200 fields are number-only, and
the hottest is read and written 0.17 M times in the focus boot. An unboxed slot saves a tag test (about a nanosecond) per
access, so well under 10 ms a boot. Not worth a layout change, which would also need the generator, the host's `vars`
list, VV and savefiles to know the layout.

**Expected gain** from consuming the table today: the local/argument and arithmetic checks above, about 8 M tag tests in
a boot, a few ms (well under 0.1 %). In the what-if worlds: 1.5 M single-kind field reads, 0.64 M calls with one target
(devirtualisable, 0.05 M of them cannot sleep), still under 0.1 % of a boot.

**What would move the numbers**, in order:

1. Bound the by-name writes (section 6, `typed_contracts.md` section 4, rank 1). Without that, fields and parameters stay
   unprovable whatever else improves; with it, how (Limited or Removed) does not matter.
2. Type the values the hot unknowns come from: the stat census record, kernel work items, request answers, handle
   resolution (`typed_contracts.md` section 4, ranks 2 to 6).
3. Class sets instead of one joined class per value, so a parameter's callers are not joined to `/atom`.
4. List elements and wide groups: done (sections 2a and 3); the boot-weighted gain is under 0.3 points.

The generator should not consume the table for fields until (1) is done.

**The table for the generator** (`--table`; `table.rs` writes, parses and looks up), version 2:

```
#rustydream-type-infer 2
#image procs=<n> types=<n> instructions=<n> mode=today
F <root type path> <var name> <kind>
G <global name> <kind>
P <proc path> <shape hash, 16 hex> <ordinal among procs of that path> <ret> <src> <dot> <args, comma separated> <locals, comma separated>
R <proc path> <shape hash> <ordinal> <pc> <receiver class path>
```

- **`kind`:** four hex digits of kind bits (section 2), then `;obj=<path|any>`, `;ty=<path|any|primN>` and
  `;vars=<path|any>` when the kind has those bits. A kind with the list bit whose lists are all followed adds
  `;el=<bits>` (the items) and `;elobj=<class>` when they can be objects, and for an associative list `;val=<bits>` and
  `;valobj=<class>` (what `L[key]` gives). No `el` means the elements are unknown. 2 434 rows of the test image's table
  carry `el`.
- **`R` rows** (lane 2): a field read or write or a call (`pc`: its instruction) whose receiver is an object of that class
  or null on every recorded run of the instruction, from the recording pass. 33 323 sites on the test image. A site with
  no row has an unknown receiver.
- **Fields:** keyed like the image's field families, the root declaring type plus the name. A field of type `T` is the
  family found by walking `T`'s chain to the first type that declares it.
- **Procs:** keyed by path plus `bvm::aot::shape_hash`, the generator's key, so a stale table never matches a changed
  body; the ordinal tells apart several definitions with one path and shape.
- **Lookup:** `Table::parse(text)` (reads versions 1 and 2), then `Table::proc_row(image, proc)` (path and shape) and
  `Table::receivers`. `type-infer --check-table FILE` reads a table back. Lane 2 found the reader rejected every `P` row
  (it wanted ten columns; the writer writes nine) and fixed it: nothing had read a table before the store check did.
- **Soundness:** the table holds only the sound ("today") result, checked by the store check (section 9). The limited
  and removed results are what-ifs and are not written.

## 12. Not verified

- **Production image:** not run. Only `fluffstation.test.dmb`, the game plus the `UNIT_TESTS` code.
- **Store check coverage:** lane 1's boot and 420 of the 8 356 normal-tier tests on the lane-1 table; lane 2's one boot
  on the table with lists followed. Rounds, players, admin tools and savefiles were not exercised, so their writes are
  proven only by the analysis.
- **List elements are checked indirectly:** the store check has no probe on list element stores (section 2a).
- **Builtin variables:** the claim that no builtin variable keeps a reference to a `vars` list or a list (a host list
  variable copies what it is assigned) is a reading of the host code, not a test.
- **Host operations:** "every host operation but `call_ext` and calls keeps no reference to its arguments, and returns
  at most a list it was passed" likewise.
- **Limited and Removed columns:** what-ifs. Limited assumes every by-name write reaches only literal-named variables
  and every dynamic call only named procs; Removed assumes the site classes of section 6a. No game change was made to test
  them, and their recording passes grew three locations after the fixpoint (section 3).
- **Cause attribution:** one source per unknown location, the last that grew it; a count is an upper bound of what
  typing that one source would unlock.
- **Declared types:** the source scan is line-based. 1 140 field families and 5 850 parameters were not found, and a
  declaration inside an unusual macro may be missed.
- **Generator:** the table is not consumed yet. The AOT generator is unchanged; only the reader (`table.rs`) exists.

## 13. Decisions taken without the user (lane 2, overnight)

- **Lists stored by name into more than 256 fields escape** (`ByNameStore`) instead of being followed into each field. It
  is sound (more escapes) and took the today solve from 390 s to 90 s; the precision it gives up is in fields that are
  unknown today anyway.
- **Removed treats a store into a list that only might be a `vars` list as no field write.** Under the change, `vars` is
  read-only outside the modelled sites, so such a store would be a run-time error, not a write. Without this rule Removed
  equals Limited by construction (13 263 such stores).
- **`ask_sequence.put` is bounded to the variables declared below `/datum/ask_sequence`**, as its `sequence_var()` guard
  makes it.
- **The generated `/sound` `operator:=` is a same-type copy** (dropped in Removed, like the species and DNA copies).
- **The store check checks the written table** (`BVM_INFER_CHECK_TABLE`) rather than solving in the boot: the table is
  what a consumer would read, and the solve with lists followed would take a large part of the boot's time cap.
- **`typesof()` lists paths or procs.** The store check found three locals holding procs from `typesof(/x/proc)`; the
  seed was a path only.
