//AEIOU
//
// THIS FILE CONTAINS THE MECH ACTIONS: the abilities the pilot has in the Abilities tab while inside the mech.
//
//
// I better get some free food for this..

//
/// Adding the abilities to the pilot.
/// If you want it to be only for a special mech, you have to go and make an override like in the durand mech.
//

/// The exosuit's button ops (menu(button =) on /obj/mecha) are its pilot's abilities while they sit in the pilot seat (op_ability.dm), in the
/// Vehicle section beside the innate mech actions below.
/mob/living/op_ability_sources(obj/item/leaving = null)
	. = ..()
	var/atom/container_atom = loc
	if(istype(container_atom, /obj/mecha))
		var/obj/mecha/suit = container_atom
		if(suit.slot_item(MECHA_SLOT_PILOT) == src)
			.[suit] = ABILITY_CATEGORY_VEHICLE

/// The pilot seat filled or emptied: the pilot gains or loses the exosuit's button ops as abilities.
/obj/mecha/on_slot_changed(slot_id as text, atom/movable/thing, inserted as num)
	. = ..()
	if(slot_id == MECHA_SLOT_PILOT && ismob(thing))
		var/mob/pilot = thing
		pilot.op_abilities_source_changed(src, leaving = !inserted)

/obj/mecha/proc/GrantActions(mob/living/user, human_occupant = 0 as num) as null
	cycle_action.Grant(user, src)

/obj/mecha/proc/RemoveActions(mob/living/user, human_occupant = 0 as num) as null
	revoke_action(cycle_action, user)

/// Revokes one of our action buttons from `user` (a local, so an action's Remove() is not
/// mistaken for a list write).
/obj/mecha/proc/revoke_action(datum/action/innate/mecha/action, mob/living/user) as null
	action?.Remove(user, src)

//
////BUTTONS STUFF
//

/datum/action/innate/mecha
	check_flags = AB_CHECK_RESTRAINED | AB_CHECK_STUNNED | AB_CHECK_CONSCIOUS
	button_icon = 'icons/effects/actions_mecha.dmi'
	ability_category = ABILITY_CATEGORY_ITEMS
	var/obj/mecha/chassis

CAPABILITIES(/datum/action/innate/mecha)
	ref_one(nameof(chassis))

/datum/action/innate/mecha/Grant(mob/living/L, obj/mecha/M)
	if(M)
		rel_set(src, nameof(chassis), M)
	..()

/datum/action/innate/mecha/mech_cycle_equip	//I'll be honest, i don't understand this part, buuuuuut it works!
	name = "Cycle Equipment"
	button_icon_state = "mech_cycle_equip_off"

/datum/action/innate/mecha/mech_cycle_equip/Activate()

	var/list/available_equipment /*: list(/obj/item/mecha_parts/mecha_equipment) */ = list()
	available_equipment = chassis.equipment

	if(chassis.weapons_only_cycle)
		available_equipment = chassis.weapon_equipment || list()

	if(available_equipment.len == 0)
		chassis.occupant_message("No equipment available.")
		return
	if(!chassis.selected)
		rel_set(chassis, nameof(chassis.selected), available_equipment[1])
		chassis.occupant_message("You select [chassis.selected]")
		SStgui.update_uis(chassis)
		button_icon_state = "mech_cycle_equip_on"
		ability_changed()
		return
	var/number = 0
	for(var/A in available_equipment)
		number++
		if(A == chassis.selected)
			if(available_equipment.len == number)
				rel_clear(chassis, nameof(chassis.selected))
				chassis.occupant_message("You switch to no equipment")
				button_icon_state = "mech_cycle_equip_off"
			else
				rel_set(chassis, nameof(chassis.selected), available_equipment[number+1])
				chassis.occupant_message("You switch to [chassis.selected]")
				button_icon_state = "mech_cycle_equip_on"
			SStgui.update_uis(chassis)
			ability_changed()
			return

/////
/////
/////		ACTUAL MECANICS FOR THE ACTIONS
/////		OVERLOAD, DEFENCE, SMOKE
/////
/////

/// Old verb "Toggle defence mode".
/obj/mecha/proc/mecha_verb_toggle_defence_mode(mob/user, obj/item/held) as null
	defence_mode(user)

