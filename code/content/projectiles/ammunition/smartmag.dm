///////// Smart Mags /////////

/obj/item/ammo_magazine/smart
	name = "smart magazine"
	icon_state = "smartmag-empty"
	desc = "A Hephaestus Industries brand Smart Magazine. It uses advanced matter manipulation technology to create bullets from energy. Simply present your loaded gun or magazine to the Smart Magazine."
	multiple_sprites = 1
	max_ammo = 5
	mag_type = MAGAZINE

	caliber = null 	 //Set later
	ammo_type = null //Set later
	initial_ammo = 0 //Ensure no problems with no ammo_type or caliber set

	can_remove_ammo = FALSE	// Interferes with batteries

	var/production_time = 6 SECONDS as num		// Delay in between bullets forming
	COOLDOWN_DECLARE(production_cooldown)		// When the next bullet may form (production_time after the last)
	var/production_cost = null			/* Set when an ammo type is scanned in */ //: num|null
	var/production_modifier = 2 as num			// Multiplier on the ammo_casing's matter cost
	var/production_delay = 75 as num			// If we're in a gun, how long since it last shot do we need to wait before making bullets?
	/// Started by the holding gun's note_shot() for production_delay.
	COOLDOWN_DECLARE(gun_fired_cooldown)

	var/tmp/obj/item/gun/holding_gun	// What gun are we in, if any?

	var/tmp/obj/item/cell/device/attached_cell	// What cell are we using, if any?

	var/emagged = 0 as num		// If you emag the smart mag, you can get the bullets out by clicking it

CAPABILITIES(/obj/item/ammo_magazine/smart)
	ref_one(nameof(attached_cell), /obj/item/cell/device)
	every(2 SECONDS, then(PROC_REF(smart_step)))
	emag(then(PROC_REF(on_emag)), powered = FALSE)
	op("smart_item", item(/obj/item), priority(OP_PRIORITY_NORMAL + 1), then(PROC_REF(smart_interaction_item)))
	op("smart_cell_in", item(/obj/item/cell/device), priority(OP_PRIORITY_NORMAL + 2), label("Install the cell"),
		needs(req(PROC_REF(no_cell_yet))), starts(PROC_REF(realize_rounds)), begins(MSG(smartmag/inserting)), wait(2.5 SECONDS), then(PROC_REF(cell_installed)))
	// You can remove the power cell from the magazine by hand, but it's way slower than using a screwdriver
	op("smart_cell_out", hand(), ungated(), priority(OP_PRIORITY_NORMAL + 1), label("Remove the cell"), when(req(PROC_REF(cell_removable))),
		starts(PROC_REF(realize_rounds)), begins(PROC_REF(struggle_text)), wait(4 SECONDS), then(PROC_REF(cell_removed)))
	op("clear_data", menu(button = "Clear Ammo Data"), label("Clear Ammo Data"), needs(carried(), req_empty(nameof(stored_ammo), because = MSG(smartmag/not_empty))), then(PROC_REF(smartmag_verb_clear_data)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), label("Remove the cell"), needs(req(PROC_REF(cell_refusal), silent = TRUE)), begins(PROC_REF(cell_removal_begins)), wait(1 SECOND), then(PROC_REF(screwdriver_act_tool_done)))
	ref_one(nameof(holding_gun))

MSG_DEF_SELF(smartmag/not_empty, "you can't reset it unless it's empty")
MSG_DEF_SELF(smartmag/inserting, "You begin inserting %I% into %T%.")

/// Requirement: no cell is attached yet (what is attached is fixed while the click is decided).
/obj/item/ammo_magazine/smart/proc/no_cell_yet(datum/act/op/A) as text
	var/obj/item/cell/cell = read_once(attached_cell())
	return cell ? span_notice("\The [src] already has a [cell.name] attached.") : null

/// The cell comes out by hand only from the magazine held in the other hand.
/obj/item/ammo_magazine/smart/proc/cell_removable(datum/act/op/A) /*returns: path*/
	return (read_once(A.actor.get_inactive_hand()) == src && !!read_once(attached_cell())) ? null : /datum/msg/req_failed

