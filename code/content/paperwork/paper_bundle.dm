/obj/item/paper_bundle
	name = "paper bundle"
	gender = NEUTER
	icon = 'icons/obj/bureaucracy.dmi'
	icon_state = "paper"
	item_state = "paper"
	w_class = ITEMSIZE_SMALL
	plane = MOB_PLANE
	layer = MOB_LAYER
	pressure_resistance = 1
	var/page = 1 as num    // current page
	// ALLOW(instance_list): d: a bundle holds pages
	var/list/pages = list() /* Ordered list of pages as they are to be displayed. Can be different order than src.contents. */ //: list(/obj/item)


/// Old attackby.
/obj/item/paper_bundle/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held

	if (istype(W, /obj/item/paper/carbon))
		var/obj/item/paper/carbon/C = W
		if (!C.iscopy && !C.copied)
			to_chat(user, span_notice("Take off the carbon copy first."))
			add_fingerprint(user)
			return OP_PASS
	// adding sheets
	if(istype(W, /obj/item/paper) || istype(W, /obj/item/photo))
		insert_sheet_at(user, length(pages)+1, W)

	// burning
	else if(istype(W, /obj/item/flame))
		burnpaper(W, user)

	// merging bundles
	else if(istype(W, /obj/item/paper_bundle))
		user.drop_from_inventory(W)
		for(var/obj/O in W)
			O.forceMove(src)
			O.add_fingerprint(user)
			rel_add(src, nameof(pages), O)

		to_chat(user, span_notice("You add \the [W.name] to [(src.name == "paper bundle") ? "the paper bundle" : src.name]."))
		consume(W, user)
	else
		if(istype(W, /obj/item/tape_roll))
			return OP_PASS
		if(istype(W, /obj/item/pen))
			// legacy close (TGUI handles paper_bundle now)
			SStgui.close_uis(src)
		var/obj/P = pages[page]
		P.attackby(W, user)

	attack_self(user) //Update the browsed page.
	add_fingerprint(user)
	return OP_PASS

/obj/item/paper_bundle/proc/insert_sheet_at(mob/user, index as num, obj/item/sheet) as null
	if(!own_bring_in(src, nameof(pages), sheet, null, user, TRUE, null, FALSE))
		return
	if(istype(sheet, /obj/item/paper))
		to_chat(user, span_notice("You add [(sheet.name == "paper") ? "the paper" : sheet.name] to [(src.name == "paper bundle") ? "the paper bundle" : src.name]."))
	else if(istype(sheet, /obj/item/photo))
		to_chat(user, span_notice("You add [(sheet.name == "photo") ? "the photo" : sheet.name] to [(src.name == "paper bundle") ? "the paper bundle" : src.name]."))


	// pages is an ordered relation list: rebuild it in the new order through the accessors.
	var/list/ordered /*: list(/obj/item) */ = pages ? pages.Copy() : list()
	ordered.Insert(clamp(index, 1, length(ordered) + 1), sheet)
	rel_clear(src, nameof(pages))
	for(var/obj/item/ordered_sheet as anything in ordered)
		rel_add(src, nameof(pages), ordered_sheet)

	if(index <= page)
		set_page(page + 1)

/obj/item/paper_bundle/proc/burnpaper(obj/item/flame/P, mob/user) as null
	var/class = "warning"

	if(P.lit && !user.restrained())
		if(istype(P, /obj/item/flame/lighter/zippo))
			class = "rose>"
		act_message(user, src, MSG_SELF("<span class='[class]'>You hold %I% up to %T%, burning it slowly.</span>"), \
			MSG_OTHERS("<span class='[class]'>%U% holds %I% up to %T%, it looks like %THEYRE% trying to burn it!</span>"), \
			item = P)

		after(src, 2 SECONDS, PROC_REF(burn_through), with = list(user, P, class))

/obj/item/paper_bundle/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		show_content(user)
	else
		. += span_notice("It is too far away.")

// TGUI migration. attack_self opens PaperBundle.tsx;
// Topic page-flip and remove move to tgui_act. Photo image embedding via
// browse_rsc is not yet wired through TGUI assets; photo pages show name
// + scribble only.
/obj/item/paper_bundle/proc/show_content(mob/user) as null
	tgui_interact(user)

/// Old attack_self.
/obj/item/paper_bundle/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	tgui_interact(user)
	return OP_OK

