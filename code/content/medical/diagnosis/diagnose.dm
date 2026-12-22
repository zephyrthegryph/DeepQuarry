// body.diagnose(profile) and body.treatment_demand(profile): the one
// diagnosis model. See doc/health_system_review.md §5.8.
//
// diagnose() builds a /datum/diagnosis from what the profile can perceive:
//   vitals        read ONLY through the vitals contract (physiology.dm)
//   conditions    afflictions whose presentation the profile senses
//   signs         presenting symptoms (scanner phrases for instruments,
//                 examine lines for the naked eye), even when their cause is
//                 hidden from this instrument
//   parts         per-part integrity bands (plan hook)
//   plan findings brain death, blood loss, radiation (plan hook)
//   hints         treatment_demand() for profiles that give advice
// Feigned death is applied once, here. So is drug masking: a reagent that declares
// `hides = list(HIDE_*)` (code/content/reagents/drug_profile.dm) changes only what an
// INSTRUMENT reports (the afflictions and organs stay on the body); the naked eye is not fooled.

/// Diagnose this mob through `profile` (a /datum/diagnostic_profile typepath
/// or instance). Null when the mob has no body.
/// `baseline_holder`: the device whose trend baseline to read (D9); null uses the profile's.
/// `update_baseline`: this is an explicit scan, so it becomes that device's new baseline. A
/// passive read (a UI refresh) only sets a baseline where there is none.
/mob/living/proc/diagnose(profile /*: path */, datum/baseline_holder = null, update_baseline = FALSE as num) as /datum/diagnosis
	return body?.diagnose(profile, baseline_holder, update_baseline)

/// Write one line to the game log for a player-initiated scan.
/proc/log_diagnosis(mob/user, mob/living/patient, datum/diagnosis/D) as null
	if(!D)
		return
	log_game("DIAGNOSIS: [key_name(user)] scanned [key_name(patient)] with [D.profile.name]: status [D.status], band [D.band], [LAZYLEN(D.findings)] finding(s).")

/datum/body/proc/diagnose(profile /*: path */, datum/baseline_holder = null, update_baseline = FALSE as num) as /datum/diagnosis
	var/datum/diagnostic_profile/P = ispath(profile) ? diagnostic_profile(profile) : profile
	if(istype(P))
		P = diagnostic_profile(P.type) // always the registered singleton
	if(!istype(P))
		CRASH("diagnose() called with an invalid profile: [profile]")
	ensure_vitals()
	var/datum/diagnosis/D = new
	shared_set(D, nameof(D.profile), P)
	D.patient_name = owner.name
	D.fake_death = (owner.status_flags & FAKEDEATH) && !P.sees_fake_death
	if(!P.sees_masked)
		D.masked = owner.hidden_readings()
		if(P.senses & (PRESENT_SURFACE | PRESENT_INTERNAL | PRESENT_LAB | PRESENT_SYNTHETIC | PRESENT_NANITE))
			D.finding_masks = D.masked
		if(D.masked && GLOB.chem_trace)
			log_world("CHEM: scan of [owner] through [P.name] masks [jointext(D.masked, ", ")]")

	if(owner.is_dead() || D.fake_death)
		D.status = DIAG_STATUS_DEAD
		D.band = DIAG_BAND_CRITICAL
		D.time_of_death = owner.timeofdeath
	else if(owner.is_critical())
		D.status = DIAG_STATUS_CRITICAL
		D.band = DIAG_BAND_CRITICAL
	else
		D.band = qualitative_vitality_band(get_vitality())

	diagnose_vitals(D, P)
	diagnose_afflictions(D, P, baseline_holder ? REF(baseline_holder) : "[P.type]", update_baseline)
	diagnose_plan(D, P)
	if(P.part_detail != DIAG_PARTS_NONE)
		diagnose_parts(D, P)
	if(P.hints)
		D.hints = treatment_demand(P)
	if(istype(P, /datum/diagnostic_profile/health_analyzer))
		D.collect_patient_notes(owner, P.scan_level)
		D.reagent_report = D.reagent_lines(owner, P.scan_level)
	if(istype(P, /datum/diagnostic_profile/automation/kiosk))
		D.triage(owner)
	D.sort_findings()
	return D

