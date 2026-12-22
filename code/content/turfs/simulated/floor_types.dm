

//Shuttle Floors
/// What a shuttle turf landed on: the type and appearance to put back when it leaves. A record, not an atom: every landed turf makes and ends one per move.
/datum/landed_holder
	var/turf_type //: path|null
	var/turf/simulated/shuttle/my_turf
	var/saved_dir as num|null
	var/saved_icon //: /file|/icon|null
	var/saved_icon_state as text|null
	/// Remember which of these layers draw() replaces on the next refresh.
	var/list/saved_look_overlays //: list(/image|/mutable_appearance)
	var/list/saved_overlays //: list(/image|/mutable_appearance)
	var/list/saved_underlays //: list(/image|/mutable_appearance)
	var/list/decals //: list(/icon|/image)

/datum/landed_holder/New(turf/simulated/shuttle/held)
	..()
	if(held)
		rel_set(src, nameof(my_turf), held)

/datum/landed_holder/proc/land_on(turf/T) as /turf/simulated/shuttle
	//Gather destination information
	var/datum/landed_holder/new_holder = new()
	new_holder.turf_type = T.type
	new_holder.saved_dir = T.dir
	new_holder.saved_icon = T.icon
	new_holder.saved_icon_state = T.icon_state
	new_holder.saved_overlays = T.overlays.Copy()
	new_holder.saved_look_overlays = T.rx?.look_overlays?.Copy()
	new_holder.saved_underlays = T.underlays_without_lighting()
	new_holder.decals = T.decals ? T.decals.Copy() : null

	//Set the destination to be like us
	var/turf/simulated/shuttle/new_dest = T.ChangeTurf(my_turf().type,,1)
	new_dest.set_dir(my_turf().dir)
	new_dest.set_icon_state(my_turf().icon_state)
	new_dest.set_icon(my_turf().icon)
	// Keep draw's ownership alongside the pixels. Otherwise each arrival
	// appends another stripe and diagonal blocker on the next redraw.
	new_dest.copy_overlays(my_turf(), TRUE)
	if(new_dest.rx || my_turf().rx?.look_overlays)
		var/datum/rx_state/destination_state = rx_of(new_dest)
		destination_state.look_overlays = my_turf().rx?.look_overlays?.Copy()
	new_dest.set_underlays_keeping_lighting(my_turf().underlays_without_lighting())
	var/turf/simulated/shuttle/held_turf = my_turf()
	new_dest.set_decals(held_turf.decals)
	//Shuttle specific stuff
	new_dest.interior_corner = my_turf().interior_corner
	new_dest.takes_underlays = my_turf().takes_underlays
	new_dest.under_turf = my_turf().under_turf
	new_dest.set_join_flags(my_turf().join_flags)
	new_dest.join_group = my_turf().join_group

	// Associate the holder with the new turf.
	rel_set(new_holder, nameof(new_holder.my_turf), new_dest)
	rel_set(new_dest, nameof(new_dest.landed_holder_ref), new_holder)

	//Update underlays if necessary (interior corners won't have changed).
	if(new_dest.takes_underlays && !new_dest.interior_corner)
		var/list/lit /*: list(/mutable_appearance) */ = new_dest.lighting_underlays()
		new_dest.underlay_update()
		new_dest.underlays |= lit // underlay_update() rewrites the underlays

	return new_dest

/datum/landed_holder/proc/leave_turf(turf/base_turf = null) as /turf
	var/turf/new_source
	//Change our source to whatever it was before
	if(turf_type)
		new_source = my_turf().ChangeTurf(turf_type,,1)
		new_source.set_dir(saved_dir)
		new_source.set_icon_state(saved_icon_state)
		new_source.set_icon(saved_icon)
		new_source.restore_overlays(saved_overlays)
		if(new_source.rx || saved_look_overlays)
			var/datum/rx_state/source_state = rx_of(new_source)
			source_state.look_overlays = saved_look_overlays?.Copy()
		new_source.set_underlays_keeping_lighting(saved_underlays)
		new_source.set_decals(decals)
	else
		new_source = my_turf().ChangeTurf(base_turf ? base_turf : get_base_turf_by_area(my_turf()),,1)

	return new_source

