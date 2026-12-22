// reparent /turf/simulated → /turf/open so it inherits LINDA's
// full gas-spread + visuals + adjacency + spacewind machinery. This is the
// intended shape; without it, /turf/simulated tiles never enter LINDA's
// turf graph so gases stay where vents push them and never render. Floors
// get air via /turf/open/Initialize (because blocks_air defaults FALSE);
// walls keep their existing blocks_air=1 and remain inert.

/turf/simulated
	parent_type = /turf/open
	name = "station"
	var/wet = TURFSLIP_DRY as num

	//Mining resources (for the large drills).
	var/turf_resource_types as num|null
	var/list/resources //: list(text = num)

	oxygen = MOLES_O2STANDARD
	nitrogen = MOLES_N2STANDARD
	var/can_dirty = TRUE as num	// If false, tile never gets dirty
	var/can_start_dirty = TRUE as num	// If false, cannot start dirty roundstart
	var/dirty_prob = 2 as num	// Chance of being dirty roundstart
	var/dirt = 0 as num
	var/special_temperature as num|null //Used for turf HE-Pipe interaction
	var/climbable = FALSE as num //Adds proc to wall if set to TRUE on its initialization, defined here since not all walls are subtypes of wall

	var/icon_edge = 'icons/turf/outdoors_edge.dmi'	//Allows for alternative edge icon files

// This is not great.
/turf/simulated/proc/wet_floor(wet_val = 1 as num) as null
	if(wet >= TURFSLIP_ICE)	//Can't mop up ice
		return
	set_wet(wet_val)
	if(after_pending(src, "wet_cleanup_timer"))
		cancel_after(src, "wet_cleanup_timer")
	if(wet == TURFSLIP_LUBE)
		after(src, 160 SECONDS, PROC_REF(wet_floor_finish), key = "wet_cleanup_timer")
	else
		after(src, 40 SECONDS, PROC_REF(wet_floor_finish), key = "wet_cleanup_timer")

/turf/simulated/proc/wet_floor_finish() as null
	set_wet(TURFSLIP_DRY)
	if(after_pending(src, "wet_cleanup_timer"))
		cancel_after(src, "wet_cleanup_timer")

/turf/simulated/proc/freeze_floor() as null
	if(!wet) // Water is required for it to freeze.
		return
	set_wet(TURFSLIP_ICE)
	after(src, 5 MINUTES, PROC_REF(snow_dries))

// A turf's verbs are declared, never granted per turf: no store entry on any turf, so a
// ChangeTurf() leaves nothing behind for the new turf (the old one's verbs go with its type).

/// A simulated turf is holy in the chapel, settles what lies under it and joins its planet's weather once it is made.
/turf/simulated/proc/simulated_start() as null
	if(istype(loc, /area/chapel))
		holy = 1
	levelupdate()
	if(SSplanets?.planet_at_z(z) && is_outdoors()) // only a planet's z keeps its outdoor turfs (weather, sun): elsewhere nothing reads them
		SSplanets.addTurf(src)

/turf/simulated/examine(mob/user)
	. = ..()
	if(climbable)
		. += "This [src] looks climbable."


/turf/simulated/proc/AddTracks(typepath /*: path */,bloodDNA /*: list(text = text) */,comingdir /*: num */,goingdir /*: num */,bloodcolor="#A10808" as text) as null
	var/obj/effect/decal/cleanable/blood/tracks/tracks = locate_on(src, typepath)
	if(!tracks)
		tracks = new typepath(src)
	tracks.AddTracks(bloodDNA,comingdir,goingdir,bloodcolor)

/turf/simulated/proc/update_dirt() as null
	if(can_dirty)
		dirt = min(dirt+1, 101)
		if (dirt > 50) // only a dirty floor looks for its overlay: the turf's contents are not walked on every step of a clean one
			var/obj/effect/decal/cleanable/dirt/dirtoverlay = locate(/obj/effect/decal/cleanable/dirt, src)
			if (!dirtoverlay)
				dirtoverlay = new/obj/effect/decal/cleanable/dirt(src)
			var/dirt_alpha = min((dirt - 50) * 5, 255)
			if(dirtoverlay.alpha != dirt_alpha) // a floor at its dirtiest is walked on every step: the overlay is not written again for the same value
				dirtoverlay.set_alpha(dirt_alpha)

