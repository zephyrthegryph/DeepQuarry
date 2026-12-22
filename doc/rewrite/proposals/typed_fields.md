# Typed fields: a census and a staged plan to type every field in DM syntax (proposal, 2026-12-09)

Status: **approved 2026-12-09** (all eight decisions of section 8, as recommended); rollout in progress (section 10). Doc and a report-only counting tool (`analyze sem fields`); no game code changes.
Related: `runtime/docs/type_inference.md` (the whole-program inference), `runtime/docs/typed_contracts.md` (contracts checked at compile
time; change 1, bounded by-name writes, is built), `proposals/typed_values.md` (`SCHEMA` for values DM cannot type), `proposals/dmt.md`
(the typed language; this proposal stays inside DM syntax), `runtime/docs/aot.md` ("Fixed field positions").

**Why.** The user wants every field, parameter and list typed so that (a) the var editor can use declared types, (b) save and load get
simpler, and (c) the RustyDream runtime can prove field types and generate specialised native code. The ruling for inference: a type is
used only where it is statically proven; no asserts and no run-time checks are added. The by-name boundary `set_var_by_name()` already
refuses ill-typed values and is the one run-time check allowed.

**In one paragraph.** Master declares 30,070 fields. A third (9,990) have a DM type: 4,149 a path type, 5,841 a list. Half (14,509) are
untyped but have an initializer that fixes one primitive kind, mostly a number (12,280). 5,517 have no informative declaration at all.
Judged with the rule a compile-time check would use (the right-hand side proven from declared types alone), most field stores
already fit their declaration or initializer kind (90 %). 974 field stores in about 110 fields are **refused**: a value of another kind, mostly a
type path kept in an object var (`/obj/machinery.circuit`, `/obj/structure/closet.closet_appearance`). Nearly all the unproven rest has
four causes: untyped field reads (2,988), untyped proc returns (2,072), untyped parameters (1,327) and list element reads (681). DM can
express every needed declaration except primitive list elements and key and value types, which `SCHEMA` already covers. No new syntax is
needed. Neither DM compiler checks a store, so the rule is the analyzer's. `src` becomes provable with two declaration rules (section 7a).

## 1. Census of declared fields

**How it was produced.** `analyze sem fields` (`tools/analyze/src/sem/field_census.rs`) runs on the analyzer's semantic model: the
dreammaker parse of `fluffstation.dme`, macros expanded, which the generators also use. It runs after `analyze gen`, so the generated
files are in. To rerun from a worktree:

```
bin=$(ANALYZE_STANDALONE=1 bash tools/ci/analyze.sh) && "$bin" gen && "$bin" sem fields --sites sites.tsv --fields fields.tsv
"$bin" sem fields --assume-init-kinds      # the projection after stage 2 (section 6)
```

The run takes about 3 s with the model stored (10 s cold). Test files (`code/tests/`) are left out unless you pass `--with-tests`.
Constants (`var/const`) are left out because they cannot be written.

A **field** is a declaration `(declaring type, name)`. An override on a subtype is a store into its parent's field, not a new field.
Scopes:

| scope | fields |
|---|---:|
| type var (instance) | 25,761 |
| `var/static` / `var/global` on a type | 449 |
| root global (`var/x` at the top level, `GLOBAL_*` lists) | 1,978 |
| `GLOB` holder var (`/datum/controller/global_vars`) | 1,882 |
| **total** | **30,070** |

By declared shape and top-level area. "generated" is `code/engine/_generated/` and `code/_generated/`; "other" is `maps/` and
`interface/`. An "initializer kind" is what the declaring line's value evaluates to, with macros expanded: `5 SECONDS` is a number.

| shape | all | engine | generated | library | domains | content | world | host | defines | other |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| path type, object class (`var/obj/item/x`) | 3,959 | 221 | 112 | 172 | 236 | 3,036 | 114 | 47 | 14 | 7 |
| path type, built-in value (`/icon`, `/matrix`, `/image`, ...) | 190 | 3 | 0 | 10 | 6 | 156 | 8 | 7 | 0 | 0 |
| `var/list/x`, no element type | 5,451 | 762 | 18 | 234 | 370 | 3,648 | 290 | 45 | 36 | 48 |
| `var/list/T/x` (element type) | 258 | 0 | 0 | 2 | 27 | 198 | 30 | 0 | 1 | 0 |
| `var/alist/x` | 132 | 43 | 0 | 5 | 24 | 51 | 8 | 0 | 1 | 0 |
| untyped, `as num` | 3 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 2 | 0 |
| untyped, `as text` | 7 | 0 | 0 | 0 | 0 | 4 | 0 | 0 | 3 | 0 |
| untyped, `SCHEMA()` | 103 | 10 | 0 | 12 | 9 | 66 | 3 | 3 | 0 | 0 |
| untyped, number initializer | 12,280 | 551 | 762 | 379 | 856 | 9,195 | 382 | 36 | 17 | 102 |
| untyped, text initializer | 1,759 | 14 | 31 | 23 | 78 | 1,578 | 12 | 0 | 8 | 15 |
| untyped, type path initializer | 320 | 8 | 5 | 2 | 5 | 298 | 1 | 0 | 0 | 1 |
| untyped, list literal initializer | 73 | 0 | 1 | 0 | 4 | 66 | 0 | 0 | 0 | 2 |
| untyped, resource (`'file'`) initializer | 77 | 0 | 0 | 1 | 3 | 72 | 0 | 0 | 0 | 1 |
| untyped, `= null` initializer | 940 | 1 | 184 | 11 | 73 | 666 | 0 | 3 | 2 | 0 |
| untyped, other initializer (a call, `new`, an expression) | 50 | 0 | 0 | 0 | 1 | 46 | 0 | 3 | 0 | 0 |
| untyped, no initializer | 4,468 | 542 | 237 | 335 | 231 | 2,875 | 108 | 50 | 60 | 30 |
| **total** | **30,070** | 2,155 | 1,350 | 1,186 | 1,923 | 21,956 | 956 | 194 | 144 | 206 |

The same shapes by scope. Globals are mostly lists: 1,150 of the 1,882 `GLOB` vars and 624 of the 1,978 root globals.

| shape | type var | static on type | root global | GLOB |
|---|---:|---:|---:|---:|
| path type, object class | 3,038 | 3 | 758 | 160 |
| path type, built-in value | 127 | 46 | 0 | 17 |
| `var/list`, no element type | 3,345 | 332 | 624 | 1,150 |
| `var/list/T` | 237 | 4 | 0 | 17 |
| `var/alist` | 69 | 0 | 4 | 59 |
| untyped, `as num` / `as text` / `SCHEMA` | 10 / 0 / 102 | 0 | 0 | 0 / 0 / 1 |
| untyped, number initializer | 11,680 | 24 | 576 | 0 |
| untyped, text initializer | 1,752 | 7 | 0 | 0 |
| untyped, `= null` initializer | 940 | 0 | 0 | 0 |
| untyped, list literal / path / resource / other initializer | 487 | 31 | 2 | 0 |
| untyped, no initializer | 3,974 | 2 | 14 | 478 |

Summary:

| | fields | share |
|---|---:|---:|
| a DM type (path, list, list/T, alist, `as num`/`as text`) | 10,000 | 33 % |
| a `SCHEMA` | 103 | 0.3 % |
| untyped, initializer fixes a primitive kind | 14,509 | 48 % |
| untyped, nothing informative (no initializer, `= null`, an expression) | 5,458 | 18 % |

(Section 2 counts 5,517 untyped fields with no kind contract: these 5,458 plus the `SCHEMA` fields whose schema the census does not read as a primitive kind.)

`SCHEMA` heads in use: `num` 41, `schema_text` 41, `schema_path` 9, `schema_any` 7, `int` 6, `schema_msg` 5, `bool` 2, `enum` 1.

## 2. Stores against declarations

**The rule judged** (it is what section 6 proposes as the compile-time check). A store is **proven** when every value the right-hand
side can be, read through declared types alone, fits the target: a literal of the kind, `new /T` of a subtype, null, or a read of a
typed local, parameter, field or `as` proc return. It is **refused** when some value is of another kind or an unrelated class. It is
**unproven** otherwise, and the census names the root cause. An untyped field is judged against the kind its initializer fixes. One
with no informative initializer has **no contract**, so its stores are counted by kind instead.

The model:

- Declared types are trusted on a read. The check is modular: each store is judged once, at its own site.
- An untyped local is inferred inside its proc as the union of everything assigned to it, taking the first root cause when one of
  those is unknown.
- `istype(x, T)`, `ispath(x, T)` and the `is*()` built-ins narrow `x` inside the `if` arm that tests them, and for the rest of the
  block after `if(!istype(x, T)) return` (or `continue`, `break`, `CRASH`). This adds no check: the test is already in the code.
- `for (var/T/x in L)` without `as anything` filters by type in DM, so `x` is proven.
- `locate(/T)` gives a `T` or null; `locate(x, y, z)` gives a turf.
- `var/list/T` elements read as `T`. DreamMaker types `L[i].member` the same way (section 5).
- `src` is taken as the proc's owner type, which is DM's own reading (section 7a says what makes it proven).
- A named argument (`f(a = 1)`) and a keyed list entry are not stores.

Where the stores are:

