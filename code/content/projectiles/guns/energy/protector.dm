// -------------- Protector -------------
/obj/item/gun/energy/gun/protector/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("This gun can only be fired in lethal mode while on higher security alert levels.") + additional_information)

/obj/item/gun/energy/gun/protector
	name = "small energy gun"
	desc = "The WT-98a 'Protector' is a common sidearm developed by Ward-Takahashi GMC. It features a powerful stun mode, and \
	an alert-level-locked lethal mode, only usable when the connected jurisdiction allows. It also features an integrated flashlight!"

	icon = 'icons/vore/custom_guns_vr.dmi'
	icon_state = "prot"

	icon_override = 'icons/vore/custom_guns_vr.dmi'
	item_state = "gun"

	fire_sound = SFX_WEAPONS_TASER
	projectile_type = /obj/item/projectile/beam/stun/med // default proj uses weak stun but firemode switches to med, fixing

	modifystate = "stun"

	dna_lock = TRUE
	charge_sections = 3 //For the icon
	ammo_x_offset = 2
	ammo_y_offset = 0
	can_flashlight = TRUE
	light_state = "prot_light"
	flight_x_offset = 0
	flight_y_offset = 0
	var/gun_light_on = FALSE as num
	var/brightness_on = 5 as num

	w_class = ITEMSIZE_SMALL

	firemodes = list(
		list(mode_name="stun", projectile_type=/obj/item/projectile/beam/stun/med, modifystate="stun", charge_cost = 400),
		list(mode_name="lethal", projectile_type=/obj/item/projectile/beam, modifystate="kill", charge_cost = 800),
		)

	var/emagged = FALSE as num

CAPABILITIES(/obj/item/gun/energy/gun/protector)
	configure(atom_rules(catalogue_data = list(/datum/category_item/catalogue/information/organization/ward_takahashi)))
	configure(atom_rules(description_fluff = "One of the few sidearms developed by Ward-Takahashi, this gun has a wireless connection to the computer's datacore to ensure it can't be used without authorization from heads of staff who have raised the alert level. Until then, *click*!", description_antag = "The gun can be emagged to remove the lethal security level restriction, allowing it to be fired on lethal mode at all times."))
	configure(item_rules(actions_types = list(/datum/action/item_action/toggle_gunlight)))

/obj/item/gun/energy/gun/protector/special_check(mob/user)
	if(!emagged && mode_name == "lethal" && get_security_level() == "green")
		to_chat(user,span_warning("The trigger refuses to depress while on the lethal setting under security level green!"))
		return FALSE

	return ..()

/obj/item/gun/energy/gun/protector/ui_action_click(mob/user, actiontype /*: path */)
	set_gun_light_on(!gun_light_on)
	play_sfx(src, SFX_WEAPONS_EMPTY, 0.8)
	update_brightness(user)

/obj/item/gun/energy/gun/protector/proc/update_brightness(mob/user = null) as null
	if(gun_light_on)
		set_glow(src, GLOW(brightness_on, null, null))
	else
		set_glow(src, GLOW(0, null, null))

/obj/item/gun/energy/gun/protector/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	..()
	if(!emagged)
		emagged = TRUE
		to_chat(user,span_warning("You disable the alert level locking mechanism on \the [src]!"))

	return TRUE


/// The look: the fire mode lamp, the charge pips (or the empty lamp) and the flashlight.
/obj/item/gun/energy/gun/protector/draw_charge_state(datum/look/look)
	var/base = initial(icon_state)
	var/charge_state = "[base]_charge"
	if(modifystate)
		look.overlay("[base]_[modifystate]")
		charge_state += "_[modifystate]"
	if(power_supply)
		var/ratio = charge_pips()
		if(power_supply.charge < charge_cost)
			look.overlay("[base]_empty")
		else if(!shaded_charge)
			for(var/i = ratio, i >= 1, i--)
				look.overlay(look_overlay_image(icon, charge_state, pixel_x = ammo_x_offset * (i - 1)))
		else
			look.overlay("[base]_[modifystate][ratio]")
	look.overlay(light_state, when = can_flashlight && gun_light_on)

/// The charge pips lit: the cell's fill, rounded up to the gun's sections.
/obj/item/gun/energy/gun/protector/proc/charge_pips() as num
	if(power_supply.maxcharge <= 0)
		return 0
	return CEILING(((power_supply.charge / power_supply.maxcharge) * charge_sections), 1)

/obj/item/gun/energy/gun/protector/unlocked
	emagged = TRUE
	name = "small energy gun"
	desc = "The LAEP95 'Protector' is another firearm from Lawson Arms and "+TSC_HEPH+", unlike the Perun this is designed for issue to non-security staff. It contains a detachable cell. It also features an integrated flashlight!"

/obj/item/gun/energy/gun/protector/pilotgun/locked/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("It's incapable of firing within the proximity of Nanotrasen facilities, courtesy of the built-in safety interlock.") + additional_information)

/obj/item/gun/energy/gun/protector/pilotgun/locked
	name = "secure shuttle-protection pistol"
	desc = "The LAEP97 'Defender' is a variant of another firearm from Lawson Arms and "+TSC_HEPH+", designed to be issued to pilots for defence of their craft from trespassers whilst in-flight. It contains a detachable cell, two modes of fire and a safety interlock to minimize workplace accidents. It also features an integrated flashlight!"

	firemodes = list(
		list(mode_name="stunbeam", projectile_type=/obj/item/projectile/beam/stun/med, modifystate="stun", charge_cost = 400),
		list(mode_name="electrode", projectile_type=/obj/item/projectile/energy/electrode/strong, modifystate="zap", charge_cost = 800),
		)

	req_access = list(ACCESS_ARMORY) //for toggling safety
	var/locked = 1 as num
	var/lockable = 1 as num

CAPABILITIES(/obj/item/gun/energy/gun/protector/pilotgun/locked)
	configure(atom_rules(description_fluff = "A lighter weapon designed for pilots, this gun has a wireless connection to the computer's datacore to ensure it can't be used within the bounds of NT facilities without authorization from ranking members of security, or the Captain."))

/// Old attackby.
/obj/item/gun/energy/gun/protector/pilotgun/locked/gun_item(datum/act/op/A)
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/obj/item/card/id/id = I.GetID()
	if(istype(id) && lockable)
		if(check_access(id))
			locked = !locked
			to_chat(user, span_warning("You [locked ? "enable" : "disable"] the safety interlock on \the [src]."))
		else
			to_chat(user, span_warning("Access denied."))
		act_message(user, src, others = span_notice("%U% swipes %I% against %T%."), item = I)
		return OP_PASS
	return ..()

/obj/item/gun/energy/gun/protector/pilotgun/locked/on_emag(remaining_charges as num, mob/user, obj/item/emag_source)
	return ..()

/obj/item/gun/energy/gun/protector/pilotgun/locked/special_check(mob/user)
	if(locked)
		var/turf/T = get_turf(src)
		if(T.z in using_map.station_levels)
			to_chat(user, span_warning("The safety device prevents the gun from firing this close to the facility."))
			return 0
	return ..()