/// Vitals through the contract. A feigned death reads as flatlined.
/datum/body/proc/diagnose_vitals(datum/diagnosis/D, datum/diagnostic_profile/P) as null
	var/flat = D.fake_death || owner.is_dead()
	if(P.vitals & VITALS_PULSE)
		D.heart_rate = measured_pulse(flat)
	if(P.vitals & VITALS_BP)
		D.blood_pressure = measured_pressure(flat)
	if(P.vitals & VITALS_SPO2)
		D.oxygenation = measured_saturation(flat)
	if(P.vitals & VITALS_RESP)
		D.respiratory_rate = measured_breaths(flat)
	if(P.vitals & VITALS_RHYTHM)
		var/rhythm = heart_rhythm()
		if(!isnull(rhythm))
			D.heart_rhythm = flat ? RHYTHM_ASYSTOLE : rhythm
			if(!flat && (rhythm == RHYTHM_TACHY || rhythm == RHYTHM_VFIB) && D.hides(HIDE_PULSE_IRREGULAR))
				D.heart_rhythm = RHYTHM_SINUS // the drug evens the ECG out: the instrument reads a regular rhythm
	if(P.vitals & VITALS_TEMP)
		D.temperature = measured_temperature(D.hides(HIDE_FEVER))
	if(P.vitals & VITALS_CONSCIOUSNESS)
		if(flat)
			D.consciousness = "none"
		else if(owner.stat == UNCONSCIOUS || is_unconscious())
			D.consciousness = "unresponsive"
		else if(consciousness < 70)
			D.consciousness = "drowsy"
		else
			D.consciousness = "alert"

/// Conditions the profile perceives, plus the signs every affliction presents.
/datum/body/proc/diagnose_afflictions(datum/diagnosis/D, datum/diagnostic_profile/P, baseline_key as text, update_baseline = FALSE as num) as null
	var/instrument = P.senses & (PRESENT_SURFACE | PRESENT_INTERNAL | PRESENT_LAB | PRESENT_SYNTHETIC | PRESENT_NANITE)
	var/eyes = P.senses & PRESENT_VISIBLE
	var/list/masks /*: list(text) */ = D.finding_masks
	for(var/datum/affliction/A as anything in afflictions)
		var/where = (P.localize && A.location) ? "[A.location_name()]" : ""
		var/band = qualitative_damage_band(A.diagnostic_severity(), 100)
		if(masks && affliction_masked(A, band, masks))
			continue // masked on this instrument: neither the condition nor the signs it presents
		if(A.perceived_by(P) && band != DIAG_BAND_NONE)
			var/datum/diagnosis_finding/F = D.add_finding(new /datum/diagnosis_finding(A.diagnostic_name(), A.finding_kind(), band, where, A.type))
			if(P.describe)
				F.description = A.clinical_description
			if(P.hints)
				F.hint = A.diagnostic_hint(P)
			if(P.trends && !istype(A, /datum/affliction/wound))
				// D9: each device keeps its own baseline, moved only by an explicit scan (or set
				// the first time it sees the condition), so a refreshing UI still shows a trend.
				F.trend = _trend_for_condition(A, baseline_key)
				if(update_baseline || isnull(A.scan_baselines?[baseline_key]))
					A.set_scan_baselines_at(baseline_key, A.severity)
		else if(P.signs && band != DIAG_BAND_NONE && (biology_of(A.location) & P.biology))
			// Not imaged by this instrument, but it reads the vitals-level sign of the condition (no name, level or lab detail).
			var/sign_label = A.signs_label()
			if(sign_label)
				D.add_finding(new /datum/diagnosis_finding(sign_label, DIAG_FINDING_CONDITION, band))
		if(eyes && band != DIAG_BAND_NONE)
			var/seen = A.visible_sign()
			if(seen)
				D.add_finding(new /datum/diagnosis_finding(seen, DIAG_FINDING_SIGN, band))
		for(var/datum/affliction_symptom/S as anything in observed_symptoms(A, null, P.biology, masks))
			var/sign_where = where
			if(masks && S.subcategory == SYMPTOM_SUBCATEGORY_PAIN && (HIDE_PAIN_LOCATION in masks))
				sign_where = ""
			var/phrase
			if(instrument && S.is_scanner_visible(P))
				phrase = S.scanner_phrase
			else if(eyes && (S.audiences & SYMPTOM_AUDIENCE_PUBLIC))
				if(!S.pupil_check && (!S.glance_band || (S.glance_band != "targeted" && _band_rank(band) >= _band_rank(S.glance_band))))
					phrase = S.examine_line
			if(phrase)
				D.add_finding(new /datum/diagnosis_finding(phrase, DIAG_FINDING_SIGN, band, sign_where))

