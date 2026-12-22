#define MENU_MAIN 1
#define MENU_BODY 2
#define MENU_MIND 3

/obj/machinery/computer/transhuman/resleeving
	name = "resleeving control console"
	icon_keyboard = "med_key"
	icon_screen = "dna"
	req_access = list(ACCESS_HEADS) //Only used for record deletion right now.
	var/list/pods /* Linked grower pods (REL_LIST). */ //: list(/obj/machinery/clonepod)
	var/list/spods /* Linked synthfabs (REL_LIST). */ //: list(/obj/machinery/transhuman/synthprinter)
	var/list/sleevers /* Linked resleeving booths (REL_LIST). */ //: list(/obj/machinery/transhuman/resleever)
	var/list/temp = null //: list(text = text)
	var/menu = MENU_MAIN as num //Which menu screen to display
	var/can_grow_active = FALSE as num
	var/can_sleeve_active = FALSE as num
	var/organic_capable = 1 as num
	var/synthetic_capable = 1 as num
	var/obj/item/disk/transcore/disk // inserted: owned, spilled with the console
	var/tmp/obj/machinery/clonepod/transhuman/selected_pod
	var/tmp/obj/machinery/transhuman/synthprinter/selected_printer
	var/tmp/obj/machinery/transhuman/resleever/selected_sleever

	var/datum/transhuman/body_record/current_br
	var/datum/transhuman/mind_record/current_mr

	// Resleeving database this machine interacts with. Blank for default database
	// Needs a matching /datum/transcore_db with key defined in code
	var/db_key //: text|null

	var/gene_sequencing = FALSE as num // Traitgenes edit - create a dna injector for fixing dna, but don't let it be abusable

// its pods are released.
/obj/machinery/computer/transhuman/resleeving/on_destroy(force as num)
	releasepods()
	..()

/obj/machinery/computer/transhuman/resleeving/proc/updatemodules() as null
	releasepods()
	findpods()

/obj/machinery/computer/transhuman/resleeving/proc/releasepods() as null
	for(var/obj/machinery/clonepod/transhuman/P in pods)
		rel_clear(P, nameof(P.resleeving_console))
		P.name = initial(P.name)
	rel_clear(src, nameof(pods))
	for(var/obj/machinery/transhuman/synthprinter/P in spods)
		rel_clear(P, nameof(P.connected))
		P.name = initial(P.name)
	rel_clear(src, nameof(spods))
	for(var/obj/machinery/transhuman/resleever/P in sleevers)
		rel_clear(P, nameof(P.connected))
		P.name = initial(P.name)
	rel_clear(src, nameof(sleevers))

/obj/machinery/computer/transhuman/resleeving/proc/findpods() as null
	var/num = 1
	var/area/A = get_area(src)
	for(var/obj/machinery/clonepod/transhuman/P in A.get_contents())
		if(!P.resleeving_console)
			rel_add(src, nameof(pods), P)
			P.name = "[initial(P.name)] #[num++]"
	for(var/obj/machinery/transhuman/synthprinter/P in A.get_contents())
		if(!P.connected)
			rel_add(src, nameof(spods), P)
			rel_set(P, nameof(P.connected), src)
			P.name = "[initial(P.name)] #[num++]"
	for(var/obj/machinery/transhuman/resleever/P in A.get_contents())
		if(!P.connected)
			rel_add(src, nameof(sleevers), P)
			rel_set(P, nameof(P.connected), src)
			P.name = "[initial(P.name)] #[num++]"

/// Old attackby.
/obj/machinery/computer/transhuman/resleeving/proc/resleeving_console_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(istype(W, /obj/item/disk/transcore) && !our_db().core_dumped)
		if(!move_into(src, nameof(src.disk), W, user))
			return OP_PASS
		to_chat(user, span_notice("You insert \the [W] into \the [src]."))
	if(istype(W, /obj/item/disk/body_record))
		var/obj/item/disk/body_record/brDisk = W
		if(!brDisk.stored)
			to_chat(user, span_warning("\The [W] does not contain a stored body record."))
			return OP_PASS
		user.unEquip(W)
		W.forceMove(get_turf(src)) // Drop on top of us
		rel_set(src, nameof(current_br), brDisk.stored)
		to_chat(user, span_notice("\The [src] loads the body record from \the [W] before ejecting it."))
		attack_hand(user)
		view_b_rec(handle_of(brDisk.stored))
		return OP_PASS
	return OP_DECLINE

