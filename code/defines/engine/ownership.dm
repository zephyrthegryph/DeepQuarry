// Ownership (doc/rewrite/ownership.md): own, shared, proto, relations.
//
// Every object-typed var is exactly one kind. Most need no declaration: the first rel_set() /
// rel_add() on a var makes it an implicit owns(policy = OWN_DELETE), the first rel_link() an
// implicit plain relation, and a var typed as a registry type is implicitly shared (ownership.md §7).
// Declare the exceptions (a SPILL / CONTAINED / conditional policy, pairs, keyed links, hooks, starting occupants) in the type's CAPABILITIES block:
//
//	CAPABILITIES(/obj/machinery/sleeper)
//		owns_one(nameof(beaker), on_destroy = ON_DESTROY_SPILL)
//		links(/obj/machinery/sleeper::console, /obj/machinery/sleep_console::sleeper)
//
// Var names are always nameof(): nameof(var) for the type's own var, nameof(/type::var) for a partner's, so the compiler checks every name.

// ---- kinds (the key of a table entry) ----
/// Owned child(ren). Shape (one / list / assoc values) comes from the value.
#define OWNK_OWN 1
/// A registered immortal singleton or DEF (REGISTRY_TYPE). Never cleared.
#define OWNK_SHARED 2
/// A shared prototype, or a private copy owned by the holder (copy-on-write).
#define OWNK_PROTO 3
/// A light relation edge: a framework-maintained view var (1:1, or a list for 1:N).
#define OWNK_REL 4
/// A weak reference (ref_one/ref_many(weak = TRUE)): the var holds an handle_of() (a list of them for a many), read back through the generated
/// accessor (weak_get()). No reverse index, nothing published to the target, nothing runs when it dies: the accessor reads null. relations proposal D5.
#define OWNK_WEAK 5

/// owns(..., starts = STARTS_NONE) / no_starts(nameof(v)): a subtype cancels the starting occupant an ancestor declared (the var starts empty).
#define STARTS_NONE "starts:none"

// ---- teardown policies (OWNK_OWN) ----
/// owns(nameof(v), policy = OWN_NONE, <annotations>): annotates the var without giving it a kind.
#define OWN_NONE 0
/// Destroyed with the owner.
#define OWN_DELETE 1
/// A movable goes to the owner's drop location; a non-movable is deleted.
#define OWN_SPILL 2
/// A movable in the owner's contents: the ledger slot policy decides. Asserts loc == holder.
#define OWN_CONTAINED 3
/// Released at teardown, not destroyed or moved: the value outlives the owner (a mind's body).
#define OWN_KEEP 4
/// rel_one(..., kind = RELK_OWNED, policy = OWN_PRIVATE_COPY): the var holds a registered prototype or a private
/// copy of one (proto_private() / proto_set()); teardown deletes private copies only (the former proto()).
#define OWN_PRIVATE_COPY 5
/// Handed to a successor at teardown: owns(..., policy = OWN_HAND_OVER, successor = nameof(successor_var), successor_var = nameof(var_of_the_successor)). A movable moves into
/// the successor and the successor takes it under that var (a wrecked mech's cell, which becomes the wreckage's salvage); with no successor
/// (the var is empty: a plain qdel) the value ends with the holder as OWN_DELETE does.
#define OWN_HAND_OVER 6

// ---- what a relation does when the entity at its other end is deleted (other_deleted =) ----
/// The view drops the dead entity (the default).
#define CLEAR 0
/// The holder is deleted too (a throw record whose thrown thing is gone).
#define DELETE_ME 1

// ---- relation shapes (entry[OWNE_ARG] for OWNK_REL) ----
/// One-sided view.
#define RELS_PLAIN 0
/// Two-sided: the partner's var (OWNE_PARTNER) names us back (1:1 or a list of members).
#define RELS_PAIR 1
/// Symmetric membership: both ends list each other in the same var.
#define RELS_SYMMETRIC 2

// ---- table entry layout: list(kind, arg, partner, extra, is_list, watch, other_deleted, on_unlink, type) ----
#define OWNE_KIND 1
/// OWN: policy, or a proc name (policy_proc). REL: shape. PROTO/SHARED: null.
#define OWNE_ARG 2
/// REL pair/symmetric (back =): the partner var name. OWN with if_var: the flag var.
#define OWNE_PARTNER 3
/// REL keyed: list(target type, our key var). OWN with if_var: the else policy.
#define OWNE_EXTRA 4
/// REL: TRUE when the view is a list (1:N side, symmetric membership).
#define OWNE_LIST 5
/// REL: the target var names the holder's reactive procs read (watch =), or null. While linked,
/// a state_changed() of the target marks the holder changed too.
#define OWNE_WATCH 6
/// REL: CLEAR or DELETE_ME (other_deleted =).
#define OWNE_OTHER_DELETED 7
/// REL: the holder proc name (on_unlink = PROC_REF(x)) called with the other end when a link goes, or null.
#define OWNE_ON_UNLINK 8
/// REL/OWN: the declared type of the value(s) (rel_one/rel_many(type =)), or null. Writes of anything else are refused.
#define OWNE_TYPE 9
/// OWN with policy OWN_HAND_OVER: list(the holder's var that names the successor, the successor's var that takes the value), or null.
#define OWNE_TO 10
/// REL pair from links(conflict = REFUSE): TRUE when a write that would replace either end's partner is refused (null returned) instead. Only a
/// refusing pair entry is this long; read it with rel_entry_refuses().
#define OWNE_CONFLICT 11
/// REL single from ref_one(unindexed = TRUE): TRUE when a write skips the target's reverse index. Only such an entry is this long.
#define OWNE_UNINDEXED 12