/// Physical exams and instruments share anatomical eligibility. Drug masking
/// applies only to instruments. The caller selects the sense (touch, sound, lab...).
/datum/body/proc/observed_symptoms(datum/affliction/A, zone = null as text, biology_filter = BIOLOGY_ALL as num, list/masks /*: list(text) */ = null) as /list /*returns: list(/datum/affliction_symptom)*/
	if(!A.active_symptoms || !(biology_of(A.location) & A.biology & biology_filter))
		return null
	. = list()
	for(var/datum/affliction_symptom/S as anything in affliction_symptoms_of(A))
		if(zone && !S.presents_at(A, zone))
			continue
		if(masks)
			if(S.subcategory == SYMPTOM_SUBCATEGORY_PAIN && (HIDE_PAIN in masks))
				continue
			if(S.subcategory == SYMPTOM_SUBCATEGORY_WITHDRAWAL && (HIDE_SYMPTOM_SUPPRESSION in masks))
				continue
			if(istype(S, /datum/affliction_symptom/palpitations) && (HIDE_PULSE_IRREGULAR in masks))
				continue
		. += S

/// Is `A` (read at `band`) hidden from a scan that masks `masks` (HIDE_* keys)? Only the report changes: the affliction stays on the body.
/datum/body/proc/affliction_masked(datum/affliction/A, band as text, list/masks /*: list(text) */) as num
	if(HIDE_INTERNAL_BLEEDING in masks)
		if(istype(A, /datum/affliction/internal_hemorrhage) || istype(A, /datum/affliction/lacerated_artery) || istype(A, /datum/affliction/wound/internal_bleeding))
			return TRUE
	if(HIDE_LUNG_HEART in masks)
		if(istype(A, /datum/affliction/pulmonary_contusion) || istype(A.location, /obj/item/organ/internal/lungs) || istype(A.location, /obj/item/organ/internal/heart))
			return TRUE
	if((HIDE_ORGAN_MILD in masks) && band == DIAG_BAND_MINOR)
		if(istype(A, /datum/affliction/lesion) || istype(A.location, /obj/item/organ/internal))
			return TRUE
	return FALSE

/// Plan-specific findings (brain death, blood loss, radiation...). Base:
/// radiation, which every living mob accumulates.
/datum/body/proc/diagnose_plan(datum/diagnosis/D, datum/diagnostic_profile/P) as null
	if(owner.radiation >= 100 && (P.senses & (PRESENT_SURFACE | PRESENT_SYNTHETIC)))
		var/datum/diagnosis_finding/F = D.add_finding(new /datum/diagnosis_finding("acute radiation exposure", DIAG_FINDING_CONDITION, qualitative_damage_band(owner.radiation, 1500)))
		if(P.hints)
			LAZYOR(D.first_aid, TREAT_ANTIRADIATION)
		if(P.describe)
			F.description = "Absorbed dose approximately [round(owner.radiation / 50)] Gy."

/// Per-part integrity bands. Base: no parts.
/datum/body/proc/diagnose_parts(datum/diagnosis/D, datum/diagnostic_profile/P) as null
	return

/// Which treatment mechanisms the afflictions `P` can perceive respond to:
/// TREAT_* -> DIAG_BAND_* urgency (the worst band among the afflictions it
/// treats). Without a profile, every affliction counts. Natural
/// regeneration and restoration are never asked for.
/// An instrument profile is fooled like the scan itself: the afflictions a drug in the blood masks (HIDE_*) are not asked for.
/datum/body/proc/treatment_demand(datum/diagnostic_profile/P = null) as /list /*returns: list(text = null|text)*/
	if(ispath(P))
		P = diagnostic_profile(P)
	var/list/masks /*: list(text) */
	if(P && !P.sees_masked && (P.senses & (PRESENT_SURFACE | PRESENT_INTERNAL | PRESENT_LAB | PRESENT_SYNTHETIC | PRESENT_NANITE)))
		masks = owner.hidden_readings()
	var/list/demand /*: list(text = null|text) */
	for(var/datum/affliction/A as anything in afflictions)
		if(P && !A.perceived_by(P))
			continue
		var/band = qualitative_damage_band(A.diagnostic_severity(), 100)
		if(band == DIAG_BAND_NONE)
			continue
		if(masks && affliction_masked(A, band, masks))
			continue
		var/part_biology = biology_of(A.location)
		for(var/tag in A.treated_by)
			if(tag == TREAT_REGENERATION || tag == TREAT_RESTORATION)
				continue
			if(!A.treated_by[tag] || !(treatment_tag_biology(tag) & part_biology))
				continue
			LAZYINITLIST(demand)
			if(_band_rank(band) > _band_rank(demand[tag]))
				demand[tag] = band
	return demand

