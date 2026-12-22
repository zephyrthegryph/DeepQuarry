/obj/item/projectile/energy/mob
	icon = 'icons/obj/projectiles_impact.dmi'

/obj/item/projectile/energy/mob/heavylaser
	name = "heavy laser"
	icon_state = "impact_beam_heavy"
	fire_sound = SFX_WEAPONS_LASERCANNONFIRE
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	damage = 60 //Old 25

CAPABILITIES(/obj/item/projectile/energy/mob/heavylaser)
	configure(light_glow(range = 3, power = 1, color = "#FF0D00"))
	configure(light_glow(range = 3, power = 1, color = "#FF0D00"))
	configure(item_combat(armor_penetration = 30))

/obj/item/projectile/energy/mob/midlaser
	name = "laser"
	icon_state = "impact_laser"
	fire_sound = SFX_WEAPONS_LASER
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	damage = 40 //old 20

CAPABILITIES(/obj/item/projectile/energy/mob/midlaser)
	configure(item_combat(armor_penetration = 10))

/obj/item/projectile/energy/mob/smalllaser
	name = "laser"
	icon_state = "impact_laser"
	fire_sound = SFX_WEAPONS_LASER
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	damage = 30 //Old 10

CAPABILITIES(/obj/item/projectile/energy/mob/smalllaser)
	configure(item_combat(armor_penetration = 0))


/obj/item/projectile/energy/mob/drone
	name = "laser"
	icon_state = "impact_laser"
	fire_sound = SFX_WEAPONS_LASER
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	damage = 20 //Old 10

/obj/item/projectile/energy/mob/electric_spider
	name = "stun beam"
	icon_state = "impact_stun"
	fire_sound = SFX_WEAPONS_TASER
	nodamage = 1
	taser_effect = 1
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	combustion = FALSE
	agony = 20

CAPABILITIES(/obj/item/projectile/energy/mob/electric_spider)
	configure(item_combat(injury_kind = INJURY_PAIN))
	configure(light_glow(color = "#FFFFFF"))
	configure(item_sounds(hit = SFX_WEAPONS_ZAPBANG))

/obj/item/projectile/energy/mob/precursor
	name = "precursor beam"
	icon = 'icons/obj/projectiles_ch.dmi'
	icon_state = "impact_prec"
	fire_sound = SFX_WEAPONS_MEDIUMLASER

	hud_state = "plasma_rifle"
	damage = 48 //Old 25

CAPABILITIES(/obj/item/projectile/energy/mob/precursor)
	configure(light_glow(color = "#FF0099"))
	configure(item_combat(armor_penetration = 10))


//Eclipse mob stuff

/obj/item/projectile/energy/blob/moth
	damage = 30 //old 15
	flammability = 0.25
	color = "#38b9ff"
	speed = 3.2

CAPABILITIES(/obj/item/projectile/energy/blob/moth)
	configure(item_combat(armor_penetration = 15))

TYPE_TABLE(/obj/item/projectile/energy/blob/moth, blob_projectile_chems, list(REAGENT_ID_FUEL, REAGENT_ID_MOLD))

/obj/item/projectile/energy/blob/moth/on_hit(atom/target, blocked = 0 as num, def_zone as text)
	. = ..()
	if(isliving(target))
		var/mob/living/L = target
		L.adjust_fire_stacks(10)
		L.ignite_mob()

/obj/item/projectile/bullet/pistol/medium/ap/eclipse
	ricochets = 1
	ricochets_max = 8
	ricochet_chance = 100
	speed = 3.2

/obj/item/projectile/energy/electrode/eclipse
	damage = 40 //old 20
	color = "#38b9ff"
	speed = 3.2

/obj/item/projectile/arc/fragmentation/moth
	name = "solar mortar"
	icon_state = "fireball"
	fragment_types = list(
		/obj/item/projectile/energy/blob/moth, /obj/item/projectile/energy/blob/moth, \
		/obj/item/projectile/energy/blob/moth, /obj/item/projectile/energy/blob/moth
		)
	fragment_amount = 3 // Same as a grenade.
	spread_range = 7

/obj/item/projectile/energy/mob/heavysniper
	damage = 60 //Old 40, not doubling that lol
	speed = 1.2
	pass_flags = PASSTABLE | PASSGLASS | PASSGRILLE
	name = "sniper beam"
	icon_state = "impact_xray"

CAPABILITIES(/obj/item/projectile/energy/mob/heavysniper)
	configure(item_combat(armor_penetration = 40))

/obj/item/projectile/energy/declone/burn
	damage = 30 //Old 15
	nodamage = 0
	speed = 3.2
	irradiate = 30

/obj/item/projectile/energy/mob/ionbeam
	name = "Ion Burst"
	damage = 20 //Old 10
	emp_on_hit = TRUE
	icon_state = "impact_blue"
	fire_sound = SFX_WEAPONS_LASER

CAPABILITIES(/obj/item/projectile/energy/mob/ionbeam)
	configure(item_combat(injury_kind = INJURY_ELECTRIC))
	configure(light_glow(color = "#00CCFF"))
