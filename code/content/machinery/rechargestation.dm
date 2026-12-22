/obj/machinery/recharge_station
	name = "cyborg recharging station"
	desc = "A heavy duty rapid charging system, designed to quickly recharge cyborg power reserves."
	icon = 'icons/obj/objects.dmi'
	icon_state = "borgcharger0"
	density = TRUE
	anchored = TRUE
	flags = REMOTEVIEW_ON_ENTER
	use_power = USE_POWER_IDLE
	var/icon_update_tick = 0 as num	// Used to rebuild the overlay only once every 10 ticks
	var/charging = 0 as num

	var/charging_power as num|null			// W. Power rating used for charging the cyborg. 120 kW if un-upgraded
	var/restore_power_active as num|null	// W. Power drawn from APC when an occupant is charging. 40 kW if un-upgraded
	var/restore_power_passive as num|null	// W. Power drawn from APC when idle. 7 kW if un-upgraded
	var/weld_rate = 0 as num			// How much brute damage is repaired per tick
	var/wire_rate = 0 as num			// How much burn damage is repaired per tick

	var/weld_power_use = 2300 as num	// power used per point of brute damage repaired. 2.3 kW ~ about the same power usage of a handheld arc welder
	var/wire_power_use = 500 as num	// power used per point of burn damage repaired.

/// The internal buffer cell (the station steps only while it has one).
/obj/machinery/recharge_station/var/obj/item/cell/cell

/// Not BROKEN (an unpowered station still runs off its cell, so operable() is too strict).
/obj/machinery/recharge_station/proc/unbroken() as num
	return !broken_now()

/obj/machinery/recharge_station/proc/bind_buffer_cell() as null
	rel_set(src, nameof(cell), default_use_hicell()) // component_parts owns the cell; this is a view onto it
	refresh_gauge()

/// Sealed occupant slot (C8a, containment.md §10).
/datum/relation_definition/slot/occupant/recharge_station
	holder = /obj/machinery/recharge_station
	slot_id = OCCUPANT_SLOT_RECHARGE_STATION
	name = "recharge station"
	// The slot IS the occupant: read it with SLOT_ITEM(holder, slot_id).

/obj/machinery/recharge_station/proc/has_cell_power() as num
	return cell && cell.percent() > 0

/obj/machinery/recharge_station/proc/work_step(datum/act/timer/A) as num
	var/mob/occupant = src?.slot_item(OCCUPANT_SLOT_RECHARGE_STATION)
	if((power_lost()) && !has_cell_power()) // No power and cell is dead.
		if(icon_update_tick)
			icon_update_tick = 0 //just rebuild the overlay once more only
			refresh_gauge()
		return PROCESS_KILL

	// With no occupant and a full buffer there is no time-dependent work. Power
	// changes, part replacement, or somebody entering explicitly wake the station.
	if(!occupant && cell.fully_charged())
		return PROCESS_KILL

	//First, draw from the internal power cell to recharge/repair/etc the occupant
	if(occupant)
		process_occupant()

	//Then, if external power is available, recharge the internal cell
	var/recharge_amount = 0
	if(!power_lost())
		// Calculating amount of power to draw
		recharge_amount = (occupant ? restore_power_active : restore_power_passive) * CELLRATE

		recharge_amount = cell.give(recharge_amount)
		use_power(recharge_amount / CELLRATE)
	else
		// Since external power is offline, draw operating current from the internal cell
		cell.use(get_power_usage() * CELLRATE)

	if(icon_update_tick >= 10)
		icon_update_tick = 0
	else
		icon_update_tick++

	if((occupant || recharge_amount) && !icon_update_tick) // redraw the gauge once every 10 steps
		refresh_gauge()

