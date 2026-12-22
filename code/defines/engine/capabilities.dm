// Capabilities, tracked state and the refresh engine (doc/rewrite/dx_conventions.md).
// Runtime: code/datums/capabilities/.

// ---- cap_state bits: ALL allocated in code/defines/engine/cap_bits.dm (tools/ci/cap_bits_lint.py) ----
// ---- gating keywords: behind = COVER|PANEL, locked_by = LOCK ----
/// The entry is only reachable with the cover open.
#define COVER CAP_COVER_OPEN
/// The entry is only reachable with the panel open.
#define PANEL CAP_PANEL_OPEN
/// The entry refuses while locked.
#define LOCK CAP_LOCKED

// ---- layers ----
/// layer = CAP_NO_LAYER: the capability draws nothing (a DMI without that state). DM substitutes the
/// default for an explicit null argument, so null can't mean "none".
#define CAP_NO_LAYER "__none"

/**
 * Tracking is automatic (doc/rewrite/read_driven_tracking.md): a var that reactive code reads (a draw, a stat input, a requirement, ui_data, a
 * `nameof(v)` in a CAPABILITIES block) or that is written through `set_<v>()` gets a generated setter in code/engine/_generated/auto_tracked.dm.
 * The setter compares (TRACKED_UNCHANGED), writes, returns TRUE on a change and publishes the key "V" through tracked_changed(), which re-derives
 * what reads V. Declare nothing: write the var through `set_<v>()` (`analyze fix` rewrites a raw write). A setter with side effects is a hand-written
 * `T/proc/set_<V>(value)` that calls tracked_changed(src, nameof(V)) and registers itself with SETTER(T, V).
 */
/// TRUE for a GLOBAL_PROC_REF() (a /proc/ path), FALSE for a type proc ref: holder_call() and dispatch_call() pass a
/// global proc the holder as an argument instead of calling it on the holder.
#define IS_GLOBAL_PROC_REF(P) (copytext("[P]", 1, 7) == "/proc/")

/// TRUE when writing NEW over OLD changes nothing. DM reads null == 0, null == "" and null == FALSE as true, so a plain `==`
/// never published a change between null and a falsy value; null is a different state from 0, "" and FALSE.
#define TRACKED_UNCHANGED(OLD, NEW) (((OLD) == (NEW)) && (isnull(OLD) == isnull(NEW)))

/// The generated file's vocabulary (`analyze gen auto_tracked` writes one line per derived var). Banned everywhere else (tools/ci/lint_scopes.toml).
#define TRACKED(T, V) ##T/proc/set_##V(value) as num { if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; tracked_changed(src, #V); return TRUE };SETTER(T, V)
/// TRACKED(T, V) whose setter declares its argument as the var does (`P` is `value as num`, `value as text`, `obj/item/value` or `list/value`): what the
/// build writes for a var with a declared kind (doc/rewrite/proposals/typed_fields.md decision 5), so a caller's argument is a store into that kind.
#define TRACKED_TYPED(T, V, P) ##T/proc/set_##V(P) as num { if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; tracked_changed(src, #V); return TRUE };SETTER(T, V)

/// A field of a profile record (/datum/record, code/engine/declare/profiles.dm) that something draws or reacts to: its setter
/// publishes the field on the record and on the record's holder, so the holder's draw and on_change() follow it. A record's only procs
/// are its accessors (base_vars records_data_only), so its set_<field>() is its setter by name: VV and record_copy() call it.
#define TRACKED_DATA(T, V) ##T/proc/set_##V(value) as num { if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; record_changed(src, #V); return TRUE }

