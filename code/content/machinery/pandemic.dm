/obj/machinery/computer/pandemic
	name = "PanD.E.M.I.C 2200"
	desc = "Used to work with viruses."
	density = TRUE
	anchored = TRUE
	icon = 'icons/obj/pandemic.dmi'
	icon_state = "pandemic0"
	use_power = TRUE

	var/printing = FALSE as num
	var/wait = FALSE as num
	var/obj/item/reagent_containers/beaker = null

// PanDEMIC Vial
/obj/item/reagent_containers/glass/beaker/vial/vaccine
	max_transfer_amount = 15
	volume = 15

CAPABILITIES(/obj/item/reagent_containers/glass/beaker/vial/vaccine)
	configure(obj_rules(sellable_type = /datum/sellable/vaccine))

/obj/machinery/computer/pandemic/draw(datum/look/look)
	..()
	if(broken_now())
		look.state((beaker ? "pandemic1_b" : "pandemic0_b"))
		return
	look.state("pandemic[(beaker)?"1":"0"][!(power_lost()) ? "" : "_nopower"]")


/obj/machinery/computer/pandemic/proc/ui_act_create_culture_bottle(datum/act/op/A, index as num) as num
	var/mob/user = A.actor
	if(wait)
		return FALSE
	create_culture_bottle(index, user)
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_create_vaccine_bottle(datum/act/op/A, index as text) as num
	if(wait)
		return FALSE
	create_vaccine_bottle(index)
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_eject_beaker(datum/act/op/A) as num
	var/mob/user = A.actor
	eject_beaker()
	update_tgui_static_data(user)
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_destroy_eject_beaker(datum/act/op/A) as num
	var/mob/user = A.actor
	beaker.reagents.clear_reagents()
	eject_beaker()
	update_tgui_static_data(user)
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_empty_beaker(datum/act/op/A) as num
	beaker.reagents.clear_reagents()
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_rename_disease(datum/act/op/A, index, raw_name as text) as num
	rename_disease(index, raw_name)
	return TRUE

/obj/machinery/computer/pandemic/proc/ui_act_print_release_form(datum/act/op/A, index as num) as num
	if(A.step_value("reason"))
		release_form_written(A)
	return OP_OK

/obj/machinery/computer/pandemic/proc/release_strain(datum/act/op/A) as /datum/affliction/contagion/engineered
	var/id = get_virus_id_by_index(A.args["index"])
	return id ? GLOB.archive_diseases[id] : null

/obj/machinery/computer/pandemic/proc/release_form_ready(datum/act/op/A) /*returns: path*/
	// Printing is a volatile legacy flag; sample the actual busy state at admission and resumption.
	return (!read_once(printing)) ? null : MSG(pandemic/printing)

/obj/machinery/computer/pandemic/proc/release_has_reason(datum/act/op/A) as num
	return !!A.step_value("reason")

/obj/machinery/computer/pandemic/proc/release_reason_disease(datum/act/op/A) as /datum/affliction/contagion/engineered
	var/datum/prompt/text/pandemic_release_reason/P = A.step_answer("reason")
	return P?.affliction

/obj/machinery/computer/pandemic/proc/release_reason_text(datum/act/op/A) as text
	return A.step_value("reason")

MSG_DEF_SELF(pandemic/beaker_loaded, "a beaker is already loaded")
MSG_DEF_SELF(pandemic/not_beaker, "not possible right now")

