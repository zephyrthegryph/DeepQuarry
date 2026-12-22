/obj/machinery/suspension_gen
	name = "suspension field generator"
	desc = "It has stubby bolts up against it's treads for stabilising. Used to hold anomalies stable in place."
	icon = 'icons/obj/xenoarchaeology.dmi'
	icon_state = "suspension"
	density = 1
	req_access = list(ACCESS_RESEARCH)
	var/obj/item/cell/cell
	var/tmp/obj/item/card/id/auth_card
	locked = 1
	var/power_use = 15 as num

/// The field it projects while active (activate() .. deactivate()).
/obj/machinery/suspension_gen/var/obj/effect/suspension_field/suspension_field

MSG_DEF_SELF(suspension_gen/unsecured, "you are unable to activate it until it is properly secured on the ground")

CAPABILITIES(/obj/machinery/suspension_gen)
	configure(machine_rules(maintenance_flags = MACHINE_MAINT_PANEL))
	started_work(step = PROC_REF(work_step), starts = TRUE, when = nameof(suspension_field), wakes_on = list(nameof(suspension_field)))
	owns_one(nameof(suspension_field), /obj/effect/suspension_field)
	ref_one(nameof(auth_card), /obj/item/card/id)
	interface("XenoarchSuspension")
	ui_shape(cell = bool(), suspension_field = bool(), cellCharge = num(), cellMaxCharge = num(), locked = bool())
	without("ui_open")
	op("toggle_field", ui_act("toggle_field"), needs(any_of(req_full(nameof(suspension_field), because = MSG(suspension_gen/unsecured)), req_is(nameof(anchored), TRUE, because = MSG(suspension_gen/unsecured)))), then(PROC_REF(ui_act_toggle_field)))
	op("lock", ui_act("lock"), then(PROC_REF(ui_act_lock)))
	op("use_wrench", tool(TOOL_WRENCH), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(wrench_used)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("insert_cell", item(/obj/item/cell), priority(OP_PRIORITY_DEFAULT - 1), label("Insert power cell"), then(PROC_REF(interaction_insert_cell)))
	op("swipe_card", item(/obj/item/card), priority(OP_PRIORITY_DEFAULT - 1), label("Swipe card"), then(PROC_REF(interaction_swipe_card)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), ungated(), label("Use"), then(PROC_REF(interaction_use)))
	rotatable()
	emag(then(PROC_REF(on_emag)), repeatable = TRUE, powered = FALSE)
	owns_one(nameof(cell), starts = /obj/item/cell/high, on_destroy = ON_DESTROY_CONTAINED)

/// Holds its field (draining its cell); runs while it has one (declared).
/obj/machinery/suspension_gen/proc/work_step(datum/act/timer/A) as null
	if(suspension_field)
		cell.set_charge(cell.charge - power_use)

		var/turf/T = get_turf(suspension_field)
		for(var/mob/living/M in turf_contents_of_type(T, /mob/living))
			M.status_at_least(STAT_WEAKENED, 3)
			cell.set_charge(cell.charge - power_use)
			if(prob(5))
				to_chat(M, span_warning("[pick("You feel tingly","You feel like floating","It is hard to speak","You can barely move")]."))

		for(var/obj/item/I in turf_contents_of_type(T, /obj/item))
			if(!contents_count(suspension_field))
				suspension_field.icon_state = "energynet"
				suspension_field.holds_things = TRUE
			I.forceMove(suspension_field)

		if(cell.charge <= 0)
			deactivate()

/obj/machinery/suspension_gen/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!panel_open)
		tgui_interact(user)
	else if(cell)
		cell.forceMove(loc)
		cell.add_fingerprint(user)

		set_icon_state("suspension")
		rel_take(src, nameof(cell))
		to_chat(user, span_info("You remove the power cell"))
	return TRUE