//Processes the occupant, drawing from the internal power cell if needed.
/obj/machinery/recharge_station/proc/process_occupant() as null
	var/mob/occupant = src?.slot_item(OCCUPANT_SLOT_RECHARGE_STATION)
	if(isrobot(occupant))
		var/mob/living/silicon/robot/R = occupant
		var/overcharged = FALSE
		if(R.cell.maxcharge < R.cell.charge)
			overcharged = TRUE
		if(R.module && !overcharged)
			R.module.respawn_consumable(R, charging_power * CELLRATE / 250) //consumables are magical, apparently
		if(R.cell && !R.cell.fully_charged() && !overcharged)
			var/diff = min(R.cell.maxcharge - R.cell.charge, charging_power * CELLRATE) // Capped by charging_power / tick
			var/charge_used = cell.use(diff)
			R.add_power(ROBOT_CELL_JOULES(charge_used), src)

		//Lastly, attempt to repair the cyborg if enabled
		var/list/demand /*: list(text = null|text) */ = R.treatment_demand(/datum/diagnostic_profile/robot_analyzer)
		if(weld_rate && demand?[TREAT_PLATING_REPAIR] && cell.checked_use(weld_power_use * weld_rate * CELLRATE))
			R.mend(TREAT_PLATING_REPAIR, weld_rate)
		if(wire_rate && demand?[TREAT_WIRING_REPAIR] && cell.checked_use(wire_power_use * wire_rate * CELLRATE))
			R.mend(TREAT_WIRING_REPAIR, wire_rate)

	else if(ispAI(occupant))
		var/mob/living/silicon/pai/P = occupant

		if(nutrition_of(P) < 400)
			P.set_nutrition(min(nutrition_of(P)+10, 400))
			cell.use(7000/450*10)

	else if(ishuman(occupant))
		var/mob/living/carbon/human/H = occupant

		if(HAS_SYNTHETIC_BIOLOGY(H))
			// Run diagnostics: clears processor / system faults on synthetic parts.
			if(H.is_injured())
				H.mend(TREAT_SYSTEM_RESTORE, rand(1,3))

			// Also recharge their internal battery.
			if(HAS_SYNTHETIC_BIOLOGY(H) && nutrition_of(H) < 500)
				H.set_nutrition(min(nutrition_of(H)+(10*(1-min(H.species.synthetic_food_coeff, 0.9))), 500))
				cell.use(7000/450*10)

			// And clear up radiation
			if(H.radiation > 0 || H.accumulated_rads() > 0)
				H.purge_radiation(25)

		if(H.wearing_rig()) // stepping into a borg charger to charge your rig and fix your shit
			var/obj/item/rig/wornrig = H.get_rig()
			if(wornrig) // just to make sure
				for(var/obj/item/rig_module/storedmod in wornrig.installed_modules)
					if(weld_rate && storedmod.damage && cell.checked_use(weld_power_use * weld_rate * CELLRATE))
						to_chat(H, span_notice("[storedmod] is repaired!"))
						storedmod.set_damage(0)
				if(wornrig.chest)
					var/obj/item/clothing/suit/space/rig/rigchest = wornrig.chest
					if(weld_rate && rigchest.damage && cell.checked_use(weld_power_use * weld_rate * CELLRATE))
						own_clear(rigchest, nameof(rigchest.breaches), OWN_DELETE)
						rigchest.calc_breach_damage()
						to_chat(H, span_notice("[rigchest] is repaired!"))
				if(wornrig.cell)
					var/obj/item/cell/rigcell = wornrig.cell
					var/diff = min(rigcell.maxcharge - rigcell.charge, charging_power * CELLRATE) // Capped by charging_power / tick
					var/charge_used = cell.use(diff)
					rigcell.give(charge_used)

/obj/machinery/recharge_station/examine(mob/user)
	. = ..()
	. += "The charge meter reads: [round(chargepercentage())]%"

/obj/machinery/recharge_station/proc/chargepercentage() as num
	if(!cell)
		return 0
	return cell.percent()

/obj/machinery/recharge_station/relaymove(mob/user as mob)
	if(user.stat)
		return
	go_out()
	return

/obj/machinery/recharge_station/proc/is_vacant(datum/act/op/A) /*returns: path*/
	if(!slot_item(OCCUPANT_SLOT_RECHARGE_STATION))
		return null
	return /datum/msg/req_failed

