/obj/item/mecha_parts/mecha_equipment/tool/passenger
	name = "passenger compartment"
	desc = "A mountable passenger compartment for exosuits. Rather cramped."
	icon_state = "mecha_passenger"
	energy_drain = 10
	range = MECH_MELEE
	equip_cooldown = 20
	var/door_locked = 1 as num
	salvageable = 0
	allow_duplicate = TRUE
	equip_type = EQUIP_HULL

/// Sealed occupant slot (C8, containment.md §10, relations step 3).
/datum/relation_definition/slot/occupant/mecha_passenger
	holder = /obj/item/mecha_parts/mecha_equipment/tool/passenger
	slot_id = OCCUPANT_SLOT_MECHA_PASSENGER
	name = "passenger compartment"


/obj/item/mecha_parts/mecha_equipment/tool/passenger/destroy()
	for(var/atom/movable/AM in contents_of(src))
		AM.forceMove(get_turf(src))
		to_chat(AM, span_danger("You tumble out of the destroyed [src.name]!"), type = MESSAGE_TYPE_WARNING)
	return ..()

/// Somebody got in or out of the compartment: the chassis recounts its passengers (a requirement reads the tracked count).
/obj/item/mecha_parts/mecha_equipment/tool/passenger/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	. = ..()
	if(slot_id == OCCUPANT_SLOT_MECHA_PASSENGER && chassis)
		chassis.mecha_passenger_changed()

/// The passenger's own Eject menu entry shows on them only while they are inside a passenger compartment.
/mob/living/carbon/proc/in_passenger_compartment(datum/act/op/A) /*returns: path*/
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/compartment = loc
	if(!istype(compartment) || compartment.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER) != src)
		return MSG(req_silent)
	return null

/mob/living/carbon/proc/leave_passenger_compartment_chosen(datum/act/op/A) as num
	leave_passenger_compartment()
	return OP_OK

/// Gets the passenger out of the compartment they are in (an unlocked one).
/mob/living/carbon/proc/leave_passenger_compartment() as null
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/compartment = loc
	if(!istype(compartment) || compartment.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER) != src)
		return
	compartment.eject()

/obj/item/mecha_parts/mecha_equipment/tool/passenger/Exit(atom/movable/O)
	return 0

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/move_inside(mob/user) as null
	if (chassis)
		act_message(user, chassis, others = span_notice("%U% starts to climb into %T%."))

	perform_op(user, src, "board", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/forced_out(mob/user, mob/passenger_occupant) as null
	act_message(user, src, MSG_SELF(span_notice("You open the hatch on %T% and remove [passenger_occupant]!")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + " opens the hatch on %T% and removes [passenger_occupant]!")))
	go_out()
	mecha_log_message("[passenger_occupant] was removed.")

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/board_interrupted(datum/act/op/A) as null
	to_chat(A.actor, span_info("You stop entering the exosuit."))

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/boarded(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER))
		if(!move_into(src, OCCUPANT_SLOT_MECHA_PASSENGER, user))
			return OP_REFUSED
		src.mecha_log_message("[user] boarded.")
		occupant_message("[user] boarded.")
	else if(src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER) != user)
		to_chat(user, span_warning("[src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)] was faster. Try harder next time, loser."))
	return OP_OK

/obj/item/mecha_parts/mecha_equipment/tool/passenger/container_resist(mob/living)
	var/mob/living/carbon/occupant = src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)
	if(occupant == living)
		eject()

/// The occupant gets out: at once when the hatch is unlocked, else after the emergency release.
/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/eject() as null
	var/mob/living/carbon/occupant = src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)
	if(!occupant)
		return
	if(door_locked)
		to_chat(occupant, span_notice("\The [src] is locked! You begin operating the emergency unlock mechanism. This will take one minute."))
		after(src, 1 MINUTE, PROC_REF(emergency_unlocked), with = list(occupant))
		return
	passenger_disembark(occupant)

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/emergency_unlocked(mob/living/carbon/occupant) as null
	if(occupant != src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)) //Check if someone's released/replaced/bombed him already
		return
	if(door_locked)
		door_locked = FALSE
		occupant_message("Passenger compartment hatch unlocked.")
		if (chassis)
			chassis.visible_message(span_infoplain("The hatch on \the [chassis] unlocks."), span_hear("You hear something latching."))
	passenger_disembark(occupant)

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/passenger_disembark(mob/living/carbon/occupant) as null
	to_chat(occupant, span_info("You climb out from \the [src]."))
	go_out()
	occupant_message("[occupant] disembarked.")
	src.mecha_log_message("[occupant] disembarked.")
	add_fingerprint(occupant)

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/go_out() as null
	var/mob/living/carbon/occupant = src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)
	if(!occupant)
		return
	slot_remove(occupant, get_turf(src))
	return

