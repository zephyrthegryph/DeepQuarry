/*
	Viscerators are fragile and don't hit very hard, but fast, evasive, and rarely come alone.
	They also tend to dodge while in melee range.
	A weapon that can cleave is very effective against them.
*/

/datum/category_item/catalogue/technology/drone/viscerator
	name = "Drone - Viscerator"
	desc = "Viscerators are fairly simple machines that use very sharp blades as propellers, \
	which it uses both to fly and to attack enemy targets. Their simple construction generally \
	means that if one is found, a swarm of others are not too far away.\
	<br><br>\
	They are most effective against soft targets such as unarmored personnel, as the propeller \
	tends to get deflected after slicing into someone's flesh, and as such they tend to not cut deeply. \
	The simplistic AI inside compensates for this by using the tendency to bounce away after \
	slicing as an evasive tactic to avoid harm. This allows the viscerator to cut up the target, \
	fly to the side, and then repeat, potentially causing the target to die from many separate wounds."
	value = CATALOGUER_REWARD_EASY

/mob/living/simple_mob/mechanical/viscerator
	name = "viscerator"
	desc = "A small, twin-bladed machine capable of inflicting very deadly lacerations."

	icon = 'icons/mob/critter.dmi'
	icon_state = "viscerator_attack"
	icon_living = "viscerator_attack"

	endurance = 15
	movement_cooldown = -2

	pass_flags = PASSTABLE | PASSMOB
	combat_mode = TRUE

	melee_attack_delay = null // No attack delay, as their movement is functionally an attack.
	melee_damage_lower = 4 // Approx 8 DPS.
	melee_damage_upper = 4
	attack_injury_kind = INJURY_CUT
	attack_sound = SFX_WEAPONS_BLADESLICE
	attacktext = list("cut", "sliced")

	organ_names = /datum/decl/mob_organ_names/viscerator


CAPABILITIES(/mob/living/simple_mob/mechanical/viscerator)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/technology/drone/viscerator)))
	configure(mob_rules(faction = FACTION_SYNDICATE))
	configure(living_rules(delete_on_death = TRUE, use_modern_ai = TRUE))
	configure(mob_movement(hovering = TRUE))
	configure(mob_kind(attack_cooldown = 5, death_message = "is smashed into pieces!"))
	configure(mob_movement(swap = 0, push = 0))
	after_init(0, then(PROC_REF(viscerator_swarm_ready)))

/mob/living/simple_mob/mechanical/viscerator/proc/viscerator_swarm_ready(datum/act/timer/A) as null
	enable_swarming()

/mob/living/simple_mob/mechanical/viscerator

/mob/living/simple_mob/mechanical/viscerator/on_death(gibbed as num)
	..()

// Variant that is always loyal to mercenary antagonists.
// Used for a special grenade, to ensure they don't attack the wrong thing.
/mob/living/simple_mob/mechanical/viscerator/mercenary/IIsAlly(mob/living/L)
	. = ..()
	if(!. && isliving(L)) // Not friendly, see if they're a baddie first.
		if(L.mind && antag_mercs().is_antagonist(L.mind))
			return TRUE

// Similar to above but for raiders.
/mob/living/simple_mob/mechanical/viscerator/raider/IIsAlly(mob/living/L)
	. = ..()
	if(!. && isliving(L)) // Not friendly, see if they're a baddie first.
		if(L.mind && antag_raiders().is_antagonist(L.mind))
			return TRUE

// Variant that is neutral, and thus on the station's side. It checks records.
/mob/living/simple_mob/mechanical/viscerator/station
	icon_state = "viscerator_b_attack"
	icon_living = "viscerator_b_attack"

	endurance = 20

	melee_damage_lower = 2
	melee_damage_upper = 5

CAPABILITIES(/mob/living/simple_mob/mechanical/viscerator/station)
	configure(mob_rules(faction = FACTION_STATION))
	configure(mob_kind(attack_cooldown = 8))

/mob/living/simple_mob/mechanical/viscerator/station/IIsAlly(mob/living/L)
	. = ..()
	if(!. && isliving(L))
		if(isrobot(L)) // They ignore synths.
			return TRUE
		if(istype(L, /mob/living/simple_mob/mechanical/ward/monitor/crew))	// Also ignore friendly monitor wards
			return TRUE
		return L.assess_perp(src, FALSE, FALSE, TRUE, FALSE) <= 3

// Variant that has high armor pen. Slightly slower attack speed and movement. Meant to be dispersed in groups with other ones
/mob/living/simple_mob/mechanical/viscerator/piercing
	attack_armor_pen = 20
	movement_cooldown = -1

CAPABILITIES(/mob/living/simple_mob/mechanical/viscerator/piercing)
	configure(mob_kind(attack_cooldown = 10))

/datum/decl/mob_organ_names/viscerator
TYPE_TABLE(/datum/decl/mob_organ_names/viscerator, mob_organ_hit_zones, list("chassis", "rotor blades", "sensor array"))