- **Initializers and overrides** are the type-body values. 42,495 overrides have no contract: they set a field that has no informative
  declaration.
- **proc** stores are assignments in proc bodies.
- **proc (tracked setter)** is a call `set_v(x)` to a generated tracked setter (`auto_tracked.dm`). It is counted as the store into
  `v` that it is, because the setter's own body (`v = value`, `value` untyped) says nothing.
- **by-name setter** stores are the generated `set_var_by_name()` branches. They are the allowed boundary, so they are counted apart
  and left out of the field totals. Their 3,236 "refused" rows are the `if(ispath(value, /T)) x = value` branches the generator writes for every
  `var/T/x` (`code/engine/_generated/var_setters.dm`, the `source_turf` branches): the boundary lets a type path into an object field.

| stage | proven | refused | unproven | wider class | list op on a maybe-null list | no contract | total |
|---|---:|---:|---:|---:|---:|---:|---:|
| initializer | 17,199 | 19 | 1 | 0 | 0 | 998 | 18,217 |
| override | 76,150 | 904 | 44 | 0 | 0 | 42,495 | 119,593 |
| proc | 12,680 | 35 | 4,993 | 22 | 3,729 | 6,588 | 28,047 |
| proc (tracked setter) | 5,660 | 16 | 2,295 | 0 | 0 | 1,904 | 9,875 |
| *by-name setter (boundary, not counted above)* | 16,120 | 3,236 | 14,526 | 0 | 0 | 5,467 | 39,349 |
| *tracked setter body (counted at the call instead)* | 0 | 0 | 3,278 | 0 | 0 | 723 | 4,001 |
| argument into a typed parameter | 135,312 | 1,147 | 6,167 | 2,157 | 0 | 0 | 144,783 |
| `return` in an `as`-typed proc | 931 | 0 | 245 | 9 | 0 | 0 | 1,185 |
| store into a typed local | 28,258 | 378 | 23,705 | 5,382 | 0 | 0 | 57,723 |

**Field stores with a contract** (initializer, override, proc, tracked setter): 111,689 proven, 974 refused, 7,333 unproven, 22 wider
class, and 3,729 list ops (`L += x` on a list that may be null, where DM makes `L` the value `x` itself). Of the 123,747 stores with a contract,
**90 % are proven today.**

**Field stores by the field's declared shape.** "never stored" fields are written only through `set_var_by_name()` (map overrides,
view variables, decoders) or not at all.

| shape | fields | stores | proven | refused | unproven | unproven: wider class | list op (null-sensitive) | no contract | never stored (outside by-name) | stored, every store proven |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| path type (object class) | 3,959 | 2,927 | 2,165 | 613 | 127 | 22 | 0 | 0 | 2,626 | 1,213 |
| path type (built-in value: /icon, /matrix, ...) | 190 | 287 | 222 | 2 | 63 | 0 | 0 | 0 | 32 | 130 |
| var/list, no element type | 5,451 | 23,943 | 19,410 | 265 | 680 | 0 | 3,588 | 0 | 1,065 | 3,100 |
| var/list/T (element type) | 258 | 188 | 139 | 6 | 13 | 0 | 30 | 0 | 149 | 72 |
| var/alist | 132 | 704 | 585 | 0 | 8 | 0 | 111 | 0 | 7 | 63 |
| untyped, `as num` | 3 | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 1 |
| untyped, `as text` | 7 | 4 | 4 | 0 | 0 | 0 | 0 | 0 | 3 | 4 |
| untyped, SCHEMA() | 103 | 461 | 133 | 0 | 86 | 0 | 0 | 242 | 0 | 4 |
| untyped, number initializer | 12,280 | 61,897 | 56,593 | 53 | 5,251 | 0 | 0 | 0 | 288 | 8,998 |
| untyped, text initializer | 1,759 | 30,243 | 29,174 | 6 | 1,063 | 0 | 0 | 0 | 0 | 1,152 |
| untyped, `= null` initializer | 940 | 17,278 | 0 | 0 | 0 | 0 | 0 | 17,278 | 0 | 0 |
| untyped, list literal initializer | 73 | 307 | 301 | 2 | 4 | 0 | 0 | 0 | 1 | 66 |
| untyped, type path initializer | 320 | 2,337 | 2,278 | 26 | 33 | 0 | 0 | 0 | 0 | 291 |
| untyped, resource ('file') initializer | 77 | 689 | 683 | 1 | 5 | 0 | 0 | 0 | 0 | 73 |
| untyped, other initializer (call, new, expression) | 50 | 170 | 0 | 0 | 0 | 0 | 0 | 170 | 0 | 0 |
| untyped, no initializer | 4,468 | 34,295 | 0 | 0 | 0 | 0 | 0 | 34,295 | 873 | 0 |

The "every store proven" column is the set of fields the rule accepts today without an edit.

**Unproven stores by root cause.** "field" means stores into fields (initializer, override, proc, tracked setter). The projection
column is `--assume-init-kinds`: the same judgement after stage 2 declares every untyped field with an informative initializer.

| root cause | field | field after stage 2 | argument | return | local |
|---|---:|---:|---:|---:|---:|
| untyped field read | 2,988 | 675 | 429 | 3 | 372 |
| untyped proc return | 2,072 | 2,109 | 3,309 | 177 | 12,594 |
| untyped parameter | 1,327 | 1,358 | 433 | 0 | 440 |
| list element read (`L[i]`, `for (x in L)`, `pick(L)`) | 681 | 715 | 1,212 | 63 | 9,209 |
| built-in proc result (no result kind in the table) | 211 | 216 | 22 | 0 | 20 |
| operator on an unknown operand | 39 | 33 | 2 | 0 | 4 |
| wider class (`/atom` into `/obj`; needs an `istype` the code does not have) | 22 | 22 | 2,157 | 9 | 5,382 |
| `new` of a computed type | 5 | 5 | 162 | 0 | 790 |
| `json_decode` / `params2list` / file read | 4 | 4 | 3 | 0 | 119 |
| `locate()` by ref or in a list | 2 | 2 | 9 | 0 | 79 |
| the `.` return var | 2 | 2 | 390 | 2 | 22 |
| `call()()` | 1 | 1 | 3 | 0 | 29 |
| unresolved name | 1 | 1 | 187 | 0 | 20 |
| `:` access | 0 | 0 | 2 | 0 | 4 |
| `call_ext()`, `input()`, other | 0 | 0 | 4 | 0 | 3 |

Examples, three per cause (field stores):

- untyped field read: `code/content/abilities/source_actions.dm:93` (/datum/action.name), `code/content/machinery/computer/message.dm:242` (/obj/machinery/computer/message_monitor.temp), `code/content/power/smes_prefabs.dm:106` (/obj/machinery/power/smes.input_level)
- untyped proc return: `code/__defines/verdigris/_bindings_types.dm:1786` (/datum.vg_entity), `code/content/machinery/atmoalter/area_atmos_computer.dm:143` (/obj/machinery/computer/area_atmos/tag.last_scan), `code/content/structures/safe.dm:115` (/obj/structure/safe.dial)
- untyped parameter: `code/content/abilities/item_action_types.dm:6` (/datum/action.name), `code/content/machinery/magnet.dm:63` (/obj/machinery/magnetic_module.magnetic_field), `code/content/shieldgen/shield_gen.dm:238` (/obj/machinery/shield_gen.z_range)
- list element read: `code/content/abilities/op_ability.dm:250` (/datum/action.name), `code/content/integrated_electronics/core/detailer.dm:40` (/obj/item/integrated_electronics/detailer.detail_color), `code/domains/world_model/reagents/reagents.dm:445` (/datum/reagent.strains)
- built-in proc result: `code/content/admin/player_effects.dm:264` (/datum/shadekin.dark_energy), `code/content/mob/freelook/eye.dm:151` (/mob/observer/eye.sprint), `code/content/projectiles/gun.dm:788` (/obj/item/gun.accuracy)
- operator on an unknown operand: `code/content/admin/admin_ranks.dm:41` (/datum/admin_rank.rights), `code/content/nifsoft/nif.dm:572` (/obj/item/nif.health_flags), `code/domains/atmos/components/omni_devices/filter.dm:270` (/obj/machinery/atmospherics.initialize_directions)
- wider class (needs istype narrowing): `code/content/lighting/lighting_source.dm:42` (/datum/light_source.source_turf), `code/engine/kernel/sequence_table.dm:325` (/datum/seq_step.contributor), `code/engine/parts/resolve.dm:888` (/datum/act/op.target_atom)
- new of a computed type: `code/content/gamemodes/endgame/endgame.dm:69` (/datum/controller/global_vars.universe), `code/content/gamemodes/endgame/endgame.dm:69` (/datum/controller/global_vars.universe), `maps/~map_system/maps.dm:157` (/datum/map.default_skybox)
- json_decode/params2list/file read: `code/library/helpers/json_savefile.dm:50` (/datum/json_savefile.tree), `code/world/systems/tgui.dm:138` (/datum/system/tgui.chunk_manifest), `code/world/systems/tgui.dm:154` (/datum/system/tgui.window_geometry_manifest)
- locate() by ref or in a list: `code/content/holodeck/holodeck_control.dm:178` (/obj/machinery/computer/HolodeckControl.linkedholodeck), `code/content/machinery/lightswitch.dm:23` (/obj/machinery/light_switch.area)
- the `.` return var: `code/content/lighting/overlay_lighting.dm:515` (/turf.dynamic_lumcount), `code/content/planet/sun.dm:51` (/turf.dynamic_lumcount)
- call()(): `code/library/machine/fabricator.dm:151` (/datum/fab_run.build_time)
- unresolved name: `code/engine/declare/definition_registry.dm:655` (/datum/scheduled_behaviour.requires_mask)
- refused: `code/content/admin/admin.dm:1073` (/obj/item/paper.stamped), `code/content/emotes/definitions/audible.dm:192` (/datum/decl/emote.emote_sound), `code/content/food/kitchen/smartfridge/service.dm:6` (/obj/machinery.circuit), `code/content/machinery/computer/message.dm:8` (/obj/machinery.circuit), `code/content/mecha/micro/micro_equipment.dm:43` (/obj/item/mecha_parts/mecha_equipment.required_type), `code/content/power/port_gen.dm:110` (/obj/machinery.circuit), `code/content/stockmarket/computer.dm:8` (/obj/machinery.circuit), `code/content/structures/crates_lockers/closets/walllocker.dm:386` (/obj/structure/closet.closet_appearance), `code/content/structures/crates_lockers/crates.dm:658` (/obj/structure/closet.closet_appearance)

