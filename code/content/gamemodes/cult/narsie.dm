GLOBAL_VAR_INIT(narsie_behaviour, "CultStation13") //: text|null
GLOBAL_VAR_INIT(narsie_cometh, 0) //: num|null
/obj/singularity/narsie //Moving narsie to its own file for the sake of being clearer
	resistance_flags = BOMB_PROOF
	name = "Nar-Sie"
	desc = "Your mind begins to bubble and ooze as it tries to comprehend what it sees."
	icon = 'icons/obj/narsie.dmi'
	icon_state = "narsie-small"
	pixel_x = -236
	pixel_y = -256

	current_size = 9 //It moves/eats like a max-size singulo, aside from range. --NEO.
	contained = 0 // Are we going to move around?
	dissipate = 0 // Do we lose energy over time?
	grav_pull = 10 //How many tiles out do we pull?
	consume_range = 3 //How many tiles out do we eat

REGISTRY_MEMBERSHIP(/obj/singularity/narsie, REGISTRY_NARSIE)

/obj/singularity/narsie/large
	name = "Nar-Sie"
	icon = 'icons/obj/narsie.dmi'
	icon_state = "narsie"//mobs perceive the geometer of blood through their see_narsie proc

	// Pixel stuff centers Narsie.
	pixel_x = -236
	pixel_y = -256

	current_size = 12
	consume_range = 12 // How many tiles out do we eat.
	var/announce=1 as num
	var/cause_hell = 1 as num

CAPABILITIES(/obj/singularity/narsie/large)
	setup(PROC_REF(announce_arrival))
	configure(light_glow(range = 1, color = "#3e0000"))
	when(nameof(calls_evac), after_init(10 SECONDS, then(PROC_REF(call_evac_after_init))))

/// The first Nar-Sie to rise calls the evacuation (after_init()).
/obj/singularity/narsie/large/var/calls_evac = FALSE as num

/obj/singularity/narsie/large/proc/call_evac_after_init(datum/act/A) as null
	narsie_call_evac()

/obj/singularity/narsie/large/proc/announce_arrival() as null
	if(announce)
		to_chat(world, span_world(span_narsie(span_red("[uppertext(name)] HAS RISEN"))))
		world << sound('sound/effects/weather/old_wind/wind_5_1.ogg') // For some reason different wind sound path

	narsie_spawn_animation()

	if(!GLOB.narsie_cometh)//so we don't initiate Hell more than one time.
		if(cause_hell)
			SetUniversalState(/datum/universal_state/hell)
		GLOB.narsie_cometh = 1

		set_calls_evac(TRUE) // the first Nar-Sie calls the evacuation ten seconds on (after_init())

/// Nar-Sie's step (the singularity's every()): it eats, hunts a cultist and moves.
/obj/singularity/narsie/singularity_frame(datum/act/timer/A)
	eat()

	if (!target || prob(5))
		pickcultist()

	move()

	if (prob(25))
		mezzer()

/obj/singularity/narsie/large/eat()
	for (var/turf/A in exterior_orange(consume_range, src))
		consume(A)

/obj/singularity/narsie/mezzer()
	for(var/mob/living/carbon/M in oviewers(8, src))
		if(M.stat == CONSCIOUS)
			if(in_godmode(M))
				return 0	// Cancelled by a component
			if(!iscultist(M))
				to_chat(M, span_danger("You feel your sanity crumble away in an instant as you gaze upon [src.name]..."), type = MESSAGE_TYPE_WARNING)
				M.apply_effect(3, STUN)

/obj/singularity/narsie/large/Bump(atom/A)
	if(!cause_hell) return
	if(isturf(A))
		narsiewall(A)
	else if(istype(A, /obj/structure/cult))
		consumed(A, src)

/// What runs into the large one is walled in or broken (with hell coming), not consumed.
/obj/singularity/narsie/large/bumped_into(datum/act/act)
	var/datum/notice/bumped/N = act
	var/atom/A = N.bumper
	if(!cause_hell || !A) return
	if(isturf(A))
		narsiewall(A)
	else if(istype(A, /obj/structure/cult))
		consumed(A, src)

