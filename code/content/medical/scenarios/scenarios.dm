// Scenario debug verbs — spawn a test patient pre-loaded with a curated
// set of cascading conditions.
//
// Each /datum/medical_scenario subtype names a clinical situation
// and implements apply(H) to seed the right conditions on the right
// organs. Severity defaults to 40 so symptoms appear immediately but
// the player has time to react — no fast-forwarding.
//
// The verbs spawn the standard spawn_medical_dummy human first and
// then apply the scenario. The dummy is sleeping so it doesn't wander
// off mid-test.


// --- Base ---------------------------------------------------------------

/datum/medical_scenario
	/// Display name in the picker.
	var/name = "scenario" as text
	/// One-line clinical hook shown next to the name in the picker.
	var/description = "" as text

/// Default severity for a freshly-seeded condition. Lets symptoms show
/// up immediately on inspection without bypassing the progression curve.
#define SCENARIO_DEFAULT_SEVERITY 40

/datum/medical_scenario/proc/apply(mob/living/carbon/human/H) as null
	return

/// Helper — spawn a condition on the named organ at the given severity.
/// Idempotent; if the same type is already present, leaves it alone.
/datum/medical_scenario/proc/_seed(mob/living/carbon/human/H, organ_tag as text, condition_type /*: path */, severity = SCENARIO_DEFAULT_SEVERITY as num) as /datum/affliction
	var/obj/item/organ/target
	if(organ_tag in list(O_HEART, O_LUNGS, O_BRAIN, O_LIVER, O_KIDNEYS, O_STOMACH, O_INTESTINE, O_SPLEEN, O_APPENDIX, O_EYES))
		target = H.organ_in(organ_tag)
	else
		target = H.get_organ(organ_tag)
	if(!target)
		return null
	var/datum/affliction/C = H.body.find_affliction(condition_type, target)
	if(C)
		return C
	return H.body.afflict(condition_type, target, severity)

/// Apply a real injury to an external organ — goes through the same
/// injure() pipeline as combat hits, so wounds, bleeding, organ state and
/// the trigger system all see it. Sharp hits are punctures (stab wounds).
/// Resistances are bypassed so every scenario presents identically
/// regardless of species.
///
/// Note: injury triggers may roll the matching affliction by themselves;
/// scenarios still call `_seed` afterwards to guarantee the targeted
/// affliction is present (it's idempotent).
/datum/medical_scenario/proc/_apply_external_damage(mob/living/carbon/human/H, organ_tag as text, brute = 0 as num, burn = 0 as num, sharp = FALSE as num) as null
	if(!H.get_organ(organ_tag))
		return
	if(brute)
		H.injure(sharp ? INJURY_PIERCE : INJURY_BLUNT, brute, organ_tag, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
	if(burn)
		H.injure(INJURY_BURN, burn, organ_tag, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)


// --- Curated scenarios --------------------------------------------------

/datum/medical_scenario/sharp_chest_stab
	name = "sharp chest stab"
	description = "Knife wound to the torso. Active hemorrhage, will cascade to shock."

/datum/medical_scenario/sharp_chest_stab/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_TORSO, brute = 45, sharp = TRUE)
	_seed(H, BP_TORSO, /datum/affliction/internal_hemorrhage, 45)


/datum/medical_scenario/severe_burns
	name = "severe burns"
	description = "Burn victim, stage 2 burn shock. Watch the lungs."

/datum/medical_scenario/severe_burns/apply(mob/living/carbon/human/H)
	// Distribute burn damage across multiple organs so the burn_shock
	// stage calculation picks up the body-surface burden.
	for(var/tag in list(BP_TORSO, BP_L_ARM, BP_R_ARM, BP_HEAD))
		_apply_external_damage(H, tag, burn = 30)
	_seed(H, BP_TORSO, /datum/affliction/burn_shock, 50)


/datum/medical_scenario/head_trauma
	name = "head trauma"
	description = "Blunt head injury with concussion. A second hit would be catastrophic."

