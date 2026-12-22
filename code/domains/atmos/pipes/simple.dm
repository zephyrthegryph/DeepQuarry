//
// Simple Pipes - Just a tube, maybe bent
//
/obj/machinery/atmospherics/pipe/simple
	icon = 'icons/atmos/pipes.dmi'
	icon_state = ""
	var/pipe_icon = "" as text //what kind of pipe it is and from which dmi is the icon manager getting its icons, "" for simple pipes, "hepipe" for HE pipes, "hejunction" for HE junctions
	name = "pipe"
	desc = "A one meter section of regular pipe"

	volume = ATMOS_DEFAULT_VOLUME_PIPE

	dir = SOUTH
	initialize_directions = SOUTH|NORTH

	pipe_flags = PIPING_CARDINAL_AUTONORMALIZE
	construction_type = /obj/item/pipe/binary/bendable
	pipe_state = "simple"

	var/minimum_temperature_difference = 300 as num
	var/thermal_conductivity = 0 as num //WALL_HEAT_TRANSFER_COEFFICIENT No

	alert_pressure = 55*ONE_ATMOSPHERE

	level = 1

/obj/machinery/atmospherics/pipe/simple/proc/prepare_pipe_renderer() as null

	// Pipe colors and icon states are handled by an image cache - so color and icon should
	//  be null. For mapping purposes color is defined in the object definitions.
	set_icon(null)
	set_alpha(255)

/obj/machinery/atmospherics/pipe/simple/set_leaking(new_leaking as num)
	if(leaking != !!new_leaking)
		clear_leak_gas_dependencies()
	. = ..()

/obj/machinery/atmospherics/pipe/simple/check_pressure(pressure as num)
	return ..()

/// Returns TRUE only while a physical exposure requires another timed sample.
/obj/machinery/atmospherics/pipe/proc/process_engineered_material_exposure(datum/gas_mixture/mixture) as num
	if(!mixture)
		return FALSE
	var/elapsed_seconds = material_last_exposure ? clamp(ELAPSED(src, material_last_exposure, CLOCK_WORLD) / (1 SECONDS), 0, 30) : 0
	STAMP(src, material_last_exposure, CLOCK_WORLD)
	material_service_of(src)?.schedule(0)
	var/active = FALSE
	material_liner_integrity = material_assembly_view(src).liner_integrity
	if(QDELETED(src))
		return FALSE
	var/datum/material/material = material_for_role(MATERIAL_ROLE_LINER) || engineered_material()
	var/total_moles = max(mixture.total_moles(), 0.001)
	var/plasma_moles = mixture.get_moles(/datum/gas/plasma)
	var/plasma_fraction = plasma_moles / total_moles
	if(plasma_fraction > 0.01 && elapsed_seconds > 0 && material)
		if(material.sorbed_gas() > material_sorbed_moles && plasma_moles > 0)
			var/captured = min(plasma_moles, material.sorbed_gas() - material_sorbed_moles, elapsed_seconds * 0.1)
			var/energy_before = mixture.thermal_energy()
			mixture.adjust_moles(/datum/gas/plasma, -captured)
			material_sorbed_moles += captured
			material_sorbed_thermal_energy += max(0, energy_before - mixture.thermal_energy())
			active = material_sorbed_moles < material.sorbed_gas()
	return active

/obj/machinery/atmospherics/pipe/simple/init_dir()
	switch(dir)
		if(SOUTH)
			initialize_directions = SOUTH|NORTH
		if(NORTH)
			initialize_directions = SOUTH|NORTH
		if(EAST)
			initialize_directions = EAST|WEST
		if(WEST)
			initialize_directions = EAST|WEST
		if(NORTHEAST)
			initialize_directions = NORTH|EAST
		if(NORTHWEST)
			initialize_directions = NORTH|WEST
		if(SOUTHEAST)
			initialize_directions = SOUTH|EAST
		if(SOUTHWEST)
			initialize_directions = SOUTH|WEST

