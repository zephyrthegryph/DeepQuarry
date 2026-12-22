/obj/item/gun/launcher
	name = "launcher"
	desc = "A device that launches things."
	w_class = ITEMSIZE_HUGE

	var/release_force = 0 as num
	var/throw_distance = 10 as num
	muzzle_flash = 0
	fire_sound_text = "a launcher firing"

CAPABILITIES(/obj/item/gun/launcher)
	configure(item_worn(slots = SLOT_BACK))

//This normally uses a proc on projectiles and our ammo is not strictly speaking a projectile.
/obj/item/gun/launcher/can_hit(mob/living/target as mob, mob/living/user as mob)
	return 1

//Override this to avoid a runtime with suicide handling.
/obj/item/gun/launcher/handle_suicide(mob/living/user)
	to_chat(user, span_red("Shooting yourself with \a [src] is pretty tricky. You can't seem to manage it."))
	return

/obj/item/gun/launcher/proc/update_release_force(obj/item/projectile) as num
	return 0

/obj/item/gun/launcher/process_projectile(obj/item/projectile, mob/user, atom/target, target_zone as text, params=null as text, pointblank=0 as num, reflex=0 as num)
	update_release_force(projectile)
	projectile.forceMove(get_turf(user))
	projectile.throw_at(target, throw_distance, release_force, user)
	return 1
