// Symptom library — starter set for trauma / burn / infection conditions.
// New symptoms live alongside these; one symptom per stanza for grep-ability.

// --- Diagnostic markers --- scanner-visible findings for conditions
// whose subjective symptoms would otherwise be invisible to medics.

/datum/affliction_symptom/confusion
	sensory_overlay = "haze"
	hud_weight = 1.25
	patient_line = "brief gaps in concentration"
	exam_zone = BP_HEAD
	name = "confusion"
	category = "Observable"
	clinical_description = "Disorientation, slowed cognition, and impaired short-term memory."
	examine_line = "a gaze that drifts out of focus"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


/datum/affliction_symptom/palpitations
	hud_weight = 1.2
	patient_line = "a pounding or skipping heartbeat"
	exam_zone = BP_TORSO
	name = "palpitations"
	category = "Diagnosable"
	clinical_description = "Awareness of irregular or forceful cardiac contractions."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "irregular cardiac rhythm"


/datum/affliction_symptom/abdominal_tenderness
	palpation_cue = "The abdomen is tender where pressure is applied."
	exam_zone = BP_GROIN
	name = "abdominal tenderness"
	category = "Diagnosable"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Pain on palpation of the abdomen; suggests inflammation or internal hemorrhage."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "increased abdominal muscle tension under pressure"


/datum/affliction_symptom/absent_reflex
	exam_local = TRUE
	reflex_line = "There is no visible response to a light tap."
	name = "absent reflex"
	category = "Diagnosable"
	clinical_description = "The limb fails to respond to reflex testing; the affected peripheral nerve is no longer conducting normally."
	audiences = SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "no reflex response in the tested limb"


/datum/affliction_symptom/radiation_reading
	name = "elevated radiation reading"
	category = "Diagnosable"
	clinical_description = "The patient's body is registering above-background ionising radiation. Tissue damage will follow if exposure continues."
	audiences = SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "elevated radiation in tissue"


/datum/affliction_symptom/genetic_instability
	name = "genetic instability"
	category = "Diagnosable"
	clinical_description = "The patient's chromosomes are fragmenting. The genome is no longer transcribing cleanly; mitotically active tissues will degrade first."
	audiences = SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "chromosome abnormalities in sampled cells"