/// The mob-level entry point for automation: TREAT_* -> DIAG_BAND_* urgency
/// as `profile` perceives it. Null when nothing is demanded (or no body).
/mob/living/proc/treatment_demand(profile /*: path */ = null) as /list /*returns: list(text = null|text)*/
	return body?.treatment_demand(profile)


// --- Deciding from demand ------------------------------------------------------
// Automation (medbots, drones, mediguns, cryo) decides from treatment_demand()
// alone: which tags are wanted and how urgently. These helpers turn a demand
// into a decision; nothing here reads injury loads.

/// Each urgency rank weighs this many times the rank below it, so the most
/// urgent demand dominates a match and lesser demands only break ties.
#define DIAG_URGENCY_WEIGHT 10

/// The highest urgency rank (0..4, see _band_rank) in `demand` among the
/// tags in `offered` (a list of TREAT_*, or a TREAT_* -> potency list). Null
/// `offered` = any tag.
/proc/demand_urgency(list/demand /*: list(text = text|null) */, list/offered /*: list(text)|list(text = num) */ = null) as num
	. = 0
	for(var/tag in demand)
		if(offered && !(tag in offered))
			continue
		var/rank = _band_rank(demand[tag])
		if(rank > .)
			. = rank

/// How well a treatment providing `tags` (TREAT_* -> potency) answers
/// `demand`. The most urgent demanded tag dominates; 0 = no match.
/proc/treatment_match_score(list/tags /*: list(text = num) */, list/demand /*: list(text = text|null) */) as num
	. = 0
	if(!tags || !demand)
		return
	for(var/tag in tags)
		var/rank = _band_rank(demand[tag])
		if(rank)
			. += tags[tag] * (DIAG_URGENCY_WEIGHT ** rank)

/// The reagent (id) among `candidates` (reagent ids or /datum/reagent
/// instances) whose treatment_tags best answer `demand`. Reagents already in
/// `patient`'s blood are skipped. Null when nothing matches.
/proc/best_reagent_for_demand(list/demand /*: list(text = text|null) */, list/candidates /*: list(text|/datum/reagent) */, mob/living/patient = null) as text
	if(!demand || !candidates)
		return null
	var/best_score = 0
	for(var/candidate in candidates)
		var/datum/reagent/R = istype(candidate, /datum/reagent) ? candidate : SSchemistry.ready().chemical_reagents[candidate]
		if(!R)
			continue
		if(patient?.reagents?.has_reagent(R.id))
			continue
		var/score = treatment_match_score(R.treatment_tags, demand)
		if(score > best_score)
			best_score = score
			. = R.id


// --- Humanoid ------------------------------------------------------------------

/datum/body/humanoid/diagnose_plan(datum/diagnosis/D, datum/diagnostic_profile/P)
	..()
	var/mob/living/carbon/human/H = owner
	var/instrument = P.senses & (PRESENT_SURFACE | PRESENT_INTERNAL | PRESENT_LAB)
	if(instrument)
		if(H.should_have_organ(O_BRAIN) && (D.fake_death || H.is_brain_dead() || !H.has_brain()))
			D.add_finding(new /datum/diagnosis_finding("no brain activity", DIAG_FINDING_CONDITION, DIAG_BAND_CRITICAL))
		if(H.has_mutation(HUSK))
			D.add_finding(new /datum/diagnosis_finding("anatomical structure lost", DIAG_FINDING_CONDITION, DIAG_BAND_CRITICAL))
	if((P.vitals & VITALS_BP) || instrument)
		var/blood_max = H.blood_capacity()
		if(H.vessel && blood_max && H.should_have_organ(O_HEART))
			D.blood_percent = round(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) / blood_max * 100)