/obj/machinery/atmospherics/pipe/simple/proc/normalize_dir() as null
	if(dir==3)
		set_dir(1)
	else if(dir==12)
		set_dir(4)

/obj/machinery/atmospherics/pipe/simple/pipeline_expansion()
	return list(node1, node2)

/obj/machinery/atmospherics/pipe/simple/change_color(new_color as text)
	..()
	//for updating connected atmos device pipes (i.e. vents, manifolds, etc)
	if(node1)
		node1.update_underlays()
	if(node2)
		node2.update_underlays()

/obj/machinery/atmospherics/pipe/simple/draw(datum/look/look)
	..()
	look.set_alpha(255)
	draw_pipe(look)

/// Its pipe sprite: intact, or exposed at the ends with no neighbour (a universal adapter draws its own).
/obj/machinery/atmospherics/pipe/simple/proc/draw_pipe(datum/look/look) as null
	if(node1 && node2)
		look.overlay(GLOB.icon_manager.get_atmos_icon("pipe", , pipe_color, "[pipe_icon]intact[icon_connect_type]"))
	else
		look.overlay(GLOB.icon_manager.get_atmos_icon("pipe", , pipe_color, "[pipe_icon]exposed[node1?1:0][node2?1:0][icon_connect_type]"))

/obj/machinery/atmospherics/pipe/simple/derived()
	. = ..()
	. += drawn_from(nameof(pipe_color), nameof(icon_connect_type))

/obj/machinery/atmospherics/pipe/simple/update_underlays()
	return

/obj/machinery/atmospherics/pipe/simple/atmos_init()
	normalize_dir()
	var/node1_dir
	var/node2_dir

	for(var/direction in GLOB.cardinal)
		if(direction&initialize_directions)
			if (!node1_dir)
				node1_dir = direction
			else if (!node2_dir)
				node2_dir = direction

	// Stored neighbours (pipe_step()), never a turf a dock seam resolves to: door density never decides pipe connectivity.
	for(var/obj/machinery/atmospherics/target in pipe_step(src, node1_dir))
		if(can_be_node(target, 1))
			rel_set(src, nameof(node1), target)
			break
	for(var/obj/machinery/atmospherics/target in pipe_step(src, node2_dir))
		if(can_be_node(target, 2))
			rel_set(src, nameof(node2), target)
			break

	if(!node1 && !node2)
		spent(src)
		return

	var/turf/T = loc
	if(level == 1 && !T.is_plating()) hide(1)
	handle_leaking()

/obj/machinery/atmospherics/pipe/simple/disconnect(obj/machinery/atmospherics/reference)
	if(reference == node1)
		if(istype(node1, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node1))

	if(reference == node2)
		if(istype(node2, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node2))

	handle_leaking()

	return null

/// An open end leaks; an end joined to a pipe across a dock seam (rust_dock_joined()) is not open.
/obj/machinery/atmospherics/pipe/simple/handle_leaking()
	if(((node1 && node2) || ((node1 || node2) && rust_dock_joined())) && !damaged_leak)
		set_leaking(FALSE)
	else
		set_leaking(TRUE)

/obj/machinery/atmospherics/pipe/simple/visible
	icon_state = "intact"
	level = 2

