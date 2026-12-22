#define OP_COMPUTER_COOLDOWN 6 SECONDS

/obj/machinery/computer/operating
	name = "patient monitoring console"
	desc = "Used to monitor the vitals of a patient."
	density = TRUE
	anchored = TRUE
	icon_keyboard = "med_key"
	icon_screen = "crew"
	var/obj/machinery/optable/table = null
	var/mob/living/carbon/human/victim = null
	var/verbose = 1 as num //general speaker toggle
	var/patientName = null as text|null
	var/spo2Alarm = 90 as num //SpO2 (%) below which the computer will beep
	var/choice = 0 as num //just for going into and out of the options menu
	var/healthAnnounce = 1 as num //healther announcer toggle
	var/crit = 1 as num //crit beeping toggle
	var/nextTick = OP_COMPUTER_COOLDOWN as num
	var/healthAlarm = 50 as num
	var/spo2 = 1 as num //SpO2 beeping toggle



CAPABILITIES(/obj/machinery/computer/operating)
	links(/obj/machinery/computer/operating::table, /obj/machinery/optable::computer)
	finds(nameof(table), /obj/machinery/optable) // the paired rel_one writes the table's computer
	started_work(step = PROC_REF(work_step))
	interface("OperatingComputer", title = "Patient Monitor")
	ui_shape(verbose = bool(), spo2Alarm = num(), choice = bool(), health = bool(), crit = bool(), healthAlarm = num(), spo2 = bool(), occupant = nullable(row(name = schema_text(), stat = int(), vitality = num(), diagnosis = diagnosis_report(), bloodType = nullable(schema_text()), surgery = nullable(list_of(row(name = schema_text(), currentStage = schema_text(), findings = list_of(schema_text()), nextSteps = list_of(schema_text())))))))
	extend("ui_open", needs(req_operable()), then(PROC_REF(control_fingerprinted)))
	op("verboseOn", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(verboseOn)))
	op("verboseOff", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(verboseOff)))
	op("healthOn", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(healthOn)))
	op("healthOff", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(healthOff)))
	op("critOn", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(critOn)))
	op("critOff", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(critOff)))
	op("spo2On", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(spo2On)))
	op("spo2Off", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(spo2Off)))
	op("choiceOn", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(choiceOn)))
	op("choiceOff", ui_act(), then(PROC_REF(control_used)), then(PROC_REF(choiceOff)))
	op("spo2_adj", ui_act(arg("new", num(0, 100))), then(PROC_REF(control_value_used)), then(PROC_REF(spo2_adjusted)))
	op("health_adj", ui_act(arg("new", num(-100, 100))), then(PROC_REF(control_value_used)), then(PROC_REF(health_adjusted)))
	ref_one(nameof(victim), /mob/living/carbon/human)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/operating)))

/obj/machinery/computer/operating/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list("verbose" = !!verbose, "spo2Alarm" = spo2Alarm, "choice" = !!choice, "health" = !!healthAnnounce, "crit" = !!crit, "healthAlarm" = healthAlarm, "spo2" = !!spo2)
	var/mob/living/carbon/human/occupant
	if(table)
		occupant = table.victim
	data["occupant"] = null

	if(occupant)
		var/list/occupantData = list()
		occupantData["name"] = occupant.name
		occupantData["stat"] = occupant.stat
		occupantData["vitality"] = round(occupant.vitality() * 100)
		var/datum/diagnosis/D = occupant.diagnose(/datum/diagnostic_profile/operating_computer)
		occupantData["diagnosis"] = D.report_data()
		spent(D)
		occupantData["bloodType"] = null
		occupantData["surgery"] = null
		if(ishuman(occupant) && occupant.dna)
			occupantData["bloodType"] = occupant.dna.b_type
			occupantData["surgery"] = build_surgery_list(user)
		data["occupant"] = occupantData

	return data

