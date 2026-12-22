/obj/item/halogen_counter
	name = "halogen counter"
	icon = 'icons/obj/device.dmi'
	icon_state = "eftpos"
	desc = "A hand-held halogen counter, used to detect the level of irradiation of living beings."
	w_class = ITEMSIZE_SMALL

CAPABILITIES(/obj/item/halogen_counter)
	configure(movable_motion(throw_range = 7, throw_speed = 3))
	configure(item_thrown(force = 0))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))

/obj/item/halogen_counter/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(!iscarbon(M))
		to_chat(user, span_warning("This device can only scan organic beings!"))
		return ITEM_INTERACT_FAILURE
	act_message(user, M, MSG_SELF(span_notice("Analyzing Results for %T%:")), MSG_OTHERS(span_warning("%U% has analyzed %T%'s radiation levels!")))
	if(M.radiation)
		to_chat(user, span_notice("Radiation Level: [M.radiation]"))
	else
		to_chat(user, span_notice("No radiation detected."))
	return ITEM_INTERACT_SUCCESS
