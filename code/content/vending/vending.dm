/**
 *  Datum used to hold further information about a product in a vending machine
 */
/datum/stored_item/vending_product
	var/price = 0 as num              // Price to buy one
	var/display_color = null   /* Display color for vending machine listing */ //: text|null
	var/category = CAT_NORMAL as num  // CAT_HIDDEN for contraband, CAT_COIN for premium

/datum/stored_item/vending_product/New(stored, path, name = null as text, amount = 1 as num, price = 0 as num, color = null as text, category = CAT_NORMAL as num)
	..(stored, path, name, amount)
	src.price = price
	src.display_color = color
	src.category = category
	// Counted vending stock is always pristine; only identical items fold back in.
	adopt_state = FALSE

/// A detached record owns the job so a subsequent hit can destroy the
/// machine without cancelling a spill that already left its inventory.
/datum/stored_item/vending_product/proc/spill_counted(turf/drop) as null
	var/datum/stored_item/vending_product/spill = new(null, item_path, item_name, amount)
	spill.variant = variant
	spill.counted_blob = counted_blob
	set_amount(0)
	job_cursor(spill, PROC_REF(spill_one), drop, on_done = PROC_REF(end_spill))

/datum/stored_item/vending_product/proc/spill_one(turf/drop) as /turf
	if(!drop || QDELETED(drop))
		return null
	get_product(drop)
	return amount > 0 ? drop : null

/datum/stored_item/vending_product/proc/end_spill() as null
	spent(src)
