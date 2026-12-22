// Symptom library — starter set for trauma / burn / infection conditions.
// New symptoms live alongside these; one symptom per stanza for grep-ability.

// --- Pain ---

/datum/affliction_symptom/sharp_pain
	exam_local = TRUE
	name = "sharp pain"
	category = "Observable"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Sudden, localized pain at the site of injury; intensifies with motion."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


/datum/affliction_symptom/throbbing_pain
	exam_local = TRUE
	name = "throbbing pain"
	category = "Subjective"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Deep, rhythmic pain synchronised with the cardiac cycle."
	audiences = SYMPTOM_AUDIENCE_PATIENT


/datum/affliction_symptom/chest_pain_crushing
	hud_weight = 1.7
	exam_zone = BP_TORSO
	name = "crushing chest pain"
	category = "Observable"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Severe substernal pressure, often radiating; a hallmark of cardiac distress."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


/datum/affliction_symptom/sharp_chest_pain
	hud_weight = 1.4
	exam_zone = BP_TORSO
	name = "sharp chest pain"
	category = "Observable"
	subcategory = SYMPTOM_SUBCATEGORY_PAIN
	clinical_description = "Pleuritic chest pain worsened by inspiration; suggestive of pneumothorax or rib fracture."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC
