/*
 * Empty
 */
/obj/item/cell/empty
	charge = 0

/*
 * Crap
 */
/obj/item/cell/crap
	standard_overlays = FALSE
	name = "\improper rechargable AA battery"
	desc = "An older, cheap power cell. It's probably been in use for quite some time now."
	desc = "You can't top the plasma top." // TOTALLY TRADEMARK INFRINGEMENT //
	icon_state = "crap"
	charge = 500
	maxcharge = 500
	robot_durability = 20

/obj/item/cell/crap/empty
	charge = 0

/*
 * APC
 */
/obj/item/cell/apc
	name = "heavy-duty power cell"
	icon_state = "apc"
	charge = 5000
	maxcharge = 5000

/*
 * Robot
 */
/obj/item/cell/robot_station
	name = "standard robot power cell"
	charge = 7500
	maxcharge = 7500

/*
 * High
 */
/obj/item/cell/high
	name = "high-capacity power cell"
	icon_state = "b_hi"
	charge = 10000
	maxcharge = 10000
	robot_durability = 55

/obj/item/cell/high/empty
	charge = 0

/*
 * Super
 */
/obj/item/cell/super
	name = "super-capacity power cell"
	icon_state = "b_sup"
	charge = 20000
	maxcharge = 20000
	robot_durability = 60

/obj/item/cell/super/empty
	charge = 0

/*
 * Syndicate
 */
/obj/item/cell/robot_syndi
	name = "syndicate robot power cell"
	icon_state = "b_sup" //We don't want roboticists confuse it with a low standard cell
	charge = 25000
	maxcharge = 25000
	robot_durability = 65

CAPABILITIES(/obj/item/cell/robot_syndi)
	configure(atom_rules(description_fluff = "Almost as good as a hyper."))

/*
 * Hyper
 */
/obj/item/cell/hyper
	name = "hyper-capacity power cell"
	icon_state = "b_hy"
	charge = 30000
	maxcharge = 30000
	robot_durability = 70

/obj/item/cell/hyper/empty
	charge = 0

/*
 * Mecha
 */
/obj/item/cell/mech
	name = "mecha power cell"
	icon_state = "exs_s"
	connector_type = "mech"
	charge = 15000
	maxcharge = 15000

/obj/item/cell/mech/lead
	standard_overlays = FALSE
	name = "lead acid battery"
	desc = "An ancient battery design not commonly seen anymore. It looks like it'd fit inside a mech however..."
	icon_state = "lead"
	charge = 8000
	maxcharge = 8000

/obj/item/cell/mech/high
	name = "high-capacity mecha power cell"
	icon_state = "exs_m"
	charge = 20000
	maxcharge = 20000

/obj/item/cell/mech/super
	name = "super-capacity mecha power cell"
	icon_state = "exs_l"
	charge = 25000
	maxcharge = 25000

/*
 * Infinite
 */
/obj/item/cell/infinite
	name = "infinite-capacity power cell!"
	icon_state = "infinite_b"
	charge = 30000
	maxcharge = 30000 //determines how badly mobs get shocked
	robot_durability = 200

CAPABILITIES(/obj/item/cell/infinite)
	configure(atom_rules(emp_protection = EMP_PROTECT_SELF))

/obj/item/cell/infinite/check_charge()
	return 1

/obj/item/cell/infinite/use(amount as num, seconds = 0 as num)
	return max(amount, 0)

/*
 * Potato
 */
/obj/item/cell/potato
	name = "potato battery"
	desc = "A rechargable starch based power cell."
	icon_state = "potato"
	material_total = 100
	charge = 100
	maxcharge = 300
	minor_fault = 1
	robot_durability = 30

/*
 * Slime
 */
/obj/item/cell/slime
	name = "charged slime core"
	desc = "A yellow slime core infused with phoron, it crackles with power."
	icon = 'icons/mob/slimes.dmi' //'icons/obj/harvest.dmi'
	icon_state = "yellow slime extract" //"potato_battery"
	connector_type = "slime"
	charge = 20000
	maxcharge = 20000
	charge_amount = 500 // 2.5%.
	self_recharge = TRUE
	standard_overlays = FALSE

/*
 * Emergency Light
 */
/obj/item/cell/emergency_light
	standard_overlays = FALSE
	name = "miniature power cell"
	desc = "A tiny power cell with a very low power capacity. Used in light fixtures to power them in the event of an outage."
	charge = 360
	maxcharge = 360 // Emergency lights use 0.2 W per tick, meaning ~30 minutes of emergency power from a cell //
	icon_state = "em_light"
	connector_type = "emergency"
	w_class = ITEMSIZE_TINY

