#define EMPTY_OPEN 1
#define EMPTY_CLOSED 2
#define FULL_OPEN 3
#define FULL_CLOSED 4
#define RUNNING 5
#define BLOODY_OPEN 6 //Not actually used...
#define BLOODY_CLOSED 7
#define BLOODY_RUNNING 8

/obj/machinery/washing_machine
	name = "Washing Machine"
	desc = "Not a hiding place. Unfit for pets."
	icon = 'icons/obj/machines/washing_machine_vr.dmi'
	icon_state = "wm_1"
	density = TRUE
	anchored = TRUE

	var/state = EMPTY_OPEN as num
	var/hacked = TRUE as num //Bleh, screw hacking, let's have it hacked by default.
	var/gibs_ready = FALSE as num
	var/obj/crayon
	var/list/washing //: list(/atom/movable)
	var/static/list/disallowed_types = list( //: list(path)
		/obj/item/clothing/suit/space,
		/obj/item/clothing/head/helmet/space
		)

MSG_DEF_SELF(washing_machine/not_inside, "you aren't inside it")

MSG_DEF_SELF(washing_machine/door_shut, "its door is shut")

CAPABILITIES(/obj/machinery/washing_machine)
	cell_grid(w = 10, h = 3, holds = nameof(washing), access = needs(req(PROC_REF(door_open))))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/washing), maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	configure(machine_usage(wrench_time = 4 SECONDS, interface_sound = SFX_BUTTON, click_volume = 40))
	op("washing_machine_load_grab", item(/obj/item/grab), priority(OP_PRIORITY_DEFAULT - 1), label("Put in washer"), when_proc(PROC_REF(washer_grab_meant)), starts(PROC_REF(washer_grab_started)), wait(5 SECONDS), then(PROC_REF(washer_grab_finished)))
	op("washing_machine_use_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_washing_machine_use_item)))
	op("washing_machine_start", hand(), ungated(), gesture(GESTURE_ALT), priority(OP_PRIORITY_DEFAULT - 1), label("Start"), then(PROC_REF(interaction_washing_machine_start)))
	op("washing_machine_start_washing", menu(inspect_only = TRUE), priority(OP_PRIORITY_DEFAULT - 1), label("Start Washing"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_washing_machine_start_washing)))
	op("washing_machine_climb_out", menu(by_key = TRUE), reach(REACH_ANY), priority(OP_PRIORITY_DEFAULT - 2), label("Climb out"), needs(req(PROC_REF(actor_inside_holds))), captures(nameof(state)), starts(PROC_REF(washer_escape_started)), wait(PROC_REF(washer_escape_duration)), then(PROC_REF(interaction_washing_machine_climb_out)))
	op("washing_machine_use", hand(), ungated(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_washing_machine_use)))
	owns_many(nameof(washing), on_destroy = ON_DESTROY_SPILL)
	climb()
	extend("machine_panel", needs(req(PROC_REF(idle_and_empty), silent = TRUE)))
	extend("machine_panel_close", needs(req(PROC_REF(idle_and_empty), silent = TRUE)))
	extend("machine_deconstruct", needs(req(PROC_REF(idle_and_empty), silent = TRUE)))
	extend("machine_anchor", needs(req(PROC_REF(idle_and_empty), silent = TRUE)))
	extend("machine_unanchor", needs(req(PROC_REF(idle_and_empty), silent = TRUE)))
	default_parts()
	ref_one(nameof(crayon), /obj)



/// Both player entry points pass their actor into the cycle starter.
/obj/machinery/washing_machine/proc/interaction_washing_machine_start(datum/act/op/A) as num
	var/mob/user = A.actor
	start(user = user)
	return TRUE

/obj/machinery/washing_machine/proc/interaction_washing_machine_start_washing(datum/act/op/A) as num
	var/mob/user = A.actor
	start(user = user)
	return TRUE

/obj/machinery/washing_machine/proc/start(force as num, damage_modifier as num, mob/user) as null

	if(!isliving(user) && !force)
		return
	if(!damage_modifier)
		damage_modifier = 0.5
	if(state != FULL_CLOSED)
		visible_message("The washing machine buzzes - it can not run in this state!")
		return

	if(locate(/mob,washing))
		set_state(BLOODY_RUNNING)
	else
		set_state(RUNNING)
	visible_message("The washing machine starts a cycle.")
	play_sfx(src, SFX_ITEMS_WASHINGMACHINE)

	after(src, 2 SECONDS, PROC_REF(finish_wash), with = list(damage_modifier))

