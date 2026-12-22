/*
 * Rigsuit upgrades/abilities.
 */

/datum/rig_charge
	var/short_name = "undef" as text
	var/display_name = "undefined" as text
	var/product_type //: path /obj/item/grenade|null
	var/charges = 0 as num

MATERIAL_MIX(/obj/item/rig_module, list(MAT_STEEL = 800, MAT_PLASTIC = 1000, MAT_GLASS = 200))
/obj/item/rig_module
	name = "hardsuit upgrade"
	desc = "It looks pretty sciency."
	icon = 'icons/obj/rig_modules.dmi'
	icon_state = "module"

	var/damage = 0 as num
	var/obj/item/rig/holder

	var/module_cooldown = 10 as num
	var/next_use = 0 as num

	var/toggleable as num|null                      // Set to 1 for the device to show up as an active effect.
	var/usable as num|null                          // Set to 1 for the device to have an on-use effect.
	var/selectable as num|null                      // Set to 1 to be able to assign the device as primary system.
	var/redundant as num|null                       // Set to 1 to ignore duplicate module checking when installing.
	var/permanent as num|null                       // If set, the module can't be removed.
	var/disruptive = 1 as num                  // Can disrupt by other effects.
	var/activates_on_touch as num|null              // If set, unarmed attacks will call engage() on the target.

	var/active as num|null                          // Basic module status
	var/disruptable as num|null                     // Will deactivate if some other powers are used.

	var/use_power_cost = 0 as num              // Power used when single-use ability called.
	var/active_power_cost = 0 as num           // Power used when turned on.
	var/passive_power_cost = 0 as num          // Power used when turned off.

	var/list/charges /* Associative list of charge types and remaining numbers. */ //: list(text = /datum/rig_charge)
	var/charge_selected                 /* Currently selected option used for charge dispensing. */ //: text|null

	// Icons.
	var/suit_overlay as text|null
	var/suit_overlay_icon = 'icons/mob/rig_modules.dmi'
	var/suit_overlay_active as text|null             // If set, drawn over icon and mob when effect is active.
	var/suit_overlay_inactive as text|null           // As above, inactive.

	//Display fluff
	var/interface_name = "hardsuit upgrade" as text
	var/interface_desc = "A generic hardsuit upgrade." as text
	var/engage_string = "Engage" as text
	var/activate_string = "Activate" as text
	var/deactivate_string = "Deactivate" as text

	var/list/stat_modules //: list(/atom/movable/stat_rig_module)


CAPABILITIES(/obj/item/rig_module)
	ref_one(nameof(holder), /obj/item/rig)
	setup(PROC_REF(prepare_module))
	owns_many(nameof(stat_modules), starts = list(/atom/movable/stat_rig_module/activate, /atom/movable/stat_rig_module/deactivate, /atom/movable/stat_rig_module/engage, /atom/movable/stat_rig_module/select, /atom/movable/stat_rig_module/charge))
	op("mend_paste", item(/obj/item/stack/nanopaste), label("Mend with nanopaste"), needs(req(PROC_REF(damaged))),
		begins(MSG(rig_module/mending)), wait(3 SECONDS), then(PROC_REF(mend_with_paste)))
	op("mend_cable", item(/obj/item/stack/cable_coil), label("Mend with cable"),
		needs(req(PROC_REF(damaged)), req(PROC_REF(mendable_with_cable))),
		begins(MSG(rig_module/mending)), wait(3 SECONDS), then(PROC_REF(mend_with_cable)))

MSG_DEF_SELF(rig_module/undamaged, "There is no damage to mend.")
MSG_DEF_SELF(rig_module/crude, "There is no damage that you are capable of mending with such crude tools.")
MSG_DEF_SELF(rig_module/mending, "You start mending the damaged portions of %T%...")

/// Requirement: the module is damaged (its damage is fixed while the click is decided).
/obj/item/rig_module/proc/damaged(datum/act/op/A) /*returns: path*/
	return (read_once(damage) != 0) ? null : MSG(rig_module/undamaged)

/// Requirement: it is not past what cable can mend (almost destroyed is the only state cable improves).
/obj/item/rig_module/proc/mendable_with_cable(datum/act/op/A) /*returns: path*/
	return (read_once(damage) == 2) ? null : MSG(rig_module/crude)

/obj/item/rig_module/examine()
	. = ..()
	switch(damage)
		if(0)
			. += "It is undamaged."
		if(1)
			. += "It is badly damaged."
		if(2)
			. += "It is almost completely destroyed."

