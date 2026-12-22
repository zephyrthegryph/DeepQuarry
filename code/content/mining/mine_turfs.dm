/// What the adjacency index keeps of the four sides of a rock or sand tile: one bit per cardinal direction in each of three bytes.
#define ROCK_EDGE_SPACE_SHIFT 4
#define ROCK_EDGE_DENSE_SHIFT 8

/**********************Mineral deposits**************************/
/turf/open/fixed/mineral
	name = "impassable rock"
	icon = 'icons/turf/walls.dmi'
	icon_state = "rock-dark"
	density = TRUE
	opacity = 1 //Stops all my unsimulated tiles from being seethrough.

//add end


/turf/simulated/mineral //wall piece
	name = "rock"
	icon = 'icons/turf/walls.dmi'
	icon_state = "rock"
	oxygen = 0
	nitrogen = 0
	opacity = 1
	density = TRUE
	blocks_air = 1
	initial_temperature = T0C
	can_dirty = FALSE

	var/floor_name = "sand" as text
	var/rock_side_icon_state = "rock_side" as text
	var/sand_icon_state = "asteroid" as text
	var/rock_icon_state = "rock" as text
	var/sand_icon_path = 'icons/turf/flooring/asteroid.dmi' // Override this on a subtype turf if you want a custom icon
	var/rock_icon_path = 'icons/turf/walls.dmi' // Override this on a subtype turf if you want a custom icon
	var/random_icon = 0 as num

	var/tmp/datum/ore/mineral_static
	var/sand_dug as num|null
	var/mined_ore = 0 as num
	var/overlay_detail as text|null
	var/overlay_detail_icon_path = 'icons/turf/flooring/decals.dmi' // Override this on a subtype turf if you want a custom icon

	var/datum/geosample/geologic_data
	var/excavation_level = 0 as num
	var/list/finds //: list(/datum/find)
	var/next_rock = 0 as num
	var/archaeo_overlay = "" as text|null
	var/excav_overlay = "" as text
	var/last_find_name as text|null
	var/datum/artifact_find/artifact_find
	var/ignore_mapgen as num|null
	/// TRUE on blank generator-substrate turfs (expedition_blank.dmm): skips all
	/// Initialize-time decor (ore rolls, detail, update_icon) because a carve
	/// pass repaints the z-level immediately after load. See Initialize().
	var/pregen_substrate = FALSE as num

	var/static/list/ore_types = list( //: list(text = path)
		ORE_HEMATITE = /obj/item/ore/iron,
		ORE_URANIUM = /obj/item/ore/uranium,
		ORE_GOLD = /obj/item/ore/gold,
		ORE_SILVER = /obj/item/ore/silver,
		ORE_DIAMOND = /obj/item/ore/diamond,
		ORE_PHORON = /obj/item/ore/phoron,
		ORE_PLATINUM = /obj/item/ore/osmium,
		ORE_MHYDROGEN = /obj/item/ore/hydrogen,
		ORE_SAND = /obj/item/ore/glass,
		ORE_CARBON = /obj/item/ore/coal,
		ORE_VERDANTIUM = /obj/item/ore/verdantium,
		ORE_MARBLE = /obj/item/ore/marble,
		ORE_LEAD = /obj/item/ore/lead,
		ORE_COPPER = /obj/item/ore/copper,
		ORE_TIN = /obj/item/ore/tin,
		ORE_BAUXITE = /obj/item/ore/bauxite,
		ORE_VOPAL = /obj/item/ore/void_opal,
		ORE_PAINITE = /obj/item/ore/painite,
		ORE_QUARTZ = /obj/item/ore/quartz,
		ORE_RUTILE = /obj/item/ore/rutile
		,ORE_PENTLANDITE = /obj/item/ore/pentlandite
		,ORE_CHROMITE = /obj/item/ore/chromite
		,ORE_WOLFRAMITE = /obj/item/ore/wolframite
		,ORE_KAOLIN = /obj/item/ore/kaolin
	)

	turf_resource_types = TURF_HAS_MINERALS

