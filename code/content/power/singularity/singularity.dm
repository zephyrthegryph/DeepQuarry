//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:33

/obj/singularity
	name = "gravitational singularity"
	desc = "A gravitational singularity."
	icon = 'icons/obj/singularity.dmi'
	icon_state = "singularity_s1"
	anchored = TRUE
	density = TRUE
	plane = ABOVE_PLANE

	var/current_size = 1 as num
	var/allowed_size = 1 as num
	var/contained = 1 as num //Are we going to move around?
	var/energy = 100 as num //How strong are we?
	var/dissipate = 1 as num //Do we lose energy over time?
	var/dissipate_delay = 10 as num
	var/dissipate_track = 0 as num
	var/dissipate_strength = 1 as num //How much energy do we lose?
	var/move_self = 1 as num //Do we move on our own?
	var/grav_pull = 4 as num //How many tiles out do we pull?
	var/consume_range = 0 as num //How many tiles out do we eat.
	var/event_chance = 15 as num //Prob for event each tick.
	var/atom/movable/target = null //Its target: a singularity beacon, or for Nar-Sie a mob. Moves towards the target if it has one.
	var/last_failed_movement = 0 as num //Will not move in the same dir if it couldnt before, will help with the getting stuck on fields thing.
	var/last_warning = 0 as num

	var/chained = 0 as num//Adminbus chain-grab

/// Tells the admins it exists and finds an active beacon to pull toward.
/obj/singularity/proc/announce_and_find_beacon() as null
	//CARN: admin-alert for chuckle-fuckery.
	admin_investigate_setup()
	for(var/obj/machinery/power/singularity_beacon/singubeacon in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		if(singubeacon.active)
			rel_set(src, nameof(target), singubeacon)
			break

// The singularity (doc/rewrite/final_api.html section 16): its step every 2 s (singularity_frame(): eat, dissipate, grow or shrink, and from stage
// two wander, pulse the collectors and maybe an event), the registry it joins, its touch and its bump (whatever meets it is consumed), and what
// hits do to it: a blast feeds it (or rarely disperses it), a projectile passes through.
CAPABILITIES(/obj/singularity)
	configure(movable_motion(unacidable = TRUE))
	configure(light_glow(range = 6))
	// a singularity is not a surface: nothing swung at it lands
	without("melee_hit")
	registry(REGISTRY_SINGULARITIES, when_proc = PROC_REF(counts_as_singularity))
	every(SINGULARITY_STEP_INTERVAL, then(PROC_REF(singularity_frame)))
	op("singularity_touch", hand(), when(req_empty_hand()), then(PROC_REF(touched)))
	on_notice(/datum/notice/bumped, then(PROC_REF(bumped_into)))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(singularity_blast))))
	extend(/datum/act/hit/projectile, instead(then(PROC_REF(projectile_passes))))
	param(nameof(energy), pos = 1, default = 50)
	ref_one(nameof(target), /atom/movable)
	setup(PROC_REF(announce_and_find_beacon))

/// Whether it is a singularity of its own (an energy ball's orbiting miniballs are not).
/obj/singularity/proc/counts_as_singularity(datum/act/A) as num
	return TRUE

/// Touching it is fatal.
/obj/singularity/proc/touched(datum/act/op/A) as num
	consume(A.actor)
	return OP_OK

/// Whatever walks or drifts into it is consumed.
/obj/singularity/proc/bumped_into(datum/notice/bumped/A) as null
	var/datum/notice/bumped/N = A
	if(N.bumper && !QDELETED(N.bumper))
		consume(N.bumper)

/// A blast feeds the singularity, or (rarely, when devastating) disperses it. It takes no damage.
/obj/singularity/proc/singularity_blast(datum/act/hit/explosion/A) as num
	if(current_size == STAGE_SUPER)//IT'S UNSTOPPABLE
		return TRUE
	switch(A.packet.severity)
		if(1.0)
			if(prob(25))
				investigate_log("has been destroyed by an explosion.", I_SINGULO)
				spent(src)
			else
				set_energy(energy + 50)
		if(2.0 to 3.0)
			set_energy(energy + (round((rand(20,60)/2),1)))
	return TRUE

