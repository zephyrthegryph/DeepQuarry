/obj/item/latexballon
	name = "latex glove"
	desc = "A latex glove, usually used as a balloon."
	icon = 'icons/obj/items.dmi'
	icon_state = "latexballon"
	item_icons = list(
			slot_l_hand_str = 'icons/mob/items/lefthand_gloves.dmi',
			slot_r_hand_str = 'icons/mob/items/righthand_gloves.dmi',
			)
	item_state = "lgloves"
	w_class = ITEMSIZE_SMALL
	var/state //: num|text|null
	var/datum/gas_mixture/air_contents = null

CAPABILITIES(/obj/item/latexballon)
	configure(movable_motion(throw_range = 15, throw_speed = 1))
	configure(item_thrown(force = 0))
	configure(item_combat(force = 0))
	owns_one(nameof(air_contents), /datum/gas_mixture)
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(balloon_blast))))
	extend(/datum/act/hit/projectile, instead(then(PROC_REF(balloon_shot))))
	op("puncture", item(/obj/item), when(req(PROC_REF(punctures))), passes(), then(PROC_REF(punctured)))

/obj/item/latexballon/proc/blow(obj/item/tank/tank) as null
	if (icon_state == "latexballon_bursted")
		return
	rel_set(src, nameof(air_contents), tank.remove_air_volume(3))
	set_icon_state("latexballon_blow")
	set_item_state("latexballon")

/obj/item/latexballon/proc/burst() as null
	if (!air_contents)
		return
	play_sfx(src, SFX_WEAPONS_GUNSHOT_OLD)
	set_icon_state("latexballon_bursted")
	set_item_state("lgloves")
	loc.assume_air(air_contents)

/// A blast bursts the balloon and still lands.
/obj/item/latexballon/proc/balloon_blast(datum/act/A) as text
	burst()
	return HOOK_DECLINE

/// A round bursts the balloon, and that's all it does.
/obj/item/latexballon/proc/balloon_shot(datum/act/A) as num
	burst()
	return TRUE

/// The held thing has a point.
/obj/item/latexballon/proc/punctures(datum/act/op/A) /*returns: path*/
	return (can_puncture(A.held)) ? null : /datum/msg/req_failed

/// A pointed thing bursts the balloon, and the click goes on to the ordinary attack.
/obj/item/latexballon/proc/punctured(datum/act/op/A) as num
	burst()
	return OP_OK