/datum/body/humanoid/diagnose_parts(datum/diagnosis/D, datum/diagnostic_profile/P)
	var/mob/living/carbon/human/H = owner
	for(var/obj/item/organ/external/E as anything in H.organs)
		if(!(biology_of(E) & P.biology))
			continue
		var/list/flags /*: list(text) */ = list()
		if(E.dislocated > 0)
			flags += "dislocated"
		if(E.is_fractured())
			flags += E.splinted ? "splinted fracture" : "fracture"
		if(E.status & ORGAN_BLEEDING)
			flags += "bleeding"
		if(E.status & ORGAN_DEAD)
			flags += "necrotic"
		if(E.open)
			flags += "open"
		if(E.is_robotic())
			flags += "prosthetic"
		if(E.status & ORGAN_DESTROYED)
			flags += "destroyed"
		var/list/implants /*: list(text) */
		if(P.senses & PRESENT_INTERNAL)
			if(istype(E, /obj/item/organ/external/chest) && H.is_lung_ruptured() && !(HIDE_LUNG_HEART in D.finding_masks))
				flags += "ruptured lung"
			if(length(limb_internal_bleeds(E)) && !(HIDE_INTERNAL_BLEEDING in D.finding_masks))
				flags += "internal bleeding"
			implants = diagnose_part_implants(E)
		var/list/external_part /*: list(text = list(text)|null|text) */ = list(
			"name" = E.name,
			"kind" = DIAG_PART_EXTERNAL,
			"band" = qualitative_damage_band(E.get_trauma() + E.get_burn(), E.max_damage),
			"flags" = flags,
			"implants" = implants,
		)
		LAZYADD(D.parts, list(external_part))
	if(P.senses & PRESENT_INTERNAL)
		diagnose_internal_organs(D, P)

/// What an instrument sees lodged in `E`: implant names, or "unknown object" for unregistered ones.
/datum/body/humanoid/proc/diagnose_part_implants(obj/item/organ/external/E) /*returns: list(text)*/
	for(var/obj/thing in E.implants)
		var/known = FALSE
		if(istype(thing, /obj/item/implant))
			var/obj/item/implant/I = thing
			known = I.known_implant
		else if(istype(thing, /obj/item/nif))
			var/obj/item/nif/N = thing
			known = N.known_implant
		LAZYADD(., known ? thing.name : "unknown object")

/// Internal organs as parts (D19): missing organs, prosthesis kind, necrosis and
/// appendicitis. A feigned death reads as brain death and failing lungs.
/datum/body/humanoid/proc/diagnose_internal_organs(datum/diagnosis/D, datum/diagnostic_profile/P) as null
	var/mob/living/carbon/human/H = owner
	for(var/organ_tag in H.species.has_organ)
		if(H.organ_in(organ_tag))
			continue
		var/obj/item/organ/missing_type /*: path /obj/item/organ */ = H.species.has_organ[organ_tag]
		var/list/missing_part /*: list(text = list(text)|text) */ = list(
			"name" = initial(missing_type.name),
			"kind" = DIAG_PART_INTERNAL,
			"band" = DIAG_BAND_CRITICAL,
			"flags" = list("missing"),
		)
		LAZYADD(D.parts, list(missing_part))
	for(var/obj/item/organ/I as anything in H.internal_organ_list())
		if(!(biology_of(I) & P.biology))
			continue
		var/list/flags /*: list(text) */ = list()
		var/kind = bodyscanner_organ_kind(I)
		if(kind)
			flags += lowertext(kind)
		if(I.status & ORGAN_DEAD)
			flags += "necrotic"
		if(I.status & ORGAN_DESTROYED)
			flags += "destroyed"
		if(I.is_fractured())
			flags += "fracture"
		if((I.status & ORGAN_BLEEDING) && !(HIDE_INTERNAL_BLEEDING in D.finding_masks))
			flags += "internal bleeding"
		if(istype(I, /obj/item/organ/internal/malignant))
			flags += "abnormal growth"
		if(istype(I, /obj/item/organ/internal/appendix))
			var/obj/item/organ/internal/appendix/A = I
			if(A.inflamed)
				flags += "appendicitis"
		var/band = qualitative_damage_band(I.damage, I.max_damage)
		if(D.finding_masks)
			if((HIDE_LUNG_HEART in D.finding_masks) && (istype(I, /obj/item/organ/internal/lungs) || istype(I, /obj/item/organ/internal/heart)))
				band = DIAG_BAND_NONE
			else if((HIDE_ORGAN_MILD in D.finding_masks) && band == DIAG_BAND_MINOR)
				band = DIAG_BAND_NONE
		if(D.fake_death)
			if(istype(I, /obj/item/organ/internal/brain))
				band = DIAG_BAND_CRITICAL
			else if(istype(I, /obj/item/organ/internal/lungs))
				band = qualitative_damage_band(max(I.damage, 25), I.max_damage)
		LAZYADD(D.parts, list(list(
			"name" = I.name,
			"kind" = DIAG_PART_INTERNAL,
			"band" = band,
			"flags" = flags,
		)))


