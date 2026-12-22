
/*
 * Distillery, used for over-time temperature-based mixes.
 */

/obj/machinery/portable_atmospherics/powered/reagent_distillery
	name = "chemical distillery"
	desc = "A complex machine utilizing state-of-the-art components to mix chemicals at different temperatures. Can be attached to a connector port to utilize gasses."
	use_power = USE_POWER_IDLE

	icon = 'icons/obj/machines/reagent.dmi'
	icon_state = "distiller"
	var/base_state as text|null	// The string var used in update icon for overlays, either set manually or initialized.

	power_rating = 3000
	power_losses = 240

	on = FALSE

	var/target_temp = T20C as num

	var/max_temp = T0C + 300 as num
	var/min_temp = T0C - 10 as num

	var/use_atmos = FALSE as num	// If true, this machine will use the temperature of the connected gas mixtures as the source of heat, rather than its internal controls.

	var/static/radial_examine = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_examine") //: /image|null
	var/static/radial_use = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_use") //: /image|null

	var/static/radial_pump = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_pump") //: /image|null

	var/static/radial_eject_input = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_eject_input") //: /image|null
	var/static/radial_eject_output = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_eject_output") //: /image|null

	var/static/radial_adjust_temp = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_temp") //: /image|null

	var/static/radial_install_input = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_add") //: /image|null
	var/static/radial_install_output = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_add") //: /image|null

	var/static/radial_inspectgauges = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_lookat") //: /image|null

	var/static/radial_mix = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_mix") //: /image|null

	var/obj/item/reagent_containers/glass/InputBeaker
	var/obj/item/reagent_containers/glass/OutputBeaker

// A multiplier for the production amount. This should really only ever be lower than one, otherwise you end up with duping.
	var/efficiency = 1 as num

CAPABILITIES(/obj/machinery/portable_atmospherics/powered/reagent_distillery)
	configure(cell_grid(w = 5, h = 2, holds = list(nameof(holding), nameof(cell), nameof(InputBeaker), nameof(OutputBeaker)), access = needs(req(PROC_REF(cell_reachable)))))
	setup(PROC_REF(remember_base_state))
	started_work(step = PROC_REF(work_step), starts = TRUE, wakes_on = list(nameof(on), STAT_OPERABLE), unpowered = TRUE)
	op("distillery_toggle_power", inputs(hand(), menu()), ungated(), answers(INTENT_TOGGLE), when(req_actor_kind(/mob/living)), needs(req_capable()), label("Toggle Distillery Heating"), then(PROC_REF(interaction_distillery_toggle_power)))
	op("distillery_toggle_mixing", menu(inspect_only = TRUE), when(req_actor_kind(/mob/living)), needs(req_capable()), label("Start Distillery Mixing"), then(PROC_REF(interaction_distillery_toggle_mixing)))
	op("distillery_install_beaker", item(/obj/item/reagent_containers/glass), label("Install beaker"), when_proc(PROC_REF(has_free_beaker_slot)),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(install_choices)), "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "slot"),
		then(PROC_REF(install_beaker_chosen)))
	op("distillery_radial", hand(), ungated(), label("Use"),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(radial_choices)), "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), step = "choice"),
		asks(/datum/prompt/number, fields = list("question" = "Choose a target temperature.", "title" = "Temperature.", "min_value" = nameof(min_temp), "max_value" = nameof(max_temp), "default" = T20C, "timeout" = 0), step = "temp", when_proc = PROC_REF(chose_adjust_temp)),
		then(PROC_REF(radial_chosen)))
	reagents(600, holder = /datum/reagents/distilling)
	owns_one(nameof(InputBeaker), /obj/item/reagent_containers/glass)
	owns_one(nameof(OutputBeaker), /obj/item/reagent_containers/glass)


/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/remember_base_state() as null
	if(!base_state)
		set_base_state(icon_state)



