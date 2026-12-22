GLOBAL_LIST_INIT(flooring_types, populate_flooring_types()) //: list(text = /datum/decl/flooring)

/proc/populate_flooring_types() /*returns: list(text = /datum/decl/flooring)*/
	var/list/floor_types /*: list(text = /datum/decl/flooring) */ = list()
	for (var/flooring_path /*: path /datum/decl/flooring */ in typesof(/datum/decl/flooring))
		floor_types["[flooring_path]"] = new flooring_path
	return floor_types

/proc/get_flooring_data(flooring_path /*: path */) as /datum/decl/flooring
	return GLOB.flooring_types["[flooring_path]"]

// State values:
// [icon_base]: initial base icon_state without edges or corners.
// if has_base_range is set, append 0-has_base_range ie.
//   [icon_base][has_base_range]
// [icon_base]_broken: damaged overlay.
// if has_damage_range is set, append 0-damage_range for state ie.
//   [icon_base]_broken[has_damage_range]
// [icon_base]_edges: directional overlays for edges.
// [icon_base]_corners: directional overlays for non-edge corners.

/datum/decl/flooring
	var/name = "floor" as text
	var/desc as text|null
	var/icon //: /icon|null
	var/icon_base as text|null // initial base icon_state without edges or corners.

	var/has_base_range as num|null // This will pick between a range of 0 - x. Number icon_states accordingly.
					   // Note that this will append a 0 - x number automatically to icon_base, but NOT the dmi. Do icon_base = "grass", but name grass0 inside the dmi. etc etc.
	var/has_damage_range as num|null
	var/has_burn_range //: num|null
	var/damage_temperature as num|null
	var/apply_thermal_conductivity as num|null
	var/apply_heat_capacity as num|null

	var/build_type /* Unbuildable if not set. Must be /obj/item/stack. */ //: path|null
	var/build_cost = 1 as num  // Stack units.
	var/build_time = 0 as num  // BYOND ticks.

	var/descriptor = "tiles" as text
	var/flags as num|null
	var/can_paint as num|null
	var/can_engrave = FALSE as num
	var/is_plating = FALSE as num

	//Plating types, can be overridden
	var/plating_type = null //: path|null

	//Resistance is subtracted from all incoming damage
	//var/resistance = RESISTANCE_FRAGILE

	//Damage the floor can take before being destroyed
	//var/health = 50


	//Flooring Icon vars
	//If true, all smoothing logic is entirely skipped

	//The rest of these x_smooth vars use one of the following options
	//SMOOTH_NONE: Ignore all of type
	//SMOOTH_ALL: Smooth with all of type
	//SMOOTH_WHITELIST: Ignore all except types on this list
	//SMOOTH_BLACKLIST: Smooth with all except types on this list
	//SMOOTH_GREYLIST: Objects only: Use both lists

	//How we smooth with other flooring
	var/floor_smooth = SMOOTH_NONE as num
	var/list/flooring_whitelist = null /* Smooth with nothing except the contents of this list */ //: list(path)
	var/list/flooring_blacklist = null /* Smooth with everything except the contents of this list */ //: list(path)

	//How we smooth with walls
	var/wall_smooth = SMOOTH_NONE as num
	//There are no lists for walls at this time

	//How we smooth with space and openspace tiles
	var/space_smooth = SMOOTH_NONE as num
	//There are no lists for spaces

	/*
	How we smooth with movable atoms
	These are checked after the above turf based smoothing has been handled
	SMOOTH_ALL or SMOOTH_NONE are treated the same here. Both of those will just ignore atoms
	Using the white/blacklists will override what the turfs concluded, to force or deny smoothing

	Movable atom lists are much more complex, to account for many possibilities
	Each entry in a list, is itself a list consisting of three items:
		Type: The typepath to allow/deny. This will be checked against istype, so all subtypes are included
		Priority: Used when items in two opposite lists conflict. The one with the highest priority wins out.
		Vars: An associative list of variables (varnames in text) and desired values
			Code will look for the desired vars on the target item and only call it a match if all desired values match
			This can be used, for example, to check that objects are dense and anchored
			there are no safety checks on this, it will probably throw runtimes if you make typos

	Common example:
	Don't smooth with dense anchored objects except airlocks

	smooth_movable_atom = SMOOTH_GREYLIST
	movable_atom_blacklist = list(
		list(/obj, list("density" = TRUE, "anchored" = TRUE), 1)
		)
	movable_atom_whitelist = list(
	list(/obj/machinery/door/airlock, list(), 2)
	)

	*/
	var/smooth_movable_atom = SMOOTH_NONE as num
	var/list/movable_atom_whitelist = null //: list(path|list(path|num|list(text = num)))
	var/list/movable_atom_blacklist = null //: list(path|list(path|num|list(text = num)))

	var/check_season = FALSE as num // ition