**The refused stores** come from about 110 fields, and a few patterns cover them:

- **A type path kept in an object var** until it is replaced by the instance: `/obj/machinery.circuit` (268 stores, declared
  `/obj/item/circuitboard`), `/obj/structure/closet.closet_appearance` (227), `/obj/item/pda.default_cartridge` (35),
  `/obj/item/mecha_parts/mecha_equipment.required_type`, `/obj/effect/anomaly.anomaly_core`, `/obj/item/gun/magnetic.cell`, `capacitor`.
  The generated by-name setter allows this today: a `var/obj/item/x` branch also takes `ispath(value, /obj/item)`
  (`code/engine/_generated/var_setters.dm`, the `source_turf` branches).
- **A list var holding a scalar**: `/obj/item/clothing.valid_accessory_slots` and `restricted_accessory_slots` (declared `var/list`,
  given a bit flag: `code/content/clothing/clothing/clothing_suit.dm:36`), `/datum/shuttle.shuttle_area` (a list or one area type:
  `code/content/shuttles/shuttle.dm:12`, "can be either"), `/datum/language.space_chance`, `/datum/robolimb.monitor_styles`.
- **A sound or text in a list var**: `/datum/decl/emote.emote_sound` (108).
- **Mixed primitives** in untyped fields with a kind: `/obj/item/reagent_containers.volume`, `/obj/item/paper.stamped`, `/datum/ticket.state`.

These match the refusals `typed_contracts.md` section 3 found by inference: the declarations are wrong, and fixing them is stage 1.

**Untyped fields with no informative initializer** (5,517: no initializer, `= null`, or an expression), by the kinds their stores take:

| stores take | fields |
|---|---:|
| one kind: number | 705 |
| one kind: text | 707 |
| one kind: type path | 178 |
| one kind: object | 40 |
| one kind: resource / list / proc | 37 / 23 / 10 |
| several known kinds | 85 |
| an unknown value (the cause is one of the table above) | 2,060 + 456 mixed with known |
| only null | 325 |
| never stored outside the by-name setter | 873 |

So 1,700 of them can be declared from their stores today, and 873 are written only by name (map overrides, view variables, decoders) or
not at all.

## 3. Null

| object-typed fields (4,149) | count |
|---|---:|
| null by default (no initializer or `= null`) | 3,515 |
| ... never assigned a literal null afterwards | 2,992 |
| assigned a literal null somewhere (`x = null`, `QDEL_NULL`) | 526 |
| `= new` initializer | 585 |
| ... every store a `new` (provably never null after construction) | 584 |

| list fields (5,914: declared or list-initialized) | count |
|---|---:|
| null by default | 4,381 |
| assigned a literal null somewhere | 619 |
| written with a compound op (`+=`, `\|=`, `-=`) | 960 |
| list initializer and never assigned null | 1,520 |

| numbers and text | fields |
|---|---:|
| number initializer | 12,280 |
| ... also assigned null | 37 |
| text initializer | 1,759 |
| ... also assigned null | 46 |
| null by default, every other store a number | 705 |
| null by default, every other store text | 707 |

What this decides:

- **Object fields are nullable by nature.** 85 % start null, and the code relies on it (`if(!circuit)`). Only 584 are provably never null,
  all from a `= new` initializer that no store undoes. A "never null" marker would cover 14 % of object fields. Each would also need the
  constructor-order proof of `type_inference.md` section 7, and qdel'd references still read as null in BYOND. **No marker is needed.**
  The runtime can read "never null" as an inferred fact for those 584 (`= new` and only `new` stores) without any syntax.
- **Number and text fields are not.** 99.7 % of number-initialized fields never take null (37 of 12,280 do), and so do 97 % of
  text-initialized ones. `as num` should mean "a number, never null". The 37 + 46 that store null either get a `0` / `""` sentinel or
  stay `as num|null`, which DreamMaker accepts (section 5). The 705 + 707 null-default fields that otherwise hold one kind are
  `as num|null` / `as text|null`, or take a `0` / `""` initializer when null means nothing to them.
- **List fields:** 960 use `+=` on a list that may be null, where DM gives `L` the value itself (`typed_contracts.md` section 3:
  `L += "t"` on a null list makes `L` text). A list field with a compound op should either start as `= list()` or, the house form, be a
  lazy list written through `LAZYADD` (null stays null until the first add, which makes a list). The rule treats a compound op on a
  `var/list` as proven only when the field starts non-null or every write goes through the lazy macros.

## 4. Keyed lists

| keyed list fields | count |
|---|---:|
| any: `var/alist`, a keyed literal initializer, or a store by a non-number key | 1,456 |
| declared `var/alist` | 132 |
| keyed literal initializer (`list("a" = 1)`) | 365 |
| stored into by a non-number key (`L[key] = v`) | 1,210 |
| one known key kind | 499 |
| one known key kind and one known value kind | 378 |

Key to value kinds, top rows: unknown to unknown 368, unknown to list 143, unknown to object 123, text to number 108, unknown to number 106,
text to list 67, text to unknown 67, text to object 40, text to text 38, object to number 28, path to number 25, text to path 24.
"unknown" keys are mostly untyped parameters (`assoc[key] = v` in a helper).

**What expresses them inside DM:** DM has no syntax for a key or value type. `var/alist/T/x` is an error in both compilers, and
`var/list/T/x` types only the element, which for an assoc list is the key. The existing `SCHEMA(T, v, map_of(K, V))`
(`code/engine/declare/schema.dm:161`, with `list_of`, `nullable`, `one_of`) is the form: it already exists, `analyze` already reads it
(`tools/analyze/src/sem/value_schema.rs`), and `ui_shape()` already uses `map_of(schema_text(), ...)` for window data. Proposal: a keyed
list field is `var/list/x` or `var/alist/x` plus `SCHEMA(T, x, map_of(K, V))`. The rule then checks `x[k] = v` (key against `K`, value
against `V`) and types `x[k]` reads as `V`. A list of numbers or texts (no DM element syntax) is `SCHEMA(T, x, list_of(num()))`.
`list_of(schema_ref(/T))` is never needed for objects, because `var/list/T/x` already says it.

Estimate: 378 fields can take a `map_of` from their stores today. The 499 with one key kind get one once their value sources are typed,
and the rest need their parameters typed first (stage 3).

## 5. What DM syntax the two compilers accept

Every row was compiled, not recalled: one snippet per form under the scratch directory, with DreamMaker 516.1687
(`D:/Program Files (x86)/BYOND516/bin/dm.exe`, the install the registry names; `tools/build/lib/byond.ts` finds the same) and with the
published native compiler (`E:/fluff-cache/dmb-bin/v/a280c7aa431dfaed/dmbc.exe compile --no-daemon --no-cache`, one-shot). The snippets are
reproduced in section 9 so they can be rerun. "Checked" means the compiler uses the declared type to reject a bad *member access*; neither
compiler ever rejects a bad *store*.