/obj/machinery/portable_atmospherics/powered/reagent_distillery/RefreshParts()
	var/total_laser_rating = get_part_rating(/obj/item/stock_parts/micro_laser)

	set_max_temp(initial(max_temp) + (50 * (total_laser_rating - 1)))
	set_min_temp(max(1, initial(min_temp) - (30 * (total_laser_rating - 1))))

	return


/obj/machinery/portable_atmospherics/powered/reagent_distillery/examine(mob/user)
	. = ..()
	if(exterior_dist(user, src) <= 2)
		. += span_notice("\The [src] is powered [on ? "on" : "off"].")

		. += span_notice("\The [src]'s gauges read:")
		if(!use_atmos)
			. += span_notice("- Target Temperature:") + span_warning("[target_temp]")
		. += span_notice("- Temperature:") + span_warning("[round(get_temperature(), 0.01)]")

		if(InputBeaker)
			if(InputBeaker.reagents.reagent_list.len)
				. += span_notice("\The [src]'s input beaker holds [InputBeaker.reagents.total_volume] units of liquid.")
			else
				. += span_notice("\The [src]'s input beaker is empty!")

		if(reagents.reagent_list.len)
			. += span_notice("\The [src]'s internal buffer holds [reagents.total_volume] units of liquid.")
		else
			. += span_notice("\The [src]'s internal buffer is empty!")

		if(OutputBeaker)
			if(OutputBeaker.reagents.reagent_list.len)
				. += span_notice("\The [src]'s output beaker holds [OutputBeaker.reagents.total_volume] units of liquid.")
			else
				. += span_notice("\The [src]'s output beaker is empty!")

/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/toggle_power(mob/user) as null
	if(powered())
		// set_on() starts its work again (started_work wakes_on).
		set_on(!on)
		to_chat(user, span_notice("You turn \the [src] [on ? "on" : "off"]."))
	else
		to_chat(user, span_notice(" Nothing happens."))

/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/toggle_mixing(mob/user) as null
	to_chat(user, span_notice("You press \the [src]'s chamber agitator button."))
	if(on)
		visible_message(span_infoplain(span_bold("\The [src]") + " rattles to life."))
		reagents.handle_reactions()
	else
		after(user, 1 SECOND, GLOBAL_PROC_REF(to_chat), with = list(user, span_notice("Nothing happens..")))

