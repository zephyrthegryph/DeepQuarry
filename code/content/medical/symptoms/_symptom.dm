// /datum/affliction_symptom — observable presentation of an affliction.
//
// Symptoms are stateless singletons (one per type, from affliction_symptom());
// afflictions hold typepaths in `active_symptoms` and every proc receives the
// afflicted mob and the affliction as arguments.
//
// A symptom is an *expression* of a condition's effect on the body.
// One condition has a weighted pool of symptoms; on creation (and at
// severity milestones) the condition rolls which symptoms are active.
// The symptom is what the patient feels, what bystanders see, and what
// the scanner reports — not the condition itself.
//
// Three independent audience flags decide who learns what:
//   SYMPTOM_AUDIENCE_PATIENT — private cues on conscious self-examine.
//   SYMPTOM_AUDIENCE_PUBLIC  — physical signs on examine.
//   SYMPTOM_AUDIENCE_SCANNER — strings that the body scanner can pick
//     up when reading the patient.
//
// Symptoms don't tick severity. They're a presentation layer that
// reads off the parent condition. They CAN cause minor mechanical
// effects (a "vertigo" symptom might apply a small slowdown), but
// anything load-bearing belongs on the condition itself.
/datum/affliction_symptom
	/// Display name in scanner UI when the symptom is scanner-visible.
	var/name = "symptom" as text
	/// Bitfield of SYMPTOM_AUDIENCE_*.
	var/audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC as num

	/// The phrase the scanner reads when this symptom is active.
	/// Free-form, e.g. "dry cough", "elevated breathing rate".
	var/scanner_phrase as text|null

	/// Third-person clinical description used by reference materials.
	var/clinical_description as text|null

	/// Reference-book category. Symptoms are grouped by visibility:
	///   "Subjective" — felt only by the patient (pain, dizziness)
	///   "Observable" — visible to anyone looking (pallor, bleeding,
	///                  laboured breathing)
	///   "Diagnosable" — picked up only with a scanner or instrument
	///                  (e.g. measurable abdominal tenderness)
	/// A symptom can sensibly belong to several; we pick the dominant
	/// one for grouping, since the book also shows the audience list.
	var/category = "Subjective" as text
	/// Optional finer grouping rendered as a grey subheader in the
	/// book index. Use for theme clusters (e.g. "Pain" / "Vision" /
	/// "Breathing"). Null = no subgroup.
	var/subcategory as text|null

	/// Line shown on the patient's `examine` output when this symptom is
	/// active and externally visible. Use a short physical sign.
	/// Leave null for roleplay cues with no observable physical sign.
	var/examine_line as text|null
	/// A fixed examination site, or the affected organ's external parent.
	/// Unlocated sensations are systemic. They never inherit a bookkeeping organ.
	var/exam_zone as text|null
	var/exam_local = FALSE as num
	/// Null means visible at a glance. A higher band can make a subtle sign obvious.
	var/glance_band as text|null
	var/touch_line as text|null
	/// A specific bedside observation. Never use scanner text or patient sensations for these.
	var/reflex_line as text|null
	var/palpation_cue as text|null
	var/paired_zone as text|null
	var/breath_line as text|null
	/// Additional detail audible only with amplification.
	var/scope_line as text|null
	/// Signed pupil response, negative for constriction and positive for dilation.
	var/pupil_effect = 0 as num
	var/scanner_senses = NONE as num
	var/scanner_vitals = NONE as num
	/// Mechanical and swarm examinations use the same site and audience rules.
	var/sound_line as text|null
	var/response_line as text|null
	var/patient_line as text|null
	/// Relative intensity of this sensation in the private health display.
	var/hud_weight = 1 as num
	var/sensory_overlay as text|null
	var/tremor = FALSE as num
	var/surface_wide = FALSE as num
	var/pupil_check = FALSE as num

/datum/affliction_symptom/proc/on_resolve(mob/living/M, datum/affliction/source) as null
	// Override to undo any persistent effect (e.g. clear a status
	// effect, remove a movement modifier).
	return

/datum/affliction_symptom/proc/tick(mob/living/M, datum/affliction/source) as null
	// An involuntary tremor uses a brief client animation without moving the mob.
	if(tremor && source.severity >= 25 && M?.body && M.stat == CONSCIOUS)
		M.symptom_tremor(source.severity)

/datum/affliction_symptom/proc/is_scanner_visible(datum/diagnostic_profile/P) as num
	if(!(audiences & SYMPTOM_AUDIENCE_SCANNER) || !scanner_phrase)
		return FALSE
	if(P.senses == PRESENT_LAB && !(scanner_senses & PRESENT_LAB))
		return FALSE
	return (!scanner_senses || (P.senses & scanner_senses)) && (!scanner_vitals || (P.vitals & scanner_vitals))


/// The shared singleton for a symptom type.
/proc/affliction_symptom(symptom_type /*: path /datum/affliction_symptom */) as /datum/affliction_symptom
	var/static/list/singletons /*: list(path = /datum/affliction_symptom) */ = list()
	var/datum/affliction_symptom/symptom = singletons[symptom_type]
	if(!symptom)
		symptom = new symptom_type()
		singletons[symptom_type] = symptom
	return symptom

/// Singletons for an affliction's presenting symptoms (for iteration).
/proc/affliction_symptoms_of(datum/affliction/A) as /list /*returns: list(/datum/affliction_symptom|null)*/
	. = list()
	for(var/symptom_type in A?.active_symptoms)
		. += affliction_symptom(symptom_type)

/// A local injury keeps its side. Systemic nerve effects may have a paired fallback.
/datum/affliction_symptom/proc/exam_site(datum/affliction/source) as text
	if(exam_local)
		var/obj/item/organ/site = source.location
		if(istype(site))
			var/tag = istype(site, /obj/item/organ/external) ? site.organ_tag : site.parent_organ
			if(!paired_zone || tag == exam_zone || tag == paired_zone)
				return tag
			if(exam_zone == BP_L_ARM && (tag == BP_L_HAND || tag == BP_R_HAND))
				return tag == BP_L_HAND ? BP_L_ARM : BP_R_ARM
			if(exam_zone == BP_L_LEG && (tag == BP_L_FOOT || tag == BP_R_FOOT))
				return tag == BP_L_FOOT ? BP_L_LEG : BP_R_LEG
	return paired_zone ? null : exam_zone

/datum/affliction_symptom/proc/presents_at(datum/affliction/source, zone as text) as num|text
	var/site = exam_site(source)
	if(site)
		return site == zone
	return surface_wide || (paired_zone && (zone == exam_zone || zone == paired_zone))