/// Will there be an impact? Who knows. Will we see it? No.
/obj/singularity/proc/projectile_passes(datum/act/hit/projectile/A) as num
	return TRUE

/obj/singularity/Bump(atom/A)
	consume(A)

/// One step of the singularity (every SINGULARITY_STEP_INTERVAL).
/obj/singularity/proc/singularity_frame(datum/act/timer/A) as null
	eat()
	dissipate()
	check_energy()

	if (current_size >= STAGE_TWO)
		move()
		pulse()

		if (prob(event_chance)) //Chance for it to run a special event TODO: Come up with one or two more that fit.
			event()

/obj/singularity/proc/admin_investigate_setup() as null
	STAMP(src, last_warning, CLOCK_WORLD)
	var/count = locate_in_list(exterior_orange(30, src), /obj/machinery/containment_field)

	if (!count)
		message_admins("A singulo has been created without containment fields active ([x], [y], [z] - <A href='byond://?_src_=holder;[HREF_TOKEN_PLACEHOLDER];adminplayerobservecoodjump=1;X=[x];Y=[y];Z=[z]'>JMP</a>).")

	investigate_log("was created. [count ? "" : span_red("No containment fields were active.")]", I_SINGULO)

/obj/singularity/proc/dissipate() as null
	if (!dissipate)
		return

	if(dissipate_track >= dissipate_delay)
		set_energy(energy - dissipate_strength)
		dissipate_track = 0
	else
		dissipate_track++