/obj/machinery/computer/transhuman/resleeving/proc/multitool_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	var/obj/item/multitool/multitool = tool
	var/obj/machinery/clonepod/transhuman/pod = multitool.connecting()
	if(!istype(pod) || (pod in pods))
		return OP_OK
	rel_add(src, nameof(pods), pod)
	pod.name = "[initial(pod.name)] #[LAZYLEN(pods)]"
	to_chat(user, span_notice("You connect [pod] to [src]."))
	return OP_OK

/// Old attack_hand.
/obj/machinery/computer/transhuman/resleeving/proc/resleeving_console_interaction_hand(datum/act/op/A) as num
	var/mob/user = A.actor
	add_fingerprint(user)

	if(!operable())
		return TRUE

	updatemodules()
	tgui_interact(user)
	return TRUE

/obj/machinery/computer/transhuman/resleeving/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/simple/cloning),
		get_asset_datum(/datum/asset/simple/cloning/resleeving),
	)

/obj/machinery/computer/transhuman/resleeving/ui_prepare(mob/user, datum/tgui/ui)
	if(!operable())
		return FALSE

	return TRUE

/// /obj/machinery/computer/transhuman/resleeving's window data.
/obj/machinery/computer/transhuman/resleeving/ui_data(datum/act/eval/A)
	var/data[0]
	data["menu"] = menu

	var/list/clonepods /*: list(list(text = null|num|text)) */ = list()
	for(var/obj/machinery/clonepod/transhuman/pod in pods)
		var/status = "idle"
		var/mob/living/occupant = pod.get_occupant()
		if(pod.mess)
			status = "mess"
		else if(occupant && !pod.power_lost())
			status = "cloning"
		clonepods += list(list(
			"pod" = handle_of(pod),
			"name" = sanitize(capitalize(pod.name)),
			"biomass" = pod.get_biomass(),
			"status" = status,
			"progress" = (occupant && occupant.stat != DEAD) ? pod.get_completion() : 0
		))
	data["pods"] = clonepods

	var/list/synthpods /*: list(list(text = null|num|text)) */ = list()
	for(var/obj/machinery/transhuman/synthprinter/spod in spods)
		synthpods += list(list(
			"spod" = handle_of(spod),
			"name" = sanitize(capitalize(spod.name)),
			"busy" = spod.busy ? TRUE : FALSE,
			"steel" = spod.stored_material[MAT_STEEL],
			"glass" = spod.stored_material[MAT_GLASS]
		))
	data["spods"] = synthpods

	var/list/resleevers /*: list(list(text = null|num|text)) */ = list()
	for(var/obj/machinery/transhuman/resleever/resleever in sleevers)
		resleevers += list(list(
			"sleever" = handle_of(resleever),
			"name" = sanitize(capitalize(resleever.name)),
			"occupied" = !!resleever.get_occupant(),
			"occupant" = resleever.get_occupant() ? resleever.get_occupant().real_name : "None"
		))
	data["sleevers"] = resleevers

	data["coredumped"] = our_db().core_dumped ? TRUE : FALSE
	data["emergency"] = disk() ? TRUE : FALSE
	data["temp"] = temp
	data["selected_pod"] = handle_of(selected_pod())
	data["selected_printer"] = handle_of(selected_printer())
	data["selected_sleever"] = handle_of(selected_sleever())

	var/list/bodyrecords_list_ui /*: list(list(text = null|num|text)) */ = list()
	for(var/N in our_db().body_scans)
		var/datum/transhuman/body_record/BR = our_db().body_scans[N]
		bodyrecords_list_ui += list(list(
			"name" = N,
			"recref" = handle_of(BR)
		))
	data["bodyrecords"] = bodyrecords_list_ui

	var/list/mindrecords_list_ui /*: list(list(text = null|num|text)) */ = list()
	for(var/N in our_db().backed_up)
		var/datum/transhuman/mind_record/MR = our_db().backed_up[N]
		mindrecords_list_ui += list(list(
			"name" = N,
			"recref" = handle_of(MR)
		))
	data["mindrecords"] = mindrecords_list_ui

	data["active_b_rec"] = null
	var/datum/transhuman/body_record/active_br = current_br
	if(active_br)
		data["active_b_rec"] = list(
			realname = sanitize(active_br.mydna.name),
			species = active_br.speciesname ? active_br.speciesname : active_br.mydna.dna.species,
			sex = active_br.bodygender,
			mind_compat = active_br.locked ? "Low" : "High",
			synthetic = active_br.synthetic,
			oocnotes = active_br.mind_ref?.identity?.ooc_notes || "None",
			can_grow_active = can_grow_active,
		)

	data["active_m_rec"] = null
	var/datum/transhuman/mind_record/active_mr = current_mr
	if(active_mr)
		data["active_m_rec"] = list(
			realname = sanitize(active_mr.mindname),
			obviously_dead = active_mr.dead_state == MR_DEAD ? "Past-due" : "Current",
			oocnotes = active_mr.mind_ref?.identity?.ooc_notes || "None.",
			can_sleeve_active = can_sleeve_active,
		)

	return data

/obj/machinery/computer/transhuman/resleeving/proc/eject_dump_disk() as null
	if(!disk())
		return
	visible_message(span_warning("\The [src] spits out \the [disk()]."))
	rel_clear(src, nameof(current_br))
	disk().forceMove(get_turf(src))
	rel_take(src, nameof(disk))

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_view_b_rec(datum/act/op/A, ref as num) as num
	view_b_rec(ref)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_clear_b_rec(datum/act/op/A) as num
	rel_clear(src, nameof(src.current_br))
	return OP_OK

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_view_m_rec(datum/act/op/A, ref as num) as num
	view_m_rec(ref)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_clear_m_rec(datum/act/op/A) as num
	rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
	return OP_OK

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_coredump(datum/act/op/A) as num
	if(disk())
		our_db().core_dump(disk())
		after(src, 0.5 SECONDS, PROC_REF(eject_dump_disk))
		. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_ejectdisk(datum/act/op/A) as num
	rel_clear(src, nameof(src.current_br))
	if(disk())
		disk().forceMove(get_turf(src))
		rel_take(src, nameof(disk))
	return OP_OK

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_create(datum/act/op/A) as num
	resleeve_create_body()
	return OP_OK

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_selectpod(datum/act/op/A, ref as num) as num
	var/obj/machinery/clonepod/selected = ui_member(ref, pods, /obj/machinery/clonepod)
	if(!selected && !isnull(ref))
		return FALSE
	if(selected)
		rel_set(src, nameof(selected_pod), selected)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_selectprinter(datum/act/op/A, ref as num) as num
	var/obj/machinery/transhuman/synthprinter/selected = ui_member(ref, spods, /obj/machinery/transhuman/synthprinter)
	if(!selected && !isnull(ref))
		return FALSE
	if(selected)
		rel_set(src, nameof(/obj/machinery/computer/transhuman/resleeving::selected_printer), selected)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_selectsleever(datum/act/op/A, ref as num) as num
	var/obj/machinery/transhuman/resleever/selected = ui_member(ref, sleevers, /obj/machinery/transhuman/resleever)
	if(!selected && !isnull(ref))
		return FALSE
	if(selected)
		rel_set(src, nameof(/obj/machinery/computer/transhuman/resleeving::selected_sleever), selected)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_menu(datum/act/op/A, num_arg as num) as num
	set_menu(num_arg)
	. = TRUE

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_genereset(datum/act/op/A) as num
	resleeve_gene_reset()
	return OP_OK

/obj/machinery/computer/transhuman/resleeving/proc/ui_act_cleartemp(datum/act/op/A) as num
	set_temp(null)
	return OP_OK

/// "create": grow or print the selected body record on the selected pod.
/obj/machinery/computer/transhuman/resleeving/proc/resleeve_create_body() as null
	var/datum/transhuman/body_record/active_br = current_br
	if(!istype(active_br))
		show_temp("Error: Data corruption.", "danger")
		rel_clear(src, nameof(current_br))
		return
	if(active_br.synthetic)
		if(!LAZYLEN(spods))
			show_temp("Error: No SynthFabs detected.", "danger")
			return
		print_synthetic_body(active_br)
	else
		if(!LAZYLEN(pods))
			show_temp("Error: No growpods detected.", "danger")
			return
		grow_organic_body(active_br)

/// Why the selected SynthFab can't print a body, or null when it can.
/obj/machinery/computer/transhuman/resleeving/proc/synthprinter_error(obj/machinery/transhuman/synthprinter/spod) as text
	if(!istype(spod))
		return "Error: No SynthFab selected."
	if(spod.busy)
		return "Error: SynthFab is currently busy."
	if(spod.stored_material[MAT_STEEL] < spod.body_cost)
		return "Error: Not enough [MAT_STEEL] in SynthFab."
	if(spod.stored_material[MAT_GLASS] < spod.body_cost)
		return "Error: Not enough glass in SynthFab."
	if(spod.broken)
		return "Error: SynthFab malfunction."
	return null

/obj/machinery/computer/transhuman/resleeving/proc/print_synthetic_body(datum/transhuman/body_record/active_br) as null
	var/obj/machinery/transhuman/synthprinter/spod = selected_printer()
	var/error = synthprinter_error(spod)
	if(error)
		show_temp(error, "danger")
	else if(spod.print(active_br))
		show_temp("Initiating printing cycle...", "success")
		set_menu(1)
	else
		show_temp("Initiating printing cycle... Error: Post-initialisation failed. Printing cycle aborted.", "danger")
	rel_clear(src, nameof(current_br))

/// Why the selected growpod can't grow a body, or null when it can.
/obj/machinery/computer/transhuman/resleeving/proc/growpod_error(obj/machinery/clonepod/transhuman/pod) as text
	if(!istype(pod))
		return "Error: No clonepod selected."
	if(pod.get_occupant())
		return "Error: Growpod is currently occupied."
	if(pod.get_biomass() < CLONE_BIOMASS)
		return "Error: Not enough biomass."
	if(pod.mess)
		return "Error: Growpod malfunction."
	if(!CONFIG_GET(flag/revival_cloning))
		return "Error: Unable to initiate growing cycle."
	return null

/obj/machinery/computer/transhuman/resleeving/proc/grow_organic_body(datum/transhuman/body_record/active_br) as null
	var/obj/machinery/clonepod/transhuman/pod = selected_pod()
	var/error = growpod_error(pod)
	if(error)
		show_temp(error, "danger")
	else if(pod.growclone(active_br))
		show_temp("Initiating growing cycle...", "success")
	else
		show_temp("Initiating growing cycle... Error: Post-initialisation failed. Growing cycle aborted.", "danger")
	rel_clear(src, nameof(current_br))

/// "sleeve": put the selected mind record into the selected resleever's body (mode 1) or a card (mode 2).
/// Prompts re-run the action with the same params.
/obj/machinery/computer/transhuman/resleeving/proc/act_sleeve(datum/act/op/A, mode as num) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	return sleeve_request_stage(ui, mode)

/obj/machinery/computer/transhuman/resleeving/proc/sleeve_request_stage(datum/tgui/ui, mode as num, atom/selected_body, consent) as num
	. = TRUE
	var/datum/transhuman/mind_record/active_mr = current_mr
	if(!istype(active_mr))
		show_temp("Error: Data corruption.", "danger")
		rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
		return
	if(!LAZYLEN(sleevers))
		show_temp("Error: No sleevers detected.", "danger")
		rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
		return
	var/override
	var/obj/machinery/transhuman/resleever/sleever = selected_sleever()
	if(!istype(sleever))
		show_temp("Error: No resleeving pod selected.", "danger")
		rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
		return

	switch(mode)
		if(1) //Body resleeving
			var/error = sleeve_body_error(sleever, active_mr)
			if(error)
				show_temp(error, "danger")
				rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
				return
			var/list/subtargets /*: list(/mob/living/carbon/human) */ = list()
			for(var/mob/living/carbon/human/H in sleever.get_occupant())
				if(STATE_GET(H, human_misc, resleeve_lock) && active_mr.ckey != STATE_GET(H, human_misc, resleeve_lock))
					continue
				subtargets += H
			if(subtargets.len)
				var/oc_sanity = sleever.get_occupant()
				if(isnull(selected_body))
					open_request(ui, /datum/prompt/choice/resleeving_body, TYPE_PROC_REF(/datum/tgui, resleeving_body_answered), answerer = ui.user, choices = subtargets, question = "Multiple bodies detected. Select target for resleeving of [active_mr.mindname] manually. Sleeving of primary body is unsafe with sub-contents, and is not listed.", captured = list("mode" = mode, "consent" = consent))
					return
				var/_answer_k417 = selected_body
				if(isnull(_answer_k417))
					return
				override = _answer_k417
				if(!override || oc_sanity != sleever.get_occupant() || !(override in sleever.get_occupant()))
					show_temp("Error: Target selection aborted.", "danger")
					rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
					return

		if(2) //Card resleeving
			if(sleever.sleevecards <= 0)
				show_temp("Error: No available cards in resleever.", "danger")
				rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
				return

	//Body to sleeve into, but mind is in another living body.
	if(active_mr.mind_ref.current && active_mr.mind_ref.current.stat < DEAD) //Mind is in a body already that's alive
		if(isnull(consent))
			open_request(ui, /datum/prompt/choice/resleeving_consent, TYPE_PROC_REF(/datum/tgui, resleeving_consent_answered), answerer = active_mr.mind_ref.current, subject = selected_body, choices = list("No", "Yes"), buttons = TRUE, captured = list("mode" = mode))
			return
		var/answer = consent
		if(isnull(answer))
			return
		//They declined to be moved.
		if(answer != "Yes")
			show_temp("Initiating resleeving... Error: Post-initialisation failed. Resleeving cycle aborted.", "danger")
			rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))
			return

	//They were dead, or otherwise available.
	sleever.putmind(active_mr, mode, override, db_key = db_key)
	show_temp("Initiating resleeving...")
	rel_clear(src, nameof(/obj/machinery/computer/transhuman/resleeving::current_mr))

/datum/tgui/proc/resleeving_body_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/obj/machinery/computer/transhuman/resleeving/console = src_object()
	if(console.sleeve_request_stage(src, A.answer.captured["mode"], A.answer.value, A.answer.captured["consent"]))
		SStgui.update_uis(console)

/datum/tgui/proc/resleeving_consent_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/obj/machinery/computer/transhuman/resleeving/console = src_object()
	if(console.sleeve_request_stage(src, A.answer.captured["mode"], A.answer.subject, A.answer.value))
		SStgui.update_uis(console)

/datum/prompt/choice/resleeving_body
	title = "Resleeving Target"
	timeout = 0
	recheck_on_open = TRUE

/datum/prompt/choice/resleeving_body/normalize(given as text)
	return isatom(given) ? given : null

/datum/prompt/choice/resleeving_body/refusal(given as text)
	return null

/datum/prompt/choice/resleeving_body/recheck_extra()
	var/datum/tgui/original_ui = owner
	if(!istype(original_ui) || QDELETED(original_ui) || QDELETED(answerer))
		return "gone"
	var/obj/machinery/computer/transhuman/resleeving/console = original_ui.src_object()
	if(!istype(console) || QDELETED(console))
		return "gone"
	if(original_ui.status != STATUS_INTERACTIVE)
		return "the original window is not interactive"
	return null

/datum/prompt/choice/resleeving_consent
	parent_type = /datum/prompt/choice/resleeving_body
	question = "Someone is attempting to restore a backup of your mind. Do you want to abandon this body, and move there? You MAY suffer memory loss! (Same rules as CMD apply)"
	title = "Resleeving"

/datum/prompt/choice/resleeving_consent/normalize(given as text)
	return istext(given) ? given : null

/// Why `active_mr` can't be sleeved into the resleever's occupant, or null when it can.
/obj/machinery/computer/transhuman/resleeving/proc/sleeve_body_error(obj/machinery/transhuman/resleever/sleever, datum/transhuman/mind_record/active_mr) as text
	var/mob/living/carbon/human/occupant = sleever.get_occupant()
	if(!occupant)
		return "Error: Resleeving pod is not occupied."
	if(STATE_GET(occupant, human_misc, resleeve_lock) && active_mr.ckey != STATE_GET(occupant, human_misc, resleeve_lock)) //OOC body lock thing.
		return "Error: Mind incompatible with body."
	if(STATE_GET(occupant, human_misc, changeling_locked) && !is_changeling(active_mr.mind_ref))
		return "Error: Mind incompatible with body"
	return null