// --- Robots --------------------------------------------------------------------

/datum/body/simple/machine/robot/diagnose_parts(datum/diagnosis/D, datum/diagnostic_profile/P)
	if(!(biology_of(null) & P.biology))
		return
	var/mob/living/silicon/robot/R = owner
	for(var/datum/robot_component/C as anything in R.components)
		var/list/flags /*: list(text) */ = list()
		var/band
		switch(C.installed)
			if(ROBOT_PART_MISSING)
				flags += "missing"
				band = DIAG_BAND_NONE
			if(ROBOT_PART_DESTROYED)
				flags += "destroyed"
				band = DIAG_BAND_CRITICAL
			else
				band = qualitative_damage_band(component_load(C), C.max_damage)
				if(!C.toggled)
					flags += "disabled"
				else if(!C.powered)
					flags += "unpowered"
		LAZYADD(D.parts, list(list("name" = C.name, "band" = band, "flags" = flags)))

/// Store sample observations at collection. No live donor reference or treatment information.
/datum/body/proc/blood_sample_findings() as text
	var/datum/diagnostic_profile/P = diagnostic_profile(/datum/diagnostic_profile/blood_sample)
	var/list/lines /*: list(text) */ = list()
	var/list/masks /*: list(text) */ = P.sees_masked ? null : owner.hidden_readings()
	for(var/datum/affliction/A as anything in afflictions)
		if(masks && affliction_masked(A, qualitative_damage_band(A.diagnostic_severity(), 100), masks))
			continue
		for(var/datum/affliction_symptom/S as anything in observed_symptoms(A, null, P.biology, masks))
			if(S.is_scanner_visible(P))
				lines |= S.scanner_phrase
	return jointext(lines, ". ")

/// One visibility filter for the handheld, printed and interactive analyzer views.
/// Unknown rows contain no identity, dose or overdose information.
/proc/diagnostic_reagents(datum/reagents/holder, scan_level as num, dermal = FALSE as num, report_unknown = FALSE as num) as /list /*returns: list(list(text = num)|list(text = num|text))*/
	if(!holder?.total_volume)
		return null
	for(var/datum/reagent/R as anything in holder.listed_reagents())
		if(R.scannable > scan_level)
			if(report_unknown)
				LAZYADD(., list(list("unknown" = TRUE)))
			continue
		LAZYADD(., list(list(
			"name" = R.name,
			"amount" = R.volume,
			"overdose" = !!(R.overdose && R.volume > R.overdose && (!dermal || R.can_overdose_touch)),
			"contaminant" = istype(R, /datum/reagent/contaminant),
		)))

/mob/living/carbon/human/proc/diagnostic_dependence(scan_level as num) as /list /*returns: list(list(text = null|num|text))*/
	var/masked = reading_hidden(HIDE_SYMPTOM_SUPPRESSION)
	for(var/id in get_all_addictions())
		var/level = get_addiction_to_reagent(id)
		if(level <= 0 || (level > 120 && scan_level < SCANNABLE_DIFFICULT))
			continue
		var/datum/reagent/R = SSchemistry.ready().chemical_reagents[id]
		LAZYADD(., list(list(
			"name" = scan_level >= SCANNABLE_ADVANCED ? R?.name : null,
			"withdrawal" = level < 80 && !masked,
		)))

