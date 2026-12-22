//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:31

/obj/machinery/computer/card
	name = "\improper ID card modification console"
	desc = "Terminal for programming employee ID cards to access parts of the station."
	icon_keyboard = "id_key"
	icon_screen = "id"
	req_access = list(ACCESS_CHANGE_IDS)
	var/obj/item/card/id/scan = null
	var/obj/item/card/id/modify = null
	mode = 0.0
	var/printing = FALSE as num

/obj/machinery/computer/card/proc/is_centcom() as num
	return 0

/obj/machinery/computer/card/proc/is_authenticated() as num
	return scan ? check_access(scan) : 0

/obj/machinery/computer/card/proc/format_jobs(list/jobs) as /list /*returns: list(list(text = text))*/
	var/list/formatted = list()
	for(var/job in jobs)
		formatted.Add(list(list(
			"display_name" = replacetext(job, " ", "&nbsp;"),
			"job" = job)))

	return formatted

MSG_DEF_SELF(card_console/cannot_assign, "The console refuses: it needs an authenticated operator and a card to change.")
MSG_DEF_SELF(card_console/empty, "There is nothing to remove from the console.")
MSG_DEF(card_console/ejected, "You remove the card from %T%.", "")
MSG_DEF_SELF(card_console/no_log, "No log exists for that job.")
MSG_DEF_SELF(card_console/bad_name, "The console buzzes rudely: that is no name.")
MSG_DEF_SELF(card_console/slots_full, "Both card slots are full.")


// The ID card modification console (doc/rewrite/final_api.html, sections 9, 13): an ID card used on it goes in (one with the change-IDs access
// is scanned as the operator's, any other is loaded to be changed) and opens the window; "Eject ID Card" gives back the operator's card, then
// the subject's. Every change to the loaded card needs an authenticated operator and a card (assign_possible()), and the card's name follows
// its owner and assignment after every button.
CAPABILITIES(/obj/machinery/computer/card)
	configure(light_glow(color = "#0099ff"))
	interface("IdentificationComputer")
	ui_shape(manifest = list_of(row(cat = schema_text(), elems = list_of(row(name = schema_text(), rank = schema_text(), active = schema_text())))), printing = bool(), have_id_slot = bool(), have_printer = bool(), station_name = schema_text(), mode = int(), target_name = schema_text(), target_owner = schema_text(), scan_name = schema_text(), authenticated = bool(), has_modify = bool(), account_number = nullable(int()), centcom_access = bool(), all_centcom_access = list_of(row(desc = schema_text(), ref = int(), allowed = bool())), regions = list_of(row(name = schema_text(), accesses = list_of(row(desc = schema_text(), ref = int(), allowed = bool())))), id_rank = schema_text(), departments = list_of(row(department_name = schema_text(), jobs = list_of(row(display_name = schema_text(), job = schema_text())))))
	op("insert_id", item(/obj/item/card/id), needs(req(PROC_REF(has_free_slot))), then(PROC_REF(card_inserted)), opens_ui())
	op("eject", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), label("Eject ID Card"), needs(req(PROC_REF(has_a_card))), says(MSG(card_console/ejected)), then(PROC_REF(eject_first_card)))
	extend(TAG_UI, then(PROC_REF(refresh_card_name)))
	op("modify", ui_act("modify"), then(PROC_REF(ui_act_modify)))
	op("scan", ui_act("scan"), then(PROC_REF(ui_act_scan)))
	op("access", ui_act("access", arg("access_target", num()), arg("allowed", num())), needs(req(PROC_REF(assign_possible))), then(PROC_REF(ui_act_access)))
	op("assign", ui_act("assign", arg("assign_target", schema_text(4096))), needs(req(PROC_REF(assign_possible)), req(PROC_REF(job_known))), then(PROC_REF(ui_act_assign)))
	op("assign_custom", ui_act("assign_custom"), needs(req(PROC_REF(assign_possible))), asks(/datum/prompt/text, fields = list("title" = "Assignment", "question" = "Enter a custom job assignment.", "default" = "", "max_len" = 45)), then(PROC_REF(ui_act_assign_custom)))
	op("reg", ui_act("reg", arg("reg", schema_text(4096))), needs(req(PROC_REF(assign_possible)), req(PROC_REF(name_valid))), then(PROC_REF(ui_act_reg)))
	op("account", ui_act("account", arg("account", num())), needs(req(PROC_REF(assign_possible))), then(PROC_REF(ui_act_account)))
	op("mode", ui_act("mode", arg("mode_target", num())), then(PROC_REF(ui_act_mode)))
	op("print", ui_act("print"), when(not(nameof(printing))), then(PROC_REF(ui_act_print)))
	op("terminate", ui_act("terminate"), needs(req(PROC_REF(assign_possible))), then(PROC_REF(ui_act_terminate)))
	owns_one(nameof(scan), on_destroy = ON_DESTROY_CONTAINED)
	owns_one(nameof(modify), on_destroy = ON_DESTROY_CONTAINED)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/card))