/obj/item/mecha_parts/mecha_equipment/tool/passenger/attach()
	..()

/obj/item/mecha_parts/mecha_equipment/tool/passenger/detach()
	var/mob/living/carbon/occupant = src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)
	if(occupant)
		occupant_message("Unable to detach [src] - equipment occupied.")
		return

	..()

/obj/item/mecha_parts/mecha_equipment/tool/passenger/equip_info_lines()
	var/mob/living/carbon/occupant = src?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER)
	var/list/lines /*: list(text) */ = list()
	if(occupant)
		lines += "Occupant: [occupant]"
	lines += "Exterior Hatch: [door_locked ? "locked" : "unlocked"]"
	return lines

TYPE_TABLE_DECLARE(/obj/item/mecha_parts/mecha_equipment/tool/passenger, passenger_buttons, list(list("key" = "toggle_lock", "label" = "Toggle Lock")))

/obj/item/mecha_parts/mecha_equipment/tool/passenger/equip_controls()
	return TYPE_TABLE_GET(src, passenger_buttons)

/obj/item/mecha_parts/mecha_equipment/tool/passenger/equip_press(mob/user, control as text, value as num|text)
	if(control != "toggle_lock")
		return FALSE
	toggle_hatch_lock()
	return TRUE

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/tool/passenger)
	op("board", ai(), wait(4 SECONDS), on_interrupt(PROC_REF(board_interrupted)), then(PROC_REF(boarded)))

/obj/item/mecha_parts/mecha_equipment/tool/passenger/proc/toggle_hatch_lock() as null
	door_locked = !door_locked
	occupant_message("Passenger compartment hatch [door_locked? "locked" : "unlocked"].")
	if (chassis)
		chassis.visible_message("The hatch on \the [chassis] [door_locked? "locks" : "unlocks"].", "You hear something latching.")


#define LOCKED 1
#define OCCUPIED 2

/// Requirement for the mech's "Enter Passenger Compartment" Menu entry (old verbs |= on attach / -= on detach).
/obj/mecha/proc/pred_mecha_has_passenger_bay(mob/actor, atom/target, obj/item/held) as num
	return !!(locate(/obj/item/mecha_parts/mecha_equipment/tool/passenger) in slot_contents())

/// Requirement for climbing into a passenger compartment: TRUE, or why the user can't.
/obj/mecha/proc/can_enter_passenger(mob/user, atom/target, obj/item/held) as num|text
	if(user.stat || !ishuman(user) || !user.Adjacent(src))
		return TRUE // the effect declines these silently
	if(!isturf(user.loc))
		return "you can't reach the passenger compartment from here"
	if(iscarbon(user))
		var/mob/living/carbon/C = user
		if(C.get_equipped_item(SLOT_ID_HANDCUFFED))
			return "kinda hard to climb in while handcuffed, don't you think"
	if(isliving(user))
		var/mob/living/L = user
		if(L.has_buckled_mobs())
			return "you have other entities attached to yourself, remove them first"
	return TRUE

/// Old verb "Enter Passenger Compartment" (added to the chassis while a compartment was attached).
/obj/mecha/proc/move_inside_passenger(mob/user, obj/item/held) as null

	//check that user can climb in
	if (user.stat || !ishuman(user))
		return

	if (!user.Adjacent(src))
		return

	//search for a valid passenger compartment
	var/feedback = 0 //for nicer user feedback
	for(var/obj/item/mecha_parts/mecha_equipment/tool/passenger/P in contents_of(src))
		if (P?.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER))
			feedback |= OCCUPIED
			continue
		if (P.door_locked)
			feedback |= LOCKED
			continue

		//found a boardable compartment
		P.move_inside(user)
		return

	//didn't find anything
	switch (feedback)
		if (OCCUPIED)
			to_chat(user, span_danger("The passenger compartment is already occupied!"), type = MESSAGE_TYPE_WARNING)
		if (LOCKED)
			to_chat(user, span_warning("The passenger compartment hatch is locked!"))
		if (OCCUPIED|LOCKED)
			to_chat(user, span_danger("All of the passenger compartments are already occupied or locked!"), type = MESSAGE_TYPE_WARNING)
		if (0)
			to_chat(user, span_warning("\The [src] doesn't have a passenger compartment."))

#undef LOCKED
#undef OCCUPIED
