//
// Paper Shredder Machine
//
/obj/machinery/papershredder
	name = "paper shredder"
	desc = "For those documents you don't want seen."
	icon = 'icons/obj/papershredder.dmi'
	icon_state = "shredder-off"
	var/shred_anim = "shredder-shredding" as text
	density = TRUE
	anchored = TRUE
	use_power = USE_POWER_IDLE
	var/max_paper = 10 as num
	var/paperamount = 0 as num
	var/static/list/shred_amounts = list( //: list(path = num)
		/obj/item/photo = 1,
		/obj/item/shreddedp = 1,
		/obj/item/paper = 1,
		/obj/item/newspaper = 3,
		/obj/item/card/id = 3,
		/obj/item/paper_bundle = 3,
		)


CAPABILITIES(/obj/machinery/papershredder)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/papershredder), maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	configure(uses_power(idle = 10, active = 200, channel = EQUIP))
	climb()
	op("empty_into", item(/obj/item/storage), priority(OP_PRIORITY_DEFAULT - 1), label("Empty into"), then(PROC_REF(interaction_empty_into)))
	op("part_replacement", item(/obj/item/storage/part_replacer), priority(OP_PRIORITY_DEFAULT - 1), label("Replace parts"), then(TYPE_PROC_REF(/obj/machinery, op_part_replacement)))
	op("shred", inputs(item(/obj/item/photo), item(/obj/item/shreddedp), item(/obj/item/paper), item(/obj/item/newspaper), item(/obj/item/card/id), item(/obj/item/paper_bundle)), priority(OP_PRIORITY_DEFAULT - 1), label("Shred"), then(PROC_REF(interaction_shred)))
	op("empty", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Empty bin"), needs(req_adjacent(), req_capable(), req_is(nameof(paperamount), TRUE, because = MSG(papershredder/empty))), then(PROC_REF(interaction_empty)))
	default_parts()

MSG_DEF_SELF(papershredder/empty, "it is empty")

/obj/machinery/papershredder/proc/interaction_empty_into(datum/act/op/A) as num
	var/mob/living/user = A.actor
	var/obj/item/storage/W = A.held
	empty_bin(user, W)
	return OP_OK

/obj/machinery/papershredder/proc/interaction_shred(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	var/paper_result
	for(var/shred_type in shred_amounts)
		if(istype(W, shred_type))
			paper_result = num_or_null(shred_amounts[shred_type])
	if(paper_result)
		if(!operable())
			return OP_OK // Need powah!
		if(paperamount == max_paper)
			to_chat(user, span_warning("\The [src] is full; please empty it before you continue."))
			return OP_OK
		if(!consume(W, user))
			return OP_OK
		set_paperamount(paperamount + paper_result)
		play_sfx(src, SFX_ITEMS_PSHRED)
		flick(shred_anim, src)
		if(paperamount > max_paper)
			to_chat(user,span_danger("\The [src] was too full, and shredded paper goes everywhere!"), type = MESSAGE_TYPE_WARNING)
			for(var/i=(paperamount-max_paper);i>0;i--)
				var/obj/item/shreddedp/SP = get_shredded_paper()
				SP.forceMove(get_turf(src))
				SP.throw_at(get_edge_target_turf(src,pick(GLOB.alldirs)),1,5)
			set_paperamount(max_paper)
		return OP_OK
	return OP_DECLINE

/obj/machinery/papershredder/proc/interaction_empty(datum/act/op/A) as num
	var/mob/user = A.actor
	empty_bin(user)
	return TRUE

/obj/machinery/papershredder/proc/empty_bin(mob/living/user, obj/item/storage/empty_into) as null

	// Sanity.
	if(empty_into && !istype(empty_into))
		empty_into = null

	if(empty_into && !cell_grid_free_cells(empty_into))
		to_chat(user, span_notice("\The [empty_into] is full."))
		return

	while(paperamount)
		var/obj/item/shreddedp/SP = get_shredded_paper()
		if(!SP) break
		if(empty_into)
			if(!empty_into.insert_item(SP, user, TRUE))
				break
			if(!cell_grid_free_cells(empty_into))
				break
	if(empty_into)
		if(paperamount)
			to_chat(user, span_notice("You fill \the [empty_into] with as much shredded paper as it will carry."))
		else
			to_chat(user, span_notice("You empty \the [src] into \the [empty_into]."))

	else
		to_chat(user, span_notice("You empty \the [src]."))

/obj/machinery/papershredder/proc/get_shredded_paper() as /obj/item/shreddedp
	if(!paperamount)
		return
	set_paperamount(paperamount - 1)
	return new /obj/item/shreddedp(get_turf(src))

/// The look (the draw sweep: from its template and its layers).
/obj/machinery/papershredder/draw(datum/look/look)
	..()
	look.state("shredder-[operable() ? "on" : "off"]")
	switch("[appearance_fill()]")
		if("0")
			look.overlay("shredder-0")
		if("1")
			look.overlay("shredder-1")
		if("2")
			look.overlay("shredder-2")
		if("3")
			look.overlay("shredder-3")
		if("4")
			look.overlay("shredder-4")
		if("5")
			look.overlay("shredder-5")
	if(panel_open == 1)
		look.overlay("panel_open")

/// Fullness, 0..5.
/obj/machinery/papershredder/proc/appearance_fill() as num
	if(max_paper <= 0)
		return 0
	return max(0, min(5, FLOOR(paperamount / max_paper * 5, 1)))

//
// Shredded Paper Item
//

/obj/item/shreddedp
	name = "shredded paper"
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "shredp"
	w_class = ITEMSIZE_TINY

CAPABILITIES(/obj/item/shreddedp)
	configure(movable_motion(throw_range = 3, throw_speed = 1))
	configure(item_thrown(force = 0))
	rolls(ROLL_PIXEL, PIXEL_JITTER(5))
	rolls(nameof(color), PROC_REF(roll_color))
	op("burn", item(/obj/item/flame/lighter), label("Burn"), needs(req(PROC_REF(can_burn), silent = TRUE), req(PROC_REF(lighter_lit))),
		begins(MSG(shreddedp/burning)), wait(2 SECONDS), on_interrupt(PROC_REF(burn_interrupted)), then(PROC_REF(burnpaper_done)))

MSG_DEF(shreddedp/burning, span_warning("You hold %I% up to %T%, burning it slowly."), span_warning("%U% holds %I% up to %T%. It looks like %THEYRE% trying to burn it!"))
MSG_DEF_SELF(shreddedp/not_lit, span_warning("%I% is not lit."))

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/item/shreddedp/proc/roll_color(datum/roller/R) /*returns: text|list(text)*/
	return R.chance(65) ? R.choose(list("#BABABA", "#7F7F7F")) : color

/// Requirement: the burner's hands are free (a restrained one is silently refused).
/obj/item/shreddedp/proc/can_burn(datum/act/op/A) /*returns: path*/
	return (!A.actor.restrained()) ? null : /datum/msg/req_failed

/// Requirement: the lighter is lit.
/obj/item/shreddedp/proc/lighter_lit(datum/act/op/A) /*returns: path*/
	var/obj/item/flame/lighter/P = A.held
	return (!!P?.lit) ? null : MSG(shreddedp/not_lit)

/// The lighter wavered or the burner left.
/obj/item/shreddedp/proc/burn_interrupted(datum/act/op/A) as null
	to_chat(A.actor, span_warning("You must hold [A.held] steady to burn the [src]."))

/obj/item/shreddedp/proc/burnpaper_done(datum/act/op/A) as null
	var/mob/user = A.actor
	act_message(user, src, MSG_SELF(span_danger("You burn right through %T%, turning it to ash. It flutters through the air before settling on the floor in a heap.")), \
		MSG_OTHERS(span_danger("%U% burns right through %T%, turning it to ash. It flutters through the air before settling on the floor in a heap.")), chat_type = MESSAGE_TYPE_WARNING)
	FireBurn()

/obj/item/shreddedp/proc/FireBurn() as null
	var/atom/current_location = loc
	if(istype(current_location, /mob/living))
		var/mob/living/M = current_location
		M.drop_from_inventory(src)
	replace_with(src, /obj/effect/decal/cleanable/ash)
