/// Below this much spin a turbine has stopped and its motor has nothing to convert.
#define TURBINE_MIN_KIN_ENERGY 1

/obj/machinery/atmospherics/pipeturbine
	name = "turbine"
	desc = "A gas turbine. Converting pressure into energy since 1884."
	icon = 'icons/obj/pipeturbine.dmi'
	icon_state = "turbine"
	anchored = FALSE
	density = TRUE

	var/efficiency = 0.4 as num
	var/kin_energy = 0 as num
	/// PROTO gas ports (atmos_air_set()): private until bound to a pipe network's mixture.
	var/datum/gas_mixture/air_in
	var/datum/gas_mixture/air_out
	var/volume_ratio = 0.2 as num
	var/kin_loss = 0.001 as num

	var/dP = 0 as num

	var/datum/pipe_network/network1
	var/datum/pipe_network/network2
	/// It has work each service interval: bolted, whole, and spinning or with a pressure head across it (reconsider()).
	var/spinning = FALSE as num
	/// What it shows: a pressure head across it (the motor overlay) and its speed band (0 to 3).
	var/driven = FALSE as num
	var/speed_band = 0 as num
	/// The watches it sleeps on: its two sides' mixtures.
	var/list/datum/native_watch/world/side_watches


MSG_DEF_SELF(turbine/secured, "You secure the bolts holding it to the floor.")
MSG_DEF_SELF(turbine/unsecured, "You unsecure the bolts holding it to the floor.")

CAPABILITIES(/obj/machinery/atmospherics/pipeturbine)
	ref_one(nameof(network1))
	ref_one(nameof(network2))
	setup(PROC_REF(configure_initial_ports))
	gas_port(nameof(air_in), volume = 200)
	gas_port(nameof(air_out), volume = 800)
	rotatable()
	climb()
	owns_one(nameof(air_in), on_destroy = ON_DESTROY_PRIVATE_COPY)
	owns_one(nameof(air_out), on_destroy = ON_DESTROY_PRIVATE_COPY)
	owns_many(nameof(side_watches), /datum/native_watch/world)
	after_init(0, then(PROC_REF(reconsider)))
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(turbine_step)), when = nameof(spinning))
	on_change(STAT_OPERABLE, ANY, then(PROC_REF(reconsider)))
	op("anchor", tool(TOOL_WRENCH), label("Wrench"), wait(0), says(PROC_REF(anchor_message)), then(PROC_REF(anchor_toggled)))

/obj/machinery/atmospherics/pipeturbine/proc/configure_initial_ports() as null
	volume_ratio = air_in.return_volume() / (air_in.return_volume() + air_out.return_volume())
	switch(dir)
		if(NORTH)
			initialize_directions = EAST|WEST
		if(SOUTH)
			initialize_directions = EAST|WEST
		if(EAST)
			initialize_directions = NORTH|SOUTH
		if(WEST)
			initialize_directions = NORTH|SOUTH

/// Whether it has work: bolted, whole, and spinning or driven by a pressure head. Asleep, it watches its two sides.
/obj/machinery/atmospherics/pipeturbine/proc/reconsider(datum/act/A) as null
	if(anchored && !broken_now() && (kin_energy >= TURBINE_MIN_KIN_ENERGY || gas_wake_condition()))
		gas_watch_many_clear(src, nameof(side_watches))
		set_spinning(TRUE)
		return
	set_spinning(FALSE)
	if(anchored && !broken_now())
		gas_watch_many(src, nameof(side_watches), list(air_in, air_out), GAS_DEPENDENCY_PRESSURE, PROC_REF(side_heard))
	else
		gas_watch_many_clear(src, nameof(side_watches))

/obj/machinery/atmospherics/pipeturbine/proc/side_heard(datum/native_watch/world/W, reason as text, source, source_kind as text) as null
	if(gas_wake_condition())
		reconsider()