/datum/decl/flooring/proc/get_plating_type(turf/T) /*returns: path*/
	return plating_type

/datum/decl/flooring/proc/get_flooring_overlay(cache_key as text, icon_base as text, icon_dir = 0 as num, layer = BUILTIN_DECAL_LAYER as num) as /image
	return CACHED_KEY(flooring_overlays, "[type]|[cache_key]", src, icon_base, icon_dir, layer)

DECLARE_SHARED_CACHE(flooring_overlays, GLOBAL_PROC_REF(build_flooring_overlay), SC_NEVER) //: list(text = /image)

/// Builder for flooring_overlays: `F` is the (singleton) flooring decl.
/proc/build_flooring_overlay(datum/decl/flooring/F, icon_base, icon_dir, layer) as /image
	var/image/I = image(icon = F.icon, icon_state = icon_base, dir = icon_dir)
	I.layer = layer
	return I

/// The edge and inner-corner overlays for a floor of this flooring with borders on `has_border`
/// (cardinal bits) and inner corners on `inner_corners` (bit i-1 for GLOB.cornerdirs[i]), in the order
/// the draw adds them: edges, outer corners, inner corners (doc/rewrite/
/// init_and_turfs.md sec 3.5). Built once per (flooring, border, corners) and shared by every
/// floor in that state. Read-only: callers pass it to add_overlay(), which copies.
/datum/decl/flooring/proc/get_edge_overlays(has_border as num, inner_corners as num) as /list /*returns: list(/image)*/
	return CACHED_KEY(flooring_edge_overlays, "[type]|[has_border | (inner_corners << 4)]", src, has_border, inner_corners)

DECLARE_SHARED_CACHE(flooring_edge_overlays, GLOBAL_PROC_REF(build_flooring_edge_overlays), SC_NEVER) //: list(text = list(/image))

/// Builder for flooring_edge_overlays: `F` is the (singleton) flooring decl.
/proc/build_flooring_edge_overlays(datum/decl/flooring/F, has_border, inner_corners) as /list /*returns: list(/image)*/
	var/list/images /*: list(/image|null) */ = list()
	for(var/step_dir in GLOB.cardinal)
		if(has_border & step_dir)
			images += F.get_flooring_overlay("[F.icon_base]-edge-[step_dir]", "[F.icon_base]_edges", step_dir)
	for(var/corner_dir in GLOB.cornerdirs)
		if((has_border & corner_dir) == corner_dir)
			images += F.get_flooring_overlay("[F.icon_base]-edge-[corner_dir]", "[F.icon_base]_edges", corner_dir)
	for(var/i in 1 to length(GLOB.cornerdirs))
		var/corner_dir = GLOB.cornerdirs[i]
		if(inner_corners & (1 << (i - 1)))
			images += F.get_flooring_overlay("[F.icon_base]-corner-[corner_dir]", "[F.icon_base]_corners", corner_dir)
	return key_look_images(images)

/datum/decl/flooring/grass
	name = "grass"
	desc = "Do they smoke grass out in space, Bowie? Or do they smoke AstroTurf?"
	icon = 'icons/turf/flooring/grass.dmi'
	icon_base = "grass"
	has_base_range = 1
	damage_temperature = T0C+80
	flags = TURF_HAS_EDGES | TURF_HAS_CORNERS | TURF_REMOVE_SHOVEL
	build_type = /obj/item/stack/tile/grass

/datum/decl/flooring/grass/sif // Subtype for Sif's grass.
	name = "growth"
	desc = "A natural moss that has adapted to the sheer cold climate."
	flags = NONE
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "grass_sif"
	build_type = null
	has_base_range = 1

