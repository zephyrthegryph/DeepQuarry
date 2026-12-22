/**
 * To map these, place down a /obj/effect/fancy_shuttle on the map and lay down /turf/simulated/wall/fancy_shuttle
 * everywhere that is included in the sprite. Up to you if you want to make some opacity=FALSE or density=FALSE
 * Set a matching fancy_shuttle_tag on your walls and on the /obj/effect/fancy_shuttle. Make sure it's unique.
 *
 * If you want flooring to look like the shuttle flooring, put /obj/effect/floor_decal/fancy_shuttle on all of it.
 * You can add your own decals on top of that. Just make sure to put the fancy_shuttle decal lowest.
 * Also set the same tag as your /obj/effect/fancy_shuttle on the decals.
 */

GLOBAL_LIST_EMPTY(fancy_shuttles) //: list(text = tuple(/icon, num, num, /file))

/// What a wall or window of tag `tag` needs of its helper, as data: list(icon, x, y, split_file), or null. The helper registers it while the map loads, before any wall
/// can draw (it initializes immediately), and it is never replaced, so a look that reads it has nothing to subscribe to (PROC_SUMMARY: no entity state).
PROC_SUMMARY(/proc/fancy_shuttle_helper)
/proc/fancy_shuttle_helper(tag as text) as /list /*returns: tuple(/icon, num, num, /file)*/
	return GLOB.fancy_shuttles[tag]
/**
 * Generic shuttle
 * North facing: W:5, H:9
 */
/obj/effect/fancy_shuttle
	name = "shuttle wall decorator"
	icon = 'icons/turf/fancy_shuttles/generic_preview.dmi'
	icon_state = "walls"
	plane = TURF_PLANE
	layer = ABOVE_TURF_LAYER
	invisibility = INVISIBILITY_MAXIMUM
	alpha = 90 // so you can see it a bit easier on the map if you placed walls properly
	var/split_file = 'icons/turf/fancy_shuttles/generic.dmi'
	var/icon/split_icon
	var/fancy_shuttle_tag //: text|null

INITIALIZE_IMMEDIATE(/obj/effect/fancy_shuttle) // initializes at once so the walls can grab what it registers

CAPABILITIES(/obj/effect/fancy_shuttle)
	setup(PROC_REF(register_helper), mapload = TRUE)

/// A helper with no tag is deleted; the rest register their icon for the walls and windows of their tag (setup hook).
/obj/effect/fancy_shuttle/proc/register_helper(mapload as num) as num
	if(!fancy_shuttle_tag)
		log_mapping("## ERROR Fancy shuttle with no tag at [x],[y],[z]! Type is: [type]")
		return INITIALIZE_HINT_QDEL
	split_icon = icon(split_file, null, dir)
	// What the walls need, as data (no reference to the helper): tag -> list(icon, x, y, split_file).
	GLOB.fancy_shuttles[fancy_shuttle_tag] = list(split_icon, x, y, split_file)

/obj/effect/fancy_shuttle_floor_preview
	name = "shuttle floor preview"
	icon = 'icons/turf/fancy_shuttles/generic_preview.dmi'
	icon_state = "floors"
	plane = PLATING_PLANE
	layer = DISPOSAL_LAYER
	alpha = 90

// A mapping preview only: discarded at map time.
CAPABILITIES(/obj/effect/fancy_shuttle_floor_preview)
	map_resolver(GLOBAL_PROC_REF(map_resolve_discard))

// Only icon changes are damage
/turf/simulated/wall/fancy_shuttle
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "hull"
	wall_masks = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	var/mutable_appearance/under_MA
	var/mutable_appearance/under_EM
	var/fancy_shuttle_tag //: text|null

// Reinforced hull steel
TYPE_TABLE(/turf/simulated/wall/fancy_shuttle, wall_forced_materials, list(MAT_STEELHULL, MAT_STEELHULL, MAT_STEELHULL))


/turf/simulated/wall/fancy_shuttle/pre_translate_A(turf/B)
	. = ..()
	remove_underlay()

/turf/simulated/wall/fancy_shuttle/post_translate_B(turf/A)
	apply_underlay()
	return ..()

// No girders, and Eris plating
/turf/simulated/wall/fancy_shuttle/dismantle_wall(devastated as num, explode as num, no_product as num)

	play_sfx(src, SFX_ITEMS_WELDER)
	if(!no_product && !devastated)
		material.place_dismantled_product(src)
		if (!reinf_material)
			material.place_dismantled_product(src)

	clear_plants()
	rel_set(src, nameof(material), get_material_by_name("placeholder"))
	set_reinf_material(null)
	girder_material = null

	ChangeTurf(/turf/simulated/floor/plating/eris/under)