/obj/machinery/washing_machine/proc/finish_wash(damage_modifier as num) as null
	for(var/atom/A in washing)
		A.wash(CLEAN_ALL)

	//Tanning!
	for(var/obj/item/stack/hairlesshide/HH in washing)
		var/obj/item/stack/wetleather/WL = new(src, HH.get_amount())
		own_take_member(src, nameof(washing), HH)
		HH.forceMove(get_turf(src))
		HH.use(HH.get_amount())

		rel_add(src, nameof(washing), WL)
	var/has_mobs = FALSE
	for(var/mob/living/mobs in washing)
		has_mobs = TRUE
		if(ishuman(mobs))
			var/mob/living/carbon/human/our_human = mobs
			var/max_health_coefficient = (our_human.get_endurance() * 0.09) //9 for 100% hp human, 4.5 for 50% hp human (teshari), etc.
			for(var/i=0,i<10,i++)
				our_human.injure(INJURY_BLUNT, max_health_coefficient*damage_modifier, pick(BP_ALL), src) //Let's randomly do damage across the body. One limb might get hurt more than the others. At 100% damge mod, does 90% of max hp in damage.
			continue
		mobs.set_stat(DEAD) //Kill them so they can't interact anymore.

	if(has_mobs)
		set_state(BLOODY_CLOSED)
		gibs_ready = TRUE
	else
		set_state(FULL_CLOSED)

/obj/machinery/washing_machine/proc/actor_inside(mob/actor, atom/target, obj/item/held) as num
	return actor.loc == target

/obj/machinery/washing_machine/proc/washer_escape_duration(datum/act/op/A) as num
	if(state in list(EMPTY_OPEN, FULL_OPEN, BLOODY_OPEN))
		return 2 SECONDS
	if(state in list(EMPTY_CLOSED, FULL_CLOSED, BLOODY_CLOSED))
		return 60 SECONDS
	return 0

/obj/machinery/washing_machine/proc/washer_escape_started(datum/act/op/A) as null
	if(state in list(EMPTY_OPEN, FULL_OPEN, BLOODY_OPEN))
		visible_message("[A.actor] begins to climb out of the [src]!")
	else if(state in list(EMPTY_CLOSED, FULL_CLOSED, BLOODY_CLOSED))
		visible_message("[src] begins to rattle and shake!")

/obj/machinery/washing_machine/proc/interaction_washing_machine_climb_out(datum/act/op/A) as num
	var/starting_state = A.captured(nameof(state))
	if(starting_state in list(EMPTY_OPEN, FULL_OPEN, BLOODY_OPEN))
		user_climb_out_timed_done(A.actor)
	else if(starting_state in list(EMPTY_CLOSED, FULL_CLOSED, BLOODY_CLOSED))
		user_climb_out_timed_done2(A.actor)
	return TRUE

/obj/machinery/washing_machine/proc/user_climb_out_timed_done(mob/user) as null
	if(!(state in list(EMPTY_CLOSED, FULL_CLOSED, BLOODY_CLOSED))) //Someone shut the door while we were trying to climb out!
		user.forceMove(get_turf(src))
		act_message(user, src, others = "%U% climbs out of %T%!")
	else
		to_chat(user, "Someone shut the door on you!")
/obj/machinery/washing_machine/proc/user_climb_out_timed_done2(mob/user) as null
	act_message(user, src, others = "%U% climbs out of %T%!")
	toggle_door(user, force = TRUE)

/obj/machinery/washing_machine/container_resist(mob/living/escapee)
	perform_op(escapee, src, "washing_machine_climb_out", origin = ORIGIN_SYSTEM)

/// The look (the draw sweep: from its template and its layers).
/obj/machinery/washing_machine/draw(datum/look/look)
	..()
	look.state("wm_[state]")
	if(panel_open == 1)
		look.overlay("panel")

// Where the old body called a bare ..() and fell through to update_icon() below it (rather
// than returning), the base attackby signal is approximated as a no-op: that fallback is a
// generic atom hook with no other behavior on this type, but note it as an approximation.
/obj/machinery/washing_machine/proc/interaction_washing_machine_use_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W,/obj/item/pen/crayon) || istype(W,/obj/item/stamp))
		if(state in list (EMPTY_OPEN, FULL_OPEN, BLOODY_OPEN))
			if(!crayon())
				if(!own_bring_in(src, nameof(crayon), W, null, user, TRUE, null, FALSE))
					return TRUE
				rel_set(src, nameof(crayon), W)
			//else: old fell through to a bare ..() (approximated as a no-op)

		//else: old fell through to a bare ..() (approximated as a no-op)

	else if(istype(W,/obj/item/grab))
		return TRUE // the valid loading gesture has its own timed op

	else if(is_type_in_list(W, disallowed_types))
		to_chat(user, span_warning("You can't fit \the [W] inside."))
		return TRUE

	else if(istype(W, /obj/item/clothing) || istype(W, /obj/item/bedsheet) || istype(W, /obj/item/stack/hairlesshide))
		if(length(washing) < 5)
			if(state in list(EMPTY_OPEN, FULL_OPEN))
				if(!move_into(src, nameof(src.washing), W, user))
					return TRUE
				set_state(FULL_OPEN)
			else
				to_chat(user, span_notice("You can't put the item in right now."))
		else
			to_chat(user, span_notice("The washing machine is full."))
	//else: old fell through to a bare ..() (approximated as a no-op)
	return TRUE