CAPABILITIES(/obj/machinery/computer/pandemic)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/pandemic), maintenance_flags = MACHINE_MAINT_WRENCH))
	configure(machine_usage(wrench_time = 4 SECONDS))
	configure(uses_power(idle = 20))
	op("insert_beaker", inputs(item(/obj/item), menu()), priority(OP_PRIORITY_DEFAULT + 1), label("Insert beaker"), when(any_of(req_on_origin(ORIGIN_MENU), req(PROC_REF(is_beaker_or_syringe)))), needs(req(PROC_REF(is_beaker_or_syringe), because = MSG(pandemic/not_beaker)), req(PROC_REF(empty_slot_holds)), req_adjacent(), req_capable()), then(PROC_REF(interaction_insert_beaker)))
	interface("Pandemic", state = nameof(GLOB.tgui_default_state))
	ui_shape(is_ready = bool(), has_beaker = bool(), has_blood = bool(), beaker = nullable(row(volume = num(), capacity = num())), blood = nullable(row(dna = schema_text(), type = schema_text())), viruses = list_of(row(name = schema_text(), can_rename = bool(), is_adv = bool(), symptoms = list_of(row(name = schema_text(), desc = schema_text(), stealth = num(), resistance = num(), stage_speed = num(), transmission = num(), neutered = bool(), level = num(), threshold_desc = map_of(schema_text(), schema_text()))), resistance = num(), stealth = num(), stage_speed = num(), transmission = num(), severity = num(), index = int(), agent = schema_text(), description = schema_text(), spread = schema_text(), cure = schema_text())), resistances = list_of(row(id = schema_text(), name = schema_text())))
	op("create_culture_bottle", ui_act("create_culture_bottle", arg("index", num())), then(PROC_REF(ui_act_create_culture_bottle)))
	op("create_vaccine_bottle", ui_act("create_vaccine_bottle", arg("index", schema_text(4096))), then(PROC_REF(ui_act_create_vaccine_bottle)))
	op("eject_beaker", inputs(ui_act("eject_beaker"), menu()), label("Eject Beaker"), then(PROC_REF(ui_act_eject_beaker)))
	op("destroy_eject_beaker", ui_act("destroy_eject_beaker"), then(PROC_REF(ui_act_destroy_eject_beaker)))
	op("empty_beaker", ui_act("empty_beaker"), then(PROC_REF(ui_act_empty_beaker)))
	op("rename_disease", ui_act("rename_disease", arg("index"), arg("name", schema_text(4096))), then(PROC_REF(ui_act_rename_disease)))
	op("print_release_form", ui_act("print_release_form", arg("index", num())), needs(req(PROC_REF(release_form_ready))),
		asks(/datum/prompt/text/pandemic_release_reason, step = "reason", fields = list("title" = "Write", "question" = "Enter a reason for the release", "multiline" = TRUE, "affliction" = computed(PROC_REF(release_strain)), "timeout" = 0)),
		asks(/datum/prompt/yes_no/pandemic_release_sign, step = "signature", fields = list("title" = "Signature", "question" = "Would you like to add your signature?", "disease" = computed(PROC_REF(release_reason_disease)), "reason" = computed(PROC_REF(release_reason_text)), "timeout" = 0), when_proc = PROC_REF(release_has_reason)), then(PROC_REF(ui_act_print_release_form)))
	extend(TAG_UI, needs(req(PROC_REF(console_works))))
	owns_one(nameof(beaker), on_destroy = ON_DESTROY_CONTAINED)

CAPABILITIES(/datum/prompt/text/pandemic_release_reason)
	ref_one(nameof(affliction), /datum/affliction/contagion/engineered)
	ref_one(nameof(console), /obj/machinery/computer/pandemic)

CAPABILITIES(/datum/prompt/yes_no/pandemic_release_sign)
	ref_one(nameof(disease), /datum/affliction/contagion/engineered)
	ref_one(nameof(console), /obj/machinery/computer/pandemic)

MSG_DEF_SELF(pandemic/not_working, "It isn't working.")
MSG_DEF_SELF(pandemic/printing, "The console is already printing.")

/// The console answers only while it works.
/obj/machinery/computer/pandemic/proc/console_works(datum/act/op/A) /*returns: path*/
	return (operable()) ? null : MSG(pandemic/not_working)

/obj/machinery/computer/pandemic/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["is_ready"] = !wait
	data["beaker"] = null
	data["blood"] = null
	data["viruses"] = list()
	data["resistances"] = list()
	if(!beaker)
		data["has_beaker"] = FALSE
		data["has_blood"] = FALSE
		return data
	data["has_beaker"] = TRUE
	data["beaker"] = list(
		"volume" = round(beaker.reagents?.total_volume, 0.01) || 0,
		"capacity" = beaker.volume
	)
	var/datum/reagent/blood/blood = locate_in_list(beaker.reagents.reagent_list, /datum/reagent/blood)
	if(!blood)
		data["has_blood"] = FALSE
		return data

	data["has_blood"] = TRUE
	data["blood"] = list("dna" = blood.data["blood_DNA"] || "none", "type" = blood.data["blood_type"] || "none")
	data["viruses"] = get_viruses_data(blood)
	data["resistances"] = get_resistance_data(blood)

	return data

