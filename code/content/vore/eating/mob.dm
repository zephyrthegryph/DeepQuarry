/// The mob's selected belly (where its vore goes), or null: a sparse link (LK_VORE_SELECTED), not a var on /mob.
/proc/vore_selected_of(mob/M) as /obj/belly
	return link_get(M, LK_VORE_SELECTED)

/// Selects belly B (one of M's vore_organs), or clears the selection with null.
/proc/set_vore_selected(mob/M, obj/belly/B) as /datum
	return link_set_one(M, LK_VORE_SELECTED, B)

/// The belly whose vore FX the mob is previewing in the vore panel, or null: a sparse link (LK_VORE_PREVIEW), not a var on /mob.
/proc/vore_previewing_of(mob/M) as /obj/belly
	return link_get(M, LK_VORE_PREVIEW)

/// Starts previewing belly B, or stops previewing with null.
/proc/set_vore_previewing(mob/M, obj/belly/B) as /datum
	return link_set_one(M, LK_VORE_PREVIEW, B)

/// The name of the belly the mob's vore goes to for `side` ("front", "rear", "left" or "right") when something is spontaneously eaten from there, or
/// null for the selected belly: a sparse text slot (spont_belly_<side>), not a var on /mob.
/proc/vore_spont_name(mob/M, side as text) as text
	var/spont_name
	switch(side)
		if("front")
			spont_name = "[STATE_GET(M, spont_belly, spont_belly_front)]"
		if("rear")
			spont_name = "[STATE_GET(M, spont_belly, spont_belly_rear)]"
		if("left")
			spont_name = "[STATE_GET(M, spont_belly, spont_belly_left)]"
		if("right")
			spont_name = "[STATE_GET(M, spont_belly, spont_belly_right)]"
	return spont_name || null

/// The spontaneous-vore sides ("front", "rear", "left", "right") whose belly is the one named `belly_name`, compared as
/// get_current_spont_belly() compares them: the belly editor shows them on that belly.
/proc/vore_spont_sides(mob/M, belly_name as text) as /list /*returns: list(text)*/
	. = list()
	for(var/side in list("rear", "front", "left", "right"))
		var/named = vore_spont_name(M, side)
		if(named && named == belly_name)
			. += side

/// Points every spontaneous-vore side that names `old_name` at `new_name` (a renamed belly), or back at the selected belly with
/// null (a deleted one). Returns how many sides changed.
/proc/vore_spont_rename(mob/M, old_name as text, new_name as text) as num
	. = 0
	for(var/side in vore_spont_sides(M, old_name))
		switch(side)
			if("rear")
				STATE_SET(M, spont_belly, spont_belly_rear, new_name)
			if("front")
				STATE_SET(M, spont_belly, spont_belly_front, new_name)
			if("left")
				STATE_SET(M, spont_belly, spont_belly_left, new_name)
			if("right")
				STATE_SET(M, spont_belly, spont_belly_right, new_name)
		.++

/mob
	var/list/vore_organs /* Lazy list of vore containers inside a mob */ //: list(/obj/belly)
	var/absorbed = FALSE as num				// If a mob is absorbed into another

	// vore_capacity (maximum capacity, -1 for unlimited) and vore_capacity_ex (expanded list of capacities) are the living_rules type trait
	var/vore_fullness = 0 as num				// How "full" the belly is (controls icons)
	var/list/vore_fullness_ex //: list(text = num)


	var/vore_icons = 0 as num|null					// Bitfield for which fields we have vore icons for.

	var/obj/soulgem/soulgem				// Soulcatcher. Needs to be up-ported sometime.






// Tracked inputs of the Life presentation reactions (HUD, sight, canmove; living_systems.dm): their setters publish.


/mob/proc/build_vore_fullness_ex() as /list /*returns: list(text = num)*/
	return list("stomach" = 0)