/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/interaction_distillery_toggle_power(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_power(user)
	return TRUE

/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/interaction_distillery_toggle_mixing(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_mixing(user)
	return TRUE

/// The radial's buttons: examine, switch on, the gauges, the agitator, eject each beaker, and the thermostat when it heats by itself.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/radial_choices(datum/act/op/A) as /list /*returns: list(text = /image)*/
	var/list/options /*: list(text = /image) */ = list()
	options["examine"] = radial_examine
	options["use"] = radial_use
	options["inspect gauges"] = radial_inspectgauges
	options["pulse agitator"] = radial_mix
	if(InputBeaker)
		options["eject input"] = radial_eject_input
	if(OutputBeaker)
		options["eject output"] = radial_eject_output
	if(!use_atmos)
		options["adjust temp"] = radial_adjust_temp
	return options

/// The thermostat question follows the radial when it was chosen.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/chose_adjust_temp(datum/act/op/A) as num
	return A.step_value("choice") == "adjust temp"

/// The old attack_hand: what was chosen on the radial.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/radial_chosen(datum/act/op/A) as num
	var/mob/user = A.actor
	switch(A.step_value("choice"))
		if("examine")
			user.examinate(src)

		if("use")
			toggle_power(user)

		if("inspect gauges")
			to_chat(user, span_notice("\The [src]'s gauges read:"))
			if(!use_atmos)
				to_chat(user, span_notice("- Target Temperature:") + span_warning("[target_temp]"))
			to_chat(user, span_notice("- Temperature:") + span_warning("[round(get_temperature(), 0.01)]"))

		if("pulse agitator")
			toggle_mixing(user)

		if("eject input")
			if(InputBeaker)
				InputBeaker.forceMove(get_turf(src))
				rel_take(src, nameof(InputBeaker))

		if("eject output")
			if(OutputBeaker)
				OutputBeaker.forceMove(get_turf(src))
				rel_take(src, nameof(OutputBeaker))

		if("adjust temp")
			var/temp = A.step_value("temp")
			if(isnum(temp) && !use_atmos)
				set_target_temp(clamp(temp, min_temp, max_temp))

	return OP_OK

/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/has_free_beaker_slot(datum/act/op/A) as num
	return !InputBeaker || !OutputBeaker

/// The free beaker slots, as radial buttons.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/install_choices(datum/act/op/A) as /list /*returns: list(text = /image)*/
	var/list/options /*: list(text = /image) */ = list()
	if(!InputBeaker)
		options["install input"] = radial_install_input
	if(!OutputBeaker)
		options["install output"] = radial_install_output
	return options

/// The beaker in hand goes into the slot chosen on the radial (no telekinetics: it must still be in hand, and the machine in reach).
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/install_beaker_chosen(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/reagent_containers/glass/W = A.held
	if(!user || !istype(W) || QDELETED(W) || W.loc != user || user.incapacitated() || !in_range(user, src))
		return
	switch(A.step_value("slot"))
		if("install input")
			if(!InputBeaker)
				W.add_fingerprint(user)
				move_into(src, nameof(src.InputBeaker), W, user)

		if("install output")
			if(!OutputBeaker)
				W.add_fingerprint(user)
				move_into(src, nameof(src.OutputBeaker), W, user)

	return TRUE

/obj/machinery/portable_atmospherics/powered/reagent_distillery/use_power(amount as num, chan = -1 as num)
	set_last_power_draw(amount)
	if(use_cell && cell && cell.charge)
		var/cellcharge = cell.charge
		cell.use(amount)

		var/celldifference = max(0, cellcharge - cell.charge)

		amount = celldifference

	var/area/A = get_area(src)
	if(!A || !isarea(A))
		return
	if(chan == -1)
		chan = power_of(src).channel
	A.use_power_oneoff(amount, chan)

/// One step of its work (started_work, code/library/machine/started_work.dm): PROCESS_KILL parks it until it is switched on again.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/work_step(datum/act/timer/A) as num
	react_or_update()

	var/run_pump = FALSE

	if(InputBeaker || OutputBeaker)
		run_pump = TRUE

	var/avg_temp = 0
	var/avg_pressure = 0

	if(connected_port() && connected_port().network.line_members.len)
		var/list/members /*: list(/datum/pipeline) */ = list()
		var/datum/pipe_network/Net = connected_port().network
		members = Net.line_members.Copy()

		for(var/datum/pipeline/Line in members)
			avg_pressure += Line.air.return_pressure()
			avg_temp += Line.air.return_temperature()

		avg_temp /= members.len
		avg_pressure /= members.len

	if(!powered())
		set_on(FALSE)

	var/current_temp = get_temperature()
	if(!on || (use_atmos && (!connected_port() || (avg_pressure / avg_temp) < (1000 / T20C)))) // This mostly respects gas laws by ignoring volume but it should make it usable at low temps
		distillery_heat(0, null)

	else if(on)
		if(!use_atmos)
			// Heater/cooler: a heat source on the distillery's body driven
			// towards the target, at most power_rating watts either way.
			var/target = clamp(target_temp, min_temp, max_temp)
			distillery_heat(clamp((target - current_temp) * DISTILLERY_THERMOSTAT_GAIN, -power_rating, power_rating), null)
			if(abs(target - current_temp) > 0.5)
				use_power(power_rating * CELLRATE)
				distillery_pinged = FALSE
			else if(!distillery_pinged)
				distillery_pinged = TRUE
				play_sfx(src, SFX_MACHINES_PING)
				src.visible_message(span_infoplain(span_bold("\The [src]") + " pings as it reaches the target temperature."))

		else if(connected_port() && avg_pressure > 1000)
			// Heat exchanger: the body couples to the port's gas, conserving energy.
			var/datum/pipeline/line = connected_port().network.line_members[1]
			distillery_heat(0, line?.air)
		else if(!run_pump)
			visible_message(span_notice("\The [src]'s motors wind down."))
			set_on(FALSE)

		if(InputBeaker && reagents.total_volume < reagents.maximum_volume)
			InputBeaker.reagents.trans_to_holder(reagents, amount = rand(10,20))

		if(OutputBeaker && OutputBeaker.reagents.total_volume < OutputBeaker.reagents.maximum_volume)
			use_power(power_rating * CELLRATE * 0.5)
			reagents.trans_to_holder(OutputBeaker.reagents, amount = rand(1, 5))

	if(!on)
		distillery_heat(0, null)
		if(isnull(heat_body))
			return PROCESS_KILL


/// The beakers, the status lamp (dumping, ready, heating, cooling or off) and the port connector. The gas temperature is not
/// published, so the process step asks for the redraw each cycle while it runs.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/draw(datum/look/look)
	..()
	look.watch(OutputBeaker)
	look.overlay("[base_state]-input", InputBeaker)
	look.overlay("[base_state]-output", OutputBeaker)

	if(on)
		if(OutputBeaker && OutputBeaker.reagents.total_volume < OutputBeaker.reagents.maximum_volume)
			look.overlay("[base_state]-dump")
		else
			// Its temperature is the heat body's (Rust-owned): read as a band around the target, so a crossing redraws it.
			switch(watched(src, WATCH_HEAT, list(target_temp - 0.5, target_temp + 0.5)))
				if(0)
					look.overlay("[base_state]-heat")
				if(1)
					look.overlay("[base_state]-good")
				else
					look.overlay("[base_state]-cool")
	else
		look.overlay("[base_state]-bad")

	look.overlay("[base_state]-connector", connected_port())

/*
 * Subtypes
 */

/obj/machinery/portable_atmospherics/powered/reagent_distillery/industrial
	name = "industrial chemical distillery"
	desc = "A gas-operated variant of a chemical distillery. Able to reach much higher, and lower, temperatures through the use of treated gas at the cost of not having an internal heater/cooler."

	use_atmos = TRUE

	min_temp = T0C - 270

/obj/machinery/portable_atmospherics/powered/reagent_distillery/return_air()
	if(connected_port())
		var/obj/machinery/atmospherics/portables_connector/our_port = connected_port()
		if(our_port.network)
			return our_port.network.air
	. = ..()

/obj/machinery/portable_atmospherics/powered/reagent_distillery
	/// Pinged at the target since it last left it.
	var/tmp/distillery_pinged = FALSE as num

/// Sets the distillery's heat source (W; negative cools) and its coupling to
/// a gas mixture (null: none). Its body is kept while either is active.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/proc/distillery_heat(watts as num, datum/gas_mixture/gas) as null
	if(!watts && !gas)
		if(!isnull(heat_body))
			heat_body_power(heat_body, 0)
			heat_body_couple(heat_body, 1, HEAT_TARGET_NONE, 0, 0)
			heat_body_keep(heat_body, FALSE)
		return
	if(!create_heat_body(TRUE))
		return
	heat_body_keep(heat_body, TRUE)
	heat_body_power(heat_body, watts)
	if(gas)
		heat_body_couple(heat_body, 1, HEAT_TARGET_MIXTURE, gas, DISTILLERY_GAS_CONDUCTANCE)
	else
		heat_body_couple(heat_body, 1, HEAT_TARGET_NONE, 0, 0)

/// The distillery's body carries the reagents it holds.
/obj/machinery/portable_atmospherics/powered/reagent_distillery/thermal_properties()
	. = ..()
	if(reagents)
		.[THERMAL_CAPACITY] += reagents.heat_capacity()
