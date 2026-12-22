/**
 * Datum which describes a theme and replaces turfs and objects in specified locations to match that theme
 */
/datum/dimension_theme
	/// Human readable name of the theme
	var/name = "Unnamed Theme" as text
	/// An icon to display to represent the theme
	var/icon = 'icons/obj/stacks.dmi'
	/// Icon state to use to represent the theme
	var/icon_state as text|null
	/// Typepath of custom material to use for objects.
	var/material = null //: path /datum/material|null
	/// Sound to play when transforming a tile
	var/sound = SFX_EFFECTS_BLIND as text
	/// Weighted list of turfs to replace the floor with.
	var/list/replace_floors //: list(path = num)
	/// Typepath of turf to replace walls with.
	var/replace_walls = /turf/simulated/wall //: path
	/// List of random spawns to place in completely open turfs
	var/list/random_spawns //: list(path = num)
	/// Prob of placing a random spawn in a completely open turf
	var/random_spawn_chance = 0 as num
	/// Colour to recolour windows with, replaced by material colour if material was specified.
	var/window_colour = "#ffffff" as text

/// List of weighted lists for object replacement. Key is an original typepath, value is a weighted list of typepaths to replace it with.
TYPE_TABLE_DECLARE(/datum/dimension_theme, dimension_replace_objs, list( \
		/obj/structure/bed/chair = list(/obj/structure/bed/chair = 1), \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock = 1, /obj/machinery/door/airlock/glass = 1), \
		/obj/structure/table = list(/obj/structure/table = 1), \
		/obj/structure/toilet = list(/obj/structure/toilet = 1) \
	))

/datum/dimension_theme/New()
	if(material)
		var/datum/material/using_mat = GET_MATERIAL_REF(material)
		window_colour = text_or_null(using_mat.icon_colour)

/**
 * Applies themed transformation to the provided turf.
 *
 * Arguments
 * * affected_turf - Turf to transform.
 * * skip_sound - If the sound shouldn't be played.
 * * show_effect - if the temp visual effect should be shown.
 */
/datum/dimension_theme/proc/apply_theme(turf/affected_turf, skip_sound = FALSE as num, show_effect = FALSE as num, reinforced = FALSE as num) as null
	if(!replace_turf(affected_turf, reinforced))
		return
	if(!skip_sound)
		playsound(affected_turf, sound, 100, TRUE)
	if(show_effect)
		new /obj/effect/temp_visual/transmute_tile_flash(affected_turf)
	for(var/obj/object in turf_contents_of_type(affected_turf, /obj))
		replace_object(object)
	if(length(random_spawns) && prob(random_spawn_chance))
		var/random_spawn_picked = pick(random_spawns)
		new random_spawn_picked(affected_turf)

/datum/dimension_theme/proc/can_convert(turf/affected_turf) as num
	if(turf_indestructible(affected_turf))
		return FALSE
	if(isspace(affected_turf))
		return FALSE
	if(isfloorturf(affected_turf))
		if(istype(get_area(affected_turf), /area/holodeck))
			return FALSE
		return replace_floors.len > 0
	if(iswall(affected_turf))
		return TRUE
	return FALSE

/datum/dimension_theme/proc/replace_turf(turf/affected_turf, reinforced = TRUE as num) as num
	PROTECTED_PROC(TRUE)

	if(isfloorturf(affected_turf))
		if(istype(get_area(affected_turf), /area/holodeck) || istype(get_area(affected_turf), /area/crew_quarters))
			return FALSE
		return transform_floor(affected_turf)

	if(!iswall(affected_turf))
		return FALSE

	var/turf/simulated/wall/thewall = affected_turf
	if(thewall.reinf_material && !reinforced)
		return FALSE

	thewall.ChangeTurf(replace_walls)
	return TRUE

/**
 * Replaces the provided floor turf with a different one.
 *
 * Arguments
 * * affected_floor - Floor turf to transform.
 */
/datum/dimension_theme/proc/transform_floor(turf/affected_floor) as num
	PROTECTED_PROC(TRUE)

	if(replace_floors.len == 0)
		return FALSE
	affected_floor.ChangeTurf(pick_weight(replace_floors))

	return TRUE

/**
 * Replaces the provided object with a different one.
 *
 * Arguments
 * * object - Object to replace.
 */
/datum/dimension_theme/proc/replace_object(obj/object) as null
	PROTECTED_PROC(TRUE)

	if(istype(object, /obj/structure/window) && window_colour)
		object.set_color(window_colour)
		return

	if(istype(object, /obj/structure/table) && material)
		var/obj/structure/table/table = object
		table.set_layers(material, table.reinforced())
		table.refresh_layers()
		return

	if(istype(object, /obj/machinery/light))
		var/obj/machinery/light/light = object
		light.brightness_color = window_colour
		light.brightness_color_ns = window_colour
		set_glow(light, GLOW(0, null, null))
		light.refresh_light()

	var/replace_path = get_replacement_object_typepath(object)
	if(!replace_path)
		return
	var/obj/new_object = new replace_path(object.loc)
	if(istype(object, /obj/machinery/door/airlock))
		if(istype(new_object, /obj/machinery/door/airlock))
			var/obj/machinery/door/airlock/airlock = object
			var/obj/machinery/door/airlock/new_airlock = new_object
			new_airlock.set_req_one_access(airlock.req_one_access?.Copy())
			set_bolted(new_airlock, is_bolted(airlock), TRUE)
			if(istype(object, /obj/machinery/door/airlock/multi_tile))
				for(var/turf/location in object.locs)
					if(location == object.loc)
						continue
					var/obj/machinery/door/airlock/long_airlock = new replace_path(location)
					long_airlock.set_req_one_access(airlock.req_one_access?.Copy())
					set_bolted(long_airlock, is_bolted(airlock), TRUE)
					long_airlock.name = airlock.name
		new_object.name = object.name
	spent(object)