/turf/simulated/shuttle
	name = "shuttle"
	icon = 'icons/turf/shuttle_white.dmi'
	thermal_conductivity = 0.05
	heat_capacity = 0
	flags = TURF_ACID_IMMUNE

	/// What this shuttle floor landed on (a nullspace holder). Owned: the var
	/// is the holder's only reference, so a handle let BYOND free it at once.
	var/datum/landed_holder/landed_holder_ref
	var/interior_corner = 0 as num
	var/takes_underlays = 0 as num
	var/under_turf /* Underlay override turf path. */ //: path|null
	var/join_flags = 0 as num //Bitstring to represent adjacency of joining walls
	var/join_group = "shuttle" as text|null //A tag for what other walls to join with. Null if you don't want them to.
	/// Whether this joined corner cancels the lighting overlay of the dynamic lighting beside it (update_breaklights()).
	var/breaks_light = FALSE as num
	rad_insulation = RAD_MEDIUM_INSULATION

CAPABILITIES(/turf/simulated/shuttle)
	configure(atom_shielding(rad_material = MAT_TITANIUM, rad_thickness_mm = RAD_SHUTTLE_HULL_THICKNESS_MM))
	setup(PROC_REF(finish_shuttle_turf))
	owns_one(nameof(landed_holder_ref), /datum/landed_holder)

/turf/simulated/shuttle/proc/finish_shuttle_turf() as null
	apply_rad_shield_material()
	if(takes_underlays)
		underlay_update()

// For joined corners touching static lighting turfs, add an overlay to cancel out that part of our lighting overlay.
/turf/simulated/shuttle/proc/update_breaklights() as null
	if(!(join_flags in GLOB.cornerdirs)) //We're not joined at an angle
		set_breaks_light(FALSE)
		return
	//Dynamic lighting dissolver
	var/turf/T = get_step(src, turn(join_flags,180))
	set_breaks_light(!T || !T.dynamic_lighting || !get_area(T).dynamic_lighting)

/turf/simulated/shuttle/draw(datum/look/look)
	..()
	look.overlay(look_overlay_image(LIGHTING_ICON, "diagonals", layer = 10, plane = PLANE_LIGHTING, dir = join_flags), when = breaks_light)

/turf/simulated/shuttle/proc/underlay_update() /*returns: path /turf|/turf*/
	if(!takes_underlays)
		//Basically, if it's not forced, and we don't care, don't do it.
		return

	var/turf/under /*: path /turf|/turf */
	var/mutable_appearance/us = new(src) //We'll use this for changes later
	us.underlays = list()

	//Mapper wanted something specific
	if(under_turf)
		under = under_turf

	//Well if this isn't our first rodeo, we know EXACTLY what we landed on, and it looks like this.
	if(landed_holder() && !interior_corner)
		//Space gets special treatment
		if(ispath(landed_holder().turf_type, /turf/space))
			var/image/spaceimage = image(landed_holder().saved_icon, landed_holder().saved_icon_state)
			spaceimage.plane = SPACE_PLANE
			underlays = list(spaceimage)
		else
			var/mutable_appearance/landed_on = new(image(landed_holder().saved_icon, icon_state = landed_holder().saved_icon_state, dir = landed_holder().saved_dir))
			landed_on.overlays = landed_holder().saved_overlays
			landed_on.underlays = landed_holder().saved_underlays
			landed_on.layer = FLOAT_LAYER //Not turf
			landed_on.plane = FLOAT_PLANE //Not turf
			us.underlays = list(landed_on)
			appearance = us

		after(src, 0, PROC_REF(update_breaklights)) // A turf changed meanwhile took the timer with it.
		return

	if(!under && !join_flags)
		// Not joined at an angle: there is no diagonal to look opposite, and turn(0, ...) would pick a random direction.
		under = get_base_turf_by_area(src)
	else if(!under)
		var/turf/T1
		var/turf/T2
		var/turf/T3

		T1 = get_step(src, turn(join_flags,135)) // 45 degrees before opposite
		T2 = get_step(src, turn(join_flags,225)) // 45 degrees beyond opposite
		T3 = get_step(src, turn(join_flags,180)) // Opposite from the diagonal

		if(isfloor(T1) && ((T1.type == T2.type) || (T1.type == T3.type)))
			under = T1
		else if(isfloor(T2) && T2.type == T3.type)
			under = T2
		else if(isfloor(T3) || istype(T3,/turf/space/transit))
			under = T3
		else
			under = get_base_turf_by_area(src)

	if(istype(under,/turf/simulated/shuttle))
		interior_corner = 1 //Prevents us from 'landing on grass' and having interior corners update.

	var/mutable_appearance/under_ma

	if(ispath(under)) //It's just a mapper-specified path
		under_ma = new()
		under_ma.icon = initial(under.icon)
		under_ma.icon_state = initial(under.icon_state)
		under_ma.color = initial(under.color)

	else //It's a real turf
		under_ma = new(under)

	if(under_ma)
		if(ispath(under,/turf/space) || istype(under,/turf/space)) //Space gets weird treatment
			under_ma.icon_state = "white"
			under_ma.plane = SPACE_PLANE
		us.underlays = list(under_ma)

	appearance = us

	after(src, 0, PROC_REF(update_breaklights)) // A turf changed meanwhile took the timer with it.

	return under

