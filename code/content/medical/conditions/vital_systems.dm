// Vital systems — Airway, Breathing, Circulation — as afflictions.
//
// The ABCs of resuscitation, each a root-cause affliction whose consequence is
// a body factor the physiology (code/modules/body/physiology.dm) reads. None of
// them harms the patient directly: the physiology turns lost ventilation or
// perfusion into oxygen debt, and the debt into hypoxia and brain lesions.
//
//   Airway      airway_obstruction  choking / aspirated vomit / facial trauma
//               airway_edema        allergy / inhalation burns
//               STAT_AIRWAY falls with severity and closes (0) at the complete
//               threshold. Cure: TREAT_AIRWAY (Heimlich, airway kit),
//               TREAT_VASOPRESSOR (adrenaline / inaprovaline) for swelling.
//
//   Breathing   respiratory_arrest  opioid OD, brain herniation, deep hypoxia:
//                                   STAT_RESP_DRIVE 0 while apneic. A bag-valve
//                                   mask or rescue breaths add a drive SUPPORT,
//                                   which can't push past a closed airway.
//               pneumothorax        air trapped in the chest (chest pierce, a
//                                   perforated lung): STAT_LUNG_MECHANICS, and in
//                                   tension STAT_PUMP too. TREAT_DECOMPRESSION
//                                   (needle, chest tube) vents it; a leaking lung
//                                   perforation re-fills it until surgery.
//
//   Circulation cardiac_arrhythmia  rhythm state machine:
//                                   sinus (settling) / tachy (perfusing, unstable)
//                                   / VF (no output, shockable) / asystole
//                                   (no output, NOT shockable). The rhythm's
//                                   stage sets STAT_PUMP. CPR adds a STAT_PUMP
//                                   support; TREAT_DEFIBRILLATION converts VF /
//                                   tachy only; TREAT_VASOPRESSOR coaxes asystole
//                                   back toward VF.
//
// Diagnosis is by symptom (singletons below, all SCANNER-visible) plus the
// rhythm vital (VITALS_RHYTHM, /datum/body/proc/heart_rhythm()) on every
// instrument with an ECG.

// --- Tuning ------------------------------------------------------------------------
/// % per tick an untreated VF degenerates to asystole.
#define ARREST_VF_DECAY_CHANCE 2
/// % per tick, per vasopressor level, that asystole coarsens into VF.
#define ARREST_VASOPRESSOR_CONVERSION 20
/// Severity per tick an unstable tachyarrhythmia gains, before STAT_CARDIAC_IRRITABILITY.
#define CARDIAC_TACHY_PROGRESSION 0.5
/// Respiratory arrest severity at or above which the patient doesn't breathe.
#define RESP_ARREST_APNEA_THRESHOLD 40
/// Pneumothorax severity at which it becomes a tension pneumothorax.
#define PNEUMOTHORAX_TENSION_THRESHOLD 60
/// Drift rate of a pneumothorax with an active leak (and of its resolution once vented).
#define PNEUMOTHORAX_LEAK_RATE 1.5


// --- Airway ---------------------------------------------------------------------------

/datum/affliction/airway
	name = "airway compromise"
	catalogued = FALSE
	category = "Airway"
	biology = BIOLOGY_ORGANIC
	body_plans = BODY_PLAN_HUMANOID
	/// Severity at which the airway is completely closed (no gas exchange).
	var/complete_threshold = 50 as num
	/// Severity a freshly created instance starts at (the base /datum/affliction var).
	initial_severity = 30

/datum/affliction/airway/on_added()
	. = ..()
	if(!severity)
		set_severity(initial_severity)

/// Is the airway closed right now?
/datum/affliction/airway/proc/blocks_airway() as num
	return severity >= complete_threshold

/// Fraction of the airway still open: narrows to half just short of the
/// complete threshold, then closes.
/datum/affliction/airway/proc/patency() as num
	if(blocks_airway())
		return 0
	return 1 - 0.5 * severity / complete_threshold

/// The airway's patency is a factor the physiology reads.
/datum/affliction/airway/proc/patency_table(datum/act/eval/A) as /list /*returns: list(num = null|num)*/
	return alist(STAT_AIRWAY = patency())

CAPABILITIES(/datum/affliction/airway)
	factors(PROC_REF(patency_table), rel = nameof(owner), part = "patency")

/// Something lodged in the airway: food, vomit, blood, a broken jaw.
/datum/affliction/airway_obstruction
	parent_type = /datum/affliction/airway
	name = "airway obstruction"
	catalogued = TRUE
	clinical_description = "Something is lodged in the upper airway — food, aspirated vomit, blood or displaced tissue from facial trauma. A complete obstruction stops all gas exchange: the patient can't breathe, speak or cough. Abdominal thrusts (the Heimlich manoeuvre, help intent on the chest) or an airway kit clear it; a conscious patient may cough a partial one free."
	initial_severity = 60
	// Coughing slowly clears a partial obstruction.
	progression_rate = -0.4
	treated_by = list(TREAT_AIRWAY = 1.0)
	symptom_pool = list(
		/datum/affliction_symptom/choking   = 100,
		/datum/affliction_symptom/stridor   = 40,
		/datum/affliction_symptom/cyanosis  = 50,
	)
	min_symptoms = 1
	max_symptoms = 3
	factors = alist(STAT_ACTION_BLOCKS = ACTION_BLOCK_SPEECH, STAT_HEART_RATE = 15)


/// Swelling of the upper airway: anaphylaxis, inhalation burns.
/datum/affliction/airway_edema
	parent_type = /datum/affliction/airway
	name = "airway edema"
	catalogued = TRUE
	clinical_description = "The tissues of the throat and upper airway are swelling shut — an allergic reaction or an inhalation burn. Breathing grows noisy (stridor) and then stops altogether once the airway closes. A vasopressor (adrenaline; an AllergyPen's inaprovaline in a pinch) shrinks the swelling; an airway kit holds it open."
	complete_threshold = 70
	initial_severity = 30
	// Subsides slowly once the trigger stops; allergens and burns keep adding.
	progression_rate = -0.3
	treated_by = list(TREAT_VASOPRESSOR = 1.5, TREAT_AIRWAY = 0.6, TREAT_ANTIEDEMA = 1.0, TREAT_RESPIRATORY = 0.6)
	symptom_pool = list(
		/datum/affliction_symptom/stridor         = 100,
		/datum/affliction_symptom/facial_swelling = 70,
		/datum/affliction_symptom/wheeze          = 40,
		/datum/affliction_symptom/cyanosis        = 30,
	)
	min_symptoms = 1
	max_symptoms = 3
	factors = alist(STAT_HEART_RATE = 20, STAT_BP_SYSTOLIC = -15)


// --- Breathing ---------------------------------------------------------------------------

/// The patient has stopped breathing on their own.
/datum/affliction/respiratory_arrest
	systemic_singleton = TRUE // C9
	factors = alist(STAT_HEART_RATE = 10)
	name = "respiratory arrest"
	category = "Respiratory"
	clinical_description = "The drive to breathe has failed — an opioid overdose, brain herniation or profound hypoxia. The heart may still beat, but no breaths are taken. Someone must breathe for the patient: a bag-valve mask, or rescue breaths during CPR. The drive returns once its cause is treated."
	biology = BIOLOGY_ORGANIC
	body_plans = BODY_PLAN_HUMANOID
	// The drive recovers on its own once nothing is suppressing it.
	progression_rate = -1
	// Ventilation doesn't cure: a bag-valve mask or rescue breaths support the
	// drive (a body support). Respiratory stimulants hasten recovery.
	treated_by = list(TREAT_STIMULANT = 0.4)
	symptom_pool = list(
		/datum/affliction_symptom/absent_breath_sounds = 100,
		/datum/affliction_symptom/cyanosis             = 70,
		/datum/affliction_symptom/agonal_gasping       = 40,
	)
	min_symptoms = 1
	max_symptoms = 3

