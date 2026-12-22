//Gas nozzle engine
/datum/ship_engine/gas_thruster
	name = "gas thruster"
	var/tmp/obj/machinery/atmospherics/unary/engine/nozzle

/datum/ship_engine/gas_thruster/New(obj/machinery/_holder)
	..()
	rel_set(src, nameof(nozzle), _holder)

/datum/ship_engine/gas_thruster/get_status()
	return nozzle().get_status()

/datum/ship_engine/gas_thruster/get_thrust()
	return nozzle().get_thrust()

/datum/ship_engine/gas_thruster/burn()
	return nozzle().thrust_burn()

/datum/ship_engine/gas_thruster/set_thrust_limit(new_limit as num)
	nozzle().thrust_limit = new_limit

/datum/ship_engine/gas_thruster/get_thrust_limit()
	return nozzle().thrust_limit

/datum/ship_engine/gas_thruster/is_on()
	if(nozzle().use_power && nozzle().operable())
		if(!COOLDOWN_FINISHED(nozzle(), next_on))
			return -1
		else
			return 1
	return 0

/datum/ship_engine/gas_thruster/toggle()
	if(nozzle().use_power)
		nozzle().set_use_power(USE_POWER_OFF)
	else
		if(nozzle().blockage)
			if(nozzle().check_blockage())
				return
		nozzle().set_use_power(USE_POWER_IDLE)
		if(nozzle().power_lost())//try again
			nozzle().power_change()
		if(nozzle().is_on())//if everything is in working order, start booting!
			COOLDOWN_START(nozzle(), next_on, nozzle().boot_time)

/datum/ship_engine/gas_thruster/can_burn()
	return nozzle().is_on() && nozzle().check_fuel()

//Actual thermal nozzle engine object

/obj/machinery/atmospherics/unary/engine
	name = "rocket nozzle"
	desc = "Simple rocket nozzle, expelling gas at hypersonic velocities to propell the ship."
	icon = 'icons/turf/shuttle_parts.dmi'
	icon_state = "nozzle"
	opacity = 1
	density = TRUE
	can_atmos_pass = ATMOS_PASS_NO
	connect_types = CONNECT_TYPE_REGULAR|CONNECT_TYPE_FUEL

	// construct_state = /datum/decl/machine_construction/default/panel_closed
	// maximum_component_parts = list(/obj/item/stock_parts = 6)//don't want too many, let upgraded component shine
	// uncreated_component_parts = list(/obj/item/stock_parts/power/apc/buildable = 1)

	use_power = USE_POWER_OFF

	var/datum/ship_engine/gas_thruster/controller
	var/thrust_limit = 1 as num		//Value between 1 and 0 to limit the resulting thrust
	var/volume_per_burn = 15 as num	//20 litres(with bin)
	var/charge_per_burn = 3600 as num
	var/boot_time = 35 as num
	var/next_on as num|null
	var/blockage as num|null

/obj/machinery/atmospherics/unary/engine/CanPass(atom/movable/mover, turf/target, height=0 as num, air_group=0 as num)
	return 0

CAPABILITIES(/obj/machinery/atmospherics/unary/engine)
	setup(PROC_REF(bind_ship_engine))
	configure(uses_power(channel = EQUIP, idle = 1000))
	owns_one(nameof(controller), starts = /datum/ship_engine/gas_thruster)

/obj/machinery/atmospherics/unary/engine/proc/bind_ship_engine() as null
	update_nearby_tiles(need_rebuild=1)

	for(var/obj/effect/overmap/visitable/ship/S as anything in shuttles_ships())
		if(S.check_ownership(src))
			rel_add(S, nameof(S.engines), controller)
			if(dir != S.fore_dir)
				atom_break()
			break


/obj/machinery/atmospherics/unary/engine/proc/get_status() as /list /*returns: list(list(text)|text)*/
	. = list()
	.+= "Location: [get_area(src)]."
	if(power_lost())
		.+= list(list("Insufficient power to operate.", "bad"))
	if(!check_fuel())
		.+= list(list("Insufficient fuel for a burn.", "bad"))
	if(broken_now())
		.+= list(list("Inoperable engine configuration.", "bad"))
	if(blockage)
		.+= list(list("Obstruction of airflow detected.", "bad"))

	.+= "Propellant total mass: [round(air_contents.get_mass(),0.01)] kg."
	.+= "Propellant used per burn: [round(air_contents.get_mass() * volume_per_burn * thrust_limit / air_contents.return_volume(),0.01)] kg."
	.+= "Propellant pressure: [round(air_contents.return_pressure()/1000,0.1)] MPa."