// sif/forest decl. If this ends up upstream just accept the upstream version.
/datum/decl/flooring/grass/sif/forest
	name = "thick growth"
	desc = "A natural moss that has adapted to the sheer cold climate."
	flags = NONE
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "grass_sif_dark"
	build_type = /obj/item/stack/tile/grass/sif/forest
	has_base_range = 1
// end

/datum/decl/flooring/water
	name = "water"
	desc = "Water is wet, gosh, who knew!"
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "seashallow"

/datum/decl/flooring/sand
	name = "sand"
	desc = "I don't like sand. It's coarse and rough and irritating and it gets everywhere."
	icon = 'icons/misc/beach.dmi'
	icon_base = "sand"

/datum/decl/flooring/sand/desert // Subtype of sand, desert.
	name = "desert"
	desc = "I don't like sand. It's coarse and rough and irritating and it gets everywhere."
	icon = 'icons/turf/desert.dmi'
	icon_base = "desert"

/datum/decl/flooring/mud
	name = "mud"
	desc = "Wet and fragrant mud, bane of the freshly mopped floor."
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "mud_dark"

/datum/decl/flooring/rock
	name = "rocks"
	desc = "Hard as a rock."
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "rock"

/datum/decl/flooring/asteroid
	name = "coarse sand"
	desc = "You got a pebble in your shoe just looking at it."
	icon = 'icons/turf/flooring/asteroid.dmi'
	icon_base = "asteroid"
	flags = TURF_REMOVE_SHOVEL | TURF_ACID_IMMUNE
	build_type = null

/datum/decl/flooring/dirt
	name = "soil"
	desc = "Widely considered to be some of the planet's top soil."
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "dirt-dark"
	flags = TURF_REMOVE_SHOVEL
	build_type = null

/datum/decl/flooring/snow
	name = "snow"
	desc = "A layer of many tiny bits of frozen water. It's hard to tell how deep it is."
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "snow"

/datum/decl/flooring/snow/fake
		desc = "A coating of fake snow, looks surprisingly realistic, though not as cold as the real thing."
		icon = 'icons/turf/flooring/fakesnow.dmi'
		icon_base = "snow"
		flags = TURF_HAS_EDGES | TURF_HAS_CORNERS | TURF_REMOVE_SHOVEL

/datum/decl/flooring/snow/snow2
	name = "snow"
	desc = "A layer of many tiny bits of frozen water. It's hard to tell how deep it is."
	icon = 'icons/turf/snow.dmi'
	icon_base = "snow"
	flags = TURF_HAS_EDGES

/datum/decl/flooring/snow/gravsnow
	name = "snow"
	icon_base = "gravsnow"

/datum/decl/flooring/snow/plating
	name = "snowy plating"
	desc = "Steel plating coated with a light layer of snow."
	icon_base = "snowyplating"
	flags = NONE

/datum/decl/flooring/snow/ice
	name = "ice"
	desc = "Looks slippery."
	icon_base = "ice"

/datum/decl/flooring/snow/plating/drift
	icon_base = "snowyplayingdrift"

/datum/decl/flooring/carpet
	name = "red carpet" // renamed to red carpet
	desc = "Lush synthetic carpeting, perfectly engineered for easy cleaning."
	icon = 'icons/turf/flooring/carpet.dmi'
	icon_base = "carpet"
	build_type = /obj/item/stack/tile/carpet
	can_paint = TRUE // allow painting carpets
	damage_temperature = T0C+200
	flags = TURF_HAS_EDGES | TURF_HAS_CORNERS | TURF_REMOVE_CROWBAR | TURF_CAN_BURN

/datum/decl/flooring/carpet/bcarpet
	name = "black carpet"
	icon_base = "bcarpet"
	build_type = /obj/item/stack/tile/carpet/bcarpet

/datum/decl/flooring/carpet/blucarpet
	name = "blue carpet"
	icon_base = "blucarpet"
	build_type = /obj/item/stack/tile/carpet/blucarpet

/datum/decl/flooring/carpet/turcarpet
	name = "turquoise carpet"
	icon_base = "turcarpet"
	build_type = /obj/item/stack/tile/carpet/turcarpet

/datum/decl/flooring/carpet/sblucarpet
	name = "silver blue carpet"
	icon_base = "sblucarpet"
	build_type = /obj/item/stack/tile/carpet/sblucarpet

