/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue/shielded
	name = "vistor blue"
	icon = 'icons/mob/animal_VG.dmi'
	icon_state = "drone3"
	icon_living = "drone3"
	endurance = 50 //Old 25
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = /obj/item/projectile/energy/homing_bolt
	melee_attack_delay = 4 SECOND

	melee_damage_lower = 25
	melee_damage_upper = 25

	wreckage = null
	pilot_type = /mob/living/simple_mob/mechanical/mecha/vistor/vistorblue

/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue/shielded/bullet_act(obj/item/projectile/P)
	var/reflectchance = 100
	if(prob(reflectchance))
		var/damage_mod = rand(2,4)
		var/projectile_kind = combat_of(P).injury_kind
		var/incoming_damage = (round(P.damage / damage_mod) - (round((P.damage / damage_mod) * 0.3)))
		if(!(istype(P, /obj/item/projectile/energy) || istype(P, /obj/item/projectile/beam)))
			act_message(src, null, \
				MSG_SELF(span_userdanger("The [P.name] bounces off of %U%'s shield!")), \
				MSG_OTHERS(span_danger("The [P.name] bounces off of %U%'s shield!")))
			new /obj/item/material/shard/shrapnel(src.loc)
			if(!P.obj_damage_type())
				projectile_kind = INJURY_BLUNT
				incoming_damage = round(incoming_damage / 4) //Damage from strange sources is converted to brute for physical projectiles, though severely decreased.
			injure(projectile_kind, incoming_damage, null, P, combat_of(P).armor_penetration, flags = INJURE_ARMORED)
			return -1 //Doesn't reflect non-beams or non-energy projectiles. They just smack and drop with little to no effect.
		else
			act_message(src, null, \
				MSG_SELF(span_userdanger("The [P.name] gets reflected by %U%'s shield!")), \
				MSG_OTHERS(span_danger("The [P.name] gets reflected by %U%'s shield!")))
			damage_mod = rand(3,5)
			incoming_damage = (round(P.damage / damage_mod) - (round((P.damage / damage_mod) * 0.3)))
			if(!P.obj_damage_type())
				projectile_kind = INJURY_BURN
				incoming_damage = round(incoming_damage / 4) //Damage from strange sources is converted to burn for energy-type projectiles, though severely decreased.
			injure(projectile_kind, incoming_damage, null, P, combat_of(P).armor_penetration, flags = INJURE_ARMORED)

		// Find a turf near or on the original location to bounce to
		if(P.starting)
			var/new_x = P.starting.x + pick(0, 0, -1, 1, -2, 2, -2, 2, -2, 2, -3, 3, -3, 3)
			var/new_y = P.starting.y + pick(0, 0, -1, 1, -2, 2, -2, 2, -2, 2, -3, 3, -3, 3)
			var/turf/curloc = get_turf(src)

			// redirect the projectile
			P.redirect(new_x, new_y, curloc, src)
			P.reflected = 1

		return -1 // complete projectile permutation

	return (..(P))

/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue
	name = "vistor blue"
	icon = 'icons/mob/animal_VG.dmi'
	icon_state = "drone0"
	icon_living = "drone0"



	endurance = 150 //Old 75
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = /obj/item/projectile/energy/homing_bolt
	melee_attack_delay = 4 SECOND

	melee_damage_lower = 25 //Old 12
	melee_damage_upper = 25


	wreckage = null
	pilot_type = null

	var/grenade_type = /obj/item/grenade/shooter/energy/homing //: path
	var/grenade_timer = 50 as num
	special_attack_cooldown = 45 SECONDS
	special_attack_min_range = 2
	special_attack_max_range = 7

	loot_list = list(/obj/item/clothing/suit/armor/protectionbubble = 100
			)

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue)
	configure(atom_rules(armor_spec = "melee=20;bullet=20;laser=20;energy=10;bomb=10;bio=100;rad=100"))
	configure(mob_rules(faction = "vistor"))
	configure(mob_kind(mob_class = MOB_CLASS_ABERRATION))

/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue/should_special_attack(atom/A)
	var/mob_count = 0				// Are there enough mobs to consider grenading?
	var/turf/T = get_turf(A)
	for(var/mob/M in exterior_range(T, 2))
		if(mob_rules_of(M).faction == mob_rules_of(src).faction) 	// Don't grenade our friends
			return FALSE
		if(M in exterior_oview(src, special_attack_max_range))	// And lets check if we can actually see at least two people before we throw a grenade
			if(!M.stat)			// Dead things don't warrant a grenade
				mob_count ++
	if(mob_count < 2)
		return FALSE
	else
		return TRUE

// Yes? Throw the grenade
/mob/living/simple_mob/mechanical/mecha/vistor/vistorblue/do_special_attack(atom/A, stance as num|text)
	ai_busy_begin()
	var/obj/item/grenade/G = new grenade_type(get_turf(src))
	if(istype(G))
		G.throw_at(A, motion_of(G).throw_range, motion_of(G).throw_speed, src)
		G.set_det_time(grenade_timer)
		G.activate(src)
		special_attack_charges = max(special_attack_charges-1, 0)

	ai_busy_end()
/obj/item/grenade/shooter/energy/homing //This is a horrid idea
	name = "homing grenade"
	desc = "A horrifically dangerous rave in a can."