/obj/item/rig_module/proc/mend_with_paste(datum/act/op/A) as num
	set_damage(0)
	to_chat(A.actor, "You mend the damage to [src] with [A.held].")
	var/obj/item/stack/nanopaste/paste = A.held
	paste.use(1)
	return OP_OK

/obj/item/rig_module/proc/mend_with_cable(datum/act/op/A) as num
	var/obj/item/stack/cable_coil/cable = A.held
	if(damage != 1 && cable.use(5))
		set_damage(1)
		to_chat(A.actor, "You mend some of damage to [src] with [cable], but you will need more advanced tools to fix it completely.")
	return OP_OK

/// Shows the inactive overlay and turns the declared charge lists into charge datums.
/obj/item/rig_module/proc/prepare_module() as null
	if(suit_overlay_inactive)
		set_suit_overlay(suit_overlay_inactive)

	if(charges && charges.len)
		var/list/processed_charges /*: list(text = /datum/rig_charge) */ = list()
		for(var/list/charge in charges)
			var/datum/rig_charge/charge_dat = new

			charge_dat.short_name   = text_or_null(charge[1])
			charge_dat.set_display_name(text_or_null(charge[2]))
			// Chemical doses use 0 in the product slot. Only launchers carry a grenade path.
			var/product = charge[3]
			if(ispath(product, /obj/item/grenade))
				charge_dat.product_type = product
			charge_dat.set_charges(num_or_null(charge[4]))

			if(!charge_selected) charge_selected = charge_dat.short_name
			processed_charges[charge_dat.short_name] = charge_dat

		charges = processed_charges



// Called when the module is installed into a suit.
/obj/item/rig_module/proc/installed(obj/item/rig/new_holder) as null
	rel_set(src, nameof(holder), new_holder)
	return

//Proc for one-use abilities like teleport.
/obj/item/rig_module/proc/engage(atom/target, notify_ai as num, mob/user) as num

	if(!user)
		return 0

	if(damage >= 2)
		to_chat(user, span_warning("The [interface_name] is damaged beyond use!"))
		return 0

	if(!COOLDOWN_FINISHED(src, next_use))
		to_chat(user, span_warning("You cannot use the [interface_name] again so soon."))
		return 0

	if(!holder || holder.canremove)
		to_chat(user, span_warning("The suit is not initialized."))
		return 0

	if(user.lying || user.stat || user.has_status(STAT_STUNNED) || user.has_status(STAT_PARALYZED) || user.has_status(STAT_WEAKENED))
		to_chat(user, span_warning("You cannot use the suit in this state."))
		return 0

	if(holder.wearer() && holder.wearer().lying)
		to_chat(user, span_warning("The suit cannot function while the wearer is prone."))
		return 0

	if(holder.security_check_enabled && !holder.check_suit_access(user))
		to_chat(user, span_danger("Access denied."), type = MESSAGE_TYPE_WARNING)
		return 0

	if(!user.use_rig_module_power(holder, src, use_power_cost) )
		return 0

	COOLDOWN_START(src, next_use, module_cooldown)

	return 1

// Proc for toggling on active abilities.
/obj/item/rig_module/proc/activate(skip_engage = 0 as num, mob/user) as num // Allow us to skip the engage call.
	// Allow us to skip the engage call
	if(active)
		return 0
	if(!skip_engage && !engage(null, FALSE, user))
		return 0
	set_active(1)

	after(src, 0.1 SECONDS, PROC_REF(refresh_suit_overlay))

	return 1

// Proc for toggling off active abilities.
/obj/item/rig_module/proc/deactivate(forced = FALSE as num, mob/user) as num

	if(!active)
		return 0

	set_active(0)

	after(src, 0.1 SECONDS, PROC_REF(refresh_suit_overlay))

	return 1

// Called when the module is uninstalled from a suit.
/obj/item/rig_module/proc/removed() as null
	deactivate()
	rel_clear(src, nameof(holder))
	return

// Called by the hardsuit each rig tick (rig.dm); returns the power it draws.
/obj/item/rig_module/proc/module_tick() as num
	if(active)
		return active_power_cost
	else
		return passive_power_cost

// Called by holder rigsuit attackby()
// Checks if an item is usable with this module and handles it if it is
/obj/item/rig_module/proc/accepts_item(obj/item/input_device) as num
	return 0

/atom/movable/stat_rig_module
	var/module_mode = "" as text
	var/obj/item/rig_module/module

/// A stat button is made inside the module it works (keeps_if()); without one it is discarded.
/atom/movable/stat_rig_module/proc/made_in_module() as num
	return istype(loc, /obj/item/rig_module)

/// Binds to the rig module it is made inside.
/atom/movable/stat_rig_module/proc/bind_module() as null
	rel_set(src, nameof(module), loc)