/datum/decl/flooring/carpet/gaycarpet
	name = "pink carpet"
	icon_base = "gaycarpet"
	build_type = /obj/item/stack/tile/carpet/gaycarpet

/datum/decl/flooring/carpet/purcarpet
	name = "purple carpet"
	icon_base = "purcarpet"
	build_type = /obj/item/stack/tile/carpet/purcarpet

/datum/decl/flooring/carpet/oracarpet
	name = "orange carpet"
	icon_base = "oracarpet"
	build_type = /obj/item/stack/tile/carpet/oracarpet

/datum/decl/flooring/carpet/tealcarpet
	name = "teal carpet"
	icon_base = "tealcarpet"
	build_type = /obj/item/stack/tile/carpet/teal

/datum/decl/flooring/carpet/browncarpet
	name = "brown carpet"
	icon_base = "brncarpet"
	build_type = /obj/item/stack/tile/carpet/brncarpet

/datum/decl/flooring/carpet/blucarpet2
	name = "blue carpet"
	icon_base = "blue1"
	build_type = /obj/item/stack/tile/carpet/blucarpet2

/datum/decl/flooring/carpet/greencarpet
	name = "green carpet"
	icon_base = "green"
	build_type = /obj/item/stack/tile/carpet/greencarpet

/datum/decl/flooring/carpet/purplecarpet
	name = "purple carpet"
	icon_base = "purple"
	build_type = /obj/item/stack/tile/carpet/purplecarpet

/datum/decl/flooring/carpet/geo
	name = "geometric carpet"
	icon_base = "geocarpet"
	build_type = /obj/item/stack/tile/carpet/geo
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BURN

/datum/decl/flooring/carpet/retro
	name = "blue retro carpet"
	icon_base = "retrocarpet"
	build_type = /obj/item/stack/tile/carpet/retro
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BURN

/datum/decl/flooring/carpet/retro_red
	name = "red retro carpet"
	icon_base = "retrocarpet_red"
	build_type = /obj/item/stack/tile/carpet/retro_red
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BURN

/datum/decl/flooring/carpet/happy
	name = "happy carpet"
	icon_base = "happycarpet"
	build_type = /obj/item/stack/tile/carpet/happy
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BURN

/datum/decl/flooring/tiling
	name = "floor"
	desc = "Scuffed from the passage of countless greyshirts."
	icon = 'icons/turf/flooring/tiles_vr.dmi' // Eris floors. Polaris still hasn't added all of them properly. See: steel_ridged
	icon_base = "tiled"
	has_damage_range = 2
	damage_temperature = T0C+1400
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BREAK | TURF_CAN_BURN
	build_type = /obj/item/stack/tile/floor
	can_paint = 1
	can_engrave = TRUE

/datum/decl/flooring/tiling/tech
	desc = "Metal floor tiles with a corrugated anti-slip texture."
	icon = 'icons/turf/flooring/techfloor.dmi'
	icon_base = "techfloor_gray"
	build_type = /obj/item/stack/tile/floor/techgrey
	can_paint = null

/datum/decl/flooring/tiling/tech/grid
	desc = "Metal floor tiles with a barred anti-slip construction. Don't skin your knee!"
	icon_base = "techfloor_grid"
	build_type = /obj/item/stack/tile/floor/techgrid

/datum/decl/flooring/tiling/new_tile
	desc = "Metal floor tiles with a corrugated anti-slip texture."
	icon_base = "tile_full"
	flags = TURF_CAN_BREAK | TURF_CAN_BURN | TURF_IS_FRAGILE
	build_type = null

/datum/decl/flooring/tiling/new_tile/cargo_one
	icon_base = "cargo_one_full"

/datum/decl/flooring/tiling/new_tile/kafel
	icon_base = "kafel_full"

/datum/decl/flooring/tiling/new_tile/techmaint
	icon_base = "techmaint"
	build_type = /obj/item/stack/tile/floor/techmaint
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BREAK | TURF_CAN_BURN

/datum/decl/flooring/tiling/new_tile/monofloor
	icon_base = "monofloor"

/datum/decl/flooring/tiling/new_tile/monotile
	icon_base = "monotile"