/// The Rename bundle menu entry.
/obj/item/paper_bundle/proc/bundle_rename_op(datum/act/op/A) as num
	paper_bundle_verb_rename(A.actor)
	return OP_OK

/// The Loose bundle menu entry.
/obj/item/paper_bundle/proc/bundle_loosen_op(datum/act/op/A) as num
	paper_bundle_verb_loosen(A.actor)
	return OP_OK

CAPABILITIES(/obj/item/paper_bundle)
	configure(movable_motion(throw_range = 2, throw_speed = 1))
	ref_many(nameof(pages), /obj/item)
	configure(item_thrown(force = 0))
	configure(item_combat(attack_verbs = list("bapped")))
	configure(item_sounds(drop = SFX_ITEMS_DROP_PAPER, pickup = SFX_ITEMS_PICKUP_PAPER))
	op("bundle_self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("bundle_item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	op("bundle_rename", menu(button = "Rename bundle"), label("Rename bundle"), needs(carried()), then(PROC_REF(bundle_rename_op)))
	op("bundle_loosen", menu(button = "Loose bundle"), label("Loose bundle"), needs(carried()), then(PROC_REF(bundle_loosen_op)))
	interface("PaperBundle")
	ui_shape(page = int(), total_pages = int(), scribble = schema_text(), page_name = schema_text(), page_kind = enum(list("paper", "photo")), page_info = schema_text())
	without("ui_open")
	op("next_page", ui_act("next_page"), needs(req(PROC_REF(hold_refusal))), then(PROC_REF(ui_act_next_page)))
	op("prev_page", ui_act("prev_page"), needs(req(PROC_REF(hold_refusal))), then(PROC_REF(ui_act_prev_page)))
	op("remove", ui_act("remove"), needs(req(PROC_REF(hold_refusal))), then(PROC_REF(ui_act_remove)))

/obj/item/paper_bundle/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["page"] = page
	var/list/merged_1 /*: list(text = num|text) */ = ui_data_obj_item_paper_bundle(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/paper_bundle's window data.
/obj/item/paper_bundle/proc/ui_data_obj_item_paper_bundle(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = num|text)*/
	var/list/data /*: list(text = num|text) */ = list()
	data["total_pages"] = length(pages)
	data["scribble"] = ""
	if(length(pages))
		var/obj/item/W = pages[page]
		data["page_name"] = W.name
		if(istype(W, /obj/item/paper))
			var/obj/item/paper/P = W
			data["page_kind"] = "paper"
			var/info = user ? user.written_text_view(P.info) : stars(P.info)
			data["page_info"] = "[info][P.stamps]"
		else if(istype(W, /obj/item/photo))
			var/obj/item/photo/P = W
			data["page_kind"] = "photo"
			data["page_info"] = ""
			data["scribble"] = P.scribble || ""
		else
			data["page_kind"] = "paper"
			data["page_info"] = ""
	else
		data["page_name"] = name
		data["page_kind"] = "paper"
		data["page_info"] = ""
	return data

/// Why the bundle can't be worked from its window, or null: it must be held (or in a folder that is).
/obj/item/paper_bundle/proc/hold_refusal(datum/act/op/A) as /datum/msg/instance
	var/mob/user = A.actor
	if((src?.loc == user) || (istype(src.loc, /obj/item/folder) && (src.loc.loc == user)))
		return null
	return msg_reason("You need to hold it in hands!")

/obj/item/paper_bundle/proc/ui_act_next_page(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	var/obj/item/in_hand = user.get_active_hand()
	if(in_hand && (istype(in_hand, /obj/item/paper) || istype(in_hand, /obj/item/photo)))
		insert_sheet_at(user, page + 1, in_hand)
	else if(page != length(pages))
		set_page(page + 1)
		play_sfx(src, SFX_PAGETURN)
	return TRUE

/obj/item/paper_bundle/proc/ui_act_prev_page(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	var/obj/item/in_hand = user.get_active_hand()
	if(in_hand && (istype(in_hand, /obj/item/paper) || istype(in_hand, /obj/item/photo)))
		insert_sheet_at(user, page, in_hand)
	else if(page > 1)
		set_page(page - 1)
		play_sfx(src, SFX_PAGETURN)
	return TRUE

/obj/item/paper_bundle/proc/ui_act_remove(datum/act/op/A) as num
	var/mob/user = A.actor
	user.set_machine(src)
	if(!length(pages))
		return TRUE
	var/obj/item/W = pages[page]
	user.put_in_hands(W)
	rel_remove(src, nameof(pages), pages[page])
	if(length(pages) <= 1)
		var/obj/item/paper/P = pages[1]
		user.drop_from_inventory(src)
		user.put_in_hands(P)
		spent(src)
		return TRUE
	if(page > length(pages))
		set_page(length(pages))
	return TRUE

/// Old Rename bundle verb.
/obj/item/paper_bundle/proc/paper_bundle_verb_rename(mob/user, obj/item/held) as null
	return paper_bundle_label_stage(user, held)

/obj/item/paper_bundle/proc/paper_bundle_label_stage(mob/user, obj/item/held, paper_answer, paper_answer_ready = FALSE as num) as null
	if(!paper_answer_ready)
		open_request(src, /datum/prompt/text/paper_rename_review, PROC_REF(paper_bundle_label_answered), answerer = user, paper_operator = user, paper_held = held, question = "What would you like to label the bundle?", title = "Bundle Labelling", max_len = MAX_NAME_LEN, encode = FALSE, name_text = TRUE)
		return
	var/_answer_k189 = paper_answer
	if(isnull(_answer_k189))
		return
	var/n_name = sanitizeSafe(_answer_k189, MAX_NAME_LEN)
	if((loc == user || loc.loc && loc.loc == user) && user.stat == CONSCIOUS)
		name = "[(n_name ? text("[n_name]") : "paper")]"
	add_fingerprint(user)
	return


/// Old Loose bundle verb.
/obj/item/paper_bundle/proc/paper_bundle_verb_loosen(mob/user, obj/item/held) as null
	to_chat(user, span_notice("You loosen the bundle."))
	for(var/obj/O in contents_of(src))
		O.forceMove(user.loc)
		O.set_layer(initial(O.layer))
		O.add_fingerprint(user)
	consume(src, user)
	return


/// The top sheet and its stamps, the other sheets stacked beneath it, an attached photo and the clip.
/obj/item/paper_bundle/draw(datum/look/look)
	..()
	if(!length(pages))
		return
	var/obj/item/paper/top = pages[1]
	look.watch(top)
	look.state(top.icon_state)
	for(var/list/mark /*: list(num|text) */ in top.stamp_marks)
		look.overlay(top.stamp_image(mark))
	var/i = 0
	var/photo = FALSE
	var/offset_x = 0
	var/offset_y = 0
	for(var/obj/O in pages)
		look.watch(O)
		if(istype(O, /obj/item/paper))
			look.underlay(look_overlay_image('icons/obj/bureaucracy.dmi', O.icon_state, pixel_x = -min(1*i, 2), pixel_y = -min(1*i, 2)))
			offset_x = min(0.5*i, 1)
			offset_y = min(1*i, 2)
			i++
		else if(istype(O, /obj/item/photo))
			var/obj/item/photo/Ph = O
			photo = TRUE
			look.overlay(Ph.tiny)
	look.offset(offset_x, offset_y)
	look.identity(desc = "[i > 1 ? "[i] papers clipped to each other." : "A single sheet of paper."][photo ? "\nThere is a photo attached to it." : ""]")
	look.overlay(look_overlay_image('icons/obj/bureaucracy.dmi', "clip"))

/obj/item/paper_bundle/proc/burn_through(mob/user, obj/item/flame/P, class) as null
	if(user && P && exterior_dist(src, user) < 2 && user.get_active_hand() == P && P.lit)
		act_message(user, src, MSG_SELF("<span class='[class]'>You burn right through %T%, turning it to ash. It flutters through the air before settling on the floor in a heap.</span>"), \
			MSG_OTHERS("<span class='[class]'>%U% burns right through %T%, turning it to ash. It flutters through the air before settling on the floor in a heap.</span>"))

		if(user.get_inactive_hand() == src)
			user.drop_from_inventory(src)

		replace_with(src, /obj/effect/decal/cleanable/ash)

	else
		to_chat(user, span_red("You must hold \the [P] steady to burn \the [src]."))

/obj/item/paper_bundle/proc/paper_bundle_label_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	. = paper_bundle_label_apply(A)
	SStgui.update_uis(src)

/obj/item/paper_bundle/proc/paper_bundle_label_apply(datum/act/request/A) as null
	var/datum/prompt/text/paper_rename_review/ask = A.answer
	return paper_bundle_label_stage(ask.paper_operator, ask.paper_held, ask.value, TRUE)
