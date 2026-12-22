// Symptom library — starter set for trauma / burn / infection conditions.
// New symptoms live alongside these; one symptom per stanza for grep-ability.

// --- Patient-only sensations ---

/datum/affliction_symptom/headache
	patient_line = "a headache"
	exam_zone = BP_HEAD
	name = "headache"
	category = "Subjective"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Diffuse cranial pain, frequently retro-orbital."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/dizziness
	sensory_overlay = "haze"
	exam_zone = BP_HEAD
	name = "dizziness"
	category = "Subjective"
	clinical_description = "Transient loss of equilibrium and spatial orientation."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/blurred_vision
	sensory_overlay = "haze"
	exam_zone = O_EYES
	name = "blurred vision"
	category = "Subjective"
	clinical_description = "Reduced visual acuity, particularly at the periphery."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/internal_pressure
	patient_line = "a deep pressure inside the body"
	name = "internal pressure"
	category = "Subjective"
	clinical_description = "Vague visceral pressure without clear localisation; commonly precedes overt hemorrhage."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/fatigue
	sensory_overlay = "tunnel"
	hud_weight = 0.65
	name = "fatigue"
	category = "Subjective"
	clinical_description = "Generalised loss of stamina and concentration disproportionate to recent exertion."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/numbness_arm
	patient_line = "numbness in the arm"
	exam_zone = BP_L_ARM
	paired_zone = BP_R_ARM
	exam_local = TRUE
	name = "numb arm"
	category = "Subjective"
	clinical_description = "Loss of sensation in the affected arm and hand; reduced fine-motor function."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "reduced sensory response in arm"


/datum/affliction_symptom/numbness_leg
	patient_line = "numbness in the leg"
	exam_zone = BP_L_LEG
	paired_zone = BP_R_LEG
	exam_local = TRUE
	name = "numb leg"
	category = "Subjective"
	clinical_description = "Loss of sensation in the affected leg and foot; reduced proprioception."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "reduced sensory response in leg"


/datum/affliction_symptom/burning_limb
	patient_line = "a burning sensation in the limb"
	exam_local = TRUE
	name = "burning limb"
	category = "Subjective"
	clinical_description = "Deep, persistent burning sensation in the affected limb without visible cause."
	audiences = SYMPTOM_AUDIENCE_PATIENT
