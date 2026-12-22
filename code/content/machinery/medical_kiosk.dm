/obj/machinery/medical_kiosk
	name = "medical kiosk"
	desc = "A helpful kiosk for finding out whatever is wrong with you."
	icon = 'icons/obj/machines/medical_kiosk.dmi'
	icon_state = "kiosk_off"
	anchored = TRUE
	density = TRUE

	var/mob/living/active_user
	var/db_key //: text|null

	//These are the variables that control 'When we were
	COOLDOWN_DECLARE(dispense_cooldown_until)
	var/dispense_cooldown = 1 MINUTE as num //If abused, this can be decreased. The machine gives chems and supplies that are easily and readily available, barring tramadol. If someone intentionally breaks their arm to rob the machines of their tramadol to fuel their addiction, that's a gameplay feature.

	/// This determines if the kiosk can dispense or not. Edit the below line to FALSE if you don't want them to do such.
	var/can_dispense = TRUE as num

/obj/machinery/medical_kiosk/proc/appearance_awake() as num
	return (operable() && active_user()) ? 1 : 0

/// The look (the draw sweep: from its template and its layers).
/obj/machinery/medical_kiosk/draw(datum/look/look)
	..()
	look.state("kiosk[appearance_awake() ? "" : "_off"]")
	if(panel_open == 1)
		look.state("kiosk_open")

MSG_DEF_SELF(medical_kiosk/patient_only, "Only a living patient can use this kiosk.")
MSG_DEF_SELF(medical_kiosk/panel_open, "The kiosk's maintenance panel is open.")

