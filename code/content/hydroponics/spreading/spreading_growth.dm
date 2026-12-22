#define NEIGHBOR_REFRESH_TIME 100

/obj/effect/plant/proc/get_cardinal_neighbors() as /list /*returns: list(/turf/simulated)*/
	var/list/cardinal_neighbors /*: list(/turf/simulated) */ = list()
	for(var/check_dir in GLOB.cardinal)
		var/turf/simulated/T = get_step(get_turf(src), check_dir)
		// Vines can go up/down stairs, but don't register that they have done this, so do so infinitely, which is annoying and laggy.
		if(istype(T) && !isopenturf(T)) //Let's not have them go on open space where you can't really get to them.
			cardinal_neighbors |= T
	return cardinal_neighbors

/obj/effect/plant/proc/update_neighbors() as null
	// Update our list of valid neighboring turfs.
	rel_clear(src, nameof(neighbors))
	for(var/turf/simulated/floor in get_cardinal_neighbors())
		if(get_dist(parent(), floor) > spread_distance)
			continue

		var/blocked = 0
		for(var/obj/effect/plant/other in contents_of(floor))
			if(other.seed() == src.seed())
				blocked = 1
				break
		if(blocked)
			continue

		if(floor.density)
			if(!isnull(seed().chems[REAGENT_ID_PACID]))
				after(floor, rand(0.5 SECONDS, 2.5 SECONDS), TYPE_PROC_REF(/atom, ex_act), with = list(3))
			continue

		if(!Adjacent(floor) || !floor.Enter(src))
			continue
		rel_add(src, nameof(neighbors), floor)

	if(length(neighbors))
		SSplants.add_plant(src)	//if we have neighbours again, start processing

	// Update all of our friends.
	var/turf/T = get_turf(src)
	for(var/obj/effect/plant/neighbor in exterior_range(1,src))
		if(neighbor.seed() == src.seed())
			rel_remove(neighbor, nameof(neighbor.neighbors), T)

/// One delayed spread to a random neighbour (process() spaces them a few deciseconds apart).
/obj/effect/plant/proc/spread_once() as null
	if(!length(neighbors))
		return
	spread_to(DEFAULTPICK(neighbors, null))

/// Every 7.5 s while `growing` (the plant system sets it when the plant joins the growing registry).
/obj/effect/plant/proc/plant_step(datum/act/A) as num

	// Something is very wrong, kill ourselves.
	if(!seed())
		die_off()
		return 0

	for(var/obj/effect/effect/smoke/chem/smoke in exterior_seen(1, src))
		if(smoke.reagents.has_reagent(REAGENT_ID_PLANTBGONE))
			die_off()
			return

	// Handle life.
	var/turf/simulated/T = get_turf(src)
	if(istype(T))
		set_health(health - seed().handle_environment(T,T.return_air(),null,1))
	if(health < max_health)
		set_health(health + rand(3,5))
		if(health > max_health)
			set_health(max_health)
	else if(health == max_health && !plant)
		rel_set(src, nameof(plant), new /obj/machinery/portable_atmospherics/hydroponics/soil/invisible(T,seed()))
		plant.set_dir(src.dir)
		plant.transform = src.transform
		plant.age = num_or_null(seed().get_trait(TRAIT_MATURATION))-1
		if(growth_type==0) //Vines do not become invisible.
			set_invisibility(INVISIBILITY_MAXIMUM)
		else
			plant.layer = layer + 0.1

	if(has_buckled_mobs())
		for(var/mob/living/L as anything in src?.buckled_mob_list())
			seed().do_sting(L,src)
			if(seed().get_trait(TRAIT_CARNIVOROUS))
				seed().do_thorns(L,src)

	if(COOLDOWN_FINISHED(src, neighbor_refresh_cooldown))
		COOLDOWN_START(src, neighbor_refresh_cooldown, NEIGHBOR_REFRESH_TIME)
		update_neighbors()

	if(sampled)
		//Should be between 2-7 for given the default range of values for TRAIT_PRODUCTION
		var/chance = max(1, round(15/seed().get_trait(TRAIT_PRODUCTION)))
		if(prob(chance))
			sampled = 0

	if(is_mature())
		if(!has_buckled_mobs())
			for(var/turf/neighbor in neighbors)
				for(var/mob/living/M in neighbor)
					if(seed().get_trait(TRAIT_SPREAD) >= 2 && (M.lying || prob(round(seed().get_trait(TRAIT_POTENCY)))))
						entangle(M)

		if(seed().get_trait(TRAIT_SPORING) && prob(1))
			visible_message(span_warning("\The [src] hisses, releasing a cloud of spores!"), span_warning("Something nearby hisses loudly!"))
			seed().create_spores(get_turf(src))

		if(length(neighbors) && prob(spread_chance))
			//spread to 1-3 adjacent turfs depending on yield trait.
			var/max_spread = between(1, round(seed().get_trait(TRAIT_YIELD)*3/14), 3)

			var/spread_delay = 0
			for(var/i in 1 to max_spread)
				if(prob(spread_chance))
					spread_delay += rand(3,5)
					after(src, spread_delay, PROC_REF(spread_once))

	// We shouldn't have spawned if the controller doesn't exist.
	check_health()
	if(has_buckled_mobs() || length(neighbors))
		SSplants.add_plant(src)

