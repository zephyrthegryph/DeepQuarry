// Symptom library — starter set for trauma / burn / infection conditions.
// New symptoms live alongside these; one symptom per stanza for grep-ability.

// --- Respiratory ---

/datum/affliction_symptom/short_breath
	hud_weight = 1.3
	touch_line = "The chest rises in short, quick movements."
	exam_zone = BP_TORSO
	glance_band = DIAG_BAND_SEVERE
	breath_line = "The breaths are quick and shallow."
	name = "shortness of breath"
	category = "Observable"
	clinical_description = "Subjective sense of inadequate ventilation accompanied by tachypnea."
	examine_line = "rapid shallow breathing"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "elevated respiratory rate"


/datum/affliction_symptom/wet_cough
	patient_line = "a wet cough"
	exam_zone = BP_TORSO
	breath_line = "The cough sounds wet."
	scope_line = "There is a wet rattle between breaths."
	name = "wet cough"
	category = "Observable"
	clinical_description = "Productive cough with audible fluid; suggests pulmonary contusion or fluid accumulation."
	examine_line = "wet cough"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "productive cough with fluid"


/datum/affliction_symptom/wheeze
	exam_zone = BP_TORSO
	glance_band = DIAG_BAND_CRITICAL
	breath_line = "You hear wheezing."
	scope_line = "You hear a whistle on exhalation."
	name = "wheezing"
	category = "Observable"
	clinical_description = "High-pitched musical sound on expiration from narrowed airways."
	examine_line = "wheezing"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "audible wheeze on auscultation"


/datum/affliction_symptom/labored_breathing
	sensory_overlay = "tunnel"
	hud_weight = 1.5
	touch_line = "The chest heaves with each breath."
	exam_zone = BP_TORSO
	breath_line = "Each breath comes with audible effort."
	name = "labored breathing"
	category = "Observable"
	clinical_description = "Visible use of accessory respiratory muscles; each breath requires conscious effort."
	examine_line = "laboured breathing"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "severely labored respiration"