/// needs: a slot is free for the card (the operator's slot for a card with the access, else the subject's).
/obj/machinery/computer/card/proc/has_free_slot(datum/act/op/A) /*returns: path*/
	var/obj/item/card/id/I = A.held
	return (istype(I) && (!modify || (!scan && (ACCESS_CHANGE_IDS in I.GetAccess())))) ? null : MSG(card_console/slots_full)

/// The offered card goes in: the operator's slot when it has the access and the slot is free, else the subject's.
/obj/machinery/computer/card/proc/card_inserted(datum/act/op/A) as num
	var/obj/item/card/id/I = A.held
	if(!scan && (ACCESS_CHANGE_IDS in I.GetAccess()))
		move_into(src, nameof(scan), I, A.actor)
	else
		move_into(src, nameof(modify), I, A.actor)
	return OP_OK

/// needs: a card is in the console.
/obj/machinery/computer/card/proc/has_a_card(datum/act/op/A) /*returns: path*/
	return (scan || modify) ? null : MSG(card_console/empty)

/// "Eject ID Card": the operator's card, else the subject's, into the empty hand or onto the floor.
/obj/machinery/computer/card/proc/eject_first_card(datum/act/op/A) as num
	if(scan)
		give_back_scan(A.actor)
	else
		give_back_modify(A.actor)
	return OP_OK

/// The operator's card comes out, into a person's empty hand, else onto the floor.
/obj/machinery/computer/card/proc/give_back_scan(mob/user) as null
	var/obj/item/card/id/I = scan
	if(!I)
		return
	rel_take(src, nameof(scan))
	hand_over(user, I)

/// The subject's card comes out, into a person's empty hand, else onto the floor.
/obj/machinery/computer/card/proc/give_back_modify(mob/user) as null
	var/obj/item/card/id/I = modify
	if(!I)
		return
	rel_take(src, nameof(modify))
	hand_over(user, I)

/obj/machinery/computer/card/proc/hand_over(mob/user, obj/item/card/id/I) as null
	I.forceMove(get_turf(src))
	if(ishuman(user) && !user.get_active_hand())
		user.put_in_hands(I)

/// After any button: the loaded card's name follows its owner and assignment.
/obj/machinery/computer/card/proc/refresh_card_name(datum/act/op/A) as num
	modify?.update_name()
	return OP_OK

/obj/machinery/computer/card/ui_static_data(datum/act/eval/A)
	var/list/data =  ..()
	if(GLOB.data_core)
		GLOB.data_core.get_manifest_list()
	data["manifest"] = GLOB.PDA_Manifest
	return data

/obj/machinery/computer/card/ui_data(datum/act/eval/A)
	var/list/data = list()
	// The console has its own ID slot and printer (the NTOS program reports its computer's).
	data["have_id_slot"] = TRUE
	data["have_printer"] = TRUE
	data["printing"] = printing

	data["station_name"] = station_name()
	data["mode"] = mode
	data["target_name"] = modify ? modify.name : "-----"
	data["target_owner"] = modify && modify.registered_name ? modify.registered_name : "-----"
	data["scan_name"] = scan ? scan.name : "-----"
	data["authenticated"] = is_authenticated()
	data["has_modify"] = !!modify
	data["account_number"] = modify ? modify.associated_account_number : null
	data["centcom_access"] = is_centcom()
	data["id_rank"] = modify && modify.assignment ? modify.assignment : "Unassigned"

	var/list/departments = list()
	for(var/datum/department/dept as anything in SSjob.get_all_department_datums())
		if(!dept.assignable) // No AI ID cards for you.
			continue
		if(dept.centcom_only && !is_centcom())
			continue
		departments.Add(list(list(
			"department_name" = dept.name,
			"jobs" = format_jobs(SSjob.get_job_titles_in_department(dept.name))
		)))
	data["departments"] = departments

	var/list/all_centcom_access = list()
	var/list/regions = list()
	if(modify && is_centcom())
		for(var/access in SSaccess.get_all_centcom_access())
			all_centcom_access.Add(list(list(
				"desc" = replacetext(SSaccess.get_centcom_access_desc(access), " ", "&nbsp;"),
				"ref" = access,
				"allowed" = (access in modify.GetAccess()) ? 1 : 0)))
	else if(modify)
		for(var/i in ACCESS_REGION_SECURITY to ACCESS_REGION_SUPPLY)
			var/list/accesses = list()
			for(var/access in SSaccess.get_region_accesses(i))
				if (SSaccess.get_access_desc(access))
					accesses.Add(list(list(
						"desc" = replacetext(SSaccess.get_access_desc(access), " ", "&nbsp;"),
						"ref" = access,
						"allowed" = (access in modify.GetAccess()) ? 1 : 0)))

			regions.Add(list(list(
				"name" = SSaccess.get_region_accesses_name(i),
				"accesses" = accesses)))

	data["regions"] = regions
	data["all_centcom_access"] = all_centcom_access

	return data

/// The subject's slot: a loaded card goes back (the manifest notes its changes), else the card in the hand goes in.
/obj/machinery/computer/card/proc/ui_act_modify(datum/act/op/A) as num
	if(modify)
		GLOB.data_core.manifest_modify(modify.registered_name, modify.assignment, modify.rank)
		modify.update_name()
		give_back_modify(A.actor)
		return OP_OK
	var/obj/item/I = A.actor.get_active_hand()
	if(istype(I, /obj/item/card/id))
		move_into(src, nameof(modify), I, A.actor)
	return OP_OK

