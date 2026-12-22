

/obj/item/projectile/bullet/srmrocket
	name ="SRM-8 Rocket"
	desc = "Boom"
	icon = 'icons/obj/grenade.dmi'
	icon_state = "missile"
	damage = 30	//Meaty whack. *Chuckles*
	hud_state = "rocket_he"
	hud_state_empty = "rocket_empty"

CAPABILITIES(/obj/item/projectile/bullet/srmrocket)
	configure(movable_motion(does_spin = 0))

/obj/item/projectile/bullet/srmrocket/on_hit(atom/target, blocked=0 as num)
	if(!isliving(target)) //if the target isn't alive, so is a wall or something
		explosion(target, 0, 1, 2, 4)
	else
		explosion(target, 0, 0, 2, 4)
	return 1

/obj/item/projectile/bullet/srmrocket/throw_impact(atom/target)
	if(!isliving(target)) //if the target isn't alive, so is a wall or something
		explosion(target, 0, 1, 2, 4)
	else
		explosion(target, 0, 0, 2, 4)
	spent(src)

/obj/item/projectile/bullet/srmrocket/weak	//Used in the jury rigged one.
	damage = 10
	hud_state = "rocket_he"

/obj/item/projectile/bullet/srmrocket/weak/on_hit(atom/target, blocked=0 as num)
	explosion(target, 0, 0, 2, 4)//No need to have a question.
	return 1

/obj/item/projectile/bullet/srmrocket/weak/throw_impact(atom/target)
	explosion(target, 0, 0, 2, 4)//No need to have a question.
	spent(src)

