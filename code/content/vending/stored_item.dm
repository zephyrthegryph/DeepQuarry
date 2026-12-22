/*
 *	A stock record: one product of a vending machine or smartfridge (roadmap C9,
 *	code/datums/containment/stock.dm).
 *
 *	`amount` copies are counted: they exist only as this record, all sharing one
 *	state (pristine `item_path` with `variant`, or `counted_blob`). A real item is
 *	made from them when it is taken out. Items put in whose state no counted copy
 *	shares stay real, in the holder's stock slot and in `instances`.
 */
/datum/stored_item
	var/item_name = "name" as text	//Name of the item(s) displayed
	var/item_desc as text|null
	var/item_path = null //: path|null
	/// Counted copies (no atom).
	var/amount = 0 as num
	/// Real items with state of their own, held in the stock slot. Lazy.
	var/list/instances //: list(/atom/movable)
	var/stored				/* The thing holding it is */ //: /atom|null
	var/variant = null /* variant key for consolidated parent types */ //: text|null
	/// The state blob counted copies share, or null for a pristine spawn.
	var/list/counted_blob //: list(text = json)
	/// state_hash() of counted_blob.
	var/counted_hash as text|null
	/// Whether inserted items may collapse into the count at all.
	var/collapsible = TRUE as num
	/// Whether the first collapsible item inserted into an empty record sets the
	/// counted state (smartfridges). Otherwise counted copies are always pristine
	/// and only items identical to a pristine one collapse (vending).
	var/adopt_state = TRUE as num

CAPABILITIES(/datum/stored_item)
	ref_many(nameof(instances)) // the stock ledger holds the actual products


/datum/stored_item/New(stored /*: /atom */, path /*: path|null */, name = null as text, amount = 0 as num)
	src.item_path = path

	if(!name)
		var/atom/tmp /*: path /atom */ = saved_type_path(path) // a path, or a VARIANT() reference's parent
		src.item_name = text_or_null(initial(tmp.name))
	else
		src.item_name = name

	src.set_amount(amount)
	src.stored = stored

	..()

// deletes only the stock still inside the machine (instances handed out stay).
/datum/stored_item/on_destroy(force as num)
	for(var/atom/movable/product as anything in instances)
		if(product.loc == stored)
			ended_with(product, src)
	stored = null
	..()

/datum/stored_item/proc/get_amount() as num
	return amount + LAZYLEN(instances)

/// Makes one counted copy real at `loc`. Does not touch `amount`.
/datum/stored_item/proc/materialize(loc /*: /atom */) as /datum
	if(counted_blob)
		return state_materialize(counted_blob, loc)
	return spawn_with_variant(item_path, loc, variant)

/// Makes every counted copy real at `loc`. Only destruction does this.
/datum/stored_item/proc/materialize_all(loc /*: /atom */) as null
	for(var/i in 1 to amount)
		materialize(loc)
	set_amount(0)

/datum/stored_item/proc/get_product(product_location /*: /atom */) as /datum
	if(!get_amount() || !product_location)
		return
	var/atom/movable/product
	if(LAZYLEN(instances))
		product = instances[instances.len]	// Remove the last added product
		rel_remove(src, nameof(instances), product)
		product.forceMove(product_location)
	else
		set_amount(amount - 1)
		product = materialize(product_location)
	if(istype(product, /obj/item))
		var/obj/item/our_item = product
		our_item.set_persist_storable(FALSE)
	return product

/// The hash `blob` is merged by.
/datum/stored_item/proc/hash_of(list/blob) as text
	return state_hash(blob)

/// Folds `product` into the count if its state matches. TRUE if it did
/// (the product is then deleted).
/datum/stored_item/proc/try_collapse(atom/movable/product) as num
	if(!collapsible)
		return FALSE
	var/list/blob = stock_blob(product)
	if(!blob)
		return FALSE
	var/hash = hash_of(blob)
	if(amount <= 0 && adopt_state)
		counted_blob = blob
		counted_hash = hash
	else if(counted_blob)
		if(hash != counted_hash)
			return FALSE
	else if(hash != stock_pristine_hash(item_path, variant))
		return FALSE
	set_amount(amount + (collapse_units(product)))
	consumed(product, src)
	return TRUE

