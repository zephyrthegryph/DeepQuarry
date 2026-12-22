//////////////////////////////
// Landmarks for asteroid positioning
// Just makes the placement more safe/sane
//////////////////////////////

/obj/asteroid_spawner
	name = "asteroid spawn"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x2"
	invisibility = INVISIBILITY_ABSTRACT
	anchored = TRUE
	var/tmp/datum/rogue/asteroid/myasteroid

CAPABILITIES(/obj/asteroid_spawner)
	after_init(0, then(PROC_REF(register_spawn)))
	ref_one(nameof(myasteroid))

/obj/asteroid_spawner/proc/register_spawn(datum/act/timer/A) as null
	if(loc && istype(loc,/turf/space) && istype(loc.loc,/area/asteroid/rogue))
		var/area/asteroid/rogue/zone = loc.loc
		rel_add(zone, nameof(zone.asteroid_spawns), src)

/obj/rogue_mobspawner
	name = "mob spawn"
	icon = 'icons/mob/screen1.dmi'
	icon_state = "x"
	invisibility = INVISIBILITY_ABSTRACT
	anchored = TRUE
	var/tmp/mob/mymob

CAPABILITIES(/obj/rogue_mobspawner)
	after_init(0, then(PROC_REF(register_spawn)))
	ref_one(nameof(mymob))

/obj/rogue_mobspawner/proc/register_spawn(datum/act/timer/A) as null
	if(loc && istype(loc,/turf/space) && istype(loc.loc,/area/asteroid/rogue))
		var/area/asteroid/rogue/zone = loc.loc
		rel_add(zone, nameof(zone.mob_spawns), src)

/// Accessor for the myasteroid var.
/obj/asteroid_spawner/proc/myasteroid() as /datum/rogue/asteroid
	return myasteroid

/// Accessor for the mymob var.
/obj/rogue_mobspawner/proc/mymob() as /mob
	return mymob
