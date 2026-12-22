/mob/living/simple_mob/faithless
	name = "Faithless"
	desc = "The Wish Granter's faith in humanity, incarnate"
	icon_state = "faithless"
	icon_living = "faithless"
	icon_dead = "faithless_dead"



	endurance = 50

	response_help = "passes through"
	response_disarm = "shoves"
	response_harm = "hits"

	harm_intent_damage = 10

	melee_damage_lower = 10
	melee_damage_upper = 18
	attack_armor_pen = 5	//It's a horror from beyond, I ain't gotta explain 5 AP

	attacktext = list("gripped")
	attack_sound = SFX_HALLUCINATIONS_GROWL1

	organ_names = /datum/decl/mob_organ_names/faithless



	taser_kill = FALSE

	min_oxy = 0
	max_oxy = 0
	min_tox = 0
	max_tox = 0
	min_co2 = 0
	max_co2 = 0
	min_n2 = 0
	max_n2 = 0
	minbodytemp = 0


CAPABILITIES(/mob/living/simple_mob/faithless)
	configure(mob_rules(faction = FACTION_FAITHLESS))
	configure(mob_nature(can_pain_emote = FALSE))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_DEMONIC))

/mob/living/simple_mob/faithless/Process_Spacemove(check_drift = 0 as num)
	return 1

/* no hardstuns
/mob/living/simple_mob/faithless/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(prob(12))
			L.status_at_least(STAT_WEAKENED, 3)
			act_message(src, L, null, MSG_OTHERS(span_danger("%U% knocks down %T%!")))
*/

// Strong Variant
/mob/living/simple_mob/faithless/strong
	endurance = 100

	harm_intent_damage = 5
	melee_damage_lower = 13
	melee_damage_upper = 28

// Cult Variant
/mob/living/simple_mob/faithless/cult
	supernatural = TRUE

CAPABILITIES(/mob/living/simple_mob/faithless/cult)
	configure(mob_rules(faction = FACTION_CULT))

/mob/living/simple_mob/faithless/cult/cultify()
	return

// Strong Cult Variant
/mob/living/simple_mob/faithless/cult/strong
	endurance = 100

	harm_intent_damage = 5
	melee_damage_lower = 13
	melee_damage_upper = 28

/datum/decl/mob_organ_names/faithless
TYPE_TABLE(/datum/decl/mob_organ_names/faithless, mob_organ_hit_zones, list("body", "left appendage", "right appendage", "shadowy tendrils", "head", "right stump", "left stump", "infernal eye"))
