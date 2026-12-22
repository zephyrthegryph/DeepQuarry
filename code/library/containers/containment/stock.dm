// Stock slots (roadmap C9, doc/rewrite/containment.md §4.6).
//
// Vending machines and smartfridges hold their stock as data: one
// /datum/stored_item record per product (type path, count, and the
// per-product deltas: price, category, variant, or a shared state blob). A
// real item exists only once it is vended, or while it has state of its own
// that no other copy shares (such items sit in the holder's stock slot and in
// the record's `instances`).
//
// The stock slot is a custom-units slot. Its cost is the thing's units (a
// stack's amount, else 1), and the record counts count towards its usage. The
// holder's other contents (parts, circuit, coin) stay in an "internals" slot
// whose drop policy leaves them to the machine's own Destroy (C6 owns them).

/// Machine internals: legacy contents the machine's Destroy handles.
/datum/relation_definition/slot/machine_internals
	// Every concrete machine (or mech) that also declares its own extra slot
	// (an occupant, or stock) is named here too, since it registers its own
	// holder group -- which must still carry internals (containment.md §3).
	holder = list(
		/obj/machinery,
		/obj/machinery/vending,
		/obj/machinery/smartfridge,
		/obj/machinery/cryopod,
		/obj/machinery/recharge_station,
		/obj/machinery/suit_storage_unit,
		/obj/machinery/dna_scannernew,
		/obj/machinery/gibber,
		/obj/machinery/transhuman/resleever,
		/obj/machinery/implantchair,
		/obj/machinery/clonepod,
		/obj/machinery/vr_sleeper,
		/obj/machinery/suit_cycler,
		/obj/mecha,
	)
	slot_id = CONTAINER_SLOT_INTERNALS
	name = "internals"
	drop_policy = SLOT_DROP_HOLDER
	is_default = TRUE
	// An occupant left in the internals is put out when the machine goes (the machine says how: internals_spill()).
	spills = list(/mob/living)

/datum/relation_definition/slot/machine_internals/spill(atom/holder, atom/movable/thing, atom/drop)
	var/atom/movable/machine = holder
	machine.internals_spill(thing)

/// How a holder with machine internals puts an occupant of them out when it is destroyed; a mech, which keeps its pilot in a slot of its own, puts out nothing.
/atom/movable/proc/internals_spill(atom/movable/thing) as null
	return

/// Stock: records plus real items with unique state. Spilled on destroy.
/datum/relation_definition/slot/stock
	holder = /obj/machinery/smartfridge
	slot_id = CONTAINER_SLOT_STOCK
	name = "stock"
	capacity_model = SLOT_CAPACITY_UNITS
	drop_policy = SLOT_DROP_SPILL

/// Vending stock is deleted with the machine, as it always was: a wrecked
/// vendor does not shower its whole inventory.
/datum/relation_definition/slot/stock/vending
	holder = /obj/machinery/vending
	drop_policy = SLOT_DROP_DELETE

/datum/relation_definition/slot/stock/capacity_for(atom/holder)
	return INFINITY

/datum/relation_definition/slot/stock/cost(atom/holder, atom/movable/thing)
	return stock_units(thing)

/datum/relation_definition/slot/stock/record_used(atom/holder)
	. = 0
	for(var/datum/stored_item/I as anything in holder.stock_records())
		. += I.amount

/datum/relation_definition/slot/stock/drop_records(atom/holder, atom/drop)
	for(var/datum/stored_item/I as anything in holder.stock_records())
		// The ledger applies the policy to the real ones; the record lets go.
		LAZYCLEARLIST(I.instances)
		if(drop_policy == SLOT_DROP_SPILL && drop && !QDELETED(drop))
			I.materialize_all(drop)
		I.set_amount(0)

/// Units a thing costs in a stock slot.
/proc/stock_units(atom/movable/thing) as num
	if(istype(thing, /obj/item/stack))
		var/obj/item/stack/S = thing
		return S.get_amount()
	return 1

/// The stock records of a holder, or null.
/atom/proc/stock_records() as /list /*returns: list(/datum/stored_item|/datum/stored_item/vending_product)*/
	return null

/**
 * The state blob `thing` would collapse into, or null if it must stay real:
 * its state must serialize (state_can_serialize), it has no contents, and it
 * runs nothing (timers, processing).
 */
/// The canonical delta hash of a freshly made `path` with `variant`. Cached.
/proc/stock_pristine_hash(path /*: path */, variant as text) as text
	return CACHED2(stock_pristine_hash, path, variant)

DECLARE_SHARED_CACHE(stock_pristine_hash, GLOBAL_PROC_REF(build_stock_pristine_hash), SC_NEVER) //: list(text = text)

/proc/build_stock_pristine_hash(path as text, variant as text) as text
	var/atom/movable/sample = spawn_with_variant(path, null, variant)
	var/list/blob = stock_blob(sample)
	if(istype(sample) && !QDELETED(sample))
		spent(sample)
	return blob ? state_hash(blob) : null
