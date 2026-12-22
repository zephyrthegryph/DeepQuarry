/obj/item/rig_module/rescue_pharm
	name = "micro-pharmacy"
	desc = "A small chemical dispenser with integrated micro cartridges."
	icon = 'icons/obj/rig_modules.dmi'
	icon_state = "generic"
	usable = 0
	selectable = 1
	disruptive = 1
	toggleable = 1

	use_power_cost = 0
	active_power_cost = 5

	activate_string = "Enable Regen"
	deactivate_string = "Disable Regen"

	interface_name = "mounted chem injector"
	interface_desc = "Dispenses loaded chemicals via an arm-mounted injector."

	var/max_reagent_volume = 20 as num //Regen to this volume
	var/chems_to_use = 5 as num //Per injection

	charges = list(
		list(REAGENT_ID_INAPROVALINE,  REAGENT_ID_INAPROVALINE,  0, 20),
		list(REAGENT_ID_ANTITOXIN,  REAGENT_ID_ANTITOXIN,  0, 20),
		list(REAGENT_ID_PARACETAMOL,      REAGENT_ID_PARACETAMOL,      0, 20),
		list(REAGENT_ID_DEXALIN,  REAGENT_ID_DEXALIN,      0, 20)
		)

/obj/item/rig_module/rescue_pharm/module_tick()
	. = ..()
	if(active)
		var/did_work = 0

		for(var/charge in charges)
			var/datum/rig_charge/C = charges[charge]

			//Found one that isn't full
			if(C.charges < max_reagent_volume)
				did_work = 1
				C.set_charges(C.charges + 1)
				break

		if (!did_work)
			deactivate() //All done

/obj/item/rig_module/rescue_pharm/engage(atom/target, notify_ai as num, mob/user)
	if(!target)
		return 1 //You're just toggling the module on, not clicking someone.

	var/mob/living/carbon/human/H = holder.wearer()

	if(!charge_selected)
		to_chat(H,span_danger("You have not selected a chemical type."), type = MESSAGE_TYPE_WARNING)
		return 0

	var/datum/rig_charge/charge = charges[charge_selected]

	if(!charge)
		return 0

	if(charge.charges <= 0)
		to_chat(H,span_danger("Insufficient chems!"), type = MESSAGE_TYPE_WARNING)
		return 0

	var/use_amount = chems_to_use
	if(charge.charges < use_amount)
		use_amount = charge.charges

	var/mob/living/carbon/target_mob
	if(istype(target,/mob/living/carbon))
		target_mob = target
	else
		return 0

	to_chat(H,span_notice("You inject [target_mob == H ? "yourself" : target_mob] with [use_amount] unit\s of [charge.short_name]."))
	to_chat(target_mob,span_notice("You feel a rushing in your veins as you're injected by \the [src]."))
	target_mob.reagents.add_reagent(charge.display_name, use_amount)

	charge.set_charges(charge.charges - use_amount)
	if(charge.charges < 0) charge.set_charges(0)

	return 1
