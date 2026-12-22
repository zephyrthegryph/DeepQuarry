//These procs handle putting s tuff in your hand. It's probably best to use these rather than setting stuff manually
//as they handle all relevant stuff like adding it to the player's screen and such

//Returns the thing in our active hand (whatever is in our active module-slot, in this case)
/mob/living/silicon/robot/get_active_hand(atom/A)
	if(module_active == A) //If we are interacting with the item itself (I.E swapping multibelt items)
		return module_active
	else if(isrobotmultibelt(module_active)) //If we are hitting something with a multibelt
		var/obj/item/robotic_multibelt/belt = module_active
		if(belt.selected_item)
			return belt.selected_item
	return module_active

/*-------TODOOOOOOOOOO--------*/

//Verbs used by hotkeys.
/mob/living/silicon/robot/verb/cmd_unequip_module() as null
	set name = "unequip-module"
	set hidden = 1
	uneq_active()

// --- Module slots ------------------------------------------------------------------------
// The three module slots are ledger slots on the robot, SLOT_ID_MODULE(1..3)
// (the machine body plan declares them, code/modules/body/slots.dm). An inactive module lives in the
// module holder (src.module); activating one is a ledger move into a free slot,
// deactivating it a move back out.

/mob/living/silicon/robot/proc/get_module_slot(slot as num) as /obj/item
	if(!isnum(slot) || slot < 1 || slot > 3)
		return null
	return get_equipped_item(SLOT_ID_MODULE(slot))

/// The module slot number (1-3) `I` is active in, or 0.
/mob/living/silicon/robot/proc/module_slot_of(obj/item/I) as num
	for(var/slot in 1 to 3)
		if(I && get_module_slot(slot) == I)
			return slot
	return 0

/mob/living/silicon/robot/proc/get_module_slot_screen(slot as num) as /atom/movable/screen
	switch(slot)
		if(1)
			return inv1
		if(2)
			return inv2
		if(3)
			return inv3
	return null

/mob/living/silicon/robot/proc/get_module_slot_screen_loc(slot as num) as text
	switch(slot)
		if(1)
			return ui_inv1
		if(2)
			return ui_inv2
		if(3)
			return ui_inv3
	return null

/// Return the item in `slot` to the module. No appearance or HUD refresh.
/mob/living/silicon/robot/proc/clear_module_slot(slot as num) as /obj/item
	var/obj/item/I = get_module_slot(slot)
	if(!I)
		return null
	if(isrobotmultibelt(I))
		var/obj/item/robotic_multibelt/toolbelt = I
		toolbelt.original_state()
	if(client)
		client_screen_remove(client, I)
	for(var/datum/action/A as anything in I.actions)
		A.Remove(src)
	// Back into the module holder so it can be used again later. The slot
	// signal clears module_active and the sight mode (inventory_slot_changed).
	if(!slot_remove(I, module, src))
		I.forceMove(module)
	return I

/mob/living/silicon/robot/proc/uneq_specific(obj/item/I) as null
	if(!istype(I))
		return
	var/slot = get_slot_from_module(I)
	if(!slot)
		return
	clear_module_slot(slot)
	after_equip()
	if(shown_robot_modules)
		hud_used.update_robot_modules_display()

/mob/living/silicon/robot/proc/uneq_active() as null
	if(isnull(module_active))
		return
	uneq_specific(module_active)

/// Drop every module. Called on events (stat change, weapon lock, EMP),
/// never per tick; does nothing (and redraws nothing) when already empty.
/mob/living/silicon/robot/proc/uneq_all() as null
	set_module_active(null)
	var/removed_any_module = FALSE
	for(var/slot in 1 to 3)
		if(clear_module_slot(slot))
			removed_any_module = TRUE
	if(!removed_any_module)
		return
	after_equip()

	// Refresh inventory if needed
	if(hud_used && shown_robot_modules)
		hud_used.update_robot_modules_display()

// Just used for pretty display in TGUI
/mob/living/silicon/robot/proc/get_slot_from_module(obj/item/I) as num
	return module_slot_of(I)

