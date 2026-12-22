/mob/living/simple_mob/animal/space/alien
	name = "alien hunter"
	desc = "Hiss!"
	icon = 'icons/mob/alien.dmi'
	icon_state = "alienh_running"
	icon_living = "alienh_running"
	icon_dead = "alien_l"
	icon_gib = "syndicate_gib"
	icon_rest = "alienh_sleep"



	response_help = "pokes"
	response_disarm = "shoves"
	response_harm = "hits"

	endurance = 100
	see_in_dark = 7

	harm_intent_damage = 5
	melee_damage_lower = 25
	melee_damage_upper = 25
	attack_armor_pen = 15	//It's a freaking alien.
	attack_injury_kind = INJURY_CUT

	attacktext = list("slashed")
	attack_sound = SFX_WEAPONS_BLADESLICE



CAPABILITIES(/mob/living/simple_mob/animal/space/alien)
	configure(mob_rules(faction = FACTION_XENO))
	configure(butchery_rules(meat_type = /obj/item/reagent_containers/food/snacks/xenomeat, meat_amount = 5))
	profile(nameof(vore_prefs), /datum/record/vore_prefs, fields = list("can_be_drop_prey" = FALSE))
	configure(mob_kind(mob_class = MOB_CLASS_ABERRATION))

/mob/living/simple_mob/animal/space/alien/drone
	name = "alien drone"
	icon_state = "aliend_running"
	icon_living = "aliend_running"
	icon_dead = "aliend_l"
	icon_rest = "aliend_sleep"
	melee_damage_lower = 15
	melee_damage_upper = 15

/mob/living/simple_mob/animal/space/alien/sentinel
	name = "alien sentinel"
	icon_state = "aliens_running"
	icon_living = "aliens_running"
	icon_dead = "aliens_l"
	icon_rest = "aliens_sleep"
	melee_damage_lower = 15
	melee_damage_upper = 15
	projectiletype = /obj/item/projectile/energy/neurotoxin/toxic
	projectilesound = SFX_WEAPONS_PIERCE

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian
	name = "alien praetorian"
	icon = 'icons/mob/64x64.dmi'
	icon_state = "prat_s"
	icon_living = "prat_s"
	icon_dead = "prat_dead"
	icon_rest = "prat_sleep"
	endurance = 200

	pixel_x = -16
	default_pixel_x = -16
	icon_expected_width = 64

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/praetorian)
	configure(butchery_rules(meat_amount = 8))
	configure(movable_motion(icon_height = 64))

/mob/living/simple_mob/animal/space/alien/queen
	name = "alien queen"
	icon_state = "alienq_running"
	icon_living = "alienq_running"
	icon_dead = "alienq_l"
	icon_rest = "alienq_sleep"
	endurance = 250
	melee_damage_lower = 15
	melee_damage_upper = 15
	projectiletype = /obj/item/projectile/energy/neurotoxin/toxic
	projectilesound = SFX_WEAPONS_PIERCE


	movement_cooldown = 3

/mob/living/simple_mob/animal/space/alien/queen/empress
	name = "alien empress"
	icon = 'icons/mob/64x64.dmi'
	icon_state = "queen_s"
	icon_living = "queen_s"
	icon_dead = "queen_dead"
	icon_rest = "queen_sleep"
	endurance = 400

	pixel_x = -16
	icon_expected_width = 64

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/queen/empress)
	configure(living_rules(vore_capacity = 3))
	configure(butchery_rules(meat_amount = 15))
	configure(movable_motion(icon_height = 64))

/mob/living/simple_mob/animal/space/alien/queen/empress/mother
	name = "alien mother"
	icon = 'icons/mob/96x96.dmi'
	icon_state = "empress_s"
	icon_living = "empress_s"
	icon_dead = "empress_dead"
	icon_rest = "empress_rest"
	endurance = 600
	melee_damage_lower = 15
	melee_damage_upper = 25

	pixel_x = -32
	default_pixel_x = -32
	icon_expected_width = 96

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/queen/empress/mother)
	configure(butchery_rules(meat_amount = 40))
	configure(movable_motion(icon_height = 96))

/mob/living/simple_mob/animal/space/alien/on_death(gibbed as num)
	..()
	act_message(src, null, null, MSG_OTHERS("%U% lets out a waning guttural screech, green blood bubbling from its maw..."))
	play_sfx(src, SFX_VOICE_HISS6)


// === merged from alien_fluff.dm during hard-fork de-suffix (verified no override-order change) ===