/**
 * Returns the typepath of an object to replace the provided object.
 *
 * Arguments
 * * object - Object to transform.
 */
/datum/dimension_theme/proc/get_replacement_object_typepath(obj/object) /*returns: path*/
	PROTECTED_PROC(TRUE)

	for(var/type in TYPE_TABLE_GET(src, dimension_replace_objs))
		if(istype(object, type))
			return pick_weight(TYPE_TABLE_GET(src, dimension_replace_objs)[type])

/datum/dimension_theme/gold
	name = "Gold"
	icon_state = "sheet-gold_2"
	material = /datum/material/gold
	replace_floors = list(/turf/simulated/floor/tiled/material/gold = 1)
	replace_walls = /turf/simulated/wall/gold

TYPE_TABLE(/datum/dimension_theme/gold, dimension_replace_objs, list( \
		/obj/structure/bed/chair = list(/obj/structure/bed/chair = 1), \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock/gold = 1), \
		/obj/structure/table = list(/obj/structure/table/gold = 1), \
		/obj/structure/toilet = list(/obj/structure/toilet = 1) \
	))

/datum/dimension_theme/radioactive
	name = "Radioactive"
	icon_state = "sheet-uranium_2"
	material = /datum/material/uranium
	replace_floors = list(/turf/simulated/floor/tiled/material/uranium = 1)
	replace_walls = /turf/simulated/wall/uranium
	sound = SFX_ITEMS_WELDER

TYPE_TABLE(/datum/dimension_theme/radioactive, dimension_replace_objs, list( \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock/uranium = 1), \
	))

/datum/dimension_theme/wood
	name = "Wood"
	icon_state = "sheet-plank"
	material = /datum/material/wood
	replace_floors = list(/turf/simulated/floor/wood = 1)
	replace_walls = /turf/simulated/wall/wood

TYPE_TABLE(/datum/dimension_theme/wood, dimension_replace_objs, list( \
		/obj/structure/bed/chair = list(/obj/structure/bed/chair/wood = 1), \
		/obj/machinery/door/airlock = list(/obj/structure/simple_door/wood = 1), \
		/obj/structure/table = list(/obj/structure/table/woodentable = 1) \
	))
/datum/dimension_theme/natural
	name = "Natural"
	icon = 'icons/obj/plants.dmi'
	icon_state = "plant-24"
	window_colour = "#0b8011ff"
	replace_floors = list(/turf/simulated/floor/grass = 1)
	replace_walls = /turf/simulated/wall/wood
	random_spawns = list(
		/obj/structure/flora/grass/green = 3,
		/obj/structure/flora/bush = 3,
		/mob/living/simple_mob/vore/bee = 1,
		)
	random_spawn_chance = 10

TYPE_TABLE(/datum/dimension_theme/natural, dimension_replace_objs, list( \
		/obj/structure/bed/chair = list(/obj/structure/bed/chair/wood = 3, /obj/structure/bed/chair/wood/wings = 1), \
		/obj/machinery/door/airlock = list(/obj/structure/simple_door/wood = 1), \
		/obj/structure/table = list(/obj/structure/table/woodentable = 1) \
	))

/datum/dimension_theme/phoron
	name = "Phoron"
	icon_state = "sheet-phoron_2"
	material = /datum/material/phoron
	replace_floors = list(/turf/simulated/floor/tiled/material/phoron = 1)
	replace_walls = /turf/simulated/wall/phoron

TYPE_TABLE(/datum/dimension_theme/phoron, dimension_replace_objs, list( \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock/phoron = 1), \
	))

/datum/dimension_theme/glass
	name = "Glass"
	icon_state = "sheet-glass_2"
	material = /datum/material/glass
	replace_floors = list(/turf/simulated/floor/glass = 1)
	replace_walls = /turf/simulated/wall/glass

TYPE_TABLE(/datum/dimension_theme/glass, dimension_replace_objs, list( \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock/glass = 1), \
		/obj/structure/table = list(/obj/structure/table/glass = 1) \
	))

/datum/dimension_theme/snow
	name = "Snow"
	icon_state = "sheet-snow_2"
	material = /datum/material/snowbrick
	replace_floors = list(/turf/simulated/floor/snow = 10, /turf/simulated/floor/outdoors/ice = 1)
	replace_walls = /turf/simulated/wall/snowbrick

TYPE_TABLE(/datum/dimension_theme/snow, dimension_replace_objs, list( \
		/obj/machinery/door/airlock = list(/obj/structure/simple_door/snowbrick = 1), \
	))

/datum/dimension_theme/diamond
	name = "Diamond"
	icon_state = "sheet-diamond"
	material = /datum/material/diamond
	replace_floors = list(/turf/simulated/floor/tiled/material/diamond = 1)
	replace_walls = /turf/simulated/wall/diamond

TYPE_TABLE(/datum/dimension_theme/diamond, dimension_replace_objs, list( \
		/obj/machinery/door/airlock = list(/obj/machinery/door/airlock/diamond = 1) \
	))

CAPABILITIES(/datum/dimension_theme)
	per_type(nameof(replace_floors), PROC_REF(build_replace_floors), copy_on_write = TRUE)

/datum/dimension_theme/proc/build_replace_floors() as /list /*returns: list(path = num)*/
	return list(/turf/simulated/floor/tiled = 1)
