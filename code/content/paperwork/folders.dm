/obj/item/folder
	name = "folder"
	desc = "A folder."
	icon = 'icons/obj/bureaucracy.dmi' // Continues using new folder sprite, contrary to YW
	icon_state = "folder"
	w_class = ITEMSIZE_SMALL
	pressure_resistance = 2
	/// Card stock: barely slows a fire (containment paths, C2).

// ---- Containment (C1): one pages slot for paperwork. Destroying the folder
// destroys its pages, as before. C2: the pages are inside the cover, and a
// stab goes straight through it. ----

/datum/relation_definition/slot/folder_pages
	holder = /obj/item/folder
	slot_id = CONTAINER_SLOT_PAGES
	name = "pages"
	drop_policy = SLOT_DROP_SPILL // admission.md D10: a destroyed folder drops its pages; a forced delete deletes them
	exposure = SLOT_EXPOSURE_INTERNAL
	damage_transmission = list(0, 0.5, 1, 0, 0, 0, 0.5, 0, 0, 0, 0, 0)

/datum/relation_definition/slot/folder_pages/accepts_requirements()
	return req_tag(TAG_PAPERWORK, because = MSG(folder/only_paper))

MSG_DEF_SELF(folder/only_paper, "only paper, photos and bundles fit")

/// A folder shows its papers once it holds any (the slot publishes its occupancy, so the look redraws by itself).
/obj/item/folder/draw(datum/look/look)
	..()
	look.overlay("folder_paper", when = slot_occupancy(CONTAINER_SLOT_PAGES) > 0)

/obj/item/folder/blue
	desc = "A blue folder."
	icon_state = "folder_blue"

/obj/item/folder/red
	desc = "A red folder."
	icon_state = "folder_red"

/obj/item/folder/yellow
	desc = "A yellow folder."
	icon_state = "folder_yellow"

/obj/item/folder/white
	desc = "A white folder."
	icon_state = "folder_white"

/obj/item/folder/blue_captain
	desc = "A blue folder with " + JOB_SITE_MANAGER + " markings."
	icon_state = "folder_captain"

/obj/item/folder/blue_hop
	desc = "A blue folder with HoP markings."
	icon_state = "folder_hop"

/obj/item/folder/white_cmo
	desc = "A white folder with CMO markings."
	icon_state = "folder_cmo"

/obj/item/folder/white_rd
	desc = "A white folder with RD markings."
	icon_state = "folder_rd"

CAPABILITIES(/obj/item/folder/white_rd)
	setup(PROC_REF(prepare_analysis_memo))

/obj/item/folder/white_rd/proc/prepare_analysis_memo() as null
	//add some memos
	var/obj/item/paper/P = new()
	P.name = "Memo RE: proper analysis procedure"
	P.set_info("<br>We keep test dummies in pens here for a reason")
	move_into(src, null, P)

/obj/item/folder/yellow_ce
	desc = "A yellow folder with CE markings."
	icon_state = "folder_ce"

/obj/item/folder/red_hos
	desc = "A red folder with HoS markings."
	icon_state = "folder_hos"

/// Old attackby: file a paperwork item. Anything else is handled, the click going on.
/obj/item/folder/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(HAS_TAG(W, TAG_PAPERWORK))
		var/why = ledger_refusal(W, src, CONTAINER_SLOT_PAGES, user)
		if(why)
			to_chat(user, span_warning("You can't put \the [W] into \the [src]: [why]."))
			return OP_PASS
		user.drop_item()
		if(move_into(src, CONTAINER_SLOT_PAGES, W, user))
			to_chat(user, span_notice("You put the [W] into \the [src]."))
	return OP_PASS

/// Old attackby with a pen: label the folder.
/obj/item/folder/proc/folder_label(datum/act/op/A) as num
	var/mob/user = A.actor
	var/n_name = sanitizeSafe(A.step_value("k98"), MAX_NAME_LEN)
	if(in_range(user, src) && user.stat == CONSCIOUS)
		name = "folder[(n_name ? text("- '[n_name]'") : null)]"
	return OP_PASS

/obj/item/folder/afterattack(turf/T as turf, mob/user as mob)
	for(var/obj/item/paper/P in turf_contents_of_type(T, /obj/item/paper))
		if(move_into(src, CONTAINER_SLOT_PAGES, P, user))
			to_chat(user, span_notice("You tuck the [P] into \the [src]."))

