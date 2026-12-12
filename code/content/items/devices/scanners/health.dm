
// Handheld health analyzers. Each tier is a diagnostic profile: the analyzer
// diagnoses the patient through it and renders the report to chat. What a tier
// can see (surface signs only, internal imaging, lab tests) lives in the
// profile, not here. See code/modules/medical/diagnosis/.
/obj/item/healthanalyzer
	name = "health analyzer"
	desc = "A hand-held body scanner able to distinguish vital signs of the subject."
	icon = 'icons/obj/device.dmi'
	icon_state = "health"
	item_state = "healthanalyzer"
	w_class = ITEMSIZE_SMALL
	MATERIAL_BULK(MAT_STEEL, 200)
	/// The diagnostic profile this analyzer scans with.
	var/profile_type = /datum/diagnostic_profile/health_analyzer //: path
	/// FALSE = scan with the basic profile only (hides advanced detail).
	var/showadvscan = TRUE as num
	var/guide = FALSE as num


/obj/item/healthanalyzer/examine(mob/user)
	. = ..()
	if(guide)
		. += span_notice("Guidance is currently enabled.")
	else
		. += span_notice("Guidance is currently disabled.")

/obj/item/healthanalyzer/use_on_patient(mob/living/M, mob/living/user, stance = I_HURT)
	if(stance != I_HELP) //in case it is ever used as a surgery tool
		return ..()
	scan_mob(M, user) //default surgery behaviour is just to scan as usual
	return 1


CAPABILITIES(/obj/item/healthanalyzer)
	configure(movable_motion(throw_range = 10, throw_speed = 5))
	configure(item_handling(cavity_implantable = FALSE))
	configure(item_worn(slots = SLOT_BELT))
	configure(item_thrown(force = 3))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	op("scan_patient", at_target(/mob/living), priority(OP_PRIORITY_PART), answers(INTENT_USE, INTENT_ATTACK), label("Scan vitals"),
		needs(req_adjacent(), any_of(req_actor_kind(/mob/living/silicon, because = span_warning("You don't have the dexterity to do this!")), req(PROC_REF(scanner_dexterity)))), then(PROC_REF(patient_scanned)))
	op("toggle_advanced", menu(button = "Toggle Advanced Scan"), label("Toggle Advanced Scan"), when_proc(PROC_REF(advanced_profile)), needs(carried()), then(PROC_REF(advanced_toggled)))
	op("toggle_guidance", menu(button = "Toggle Guidance"), label("Toggle Guidance"), needs(carried()), then(PROC_REF(guidance_toggled)))

/// Requirements read current dexterity without the legacy tool-user helper's refusal messages.
/obj/item/healthanalyzer/proc/scanner_dexterity(datum/act/op/A)
	if(ishuman(A.actor))
		var/mob/living/carbon/human/H = A.actor
		var/datum/xenochimera/state = H.xenochimera
		return (!state?.feral && H.species?.has_fine_manipulation) ? null : span_warning("You don't have the dexterity to do this!")
	if(istype(A.actor, /mob/living/simple_mob))
		var/mob/living/simple_mob/S = A.actor
		return (S.has_hands) ? null : span_warning("You don't have the dexterity to do this!")
	return span_warning("You don't have the dexterity to do this!")

/obj/item/healthanalyzer/proc/patient_scanned(datum/act/op/A)
	scan_mob(A.target, A.actor)
	return OP_OK

/obj/item/healthanalyzer/proc/advanced_profile(datum/act/op/A)
	return initial(profile_type) != /datum/diagnostic_profile/health_analyzer

/obj/item/healthanalyzer/proc/advanced_toggled(datum/act/op/A)
	set_showadvscan(!showadvscan)
	to_chat(A.actor, "The scanner will now perform [showadvscan ? "an advanced" : "a basic"] analysis.")
	return OP_OK

/// The profile the next scan uses.
/obj/item/healthanalyzer/proc/active_profile()
	return showadvscan ? profile_type : /datum/diagnostic_profile/health_analyzer

/obj/item/healthanalyzer/proc/scan_mob(mob/living/M, mob/living/user)
	if(!user)
		return
	if(CLUMSY_FAIL_CHANCE(user))
		act_message(user, null, MSG_SELF(span_warning("You try to analyze the floor's vitals!")), MSG_OTHERS(span_warning("%U% has analyzed the floor's vitals!")))
		to_chat(user, span_notice("Health analyzer results for the floor: no vital signs."))
		return
	if(!user.IsAdvancedToolUser())
		to_chat(user, span_warning("You don't have the dexterity to do this!"))
		return
	if(!istype(M))
		return

	flick("[icon_state]-scan", src)
	act_message(user, M, MSG_SELF(span_notice("You have analyzed %T%'s vitals.")), MSG_OTHERS(span_notice("%U% has analyzed %T%'s vitals.")))

	var/datum/diagnosis/D = M.diagnose(active_profile(), src, TRUE) // D9: each use is an explicit scan with this analyzer's baseline
	if(!D)
		return
	var/list/dat = list(D.render_chat())
	if(D.status == DIAG_STATUS_DEAD)
		// The brain's defib window on the body clock (the same one CPR and defibs read, audit D10).
		var/window_left = M.revival_window_left()
		if(window_left > 0)
			dat += span_boldnotice("Resuscitation may be possible for about [DisplayTimeText(window_left)] more.")
	dat += reagent_lines(M, D.profile.scan_level)
	dat += patient_notes(M, D.profile.scan_level)
	user.show_message(dat.Join("<br>"), 1)
	log_diagnosis(user, M, D)
	spent(D, M)
	if(guide)
		guide(M, user)

