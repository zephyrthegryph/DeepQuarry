///////////////////
// Generic skyfall turf
// Really only works well if the map doesn't have 'indoor' areas otherwise they can fall into one.
// TODO: Fix that.
/turf/open/fixed/floor/sky
	name = "the sky"
	desc = "It's the sky! Be careful!"
	icon = 'icons/turf/floors.dmi'
	icon_state = "sky_slow"
	dir = SOUTH
	var/does_skyfall = TRUE as num
	var/list/skyfall_levels //: list(num)

/turf/open/fixed/floor/sky/proc/prepare_skyfall_glow() as null
	if(does_skyfall && !LAZYLEN(skyfall_levels))
		log_mapping("## ERROR [x],[y],[z], [get_area(src)] doesn't have skyfall_levels defined! Can't skyfall!")
	if(locate_in_list(exterior_orange(src,1), /turf/simulated))
		set_glow(src, GLOW(2, 2, color))

/turf/open/fixed/floor/sky/Entered(atom/movable/AM,atom/oldloc)
	. = ..()
	if(!does_skyfall)
		return //We don't do that
	if(isobserver(AM))
		return //Don't ghostport, very annoying
	if(AM.throwing)
		return //Being thrown over, not fallen yet
	if(!(AM.can_fall()))
		return // Phased shifted kin should not fall
	if(istype(AM, /obj/item/projectile))
		return // pewpew should not fall out of the sky. pew.
	if(istype(AM, /obj/effect/projectile))
		return // ...neither should the effects be falling

	var/mob/living/L
	if(isliving(AM))
		L = AM
		if(STATE_GET(L, mob_misc, is_floating))
			return //Flyers/nograv can ignore it

	do_fall(AM)

/turf/open/fixed/floor/sky/hitby(atom/movable/source, datum/thrownthing/throwingdatum)
	. = ..()

	if(!does_skyfall)
		return //We don't do that

	do_fall(source)

/turf/open/fixed/floor/sky/proc/do_fall(atom/movable/source) as null
	//Bye
	if(!LAZYLEN(skyfall_levels))
		return
	var/attempts = 100
	var/turf/simulated/T
	while(attempts && !T)
		var/turf/simulated/candidate = locate(rand(5,world.maxx-5),rand(5,world.maxy-5),pick(skyfall_levels))
		if(candidate.density)
			attempts--
			continue

		T = candidate
		break

	if(!T)
		return

	source.forceMove(T)
	if(isliving(source))
		var/mob/living/L = source
		message_admins("\The [source] fell out of the sky.")
		L.fall_impact(T, 42, 90, FALSE, TRUE)	//You will not be defibbed from this.

CAPABILITIES(/turf/open/fixed/floor/sky)
	setup(PROC_REF(prepare_skyfall_glow))
