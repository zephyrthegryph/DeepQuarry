// Hardware slot management — data-driven via get_slot_var() virtual dispatch.
//
// To add a new hardware type without editing this file:
//   1. Declare the typed var on /obj/item/modular_computer (variables.dm).
//   2. Override get_slot_var() on the new /obj/item/computer_hardware subtype
//      to return that var's name as a string.
//   3. Override is_critical_slot() on the new type to return TRUE if hot-removing
//      it while the computer is running should trigger a shutdown.
//
// No branches in this file ever need changing for new hardware types.

// Installs hardware into the appropriate named slot, determined by the hardware's
// get_slot_var() proc. Rejects installation when the slot is already occupied.
/obj/item/modular_computer/proc/try_install_component(mob/living/user, obj/item/computer_hardware/H, found = 0 as num) as null
	var/slot = H.get_slot_var()
	if(!slot)
		return // Hardware type has no registered slot; cannot be installed.

	var/existing = get_var_by_name(slot)
	if(existing)
		to_chat(user, "This computer's [H.name] slot is already occupied by \the [existing].")
		return

	found = 1

	if(found)
		if(!move_into(src, slot, H, user))
			return
		to_chat(user, "You install \the [H] into \the [src]")
		rel_set(H, nameof(H.holder2), src)

// Installs hardware during preset construction (no user interaction).
// Used by install_default_hardware() overrides and the laptop vendor.
// Sets holder2 without dropping from inventory or moving the item; callers
// must ensure the hardware is already inside src (e.g. new/path(src)).
/obj/item/modular_computer/proc/install_hardware(obj/item/computer_hardware/H) as null
	if(!H)
		return
	var/slot = H.get_slot_var()
	if(!slot)
		return
	rel_set(src, slot, H)
	rel_set(H, nameof(/obj/item/computer_hardware/::holder2), src)

// Uninstalls a component. Found and Critical vars may be passed by parent types
// when they carry additional hardware slots beyond the base set.
/obj/item/modular_computer/proc/uninstall_component(mob/living/user, obj/item/computer_hardware/H, found = 0 as num, critical = 0 as num) as null
	var/slot = H.get_slot_var()
	if(slot && (get_var_by_name(slot) == H))
		rel_take(src, slot) // moved out below
		found = 1
		// Processor and hard drive removal shuts down the computer.
		// is_critical_slot() lets new hardware types declare themselves critical
		// without requiring a branch here.
		if(H.is_critical_slot())
			critical = 1

	if(found)
		if(user)
			to_chat(user, "You remove \the [H] from \the [src].")
		H.forceMove(get_turf(src))
		rel_clear(H, nameof(/obj/item/computer_hardware/::holder2))
	if(critical && enabled)
		if(user)
			to_chat(user, span_danger("\The [src]'s screen freezes for few seconds and then displays an \"HARDWARE ERROR: Critical component disconnected. Please verify component connection and reboot the device. If the problem persists contact technical support for assistance.\" warning."), type = MESSAGE_TYPE_WARNING)
		shutdown_computer()


// Checks all installed hardware pieces for a name match and returns the first hit.
/obj/item/modular_computer/proc/find_hardware_by_name(name as text) as /obj/item/computer_hardware
	for(var/obj/item/computer_hardware/H in get_all_components())
		if(H.name == name)
			return H
	return null

// Returns a list of all currently installed hardware components.
// This is the single authoritative enumeration used for iteration throughout
// core.dm, damage.dm, power.dm and interaction.dm.
/obj/item/modular_computer/proc/get_all_components() as /list /*returns: list(/obj/item/computer_hardware)*/
	var/list/all_components /*: list(/obj/item/computer_hardware) */ = list()
	// Iterate every item currently inside src; only typed computer_hardware counts.
	// This naturally picks up any hardware slot, including future additions,
	// without requiring an explicit list here.
	for(var/obj/item/computer_hardware/H in contents_of(src))
		all_components.Add(H)
	return all_components