/// "genereset": synthesize a DNA injector that resets structural enzymes to the selected body record.
/obj/machinery/computer/transhuman/resleeving/proc/resleeve_gene_reset() as null
	var/datum/transhuman/body_record/active_br = current_br
	if(gene_sequencing)
		show_temp("Sequencing Record... Please wait.")
		tgui_modal_clear(src)
	else if(istype(active_br))
		show_temp("Sequencing Record...")
		tgui_modal_clear(src)
		gene_sequencing = TRUE
		// Make the injector here, so no desync
		var/obj/item/dnainjector/I = new(src)
		I.name += " ([active_br.mydna.name] - Resequencer)"
		I.desc = "Resequences structural enzymes to match the body record this was created from."
		rel_set(I, nameof(I.buf), active_br.mydna.copy())
		I.buf.set_types(DNA2_BUF_SE)
		I.has_radiation = FALSE // SAFE!
		atom_say("Beginning injector synthesis.")
		after(src, 10 SECONDS, PROC_REF(dispense_injector), with = list(I), keeps_dead = TRUE)
	rel_clear(src, nameof(current_br))

/obj/machinery/computer/transhuman/resleeving/proc/dispense_injector(obj/item/dnainjector/I) as null
	if(!I)
		gene_sequencing = FALSE
		show_temp("Injector synthesis cancelled...")
		return
	I.forceMove(loc)
	gene_sequencing = FALSE
	show_temp("Injector dispensed...")
	visible_message(span_notice("\The [src] ejects \the [I]."))
	play_sfx(src, SFX_MACHINES_DING)

// In here because only relevant to computer
/obj/item/cmo_disk_holder
	name = "cmo emergency packet"
	desc = "A small paper packet with printing on one side. \"Tear open in case of Code Delta or Emergency Evacuation ONLY. Use in any other case is UNLAWFUL.\""
	icon = 'icons/vore/custom_items_vr.dmi'
	icon_state = "cmoemergency"
	item_state = "card-id"

CAPABILITIES(/obj/item/cmo_disk_holder)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/resleeving)))
	op("cmo_disk_holder_interaction_tear", in_hand(), label("Tear open"), then(PROC_REF(cmo_disk_holder_interaction_tear)))

/// Old attack_self.
/obj/item/cmo_disk_holder/proc/cmo_disk_holder_interaction_tear(datum/act/op/A) as null
	var/mob/user = A.actor
	play_sfx(src, SFX_ITEMS_POSTER_RIPPED, 0.5, vary = FALSE)
	to_chat(user, span_warning("You tear open \the [name]."))
	user.unEquip(src)
	var/obj/item/disk/transcore/newdisk = new(get_turf(src))
	user.put_in_any_hand_if_possible(newdisk)
	consume(src, user)

/obj/item/disk/transcore
	name = "TransCore Dump Disk"
	desc = "It has a small label. \n\
	\"1.INSERT DISK INTO RESLEEVING CONSOLE\n\
	2. BEGIN CORE DUMP PROCEDURE\n\
	3. ENSURE DISK SAFETY WHEN EJECTED\""
	icon = 'icons/obj/cloning.dmi'
	icon_state = "harddisk"
	item_state = "card-id"
	w_class = ITEMSIZE_SMALL
	var/list/datum/transhuman/mind_record/stored = list() // ALLOW(instance_list): d: the disk's stored records

CAPABILITIES(/obj/item/disk/transcore)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/resleeving)))
	owns_many(nameof(stored), /datum/transhuman/mind_record) // keyed by mind name; a core dump moves the database's records here

/**
 * Sets a temporary message to display to the user
 *
 * Arguments:
 * * text - Text to display, null/empty to clear the message from the UI
 * * style - The style of the message: (color name), info, success, warning, danger
 */
/obj/machinery/computer/transhuman/resleeving/proc/show_temp(text = "" as text, style = "info" as text, update_now = FALSE as num) as null
	set_temp(list(text = text, style = style))
	if(update_now)
		SStgui.update_uis(src)