CAPABILITIES(/turf/simulated/mineral)
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_by)))
	setup(PROC_REF(roll_ore_and_detail))
	owns_one(nameof(artifact_find), /datum/artifact_find)
	owns_one(nameof(geologic_data), /datum/geosample)
	owns_many(nameof(finds))
	on_change(nameof(density), ANY, then(PROC_REF(edge_inputs_changed)))
	// Each tool is its own op. Sand (not dense): dig a grave, dig a hole, collect fossils, lay a floor tile. Rock (dense): core sample, depth scan,
	// measure, the xenoarch multitool's scan, the shock maul, the pickaxe. Anything else touches the rock.
	op("mineral_dig_grave", item(/obj/item/shovel), when(not(nameof(density))), priority(OP_PRIORITY_DEFAULT), label("Dig a grave"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(dig_grave)))
	op("mineral_dig_hole", inputs(item(/obj/item/shovel), item(/obj/item/pickaxe)), when(not(nameof(density))), priority(OP_PRIORITY_DEFAULT - 1), label("Dig a hole"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy)), req_is(nameof(sand_dug), FALSE, because = MSG(mineral/already_dug)), req(PROC_REF(actor_on_turf), silent = TRUE), req(PROC_REF(held_digs_sand), silent = TRUE)),
		starts(PROC_REF(dig_hole_started)), wait(PROC_REF(dig_hole_time)), then(PROC_REF(dig_hole_done)))
	op("mineral_collect_fossil", item(/obj/item/storage/bag/fossils), when(not(nameof(density))), priority(OP_PRIORITY_DEFAULT - 1), label("Collect fossil"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(collect_fossil)))
	op("mineral_lay_floor", stack(/obj/item/stack/tile/floor, 1), when(not(nameof(density))), priority(OP_PRIORITY_DEFAULT - 1), label("Lay floor"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(lay_floor)))
	op("mineral_core_sample", item(/obj/item/core_sampler), when(nameof(density)), priority(OP_PRIORITY_DEFAULT - 1), label("Take a core sample"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(core_sample)))
	op("mineral_depth_scan", item(/obj/item/depth_scanner), when(nameof(density)), priority(OP_PRIORITY_DEFAULT - 1), label("Scan depth"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(depth_scan)))
	op("mineral_multitool_scan", item(/obj/item/xenoarch_multi_tool), when(nameof(density)), priority(OP_PRIORITY_DEFAULT), label("Scan depth"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(multitool_scan)))
	op("mineral_measure", inputs(item(/obj/item/measuring_tape), item(/obj/item/xenoarch_multi_tool)), when(nameof(density)), priority(OP_PRIORITY_DEFAULT - 1), label("Measure excavation"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), starts(PROC_REF(measure_started)), wait(1.5 SECONDS), then(PROC_REF(measure_done)))
	op("mineral_maul", item(/obj/item/melee/shock_maul), when(nameof(density)), priority(OP_PRIORITY_DEFAULT - 1), label("Smash the rock"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy)), req(PROC_REF(actor_on_turf), silent = TRUE), req(PROC_REF(held_maul_wielded), because = MSG(mineral/maul_unwielded))),
		then(PROC_REF(maul_smash)))
	op("mineral_pick", item(/obj/item/pickaxe), when(nameof(density)), priority(OP_PRIORITY_DEFAULT - 1), label("Dig"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy)), req(PROC_REF(actor_on_turf), silent = TRUE)),
		starts(PROC_REF(pick_started)), wait(PROC_REF(pick_time)), then(PROC_REF(pick_done)))
	op("mineral_touch", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 2), label("Touch"),
		needs(req(PROC_REF(actor_dexterous_holds), because = MSG(mineral/clumsy))), then(PROC_REF(touched_with_item)))

/turf/simulated/mineral/ChangeTurf(turf/N /*: path /turf */, tell_universe as num, force_lighting_update as num, preserve_outdoors as num)
	clear_ore_effects()
	. = ..()


/turf/simulated/mineral/ignore_mapgen
	ignore_mapgen = 1

/turf/simulated/mineral/floor
	name = "sand"
	icon = 'icons/turf/flooring/asteroid.dmi'
	icon_state = "asteroid"
	density = FALSE
	opacity = 0
	blocks_air = 0
	can_build_into_floor = TRUE


/turf/simulated/mineral/floor/ignore_mapgen
	ignore_mapgen = 1

// Both return TRUE only when the turf actually changed state — the cave carver
// uses this to skip the post-carve update_icon pass for the (majority of)
// cells that were already the right type.
/turf/simulated/mineral/proc/make_floor() as num
	if(!density && !opacity)
		return FALSE
	set_density(FALSE)
	set_opacity(0)
	set_blocks_air(0)
	can_build_into_floor = TRUE
	// The carved floor's air is made when something first reads it (turf_air()); Rust gives the cell its gas when the turf re-registers.
	clear_ore_effects()
	update_general()
	return TRUE

/turf/simulated/mineral/proc/make_wall() as num
	if(density && opacity)
		return FALSE
	set_density(TRUE)
	set_opacity(1)
	set_blocks_air(1)
	can_build_into_floor = FALSE
	// re-walling a carved mineral: drop the air mixture so we don't
	// leave a stale gas pocket inside a solid wall. air_update_turf below
	// will then rebuild adjacency excluding this turf.
	if(turf_air())
		QDEL_NULL(_air)
	update_general()
	return TRUE

