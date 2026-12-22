// Shantaks are essentially sif wolves.

/datum/category_item/catalogue/fauna/shantak
	name = "Sivian Fauna - Shantak"
	desc = "Classification: S Choeros shantak\
	<br><br>\
	The Shantak is easily recognized by its iridescent, crystaline mane. \
	The creature's specially adapted hairs are hardened by a natural hard mineral coating, \
	thickest in the mane but present across the whole body. \
	As well as giving the Shantak a coat nigh-inpenetrable to all but the most specialized predator, \
	their hard, almost metallic coat gives them a slightly musical accent as they move. \
	The Shantak uses its powerful foreclaws for both den-building and foraging. \
	<br><br>\
	Observed to share several square-mile territories with a small number of other individuals, \
	the Shantak will rotate between several dens dug deep into the hard earth throughout the year, \
	while deftly avoiding others of its species outwith mating season. While other wildlife makes use of these dens, \
	the Shantak is fiercely territorial and will defend itself against any creature it perceives as a threat with reckless abandon. \
	Their diet consists primarily of fungi and insects found just below the permafrost."
	value = CATALOGUER_REWARD_MEDIUM

/mob/living/simple_mob/animal/sif/shantak
	name = "shantak"
	desc = "A piglike creature with a bright iridiscent mane that sparkles as though lit by an inner light. \
	Don't be fooled by its beauty though."
	tt_desc = "S Choeros shantak"


	icon_state = "shantak"
	icon_living = "shantak"
	icon_dead = "shantak_dead"
	icon = 'icons/jungle.dmi'

	endurance = 75
	heat_resist = -0.50
	cold_resist = 0.75
	movement_cooldown = -1
	minbodytemp = 175
	melee_damage_lower = 6
	melee_damage_upper = 14
	melee_attack_delay = 0.5 SECONDS
	attack_armor_pen = 5
	attack_injury_kind = INJURY_CUT
	attacktext = list("gouged")

	organ_names = /datum/decl/mob_organ_names/shantak


CAPABILITIES(/mob/living/simple_mob/animal/sif/shantak)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/fauna/shantak)))
	configure(mob_rules(faction = FACTION_SHANTAK))
	configure(living_rules(say_list_type = /datum/say_list/shantak))
	configure(mob_kind(attack_cooldown = 1 SECOND))

/datum/say_list/shantak
	speak = list("Shuhn.","Shrunnph?","Shunpf.")
	emote_see = list("scratches the ground", "shakes out its mane", "clinks gently as it moves")


// The pack leader.
// Will command other shantaks to follow it.
/mob/living/simple_mob/animal/sif/shantak/leader
	name = "big shantak"
	desc = "A piglike creature with a bright iridiscent mane that sparkles as though lit by an inner light. \
	This one seems bigger than the others, and has a commanding presence."
	icon_scale_x = 1.5
	icon_scale_y = 1.5
	endurance = 125
	player_msg = "You have the ability to <b>command other shantaks to follow you</b>."

CAPABILITIES(/mob/living/simple_mob/animal/sif/shantak/leader)
	op("rally_pack", menu(button = "Rally Pack", bind = "ability_rally_pack", desc = "Commands your fellow packmembers to follow you, the leader."), label("Rally Pack"), needs(req_self()), then(PROC_REF(rally_pack_op)))

/// Commands the packmembers within earshot to follow the leader.
/mob/living/simple_mob/animal/sif/shantak/leader/proc/rally_pack() as null
	for(var/mob/living/simple_mob/animal/sif/shantak/S in exterior_hearers(7, src))
		if(istype(S, /mob/living/simple_mob/animal/sif/shantak/leader)) // Leaders won't follow other leaders. Also avoids trying to follow ourselves.
			continue
		if(!S.ai_brain)
			continue
		if(mob_rules_of(S).faction != mob_rules_of(src).faction)
			continue
		var/datum/ai_brain/AI = S.ai_brain
		AI.set_follow(src)

/mob/living/simple_mob/animal/sif/shantak/leader/proc/rally_pack_op(datum/act/op/A) as null
	rally_pack()

// Variant that automatically commands nearby allies to follow it when created.
// Suggested to spawn last so it can rally up all the shantaks easily before hunting for tasty explorers.
CAPABILITIES(/mob/living/simple_mob/animal/sif/shantak/leader/autofollow)
	after_init(0, then(PROC_REF(rally_on_arrival))) // once the map around it has loaded: its pack is there

/mob/living/simple_mob/animal/sif/shantak/leader/autofollow/proc/rally_on_arrival(datum/act/timer/A) as null
	rally_pack()

// These ones only retaliate. Used for PoIs.
/mob/living/simple_mob/animal/sif/shantak/retaliate

/mob/living/simple_mob/animal/sif/shantak/leader/autofollow/retaliate

// ition
/mob/living/simple_mob/animal/sif/shantak/scruffy
	name = "Scruffy"

CAPABILITIES(/mob/living/simple_mob/animal/sif/shantak/scruffy)
	configure(mob_rules(faction = FACTION_NEUTRAL))
	configure(mob_movement(makes_dirt = 0))

/datum/decl/mob_organ_names/shantak
TYPE_TABLE(/datum/decl/mob_organ_names/shantak, mob_organ_hit_zones, list("head", "torso", "left foreleg", "right foreleg", "left hind leg", "right hind leg", "tail", "mane", "snout"))
