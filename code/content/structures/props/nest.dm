/obj/structure/prop/nest
	name = "diyaab den"
	desc = "A den of some creature."
	icon = 'icons/obj/structures.dmi'
	icon_state = "bonfire"
	density = TRUE
	anchored = TRUE
	interaction_message = span_warning("You feel like you shouldn't be sticking your nose into a wild animal's den.")

	var/disturbance_spawn_chance = 20 as num
	COOLDOWN_DECLARE(spawn_cooldown)
	var/spawn_delay = 150 as num
	var/randomize_spawning = FALSE as num
	var/creature_types = list(/mob/living/simple_mob/animal/sif/diyaab) //: list(path /mob/living/simple_mob/animal/sif/diyaab)
	/// Relation list view: the creatures spawned here that are still alive (they leave it when they die).
	var/list/den_mobs //: list(/mob/living)
	var/den_faction			/* The faction of any spawned creatures. */ //: text|null
	var/max_creatures = 3 as num	//Maximum number of living creatures this nest can have at one time.

	var/tally = 0 as num				//The counter referenced against total_creature_max, or just to see how many mobs it has spawned.
	var/total_creature_max	/* If set, it can spawn this many creatures, total, ever. */ //: num|null

/obj/structure/prop/nest/proximity_tracked = TRUE

/obj/structure/prop/nest/proc/arm_initial_spawn_cooldown() as null
	COOLDOWN_START(src, spawn_cooldown, spawn_delay)

/// Rolled before init (rolls()): not the biggest shift in spawn time, up to a tenth either way.
/obj/structure/prop/nest/proc/roll_spawn_delay(datum/roller/R) as num
	var/shift = spawn_delay / 10
	return spawn_delay + R.number(-shift, shift)

CAPABILITIES(/obj/structure/prop/nest)
	setup(PROC_REF(arm_initial_spawn_cooldown))
	rolls(nameof(spawn_delay), PROC_REF(roll_spawn_delay), when = nameof(randomize_spawning))
	every(2 SECONDS, then(PROC_REF(nest_step)), when = STAT_RELEVANCE)
	without("message")   // the disturbance shows the message itself
	op("disturb", hand(), label("Use"), then(PROC_REF(interaction_disturb)))
	ref_many(nameof(den_mobs))

// The original attack_hand called ..() (prop's message) unconditionally, then always continued below, so interaction_disturb() shows the message
// itself and the nest drops the prop's own message op.
/// Old attack_hand: disturbing the nest may spawn a creature.
/obj/structure/prop/nest/proc/interaction_disturb(datum/act/op/A) as num
	var/mob/user = A.actor
	if(interaction_message)
		to_chat(user, interaction_message)
	if(user && prob(disturbance_spawn_chance))
		spawn_creature(get_turf(src))
	return OP_OK

/// Acts only while a player is near (STAT_RELEVANCE); otherwise the every() parks until one comes near.
/obj/structure/prop/nest/proc/nest_step(datum/act/timer/A) as null
	update_creatures()
	if(COOLDOWN_FINISHED(src, spawn_cooldown))
		spawn_creature(get_turf(src))

/obj/structure/prop/nest/proc/spawn_creature(turf/spawnpoint) as null
	update_creatures() //Paranoia.
	if(total_creature_max && tally >= total_creature_max)
		return
	if(istype(spawnpoint) && length(den_mobs) < max_creatures)
		COOLDOWN_START(src, spawn_cooldown, spawn_delay)
		var/spawn_choice = pick(creature_types)
		var/mob/living/L = new spawn_choice(spawnpoint)
		if(den_faction)
			L.set_faction(den_faction)
		visible_message(span_warning("\The [L] crawls out of \the [src]."))
		rel_add(src, nameof(den_mobs), L)
		tally++

/obj/structure/prop/nest/proc/remove_creature(mob/target) as null
	rel_remove(src, nameof(den_mobs), target)

/obj/structure/prop/nest/proc/update_creatures() as null
	for(var/mob/living/L in den_mobs)
		if(L.stat == DEAD)
			remove_creature(L)