/datum/decl/flooring/tiling/new_tile/monotile/purple
	icon_base = "monotile-purple"
	build_type = /obj/item/stack/tile/floor/purple

/datum/decl/flooring/tiling/new_tile/steel_grid
	icon_base = "steel_grid"
	build_type = /obj/item/stack/tile/floor/steelgrip
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BREAK | TURF_CAN_BURN

/datum/decl/flooring/tiling/new_tile/steel_ridged
	icon_base = "steel_ridged"

/datum/decl/flooring/linoleum
	name = "linoleum"
	desc = "It's like the 2390's all over again." // Age
	icon = 'icons/turf/flooring/linoleum.dmi'
	icon_base = "lino"
	can_paint = 1
	build_type = /obj/item/stack/tile/linoleum
	flags = TURF_REMOVE_SCREWDRIVER | TURF_CAN_BREAK | TURF_CAN_BURN

/datum/decl/flooring/tiling/red
	name = "floor"
	icon_base = "white"
	has_damage_range = null
	flags = TURF_REMOVE_CROWBAR
	build_type = /obj/item/stack/tile/floor/red

/datum/decl/flooring/tiling/steel
	name = "floor"
	icon_base = "steel"
	build_type = /obj/item/stack/tile/floor/steel

/datum/decl/flooring/tiling/steel_dirty
	name = "floor"
	icon_base = "steel_dirty"
	build_type = /obj/item/stack/tile/floor/steel_dirty

/datum/decl/flooring/tiling/asteroidfloor
	name = "floor"
	icon_base = "asteroidfloor"
	has_damage_range = null
	build_type = /obj/item/stack/tile/floor/steel

/datum/decl/flooring/tiling/white
	name = "floor"
	desc = "How sterile."
	icon_base = "white"
	build_type = /obj/item/stack/tile/floor/white

/datum/decl/flooring/tiling/yellow
	name = "floor"
	icon_base = "white"
	has_damage_range = null
	build_type = /obj/item/stack/tile/floor/yellow

/datum/decl/flooring/tiling/purple
	name = "floor"
	icon_base = "purple"
	has_damage_range = null
	build_type = /obj/item/stack/tile/floor/purple

/datum/decl/flooring/tiling/dark
	name = "floor"
	desc = "How ominous."
	icon_base = "dark"
	has_damage_range = null
	build_type = /obj/item/stack/tile/floor/dark

/datum/decl/flooring/tiling/hydro
	name = "floor"
	icon_base = "hydrofloor"
	build_type = /obj/item/stack/tile/floor/steel

/datum/decl/flooring/tiling/neutral
	name = "floor"
	icon_base = "neutral"
	build_type = /obj/item/stack/tile/floor/steel

/datum/decl/flooring/tiling/freezer
	name = "floor"
	desc = "Don't slip."
	icon_base = "freezer"
	build_type = /obj/item/stack/tile/floor/freezer

/datum/decl/flooring/wmarble
	name = "marble floor"
	desc = "Very regal white marble flooring."
	icon = 'icons/turf/flooring/misc.dmi'
	icon_base = "lightmarble"
	build_type = /obj/item/stack/tile/wmarble
	flags = TURF_REMOVE_CROWBAR

/datum/decl/flooring/bmarble
	name = "marble floor"
	desc = "Very regal black marble flooring."
	icon = 'icons/turf/flooring/misc.dmi'
	icon_base = "darkmarble"
	build_type = /obj/item/stack/tile/bmarble
	flags = TURF_REMOVE_CROWBAR

/datum/decl/flooring/wood
	name = "wooden floor"
	desc = "Polished redwood planks."
	icon = 'icons/turf/flooring/wood_vr.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/sif
	desc = "Polished wood planks made from sivian wood."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	build_type = /obj/item/stack/tile/wood/sif

/datum/decl/flooring/wood/sif/panel
	icon_base = "sif_panel"
	build_type = /obj/item/stack/tile/wood/sif/panel

/datum/decl/flooring/wood/sif/parquet
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/sif/parquet

/datum/decl/flooring/wood/sif/tile
	icon_base = "wood_tile"
	build_type = /obj/item/stack/tile/wood/sif/tile

/datum/decl/flooring/wood/sif/vert
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/sif/vert