/mob/living/silicon/robot/proc/activated(obj/item/O) as num
	var/belt_check = using_multibelt(O)
	if(belt_check)
		return belt_check
	return module_slot_of(O) ? 1 : 0

/mob/living/silicon/robot/proc/using_multibelt(obj/item/O) as num
	for(var/obj/item/robotic_multibelt/materials/material_belt in contents)
		if(material_belt.selected_item == O)
			return TRUE
	for(var/obj/item/gripper/gripper in contents)
		if(gripper.current_pocket == O || (is_in_holder(O, gripper.current_pocket)))
			return TRUE
	return FALSE

/mob/living/silicon/robot/proc/get_active_modules() as /list /*returns: list(/obj/item|null)*/
	return list(get_module_slot(1), get_module_slot(2), get_module_slot(3))

// This one takes an object's type instead of an instance, as above.
/mob/living/silicon/robot/proc/has_active_type(type_to_compare /*: path */, explicit = FALSE as num) as num
	var/list/active_modules /*: list(/obj/item|null) */ = get_active_modules()
	if(is_type_in_modules(type_to_compare, active_modules, explicit))
		return TRUE
	return FALSE

/// Searches through a provided list to see if we have a module that is in that list.
/mob/living/silicon/robot/proc/has_active_type_list(list/type_to_compare, explicit = FALSE as num) as num
	var/list/active_modules /*: list(/obj/item|null) */ = get_active_modules()
	if(islist(type_to_compare))
		for(var/object_to_compare in type_to_compare)
			if(is_type_in_modules(object_to_compare, active_modules, explicit))
				return TRUE
	return FALSE

// Checks if the activated module is of the given type
/mob/living/silicon/robot/proc/activated_module_type_list(list/type_to_compare, explicit = FALSE as num) as num
	if(!islist(type_to_compare))
		return FALSE
	for(var/type in type_to_compare)
		if(istype(module_active, type))
			return TRUE
	return FALSE

/mob/living/silicon/robot/proc/is_type_in_modules(type /*: path */, list/modules /*: list(/atom) */, explicit = FALSE as num) as num
	for(var/atom/module in modules)
		if(explicit && isatom(module))
			if(module.type == type)
				return TRUE
		else if(istype(module, type))
			return TRUE
	return FALSE

//Helper procs for cyborg modules on the UI.
//These are hackish but they help clean up code elsewhere.

//module_selected(module) - Checks whether the module slot specified by "module" is currently selected.
/mob/living/silicon/robot/proc/module_selected(module as num) as num //Module is 1-3
	return module == get_selected_module()

//module_active(module) - Checks whether there is a module active in the slot specified by "module".
/mob/living/silicon/robot/proc/module_active(module as num) as num //Module is 1-3
	return get_module_slot(module) ? 1 : 0

//get_selected_module() - Returns the slot number of the currently selected module.  Returns 0 if no modules are selected.
/mob/living/silicon/robot/proc/get_selected_module() as num
	return module_active ? module_slot_of(module_active) : 0

//select_module(module) - Selects the module slot specified by "module"
/mob/living/silicon/robot/proc/select_module(module as num) as null //Module is 1-3
	if(module < 1 || module > 3)
		return
	var/obj/item/I = get_module_slot(module)
	if(!I || module_active == I)
		return
	for(var/slot in 1 to 3)
		var/atom/movable/screen/slot_screen = get_module_slot_screen(slot)
		if(slot_screen)
			slot_screen.set_icon_state(slot == module ? "inv[slot] +a" : "inv[slot]")
	set_module_active(I)

//deselect_module(module) - Deselects the module slot specified by "module"
/mob/living/silicon/robot/proc/deselect_module(module as num) as null //Module is 1-3
	if(module < 1 || module > 3)
		return
	var/obj/item/I = get_module_slot(module)
	if(!I || module_active != I)
		return
	var/atom/movable/screen/slot_screen = get_module_slot_screen(module)
	if(slot_screen)
		slot_screen.set_icon_state("inv[module]")
	set_module_active(null)