/obj/machinery/atmospherics/unary/engine/power_change()
	. = ..()
	if(power_lost())
		set_use_power(USE_POWER_OFF)

/obj/machinery/atmospherics/unary/engine/proc/is_on() as num
	return use_power && operable() && (COOLDOWN_FINISHED(src, next_on))

/obj/machinery/atmospherics/unary/engine/proc/check_fuel() as num
	return air_contents.total_moles() > 5 // minimum fuel usage is five moles, for EXTREMELY hot mix or super low pressure

/obj/machinery/atmospherics/unary/engine/proc/get_thrust() as num
	if(!is_on() || !check_fuel())
		return 0
	var/used_part = volume_per_burn * thrust_limit / air_contents.return_volume()
	. = calculate_thrust(air_contents, used_part)
	return

/obj/machinery/atmospherics/unary/engine/proc/check_blockage() as num
	blockage = FALSE
	var/exhaust_dir = reverse_direction(dir)
	var/turf/A = get_step(src, exhaust_dir)
	var/turf/B = A
	while(isturf(A) && !(istype(A, /turf/space) || isopenspace(A)))
		if((B.c_airblock(A)) & AIR_BLOCKED)
			blockage = TRUE
			break
		B = A
		A = get_step(A, exhaust_dir)
	return blockage

/obj/machinery/atmospherics/unary/engine/proc/thrust_burn() as num
	if(!is_on())
		return 0
	if(!check_fuel() || (use_power_oneoff(charge_per_burn) < charge_per_burn) || check_blockage())
		audible_message(src,span_warning("[src] coughs once and goes silent!"), runemessage = "sputtercough")
		set_use_power(USE_POWER_OFF)
		return 0

	var/datum/gas_mixture/removed = air_contents.remove_ratio(volume_per_burn * thrust_limit / air_contents.return_volume())
	if(!removed)
		return 0
	. = calculate_thrust(removed)
	play_sfx(src, SFX_MACHINES_THRUSTER, volume = 100 * thrust_limit, extrarange = world.view * 4)
	gas_touched(air_contents)

	var/exhaust_dir = reverse_direction(dir)
	var/turf/T = get_step(src,exhaust_dir)
	if(T)
		T.assume_air(removed)
		new/obj/effect/engine_exhaust(T, exhaust_dir, air_contents.check_combustability() && air_contents.return_temperature() >= PLASMA_MINIMUM_BURN_TEMPERATURE)

/obj/machinery/atmospherics/unary/engine/proc/calculate_thrust(datum/gas_mixture/propellant, used_part = 1 as num) as num
	return round(sqrt(propellant.get_mass() * used_part * sqrt(air_contents.return_pressure()/200)),0.1)

/obj/machinery/atmospherics/unary/engine/RefreshParts()
	..()
	//allows them to upgrade the max limit of fuel intake (which only gives diminishing returns) for increase in max thrust but massive reduction in fuel economy
	var/bin_upgrade = 5 * CLAMP(total_component_rating_of_type(/obj/item/stock_parts/matter_bin), 0, 6)//5 litre per rank
	volume_per_burn = bin_upgrade ? initial(volume_per_burn) + bin_upgrade : 2 //Penalty missing part: 10% fuel use, no thrust
	boot_time = bin_upgrade ? initial(boot_time) - bin_upgrade : initial(boot_time) * 2
	//energy cost - thb all of this is to limit the use of back up batteries
	var/energy_upgrade = CLAMP(total_component_rating_of_type(/obj/item/stock_parts/capacitor), 0.1, 6)
	charge_per_burn = initial(charge_per_burn) / energy_upgrade
	change_power_consumption(power_of_type(type).idle / energy_upgrade, USE_POWER_IDLE)

//Exhaust effect
/obj/effect/engine_exhaust
	name = "engine exhaust"
	icon = 'icons/effects/effects.dmi'
	icon_state = "smoke"
	anchored = TRUE

CAPABILITIES(/obj/effect/engine_exhaust)
	configure(light_glow(color = "#ed9200"))
	param(nameof(dir), pos = 1)
	param(nameof(flame), pos = 2, apply = PROC_REF(ignite))