/obj/machinery/recharge_station/proc/interaction_part_replacement_impl(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	if(default_part_replacement(user, held))
		return OP_OK
	return OP_DECLINE

/obj/machinery/recharge_station/proc/grab_holds_living(datum/act/op/A) /*returns: path*/
	if(exterior_dist(src, A.actor) >= 2)
		return /datum/msg/req_failed
	var/obj/item/grab/G = A.held
	if(isliving(G?.grab_target()))
		return null
	return /datum/msg/req_failed

/obj/machinery/recharge_station/proc/interaction_insert_grab(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	var/obj/item/grab/G = held
	var/mob/living/M = G?.grab_target()
	consume(held, user)
	go_in(M)
	return OP_DECLINE

/obj/machinery/recharge_station/proc/interaction_drag_insert(datum/act/op/A) as num
	var/mob/user = A.actor
	var/atom/movable/dropping = A.dragged
	var/mob/target = dropping
	if(user.stat || user.lying || !Adjacent(user) || !target.Adjacent(user))
		return OP_OK
	go_in(target)
	return OP_OK

/obj/machinery/recharge_station/proc/interaction_eject(datum/act/op/A) as num
	var/mob/user = A.actor
	go_out()
	add_fingerprint(user)
	return TRUE

/obj/machinery/recharge_station/proc/interaction_enter(datum/act/op/A) as num
	var/mob/user = A.actor
	go_in(user)
	return TRUE

/// Nobody is charging inside (an occupant keeps the panel shut and the frame whole: the click is taken and nothing happens).
/obj/machinery/recharge_station/proc/station_empty(datum/act/op/A) /*returns: path*/
	return (!slot_occupant(OCCUPANT_SLOT_RECHARGE_STATION)) ? null : MSG(req_failed)

/obj/machinery/recharge_station/RefreshParts()
	..()
	work_start(src)
	var/man_rating = 0
	var/cap_rating = get_part_rating(/obj/item/stock_parts/capacitor)
	man_rating += get_part_rating(/obj/item/stock_parts/manipulator)
	adopt_parts()
	rel_set(src, nameof(cell), locate_in_list(component_parts, /obj/item/cell)) // component_parts owns the cell; this is a view onto it

	charging_power = 40000 + 40000 * cap_rating
	restore_power_active = 10000 + 15000 * cap_rating
	restore_power_passive = 5000 + 1000 * cap_rating
	weld_rate = max(0, man_rating - 3)
	wire_rate = max(0, man_rating - 5)

	desc = initial(desc)
	desc += " Uses a dedicated internal power cell to deliver [charging_power]W when in use."
	if(weld_rate)
		desc += "<br>It is capable of repairing structural damage."
	if(wire_rate)
		desc += "<br>It is capable of repairing burn damage."

/// The charge gauge overlay for the occupant's charge.
/obj/machinery/recharge_station/proc/build_overlays() as text|null
	switch(round(chargepercentage()))
		if(1 to 20)
			return "statn_c0"
		if(21 to 40)
			return "statn_c20"
		if(41 to 60)
			return "statn_c40"
		if(61 to 80)
			return "statn_c60"
		if(81 to 98)
			return "statn_c80"
		if(99 to 110)
			return "statn_c100"

/// The charge gauge the station shows (build_overlays()), refreshed by refresh_gauge() as the buffer charges.
/obj/machinery/recharge_station/var/gauge_state as text|null
/// TRUE while it has no external power and its buffer cell is empty.
/obj/machinery/recharge_station/var/cell_dead = FALSE as num

/// Writes what the display shows of the buffer: the gauge step and whether the station runs dry.
/obj/machinery/recharge_station/proc/refresh_gauge() as null
	set_gauge_state(build_overlays())
	set_cell_dead(power_lost() && !has_cell_power())

/// What the station shows: idle when broken or empty, charging with an occupant (dim when it runs dry), and its charge gauge.
/obj/machinery/recharge_station/draw(datum/look/look)
	..()
	if(broken_now())
		look.state("borgcharger0")
		return
	if(length(look.contents_of(src, OCCUPANT_SLOT_RECHARGE_STATION)))
		look.state(cell_dead ? "borgcharger2" : "borgcharger1")
	else
		look.state("borgcharger0")
	look.overlay(gauge_state)

MSG_DEF_SELF(recharge_station/needs_parts, "needs a rapid part exchange device")
MSG_DEF_SELF(recharge_station/needs_grab, "needs a grab")
MSG_DEF_SELF(recharge_station/needs_mob, "needs a mob")
MSG_DEF_SELF(recharge_station/needs_living_grab, "needs a grab holding a living mob")

CAPABILITIES(/obj/machinery/recharge_station)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/recharge_station), maintenance_flags = MACHINE_MAINT_STANDARD))
	configure(movable_motion(unacidable = TRUE))
	setup(PROC_REF(bind_buffer_cell))
	configure(uses_power(idle = 50))
	default_parts()
	ref_one(nameof(cell), /obj/item/cell) // component_parts owns the cell
	started_work(step = PROC_REF(work_step), starts = TRUE, when = nameof(cell), gate = PROC_REF(unbroken), wakes_on = list(STAT_OPERABLE, nameof(cell)), unpowered = TRUE)
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))
	extend("machine_panel", needs(req(PROC_REF(station_empty), silent = TRUE)))
	extend("machine_panel_close", needs(req(PROC_REF(station_empty), silent = TRUE)))
	extend("machine_deconstruct", needs(req(PROC_REF(station_empty), silent = TRUE)))
	op("recharge_station_part_replacement", inputs(item(/obj/item/storage/part_replacer), menu()), needs(req(/obj/item/storage/part_replacer, because = MSG(recharge_station/needs_parts)), req_adjacent(), req_capable()), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), when(req(PROC_REF(is_vacant))), then(PROC_REF(interaction_part_replacement_impl)))
	op("recharge_station_insert_grab", inputs(item(/obj/item/grab), menu()), needs(req(/obj/item/grab, because = MSG(recharge_station/needs_grab)), req_adjacent(), req_capable()), priority(OP_PRIORITY_DEFAULT - 1), label("Put in recharger"), when(req(PROC_REF(is_vacant))), when(any_of(req_on_origin(ORIGIN_MENU), req(PROC_REF(grab_holds_living)))), needs(req(PROC_REF(grab_holds_living), because = MSG(recharge_station/needs_living_grab))), then(PROC_REF(interaction_insert_grab)))
	op("recharge_station_drag_insert", inputs(item(/mob), menu()), needs(req(/mob, because = MSG(recharge_station/needs_mob)), req_adjacent(), req_capable()), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 1), label("Put in recharger"), then(PROC_REF(interaction_drag_insert)))
	op("recharge_station_eject", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Eject Recharger"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_eject)))
	op("recharge_station_enter", menu(inspect_only = TRUE), label("Enter Recharger"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_enter)))
	// Bumps and forced loading are physiological world transactions, not wireless input.
	op("recharge_station_admit", ai(), ungated(), by(0), reach(REACH_ANY), needs(req(PROC_REF(station_empty), silent = TRUE), req(/mob/living, of = ON_ACTOR, silent = TRUE), req(PROC_REF(passenger_admission))), then(PROC_REF(admit_passenger)))

