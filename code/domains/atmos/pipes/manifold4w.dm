//
// 4-Way Manifold Pipes - 4 way "cross" junction
//
/obj/machinery/atmospherics/pipe/manifold4w
	icon = 'icons/atmos/manifold.dmi'
	icon_state = ""
	name = "4-way pipe manifold"
	desc = "A manifold composed of regular pipes"

	volume = ATMOS_DEFAULT_VOLUME_PIPE * 2

	dir = SOUTH
	initialize_directions = NORTH|SOUTH|EAST|WEST

	construction_type = /obj/item/pipe/quaternary
	pipe_state = "manifold4w"

	var/obj/machinery/atmospherics/node3
	var/obj/machinery/atmospherics/node4

	level = 1

CAPABILITIES(/obj/machinery/atmospherics/pipe/manifold4w)
	setup(PROC_REF(prepare_pipe_renderer), early = TRUE) // the renderer's icon is set before the chain reads the sprite
	ref_one(nameof(node3))
	ref_one(nameof(node4))

/obj/machinery/atmospherics/pipe/manifold4w/proc/prepare_pipe_renderer() as null
	set_alpha(255)
	set_icon(null)

/obj/machinery/atmospherics/pipe/manifold4w/pipeline_expansion()
	return list(node1, node2, node3, node4)

/obj/machinery/atmospherics/pipe/manifold4w/disconnect(obj/machinery/atmospherics/reference)
	if(reference == node1)
		if(istype(node1, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node1))

	if(reference == node2)
		if(istype(node2, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node2))

	if(reference == node3)
		if(istype(node3, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node3))

	if(reference == node4)
		if(istype(node4, /obj/machinery/atmospherics/pipe))
			rust_invalidate_pipeline_wrapper(parent)
		rel_clear(src, nameof(node4))

	handle_leaking()

	..()

/obj/machinery/atmospherics/pipe/manifold4w/handle_leaking()
	if(node1 && node2 && node3 && node4)
		set_leaking(FALSE)
	else
		set_leaking(TRUE)

/obj/machinery/atmospherics/pipe/manifold4w/change_color(new_color as text)
	..()
	//for updating connected atmos device pipes (i.e. vents, manifolds, etc)
	if(node1)
		node1.update_underlays()
	if(node2)
		node2.update_underlays()
	if(node3)
		node3.update_underlays()
	if(node4)
		node4.update_underlays()

/obj/machinery/atmospherics/pipe/manifold4w/draw(datum/look/look)
	..()
	look.set_alpha(255)
	look.overlay(GLOB.icon_manager.get_atmos_icon("manifold", , pipe_color, "4way" + icon_connect_type))
	look.overlay(GLOB.icon_manager.get_atmos_icon("manifold", , , "clamps_4way" + icon_connect_type))

/obj/machinery/atmospherics/pipe/manifold4w/derived()
	. = ..()
	. += drawn_from(nameof(pipe_color), nameof(icon_connect_type))

/// The pipe stubs toward its neighbours (a look has no underlays): rebuilt when a neighbour or the floor over it changes.
/obj/machinery/atmospherics/pipe/manifold4w/update_underlays()
	..()
	underlays.Cut()

	var/turf/T = get_turf(src)
	// Take advantage of the fact that our nodes are *always* in the same directions (see atmos_init())
	add_underlay(T, node1, NORTH, icon_connect_type)
	add_underlay(T, node2, SOUTH, icon_connect_type)
	add_underlay(T, node3, EAST, icon_connect_type)
	add_underlay(T, node4, WEST, icon_connect_type)

/obj/machinery/atmospherics/pipe/manifold4w/hide(i as num)
	..()
	update_underlays()

/obj/machinery/atmospherics/pipe/manifold4w/atmos_init()

	for(var/obj/machinery/atmospherics/target in pipe_step(src, NORTH))
		if (can_be_node(target, 1))
			rel_set(src, nameof(node1), target)
			break

	for(var/obj/machinery/atmospherics/target in pipe_step(src, SOUTH))
		if (can_be_node(target, 2))
			rel_set(src, nameof(node2), target)
			break

	for(var/obj/machinery/atmospherics/target in pipe_step(src, EAST))
		if (can_be_node(target, 3))
			rel_set(src, nameof(node3), target)
			break

	for(var/obj/machinery/atmospherics/target in pipe_step(src, WEST))
		if (can_be_node(target, 4))
			rel_set(src, nameof(node4), target)
			break

	if(!node1 && !node2 && !node3 && !node4)
		spent(src)
		return

	var/turf/T = get_turf(src)
	if(level == 1 && !T.is_plating()) hide(1)
	handle_leaking()

