/obj/item/grenade/chem_grenade
	name = "grenade casing"
	icon_state = "chemg"
	item_state = "grenade"
	desc = "A hand made chemical grenade."
	w_class = ITEMSIZE_SMALL
	det_time = null

	var/stage = 0 as num
	var/state = 0 as num
	var/path = 0 as num
	/// If TRUE, grenade is permanently sealed when fully assembled, useful for things like off-the-shelf grenades.
	var/sealed = FALSE as num
	var/obj/item/assembly_holder/detonator = null
	var/list/beakers //: list(/obj/item)
	var/affected_area = 3 as num
	special_handling = TRUE


MSG_DEF_SELF(chem_grenade/locked, "the assembly is locked shut")

CAPABILITIES(/obj/item/grenade/chem_grenade)
	cell_grid(w = 3, h = 2, holds = list(nameof(beakers), nameof(detonator)), access = needs(req(PROC_REF(assembly_open))))
	op("set_timer", menu(button = "Set Timer"), label("Set Timer"), when_proc(PROC_REF(has_timer_detonator)), needs(carried(), req_capable()), then(PROC_REF(timer_menu_chosen)))
	configure(movable_motion(unacidable = TRUE))
	configure(item_combat(force = 2.0))
	// a hand-built casing: 0 empty, 1 parts in, 2 locked (armed by its self-use); the screwdriver locks and unlocks it, ahead of the timer
	stages(nameof(stage),
		stage_step(1, 2, tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART + 1), label("Lock the assembly"), when_proc(PROC_REF(hand_built)), wait(0), then(PROC_REF(assembly_locked))),
		stage_step(2, 1, tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART + 1), label("Unlock the assembly"), when_proc(PROC_REF(hand_built)), needs(req(PROC_REF(sealed_refusal))), wait(0), then(PROC_REF(assembly_unlocked))))
	reagents(1000)
	owns_many(nameof(beakers))
	owns_one(nameof(detonator), /obj/item/assembly_holder)
	without("prime")   // its own self-use takes the assembly apart or primes it
	op("assemble", in_hand(), then(PROC_REF(interaction_self)))
	op("assembly_item", item(/obj/item), then(PROC_REF(interaction_item)))

TYPE_TABLE_DECLARE(/obj/item/grenade/chem_grenade, chem_grenade_containers, list(/obj/item/reagent_containers/glass/beaker, /obj/item/reagent_containers/glass/bottle))



/// Old attack_self: take the detonator or the containers out, or prime it once assembled.
/obj/item/grenade/chem_grenade/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!stage || stage==1)
		if(detonator)
			detonator.detached()
			user.put_in_hands(detonator)
			rel_take(src, nameof(detonator))
			set_det_time(null)
			set_stage(0)
			set_icon_state(initial(icon_state))
		else if(length(beakers))
			for(var/obj/B in beakers)
				if(istype(B))
					own_take_member(src, nameof(beakers), B)
					user.put_in_hands(B)
		name = "unsecured grenade with [length(beakers)] containers[detonator?" and detonator":""]"
	if(stage > 1 && !active && clown_check(user))
		to_chat(user, span_warning("You prime \the [name]!"))

		msg_admin_attack("[key_name_admin(user)] primed \a [src]")

		activate()
		add_fingerprint(user)
		if(iscarbon(user))
			var/mob/living/carbon/C = user
			C.throw_mode_on()
	return OP_OK

/// A matching chemical container must be releasable before grenade assembly changes it: null, or why not.
/obj/item/grenade/chem_grenade/proc/container_refusal(mob/user, obj/item/held) /*returns: text|path|/datum/msg*/
	return held.loc?.release_refusal(held, user)

