/**
 * Decorative items for PoIs etc.
 * These are generally sprites ported from other servers, which don't have any unique code.
 * They can be used by mappers for decorating their maps. They're mostly here so people who aren't
 * rummaging around in the sprites can be aware of some neat sprites they can use.
 *
 * Obviously you can swipe the sprites for real structures and add code, but please don't add any code
 * (beyond decorative things like maybe light) directly to these types or this file!
 * Take the icon and state and make your own type under /obj/structure.
 *
 * Some of these do have a SMIDGE of code to allow a mapper to twirl them through states/animations without
 * much effort, but beyond 'visuals logic', I'd rather keep all the logic out of here.
 */

/obj/structure/prop
	name = "mysterious structure"
	desc = "You're not sure what this is."
	icon = 'icons/obj/structures.dmi'
	icon_state = "safe"
	density = TRUE
	anchored = TRUE
	var/interaction_message = null as text|null
	var/state //: num|text|null
	/// The service panel of a prop that has one is open (change_state "panel_open" / "panel_closed").
	var/panel_shown = FALSE as num


CAPABILITIES(/obj/structure/prop)
	op("message", hand(), label("Use"), priority(OP_PRIORITY_DEFAULT), when(nameof(interaction_message)), then(PROC_REF(interaction_hand)))   // under whatever else a prop does with a hand

/// Used to tell the player that this isn't useful for anything.
/obj/structure/prop/proc/interaction_hand(datum/act/op/A) as num
	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living))
		return OP_OK
	var/mob/living/user = acting_mob
	to_chat(user, interaction_message)
	return OP_OK

/obj/structure/prop/proc/change_state(state /*: text */) as null
	SHOULD_CALL_PARENT(TRUE)
	set_state(state)

/// Helper so admins can varedit the state easily.
/obj/structure/prop/vv_edit_var(var_name as text, var_value /*: json|path|/datum|/client|/icon|/file|/proc|/image|/mutable_appearance */)
	if(var_name == "state")
		change_state(var_value)
	else
		..()

//Misc stuff that fits no category

// ship memorial from TGMC
/obj/structure/prop/memorial
	name = "engraved wall"
	desc = "A finely engraved list on dark stone."
	icon = 'icons/obj/props/decor64x64.dmi'
	icon_state = "ship_memorial"
	bound_width = 64

/obj/structure/prop/big_skeleton
	name = "large skeleton"
	desc = "Whatever it is, it doesn't look too healthy."
	icon = 'icons/obj/props/decor96x96.dmi'
	icon_state = "big_skeleton"
	density = 0

/obj/structure/prop/cryopod
	name = "cryogenic freezer"
	desc = "A man-sized pod for entering suspended animation. This one is room temperature."
	icon = 'icons/obj/Cryogenic2.dmi'
	icon_state = "cryopod_0"

/obj/structure/prop/grid_checker
	desc = "An array of conventional power storage units, for when the added charge longivity and cost of a SMES unit is unneded or impractical."
	icon = 'icons/obj/power.dmi'
	icon_state = "gridchecker_off"
	name = "capacitor bank"

/obj/structure/prop/mainframe
	desc = "There are a number of what seem to be error messages on these screens, none intelligible."
	icon = 'icons/obj/mainframe.dmi'
	icon_state = "leftb"
	name = "console"

/obj/structure/prop/mainframe/ai
	name = "broken console"
	desc = "This isn't going to be fixable."
	icon_state = "aimainframeb"

/**
 *
 * Notes on change_state
 *
 * tl;dr "You can varedit 'state' on these to the things in the comments below to get cool animations"
 *
 * These items have some logic to handle some fun animations on them. Mappers can call the 'change_state(state)' proc
 * while referring to the comments here for what states they can use. You'll notice some crazy overlay handling,
 * and that's because I don't want to add any vars to these mappers think they can fiddle with, which requires
 * more logic than I'm willing to do at the moment. So we get crazy cut/add operations instead.
 *
 * There's also a VV helper so if you varedit 'state' to these during the game, you can get that to work.
 *
 * Like, I don't want to add a state machine to decorative objects. You can if you want.
 *
 */