/turf/simulated/wall/fancy_shuttle/proc/remove_underlay() as null
	if(under_MA)
		underlays -= under_MA
		under_MA = null
	if(under_EM)
		underlays -= under_EM
		under_EM = null

/turf/simulated/wall/fancy_shuttle/proc/apply_underlay() as null
	remove_underlay()

	var/turf/path /*: path /turf */ = get_base_turf_by_area(src) || /turf/space

	var/do_plane = null
	var/do_state = initial(path.icon_state)
	var/do_icon = initial(path.icon)
	if(ispath(path, /turf/space))
		do_plane = SPACE_PLANE
		do_state = "white"

		under_EM = mutable_appearance('icons/turf/space.dmi', "white", plane = PLANE_O_LIGHTING_VISUAL)
		under_EM.filters = filter(type = "alpha", icon = icon(src.icon, src.icon_state), flags = MASK_INVERSE)

	under_MA = mutable_appearance(do_icon, do_state, layer = src.layer-0.02, plane = do_plane)
	underlays += under_MA
	if(under_EM)
		underlays += under_EM

CAPABILITIES(/turf/simulated/wall/fancy_shuttle)
	after_init(0, then(PROC_REF(helper_check)))

/// Reports a tagged wall whose helper is not there (the helper is made very early, so every wall of the load can find it).
/turf/simulated/wall/fancy_shuttle/proc/helper_check(datum/act/timer/A) as null
	if(fancy_shuttle_tag && !fancy_shuttle_helper(fancy_shuttle_tag))
		WARNING("Fancy shuttle wall at [x],[y],[z] couldn't locate a helper with tag [fancy_shuttle_tag]")

// Trust me, this is WAY faster than the normal wall overlays shenanigans, don't worry about performance
/turf/simulated/wall/fancy_shuttle/look_parts(datum/look/look)
	if(fancy_shuttle_tag) // after a shuttle jump it won't be set anymore, but the shuttle jump proc will set our icon and state
		var/list/helper /*: tuple(/icon, num, num, /file) */ = fancy_shuttle_helper(fancy_shuttle_tag)
		if(!helper)
			return
		look.set_icon(helper[1])
		look.state("walls [x - helper[2]],[y - helper[3]]")

	look.effect(PROC_REF(apply_underlay))

	if(damage_step)
		look.overlay(damage_overlay_of(damage_step))

/turf/simulated/wall/fancy_shuttle/update_connections()
	return

/turf/simulated/wall/fancy_shuttle/accepts_glow()
	return FALSE

/obj/effect/floor_decal/fancy_shuttle
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "fancy_shuttle"
	layer = DECAL_LAYER-1
	var/fancy_shuttle_tag //: text|null

CAPABILITIES(/obj/effect/floor_decal/fancy_shuttle)
	configure(map_resolver(GLOBAL_PROC_REF(resolve_fancy_shuttle_decal), reads = list("fancy_shuttle_tag")))

