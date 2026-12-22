/*
CONTAINS:
SAFES
FLOOR SAFES
*/

//SAFES
/obj/structure/safe
	resistance_flags = BOMB_PROOF
	name = "safe"
	desc = "A huge chunk of metal with a dial embedded in it. Fine print on the dial reads \"Scarborough Arms - 2 tumbler safe, guaranteed thermite resistant, explosion resistant, and assistant resistant.\""
	icon = 'icons/obj/structures.dmi'
	icon_state = "safe"
	anchored = TRUE
	density = TRUE
	var/open = 0 as num		//is the safe open?
	var/tumbler_1_pos as num|null	//the tumbler position- from 0 to 72
	var/tumbler_1_open	/* the tumbler position to open at- 0 to 72 */ //: num|null
	var/tumbler_2_pos as num|null
	var/tumbler_2_open //: num|null
	var/dial = 0 as num		//where is the dial pointing?
	var/space = 0 as num		//the combined w_class of everything in the safe
	var/maxspace = 24 as num	//the maximum combined w_class of stuff in the safe


/// Takes in the items lying on its turf, as space allows.
/obj/structure/safe/proc/take_loose_items(datum/act/timer/A) as null
	for(var/obj/item/I in contents_of(loc))
		if(space >= maxspace)
			return
		if(I.w_class + space <= maxspace)
			space += num_or_null(I.w_class)
			I.forceMove(src)

/obj/structure/safe/proc/check_unlocked(mob/user, canhear as num) as num
	if(user && canhear)
		if(tumbler_1_pos == tumbler_1_open)
			to_chat(user, span_notice("You hear a [pick("tonk", "krunk", "plunk")] from \the [src]."))
		if(tumbler_2_pos == tumbler_2_open)
			to_chat(user, span_notice("You hear a [pick("tink", "krink", "plink")] from \the [src]."))
	if(tumbler_1_pos == tumbler_1_open && tumbler_2_pos == tumbler_2_open)
		if(user) visible_message(span_infoplain(span_bold("[pick("Spring", "Sprang", "Sproing", "Clunk", "Krunk")]!")))
		return 1
	return 0


/obj/structure/safe/proc/decrement(num as num) as num
	num -= 1
	if(num < 0)
		num = 71
	return num


/obj/structure/safe/proc/increment(num as num) as num
	num += 1
	if(num > 71)
		num = 0
	return num


/// The look (the draw sweep: from its template).
/obj/structure/safe/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][open ? "-open" : ""]")


// TGUI migration. attack_hand opens Safe.tsx; the Topic
// dial/open/retrieve actions move to tgui_act below.
CAPABILITIES(/obj/structure/safe)
	after_init(0, then(PROC_REF(take_loose_items)))
	interface("Safe")
	ui_shape(dial = int(), open = bool(), contents = list_of(row(ref = schema_text(), name = schema_text())))
	// the old attackby: put an item in the open safe, or a stethoscope hint while closed
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("open", ui_act("open"), needs(req(PROC_REF(lock_released))), then(PROC_REF(ui_act_open)))
	op("decrement", ui_act("decrement"), then(PROC_REF(ui_act_decrement)))
	op("increment", ui_act("increment"), then(PROC_REF(ui_act_increment)))
	op("retrieve", ui_act("retrieve", arg("ref", schema_text(32))), then(PROC_REF(ui_act_retrieve)))
	extend(TAG_UI, needs(req(PROC_REF(user_is_human), because = MSG(safe/not_human))))
	rolls(nameof(tumbler_1_pos), range_of(0, 72))
	rolls(nameof(tumbler_1_open), range_of(0, 72))
	rolls(nameof(tumbler_2_pos), range_of(0, 72))
	rolls(nameof(tumbler_2_open), range_of(0, 72))

MSG_DEF_SELF(safe/not_human, "You can't work the dial.")
MSG_DEF_SELF(safe/locked, "The lock is engaged!")

/// Only a safe whose tumblers line up opens or closes.
/obj/structure/safe/proc/lock_released(datum/act/op/A) /*returns: path*/
	return (tumbler_1_pos == tumbler_1_open && tumbler_2_pos == tumbler_2_open) ? null : MSG(safe/locked)

/// Only a human works the dial.
/obj/structure/safe/proc/user_is_human(datum/act/op/A) /*returns: path*/
	return (ishuman(A.actor)) ? null : MSG(safe/not_human)

