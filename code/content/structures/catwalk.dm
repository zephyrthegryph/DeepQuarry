/obj/structure/catwalk
	name = "catwalk"
	desc = "Cats really don't like these things."
	icon = 'icons/turf/catwalks.dmi'
	icon_state = "catwalk"
	plane = DECAL_PLANE
	layer = DECAL_LAYER
	density = FALSE
	anchored = TRUE
	var/hatch_open = FALSE as num
	var/plating_color = null //: text|null
	var/plated_tile //: path|null
	var/static/plating_colors = list( //: list(path = text)
		/obj/item/stack/tile/floor = "#858a8f",
		/obj/item/stack/tile/floor/dark = "#4f4f4f",
		/obj/item/stack/tile/floor/white = "#e8e8e8",
		/obj/item/stack/tile/floor/techmaint = "#4d585b",
		/obj/item/stack/tile/floor/techgrey = "#363f43")
	max_integrity = 100
	var/delete_me = FALSE as num

/// A catwalk marked by a later-initializing twin is deleted; otherwise it absorbs the older catwalks on its tile and connects.
/obj/structure/catwalk/proc/settle_on_tile(mapload as num) as num
	if(delete_me)
		return INITIALIZE_HINT_QDEL
	for(var/obj/structure/catwalk/C in get_turf(src))
		if(C != src)
			if(!(C.flags & ATOM_INITIALIZED))
				C.delete_me = TRUE
			else
				consume(C)
	update_connections()

// neighbouring catwalks redraw and things on it may fall.
/obj/structure/catwalk/on_destroy(force as num)
	update_falling()
	..()

/obj/structure/catwalk/proc/update_falling() as null
	if(istype(loc, /turf/simulated/open)) after(loc, 0.1 SECONDS, TYPE_PROC_REF(/turf/simulated/open, update)) //We get called in Destroy() and things: the open turf, not us, owns the update.


/obj/structure/catwalk/draw(datum/look/look)
	..()
	look.state("")
	if(!hatch_open)
		for(var/i = 1 to 4)
			var/connect = connections?[i] || 0
			look.overlay(look_overlay_image(icon, "catwalk[connect]", dir = 1<<(i-1)))
	if(plating_color)
		look.overlay(look_overlay_image(icon, "plated", color = plating_color))

/// `leave_lattice`: sliced outside combat mode, so over open space the lattice stays.
/obj/structure/catwalk/atom_deconstruct(disassembled = TRUE as num, mob/user, leave_lattice = FALSE as num)
	play_sfx(src, SFX_ITEMS_WELDER)
	to_chat(user, span_notice("Slicing \the [src] joints ..."))
	//Lattice would delete itself, but let's save ourselves a new obj
	if(isopenspace(loc) && leave_lattice)
		new /obj/structure/lattice/(src.loc)
		new /obj/item/stack/rods(src.loc, 1)
	else
		new /obj/item/stack/rods(src.loc, 2)
	if(plated_tile)
		new plated_tile(src.loc)
	consume(src, user)

/// Old welder use: slice the catwalk apart with a lit welder. Outside combat mode (help) the lattice over open space stays.
/obj/structure/catwalk/proc/interaction_slice(datum/act/op/A) as num
	atom_deconstruct(TRUE, A.actor, FALSE)
	return OP_OK

/obj/structure/catwalk/proc/interaction_slice_keep(datum/act/op/A) as num
	atom_deconstruct(TRUE, A.actor, TRUE)
	return OP_OK

/obj/structure/catwalk/proc/plate_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/stack/tile/floor/ST = A.held
	if(plated_tile || !ST.use(1))
		return
	to_chat(user, span_notice("You plate \the [src]"))
	name = "plated catwalk"
	set_plated_tile(ST.type)
	add_fingerprint(user)
	for(var/tiletype in plating_colors)
		if(istype(ST, tiletype))
			set_plating_color(plating_colors[tiletype])


MSG_DEF_SELF(catwalk/plate_begins, span_notice("Placing tile..."))

