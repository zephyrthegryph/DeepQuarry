/obj/item/holowarrant
	name = "warrant projector"
	desc = "The practical paperwork replacement for the officer on the go."
	icon = 'icons/obj/device.dmi'
	icon_state = "holowarrant"
	item_state = "flashtool"
	w_class = ITEMSIZE_SMALL
	var/datum/data/record/warrant/active

//look at it
/obj/item/holowarrant/examine(mob/user)
	. = ..()
	if(active())
		. += "It's a holographic warrant for '[active().fields["namewarrant"]]'."
	if(in_range(user, src) || isobserver(user))
		show_content(user) //Opens a browse window, not chatbox related
	else
		. += span_notice("You have to go closer if you want to read it.")

/// The names on the warrants on file.
/obj/item/holowarrant/proc/warrant_names(datum/act/A) as /list /*returns: list(text)*/
	return warrants_on_file()

/proc/warrants_on_file() as /list /*returns: list(text)*/
	READS_FROM() // the records are read when the projector asks
	. = list()
	if(!isnull(read_once(GLOB.data_core.general)))
		for(var/datum/data/record/warrant/W in read_once(GLOB.data_core.warrants))
			. += W.fields["namewarrant"]

/obj/item/holowarrant/proc/warrants_exist(datum/act/op/A) as num
	return length(warrants_on_file()) > 0

/// The held thing carries the Head of Security's access: the authorization is asked.
/obj/item/holowarrant/proc/authorizing_card(datum/act/op/A) as num
	return carries_access(A.held, ACCESS_HOS)

/// Does `thing` carry an ID with `access`?
/proc/carries_access(obj/item/thing, access as num) as num
	READS_FROM() // an ID's access is asked when it is swiped
	var/obj/item/card/id/I = thing?.GetIdCard()
	return I && (access in I.GetAccess())

/// The warrant picked is loaded (none on file: say so).
/obj/item/holowarrant/proc/warrant_chosen(datum/act/op/A) as num
	rel_clear(src, nameof(active))
	var/datum/request/R = A.answer
	if(!R)
		if(!length(warrants_on_file()))
			to_chat(A.actor, span_notice("There are no warrants available"))
		return OP_OK
	for(var/datum/data/record/warrant/W in GLOB.data_core.warrants)
		if(W.fields["namewarrant"] == R.value)
			rel_set(src, nameof(active), W)
	return OP_OK

/// An ID swiped through it: authorized after a yes; without the access it says so; anything else goes on.
/obj/item/holowarrant/proc/authorize_answered(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/card/id/I = A.held?.GetIdCard()
	if(!I)
		return OP_DECLINE
	if(!carries_access(A.held, ACCESS_HOS))
		to_chat(user, span_warning("You don't have the access to do this!"))
		return OP_OK
	var/datum/request/R = A.answer
	if(R?.value && active())
		active().fields["auth"] = "[I.registered_name] - [I.assignment ? I.assignment : "(Unknown)"]"
	act_message(user, src, MSG_SELF(span_notice("You swipe \the [I] through %T%.")), \
		MSG_OTHERS(span_notice("%U% swipes \the [I] through %T%.")))
	return OP_OK

//hit other people with it
/obj/item/holowarrant/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	act_message(user, M, MSG_SELF(span_notice("You show the warrant to %T%.")), \
		MSG_OTHERS(span_notice("%U% holds up a warrant projector and shows the contents to %T%.")))
	M.examinate(src)
	return ITEM_INTERACT_SUCCESS

/obj/item/holowarrant/proc/appearance_active() as num
	return active() ? TRUE : FALSE

/// The look (the draw sweep: from its template).
/obj/item/holowarrant/draw(datum/look/look)
	..()
	look.state("[appearance_active() ? "holowarrant_filled" : "holowarrant"]")

// show_content moved to code/modules/holowarrant_panel.dm (structured TGUI).

/obj/item/storage/box/holowarrants // addition starts
	name = "holowarrant devices"
	desc = "A box of holowarrant displays for security use."

CAPABILITIES(/obj/item/storage/box/holowarrants)
	initial_contents(/obj/item/holowarrant, count = 4)

/// Relation view: active (reads null once it is gone).
/obj/item/holowarrant/proc/active() as /datum/data/record/warrant
	return active