/// Reagents the analyzer's tier can identify, per holder.
/datum/diagnosis/proc/reagent_lines(mob/living/M, scan_level as num) as /list /*returns: list(text)*/
	. = list()
	if(!iscarbon(M))
		return
	var/mob/living/carbon/C = M
	var/list/holders /*: list(text = /datum/reagents|/datum/reagents/metabolism/ingested|/datum/reagents/metabolism/touch) */ = list("blood" = C.reagents, "stomach" = C.ingested, "dermis" = C.touching)
	for(var/where in holders)
		var/datum/reagents/holder = holders[where]
		if(!holder?.total_volume)
			continue
		var/list/known /*: list(text) */ = list()
		var/unknown = 0
		for(var/list/entry as anything in diagnostic_reagents(holder, scan_level, where == "dermis", TRUE))
			if(entry["unknown"])
				unknown++
				continue
			known += "&emsp;[round(entry["amount"], 1)]u [entry["name"]][entry["overdose"] ? " - [span_danger("Overdose")]" : ""]"
		var/mixture = holder.purity_summary()
		if(mixture && scan_level >= SCANNABLE_ADVANCED) // the grade is read off the contaminants, which this tier can name
			known += "&emsp;Mixture: [mixture]"
		if(length(known))
			. += span_notice("Reagents detected in subject's [where]:<br>[known.Join("<br>")]")
		if(unknown)
			. += span_warning("Unknown substance[unknown > 1 ? "s" : ""] detected in subject's [where].")