/// Whether the exhaust is a flame (its constructor param).
/obj/effect/engine_exhaust/var/flame = FALSE as num

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/effect/engine_exhaust/proc/ignite(is_flame) as null
	if(is_flame)
		set_icon_state("exhaust")
		if(isturf(loc))
			var/turf/T = loc
			T.hotspot_expose(1000,125)
		set_glow(src, GLOW(0.5, 3, null))
	expire(2 SECONDS)

/obj/item/circuitboard/unary_atmos/engine //why don't we move this elsewhere?
	name = T_BOARD("gas thruster")
	icon_state = "mcontroller"
	build_path = /obj/machinery/atmospherics/unary/engine
	req_components = list(
		/obj/item/stack/cable_coil = 30,
		/obj/item/pipe = 2,
		/obj/item/stock_parts/matter_bin = 1,
		/obj/item/stock_parts/capacitor = 2)

// Not Implemented - Variant that pulls power from cables.  Too complicated without bay's power components.
// /obj/machinery/atmospherics/unary/engine/terminal
// 	base_type = /obj/machinery/atmospherics/unary/engine
// 	stock_part_presets = list(/datum/decl/stock_part_preset/terminal_setup)
// 	uncreated_component_parts = list(/obj/item/stock_parts/power/terminal/buildable = 1)

//These connect at the corner 2 steps and 3 steps in the dir from their loc
/obj/machinery/atmospherics/unary/engine/bigger
	name = "large rocket nozzle"
	desc = "Advanced rocket nozzle, expelling gas at hypersonic velocities to propel the ship."
	icon = 'icons/turf/shuttle_parts64.dmi'
	icon_state = "engine_off"

	volume_per_burn = 30
	charge_per_burn = 6000
	boot_time = 70

	bound_width = 64
	bound_height = 64

/obj/machinery/atmospherics/unary/engine/bigger/atmos_init()
	if(node)
		return

	var/node_connect = dir
	var/turf/one_step = pipe_step(src,node_connect)

	for(var/obj/machinery/atmospherics/target in pipe_step(one_step,node_connect))
		if(can_be_node(target, 1))
			rel_set(src, nameof(node), target)
			break

	update_underlays()

/// Its node is two turfs out, not beside its registered turf: the port opens to no neighbouring turf, so no dock seam pairs it.
/obj/machinery/atmospherics/unary/engine/bigger/rust_pipe_port_dirs(index as num)
	return 0

/obj/machinery/atmospherics/unary/engine/bigger/burn()
	. = ..()
	if(.)
		set_icon_state("engine_on")
		after(src, 2 SECONDS, TYPE_PROC_REF(/atom, set_icon_state), with = list(initial(icon_state)))

/obj/machinery/atmospherics/unary/engine/biggest
	name = "huge rocket nozzle"
	desc = "Enormous rocket nozzle, expelling gas at hypersonic velocities to propel the ship."
	icon = 'icons/turf/shuttle_parts96.dmi'
	icon_state = "engine_off"

	volume_per_burn = 50
	charge_per_burn = 10000
	boot_time = 100

	bound_width = 96
	bound_height = 96

/obj/machinery/atmospherics/unary/engine/biggest/burn()
	. = ..()
	if(.)
		set_icon_state("engine_on")
		after(src, 2 SECONDS, TYPE_PROC_REF(/atom, set_icon_state), with = list(initial(icon_state)))

/obj/machinery/atmospherics/unary/engine/biggest/atmos_init()
	if(node)
		return

	var/node_connect = dir
	var/turf/one_step = pipe_step(src,node_connect)
	var/turf/two_step = pipe_step(one_step,node_connect)

	for(var/obj/machinery/atmospherics/target in pipe_step(two_step,node_connect))
		if(can_be_node(target, 1))
			rel_set(src, nameof(node), target)
			break

	update_underlays()

/// Its node is three turfs out, not beside its registered turf: the port opens to no neighbouring turf, so no dock seam pairs it.
/obj/machinery/atmospherics/unary/engine/biggest/rust_pipe_port_dirs(index as num)
	return 0

/// Accessor for the nozzle var.
/datum/ship_engine/gas_thruster/proc/nozzle() as /obj/machinery/atmospherics/unary/engine
	return nozzle

CAPABILITIES(/datum/ship_engine/gas_thruster)
	ref_one(nameof(nozzle))