/obj/singularity/proc/expand(force_size = 0 as num, growing = 1 as num) as num
	if(current_size == STAGE_SUPER)//if this is happening, this is an error
		message_admins("expand() was called on a super singulo. This should not happen. Contact a coder immediately!")
		return
	var/temp_allowed_size = allowed_size

	if (force_size)
		temp_allowed_size = force_size

	switch (temp_allowed_size)
		if (STAGE_ONE)
			name = "gravitational singularity"
			desc = "A gravitational singularity."
			set_current_size(STAGE_ONE)
			set_icon('icons/obj/singularity.dmi')
			set_icon_state("singularity_s1")
			set_pixel_x(0)
			set_pixel_y(0)
			grav_pull = 4
			consume_range = 0
			dissipate_delay = 10
			dissipate_track = 0
			dissipate_strength = 1
			visible_message(span_notice("The singularity has shrunk to a rather pitiful size."))
		if (STAGE_TWO) //1 to 3 does not check for the turfs if you put the gens right next to a 1x1 then its going to eat them.
			name = "gravitational singularity"
			desc = "A gravitational singularity."
			set_current_size(STAGE_TWO)
			set_icon('icons/effects/96x96.dmi')
			set_icon_state("singularity_s3")
			set_pixel_x(-32)
			set_pixel_y(-32)
			grav_pull = 6
			consume_range = 1
			dissipate_delay = 10
			dissipate_track = 0
			dissipate_strength = 5
			if(growing)
				visible_message(span_notice("The singularity noticeably grows in size."))
			else
				visible_message(span_notice("The singularity has shrunk to a less powerful size."))
		if (STAGE_THREE)
			if ((check_turfs_in(1, 2)) && (check_turfs_in(2, 2)) && (check_turfs_in(4, 2)) && (check_turfs_in(8, 2)))
				name = "gravitational singularity"
				desc = "A gravitational singularity."
				set_current_size(STAGE_THREE)
				set_icon('icons/effects/160x160.dmi')
				set_icon_state("singularity_s5")
				set_pixel_x(-64)
				set_pixel_y(-64)
				grav_pull = 8
				consume_range = 2
				dissipate_delay = 4
				dissipate_track = 0
				dissipate_strength = 20
				if(growing)
					visible_message(span_notice("The singularity expands to a reasonable size."))
				else
					visible_message(span_notice("The singularity has returned to a safe size."))
		if(STAGE_FOUR)
			if ((check_turfs_in(1, 3)) && (check_turfs_in(2, 3)) && (check_turfs_in(4, 3)) && (check_turfs_in(8, 3)))
				name = "gravitational singularity"
				desc = "A gravitational singularity."
				set_current_size(STAGE_FOUR)
				set_icon('icons/effects/224x224.dmi')
				set_icon_state("singularity_s7")
				set_pixel_x(-96)
				set_pixel_y(-96)
				grav_pull = 10
				consume_range = 3
				dissipate_delay = 10
				dissipate_track = 0
				dissipate_strength = 8
				if(growing)
					visible_message(span_warning("The singularity expands to a dangerous size."))
				else
					visible_message(span_notice("Miraculously, the singularity reduces in size, and can be contained."))
		if(STAGE_FIVE) //This one also lacks a check for gens because it eats everything.
			name = "gravitational singularity"
			desc = "A gravitational singularity."
			set_current_size(STAGE_FIVE)
			set_icon('icons/effects/288x288.dmi')
			set_icon_state("singularity_s9")
			set_pixel_x(-128)
			set_pixel_y(-128)
			grav_pull = 10
			consume_range = 4
			dissipate = 0 //It cant go smaller due to e loss.
			if(growing)
				visible_message(span_danger(span_normal("The singularity has grown out of control!")), chat_type = MESSAGE_TYPE_WARNING)
			else
				visible_message(span_warning("The singularity miraculously reduces in size and loses its supermatter properties."))
		if(STAGE_SUPER)//SUPERSINGULO
			name = "super gravitational singularity"
			desc = "A gravitational singularity with the properties of supermatter. <b>It has the power to destroy worlds.</b>"
			set_current_size(STAGE_SUPER)
			set_icon('icons/effects/352x352.dmi')
			set_icon_state("singularity_s11")//uh, whoever drew that, you know that black holes are supposed to look dark right? What's this, the clown's singulo?
			set_pixel_x(-160)
			set_pixel_y(-160)
			grav_pull = 16
			consume_range = 5
			dissipate = 0 //It cant go smaller due to e loss
			event_chance = 25 //Events will fire off more often.
			visible_message(span_sinister(span_large("You witness the creation of a destructive force that cannot possibly be stopped by human hands.")))

	if (current_size == allowed_size)
		investigate_log(span_red("grew to size [current_size]."), I_SINGULO)
		return 1
	else if (current_size < (--temp_allowed_size) && current_size != STAGE_SUPER)
		expand(temp_allowed_size)
	else
		return 0

/obj/singularity/proc/check_energy() as num
	if (energy <= 0)
		investigate_log("collapsed.", I_SINGULO)
		spent(src)
		return 0

	switch (energy) //Some of these numbers might need to be changed up later -Mport.
		if (1 to 199)
			allowed_size = STAGE_ONE
		if (200 to 499)
			allowed_size = STAGE_TWO
		if (500 to 999)
			allowed_size = STAGE_THREE
		if (1000 to 1999)
			allowed_size = STAGE_FOUR
		if(2000 to 49999)
			allowed_size = STAGE_FIVE
		if(50000 to INFINITY)
			allowed_size = STAGE_SUPER

	if (current_size != allowed_size && current_size != STAGE_SUPER)
		expand(null, current_size > allowed_size)
	return 1

/obj/singularity/proc/eat() as null
	// Hot: every atom within grav_pull each process. The canonical distance only while an exterior route is live (one check per call).
	var/seams = length(GLOB.exterior_route_levels)
	for(var/atom/X as anything in exterior_orange(grav_pull, src))
		if(!atom_rules_of(X).simulated)
			continue
		var/dist = seams ? exterior_dist(X, src) : get_dist(X, src)
		if(dist > consume_range)
			X.singularity_pull(src, current_size)
		else
			consume(X)
	return