/// The body record a handle names: one the window lists (the database's scans) or the one the console already has loaded (from a disk).
/obj/machinery/computer/transhuman/resleeving/proc/body_record_of(ref as num|text) as /datum
	var/list/listed /*: list(/datum/transhuman/body_record) */ = list()
	for(var/N in our_db().body_scans)
		listed += our_db().body_scans[N]
	if(current_br)
		listed += current_br
	return ui_member(ref, listed, /datum/transhuman/body_record)

/// The mind record a handle names: one the window lists (the database's backups).
/obj/machinery/computer/transhuman/resleeving/proc/mind_record_of(ref as num) as /datum
	var/list/listed /*: list(/datum/transhuman/mind_record) */ = list()
	for(var/N in our_db().backed_up)
		listed += our_db().backed_up[N]
	return ui_member(ref, listed, /datum/transhuman/mind_record)

/obj/machinery/computer/transhuman/resleeving/proc/view_b_rec(ref as num|text) as null
	if(isnull(ref))
		return

	var/datum/transhuman/body_record/active_br = body_record_of(ref)
	if(istype(active_br))
		if(isnull(active_br.mydna))
			if(!QDELETED(active_br))
				spent(active_br)
				rel_clear(src, nameof(current_br))
			show_temp("Error: Record corrupt.", "danger")
		else
			set_can_grow_active(TRUE)
			if(!synthetic_capable && active_br.synthetic) //Disqualified due to being synthetic in an organic only.
				set_can_grow_active(FALSE)
				show_temp("Error: Cannot grow [active_br.mydna.name] due to lack of synthfabs.", "danger")
			else if(!organic_capable && !active_br.synthetic) //Disqualified for the opposite.
				set_can_grow_active(FALSE)
				show_temp("Error: Cannot grow [active_br.mydna.name] due to lack of cloners.", "danger")
			else if(!synthetic_capable && !organic_capable) //What have you done??
				set_can_grow_active(FALSE)
				show_temp("Error: Cannot grow [active_br.mydna.name] due to lack of synthfabs and cloners.", "danger")
			else if(active_br.toocomplex)
				set_can_grow_active(FALSE)
				show_temp("Error: Cannot grow [active_br.mydna.name] due to species complexity.", "danger")
			// load it!
			rel_set(src, nameof(current_br), active_br)
	else
		show_temp("Error: Record missing.", "danger")

/obj/machinery/computer/transhuman/resleeving/proc/view_m_rec(ref as num) as null
	if(isnull(ref))
		return

	var/datum/transhuman/mind_record/active_mr = mind_record_of(ref)
	if(istype(active_mr))
		if(isnull(active_mr.ckey))
			if(!QDELETED(active_mr))
				spent(active_mr)
				rel_clear(src, nameof(current_mr))
			show_temp("Error: Record corrupt.", "danger")
		else
			set_can_sleeve_active(TRUE)
			if(!LAZYLEN(sleevers))
				set_can_sleeve_active(FALSE)
				show_temp("Error: Cannot sleeve due to no sleevers.", "danger")
			if(!selected_sleever())
				set_can_sleeve_active(FALSE)
				show_temp("Error: Cannot sleeve due to no selected sleever.", "danger")
			if(selected_sleever() && !selected_sleever().get_occupant())
				set_can_sleeve_active(FALSE)
				show_temp("Error: Cannot sleeve due to lack of sleever occupant.", "danger")
			// load it!
			rel_set(src, nameof(current_mr), active_mr)
	else
		show_temp("Error: Record missing.", "danger")

#undef MENU_MAIN
#undef MENU_BODY
#undef MENU_MIND

/// LC-refs: the transcore database this uses, looked up by db_key (the databases are a registry).
/obj/machinery/computer/transhuman/resleeving/proc/our_db() as /datum/transcore_db
	return SStranscore.db_by_key(db_key)

/// The inserted emergency disk (owned).
/obj/machinery/computer/transhuman/resleeving/proc/disk() as /obj/item/disk/transcore
	return disk

/// The selected_pod (a relation view: null once it is deleted).
/obj/machinery/computer/transhuman/resleeving/proc/selected_pod() as /obj/machinery/clonepod/transhuman
	return selected_pod

/// The selected_printer (a relation view: null once it is deleted).
/obj/machinery/computer/transhuman/resleeving/proc/selected_printer() as /obj/machinery/transhuman/synthprinter
	return selected_printer

