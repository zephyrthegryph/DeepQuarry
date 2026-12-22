
/obj/item/projectile/energy/fireball
	name = "fireball"
	icon_state = "fireball2"
	damage = 15

	combustion = TRUE

CAPABILITIES(/obj/item/projectile/energy/fireball)
	configure(item_combat(armor_penetration = 25))

/obj/item/projectile/energy/fireball/on_hit(atom/target, blocked = 0 as num)
	new /obj/effect/explosion(get_turf(target))
	explosion(target, -1, 0, 2, 0, 0) // Don't spam admins
	..()

/obj/item/projectile/energy/fireball/on_impact(atom/target)
	new /obj/effect/explosion(get_turf(target))
	explosion(target, -1, 0, 2, 0, 0) // Don't spam admins
	..()
