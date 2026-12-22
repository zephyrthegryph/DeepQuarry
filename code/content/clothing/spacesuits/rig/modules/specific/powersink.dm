/obj/item/rig_module/power_sink
	name = "hardsuit power sink"
	desc = "An heavy-duty power sink."
	icon_state = "powersink"
	toggleable = 1
	activates_on_touch = 1
	disruptive = 0

	activate_string = "Enable Power Sink"
	deactivate_string = "Disable Power Sink"

	interface_name = "niling d-sink"
	interface_desc = "Colloquially known as a power siphon, this module drains power through the suit hands into the suit battery."

	var/tmp/atom/interfaced_with	// Currently draining power from this device.
	var/total_power_drained = 0 as num
	var/atom/drain_loc

CAPABILITIES(/obj/item/rig_module/power_sink)
	ref_one(nameof(interfaced_with), /atom)
	ref_one(nameof(drain_loc), /atom)

/obj/item/rig_module/power_sink/deactivate(forced = FALSE as num, mob/user)

	if(interfaced_with())
		if(holder && holder.wearer())
			to_chat(holder.wearer(), span_warning("Your power sink retracts as the module deactivates."))
		drain_complete()
	rel_clear(src, nameof(interfaced_with))
	total_power_drained = 0
	return ..()

/obj/item/rig_module/power_sink/activate(skip_engage = 0 as num, mob/user)
	rel_clear(src, nameof(interfaced_with))
	total_power_drained = 0
	return ..()

/obj/item/rig_module/power_sink/engage(atom/target, notify_ai as num, mob/user)

	if(!..())
		return 0

	//Target wasn't supplied or we're already draining.
	if(interfaced_with())
		return 0

	if(!target)
		return 1

	// Are we close enough?
	var/mob/living/carbon/human/H = holder.wearer()
	if(!target.Adjacent(H))
		return 0

	// Is it a valid power source?
	if(target.drain_power(1) <= 0)
		return 0

	to_chat(H, span_danger("You begin draining power from [target]!"), type = MESSAGE_TYPE_WARNING)
	rel_set(src, nameof(interfaced_with), target)
	rel_set(src, nameof(drain_loc), interfaced_with().loc)

	fx_sparks(holder, 5, FALSE)
	play_sfx(H, SFX_EFFECTS_SPARKS2)

	return 1

/obj/item/rig_module/power_sink/accepts_item(obj/item/input_device, mob/living/user)
	var/can_drain = input_device.drain_power(1)
	if(can_drain > 0)
		engage(input_device, FALSE, user)
		return 1
	return 0

/obj/item/rig_module/power_sink/module_tick()

	if(!interfaced_with())
		return ..()

	var/mob/living/carbon/human/H
	if(holder && holder.wearer())
		H = holder.wearer()

	if(!H || !istype(H))
		return 0

	fx_sparks(holder, 5, FALSE)
	play_sfx(H, SFX_EFFECTS_SPARKS2)

	H.break_cloak()

	if(!holder.cell)
		to_chat(H, span_danger("Your power sink flashes an error; there is no cell in your rig."), type = MESSAGE_TYPE_WARNING)
		drain_complete(H)
		return

	if(!interfaced_with() || !interfaced_with().Adjacent(H) || !(interfaced_with().loc == drain_loc))
		to_chat(H, span_warning("Your power sink retracts into its casing."))
		drain_complete(H)
		return

	if(holder.cell.fully_charged())
		to_chat(H, span_warning("Your power sink flashes an amber light; your rig cell is full."))
		drain_complete(H)
		return

	// Attempts to drain up to 12.5*cell-capacity kW, determines this value from remaining cell capacity to ensure we don't drain too much.
	// 1Ws/(12.5*CELLRATE) = 40s to charge
	var/to_drain = min(12.5*holder.cell.maxcharge, ((holder.cell.maxcharge - holder.cell.charge) / CELLRATE))
	var/target_drained = interfaced_with().drain_power(0,0,to_drain)
	if(target_drained <= 0)
		to_chat(H, span_danger("Your power sink flashes a red light; there is no power left in [interfaced_with()]."), type = MESSAGE_TYPE_WARNING)
		drain_complete(H)
		return

	holder.add_power(target_drained, interfaced_with())
	total_power_drained += target_drained

	return

/obj/item/rig_module/power_sink/proc/drain_complete(mob/living/M) as null

	if(!interfaced_with())
		if(M)
			to_chat(M, span_notice(span_bold("Total power drained:") + " [round(total_power_drained*CELLRATE)] cell units."))
	else
		if(M)
			to_chat(M, span_notice(span_bold("Total power drained from [interfaced_with()]:") + " [round(total_power_drained*CELLRATE)] cell units."))
		interfaced_with().drain_power(0,1,0) // Damage the victim.

	rel_clear(src, nameof(drain_loc))
	rel_clear(src, nameof(interfaced_with))
	total_power_drained = 0

/// Currently draining power from this device. (a relation view: null once it is deleted).
/obj/item/rig_module/power_sink/proc/interfaced_with() as /atom
	return interfaced_with