/obj/singularity/proc/consume(const/atom/A) as num
	set_energy(src.energy + (A.singularity_act(src, current_size)))
	return

/obj/singularity/proc/move(force_move = 0 as num) as num
	if(!move_self)
		return 0

	var/movement_dir = num_or_null(pick(GLOB.alldirs - last_failed_movement))

	if(force_move)
		movement_dir = force_move

	if(target && prob(60))
		movement_dir = get_dir(src,target) //moves to a singulo beacon, if there is one

	if(current_size >= STAGE_FIVE)//The superlarge one does not care about things in its way
		step(src, movement_dir)
		drift(movement_dir, 1, 0.1 SECONDS)
		return 1
	else if(check_turfs_in(movement_dir))
		last_failed_movement = 0//Reset this because we moved
		step(src, movement_dir)
		return 1
	else
		last_failed_movement = movement_dir
	return 0

/obj/singularity/proc/check_turfs_in(direction = 0 as num, step = 0 as num) as num
	if(!direction)
		return 0
	var/steps = 0
	if(!step)
		switch(current_size)
			if(STAGE_ONE)
				steps = 1
			if(STAGE_TWO)
				steps = 3//Yes this is right
			if(STAGE_THREE)
				steps = 3
			if(STAGE_FOUR)
				steps = 4
			if(STAGE_FIVE)
				steps = 5
			if(STAGE_SUPER)
				steps = 6
	else
		steps = step
	var/list/turfs /*: list(/turf) */ = list()
	var/turf/T = src.loc
	for(var/i = 1 to steps)
		T = get_step(T,direction)
	if(!isturf(T))
		return 0
	turfs.Add(T)
	var/dir2 = 0
	var/dir3 = 0
	switch(direction)
		if(NORTH,SOUTH)
			dir2 = 4
			dir3 = 8
		if(EAST,WEST)
			dir2 = 1
			dir3 = 2
	var/turf/T2 = T
	for(var/j = 1 to steps)
		T2 = get_step(T2,dir2)
		if(!isturf(T2))
			return 0
		turfs.Add(T2)
	for(var/k = 1 to steps)
		T = get_step(T,dir3)
		if(!isturf(T))
			return 0
		turfs.Add(T)
	for(var/turf/T3 in turfs)
		if(isnull(T3))
			continue
		if(!can_move(T3))
			return 0
	return 1

/obj/singularity/proc/can_move(const/turf/T) as num
	if (!isturf(T))
		return 0

	var/area/A = get_area(T)
	if(A.flag_check(AREA_FORBID_SINGULO)) //No going to dorms
		return 0

	if ((locate_on(T, /obj/machinery/containment_field)) || (locate_on(T, /obj/machinery/shieldwall)))
		return 0
	else if (locate_on(T, /obj/machinery/field_generator))
		var/obj/machinery/field_generator/G = locate_on(T, /obj/machinery/field_generator)

		if (G && G.active)
			return 0
	else if (locate_on(T, /obj/machinery/shieldwallgen))
		var/obj/machinery/shieldwallgen/S = locate_on(T, /obj/machinery/shieldwallgen)

		if (S && S.active)
			return 0
	return 1

/obj/singularity/proc/event() as num
	var/numb = pick(1, 2, 3, 4, 5, 6)

	switch (numb)
		if (1) //EMP.
			emp_area()
		if (2, 3) //Tox damage all carbon mobs in area.
			toxmob()
		if (4) //Stun mobs who lack optic scanners.
			mezzer()
		else
			return 0
	if(current_size == STAGE_SUPER)
		smwave()
	return 1

/obj/singularity/proc/toxmob() as null
	radiation_pulse(
		src,
		max_range = 7,
		threshold = RAD_EXTREME_INSULATION - 0.1,
		chance = URANIUM_IRRADIATION_CHANCE + round(energy / 60, 1),
		minimum_exposure_time = URANIUM_RADIATION_MINIMUM_EXPOSURE_TIME,
		strength = 250
	)
	return

