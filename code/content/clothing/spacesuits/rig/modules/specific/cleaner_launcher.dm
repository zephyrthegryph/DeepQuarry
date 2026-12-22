/obj/item/rig_module/cleaner_launcher

	name = "mounted space cleaner launcher"
	desc = "A shoulder-mounted micro-cleaner dispenser."
	selectable = 1
	icon_state = "grenadelauncher"

	interface_name = "integrated cleaner launcher"
	interface_desc = "Discharges loaded cleaner grenades against the wearer's location."

	var/fire_force = 30 as num
	var/fire_distance = 10 as num

	charges = list(
		list("cleaner grenade",   "cleaner grenade",   /obj/item/grenade/chem_grenade/cleaner,  9),
		)

/obj/item/rig_module/cleaner_launcher/accepts_item(obj/item/input_device, mob/living/user)

	if(!istype(input_device) || !istype(user))
		return 0

	var/datum/rig_charge/accepted_item
	for(var/charge in charges)
		var/datum/rig_charge/charge_datum = charges[charge]
		if(input_device.type == charge_datum.product_type)
			accepted_item = charge_datum
			break

	if(!accepted_item)
		return 0

	if(accepted_item.charges >= 5)
		to_chat(user, span_danger("Another grenade of that type will not fit into the module."), type = MESSAGE_TYPE_WARNING)
		return 0

	to_chat(user, span_boldnotice("You slot \the [input_device] into the suit module."))
	consume(input_device, user)
	accepted_item.set_charges(accepted_item.charges + 1)
	return 1

/obj/item/rig_module/cleaner_launcher/engage(atom/target, notify_ai as num, mob/user)

	if(!..())
		return 0

	if(!target)
		return 0

	var/mob/living/carbon/human/H = holder.wearer()

	if(!charge_selected)
		to_chat(H, span_danger("You have not selected a grenade type."), type = MESSAGE_TYPE_WARNING)
		return 0

	var/datum/rig_charge/charge = charges[charge_selected]

	if(!charge)
		return 0

	if(charge.charges <= 0)
		to_chat(H, span_danger("Insufficient grenades!"), type = MESSAGE_TYPE_WARNING)
		return 0

	charge.set_charges(charge.charges - 1)
	var/obj/item/grenade/new_grenade = new charge.product_type(get_turf(H))
	act_message(H, null, others = span_danger("%U% launches \a [new_grenade]!"), chat_type = MESSAGE_TYPE_WARNING)
	new_grenade.activate(H)
	new_grenade.throw_at(target,fire_force,fire_distance)