/obj/machinery/suspension_gen/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["cell"] = cell ? TRUE : FALSE
	data["suspension_field"] = suspension_field ? TRUE : FALSE
	var/list/merged_1 /*: list(text = num) */ = ui_data_obj_machinery_suspension_gen(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/machinery/suspension_gen's window data.
/obj/machinery/suspension_gen/proc/ui_data_obj_machinery_suspension_gen(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = num)*/
	var/list/data /*: list(text = num) */ = list()

	data["cellCharge"] = cell ? cell.charge : 0
	data["cellMaxCharge"] = cell ? cell.maxcharge : 0

	data["locked"] = locked ? TRUE : FALSE

	return data

/obj/machinery/suspension_gen/proc/ui_act_toggle_field(datum/act/op/A) as num
	if(locked)
		return
	if(!suspension_field)
		if(cell && cell.charge > 0 && anchored)
			activate()
	else
		deactivate()
	return TRUE

/obj/machinery/suspension_gen/proc/ui_act_lock(datum/act/op/A) as num
	var/mob/user = A.actor
	if(allowed(user))
		set_locked(!locked)
		return TRUE

/obj/machinery/suspension_gen/proc/screwdriver_used(datum/act/op/A) as num
	if(locked || suspension_field)
		return OP_OK
	return OP_DECLINE

/obj/machinery/suspension_gen/proc/wrench_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(suspension_field)
		return OP_OK
	set_anchored(!anchored)
	playsound(src, sounds_of(tool).use, 50, TRUE)
	to_chat(user, span_info("You wrench the stabilising bolts [anchored ? "into place" : "loose"]."))
	if(anchored)
		desc = "Its tracks are held firmly in place with securing bolts."
		set_icon_state("suspension_wrenched")
	else
		desc = "It has stubby bolts aligned along its tracks for stabilising."
		set_icon_state("suspension")
	play_sfx(loc, SFX_ITEMS_RATCHET, 0.8, vary = FALSE)
	return OP_OK

/obj/machinery/suspension_gen/proc/interaction_insert_cell(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(panel_open)
		if(cell)
			to_chat(user, span_warning("There is a power cell already installed."))
		else
			if(!move_into(src, nameof(src.cell), W, user))
				return TRUE
			to_chat(user, span_info("You insert the power cell."))
			set_icon_state("suspension")
	return TRUE

/obj/machinery/suspension_gen/proc/interaction_swipe_card(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/card/I = A.held
	if(!auth_card())
		if(attempt_unlock(I, user))
			to_chat(user, span_info("You swipe [I], the console flashes \'<i>Access granted.</i>\'"))
		else
			to_chat(user, span_warning("You swipe [I], console flashes \'<i>Access denied.</i>\'"))
	else
		to_chat(user, span_warning("Remove [auth_card()] first."))
	return TRUE

/obj/machinery/suspension_gen/proc/attempt_unlock(obj/item/card/C, mob/user) as num
	if(!panel_open)
		if(istype(C, /obj/item/card/emag))
			C.resolve_attackby(src, user)
		else if(istype(C, /obj/item/card/id) && check_access(C))
			set_locked(0)
		if(!locked)
			return 1

/obj/machinery/suspension_gen/proc/on_emag(datum/act/op/A) as num
	if(cell && cell.charge > 0 && locked)
		set_locked(0)
		return OP_OK
	return OP_DECLINE

//checks for whether the machine can be activated or not should already have occurred by this point
/obj/machinery/suspension_gen/proc/activate() as null
	var/turf/T = get_turf(get_step(src,dir))
	var/collected = 0

	for(var/mob/living/M in turf_contents_of_type(T, /mob/living))
		M.status_at_least(STAT_WEAKENED, 5)
		act_message(M, null, MSG_SELF("You feel tingly and light, but it is difficult to move."), \
			MSG_OTHERS(span_blue("[icon2html(M,exterior_viewers(M))] %U% begins to float in the air!")))

	for(var/obj/effect/anomaly/anom in turf_contents_of_type(T, /obj/effect/anomaly))
		anom.immortal = TRUE
		anom.move_chance = 0
		if(!anom.stats)
			rel_set(anom, nameof(anom.stats), new /datum/anomaly_stats(anom))

	rel_set(src, nameof(suspension_field), new /obj/effect/suspension_field(T))
	visible_message(span_blue("[icon2html(src,exterior_viewers(src))] [src] activates with a low hum."))
	set_icon_state("suspension_on")
	play_sfx(loc, SFX_MACHINES_QUIET_BEEP)

	for(var/obj/item/I in turf_contents_of_type(T, /obj/item))
		I.forceMove(suspension_field)
		collected++

	if(collected)
		suspension_field.set_icon_state("energynet")
		suspension_field.holds_things = TRUE
		visible_message(span_blue("[icon2html(suspension_field,exterior_viewers(src))] [suspension_field] gently absconds [collected > 1 ? "something" : "several things"]."))
	else
		if(ismineralturf(T) || istype(T,/turf/simulated/wall))
			suspension_field.set_icon_state("shieldsparkles")
		else
			suspension_field.set_icon_state("shield2")

/obj/machinery/suspension_gen/proc/deactivate() as null
	//drop anything we picked up
	var/turf/T = get_turf(suspension_field)

	for(var/mob/living/M in turf_contents_of_type(T, /mob/living))
		to_chat(M, span_info("You no longer feel like floating."))
		M.status_at_least(STAT_WEAKENED, 3)

	for(var/obj/effect/anomaly/anom in turf_contents_of_type(T, /obj/effect/anomaly))
		if(anom.stats)
			var/datum/anomaly_stats/anom_stats = anom.stats
			if(istype(anom_stats.modifier, /datum/anomaly_modifiers/move))
				anom.move_chance = initial(anom.move_chance)
			continue
		else
			anom.move_chance = initial(anom.move_chance)

	visible_message(span_blue("[icon2html(src,exterior_viewers(src))] [src] deactivates with a gentle shudder."))
	rel_clear(src, nameof(suspension_field))
	set_icon_state("suspension_wrenched")
	play_sfx(loc, SFX_MACHINES_QUIET_BEEP)

// its field deactivates.
/obj/machinery/suspension_gen/on_destroy(force as num)
	deactivate()
	..()

/obj/machinery/suspension_gen/draw(datum/look/look)
	if(panel_open)
		look.overlay("suspension_panel")
	..()

/obj/effect/suspension_field
	name = "energy field"
	icon = 'icons/effects/effects.dmi'
	anchored = 1
	density = 1
	/// It has gathered something: the shield layer shows over its net.
	var/holds_things = FALSE as num

/obj/effect/suspension_field/draw(datum/look/look)
	..()
	look.overlay("shield2", when = holds_things)

CAPABILITIES(/obj/effect/suspension_field)
	owns_many(nameof(contents), on_destroy = ON_DESTROY_SPILL)



/// Accessor for the auth_card var.
/obj/machinery/suspension_gen/proc/auth_card() as /obj/item/card/id
	return auth_card