/// Only native collision packets can breach these tiles. The same art is
/// used by protected areas and ordinary non-flight shuttles.
/turf/simulated/shuttle/damage_sink(datum/damage_packet/packet)
	if(!(packet.flags & DAMAGE_PACKET_HULL_IMPACT))
		return 0
	return ..()

/turf/simulated/shuttle/atom_destruction(damage_flag as num|text)
	. = ..()
	// Keep the resident deck cell. A destroyed wall leaves a walkable breach.
	ChangeTurf(/turf/simulated/floor/plating)

CAPABILITIES(/turf/simulated/shuttle/floor)
	configure(atom_rules(uses_integrity = TRUE))

/turf/simulated/shuttle/floor
	max_integrity = FLOOR_INTEGRITY
	name = "floor"
	icon = 'icons/turf/flooring/shuttle.dmi'
	icon_state = "floor_blue"

/turf/simulated/shuttle/floor/red
	icon_state = "floor_red"

/turf/simulated/shuttle/floor/yellow
	icon_state = "floor_yellow"

/turf/simulated/shuttle/floor/darkred
	icon_state = "floor_dred"

/turf/simulated/shuttle/floor/purple
	icon_state = "floor_purple"

/turf/simulated/shuttle/floor/white
	icon_state = "floor_white"

/turf/simulated/shuttle/floor/black
	icon_state = "floor_black"

/turf/simulated/shuttle/floor/alien
	icon_state = "alienpod1"
	block_tele = TRUE

CAPABILITIES(/turf/simulated/shuttle/floor/alien)
	setup(PROC_REF(light_alien_pod))
	configure(light_glow(range = 3, power = 0.6, color = "#66ffff"))
	rolls(nameof(icon_state), PROC_REF(roll_look))

/turf/simulated/shuttle/floor/alien/proc/light_alien_pod() as null
	update_light()

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/turf/simulated/shuttle/floor/alien/proc/roll_look(datum/roller/R) as text
	return "alienpod[R.number(1, 9)]"


/turf/simulated/shuttle/floor/alienplating
	icon_state = "alienplating"
	block_tele = TRUE

// The actual temperature adjustment is defined if the SC or other future map is compiled.

/turf/simulated/shuttle/plating
	name = "plating"
	icon = 'icons/turf/floors.dmi'
	icon_state = "plating"

/turf/simulated/shuttle/plating/airless
	initial_gas_mix = AIRLESS_ATMOS
	oxygen = 0
	nitrogen = 0

//For 'carrying' otherwise empty turfs or stuff in space turfs with you or having holes in the floor or whatever.
/turf/simulated/shuttle/plating/carry
	name = "carry turf"
	icon = 'icons/turf/shuttle_parts.dmi'
	icon_state = "carry"
	takes_underlays = 1
	blocks_air = 1 //I'd make these unsimulated but it just fucks with so much stuff so many other places.