CAPABILITIES(/obj/structure/catwalk)
	configure(obj_rules(debris_entry = list(/obj/item/stack/rods = 1)))
	setup(PROC_REF(settle_on_tile), mapload = TRUE)
	silicon_hand(adjacent = TRUE)
	smoothing()
	op("slice_keep", tool(TOOL_WELDER), stance(I_HELP), label("Slice apart, keeping the lattice"), wait(0), needs(req_welder_lit()), costs(RES_FUEL, 0), then(PROC_REF(interaction_slice_keep)))
	op("slice", tool(TOOL_WELDER), stance(I_DISARM, I_GRAB, I_HURT), label("Slice apart"), wait(0), needs(req_welder_lit()), costs(RES_FUEL, 0), then(PROC_REF(interaction_slice)))
	op("plate", item(/obj/item/stack/tile/floor), label("Plate"), when(not(nameof(plated_tile))), begins(MSG(catwalk/plate_begins)), wait(1 SECOND), then(PROC_REF(plate_done)))
	op("use_crowbar", tool(TOOL_CROWBAR), wait(0), then(PROC_REF(crowbar_used)))

/obj/structure/catwalk/proc/crowbar_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(plated_tile)
		set_hatch_open(!hatch_open)
		if(hatch_open)
			play_sfx(src, SFX_ITEMS_CROWBAR, 2)
			to_chat(user, span_notice("You pry open \the [src]'s maintenance hatch."))
			update_falling()
		else
			play_sfx(src, SFX_ITEMS_DECONSTRUCT, 2)
			to_chat(user, span_notice("You shut \the [src]'s maintenance hatch."))
	return OP_OK

/obj/structure/catwalk/atom_destruction(damage_flag as num|text)
	if(destroy_effects_once(src))
		visible_message(span_warning("\The [src] breaks down!"))
		play_sfx(src, SFX_EFFECTS_GRILLEHIT)
	return ..()

/obj/structure/catwalk/Crossed(atom/movable/AM)
	. = ..()
	if(isliving(AM) && !AM.is_incorporeal())
		play_sfx(src, SFX_EFFECTS_FOOTSTEP_CATWALK)

/obj/effect/catwalk_plated
	name = "plated catwalk spawner"
	icon = 'icons/turf/catwalks.dmi'
	icon_state = "catwalk_plated"
	density = TRUE
	anchored = TRUE
	plane = DECAL_PLANE
	layer = DECAL_LAYER
	var/tile = /obj/item/stack/tile/floor //: path
	var/platecolor = "#858a8f" as text

CAPABILITIES(/obj/effect/catwalk_plated)
	map_resolver(GLOBAL_PROC_REF(resolve_catwalk_plated), reads = list("platecolor", "tile"))

/// The map resolver of plated catwalk spawners: once the load is in place, a plated catwalk (unless
/// the tile already has one).
/proc/resolve_catwalk_plated(atom/loc, path /*: path */, list/varedits /*: list(text = json|path|/file|/icon|/datum) */) as num
	map_resolve_later(GLOBAL_PROC_REF(catwalk_plated_build), get_turf(loc), path, varedits)
	return TRUE

/proc/catwalk_plated_build(turf/T, path, list/varedits /*: record(platecolor = text, tile = path) */) as null
	var/obj/effect/catwalk_plated/P = path
	if(!T)
		return
	if(locate_within(T, /obj/structure/catwalk))
		WARNING("Frame Spawner: A catwalk already exists at [T.x]-[T.y]-[T.z]")
		return
	var/obj/structure/catwalk/C = new /obj/structure/catwalk(T)
	C.set_plated_tile(MAP_VAR(P, varedits, tile))
	C.set_plating_color(MAP_VAR(P, varedits, platecolor))
	C.name = "plated catwalk"

/obj/effect/catwalk_plated/dark
	icon_state = "catwalk_plateddark"
	tile = /obj/item/stack/tile/floor/dark
	platecolor = "#4f4f4f"

/obj/effect/catwalk_plated/white
	icon_state = "catwalk_platedwhite"
	tile = /obj/item/stack/tile/floor/white
	platecolor = "#e8e8e8"

/obj/effect/catwalk_plated/techmaint
	icon_state = "catwalk_techmaint"
	tile = /obj/item/stack/tile/floor/techmaint
	platecolor = "#4d585b"

/obj/effect/catwalk_plated/techfloor
	icon_state = "catwalk_techfloor"
	tile = /obj/item/stack/tile/floor/techgrey
	platecolor = "#363f43"

