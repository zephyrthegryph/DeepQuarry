/mob/living/simple_mob/animal/space/tree
	name = "pine tree"
	desc = "A pissed off tree-like alien. It seems annoyed with the festivities..."
	tt_desc = "X Festivus tyrannus"
	icon = 'icons/obj/flora/pinetrees.dmi'
	icon_state = "pine_1"
	icon_living = "pine_1"
	icon_dead = "pine_1"
	icon_gib = "pine_1"


	endurance = 250
	poison_resist = 1.0

	response_help = "brushes"
	response_disarm = "pushes"
	response_harm = "hits"

	harm_intent_damage = 5
	melee_damage_lower = 8
	melee_damage_upper = 12
	attacktext = list("bitten")
	attack_sound = SFX_WEAPONS_BITE

	organ_names = /datum/decl/mob_organ_names/tree


	pixel_x = -16


CAPABILITIES(/mob/living/simple_mob/animal/space/tree)
	configure(mob_rules(faction = FACTION_PLANTS))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/xenomeat, meat_amount = 2))
	configure(living_rules(delete_on_death = TRUE))
	configure(mob_nature(can_pain_emote = FALSE))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_PLANT, death_message = "is hacked into pieces!"))

/mob/living/simple_mob/animal/space/tree/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(prob(15))
			L.status_at_least(STAT_WEAKENED, 3)
			act_message(src, L, null, MSG_OTHERS(span_danger("%U% knocks down %T%!")))

/mob/living/simple_mob/animal/space/tree

/mob/living/simple_mob/animal/space/tree/on_death(gibbed as num)
	..()
	play_sfx(src, SFX_EFFECTS_WOODCUTTING)
	new /obj/item/stack/material/wood(loc)

/datum/decl/mob_organ_names/tree
TYPE_TABLE(/datum/decl/mob_organ_names/tree, mob_organ_hit_zones, list("trunk", "branches", "twigs"))
