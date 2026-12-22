/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay
	name = "energy relay"
	desc = "Wirelessly drains energy from any available power channel in area. The performance index is quite low."
	icon_state = "tesla"
	equip_cooldown = 10
	energy_drain = 0
	range = 0
	var/coeff = 100 as num
	var/static/list/use_channels = list(EQUIP,ENVIRON,LIGHT) //: list(num)
	equip_type = EQUIP_UTILITY

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/var/relaying = FALSE as num

CAPABILITIES(/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay)
	every(0.2 SECONDS, then(PROC_REF(relay_step)), when = nameof(relaying))

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/proc/relay_step(datum/act/timer/A) as null
	if(!chassis) // the relay only works mounted
		return
	if(mech_body_plan().has_affliction(chassis, MECHA_INT_SHORT_CIRCUIT))
		set_ready_state(TRUE)
		set_relaying(FALSE)
		return
	var/cur_charge = chassis.get_charge()
	if(isnull(cur_charge) || !chassis.cell)
		set_ready_state(TRUE)
		occupant_message("No powercell detected.")
		set_relaying(FALSE)
		return
	if(cur_charge<chassis.cell.maxcharge)
		var/area/relay_area = get_area(chassis)
		if(relay_area)
			var/pow_chan
			for(var/c in list(EQUIP,ENVIRON,LIGHT))
				if(relay_area.powered(c))
					pow_chan = c
					break
			if(pow_chan)
				var/delta = min(12, chassis.cell.maxcharge-cur_charge)
				chassis.give_power(delta)
				relay_area.use_power_oneoff(delta*coeff, pow_chan)
	return

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/detach()
	set_relaying(FALSE)
	if(chassis?.energy_relay == src)
		rel_clear(chassis, nameof(chassis.energy_relay))
	..()
	return

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/attach(obj/mecha/M)
	..()
	rel_set(chassis, nameof(chassis.energy_relay), src)
	return

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/attach_refusal(obj/mecha/M)
	. = ..()
	if(isnull(.) && M.energy_relay)
		return /datum/msg/mecha/duplicate_equipment

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/proc/dyngetcharge() as num
	if(equip_ready) //disabled
		return chassis.dyngetcharge()
	var/area/A = get_area(chassis)
	var/pow_chan = get_power_channel(A)
	var/charge = 0
	if(pow_chan)
		charge = 1000 //making magic
	else
		return chassis.dyngetcharge()
	return charge

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/proc/get_power_channel(area/A) as num
	var/pow_chan
	if(A)
		for(var/c in use_channels)
			if(A.powered(c))
				pow_chan = c
				break
	return pow_chan


/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/proc/toggle_relay() as null
	if(relaying)
		set_relaying(FALSE)
		set_ready_state(TRUE)
		src.mecha_log_message("Deactivated.")
	else
		set_relaying(TRUE)
		set_ready_state(FALSE)
		src.mecha_log_message("Activated.")
	return

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/equip_controls()
	return list(list("key" = "toggle_relay", "label" = "[relaying ? "Deactivate" : "Activate"]"))

/obj/item/mecha_parts/mecha_equipment/tesla_energy_relay/equip_press(mob/user, control as text, value as num|text)
	if(control != "toggle_relay")
		return FALSE
	toggle_relay()
	return TRUE