/turf/simulated/mineral/proc/update_general() as null
	recalculate_directional_opacity()
	if(SSticker && round_game_state() == GAME_STATE_PLAYING)
		reconsider_lights()
		if(SSair)
			SSair.mark_for_update(src)

/// Rolls its ore and its rock detail per tile.
/turf/simulated/mineral/proc/roll_ore_and_detail() as null
	if(pregen_substrate)
		// Blank generator substrate (expedition_blank.dmm): the cave carver
		// re-rolls ore, repaints icons and re-details every touched cell right
		// after load, so decor work here is 65k redundant update_icon/neighbor
		// scans per site generation. Skip it; the carve pass owns the visuals.
		return
	if(turf_resource_types & TURF_HAS_RARE_ORE)
		make_ore(1)
	else if (turf_resource_types & TURF_HAS_ORE)
		make_ore()
	if(prob(20))
		set_overlay_detail("asteroid[rand(0,9)]")
	if(random_icon)
		set_dir(pick(GLOB.alldirs))

/// Rock made during the round spreads its ore too, unless it is the generator's blank substrate (the carver owns that).
/turf/simulated/mineral/runtime_after_init()
	return !pregen_substrate

/// Ore spreads to the rock around it, once that exists. Rock takes no planet sunlight (no ..()).
/turf/simulated/mineral/sim_after_init(datum/act/timer/A)
	if(density && mineral())
		MineralSpread()

/// The rock draws its sprite, a lip toward each open side and the archaeology marks; the sand draws its dug mark, its edge against space and the rock
/// around it, and its detail. Which sides are open, space or rock is kept by the adjacency index (rock_edges, code/game/turfs/turf_edges.dm).
/turf/simulated/mineral/draw(datum/look/look)
	..()
	if(density)
		look.identity(name = mineral() ? "[mineral().display_name] deposit" : "rock")
		look.set_icon(rock_icon_path)
		look.state(rock_icon_state)
		for(var/direction in GLOB.cardinal)
			if(rock_edges & direction)
				look.overlay(CACHED_KEY(rock_border_overlays, "[rock_side_icon_state]_[direction]_32", rock_side_icon_state, direction, 32))
		look.overlay(archaeo_overlay, archaeo_overlay)
		look.overlay(excav_overlay, excav_overlay)
		return
	look.identity(name = floor_name)
	look.set_icon(sand_icon_path)
	look.state(sand_icon_state)
	look.overlay("dug_overlay", !!sand_dug) // a null condition would take the default, TRUE
	for(var/direction in GLOB.cardinal)
		if(rock_edges & (direction << ROCK_EDGE_SPACE_SHIFT))
			look.overlay(CACHED_KEY(rock_border_overlays, "asteroid_edge_[direction]_0", "asteroid_edge", direction, 0))
		else if(rock_edges & (direction << ROCK_EDGE_DENSE_SHIFT))
			look.overlay(CACHED_KEY(rock_border_overlays, "[rock_side_icon_state]_[direction]_32", rock_side_icon_state, direction, 32))
	look.overlay(overlay_detail, icon = overlay_detail_icon_path)

/// The sides of this tile that are open (a neighbour that is not dense), that face open space (not the cracked asteroid) and that face rock, written by
/// the adjacency index.
/turf/simulated/mineral/var/rock_edges = 0 as num

/turf/simulated/mineral/edges_changed(mask /*: num */)
	..()
	var/edges = 0
	for(var/direction in GLOB.cardinal)
		var/turf/T = get_step(src, direction)
		if(!T)
			continue
		if(!T.density)
			edges |= direction
		if(istype(T, /turf/space) && !istype(T, /turf/space/cracked_asteroid))
			edges |= direction << ROCK_EDGE_SPACE_SHIFT
		else if(T.density)
			edges |= direction << ROCK_EDGE_DENSE_SHIFT
	set_rock_edges(edges)
	log_edge_trace("[type] at [x],[y],[z]: rock edges [rock_edges]")


/// Rock is drilled out by a blast rather than losing integrity.
// ALLOW(sys_entry_override): the blast sink of rock: it is drilled out (GetDrilled) instead of losing integrity (damage.md D-turf), so this is where the hit lands, not a reaction to it
/turf/simulated/mineral/receive_explosion(severity as num)
	if(resistance_flags & BOMB_PROOF)
		return 0
	if(react_to_entry(DAMAGE_ENTRY_EXPLOSION, severity)) // the ladder below is not a DAMAGE_ENTRY_EXPLOSION packet
		return 0
	switch(round(severity))
		if(2.0)
			if (prob(70))
				mined_ore = 1 //some of the stuff gets blown up
				GetDrilled()
		if(1.0)
			mined_ore = 2 //some of the stuff gets blown up
			GetDrilled()

	if(severity <= 2) // Now to expose the ore lying under the sand.
		after(src, 0.1 SECONDS, PROC_REF(expose_ore)) // Otherwise most of the ore is lost to the explosion, which makes this rather moot.

