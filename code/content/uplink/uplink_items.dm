GLOBAL_DATUM_INIT(uplink, /datum/uplink, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/uplink)
/datum/uplink
	var/list/datum/uplink_item/items_assoc
	var/list/items // owned (untyped: the lint reads a registry-typed list as SHARED)
	var/list/datum/uplink_category/categories

CAPABILITIES(/datum/uplink)
	owns_many(nameof(categories), /datum/uplink_category)
	owns_many(nameof(items))


/datum/uplink/New(type)
	items_assoc = list()
	// The uplink owns its categories (a sorted list) and its items (built at boot); items_assoc and
	// each category's items are plain indexes into uplink.items.
	for(var/datum/uplink_category/category as anything in dd_sortedObjectList(init_subtypes(/datum/uplink_category)))
		rel_add(src, nameof(categories), category)

	for(var/datum/uplink_item/item as anything in init_subtypes(/datum/uplink_item))
		if(!item.name)
			spent(item)
			continue

		rel_add(src, nameof(items), item)
		items_assoc[item.type] = item

		for(var/datum/uplink_category/category in categories)
			if(item.category == category.type)
				category.items += item

	for(var/datum/uplink_category/category in categories)
		category.items = dd_sortedObjectList(category.items)

/datum/uplink_item
	var/name as text|null
	var/desc
	var/item_cost = 0 as num
	var/category		// Item category: an /datum/uplink_category type path
	var/list/antag_roles	// Antag roles this item is displayed to. If empty, display to all.
	var/blacklisted = FALSE as num


/datum/uplink_item/item
	var/path = null //: path|text|null

/datum/uplink_item/New()
	..()
	if(!antag_roles)
		antag_roles = list()



/datum/uplink_item/proc/buy(obj/item/uplink/U, mob/user)
	var/extra_args = extra_args(user, args)
	return buy_prepared(U, user, extra_args)

/// Runs the unchanged purchase tail after an entry has collected its extra arguments.
/datum/uplink_item/proc/buy_prepared(obj/item/uplink/U, mob/user, extra_args)
	if(!extra_args)
		return

	if(!can_buy(U, user.mind.tcrystals))
		return

	if(U.tgui_status(user, GLOB.tgui_deep_inventory_state) != STATUS_INTERACTIVE)
		return

	var/cost = cost(U, user.mind.tcrystals)

	var/goods = get_goods(U, get_turf(user), user, extra_args)
	if(!goods)
		return

	purchase_log(user)
	user.mind.set_tcrystals(user.mind.tcrystals - cost)
	user.mind.used_TC += cost
	return goods

// Any additional arguments you wish to send to the get_goods
/// Anything the purchase needs asked first. Questions re-run buy() with `buy_args`; null while waiting.
/datum/uplink_item/proc/extra_args(mob/user, list/buy_args)
	return TRUE

/datum/uplink_item/proc/can_buy(obj/item/uplink/U, telecrystals)
	if(cost(U, telecrystals) > telecrystals)
		return FALSE

	return TRUE

/datum/uplink_item/proc/cost(obj/item/uplink/U, telecrystals)
	. = item_cost
	if(U)
		. = U.get_item_cost(src, .)

/datum/uplink_item/proc/description()
	return desc

// get_goods does not necessarily return physical objects, it is simply a way to acquire the uplink item without paying
/datum/uplink_item/proc/get_goods(obj/item/uplink/U, location, mob/user)
	return FALSE

/datum/uplink_item/proc/log_icon()
	return

/datum/uplink_item/proc/purchase_log(mob/M)
	feedback_add_details("traitor_uplink_items_bought", "[src]")
	log_and_message_admins("\the [M] bought \a [src] through the uplink", M)
	LAZYADDASSOC(M.mind.purchase_log, src, 1)

/datum/uplink_item/dd_SortValue()
	return item_cost

/********************************
*                           	*
*	Physical Uplink Entries		*
*                           	*
********************************/
/datum/uplink_item/item/buy(obj/item/uplink/U, mob/user)
	var/obj/item/I = ..()
	if(!I)
		return

	if(istype(I, /list))
		var/list/L = I
		if(L.len) I = L[1]

	if(istype(I) && ishuman(user))
		var/mob/living/carbon/human/A = user
		A.put_in_any_hand_if_possible(I)
	return I

/datum/uplink_item/item/get_goods(obj/item/uplink/U, location, mob/user)
	var/obj/item/I = variant_new(path, location) // a path, or a VARIANT() reference
	return I

/datum/uplink_item/item/description()
	if(!desc)
		// Fallback description
		var/obj/temp = saved_type_path(path)
		desc = initial(temp.desc)
	return ..()

/datum/uplink_item/item/log_icon()
	var/obj/I = saved_type_path(path)
	return "[bicon(I)]"

/********************************
*                           	*
*	Abstract Uplink Entries		*
*                           	*
********************************/
/datum/uplink_item/abstract
	var/static/image/default_abstract_uplink_icon

/datum/uplink_item/abstract/log_icon()
	if(!default_abstract_uplink_icon)
		default_abstract_uplink_icon = image('icons/obj/pda.dmi', "pda-syn")

	return "[bicon(default_abstract_uplink_icon)]"

/*
 * Crated goods.
 */

/datum/uplink_item/crated
	var/crate_path = /obj/structure/largecrate //: path
	var/list/paths	// List of paths to be spawned into the crate.

/datum/uplink_item/crated/get_goods(obj/item/uplink/U, location, mob/user)
	var/obj/L = new crate_path(get_turf(location))

	L.adjust_scale(rand(9, 12) / 10, rand(9, 12) / 10)	// Some variation in the crate / locker size.

	for(var/path in paths)
		var/obj/O = variant_new(path, L)
		O.forceMove(L)

	return L

/datum/uplink_item/crated/description()
	if(!desc)
		// Fallback description
		var/obj/temp = crate_path
		desc = initial(temp.desc)
	return ..()

/datum/uplink_item/crated/log_icon()
	var/obj/I = crate_path
	return "[bicon(I)]"

/****************
* Support procs *
****************/
/proc/get_random_uplink_items(obj/item/uplink/U, remaining_TC, location)
	var/list/bought_items = list()
	while(remaining_TC)
		var/datum/uplink_item/I = GLOB.default_uplink_selection.get_random_item(remaining_TC, U, bought_items)
		if(!I)
			break
		bought_items += I
		remaining_TC -= I.cost(U, remaining_TC)

	return bought_items

/proc/get_surplus_items(obj/item/uplink/U, remaining_TC, location)
	var/list/bought_items = list()
	var/override = TRUE
	while(remaining_TC)
		var/datum/uplink_item/I = GLOB.all_uplink_selection.get_random_item(remaining_TC, U, bought_items, override)
		if(!I)
			break
		bought_items += I
		remaining_TC -= I.cost(U, remaining_TC)

	return bought_items