/// Old attackby: fit a detonator assembly or a chemical container.
/obj/item/grenade/chem_grenade/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W,/obj/item/assembly_holder) && (!stage || stage==1) && !detonator && path != 2)
		var/obj/item/assembly_holder/det = W
		if(istype(det.a_left,det.a_right.type) || (!isigniter(det.a_left) && !isigniter(det.a_right)))
			to_chat(user, span_warning("Assembly must contain one igniter."))
			return OP_PASS
		if(!det.secured)
			to_chat(user, span_warning("Assembly must be secured with screwdriver."))
			return OP_PASS
		path = 1
		to_chat(user, span_notice("You add [W] to the metal casing."))
		play_sfx(src, SFX_ITEMS_SCREWDRIVER2)
		if(!move_into(src, nameof(src.detonator), det, user))
			return OP_PASS
		if(istimer(detonator.a_left))
			var/obj/item/assembly/timer/T = detonator.a_left
			set_det_time(10*T.time)
		if(istimer(detonator.a_right))
			var/obj/item/assembly/timer/T = detonator.a_right
			set_det_time(10*T.time)
		set_icon_state(initial(icon_state) +"_ass")
		name = "unsecured grenade with [length(beakers)] containers[detonator?" and detonator":""]"
		set_stage(1)
	else if(is_type_in_list(W, TYPE_TABLE_GET(src, chem_grenade_containers)) && (!stage || stage==1) && path != 2)
		var/why = container_refusal(user, W)
		if(why)
			to_chat(user, span_warning(capitalize("[why].")))
			return OP_PASS
		path = 1
		if(length(beakers) == 2)
			to_chat(user, span_warning("The grenade can not hold more containers."))
			return OP_PASS
		else
			if(W.reagents.total_volume)
				if(!move_into(src, nameof(beakers), W, user))
					return OP_PASS
				to_chat(user, span_notice("You add \the [W] to the assembly."))
				set_stage(1)
				name = "unsecured grenade with [length(beakers)] containers[detonator?" and detonator":""]"
			else
				to_chat(user, span_warning("\The [W] is empty."))
	return OP_PASS

/// A casing put together by hand (path 2 is the premade kind, whose screwdriver only turns the timer).
/obj/item/grenade/chem_grenade/proc/hand_built(datum/act/op/A) as num
	return read_once(path) != 2

/// Requirement for the cell grid: the containers and the detonator come out of an assembly that is not locked (interaction_self takes them apart at stage 0 or 1).
/obj/item/grenade/chem_grenade/proc/assembly_open(datum/act/op/A) /*returns: path*/
	return (read_once(stage) < 2) ? null : MSG(chem_grenade/locked)

/// A sealed grenade has no way to be taken apart (unless it is live: the screwdriver may set it off).
/obj/item/grenade/chem_grenade/proc/sealed_refusal(datum/act/op/A) as text
	return (read_once(sealed) && !read_once(active)) ? "this grenade lacks a way to disassemble it" : null

/obj/item/grenade/chem_grenade/proc/assembly_locked(datum/act/op/A) as num
	path = 1
	if(length(beakers))
		to_chat(A.actor, span_notice("You lock the assembly."))
		name = "grenade"
	else
		to_chat(A.actor, span_notice("You lock the empty assembly."))
		name = "fake grenade"
	playsound(src, sounds_of(A.held).use, 50, TRUE)
	set_icon_state("[initial(icon_state)]_locked")
	return OP_OK

/// Unlocked, the parts come loose again; a live grenade almost always goes off instead.
/obj/item/grenade/chem_grenade/proc/assembly_unlocked(datum/act/op/A) as num
	var/mob/user = A.actor
	if(active && prob(95))
		set_stage(2) // it was still locked when it went off
		to_chat(user, span_warning("You trigger the assembly!"))
		detonate()
		return OP_OK
	if(sealed)
		set_stage(2)
		to_chat(user, span_warning("This grenade lacks a way to disassemble it."))
		return OP_OK
	to_chat(user, span_notice("You unlock the assembly."))
	playsound(src, sounds_of(A.held).use, 50, TRUE)
	name = "unsecured grenade with [length(beakers)] containers[detonator ? " and detonator" : ""]"
	set_icon_state(initial(icon_state) + (detonator ? "_ass" : ""))
	active = FALSE
	return OP_OK

