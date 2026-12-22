
/obj/effect/temporary_effect/pulse/snake
	name = "snake head"
	pulses_remaining = 20
	pulse_delay = 0.5 SECONDS
	pulsing = FALSE // runs its own loop (snake_pulse_wait), not the declared pulse repeat

	icon_state = "arrow_omni"

	invisibility = INVISIBILITY_MAXIMUM

// Relation view: the atom which created this.
	var/atom/movable/creator
// Will the snake ever intentionally move onto its creator's turf?
	var/safe = FALSE as num

	var/ignore_density = FALSE as num

// The turfs this snake has already crossed.
	var/list/iterated_turfs //: list(/turf)
// How many turfs this snake should remember.
	var/total_turf_memory = 5 as num
// Relation view: is the snake hunting a specific atom? (Will always try to meander toward this target.)
	var/atom/hunting

CAPABILITIES(/obj/effect/temporary_effect/pulse/snake)
	ref_one(nameof(creator))
	ref_one(nameof(hunting))
	param(nameof(hunting), pos = 1)
	param(nameof(creator), pos = 2)

/obj/effect/temporary_effect/pulse/snake/pulse_loop()	// Override needed unfortunately to handle the possibility of not finding a target turf.
	snake_pulse_wait()

/obj/effect/temporary_effect/pulse/snake/proc/snake_pulse_wait() as null
	if(pulses_remaining <= 0)
		consume(src)
		return
	after(src, pulse_delay, PROC_REF(snake_pulse), key = "snake_pulse")

/obj/effect/temporary_effect/pulse/snake/proc/snake_pulse() as null
	if(!on_pulse())
		consume(src)
		return
	pulses_remaining--
	snake_pulse_wait()

/obj/effect/temporary_effect/pulse/snake/on_pulse()
	var/list/possible_turfs = list()

	if(LAZYLEN(iterated_turfs) && length(iterated_turfs) > total_turf_memory)
		iterated_turfs.Cut(total_turf_memory + 1)

	for(var/direction in GLOB.alldirs - turn(src.dir,180))
		var/turf/T = get_step(src, direction)
		if(T in iterated_turfs)
			continue

		if(!ignore_density && T.density)
			continue

		if(safe && creator() && get_dir(src, T) == get_dir(src,creator()))
			continue

		if(hunting() && exterior_dist(T, hunting()) > exterior_dist(src, hunting()))
			continue

		possible_turfs |= T

		if(T == get_step(src, dir))
			possible_turfs[T] = 4
		else
			possible_turfs[T] = 1

	var/turf/Target

	if(LAZYLEN(possible_turfs))	// Pick from our remaining possible turfs.
		Target = pickweight(possible_turfs)
	else	// IF we have none left, just pick a random one.
		for(var/turf/T in exterior_oview(1, src))
			possible_turfs |= T
		Target = pick(possible_turfs)

	if(Target)
		LAZYINITLIST(iterated_turfs); iterated_turfs.Insert(1, Target)
		on_leave_turf(get_turf(src))
		set_dir(get_dir(src, Target))
		forceMove(Target)
		on_enter_turf(Target)
		return TRUE

	else
		on_leave_turf(get_turf(src))
		return FALSE

/obj/effect/temporary_effect/pulse/snake/proc/on_leave_turf(turf/T) as null

/obj/effect/temporary_effect/pulse/snake/proc/on_enter_turf(turf/T) as null

/obj/effect/temporary_effect/pulse/snake/test/on_leave_turf(turf/T)
	if(T)
		new /obj/effect/temporary_effect/eruption/test(T, 3 SECONDS, "#ff0000")

/obj/effect/temporary_effect/pulse/snake/test/on_enter_turf(turf/T)
	if(T)
		T.set_color("#00ff00")

		after(T, 3 SECONDS, TYPE_PROC_REF(/atom, set_base_color), with = list(initial(T.color)))

/obj/effect/temporary_effect/pulse/snake/test/hunter/pulse_loop()
	rel_set(src, nameof(hunting), locate_in_list(exterior_range(7, src), /mob/living))
	..()

/*
 * Subtypes
 */

/obj/effect/temporary_effect/pulse/snake/flamestrike
	name = "fiery shockwave"

	total_turf_memory = 8
	pulses_remaining = 8
	pulse_delay = 0.2 SECONDS

/obj/effect/temporary_effect/pulse/snake/flamestrike/on_leave_turf(turf/T)
	if(T)
		new /obj/effect/temporary_effect/eruption/flamestrike(T, 1.2 SECONDS, "#f75000")

/// Relation view: creator (reads null once it is gone).
/obj/effect/temporary_effect/pulse/snake/proc/creator() as /atom/movable
	return creator

/// Relation view: hunting (reads null once it is gone).
/obj/effect/temporary_effect/pulse/snake/proc/hunting() as /atom
	return hunting
