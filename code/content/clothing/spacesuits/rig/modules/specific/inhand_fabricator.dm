/obj/item/rig_module/fabricator

	name = "matter fabricator"
	desc = "A self-contained microfactory system for hardsuit integration."
	selectable = 1
	usable = 1
	use_power_cost = 15
	icon_state = "enet"

	engage_string = "Fabricate Star"

	interface_name = "death blossom launcher"
	interface_desc = "An integrated microfactory that produces poisoned throwing stars from thin air and electricity."

	var/fabrication_type = /obj/item/material/star/ninja //: path
	var/fire_force = 30 as num
	var/fire_distance = 10 as num

/obj/item/rig_module/fabricator/engage(atom/target, notify_ai as num, mob/user)

	if(!..())
		return 0

	var/mob/living/H = holder.wearer()

	if(target)
		var/obj/item/firing = new fabrication_type()
		firing.forceMove(get_turf(src))
		act_message(H, null, others = span_danger("%U% launches \a [firing]!"))
		firing.throw_at(target,fire_force,fire_distance)
	else
		if(H.get_equipped_item(SLOT_ID_HAND_L) && H.get_equipped_item(SLOT_ID_HAND_R))
			to_chat(H, span_danger("Your hands are full."), type = MESSAGE_TYPE_WARNING)
		else
			var/obj/item/new_weapon = new fabrication_type()
			new_weapon.forceMove(H)
			to_chat(H, span_boldnotice("You quickly fabricate \a [new_weapon]."))
			H.put_in_hands(new_weapon)

	return 1

/obj/item/rig_module/fabricator/energy_net

	name = "net projector"
	desc = "Some kind of complex energy projector with a hardsuit mount."
	icon_state = "enet"

	interface_name = "energy net launcher"
	interface_desc = "An advanced energy-patterning projector used to capture targets."

	engage_string = "Fabricate Net"

	fabrication_type = /obj/item/energy_net
	use_power_cost = 70

/obj/item/rig_module/fabricator/energy_net/engage(atom/target, notify_ai as num, mob/user)

	if(holder && holder.wearer())
		if(..(target, notify_ai, user) && target)
			set_dir(get_dir(src,target))  // Face the target
			holder.wearer().Beam(target,"n_beam",,10)
		return 1
	return 0