/// In game the carry turf shows its in-game sprite ("carry" is the map marker).
/turf/simulated/shuttle/plating/carry/draw(datum/look/look)
	..()
	look.state("carry_ingame")

/turf/simulated/shuttle/plating/airless/carry
	name = "airless carry turf"
	icon = 'icons/turf/shuttle_parts.dmi'
	icon_state = "carry"
	takes_underlays = 1
	blocks_air = 1

/// In game the carry turf shows its in-game sprite ("carry" is the map marker).
/turf/simulated/shuttle/plating/airless/carry/draw(datum/look/look)
	..()
	look.state("carry_ingame")

/turf/simulated/shuttle/plating/skipjack //Skipjack plating
	oxygen = 0
	nitrogen = MOLES_N2STANDARD + MOLES_O2STANDARD

/turf/simulated/shuttle/floor/skipjack //Skipjack floors
	name = "skipjack floor"
	icon_state = "floor_dred"
	oxygen = 0
	nitrogen = MOLES_N2STANDARD + MOLES_O2STANDARD

/turf/simulated/shuttle/floor/voidcraft
	name = "voidcraft tiles"
	icon_state = "void"

/turf/simulated/shuttle/floor/voidcraft/dark
	name = "voidcraft tiles"
	icon_state = "void_dark"

/turf/simulated/shuttle/floor/voidcraft/light
	name = "voidcraft tiles"
	icon_state = "void_light"

/turf/simulated/shuttle/floor/voidcraft/external // For avoiding active edges.
// The actual temperature adjustment is defined if the SC or other future map is compiled.

/turf/simulated/shuttle/floor/voidcraft/external/light

/turf/simulated/floor/tiled/material
	icon = 'icons/turf/floors.dmi'

/datum/decl/flooring/tiling/material
	name = "material floor"
	icon_base = "steel"
	icon = 'icons/turf/floors.dmi'
	flags = TURF_REMOVE_CROWBAR | TURF_CAN_BREAK

/turf/simulated/floor/tiled/material/uranium
	icon_state = "uranium"
	initial_flooring = /datum/decl/flooring/tiling/material/uranium
	COOLDOWN_DECLARE(event_cooldown)
	/// Mutex to prevent infinite recursion when propagating radiation pulses
	var/active = null as num|null

CAPABILITIES(/turf/simulated/floor/tiled/material/uranium)
	on_notice(/datum/notice/atom_propagate_rad_pulse, then(PROC_REF(radiate)))