/datum/decl/flooring/wood/sif/vert_panel
	icon_base = "wood_vert_panel"
	build_type = /obj/item/stack/tile/wood/sif/vert_panel

/datum/decl/flooring/wood/alt
	icon = 'icons/turf/flooring/wood.dmi'
	icon_base = "wood"
	build_type = /obj/item/stack/tile/wood/alt

/datum/decl/flooring/wood/alt/panel
	desc = "Polished wooden panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/panel

/datum/decl/flooring/wood/alt/parquet
	desc = "Polished wooden tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/parquet

/datum/decl/flooring/wood/alt/vert
	desc = "Polished wooden planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/vert

/datum/decl/flooring/wood/alt/vert_panel
	desc = "Polished wooden panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	build_type = /obj/item/stack/tile/wood/vert_panel

/datum/decl/flooring/wood/alt/tile
	desc = "Polished wooden tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/tile

//New Wood
/datum/decl/flooring/wood/acacia
	name = "wooden floor"
	desc = "Polished acacia planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/acacia
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/acacia/panel
	desc = "Polished acacia panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/acacia/panel

/datum/decl/flooring/wood/acacia/parquet
	desc = "Polished acacia parquet."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/acacia/parquet

/datum/decl/flooring/wood/acacia/tile
	desc = "Polished acacia tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/acacia/tile

/datum/decl/flooring/wood/acacia/vert
	desc = "Polished acacia planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/acacia/vert

/datum/decl/flooring/wood/acacia/vert_panel
	desc = "Polished acacia panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/acacia/vert_panel

/datum/decl/flooring/wood/birch
	name = "wooden floor"
	desc = "Polished birch planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/birch
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/birch/panel
	desc = "Polished birch panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/birch/panel

/datum/decl/flooring/wood/birch/parquet
	desc = "Polished birch tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/birch/parquet

/datum/decl/flooring/wood/birch/tile
	desc = "Polished birch tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/birch/tile

/datum/decl/flooring/wood/birch/vert
	desc = "Polished birch planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/birch/vert

/datum/decl/flooring/wood/birch/vert_panel
	desc = "Polished birch panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/birch/vert_panel

/datum/decl/flooring/wood/hardwood
	name = "wooden floor"
	desc = "Polished hardwood planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/hardwood
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/hardwood/panel
	desc = "Polished hardwood panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/hardwood/panel

/datum/decl/flooring/wood/hardwood/parquet
	desc = "Polished hardwood tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/hardwood/parquet

/datum/decl/flooring/wood/hardwood/tile
	desc = "Polished hardwood tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/hardwood/tile

/datum/decl/flooring/wood/hardwood/vert
	desc = "Polished hardwood planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/hardwood/vert

/datum/decl/flooring/wood/hardwood/vert_panel
	desc = "Polished hardwood panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/hardwood/vert_panel

/datum/decl/flooring/wood/oak
	name = "wooden floor"
	desc = "Polished oak planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/oak
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/oak/panel
	desc = "Polished oak panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/oak/panel

/datum/decl/flooring/wood/oak/parquet
	desc = "Polished oak tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/oak/parquet

/datum/decl/flooring/wood/oak/tile
	desc = "Polished oak tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/oak/tile

/datum/decl/flooring/wood/oak/vert
	desc = "Polished oak planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/oak/vert

/datum/decl/flooring/wood/oak/vert_panel
	desc = "Polished oak panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/oak/vert_panel

/datum/decl/flooring/wood/pine
	name = "wooden floor"
	desc = "Polished pine planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/pine
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/pine/panel
	desc = "Polished pine panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/pine/panel

/datum/decl/flooring/wood/pine/parquet
	desc = "Polished pine tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/pine/parquet

/datum/decl/flooring/wood/pine/tile
	desc = "Polished pine tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/pine/tile

/datum/decl/flooring/wood/pine/vert
	desc = "Polished pine planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/pine/vert

/datum/decl/flooring/wood/pine/vert_panel
	desc = "Polished pine panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/pine/vert_panel