/// A tracked var whose field annotation says `checked` (`var/target_pressure = 101 //: num min 0 max MAX_PUMP_PRESSURE step 1 checked`). The build writes
/// it (`analyze gen auto_tracked`): the setter checks the write against the annotation's schema (schema_write(): a number out of range is clamped,
/// any other misfit refused, both logged), then compares, writes and publishes as TRACKED() does. A refused write leaves the var and returns FALSE.
#define TRACKED_CHECKED(T, V) ##T/proc/set_##V(value) as num { value = schema_write(src, #V, value); if(value == SCHEMA_REJECT) { return FALSE }; if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; tracked_changed(src, #V); return TRUE };SETTER(T, V)
/// TRACKED_CHECKED(T, V) with the setter's argument declared (see TRACKED_TYPED).
#define TRACKED_CHECKED_TYPED(T, V, P) ##T/proc/set_##V(P) as num { value = schema_write(src, #V, value); if(value == SCHEMA_REJECT) { return FALSE }; if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; tracked_changed(src, #V); return TRUE };SETTER(T, V)

/// A var of a lazy owned state (owns_one(lazy = TRUE), code/engine/declare/lazy_state.dm). The build writes it for the state types: the setter publishes the
/// var on the state datum and its holder's relation var, so a draw, stat or on_change reading `holder.burn?.fuel` follows the write.
#define TRACKED_STATE(T, V) ##T/proc/set_##V(value) as num { if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; lazy_state_changed(src, #V); return TRUE };SETTER(T, V)
/// TRACKED_STATE(T, V) with the setter's argument declared (see TRACKED_TYPED).
#define TRACKED_STATE_TYPED(T, V, P) ##T/proc/set_##V(P) as num { if(TRACKED_UNCHANGED(V, value)) { return FALSE }; V = value; lazy_state_changed(src, #V); return TRUE };SETTER(T, V)

/// Reads a field of a lazy owned state (owns_one(nameof(omen), /datum/omen_state, lazy = TRUE)): the field, or the state type's own default while no
/// state exists. `A` is evaluated twice, so it is a var or a path (the codemod hoists a call first). No proc is added to the holder's type.
#define STATE_GET(A, S, F) ((A).S ? (A).S.F : /datum/##S##_state::F)

/// The table-form read (`lazy_state(feature, /datum/feature_state)` in a CAPABILITIES block, code/engine/declare/lazy_state.dm): the field, or the state type's default.
#define STATE_PEEK(A, S, F) lazy_state_get(A, #S, #F, /datum/##S##_state::F)
/// Writes a field of a lazy state, either form, through the generated `S_write()`: it makes the state on a non-default value, does nothing for a default value
/// when there is no state, and drops the state when its last non-default field returns to the default. The field goes by name to the state type's generated
/// `state_set_field()` (its setter called directly); the `TYPE_PROC_REF` names the setter so a field without one fails the compile.
#define STATE_SET(A, S, F, V) S##_write(A, V, /datum/##S##_state::F, (#F || TYPE_PROC_REF(/datum/##S##_state, set_##F)))
/// Reads a weak reference field of a lazy state (`ref_one(nameof(F), /type, weak = TRUE)` in the state type's CAPABILITIES block, either form): the datum it names, or null
/// when it is unset or gone. Allocates nothing.
#define STATE_REF(A, S, F) (S##_peek(A)?.F())
/// Points a weak reference field of a lazy state at `V` (null clears it): the state is made for a target and goes when its last non-default field is cleared.
#define STATE_REF_SET(A, S, F, V) S##_ref_write(A, #F, V)

/// Declares a table-form lazy state on the type whose CAPABILITIES block holds it (no var): `lazy_state(burn, /datum/burn_state)`.
#define lazy_state(name, type, params...)

/**
 * Registers a hand-written `T/proc/set_<V>(value)` as V's setter (a setter with side effects):
 * admin var edits go through it, and tools/ci/tracked_lint.py treats V as tracked (writes only in the
 * setter). Only registered setters are called by VV: a proc that merely happens to be named set_<x>
 * (a verb, another signature) never is.
 */
#define SETTER(T, V) ##T/proc/__setter_##V() as num { return TRUE }