/// Units one collapsed product adds.
/datum/stored_item/proc/collapse_units(atom/movable/product) as num
	return 1

/datum/stored_item/proc/add_product(atom/movable/product) as num
	if(istext(item_path))
		// A VARIANT() reference: the parent type made with the row's key.
		var/obj/item/made = product
		if(product.type != saved_type_path(item_path) || !istype(made) || made.variant != variant_key(item_path))
			return FALSE
	else if(product.type != item_path)
		return FALSE
	if(try_collapse(product))
		return TRUE
	if(!move_into(stored, CONTAINER_SLOT_STOCK, product))
		product.forceMove(stored)
	rel_add(src, nameof(instances), product)
	return TRUE

/// Restock: adds counted copies. Nothing is created.
/datum/stored_item/proc/refill_products(refill_amount as num) as null
	set_amount(amount + (max(0, refill_amount)))

/// A var of one of this record's items, without keeping anything made.
/datum/stored_item/proc/sample_var(var_name as text) /*returns: json|path|/datum*/
	if(LAZYLEN(instances))
		var/atom/movable/real = instances[1]
		return real.get_var_by_name(var_name)
	if(amount <= 0)
		return null
	var/atom/movable/sample = materialize(null)
	if(!sample)
		return null
	. = sample.get_var_by_name(var_name)
	spent(sample)

/// The holder calls this when a thing leaves its stock slot some other way.
/datum/stored_item/proc/forget(atom/movable/thing) as null
	rel_remove(src, nameof(instances), thing)

// ---- Stacks: the count is in sheets ----

/datum/stored_item/stack/collapse_units(atom/movable/product)
	var/obj/item/stack/S = product
	return S.get_amount()

/// Stacks merge regardless of their amount: exclude amount itself, icon_state
/// (some stacks pick a sprite bucket by amount, e.g. material sheets), and the
/// random per-instance pixel jitter every /obj/item/stack/material/Initialize()
/// applies (randpixel_xy()) -- none of these are the stack's identity (C5).
/datum/stored_item/stack/hash_of(list/blob)
	var/list/copy = blob.Copy()
	var/list/saved = copy[STATE_KEY_VARS]
	if(islist(saved))
		saved = saved.Copy()
		saved -= list("amount", "amount_at_make", "icon_state", "pixel_x", "pixel_y")
		copy[STATE_KEY_VARS] = saved
	return state_hash(copy)

/datum/stored_item/stack/get_amount()
	. = amount
	for(var/obj/item/stack/S as anything in instances)
		. += S.get_amount()

/datum/stored_item/stack/materialize(loc /*: /atom */, count = 1 as num)
	var/obj/item/stack/S
	if(counted_blob)
		S = state_materialize(counted_blob, loc)
	else
		S = new item_path(loc, count)
	if(istype(S) && S.get_amount() != count)
		S.set_amount(count)
	return S

/datum/stored_item/stack/materialize_all(loc /*: /atom */)
	var/obj/item/stack/proto /*: path /obj/item/stack */ = item_path
	var/max_amount = initial(proto.max_amount) || 50
	while(amount > 0)
		var/n = min(amount, max_amount)
		set_amount(amount - (n))
		materialize(loc, n)

/datum/stored_item/stack/get_product(product_location /*: /atom */, count as num)
	if(!product_location || count < 1)
		return null
	var/obj/item/stack/proto /*: path /obj/item/stack */ = item_path
	var/max_amount = initial(proto.max_amount) || 50
	count = min(count, max_amount) // We won't vend more than one full stack per call
	if(amount > 0)
		var/n = min(count, amount)
		set_amount(amount - (n))
		return materialize(product_location, n)
	if(!LAZYLEN(instances))
		return null

	var/obj/item/stack/S = instances[1]
	// Case 1: Draw the full amount from the first instance
	if(count < S.get_amount())
		S = S.split(count)
	// Case 2: Amount at least one stack, or have to accumulate
	else
		count -= S.get_amount()
		rel_remove(src, nameof(instances), S)
		for(var/obj/item/stack/T as anything in instances?.Copy())
			if(count <= 0)
				break
			if(T.get_amount() <= count)
				rel_remove(src, nameof(instances), T)
			count -= T.transfer_to(S, count)

	S.forceMove(product_location)
	return S