/obj/machinery/atmospherics/pipe/manifold4w/visible
	icon_state = "map_4way"
	level = 2

/obj/machinery/atmospherics/pipe/manifold4w/visible/scrubbers
	name="4-way scrubbers pipe manifold"
	desc = "A manifold composed of scrubbers pipes"
	icon_state = "map_4way-scrubbers"
	connect_types = CONNECT_TYPE_SCRUBBER
	piping_layer = PIPING_LAYER_SCRUBBER
	layer = PIPES_SCRUBBER_LAYER
	icon_connect_type = "-scrubbers"
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/manifold4w/visible/supply
	name="4-way air supply pipe manifold"
	desc = "A manifold composed of supply pipes"
	icon_state = "map_4way-supply"
	connect_types = CONNECT_TYPE_SUPPLY
	piping_layer = PIPING_LAYER_SUPPLY
	layer = PIPES_SUPPLY_LAYER
	icon_connect_type = "-supply"
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/manifold4w/visible/fuel
	name="4-way fuel pipe manifold"
	desc = "A manifold composed of fuel pipes"
	icon_state = "map_4way-fuel"
	connect_types = CONNECT_TYPE_FUEL
	piping_layer = PIPING_LAYER_FUEL
	layer = PIPES_FUEL_LAYER
	icon_connect_type = "-fuel"
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/manifold4w/visible/aux
	name="4-way aux pipe manifold"
	desc = "A manifold composed of aux pipes"
	icon_state = "map_4way-aux"
	connect_types = CONNECT_TYPE_AUX
	piping_layer = PIPING_LAYER_AUX
	layer = PIPES_AUX_LAYER
	icon_connect_type = "-aux"
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/manifold4w/visible/yellow
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/manifold4w/visible/cyan
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/manifold4w/visible/green
	color = PIPE_COLOR_GREEN

/obj/machinery/atmospherics/pipe/manifold4w/visible/black
	color = PIPE_COLOR_BLACK

/obj/machinery/atmospherics/pipe/manifold4w/visible/red
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/manifold4w/visible/blue
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/manifold4w/visible/purple
	color = PIPE_COLOR_PURPLE

/obj/machinery/atmospherics/pipe/manifold4w/hidden
	icon_state = "map_4way"
	level = 1
	alpha = 128		//set for the benefit of mapping - this is reset to opaque when the pipe is spawned in game

/obj/machinery/atmospherics/pipe/manifold4w/hidden/scrubbers
	name="4-way scrubbers pipe manifold"
	desc = "A manifold composed of scrubbers pipes"
	icon_state = "map_4way-scrubbers"
	connect_types = CONNECT_TYPE_SCRUBBER
	piping_layer = PIPING_LAYER_SCRUBBER
	layer = PIPES_SCRUBBER_LAYER
	icon_connect_type = "-scrubbers"
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/manifold4w/hidden/supply
	name="4-way air supply pipe manifold"
	desc = "A manifold composed of supply pipes"
	icon_state = "map_4way-supply"
	connect_types = CONNECT_TYPE_SUPPLY
	piping_layer = PIPING_LAYER_SUPPLY
	layer = PIPES_SUPPLY_LAYER
	icon_connect_type = "-supply"
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/manifold4w/hidden/fuel
	name="4-way fuel pipe manifold"
	desc = "A manifold composed of fuel pipes"
	icon_state = "map_4way-fuel"
	connect_types = CONNECT_TYPE_FUEL
	piping_layer = PIPING_LAYER_FUEL
	layer = PIPES_FUEL_LAYER
	icon_connect_type = "-fuel"
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/manifold4w/hidden/aux
	name="4-way aux pipe manifold"
	desc = "A manifold composed of aux pipes"
	icon_state = "map_4way-aux"
	connect_types = CONNECT_TYPE_AUX
	piping_layer = PIPING_LAYER_AUX
	layer = PIPES_AUX_LAYER
	icon_connect_type = "-aux"
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/manifold4w/hidden/yellow
	color = PIPE_COLOR_YELLOW

/obj/machinery/atmospherics/pipe/manifold4w/hidden/cyan
	color = PIPE_COLOR_CYAN

/obj/machinery/atmospherics/pipe/manifold4w/hidden/green
	color = PIPE_COLOR_GREEN

/obj/machinery/atmospherics/pipe/manifold4w/hidden/black
	color = PIPE_COLOR_BLACK

/obj/machinery/atmospherics/pipe/manifold4w/hidden/red
	color = PIPE_COLOR_RED

/obj/machinery/atmospherics/pipe/manifold4w/hidden/blue
	color = PIPE_COLOR_BLUE

/obj/machinery/atmospherics/pipe/manifold4w/hidden/purple
	color = PIPE_COLOR_PURPLE