/obj/machinery/washing_machine/proc/washer_grab_meant(datum/act/op/A) as num
	var/obj/item/grab/G = A.held
	return state == EMPTY_OPEN && read_once(hacked && ishuman(G?.grab_assailant()) && (iscorgi(G?.grab_target()) || ishuman(G?.grab_target())))

/obj/machinery/washing_machine/proc/washer_grab_started(datum/act/op/A) as null
	var/obj/item/grab/G = A.held
	act_message(A.actor, src, MSG_SELF("You begin stuffing [G?.grab_target()] into %T%!"), MSG_OTHERS("%U% begins stuffing [G?.grab_target()] into %T%!"))

/obj/machinery/washing_machine/proc/washer_grab_finished(datum/act/op/A) as num
	interaction_washing_machine_use_item_timed_done(A.actor, A.held)
	return OP_OK

/obj/machinery/washing_machine/proc/interaction_washing_machine_use_item_timed_done(mob/user, obj/item/grab/G) as null
	if(state == EMPTY_OPEN) //Checking to make sure nobody closed it before we shoved em in it.
		var/mob/grabbed = G?.grab_target()
		act_message(user, grabbed, MSG_SELF("You stuff %T% into the [src] and shut the door!"), MSG_OTHERS("%U% stuffs %T% into the [src] and shuts the door!"))
		move_into(src, nameof(src.washing), grabbed, user)
		consume(G, user)
		set_state(FULL_CLOSED)
	else
		to_chat(user, "You can't shove [G?.grab_target()] in unless the washer is empty and open!")

/// Requirement for the cell grid: what is inside is reached with the door open (a shut door lets everything out at once, toggle_door()).
/obj/machinery/washing_machine/proc/door_open(datum/act/op/A) /*returns: path*/
	return (read_once(state) in list(EMPTY_OPEN, FULL_OPEN, BLOODY_OPEN)) ? null : MSG(washing_machine/door_shut)

/// Maintenance only on an empty, shut machine (otherwise the tool's click is taken and nothing happens).
/obj/machinery/washing_machine/proc/idle_and_empty(datum/act/op/A) /*returns: path*/
	return (state == EMPTY_CLOSED && !LAZYLEN(washing)) ? null : MSG(req_failed)

/obj/machinery/washing_machine/proc/interaction_washing_machine_use(datum/act/op/A) as num
	return toggle_door(A.actor)

/obj/machinery/washing_machine/proc/toggle_door(mob/user, force = FALSE as num) as num
	if(user.loc == src && !force)
		return TRUE //No interacting with it from the inside!
	switch(state)
		if(EMPTY_OPEN)
			set_state(EMPTY_CLOSED)
		if(EMPTY_CLOSED)
			set_state(EMPTY_OPEN)
			eject_dye()
			for(var/atom/movable/O in washing)
				O.forceMove(get_turf(src))
			rel_take_all(src, nameof(washing))
		if(FULL_OPEN)
			set_state(FULL_CLOSED)
		if(FULL_CLOSED)
			for(var/atom/movable/O in washing)
				O.forceMove(get_turf(src))
			eject_dye()
			rel_take_all(src, nameof(washing))
			set_state(EMPTY_OPEN)
		if(RUNNING)
			if(user)
				to_chat(user, span_warning("The [src] is busy."))
		if(BLOODY_OPEN)
			set_state(BLOODY_CLOSED)
		if(BLOODY_CLOSED)
			if(gibs_ready)
				gibs_ready = FALSE
				for(var/mob/living/mobs in washing)
					if(ishuman(mobs)) //Humans have special handling.
						continue
					mobs.gib()
			for(var/atom/movable/O in washing)
				O.forceMove(get_turf(src))
			eject_dye()
			set_state(EMPTY_OPEN)
			rel_take_all(src, nameof(washing))

	return TRUE


/obj/machinery/washing_machine/proc/actor_inside_holds(datum/act/op/A) /*returns: path*/
	return (A.actor && (A.actor in contents_of(src))) ? null : MSG(washing_machine/not_inside)

#undef EMPTY_OPEN
#undef EMPTY_CLOSED
#undef FULL_OPEN
#undef FULL_CLOSED
#undef RUNNING
#undef BLOODY_OPEN
#undef BLOODY_CLOSED
#undef BLOODY_RUNNING

/// Return the separate dye item whenever the washer is opened.
/obj/machinery/washing_machine/proc/eject_dye() as null
	var/obj/dye = crayon()
	if(dye)
		dye.forceMove(get_turf(src))
	rel_clear(src, nameof(crayon))

/// crayon (a relation view: it reads null once the target is deleted).
/obj/machinery/washing_machine/proc/crayon() as /obj
	return crayon