/// The operator's slot: a scanned card goes back, else the card in the hand is scanned.
/obj/machinery/computer/card/proc/ui_act_scan(datum/act/op/A) as num
	if(scan)
		give_back_scan(A.actor)
		return OP_OK
	var/obj/item/I = A.actor.get_active_hand()
	if(istype(I, /obj/item/card/id))
		move_into(src, nameof(scan), I, A.actor)
	return OP_OK

/// An access of the console's set flips on the loaded card (`allowed`: the card has it now).
/obj/machinery/computer/card/proc/ui_act_access(datum/act/op/A, access_target as num, allowed as num) as num
	if(access_target in (is_centcom() ? SSaccess.get_all_centcom_access() : SSaccess.get_all_station_access()))
		modify.access?.Remove(access_target)
		if(!allowed)
			LAZYADD(modify.access, access_target)
	return OP_OK

/// needs: the job has a log (a CentCom console takes any of its own titles).
/obj/machinery/computer/card/proc/job_known(datum/act/op/A) /*returns: path*/
	return (is_centcom() || !!SSjob.get_job(A.args["assign_target"])) ? null : MSG(card_console/no_log)

/// The loaded card takes the job: its access, assignment and rank.
/obj/machinery/computer/card/proc/ui_act_assign(datum/act/op/A, assign_target as text) as num
	var/datum/job/J = SSjob.get_job(assign_target)
	modify.access = is_centcom() ? SSaccess.get_centcom_access(assign_target) : J.get_access()
	modify.assignment = assign_target
	modify.rank = assign_target
	return OP_OK

/// needs: the name typed is a name.
/obj/machinery/computer/card/proc/name_valid(datum/act/op/A) /*returns: path*/
	return (!!sanitizeName(A.args["reg"])) ? null : MSG(card_console/bad_name)

/obj/machinery/computer/card/proc/ui_act_reg(datum/act/op/A, reg as text) as num
	modify.set_registered_name(sanitizeName(reg))
	return OP_OK

/obj/machinery/computer/card/proc/ui_act_account(datum/act/op/A, account as num) as num
	modify.associated_account_number = account
	return OP_OK

/obj/machinery/computer/card/proc/ui_act_mode(datum/act/op/A, mode_target as num) as num
	set_mode(mode_target)
	return OP_OK

/// The printer starts: the manifest or the access report comes out five seconds later.
/obj/machinery/computer/card/proc/ui_act_print(datum/act/op/A) as num
	set_printing(TRUE)
	after(src, 5 SECONDS, PROC_REF(finish_printing), key = "printing")
	return OP_OK

/// The loaded card's owner is dismissed: no assignment, no access.
/obj/machinery/computer/card/proc/ui_act_terminate(datum/act/op/A) as num
	modify.assignment = "Dismissed"
	modify.access = list()
	return OP_OK

/// The operator is authenticated and a card is loaded.
/obj/machinery/computer/card/proc/assign_possible(datum/act/op/A) /*returns: path*/
	return (is_authenticated() && modify) ? null : MSG(card_console/cannot_assign)

/// A custom assignment, typed: it works as an impromptu alt title, mainly for sechuds.
/obj/machinery/computer/card/proc/ui_act_assign_custom(datum/act/op/A) as num
	var/datum/request/R = A.answer
	var/temp_t = text_or_null(R?.value)
	if(temp_t && modify && is_authenticated())
		modify.assignment = temp_t
	return OP_OK

CAPABILITIES(/obj/machinery/computer/card/centcom)
	configure(machine_rules(circuit_type = /obj/item/circuitboard/card/centcom))

/obj/machinery/computer/card/centcom
	name = "\improper CentCom ID card modification console"
	req_access = list(ACCESS_CENT_CAPTAIN)

/obj/machinery/computer/card/centcom/is_centcom()
	return 1

/obj/machinery/computer/card/proc/finish_printing() as null
	set_printing(FALSE)

	var/obj/item/paper/P = new(loc)
	if(mode)
		P.name = text("crew manifest ([])", stationtime2text())
		P.set_info({"<h4>Crew Manifest</h4>
			<br>
			[GLOB.data_core ? GLOB.data_core.get_manifest(0) : ""]
		"})
	else if(modify)
		P.name = "access report"
		P.set_info({"<h4>Access Report</h4>
			<u>Prepared By:</u> [scan?.registered_name || "Unknown"]<br>
			<u>For:</u> [modify.registered_name ? modify.registered_name : "Unregistered"]<br>
			<hr>
			<u>Assignment:</u> [modify.assignment]<br>
			<u>Account Number:</u> #[modify.associated_account_number]<br>
			<u>Blood Type:</u> [modify.blood_type]<br><br>
			<u>Access:</u><br>
		"})

		for(var/A in modify.access)
			P.set_info(P.info + ("  [SSaccess.get_access_desc(A)]"))

