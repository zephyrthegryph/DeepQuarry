/mob/living/simple_mob/animal/space/space_worm
	name = "space worm segment"
	desc = "A part of a space worm."
	icon = 'icons/mob/worm.dmi'
	icon_state = "spaceworm"
	icon_living = "spaceworm"
	icon_dead = "spacewormdead"

	tt_desc = "U Tyranochaetus imperator"

	anchored = TRUE	// Theoretically, you shouldn't be able to move this without moving the head.

	endurance = 200
	movement_cooldown = -1


	status_flags = 0
	universal_speak = 0
	animate_movement = SYNC_STEPS

	response_help  = "touches"
	response_disarm = "flails at"
	response_harm   = "punches the"

	harm_intent_damage = 2

	attacktext = list("slammed")

	organ_names = /datum/decl/mob_organ_names



	var/mob/living/simple_mob/animal/space/space_worm/previous //next/previous segments, correspondingly
	var/mob/living/simple_mob/animal/space/space_worm/next     //head is the nextest segment

	var/severed = FALSE as num	// Is this a severed segment?

	var/severed_head_type = /mob/living/simple_mob/animal/space/space_worm/head/severed /* What type of head do we spawn when detaching? */ //: path|null
	var/segment_type = /mob/living/simple_mob/animal/space/space_worm /* What type of segment do our heads make? */ //: path|null

	var/stomachProcessProbability = 50 as num
	var/digestionProbability = 20 as num
	var/flatPlasmaValue = 5 as num //flat Phoron amount given for non-items

	var/atom/currentlyEating // Worm's current Maw target.

	var/z_transitioning = FALSE as num	// Are we currently moving between Z-levels, or doing something that might mean we can't rely on distance checking for segments?
	var/sever_chunks = FALSE as num	// Do we fall apart when dying?

	COOLDOWN_DECLARE(maw_cooldown_until)	// Ends maw_cooldown after the maw opens; also the auto-stop time while open.
	var/maw_cooldown = 30 SECONDS as num
	var/open_maw = FALSE as num	// Are we trying to eat things?
	var/segment_dir = 0 as num	// The directions of the links around this segment, from where its neighbours stand.


/mob/living/simple_mob/animal/space/space_worm/head
	name = "space worm"
	icon_state = "spacewormhead"
	icon_living = "spacewormhead"

	anchored = FALSE	// You can pull the head to pull the body.

	endurance = 300


	melee_damage_lower = 10
	melee_damage_upper = 25
	attack_injury_kind = INJURY_CUT
	attack_armor_pen = 30
	attacktext = list("bitten", "gored", "gouged", "chomped", "slammed")

	animate_movement = SLIDE_STEPS

	var/segment_count = 6 as num

CAPABILITIES(/mob/living/simple_mob/animal/space/space_worm/head)
	op("toggle_devour", menu(button = "Toggle Feeding", desc = "Extends your teeth for 30 seconds so that you can chew through mobs and structures alike."), label("Toggle Feeding"), needs(req_self()), then(PROC_REF(toggle_devour_op)))
	setup(PROC_REF(grow_initial_segments))
	configure(mob_movement(hovering = TRUE))

/mob/living/simple_mob/animal/space/space_worm/head/severed
	segment_count = 0
	severed = TRUE

/mob/living/simple_mob/animal/space/space_worm/head/short
	segment_count = 3

/mob/living/simple_mob/animal/space/space_worm/head/long
	segment_count = 10

/mob/living/simple_mob/animal/space/space_worm/head/life_special(datum/seq_frame/life/F)
	..()
	src.update_body_faction()

/// The head: its maw and whether a segment follows it, with the heading it holds from that segment.
/mob/living/simple_mob/animal/space/space_worm/head/draw(datum/look/look)
	..()
	var/state
	if(!open_maw && !stat)
		state = "[icon_living][previous ? 1 : 0]_hunt"
	else
		state = "[icon_living][previous ? 1 : 0]"
	if(stat)
		state = "[state]_dead"
	look.state(state)
	if(previous)
		look.set_dir(segment_dir)

