/obj/item/mecha_parts/mecha_equipment/generator
	name = "phoron generator"
	desc = "Generates power using solid phoron as fuel. Pollutes the environment."
	icon_state = "tesla"
	equip_cooldown = 10
	energy_drain = 0
	range = MECH_MELEE
	var/coeff = 100 as num
	var/fuel_type = /obj/item/stack/material/phoron //: path
	var/fuel_amount = 0 as num
	var/max_fuel = 150000 as num
	var/fuel_per_cycle_idle = 100 as num
	var/fuel_per_cycle_active = 500 as num
	var/power_per_cycle = 20 as num

	equip_type = EQUIP_UTILITY

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/generator)
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	every(0.2 SECONDS, then(PROC_REF(generator_step)), when = nameof(generating))

/obj/item/mecha_parts/mecha_equipment/generator/var/generating = FALSE as num

/// The fuel's name for messages. The fuel itself is only the fuel_amount count; no stack is held inside, because a held stack would be material the design never paid for.
/obj/item/mecha_parts/mecha_equipment/generator/proc/fuel_name() as text
	var/obj/item/fuel /*: path /obj/item */ = fuel_type
	return initial(fuel.name)

/// One cycle while generating and mounted. Answers TRUE when it shut itself down (the nuclear reactor's pulse reads that).
/obj/item/mecha_parts/mecha_equipment/generator/proc/generator_step(datum/act/timer/A) as num
	if(!chassis) // the generator only runs mounted
		return FALSE
	if(fuel_amount <= 0) // Spam fix
		src.mecha_log_message("Deactivated - no fuel.")
		set_ready_state(TRUE)
		set_generating(FALSE)
		return TRUE
	var/cur_charge = chassis.get_charge()
	if(isnull(cur_charge))
		set_ready_state(TRUE)
		occupant_message("No powercell detected.")
		src.mecha_log_message("Deactivated.")
		set_generating(FALSE)
		return TRUE
	var/use_fuel = fuel_per_cycle_idle
	if(cur_charge<chassis.cell.maxcharge)
		use_fuel = fuel_per_cycle_active
		chassis.give_power(power_per_cycle)
	fuel_amount -= min(use_fuel, fuel_amount) // allows fuel to get to 0
	update_equip_info()
	return FALSE

/obj/item/mecha_parts/mecha_equipment/generator/detach()
	set_generating(FALSE)
	..()
	return


/obj/item/mecha_parts/mecha_equipment/generator/proc/toggle_generator() as null
	if(generating)
		set_generating(FALSE)
		set_ready_state(TRUE)
		src.mecha_log_message("Deactivated.")
	else
		set_generating(TRUE)
		set_ready_state(FALSE)
		src.mecha_log_message("Activated.")
	return

/obj/item/mecha_parts/mecha_equipment/generator/equip_info_lines()
	return list("[fuel_name()]: [fuel_amount] cm^3")

/obj/item/mecha_parts/mecha_equipment/generator/equip_controls()
	return list(list("key" = "toggle", "label" = "[generating ? "Deactivate" : "Activate"]"))

/obj/item/mecha_parts/mecha_equipment/generator/equip_press(mob/user, control as text, value as num|text)
	if(control != "toggle")
		return FALSE
	toggle_generator()
	return TRUE

/obj/item/mecha_parts/mecha_equipment/generator/action(target)
	if(chassis)
		var/result = load_fuel(target)
		var/message
		if(isnull(result))
			message = span_warning("[fuel_name()] traces in target minimal. [target] cannot be used as fuel.")
		else if(!result)
			message = "Unit is full."
		else
			message = "[result] unit\s of [fuel_name()] successfully loaded."
			update_equip_info()
		occupant_message(message)
	return

/obj/item/mecha_parts/mecha_equipment/generator/proc/load_fuel(obj/item/stack/material/P) as num
	if(P.type == fuel_type && P.get_amount())
		var/to_load = max(max_fuel - fuel_amount,0)
		if(to_load >= 2000)
			if(to_load > P.get_amount() * 2000)
				to_load = P.get_amount() * 2000
			var/sheets = round(to_load / 2000, 1)
			if(P.get_amount() >= sheets)
				fuel_amount += sheets * 2000
				P.use(sheets)
				return sheets * 2000
		else
			return 0
	return

/// Old attackby.
/obj/item/mecha_parts/mecha_equipment/generator/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/weapon = A.held
	var/result = load_fuel(weapon)
	if(isnull(result))
		act_message(user, src, MSG_SELF(span_warning("[fuel_name()] traces minimal. [weapon] cannot be used as fuel.")), \
			MSG_OTHERS("%U% tries to shove [weapon] into %T%. What a dumb-ass."))
	else if(!result)
		to_chat(user, "Unit is full.")
	else
		act_message(user, src, MSG_SELF("[result] unit\s of [fuel_name()] successfully loaded."), MSG_OTHERS("%U% loads %T% with [fuel_name()]."))
	return OP_PASS

/obj/item/mecha_parts/mecha_equipment/generator/critfail()
	..()
	var/turf/simulated/T = get_turf(src)
	if(!T)
		return
	var/datum/gas_mixture/GM = new
	if(prob(10))
		T.assume_gas(GAS_PHORON, 100, 1500+T0C)
		T.visible_message("The [src] suddenly disgorges a cloud of heated phoron.")
		destroy()
	else
		// T.air was XGM's per-turf mixture; under LINDA call return_air().
		var/datum/gas_mixture/turf_air = istype(T) ? T.return_air() : null
		T.assume_gas(GAS_PHORON, 5, turf_air ? turf_air.return_temperature() : T20C)
		T.visible_message("The [src] suddenly disgorges a cloud of phoron.")
	T.assume_air(GM)
	return

/obj/item/mecha_parts/mecha_equipment/generator/nuclear
	name = "\improper ExoNuclear reactor"
	desc = "Generates power using uranium. Pollutes the environment."
	icon_state = "tesla"
	max_fuel = 50000
	fuel_per_cycle_idle = 10
	fuel_per_cycle_active = 30
	power_per_cycle = 50
	fuel_type = /obj/item/stack/material/uranium

/obj/item/mecha_parts/mecha_equipment/generator/nuclear/generator_step(datum/act/timer/A)
	if(..())
		radiation_pulse(
			src,
			max_range = 5,
			threshold = RAD_MEDIUM_INSULATION,
			chance = URANIUM_IRRADIATION_CHANCE,
			strength = 25
		)
	return

/obj/item/mecha_parts/mecha_equipment/generator/nuclear/critfail()
	return