/obj/singularity/narsie/move(force_move = 0 as num)
	if(!move_self)
		return 0

	var/movement_dir = pick(GLOB.alldirs - last_failed_movement)

	if(force_move)
		movement_dir = force_move

	if(target && prob(60))
		movement_dir = get_dir(src,target)

	step(src, movement_dir)
	drift(movement_dir, 1, 0.1 SECONDS)
	return 1

/obj/singularity/narsie/large/move(force_move = 0 as num)
	if(!move_self)
		return 0

	var/movement_dir = pick(GLOB.alldirs - last_failed_movement)

	if(force_move)
		movement_dir = force_move

	if(target && prob(60))
		movement_dir = get_dir(src,target)
	large_step(movement_dir)
	after(src, 1 SECOND, PROC_REF(large_step), with = list(movement_dir))
	return 1

/obj/singularity/narsie/large/proc/large_step(movement_dir as num) as null
	step(src, movement_dir)
	narsiefloor(get_turf(loc))
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(M.client)
			M.see_narsie(src,movement_dir)

/obj/singularity/narsie/proc/narsiefloor(turf/T) as null//leaving "footprints"
	if(!(istype(T, /turf/simulated/wall/cult)||istype(T, /turf/space)))
		if(T.icon_state != "cult-narsie")
			T.desc = "something that goes beyond your understanding went this way."
			T.set_icon('icons/turf/flooring/cult.dmi')
			T.set_icon_state("cult-narsie")
			set_glow(T, GLOW(1, null, null))

/obj/singularity/narsie/proc/narsiewall(turf/T) as null
	T.desc = "An opening has been made on that wall, but who can say if what you seek truly lies on the other side?"
	T.set_icon('icons/turf/walls.dmi')
	T.set_icon_state("cult-narsie")
	T.set_opacity(0)
	T.set_density(FALSE)
	set_glow(src, GLOW(1, null, null))

/obj/singularity/narsie/large/consume(const/atom/A) //Has its own consume proc because it doesn't need energy and I don't want BoHs to explode it. --NEO
//NEW BEHAVIOUR
	if(GLOB.narsie_behaviour == "CultStation13")
	//MOB PROCESSING
		new_narsie(A)

//OLD BEHAVIOUR
	else if(GLOB.narsie_behaviour == "Nar-Singulo")
		old_narsie(A)

/obj/singularity/narsie/proc/new_narsie(const/atom/A) as num
	if (istype(A, /mob/) && (exterior_dist(A, src) <= 7))
		var/mob/M = A

		if(in_godmode(M))
			return 0	// Cancelled by a component

		M.cultify()

//ITEM PROCESSING
	else if (istype(A, /obj/))
		var/obj/O = A
		O.cultify()

//TURF PROCESSING
	else if (isturf(A))
		var/dist = exterior_dist(A, src)

		for (var/atom/movable/AM in contents_of(A))
			if (dist <= consume_range)
				consume(AM)
				continue

		if (dist <= consume_range && !istype(A, /turf/space))
			var/turf/T = A
			if(T.holy)
				T.holy = 0 //Nar-Sie doesn't give a shit about sacred grounds.
			T.cultify()

/obj/singularity/narsie/proc/old_narsie(const/atom/A) as num
	if(!(A.singuloCanEat()))
		return 0

	if (istype(A, /mob/living/))
		var/mob/living/C2 = A

		if(in_godmode(C2))
			return 0	// Cancelled by a component

		C2.dust() // Changed from gib(), just for less lag.

	else if (istype(A, /obj/))
		spent(A)

		if (A)
			spent(A)
	else if (isturf(A))
		var/dist = exterior_dist(A, src)

		for (var/atom/movable/AM2 in contents_of(A))
			if (AM2 == src) // This is the snowflake.
				continue

			if (dist <= consume_range)
				consume(AM2)
				continue

		if (dist <= consume_range && !istype(A, get_base_turf_by_area(A)))
			var/turf/T2 = A
			T2.ChangeTurf(get_base_turf_by_area(A))

