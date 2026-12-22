// Symptom library: seizure and bone presentations (see conditions/seizure.dm and conditions/malunion.dm).
// Same conventions as the rest of the library (observable.dm): message tables per subtype, one symptom per stanza.

// --- Seizure ---

/// The patient shakes and falls: while the condition runs, every tick keeps them jittering and floored.
/datum/affliction_symptom/convulsions
	tremor = TRUE
	hud_weight = 2
	name = "convulsions"
	category = "Observable"
	clinical_description = "Rhythmic, uncontrolled jerking of the whole body; the patient cannot stand or act until it passes."
	examine_line = "convulsions"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "convulsions"


/datum/affliction_symptom/convulsions/tick(mob/living/M, datum/affliction/source)
	. = ..()
	if(!M || !source)
		return
	M.status_at_least(STAT_JITTERY, 100)
	M.status_at_least(STAT_WEAKENED, 3)


/// Nobody home: the seizure has taken the patient's awareness.
/datum/affliction_symptom/unresponsive
	name = "unresponsive"
	category = "Observable"
	clinical_description = "No purposeful response to voice or touch; the eyes are open but unfocused."
	examine_line = "unresponsiveness"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "unresponsive to stimuli"


// --- Bone ---

/// The dull ache of a bone that healed crooked, or of a drug that forces bone growth. Masked by HIDE_PAIN like every pain sign.
/datum/affliction_symptom/bone_ache
	patient_line = "a deep ache in the bone"
	exam_local = TRUE
	name = "bone ache"
	category = "Subjective"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "A deep, dull ache in the long bones, worse with weight and weather."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "deep bone ache"
