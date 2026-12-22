// Formerly /datum/shuttle/ferry/emergency
/datum/shuttle/autodock/ferry/emergency
	category = /datum/shuttle/autodock/ferry/emergency
	var/frequency = AUTODOCK_FREQ as num // Why this frequency? BECAUSE! Thats what someone decided once.
	var/tmp/datum/radio_frequency/radio_connection

/datum/shuttle/autodock/ferry/emergency/New()
	..()
	rel_set(src, nameof(radio_connection), SSradio.add_object(src, frequency, null))
	if(SSemergency_shuttle.shuttle)
		CRASH("An emergency shuttle has already been defined.")
	rel_set(SSemergency_shuttle, nameof(/datum/system/emergency_shuttle::shuttle), src)

/datum/shuttle/autodock/ferry/emergency/arrived()
	. = ..()
	if (istype(in_use, /obj/machinery/computer/shuttle_control/emergency))
		var/obj/machinery/computer/shuttle_control/emergency/C = in_use
		C.reset_authorization()

	SSemergency_shuttle.shuttle_arrived()

/datum/shuttle/autodock/ferry/emergency/long_jump(destination /*: /obj/effect/shuttle_landmark */, interim /*: /obj/effect/shuttle_landmark */, travel_time as num)
	if (!location)
		travel_time = SHUTTLE_TRANSIT_DURATION_RETURN
	else
		travel_time = SHUTTLE_TRANSIT_DURATION

	//update move_time and launch_time so we get correct ETAs
	set_move_time(travel_time)
	STAMP(SSemergency_shuttle, launch_time, CLOCK_WORLD)

	..(destination, interim, travel_time, direction)

/datum/shuttle/autodock/ferry/emergency/perform_shuttle_move()
	if (current_location() == landmark_station())	//leaving the station
		SSemergency_shuttle.departed = TRUE
		var/estimated_time = round(SSemergency_shuttle.estimate_arrival_time()/60,1)

		if (SSemergency_shuttle.evac)
			GLOB.priority_announcement.Announce(replacetext(replacetext(using_map.emergency_shuttle_leaving_dock, "%dock_name%", "[using_map.dock_name]"),  "%ETA%", "[estimated_time] minute\s"))
		else
			GLOB.priority_announcement.Announce(replacetext(replacetext(using_map.shuttle_leaving_dock, "%dock_name%", "[using_map.dock_name]"),  "%ETA%", "[estimated_time] minute\s"), new_sound = ANNOUNCER_MSG_SHUTTLE_ENDROUND_RETURNING)
	..()

/datum/shuttle/autodock/ferry/emergency/can_launch(user /*: /obj/machinery/computer/shuttle_control/emergency */)
	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))
		var/obj/machinery/computer/shuttle_control/emergency/C = user
		if (!C.has_authorization())
			return 0
	return ..()

/datum/shuttle/autodock/ferry/emergency/can_force(user /*: /obj/machinery/computer/shuttle_control/emergency */)
	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))
		var/obj/machinery/computer/shuttle_control/emergency/C = user

		//Initiating or cancelling a launch ALWAYS requires authorization, but if we are already set to launch anyways than forcing does not.
		//This is so that people can force launch if the docking controller cannot safely undock without needing X heads to swipe.
		if (!(process_state == WAIT_LAUNCH || C.has_authorization()))
			return 0
	return ..()

/datum/shuttle/autodock/ferry/emergency/can_cancel(user /*: /obj/machinery/computer/shuttle_control/emergency */)
	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))
		var/obj/machinery/computer/shuttle_control/emergency/C = user
		if (!C.has_authorization())
			return 0
	return ..()

/datum/shuttle/autodock/ferry/emergency/launch(user /*: /datum/system/emergency_shuttle */, mob/actor)
	if (!can_launch(user)) return

	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))	//if we were given a command by an emergency shuttle console
		if (SSemergency_shuttle.autopilot)
			SSemergency_shuttle.set_autopilot(FALSE)
			to_chat(world, span_boldnotice("Alert: The shuttle autopilot has been overridden. Launch sequence initiated!"))

	if(actor)
		log_admin("[key_name(actor)] has overridden the departure shuttle's autopilot and activated the launch sequence.")
		message_admins("[key_name_admin(actor)] has overridden the departure shuttle's autopilot and activated the launch sequence.")

	..(user, actor)

/datum/shuttle/autodock/ferry/emergency/force_launch(user /*: /client|/obj/machinery/computer/shuttle_control|/obj/machinery/computer/supplycomp */, mob/actor)
	if (!can_force(user)) return

	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))	//if we were given a command by an emergency shuttle console
		if (SSemergency_shuttle.autopilot)
			SSemergency_shuttle.set_autopilot(FALSE)
			to_chat(world, span_boldnotice("Alert: The shuttle autopilot has been overridden. Bluespace drive engaged!"))

	if(actor)
		log_admin("[key_name(actor)] has overridden the departure shuttle's autopilot and forced immediate launch.")
		message_admins("[key_name_admin(actor)] has overridden the departure shuttle's autopilot and forced immediate launch.")

	..(user, actor)