/datum/affliction/respiratory_arrest/on_added()
	. = ..()
	if(!severity)
		set_severity(AFFLICTION_SEVERITY_TERMINAL)

/// Not breathing on their own right now.
/datum/affliction/respiratory_arrest/proc/is_apneic() as num
	return severity >= RESP_ARREST_APNEA_THRESHOLD

/// The drive to breathe is a factor the physiology reads: none while apneic.
/datum/affliction/respiratory_arrest/proc/drive_table(datum/act/eval/A) as /list /*returns: list(num = num)*/
	return alist(STAT_RESP_DRIVE = is_apneic() ? 0 : 1 - severity / AFFLICTION_SEVERITY_TERMINAL)

CAPABILITIES(/datum/affliction/respiratory_arrest)
	factors(PROC_REF(drive_table), rel = nameof(owner), part = "drive")

/// Is something still suppressing the drive to breathe?
/datum/affliction/respiratory_arrest/proc/is_sustained() as num
	if(!body)
		return FALSE
	if(body.has_affliction(/datum/affliction/overdose/oxycodone))
		return TRUE
	var/datum/affliction/brain_damage/brain = body.find_affliction(/datum/affliction/brain_damage)
	if(brain?.stage == "Critical")
		return TRUE
	var/datum/affliction/tissue_hypoxia/hypoxia = body.find_affliction(/datum/affliction/tissue_hypoxia)
	return hypoxia && hypoxia.severity >= 85

/// Held while ventilation is sustained; otherwise the arrest recovers at its own rate.
/datum/affliction/respiratory_arrest/current_rate()
	return is_sustained() ? 0 : progression_rate


/// Air trapped in the pleural space, collapsing the lung.
/datum/affliction/pneumothorax
	name = "pneumothorax"
	category = "Chest"
	clinical_description = "Air has leaked into the chest cavity and is collapsing the lung. Left alone the pressure builds into a tension pneumothorax that crushes the heart's return and stops gas exchange. A decompression needle vents it in the field; a chest tube is definitive. If the lung itself is perforated, air keeps leaking back in until the hole is surgically repaired."
	biology = BIOLOGY_ORGANIC
	body_plans = BODY_PLAN_HUMANOID
	progression_rate = 1.0
	treated_by = list(TREAT_DECOMPRESSION = 1.0, TREAT_OCCLUSIVE_SEAL = 0.6, TREAT_OXYGENATION = 0.3)
	symptom_pool = list(
		/datum/affliction_symptom/diminished_breath_sounds = 100,
		/datum/affliction_symptom/labored_breathing        = 80,
		/datum/affliction_symptom/sharp_chest_pain         = 60,
	)
	min_symptoms = 1
	max_symptoms = 3
	// A tense chest crushes the lung.
	organ_damage_threshold = PNEUMOTHORAX_TENSION_THRESHOLD
	organ_damage_type = "internal"
	organ_damage_per_tick = 2
	organ_damage_targets = list(O_LUNGS)
	/// Vented at least once; without an ongoing leak it now resolves.
	var/decompressed = FALSE as num

/datum/affliction/pneumothorax/on_added()
	. = ..()
	if(!severity)
		set_severity(25)