/obj/machinery/computer/pandemic/proc/eject_beaker() as null
	if(!beaker)
		return
	beaker.forceMove(loc)
	rel_take(src, nameof(beaker))
	set_icon_state("pandemic0")

/// The release reason keeps the archived strain from the opening selection.
/datum/prompt/text/pandemic_release_reason
	var/datum/affliction/contagion/engineered/affliction
	var/obj/machinery/computer/pandemic/console
	recheck_on_open = TRUE

/datum/prompt/text/pandemic_release_reason/prepare(datum/act/A)
	..()
	rel_set(src, nameof(console), A.holder)

/datum/prompt/text/pandemic_release_reason/recheck_extra()
	if(!istype(affliction) || QDELETED(affliction))
		return "Unable to find requested strain."
	if(QDELETED(console) || !console.request_usable(src))
		return "The console is no longer within reach."
	return ..()

/// The signature question: the strain and the reason are kept on it.
/datum/prompt/yes_no/pandemic_release_sign
	var/datum/affliction/contagion/engineered/disease
	var/reason //: text|null
	var/obj/machinery/computer/pandemic/console
	recheck_on_open = TRUE

/datum/prompt/yes_no/pandemic_release_sign/prepare(datum/act/A)
	..()
	rel_set(src, nameof(console), A.holder)

/datum/prompt/yes_no/pandemic_release_sign/recheck_extra()
	if(QDELETED(console) || console.printing || !console.request_usable(src))
		return "The console is no longer ready to print."
	if(QDELETED(disease))
		return "Unable to find requested strain."
	return ..()

/obj/machinery/computer/pandemic/proc/release_form_written(datum/act/op/A) as null
	var/datum/prompt/yes_no/pandemic_release_sign/R = A.step_answer("signature")
	if(!R)
		return
	var/mob/living/user = A.actor
	var/datum/affliction/contagion/engineered/D = R.disease
	var/reason = R.reason
	reason += "<span class=\"paper_field\"></span>"
	var/list/english_symptoms = list()
	for(var/I in D.symptoms)
		var/datum/viral_trait/S = I
		english_symptoms += S.name
	var/symptoms = english_list(english_symptoms)

	var/signature
	if(R.value)
		signature = "<font face=\"Times New Roman\">" + span_italics("[user ? user.real_name : "Anonymous"]") + "</font>"
	else
		signature = "<span class=\"paper_field\"></span>"

	printing = TRUE
	var/obj/item/paper/P = new /obj/item/paper(loc)
	visible_message(span_notice("[src] rattles and prints out a sheet of paper."))
	play_sfx(loc, SFX_MACHINES_PRINTER)

	P.set_info(span_underline(span_huge(span_bold("<center> Releasing Virus </center>"))))
	P.set_info(P.info + ("<HR>"))
	P.set_info(P.info + (span_underline("Name of the Virus:") + " [D.name] <BR>"))
	P.set_info(P.info + (span_underline("Symptoms:") + " [symptoms]<BR>"))
	P.set_info(P.info + (span_underline("Spreads by:") + " [D.spread_text]<BR>"))
	P.set_info(P.info + (span_underline("Cured by:") + " [D.cure_text]<BR>"))
	P.set_info(P.info + ("<BR>"))
	P.set_info(P.info + (span_underline("Reason for releasing:") + " [reason]"))
	P.set_info(P.info + ("<HR>"))
	P.set_info(P.info + ("The Virologist is responsible for any biohazards caused by the virus released.<BR>"))
	P.set_info(P.info + (span_underline("Virologist's sign:") + " [signature]<BR>"))
	P.set_info(P.info + ("If approved, stamp below with the Chief Medical Officer's stamp, and/or the Captain's stamp if required:"))
	P.updateinfolinks()
	P.name = "Releasing Virus - [D.name]"
	printing = FALSE