/// Something walked into it (the bump action's notice).
/obj/machinery/recharge_station/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	var/mob/living/L = N.bumper
	go_in(L)

/obj/machinery/recharge_station/proc/go_in(mob/living/L) as num
	var/datum/op_result/result = perform_op(L, src, "recharge_station_admit", origin = ORIGIN_SYSTEM)
	if(result?.outcome == ACT_COMMITTED)
		return 1

/// The body owns admission policy; the station does not infer its controller kind.
/obj/machinery/recharge_station/proc/passenger_admission(datum/act/op/A) /*returns: path|text|null*/
	var/mob/living/passenger = A.actor
	return passenger.recharge_station_admission(src)

/obj/machinery/recharge_station/proc/admit_passenger(datum/act/op/A) as num
	add_fingerprint(A.actor)
	if(!move_into(src, OCCUPANT_SLOT_RECHARGE_STATION, A.actor))
		return OP_DECLINE
	work_start(src)
	refresh_gauge()
	return OP_OK

/mob/living/proc/recharge_station_admission(obj/machinery/recharge_station/station) /*returns: path|text|null*/
	return /datum/msg/req_silent

/mob/living/silicon/robot/recharge_station_admission(obj/machinery/recharge_station/station)
	if(incapacitated() || !cell)
		return /datum/msg/req_silent
	return null

/mob/living/silicon/robot/platform/recharge_station_admission(obj/machinery/recharge_station/station)
	var/reason = ..()
	if(!isnull(reason))
		return reason
	return "You are too large to fit into \the [station]."

/mob/living/silicon/pai/recharge_station_admission(obj/machinery/recharge_station/station)
	return incapacitated() ? /datum/msg/req_silent : null

/mob/living/carbon/human/recharge_station_admission(obj/machinery/recharge_station/station)
	// Forced loading and bumps historically admit unconscious synthetic/rig wearers.
	return (HAS_SYNTHETIC_BIOLOGY(src) || wearing_rig()) ? null : /datum/msg/req_silent

/obj/machinery/recharge_station/proc/go_out() as null
	var/mob/occupant = src?.slot_item(OCCUPANT_SLOT_RECHARGE_STATION)
	if(!occupant)
		return
	slot_remove(occupant, get_turf(src))
	refresh_gauge()

/obj/machinery/recharge_station/power_change()
	. = ..()
	refresh_gauge()
	if(.)
		work_start(src)

/obj/machinery/recharge_station/ghost_pod_recharger
	name = "drone pod"
	desc = "This is a pod which used to contain a drone... Or maybe it still does?"
	icon = 'icons/obj/structures.dmi'

/// The drone pod: closed when broken or occupied, open when empty, with the charge gauge.
/obj/machinery/recharge_station/ghost_pod_recharger/draw(datum/look/look)
	..()
	if(broken_now() || length(look.contents_of(src, OCCUPANT_SLOT_RECHARGE_STATION)))
		look.state("borg_pod_closed")
	else
		look.state("borg_pod_opened")

/obj/machinery/recharge_station/ghost_pod_recharger/examine(mob/user)
	. = ..()
	if(broken_now())
		. += "It appears broken..."
	else if(cell_dead && length(slot_kinds(OCCUPANT_SLOT_RECHARGE_STATION, /mob)))
		. += "It appears to be unpowered..."

/// Whether its work starts at initialization (started_work(starts =)).
/obj/machinery/recharge_station/step_start_condition()
	return TRUE // tops up its buffer