/obj/singularity/narsie/consume(const/atom/A) //This one is for the small ones.
	if(!(A.singuloCanEat()))
		return 0

	if (istype(A, /mob/living/))
		var/mob/living/C2 = A

		if(in_godmode(C2))
			return 0	// Cancelled by a component

		C2.dust() // Changed from gib(), just for less lag.

	else if (istype(A, /obj/))
		consumed(A, src)

		if (A)
			consumed(A, src)
	else if (isturf(A))
		var/dist = exterior_dist(A, src)

		for (var/atom/movable/AM2 in contents_of(A))
			if (AM2 == src) // This is the snowflake.
				continue

			if (dist <= consume_range)
				consume(AM2)
				continue

			if (dist > consume_range)
				if(!(AM2.singuloCanEat()))
					continue

				if (INVISIBILITY_ABSTRACT == AM2.invisibility)
					continue

				AM2.singularity_pull(src, src.current_size)

		if (dist <= consume_range && !istype(A, get_base_turf_by_area(A)))
			var/turf/T2 = A
			T2.ChangeTurf(get_base_turf_by_area(A))

/obj/singularity/narsie/proc/pickcultist() as null //Narsie rewards his cultists with being devoured first, then picks a ghost to follow. --NEO
	var/list/cultists /*: list(/mob/living|/mob/living/carbon/human|/mob/observer/dead) */ = list()
	for(var/datum/mind/cult_nh_mind in antag_cult().current_antagonists)
		if(!cult_nh_mind.current)
			continue
		if(cult_nh_mind.current.stat)
			continue
		var/turf/pos = get_turf(cult_nh_mind.current)
		if(pos.z != src.z)
			continue
		cultists += cult_nh_mind.current
	if(cultists.len)
		acquire(pick(cultists))
		return
		//If there was living cultists, it picks one to follow.
	for(var/mob/living/carbon/human/food in REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS))
		if(food.stat)
			continue
		var/turf/pos = get_turf(food)
		if(pos.z != src.z)
			continue
		cultists += food
	if(cultists.len)
		acquire(pick(cultists))
		return
		//no living cultists, pick a living human instead.
	for(var/mob/observer/dead/ghost in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(!ghost.client)
			continue
		var/turf/pos = get_turf(ghost)
		if(pos.z != src.z)
			continue
		cultists += ghost
	if(cultists.len)
		acquire(pick(cultists))
		return
		//no living humans, follow a ghost instead.

/obj/singularity/narsie/proc/acquire(const/mob/food) as null
	var/capname = uppertext(name)

	to_chat(target, span_boldnotice("[capname] HAS LOST INTEREST IN YOU."))
	rel_set(src, nameof(target), food)

	if(ishuman(target))
		to_chat(target, span_danger("[capname] HUNGERS FOR YOUR SOUL."), type = MESSAGE_TYPE_WARNING)
	else
		to_chat(target, span_danger("[capname] HAS CHOSEN YOU TO LEAD HIM TO HIS NEXT MEAL."), type = MESSAGE_TYPE_WARNING)

/obj/singularity/narsie/on_capture()
	set_chained(1)
	move_self = 0
	set_icon_state("narsie-small-chains")

/obj/singularity/narsie/on_release()
	set_chained(0)
	move_self = 1
	set_icon_state("narsie-small")

/obj/singularity/narsie/large/on_capture()
	set_chained(1)
	move_self = 0
	set_icon_state("narsie-chains")
	for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_MOBS))//removing the client image of nar-sie while it is chained
		if(M.client)
			M.see_narsie(src)

/obj/singularity/narsie/large/on_release()
	set_chained(0)
	move_self = 1
	set_icon_state("narsie")

/obj/singularity/narsie/cultify()
	return

/**
 * Wizard narsie.
 */
/obj/singularity/narsie/wizard
	grav_pull = 0

/obj/singularity/narsie/wizard/eat()
	for (var/turf/T in trange(consume_range, src))
		consume(T)

/obj/singularity/narsie/proc/narsie_spawn_animation() as null
	set_icon('icons/obj/narsie_spawn_anim.dmi')
	set_dir(SOUTH)
	move_self = 0
	flick("narsie_spawn_anim",src)
	after(src, 1.1 SECONDS, PROC_REF(after_animation))

/obj/singularity/narsie/proc/after_animation() as null
	move_self = 1
	set_icon(initial(icon))

/// Nar-Sie has come: the evacuation shuttle is called and cannot be recalled.
/proc/narsie_call_evac() as null
	if(SSemergency_shuttle)
		SSemergency_shuttle.call_evac()
		SSemergency_shuttle.make_launch_irrevocable()	// Cannot recall
