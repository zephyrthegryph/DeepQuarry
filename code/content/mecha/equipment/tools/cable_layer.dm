/obj/item/mecha_parts/mecha_equipment/tool/cable_layer
	name = "Cable Layer"
	icon_state = "mecha_wire"
	var/turf/old_turf
	var/obj/structure/cable/last_piece
	var/obj/item/stack/cable_coil/cable
	var/max_cable = 1000 as num
	/// Lengths on the reel: a tracked mirror of the cable stack's amount (a requirement cannot read the stack), kept by sync_cable_length().
	var/cable_length = 0 as num
	required_type = list(/obj/mecha/working)

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/MoveAction()
	layCable()

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/action(obj/item/stack/cable_coil/target)
	if(!action_checks(target))
		return
	var/result = load_cable(target)
	var/message
	if(isnull(result))
		message = span_red("Unable to load [target] - no cable found.")
	else if(!result)
		message = "Reel is full."
	else
		message = "[result] meters of cable successfully loaded."
		update_equip_info()
	occupant_message(message)
	return


MSG_DEF_SELF(mecha_cable/no_cable, "There's no more cable on the reel.")

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/tool/cable_layer)
	setup(PROC_REF(sync_cable_length))
	ref_one(nameof(last_piece))
	op("cut", ai(), needs(req(PROC_REF(reel_has_cable))), asks(/datum/prompt/number/mecha_cable_cut, fields = list("default" = computed(PROC_REF(cable_cut_default)), "subject" = computed(PROC_REF(cable_cut_subject))), step = "length"), then(PROC_REF(cut_cable)))
	owns_one(nameof(cable), starts = PROC_REF(make_cable), on_destroy = ON_DESTROY_CONTAINED)

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/toggle_layer() as null
	set_ready_state(!equip_ready)
	occupant_message("[src] [equip_ready?"dea":"a"]ctivated.")
	src.mecha_log_message("[equip_ready?"Dea":"A"]ctivated.")

/// Requirement: there is cable on the reel to cut.
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/reel_has_cable(datum/act/op/A) /*returns: path*/
	return (cable_length > 0) ? null : MSG(mecha_cable/no_cable)

/// Brings the tracked cable_length in line with the stack on the reel (call after any change to it).
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/sync_cable_length() as null
	set_cable_length(cable ? cable.get_amount() : 0)

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/cable_cut_default(datum/act/op/A) as num
	return cable ? min(cable.get_amount(), 30) : 0

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/cable_cut_subject(datum/act/op/A) as /obj/mecha
	return chassis

/// The pilot's answer: that much cable comes off the reel.
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/cut_cable(datum/act/op/A) as null
	if(!cable || !cable.get_amount())
		return
	var/m = min(A.step_value("length"), cable.get_amount())
	if(m)
		use_cable(m)
		new /obj/item/stack/cable_coil(get_turf(chassis), m)

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/equip_info_lines()
	return list("Cable: [cable ? cable.get_amount() : 0] m")

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/equip_controls()
	if(!cable || !cable.get_amount())
		return list()
	return list(list("key" = "toggle", "label" = "[!equip_ready ? "Deactivate" : "Activate"]"), list("key" = "cut", "label" = "Cut"))

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/equip_press(mob/user, control as text, value as num|text)
	switch(control)
		if("toggle")
			toggle_layer()
			return TRUE
		if("cut")
			perform_op(user, src, "cut", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
			return TRUE
	return FALSE

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/load_cable(obj/item/stack/cable_coil/CC) as num
	if(istype(CC) && CC.get_amount())
		var/cur_amount = cable? cable.get_amount() : 0
		var/to_load = max(max_cable - cur_amount,0)
		if(to_load)
			to_load = min(CC.get_amount(), to_load)
			if(!cable)
				rel_set(src, nameof(cable), new /obj/item/stack/cable_coil(src, to_load))
			else
				cable.add(to_load)
			CC.use(to_load)
			sync_cable_length()
			return to_load
		else
			return 0
	return

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/use_cable(amount as num) as num
	if(!cable || cable.get_amount() < 1)
		set_ready_state(TRUE)
		occupant_message("Cable depleted, [src] deactivated.")
		src.mecha_log_message("Cable depleted, [src] deactivated.")
		return
	if(cable.get_amount() < amount)
		occupant_message("No enough cable to finish the task.")
		return
	cable.use(amount)
	sync_cable_length()
	update_equip_info()
	return 1

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/reset() as null
	rel_clear(src, nameof(last_piece))

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/dismantleFloor(turf/new_turf) as num
	new_turf = get_turf(chassis)
	if(istype(new_turf, /turf/simulated/floor))
		var/turf/simulated/floor/T = new_turf
		if(!T.is_plating())
			T.make_plating(!(T.broken || T.burnt))
	return new_turf.is_plating()

/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/layCable(turf/new_turf) as num
	new_turf = get_turf(chassis)
	if(equip_ready || !istype(new_turf, /turf/simulated/floor) || !dismantleFloor(new_turf))
		return reset()
	var/fdirn = turn(chassis.dir,180)
	for(var/obj/structure/cable/LC in turf_contents_of_type(new_turf, /obj/structure/cable))		// check to make sure there's not a cable there already
		if(LC.d1 == fdirn || LC.d2 == fdirn)
			return reset()
	if(!use_cable(1))
		return reset()
	var/obj/structure/cable/NC = new(new_turf)
	NC.cableColor("red")
	NC.set_d1(0)
	NC.set_d2(fdirn)

	if(last_piece() && last_piece().d2 != chassis.dir)
		last_piece().set_d1(min(last_piece().d2, chassis.dir))
		last_piece().set_d2(max(last_piece().d2, chassis.dir))
		last_piece().power_register()
	NC.power_register()
	rel_set(src, nameof(last_piece), NC)
	return 1


/// old turf
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/old_turf() as /turf
	return old_turf

/// last piece
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/last_piece() as /obj/structure/cable
	return last_piece

/datum/prompt/number/mecha_cable_cut
	title = "Cut cable"
	question = "Please specify the length of cable to cut"
	ask_flags = ASK_INSIDE
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/number/mecha_cable_cut/present(mob/user)
	var/datum/tgui_input_number/prompt/box = new(user, question, title, default || 0, INFINITY, 0, timeout, TRUE, GLOB.tgui_always_state)
	rel_set(box, nameof(box.prompt), src)
	box.tgui_interact(user)
	return box

/datum/prompt/number/mecha_cable_cut/recheck_extra()
	var/mob/pilot = answerer
	if(!istype(pilot) || QDELETED(pilot))
		return "gone"
	if(subject && QDELETED(subject))
		return "gone"
	return null

/// The starting coil (owns(starts =)): empty until loaded.
/obj/item/mecha_parts/mecha_equipment/tool/cable_layer/proc/make_cable(current /*: /datum|path|null */) as /obj/item/stack/cable_coil
	return new /obj/item/stack/cable_coil(src, 0)