/// One service interval of turning (its every()): the head across it spins the rotor, which equalizes the two sides; its motor draws the spin.
/obj/machinery/atmospherics/pipeturbine/proc/turbine_step(datum/act/A) as null
	kin_energy *= 1 - kin_loss
	dP = max(air_in.return_pressure() - air_out.return_pressure(), 0)
	if(dP > 10)
		kin_energy += 1/ADIABATIC_EXPONENT * dP * air_in.return_volume() * (1 - volume_ratio**ADIABATIC_EXPONENT) * efficiency
		heat_set(air_in, air_in.return_temperature() * volume_ratio**ADIABATIC_EXPONENT, HEAT_SOURCE_DEVICE) // adiabatic expansion: the drop is the work the rotor takes

		var/datum/gas_mixture/air_all = new
		air_all.set_volume(air_in.return_volume() + air_out.return_volume())
		var/datum/gas_mixture/removed_in = air_in.remove_ratio(1)
		var/datum/gas_mixture/removed_out = air_out.remove_ratio(1)
		air_all.merge(removed_in)
		air_all.merge(removed_out)
		spent(removed_in)
		spent(removed_out)

		var/datum/gas_mixture/returned_in = air_all.remove_ratio(volume_ratio)
		air_in.merge(returned_in)
		spent(returned_in)
		air_out.merge(air_all)
		spent(air_all)

	gas_touched(air_in)
	gas_touched(air_out)

	if(kin_energy < TURBINE_MIN_KIN_ENERGY)
		kin_energy = 0
	update_display()
	// Its motor draws the spin down while there is spin to draw.
	var/obj/machinery/power/turbinemotor/motor = locate_within(get_step(src, dir), /obj/machinery/power/turbinemotor)
	motor?.reconsider()
	reconsider()

/// A pressure head across it worth turning.
/obj/machinery/atmospherics/pipeturbine/proc/gas_wake_condition() as num
	return anchored && !broken_now() && air_in.return_pressure() - air_out.return_pressure() > 10

/// Speed bands: 1 above 100 kJ, 2 above 500 kJ, 3 above 1 MJ of kinetic energy.
/obj/machinery/atmospherics/pipeturbine/proc/update_display() as null
	set_driven(dP > 10)
	if(kin_energy > 1000000)
		set_speed_band(3)
	else if(kin_energy > 500000)
		set_speed_band(2)
	else
		set_speed_band(kin_energy > 100000 ? 1 : 0)

/obj/machinery/atmospherics/pipeturbine/draw(datum/look/look)
	..()
	look.overlay("moto-turb", when = driven)
	look.overlay("low-turb", when = speed_band >= 1)
	look.overlay("med-turb", when = speed_band >= 2)
	look.overlay("hi-turb", when = speed_band >= 3)

/obj/machinery/atmospherics/pipeturbine/derived()
	. = ..()
	. += drawn_from(nameof(driven), nameof(speed_band))

/obj/machinery/atmospherics/pipeturbine/proc/anchor_message(datum/act/A) /*returns: path*/
	return anchored ? /datum/msg/turbine/secured : /datum/msg/turbine/unsecured

/// The wrench bolts it onto its pipes, or frees it.
/obj/machinery/atmospherics/pipeturbine/proc/anchor_toggled(datum/act/op/A) as num
	set_anchored(!anchored)

	if(anchored)
		if(dir & (NORTH|SOUTH))
			initialize_directions = EAST|WEST
		else if(dir & (EAST|WEST))
			initialize_directions = NORTH|SOUTH

		atmos_init()
		if (node1)
			node1.atmos_init()
		if (node2)
			node2.atmos_init()
		rust_register_pipe_topology()
	else
		rust_unregister_pipe_topology()
		if(node1)
			node1.disconnect(src)
			rust_release_network_wrapper(network1)
		if(node2)
			node2.disconnect(src)
			rust_release_network_wrapper(network2)

		rel_clear(src, nameof(node1))
		rel_clear(src, nameof(node2))
	reconsider()
	return OP_OK

//Goddamn copypaste from binary base class because atmospherics machinery API is not damn flexible
/obj/machinery/atmospherics/pipeturbine/get_neighbor_nodes_for_init()
	return list(node1, node2)

/obj/machinery/atmospherics/pipeturbine/atmos_init()
	if(node1 && node2)
		return

	var/node2_connect = turn(dir, -90)
	var/node1_connect = turn(dir, 90)

	for(var/obj/machinery/atmospherics/target in pipe_step(src,node1_connect))
		if(target.initialize_directions & get_dir(target,src))
			rel_set(src, nameof(node1), target)
			break

	for(var/obj/machinery/atmospherics/target in pipe_step(src,node2_connect))
		if(target.initialize_directions & get_dir(target,src))
			rel_set(src, nameof(node2), target)
			break

/obj/machinery/atmospherics/pipeturbine/return_network(obj/machinery/atmospherics/reference)
	if(reference==node1)
		return network1

	if(reference==node2)
		return network2

	return null