//what are this things?
/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/echo
	name = "alien Echopraetorian"
	color = "#424242"
	endurance = 300
	needs_reload = 1
	projectiletype = /obj/item/projectile/sonic/strong
	reload_time = 150 SECONDS

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/ion
	name = "alien Ionic praetorian"
	color = "#004cff"
	endurance = 350
	needs_reload = 1
	projectiletype = /obj/item/projectile/arc/emp_blast
	reload_time = 150 SECONDS
	reload_max = 3
	size_multiplier = 1.5

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/blaze
	name = "alien blazing praetorian"
	color = "Red"
	endurance = 450
	needs_reload = 1
	projectiletype = /obj/item/projectile/energy/fireball
	reload_max = 3
	reload_time = 200

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/splat
	name = "alien splattetorian"
	color = "#a604b8"
	needs_reload = 1
	projectiletype = /obj/item/projectile/energy/blob/acid/splattering
	reload_max = 5
	reload_time = 150
	size_multiplier = 0.75

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/tank
	name = "alien Tankerling"
	color = "#ff8214"
	endurance = 700
	melee_damage_lower = 25
	melee_damage_upper = 35
	movement_cooldown = 10
	movement_shake_radius = 7
	movement_sound = SFX_WEAPONS_HEAVYSMASH
	projectiletype = null
	size_multiplier = 2

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/tank)
	configure(atom_rules(armor_spec = "melee=-25;bullet=20;laser=20"))
	configure(mob_kind(attack_cooldown = 25))

/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/acid
	projectiletype = /obj/item/projectile/energy/acid

/mob/living/simple_mob/animal/space/alien/queen/empress/star
	name = "alien Staticlisk"
	color = "#38b9ff"
	endurance = 500
	melee_damage_lower = 25
	melee_damage_upper = 30
	movement_cooldown = 12
	movement_shake_radius = 7
	needs_reload = 1
	projectilesound = null
	projectiletype = /obj/item/projectile/beam/chain_lightning/lesser
	reload_max = 3
	reload_time = 200
	size_multiplier = 1.5

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/queen/empress/star)
	configure(atom_rules(armor_spec = "melee=-20;bullet=20;laser=10"))
	configure(mob_kind(attack_cooldown = 15))

/mob/living/simple_mob/animal/space/alien/queen/empress/tank
	name = "alien tankerlisk"
	color = "#4a4a4a"
	endurance = 1250
	melee_damage_lower = 25
	melee_damage_upper = 30
	movement_cooldown = 12
	movement_shake_radius = 7
	needs_reload = 1
	projectilesound = null
	projectiletype = null
	size_multiplier = 3

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/queen/empress/tank)
	configure(atom_rules(armor_spec = "melee=-20;bullet=20;laser=10"))
	configure(mob_kind(attack_cooldown = 25))

/mob/living/simple_mob/animal/space/alien/sentinel/electro
	name = "alien Electrosentinel"
	color = "#ccff4a"
	endurance = 200
	needs_reload = 1
	projectiletype = /obj/item/projectile/beam/stun/electric_spider
	reload_max = 5
	reload_time = 150
	size_multiplier = 1.5

/mob/living/simple_mob/animal/space/alien/sentinel/pyro
	name = "alien Pyrosentinel"
	color = "#ff7373"
	endurance = 250
	needs_reload = 1
	projectiletype = /obj/item/projectile/bullet/incendiary/dragonflame
	reload_max = 2
	reload_time = 150

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/pyro)
	configure(atom_rules(armor_spec = "laser=15;bio=100;rad=100"))
	configure(mob_kind(attack_cooldown = 15))

/mob/living/simple_mob/animal/space/alien/sentinel/cyro
	name = "alien cryosentinel"
	color = "#4f83ff"
	endurance = 200
	needs_reload = 1
	projectiletype = /obj/item/projectile/energy/blob/freezing/splattering
	reload_max = 3
	reload_time = 100
	size_multiplier = 1.5

/mob/living/simple_mob/animal/space/alien/sentinel/acid
	projectiletype = /obj/item/projectile/energy/acid

/mob/living/simple_mob/animal/space/alien/tanky
	endurance = 200

/mob/living/simple_mob/animal/space/alien/hunterling
	name = "alien hunterling"
	attack_armor_pen = 1
	color = "#1cbdff"
	endurance = 15
	melee_damage_lower = 1
	melee_damage_upper = 3
	size_multiplier = 0.5

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/hunterling)
	configure(living_rules(force_max_speed = 1))
	configure(mob_kind(attack_cooldown = 2))

/mob/living/simple_mob/animal/space/alien/hunterlisk
	name = "alien hunterlisk"
	color = "#575757"
	endurance = 150
	melee_damage_upper = 35
	movement_cooldown = 3
	size_multiplier = 1.25

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/hunterlisk)
	configure(mob_kind(attack_cooldown = 15))

/mob/living/simple_mob/animal/space/alien/queen/empress/mother/big
	needs_reload = 1
	projectiletype = /obj/item/projectile/energy/blob/toxic/splattering
	reload_max = 5
	reload_time = 150
	size_multiplier = 2

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/ion)
	configure(atom_rules(armor_spec = "bullet=25;bio=100;rad=100"))

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/praetorian/blaze)
	configure(atom_rules(armor_spec = "laser=25;bio=100;rad=100"))

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/electro)
	configure(atom_rules(armor_spec = "bullet=10;laser=10"))

CAPABILITIES(/mob/living/simple_mob/animal/space/alien/sentinel/cyro)
	configure(atom_rules(armor_spec = "bullet=15;bio=100;rad=100"))