/obj/machinery/atmospherics/pipe/simple/visible/scrubbers
	name = "Scrubbers pipe"
	desc = "A one meter section of scrubbers pipe"
	icon_state = "intact-scrubbers"
	connect_types = CONNECT_TYPE_SCRUBBER
	piping_layer = PIPING_LAYER_SCRUBBER
	layer = PIPES_SCRUBBER_LAYER
	icon_connect_type = "-scrubbers"
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/simple/visible/supply
	name = "Air supply pipe"
	desc = "A one meter section of supply pipe"
	icon_state = "intact-supply"
	connect_types = CONNECT_TYPE_SUPPLY
	piping_layer = PIPING_LAYER_SUPPLY
	layer = PIPES_SUPPLY_LAYER
	icon_connect_type = "-supply"
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/simple/visible/fuel
	name = "Fuel pipe"
	desc = "A one meter section of fuel pipe"
	icon_state = "intact-fuel"
	connect_types = CONNECT_TYPE_FUEL
	piping_layer = PIPING_LAYER_FUEL
	layer = PIPES_FUEL_LAYER
	icon_connect_type = "-fuel"
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/simple/visible/aux
	name = "Aux pipe"
	desc = "A one meter section of aux pipe"
	icon_state = "intact-aux"
	connect_types = CONNECT_TYPE_AUX
	piping_layer = PIPING_LAYER_AUX
	layer = PIPES_AUX_LAYER
	icon_connect_type = "-aux"
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/simple/visible/yellow
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/simple/visible/cyan
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/simple/visible/green
	color = PIPE_COLOR_GREEN

/obj/machinery/atmospherics/pipe/simple/visible/black
	color = PIPE_COLOR_BLACK

/obj/machinery/atmospherics/pipe/simple/visible/red
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/simple/visible/blue
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/simple/visible/purple
	color = PIPE_COLOR_PURPLE

/obj/machinery/atmospherics/pipe/simple/hidden
	icon_state = "intact"
	level = 1
	alpha = 128		//set for the benefit of mapping - this is reset to opaque when the pipe is spawned in game

/obj/machinery/atmospherics/pipe/simple/hidden/scrubbers
	name = "Scrubbers pipe"
	desc = "A one meter section of scrubbers pipe"
	icon_state = "intact-scrubbers"
	connect_types = CONNECT_TYPE_SCRUBBER
	piping_layer = PIPING_LAYER_SCRUBBER
	layer = PIPES_SCRUBBER_LAYER
	icon_connect_type = "-scrubbers"
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/simple/hidden/supply
	name = "Air supply pipe"
	desc = "A one meter section of supply pipe"
	icon_state = "intact-supply"
	connect_types = CONNECT_TYPE_SUPPLY
	piping_layer = PIPING_LAYER_SUPPLY
	layer = PIPES_SUPPLY_LAYER
	icon_connect_type = "-supply"
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/simple/hidden/fuel
	name = "Fuel pipe"
	desc = "A one meter section of fuel pipe"
	icon_state = "intact-fuel"
	connect_types = CONNECT_TYPE_FUEL
	piping_layer = PIPING_LAYER_FUEL
	layer = PIPES_FUEL_LAYER
	icon_connect_type = "-fuel"
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/simple/hidden/aux
	name = "Aux pipe"
	desc = "A one meter section of aux pipe"
	icon_state = "intact-aux"
	connect_types = CONNECT_TYPE_AUX
	piping_layer = PIPING_LAYER_AUX
	layer = PIPES_AUX_LAYER
	icon_connect_type = "-aux"
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/simple/hidden/yellow
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/simple/hidden/cyan
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/simple/hidden/green
	color = PIPE_COLOR_GREEN

/obj/machinery/atmospherics/pipe/simple/hidden/black
	color = PIPE_COLOR_BLACK

/obj/machinery/atmospherics/pipe/simple/hidden/red
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/simple/hidden/blue
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/simple/hidden/purple
	color = PIPE_COLOR_PURPLE

/obj/machinery/atmospherics/pipe/simple/insulated
	icon = 'icons/obj/atmospherics/red_pipe.dmi'
	icon_state = "intact"

	construction_type = /obj/item/pipe/binary/bendable
	pipe_state = "insulated"

	minimum_temperature_difference = 10000
	thermal_conductivity = 0
	maximum_pressure = 1000*ONE_ATMOSPHERE
	fatigue_pressure = 900*ONE_ATMOSPHERE
	alert_pressure = 900*ONE_ATMOSPHERE

	level = 2

CAPABILITIES(/obj/machinery/atmospherics/pipe/simple)
	setup(PROC_REF(prepare_pipe_renderer), early = TRUE) // the renderer's icon is set before the chain reads the sprite