/turf/simulated/floor/tiled/material/uranium/proc/radiate(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(active)
		return
	if(!COOLDOWN_FINISHED(src, event_cooldown))
		return
	active = TRUE
	radiation_pulse(
		src,
		max_range = 1,
		threshold = RAD_LIGHT_INSULATION,
		chance = URANIUM_IRRADIATION_CHANCE,
		minimum_exposure_time = URANIUM_RADIATION_MINIMUM_EXPOSURE_TIME,
		strength = 1
	)
	propagate_radiation_pulse()
	COOLDOWN_START(src, event_cooldown, 1.5 SECONDS)
	active = FALSE

/datum/decl/flooring/tiling/material/uranium
	name = "uranium floor"
	icon_base = "uranium"
	build_type = /obj/item/stack/tile/floor/uranium

/turf/simulated/floor/tiled/material/phoron
	icon_state = "phoron"
	initial_flooring = /datum/decl/flooring/tiling/material/phoron

/datum/decl/flooring/tiling/material/phoron
	name = "phoron floor"
	icon_base = "phoron"
	build_type = /obj/item/stack/tile/floor/phoron

/turf/simulated/floor/tiled/material/gold
	icon_state = "gold"
	initial_flooring = /datum/decl/flooring/tiling/material/gold

/datum/decl/flooring/tiling/material/gold
	name = "gold floor"
	icon_base = "gold"
	build_type = /obj/item/stack/tile/floor/gold

/datum/decl/flooring/tiling/material/silver
	name = "silver floor"
	icon_base = "silver"
	build_type = /obj/item/stack/tile/floor/silver

/turf/simulated/floor/tiled/material/diamond
	icon_state = "diamond"
	initial_flooring = /datum/decl/flooring/tiling/material/diamond

/datum/decl/flooring/tiling/material/diamond
	name = "diamond floor"
	icon_base = "diamond"
	build_type = /obj/item/stack/tile/floor/diamond

/turf/simulated/floor/flesh
	name = "flesh"
	desc = "This slick flesh ripples and squishes under your touch"
	icon_state = "flesh_floor"
	icon = 'icons/turf/stomach_vr.dmi'

/turf/simulated/floor/flesh/colour
	name = "flesh"
	desc = "This slick flesh ripples and squishes under your touch"
	icon_state = "c_flesh_floor"
	icon = 'icons/turf/stomach_vr.dmi'

// Old attackby: items do nothing here.
CAPABILITIES(/turf/simulated/floor/flesh)
	op("pass_item", item(/obj/item), label("Nothing"), passes())

/turf/simulated/floor/flesh
	resistance_flags = INDESTRUCTIBLE | BOMB_PROOF

/turf/simulated/floor/flock
	icon = 'icons/goonstation/featherzone.dmi'
	icon_state = "floor"

/turf/simulated/floor/flock/Crossed(atom/movable/AM)
	. = ..()
	if(isliving(AM))
		set_icon_state("floor-on")
		set_glow(src, GLOW(3, 3, "#26c5a9"))
		after(src, 5 SECONDS, PROC_REF(crossing_glow_off))

CAPABILITIES(/turf/simulated/shuttle/plating/airless/carry)
	op("carry_plating_item", item(/obj/item), label("Build"), then(PROC_REF(carry_plating_item)))

/// Old attackby: rods build a lattice, floor tiles plate it. This is gross.
/turf/simulated/shuttle/plating/airless/carry/proc/carry_plating_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/C = A.held
	if (istype(C, /obj/item/stack/rods))
		var/obj/structure/lattice/L = locate(/obj/structure/lattice, src)
		if(L)
			return OP_PASS
		var/obj/item/stack/rods/R = C
		if (R.use(1))
			to_chat(user, span_notice("Constructing support lattice ..."))
			play_sfx(src, SFX_WEAPONS_GENHIT)
			new/obj/structure/lattice(src)
		return OP_PASS

	if (istype(C, /obj/item/stack/tile/floor))
		var/obj/structure/lattice/L = locate(/obj/structure/lattice, src)
		if(L)
			var/obj/item/stack/tile/floor/S = C
			if (S.get_amount() < 1)
				return OP_PASS
			spent(L)
			play_sfx(src, SFX_WEAPONS_GENHIT)
			S.use(1)
			ChangeTurf(/turf/simulated/floor/airless)
			return OP_PASS
		else
			to_chat(user, span_warning("The plating is going to need some support."))
	return OP_PASS

/turf/simulated/shuttle/plating/airless/carry/is_solid_structure()
	return locate(/obj/structure/lattice, src)

/turf/simulated/floor/gorefloor
	name = "infected tile"
	desc = "Slick, sickly-squirming meat has grown in and out of cracks once empty. It pulsates intermittently, and with every beat, blood seeps out of pores."
	icon_state = "bloodfloor_1"
	icon = 'icons/goonstation/turf/meatland.dmi'

/turf/simulated/floor/gorefloor2
	name = "putrid mass"
	desc = "It is entirely made of sick, gurgling flesh. It is releasing a sickly odour."
	icon_state = "bloodfloor_2"
	icon = 'icons/goonstation/turf/meatland.dmi'

/turf/simulated/floor/flock/proc/crossing_glow_off() as null
	set_icon_state("floor")
	set_glow(src, GLOW(0, 0, "#ffffff"))


/// My turf (a relation view).
/datum/landed_holder/proc/my_turf() as /turf/simulated/shuttle
	return my_turf


/// The landed holder this floor owns (landed_holder_ref), or null.
/turf/simulated/shuttle/proc/landed_holder() as /datum/landed_holder
	return QDELETED(landed_holder_ref) ? null : landed_holder_ref

CAPABILITIES(/datum/landed_holder)
	ref_one(nameof(my_turf))
