/////////////////////////////////////////////
//Time Clock Terminal////////////////////////
/////////////////////////////////////////////

//
// Timeclock terminal machine itself
//
/obj/machinery/computer/timeclock
	name = "timeclock terminal"
	icon = 'icons/obj/machines/timeclock_vr.dmi'
	icon_state = "timeclock"
	icon_keyboard = null
	light_power_on = 0.5
	layer = ABOVE_WINDOW_LAYER
	density = FALSE
	flags = WALL_ITEM
	var/channel = "Common" as text //Radio channel to announce on

	var/obj/item/card/id/card // Inserted Id card
	var/obj/item/radio/intercom/announce	// Integreated announcer


/obj/machinery/computer/timeclock/draw(datum/look/look)
	..()
	if(!operable())
		look.state("[initial(icon_state)]_off")
	else if(card)
		look.state("[initial(icon_state)]_card")
	else
		look.state("[initial(icon_state)]")

/obj/machinery/computer/timeclock/power_change()
	. = ..()
	if(power_lost())
		set_glow(src, GLOW(0, null, null))
	else
		set_glow(src, GLOW(light_range_on, light_power_on, null))

/obj/machinery/computer/timeclock/proc/interaction_insert_id(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/card/id/I = A.held
	if(!card && move_into(src, nameof(src.card), I, user))
		play_sfx(src, SFX_EFFECTS_INSERT_ID_CARD) // Timeclock beepboop. TODO: Make clocks delay reading the card for ~3 seconds to line up with quiet boops
		SStgui.update_uis(src)
	else if(card)
		to_chat(user, span_warning("There is already ID card inside."))
	return TRUE

CAPABILITIES(/obj/machinery/computer/timeclock)
	configure(machine_usage(interface_sound = TRAIT_NONE))
	configure(light_glow(color = "#0099ff"))
	interface("TimeClock")
	ui_shape(department_hours = map_of(schema_text(), num()), user_name = schema_text(), card = nullable(schema_text()), assignment = nullable(schema_text()), card_cooldown = num(), job_datum = nullable(row(title = schema_text(), departments = schema_text(), selection_color = schema_text(), economic_modifier = num(), timeoff_factor = num(), pto_department = schema_text())), allow_change_job = bool(), job_choices = nullable(map_of(schema_text(), list_of(schema_text()))))
	op("id", ui_act("id"), then(PROC_REF(ui_act_id)))
	op("switch-to-onduty-rank", ui_act("switch-to-onduty-rank", arg("assignment", schema_text(4096)), arg("rank", schema_text(4096))), then(PROC_REF(ui_act_switch_to_onduty_rank)))
	op("switch-to-offduty", ui_act("switch-to-offduty"), then(PROC_REF(ui_act_switch_to_offduty)))
	extend(TAG_UI, then(PROC_REF(ui_touched), early = TRUE))
	op("insert_id", item(/obj/item/card/id), priority(OP_PRIORITY_DEFAULT - 1), label("Insert ID"), then(PROC_REF(interaction_insert_id)))
	owns_one(nameof(card), on_destroy = ON_DESTROY_SPILL)
	owns_one(nameof(announce), starts = /obj/item/radio/intercom, on_destroy = ON_DESTROY_CONTAINED)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/timeclock)))

/obj/machinery/computer/timeclock/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	// Okay, data for showing the user's OWN PTO stuff
	data["department_hours"] = user.client ? SANITIZE_LIST(user.client.department_hours) : list()
	data["user_name"] = "[user]"

	// Data about the card that we put into it.
	data["card"] = null
	data["assignment"] = null
	data["job_datum"] = null
	data["allow_change_job"] = FALSE
	data["job_choices"] = null
	data["card_cooldown"] = 0
	if(card)
		data["card"] = "[card]"
		data["assignment"] = card.assignment
		data["card_cooldown"] = getCooldown()
		var/datum/job/job = SSjob.get_job(card.rank)
		if(job)
			data["job_datum"] = list(
				"title" = job.title,
				"departments" = english_list(job.departments),
				"selection_color" = job.selection_color,
				"economic_modifier" = job.economic_modifier,
				"timeoff_factor" = job.timeoff_factor,
				"pto_department" = job.pto_type
			)
		if(CONFIG_GET(flag/time_off) && CONFIG_GET(flag/pto_job_change))
			data["allow_change_job"] = TRUE
			if(job && job.timeoff_factor < 0) // Currently are Off Duty, so gotta lookup what on-duty jobs are open
				data["job_choices"] = getOpenOnDutyJobs(user, job.pto_type)

	return data

