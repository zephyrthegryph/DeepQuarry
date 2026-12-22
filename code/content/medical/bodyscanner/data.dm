// Body scanner data builder.
//
// The patient's condition is the body scanner profile's diagnosis
// (code/modules/medical/diagnosis/): vitals, findings (conditions, lesions,
// wounds and presenting signs, with trends and hints) and per-limb bands,
// rendered by /datum/diagnosis/proc/report_data() into `diagnosis`.
//
// Per-limb and per-organ state (bands, fractures, bleeding, prostheses,
// necrosis, missing organs, implants) is the diagnosis `parts` list built by
// /datum/body/humanoid/diagnose_parts(). Alongside it: identity, abnormality
// flags and reagents.

/obj/machinery/bodyscanner/proc/build_tgui_data() as /list /*returns: list(text = json)*/
	var/list/data = list()
	var/mob/living/carbon/human/occupant = occupant_of(src)
	data["occupied"] = occupant ? TRUE : FALSE

	if(!(occupant && ishuman(occupant)))
		data["occupant"] = null
		return data

	var/mob/living/carbon/human/H = occupant
	var/list/occupantData = list()

	emit_identity(H, occupantData)
	emit_status(H, occupantData)
	emit_vitals(H, occupantData)
	emit_abnormalities(H, occupantData)
	emit_reagents(H, occupantData)

	var/datum/diagnosis/D = H.diagnose(/datum/diagnostic_profile/body_scanner, src) // D9: this scanner's baseline; the UI refresh doesn't move it
	occupantData["diagnosis"] = D.report_data()
	occupantData["healthBand"] = D.band
	occupantData["worstFinding"] = D.worst_finding_band()
	spent(D)

	// Pass-through fields the upstream layer still expects (vore prey
	// detection etc.). build_tgui_data fills them via the existing
	// helper so we keep parity with non-FluffStation features.
	occupantData = get_vored_occupant_data(occupantData, H)

	data["occupant"] = occupantData
	return data


// --- field emitters -----------------------------------------------------

/obj/machinery/bodyscanner/proc/emit_identity(mob/living/carbon/human/H, list/out) as null
	out["name"] = H.name
	var/species_text = H.species.name
	if(H.bio.custom_species)
		if(H.species.name == SPECIES_CUSTOM || H.species.name == SPECIES_HANNER)
			species_text = "[H.bio.custom_species]"
		else
			species_text = "[H.bio.custom_species] \[Similar biology to [H.species.name]\]"
	out["species"] = species_text


/obj/machinery/bodyscanner/proc/emit_status(mob/living/carbon/human/H, list/out) as null
	var/stat = H.stat
	var/fakedeath = FALSE
	if(H.status_flags & FAKEDEATH)
		stat = DEAD
		fakedeath = TRUE
	out["stat"] = stat
	out["fakedeath"] = fakedeath


/obj/machinery/bodyscanner/proc/emit_vitals(mob/living/carbon/human/H, list/out) as null
	out["paralysisSeconds"] = (H.status_flags & FAKEDEATH) ? 0 : round(H.status_seconds(STAT_PARALYZED))


/obj/machinery/bodyscanner/proc/emit_abnormalities(mob/living/carbon/human/H, list/out) as null
	out["hasVirus"] = H.is_infective()
	out["hasBorer"] = H.has_brain_worms() || FALSE
	out["blind"] = (H.sdisabilities & BLIND)
	out["nearsighted"] = H.is_nearsighted()
	out["brokenspine"] = (H.disabilities() & SPINE)
	out["husked"] = (H.has_mutation(HUSK))

	out["hasWithdrawl"] = FALSE
	for(var/list/entry as anything in H.diagnostic_dependence(scan_level))
		if(entry["withdrawal"])
			out["hasWithdrawl"] = TRUE
			break

	out["allergens"] = assembly_allergy_list(H.species.allergens, H.species.medallergens)
	out["hasAllergens"] = islist(out["allergens"])

	var/list/wire_colors /*: list(text = text) */ = H.body_effect_wire_colors()
	out["colourblind"] = wire_colors ? LAZYLEN(wire_colors) : null


/obj/machinery/bodyscanner/proc/emit_reagents(mob/living/carbon/human/H, list/out) as null
	out["reagents"] = diagnostic_reagents(H.reagents, scan_level)
	out["ingested"] = diagnostic_reagents(H.ingested, scan_level)

/// The scanner's prosthesis label for an internal organ (D7: the robotic LEVEL is compared,
/// not a bit of the status bitfield that happened to share ORGAN_ASSISTED's value).
/proc/bodyscanner_organ_kind(obj/item/organ/I) as text
	if(I.robotic == ORGAN_ASSISTED)
		return "Assisted"
	if(I.is_robotic())
		return "Mechanical"
	return null
