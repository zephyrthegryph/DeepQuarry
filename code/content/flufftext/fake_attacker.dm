/obj/effect/fake_attacker // I did want to use /image/client_only but this needs to be somewhat more complex
	name = ""
	desc = ""
	density = FALSE
	anchored = TRUE
	opacity = 0
	/// The clients shown this attacker: a relation list view (a disconnected client reads null).
	VAR_PRIVATE/list/client/clients
	/// The four facing images (lazy: empty until create_images_from()).
	VAR_PRIVATE/list/image/dir_images

/// Passive cleanup (its every()): an attacker nobody can see any more ends.
/obj/effect/fake_attacker/proc/fake_attacker_cleanup(datum/act/A) as null
	var/live_clients = 0
	for(var/client/C in clients)
		live_clients++
	if(!live_clients)
		ended_with(src)

/obj/effect/fake_attacker/set_dir(newdir as num)
	if(!(newdir in GLOB.cardinal))
		newdir &= ~(EAST|WEST) // Don't allow diagonals, prefer north/south
		if(!newdir)
			newdir = SOUTH
	var/updatesprite = (dir != newdir)
	. = ..()
	if(updatesprite)
		for(var/client/CW in clients)
			clear_images_from_client(CW)
			assign_image_to_client(CW)

/obj/effect/fake_attacker/Moved(atom/old_loc, direction as num, forced as num, movetime as num)
	. = ..()
	var/turf_move = isturf(loc) && isturf(old_loc)
	for(var/img in dir_images)
		var/image/G = dir_images[img]
		image_anchor(G, loc)
		if(turf_move)
			var/MT = 0.7 SECONDS
			G.pixel_x = (old_loc.x - loc.x) * WORLD_ICON_SIZE
			G.pixel_y = (old_loc.y - loc.y) * WORLD_ICON_SIZE
			animate(G, pixel_x = 0, time = MT, flags = ANIMATION_PARALLEL)
			animate(G, pixel_y = 0, time = MT, flags = ANIMATION_PARALLEL)

// its images come off every client.
/obj/effect/fake_attacker/on_destroy(force as num)
	..()
	clear_every_clients_images()
	qdel_all_images()

/obj/effect/fake_attacker/proc/create_images_from(atom/clone) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	LAZYSET(dir_images, "[NORTH]", image(clone,dir = NORTH))
	LAZYSET(dir_images, "[SOUTH]", image(clone,dir = SOUTH))
	LAZYSET(dir_images, "[EAST]", image(clone,dir = EAST))
	LAZYSET(dir_images, "[WEST]", image(clone,dir = WEST))
	for(var/img in dir_images)
		var/image/G = dir_images[img]
		G.layer = clone.layer
		G.plane = clone.plane
		G.appearance_flags = clone.appearance_flags
		G.mouse_opacity = MOUSE_OPACITY_TRANSPARENT
		image_anchor(G, loc)

/obj/effect/fake_attacker/proc/append_client(client/C) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	if(C)
		rel_add(src, nameof(clients), C)
	assign_image_to_client(C)

/obj/effect/fake_attacker/proc/assign_image_to_client(client/C) as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!C)
		return
	if(!length(dir_images))
		return
	var/image/I = dir_images["[dir]"]
	if(I)
		C.images += I

/obj/effect/fake_attacker/proc/clear_every_clients_images() as null
	for(var/client/C in clients)
		clear_images_from_client(C)

/obj/effect/fake_attacker/proc/clear_images_from_client(client/C) as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!C)
		return
	if(!length(dir_images))
		return
	for(var/img in dir_images)
		C.images -= dir_images[img]