/obj/singularity/proc/mezzer() as num
	for(var/mob/living/carbon/M in oviewers(8, src))
		if(istype(M, /mob/living/carbon/brain)) //Ignore brains
			continue
		if(in_godmode(M))
			return 0	// Cancelled by a component
		if(M.stat == CONSCIOUS)
			if (ishuman(M))
				var/mob/living/carbon/human/H = M
				if(istype(H.get_equipped_item(SLOT_ID_EYES),/obj/item/clothing/glasses/meson) && current_size != STAGE_SUPER)
					to_chat(H, span_notice("You look directly into The [src.name], good thing you had your protective eyewear on!"))
					return
				else
					to_chat(H, span_warning("You look directly into The [src.name], but your eyewear does absolutely nothing to protect you from it!"))
		to_chat(M, span_danger("You look directly into The [src.name] and feel [current_size == STAGE_SUPER ? "helpless" : "weak"]."), type = MESSAGE_TYPE_WARNING)
		M.apply_effect(3, STUN)
		for(var/mob/O in exterior_viewers(M, null))
			O.show_message(span_danger("[M] stares blankly at The [src]!"), 1, chat_type = MESSAGE_TYPE_WARNING)

/obj/singularity/proc/emp_area() as null
	if(current_size != STAGE_SUPER)
		empulse(src, 4, 6, 8, 10)
	else
		empulse(src, 12, 14, 16, 18)

/obj/singularity/proc/smwave() as null
	for(var/mob/living/M in exterior_seen(10, src.loc))
		if(prob(67))
			to_chat(M, span_warning("You hear an unearthly ringing, then what sounds like a shrilling kettle as you are washed with a wave of heat."))
			to_chat(M, span_notice("Miraculously, it fails to kill you."))
		else
			to_chat(M, span_danger("You hear an unearthly ringing, then what sounds like a shrilling kettle as you are washed with a wave of heat."), type = MESSAGE_TYPE_WARNING)
			to_chat(M, span_danger("You don't even have a moment to react as you are reduced to ashes by the intense radiation."), type = MESSAGE_TYPE_WARNING)
			M.dust()

	radiation_pulse(
		src,
		max_range = 10,
		threshold = RAD_EXTREME_INSULATION,
		chance = URANIUM_IRRADIATION_CHANCE * 8,
		strength = 1000
	)
	return

/obj/singularity/proc/pulse() as null
	for(var/obj/machinery/power/rad_collector/R in REGISTRY_MEMBERS(REGISTRY_RAD_COLLECTORS))
		if (exterior_dist(R, src) <= 15) //Better than using orange() every process.
			R.receive_pulse(energy)
	//Yes, this means rad collectors can double dip on the singulo, but you could always use the safer SM or tesla, so it gets a small buff.
	radiation_pulse(
		src,
		max_range = 15,
		threshold = RAD_EXTREME_INSULATION,
		chance = URANIUM_IRRADIATION_CHANCE * 8,
		strength = energy * 0.25
	)

/obj/singularity/proc/on_capture() as null
	set_chained(1)
	move_self = 0

/obj/singularity/proc/on_release() as null
	set_chained(0)
	move_self = 1

/// The chain around a captured singularity, in the size it has now.
/obj/singularity/draw(datum/look/look)
	..()
	if(!chained)
		return
	switch(current_size)
		if(STAGE_ONE)
			look.overlay("chain_s1")
		if(STAGE_TWO)
			look.overlay("chain_s3")
		if(STAGE_THREE)
			look.overlay("chain_s5")
		if(STAGE_FOUR)
			look.overlay("chain_s7")
		if(STAGE_FIVE, STAGE_SUPER)
			look.overlay("chain_s9")

/obj/singularity/singularity_act(atom/S, size as num)
	if(current_size <= size)
		var/gain = (energy/2)
		var/dist = max((current_size - 2), 1)
		explosion(src.loc,(dist),(dist*2),(dist*4))
		after(src, 0, GLOBAL_PROC_REF(destroyed), with = list(src))
		return gain