/obj/machinery/computer/operating/proc/control_fingerprinted(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_OK

/obj/machinery/computer/operating/proc/control_used(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.contents.Find(src) || (in_range(src, user) && isturf(loc)) || (A.authority & AUTH_REMOTE_ACCESS))
		user.set_machine(src)
	return OP_OK

/obj/machinery/computer/operating/proc/control_value_used(datum/act/op/A, value) as num
	return control_used(A)

/obj/machinery/computer/operating/proc/verboseOn(datum/act/op/A) as num
	set_verbose(TRUE)
	return OP_OK

/obj/machinery/computer/operating/proc/verboseOff(datum/act/op/A) as num
	set_verbose(FALSE)
	return OP_OK

/obj/machinery/computer/operating/proc/healthOn(datum/act/op/A) as num
	set_healthAnnounce(TRUE)
	return OP_OK

/obj/machinery/computer/operating/proc/healthOff(datum/act/op/A) as num
	set_healthAnnounce(FALSE)
	return OP_OK

/obj/machinery/computer/operating/proc/critOn(datum/act/op/A) as num
	set_crit(TRUE)
	return OP_OK

/obj/machinery/computer/operating/proc/critOff(datum/act/op/A) as num
	set_crit(FALSE)
	return OP_OK

/obj/machinery/computer/operating/proc/spo2On(datum/act/op/A) as num
	set_spo2(TRUE)
	return OP_OK

/obj/machinery/computer/operating/proc/spo2Off(datum/act/op/A) as num
	set_spo2(FALSE)
	return OP_OK

/obj/machinery/computer/operating/proc/choiceOn(datum/act/op/A) as num
	set_choice(TRUE)
	return OP_OK

/obj/machinery/computer/operating/proc/choiceOff(datum/act/op/A) as num
	set_choice(FALSE)
	return OP_OK

/obj/machinery/computer/operating/proc/spo2_adjusted(datum/act/op/A, value as num) as num
	set_spo2Alarm(value)
	return OP_OK

/obj/machinery/computer/operating/proc/health_adjusted(datum/act/op/A, value as num) as num
	set_healthAlarm(value)
	return OP_OK

/obj/machinery/computer/operating/proc/work_step(datum/act/timer/A) as num
	if(!table || !table.check_victim())
		rel_clear(src, nameof(victim))
		patientName = null
		return PROCESS_KILL
	if(table && table.victim)
		if(verbose)
			if(patientName!=table.victim.name)
				patientName=table.victim.name
				atom_say("New patient detected, loading stats")
				rel_set(src, nameof(victim), table.victim)
				atom_say("[victim.real_name], [victim.dna.b_type] blood, [victim.stat ? "Non-Responsive" : "Awake"]")
				SStgui.update_uis(src)
			if(COOLDOWN_FINISHED(src, nextTick))
				COOLDOWN_START(src, nextTick, OP_COMPUTER_COOLDOWN)
				if(crit && victim.is_critical())
					play_sfx(src.loc, SFX_MACHINES_DEFIB_SUCCESS)
				var/saturation = victim.body?.measured_saturation()
				if(spo2 && !isnull(saturation) && saturation < spo2Alarm)
					play_sfx(src.loc, SFX_MACHINES_DEFIB_SAFETYOFF)
				if(healthAnnounce && victim.vitality() * 100 <= healthAlarm)
					atom_say("[round(victim.vitality() * 100)]% vitality.")

// Surgery Helpers
/obj/machinery/computer/operating/proc/build_surgery_list(mob/user) as /list /*returns: list(list(text = list(null|text)|list(text)|null|text))*/
	if(!istype(victim))
		return null

	. = list()

	for(var/limb in victim.organs_by_name)
		var/obj/item/organ/external/E = victim.organs_by_name[limb]
		if(E && E.open)
			. += list(list("name" = E.name, "currentStage" = find_stage(E), "findings" = find_findings(E), "nextSteps" = find_next_steps(user, limb)))

/// The surgical site's state, from the limb's incision.
/obj/machinery/computer/operating/proc/find_stage(obj/item/organ/external/E) as text
	return E.surgery_state_text()

/// What the open limb shows (findings.dm), one line each with the steps that answer to it.
/obj/machinery/computer/operating/proc/find_findings(obj/item/organ/external/E) as /list /*returns: list(null|text)*/
	. = list()
	for(var/list/row as anything in surgical_findings(victim, E))
		. += surgical_finding_text(row)

/// What can be done next at `zone`, with the proper tools for each step.
/obj/machinery/computer/operating/proc/find_next_steps(mob/user, zone as text) as /list /*returns: list(text)*/
	. = list()
	for(var/datum/surgical_step/S as anything in next_surgical_steps(user, victim, zone))
		var/list/allowed_tools_by_name /*: list(null|text) */ = list()
		for(var/tool in S.allowed_tools)
			// Exempt improvised tools.
			if(S.allowed_tools[tool] < 100)
				continue
			var/obj/tool_path /*: path /obj */ = tool
			allowed_tools_by_name += capitalize(initial(tool_path.name))
		. += "[S.name]: [english_list(allowed_tools_by_name)]"

#undef OP_COMPUTER_COOLDOWN
