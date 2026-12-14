/*
	Hooligan Crabs are called so because they are rather curious and tend to follow people,
	whether the people want them to or not, and sometimes causing vandalism by accident.
	They're pretty strong and have strong melee armor, but won't attack first.
	They unknowingly play a role in keeping the shoreline fairly safe, by killing whatever would attack other people.

	They also have a slow, but very strong attack that is telegraphed. If it hits, it will briefly stun whatever got hit
	and inflict a very large chunk of damage. If the thing was already stunned, the crab will 'throw' them away, to
	hopefully prevent chainstuns forever.
*/

/datum/category_item/catalogue/fauna/hooligan_crab
	name = "Sivian Fauna - Hooligan Crab"
	desc = "A very large, grey crustacean-like creature. They display remarkable curiosity, \
	often following people around, and occasionally stealing man-made objects, hence their name. \
	They generally reside at the shoreline in small groups, situated between two sources of food for it, \
	small marine life in the ocean, and small plant matter near the shore. Larger lifeforms such as humans \
	are left alone, however they will not hesitate to fight back if provoked.\
	<br><br>\
	Hooligans have a characteristic grey shell that is very thick and protective, allowing them to \
	shrug off nearby attacks from both predators and reckless humans. It pairs its excellent defense with slow, but \
	powerful offensive, utilizing its weight and size to crush and throw threats. As such, predators generally avoid \
	Hooligan shorelines."
	value = CATALOGUER_REWARD_EASY

/mob/living/simple_mob/animal/sif/hooligan_crab
	name = "hooligan crab"
	desc = "A large, hard-shelled crustacean. This one is mostly grey. \
	You probably shouldn't mess with it."

	icon_state = "sif_crab"
	icon_living = "sif_crab"
	icon_dead = "sif_crab_dead"
	icon_scale_x = 1.5
	icon_scale_y = 1.5


	endurance = 200
	movement_cooldown = 4
	movement_sound = SFX_WEAPONS_HEAVYSMASH
	movement_shake_radius = 5

	taser_kill = FALSE

	mob_size = MOB_LARGE

	melee_damage_lower = 22
	melee_damage_upper = 35
	attack_armor_pen = 35
	attack_injury_kind = INJURY_CUT
	melee_attack_delay = 1 SECOND


	response_help  = "pets"
	response_disarm = "gently pushes aside"
	response_harm   = "kicks"
	friendly = list("pinches")
	attacktext = list("clawed", "pinched", "crushed")
	speak_emote = list("clicks")

	organ_names = /datum/decl/mob_organ_names/crab


	var/weaken_amount = 2 as num // Be careful with this number. High values will equal a permastun.

CAPABILITIES(/mob/living/simple_mob/animal/sif/hooligan_crab)
	configure(atom_rules(armor_spec = "melee=40;bullet=20;laser=10", catalogue_data = list(/datum/category_item/catalogue/fauna/hooligan_crab)))
	configure(mob_rules(faction = FACTION_CRABS))
	configure(living_rules(say_list_type = /datum/say_list/crab))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/crabmeat, meat_amount = 6))

// Stuns the thing that got hit briefly.
/mob/living/simple_mob/animal/sif/hooligan_crab/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		var/was_stunned = L.incapacitated(INCAPACITATION_DISABLED)
		L.status_at_least(STAT_WEAKENED, weaken_amount)

		play_sfx(src, SFX_EFFECTS_BREAK_STONE)
		if(was_stunned) // Try to prevent chain-stuns by having them thrown.
			var/throwdir = get_dir(src, L)
			L.throw_at(get_edge_target_turf(L, throwdir), 5, 1, src)
			act_message(src, L, null, MSG_OTHERS(span_danger("%U% hurls %T% away!")))
		else
			act_message(src, L, null, MSG_OTHERS(span_danger("%U% crushes %T%!")))

// The AI for hooligan crabs. Follows people for awhile.