| need | form | DreamMaker 516.1687 | dmbc (a280c7aa) |
|---|---|---|---|
| object field | `var/obj/item/x` | accepted; `x.bogus` is an error | accepted |
| ill-typed store into it | `x = 5`, `x = "t"`, `x = new /datum/thing`, `x = /obj/item` | **accepted, no diagnostic** | accepted |
| ill-typed initializer | `var/obj/item/x = 5` | accepted | accepted |
| list with an element type | `var/list/obj/item/L` | accepted; `L.len` fine, `L.bogus` error, **`L[1].bogus` error, `L[1].name` fine**: the element type is known | accepted; `L[1].bogus` reported as an unsupported semantic query, not an undefined var |
| same, old form | `var/obj/item/L[0]`, `var/obj/item/M[]` | accepted, same element typing (`L[].bogus_var: undefined var`) | same as above |
| nested list | `var/list/list/LL`, `LL[1].len` | accepted | accepted |
| store into a typed list | `L = 5` | accepted | accepted |
| alist | `var/alist/a`, `var/list/b = alist("k" = 1)`, `for (var/k, v in a)` | accepted | accepted |
| alist with an element type | `var/alist/obj/item/a` | **error** `undefined type: /alist/obj/item` (at the use) | error `undefined type path` |
| number / text field after an initializer | `var/n = 0 as num`, `var/static/s = 5 as num`, `var/z = null as num\|null`, parameter `k = 3 as num` | accepted, no check | accepted |
| number / text field | `var/n as num`, `var/t as text`, `var/z as num\|null` | accepted, no check (`n = "text"` compiles) | accepted, treated as untyped |
| a path type for primitives | `var/num/n`, `var/text/t` | the declaration compiles, any use is `undefined type: /num` | error at use |
| object `as` on a field | `var/x as /obj/item` | **error** `input type (/obj/item) must be atomic` | accepted (divergence) |
| typed parameters | `proc/f(n as num, t as text, obj/item/I, list/L, z as num\|null)` | accepted; a call `f("text", 5, new /datum/thing, 7)` **compiles** | accepted |
| list `as` on a parameter | `f(L as list)`, `f(M as /list)` | error `Bad input type: list` | error `unsupported parameter input annotation` |
| untyped parameter member | `proc/f(J) ... J.name` | **error** `J.name: undefined var` | accepted (divergence) |
| return type, object | `proc/item() as /obj/item`; `item().name`, `item().bogus` | accepted; `item().bogus` error: the return type is used | accepted; `.bogus` unsupported query |
| return type, primitive | `proc/n() as num`, `as num\|null`, `as text`, `as /list` | accepted; `n().bogus` error | accepted |
| return `as path` | `proc/p() as path` | error `path: undefined var` | error `unsupported procedure return annotation: path` |
| ill-typed return | `proc/item() as /obj/item { return new /datum/thing }`, `proc/n() as num { return "x" }` | **accepted** | accepted |
| untyped return, member | `proc/item() { return new /obj/item }`, `item().name` | accepted (no check at all through an untyped call) | accepted |
| local from typed return | `var/x = item(); x.name` | error `x.name: undefined var` (the local is untyped) | accepted (divergence) |
| typed local, ill-typed init | `var/obj/item/I = new /datum/thing` | accepted | accepted |
| typed local `as` | `var/n as num` in a proc | accepted, no check | **unsupported local declaration** (divergence: blocks the build) |
| untyped receiver | `var/x = new /datum/thing; x.name2 = "b"` | **error** `x.name2: undefined var` | accepted (divergence) |
| typed loop, unfiltered | `for (var/obj/item/I as anything in L)` | accepted | accepted |
| a strictness pragma | `#pragma TypeMismatch error` | error `unrecognized pragma` | accepted (ignored) |

What this settles:

- **DM can declare every kind the census needs except primitive list elements and keyed-list key/value types.** Objects and
  lists are path types; numbers and text are `as num` / `as text` on fields, parameters and returns; an object element type is
  `var/list/T/x`. A list of numbers or texts, and the key and value types of an assoc list or alist, have no DM syntax:
  `var/list/num/x` is "undefined type /num" at the first use, `var/alist/T/x` is an error. That is the one place a non-DM form is
  needed, and `SCHEMA(T, v, list_of(...))` / `map_of(K, V)` already is that form (section 4).
- **Neither compiler checks a store.** DreamMaker uses declared types only to resolve `.member` (and, through `var/list/T`, `L[i].member`).
  Every proof in this document is therefore the analyzer's, never DreamMaker's: the rule of section 6 is a lint over the parse, and the
  compilers only have to accept the declarations.
- **DreamMaker rejects `x.f` on an untyped local or parameter `x`.** Since CI cross-checks with DreamMaker, a `.` access in the game has
  either a declared receiver or the result of a call (`f().x`), which DreamMaker leaves unchecked when `f` has no `as` type. So a field
  store's target is known statically except through a call result: the census found 72 such stores (`f().x = v` with `f` untyped) and
  7 through `:`; every other store target resolves.
- **dmbc divergences found** (DreamMaker errors that dmbc accepts: untyped receiver, `as /obj/item` on a field, untyped parameter member;
  one dmbc error DreamMaker accepts: a local `var/n as num`). The first three mean a dmbc-only local build can pass code CI rejects; the
  last means the local `as num` form cannot be used until dmbc supports it. Fixed in rollout step B1 (section 10): dmbc now reports the
  three DreamMaker errors (`x.name: undefined var` on an untyped local or parameter, `input type (/obj/item) must be atomic` on a field)
  and accepts the local `var/n as num` (and `var /T/x`, a space after `var`, which it had read as untyped).

## 6. The proposal

### 6a. Declaration forms (all DM, all accepted by DreamMaker 516.1687)

| what the field holds | form | notes |
|---|---|---|
| an object | `var/obj/item/x` | as today |
| a list of anything | `var/list/x` | as today |
| a list of objects | `var/list/obj/item/x` | DreamMaker already types `x[i].member` |
| a keyed list, a list of numbers or text | `var/list/x` + `SCHEMA(T, x, map_of(K, V))` / `list_of(num())` | no DM syntax exists |
| a number | `var/x = 0 as num` | `as num\|null` when null is meaningful |
| a text | `var/x = "" as text` | `as text\|null` likewise |
| a type path | `var/x = /obj/item/stack` + `SCHEMA(T, x, schema_path(/obj/item/stack))` | `var/x as path` is a DreamMaker error |
| a refusal reason | `SCHEMA(T, x, schema_msg())` | as `typed_values.md` |
| anything (a hook's reply) | `SCHEMA(T, x, schema_any())` | an explicit opt-out: the field is untyped on purpose |
| a parameter | `proc/f(obj/item/I, n as num, t as text)` | DM accepts; `list/L` for lists (`L as list` is an error) |
| a return | `proc/f() as /obj/item`, `as num`, `as text`, `as /list` | DM accepts and types `f().member` by it |

The `as` form goes after the initializer (`var/x = 0 as num`, `var/static/s = 5 as num`, `var/z = null as num|null`, a parameter
`k = 3 as num`): verified to compile with both compilers (snippet `t17_as_init`).

### 6b. The compile-time rule

A store into a location with a declared type (field, global, parameter at each call, typed local, `as` return) whose value the rule
cannot prove is a build error. The rule is the judgement of section 2: modular, declared types trusted on reads, `istype` narrowing,
no flow analysis across procs. It is an `analyze` lint (`typed_stores`), built from the census code with the census's own counts as
its first baseline. A new unproven or refused store fails; an existing one is a baseline row that only shrinks, like the other ratchets.
It moves into `dmbc` with the one-frontend merge (`proposals/one_frontend.md`).

Nothing runs at run time. Only the analyzer judges a store: neither DM compiler checks one (section 5), and the shipped game carries no
check.

### 6c. What to do with a site the rule cannot prove, without adding a check

In order of preference:

1. **Type the source.** Give the proc an `as` return, type the parameter, declare the field. This is what clears the big causes:
   untyped proc returns (2,072 field stores, 12,596 local stores) and parameters (1,327) are declarations missing one step upstream.
2. **Use the test that is already there.** An `if(istype(x, T))` that the code already makes proves `x` inside. The rule reads it, so
   reordering a store into the arm that tests is allowed. Adding a new `istype` only to satisfy the rule is not; that would be a
   run-time check.
3. **Type the container.** A list element read becomes proven when the list is `var/list/T` or has a `list_of` / `map_of` schema.
4. **Enter by name.** Decoded data (`json_decode`, savefiles, SQL rows, `params2list`, `input()`) enters through `set_var_by_name()` or
   `schema_write()`, the allowed boundary, instead of a plain store.
5. **Leave it untyped on purpose.** `SCHEMA(T, x, schema_any())` says "any value" and the field gets no contract. Its readers stay
   unproven downstream, and the runtime keeps the generic path for it. This is the honest answer for the few fields that really hold
   several kinds.

The rule never accepts a store it cannot prove, and nothing is cast or asserted.

### 6d. Rollout (fields first), with counts

| stage | what | locations | edits (estimate) | the rule then holds for |
|---|---|---:|---|---|
| 0 | land `typed_stores` as report-only over this census; fix the by-name setter so a `var/obj/...` branch no longer takes a path (stage 1 decides how the path fields are split) | - | about 5 files of tooling | - |
| 1 | **declared fields** (path, list, `list/T`, alist): fix the refusals, then ratchet | 9,990 fields | about 110 fields with refused stores (split the path-in-object fields into `x_type` + `x`, the scalar-in-list fields into a flag var); 900 unproven stores fixed upstream in stages 4 and 5 | every store into an object or list field |
| 2 | **untyped fields with an informative initializer**: one codemod adds `as num`, `as text`, `schema_path` or `list` to the declaring line | 14,509 fields | 14,509 declaring lines, mechanical (`analyze fix` writes them); 88 refused stores and the 83 null-storing number and text fields by hand | 7 more points of field stores; untyped field reads drop from 2,988 to 675 |
| 3 | **the remaining untyped fields**: declare from their stores where one kind is proven (1,700), delete or `schema_any` the rest | 5,517 fields | 1,700 by codemod; 873 never stored by hand (often dead); 2,500 wait on stages 4 and 5 | all fields |
| 4 | **returns**: `as` on every proc whose returns are proven one kind (inferred by the same evaluator) | 1,129 typed today of 128,264 | thousands of procs, codemod; the hand part is the procs whose returns mix kinds | the largest cause: 2,072 field and 12,596 local stores |
| 5 | **parameters**: type the 36,608 untyped hand-written parameters from their call sites; generated setters get typed `value` parameters (the tracked setters and `set_var_by_name` per declared type) | 36,608 hand-written + generated | codemod from call sites; the 1,141 refused arguments by hand | arguments: 6,171 unproven, 1,141 refused today |
| 6 | **locals and list elements**: typed locals are already 56,049 of 89,444 hand-written; the rest infer from the proc | 33,395 untyped locals | none needed for the rule (locals are inferred); `var/list/T` and `map_of` for the 1,456 keyed and the element-typed lists | element reads (681 field, 9,221 local) |

The rule turns from report-only to a hard ban per stage, once that stage's baseline is empty or nearly so. Stages 4 and 5 are where the
remaining unproven stores of stages 1 to 3 clear, so stages 1 to 3 run under a baseline that stages 4 and 5 shrink.

### 6e. What the var editor and save and load gain

At run time DM has no declared types (the DMB keeps none for vars), so both read a **generated type table**. The analyzer emits it, as it
already emits `var_setters.dm`, one row per field with its declared kind.

| after stage | var editor | save and load |
|---|---|---|
| 1 | a typed picker (an instance of `/T` or null; a list editor) for 9,990 fields, and refusal of a wrong kind through `set_var_by_name()` as today | object and list fields serialise by kind without guessing; a path no longer appears where an object is declared |
| 2 | number and text fields get number and text editors, with ranges from `SCHEMA` where it is declared (24,500 fields with a kind) | numbers and text are written and read with no type sniffing, and the boundary refuses a wrong kind |
| 3 | every field has a kind; `schema_any` fields are marked as free-form | the serializer needs no fallback path; a field with no table row is a build error |
| 4 to 6 | (no new fields) | (no new fields); the runtime gets typed returns, parameters and elements |

For RustyDream, each stage adds proven locations to the typed-locations sidecar of section 7b. The by-name boundary stays the one
run-time check.

## 7. `src`, and declared types in the image

### 7a. What would make `src` provable

The AOT lane (`runtime/docs/aot.md`, "Fixed field positions") found 277 more direct `src` field sites in the top 300 bodies that need
`src` to be the proc's owner type, and could not use them because `call(obj, proc)` may enter a proc with any `src`. Measured on
DreamDaemon 516.1687 (snippet `callsrc.dm`, section 9):

| entry | what runs | `src` |
|---|---|---|
| `call(B, /datum/a/proc/foo)()`, `B` a `/datum/a/b` that overrides `foo` | **`/datum/a/foo`** (not the override: a path call is not virtual) | `/datum/a/b` |
| `call(B, "foo")()` | `/datum/a/b/foo` (virtual, by name) | `/datum/a/b` |
| `call(C, /datum/a/proc/foo)()`, `C` an unrelated `/datum/c` | `/datum/a/foo` | **`/datum/c`**: any object |
| `call(C, "foo")()` | runtime error `undefined proc or verb /datum/c/foo()` | - |
| `O.verbs += /datum/c/proc/bar` on an `/obj` | accepted | an `/obj` would run `/datum/c/bar` |

So there are exactly two ways into a proc with a `src` outside its owner type: a **proc path called with an object**
(`call(obj, /T/proc/x)`) and a **verb added to an object of another type** (`A.verbs += /T/proc/x`). A call by name (and so every
`PROC_REF` / `TYPE_PROC_REF`, which expand to `nameof(...)`, a text: `code/__byond_version_compat.dm:28-33`) finds the definition on
the object's own chain, so `src` is always a subtype of the owner of the definition that runs.

On master (`git grep`, production code): no `call(<object>, <proc path literal>)` site; `GLOBAL_PROC_REF` paths are called only without
an object (`call(handler)(A)` in `hook_call`, `code/engine/actions/hooks.dm:498`); the one `verbs +=` writer is `verb_store_write`
(`code/engine/present/verb_store.dm:241`), fed by the granted-verb declarations. The cases that remain open are values, not literals:
a `call(x, y)` whose `y` the analysis cannot prove is text (401 `call(` sites in production code, most in the kernel, sorts, astar and
stats), and the granted-verb paths.

The rule that makes `src` provable, with no run-time check:

1. **A `call(object, P)` must have `P` proven text** (the parameter or field that carries it is `as text` or has a text `SCHEMA`; a
   `PROC_REF` literal is text). A proc path is allowed only without an object (`call(P)(...)`), which has no `src`. This is a store rule
   like every other in section 6: the value flowing into `call`'s proc argument must be proven, and the callback datum's proc field
   (`/datum/callback`, the kernel work items) is a field like any other. Edits: the fields and parameters that carry a proc name get
   `as text`; a carrier that also takes paths splits into two fields (name, global path).
2. **A granted verb's owner type must be a supertype of the holder** (`/mob/living/proc/x` granted on a `/mob/living/carbon` is fine; on
   an `/obj` it is refused). The grant is a declaration entry, so the analyzer checks it at the declaration; `verb_store_write` takes
   only declared keys. No run-time check.
3. **Host entries** (`New`, `Topic`, the mouse procs, `Login`, ...) are called by the host on an object of the owner type: already true.

Under 1 to 3, `src` is proven to be the owner type for every proc, so `src` reads and writes join the typed receivers of section 6
(the 277 AOT sites, and the `src`-implied field stores the census already counts as proven).

### 7b. Should declared local and argument types be carried into the image?

The DMB keeps no declared types for locals and arguments, so `rustydream-image` cannot see them, and the type-inference table must
re-derive every local from flow (`type_inference.md` section 10 scans the source for parameters for the same reason).

Recommendation: **yes, but only proven types, and from the compiler, not the DMB.** A declared type in DM is a claim nothing checks
(section 5: `var/obj/item/I = new /datum/thing` compiles in both compilers), so an image that trusted declarations would be unsound in
exactly the way the user's rule forbids. The native compiler already parses every declaration and will run the store rule of section 6;
it should emit, beside the DMB, a **typed-locations sidecar** keyed like the type-infer table (proc shape hash and ordinal, location
index): for each field, global, parameter, local and return, the declared type and whether the store rule proved every store into it.
The image loads only the proven rows. Then:

- the AOT generator gets typed locals and arguments without whole-program inference (those of the 1,048 unproven sites whose receiver is a local or
  argument), and proven fields once stage 1 is through;
- the type-infer solve can seed its locations from the proven rows and only infer the rest (cheaper, and a disagreement between the two
  is a bug in one of them: a free cross-check);
- nothing at run time depends on an unproven declaration.

**Built (step E).** `analyze sem typed-locations [--with-tests] [--out FILE]` writes the sidecar from the store rule, and
`type-infer --typed FILE` reads it beside the image and checks every row against the inferred kinds (`runtime/tools/type_infer_runs.sh`
writes it and passes it to the `today` run). A pass of the census proves a store against the declarations it reads, so the sidecar runs
it strictly to a fixed point: every read trusts only what the previous pass proved, parameters are never trusted (the open calls), and
typed list elements are trusted only from a field, global, local or `list/T` parameter whose element stores were all judged and whose list
never escaped (`tools/analyze/src/sem/field_census/list_elements.rs`: whole stores must be fresh lists of proven members or the same element
type, `L[i] =`, `+=`, `|=`, `Add`/`Insert`/`Splice` are judged, each argument is a whole store into its `list/T` parameter, and any read of the
list as a value that something may keep untrusts it, except passing it to a still-trusted parameter of the same element type; the sidecar's
`E` rows). The generated tracked setters and list mutators declare the var's element type on their argument. A typed list the program
reaches by name (a string, the name after a `::` in a text such as a relation end `"/T::v"`, or a `nameof()` naming it that is kept, returned or handed to a parameter that reaches `vars[...]` or
`set_var_by_name()`: the engine's relation, list-state and per-type lists, `sem/field_census/by_name.rs`) is never element-trusted and
its by-name branch shares what it is given, as before; every other typed list's by-name branch tests the elements and stores a copy,
and `get_var_by_name()` / `global_var_by_name()` hand it out as a copy, so an editor changes its copy and writes it back by name
(`tools/analyze/src/gens/var_getters.rs`). Reach is by owner where the receiver is proven: a name used at `src`'s by-name access (a bare
`vars[...]` or `set_var_by_name()`), at `global.vars[...]`, or handed to a parameter that reaches through an argument the caller proves
(its `src`, `global`, or its own parameter, followed through the calls) reaches only the vars of that name whose owner is related to the
receiver's type; any other receiver, and a name kept with none, reaches every var of the name (fail closed, no run-time check). The sidecar
header counts why each untrusted list location is untrusted (`#elements blocked`) and how the reached names get in (`#reached names`).
The per-proc name summaries are cached per file by its content (an `incr` store), so a `gen` after a body edit walks only the edited files. A raw `X.vars[k]` takes only a literal or `nameof()` key (`lints::byname_read`, a hard ban),
which names the var like any other name value. Six passes on master (before element rows):