/obj/effect/fake_attacker/proc/qdel_all_images() as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)
	for(var/img in dir_images)
		QDEL_NULL(dir_images[img])
	LAZYCLEARLIST(dir_images)

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Hallucination attackers with AI behaviors
//////////////////////////////////////////////////////////////////////////////////////////////////////////////
/mob/proc/create_hallucination_attacker(turf/T = null,mob/living/carbon/human/clone = null, forced_type /*: path /obj/effect/fake_attacker */ = null) as /obj/effect/fake_attacker
	SHOULD_NOT_OVERRIDE(TRUE)
	if(!client)
		return null

	if(!clone)
		// Get a randomized clone from the living mob's list, must be standing
		var/list/possible_clones /*: list(/mob/living/carbon/human) */ = new/list()
		for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
			if(H.stat || H.lying)
				continue
			possible_clones += H
		if(!possible_clones.len)
			return null
		clone = pick(possible_clones)
	if(!clone)
		return null

	if(!T)
		// Get the target's turf, then make some random steps to get away from them, respecting walls
		T = get_turf(clone)
		var/turf/CT = T
		for(var/i = 0 to 8)
			if(!CT) // Emergency exit
				return null
			var/Cdir = pick(GLOB.cardinal)
			if(prob(30))
				Cdir = clone.dir // Results in hallucinations somewhat being in front of you
			var/turf/NT = get_step(CT,Cdir)
			if(NT && !NT.density)
				CT = NT
		T = CT

	if(!forced_type)
		// Picking from all available options
		var/list/get_types /*: list(path) */ = subtypesof(/obj/effect/fake_attacker/human)
		forced_type = pick(get_types)
	// Finally! After a thousand years I'm finally free to conquer EARTH!
	return new forced_type(T,src,clone)

/obj/effect/fake_attacker/human
	/// The mob this attacker haunts: a relation view.
	VAR_PROTECTED/mob/living/target = null
	var/requires_hallucinating = TRUE as num // Mob will qdel if the target is not hallucinating if this is true

CAPABILITIES(/obj/effect/fake_attacker/human)
	every(2 SECONDS, then(PROC_REF(fake_attacker_human_step)))
	param(nameof(haunting), pos = 1, keep = FALSE)
	param(nameof(clone_appearance_from), pos = 2, apply = PROC_REF(haunt), keep = FALSE)
	ref_one(nameof(target), /mob/living)
	ref_one(nameof(haunting), /mob)
	ref_one(nameof(clone_appearance_from), /atom)

/// Who the fake attacker haunts and whose look it takes (its constructor params, dropped once set up).
/obj/effect/fake_attacker/human/var/tmp/mob/haunting
/obj/effect/fake_attacker/human/var/tmp/atom/clone_appearance_from

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/effect/fake_attacker/human/proc/haunt(atom/clone_from) as null
	set_target(haunting)
	create_images_from(clone_from)
	append_client(haunting.client)
	name = clone_from.name
	// Usually we want to face our target for maximum spooky effect
	set_dir(get_dir(src, haunting))

/obj/effect/fake_attacker/human/proc/fake_attacker_human_step(datum/act/timer/A) as /mob/living
	// check if valid
	var/mob/living/M = QDELETED(target) ? null : target
	if(!M)
		consume(src)
		return null
	if(requires_hallucinating)
		if(!ishuman(M))
			consume(src)
			return null
		var/mob/living/carbon/human/H = M
		if(!H.has_status(STAT_HALLUCINATING))
			consume(src)
			return null

	return M

/obj/effect/fake_attacker/human/proc/set_target(mob/M) as null
	rel_set(src, nameof(target), M)

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Attacker: Performs hostile shoves and attacks
//////////////////////////////////////////////////////////////////////////////////////////////////////////////
/obj/effect/fake_attacker/human/attacker/fake_attacker_human_step(datum/act/timer/A)
	var/mob/living/M = ..()

	if(exterior_dist(src,M) > 1)
		step_towards(src,M)

	else if(prob(15))
		M << sound(pick('sound/weapons/punch1.ogg','sound/weapons/punch2.ogg','sound/weapons/punch3.ogg','sound/weapons/punch4.ogg'))
		M.show_message(span_bolddanger("\The [src] has punched \the [M]!"), 1)
		M.injure(INJURY_PAIN, 4, null, null, 0, null, INJURE_SILENT)

	if(prob(15))
		step_away(src,M)

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Fleeing: Runs away when you get close
//////////////////////////////////////////////////////////////////////////////////////////////////////////////
/obj/effect/fake_attacker/human/fleeing
	VAR_PRIVATE/flee = FALSE as num

/obj/effect/fake_attacker/human/fleeing/fake_attacker_human_step(datum/act/timer/A)
	var/mob/living/M = ..()
	set_dir(get_dir(src,M))

	if(exterior_dist(src,M) < 6 || flee)
		flee = TRUE
		step_away(src,M)

	if(exterior_dist(src,M) > 10 || exterior_dist(src,M) < 2 || (flee && prob(10)))
		spent(src)

CAPABILITIES(/obj/effect/fake_attacker)
	every(2 SECONDS, then(PROC_REF(fake_attacker_cleanup)))
	ref_many(nameof(clients))