/// Patient-specific notes outside the affliction model (genetics, addiction,
/// species biology, parasites).
/datum/diagnosis/proc/collect_patient_notes(mob/living/M, scan_level as num) as null
	if(scan_level >= SCANNABLE_DIFFICULT && M.has_brain_worms())
		add_finding(new /datum/diagnosis_finding("Subject suffering from aberrant brain activity. Recommend further scanning.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	if(!ishuman(M))
		return
	var/mob/living/carbon/human/H = M
	for(var/datum/genetics/side_effect/side_effect in H.genetic_side_effects())
		var/datum/reagent/Rd = SSchemistry.ready().chemical_reagents[side_effect.antidote_reagent]
		add_finding(new /datum/diagnosis_finding("Patient is suffering from [side_effect.name]. [Rd ? "Treatment: [Rd]" : "There is no known treatment."]", DIAG_FINDING_SIGN, DIAG_BAND_SEVERE))
	if(H.get_addiction_to_reagent(REAGENT_ID_ASUSTENANCE) > 0)
		add_finding(new /datum/diagnosis_finding("Biologically unstable, requires [REAGENT_ASUSTENANCE] to function properly.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	for(var/list/entry as anything in H.diagnostic_dependence(scan_level))
		var/chemical = entry["name"] ? " ([entry["name"]])" : ""
		add_finding(new /datum/diagnosis_finding("Chemical dependence detected[chemical][entry["withdrawal"] ? " with signs of withdrawal" : ""].", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	if(H.sdisabilities & DEAF)
		add_finding(new /datum/diagnosis_finding("Auditory function absent: the patient is deaf.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	else if(H.ear_damage >= 100)
		add_finding(new /datum/diagnosis_finding("Severe, permanent-looking damage to the ears.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	else if(H.ear_damage >= 15)
		add_finding(new /datum/diagnosis_finding("Significant ear damage: hearing impaired.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
	else if(H.ear_damage >= 5)
		add_finding(new /datum/diagnosis_finding("Mild auditory impairment detected.", DIAG_FINDING_SIGN, DIAG_BAND_MINOR))
	var/datum/xenochimera/xc = H.get_xenochimera_state()
	if(xc)
		if(H.stat == DEAD && xc.revive_ready == REVIVING_READY && !H.hasnutriment())
			add_finding(new /datum/diagnosis_finding("WARNING: Protein levels low. Subject incapable of reconstitution.", DIAG_FINDING_SIGN, DIAG_BAND_SEVERE))
		else if(xc.revive_ready == REVIVING_NOW)
			add_finding(new /datum/diagnosis_finding("Subject is undergoing form reconstruction. Estimated time to finish is in: [round((xc.revive_finished - world.time) / 10)] seconds.", DIAG_FINDING_SIGN, DIAG_BAND_MODERATE))
		else if(xc.revive_ready == REVIVING_DONE)
			add_finding(new /datum/diagnosis_finding("Subject is ready to hatch. Transfer to dark room for holding with food available.", DIAG_FINDING_SIGN, DIAG_BAND_MINOR))
		else if(H.stat == DEAD)
			add_finding(new /datum/diagnosis_finding("WARNING: Defib will cause extreme pain and set subject feral. Sedation recommended prior to defibrillation.", DIAG_FINDING_SIGN, DIAG_BAND_SEVERE))
		else
			add_finding(new /datum/diagnosis_finding("Subject is a Xenochimera. Treat accordingly.", DIAG_FINDING_SIGN, DIAG_BAND_MINOR))

/// Emergency advice is generated from the disclosed report. No device is
/// consulted here. Each aid can be requested once, even for several wounds.
/datum/diagnosis/proc/advise(message as text, severity as text, aid = null as text) as null
	add_finding(new /datum/diagnosis_finding(message, DIAG_FINDING_SIGN, severity))
	if(aid)
		LAZYOR(first_aid, aid)

/datum/diagnosis/proc/triage(mob/living/patient) as null
	var/infection = DIAG_BAND_NONE
	for(var/datum/diagnosis_finding/F as anything in findings)
		if(F.source_type && ispath(F.source_type, /datum/affliction/wound_infection) && _band_rank(F.band) > _band_rank(infection))
			infection = F.band
	if(infection != DIAG_BAND_NONE)
		advise("Infection detected - seek medical assessment.", infection)
	if(patient.accumulated_rads() > 0 && patient.radiation < 100)
		advise("Chronic radiation exposure detected.", DIAG_BAND_MINOR)
	for(var/list/part as anything in parts)
		var/list/flags = part["flags"]
		if("internal bleeding" in flags)
			advise("Internal bleeding detected - seek immediate care.", DIAG_BAND_CRITICAL, TREAT_BLOOD_RESTORE)
		var/fracture = ("fracture" in flags) || ("splinted fracture" in flags)
		var/destroyed = ("necrotic" in flags) || ("destroyed" in flags)
		if(part["kind"] == DIAG_PART_EXTERNAL)
			if(fracture)
				advise("Fracture detected - immobilize the affected limb.", DIAG_BAND_MODERATE, TREAT_BONE_REPAIR)
			if("bleeding" in flags)
				advise("External bleeding detected - apply pressure and bandage.", DIAG_BAND_SEVERE, TREAT_HEMOSTATIC)
			if("dislocated" in flags)
				advise("Limb dislocation detected - seek joint reduction.", DIAG_BAND_MINOR, TREAT_ANALGESIC)
			if(destroyed)
				advise("Severe external injury - seek urgent care.", DIAG_BAND_SEVERE, TREAT_ANALGESIC)
				LAZYOR(first_aid, TREAT_TISSUE_REPAIR)
		else if(part["kind"] == DIAG_PART_INTERNAL)
			if(fracture || destroyed || _band_rank(part["band"]) >= _band_rank(DIAG_BAND_SEVERE))
				advise("Severe internal injury - seek urgent care.", DIAG_BAND_SEVERE, TREAT_ANALGESIC)
			else if(part["band"] != DIAG_BAND_NONE)
				advise("Internal injury detected - seek medical assessment.", part["band"])
			if("abnormal growth" in flags)
				advise("Abnormal growth detected - request imaging.", DIAG_BAND_MODERATE)
	for(var/tag in list(TREAT_TISSUE_REPAIR, TREAT_BURN_CARE))
		if(_band_rank(hints?[tag]) >= _band_rank(DIAG_BAND_SEVERE))
			advise("Severe external injury - seek urgent care.", hints[tag], tag)
			LAZYOR(first_aid, TREAT_ANALGESIC)
	if(hints?[TREAT_GENETIC_REPAIR])
		advise("Genetic damage detected.", hints[TREAT_GENETIC_REPAIR])
	if(hints?[TREAT_ANTITOXIN])
		advise("Toxic exposure detected.", hints[TREAT_ANTITOXIN], TREAT_ANTITOXIN)
	if(!isnull(oxygenation) && oxygenation < 93)
		advise("Low blood oxygen - seek respiratory support.", oxygenation < 85 ? DIAG_BAND_CRITICAL : DIAG_BAND_MODERATE, TREAT_OXYGENATION)
	if(!isnull(blood_percent) && blood_percent < 95)
		advise("Blood loss detected.", qualitative_damage_band(100 - blood_percent, 100), TREAT_BLOOD_RESTORE)
	if(ishuman(patient))
		var/mob/living/carbon/human/H = patient
		if(H.has_known_contagion())
			advise("Contagious illness detected - isolate and seek care.", DIAG_BAND_MODERATE)
		if(H.hepatotoxicity)
			advise("Liver toxicity detected - seek care.", DIAG_BAND_SEVERE)