/obj/item/grenade/chem_grenade/examine(mob/user)
	. = ..()
	if(detonator)
		. += "It has [detonator.name] attached to it."

/obj/item/grenade/chem_grenade/activate(mob/user as mob)
	if(active) return

	if(detonator)
		if(!isigniter(detonator.a_left))
			detonator.a_left.activate()
			active = 1
		if(!isigniter(detonator.a_right))
			detonator.a_right.activate()
			active = 1
	if(active)
		set_icon_state(initial(icon_state) + "_active")

		if(user)
			msg_admin_attack("[key_name_admin(user)] primed \a [src.name]")

	return

/obj/item/grenade/chem_grenade/proc/primed(primed = 1 as num) as null
	if(active)
		set_icon_state(initial(icon_state) + (primed?"_primed":"_active"))

/obj/item/grenade/chem_grenade/detonate()
	if(!stage || stage<2) return

	var/has_reagents = 0
	for(var/obj/item/reagent_containers/glass/G in beakers)
		if(G.reagents.total_volume) has_reagents = 1

	active = 0
	if(!has_reagents)
		set_icon_state(initial(icon_state) +"_locked")
		play_sfx(src, SFX_ITEMS_SCREWDRIVER2, 2)
		after(src, 0, PROC_REF(sync_det_time)) //Otherwise det_time is erroneously set to 0 after this
		return

	play_sfx(src, SFX_EFFECTS_BAMF, volume = 50)

	for(var/obj/item/reagent_containers/glass/G in beakers)
		G.reagents.trans_to_obj(src, G.reagents.total_volume)

	if(src.reagents.total_volume) //The possible reactions didnt use up all reagents.
		var/datum/effect/effect/system/steam_spread/steam = new /datum/effect/effect/system/steam_spread()
		steam.set_up(10, 0, get_turf(src))
		steam.attach(src)
		steam.start()

		for(var/atom/A in exterior_seen(affected_area, src.loc)) // through an exterior page seam (view() with no live route)
			if( A == src ) continue
			src.reagents.touch(A)

	if(istype(loc, /mob/living/carbon))		//drop dat grenade if it goes off in your hand
		var/mob/living/carbon/C = loc
		C.drop_from_inventory(src)
		C.throw_mode_off()

	set_invisibility(INVISIBILITY_MAXIMUM) //Why am i doing this?
	expire(5 SECONDS) //To make sure all reagents can work correctly before deleting the grenade.

/obj/item/grenade/chem_grenade/large
	name = "large chem grenade"
	desc = "An oversized grenade that affects a larger area."
	icon_state = "large_grenade"
	affected_area = 4

TYPE_TABLE(/obj/item/grenade/chem_grenade/large, chem_grenade_containers, list(/obj/item/reagent_containers/glass))

/obj/item/grenade/chem_grenade/metalfoam
	name = "metal-foam grenade"
	desc = "Used for emergency sealing of air breaches."
	icon_state = "foam"
	path = 1
	stage = 2
	sealed = TRUE

/obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_a

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_a)
	configure(reagents(add = list(REAGENT_ID_ALUMINIUM = 30)))

/obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_b

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_b)
	configure(reagents(add = list(REAGENT_ID_FOAMINGAGENT = 10, REAGENT_ID_PACID = 10)))

CAPABILITIES(/obj/item/grenade/chem_grenade/metalfoam)
	owns_many(nameof(beakers), starts = list(/obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_a, /obj/item/reagent_containers/glass/beaker/grenade_fill_metalfoam_b))
	owns_one(nameof(detonator), /obj/item/assembly_holder, starts = /obj/item/assembly_holder/timer_igniter)

/obj/item/grenade/chem_grenade/incendiary
	name = "incendiary grenade"
	desc = "Used for clearing rooms of living things."
	icon_state = "incendiary"
	path = 1
	stage = 2
	sealed = TRUE

/obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_a

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_a)
	configure(reagents(add = list(REAGENT_ID_ALUMINIUM = 15, REAGENT_ID_FUEL = 40)))

/obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_b

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_b)
	configure(reagents(add = list(REAGENT_ID_PHORON = 15, REAGENT_ID_SACID = 15)))

CAPABILITIES(/obj/item/grenade/chem_grenade/incendiary)
	owns_many(nameof(beakers), starts = list(/obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_a, /obj/item/reagent_containers/glass/beaker/grenade_fill_incendiary_b))
	owns_one(nameof(detonator), /obj/item/assembly_holder, starts = /obj/item/assembly_holder/timer_igniter)

/obj/item/grenade/chem_grenade/antiweed
	icon_state = "grenade"
	name = "weedkiller grenade"
	desc = "Used for purging large areas of invasive plant species. Contents under pressure. Do not directly inhale contents."
	path = 1
	stage = 2
	sealed = TRUE

/obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_a

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_a)
	configure(reagents(add = list(REAGENT_ID_PLANTBGONE = 25, REAGENT_ID_POTASSIUM = 25)))

/obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_b

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_b)
	configure(reagents(add = list(REAGENT_ID_PHOSPHORUS = 25, REAGENT_ID_SUGAR = 25)))

CAPABILITIES(/obj/item/grenade/chem_grenade/antiweed)
	owns_many(nameof(beakers), starts = list(/obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_a, /obj/item/reagent_containers/glass/beaker/grenade_fill_antiweed_b))
	owns_one(nameof(detonator), /obj/item/assembly_holder, starts = /obj/item/assembly_holder/timer_igniter)

/obj/item/grenade/chem_grenade/cleaner
	name = "cleaner grenade"
	desc = "BLAM!-brand foaming space cleaner. In a special applicator for rapid cleaning of wide areas."
	icon_state = "cleaner"
	stage = 2
	path = 1
	sealed = TRUE

/obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_a

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_a)
	configure(reagents(add = list(REAGENT_ID_FLUOROSURFACTANT = 40)))

/obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_b

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_b)
	configure(reagents(add = list(REAGENT_ID_WATER = 40, REAGENT_ID_CLEANER = 10)))

CAPABILITIES(/obj/item/grenade/chem_grenade/cleaner)
	owns_many(nameof(beakers), starts = list(/obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_a, /obj/item/reagent_containers/glass/beaker/grenade_fill_cleaner_b))
	owns_one(nameof(detonator), /obj/item/assembly_holder, starts = /obj/item/assembly_holder/timer_igniter)

/obj/item/grenade/chem_grenade/teargas
	name = "tear gas grenade"
	desc = "Concentrated Capsaicin. Contents under pressure. Use with caution."
	icon_state = "teargas"
	stage = 2
	path = 1
	sealed = TRUE

/obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_a

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_a)
	configure(reagents(add = list(REAGENT_ID_PHOSPHORUS = 40, REAGENT_ID_POTASSIUM = 40, REAGENT_ID_CONDENSEDCAPSAICIN = 40)))

/obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_b

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_b)
	configure(reagents(add = list(REAGENT_ID_SUGAR = 40, REAGENT_ID_CONDENSEDCAPSAICIN = 80)))

CAPABILITIES(/obj/item/grenade/chem_grenade/teargas)
	owns_many(nameof(beakers), starts = list(/obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_a, /obj/item/reagent_containers/glass/beaker/large/grenade_fill_teargas_b))
	owns_one(nameof(detonator), /obj/item/assembly_holder, starts = /obj/item/assembly_holder/timer_igniter)

/obj/item/grenade/chem_grenade/proc/sync_det_time() as null
	if(istimer(detonator.a_left)) //Make sure description reflects that the timer has been reset
		var/obj/item/assembly/timer/T = detonator.a_left
		set_det_time(10*T.time)
	if(istimer(detonator.a_right))
		var/obj/item/assembly/timer/T = detonator.a_right
		set_det_time(10*T.time)