/obj/item/ammo_magazine/smart/proc/realize_rounds(datum/act/op/A) as num
	return OP_OK

/obj/item/ammo_magazine/smart/proc/struggle_text(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You struggle to remove [attached_cell()] from %T%.")

/obj/item/ammo_magazine/smart/proc/smart_step(datum/act/timer/A) as null
	if(!holding_gun())	// Yes, this is awful, sorry. Don't know a better way to figure out if we've been moved into or out of a gun.
		if(istype(src.loc, /obj/item/gun))
			rel_set(src, nameof(holding_gun), src.loc)

	if(caliber && ammo_type && attached_cell())
		if(length(stored_ammo) == max_ammo)
			COOLDOWN_START(src, production_cooldown, production_time)	// Otherwise the max_ammo var is basically always off by 1
			return
		if(holding_gun() && !COOLDOWN_FINISHED(src, gun_fired_cooldown))	// Same as recharging energy weapons.
			return
		if(COOLDOWN_FINISHED(src, production_cooldown))
			COOLDOWN_START(src, production_cooldown, production_time)
			produce()

/obj/item/ammo_magazine/smart/examine(mob/user)
	. = ..()

	if(attached_cell())
		. += span_notice("\The [src] is loaded with a [attached_cell().name]. It is [round(attached_cell().percent())]% charged.")
	else
		. += span_warning("\The [src] does not appear to have a power source installed.")

/obj/item/ammo_magazine/smart/draw(datum/look/look)
	..()
	look.state(attached_cell() ? "smartmag-filled" : "smartmag-empty")

// Emagging lets you remove bullets from your bullet-making magazine

/obj/item/ammo_magazine/smart/proc/on_emag(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_notice("You overload \the [src]'s security measures causing widespread destabilisation. It is likely you could empty \the [src] now."))
	emagged = TRUE
	can_remove_ammo = TRUE
	return OP_OK

/// Old attackby. A decline goes on to the magazine's, as its ..() did.
/obj/item/ammo_magazine/smart/proc/smart_interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(istype(I, /obj/item/ammo_magazine) || istype(I, /obj/item/ammo_casing))
		scan_ammo(I, user)

	return OP_DECLINE

/obj/item/ammo_magazine/smart/proc/has_cell(datum/act/op/A) as num
	return !!read_once(attached_cell())

/obj/item/ammo_magazine/smart/proc/cell_refusal(datum/act/op/A) as text
	return has_cell(A) ? null : "it has no cell"

/obj/item/ammo_magazine/smart/proc/cell_removal_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You begin removing \the [attached_cell()] from \the [src].")

/obj/item/ammo_magazine/smart/proc/screwdriver_act_tool_done(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/cell/device/removed_cell = attached_cell()
	if(!removed_cell)
		return OP_OK
	removed_cell.forceMove(get_turf(src))
	rel_clear(src, nameof(attached_cell))
	act_message(user, src, MSG_SELF("You remove %I% from %T%."), MSG_OTHERS("%U% removes a cell from %T%."), item = removed_cell)
	return OP_OK

/obj/item/ammo_magazine/smart/afterattack(atom/target, mob/user, proximity_flag as num, click_parameters as text)
	if(src.loc == user)
		scan_ammo(target, user)
	..()

/obj/item/ammo_magazine/smart/proc/cell_installed(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/cell/device/I = A.held
	if(attached_cell())
		return OP_FAILED
	user.drop_item()
	I.forceMove(src)
	rel_set(src, nameof(attached_cell), I)
	act_message(user, src, MSG_SELF("You install %I% into %T%."), MSG_OTHERS("%U% installs a cell in %T%."), item = I)
	return OP_OK

/obj/item/ammo_magazine/smart/proc/cell_removed(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!attached_cell())
		return OP_FAILED
	user.put_in_hands(attached_cell())
	act_message(user, src, MSG_SELF("You remove \the [attached_cell()] from %T%."), MSG_OTHERS("%U% removes a cell from %T%."))
	rel_clear(src, nameof(attached_cell))
	return OP_OK

// Finds the cell for the magazine, used by rechargers
/obj/item/ammo_magazine/smart/get_cell()
	return attached_cell()

// Removes energy from the attached cell when creating new bullets
/obj/item/ammo_magazine/smart/proc/chargereduction() as num
	return attached_cell() && attached_cell().checked_use(production_cost)

// Sets how much energy is drained to make each bullet
/obj/item/ammo_magazine/smart/proc/set_production_cost(obj/item/ammo_casing/A) as null
	var/list/matters = GLOB.ammo_repository.get_materials_from_object(A)
	var/tempcost
	for(var/key in matters)
		var/value = matters[key]
		tempcost += value * production_modifier
	production_cost = tempcost
	tracked_changed(src, nameof(production_cost))

// Scans a magazine or ammo casing and tells the smart mag to start making those, if it can
/obj/item/ammo_magazine/smart/proc/scan_ammo(atom/target, mob/user) as null

	var/new_caliber = caliber		// Tracks what our new caliber will be
	var/new_ammo_type = ammo_type	// Tracks what our new ammo_type will be

	if(istype(target, /obj/item/ammo_magazine))
		var/obj/item/ammo_magazine/M = target
		if(!new_caliber)
			new_caliber = M.caliber	// If caliber isn't set, set it now

		if(new_caliber && new_caliber != M.caliber)	// If we still don't have a caliber, or if our caliber doesn't match the thing we're scanning, give up
			return
		else
			new_ammo_type = M.ammo_type

	if(istype(target, /obj/item/ammo_casing))
		var/obj/item/ammo_casing/C = target

		if(!new_caliber)
			new_caliber = C.caliber	// If caliber isn't set, set it now

		if(new_caliber && new_caliber != C.caliber)	// If we still don't have a caliber, or if our caliber doesn't match the thing we're scanning, give up
			return
		else
			new_ammo_type = C.type

	var/change = FALSE	// If we've changed caliber or ammo_type, display the built message.
	var/msg = "You scan \the [target] with \the [src], copying \the [target]'s "
	if(new_caliber != caliber)	// This should never happen without the ammo_type switching too
		change = TRUE
		msg += "caliber and "
	if(new_ammo_type != ammo_type)
		change = TRUE
		msg += "ammunition type."

	if(change)
		to_chat(user, span_notice("[msg]"))
		set_caliber(new_caliber)
		ammo_type = new_ammo_type
		set_production_cost(ammo_type)	// Update our cost

	return

// Actually makes the bullets
/obj/item/ammo_magazine/smart/proc/produce() as num
	if(chargereduction())
		var/obj/item/ammo_casing/W = new ammo_type(src)
		rel_add(src, nameof(stored_ammo), W)
		moveElement(stored_ammo, length(stored_ammo), 1) //to the head of the list
		return 1
	return 0

// This verb clears out the smart mag's copied data, but only if it's empty
/// Old Clear Ammo Data verb.
/obj/item/ammo_magazine/smart/proc/smartmag_verb_clear_data(datum/act/op/A) as num
	if(!isliving(src.loc))	// Needs to be in your hands to reset
		return OP_DECLINE

	var/mob/acting_mob = A.actor
	if(!istype(acting_mob, /mob/living/carbon/human))
		return OP_DECLINE
	var/mob/living/carbon/human/H = acting_mob
	if(H.stat)
		return OP_DECLINE


	to_chat(H, span_notice("You clear \the [src]'s data buffers."))

	set_caliber(null)
	ammo_type = null
	production_cost = null

	return OP_OK

/// What gun are we in, if any? (a relation view: null once it is deleted).
/obj/item/ammo_magazine/smart/proc/holding_gun() as /obj/item/gun
	return holding_gun

/// What cell are we using, if any? (a relation view: null once it is deleted).
/obj/item/ammo_magazine/smart/proc/attached_cell() as /obj/item/cell/device
	return attached_cell