/// Reagents the analyzer's tier can identify, per holder.
/obj/item/healthanalyzer/proc/reagent_lines(mob/living/M, scan_level)
	. = list()
	if(!iscarbon(M))
		return
	var/mob/living/carbon/C = M
	var/list/holders = list("blood" = C.reagents, "stomach" = C.ingested, "dermis" = C.touching)
	for(var/where in holders)
		var/datum/reagents/holder = holders[where]
		if(!holder?.total_volume)
			continue
		var/list/known = list()
		var/unknown = 0
		for(var/datum/reagent/R as anything in holder.reagent_list)
			if(scan_level < R.scannable)
				unknown++
				continue
			var/overdose = R.overdose && R.volume > R.overdose && (where != "dermis" || R.can_overdose_touch)
			known += "&emsp;[round(R.volume, 1)]u [R.name][overdose ? " - [span_danger("Overdose")]" : ""]"
		var/mixture = holder.purity_summary()
		if(mixture && scan_level >= SCANNABLE_ADVANCED) // the grade is read off the contaminants, which this tier can name
			known += "&emsp;Mixture: [mixture]"
		if(length(known))
			. += span_notice("Reagents detected in subject's [where]:<br>[known.Join("<br>")]")
		if(unknown)
			. += span_warning("Unknown substance[unknown > 1 ? "s" : ""] detected in subject's [where].")

/// Patient-specific notes outside the affliction model (genetics, addiction,
/// species biology, parasites).
/obj/item/healthanalyzer/proc/patient_notes(mob/living/M, scan_level)
	. = list()
	if(scan_level >= SCANNABLE_DIFFICULT && M.has_brain_worms())
		. += span_warning("Subject suffering from aberrant brain activity. Recommend further scanning.")
	if(!ishuman(M))
		return
	var/mob/living/carbon/human/H = M
	for(var/datum/genetics/side_effect/side_effect in H.genetic_side_effects())
		var/datum/reagent/Rd = SSchemistry.ready().chemical_reagents[side_effect.antidote_reagent]
		. += span_danger("Patient is suffering from [side_effect.name]. [Rd ? "Treatment: [Rd]" : "There is no known treatment."]")
	if(H.get_addiction_to_reagent(REAGENT_ID_ASUSTENANCE) > 0)
		. += span_warning("Biologically unstable, requires [REAGENT_ASUSTENANCE] to function properly.")
	for(var/addic in H.get_all_addictions())
		var/level = H.get_addiction_to_reagent(addic)
		if(level <= 0 || addic == REAGENT_ID_ASUSTENANCE)
			continue
		if(scan_level < SCANNABLE_DIFFICULT && level > 120)
			continue
		var/datum/reagent/R = SSchemistry.ready().chemical_reagents[addic]
		var/withdrawing = level < 80 && !M.reading_hidden(HIDE_SYMPTOM_SUPPRESSION) // a masking drug hides the withdrawal itself; the dependence still reads
		if(scan_level < SCANNABLE_ADVANCED)
			. += span_warning(withdrawing ? "Chemical dependance detected, with signs of withdrawal." : "Chemical dependance detected.")
			break
		if(withdrawing)
			. += span_warning("Experiencing withdrawal from [R.name][scan_level >= SCANNABLE_DIFFICULT ? ", [REAGENT_INAPROVALINE] treatment recommended" : ""].")
		else
			. += span_warning("Chemical dependance detected: [R.name].")
	if(H.sdisabilities & DEAF)
		. += span_warning("Auditory function absent: the patient is deaf.")
	else if(H.ear_damage >= 100)
		. += span_warning("Severe, permanent-looking damage to the ears.")
	else if(H.ear_damage >= 15)
		. += span_warning("Significant ear damage: hearing impaired.")
	else if(H.ear_damage >= 5)
		. += span_notice("Mild ear damage: ringing and muffled hearing.")
	var/datum/xenochimera/xc = H.get_xenochimera_state()
	if(xc)
		if(H.stat == DEAD && xc.revive_ready == REVIVING_READY && !H.hasnutriment())
			. += span_danger("WARNING: Protein levels low. Subject incapable of reconstitution.")
		else if(xc.revive_ready == REVIVING_NOW)
			. += span_warning("Subject is undergoing form reconstruction. Estimated time to finish is in: [round((xc.revive_finished - world.time) / 10)] seconds.")
		else if(xc.revive_ready == REVIVING_DONE)
			. += span_notice("Subject is ready to hatch. Transfer to dark room for holding with food available.")
		else if(H.stat == DEAD)
			. += span_danger("WARNING: Defib will cause extreme pain and set subject feral. Sedation recommended prior to defibrillation.")
		else
			. += span_notice("Subject is a Xenochimera. Treat accordingly.")


/obj/item/healthanalyzer/improved //reports localized injuries, blood pressure and more reagents
	name = "improved health analyzer"
	desc = "A miracle of medical technology, this handheld scanner can produce an accurate and specific report of a patient's biosigns."
	profile_type = /datum/diagnostic_profile/health_analyzer/improved
	icon_state = "health1"

/obj/item/healthanalyzer/advanced //adds internal imaging, full vitals and treatment hints
	name = "advanced health analyzer"
	desc = "An even more advanced handheld health scanner, complete with a full biosign monitor and on-board radiation and neurological analysis suites."
	profile_type = /datum/diagnostic_profile/health_analyzer/advanced
	icon_state = "health2"

/obj/item/healthanalyzer/phasic //adds laboratory-grade tests and trends
	name = "phasic health analyzer"
	desc = "Possibly the most advanced health analyzer to ever have existed, utilising bluespace technology to determine almost everything worth knowing about a patient."
	profile_type = /datum/diagnostic_profile/health_analyzer/phasic
	icon_state = "health3"