/datum/medical_scenario/head_trauma/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_HEAD, brute = 25)
	_seed(H, BP_HEAD, /datum/affliction/concussion, 50)


/datum/medical_scenario/double_head_hit
	name = "double head hit"
	description = "Patient took a second blow to an already-concussed head. Subdural hematoma."

/datum/medical_scenario/double_head_hit/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_HEAD, brute = 45)
	_seed(H, BP_HEAD, /datum/affliction/concussion, 35)
	_seed(H, BP_HEAD, /datum/affliction/subdural_hematoma, 45)


/datum/medical_scenario/crush_injury
	name = "crush injury"
	description = "Heavy blunt trauma across multiple limbs. Deep bruising and a fracture."

/datum/medical_scenario/crush_injury/apply(mob/living/carbon/human/H)
	for(var/tag in list(BP_TORSO, BP_L_LEG, BP_R_LEG))
		_apply_external_damage(H, tag, brute = 30)
	_seed(H, BP_TORSO,  /datum/affliction/deep_bruising)
	_seed(H, BP_L_LEG,  /datum/affliction/untreated_fracture, 45)


/datum/medical_scenario/dirty_wound
	name = "dirty wound, sepsis risk"
	description = "Old laceration neglected past first aid. Wound infection has set in."

/datum/medical_scenario/dirty_wound/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_R_ARM, brute = 15, sharp = TRUE)
	var/obj/item/organ/external/arm = H.get_organ(BP_R_ARM)
	if(arm)
		arm.germ_level = INFECTION_LEVEL_TWO
	_seed(H, BP_R_ARM, /datum/affliction/wound_infection, 50)


/datum/medical_scenario/cellulitis_advanced
	name = "advanced cellulitis"
	description = "Infection has progressed past the wound site. Cellulitis with sepsis brewing."

/datum/medical_scenario/cellulitis_advanced/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_R_ARM, brute = 10, sharp = TRUE)
	var/obj/item/organ/external/arm = H.get_organ(BP_R_ARM)
	if(arm)
		arm.germ_level = INFECTION_LEVEL_TWO
	_seed(H, BP_R_ARM, /datum/affliction/wound_infection, 65)
	_seed(H, BP_R_ARM, /datum/affliction/cellulitis, 55)


/datum/medical_scenario/severed_artery
	name = "severed artery"
	description = "Limb with a torn artery. Bleeding fast; treat or lose them to shock."

/datum/medical_scenario/severed_artery/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_L_LEG, brute = 35, sharp = TRUE)
	_seed(H, BP_L_LEG, /datum/affliction/lacerated_artery, 50)


/datum/medical_scenario/chest_crush_pneumo
	name = "chest crush, pneumothorax"
	description = "Sharp chest trauma. Air in the pleural space; respiratory clock starts."

/datum/medical_scenario/chest_crush_pneumo/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_TORSO, brute = 40, sharp = TRUE)
	_seed(H, BP_TORSO, /datum/affliction/pneumothorax, 45)


/datum/medical_scenario/inhalation_burn
	name = "inhalation injury"
	description = "Fire exposure with airway burn. Watch oxygen sat."

/datum/medical_scenario/inhalation_burn/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_HEAD, burn = 30)
	_seed(H, BP_HEAD, /datum/affliction/airway_burn, 50)


/datum/medical_scenario/limb_severed_tendon
	name = "severed tendon"
	description = "Sharp limb injury, tendon cut. Surgical fix only."

/datum/medical_scenario/limb_severed_tendon/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_R_ARM, brute = 15, sharp = TRUE)
	_seed(H, BP_R_ARM, /datum/affliction/tendon_severed)


/datum/medical_scenario/multiple_trauma
	name = "polytrauma"
	description = "Multiple injuries: chest bleed, leg fracture, head concussion."

