/obj/item/mecha_parts/mecha_equipment/tool/jetpack
	name = "ion jetpack"
	desc = "Using directed ion bursts and cunning solar wind reflection technique, this device enables controlled space flight."
	icon_state = "mecha_jetpack"
	equip_cooldown = 5
	energy_drain = 50
	var/wait = 0 as num
	var/datum/effect/effect/system/ion_trail_follow/ion_trail

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/tool/jetpack)
	owns_one(nameof(ion_trail), /datum/effect/effect/system/ion_trail_follow)


/obj/item/mecha_parts/mecha_equipment/tool/jetpack/attach_refusal(obj/mecha/M)
	if(locate_in_list(M.equipment, src.type) || M.active_jetpack)
		return /datum/msg/mecha/duplicate_equipment
	return ..()

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/detach()
	if(chassis?.active_jetpack == src)
		rel_clear(chassis, nameof(chassis.active_jetpack))
	..()
	return

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/attach(obj/mecha/M as obj)
	..()
	if(!ion_trail)
		rel_set(src, nameof(ion_trail), new /datum/effect/effect/system/ion_trail_follow)
	ion_trail.set_up(chassis)
	return

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/proc/toggle() as num
	if(!chassis)
		return
	!equip_ready? turn_off() : turn_on()
	return equip_ready

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/proc/turn_on() as null
	set_ready_state(FALSE)
	rel_set(chassis, nameof(chassis.active_jetpack), src)
	ion_trail.start()
	occupant_message("Activated")
	src.mecha_log_message("Activated")

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/proc/turn_off() as null
	set_ready_state(TRUE)
	if(chassis.active_jetpack == src)
		rel_clear(chassis, nameof(chassis.active_jetpack))
	ion_trail.stop()
	occupant_message("Deactivated")
	src.mecha_log_message("Deactivated")

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/proc/dyndomove(direction as num) as num
	if(!action_checks())
		return chassis.dyndomove(direction)
	var/move_result = 0
	if(direction == UP || direction == DOWN)
		if(!chassis.can_ztravel())
			chassis.occupant_message(span_warning("Your vehicle lacks the capacity to move in that direction!"))
			return FALSE

		//We're using locs because some mecha are 2x2 turfs. So thicc!
		var/result = TRUE

		for(var/turf/T in chassis.locs)
			if(!T.CanZPass(chassis,direction))
				chassis.occupant_message(span_warning("You can't move that direction from here!"))
				result = FALSE
				break
			var/turf/dest = (direction == UP) ? GetAbove(chassis) : GetBelow(chassis)
			if(!dest)
				chassis.occupant_message(span_notice("There is nothing of interest in this direction."))
				result = FALSE
				break
			if(!dest.CanZPass(chassis,direction))
				chassis.occupant_message(span_warning("There's something blocking your movement in that direction!"))
				result = FALSE
				break
		if(result)
			move_result = chassis.mechstep(direction)

		if(move_result)
			chassis.can_move = 0
			chassis.use_power(chassis.step_energy_drain)
			if(istype(chassis.loc, /turf/space))
				if(!chassis.check_for_support())
					chassis.float_direction = direction
					chassis.start_process(MECHA_PROC_MOVEMENT)
					chassis.mecha_log_message(span_warning("Movement control lost. Inertial movement started."))
			after(chassis, get_step_delay(), TYPE_PROC_REF(/obj/mecha, reset_can_move))
			return 1
		return 0
	if(mech_body_plan().has_affliction(chassis, MECHA_INT_CONTROL_LOST))
		move_result = step_rand(chassis)
	else if(chassis.dir!=direction)
		chassis.set_dir(direction)
		move_result = 1
	else
		move_result	= step(chassis,direction)
		if(chassis?.slot_item(MECHA_SLOT_PILOT))
			for(var/obj/effect/speech_bubble/B in exterior_range(1, chassis))
				if(B.parent == chassis?.slot_item(MECHA_SLOT_PILOT))
					B.forceMove(chassis.loc)
	if(move_result)
		wait = 1
		chassis.use_power(energy_drain)
		chassis.float_direction = direction
		if(!(chassis.current_processes & MECHA_PROC_MOVEMENT))
			chassis.start_process(MECHA_PROC_MOVEMENT)
		do_after_cooldown()
		return 1
	return 0

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/action_checks()
	if(equip_ready || wait)
		return 0
	if(energy_drain && !chassis.has_charge(energy_drain))
		return 0
	if(chassis.check_for_support())
		return 0
	return 1

TYPE_TABLE_DECLARE(/obj/item/mecha_parts/mecha_equipment/tool/jetpack, jetpack_buttons, list(list("key" = "toggle", "label" = "Toggle")))

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/equip_controls()
	return TYPE_TABLE_GET(src, jetpack_buttons)

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/equip_press(mob/user, control as text, value as num|text)
	if(control != "toggle")
		return FALSE
	toggle()
	return TRUE

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/do_after_cooldown()
	after(src, equip_cooldown, PROC_REF(cooldown_over))
	return 1

/obj/item/mecha_parts/mecha_equipment/tool/jetpack/cooldown_over()
	wait = 0