/// Registry singletons: PATH and subtypes are shared. GETTER(D) returns the registered
/// instance D stands for (so D is registered iff GETTER(D) == D).
#define REGISTRY_TYPE(PATH, GETTER) ##PATH/registry_instance() { return GETTER(src); }


/// D's slot (slot_of()) with the slot read inline (D must be a typed datum var; a turf's slot is its position, so it takes this too): the hot
/// relation paths ask for it on every link, and nearly every call is a hit. A slot is a whole number; see code/engine/refs/slots.dm.
#define SLOT(D) (D.handle_slot || slot_of(D))
/// A slot-and-generation handle packs into one number as slot + SLOT_SPAN * generation, exact while it stays under 2^24 (BYOND numbers are
/// 32-bit floats): 19 bits of slot, 5 bits of generation. A slot whose generation has been 31 is retired, never handed out again, so no handle
/// ever matches a slot that was reused (code/engine/refs/slots.dm).
/// D's slot if it has one, else 0, and never makes one (a read or a removal names nothing that was never indexed).
#define SLOT_KNOWN(D) (D.handle_slot || slot_known(D))
#define SLOT_SPAN 524288
#define SLOT_GEN_MAX 31

/// A turf key's cache index within its own z-level's table (code/engine/time/handles.dm): x + HANDLE_TURF_XY_SPAN * y. Twelve bits each, so
/// every x and y below the span gives a distinct whole number under 2^24, exact in BYOND's 32-bit floats. The level picks the table, so no
/// number of levels can make two positions collide (the old single key, x + 512 * (y + 512 * z), rounded from z 64 and wrapped past 511).
#define HANDLE_TURF_XY_SPAN 4096
#define HANDLE_TURF_XY(X, Y) ((X) + HANDLE_TURF_XY_SPAN * (Y))

/// TRUE for a plain list and for an alist, the two containers a many relation var can hold. islist() is FALSE for an alist, so every relation
/// branch that asks "is this a list" asks this instead (code/engine/refs/members.dm).
#define REL_LISTLIKE(X) (islist(X) || istype(X, /alist))
/// A plain many relation list this long or shorter is searched with `in` (a few compares); a longer one asks the reverse index instead.
#define REL_SCAN_MAX 24
/// A plain list this long or shorter may still hold a keyed member nothing recorded (a map filled outside the accessors): its releases scan for it.
/// A longer one is trusted to the key index, because a scan per release is quadratic over a mass delete.
#define REL_LEGACY_SCAN_MAX 64

/// Reports an ownership violation (a runtime, so a test fails; captured in tests of the checks).
#define OWN_REPORT(msg) lifecycle_report("OWN: [msg]")

// ---- the shape move_into() writes (engine/declare/transfer.dm) ----
/// The place is a ledger slot of the holder: the item is placed there, no var is written.
#define MOVE_SHAPE_LEDGER 0
/// An owns_one var: set.
#define MOVE_SHAPE_ONE 1
/// An owns_many list var: add.
#define MOVE_SHAPE_MANY 2
/// An associative owns_many: put under the call's key.
#define MOVE_SHAPE_KEYED 3

// ---- own_field_changed()'s memo (code/engine/refs/table.dm): which of its parts a static reader of the holder's type gives work ----
/// stat_relation_changed(): a contribution of the type is carried by the var, or a stat hop of the type crosses it.
#define OFW_STAT_REL (1<<0)
/// stat_inputs_changed(): a stat of the type takes the var as an input.
#define OFW_STAT_IN (1<<1)
/// READERS(): a reaction, a lifecycle form or an on_change hook of the type follows the var.
#define OFW_READ (1<<2)
/// draw_hop_published(): a draw one container, turf or area hop away reads the var.
#define OFW_HOP (1<<3)
/// state_changed(holder, channel): the var is a declared field with a channel.
#define OFW_CHANNEL (1<<4)
/// Every part: the memo is not built yet, or own_field_memo_off is set.
#define OFW_ALL (OFW_STAT_REL | OFW_STAT_IN | OFW_READ | OFW_HOP | OFW_CHANNEL)
