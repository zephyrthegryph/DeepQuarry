/obj/item/gun/projectile/automatic/fluff/crestrose
	name = "Crescent Rose"
	desc = "Can you match my resolve? If so then you will succeed. I believe that the human spirit is indomitable. Keep Moving Forward. Uses 7.62mm rounds."
	icon = 'icons/vore/custom_guns_vr.dmi'
	icon_state = "crestrose_fold"

	icon_override = 'icons/vore/custom_guns_vr.dmi'
	item_state = "laser" //placeholder

	w_class = ITEMSIZE_NORMAL
	fire_sound = SFX_WEAPONS_GUNSHOT_LIGHT
	load_method = MAGAZINE
	recoil = 2
	auto_eject = 1
	auto_eject_sound = SFX_WEAPONS_SMG_EMPTY_ALARM
	caliber = "s762"
	magazine_type = /obj/item/ammo_magazine/m762
	allowed_magazines = list(/obj/item/ammo_magazine/m762)

	firemodes = list(
	list(mode_name="fold", icon_state="crestrose_fold",item_state = "laser",force=3),
	list(mode_name="scythe", icon_state="crestrose",item_state = "crestrose",force=15),
	)

CAPABILITIES(/obj/item/gun/projectile/automatic/fluff/crestrose)
	configure(item_worn(slots = TRAIT_NONE))
	configure(item_combat(force = 3))
	configure(item_sounds(hit = TRAIT_NONE))

/obj/item/gun/projectile/automatic/fluff/crestrose/switch_firemodes(mob/user)
	if(..())
		update_held_icon()


/obj/item/gun/projectile/automatic/fluff/crestrose/handle_shield(mob/user, damage as num, atom/damage_source = null, mob/attacker = null, def_zone = null as text, attack_text = "the attack" as text)
	if(default_parry_check(user, attacker, damage_source) && prob(50))
		act_message(user, src, others = span_danger("%U% parries [attack_text] with %T%!"))
		play_sfx(user, SFX_WEAPONS_PUNCHMISS, 2, extrarange = 0)
		return 1
	return 0
