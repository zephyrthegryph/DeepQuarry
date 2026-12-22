//
// Super Duper Ender Cable - Luckily these are not constructable!
//

//if powernetless_only = 1, will only get connections without powernet
/obj/structure/cable/ender
	resistance_flags = BOMB_PROOF
	// Pretend to be heavy duty power cable
	icon = 'icons/obj/power_cond_heavy.dmi'
	name = "large power cable"
	desc = "This cable is tough. It cannot be cut with simple hand tools."
	plane = PLATING_PLANE
	layer = PIPES_LAYER - 0.05 //Just below pipes
	color = null
	var/id = null as text|null

/obj/structure/cable/ender/get_connections(powernetless_only = 0 as num)
	. = ..() // Do the normal stuff
	if(id)
		for(var/obj/structure/cable/ender/target in REGISTRY_MEMBERS(REGISTRY_CABLES))
			if(target.id == id)
				if (!powernetless_only || !target.material_overlay)
					. |= target

CAPABILITIES(/obj/structure/cable/ender)
	configure(movable_motion(unacidable = TRUE))
	op("ender_interaction_item", item(/obj/item), then(PROC_REF(ender_interaction_item)))

/// Old attackby.
/obj/structure/cable/ender/proc/ender_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	src.add_fingerprint(user)
	if(istype(W, /obj/item/stack/cable_coil))
		to_chat(user,  span_notice(" You will need heavier cables to connect to these."))
		return OP_PASS
	else
		return OP_DECLINE

/obj/structure/cable/ender/wirecutter_used(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/W = A.held
	to_chat(user, span_notice("These cables are too tough to be cut with those [W.name]."))
	return OP_OK

// Because they cannot be rebuilt, they are hard to destroy

GLOBAL_LIST_EMPTY(cable_ender_link_ids) //: list(text = num)

/obj/structure/cable/ender/power_link_id()
	if(!id)
		return 0
	var/link = GLOB.cable_ender_link_ids["[id]"]
	if(!link)
		link = length(GLOB.cable_ender_link_ids) + 1
		GLOB.cable_ender_link_ids["[id]"] = link
	return link

/// The plug's ordinary cable end faces into its own grid. Its contact end is
/// joined only by the dock: the native dock transaction (`set_ship_links`)
/// pairs a plug and a socket that meet across a docked face and removes the
/// pair on undock. Nothing in DM switches the connection.
/obj/structure/cable/ender/berth
	name = "shore power socket"
	desc = "A docking contact. The matching ship plug connects when the berth is occupied."
	icon_state = "0-1"

/obj/structure/cable/ender/berth/plug
	name = "shore power plug"
	icon_state = "0-2"

/// A shore contact is a link group of its own (nothing joins it remotely),
/// which marks it as a contact for the dock's pairing.
/obj/structure/cable/ender/berth/power_link_id()
	var/key = "shore contact [REF(src)]"
	var/link = GLOB.cable_ender_link_ids[key]
	if(!link)
		link = length(GLOB.cable_ender_link_ids) + 1
		GLOB.cable_ender_link_ids[key] = link
	return link