// TGUI migration. attack_self opens Folder.tsx; the Topic
// remove/rename/read/look/browse actions move to tgui_act. Reading a
// paper/photo chains to that item's TGUI viewer (Paper.tsx / Photo.tsx).
/// Old attack_self.
/obj/item/folder/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)
	tgui_interact(user)
	return OP_OK

CAPABILITIES(/obj/item/folder)
	configure(obj_rules(insulation = 0.1))
	configure(item_worn(slots = SLOT_BELT | SLOT_HOLSTER))
	configure(item_sounds(drop = SFX_ITEMS_DROP_PAPER, pickup = SFX_ITEMS_PICKUP_PAPER))
	op("folder_self", in_hand(), label("Use"), then(PROC_REF(interaction_self)))
	op("folder_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_item)))
	op("folder_label", item(/obj/item/pen), priority(OP_PRIORITY_DEFAULT - 2), label("Use"),
		asks(/datum/prompt/text, fields = list("question" = "What would you like to label the folder?", "title" = "Folder Labelling", "max_len" = MAX_NAME_LEN, "encode" = FALSE, "name_text" = TRUE, "timeout" = 0), step = "k98"),
		then(PROC_REF(folder_label)))
	interface("Folder")
	ui_shape(folder_name = schema_text(), items = list_of(row(ref = int(), name = schema_text(), kind = enum(list("paper", "photo", "bundle")))))
	without("ui_open")
	op("remove", ui_act("remove", arg("ref", schema_text(32))), then(PROC_REF(ui_act_remove)))
	op("rename", ui_act("rename", arg("ref", schema_text(32))), then(PROC_REF(ui_act_rename)))
	op("open", ui_act("open", arg("kind", schema_text(4096)), arg("ref", schema_text(32))), then(PROC_REF(ui_act_open)))

/obj/item/folder/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["folder_name"] = name
	var/list/merged_1 /*: list(text = list(list(text = null|num|text))) */ = ui_data_obj_item_folder(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/folder's window data.
/obj/item/folder/proc/ui_data_obj_item_folder(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = null|num|text)))*/
	var/list/data /*: list(text = list(list(text = null|num|text))) */ = list()
	var/list/items /*: list(list(text = null|num|text)) */ = list()
	FOR_REAL_CONTENTS(var/obj/item/paper/P, src)
		items += list(list("ref" = handle_of(P), "name" = P.name, "kind" = "paper"))
	FOR_REAL_CONTENTS(var/obj/item/photo/Ph, src)
		items += list(list("ref" = handle_of(Ph), "name" = Ph.name, "kind" = "photo"))
	FOR_REAL_CONTENTS(var/obj/item/paper_bundle/Pb, src)
		items += list(list("ref" = handle_of(Pb), "name" = Pb.name, "kind" = "bundle"))
	data["items"] = items
	return data

/obj/item/folder/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat || user.restrained())
		return FALSE
	if(loc != user)
		return FALSE
	return TRUE

/obj/item/folder/proc/ui_act_remove(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return FALSE
	if(slot_remove(O, user.loc, user))
		user.put_in_hands(O)
	return TRUE

/obj/item/folder/proc/ui_act_rename(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return FALSE
	if(istype(O, /obj/item/paper))
		var/obj/item/paper/p = O
		p.paper_verb_rename(user)
	else if(istype(O, /obj/item/photo))
		var/obj/item/photo/ph = O
		ph.photo_verb_rename(user)
	else if(istype(O, /obj/item/paper_bundle))
		var/obj/item/paper_bundle/pb = O
		pb.paper_bundle_verb_rename(user)
	return TRUE

/obj/item/folder/proc/ui_act_open(datum/act/op/A, kind as text, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	var/obj/item/O = ui_token(ref, null, /obj/item)
	if(!O || O.loc != src)
		return FALSE
	switch(kind)
		if("paper")
			var/obj/item/paper/p = O
			p.show_content(user)
		if("photo")
			var/obj/item/photo/ph = O
			ph.show(user)
		if("bundle")
			var/obj/item/paper_bundle/pb = O
			pb.attack_self(user)
	return TRUE