/obj/machinery/atmospherics/pipeturbine/reassign_network(datum/pipe_network/old_network, datum/pipe_network/new_network)
	if(network1 == old_network)
		rel_set(src, nameof(network1), new_network)
	if(network2 == old_network)
		rel_set(src, nameof(network2), new_network)

	return 1

/obj/machinery/atmospherics/pipeturbine/return_network_air(datum/pipe_network/reference)
	var/list/results /*: list(/datum/gas_mixture) */ = list()

	if(network1 == reference)
		results += air_in
	if(network2 == reference)
		results += air_out

	return results

/obj/machinery/atmospherics/pipeturbine/bind_network_air(datum/pipe_network/reference, datum/gas_mixture/network_air)
	if(network1 == reference)
		atmos_air_set(src, nameof(air_in), network_air)
	if(network2 == reference)
		atmos_air_set(src, nameof(air_out), network_air)

/obj/machinery/atmospherics/pipeturbine/detach_network_air(datum/pipe_network/reference, datum/gas_mixture/network_air, network_volume as num)
	if(network1 == reference && air_in == network_air)
		atmos_air_set(src, nameof(air_in), detached_pipenet_air(network_air, 200, network_volume))
	if(network2 == reference && air_out == network_air)
		atmos_air_set(src, nameof(air_out), detached_pipenet_air(network_air, 800, network_volume))

/obj/machinery/atmospherics/pipeturbine/disconnect(obj/machinery/atmospherics/reference)
	if(reference==node1)
		rust_release_network_wrapper(network1)
		rel_clear(src, nameof(node1))

	else if(reference==node2)
		rust_release_network_wrapper(network2)
		rel_clear(src, nameof(node2))

	return null

/obj/machinery/power/turbinemotor
	name = "motor"
	desc = "Electrogenerator. Converts rotation into power."
	icon = 'icons/obj/pipeturbine.dmi'
	icon_state = "motor"
	anchored = FALSE
	density = TRUE

	var/kin_to_el_ratio = 0.1 as num	//How much kinetic energy will be taken from turbine and converted into electricity
	var/obj/machinery/atmospherics/pipeturbine/turbine
	/// It has work each service interval: bolted, whole, on a turbine with spin to draw (reconsider(); the turbine's step asks it).
	var/converting = FALSE as num


CAPABILITIES(/obj/machinery/power/turbinemotor)
	ref_one(nameof(turbine))
	setup(PROC_REF(updateConnection))
	rotatable()
	climb()
	after_init(0, then(PROC_REF(reconsider)))
	every(MACHINE_SERVICE_INTERVAL, then(PROC_REF(motor_step)), when = nameof(converting))
	op("anchor", tool(TOOL_WRENCH), label("Wrench"), wait(0), says(PROC_REF(anchor_message)), then(PROC_REF(anchor_toggled)))

/obj/machinery/power/turbinemotor/proc/updateConnection() as null
	rel_clear(src, nameof(turbine))
	if(src.loc && anchored)
		rel_set(src, nameof(turbine), locate_within(get_step(src,dir), /obj/machinery/atmospherics/pipeturbine))
		if(!turbine)
			return
		if (turbine.broken_now() || !turbine.anchored || turn(turbine.dir,180) != dir)
			rel_clear(src, nameof(turbine))

/// Whether it has work: on a turbine with spin to draw.
/obj/machinery/power/turbinemotor/proc/reconsider(datum/act/A) as null
	updateConnection()
	set_converting(!!(anchored && !broken_now() && turbine && turbine.kin_energy >= TURBINE_MIN_KIN_ENERGY))

/// One service interval of converting its turbine's spin to power (its every(), while its turbine spins).
/obj/machinery/power/turbinemotor/proc/motor_step(datum/act/A) as null
	updateConnection()
	if(!turbine || turbine.kin_energy < TURBINE_MIN_KIN_ENERGY)
		reconsider()
		return
	var/power_generated = kin_to_el_ratio * turbine.kin_energy
	turbine.kin_energy -= power_generated
	add_avail(power_generated)

/obj/machinery/power/turbinemotor/proc/anchor_message(datum/act/A) /*returns: path*/
	return anchored ? /datum/msg/turbine/secured : /datum/msg/turbine/unsecured

/// The wrench bolts it beside its turbine, or frees it.
/obj/machinery/power/turbinemotor/proc/anchor_toggled(datum/act/op/A) as num
	set_anchored(!anchored)
	rel_clear(src, nameof(turbine))
	reconsider()
	return OP_OK

#undef TURBINE_MIN_KIN_ENERGY