| location | proven | declared |
|---|---:|---:|
| type fields and statics | 11,218 | 21,049 |
| root globals | 1,376 | 1,386 |
| locals | 15,372 | 48,446 |
| returns | 550 | 1,025 |
| parameters | 0 | 75,799 |

Keys: a field by declaring type and name (the image's field family), a proc by owner type, name and ordinal among that owner's
definitions of the name in compile order (not the shape hash, which only the image can compute; a stale row finds no location or a
second local of the name and is reported "not found"). `type-infer --typed-check FILE` solves without it and reports each row as agrees,
narrows (what seeding gains) or disjoint (the two share no value but null: a dead branch, or a bug in one of them).

**Seeded (after E).** `type-infer --typed FILE` starts the solve from the sidecar: each found row caps its location (`Model::caps`,
`typed::seed`): every value written there is met with the proven kind (bits outside it go, an object class outside it narrows to the
classes under it), and a capped local is capped in the block's state too. `runtime/tools/type_infer_runs.sh` seeds the `today` run, so
`today.table` (what the AOT generator reads) carries the proven kinds. The store check on the seeded table found 45 violating locations,
all typed loop variables that filter (`for (var/T/x in L)` without `as anything`): the image stores every element into the variable and
then tests it, so the variable's location does hold other values; a read after the test is a `T`. The sidecar now leaves those out
(`ProcFacts::filtered`; strict reads still trust them): production locals 15,372 -> 11,034 rows (with tests 21,183 -> 16,170). Current
master, production sidecar: fields 10,874 of 21,047, globals 1,376 of 1,386, locals 11,034 of 48,441, returns 549 of 1,025, parameters 0.

One kind per location on `fluffstation.test.dmb`, today run with lists followed (`--typed-check` against `--typed`):

| location | unseeded | seeded | unknown, unseeded -> seeded |
|---|---:|---:|---:|
| type fields | 10,697 of 27,804 | **11,006** | 16,664 -> 16,376 |
| globals | 3,257 of 4,792 | **3,263** | 1,494 -> 1,465 |
| locals | 62,462 of 163,971 | **62,949** | 81,423 -> 77,989 |
| returns | 134,257 of 145,575 | **134,349** | 9,377 -> 9,229 |
| parameters | 0 of 130,095 | 0 | 130,095 |

Seeded, every found row agrees with the solve but 31 locals (a `/savefile` class the image's hierarchy does not name). The fixpoint
takes 148 s seeded, 195 s unseeded. Store check (`explore` with `--features infer-check`, `BVM_INFER_CHECK_TABLE` = the seeded
table, the focus-list boot): **305,158,664 stores checked, 0 violating locations** (first run, before the loop fix: 45). The boot's
tests failed on a harness resource the native image lacks (`icons/obj/power_cells.dmi` has no bytes), not on the check.

The cross-check on `fluffstation.test.dmb` (sidecar with `--with-tests`: 11,516 fields, 1,494 globals, 21,331 locals, 580 returns):

| rows | agree | narrow | disjoint | not found |
|---|---:|---:|---:|---:|
| fields | 11,094 | 409 | 0 | 13 |
| globals | 1,468 | 16 | 0 | 10 |
| locals | 12,290 | 8,250 | 4 | 787 |
| returns | 544 | 36 | 0 | 0 |

It found three faults on the way, all fixed before landing: the reader keyed procs by the image's display name (`set name` changes
it), not the path; a proc that declares a local name twice (`var/obj/item/x` in one loop, `var/x` in another) was one census entry, so
the second declaration's stores were judged against the first's type (the strict pass now trusts no redeclared local); and the base
space critter evolved into a type that does not exist (step D). The four disjoint rows are dead branches: `istype(load,
/datum/vehicle_dummy_load)` on a vehicle whose `load` is `/atom/movable` (the trolley's dummy load was refused by `set_var_by_name`, so
loading a machine onto a trolley always failed; the machine is now the load itself, inside the trolley, and the dummy type is gone) and `isobserver()` of a `/mob/living/carbon/human`. Not found: test and benchmark
code the test image leaves out, locals declared in `#if` branches, and procs whose definitions the image counts differently (`Move`,
`New`). Not verified: a savefile object read (`F >> obj`) writes the object's saved vars without a store the rule sees.

Open point: the sidecar is one more output of `dmbc`; DreamMaker builds (CI's cross-check) have none, which is fine because only the
native runtime reads it.

## 8. Decisions (approved by the user 2026-12-09, all eight as recommended)

1. **Number and text fields: `as num` / `as text` on the var line, or `SCHEMA(T, v, num())`?** Recommendation: `as num` / `as text`,
   which is DM syntax on the declaring line, readable by DreamMaker, dmbc and the analyzer. Keep `SCHEMA` for what DM cannot say (paths,
   keyed lists, primitive elements, messages, ranges).
2. **A never-null marker?** Recommendation: no. Object fields are 85 % null by default and only 584 are provably never null.
   Numbers and text are non-null by default under `as num` / `as text`, and `as num|null` marks the rest.
3. **Fields that hold a type path, then an object** (about 110 fields, 974 refused stores): split into `x_type` (a `schema_path`) and
   `x` (the object), or declare them `schema_any`? Recommendation: split. It is the honest declaration, and the by-name setter then stops
   accepting paths into object fields.
4. **Strictness of the rule:** a ratchet with a baseline from day one (new unproven stores fail), or report-only until stage 3?
   Recommendation: a ratchet from day one, as every other lint here. The baseline is the census output.
5. **Typed generated setters** (`set_v(T/value)`, typed `set_var_by_name` branches for `as num` / `as text`): recommendation yes. It
   costs nothing at run time beyond the boundary check that already exists, and it moves 2,295 tracked setter stores from the setter
   body to their callers.
6. **The `src` rules of 7a** (an object `call()` takes a name, never a proc path; a granted verb's owner must be a supertype of its
   holder): recommendation yes. Neither has a production site today, so the rules only keep it that way.
7. **The typed-locations sidecar of 7b** (dmbc emits proven declared types; the image reads only proven rows): recommendation yes, once
   the rule runs in dmbc.
8. **Where the rule lives:** an `analyze` lint now, and `dmbc` after the frontend merge. Recommendation: build it in `analyze` from this
   census code now; do not wait for the merge.

## 9. Not verified, and limits of the census

- The rule's evaluator is flow-insensitive for untyped locals (the union of all their assignments) and narrows only on `istype` /
  `ispath` / `is*()` tests of a local. A flow-sensitive checker would prove more stores, never fewer. The counts are an upper bound on the
  edits.
- `src` is the owner type (DM's reading); section 7a says when that is true.
- Built-in proc results come from a table of about 140 names (`builtin_result`). A built-in not in it is "built-in proc result" (211
  field stores).
- `.dmm` map overrides are not stores here (the map preloader writes through `set_var_by_name()`).
- The DreamMaker snippets were compiled with the BYOND 516.1687 install at `D:/Program Files (x86)/BYOND516`. CI's cross-check uses the
  same major version.

DM snippets used in section 5 and 7a (one file each in the run; `/datum/thing` with `var/name2` and an empty `/obj/item` are declared
in each):

```dm
// ---- t01_path_field.dm

/datum/holder
	var/obj/item/x
/datum/holder/proc/f()
	x = new /obj/item
	x = new /datum/thing
	x = 5
	x = "text"
	x = /obj/item
// ---- t02_path_init.dm

/datum/holder
	var/obj/item/x = 5
// ---- t03_list_elem.dm

/datum/holder
	var/list/obj/item/L
/datum/holder/proc/f()
	L = list(new /obj/item)
	var/obj/item/I = L[1]
	world.log << I.name
	world.log << L[1].name
	L = 5
// ---- t04_bracket.dm

/datum/holder
	var/obj/item/L[0]
	var/obj/item/M[]
/datum/holder/proc/f()
	L += new /obj/item
	world.log << L[1].name
	world.log << M
// ---- t05_as_num_field.dm

/datum/holder
	var/n as num
	var/t as text
	var/z as num|null
/datum/holder/proc/f()
	n = "text"
	t = 5
// ---- t06_as_param.dm

/datum/holder/proc/f(n as num, t as text, obj/item/I, list/L, z as num|null)
	return n
/datum/holder/proc/g()
	f("text", 5, new /datum/thing, 7)
// ---- t07_return.dm

/datum/holder/proc/item() as /obj/item
	return new /obj/item
/datum/holder/proc/num() as num
	return "text"
/datum/holder/proc/lst() as /list
	return list()
/datum/holder/proc/g()
	world.log << item().name
	var/obj/item/I = item()
	world.log << I
// ---- t08_num_path.dm

/datum/holder
	var/num/n
	var/text/t
// ---- t09_alist.dm

/datum/holder
	var/alist/a
	var/list/b = alist("k" = 1)
/datum/holder/proc/f()
	a = alist("x" = 1)
	b["y"] = 2
	for(var/k, v in a)
		world.log << "[k] [v]"
// ---- t10_untyped_recv.dm

/datum/holder/proc/f()
	var/x = new /datum/thing
	world.log << x.name2
	x.name2 = "b"
// ---- t11_static.dm

/datum/holder
	var/static/obj/item/s
	var/global/list/obj/item/g
var/global/obj/item/gg
var/list/obj/item/gl
// ---- t12_as_local.dm

/datum/holder/proc/f()
	var/n as num
	n = "text"
	var/obj/item/I as obj
	return n
// ---- t13_proc_dot.dm

/obj/item/proc/size() as num
	return 1
/datum/holder/proc/item() as /obj/item
	return new /obj/item
/datum/holder/proc/g()
	return item().size() + 1
// ---- t14_for_typed.dm

/datum/holder
	var/list/obj/item/L = list()
/datum/holder/proc/f()
	for(var/obj/item/I as anything in L)
		world.log << I.name
	for(var/I in L)
		world.log << I:name
// ---- t15_as_path_field.dm

/datum/holder
	var/x as /obj/item
// ---- t16_as_list_param.dm

/datum/holder/proc/f(L as list, M as /list)
	return L
// ---- n03_list_elem_bad.dm

/datum/holder
	var/list/obj/item/L
/datum/holder/proc/f()
	world.log << L.len
	world.log << L[1].bogus_var
	world.log << L[1].name
// ---- n03b_list_elem_type.dm

/datum/holder
	var/list/obj/item/L
/datum/holder/proc/f()
	world.log << L.type
	world.log << L.bogus_var
// ---- n04_bracket_bad.dm

/datum/holder
	var/obj/item/L[0]
/datum/holder/proc/f()
	world.log << L.len
	world.log << L[1].bogus_var
// ---- n07_return_bad.dm

/datum/holder/proc/item() as /obj/item
	return new /obj/item
/datum/holder/proc/g()
	world.log << item().bogus_var
// ---- n07b_return_untyped.dm

/datum/holder/proc/item()
	return new /obj/item
/datum/holder/proc/g()
	world.log << item().name
// ---- n08_num_path_bad.dm

/datum/holder
	var/num/n
/datum/holder/proc/f()
	world.log << n.bogus_var
// ---- n09_alist_typed.dm

/datum/holder
	var/alist/obj/item/a
/datum/holder/proc/f()
	world.log << a.len
// ---- n17_list_proc_elem.dm

/datum/holder/proc/lst() as /list
	return list()
/datum/holder/proc/g()
	world.log << lst().len
	world.log << lst()[1]
// ---- n18_as_num_proc_ret_dot.dm

/datum/holder/proc/n() as num
	return 1
/datum/holder/proc/g()
	world.log << n().bogus
// ---- n19_as_returntype_combo.dm

/datum/holder/proc/n() as num|null
	return 1
/datum/holder/proc/t() as text
	return "a"
/datum/holder/proc/p() as path
	return /obj/item
// ---- n20_param_path_dot.dm

/datum/holder/proc/f(obj/item/I, J)
	world.log << I.name
	world.log << J.name
// ---- n21_list_of_list.dm

/datum/holder
	var/list/list/LL
/datum/holder/proc/f()
	world.log << LL[1].len
// ---- n22_as_type_dot.dm

/datum/holder/proc/item() as /obj/item
	return new /obj/item
/datum/holder/proc/g()
	var/x = item()
	world.log << x.name
// ---- n23_ret_mismatch_path.dm

/datum/holder/proc/item() as /obj/item
	return new /datum/thing
/datum/holder/proc/n() as num
	return "x"
// ---- n24_as_text_param_call.dm

/datum/holder/proc/f(n as num)
	return n
/datum/holder/proc/g()
	return f("x")
// ---- n25_static_typecheck.dm

/datum/holder/proc/g()
	var/obj/item/I = new /datum/thing
	return I
// ---- n26_pragma.dm

#pragma TypeMismatch error
/datum/holder/proc/g()
	var/obj/item/I = new /datum/thing
	return I
// ---- callsrc.dm
	world.log << "b.foo ran, src=[src.type]"
/datum/c
/datum/c/proc/bar()
	world.log << "c.bar ran, src=[src.type]"
/world/New()
	..()
	var/datum/a/b/B = new
	call(B, /datum/a/proc/foo)()
	call(B, "foo")()
	var/datum/c/C = new
	try
		call(C, /datum/a/proc/foo)()
	catch(var/exception/e)
		world.log << "path call on unrelated type: error [e]"
	try
		call(C, "foo")()
	catch(var/exception/e2)
		world.log << "name call on unrelated type: error [e2]"
	var/obj/O = new
	O.verbs += /datum/c/proc/bar
	world.log << "obj verbs: [length(O.verbs)]"
	shutdown()
/obj/proc/probe()
	O_probe()
/proc/O_probe()

// ---- t17_as_init.dm
/datum/thing
	var/name2 = "a"
/obj/item

/datum/holder
	var/n = 0 as num
	var/t = "" as text
	var/z = null as num|null
	var/static/s = 5 as num
	var/obj/item/I = null
/datum/holder/proc/f(obj/item/J, k = 3 as num)
	n = "text"
	return n + k
```

## 10. Rollout log

| step | what | landed |
|---|---|---|
| A | the store rule as the `typed_stores` lint, baseline = today's refused, unproven and list-op field stores (11,551 rows) | 9f60581807b2 |
| B1 | dmbc front-end fixes for the four divergences of section 5 | fde585a19e6f |
| B | the codemod (`analyze sem annotate-as --apply`): 12,328 fields declared `as num` (10,574), `as num\|null` (36), `as text` (1,671), `as text\|null` (47); typed_stores baseline 11,551 -> 9,397 rows (refused 974 -> 976: two stores now judged against a typed source, no new field typed wrongly; unproven 7,346 -> 5,190) | 7a6cc3a198e6 |
| B residue | left untyped on purpose: 860 declarations (778 declared by a macro or in a grouped `var` block, 61 continued lines, 11 lines with several declarations, 7 with an `as` already, 2 call initializers DreamMaker cannot take an `as` after, 1 without an initializer; `/mob/living.water_depth` by hand: it also takes the text `WATER_DEPTH_FUR` through an untyped local), and every field whose stores already take another kind (a refused store, or another known kind beside an unknown one: these need a split or a union annotation, steps B2 and C) | |
| B2 | decision 9: the `//:` annotation replaces `SCHEMA` (section 11): the hard `annotations` lint, the one generated table (`field_types`), 112 `SCHEMA`/`TRACKED_SCHEMA` lines converted by `analyze sem annotate-schema --apply` (2 more deleted: `/atom.description_fluff` and `/obj.debris_type` named vars those types no longer declare, now trait fields no schema reads), the macros and `/datum/schema_decl` deleted and banned; `any` 7 (ceiling 7) | 06168867408a |
| C | decision 3: the path-then-object fields split, family by family: `circuit` (279 overrides into `machine_rules(circuit_type =)`), `closet_appearance` -> `closet_appearance_type`, then 30 more (`bcell`, `cell`, `hood`, `loaded`, `my_headset`, `mytape`, `port`, the medigun parts, `anomaly_core`, `selected_weather`, the skybox, the thinktank `module`, the silencer, the alembic's material and base, ...); the rest typed as unions (`//: num|text`, `//: path /X|list(path /X)`, `msg` = text or a `/datum/msg` path), which the census now judges (a store fits one alternative, a read is any, an untyped source falls back to the initializer); implicit `new()` lists written `list()` / `new /list(N)`. Bugs found by the refusals: beams drawn in nullspace (a handle passed as a loc), a silencer object or-ed into a projectile flag, the alembic never using up what it brewed, cult and resin girders built of steel, and five dead or misspelled overrides. typed_stores baseline 9,397 -> 8,413 rows: refused 976 -> 23, unproven 5,190 -> 5,162, list_op 3,231 -> 3,228 | 108c3876764f |
| D | decision 5: the build writes `TRACKED_TYPED(T, v, P)` (and the `_STATE` / `_CHECKED` forms) for a tracked var with a kind, so `set_v()` declares its argument as the var does (`value as num`, `value as text`, `obj/item/value`, `list/value`): 3,199 of 4,227 generated setters typed, 1,028 left untyped (a path, a built-in value type, an untyped var); the by-name branches take a number / a text or null for an `as num` / `as text` var and an object var no longer takes a type path, a refusal logged once per var (`var_write_refused()`). Decision 6: the hard `src_entry` lint (`call_path`, `verb_holder`), 0 sites; not yet provable and counted in its note: 453 `call(object, P)` sites and 7 verb grants. With it, the audit of step B asked for: the `as text` fields that carry a type path (`evolve`, `feed`, `evolvekey`, `copy`, `adult_forms`, `pile_type`, `pillowpilefront`: 7, now `//: path`; the base `evolve` named no type) and one path default where a text key belongs (`/obj/item/rcd.window_type`); with the alembic pair fixed in C, 10 in all | 3075cffa82ec |
| E | the report: 7,652 of 30,094 fields declare no kind (6,437 hand-written: 4,227 with no initializer, 929 a number, 756 `= null`, 312 a type path), 127,239 of 128,368 proc definitions no return type, 52,374 of 128,173 parameters untyped (36,615 hand-written). Decision 7: the typed-locations sidecar (`analyze sem typed-locations`, `type-infer --typed`), proven rows only: 11,218 fields, 1,376 globals, 15,372 locals, 550 returns; on the test image every row agrees with the type-infer solve or narrows it but 4 dead branches, and 3 bugs found (section 7b), no parameters (section 7b) | 3d1a2e253181 |
| F | the sweep (`analyze sem annotate-kinds --apply`): 1,691 hand-written untyped fields whose stores (type bodies, procs and the maps' `/type{var = value}` edits, which reach `set_var_by_name()`) are all of known kinds declared on their `var/` line: `as num` 82, `as num\|null` 455, `as text\|null` 766, `//: path` 233, `//: path\|null` 147, `//: path\|text\|null` 8; a compound op counts only when its operand is of the field's kind. No-kind fields 7,407 -> 5,716 (number initializer 1,686 -> 1,604, `= null` 940 -> 594, type path 317 -> 65, none 4,464 -> 3,453). Residue 733: 647 declared by a macro or in a grouped `var` block (`GLOBAL_VAR_INIT`, the `_sch_` caches: a `//:` binds to a `var/` line only), 81 lines with a comment already, 5 with several declarations. Found by the typed sources: `/obj/structure/door_assembly.glass` (step B's `as num`) also holds a mineral name (`da.set_glass(mineral)`), now `//: num\|text`; and `typed_values_defaults_fit`, sampling the newly declared types, found the mobile oxygen pumps' clear gas mask refused by `contained` (a breath mask), so a mobile pump or stabilizer never got its mask: `contained` is any `/obj/item/clothing/mask` and `mask_type` / `spawn_type` are `//: path /obj/item/clothing/mask` / `//: path /obj/item/tank`. The test now samples a decl through its repository, logs each type it cannot make with the runtime, and puts back the init bookkeeping such a runtime leaves; still failing in nullspace, from declared relation types (open): the larva's hivenode `owner`, the newbomb spawners' assembly `holder`. typed_stores baseline 8,413 -> 8,367 rows (unproven 5,162 -> 5,116). Sidecar (production): fields 10,889 of 21,047 -> 11,656 of 22,738; globals, locals and returns unchanged. Also: a local declared twice with the same type is one location (fields 10,874 -> 10,889, locals 11,034 -> 11,240); the step E count (11,218) fell to 10,874 when `request_set()` (9c221bb64f1) began writing the request fields from its unchecked parameters, a sound drop until its parameters are typed | |

## 11. Decision 9 (approved 2026-12-09): the `//:` annotation replaces `SCHEMA`

What DM cannot say about a var (a type path, a keyed list's key and value, a union, a bound on a number or a text) is written as a
comment on the declaration line, read by the analyzer. There is one form; `SCHEMA(T, v, ...)` is deleted and hard-banned in the same
landing, and its per-field `__schema_v()` proc and `/datum/schema_decl` type go away.

```dm
var/desired_blob_type          //: path /datum/blob_type
var/list/prices                //: list(text = num)
var/alist/worn_by_slot         //: alist(num = /obj/item)
var/label = ""                 //: text max 64
var/returnVal                  //: any
```

### 11a. Grammar

```
annotation := "//:" type option*
type       := alt ("|" alt)*
alt        := "num" | "int" | "bool" | "text" | "msg" | "null" | "any"
            | "path" [abs_path]                     a type path, below abs_path when given
            | abs_path                              an instance of that type (or a subtype)
            | "json"                                JSON scalar, array or text-keyed object
            | "tuple" "(" type ("," type)* ")"     one type per position of a fixed-width list
            | "list" ["(" elem ")"]                 a list; elem is its element type, or key = value
            | "alist" "(" type "=" type ")"         an alist with key and value types
            | "enum" "(" literal ("," literal)* ")" one of these values
elem       := type | type "=" type
option     := "min" n | "max" n                     a number's range, a text's length (n: a number or a CONSTANT)
            | "step" n                              a num's step
            | "default" literal                     the value the decoders use when one is missing (literal: a number, text or CONSTANT)
            | "sanitize" ("plain" | "name")         text is sanitised on the way in (schema_text(sanitize = SANITIZE_PLAIN / _NAME))
            | "checked"                             a tracked var's generated setter checks each write (TRACKED_CHECKED, schema_write())
```

As landed: `min`/`max` apply to one `num`, `int` or `text` alternative, `step` to `num`, `sanitize` to `text`, and `checked` is refused on
a list and on `any`. A union of several kinds (`path|text`) is held by the analyzers; at run time it is `schema_one_of()`, which takes the
first alternative a value fits.

`any` is valid only alone (never in a union). `null` in a union makes the field nullable; a field without it is never null after
construction. An `abs_path` alternative is an object of that type.

### 11b. Rules (the `annotations` lint, hard, no baseline)

- A `//:` comment must parse under 11a; an unknown word, a bad path, an option on a type it does not apply to is an error.
- It must sit on a var declaration line (a type var, a static or global, a `GLOB` var); anywhere else is an error.
- It must agree with what DM declares on the line: `var/obj/item/x //: text` is an error; on `var/list/x` the annotation is a `list(...)`;
  on `var/x = 0 as num` it may add a range, never another kind; a path-typed var may narrow to a union with null of its own type only.
- A typo is never silently ignored: a `//` comment that starts with `:` is an annotation, so `//:text` and `//: txt` both fail.

### 11c. The one generated table

`analyze gen` compiles every annotation and every DM-declared type into one generated table (one row per field: declaring type, name,
kind, element or key and value types, options), with test-only vars inside the `UNIT_TESTS` guard as `var_setters.dm` does. Its readers:
the var editor, save and load, `schema_check()` / `schema_write()` and the by-name setter. The by-name setter's generator belongs to the
by-name reads lane; it is extended to read the table, not forked.

As landed: the table is `field_type_rows()` (and `field_type_test_rows()` inside the test guard) in `code/engine/_generated/field_types.dm`,
written by `analyze gen field_types`; each row is list(declaring type, var, schema, options, source text). `schemas_build()` builds
`GLOB.schemas` from it, and every reader goes through `schema_of()`: `schema_write()` (a `checked` setter, and `vars_write()`, which the
var editor and the by-name setter path call before `set_var_by_name()`), `schema_check()`, the prompts and args. The by-name generators
were not changed: they reach the table through `vars_write()`.

### 11d. `any`

`any` is explicit, counted and shrink-only: a ratchet ceiling on the number of `//: any` annotations, never the default for an
unannotated field (an unannotated untyped var has no contract until the rollout types it, and the rollout's end state is that every
field has one).

### 11e. How many fields need `any` once unions exist

Measured with `analyze sem fields --fields F` (column `kinds`: the kinds every store takes) over the 5,517 untyped fields with no kind
contract today:

| what their stores take | fields | annotation once unions exist |
|---|---:|---|
| one kind, with or without null (`num`, `null\|text`, `null\|path`, ...) | 2,036 | that kind, `\|null` where null is stored |
| several known kinds (`num` with compound ops 47, `null\|path\|text` 9, `compound\|text` 7, `list\|text` 2, ...) | 85 | a union (`path\|text\|null`) |
| never stored outside the by-name setter | 879 | from their readers, or deleted when dead |
| at least one value the analyzer cannot type yet (an untyped return, parameter or element) | 2,458 | decided once stages 4 and 5 type the sources |

So no field is forced to `any` by what it stores: every field whose stores are known fits one kind or a small union. The ones that
really hold "a value of whatever kind" are the seven `SCHEMA(..., schema_any())` fields today:

| field | why it holds anything |
|---|---|
| `/datum/n_Interpreter.returnVal` (`code/content/scripting/interpreter/interpreter.dm:73`) | the script interpreter's return value: a script value is a number, a text, a list or null |
| `/datum/config_entry.config_entry_value` (`code/world/configuration/config_entry.dm:26`) | a config value; each subtype holds one kind, so this becomes a per-subtype annotation rather than `any` |
| `/datum/act/action.reply` (`code/host/acts/context.dm:162`) | a hook's reply, whatever the hook returns |
| `/obj/item/organ/external/head.eye_icon_location` (`code/domains/body/organs/subtypes/standard.dm:240`) | an icon or an icon path: a union `resource\|path\|null` |
| `/datum/asset_cache_item.resource` (`code/library/ui/asset_cache/asset_cache_item.dm:30`) | a file or a resource: a union |
| `/datum/asset/simple.assets` (`code/library/ui/asset_cache/asset_list.dm:172`) | a keyed list of name to resource: `list(text = resource)` |
| `GLOB.part_reparenting` (`code/domains/body/parts/attach.dm:39`) | a keyed list: `list(path = path)` |

Two nested `schema_any()` sit inside window shapes (`pref_rule_row.a`, `pref_editor_organs_static.doll_regions`), and the admin var-edit
buffer goes through `set_var_by_name()`, which needs no field. With unions, `any` is needed by **three fields** (the interpreter's
return value, the hook reply and, until its subtypes are annotated, the config value). The `any` ratchet starts at that count.

### Named result records

A closed named row uses `record(label = text, count = num)`. Field names are distinct identifiers. A literal key read preserves that slot's type. A key omitted from the declaration is not evidence for a value type. `schema_record` checks the field set and each value, independent of key order. For raw SQL rows, use `list(list(num|text|list(num)|null))`, where `list(num)` is a binary column and the outer two lists represent rows and cells. See `code/engine/io/db.dm` and `runtime/third_party/rust-g/src/sql.rs`.