/// Every button leaves the presser's fingerprints (the old window guard's side effect).
/obj/machinery/computer/timeclock/proc/ui_touched(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_OK

/obj/machinery/computer/timeclock/proc/ui_act_id(datum/act/op/A) as num
	if(card)
		A.actor.put_in_hands(card)
		rel_take(src, nameof(card))
		play_sfx(src, SFX_EFFECTS_REMOVE_ID_CARD) // Timeclock beepboop. TODO: Make clocks delay reading the card for ~3 seconds to line up with quiet boops
	else
		var/obj/item/I = A.actor.get_active_hand()
		if (istype(I, /obj/item/card/id) && move_into(src, nameof(src.card), I, A.actor))
			play_sfx(src, SFX_EFFECTS_INSERT_ID_CARD) // Timeclock beepboop. TODO: Make clocks delay reading the card for ~3 seconds to line up with quiet boops
	return TRUE

/obj/machinery/computer/timeclock/proc/ui_act_switch_to_onduty_rank(datum/act/op/A, assignment as text, rank as text) as num
	if(checkFace(A.actor))
		if(checkCardCooldown(A.actor))
			makeOnDuty(rank, assignment, A.actor)
			A.actor.put_in_hands(card)
			rel_take(src, nameof(card))
			play_sfx(src, SFX_EFFECTS_REMOVE_ID_CARD) // Timeclock beepboop. TODO: Make clocks delay reading the card for ~3 seconds to line up with quiet boops
	return TRUE

/obj/machinery/computer/timeclock/proc/ui_act_switch_to_offduty(datum/act/op/A) as num
	if(checkFace(A.actor))
		if(checkCardCooldown(A.actor))
			makeOffDuty(A.actor)
			A.actor.put_in_hands(card)
			rel_take(src, nameof(card))
			play_sfx(src, SFX_EFFECTS_REMOVE_ID_CARD) // Timeclock beepboop. TODO: Make clocks delay reading the card for ~3 seconds to line up with quiet boops
	return TRUE

/obj/machinery/computer/timeclock/proc/getOpenOnDutyJobs(mob/user, department as text) as /list /*returns: list(text = list(text))*/
	var/list/available_jobs = list()
	for(var/datum/job/job in SSjob.occupation_snapshot())
		if(isOpenOnDutyJob(user, department, job))
			available_jobs[job.title] = list(job.title)
			if(job.alt_titles)
				for(var/alt_job in job.alt_titles)
					if(alt_job != job.title)
						available_jobs[job.title] += alt_job
	return available_jobs

/obj/machinery/computer/timeclock/proc/isOpenOnDutyJob(mob/user, department as text, datum/job/job) as num
	return job \
		&& job.is_position_available() \
		&& !job.whitelist_only \
		&& !jobban_isbanned(user,job.title) \
		&& job.player_old_enough(user.client) \
		&& job.player_has_enough_playtime(user.client) \
		&& job.pto_type == department \
		&& !job.disallow_jobhop \
		&& job.timeoff_factor > 0

/obj/machinery/computer/timeclock/proc/makeOnDuty(newrank as text, newassignment as text, mob/user) as null
	var/datum/job/oldjob = SSjob.get_job(card.rank)
	var/datum/job/newjob = SSjob.get_job(newrank)
	if(!oldjob || !isOpenOnDutyJob(user, oldjob.pto_type, newjob))
		return
	if(newassignment != newjob.title && !(newassignment in newjob.alt_titles))
		return
	if(newjob.camp_protection && round_duration_in_ds < CONFIG_GET(number/job_camp_time_limit))
		if(SSjob.has_restricted_keys())
			if(SSjob.is_restricted_key(newjob.title, user.client.ckey))
				to_chat(user,span_danger("[newjob.title] is not presently selectable because you played as it last round. It will become available to you in [round((CONFIG_GET(number/job_camp_time_limit) - round_duration_in_ds) / 600)] minutes, if slots remain open."), type = MESSAGE_TYPE_WARNING)
				return

	if(newjob)
		newjob.register_shift_key(user.client.ckey)
		card.access = newjob.get_access()
		card.rank = newjob.title
		card.assignment = newassignment
		card.name = text("[card.registered_name]'s ID Card ([card.assignment])")
		GLOB.data_core.manifest_modify(card.registered_name, card.assignment, card.rank)
		STAMP(card, last_job_switch, CLOCK_WORLD)
		newjob.set_current_positions(newjob.current_positions + 1)
		var/mob/living/carbon/human/H = user
		H.mind.set_assigned_role(card.rank)
		H.mind.role_alt_title = card.assignment
		announce.autosay("[card.registered_name] has moved On-Duty as [card.assignment].", "Employee Oversight", channel, zlevels = using_map.get_map_levels(get_z(src)))
	return

/obj/machinery/computer/timeclock/proc/makeOffDuty(mob/user) as null
	var/datum/job/foundjob = SSjob.get_job(card.rank)
	if(!foundjob)
		return
	var/new_dept = foundjob.pto_type || PTO_CIVILIAN
	var/datum/job/ptojob = null
	for(var/datum/job/job in SSjob.occupation_snapshot())
		if(job.pto_type == new_dept && job.timeoff_factor < 0)
			ptojob = job
			break
	if(ptojob)
		var/oldtitle = card.assignment
		card.access = ptojob.get_access()
		card.rank = ptojob.title
		card.assignment = ptojob.title
		card.name = text("[card.registered_name]'s ID Card ([card.assignment])")
		GLOB.data_core.manifest_modify(card.registered_name, card.assignment, card.rank)
		STAMP(card, last_job_switch, CLOCK_WORLD)
		var/mob/living/carbon/human/H = user
		H.mind.set_assigned_role(ptojob.title)
		H.mind.role_alt_title = ptojob.title
		foundjob.set_current_positions(foundjob.current_positions - 1)
		announce.autosay("[card.registered_name], [oldtitle], has moved Off-Duty.", "Employee Oversight", channel, zlevels = using_map.get_map_levels(get_z(src)))
	return

/obj/machinery/computer/timeclock/proc/checkCardCooldown(mob/user) as num
	if(!card)
		return FALSE
	var/time_left = getCooldown()
	if(time_left > 0)
		to_chat(user, "You need to wait another [round((time_left/10)/60, 1)] minute\s before you can switch.")
		return FALSE
	return TRUE

/obj/machinery/computer/timeclock/proc/getCooldown() as num
	return 1 MINUTES - ELAPSED(card, last_job_switch, CLOCK_WORLD) // 10 minute wait down to 1 minute.

/obj/machinery/computer/timeclock/proc/checkFace(mob/user) as num
	var/turf/location = get_turf(src) // Needed for admin logs.
	if(!card)
		to_chat(user, span_notice("No ID is inserted."))
		return FALSE
	else
		message_admins("[key_name_admin(user)] has modified '[card.registered_name]' 's ID with a timeclock terminal. [ADMIN_JMP(location)]") // Logging
		log_game("[key_name_admin(user)] has modified '[card.registered_name]' 's ID with a timeclock terminal.") // Logging
		return TRUE

/obj/item/card/id
	var/last_job_switch = 0 as num

	///Var for attack_self chain
	var/special_handling = FALSE as num

	///Var for event IDs
	var/can_configure = FALSE as num
	var/configured = FALSE as num

/obj/item/card/id/proc/stamp_job_switch() as null
	STAMP(src, last_job_switch, CLOCK_WORLD)

//
// Frame type for construction
//
/datum/frame/frame_types/timeclock_terminal
	name = "Timeclock Terminal"
	frame_class = FRAME_CLASS_DISPLAY
	frame_size = 2
	frame_style = FRAME_STYLE_WALL
	x_offset = 30
	y_offset = 30
	icon_override = 'icons/obj/machines/timeclock_vr.dmi'

/datum/frame/frame_types/timeclock_terminal/get_icon_state(state as num)
	return "timeclock_b[state]"

//
// Easy mapping
//
/obj/machinery/computer/timeclock/premade/north
	dir = 2
	pixel_y = 26

/obj/machinery/computer/timeclock/premade/south
	dir = 1
	pixel_y = -26

/obj/machinery/computer/timeclock/premade/east
	dir = 8
	pixel_x = 26

/obj/machinery/computer/timeclock/premade/west
	dir = 4
	pixel_x = -26
