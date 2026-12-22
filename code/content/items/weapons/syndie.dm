/obj/item/syndie
	icon = 'icons/obj/syndieweapons.dmi'

/*C-4 explosive charge and etc, replaces the old syndie transfer valve bomb.*/


/*The explosive charge itself.  Flashes for five seconds before exploding.*/

/obj/item/syndie/c4explosive
	icon_state = "c-4small_0"
	item_state = "radio"
	name = "normal-sized package"
	desc = "A small wrapped package."
	w_class = ITEMSIZE_NORMAL

	var/devastate = 1 as num
	var/heavy_impact = 2 as num
	var/light_impact = 4 as num
	var/flash_range = 5 as num
	var/size = "small" as text  /*Used for the icon, this one will make c-4small_0 for the off state.*/

/obj/item/syndie/c4explosive/heavy
	icon_state = "c-4large_0"
	item_state = "radio"
	desc = "A mysterious package, it's quite heavy."
	devastate = 1
	heavy_impact = 3
	light_impact = 5
	flash_range = 7
	size = "large"

/obj/item/syndie/c4explosive/heavy/super_heavy
	name = "large-sized package"
	desc = "A mysterious package, it's quite exceptionally heavy."
	devastate = 2
	heavy_impact = 5
	light_impact = 7
	flash_range = 7

/// Declared setup: pair initial detonator, after its parents initialize.
/obj/item/syndie/c4explosive/proc/pair_initial_detonator() as null
	var/K = rand(1,2000)
	K = md5(num2text(K)+name)
	K = copytext(K,1,7)
	desc += "\n You see [K] engraved on \the [src]."
	var/obj/item/flame/lighter/zippo/c4detonator/detonator = new(src.loc)
	detonator.desc += " You see [K] engraved on the lighter."
	rel_set(detonator, nameof(detonator.bomb), src)

/obj/item/syndie/c4explosive/proc/detonate() as null
	set_icon_state("c-4[size]_1")
	play_sfx(src, SFX_WEAPONS_ARMBOMB, extrarange = 0)
	for(var/mob/O in exterior_hearers(src, null))
		O.show_message("[icon2html(src, O.client)] " + span_warning(" The [src.name] beeps!"))
	after(src, 5 SECONDS, PROC_REF(do_detonate))

/obj/item/syndie/c4explosive/proc/do_detonate() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	for(var/dirn in GLOB.cardinal)		//This is to guarantee that C4 at least breaks down all immediately adjacent walls and doors.
		var/turf/simulated/wall/T = get_step(src,dirn)
		if(locate_on(T, /obj/machinery/door/airlock))
			var/obj/machinery/door/airlock/D = locate_on(T, /obj/machinery/door/airlock)
			if(D.density)
				D.open()
		if(istype(T,/turf/simulated/wall))
			T.dismantle_wall(1)
	spent(src)

CAPABILITIES(/obj/item/syndie/c4explosive)
	setup(PROC_REF(pair_initial_detonator))
	op("link_detonator", item(/obj/item/flame/lighter/zippo/c4detonator), passes(), then(PROC_REF(detonator_linked)))

/// A detonator used on the charge is linked to it (and the click goes on).
/obj/item/syndie/c4explosive/proc/detonator_linked(datum/act/op/A) as num
	var/obj/item/flame/lighter/zippo/c4detonator/D = A.held
	rel_set(D, nameof(D.bomb), src)
	return OP_OK

/*Detonator, disguised as a lighter*/
/*Click it when closed to open, when open to bring up a prompt asking you if you want to close it or press the button.*/

/obj/item/flame/lighter/zippo/c4detonator
	var/obj/item/syndie/c4explosive/bomb

/// Opened as a detonator it is not a flame: it burns only while lit as a zippo.
/obj/item/flame/lighter/zippo/c4detonator/flame_step(datum/act/timer/A)
	if(detonator_mode)
		return
	..()

/// In detonator mode, using it opens or asks about the button; otherwise it is the zippo's own use.
/obj/item/flame/lighter/zippo/c4detonator/toggled(datum/act/op/A)
	var/mob/user = A.actor
	if(!detonator_mode)
		return ..()
	. = OP_OK

	if(!lit)
		base_state = icon_state
		set_lit(TRUE)
		set_icon_state("[base_state]1")
		act_message(user, src, others = span_rose("Without even breaking stride, %U% flips open %T% in one smooth movement."))

/// An open lighter in detonator mode asks about the button (the op of that name, ahead of the toggle).
/obj/item/flame/lighter/zippo/c4detonator/proc/detonator_asked(datum/act/op/A) as num
	return lit && detonator_mode

/obj/item/flame/lighter/zippo/c4detonator/proc/detonator_action(datum/act/op/A) as num
	var/datum/request/answer = A.answer
	if(!answer)
		return OP_OK
	if(!lit || !detonator_mode)
		return OP_OK
	var/mob/user = A.actor
	switch(answer.value)
		if("Press the button.")
			to_chat(user, span_warning("You press the button."))
			set_icon_state("[base_state]click")
			if(bomb())
				var/obj/item/syndie/c4explosive/bomb_to_explode = bomb()
				rel_clear(src, nameof(bomb)) //clear up our ref
				bomb_to_explode.detonate()
				log_admin("[key_name(user)] has triggered [bomb_to_explode] with [src].")
				message_admins(span_danger("[key_name_admin(user)] has triggered [bomb_to_explode] with [src]."))

		if("Close the lighter.")
			set_lit(FALSE)
			set_icon_state("[base_state]")
			act_message(user, src, others = span_rose("You hear a quiet click, as %U% shuts off %T% without even looking at what they're doing."))
	return OP_OK


CAPABILITIES(/obj/item/flame/lighter/zippo/c4detonator)
	op("detonator_action", in_hand(), priority(OP_PRIORITY_DEFAULT + 1), when_proc(PROC_REF(detonator_asked)),
		asks(/datum/prompt/choice, fields = list("title" = "Lighter", "question" = "What would you like to do?", "choices" = list("Press the button.", "Close the lighter."), "buttons" = TRUE, "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "action"),
		then(PROC_REF(detonator_action)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), wait(0), then(PROC_REF(screwdriver_used)))
	// The button or the lid, asked once a lit detonator is used (toggled).
	op("detonator_choice", ai(), asks(/datum/prompt/choice, fields = list("title" = "Lighter", "question" = "What would you like to do?", "choices" = list("Press the button.", "Close the lighter."), "buttons" = TRUE, "ask_flags" = ASK_CARRIED | ASK_CAPABLE, "timeout" = 0), step = "action"), then(PROC_REF(detonator_action)))
	ref_one(nameof(bomb), /obj/item/syndie/c4explosive)

/obj/item/flame/lighter/zippo/c4detonator/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	set_detonator_mode(!detonator_mode)
	playsound(src, sounds_of(tool).use, 50, 1)
	to_chat(user, span_notice("You unscrew the top panel of \the [src] revealing a button."))
	return OP_OK

/// Relation view: bomb (reads null once it is gone).
/obj/item/flame/lighter/zippo/c4detonator/proc/bomb() as /obj/item/syndie/c4explosive
	return bomb