/// Names itself from the module it is made inside; a button with a fixed name keeps it.
/atom/movable/stat_rig_module/proc/name_from_module() as null
	return

/atom/movable/stat_rig_module/proc/AddHref(list/href_list /*: list(text = text) */) as null
	return

/atom/movable/stat_rig_module/proc/CanUse() as num
	return 0

CAPABILITIES(/atom/movable/stat_rig_module)
	ref_one(nameof(module), /obj/item/rig_module)
	keeps_if(PROC_REF(made_in_module))
	setup(PROC_REF(bind_module))
	setup(PROC_REF(name_from_module))
	click_on(PROC_REF(click_input))
	double_click_on(PROC_REF(click_input))

/// The native Click's actor and arguments, handed over by the engine (click_on(), code/engine/lifeforms/input.dm): the stat-panel button runs
/// its module's mode for the clicking mob.
/atom/movable/stat_rig_module/proc/click_input(datum/act/input/A) as num
	var/mob/user = A.actor
	if(CanUse())
		switch(module_mode)
			if("select")
				rel_set(module.holder, nameof(/obj/item/rig::selected_module), module)
			if("engage")
				module.engage(null, FALSE, user)
			if("activate")
				module.activate(FALSE, user)
			if("deactivate")
				module.deactivate(FALSE, user)
			if("toggle")
				if(module.active)
					module.deactivate(FALSE, user)
				else
					module.activate(FALSE, user)
			if("select_charge_type")
				var/charge_index = module.charges.Find(module.charge_selected)
				charge_index = charge_index == module.charges.len ? 1 : charge_index + 1
				module.charge_selected = module.charges[charge_index]
	return TRUE

/atom/movable/stat_rig_module/activate/name_from_module()
	name = module.activate_string
	if(module.active_power_cost)
		name += " ([module.active_power_cost*10]A)"

/atom/movable/stat_rig_module/activate/CanUse()
	return module.toggleable && !module.active

/atom/movable/stat_rig_module/deactivate/name_from_module()
	name = module.deactivate_string
	// Show cost despite being 0, if it means changing from an active cost.
	if(module.active_power_cost || module.passive_power_cost)
		name += " ([module.passive_power_cost*10]P)"


/atom/movable/stat_rig_module/deactivate/CanUse()
	return module.toggleable && module.active

/atom/movable/stat_rig_module/engage/name_from_module()
	name = module.engage_string
	if(module.use_power_cost)
		name += " ([module.use_power_cost*10]E)"

/atom/movable/stat_rig_module/engage/CanUse()
	return module.usable

/atom/movable/stat_rig_module/select
	name = "Select"
	module_mode = "select"

/atom/movable/stat_rig_module/select/CanUse()
	if(module.selectable)
		name = module.holder.selected_module == module ? "Selected" : "Select"
		return 1
	return 0

/atom/movable/stat_rig_module/charge
	name = "Change Charge"
	module_mode = "select_charge_type"

/atom/movable/stat_rig_module/charge/AddHref(list/href_list /*: list(text = text) */)
	var/charge_index = module.charges.Find(module.charge_selected)
	if(!charge_index)
		charge_index = 0
	else
		charge_index = charge_index == module.charges.len ? 1 : charge_index+1

	href_list["charge_type"] = module.charges[charge_index]

/atom/movable/stat_rig_module/charge/CanUse()
	if(module.charges && module.charges.len)
		var/datum/rig_charge/charge = module.charges[module.charge_selected]
		name = "[charge.display_name] ([charge.charges]C) - Change"
		return 1
	return 0

/// The suit overlay follows the module's state, a tick after it changes (the chestpiece draws it).
/obj/item/rig_module/proc/refresh_suit_overlay() as null
	if(active)
		set_suit_overlay(suit_overlay_active)
	else
		set_suit_overlay(suit_overlay_inactive)

/atom/movable/stat_rig_module/activate
	module_mode = "activate"

/atom/movable/stat_rig_module/deactivate
	module_mode = "deactivate"

/atom/movable/stat_rig_module/engage
	module_mode = "engage"


/// The controller pays through the rig's existing transaction. Silicon controllers
/// bypass wearer/solidity checks; this is independent of wireless availability.
/mob/proc/use_rig_module_power(obj/item/rig/suit, obj/item/rig_module/module, cost as num) as num
	return suit.check_power_cost(src, cost, FALSE, module, FALSE)

/mob/living/silicon/use_rig_module_power(obj/item/rig/suit, obj/item/rig_module/module, cost as num)
	return suit.check_power_cost(src, cost, FALSE, module, TRUE)