CAPABILITIES(/obj/machinery/medical_kiosk)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/medical_kiosk), maintenance_flags = MACHINE_MAINT_STANDARD_MOVABLE))
	configure(atom_rules(bubble_icon = "medical"))
	configure(machine_usage(wrench_time = 40))
	configure(uses_power(idle = 5, active = 200))
	op("medical_kiosk_interaction_hand", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"),
		needs(req_adjacent(), req_capable(), req_operable(), req(PROC_REF(kiosk_patient)), req(PROC_REF(kiosk_panel_closed))),
		claims(CLAIM_TARGET),
		asks(/datum/prompt/choice/medical_kiosk_service, fields = list("title" = computed(PROC_REF(kiosk_title)), "question" = "What service would you like?", "choices" = list("Health Scan", "Backup Scan", "Cancel"), "buttons" = TRUE, "ask_flags" = ASK_ADJACENT | ASK_CAPABLE, "timeout" = 10 SECONDS), step = "service", ends_on_no = TRUE),
		starts(PROC_REF(kiosk_scan_started)), wait(5 SECONDS), then(PROC_REF(kiosk_scan_finished)), on_interrupt(PROC_REF(kiosk_scan_interrupted)))
	op("medical_kiosk_interaction_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(medical_kiosk_interaction_item)))
	ref_one(nameof(active_user), /mob/living)

/// Cancel remains a visible third button, and is the native asks() no-answer.
/datum/prompt/choice/medical_kiosk_service/normalize(given as text)
	return given == "Cancel" ? FALSE : ..()

/datum/prompt/choice/medical_kiosk_service/refusal(given as text)
	return given == FALSE ? null : ..()

/obj/machinery/medical_kiosk/proc/kiosk_patient(datum/act/op/A) /*returns: path*/
	return read_once(istype(A.actor, /mob/living)) ? null : MSG(medical_kiosk/patient_only)

/obj/machinery/medical_kiosk/proc/kiosk_panel_closed(datum/act/op/A) /*returns: path*/
	return panel_open ? MSG(medical_kiosk/panel_open) : null

/obj/machinery/medical_kiosk/proc/kiosk_title(datum/act/op/A) as text
	return "[src]"

/// Old attackby.
/obj/machinery/medical_kiosk/proc/medical_kiosk_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/O = A.held
	if(default_part_replacement(user, O))
		return OP_OK
	return OP_DECLINE

/obj/machinery/medical_kiosk/proc/wake_lock(mob/living/user) as null
	rel_set(src, nameof(active_user), user)
	set_use_power(USE_POWER_ACTIVE)

/obj/machinery/medical_kiosk/proc/suspend() as null
	rel_clear(src, nameof(active_user))
	set_use_power(USE_POWER_IDLE)

/// Claims reserve the kiosk while the question is open; power and patient state start with the actual scan.
/obj/machinery/medical_kiosk/proc/kiosk_scan_started(datum/act/op/A) as null
	var/mob/living/user = A.actor
	wake_lock(user)
	act_message(user, src, MSG_SELF("You wake %T%."), MSG_OTHERS(span_bold("%U%") + " wakes %T%."))
	act_message(src, user, others = span_bold("%U%") + " scans %T% thoroughly!")
	flick("kiosk_active", src)

/obj/machinery/medical_kiosk/proc/kiosk_scan_finished(datum/act/op/A) as null
	var/mob/living/user = A.actor
	var/choice = A.step_value("service")
	switch(choice)
		if("Health Scan")
			var/health_report = medical_scan(user)
			to_chat(user, span_boldnotice("Health report results:")+health_report)
		if("Backup Scan")
			if(!our_db())
				to_chat(user, span_notice(span_bold("Backup scan results:")) + "<br>DATABASE ERROR!")
			else
				var/scan_report = do_backup_scan(user)
				to_chat(user, span_notice(span_bold("Backup scan results:"))+scan_report)
	suspend()

/obj/machinery/medical_kiosk/proc/kiosk_scan_interrupted(datum/act/op/A) as null
	suspend()

/obj/machinery/medical_kiosk/proc/medical_scan(mob/living/user) as text
	var/datum/diagnosis/diag = istype(user) ? user.diagnose(/datum/diagnostic_profile/automation/kiosk) : null
	if(!diag)
		return "<br>" + span_warning("Unable to perform diagnosis on this type of life form.")
	// The kiosk's sensors read organic tissue only (its profile's biology).
	if(!(user.body.biology_of(null) & diag.profile.biology))
		spent(diag)
		return "<br>" + span_warning("Unable to perform diagnosis on synthetic life forms.")

	var/report = "<br>[diag.render_chat()]"
	if(can_dispense && COOLDOWN_FINISHED(src, dispense_cooldown_until) && dispense_first_aid(diag.first_aid))
		COOLDOWN_START(src, dispense_cooldown_until, dispense_cooldown)
		report += "<br>" + span_cyan("First aid supplies dispensed. Seek medical care for further treatment.")
	spent(diag)
	return report

/// Stock and dose limits belong to the dispenser. Never dispense duplicate
/// packs or both strengths of pain relief during the same scan.
/obj/machinery/medical_kiosk/proc/dispense_first_aid(list/aids /*: list(text) */) as num
	if(!length(aids))
		return FALSE
	if(TREAT_BLOOD_RESTORE in aids)
		new /obj/item/reagent_containers/pill/small_blood_restoration(loc)
	if((TREAT_HEMOSTATIC in aids) || (TREAT_TISSUE_REPAIR in aids))
		var/obj/item/stack/medical/bruise_pack/BP = new(loc)
		BP.set_amount(1, TRUE)
		BP.set_max_amount(1)
	if(TREAT_BURN_CARE in aids)
		var/obj/item/stack/medical/ointment/ointment = new(loc)
		ointment.set_amount(1, TRUE)
		ointment.set_max_amount(1)
	if(TREAT_BONE_REPAIR in aids)
		new /obj/item/reagent_containers/pill/small_tramadol(loc)
	else if(TREAT_ANALGESIC in aids)
		new /obj/item/reagent_containers/pill/small_paracetamol(loc)
	if(TREAT_ANTIRADIATION in aids)
		new /obj/item/reagent_containers/pill/small_prussian_blue(loc)
	if(TREAT_ANTITOXIN in aids)
		new /obj/item/reagent_containers/pill/small_dylovene(loc)
	if(TREAT_OXYGENATION in aids)
		new /obj/item/reagent_containers/pill/small_inaprovaline(loc)
	return TRUE

/obj/machinery/medical_kiosk/proc/do_backup_scan(mob/living/carbon/human/user) as text
	if(!istype(user))
		return "<br>" + span_warning("Unable to perform full scan. Please see a medical professional.")
	if(!user.mind)
		return "<br>" + span_warning("Unable to perform full scan. Please see a medical professional.")
	if(istype(get_area(src), /area/vr))
		return "<br>" + span_danger("Incompatible database configuration error: A Transcore Mind and Body Resource Management server could not be detected.")

	var/nif = user.nif
	if(nif)
		persist_nif_data(user)

	our_db().m_backup(user.mind,nif,one_time = TRUE)
	var/datum/transhuman/body_record/BR = new()
	BR.init_from_mob(user, TRUE, TRUE, database_key = db_key)

	return "<br>" + span_notice("Backup scan completed!") + "<br>" + span_bold("Note:") + " A backup implant is required for automated notifications to the appropriate department in case of incident."

/// LC-refs: the transcore database this uses, looked up by db_key (the databases are a registry).
/obj/machinery/medical_kiosk/proc/our_db() as /datum/transcore_db
	return SStranscore.db_by_key(db_key)

/// active user (a relation view: it reads null once the target is deleted).
/obj/machinery/medical_kiosk/proc/active_user() as /mob/living
	return active_user