/// The selected_sleever (a relation view: null once it is deleted).
/obj/machinery/computer/transhuman/resleeving/proc/selected_sleever() as /obj/machinery/transhuman/resleever
	return selected_sleever

// Linked machines are independent: one-sided relation lists, each machine's `connected` a plain
// back relation. Either end dying drops the link.
CAPABILITIES(/obj/machinery/computer/transhuman/resleeving)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/resleeving)))
	configure(atom_rules(bubble_icon = "medical"))
	setup(PROC_REF(updatemodules))
	configure(light_glow(color = "#315ab4"))
	op("resleeving_console_interaction_item", item(/obj/item), then(PROC_REF(resleeving_console_interaction_item)))
	op("resleeving_console_interaction_hand", hand(), ungated(), then(PROC_REF(resleeving_console_interaction_hand)))
	op("clear_b_rec", ui_act(), then(PROC_REF(ui_act_clear_b_rec)))
	op("clear_m_rec", ui_act(), then(PROC_REF(ui_act_clear_m_rec)))
	op("ejectdisk", ui_act(), then(PROC_REF(ui_act_ejectdisk)))
	op("create", ui_act(), then(PROC_REF(ui_act_create)))
	op("genereset", ui_act(), then(PROC_REF(ui_act_genereset)))
	op("cleartemp", ui_act(), then(PROC_REF(ui_act_cleartemp)))
	ref_many(nameof(pods))
	// Each synthfab and booth names this console back (D3).
	links(/obj/machinery/computer/transhuman/resleeving::spods, /obj/machinery/transhuman/synthprinter::connected, a_many = TRUE)
	links(/obj/machinery/computer/transhuman/resleeving::sleevers, /obj/machinery/transhuman/resleever::connected, a_many = TRUE)
	owns_one(nameof(disk), on_destroy = ON_DESTROY_SPILL)
	interface("ResleevingConsole", title = "Resleeving Console")
	ui_shape(menu = int(1, 3), pods = list_of(row(pod = num(), name = schema_text(), biomass = num(), status = schema_text(), progress = num())), spods = list_of(row(spod = num(), name = schema_text(), busy = bool(), steel = num(), glass = num())), sleevers = list_of(row(sleever = num(), name = schema_text(), occupied = bool(), occupant = schema_text())), coredumped = bool(), emergency = bool(), temp = nullable(row(text = schema_text(), style = schema_text())), selected_pod = nullable(num()), selected_printer = nullable(num()), selected_sleever = nullable(num()), bodyrecords = list_of(row(name = schema_text(), recref = num())), mindrecords = list_of(row(name = schema_text(), recref = num())), active_b_rec = nullable(row(realname = schema_text(), species = schema_text(), sex = schema_text(), mind_compat = schema_text(), synthetic = bool(), oocnotes = schema_text(), can_grow_active = bool())), active_m_rec = nullable(row(realname = schema_text(), obviously_dead = schema_text(), oocnotes = schema_text(), can_sleeve_active = bool())))
	without("ui_open")
	op("view_b_rec", ui_act("view_b_rec", arg("ref", num())), then(PROC_REF(ui_act_view_b_rec)))
	op("view_m_rec", ui_act("view_m_rec", arg("ref", num())), then(PROC_REF(ui_act_view_m_rec)))
	op("coredump", ui_act("coredump"), then(PROC_REF(ui_act_coredump)))
	op("selectpod", ui_act("selectpod", arg("ref", num())), then(PROC_REF(ui_act_selectpod)))
	op("selectprinter", ui_act("selectprinter", arg("ref", num())), then(PROC_REF(ui_act_selectprinter)))
	op("selectsleever", ui_act("selectsleever", arg("ref", num())), then(PROC_REF(ui_act_selectsleever)))
	op("menu", ui_act("menu", arg("num", num(1, 3))), then(PROC_REF(ui_act_menu)))
	op("sleeve", ui_act("sleeve", arg("mode", num())), then(PROC_REF(act_sleeve)))
	op("use_multitool", tool(TOOL_MULTITOOL), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(multitool_used)))
	ref_one(nameof(current_br))
	ref_one(nameof(current_mr))
	ref_one(nameof(selected_pod))
	ref_one(nameof(selected_printer))
	ref_one(nameof(selected_sleever))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/resleeving_control)))