// Capability requirements (old moved_inside() removing the verbs a mech can't use).
/obj/mecha/proc/pred_mecha_can_defence_mode(mob/actor, atom/target, obj/item/held) as num
	return defence_mode_possible
/obj/mecha/proc/pred_mecha_can_overload(mob/actor, atom/target, obj/item/held) as num
	return overload_possible
/obj/mecha/proc/pred_mecha_can_smoke(mob/actor, atom/target, obj/item/held) as num
	return smoke_possible
/obj/mecha/proc/pred_mecha_can_zoom(mob/actor, atom/target, obj/item/held) as num
	return zoom_possible
/obj/mecha/proc/pred_mecha_can_thrusters(mob/actor, atom/target, obj/item/held) as num
	return thrusters_possible
/obj/mecha/proc/pred_mecha_can_switch_damtype(mob/actor, atom/target, obj/item/held) as num
	return switch_dmg_type_possible
/obj/mecha/proc/pred_mecha_can_phasing(mob/actor, atom/target, obj/item/held) as num
	return phasing_possible
/obj/mecha/proc/pred_mecha_can_cloak(mob/actor, atom/target, obj/item/held) as num
	return cloak_possible

/obj/mecha/proc/defence_mode(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	play_sfx(src, SFX_MECHA_DURANDDEFENCEMODE)
	set_defence_mode(!defence_mode)
	// The body plan adds the defence-mode deflection bonus (mech_body_plan().deflect_chance()).
	if(defence_mode)
		src.occupant_message(span_blue("You enable [src] defence mode."))
	else
		src.occupant_message(span_red("You disable [src] defence mode."))
	src.log_message("Toggled defence mode.", LOG_GAME)
	return

/// Old verb "Toggle leg actuators overload".
/obj/mecha/proc/mecha_verb_toggle_overload(mob/user, obj/item/held) as null
	overload(user)

/obj/mecha/proc/overload(mob/user) as null
	if(user.stat == 1)//No manipulating things while unconcious.
		return
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	if(get_integrity() < max_integrity - max_integrity/3)//Same formula as in movement, just beforehand.
		src.occupant_message(span_red("Leg actuators damage critical, unable to engage overload."))
		set_overload(0)	//Just to be sure
		return
	if(overload)
		set_overload(0)
		step_energy_drain = initial(step_energy_drain)
		src.occupant_message(span_blue("You disable leg actuators overload."))
	else
		set_overload(1)
		step_energy_drain = step_energy_drain*overload_coeff
		src.occupant_message(span_red("You enable leg actuators overload."))
	src.log_message("Toggled leg actuators overload.", LOG_GAME)
	play_sfx(src, SFX_MECHA_MECHANICAL_TOGGLE)
	return

/// Old verb "Activate Smoke".
/obj/mecha/proc/mecha_verb_toggle_smoke(mob/user, obj/item/held) as null
	smoke(user)

/obj/mecha/proc/smoke(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return

	if(smoke_reserve < 1)
		src.occupant_message(span_red("You don't have any smoke left in stock!"))
		return

	if(COOLDOWN_FINISHED(src, smoke_cooldown_end))
		set_smoke_reserve(smoke_reserve - 1)	//Remove ammo
		src.occupant_message(span_red("Smoke fired. [smoke_reserve] usages left."))

		var/datum/effect/effect/system/smoke_spread/smoke = new /datum/effect/effect/system/smoke_spread()
		smoke.attach(src)
		smoke.set_up(10, 0, user.loc)
		smoke.start()
		play_sfx(src, SFX_EFFECTS_SMOKE)

		COOLDOWN_START(src, smoke_cooldown_end, smoke_cooldown)
	return

/// Old verb "Zoom".
/obj/mecha/proc/mecha_verb_toggle_zoom(mob/user, obj/item/held) as null
	zoom(user)

/obj/mecha/proc/zoom(mob/user) as null//This could use improvements but maybe later.
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	var/mob/living/_tmp_occ_11 = src?.slot_item(MECHA_SLOT_PILOT)
	if(_tmp_occ_11.client)
		src.zoom = !src.zoom
		src.log_message("Toggled zoom mode.", LOG_GAME)
		if(src.zoom)
			src.occupant_message(span_blue("Zoom mode enabled."))
		else
			src.occupant_message(span_red("Zoom mode disabled."))
		if(zoom)
			var/mob/living/_tmp_occ_12 = src?.slot_item(MECHA_SLOT_PILOT)
			_tmp_occ_12.set_viewsize(12)
			src?.slot_item(MECHA_SLOT_PILOT) << sound('sound/mecha/imag_enh.ogg',volume=50)
		else
			var/mob/living/_tmp_occ_13 = src?.slot_item(MECHA_SLOT_PILOT)
			_tmp_occ_13.set_viewsize() // Reset to default
	return

/// Old verb "Toggle thrusters".
/obj/mecha/proc/mecha_verb_toggle_thrusters(mob/user, obj/item/held) as null
	thrusters(user)

/obj/mecha/proc/thrusters(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	if(src?.slot_item(MECHA_SLOT_PILOT))
		if(get_charge() > 0)
			set_thrusters(!thrusters)
			src.log_message("Toggled thrusters.", LOG_GAME)
			if(src.thrusters)
				src.occupant_message(span_blue("Thrusters enabled."))
			else
				src.occupant_message(span_red("Thrusters disabled."))
	return

/// Old verb "Change melee damage type".
/obj/mecha/proc/mecha_verb_switch_damtype(mob/user, obj/item/held) as null
	query_damtype(user)

/obj/mecha/proc/query_damtype(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	open_request(src, /datum/prompt/choice, PROC_REF(melee_damtype_chosen), answerer = user, title = "Damage Type", question = "Melee Damage Type", choices = list("Brute","Fire","Toxic"), buttons = TRUE, ask_flags = ASK_INSIDE, timeout = 0)

/obj/mecha/proc/melee_damtype_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/new_damtype = A.answer.value
	switch(new_damtype)
		if("Brute")
			melee_injury_kind = INJURY_BLUNT
			occupant_message("Your exosuit's hands form into fists.")
		if("Fire")
			melee_injury_kind = INJURY_BURN
			occupant_message("A torch tip extends from your exosuit's hand, glowing red.")
		if("Toxic")
			melee_injury_kind = INJURY_TOXIN
			occupant_message("A bone-chillingly thick plasteel needle protracts from the exosuit's palm.")
	occupant_message("Melee damage type switched to [new_damtype]")
	return

/// Old verb "Toggle phasing".
/obj/mecha/proc/mecha_verb_toggle_phasing(mob/user, obj/item/held) as null
	phasing(user)

/obj/mecha/proc/phasing(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	set_phasing(!phasing)
	if(phasing)
		src.occupant_message(span_blue("Enabled phasing."))
	else
		src.occupant_message(span_red("Disabled phasing."))
	return

/// Old verb "Toggle cloaking".
/obj/mecha/proc/mecha_verb_toggle_cloak(mob/user, obj/item/held) as null
	toggle_cloaking(user)

/obj/mecha/proc/toggle_cloaking(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return

	if(get_cloaked(src))
		uncloak()
	else
		cloak()

	if(get_cloaked(src))
		src.occupant_message(span_blue("Enabled cloaking."))
	else
		src.occupant_message(span_red("Disabled cloaking."))
	return

/// Old verb "Toggle weapons only cycling".
/obj/mecha/proc/mecha_verb_toggle_weapons_only_cycle(mob/user, obj/item/held) as null
	set_weapons_only_cycle(user)

/obj/mecha/proc/set_weapons_only_cycle(mob/user) as null
	if(user!=src?.slot_item(MECHA_SLOT_PILOT))
		return
	weapons_only_cycle = !weapons_only_cycle
	tracked_changed(src, nameof(weapons_only_cycle))
	if(weapons_only_cycle)
		src.occupant_message(span_blue("Enabled weapons only cycling."))
	else
		src.occupant_message(span_red("Disabled weapons only cycling."))
	return

// ---- What each toggle shows in the Abilities tab: whether the mech has it on ----

/datum/action/innate/mecha/mech_cycle_equip/ability_toggled()
	return chassis.selected ? TRUE : FALSE
