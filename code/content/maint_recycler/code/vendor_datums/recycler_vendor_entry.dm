/datum/maint_recycler_vendor_entry
	var/name = "Cool Object to buy" as text //what it's shown as in the vendor
	var/ad_message = "" as text //what comes after the name in the vendor
	var/desc = "What the object actually is" as text //what's shown to the user upon hovering
	var/object_type_to_spawn //: path|null
	var/item_cost = 15 as num //in RP/Recycle Points

	var/tagline = "Thank you for your patronage!" as text //what's said by the vendor upon vending
	var/per_person_cap = -1 as num //-1 for infinite!
	var/per_round_cap = -1 as num //ditto. Global. for everyone. etc.
	var/list/purchased_by /* associated list. client.key to amount bought. */ //: list(text = num)

	var/list/required_access = null /* for stuff that doesn't make sense to have as standard station equipment or from cargo */ //: list(num)
	// but would be weird to hand out to just anyone.
	//can technically be cheesed as the source of "money" isn't tied to the ID, so you can borrow someone's access
	//but if someone's willing to be a big enough nerd, I'm not gonna waste time trying to stop it.

	var/vendor_category = MAINTVENDOR_GENERIC as text
	var/icon_state //: text|list(text)|null

	var/is_scam = FALSE as num //if we spawn nothing, this needs to be true - special handling for this in the vendor later.

/datum/maint_recycler_vendor_entry/proc/initialize() as null
	if(!icon_state)
		set_icon_state("generic[rand(1,10)]")
	if(islist(icon_state))
		set_icon_state(pick(icon_state))


/datum/maint_recycler_vendor_entry/proc/spawn_at(loc) as null
	var/obj/item/item = new object_type_to_spawn(get_turf(loc))
	post_purchase_handling(item)

/datum/maint_recycler_vendor_entry/proc/spawn_with_delay(loc /*: /obj/machinery/maint_vendor */) as null
	after(src, 0.5 SECONDS, PROC_REF(spawn_at), with = list(loc))


/datum/maint_recycler_vendor_entry/proc/post_purchase_handling(obj/bought) as null
	SHOULD_CALL_PARENT(FALSE)

/datum/maint_recycler_vendor_entry/proc/getPurchasedCount() as num
	.=0
	for(var/v in purchased_by)
		. += purchased_by[v]
	return .
