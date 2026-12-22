// LINDA atmospherics rewrite (commit 6fdac16ef1). gas_mixture var accesses (e.g. mix.total_moles) converted to proc calls (mix.total_moles()) for the LINDA engine API. Bulk rewrite by tools/verdigris/linda_rewrite_fluff_atmos.py.
// Bracketed at file-header rather than per-hunk because the
// edits are mechanical and span the whole file; the commit SHA
// is the source of truth for per-line diff context.

//Stand-in until this is made more lore-friendly.
/datum/species/xenos
	name = SPECIES_XENO
	name_plural = "Xenomorphs"

	default_language = LANGUAGE_XENOLINGUA
	language = LANGUAGE_HIVEMIND
	assisted_langs = list()
	unarmed_types = list(/datum/unarmed_attack/claws/strong/xeno, /datum/unarmed_attack/bite/strong/xeno)
	hud_type = /datum/hud_data/alien
	rarity_value = 3

	has_fine_manipulation = 0
	siemens_coefficient = 0
	gluttonous = 2

	factor_baseline = alist(STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 1.75)
	// Hardened carapace. (brute)
	// Weak to fire. (burn)

	warning_low_pressure = 50
	hazard_low_pressure = -1

	cold_level_1 = 50
	cold_level_2 = -1
	cold_level_3 = -1

	flags =  NO_DNA | NO_SLEEVE | NO_PAIN | NO_SLIP | NO_POISON | NO_MINOR_CUT | NO_INFECT | NO_DEFIB | THICK_SKIN
	spawn_flags = SPECIES_IS_RESTRICTED

	reagent_tag = IS_XENOS

	blood_color = "#05EE05"
	flesh_color = "#282846"
	gibbed_anim = "gibbed-a"
	dusted_anim = "dust-a"
	death_message = "lets out a guttural screech, green blood bubbling from its maw."
	death_sound = 'sound/voice/hiss6.ogg'

	speech_sounds = list('sound/voice/hiss1.ogg','sound/voice/hiss2.ogg','sound/voice/hiss3.ogg','sound/voice/hiss4.ogg')
	speech_chance = 75

	virus_immune = 1

	breath_type = null
	poison_type = null

	vision_flags = SEE_SELF|SEE_MOBS|SEE_TURFS
	darksight = 10

	has_organ = list(
		O_HEART =    /obj/item/organ/internal/heart,
		O_BRAIN =    /obj/item/organ/internal/brain/xeno,
		O_PLASMA =   /obj/item/organ/internal/xenos/plasmavessel,
		O_HIVE =     /obj/item/organ/internal/xenos/hivenode,
		O_NUTRIENT = /obj/item/organ/internal/diona/nutrients,
		O_STOMACH =		/obj/item/organ/internal/stomach/xeno,
		O_INTESTINE =	/obj/item/organ/internal/intestine/xeno
		)

	bump_flag = ALIEN
	swap_flags = ~HEAVY
	push_flags = (~HEAVY) ^ ROBOT

	var/alien_number = 0 as num
	var/caste_name = "creature" as text // Used to update alien name.
	var/weeds_heal_rate = 1 as num     // Health regen on weeds.
	var/weeds_plasma_rate = 5 as num   // Plasma regen on weeds.

	has_limbs = list(
		BP_TORSO =  list("path" = /obj/item/organ/external/chest, "variant" = LIMB_VARIANT_UNSEVERABLE),
		BP_GROIN =  list("path" = /obj/item/organ/external/groin, "variant" = LIMB_VARIANT_XENO_GROIN),
		BP_HEAD =   list("path" = /obj/item/organ/external/head, "variant" = LIMB_VARIANT_XENO_HEAD),
		BP_L_ARM =  list("path" = /obj/item/organ/external/arm, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_R_ARM =  list("path" = /obj/item/organ/external/arm/right, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_L_LEG =  list("path" = /obj/item/organ/external/leg, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_R_LEG =  list("path" = /obj/item/organ/external/leg/right, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_L_HAND = list("path" = /obj/item/organ/external/hand, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_R_HAND = list("path" = /obj/item/organ/external/hand/right, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_L_FOOT = list("path" = /obj/item/organ/external/foot, "variant" = LIMB_VARIANT_XENO_LIMB),
		BP_R_FOOT = list("path" = /obj/item/organ/external/foot/right, "variant" = LIMB_VARIANT_XENO_LIMB)
		)

/datum/species/xenos/get_bodytype()
	return SPECIES_XENO

/datum/species/xenos/get_random_name()
	return "xenomorph [caste_name] ([alien_number])"

/datum/species/xenos/can_understand(mob/other)
	if(istype(other, /mob/living/carbon/alien/larva))
		return TRUE
	return FALSE

/datum/species/xenos/hug(mob/living/carbon/human/H,mob/living/target)
	act_message(H, target, MSG_SELF(span_notice("You caress %T% with your scythe-like arm.")), \
		MSG_OTHERS(span_notice("%U% caresses %T% with its scythe-like arm.")))

/datum/species/xenos/handle_post_spawn(mob/living/carbon/human/H)

	if(H.mind)
		H.mind.set_assigned_role(JOB_ALIEN)
		H.mind.set_special_role(JOB_ALIEN)

	alien_number++ //Keep track of how many aliens we've had so far.
	H.set_real_name("xenomorph [caste_name] ([alien_number])")
	H.name = H.real_name

	..()

/datum/species/xenos/environment_effects(mob/living/carbon/human/H)

	var/turf/T = H.loc
	if(!T) return
	var/datum/gas_mixture/environment = T.return_air()
	if(!environment) return

	if(LINDA_GAS_AMT(environment, GAS_PHORON) > 0 || locate_on(T, /obj/effect/alien/weeds))
		if(!regenerate(H))
			var/obj/item/organ/selected_organ = H.organ_in(O_PLASMA)
			if(istype(selected_organ, /obj/item/organ/internal/xenos/plasmavessel))
				var/obj/item/organ/internal/xenos/plasmavessel/P = selected_organ
				P.adjust_plasma(weeds_plasma_rate)
	..()

/datum/species/xenos/proc/regenerate(mob/living/carbon/human/H) as num
	var/heal_rate = weeds_heal_rate
	var/mend_prob = 10
	if (!H.resting)
		heal_rate = weeds_heal_rate / 3
		mend_prob = 1

	//first heal damages
	if (H.injury_load(INJURY_CATEGORY_PHYSICAL) || H.injury_load(INJURY_CATEGORY_THERMAL) || H.oxygen_debt() || H.injury_load(INJURY_CATEGORY_TOXIC))
		H.mend(TREAT_TISSUE_REPAIR, heal_rate)
		H.mend(TREAT_BURN_CARE, heal_rate)
		H.mend(TREAT_OXYGENATION, heal_rate)
		H.mend(TREAT_ANTITOXIN, heal_rate)
		if (prob(5))
			to_chat(H, span_alien("You feel a soothing sensation come over you..."))
		return 1

	//next internal organs
	for(var/obj/item/organ/internal/I in H.internal_organ_list())
		if(I.damage > 0)
			H.mend(TREAT_RESTORATION, heal_rate, I)
			if (prob(5))
				to_chat(H, span_alien("You feel a soothing sensation within your [I.parent_organ]..."))
			return 1

	//next mend broken bones, approx 10 ticks each
	for(var/obj/item/organ/external/E in H.damaged_limbs())
		if(E.is_fractured())
			if (prob(mend_prob))
				if (E.mend_fracture())
					to_chat(H, span_alien("You feel something mend itself inside your [E.name]."))
			return 1

	return 0

/datum/species/xenos/drone
	name = SPECIES_XENO_DRONE
	caste_name = "drone"
	weeds_plasma_rate = 15
	factor_baseline = alist(STAT_SLOWDOWN = 1, STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 1.75)
	tail = "xenos_drone_tail"
	rarity_value = 5

	icobase = 'icons/mob/human_races/xenos/r_xenos_drone.dmi'
	deform =  'icons/mob/human_races/xenos/r_xenos_drone.dmi'

	has_organ = list(
		O_HEART =		/obj/item/organ/internal/heart,
		O_BRAIN =		/obj/item/organ/internal/brain/xeno,
		O_PLASMA =		/obj/item/organ/internal/xenos/plasmavessel/queen,
		O_ACID =		/obj/item/organ/internal/xenos/acidgland,
		O_HIVE =		/obj/item/organ/internal/xenos/hivenode,
		O_RESIN =		/obj/item/organ/internal/xenos/resinspinner,
		O_NUTRIENT =	/obj/item/organ/internal/diona/nutrients,
		O_STOMACH =		/obj/item/organ/internal/stomach/xeno,
		O_INTESTINE =	/obj/item/organ/internal/intestine/xeno
		)

	inherent_verbs = list(
		/mob/living/proc/ventcrawl,
		/mob/living/carbon/human/proc/plant,
		/mob/living/carbon/human/proc/transfer_plasma,
		/mob/living/carbon/human/proc/evolve,
		/mob/living/carbon/human/proc/resin,
		/mob/living/carbon/human/proc/corrosive_acid
		)

/datum/species/xenos/drone/handle_post_spawn(mob/living/carbon/human/H)

	var/mob/living/carbon/human/A = H
	if(!istype(A))
		return ..()
	..()

/datum/species/xenos/hunter
	name = SPECIES_XENO_HUNTER
	weeds_plasma_rate = 5
	caste_name = "hunter"
	factor_baseline = alist(STAT_SLOWDOWN = -1, STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 1.75)
	total_health = 150
	tail = "xenos_hunter_tail"

	icobase = 'icons/mob/human_races/xenos/r_xenos_hunter.dmi'
	deform =  'icons/mob/human_races/xenos/r_xenos_hunter.dmi'

	has_organ = list(
		O_HEART =    /obj/item/organ/internal/heart,
		O_BRAIN =    /obj/item/organ/internal/brain/xeno,
		O_PLASMA =   /obj/item/organ/internal/xenos/plasmavessel/hunter,
		O_HIVE =     /obj/item/organ/internal/xenos/hivenode,
		O_NUTRIENT = /obj/item/organ/internal/diona/nutrients,
		O_STOMACH =		/obj/item/organ/internal/stomach/xeno,
		O_INTESTINE =	/obj/item/organ/internal/intestine/xeno
		)

	inherent_verbs = list(
		/mob/living/proc/ventcrawl,
		/mob/living/carbon/human/proc/tackle,
		/mob/living/carbon/human/proc/gut,
		/mob/living/carbon/human/proc/leap,
		/mob/living/carbon/human/proc/psychic_whisper,
		)

/datum/species/xenos/sentinel
	name = SPECIES_XENO_SENTINEL
	weeds_plasma_rate = 10
	caste_name = "sentinel"
	factor_baseline = alist(STAT_SLOWDOWN = 0, STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 1.75)
	total_health = 200
	tail = "xenos_sentinel_tail"

	icobase = 'icons/mob/human_races/xenos/r_xenos_sentinel.dmi'
	deform =  'icons/mob/human_races/xenos/r_xenos_sentinel.dmi'

	has_organ = list(
		O_HEART =    /obj/item/organ/internal/heart,
		O_BRAIN =    /obj/item/organ/internal/brain/xeno,
		O_PLASMA =   /obj/item/organ/internal/xenos/plasmavessel/sentinel,
		O_ACID =     /obj/item/organ/internal/xenos/acidgland,
		O_HIVE =     /obj/item/organ/internal/xenos/hivenode,
		O_NUTRIENT = /obj/item/organ/internal/diona/nutrients,
		O_STOMACH =		/obj/item/organ/internal/stomach/xeno,
		O_INTESTINE =	/obj/item/organ/internal/intestine/xeno
		)

	inherent_verbs = list(
		/mob/living/proc/ventcrawl,
		/mob/living/carbon/human/proc/tackle,
		/mob/living/carbon/human/proc/transfer_plasma,
		/mob/living/carbon/human/proc/corrosive_acid,
		/mob/living/carbon/human/proc/neurotoxin,
		/mob/living/carbon/human/proc/acidspit
		)

/datum/species/xenos/queen

	name = SPECIES_XENO_QUEEN
	total_health = 300
	weeds_heal_rate = 5
	weeds_plasma_rate = 20
	caste_name = "queen"
	factor_baseline = alist(STAT_SLOWDOWN = 3, STAT_INCOMING_PHYSICAL = 0.6, STAT_INCOMING_THERMAL = 1.75)
	tail = "xenos_queen_tail"
	rarity_value = 10

	icobase = 'icons/mob/human_races/xenos/r_xenos_queen.dmi'
	deform =  'icons/mob/human_races/xenos/r_xenos_queen.dmi'

	unarmed_types = list(/datum/unarmed_attack/claws/strong/xeno/queen, /datum/unarmed_attack/bite/strong/xeno)

	has_organ = list(
		O_HEART =    /obj/item/organ/internal/heart,
		O_BRAIN =    /obj/item/organ/internal/brain/xeno,
		O_EGG =      /obj/item/organ/internal/xenos/eggsac,
		O_PLASMA =   /obj/item/organ/internal/xenos/plasmavessel/queen,
		O_ACID =     /obj/item/organ/internal/xenos/acidgland,
		O_HIVE =     /obj/item/organ/internal/xenos/hivenode,
		O_RESIN =    /obj/item/organ/internal/xenos/resinspinner,
		O_NUTRIENT = /obj/item/organ/internal/diona/nutrients,
		O_STOMACH =		/obj/item/organ/internal/stomach/xeno,
		O_INTESTINE =	/obj/item/organ/internal/intestine/xeno
		)

	inherent_verbs = list(
		/mob/living/proc/ventcrawl,
		/mob/living/carbon/human/proc/psychic_whisper,
		/mob/living/carbon/human/proc/lay_egg,
		/mob/living/carbon/human/proc/plant,
		/mob/living/carbon/human/proc/transfer_plasma,
		/mob/living/carbon/human/proc/corrosive_acid,
		/mob/living/carbon/human/proc/neurotoxin,
		/mob/living/carbon/human/proc/acidspit,
		/mob/living/carbon/human/proc/resin
		)

/datum/species/xenos/queen/handle_login_special(mob/living/carbon/human/H)
	..()
	// Make sure only one official queen exists at any point.
	if(!alien_queen_exists(1,H))
		H.set_real_name("xenomorph queen ([alien_number])")
		H.name = H.real_name
	else
		H.set_real_name("xenomorph princess ([alien_number])")
		H.name = H.real_name

/datum/hud_data/alien

	icon = 'icons/mob/screen1_alien.dmi'
	has_a_intent =  1
	has_m_intent =  1
	has_warnings =  1
	has_hands =     1
	has_drop =      1
	has_throw =     1
	has_resist =    1
	has_pressure =  0
	has_nutrition = 0
	has_bodytemp =  0
	has_internals = 0

	gear = list(
		"storage1" =     list("loc" = ui_storage1,  "name" = "Left Pocket",  "slot" = SLOT_ID_POCKET_L,   "state" = "pocket"),
		"storage2" =     list("loc" = ui_storage2,  "name" = "Right Pocket", "slot" = SLOT_ID_POCKET_R,   "state" = "pocket"),
		) //Removed hat and outer slots, it caused too many problems that required admin intervention.
