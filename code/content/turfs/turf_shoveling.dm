/turf/proc/handle_turf_dig(mob/user, obj/item/shovel/our_shovel) as null
	SHOULD_NOT_OVERRIDE(TRUE)

	// Grave digging
	if(our_shovel.grave_mode)
		shovel_dig_grave(user, our_shovel)
		return

	// Loot and garden digging is the turf's "dig" op (a shovel not in grave mode).

/// A diggable floor takes a shovel that is not digging a grave.
/turf/proc/diggable_by(datum/act/op/A) as num
	var/obj/item/shovel/our_shovel = A.held
	return istype(our_shovel) && !our_shovel.grave_mode && read_once((flags & TURF_CAN_DIG_SHOVEL) && !density)

/turf/proc/dig_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("\The [A.actor] begins digging into \the [src] with \the [A.held].")

/turf/proc/handle_turf_dig_tool_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/shovel/our_shovel = A.held
	if(shovel_can_cultivate() && !(locate_within(src, /obj/machinery/portable_atmospherics/hydroponics/soil)) && !(locate_within(src, /obj/structure/closet/grave/dirthole)))
		var/obj/machinery/portable_atmospherics/hydroponics/soil/soil = new(src)
		user.visible_message(span_notice("\The [src] digs \a [soil] into \the [src]."))
		return

	// Spawn loot
	if(dig_exhaustion_chance >= TURF_DIG_LOOT_EXHAUSTED)
		to_chat(user, span_warning("There is nothing more to be found in \the [src]."))
		return
	var/loot_type = get_dig_loot_type(user, our_shovel)
	if(!loot_type)
		to_chat(user, span_notice("You didn't find anything of note in \the [src]."))
		return
	var/obj/item/loot = variant_new(loot_type, src)
	to_chat(user, span_notice("You dug up \a [loot]!"))

	// Check if we should be exhausted of loot
	if(dig_exhaustion_chance && prob(dig_exhaustion_chance))
		dig_exhaustion_chance = TURF_DIG_LOOT_EXHAUSTED

/turf/proc/shovel_dig_grave(mob/user, obj/item/shovel/our_shovel) as null
	if(contents_count(src))
		to_chat(user, span_warning("You can't dig here!"))
		return
	// Make a grave
	to_chat(user, span_notice("\The [user] begins digging into \the [src] with \the [our_shovel]."))
	var/delay = (5 SECONDS * tooling_of(our_shovel).speed)
	user.setClickCooldown(delay)
	perform_op(user, src, "dig_grave", our_shovel, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("delay" = delay))

/turf/proc/grave_time(datum/act/op/A) as num
	return A.arg("delay")

/turf/proc/grave_dug(datum/act/op/A) as num
	if(!(locate_within(src, /obj/structure/closet/grave/dirthole)))
		new /obj/structure/closet/grave/dirthole(src)
	to_chat(A.actor, span_notice("You dug up a hole!"))
	return OP_OK

/// If a turf has any loot when dug with a shovel
/turf/proc/get_dig_loot_type(mob/user, obj/item/W) /*returns: text|path*/
	return null

/// If a turf supports making growbeds
/turf/proc/shovel_can_cultivate() as num
	return FALSE