//toggle_module(module) - Toggles the selection of the module slot specified by "module".
/mob/living/silicon/robot/proc/toggle_module(module as num) as null //Module is 1-3
	if(module < 1 || module > 3) return

	if(module_selected(module))
		deselect_module(module)
	else
		if(module_active(module))
			select_module(module)
		else
			deselect_module(get_selected_module()) //If we can't do select anything, at least deselect the current module.
	return

//cycle_modules() - Cycles through the list of selected modules.
/mob/living/silicon/robot/proc/cycle_modules() as null
	var/slot_start = get_selected_module()
	if(slot_start) deselect_module(slot_start) //Only deselect if we have a selected slot.

	var/slot_num
	if(slot_start == 0)
		slot_num = 1
	else
		slot_num = slot_start + 1
		if(slot_num > 3)
			return
	// Attempt to rotate through the slots until we're past slot 3, or find the next usable slot. Allows skipping empty slots, while still having an empty slot at end of rotation.
	while(slot_num <= 3)
		if(module_active(slot_num))
			select_module(slot_num)
			return
		slot_num++

	return

/mob/living/silicon/robot/proc/activate_module(obj/item/O) as null
	if(!(locate_in_list(src.module.modules, O)) && !(locate_in_list(src.module.emag, O)))
		return
	if(after_pending(src, "weapon_lock"))
		to_chat(src, span_danger("Error: Modules locked."), type = MESSAGE_TYPE_WARNING)
		return
	if(activated(O))
		to_chat(src, span_notice("Already activated"))
		return
	for(var/slot in 1 to 3)
		if(get_module_slot(slot))
			continue
		if(!move_into(src, SLOT_ID_MODULE(slot), O, src))
			return
		O.hud_layerise()
		var/atom/movable/screen/slot_screen = get_module_slot_screen(slot)
		O.screen_loc = slot_screen?.screen_loc
		if(istype(O, /obj/item/borg/sight))
			var/obj/item/borg/sight/S = O
			set_sight_mode(sight_mode | S.sight_mode)
		after_equip(O)
		on_equipment_changed()
		return
	to_chat(src, span_notice("You need to disable a module first!"))

/// From /mob/living/silicon/robot/proc/after_equip(): (obj/item/equipped_or_null)
ACTION(robot_equipment_changed, obj/item/item, FIXED, notice = /datum/notice/robot_equipment_changed)

/// Equipment changed: power demand is recomputed and modules/components react
/// through /datum/notice/robot_equipment_changed (the belly component handles its ore
/// bag and pounce there).
/mob/living/silicon/robot/proc/after_equip(obj/item/O) as null
	if(istype(O, /obj/item/gps))
		var/obj/item/gps/tracker = O
		if(tracker.tracking)
			tracker.set_tracking(FALSE)
			tracker.toggle_tracking()
	recompute_power_demand()
	update_items()
	PUBLISH(src, robot_equipment_changed, item = O)
	if(O)
		for(var/datum/action/A as anything in O.actions)
			A.Grant(src)

/mob/living/silicon/robot/put_in_hands(obj/item/W) // No hands.
	W.forceMove(get_turf(src))
	return 1

/mob/living/silicon/robot/is_holding_item_of_type(typepath /*: path */)
	for(var/obj/item/I as anything in get_all_held_items())
		if(istype(I, typepath))
			return I
	return FALSE

// Returns a list of all held items in a borg's 'hands'.
/mob/living/silicon/robot/get_all_held_items()
	. = list()
	for(var/slot in 1 to 3)
		var/obj/item/I = get_module_slot(slot)
		if(I)
			. += I

/// A module left its slot, by whatever means: it is no longer active or seen.
/mob/living/silicon/robot/inventory_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	..()
	var/slot = 0
	for(var/i in 1 to 3)
		if(slot_id == SLOT_ID_MODULE(i))
			slot = i
	if(!slot)
		return
	module_slots_changed(inserted ? null : thing)
	if(inserted)
		return
	if(module_active == thing)
		set_module_active(null)
	if(istype(thing, /obj/item/borg/sight))
		var/obj/item/borg/sight/S = thing
		set_sight_mode(sight_mode & ~S.sight_mode)
	var/atom/movable/screen/slot_screen = get_module_slot_screen(slot)
	if(slot_screen)
		slot_screen.set_icon_state("inv[slot]")