/datum/decl/flooring/wood/redwood
	name = "wooden floor"
	desc = "Polished redwood planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood"
	has_damage_range = 6
	damage_temperature = T0C+200
	descriptor = "planks"
	build_type = /obj/item/stack/tile/wood/redwood
	flags = TURF_CAN_BREAK | TURF_REMOVE_CROWBAR | TURF_REMOVE_SCREWDRIVER

/datum/decl/flooring/wood/redwood/panel
	desc = "Polished redwood panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/redwood/panel

/datum/decl/flooring/wood/redwood/parquet
	desc = "Polished redwood tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_parquet"
	build_type = /obj/item/stack/tile/wood/redwood/parquet

/datum/decl/flooring/wood/redwood/tile
	desc = "Polished redwood tiles."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_tile"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/redwood/tile

/datum/decl/flooring/wood/redwood/vert
	desc = "Polished redwood planks."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert"
	build_type = /obj/item/stack/tile/wood/redwood/vert

/datum/decl/flooring/wood/redwood/vert_panel
	desc = "Polished redwood panels."
	icon = 'icons/turf/flooring/wood_greyscale.dmi'
	icon_base = "wood_vert_panel"
	has_damage_range = 2
	build_type = /obj/item/stack/tile/wood/redwood/vert_panel

// no more wood

/datum/decl/flooring/reinforced
	name = "reinforced floor"
	desc = "Heavily reinforced with steel rods."
	icon = 'icons/turf/flooring/tiles.dmi'
	icon_base = "reinforced"
	flags = TURF_REMOVE_WRENCH | TURF_ACID_IMMUNE | TURF_CAN_BURN | TURF_CAN_BREAK
	build_type = /obj/item/stack/rods
	build_cost = 2
	build_time = 30
	apply_thermal_conductivity = 0.025
	apply_heat_capacity = 325000
	can_paint = 1

/datum/decl/flooring/reinforced/circuit
	name = "processing strata"
	icon = 'icons/turf/flooring/circuit.dmi'
	icon_base = "bcircuit"
	build_type = null
	flags = TURF_ACID_IMMUNE | TURF_CAN_BREAK | TURF_CAN_BURN | TURF_REMOVE_CROWBAR
	can_paint = 1

/datum/decl/flooring/reinforced/circuit/green
	name = "processing strata"
	icon_base = "gcircuit"

/datum/decl/flooring/reinforced/cult
	name = "engraved floor"
	desc = "Unsettling whispers waver from the surface..."
	icon = 'icons/turf/flooring/cult.dmi'
	icon_base = "cult"
	build_type = null
	has_damage_range = 6
	flags = TURF_ACID_IMMUNE | TURF_CAN_BREAK
	can_paint = null

/datum/decl/flooring/lava // Defining this in case someone DOES step on lava and survive. Somehow.
	name = "lava"
	desc = "It may look inviting, but it will kill you, painfully."
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "lava"
	is_plating = TRUE
	flags = TURF_ACID_IMMUNE

/datum/decl/flooring/concrete
	name = "concrete"
	desc = "A flat area of poured concrete flooring."
	icon = 'icons/turf/concrete.dmi'
	icon_base = "concrete"
	is_plating = FALSE // . It's a lot cooler if it's actual tile.
	can_paint = 1 // . Let's allow for some fun.
	can_engrave = 1 // . Fun.
	flags = TURF_ACID_IMMUNE | TURF_CAN_BREAK | TURF_REMOVE_CROWBAR

// /// Season Time! ///// ition Start
/datum/decl/flooring/grass/seasonal_grass
	desc = "It's grass!"
	icon = 'icons/seasonal/turf.dmi'
	check_season = TRUE
	has_base_range = 11

/datum/decl/flooring/grass/seasonal_grass/dark
	name = "grass"
	icon_base = "darkgrass"


/datum/decl/flooring
	/* var/list/vorefootstep_sounds = list() // key=species name, value = list of sounds, used for reagent sloshing in vore belly

	vorefootstep_sounds = list("human" = list(
		'sound/vore/walkslosh1.ogg',
		'sound/vore/walkslosh2.ogg',
		'sound/vore/walkslosh3.ogg',
		'sound/vore/walkslosh4.ogg',
		'sound/vore/walkslosh5.ogg',
		'sound/vore/walkslosh6.ogg',
		'sound/vore/walkslosh7.ogg',
		'sound/vore/walkslosh8.ogg',
		'sound/vore/walkslosh9.ogg',
		'sound/vore/walkslosh10.ogg'))
		*/

