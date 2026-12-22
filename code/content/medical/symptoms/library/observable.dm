// Symptom library — starter set for trauma / burn / infection conditions.
// New symptoms live alongside these; one symptom per stanza for grep-ability.

// --- Public + scanner (visible signs) ---

/datum/affliction_symptom/pallor
	exam_zone = O_MOUTH
	name = "pallor"
	category = "Observable"
	clinical_description = "Pale complexion from reduced peripheral perfusion; visible in mucous membranes."
	examine_line = "pallor"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "abnormally pale skin"


/datum/affliction_symptom/cyanosis
	exam_zone = O_MOUTH
	glance_band = DIAG_BAND_SEVERE
	name = "cyanosis"
	category = "Observable"
	clinical_description = "Bluish discolouration of the lips and extremities indicating impaired oxygenation."
	examine_line = "bluish lips and fingertips"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "cyanosis of the lips and extremities"


/datum/affliction_symptom/bleeding_visible
	touch_line = "Fresh blood wets the surface."
	exam_local = TRUE
	name = "external bleeding"
	category = "Observable"
	clinical_description = "Active blood loss from an external wound; the rate indicates vessel involvement."
	examine_line = "heavy bleeding"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "active external blood loss"


/datum/affliction_symptom/jaundice
	exam_zone = O_EYES
	glance_band = "targeted"
	name = "jaundice"
	category = "Observable"
	clinical_description = "Yellow tinge to the skin and the whites of the eyes from accumulated metabolic byproducts the liver can no longer clear."
	examine_line = "yellowing of the whites of the eyes"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "yellow discoloration of the sclera"


/datum/affliction_symptom/chills
	tremor = TRUE
	hud_weight = 0.8
	name = "chills"
	category = "Observable"
	clinical_description = "Involuntary shivering and a subjective sensation of cold."
	examine_line = "shivering"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


/datum/affliction_symptom/fever_sensation
	patient_line = "waves of heat"
	exam_zone = BP_HEAD
	glance_band = DIAG_BAND_SEVERE
	name = "feverish sensation"
	category = "Observable"
	clinical_description = "Warmth across the body and flushed skin, often without measurable core temperature change."
	examine_line = "flushing and sweat"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


/datum/affliction_symptom/cold_mottled_skin
	exam_local = TRUE
	glance_band = "targeted"
	touch_line = "The skin is unusually cold to the touch."
	name = "cold, mottled skin"
	category = "Observable"
	clinical_description = "Patches of grey-purple discoloration over the affected tissue, cold to the touch. The tissue underneath has died."
	examine_line = "mottled skin"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "patchy discoloration with reduced tissue perfusion"


/datum/affliction_symptom/unsteady_gait
	name = "unsteady gait"
	category = "Observable"
	clinical_description = "The patient sways or stumbles when standing or walking; balance and proprioception are impaired."
	examine_line = "unsteady gait"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "uneven stride and poor balance"


/datum/affliction_symptom/pupillary_asymmetry
	pupil_check = TRUE
	exam_zone = O_EYES
	glance_band = "targeted"
	name = "uneven pupils"
	category = "Observable"
	clinical_description = "The patient's pupils are unequal in size. A reliable sign of raised intracranial pressure or focal brain injury."
	examine_line = "unequal pupils"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "unequal pupil diameters"


/datum/affliction_symptom/cloudy_eye
	exam_zone = O_EYES
	glance_band = "targeted"
	name = "cloudy eye"
	category = "Observable"
	clinical_description = "The lens or retina is visibly damaged; the eye looks dull and unresponsive to light."
	examine_line = "cloudy eye"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "reduced retinal definition"


/datum/affliction_symptom/limb_weakness
	touch_line = "The limb offers little resistance to movement."
	exam_local = TRUE
	glance_band = DIAG_BAND_SEVERE
	name = "limb weakness"
	category = "Observable"
	clinical_description = "The patient can't fully extend or grip with the affected limb; motor control on one side is reduced."
	examine_line = "limp limb"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "reduced force in affected limb"


/datum/affliction_symptom/skin_burns_minor
	touch_line = "The skin feels hot and tight."
	exam_local = TRUE
	glance_band = "targeted"
	name = "early radiation burns"
	category = "Observable"
	clinical_description = "Patchy erythema and skin breakdown — an early dermal sign of radiation exposure that precedes overt sickness."
	examine_line = "raw skin"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "patchy superficial skin damage"


// --- Chem side-effect symptoms ----------------------------------------
// Drip when a chem above its threshold spawns a side condition.

/datum/affliction_symptom/drowsy
	sensory_overlay = "tunnel"
	patient_line = "heavy eyelids and difficulty staying awake"
	exam_zone = BP_HEAD
	glance_band = DIAG_BAND_SEVERE
	name = "drowsiness"
	category = "Observable"
	clinical_description = "Slowed responses and a tendency to drift off — typical of opioid analgesia."
	examine_line = "drooping eyelids"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "reduced response to stimulation"


/datum/affliction_symptom/jittery
	tremor = TRUE
	hud_weight = 0.75
	patient_line = "small involuntary twitches"
	exam_zone = BP_L_HAND
	paired_zone = BP_R_HAND
	examine_line = "small, restless finger movements"
	glance_band = "targeted"
	name = "jitteriness"
	category = "Observable"
	clinical_description = "Restless small movements and an unsettled affect — typical of stimulant or neuro-activating chems."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC


// Nausea is primarily a subjective sensation, but severe enough nausea
// makes the patient vomit — which is visible. Modelled as PATIENT for
// the steady queasy drip and PUBLIC for the occasional retching/heaving
// event a medic can see across the room. Public chance is intentionally
// low: vomiting is the punctuation, not the constant.
/datum/affliction_symptom/nausea
	exam_zone = BP_GROIN
	name = "nausea"
	category = "Observable"
	clinical_description = "Urge to vomit; frequently autonomic rather than gastric in origin. Severe enough nausea produces intermittent vomiting that's visible to bystanders."
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC
