/*
	A corrupted maintenance drone, produced from what seems like a bad factory.
	They also tend to dodge while in melee range.
	Code "borrowed" from viscerator drones. <3
*/

/datum/category_item/catalogue/technology/drone/corrupt_maint_drone
	name = "Drone - Corrupted Maintenance Drone"
	desc = "This drone appears to be a station maintenance drone, produced by some sort of corrupt fab, \
	which has caused it to become corrupt and attack anything nearby, except spiders and such, oddy. \
	If one is found, a swarm of others are not too far away.\
	<br><br>\
	The drone struggles to harm large targets, due to it's small size, yet it possesses a welder, which allows \
	it to **ERROR** inject it's targets, in addition to the small slashes from it's skittering claws. \
	The simplistic AI inside attempts to attack and then run, as it is aware that it is fairly weak, \
	using evasive tactics to avoid harm."
	value = CATALOGUER_REWARD_EASY

/mob/living/simple_mob/mechanical/corrupt_maint_drone
	name = "Corrupt Maintenance Drone"
	desc = "A small, normal-looking drone. It looks like one you'd find on station, except... IT'S COMING AT YOU!"

	icon = 'icons/mob/robots_vr.dmi'
	icon_state = "corrupt-repairbot"
	icon_living = "corrupt-repairbot"

	endurance = 25
	movement_cooldown = -1
	movement_sound = SFX_EFFECTS_SERVOSTEP

	pass_flags = PASSTABLE

	melee_damage_lower = 6 // Approx 12 DPS.
	melee_damage_upper = 6
	attack_injury_kind = INJURY_CUT
	attack_sound = SFX_WEAPONS_BLADESLICE
	attacktext = list("cut", "sliced")

	var/poison_type = "welder fuel" as text	// The reagent that gets injected when it attacks.
	var/poison_chance = 35 as num			// Chance for injection to occur.
	var/poison_per_bite = 5 as num			// Amount added per injection.

CAPABILITIES(/mob/living/simple_mob/mechanical/corrupt_maint_drone)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/drone/corrupt_maint_drone)))
	configure(mob_rules(faction = FACTION_UNDERDARK))
	configure(living_rules(delete_on_death = TRUE))
	configure(mob_movement(hovering = FALSE))
	configure(mob_kind(attack_cooldown = 2.5, death_message = "is smashed into pieces!"))
	configure(mob_movement(swap = 0, push = 0))



/mob/living/simple_mob/mechanical/corrupt_maint_drone/apply_melee_effects(atom/A)
	if(isliving(A))
		var/mob/living/L = A
		if(L.reagents)
			var/target_zone = pick(BP_TORSO,BP_TORSO,BP_TORSO,BP_L_LEG,BP_R_LEG,BP_L_ARM,BP_R_ARM,BP_HEAD)
			if(!L.inject_refusal(src, target_zone))
				inject_poison(L, target_zone)

// Does actual poison injection, after all checks passed.
/mob/living/simple_mob/mechanical/corrupt_maint_drone/proc/inject_poison(mob/living/L, target_zone as text) as null
	if(prob(poison_chance))
		to_chat(L, span_warning("Something burns in your veins."))
		L.reagents.add_reagent(poison_type, poison_per_bite)


/mob/living/simple_mob/mechanical/corrupt_maint_drone

/mob/living/simple_mob/mechanical/corrupt_maint_drone/on_death(gibbed as num)
	..()