//spreading vines aren't created on their final turf.
//Instead, they are created at their parent and then move to their destination.
/obj/effect/plant/proc/spread_to(turf/target_turf) as null
	// Vines can go up/down stairs, but don't register that they have done this, so do so infinitely, which is annoying and laggy.
	if(isopenturf(target_turf))
		return
	var/obj/effect/plant/child = new(get_turf(src),seed(),parent())

	after(src, 0.1 SECONDS, PROC_REF(spread_child_settles), with = list(child, target_turf)) // This should do a little bit of animation.

/obj/effect/plant/proc/die_off() as null
	// Kill off our plant.
	if(plant) plant.die()
	// This turf is clear now, let our buddies know.
	for(var/turf/simulated/check_turf in get_cardinal_neighbors())
		if(!istype(check_turf))
			continue
		for(var/obj/effect/plant/neighbor in contents_of(check_turf))
			rel_add(neighbor, nameof(neighbor.neighbors), check_turf)
			SSplants.add_plant(neighbor)
	expire(1)

#undef NEIGHBOR_REFRESH_TIME

/obj/effect/plant/proc/spread_child_settles(obj/effect/plant/child, turf/target_turf) as null
	if(QDELETED(child))
		return

	//move out to the destination
	child.set_anchored(FALSE)
	child.Move(target_turf)	// Do a normal move, so we can cross and uncross things we need to. Stairs, Open space "falling", etc.
	child.set_anchored(TRUE)

	// start: Pitcher plant spawning
	if((seed().get_trait(TRAIT_POTENCY)) >= 70) //Random event spacevines have 70 potency minimum. Should guarantee this always triggers on spacevines.
		var/mob/living/pitcher
		if(!seed().get_trait(TRAIT_CARNIVOROUS) && prob(2)) //Check for canivorous or this could call if prob(10) above fails.
			pitcher = new /mob/living/simple_mob/vore/pitcher_plant(src.loc)
			pitcher.set_nutrition(0) //With 0 nutrition, vine-spawned pitchers should die after ~10 minutes
			pitcher.injure(INJURY_TOXIN, 170, source = src, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT) //Start it weakened; full strength is excessive when a lot of these are spawning.
	// end

	//see if anything is there
	for(var/thing in child.loc)
		if(thing != child && istype(thing, /obj/effect/plant))
			var/obj/effect/plant/other = thing
			if(other.seed() != child.seed())
				other.vine_overrun(child.seed(), src) //vine fight
			spent(child)
			return
		if(istype(thing, /obj/effect/dead_plant))
			spent(thing)
			spent(child)
			return
		if(isliving(thing) && (seed().get_trait(TRAIT_CARNIVOROUS) || (seed().get_trait(TRAIT_SPREAD) >= 2 && prob(round(seed().get_trait(TRAIT_POTENCY))))))
			entangle(thing)
			spent(child)
			return

	// Update neighboring squares.
	for(var/obj/effect/plant/neighbor in exterior_range(1, child.loc)) //can use the actual final child loc now
		if(child.seed() == neighbor.seed()) //neighbors of different seeds will continue to try to overrun each other
			rel_remove(neighbor, nameof(neighbor.neighbors), target_turf)

	child.finish_spreading()