TYPE_TABLE(/obj/item/grenade/shooter/energy/homing, shooter_grenade_projectiles, list(/obj/item/projectile/energy/homing_bolt))

/mob/living/simple_mob/mechanical/mecha/vistor/vistorgreen
	name = "vistor green"
	icon = 'icons/mob/animal_VG.dmi'
	icon_state = "mushroom"
	icon_living = "mushroom"
	endurance = 200 //Old 100
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = /obj/item/projectile/arc/spore
	melee_attack_delay = 4 SECOND

	wreckage = null
	pilot_type = null

	melee_damage_lower = 25
	melee_damage_upper = 25

	special_attack_cooldown = 2 SECONDS
	special_attack_min_range = 2
	special_attack_max_range = 7

	loot_list = list(/obj/item/clothing/suit/armor/reactive/vistor = 100
			)

/mob/living/simple_mob/mechanical/mecha/vistor/vistorgreen/do_special_attack(atom/A, stance as num|text)
	var/obj/item/projectile/P = new /obj/item/projectile/arc/spore(get_turf(src))
	P.launch_projectile(A, BP_TORSO, src)


/mob/living/simple_mob/mechanical/mecha/vistor/vistorpurple
	name = "vistor purple"
	icon = 'icons/mob/animal_VG.dmi'
	icon_state = "scarybat"
	icon_living = "scarybat"
	endurance = 200 //Old 100
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = null
	melee_attack_delay = 4 SECOND

	wreckage = null
	pilot_type = null

	melee_damage_lower = 25
	melee_damage_upper = 25
	alpha = 15

	loot_list = list(/obj/item/clothing/suit/armor/tesla/vistor = 100
			)

/mob/living/simple_mob/mechanical/mecha/vistor/vistoryellow //Combat refactor walkback: This one seems fine
	name = "vistor yellow"
	icon = 'icons/mob/animal.dmi'
	icon_state = "chick"
	icon_living = "chick"
	endurance = 25
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = null
	melee_attack_delay = 6 SECOND

	wreckage = null
	pilot_type = null

	attack_armor_pen = 25
	melee_damage_lower = 5
	melee_damage_upper = 20
	mob_size = MOB_MINISCULE
	density = 0

/mob/living/simple_mob/mechanical/mecha/vistor/vistororange
	name = "vistor orange?"
	icon = 'icons/mecha/mecha.dmi'
	icon_state = "honker"
	icon_living = "honker"
	endurance = 300 //Old 150
	movement_cooldown = 0
	unsuitable_atoms_damage = 0
	projectiletype = /obj/item/projectile/energy/gaussrifle
	melee_attack_delay = 4 SECOND

	var/obj/item/shield_projector/shields = null


	wreckage = null
	pilot_type = null

	melee_damage_lower = 25
	melee_damage_upper = 25

	ranged_attack_delay = 3 SECONDS
	loot_list = list(/obj/item/clothing/suit/armor/alien/vistor = 100
			)

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/vistor/vistororange)
	configure(atom_rules(armor_spec = "melee=30;bullet=30;laser=30;energy=30;bomb=30;bio=100;rad=100"))
	owns_one(nameof(shields), starts = /obj/item/shield_projector/rectangle/automatic/orange)

/obj/item/shield_projector/rectangle/automatic/orange
	max_integrity = 10
	shield_regen_delay = 3 SECONDS
	shield_regen_amount = 10
	size_x = 2
	size_y = 2
	color = "#FF6633"
	high_color = "#FF6633"
	low_color = "#FF6633"

//obj/item/clothing/suit/armor/alien/vistor
//obj/item/clothing/suit/armor/tesla/vistor
//obj/item/clothing/suit/armor/reactive/vistor
//obj/item/clothing/suit/armor/protectionbubble

/mob/living/simple_mob/mechanical/mecha/forgotten
	name = "Forgotten"
	icon = 'icons/mecha/mecha.dmi'
	icon_state = "mime"
	icon_living = "mime"
	endurance = 300 //Old 150
	movement_cooldown = 0
	damage_fatigue_mult = 0
	alpha = 175


	wreckage = /obj/structure/loot_pile/mecha/phazon/forgotten
	pilot_type = null


	melee_attack_delay = 3 SECOND

	melee_damage_lower = 35
	melee_damage_upper = 35

	projectiletype = /obj/item/projectile/arc/fragmentation/mortar/forgotten

	projectile_dispersion = 30
	projectile_accuracy = -100

/obj/item/projectile/arc/fragmentation/mortar/forgotten
	icon_state = "mortar"
	fragment_amount = 4
	spread_range = 5

/mob/living/simple_mob/mechanical/mecha/vistor

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/vistor)
	configure(living_rules(delete_on_death = TRUE))

/mob/living/simple_mob/mechanical/mecha/vistor/on_death(gibbed as num)
	..()
	new /obj/effect/decal/cleanable/blood/gibs/robot(src.loc)
	fx_sparks(src, 3)

/obj/structure/loot_pile/mecha/phazon/forgotten
	name = "forgotten wreckage"
	desc = "The ruins of some unfortunate forgoten mecha type. Perhaps something is salvageable."
	icon_state = "mime-broken"

CAPABILITIES(/mob/living/simple_mob/mechanical/mecha/forgotten)
	configure(atom_rules(armor_spec = "melee=30;bullet=30;laser=30;energy=30;bomb=30;bio=100;rad=100"))
