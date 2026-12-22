/obj/item/clipboard
	name = "clipboard"
	desc = "Used to clip paper to, for an on-the-go writing board."
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "clipboard"
	item_state = "clipboard"
	w_class = ITEMSIZE_SMALL
	var/tmp/obj/item/pen/haspen	//The stored pen.
	var/tmp/obj/item/toppaper	//The topmost piece of paper.

/// The native MouseDrop's actor and arguments, handed over by the engine (drag_onto(), code/engine/lifeforms/input.dm).
/obj/item/clipboard/proc/mousedrop_input(datum/act/input/A) as text
	if(!handle_hand_drop(A.actor, A.over))
		return INPUT_FALLTHROUGH

/obj/item/clipboard/proc/handle_hand_drop(mob/user, obj/over_object) as num
	if(ishuman(user))
		var/mob/M = user
		if(!(istype(over_object, /atom/movable/screen) ))
			return FALSE

		if(!M.restrained() && !M.stat)
			switch(over_object.name)
				if("r_hand")
					M.unEquip(src)
					M.put_in_r_hand(src)
				if("l_hand")
					M.unEquip(src)
					M.put_in_l_hand(src)

			add_fingerprint(user)
	return TRUE

/obj/item/clipboard/draw(datum/look/look)
	..()
	var/obj/item/top = toppaper()
	if(top)
		look.watch(top)
		look.overlay(top.icon_state)
		if(istype(top, /obj/item/paper))
			var/obj/item/paper/sheet = top
			for(var/list/mark /*: list(num|text) */ in sheet.stamp_marks)
				look.overlay(sheet.stamp_image(mark))
	if(haspen())
		look.overlay("clipboard_pen")
	look.overlay("clipboard_over")

/// Old attackby.
/obj/item/clipboard/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held

	if(istype(W, /obj/item/paper) || istype(W, /obj/item/photo))
		if(!own_bring_in(src, nameof(contents), W, null, user, TRUE, null, FALSE))
			return OP_PASS
		if(istype(W, /obj/item/paper))
			rel_set(src, nameof(toppaper), W)
		to_chat(user, span_notice("You clip the [W] onto \the [src]."))

	else if(istype(toppaper(), /obj/item) && istype(W, /obj/item/pen))
		toppaper().attackby(W, user)

	return OP_PASS

/obj/item/clipboard/afterattack(turf/T as turf, mob/user)
	for(var/obj/item/paper/P in turf_contents_of_type(T, /obj/item/paper))
		P.forceMove(src)
		rel_set(src, nameof(toppaper), P)
		to_chat(user, span_notice("You clip the [P] onto \the [src]."))

// TGUI migration. attack_self opens Clipboard.tsx; the
// Topic pen/write/remove/rename/read/look actions move to tgui_act.
// Reading a paper/photo chains to that item's TGUI viewer
// (Paper.tsx / Photo.tsx).

/// Old attack_self.
/obj/item/clipboard/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	tgui_interact(user)
	return TRUE

CAPABILITIES(/obj/item/clipboard)
	configure(movable_motion(throw_range = 10, throw_speed = 3))
	ref_one(nameof(toppaper), /obj/item)
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 0))
	interface("Clipboard", title = "Clipboard")
	ui_shape(has_pen = bool(), items = list_of(row(ref = int(), name = schema_text(), kind = enum(list("paper", "photo")), is_top = bool())))
	without("ui_open")
	op("remove_pen", ui_act("remove_pen"), then(PROC_REF(ui_act_remove_pen)))
	op("add_pen", ui_act("add_pen"), then(PROC_REF(ui_act_add_pen)))
	op("write", ui_act("write", arg("ref", schema_text(32))), then(PROC_REF(ui_act_write)))
	op("remove", ui_act("remove", arg("ref", schema_text(32))), then(PROC_REF(ui_act_remove)))
	op("rename", ui_act("rename", arg("ref", schema_text(32))), then(PROC_REF(ui_act_rename)))
	op("open", ui_act("open", arg("kind", schema_text(4096)), arg("ref", schema_text(32))), then(PROC_REF(ui_act_open)))
	drag_onto(PROC_REF(mousedrop_input))
	op("self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	ref_one(nameof(haspen))

/// /obj/item/clipboard's window data.
/obj/item/clipboard/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(list(text = null|num|text))|num) */ = list()
	data["has_pen"] = !!haspen()
	var/list/items /*: list(list(text = null|num|text)) */ = list()
	// Top paper first so React can render it at the head of the list.
	if(toppaper())
		items += list(list(
			"ref" = handle_of(toppaper()),
			"name" = toppaper().name,
			"kind" = "paper",
			"is_top" = TRUE,
		))
	FOR_REAL_CONTENTS(var/obj/item/paper/P, src)
		if(P == toppaper())
			continue
		items += list(list(
			"ref" = handle_of(P),
			"name" = P.name,
			"kind" = "paper",
			"is_top" = FALSE,
		))
	FOR_REAL_CONTENTS(var/obj/item/photo/Ph, src)
		items += list(list(
			"ref" = handle_of(Ph),
			"name" = Ph.name,
			"kind" = "photo",
			"is_top" = FALSE,
		))
	data["items"] = items
	return data

/obj/item/clipboard/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat || user.restrained() || loc != user)
		return FALSE
	return TRUE

/obj/item/clipboard/proc/ui_act_remove_pen(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(haspen() && haspen().loc == src)
		haspen().forceMove(user.loc)
		user.put_in_hands(haspen())
		rel_clear(src, nameof(/obj/item/clipboard::haspen))
	return TRUE

/obj/item/clipboard/proc/ui_act_add_pen(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(!haspen())
		var/obj/item/pen/W = user.get_active_hand()
		if(istype(W, /obj/item/pen))
			if(!own_bring_in(src, nameof(/obj/item/clipboard::haspen), W, null, user, TRUE, null, FALSE))
				return TRUE
			rel_set(src, nameof(/obj/item/clipboard::haspen), W)
	return TRUE

/obj/item/clipboard/proc/ui_act_write(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return TRUE
	if(O == toppaper() && istype(O, /obj/item/paper))
		var/obj/item/I = user.get_active_hand()
		if(istype(I, /obj/item/pen))
			O.attackby(I, user)
	return TRUE

/obj/item/clipboard/proc/ui_act_remove(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return TRUE
	if(istype(O, /obj/item/paper) || istype(O, /obj/item/photo))
		O.forceMove(user.loc)
		user.put_in_hands(O)
		if(O == toppaper())
			rel_set(src, nameof(/obj/item/clipboard::toppaper), locate_within(src, /obj/item/paper))
	return TRUE

/obj/item/clipboard/proc/ui_act_rename(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return TRUE
	if(istype(O, /obj/item/paper))
		var/obj/item/paper/p = O
		p.paper_verb_rename(user)
	else if(istype(O, /obj/item/photo))
		var/obj/item/photo/ph = O
		ph.photo_verb_rename(user)
	return TRUE

/obj/item/clipboard/proc/ui_act_open(datum/act/op/A, kind as text, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return TRUE
	switch(kind)
		if("paper")
			var/obj/item/paper/p = O
			p.show_content(user)
		if("photo")
			var/obj/item/photo/ph = O
			ph.show(user)
	return TRUE

/// The stored pen. (a relation view: null once that is deleted).
/obj/item/clipboard/proc/haspen() as /obj/item/pen
	return haspen

/// The topmost piece of paper. (a relation view: null once that is deleted).
/obj/item/clipboard/proc/toppaper() as /obj/item
	return toppaper