/// The map resolver of fancy shuttle floors: cuts this tile's piece out of the helper's split icon,
/// once the load is in place (the helper may be loaded after the decal).
/proc/resolve_fancy_shuttle_decal(atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	map_resolve_later(GLOBAL_PROC_REF(fancy_shuttle_decal_resolve), get_turf(loc), path, varedits)
	return TRUE

/proc/fancy_shuttle_decal_resolve(turf/T, path, list/varedits /*: record(fancy_shuttle_tag = text|null) */) as null
	var/obj/effect/floor_decal/fancy_shuttle/P = path
	var/tag = MAP_VAR(P, varedits, fancy_shuttle_tag)
	var/list/helper /*: tuple(/icon, num, num, /file) */ = fancy_shuttle_helper(tag)
	if(!helper || !T)
		WARNING("Fancy shuttle floor decal at [T?.x],[T?.y],[T?.z] couldn't locate a helper with tag [tag]")
		return
	fancy_shuttle_decal_apply(helper, T, path, varedits)

/proc/fancy_shuttle_decal_apply(list/helper /*: tuple(/icon, num, num, /file) */, turf/T, path, list/varedits /*: record(dir = num|null, color = text|list(num)|null, alpha = num|null) */) as null
	var/obj/effect/floor_decal/fancy_shuttle/P = path
	floor_decal_apply(T, helper[1], "floors [T.x - helper[2]],[T.y - helper[3]]", MAP_VAR(P, varedits, dir), \
		MAP_VAR(P, varedits, color), MAP_VAR(P, varedits, alpha), BUILTIN_DECAL_LAYER, "-[helper[4]]")

/**
 * Shuttle Glass
 */
//NEW GLASS
/obj/structure/window/fancy_shuttle
	name = "shuttle window"
	desc = "It looks rather strong. Might take a few good hits to shatter it."
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "hull_window"
	density = TRUE
	fulltile = TRUE
	max_integrity = 60
	reinf = 1
	force_threshold = 7
	var/fancy_shuttle_tag //: text|null

/// The sprite of this window out of its helper's sheet, set once the helper is looked up after init (a shuttle jump sets the icon and state itself).
/obj/structure/window/fancy_shuttle/var/fancy_walls_icon //: /icon|text|null
/obj/structure/window/fancy_shuttle/var/fancy_walls_state as text|null

CAPABILITIES(/obj/structure/window/fancy_shuttle)
	after_init(0, then(PROC_REF(settle_fancy_state)))

/// Takes this window's place on the helper's sheet: the sheet and the state named by where the window stands from the helper.
/obj/structure/window/fancy_shuttle/proc/settle_fancy_state(datum/act/timer/A) as null
	if(!fancy_shuttle_tag)
		return
	var/list/helper /*: tuple(/icon, num, num, /file) */ = fancy_shuttle_helper(fancy_shuttle_tag)
	var/turf/T = get_turf(src)
	if(!helper || !T)
		WARNING("Fancy shuttle window at [T?.x],[T?.y],[T?.z] couldn't locate a helper with tag [fancy_shuttle_tag]")
		return
	set_fancy_walls_icon(helper[1])
	set_fancy_walls_state("walls [T.x - helper[2]],[T.y - helper[3]]")

// Trust me, this is WAY faster than the normal wall overlays shenanigans, don't worry about performance
/obj/structure/window/fancy_shuttle/look_parts(datum/look/look)
	if(fancy_shuttle_tag && fancy_walls_state) // after a shuttle jump it won't be set anymore, but the shuttle jump proc will set our icon and state
		look.set_icon(fancy_walls_icon)
		look.state(fancy_walls_state)

/**
 * Invisible ship equipment (otherwise the same as normal)
 */
// Gas engine
/obj/machinery/atmospherics/unary/engine/fancy_shuttle
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "gas_engine"
	invisibility = INVISIBILITY_MAXIMUM

// Ion engine
/obj/machinery/ion_engine/fancy_shuttle
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "ion_engine"
	invisibility = INVISIBILITY_MAXIMUM

// Sensors
/obj/machinery/shipsensors/fancy_shuttle
	icon = 'icons/turf/fancy_shuttles/_fancy_helpers.dmi'
	icon_state = "ship_sensors"
	invisibility = INVISIBILITY_MAXIMUM

/**
 * Escape shuttle
 * North facing: W:15, H:27
 */
/obj/effect/fancy_shuttle/escape
	icon = 'icons/turf/fancy_shuttles/escape_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/escape.dmi'
/obj/effect/fancy_shuttle_floor_preview/escape
	icon = 'icons/turf/fancy_shuttles/escape_preview.dmi'

/**
 * Mining shuttle
 * North facing: W:18, H:24
 */
/obj/effect/fancy_shuttle/miner
	icon = 'icons/turf/fancy_shuttles/miner_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/miner.dmi'
/obj/effect/fancy_shuttle_floor_preview/miner
	icon = 'icons/turf/fancy_shuttles/miner_preview.dmi'

/**
 * Science shuttle
 * North facing: W:17, H:22
 */
/obj/effect/fancy_shuttle/science
	icon = 'icons/turf/fancy_shuttles/science_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/science.dmi'
/obj/effect/fancy_shuttle_floor_preview/science
	icon = 'icons/turf/fancy_shuttles/science_preview.dmi'

/**
 * Dropship
 * North facing: W:11, H:20
 */
/obj/effect/fancy_shuttle/dropship
	icon = 'icons/turf/fancy_shuttles/dropship_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/dropship.dmi'
/obj/effect/fancy_shuttle_floor_preview/dropship
	icon = 'icons/turf/fancy_shuttles/dropship_preview.dmi'

/**
 * Explo shuttle
 * North facing: W:13, H:18
 */
/obj/effect/fancy_shuttle/exploration
	icon = 'icons/turf/fancy_shuttles/exploration_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/exploration.dmi'
/obj/effect/fancy_shuttle_floor_preview/exploration
	icon = 'icons/turf/fancy_shuttles/exploration_preview.dmi'

/**
 * Sec shuttle
 * North facing: W:13, H:18
 */
/obj/effect/fancy_shuttle/security
	icon = 'icons/turf/fancy_shuttles/security_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/security.dmi'
/obj/effect/fancy_shuttle_floor_preview/security
	icon = 'icons/turf/fancy_shuttles/security_preview.dmi'

/**
 * Med shuttle
 * North facing: W:13, H:18
 */
/obj/effect/fancy_shuttle/medical
	icon = 'icons/turf/fancy_shuttles/medical_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/medical.dmi'
/obj/effect/fancy_shuttle_floor_preview/medical
	icon = 'icons/turf/fancy_shuttles/medical_preview.dmi'

/**
 * Orange line tram
 * North facing: W:9, H:16
 */
/obj/effect/fancy_shuttle/orangeline
	icon = 'icons/turf/fancy_shuttles/orangeline_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/orangeline.dmi'
/obj/effect/fancy_shuttle_floor_preview/orangeline
	icon = 'icons/turf/fancy_shuttles/orangeline_preview.dmi'

/**
 * Tour bus
 * North facing: W:7, H:13
 */
/obj/effect/fancy_shuttle/tourbus
	icon = 'icons/turf/fancy_shuttles/tourbus_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/tourbus.dmi'
/obj/effect/fancy_shuttle_floor_preview/tourbus
	icon = 'icons/turf/fancy_shuttles/tourbus_preview.dmi'

/**
 * Delivery shuttle
 * North facing: W:8, H:10
 */
/obj/effect/fancy_shuttle/delivery
	icon = 'icons/turf/fancy_shuttles/delivery_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/delivery.dmi'
/obj/effect/fancy_shuttle_floor_preview/delivery
	icon = 'icons/turf/fancy_shuttles/delivery_preview.dmi'

/**
 * Tether Cargo shuttle
 * North facing: W:8, H:12
 */
/obj/effect/fancy_shuttle/tether_cargo
	icon = 'icons/turf/fancy_shuttles/tether_cargo_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/tether_cargo.dmi'
/obj/effect/fancy_shuttle_floor_preview/tether_cargo
	icon = 'icons/turf/fancy_shuttles/tether_cargo_preview.dmi'

/**
 * Wagon
 * North facing: W:5, H:13
 */
/obj/effect/fancy_shuttle/wagon
	icon = 'icons/turf/fancy_shuttles/wagon_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/wagon.dmi'
/obj/effect/fancy_shuttle_floor_preview/wagon
	icon = 'icons/turf/fancy_shuttles/wagon_preview.dmi'

/**
 * Lifeboat
 * North facing: W:5, H:10
 */
/obj/effect/fancy_shuttle/lifeboat
	icon = 'icons/turf/fancy_shuttles/lifeboat_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/lifeboat.dmi'
/obj/effect/fancy_shuttle_floor_preview/lifeboat
	icon = 'icons/turf/fancy_shuttles/lifeboat_preview.dmi'

/**
 * Lifeboat1 (Tether)
 * North facing: W:5, H:7
 */
/obj/effect/fancy_shuttle/lifeboat1
	icon = 'icons/turf/fancy_shuttles/lifeboat1_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/lifeboat1.dmi'
/obj/effect/fancy_shuttle_floor_preview/lifeboat1
	icon = 'icons/turf/fancy_shuttles/lifeboat1_preview.dmi'

/**
 * Lifeboat2 (Tether)
 * North facing: W:5, H:12
 */
/obj/effect/fancy_shuttle/lifeboat2
	icon = 'icons/turf/fancy_shuttles/lifeboat2_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/lifeboat2.dmi'
/obj/effect/fancy_shuttle_floor_preview/lifeboat2
	icon = 'icons/turf/fancy_shuttles/lifeboat2_preview.dmi'

/**
 * Pod
 * North facing: W:3, H:4
 */
/obj/effect/fancy_shuttle/escapepod
	icon = 'icons/turf/fancy_shuttles/pod_preview.dmi'
	split_file = 'icons/turf/fancy_shuttles/pod.dmi'
/obj/effect/fancy_shuttle_floor_preview/escapepod
	icon = 'icons/turf/fancy_shuttles/pod_preview.dmi'

