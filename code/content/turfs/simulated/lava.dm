/turf/simulated/floor/lava
	name = "lava"
	desc = "A pool of molten rock."
	gender = PLURAL // So it says "That's some lava." on examine.
	icon = 'icons/turf/outdoors.dmi'
	icon_state = "lava"
	edge_blending_priority = -1
	movement_cost = 2
	can_build_into_floor = TRUE
	can_be_plated = FALSE
	can_dirty = FALSE
	initial_flooring = /datum/decl/flooring/lava // Defining this in case someone DOES step on lava and survive. Somehow.
	flags = TURF_ACID_IMMUNE
	var/datum/looping_sound/lava/soundloop

CAPABILITIES(/turf/simulated/floor/lava)
	setup(PROC_REF(settle_lava))
	setup(PROC_REF(start_lava_audio))
	configure(light_glow(range = 2, power = 0.75, color = LIGHT_COLOR_LAVA))
	owns_one(nameof(soundloop), /datum/looping_sound/lava, starts = /datum/looping_sound/lava)
	every(2 SECONDS, then(PROC_REF(lava_step)), when = nameof(burning))

/turf/simulated/floor/lava/outdoors
	outdoors = OUTDOORS_YES

/// For maximum pedantry: indoors it is magma, and its light is lit.
/turf/simulated/floor/lava/proc/settle_lava() as null
	if(!is_outdoors())
		name = "magma"
	update_light()


/turf/simulated/floor/lava/make_outdoors()
	..()
	name = "lava"

/turf/simulated/floor/lava/make_indoors()
	..()
	name = "magma"

/turf/simulated/floor/lava/make_plating(place_product as num)
	return

/turf/simulated/floor/lava/install_flooring(datum/decl/flooring/newflooring, initializing as num)
	if(newflooring?.type == initial_flooring)
		return ..()
	return

/turf/simulated/floor/lava
	resistance_flags = INDESTRUCTIBLE | BOMB_PROOF

/// TRUE while something is burning in it: the slow step re-checks the contents until nothing is left to burn.
/turf/simulated/floor/lava/var/tmp/burning = FALSE as num

/turf/simulated/floor/lava/Entered(atom/movable/AM)
	if(burn_stuff(AM))
		set_burning(TRUE)

/turf/simulated/floor/lava/hitby(atom/movable/source, datum/thrownthing/throwingdatum)
	if(burn_stuff(source))
		set_burning(TRUE)

/// One slow step: burns what is in it; nothing left to burn parks the work.
/turf/simulated/floor/lava/proc/lava_step(datum/act/A) as null
	if(!burn_stuff())
		set_burning(FALSE)

/turf/simulated/floor/lava/proc/is_safe() as num
	//if anything matching this typecache is found in the lava, we don't burn things
	var/static/list/lava_safeties_typecache /*: list(path = num) */ = typecacheof(list(/obj/structure/catwalk))
	var/list/found_safeties /*: list(/atom) */ = typecache_filter_list(contents, lava_safeties_typecache)
	return LAZYLEN(found_safeties)

/turf/simulated/floor/lava/proc/burn_stuff(atom/movable/AM) as num
	. = FALSE

	if(is_safe())
		return FALSE

	var/thing_to_check = src
	if(AM)
		thing_to_check = list(AM)

	for(var/thing in thing_to_check)
		if(isobj(thing))
			var/obj/O = thing
			if(O.throwing || O.is_incorporeal())
				continue
			. = TRUE
			O.lava_act()

		else if(isliving(thing))
			var/mob/living/L = thing
			if(get_hovering(L) || L.throwing || L.is_incorporeal()) // Flying over the lava. We're just gonna pretend convection doesn't exist.
				continue
			. = TRUE
			L.lava_act()

// Tells AI mobs to not suicide by pathing into lava if it would hurt them.
/turf/simulated/floor/lava/is_safe_to_enter(mob/living/L)
	if(!is_safe() && !get_hovering(L))
		return FALSE
	return ..()

/turf/simulated/floor/lava/proc/start_lava_audio() as null
	soundloop.start()