/**
 * Names the change key that covers V: V is written only by producers that publish KEY (a bit field set through a
 * helper, a value a subsystem rewrites). tools/ci/derived_reads_lint.py generates KEY for a presentation reaction
 * that reads V, and accepts V as published. `__published_<V>()` returns the key (tests check producers with it).
 */
#define PUBLISHED_BY(T, V, KEY) ##T/proc/__published_##V() as text { return KEY }

/**
 * One-line capability declaration: `CAPABILITY(/obj/item/reagent_containers/food/snacks/donut, reagents(20, starts =
 * list(REAGENT_ID_NUTRIMENT = 3)))`. Expands to a declared_capabilities() override that adds ENTRY after ..(),
 * collected into the type's capabilities table (caps_build()). Any capability constructor works; several lines on
 * one type add in file order.
 */
#define CAPABILITY(T, ENTRY) ##T/declared_capabilities(list/into) { ..(); into += ENTRY; }

// ---- UI helpers ----
/// Returned by a ui_<action> proc that refused (refuse() already told the user).
#define UI_REFUSED "__ui_refused"

// ---- clocks for timed_set ----
/// Real time.
#define CLOCK_WORLD 0
/// The holder's own clock (paused in stasis or suspension).
#define CLOCK_OWN 1

// ---- capability ordering (caps_ordered()) ----
#define CAP_ORDER_DRAW "draw"
#define CAP_ORDER_EXAMINE "examine"

// ---- emag() modes ----
/// The emag works once: a second swipe is refused with already_say.
/// The emag works every time (its effect runs again).

// ---- tool arguments ----
/// cover(open_tool = BY_HAND): opened with an empty hand. (DM substitutes a default for an explicit
/// null argument, so null can't mean "by hand".)
#define BY_HAND "by_hand"

// ---- what a type derives (type_derive_flags(), cached per type) ----
#define TYPE_DERIVES_CAPS (1<<0)
#define TYPE_DERIVES_LOOK (1<<1)
#define TYPE_DERIVES_VERBS (1<<2)
/// Not yet known: the generated override tables are not built yet (very early boot); every output counts as possible.
#define TYPE_DERIVES_PENDING (1<<3)
/// type_verbs() lists something.
#define TYPE_DERIVES_TYPE_VERBS (1<<4)
/// The type declares its dependencies (derived()): its instances join the relation index at init.
#define TYPE_DERIVES_DEPS (1<<5)
/// The type overrides a refresh side effect (on_state_changed() or push_to_rust()), per the generated table:
/// a refresh of it does work even when it draws and hides nothing, so its refreshes are never skipped.
#define TYPE_DERIVES_SIDE (1<<6)

// ---- power_channels() / powered_by() / cell_bay() / cap_wall_mount() ----
/// power_channels(): channel indices (Rust's channel order).
#define POWER_CHANNEL_EQUIPMENT 0
#define POWER_CHANNEL_LIGHTING 1
#define POWER_CHANNEL_ENVIRON 2
/// powered_by(/datum/system/power, role =): what the holder is to the power system.
#define POWER_ROLE_AREA_SUPPLY "area_supply"
/// The power capability's tracked "powered" state (G8): a machine's NOPOWER, written only by set_powered()
/// (power_change()); published to its readers on a change. The draw mode is the tracked var nameof(use_power).
#define MACHINE_KEY_POWERED "machine_powered"
/// The machine condition bits (has_stat()): published with PUBLISH_CHANGE(E, "stat") when any change.
#define MACHINE_KEY_STAT "stat"
/// The integrity state (G8): published by atom_break() / atom_fix(), the only writers of a machine's BROKEN.
#define INTEGRITY_KEY_BROKEN "integrity_broken"
/// cell_bay(): at or below this charge (percent) cap_cell_charged() refuses.
#define CELL_BAY_LOW_PERCENT 15
