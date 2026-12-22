/obj/machinery/pda_multicaster
	name = "\improper PDA multicaster"
	desc = "This machine mirrors messages sent to it to specific departments."
	icon = 'icons/obj/stationobjs.dmi'
	icon_state = "pdamulti"
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	on = 1		// If we're currently active,
	var/toggle = 1 as num	// If we /should/ be active or not,

	var/datum/looping_sound/tcomms/soundloop
	var/noisy = TRUE as num

CAPABILITIES(/obj/machinery/pda_multicaster)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/telecomms/pda_multicaster, maintenance_flags = MACHINE_MAINT_STANDARD))
	setup(PROC_REF(update_power))
	// one PDA per department it mirrors messages to
	initial_contents(/obj/item/pda/multicaster/command)
	initial_contents(/obj/item/pda/multicaster/security)
	initial_contents(/obj/item/pda/multicaster/engineering)
	initial_contents(/obj/item/pda/multicaster/medical)
	initial_contents(/obj/item/pda/multicaster/research)
	initial_contents(/obj/item/pda/multicaster/exploration)
	initial_contents(/obj/item/pda/multicaster/cargo)
	initial_contents(/obj/item/pda/multicaster/civilian)
	configure(uses_power(idle = 750))
	started_work(step = PROC_REF(work_step), starts = PROC_REF(step_start_condition))
	owns_one(nameof(soundloop), /datum/looping_sound/tcomms, starts = pick_one(list(/datum/looping_sound/tcomms = 50, /datum/looping_sound/tcomms/two = 30, /datum/looping_sound/tcomms/three = 9, /datum/looping_sound/tcomms/four = 36))) // most hum the first midloop, the rest one of three others
	emp_disable(300 SECONDS)
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(emp_state_changed)))
	op("toggle", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Toggle"), then(PROC_REF(interaction_toggle)))


CAPABILITIES(/obj/machinery/pda_multicaster/prebuilt)
	default_parts()

/// The look (the draw sweep: from its template).
/obj/machinery/pda_multicaster/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][on ? "" : "_off"]")

/obj/machinery/pda_multicaster/proc/interaction_toggle(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_power(user)
	return TRUE

/obj/machinery/pda_multicaster/proc/toggle_power(mob/user) as null
	toggle = !toggle
	act_message(user, src, others = "%U% turns %T% [toggle ? "on" : "off"].")
	update_power()
	if(!toggle)
		var/msg = "[user.client.key] ([user]) has turned [src] off, at [x],[y],[z]."
		message_admins(msg)
		log_game(msg)

/obj/machinery/pda_multicaster/proc/update_PDAs(turn_off as num) as null
	for(var/obj/item/pda/pda in contents)
		var/datum/data/pda/app/messenger/M = pda.find_program(/datum/data/pda/app/messenger/multicast)
		if(M)
			M.set_toff(turn_off)

/obj/machinery/pda_multicaster/proc/update_power() as null
	if(toggle)
		if(!operable())
			set_on(0)
			update_PDAs(1) // 1 being to turn off.
			update_idle_power_usage(0)
			if(soundloop)
				soundloop.stop()
			noisy = FALSE
		else
			set_on(1)
			update_PDAs(0)
			update_idle_power_usage(750)
			if(soundloop)
				soundloop.start()
			noisy = TRUE
	else
		set_on(0)
		update_PDAs(1)
		update_idle_power_usage(0)
		if(soundloop)
			soundloop.stop()
		noisy = FALSE

/obj/machinery/pda_multicaster/proc/work_step(datum/act/timer/A) as num
	update_power()
	return PROCESS_KILL

/obj/machinery/pda_multicaster/power_change()
	. = ..()
	update_power()

/// A pulse took it down or its outage ended (emp_disable()): it reconciles.
/obj/machinery/pda_multicaster/proc/emp_state_changed(datum/act/A) as null
	update_power()

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/pda_multicaster/step_start_condition()
	return TRUE // sets its power draw