/turf/simulated/Entered(atom/A, atom/OL)
	var/dirtslip = FALSE
	if (isliving(A))
		var/mob/living/M = A
		if(M.lying || !(M.flags & ATOM_INITIALIZED) || M.is_incorporeal() || M.flying) // Also ignore newly spawning mobs; the cheap reads first
			return ..()

		if(M.dirties_floor())
			// Dirt overlays.
			update_dirt()

		if(ishuman(M))
			var/mob/living/carbon/human/H = M
			dirtslip = H.species.dirtslip
			if(H.species.mudking)
				dirt = min(dirt+2, 101)
				update_dirt()
			// Tracking blood
			var/list/bloodDNA /*: list(text = text) */ = null
			var/bloodcolor=""
			var/obj/item/worn_shoes = H.get_equipped_item(SLOT_ID_SHOES)
			if(worn_shoes)
				if(istype(worn_shoes, /obj/item/clothing/shoes))
					var/obj/item/clothing/shoes/S = worn_shoes
					S.handle_movement(src,(H.m_intent == I_RUN ? 1 : 0), H) // handle_movement now needs to know who is moving, for inshoe steppies
					if(S.track_blood)
						bloodDNA = S.forensic_data?.get_blooddna()
						bloodcolor = get_blood_color(S)
						S.track_blood--
			else
				if(H.track_blood && H.feet_blood_DNA)
					bloodDNA = H.feet_blood_DNA
					bloodcolor = H.feet_blood_color
					H.track_blood--

			if (bloodDNA)
				src.AddTracks(H.species.get_move_trail(H),bloodDNA,H.dir,0,bloodcolor) // Coming
				var/turf/simulated/from = get_step(H,reverse_direction(H.dir))
				if(istype(from) && from)
					from.AddTracks(H.species.get_move_trail(H),bloodDNA,0,H.dir,bloodcolor) // Going

				bloodDNA = null

		if((!ishuman(M) || wet || dirtslip) && check_slipping(M,dirtslip)) // a human on a dry floor that is not dirt-slick cannot slip: check_slipping() would read shoes and species to say no
			var/datum/turfslip/TSC = M.get_or_start_turfslip()
			TSC.start_slip(src,dirtslip)
	..()

//returns 1 if made bloody, returns 0 otherwise
/turf/simulated/add_blood(mob/living/carbon/human/M as mob)
	if (!..())
		return FALSE

	if(istype(M))
		for(var/obj/effect/decal/cleanable/blood/B in contents)
			var/fresh = B.init_forensic_data().add_blooddna(M.dna,M)
			if(fresh && M.has_contagions())
				own_clear(B, nameof(B.viruses), OWN_DELETE) // the decal owns its contagion copies
				B.add_contagions(contagion_copies(M.get_spreadable_contagions()), copy = FALSE)
			return TRUE //we bloodied the floor
		blood_splatter(src,M.get_blood(M.vessel),1)
		return TRUE //we bloodied the floor
	return FALSE

// Only adds blood on the floor -- Skie
/turf/simulated/proc/add_blood_floor(mob/living/carbon/M as mob) as null
	if( istype(M, /mob/living/carbon/alien ))
		var/obj/effect/decal/cleanable/blood/xeno/this = new /obj/effect/decal/cleanable/blood/xeno(src)
		this.init_forensic_data().add_blooddna(M.dna,M)
	else if( istype(M, /mob/living/silicon/robot ))
		new /obj/effect/decal/cleanable/blood/oil(src)
	else if(ishuman(M))
		add_blood(M)


// === merged from simulated_vr.dm during hard-fork de-suffix (verified no override-order change) ===
/turf/simulated
	can_start_dirty = FALSE	// We have enough premapped dirt where needed



/turf/simulated/floor/plating
	can_start_dirty = TRUE	// But let maints and decrepit areas have some randomness


/turf/simulated/proc/toggle_climbability() as null //Again, b
	set_climbable(!climbable)

/turf/simulated/proc/snow_dries() as null
	set_wet(TURFSLIP_DRY)


CAPABILITIES(/turf/simulated)
	on_notice(/datum/notice/atom_fire_act, then(PROC_REF(scorch_on_fire)))
	setup(PROC_REF(rad_shielding_start))
	setup(PROC_REF(simulated_start))
	setup(PROC_REF(freelook_visibility_start))
	after_init(0, then(PROC_REF(turf_after_init)))
	op("climb_wall_menu", menu(inspect_only = TRUE, desc = "Using nature's gifts or technology, scale that wall!"), label("Climb Wall"), when(nameof(climbable)), needs(req_adjacent(), req(PROC_REF(climb_wall_ready), fails = FAILS_HIDDEN)), then(PROC_REF(climb_wall_chosen)))
	// dragging yourself onto a climbable wall climbs it, as "Climb Wall" does (above the turf's own crawl, turf_crawl)
	op("climb_wall", item(/mob/living), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 9), label("Climb Wall"), when(nameof(climbable)), when_proc(PROC_REF(climb_wall_self_drag)), needs(req_adjacent(), req(PROC_REF(climb_wall_ready), fails = FAILS_HIDDEN)), then(PROC_REF(climb_wall_chosen)))
	adjacency(ADJ_KIND_TURF_EDGE, dirs = ADJ_ALL_AROUND, changed = PROC_REF(edges_changed))