/// The head faces away from the segment behind it.
/mob/living/simple_mob/animal/space/space_worm/head/refresh_links()
	set_segment_dir(previous ? get_dir(previous, src) : 0)

/// Declared setup: grow initial segments, after the complete parent chain.
/mob/living/simple_mob/animal/space/space_worm/head/proc/grow_initial_segments() as null
	var/mob/living/simple_mob/animal/space/space_worm/current = src

	if(segment_count && !severed)
		for(var/i = 1 to segment_count)
			var/mob/living/simple_mob/animal/space/space_worm/newSegment = new segment_type(loc)
			current.Attach(newSegment)
			current = newSegment
			current.set_faction(mob_rules_of(src).faction)

/mob/living/simple_mob/animal/space/space_worm/head/proc/toggle_devour() as null
	if(!COOLDOWN_FINISHED(src, maw_cooldown_until))
		if(open_maw)
			to_chat(src, span_notice("You retract your teeth."))
			maw_cooldown_until -= maw_cooldown / 2	// Recovers half cooldown if you end it early manually.
		else
			to_chat(src, span_notice("You are too tired to do this.."))
		set_maw(FALSE)
	else
		set_maw(!open_maw)

/mob/living/simple_mob/animal/space/space_worm/head/proc/toggle_devour_op(datum/act/op/A) as null
	toggle_devour()

/mob/living/simple_mob/animal/space/space_worm/proc/set_maw(state = FALSE as num) as null
	set_open_maw(state)
	if(open_maw)
		COOLDOWN_START(src, maw_cooldown_until, maw_cooldown)
		movement_cooldown = initial(movement_cooldown) + 1.5
	else
		movement_cooldown = initial(movement_cooldown)

/mob/living/simple_mob/animal/space/space_worm/on_death(gibbed as num)
	..()

	DumpStomach()

	if(previous)
		previous.death()

/mob/living/simple_mob/animal/space/space_worm/life_special(datum/seq_frame/life/F)
	..()

	if(COOLDOWN_FINISHED(src, maw_cooldown_until))	// Auto-stop eating.
		if(src.open_maw)
			to_chat(src, span_notice("Your jaws cannot remain open.."))
			src.set_maw(FALSE)

	if(src.next && !(src.next in exterior_seen(src,1)) && !src.z_transitioning)
		src.Detach(1)

	if(src.stat == DEAD && src.sever_chunks) // Dead chunks fall off and die immediately if we sever_chunks
		if(src.previous)
			src.previous.Detach(1)
		if(src.next)
			src.Detach(1)

	if(prob(src.stomachProcessProbability))
		src.ProcessStomach()

	refresh_links()

	return

/mob/living/simple_mob/animal/space/space_worm/CanPass(atom/movable/mover, turf/target)
	if(istype(mover, /mob/living/simple_mob/animal/space/space_worm/head))
		var/mob/living/simple_mob/animal/space/space_worm/head/H = mover
		if(H.previous == src)
			return FALSE

	if(istype(mover, /mob/living/simple_mob/animal/space/space_worm))	// Worms don't run over worms. That's weird. And also really annoying.
		return TRUE
	else if(src.stat == DEAD && !istype(mover, /obj/item/projectile))	// Projectiles need to do their normal checks.
		return TRUE
	return ..()

// a destroyed chunk empties its stomach and kills the back half.
/mob/living/simple_mob/animal/space/space_worm/on_destroy(force as num) // If a chunk is destroyed, kill the back half.
	DumpStomach()
	if(previous)
		if(loc && next && !QDELETED(next)) // only a chunk cut out of a live worm leaves a severed head; a worm deleted from the front, or out of the world, takes its back half with it
			previous.Detach(1)
		else
			consume(previous)
	..()

/mob/living/simple_mob/animal/space/space_worm/Moved(atom/old_loc, direction as num, forced = FALSE as num)
	. = ..()
	if(previous)
		if(previous.z != z)
			previous.z_transitioning = TRUE
		else
			previous.z_transitioning = FALSE
		previous.forceMove(old_loc)	// None of this 'ripped in half by an airlock' business.
	refresh_links()
	if(next)
		next.refresh_links()

