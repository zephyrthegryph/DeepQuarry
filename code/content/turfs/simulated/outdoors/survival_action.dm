GLOBAL_LIST_INIT(has_rocks, list("dirt5", "dirt6", "dirt7", "dirt8", "dirt9")) //: list(text)

CAPABILITIES(/turf/simulated/floor/outdoors/newdirt)
	rolls(nameof(flooring_override), pick_one(list("dirt0" = 150, "dirt1" = 25, "dirt2" = 25, "dirt3" = 25, "dirt4" = 25, "dirt5" = 10, "dirt6" = 10, "dirt7" = 3, "dirt8" = 3, "dirt9" = 1)))
	op("newdirt_hand", hand(), ungated(), stance(I_HELP), label("Dig"),
		asks(/datum/prompt/yes_no/build_growplot, step = "growplot", when_proc = PROC_REF(growplot_askable)),
		then(PROC_REF(newdirt_hand)))
	op("loosen_rocks", ai(), wait(5 SECONDS), then(PROC_REF(loosen_rocks_done)))
	op("pile_up", ai(), wait(5 SECONDS), then(PROC_REF(pile_done)))

/// Clear dirt, in reach and not pulling: touching it asks whether to build a growplot.
/turf/simulated/floor/outdoors/newdirt/proc/growplot_askable(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user?.pulling_target())
		return FALSE
	if(!Adjacent(user))
		return FALSE
	if(icon_state in GLOB.has_rocks)
		return FALSE
	return !locate_on(src, /obj)

/// Old attack_hand: loosen rocks, or pile the dirt into a growplot. Outside combat mode only (the interaction's stance); pulling or out of reach, the turf's own touch.
/turf/simulated/floor/outdoors/newdirt/proc/newdirt_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user?.pulling_target())
		return OP_DECLINE
	if(!Adjacent(user))
		return OP_DECLINE
	if(icon_state in GLOB.has_rocks)
		act_message(user, src, MSG_SELF("You loosen rocks from %T%..."), MSG_OTHERS("%U% loosens rocks from %T%..."))
		perform_op(user, src, "loosen_rocks", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
		return TRUE
	if(locate_on(src, /obj))
		to_chat(user, span_notice("The [name] isn't clear."))
		return TRUE
	var/datum/request/answer = A.answer
	if(answer?.value)
		act_message(user, src, MSG_SELF("You start piling up %T%..."), MSG_OTHERS("%U% starts piling up %T%..."))
		perform_op(user, src, "pile_up", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
	return TRUE

/// Re-checked: next to the dirt, and it's still clear.
/datum/prompt/yes_no/build_growplot
	title = "Build growplot?"
	question = "Do you want to build a growplot out of the dirt?"
	timeout = 0
	ask_flags = ASK_NEAR_SUBJECT | ASK_CAPABLE

/datum/prompt/yes_no/build_growplot/recheck_extra()
	return locate_on(subject, /obj) ? "not clear" : null // an op's question is about its holder

/turf/simulated/floor/outdoors/newdirt/proc/loosen_rocks_done(datum/act/op/A) as num
	if(!(icon_state in GLOB.has_rocks))
		return OP_REFUSED
	var/obj/item/stack/material/flint/R = new(get_turf(src), rand(1,4))
	R.set_pixel_x(rand(-6,6))
	R.set_pixel_y(rand(-6,6))
	set_icon_state("dirt0")
	return OP_OK

/turf/simulated/floor/outdoors/newdirt/proc/pile_done(datum/act/op/A) as num
	if(!locate_on(src, /obj))
		new /obj/machinery/portable_atmospherics/hydroponics/soil(src)
	return OP_OK

/turf/simulated/floor/outdoors/newdirt/get_dig_loot_type(mob/user, obj/item/W)
	if(prob(5))
		return /obj/item/stack/material/flint
	if(prob(2))
		return pick(VARIANT(/obj/fruitspawner/potato), VARIANT(/obj/fruitspawner/carrot))
	. = ..()

/turf/simulated/floor/outdoors/dirt/get_dig_loot_type(mob/user, obj/item/W)
	if(prob(10))
		return /obj/item/stack/material/flint
	if(prob(2))
		return pick(VARIANT(/obj/fruitspawner/potato), VARIANT(/obj/fruitspawner/carrot))
	. = ..()

/turf/simulated/floor/outdoors/rocks/get_dig_loot_type(mob/user, obj/item/W)
	return /obj/item/stack/material/flint


/turf/simulated/floor/outdoors/newdirt/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		var/static/list/has_rocks /*: list(text) */ = list("dirt5", "dirt6", "dirt7", "dirt8", "dirt9")
		if(icon_state in has_rocks)
			. += span_notice("There are some rocks in the dirt.")

/obj/structure/flora/tree
	var/sticks = TRUE as num


/obj/structure/flora/tree/proc/sticks_found(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!sticks)
		return
	var/obj/item/stack/material/stick/S = new(get_turf(user), rand(1,3))
	S.set_pixel_x(rand(-6,6))
	S.set_pixel_y(rand(-6,6))
	set_sticks(FALSE)

MSG_DEF(tree/searching_sticks, "You search %T% for loose sticks...", "%U% searches %T% for loose sticks...")
MSG_DEF_SELF(tree/no_sticks, span_notice("You don't see any loose sticks..."))

/obj/structure/flora/tree/proc/has_sticks(datum/act/op/A) /*returns: path*/
	return (sticks) ? null : MSG(tree/no_sticks)