/obj/structure/safe/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))|num) */ = list()
	data["dial"] = dial
	data["open"] = !!open
	var/list/c /*: list(list(text = null|num|text)) */ = list()
	FOR_REAL_CONTENTS(var/obj/item/P, src)
		c += list(list("ref" = handle_of(P), "name" = P.name))
	data["contents"] = c
	return data

/obj/structure/safe/proc/ui_act_open(datum/act/op/A) as num
	set_open(!open)
	return TRUE

/obj/structure/safe/proc/ui_act_decrement(datum/act/op/A) as num
	var/mob/living/carbon/human/human_user = A.actor
	var/canhear = 0
	if(human_user.get_type_in_hands(/obj/item/clothing/accessory/stethoscope))
		canhear = 1
	set_dial(decrement(dial))
	if(dial == tumbler_1_pos + 1 || dial == tumbler_1_pos - 71)
		set_tumbler_1_pos(decrement(tumbler_1_pos))
		if(canhear)
			to_chat(human_user, span_notice("You hear a [pick("clack", "scrape", "clank")] from \the [src]."))
		if(tumbler_1_pos == tumbler_2_pos + 37 || tumbler_1_pos == tumbler_2_pos - 35)
			set_tumbler_2_pos(decrement(tumbler_2_pos))
			if(canhear)
				to_chat(human_user, span_notice("You hear a [pick("click", "chink", "clink")] from \the [src]."))
				play_sfx(src, SFX_MACHINES_CLICK, 0.4)
		check_unlocked(human_user, canhear)
	return TRUE

/obj/structure/safe/proc/ui_act_increment(datum/act/op/A) as num
	var/mob/living/carbon/human/human_user = A.actor
	var/canhear = 0
	if(human_user.get_type_in_hands(/obj/item/clothing/accessory/stethoscope))
		canhear = 1
	set_dial(increment(dial))
	if(dial == tumbler_1_pos - 1 || dial == tumbler_1_pos + 71)
		set_tumbler_1_pos(increment(tumbler_1_pos))
		if(canhear)
			to_chat(human_user, span_notice("You hear a [pick("clack", "scrape", "clank")] from \the [src]."))
		if(tumbler_1_pos == tumbler_2_pos - 37 || tumbler_1_pos == tumbler_2_pos + 35)
			set_tumbler_2_pos(increment(tumbler_2_pos))
			if(canhear)
				to_chat(human_user, span_notice("You hear a [pick("click", "chink", "clink")] from \the [src]."))
				play_sfx(src, SFX_MACHINES_CLICK, 0.4)
		check_unlocked(human_user, canhear)
	return TRUE

/// The window hands back one of the things it listed.
/obj/structure/safe/proc/ui_act_retrieve(datum/act/op/A, ref as text) as num
	var/mob/living/carbon/human/human_user = A.actor
	var/obj/item/P = ui_member(ref, contents_of(src), /obj/item)
	if(open && P && in_range(src, human_user))
		var/was_stored = P.loc == src
		human_user.put_in_hands(P)
		if(was_stored && P.loc != src)
			space = max(0, space - P.w_class)
	return TRUE


/obj/structure/safe/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(open)
		if(I.w_class + space <= maxspace)
			if(!own_bring_in(src, nameof(contents), I, null, user, TRUE, null, FALSE))
				return OP_OK
			space += num_or_null(I.w_class)
			to_chat(user, span_notice("You put [I] in \the [src]."))
			refresh_ui(src)
		else
			to_chat(user, span_notice("[I] won't fit in \the [src]."))
	else
		if(istype(I, /obj/item/clothing/accessory/stethoscope))
			to_chat(user, "Hold [I] in one of your hands while you manipulate the dial.")
	return OP_OK


//FLOOR SAFES
/obj/structure/safe/floor
	name = "floor safe"
	icon_state = "floorsafe"
	density = FALSE
	level = 1	//underfloor
	plane = PLATING_PLANE
	layer = ABOVE_UTILITY

/obj/structure/safe/floor/proc/hide_under_mapped_floor() as null
	var/atom/container_atom = loc
	if(istype(container_atom, /turf))
		var/turf/T = container_atom
		if(!T.is_plating())
			hide(1)

/obj/structure/safe/floor/hides_under_flooring()
	return 1

CAPABILITIES(/obj/structure/safe/floor)
	setup(PROC_REF(hide_under_mapped_floor))