CAPABILITIES(/obj/item/cell/emergency_light)
	setup(PROC_REF(drain_if_area_depowered))

/// A cell in a naturally depowered area starts with no power.
/obj/item/cell/emergency_light/proc/drain_if_area_depowered() as null
	var/area/A = get_area(src)
	if(A && (!A.lightswitch || !glow_of(A).power))
		set_charge(0) //For naturally depowered areas, we start with no power

/*
 * Backup Battery
 *
 * Not actually a cell, but if people look for it, they'll probably look near other cells
 */
/obj/item/fbp_backup_cell
	name = "backup battery"
	desc = "A small one-time-use chemical battery for synthetic crew when they are low on power in emergency situations."
	icon = 'icons/obj/power_cells_old.dmi'
	icon_state = "backup"
	w_class = ITEMSIZE_SMALL
	var/amount = 150 as num
	var/used = FALSE as num

/obj/item/fbp_backup_cell/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(!used && ishuman(M))
		var/mob/living/carbon/human/H = M
		if(HAS_SYNTHETIC_BIOLOGY(H))
			if(nutrition_of(H) <= amount)
				use(user,H)
				return ITEM_INTERACT_SUCCESS
			else
				to_chat(user,span_warning("The difference in potential is too great. [user == M ? "You have" : "[H] has"] too much charge to use such a small battery."))
				return ITEM_INTERACT_FAILURE
		else if(M == user)
			to_chat(user,span_warning("You lick the cell, and your tongue tingles slightly."))
			return ITEM_INTERACT_SUCCESS
		else
			to_chat(user,span_warning("This cell is meant for use on humanoid synthetics only."))
			return ITEM_INTERACT_FAILURE

	. = ..()

/obj/item/fbp_backup_cell/proc/use(mob/living/user, mob/living/target) as null
	if(used)
		return
	set_used(TRUE)
	desc += " This one has already been used."
	target.adjust_nutrition(amount)
	user.custom_emote(message = "connects \the [src] to [user == target ? "their" : "[target]'s"] charging port, expending it.")

//The machine cell
/obj/item/cell/void
	name = "void cell (machinery)"
	desc = "An alien technology that produces energy seemingly out of nowhere. Its small, cylinderal shape means it might be able to be used with human technology, perhaps?"
	icon = 'icons/obj/abductor.dmi'
	icon_state = "cell"
	charge = 10000
	maxcharge = 10000
	charge_amount = 500
	self_recharge = TRUE
	charge_delay = 50
	standard_overlays = FALSE
	var/swaps_to = /obj/item/cell/device/weapon/recharge/alien //: path
	robot_durability = 100

CAPABILITIES(/obj/item/cell/void)
	// The mode swap takes precedence over the cell's inherited charge/drain actions.
	op("self", in_hand(), priority(OP_PRIORITY_DEFAULT), label("Use"), then(PROC_REF(interaction_self)))

/// Old attack_self.
/obj/item/cell/void/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	var/cell_name = "[src]"
	var/percentage = charge/maxcharge
	var/original_persist_storable = persist_storable
	var/replacement_type = swaps_to
	if(!consume(src, user))
		return TRUE
	to_chat(user, span_notice("You swap [cell_name] to 'device cell' mode."))
	var/obj/item/cell/newcell = new replacement_type(null)
	user.put_in_active_hand(newcell)
	newcell.set_charge(newcell.maxcharge * percentage)
	newcell.set_persist_storable(original_persist_storable)
	return TRUE

/obj/item/cell/void/hybrid
	icon = 'icons/obj/power_vr.dmi'
	icon_state = "cellb"
	swaps_to = /obj/item/cell/device/weapon/recharge/alien/hybrid

/*
 * Security Borg
 */
/obj/item/cell/secborg
	name = "security borg rechargable D battery"
	icon_state = "secborg"
	charge = 2400
	maxcharge = 2400

/obj/item/cell/secborg/empty
	charge = 0

/*
 * Giga
 */
/obj/item/cell/giga
	name = "giga-capacity power cell"
	icon_state = "meb_b_hi"
	charge = 40000
	maxcharge = 40000

/obj/item/cell/giga/empty
	charge = 0

/obj/item/fbp_backup_cell/draw(datum/look/look)
	..()
	look.overlay("[initial(icon_state)]_100", when = !used)