/datum/medical_scenario/multiple_trauma/apply(mob/living/carbon/human/H)
	_apply_external_damage(H, BP_TORSO, brute = 30, sharp = TRUE)
	_apply_external_damage(H, BP_R_LEG, brute = 35)
	_apply_external_damage(H, BP_HEAD,  brute = 20)
	_seed(H, BP_TORSO, /datum/affliction/internal_hemorrhage, 35)
	_seed(H, BP_R_LEG, /datum/affliction/untreated_fracture, 40)
	_seed(H, BP_HEAD,  /datum/affliction/concussion, 40)


// --- Verbs -------------------------------------------------------------

/// List the curated scenarios, keyed by display label for tgui_input_list.
/proc/_list_medical_scenarios() as /list /*returns: list(text = path)*/
	var/list/L /*: list(text = path) */ = list()
	for(var/T /*: path /datum/medical_scenario */ in subtypesof(/datum/medical_scenario))
		var/datum/medical_scenario/proto /*: path /datum/medical_scenario */ = T
		var/label = "[initial(proto.name)] — [initial(proto.description)]"
		L[label] = T
	return L

/// Shared spawning logic. Creates the dummy, applies the scenario, logs.
/// `silent` hides the scenario name/description from chat so the admin
/// running the random variant has to diagnose the patient blind. The
/// admin log always records the scenario name regardless — silent only
/// affects what the runner sees in their own chat.
/proc/_run_scenario(mob/admin_mob, datum/medical_scenario/scenario_path, silent = FALSE as num) as null
	if(!admin_mob)
		return
	var/turf/T = get_turf(admin_mob)
	if(!T)
		return
	var/mob/living/carbon/human/dummy = new /mob/living/carbon/human(T)
	dummy.set_real_name("Scenario Patient #[rand(1000, 9999)]")
	dummy.name = dummy.real_name
	dummy.status_at_least(STAT_SLEEPING, 60 SECONDS)
	var/datum/medical_scenario/S = proto_of(scenario_path)
	S.apply(dummy)
	if(silent)
		to_chat(admin_mob, span_notice("Spawned [dummy] with a random scenario — diagnose the patient yourself."))
	else
		to_chat(admin_mob, span_notice("Spawned [dummy] with scenario: <b>[S.name]</b> — [S.description]"))
	log_admin("[key_name(admin_mob)] ran medical scenario '[S.name]' on [dummy] at [T].")


ADMIN_VERB(run_medical_scenario, R_DEBUG, "FluffStation Run Medical Scenario", "Spawn a test patient pre-loaded with a curated cascading-condition scenario.", ADMIN_CATEGORY_DEBUG)
	var/list/options /*: list(text = path) */ = _list_medical_scenarios()
	if(!length(options))
		to_chat(user.mob, span_warning("No /datum/medical_scenario subtypes defined."))
		return
	var/mob/answerer = user.mob
	if(QDELETED(answerer))
		return
	open_request(src, /datum/prompt/choice/medical_debug_scenario, PROC_REF(scenario_chosen), answerer = answerer, choices = options)

/datum/prompt/choice/medical_debug_scenario
	question = "Which scenario?"
	title = "FluffStation Medical Scenario"
	rights = R_DEBUG
	timeout = 0
	recheck_on_open = TRUE

/datum/admin_verb/run_medical_scenario/proc/scenario_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/client/user = A.request.answerer?.client
	if(!user)
		return
	var/list/options /*: list(text = path) */ = _list_medical_scenarios()
	if(!length(options))
		to_chat(user.mob, span_warning("No /datum/medical_scenario subtypes defined."))
		return
	var/picked_key = A.request.value
	if(!picked_key)
		return
	var/scenario_type = options[picked_key]
	_run_scenario(user.mob, scenario_type)


ADMIN_VERB(run_random_medical_scenario, R_DEBUG, "FluffStation Run Random Medical Scenario", "Spawn a test patient with one of the curated scenarios picked at random.", ADMIN_CATEGORY_DEBUG)
	var/list/all_types /*: list(path) */ = subtypesof(/datum/medical_scenario)
	if(!length(all_types))
		to_chat(user.mob, span_warning("No /datum/medical_scenario subtypes defined."))
		return
	var/picked = pick(all_types)
	_run_scenario(user.mob, picked, silent = TRUE)