/mob/living/simple_mob/animal/space/space_worm/head/Bump(atom/obstacle)
	if(open_maw && !stat && obstacle != previous)
		after(src, 0.1 SECONDS, PROC_REF(bump_eat), with = list(obstacle)) // a tick later, after the bump settles
	else
		rel_clear(src, nameof(currentlyEating))
		. = ..(obstacle)

/// A segment: the sprite of the links around it (a midsection bends toward both neighbours, a tail faces the one it hangs from), tinted as that neighbour.
/mob/living/simple_mob/animal/space/space_worm/draw(datum/look/look)
	..()
	var/state
	if(previous) //midsection
		state = "spaceworm[segment_dir]"
	else //tail
		state = "spacewormtail"
		look.set_dir(segment_dir)
	if(stat)
		state = "[state]_dead"
	look.state(state)
	if(next)
		look.watch(next)
		look.set_color(next.color)

/// Recomputes the link direction from where the neighbours stand (they move; this segment's sprite follows).
/mob/living/simple_mob/animal/space/space_worm/proc/refresh_links() as null
	if(previous)
		set_segment_dir(get_dir(src, previous) | get_dir(src, next))
	else
		set_segment_dir(next ? get_dir(src, next) : 0)

/// Bump()'s deferred half: starts eating what the maw ran into.
/mob/living/simple_mob/animal/space/space_worm/proc/bump_eat(atom/obstacle) as null
	if(currentlyEating != obstacle)
		rel_set(src, nameof(currentlyEating), obstacle)
	ai_busy_begin()
	AttemptToEat(obstacle)

/// Starts eating `target`; eat_finished() reports the outcome.
/mob/living/simple_mob/animal/space/space_worm/proc/AttemptToEat(atom/target) as null
	if(istype(target,/turf/simulated/wall))
		var/turf/simulated/wall/W = target
		// 10 seconds for an R-wall, 5 seconds for a normal one.
		eat_work("eat_wall", list("wall" = W))
		return
	if(istype(target,/atom/movable))
		if(istype(target,/mob))
			eat_movable(target)
		else // 5 ticks to eat stuff like tables.
			eat_work("eat_object", list("object" = target))
		return
	eat_finished(FALSE)

/// Starts one of the worm's eating jobs (the ops of its CAPABILITIES); a job that cannot start frees the worm for its next thought.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_work(key as text, list/with) as null
	var/datum/op_result/started = perform_op(src, src, key, null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = with)
	if(started?.outcome == ACT_REFUSED)
		log_game("space worm [key]: refused ([started.reason])")
		eat_finished(FALSE)

/mob/living/simple_mob/animal/space/space_worm/proc/eat_finished(success as num) as null
	if(success)
		rel_clear(src, nameof(currentlyEating))
	ai_busy_end()

/// Ten seconds for an R-wall, five for a normal one.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_wall_time(datum/act/op/A) as num
	var/turf/simulated/wall/W = A.arg("wall")
	return !QDELETED(W) && W.reinf_material ? 10 SECONDS : 5 SECONDS

/mob/living/simple_mob/animal/space/space_worm/proc/eat_wall_done(datum/act/op/A) as null
	var/turf/simulated/wall/W = A.arg("wall")
	if(QDELETED(W))
		eat_finished(FALSE)
		return
	W.dismantle_wall()
	eat_finished(TRUE)

/// The job ended before it was done (the worm was moved, killed, or what it worked on went): it is free again.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_interrupted(datum/act/op/A) as null
	eat_finished(FALSE)

/// Half a second to eat stuff like tables.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_object_done(datum/act/op/A) as null
	var/atom/movable/object = A.arg("object")
	if(QDELETED(object))
		eat_finished(FALSE)
		return
	eat_movable(object)

/mob/living/simple_mob/animal/space/space_worm/proc/eat_movable(atom/movable/objectOrMob) as null
	if(istype(objectOrMob, /obj/machinery/door))	// Doors and airlocks take time based on their durability and our damageo.
		var/obj/machinery/door/D = objectOrMob
		eat_door_hit(D, 1, max(2, round(D.max_integrity / (2 * melee_damage_upper))))
		return
	if(istype(objectOrMob, /obj/effect/energy_field))
		var/obj/effect/energy_field/EF = objectOrMob
		if(EF.opacity)
			EF.visible_message(span_danger("Something begins forcing itself through \the [EF]!"))
		else
			EF.visible_message(span_danger("\The [src] begins forcing itself through \the [EF]!"))
		// No eating shields.
		eat_work("eat_field", list("field" = EF))
		return
	eat_consume(objectOrMob)

/mob/living/simple_mob/animal/space/space_worm/proc/eat_door_hit(obj/machinery/door/D, hit as num, total_hits as num) as null
	eat_work("batter_door", list("door" = D, "hits_left" = total_hits - hit + 1, "again" = TRUE))

/// Battering a door a hit every half second until it breaks or the hits run out, then swallowing it: a lap per hit.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_door_struck(datum/act/op/A) as null
	var/obj/machinery/door/D = A.arg("door")
	if(QDELETED(D))
		LAZYSET(A.args, "again", FALSE)
		eat_finished(FALSE)
		return
	D.visible_message(span_danger("Something crashes against \the [D]!"))
	D.take_damage(2 * melee_damage_upper, BRUTE, MELEE)
	if(QDELETED(D))
		LAZYSET(A.args, "again", FALSE)
		eat_finished(FALSE)
		return
	if(!D.operable())
		D.open(TRUE)
		eat_consume(D)
		LAZYSET(A.args, "again", FALSE)
		return
	LAZYSET(A.args, "hits_left", A.arg("hits_left") - 1)
	if(A.arg("hits_left") > 0)
		return
	eat_consume(D)
	LAZYSET(A.args, "again", FALSE)

/// Another hit follows until the door is gone, swallowed or the hits run out.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_door_more(datum/act/op/A) as num
	return !!A.arg("again")

/// Force through an energy field: as long as its strength says.
/mob/living/simple_mob/animal/space/space_worm/proc/eat_field_time(datum/act/op/A) as num
	var/obj/effect/energy_field/EF = A.arg("field")
	return QDELETED(EF) ? 1 TICK : EF.get_strength() * 5

/mob/living/simple_mob/animal/space/space_worm/proc/eat_field_done(datum/act/op/A) as null
	var/obj/effect/energy_field/EF = A.arg("field")
	if(QDELETED(EF))
		eat_finished(FALSE)
		return
	EF.adjust_strength(rand(-8, -10))
	EF.visible_message(span_danger("\The [src] crashes through \the [EF]!"))
	eat_finished(FALSE)

/mob/living/simple_mob/animal/space/space_worm/proc/eat_field_failed(datum/act/op/A) as null
	var/obj/effect/energy_field/EF = A.arg("field")
	if(!QDELETED(EF))
		EF.visible_message(span_danger("\The [EF] reverberates as it returns to normal."))
	eat_finished(FALSE)

/mob/living/simple_mob/animal/space/space_worm/proc/eat_consume(atom/movable/objectOrMob) as null
	objectOrMob.update_nearby_tiles(need_rebuild=1)
	objectOrMob.forceMove(src)
	eat_finished(TRUE)

/mob/living/simple_mob/animal/space/space_worm/proc/Attach(mob/living/simple_mob/animal/space/space_worm/attachement) as null
	if(!attachement)
		return

	rel_set(src, nameof(previous), attachement)
	rel_set(attachement, nameof(attachement.next), src)
	refresh_links()
	attachement.refresh_links()

	return

/mob/living/simple_mob/animal/space/space_worm/proc/Detach(die = 0 as num) as null
	if(loc?.release_refusal(src))
		return
	var/mob/living/simple_mob/animal/space/space_worm/head/newHead = new severed_head_type(loc,0)
	var/mob/living/simple_mob/animal/space/space_worm/newHeadPrevious = previous

	rel_clear(src, nameof(previous)) //so that no extra heads are spawned

	newHead.Attach(newHeadPrevious)

	if(die)
		newHead.death()

	consume(src)