TYPE_TABLE(/datum/affliction/pneumothorax, affliction_stages, list( \
	"Simple" = list( \
		"name" = "pneumothorax", \
		"description" = "A partially collapsed lung. Breath sounds are quiet on the affected side.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/diminished_breath_sounds = 100, \
			/datum/affliction_symptom/short_breath             = 70, \
			/datum/affliction_symptom/sharp_chest_pain         = 60, \
		), \
		"min_symptoms" = 1, \
		"max_symptoms" = 3, \
		"factors" = alist(STAT_SLOWDOWN = 0.5, STAT_LUNG_MECHANICS = 0.7, STAT_RESP_RATE = 6), \
	), \
	"Tension" = list( \
		"name" = "tension pneumothorax", \
		"description" = "Trapped air under pressure has shoved the trachea aside and is crushing the heart's venous return. Decompress now.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/diminished_breath_sounds = 100, \
			/datum/affliction_symptom/tracheal_deviation       = 90, \
			/datum/affliction_symptom/labored_breathing        = 90, \
			/datum/affliction_symptom/cyanosis                 = 60, \
		), \
		"min_symptoms" = 2, \
		"max_symptoms" = 4, \
		"factors" = alist(STAT_SLOWDOWN = 1.5, STAT_ACCURACY = -20, STAT_HEART_RATE = 25, STAT_BP_SYSTOLIC = -25, STAT_RESP_RATE = 12, STAT_LUNG_MECHANICS = 0.25, STAT_PUMP = 0.6), \
	), \
))

/datum/affliction/pneumothorax/recompute_stage_from_severity()
	_apply_stage(severity >= PNEUMOTHORAX_TENSION_THRESHOLD ? "Tension" : "Simple")

/// A perforated lung that isn't being held by treatment keeps leaking air.
/datum/affliction/pneumothorax/proc/leak_active() as num
	if(!istype(owner, /mob/living/carbon/human))
		return FALSE
	var/mob/living/carbon/human/H = owner
	var/obj/item/organ/internal/lungs = H.organ_in(O_LUNGS)
	if(!lungs)
		return FALSE
	var/datum/affliction/lesion/perforation/P = lungs.find_lesion(/datum/affliction/lesion/perforation)
	return P && !P.is_stabilised()

/// An active leak builds pressure faster; once vented with no leak it resolves.
/datum/affliction/pneumothorax/current_rate()
	if(leak_active())
		return PNEUMOTHORAX_LEAK_RATE
	return decompressed ? -PNEUMOTHORAX_LEAK_RATE : progression_rate

/datum/affliction/pneumothorax/receive_tagged_treatment(tag as text, amount as num, continuous = FALSE as num)
	if(tag == TREAT_DECOMPRESSION)
		decompressed = TRUE
	return ..()


// --- Circulation ---------------------------------------------------------------------------

/// A disordered heart rhythm. The state machine lives in `rhythm`; severity is
/// electrical instability (pinned at 100 while the heart has no output).
/datum/affliction/cardiac_arrhythmia
	systemic_singleton = TRUE // C9
	name = "cardiac arrhythmia"
	category = "Circulation"
	clinical_description = "The heart's electrical rhythm has broken down. A fast unstable rhythm still pumps but degenerates if untreated. Ventricular fibrillation (VF) and asystole pump nothing: the patient collapses, the brain starts dying within minutes, and only CPR buys time. A defibrillator converts VF but cannot restart a flatline — asystole needs CPR and a vasopressor (adrenaline) until it coarsens into a shockable rhythm."
	biology = BIOLOGY_ORGANIC
	body_plans = BODY_PLAN_HUMANOID
	// Set per rhythm by set_rhythm().
	progression_rate = 0
	treated_by = list(
		TREAT_CARDIAC = 1.0,
		TREAT_CIRCULATORY = 0.6,
		TREAT_DEFIBRILLATION = 1.0,
		TREAT_CHEST_COMPRESSION = 1.0,
	)
	worsened_by_tags = list(TREAT_STIMULANT = 0.8)
	min_symptoms = 1
	max_symptoms = 3
	/// CARDIAC_RHYTHM_*.
	var/rhythm = CARDIAC_RHYTHM_VF as num

/datum/affliction/cardiac_arrhythmia/on_added()
	. = ..()
	set_rhythm(rhythm)

TYPE_TABLE(/datum/affliction/cardiac_arrhythmia, affliction_stages, list( \
	"Sinus" = list( \
		"name" = "post-arrest rhythm", \
		"description" = "The rhythm has been restored and is settling. Monitor; it resolves on its own.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/rhythm_finding/sinus = 100, \
			/datum/affliction_symptom/palpitations         = 30, \
		), \
		"min_symptoms" = 1, \
		"max_symptoms" = 2, \
		"consciousness_at_max" = 0, \
	), \
	"Tachycardia" = list( \
		"name" = "unstable tachyarrhythmia", \
		"description" = "A fast, disorganised rhythm that still perfuses the body. Cardiac drugs settle it; stimulants push it over into VF.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/rhythm_finding/tachy = 100, \
			/datum/affliction_symptom/palpitations         = 80, \
			/datum/affliction_symptom/dizziness            = 40, \
			/datum/affliction_symptom/pallor               = 40, \
		), \
		"min_symptoms" = 2, \
		"max_symptoms" = 3, \
		"consciousness_at_max" = 0, \
		"factors" = alist(STAT_HEART_RATE = 55, STAT_BP_SYSTOLIC = -15, STAT_PUMP = 0.85), \
	), \
	"VF" = list( \
		"name" = "ventricular fibrillation", \
		"description" = "The ventricles quiver without pumping. No pulse, no blood pressure. Shockable: defibrillate, and keep up CPR until the paddles are ready.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/rhythm_finding/vf = 100, \
			/datum/affliction_symptom/absent_pulse      = 100, \
			/datum/affliction_symptom/cyanosis          = 70, \
		), \
		"min_symptoms" = 2, \
		"max_symptoms" = 3, \
		"consciousness_at_max" = 200, \
		"factors" = alist(STAT_PUMP = 0), \
	), \
	"Asystole" = list( \
		"name" = "asystole", \
		"description" = "A flatline. No electrical activity to shock. CPR and a vasopressor may coarsen it into VF, which can then be shocked.", \
		"symptom_pool" = list( \
			/datum/affliction_symptom/rhythm_finding/asystole = 100, \
			/datum/affliction_symptom/absent_pulse            = 100, \
			/datum/affliction_symptom/cyanosis                = 70, \
		), \
		"min_symptoms" = 2, \
		"max_symptoms" = 3, \
		"consciousness_at_max" = 200, \
		"factors" = alist(STAT_PUMP = 0), \
	), \
))

/datum/affliction/cardiac_arrhythmia/recompute_stage_from_severity()
	switch(rhythm)
		if(CARDIAC_RHYTHM_SINUS)
			_apply_stage("Sinus")
		if(CARDIAC_RHYTHM_TACHY)
			_apply_stage("Tachycardia")
		if(CARDIAC_RHYTHM_VF)
			_apply_stage("VF")
		else
			_apply_stage("Asystole")

/// Does this rhythm move blood?
/datum/affliction/cardiac_arrhythmia/proc/is_perfusing() as num
	return rhythm == CARDIAC_RHYTHM_SINUS || rhythm == CARDIAC_RHYTHM_TACHY

/// Can a defibrillator convert this rhythm?
/datum/affliction/cardiac_arrhythmia/proc/is_shockable() as num
	return rhythm == CARDIAC_RHYTHM_VF || rhythm == CARDIAC_RHYTHM_TACHY

/// Is someone doing chest compressions (a cardiac-output support)?
/datum/affliction/cardiac_arrhythmia/proc/is_receiving_compressions() as num
	return body?.is_supported(STAT_PUMP)

/// Move to `new_rhythm`, resetting its severity and progression.
/datum/affliction/cardiac_arrhythmia/proc/set_rhythm(new_rhythm as num) as null
	// Instability carries over only from a rhythm that was pumping; a fresh
	// affliction (created as VF) or a pulseless one starts a tachycardia afresh.
	if(new_rhythm == CARDIAC_RHYTHM_TACHY && !is_perfusing())
		set_severity(0)
	rhythm = new_rhythm
	switch(rhythm)
		if(CARDIAC_RHYTHM_SINUS)
			progression_rate = -2
			set_severity(20)
		if(CARDIAC_RHYTHM_TACHY)
			progression_rate = CARDIAC_TACHY_PROGRESSION
			set_severity(max(severity, 40))
		else
			progression_rate = 0
			set_severity(AFFLICTION_SEVERITY_TERMINAL)
	recompute_stage_from_severity()
	var/mob/living/carbon/human/H = owner
	if(istype(H) && !is_perfusing())
		H.set_pulse(PULSE_NONE)
	if(body)
		body.invalidate(BODY_DIRTY_VITALS)

/// Electrical cardioversion. Returns TRUE if the rhythm converted.
/datum/affliction/cardiac_arrhythmia/proc/defibrillate() as num
	if(!is_shockable())
		return FALSE
	var/mob/living/carbon/human/H = owner
	var/obj/item/organ/internal/heart/heart = istype(H) ? H.organ_in(O_HEART) : null
	if(!heart || heart.is_broken())
		return FALSE
	set_rhythm(CARDIAC_RHYTHM_SINUS)
	body?.begin_revival_grace("cardioversion")
	return TRUE

/// Asystole + a vasopressor in the blood: chance the rhythm coarsens into VF.
/datum/affliction/cardiac_arrhythmia/proc/try_vasopressor_conversion() as num
	if(rhythm != CARDIAC_RHYTHM_ASYSTOLE || !body)
		return FALSE
	var/list/levels /*: list(text = num) */ = body.treatment_levels()
	var/level = levels?[TREAT_VASOPRESSOR]
	if(!level || !prob(min(60, ARREST_VASOPRESSOR_CONVERSION * level)))
		return FALSE
	set_rhythm(CARDIAC_RHYTHM_VF)
	return TRUE

/// Instant mechanisms: shocks and compressions act on the rhythm, not severity.
/// Drugs (and everything else) can't settle a rhythm that isn't pumping them
/// anywhere.
/datum/affliction/cardiac_arrhythmia/receive_tagged_treatment(tag as text, amount as num, continuous = FALSE as num)
	switch(tag)
		if(TREAT_DEFIBRILLATION)
			return defibrillate() ? 1 : 0
		if(TREAT_CHEST_COMPRESSION)
			try_vasopressor_conversion()
			return 0
	if(!is_perfusing())
		return 0
	return ..()

/datum/affliction/cardiac_arrhythmia/tick()
	// An unstable rhythm degenerates faster in an irritable (hypoxic) heart.
	if(rhythm == CARDIAC_RHYTHM_TACHY && body)
		progression_rate = CARDIAC_TACHY_PROGRESSION * body.owner.cardiac_irritability
	if(!is_perfusing())
		arrest_tick()
		if(QDELETED(src) || !body)
			return
	..()
	if(QDELETED(src) || !body)
		return
	if(rhythm == CARDIAC_RHYTHM_TACHY && severity >= AFFLICTION_SEVERITY_TERMINAL)
		set_rhythm(CARDIAC_RHYTHM_VF)

/// One tick without cardiac output: the rhythm drifts (VF fades to asystole,
/// slower under CPR; vasopressors coarsen asystole to VF). The lost output
/// itself is STAT_PUMP 0, which the physiology turns into oxygen debt.
/datum/affliction/cardiac_arrhythmia/proc/arrest_tick() as null
	var/compressed = is_receiving_compressions()
	switch(rhythm)
		if(CARDIAC_RHYTHM_VF)
			var/decay = (compressed ? ARREST_VF_DECAY_CHANCE / 2 : ARREST_VF_DECAY_CHANCE) * (body ? body.owner.cardiac_irritability : 1)
			if(prob(decay))
				set_rhythm(CARDIAC_RHYTHM_ASYSTOLE)
		if(CARDIAC_RHYTHM_ASYSTOLE)
			try_vasopressor_conversion()


// --- Human integration ----------------------------------------------------------------------

/// Is something stopping this mob taking a breath (closed airway, apnea)?
/mob/living/carbon/proc/breath_blocked() as num
	return FALSE

/// No air moves: the physiology's ventilation (drive, supports, mechanics and
/// airway together) is below the apnea threshold.
/mob/living/carbon/human/breath_blocked()
	var/ventilation = body?.ventilation()
	return !isnull(ventilation) && ventilation < PHYSIOLOGY_APNEA_VENTILATION

/// Is the upper airway closed? (Blocks rescue breaths and bag-valve masks too.)
/mob/living/carbon/human/proc/airway_obstructed() as num
	for(var/datum/affliction/airway/A in body?.afflictions)
		if(A.blocks_airway())
			return TRUE
	return FALSE

/mob/living/carbon/human/proc/cardiac_arrhythmia() as /datum/affliction/cardiac_arrhythmia
	return body?.find_affliction(/datum/affliction/cardiac_arrhythmia)

/// Is the heart moving blood? (No heart organ is handled by the pulse code.)
/mob/living/carbon/human/proc/has_cardiac_output() as num
	var/datum/affliction/cardiac_arrhythmia/A = cardiac_arrhythmia()
	return !A || A.is_perfusing()

/// Push the heart into `rhythm` (only ever toward a worse rhythm).
/mob/living/carbon/human/proc/induce_arrhythmia(rhythm = CARDIAC_RHYTHM_VF as num) as /datum/affliction/cardiac_arrhythmia
	if(!should_have_organ(O_HEART) || !organ_in(O_HEART))
		return null
	var/datum/affliction/cardiac_arrhythmia/A = cardiac_arrhythmia()
	if(A)
		if(rhythm > A.rhythm)
			A.set_rhythm(rhythm)
		return A
	A = body?.afflict(/datum/affliction/cardiac_arrhythmia)
	if(A && A.rhythm != rhythm)
		A.set_rhythm(rhythm)
	return A

/// Deliver a shock across the heart. TRUE if a shockable rhythm converted.
/mob/living/carbon/human/proc/defibrillate_heart() as num
	return mend(TREAT_DEFIBRILLATION, 1) > 0


// --- Symptoms ----------------------------------------------------------------------------------

/datum/affliction_symptom/choking
	sensory_overlay = "tunnel"
	hud_weight = 2
	patient_line = "difficulty getting air in"
	exam_zone = BP_TORSO
	breath_line = "Air movement sounds obstructed."
	name = "choking"
	category = "Observable"
	subcategory = "Breathing"
	clinical_description = "Hands at the throat, unable to speak or breathe: a foreign body in the airway."
	examine_line = "obstructed breathing"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "restricted upper airway flow"


/datum/affliction_symptom/stridor
	hud_weight = 1.6
	patient_line = "difficulty drawing breath through a tight throat"
	exam_zone = BP_TORSO
	breath_line = "You hear a high rasp on inhalation."
	scope_line = "The rasp is loudest over the upper airway during inspiration."
	name = "stridor"
	category = "Observable"
	subcategory = "Breathing"
	clinical_description = "A harsh, high-pitched noise on inspiration from a narrowed upper airway."
	examine_line = "rasping breaths"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "inspiratory stridor"


/datum/affliction_symptom/facial_swelling
	patient_line = "tightness across the face"
	exam_zone = BP_HEAD
	glance_band = DIAG_BAND_SEVERE
	touch_line = "The soft tissue is swollen."
	name = "facial swelling"
	category = "Observable"
	subcategory = "Breathing"
	clinical_description = "Swollen lips, tongue and face — angioedema from an allergic reaction or burns."
	examine_line = "facial swelling"
	audiences = SYMPTOM_AUDIENCE_PATIENT | SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "angioedema of the face and tongue"


/datum/affliction_symptom/absent_breath_sounds
	touch_line = "You feel no chest movement."
	exam_zone = BP_TORSO
	breath_line = "You hear no air movement."
	name = "absent breath sounds"
	category = "Diagnosable"
	subcategory = "Breathing"
	clinical_description = "No chest rise and nothing heard over the lungs: the patient is not breathing."
	examine_line = "no chest movement"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "no spontaneous respiration"

/datum/affliction_symptom/agonal_gasping
	exam_zone = BP_TORSO
	examine_line = "isolated, irregular gasps"
	breath_line = "Long silences separate isolated gasps."
	name = "agonal gasping"
	category = "Observable"
	subcategory = "Breathing"
	clinical_description = "Occasional reflexive gasps from a failing brainstem. Not real breathing."
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "agonal respirations"


/datum/affliction_symptom/diminished_breath_sounds
	exam_zone = BP_TORSO
	breath_line = "Breathing sounds quieter than expected."
	scope_line = "Breath sounds are much quieter on one side."
	name = "diminished breath sounds"
	category = "Diagnosable"
	subcategory = "Breathing"
	clinical_description = "Quiet or absent breath sounds over one side of the chest: a collapsed lung."
	audiences = SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "unilateral loss of breath sounds"

/datum/affliction_symptom/tracheal_deviation
	touch_line = "The windpipe sits off to one side."
	exam_zone = BP_TORSO
	glance_band = "targeted"
	name = "tracheal deviation"
	category = "Observable"
	subcategory = "Breathing"
	clinical_description = "The windpipe shoved to one side by pressure in the chest: a tension pneumothorax."
	examine_line = "displaced windpipe"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "tracheal deviation with distended neck veins"

/datum/affliction_symptom/absent_pulse
	exam_zone = BP_HEAD
	name = "absent pulse"
	category = "Diagnosable"
	subcategory = "Circulation"
	clinical_description = "No palpable pulse and no measurable blood pressure: the heart is not pumping."
	examine_line = "grey skin"
	audiences = SYMPTOM_AUDIENCE_PUBLIC | SYMPTOM_AUDIENCE_SCANNER
	scanner_phrase = "no palpable pulse"

/datum/affliction_symptom/rhythm_finding
	scanner_vitals = VITALS_RHYTHM
	name = "abnormal cardiac rhythm"
	clinical_description = "A heart rhythm the monitor reads as wrong: too fast, irregular, fibrillating or flat. Only instruments that read the heart show it; the rhythm decides whether to shock, compress or give drugs."
	category = "Diagnosable"
	subcategory = "Circulation"
	audiences = SYMPTOM_AUDIENCE_SCANNER

/datum/affliction_symptom/rhythm_finding/sinus
	name = "post-arrest sinus rhythm"
	clinical_description = "A restored, still-settling normal rhythm."
	scanner_phrase = "sinus rhythm with post-arrest ectopy"

/datum/affliction_symptom/rhythm_finding/tachy
	name = "tachyarrhythmia"
	clinical_description = "A fast, irregular rhythm that still perfuses."
	scanner_phrase = "irregular tachycardia"

/datum/affliction_symptom/rhythm_finding/vf
	name = "ventricular fibrillation"
	clinical_description = "Chaotic quivering with no output. Shockable."
	scanner_phrase = "disorganized ventricular activity without effective contractions"

/datum/affliction_symptom/rhythm_finding/asystole
	name = "asystole"
	clinical_description = "A flatline: no electrical activity. Not shockable."
	scanner_phrase = "no detectable cardiac electrical activity"

#undef ARREST_VF_DECAY_CHANCE
#undef CARDIAC_TACHY_PROGRESSION
#undef ARREST_VASOPRESSOR_CONVERSION
#undef RESP_ARREST_APNEA_THRESHOLD
#undef PNEUMOTHORAX_TENSION_THRESHOLD
#undef PNEUMOTHORAX_LEAK_RATE