/// After a blast: the ore lying under the sand spills out.
/turf/simulated/mineral/proc/expose_ore() as null
	for(var/ore in resources)
		var/amount_to_give = rand(CEILING(resources[ore]/2, 1), resources[ore])  // Should result in at least one piece of ore.
		var/oretype = ore_types[ore]
		if(!oretype)
			return // this turf can't give that type
		for(var/i=1, i <= amount_to_give, i++)
			new oretype(src)
		resources[ore] = 0

/turf/simulated/mineral/bullet_act(obj/item/projectile/Proj) // only emitters for now
	if(Proj.excavation_amount)
		var/newDepth = excavation_level + Proj.excavation_amount // Used commonly below
		if(newDepth >= 200) // first, if the turf is completely drilled then don't bother checking for finds and just drill it
			GetDrilled(0)

		//destroy any archaeological finds
		if(finds && finds.len)
			var/datum/find/F = finds[1]
			if(newDepth > F.excavation_required) // Digging too deep with something as clumsy or random as a blaster will destroy artefacts
				rel_remove(src, nameof(finds), finds[1])
				if(prob(50))
					artifact_debris()

		set_excavation_level(excavation_level + Proj.excavation_amount)
		update_archeo_overlays(Proj.excavation_amount)

/// The bump notice: `AM` walked into it (was Bumped()).
/turf/simulated/mineral/proc/bumped_by(datum/notice/bumped/bump_act) as null
	var/datum/notice/bumped/N = bump_act
	var/atom/movable/AM = N.bumper


	if(!density)
		return .

	if(ishuman(AM))
		var/mob/living/carbon/human/H = AM
		var/obj/item/held_item = H.get_inactive_hand()
		if(istype(held_item, /obj/item/pickaxe))
			var/obj/item/pickaxe/P = held_item
			src.attackby(P, H)

	else if(istype(AM,/mob/living/silicon/robot))
		var/mob/living/silicon/robot/R = AM
		if(istype(R.module_active,/obj/item/pickaxe))
			attackby(R.module_active,R)

	else if(istype(AM,/obj/mecha))
		var/obj/mecha/M = AM
		if(istype(M.selected,/obj/item/mecha_parts/mecha_equipment/tool/drill))
			M.selected.action(src)

/turf/simulated/mineral/proc/MineralSpread() as null
	if(mineral() && mineral().spread)
		for(var/trydir in GLOB.cardinal)
			if(prob(mineral().spread_chance))
				var/turf/simulated/mineral/target_turf = get_step(src, trydir)
				if(istype(target_turf) && target_turf.density && !target_turf.mineral())
					target_turf.set_mineral_static(mineral())
					target_turf.UpdateMineral()
					target_turf.MineralSpread()


/turf/simulated/mineral/proc/UpdateMineral() as null
	clear_ore_effects()
	if(mineral())
		new /obj/effect/mineral(src)

MSG_DEF_SELF(mineral/clumsy, "you don't have the dexterity to do this")

/// Requirement: the actor can use tools.
/turf/simulated/mineral/proc/actor_dexterous_holds(datum/act/op/A) /*returns: path*/
	return (!!A.actor.IsAdvancedToolUser()) ? null : MSG(mineral/clumsy)

MSG_DEF_SELF(mineral/already_dug, span_warning("This area has already been dug."))
MSG_DEF_SELF(mineral/maul_unwielded, span_warning("It must be wielded in two hands to be used for mining!"))

/// Requirement: the held tool digs sand (a shovel, or a pickaxe that digs sand).
/turf/simulated/mineral/proc/held_digs_sand(datum/act/op/A) /*returns: path*/
	if(istype(A.held, /obj/item/shovel))
		return null // a shovel in grave mode is taken by the grave op above
	var/obj/item/pickaxe/P = A.held
	return (istype(P) && P.sand_dig) ? null : /datum/msg/req_silent

/// Requirement: the actor stands on a turf (not inside a locker or a mech).
/turf/simulated/mineral/proc/actor_on_turf(datum/act/op/A) /*returns: path*/
	return isturf(A.actor.loc) ? null : /datum/msg/req_silent

/// Requirement: the held shock maul is wielded in two hands.
/turf/simulated/mineral/proc/held_maul_wielded(datum/act/op/A) /*returns: path*/
	var/obj/item/melee/shock_maul/S = A.held
	return (istype(S) && S.wielded) ? null : MSG(mineral/maul_unwielded)

/// A shovel in grave mode digs a grave; otherwise it declines to the hole op below.
/turf/simulated/mineral/proc/dig_grave(datum/act/op/A) as num
	var/obj/item/shovel/S = A.held
	if(!S.grave_mode)
		return OP_DECLINE
	shovel_dig_grave(A.actor, S)
	return OP_OK

/turf/simulated/mineral/proc/dig_hole_started(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You start digging."))
	play_sfx(A.actor, SFX_EFFECTS_RUSTLE1)

/// A fossil bag in collection mode picks up a fossil lying here; otherwise (or with none here) it declines to touching the rock.
/turf/simulated/mineral/proc/collect_fossil(datum/act/op/A) as num
	var/obj/item/storage/bag/fossils/S = A.held
	var/obj/item/fossil/F = locate_within(src, /obj/item/fossil)
	if(!S.collection_mode || !F)
		return OP_DECLINE
	F.attackby(S, A.actor)
	return OP_OK

/turf/simulated/mineral/proc/lay_floor(datum/act/op/A) as num
	play_sfx(src, SFX_WEAPONS_GENHIT)
	ChangeTurf(/turf/simulated/floor)
	return OP_OK

/// This lets us get a sample of the artifact core... This is JUST used for fluff.
/turf/simulated/mineral/proc/core_sample(datum/act/op/A) as num
	geologic_data.UpdateNearbyArtifactInfo(src)
	var/obj/item/core_sampler/C = A.held
	C.sample_item(src, A.actor)
	return OP_OK

/turf/simulated/mineral/proc/depth_scan(datum/act/op/A) as num
	var/obj/item/depth_scanner/C = A.held
	C.scan_atom(A.actor, src)
	return OP_OK

/// The xenoarch multitool scans in scanning mode; in measuring mode it declines to the measure op below.
/turf/simulated/mineral/proc/multitool_scan(datum/act/op/A) as num
	var/obj/item/xenoarch_multi_tool/C = A.held
	if(!C.mode)
		return OP_DECLINE
	C.depth_scanner.scan_atom(A.actor, src)
	return OP_OK

/turf/simulated/mineral/proc/measure_started(datum/act/op/A) as null
	if(istype(A.held, /obj/item/xenoarch_multi_tool))
		act_message(A.actor, src, MSG_SELF(span_notice("You extend %I% over %T%, a flurry of red beams scanning %T%'s surface!")), \
			MSG_OTHERS(span_infoplain(span_bold("%U%") + " extends %I% over %T%, a flurry of red beams scanning %T%'s surface!")), \
			item = A.held)
		return
	act_message(A.actor, src, MSG_SELF(span_notice("You extend %I% towards %T%.")), \
		MSG_OTHERS(span_infoplain(span_bold("%U%") + " extends \a [A.held] towards %T%.")), \
		item = A.held)

/// One maul blow: breaks finds dug too deep, deepens the excavation and drops debris, or mines the rock out.
/turf/simulated/mineral/proc/maul_smash(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/melee/shock_maul/S = A.held
	var/newDepth = excavation_level + S.excavation_amount // Used commonly below

	//handle any archaeological finds we might uncover
	var/fail_message = ""
	if(finds && finds.len)
		var/datum/find/F = finds[1]
		if(newDepth > F.excavation_required) // Digging too deep can break the item. At least you won't summon a Balrog (probably)
			fail_message = ". <b>[pick("There is a crunching noise","[S] collides with some different rock","Part of the rock face crumbles away","Something breaks under [S]")]</b>"
			wreckfinds(S.destroy_artefacts)

	to_chat(user, span_notice("You smash through \the [src][fail_message]."))
	if(S.status != 0) //We're on. This isn't just a == 1 in case someone adds some weird functionality in the future to give it multiple states.
		user.visible_message(span_warning("\The [src] discharges with a thunderous, hair-raising crackle!"))
		play_sfx(src, SFX_WEAPONS_RESONATOR_BLAST)
	else
		user.visible_message(span_warning("\The [src] plows into the rock with a thunk, smashing it to pieces."))
		playsound(src, get_sfx(SFX_PICKAXE), 35, 1, -1) //Weak. Not on. Just as good as a normal pick.

	if(newDepth >= 200) // This means the rock is mined out fully
		if(S.destroy_artefacts)
			GetDrilled(0)
		else
			excavate_turf()
		return OP_OK

	set_excavation_level(excavation_level + S.excavation_amount)
	update_archeo_overlays(S.excavation_amount)
	rel_set(src, nameof(geologic_data), geosample_of(src))
	//drop some rocks
	next_rock += S.excavation_amount
	while(next_rock > 50)
		next_rock -= 50
		var/obj/item/ore/archeology_debris/O = new(src)
		geologic_data.UpdateNearbyArtifactInfo(src)
		rel_set(O, nameof(O.geologic_data), geologic_data.copy())
	return OP_OK

/// The pick stroke starts: the sound, and finds the stroke will dig past are broken now.
/turf/simulated/mineral/proc/pick_started(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/pickaxe/P = A.held
	playsound(user, P.drill_sound, 20, 1)
	var/newDepth = excavation_level + P.excavation_amount
	var/fail_message = ""
	if(finds && finds.len)
		var/datum/find/F = finds[1]
		if(newDepth > F.excavation_required) // Digging too deep can break the item. At least you won't summon a Balrog (probably)
			fail_message = ". <b>[pick("There is a crunching noise","[P] collides with some different rock","Part of the rock face crumbles away","Something breaks under [P]")]</b>"
			wreckfinds(P.destroy_artefacts)
	user.balloon_alert(user, "you start [P.drill_verb][fail_message].")

/// Any other item touches the rock, as a bare hand would.
/turf/simulated/mineral/proc/touched_with_item(datum/act/op/A) as num
	return attack_hand(A.actor) ? OP_OK : OP_PASS

/// How long the dig takes: the shovel's or the pickaxe's speed (forty when it is neither).
/turf/simulated/mineral/proc/dig_hole_time(datum/act/op/A) as num
	if(istype(A.held, /obj/item/shovel))
		var/obj/item/shovel/S = A.held
		return S.digspeed
	if(istype(A.held, /obj/item/pickaxe))
		var/obj/item/pickaxe/P = A.held
		return P.digspeed
	return 40

/turf/simulated/mineral/proc/dig_hole_done(datum/act/op/A) as null
	to_chat(A.actor, span_notice("You dug a hole."))
	GetDrilled()

/turf/simulated/mineral/proc/measure_done(datum/act/op/A) as null
	to_chat(A.actor, span_notice("\The [src] has been excavated to a depth of [excavation_level]cm."))

/// How long the pick takes: the pickaxe's dig speed.
/turf/simulated/mineral/proc/pick_time(datum/act/op/A) as num
	if(istype(A.held, /obj/item/pickaxe))
		var/obj/item/pickaxe/P = A.held
		return P.digspeed
	return 40

/turf/simulated/mineral/proc/pick_done(datum/act/op/A) as null
	var/mob/user = A.actor
	if(!density || !istype(A.held, /obj/item/pickaxe))
		return
	var/obj/item/pickaxe/P = A.held
	var/newDepth = excavation_level + P.excavation_amount
	if(finds && finds.len)
		var/datum/find/F = finds[1]
		if(newDepth == F.excavation_required) // When the pick hits that edge just right, you extract your find perfectly, it's never confined in a rock
			excavate_find(1, F)
		else if(newDepth > F.excavation_required)
			excavate_find(prob(10), F) //A 1 in 10 chance to get it out perfectly seems fine if you're not being careful.

	user.balloon_alert(user, "you finish [P.drill_verb] \the [src].")

	if(newDepth >= 200) // This means the rock is mined out fully
		if(P.destroy_artefacts)
			GetDrilled(0)
		else
			excavate_turf()
		return

	set_excavation_level(excavation_level + P.excavation_amount)
	update_archeo_overlays(P.excavation_amount)
	rel_set(src, nameof(geologic_data), geosample_of(src))
	//drop some rocks
	next_rock += P.excavation_amount
	while(next_rock > 50)
		next_rock -= 50
		var/obj/item/ore/archeology_debris/O = new(src)
		geologic_data.UpdateNearbyArtifactInfo(src)
		rel_set(O, nameof(O.geologic_data), geologic_data.copy())

//THIS IS THE 'YOU HIT AN ARTIFACT AND ARE GOING TOO DEEP' PROC. This is NOT the 'you destroyed the turf' proc. For that, look at 'GetDrilled'
/turf/simulated/mineral/proc/wreckfinds(destroy = FALSE as num) as null
	if(!destroy) //nondestructive methods have a chance of letting you step away to not trash things
		if(prob(10))	//This is to keep  you from just running into an artifact turf over and over and over and over while also keeping a small % chance to cause a small rock to drop if you truly accidentally went too deep.
						//Technically you CAN KEEP RUNNING INTO THE TILE but like, you're wasting so much time at that point. Just buy a pick set from the mining vendor.
			excavate_find(prob(1), finds[1]) //1 in 100 chance of digging it out
	else //destructive methods will always destroy finds, no bowls menacing with spikes for you
		rel_remove(src, nameof(finds), finds[1])
		artifact_debris()

/turf/simulated/mineral/proc/update_archeo_overlays(excavation_amount = 0 as num) as null
	//archaeo overlays
	if(!archaeo_overlay && finds && finds.len)
		var/datum/find/F = finds[1]
		if(F.excavation_required <= excavation_level + F.view_range)
			set_archaeo_overlay("overlay_archaeo[rand(1,3)]")

	else if(archaeo_overlay && (!finds || !finds.len))
		set_archaeo_overlay(null)

	//there's got to be a better way to do this
	var/update_excav_overlay = 0
	if(excavation_level >= 150)
		if(excavation_level - excavation_amount < 150)
			update_excav_overlay = 1
	else if(excavation_level >= 100)
		if(excavation_level - excavation_amount < 100)
			update_excav_overlay = 1
	else if(excavation_level >= 50)
		if(excavation_level - excavation_amount < 50)
			update_excav_overlay = 1

	//update overlays displaying excavation level
	if( !(excav_overlay && excavation_level > 0) || update_excav_overlay )
		var/excav_quadrant = round(excavation_level / 25) + 1
		if(excav_quadrant > 5)
			excav_quadrant = 5
		set_excav_overlay("overlay_excv[excav_quadrant]_[rand(1,3)]")

/turf/simulated/mineral/proc/clear_ore_effects() as null
	turf_resource_types &= ~(TURF_HAS_ORE | TURF_HAS_RARE_ORE)
	for(var/obj/effect/mineral/M in contents)
		consume(M)

/turf/simulated/mineral/proc/DropMineral() as /obj/item/ore
	if(!mineral())
		return
	clear_ore_effects()
	rel_set(src, nameof(geologic_data), geosample_of(src))
	var/new_ore_path = mineral().ore
	var/obj/item/ore/O = new new_ore_path(src)
	if(istype(O))
		geologic_data.UpdateNearbyArtifactInfo(src)
		rel_set(O, nameof(O.geologic_data), geologic_data.copy())
	return O

/turf/simulated/mineral/proc/excavate_turf() as null
	var/obj/structure/boulder/B
	if(artifact_find)
		//boulder with an artifact inside
		B = new(src)
		// The boulder takes the find over from this turf (the turf is drilled away next).
		rel_move(src, nameof(artifact_find), B, nameof(B.artifact_find_static))

	if(B)
		GetDrilled(0)
	else
		GetDrilled(1)
	return

/turf/simulated/mineral/proc/GetDrilled(artifact_fail /*: /atom/movable|num */ = 0) as null

	if(!density)
		if(!sand_dug)
			set_sand_dug(1)
			for(var/i=0;i<5;i++)
				new/obj/item/ore/glass(src)
		return

	if (mineral() && mineral().result_amount)

		//if the turf has already been excavated, some of it's ore has been removed
		for (var/i = 1 to mineral().result_amount - mined_ore)
			DropMineral()

	GLOB.rocks_drilled_roundstat++

	//destroyed artifacts have weird, unpleasant effects
	//make sure to destroy them before changing the turf though
	if(finds && finds.len && prob(10)) //You destroyed an artifact turf!
		var/pain = 0
		if(prob(50))
			pain = 1
		for(var/mob/living/M in exterior_range(src, 5)) //Let's only hit people nearby us.
			to_chat(M, span_danger("[pick("A high-pitched [pick("keening","wailing","whistle")]","A rumbling noise like [pick("thunder","heavy machinery")]")] somehow penetrates your mind before fading away!"), type = MESSAGE_TYPE_WARNING)
			if(pain)
				flick("hud_used?.pain",hud_of(M)?.pain)
			M.flash_eyes()
			if(prob(50))
				M.status_at_least(STAT_STUNNED, 5)
			M.status_adjust(STAT_JITTERY, 50) //SHAKY this used to be 1000(seizure) but I toned it to 50 to be less aggressive.
		if(prob(25))
			excavate_find(prob(25), finds[1])
		if(prob(2))
			var/anomaly = pick(FLUX_ANOMALY, GRAVITATIONAL_ANOMALY, PYRO_ANOMALY, HALLUCINATION_ANOMALY)
			generate_anomaly(get_turf(src), anomaly, 1, FALSE)
	else if(rand(1,500) == 1)
		visible_message(span_notice("An old dusty crate was buried within!"))
		new /obj/structure/closet/crate/secure/loot(src)

	make_floor()

/turf/simulated/mineral/proc/excavate_find(is_clean = 0 as num, datum/find/F) as null
	//with skill and luck, players can cleanly extract finds
	//otherwise, they come out inside a chunk of rock
	rel_set(src, nameof(geologic_data), geosample_of(src))
	var/obj/item/X
	if(is_clean)
		X = new /obj/item/archaeological_find(src, F.find_type)
	else
		X = new /obj/item/strangerock(src, F.find_type)
		geologic_data.UpdateNearbyArtifactInfo(src)
		var/obj/item/strangerock/SR = X
		rel_set(SR, nameof(SR.geologic_data), geologic_data.copy())

	//some find types delete the /obj/item/archaeological_find and replace it with something else, this handles when that happens
	//yuck
	var/display_name = "Something"
	if(last_find_name)
		display_name = last_find_name

	//This is affected by 'prob_delicate' in finds.dm. As of writing, this has been set to 0 because the suspension field is just one extra piece that makes
	//Xenoarch that much more confusing, and the intent of this PR is to make it more friendly to get into.
	//many finds are ancient and thus very delicate - luckily there is a specialised energy suspension field which protects them when they're being extracted
	if(prob(F.prob_delicate))
		var/obj/effect/suspension_field/S = locate_on(src, /obj/effect/suspension_field)
		if(!S)
			if(X)
				visible_message(span_danger("\The [pick("[display_name] crumbles away into dust","[display_name] breaks apart")]."), chat_type = MESSAGE_TYPE_WARNING)
				consume(X)

	rel_remove(src, nameof(finds), F)

/turf/simulated/mineral/proc/artifact_debris(severity = 0 as num) as null
	//cael's patented random limited drop componentized loot system!
	//sky's patented non-mischievious overhaul!

	//Give a random amount of loot from 1 to 3 or 5, varying on severity.
	for(var/j in 1 to rand(1, 3 + max(min(severity, 1), 0) * 2))
		switch(rand(1,7))
			if(1)
				new /obj/item/stack/rods(src, rand(5,25))
			if(2)
				new /obj/item/stack/material/plasteel(src, rand(5,25))
			if(3)
				new /obj/item/stack/material/steel(src, rand(5,25))
			if(4)
				new /obj/item/stack/material/plasteel(src, rand(5,25))
			if(5)
				for(var/i=1 to rand(1,3))
					new /obj/item/material/shard(src)
			if(6)
				for(var/i=1 to rand(1,3))
					new /obj/item/material/shard/phoron(src)
			if(7)
				new /obj/item/stack/material/uranium(src, rand(5,25))

/turf/simulated/mineral/proc/make_ore(rare_ore as num) as null
	if(mineral() || ignore_mapgen || ignore_oregen)
		return

	var/mineral_name
	if(rare_ore)
		mineral_name = pickweight(list(ORE_MARBLE = 5, ORE_QUARTZ = 15, ORE_COPPER = 10, ORE_TIN = 5, ORE_BAUXITE = 5, ORE_URANIUM = 15, ORE_PLATINUM = 20, ORE_HEMATITE = 15, ORE_RUTILE = 20, ORE_CARBON = 15, ORE_DIAMOND = 3, ORE_GOLD = 15, ORE_SILVER = 15, ORE_PHORON = 25, ORE_LEAD = 5, ORE_VOPAL = 1, ORE_VERDANTIUM = 2, ORE_PAINITE = 1))

	else
		mineral_name = pickweight(list(ORE_MARBLE = 3, ORE_QUARTZ = 10, ORE_COPPER = 20, ORE_TIN = 15, ORE_BAUXITE = 15, ORE_URANIUM = 10, ORE_PLATINUM = 10, ORE_HEMATITE = 70, ORE_RUTILE = 15, ORE_CARBON = 70, ORE_DIAMOND = 2, ORE_GOLD = 10, ORE_SILVER = 10, ORE_PHORON = 20, ORE_LEAD = 3, ORE_VOPAL = 1, ORE_VERDANTIUM = 1, ORE_PAINITE = 1))

	if(mineral_name && (mineral_name in GLOB.ore_data))
		var/datum/ore/mineral = GLOB.ore_data[mineral_name]
		set_mineral_static(mineral)
		UpdateMineral()

// V5 turfs


// === merged from mine_turfs_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/turf/simulated/mineral
	var/ignore_oregen = FALSE as num
	var/ignore_cavegen = FALSE as num


/turf/simulated/mineral/ignore_cavegen
	ignore_cavegen = TRUE


/turf/simulated/mineral/vacuum
	oxygen = 0
	nitrogen = 0
	initial_temperature	= TCMB

/turf/simulated/mineral/floor/vacuum
	oxygen = 0
	nitrogen = 0
	initial_temperature	= TCMB


/// Accessor for a shared definition.
/turf/simulated/mineral/proc/mineral() as /datum/ore
	return mineral_static