/datum/shuttle/autodock/ferry/emergency/cancel_launch(user /*: /datum/system/emergency_shuttle|/obj/machinery/computer/shuttle_control|/obj/machinery/computer/supplycomp */, mob/actor)
	if (!can_cancel(user)) return

	if (istype(user, /obj/machinery/computer/shuttle_control/emergency))	//if we were given a command by an emergency shuttle console
		if (SSemergency_shuttle.autopilot)
			SSemergency_shuttle.set_autopilot(FALSE)
			to_chat(world, span_boldnotice("Alert: The shuttle autopilot has been overridden. Launch sequence aborted!"))

	if(actor)
		log_admin("[key_name(actor)] has overridden the departure shuttle's autopilot and cancelled the launch sequence.")
		message_admins("[key_name_admin(actor)] has overridden the departure shuttle's autopilot and cancelled the launch sequence.")

	..(user, actor)

/datum/shuttle/autodock/ferry/emergency/escape
	name = "Escape"
	location = FERRY_LOCATION_OFFSITE
	shuttle_area = list(/area/shuttle/escape)
	warmup_time = 10
	landmark_offsite_tag = "escape_cc"
	landmark_station_tag = "escape_station"
	landmark_transition_tag = "escape_transit"
	move_time = SHUTTLE_TRANSIT_DURATION_RETURN
	move_direction = SOUTH
	docking_controller_tag = "escape_shuttle"

/obj/machinery/computer/shuttle_control/emergency
	shuttle_tag = "Escape"
	var/debug = 0 as num
	var/req_authorizations = 2 as num
	var/list/authorized = list() /* ALLOW(instance_list): d: per-console authorisation state; one emergency console */ //: list(text = text)

/obj/machinery/computer/shuttle_control/emergency/proc/has_authorization() as num
	return (authorized.len >= req_authorizations || emagged())

/obj/machinery/computer/shuttle_control/emergency/proc/reset_authorization() as null
	//No need to reset emagged status. If they really want to go back to the station they can.
	authorized = initial(authorized)

//returns 1 if the ID was accepted and a new authorization was added, 0 otherwise
/obj/machinery/computer/shuttle_control/emergency/proc/read_authorization(obj/item/ident, mob/user) as num
	if (!ident || !istype(ident))
		return 0
	if (authorized.len >= req_authorizations)
		return 0	//don't need any more

	var/list/access
	var/auth_name
	var/dna_hash

	var/obj/item/card/id/ID = ident.GetID()

	if(!ID)
		return

	access = ID.GetAccess()
	auth_name = "[ID.registered_name] ([ID.assignment])"
	dna_hash = ID.dna_hash

	if (!access || !istype(access))
		return 0	//not an ID

	if (dna_hash in authorized)
		src.visible_message("\The [src] buzzes. That ID has already been scanned.")
		play_sfx(src, SFX_MACHINES_BUZZ_SIGH)
		return 0

	if (!(ACCESS_HEADS in access))
		src.visible_message("\The [src] buzzes, rejecting [ident].")
		play_sfx(src, SFX_MACHINES_DENIEDBEEP)
		return 0

	src.visible_message("\The [src] beeps as it scans [ident].")
	play_sfx(src, SFX_MACHINES_TWOBEEP, vary = FALSE)
	authorized[dna_hash] = auth_name
	if (req_authorizations - authorized.len)
		to_chat(world, span_boldnotice("Alert: [req_authorizations - authorized.len] authorization\s needed to override the shuttle autopilot.")) //TODO- Belsima, make this an announcement instead of magic.

	if(user)
		log_admin("[key_name(user)] has inserted [ID] into the shuttle control computer - [req_authorizations - authorized.len] authorisation\s needed")
		message_admins("[key_name_admin(user)] has inserted [ID] into the shuttle control computer - [req_authorizations - authorized.len] authorisation\s needed")

	return 1

/obj/machinery/computer/shuttle_control/emergency/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	if (!emagged())
		to_chat(user, span_notice("You short out \the [src]'s authorization protocols."))
		set_emagged(1)
		return 1

CAPABILITIES(/obj/machinery/computer/shuttle_control/emergency)
	op("scan_id", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Scan ID"), then(PROC_REF(interaction_scan_id)))

/obj/machinery/computer/shuttle_control/emergency/proc/interaction_scan_id(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	read_authorization(W, user)
	return OP_DECLINE

/// Accessor for the radio_connection var.
/datum/shuttle/autodock/ferry/emergency/proc/radio_connection() as /datum/radio_frequency
	return radio_connection

CAPABILITIES(/datum/shuttle/autodock/ferry/emergency)
	ref_one(nameof(radio_connection))
