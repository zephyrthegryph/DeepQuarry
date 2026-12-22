// Symptom library: scanner-visible signs for conditions that had none (untreated fracture, cellulitis, profane corruption,
// neurotoxic envenomation). A basic analyzer reads these phrases as signs, a bystander sees the examine line.

/datum/affliction_symptom/bone_crepitus
	exam_local = TRUE
	touch_line = "There is a grating sensation beneath your fingers."
	name = "bone crepitus"
	category = "Diagnosable"
	clinical_description = "A grating sensation and abnormal movement at the break; the limb is guarded and tender over the fracture."
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "grating and abnormal mobility at the injury site"


/datum/affliction_symptom/localised_inflammation
	exam_local = TRUE
	glance_band = "targeted"
	touch_line = "The tissue is warm and swollen."
	name = "localised inflammation"
	category = "Observable"
	clinical_description = "A hot, red, swollen and tender patch of skin over the infected tissue."
	examine_line = "localized redness and swelling"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "local warmth, redness and swelling"


/datum/affliction_symptom/tainted_blood
	scanner_senses = PRESENT_LAB
	patient_line = "a metallic taste and a prickling sensation"
	name = "tainted blood"
	category = "Diagnosable"
	clinical_description = "An unidentified blood contaminant associated with a metallic taste and prickling sensations."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "unidentified material in the blood sample"


/datum/affliction_symptom/neurotoxic_tremor
	tremor = TRUE
	patient_line = "an involuntary hand tremor"
	paired_zone = BP_R_HAND
	exam_zone = BP_L_HAND
	glance_band = "targeted"
	touch_line = "A fine tremor runs through the hand."
	name = "neurotoxic tremor"
	category = "Observable"
	clinical_description = "Fine tremor and burning hypersensitivity along the nerves from a neurotoxic sting."
	examine_line = "hand tremor"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "fine repetitive hand movements"