/obj/machinery/computer/pandemic/proc/is_beaker_or_syringe(datum/act/op/A) /*returns: path*/
	var/obj/item/held = A.held
	if((istype(held, /obj/item/reagent_containers/glass) && held.is_open_container()) || istype(held, /obj/item/reagent_containers/syringe))
		return null
	return /datum/msg/req_failed

/obj/machinery/computer/pandemic/proc/beaker_slot_empty(mob/actor, atom/target, obj/item/held) as num
	return !beaker

/// The old stat check was silent (no message), so it stays in the effect.
/obj/machinery/computer/pandemic/proc/interaction_insert_beaker(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!operable())
		return TRUE
	if(!move_into(src, nameof(src.beaker), I, user))
		return TRUE
	to_chat(user, span_notice("You add \the [I] to the machine."))
	update_tgui_static_data(user)
	set_icon_state("pandemic1")
	return TRUE

/obj/machinery/computer/pandemic/proc/get_viruses_data(datum/reagent/blood/blood) as /list /*returns: list(list(text = json))*/
	. = list()
	var/list/viruses /*: list(/datum/affliction/contagion) */ = blood.get_diseases()
	var/index = 1

	for(var/datum/affliction/contagion/disease as anything in viruses)
		if(CHECK_BITFIELD(disease.visibility_flags, HIDDEN_PANDEMIC))
			continue

		var/list/traits = list()
		traits["name"] = disease.name
		traits["can_rename"] = FALSE
		traits["is_adv"] = FALSE
		traits["symptoms"] = list()
		traits["resistance"] = 0
		traits["stealth"] = 0
		traits["stage_speed"] = 0
		traits["transmission"] = 0
		traits["severity"] = 0
		if(istype(disease, /datum/affliction/contagion/engineered))
			var/datum/affliction/contagion/engineered/adv_disease = disease
			traits["can_rename"] = TRUE // Allow for all diseases to change currently. Mutable trait maybe?
			traits["is_adv"] = TRUE
			for(var/datum/viral_trait/symptom as anything in adv_disease.symptoms)
				traits["symptoms"] += list(symptom.get_symptom_data())
			traits["resistance"] = adv_disease.resistance || 0
			traits["stealth"] = adv_disease.stealth || 0
			traits["stage_speed"] = adv_disease.stage_rate || 0
			traits["transmission"] = adv_disease.transmission || 0
			traits["severity"] = adv_disease.threat || 0

		traits["index"] = index++
		traits["agent"] = disease.agent
		traits["description"] = disease.desc || "none"
		traits["spread"] = disease.spread_text || "none"
		traits["cure"] = disease.cure_text || "none"

		. += list(traits)

/obj/machinery/computer/pandemic/proc/get_resistance_data(datum/reagent/blood/blood) as /list /*returns: list(list(text = json))*/
	var/list/data = list()
	if(!islist(blood.data["resistances"]))
		return data
	var/list/resistances = blood.data["resistances"]
	for(var/id in resistances)
		var/list/resistance = list()
		var/datum/affliction/contagion/disease = GLOB.archive_diseases[id]
		if(disease)
			resistance["id"] = id
			resistance["name"] = disease.name
			data += list(resistance)
	return data

/obj/machinery/computer/pandemic/proc/get_by_index(thing as text, index as num) /*returns: num|/datum/affliction/contagion*/
	if(!beaker || !beaker.reagents)
		return FALSE
	var/datum/reagent/blood/blood = locate_in_list(beaker.reagents.reagent_list, /datum/reagent/blood)
	if(blood?.data[thing])
		return blood.data[thing][index]
	return FALSE

/obj/machinery/computer/pandemic/proc/get_virus_id_by_index(index as num) as num|text
	var/datum/affliction/contagion/disease = get_by_index("viruses", index)
	if(!disease)
		return FALSE
	return disease.GetDiseaseID()

/// A vaccine bottle against the antibody `id` the window names (a resistance of the beaker's blood).
/obj/machinery/computer/pandemic/proc/create_vaccine_bottle(id as text) as num
	var/datum/affliction/contagion/disease = GLOB.archive_diseases[id]
	if(!disease || !beaker?.reagents)
		return FALSE
	var/datum/reagent/blood/blood = locate_in_list(beaker.reagents.reagent_list, /datum/reagent/blood)
	var/list/resistances = blood?.data["resistances"]
	if(!islist(resistances) || !(id in resistances))
		return FALSE
	use_power(power_of(src).active)
	var/obj/item/reagent_containers/glass/beaker/vial/vaccine/bottle = new(drop_location())
	bottle.name = "[disease.name] vaccine"
	bottle.reagents.add_reagent(REAGENT_ID_VACCINE, 15, list(id))
	beaker.reagents.remove_reagent(REAGENT_ID_BLOOD, 5)
	set_wait(TRUE)
	after(src, 20 SECONDS, PROC_REF(reset_replicator_cooldown))
	return TRUE

/obj/machinery/computer/pandemic/proc/create_culture_bottle(index as num, mob/user) as num
	var/id = get_virus_id_by_index(text2num(index))
	var/datum/affliction/contagion/engineered/adv_disease = GLOB.archive_diseases[id]

	if(!istype(adv_disease))
		to_chat(user, span_warning("ERROR: Cannot replicate virus strain."))
		return FALSE

	if(!beaker.reagents.has_reagent(REAGENT_ID_BLOOD, 10))
		to_chat(user, span_warning("ERROR: Not enough blood in the sample."))
		return

	var/old_name = adv_disease.name

	use_power(power_of(src).active)
	adv_disease = adv_disease.Copy()
	adv_disease.set_name(old_name)
	var/list/cures = get_beaker_cures(id)
	if(cures.len)
		var/list/cure_reagents = cures[1]
		adv_disease.cures = cure_reagents
		adv_disease.set_cure_text(text_or_null(cures[2]))
	var/list/data /*: list(text = list(/datum/affliction/contagion/engineered)) */ = list("viruses" = list(adv_disease))

	var/obj/item/reagent_containers/glass/beaker/vial/bottle = new(drop_location())
	bottle.name = "[adv_disease.name] culture vial"
	bottle.desc = "A small vial containing [adv_disease.agent] culture in synthblood."
	bottle.reagents.add_reagent(REAGENT_ID_BLOOD, 10, data)
	beaker.reagents.remove_reagent(REAGENT_ID_BLOOD, 10)
	set_wait(TRUE)
	after(src, 5 SECONDS, PROC_REF(reset_replicator_cooldown))
	return TRUE

/obj/machinery/computer/pandemic/proc/get_beaker_cures(disease_id as num|text) as /list /*returns: list(list(text|path)|text)*/
	var/list/cures /*: list(list(text|path)|text) */ = list()
	if(!beaker)
		return cures

	var/datum/reagent/blood/blood = beaker.reagents.get_reagent(REAGENT_ID_BLOOD)
	if(!blood)
		return cures

	var/list/viruses /*: list(/datum/affliction/contagion) */ = blood.get_diseases()
	if(!length(viruses))
		return cures

	for(var/datum/affliction/contagion/engineered/disease in viruses)
		if(disease.GetDiseaseID() == disease_id)
			cures.Add(disease.cures)
			cures.Add(disease.cure_text)
			break

	return cures

/obj/machinery/computer/pandemic/proc/rename_disease(index, name as text) as num
	var/id = get_virus_id_by_index(text2num(index))
	var/datum/affliction/contagion/engineered/adv_disease = GLOB.archive_diseases[id]

	if(adv_disease)
		if(!name)
			return FALSE
		adv_disease.AssignName(name)
		return TRUE
	return FALSE

/obj/machinery/computer/pandemic/proc/reset_replicator_cooldown() as num
	set_wait(FALSE)
	SStgui.update_uis(src)
	play_sfx(src, SFX_MACHINES_PING, 0.6, vary = TRUE)
	return TRUE


/obj/machinery/computer/pandemic/proc/empty_slot_holds(datum/act/op/A) /*returns: path*/
	return (!beaker) ? null : MSG(pandemic/beaker_loaded)
