#define OMNI_SHIELD_DRAIN 30

/obj/item/mecha_parts/mecha_equipment/omni_shield
	name = "omni shield"
	desc = "A shield generator that forms an ennlosing, omnidirectional shield around the exosuit."
	icon_state = "shield"
	equip_cooldown = 5
	energy_drain = OMNI_SHIELD_DRAIN
	range = 0

	step_delay = 0.2

	var/obj/item/shield_projector/shields = null
	var/shield_type = /obj/item/shield_projector/rectangle/mecha //: path

	equip_type = EQUIP_HULL

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/omni_shield)
	owns_one(nameof(shields), /obj/item/shield_projector)

/obj/item/mecha_parts/mecha_equipment/omni_shield/critfail()
	..()
	shields.adjust_health(-200)


/obj/item/mecha_parts/mecha_equipment/omni_shield/attach(obj/mecha/M as obj)
	. = ..()
	if(chassis)
		rel_set(src, nameof(shields), new shield_type(chassis))

/obj/item/mecha_parts/mecha_equipment/omni_shield/detach()
	if(chassis)
		rel_clear(src, nameof(shields))
	. = ..()

/obj/item/mecha_parts/mecha_equipment/omni_shield/handle_movement_action()
	if(chassis && shields)
		shields.update_shield_positions()

/obj/item/mecha_parts/mecha_equipment/omni_shield/proc/toggle_shield() as null
	if(shields)
		shields.set_on(!shields.active)
		if(shields.active)
			set_ready_state(FALSE)
			step_delay = 4
			src.mecha_log_message("Activated.")
		else
			set_ready_state(TRUE)
			step_delay = initial(step_delay)
			src.mecha_log_message("Deactivated.")


/obj/item/mecha_parts/mecha_equipment/omni_shield/equip_controls()
	return list(list("key" = "toggle_omnishield", "label" = "[shields?.active ? "Deactivate" : "Activate"]"))

/obj/item/mecha_parts/mecha_equipment/omni_shield/equip_press(mob/user, control as text, value as num|text)
	if(control != "toggle_omnishield")
		return FALSE
	toggle_shield()
	return TRUE

////// The shield projector object
/obj/item/shield_projector/rectangle/mecha
	max_integrity = 200
	shield_regen_delay = 10 SECONDS
	shield_regen_amount = 10
	size_x = 1
	size_y = 1

	var/shift_x = 0 as num
	var/shift_y = 0 as num

	var/obj/mecha/my_mech

// The projector is part of the exosuit's omni shield: without the mech it has nothing to draw power from, so it goes with it.
CAPABILITIES(/obj/item/shield_projector/rectangle/mecha)
	setup(PROC_REF(bind_to_mech))
	ref_one(nameof(my_mech), on_other_deleted = OTHER_DELETE_ME)

/obj/item/shield_projector/rectangle/mecha/proc/bind_to_mech() as null
	if(!istype(loc, /obj/mecha)) // spawned loose (an admin, a sweep): my_mech is an /obj/mecha, and with none there is nothing to follow
		return
	rel_set(src, nameof(my_mech), loc)
	observe(my_mech(), /datum/notice/movable_attempted_move, src, then(TYPE_PROC_REF(/obj/item/shield_projector, update_shield_positions)))
	add_recursive_move(my_mech())
	update_shift(my_mech())

/obj/item/shield_projector/rectangle/mecha/proc/update_shift(atom/movable/mech) as null
	var/icon/my_icon = icon(mech.icon) //holy heck
	var/x_dif = (my_icon.Width() - world.icon_size) / 2
	shift_x = round(x_dif, 1)
	var/y_dif = (my_icon.Height() - world.icon_size) / 2
	shift_y = round(y_dif, 1)

/obj/item/shield_projector/rectangle/mecha/create_shield()
	. = ..()
	if(shift_x || shift_y)
		var/obj/effect/directional_shield/newshield = active_shields[length(active_shields)]
		newshield.set_pixel_x(shift_x)
		newshield.set_pixel_y(shift_y)

/obj/item/shield_projector/rectangle/mecha/adjust_health(amount as num)
	. = ..()
	my_mech().use_power(OMNI_SHIELD_DRAIN)
	if(!active && get_integrity() < shield_regen_amount)
		my_mech().use_power(OMNI_SHIELD_DRAIN * 4)

#undef OMNI_SHIELD_DRAIN

/// my mech
/obj/item/shield_projector/rectangle/mecha/proc/my_mech() as /obj/mecha
	return my_mech