/turf/simulated/floor/boxing
	name = "boxing mat"
	icon = 'icons/turf/gym_ch.dmi'
	icon_state = "boxing"

/turf/simulated/floor/boxing/gym
	name = "gym mat"
	icon_state = "gym_mat"


/turf/simulated/floor/flesh
	name = "flesh"
	desc = "This slick flesh ripples and squishes under your touch"
	icon = 'icons/turf/stomach_vr.dmi'
	icon_state = "flesh_floor"
	initial_flooring = /datum/decl/flooring/flesh

/turf/simulated/floor/flesh/colour
	icon_state = "c_flesh_floor"
	initial_flooring = /datum/decl/flooring/flesh

/datum/decl/flooring/flesh
	name = "flesh"
	desc = "This slick flesh ripples and squishes under your touch"
	icon = 'icons/turf/stomach_vr.dmi'
	icon_base = "flesh_floor"

/datum/decl/flooring/grass/outdoors
	flags = NONE
	build_type = null

/datum/decl/flooring/grass/outdoors/forest
	icon = 'icons/turf/outdoors.dmi'
	icon_base = "grass-dark"

/turf/simulated/floor/tiled/freezer/cold
	initial_temperature = T0C - 5

/turf/simulated/floor/redgrid
	name = "processing strata"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_state = "rcircuit"
	initial_flooring = /datum/decl/flooring/reinforced/circuit/red

/datum/decl/flooring/reinforced/circuit/red
	name = "processing strata"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_base = "rcircuit"

/turf/simulated/floor/redgrid/animated
	name = "pulsing pattern"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_state = "rcircuitanim"
	initial_flooring = /datum/decl/flooring/reinforced/circuit/red/animated

/datum/decl/flooring/reinforced/circuit/red/animated
	name = "pulsing pattern"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_base = "rcircuitanim"

/turf/simulated/floor/redgrid/off
	name = "dark pattern"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_state = "rcircuitanim_broken"
	initial_flooring = /datum/decl/flooring/reinforced/circuit/red/off

/datum/decl/flooring/reinforced/circuit/red/off
	name = "dark pattern"
	icon = 'icons/turf/flooring/circuit_vr.dmi'
	icon_base = "rcircuitanim_broken"

/datum/decl/flooring/tiling/milspec
	name = "milspec floor"
	desc = "Scuffed from the passage of countless ground pounders."
	icon = 'icons/turf/flooring/tiles_vr.dmi'
	icon_base = "milspec"
	has_damage_range = 2
	damage_temperature = T0C+1400
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BREAK | TURF_CAN_BURN
	build_type = /obj/item/stack/tile/floor/milspec
	plating_type = /datum/decl/flooring/eris_plating/under
	can_paint = 1
	can_engrave = TRUE

/turf/simulated/floor/tiled/milspec
	name = "milspec floor"
	desc = "Scuffed from the passage of countless ground pounders."
	icon = 'icons/turf/flooring/tiles_vr.dmi'
	icon_state = "milspec"
	initial_flooring = /datum/decl/flooring/tiling/milspec

/obj/item/stack/tile/floor/milspec
	name = "milspec floor tile"

/datum/decl/flooring/tiling/milspec/sterile
	name = "sterile milspec floor"
	icon_base = "dark_sterile"
	build_type = /obj/item/stack/tile/floor/milspec/sterile

/turf/simulated/floor/tiled/milspec/sterile
	name = "sterile milspec floor"
	icon_state = "dark_sterile"
	initial_flooring = /datum/decl/flooring/tiling/milspec/sterile

/obj/item/stack/tile/floor/milspec/sterile
	name = "sterile milspec floor tile"

/datum/decl/flooring/tiling/milspec/raised
	name = "raised milspec floor"
	icon_base = "milspec_tcomms"
	build_type = /obj/item/stack/tile/floor/milspec/raised

/turf/simulated/floor/tiled/milspec/raised
	name = "raised milspec floor"
	icon_state = "milspec_tcomms"
	initial_flooring = /datum/decl/flooring/tiling/milspec/raised

/obj/item/stack/tile/floor/milspec/raised
	name = "raised milspec floor tile"
