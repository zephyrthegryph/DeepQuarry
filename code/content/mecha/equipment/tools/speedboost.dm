/obj/item/mecha_parts/mecha_equipment/speedboost
	name = "ripley leg actuator overdrive"
	desc = "System enhancements and overdrives to make a ripley's legs move faster."
	icon_state = "tesla"
	required_type = list(/obj/mecha/working/ripley)

	equip_type = EQUIP_HULL

	var/slowdown_multiplier = 0.75 as num	// How much does the exosuit multiply its slowdown by if it's the proper type?

/obj/item/mecha_parts/mecha_equipment/speedboost/get_step_delay()
	if(enable_special)
		return -1
	else
		return 3

/obj/item/mecha_parts/mecha_equipment/speedboost/detach()
	if(chassis) // a part detached from no exosuit (a fresh one deleted) has no speed to give back
		chassis.step_in = initial(chassis.step_in)
	..()
	return