/mob/living/simple_mob/animal/space/space_worm/proc/ProcessStomach() as null
	for(var/atom/movable/stomachContent in contents)
		if(stomach_special(stomachContent))
			continue
		if(prob(digestionProbability))
			if(stomach_special_digest(stomachContent))
				continue
			if(istype(stomachContent,/obj/item/stack)) //converts to plasma, keeping the stack value
				if(!istype(stomachContent,/obj/item/stack/material/phoron))
					var/obj/item/stack/oldStack = stomachContent
					new /obj/item/stack/material/phoron(src, oldStack.get_amount())
					dissolved(oldStack, src)
					continue
			else if(istype(stomachContent,/obj/item)) //converts to plasma, keeping the w_class
				var/obj/item/oldItem = stomachContent
				new /obj/item/stack/material/phoron(src, oldItem.w_class)
				dissolved(oldItem, src)
				continue
			else
				new /obj/item/stack/material/phoron(src, flatPlasmaValue) //just flat amount
				if(!isliving(stomachContent))
					dissolved(stomachContent, src)
				else
					var/mob/living/L = stomachContent
					if(iscarbon(L))
						var/mob/living/carbon/C = L
						var/damage_cycles = rand(3, 5)
						for(var/I = 0, I < damage_cycles, I++)
							C.injure(INJURY_CORROSIVE, rand(10,20), pick(BP_ALL), src)
					else
						L.injure(INJURY_CORROSIVE, rand(10,60), source = src)
				continue

	DumpStomach()

	return

/mob/living/simple_mob/animal/space/space_worm/proc/DumpStomach() as null
	if(previous && previous.stat != DEAD)
		for(var/atom/movable/stomachContent in contents) //transfer it along the digestive tract
			stomachContent.forceMove(previous)
	else
		for(var/atom/movable/stomachContent in contents) // Or dump it out.
			stomachContent.forceMove(get_turf(src))
	return

/mob/living/simple_mob/animal/space/space_worm/proc/stomach_special(atom/A) as num	// Futureproof. Anything that interacts with contents without relying on digestion probability. Return TRUE if it should skip digest.
	return FALSE

/mob/living/simple_mob/animal/space/space_worm/proc/stomach_special_digest(atom/A) as num	// Futureproof. Any special checks that interact with digested atoms. I.E., ore processing. Return TRUE if it should skip future digest checks.
	return FALSE

/mob/living/simple_mob/animal/space/space_worm/proc/update_body_faction() as num
	if(next)	// Keep us on the same page, here.
		set_faction(mob_rules_of(next).faction)
	if(previous)
		previous.update_body_faction()
		return 1
	return 0

// Neighbouring segments: Destroy() severs the back half and unlinks the front.

/// Immune to incapacitation by nature (stun, weakness, paralysis).
CAPABILITIES(/mob/living/simple_mob/animal/space/space_worm)
	configure(mob_rules(faction = FACTION_WORM))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/meat/worm, meat_amount = 10))
	configure(mob_rules(universal_understand = 1))
	ref_one(nameof(previous), /mob/living/simple_mob/animal/space/space_worm)
	ref_one(nameof(next), /mob/living/simple_mob/animal/space/space_worm)
	ref_one(nameof(currentlyEating), /atom)
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_ABERRATION))
	immune_to_incapacitation()
	// The maw's jobs (AttemptToEat()): each frees the worm's AI again however it ends.
	op("eat_wall", ai(), takes("wall"), wait(PROC_REF(eat_wall_time)), on_interrupt(PROC_REF(eat_interrupted)), then(PROC_REF(eat_wall_done)))
	op("eat_object", ai(), takes("object"), wait(0.5 SECONDS), on_interrupt(PROC_REF(eat_interrupted)), then(PROC_REF(eat_object_done)))
	op("eat_field", ai(), takes("field"), wait(PROC_REF(eat_field_time)), on_interrupt(PROC_REF(eat_field_failed)), then(PROC_REF(eat_field_done)))
	op("batter_door", ai(), takes("door", "hits_left", "again"), wait(0.5 SECONDS, repeats = proc_value(PROC_REF(eat_door_more)), after_step = PROC_REF(eat_door_struck)), on_interrupt(PROC_REF(eat_interrupted)))
