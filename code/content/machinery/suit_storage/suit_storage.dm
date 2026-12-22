//////////////////////////////////////
// SUIT STORAGE UNIT /////////////////
//////////////////////////////////////

/obj/machinery/suit_storage_unit
	name = "Suit Storage Unit"
	desc = "An industrial U-Stor-It Storage unit designed to accomodate all kinds of space suits. Its on-board equipment also allows the user to decontaminate the contents through a UV-ray purging cycle. There's a warning label dangling from the control pad, reading \"STRICTLY NO BIOLOGICALS IN THE CONFINES OF THE UNIT\"."
	icon = 'icons/obj/suit_storage.dmi'
	icon_state = "suitstorage000000100" //order is: [has helmet][has suit][has human][is open][is locked][is UV cycling][is powered][is dirty/broken] [is superUVcycling]
	anchored = TRUE
	density = TRUE
	var/obj/item/clothing/suit/space/SUIT = null
	var/suit_type = null //: path|null
	var/obj/item/clothing/head/helmet/space/HELMET = null
	var/helmet_type = null //: path|null
	var/obj/item/clothing/mask/MASK = null  //All the stuff that's gonna be stored insiiiiiiiiiiiiiiiiiiide, nyoro~n
	var/mask_type = null /* Erro's idea on standarising SSUs whle keeping creation of other SSU types easy: Make a child SSU, name it something then set the TYPE vars to your desired suit output. New() should take it from there by itself. */ //: path|null
	var/isopen = 0 as num
	var/islocked = 0 as num
	var/isUV = 0 as num
	var/ispowered = 1 as num //starts powered
	var/isbroken = 0 as num
	var/issuperUV = 0 as num
	var/panelopen = 0 as num
	var/safetieson = 1 as num
	var/cycletime_left = 0 as num

CAPABILITIES(/obj/machinery/suit_storage_unit)
	owns_one(nameof(HELMET), /obj/item/clothing/head/helmet/space, starts = nameof(helmet_type))
	owns_one(nameof(MASK), /obj/item/clothing/mask, starts = nameof(mask_type))
	owns_one(nameof(SUIT), /obj/item/clothing/suit/space, starts = nameof(suit_type))
	extend(/datum/act/hit/explosion, instead(then(PROC_REF(suit_storage_blast))))
	interface("SuitStorageUnit", state = nameof(GLOB.tgui_notcontained_state))
	ui_shape(helmet = nullable(schema_text()), suit = nullable(schema_text()), mask = nullable(schema_text()), occupied = bool(), broken = bool(), panelopen = bool(), locked = bool(), open = bool(), safeties = bool(), uv_active = bool(), uv_super = int())
	op("door", ui_act("door"), then(PROC_REF(ui_act_door)))
	op("dispense", ui_act("dispense", arg("item", schema_text(4096))), then(PROC_REF(ui_act_dispense)))
	op("uv", ui_act("uv"), then(PROC_REF(ui_act_uv)))
	op("lock", ui_act("lock"), then(PROC_REF(ui_act_lock)))
	op("eject_guy", ui_act("eject_guy"), then(PROC_REF(ui_act_eject_guy)))
	op("toggleUV", ui_act("toggleUV"), then(PROC_REF(ui_act_toggleuv)))
	op("togglesafeties", ui_act("togglesafeties"), then(PROC_REF(ui_act_togglesafeties)))
	extend(TAG_UI, needs(req(PROC_REF(ui_gate), silent = TRUE)))
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_DEFAULT), wait(0), then(PROC_REF(screwdriver_used)))
	op("get_out", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), priority(OP_PRIORITY_DEFAULT - 1), label("Eject Suit Storage Unit"), needs(req_adjacent(), req_capable()), then(PROC_REF(interaction_get_out)))
	op("move_inside", menu(inspect_only = TRUE), priority(OP_PRIORITY_DEFAULT - 1), label("Hide in Suit Storage Unit"), needs(req_adjacent(), req_capable(), req(PROC_REF(storage_conscious), silent = TRUE), req(PROC_REF(can_move_inside))), starts(PROC_REF(storage_entry_started)), wait(1 SECOND), then(PROC_REF(interaction_move_inside)))
	// a person dragging themselves onto the unit hides in it, as "Hide in Suit Storage Unit" does
	op("climb_in", item(/mob/living), gesture(GESTURE_DRAG), priority(OP_PRIORITY_DEFAULT - 1), label("Hide in Suit Storage Unit"), when_proc(PROC_REF(self_dragged)), needs(req_adjacent(), req_capable(), req(PROC_REF(storage_conscious), silent = TRUE), req(PROC_REF(can_move_inside))), starts(PROC_REF(storage_entry_started)), wait(1 SECOND), then(PROC_REF(interaction_move_inside)))
	op("use_item", item(/obj/item), priority(OP_PRIORITY_DEFAULT - 1), label("Load"), needs(req(PROC_REF(storage_grab_powered), silent = TRUE), req(PROC_REF(storage_grab_reason))), starts(PROC_REF(storage_grab_started)), wait(PROC_REF(storage_load_duration)), then(PROC_REF(interaction_use_item)))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_use)))

/// Sealed occupant slot (C8a, containment.md §10). Suit, helmet and mask stay
/// their own typed vars -- only the person hiding inside is a slot.
/datum/relation_definition/slot/occupant/suit_storage
	holder = /obj/machinery/suit_storage_unit
	slot_id = OCCUPANT_SLOT_SUIT_STORAGE
	name = "suit storage unit"

/obj/machinery/suit_storage_unit/proc/appearance_helmet() as num
	return HELMET ? 1 : 0

/obj/machinery/suit_storage_unit/proc/appearance_suit() as num
	return SUIT ? 1 : 0

/obj/machinery/suit_storage_unit/proc/appearance_human() as num
	return src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE) ? 1 : 0

/// The look (the draw sweep: from its template).
/obj/machinery/suit_storage_unit/draw(datum/look/look)
	..()
	look.state("suitstorage[appearance_helmet()][appearance_suit()][appearance_human()][isopen][islocked][isUV][ispowered][isbroken][issuperUV]")

/obj/machinery/suit_storage_unit/power_change()
	. = ..()
	if(!power_lost())
		set_ispowered(1)
	else
		after(src, rand(0 SECONDS, 1.5 SECONDS), PROC_REF(lose_power))

/// A heavy blast may throw the unit's contents out.
/obj/machinery/suit_storage_unit/proc/suit_storage_blast(datum/act/hit/explosion/A) as text
	var/datum/damage_packet/packet = A.packet
	if(packet.severity <= 2 && prob(50))
		dump_everything()
	return HOOK_DECLINE

/obj/machinery/suit_storage_unit/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(power_lost())
		return TRUE
	if(!user.IsAdvancedToolUser())
		return TRUE
	tgui_interact(user)
	return TRUE

/obj/machinery/suit_storage_unit/ui_data(datum/act/eval/A)
	var/mob/living/carbon/human/OCCUPANT = slot_item_real(OCCUPANT_SLOT_SUIT_STORAGE)
	var/list/data /*: list(text = null|num|text) */ = list()


	if(HELMET)
		data["helmet"] = HELMET.name
	else
		data["helmet"] = null
	if(SUIT)
		data["suit"] = SUIT.name
	else
		data["suit"] = null
	if(MASK)
		data["mask"] = MASK.name
	else
		data["mask"] = null
	if(OCCUPANT)
		data["occupied"] = TRUE
	else
		data["occupied"] = FALSE
	data["broken"] = isbroken
	data["panelopen"] = panelopen
	data["locked"] = islocked
	data["open"] = isopen
	data["safeties"] = safetieson
	data["uv_active"] = isUV
	data["uv_super"] = issuperUV
	return data

/// The window answers while the unit is neither disinfecting nor broken.
/obj/machinery/suit_storage_unit/proc/ui_gate(datum/act/op/A) /*returns: path*/
	return (!isUV && !isbroken) ? null : MSG(req_failed)

/obj/machinery/suit_storage_unit/proc/ui_act_door(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_open(user)
	. = TRUE
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_dispense(datum/act/op/A, item as text) as num
	var/mob/user = A.actor
	switch(item)
		if("helmet")
			dispense_helmet(user)
		if("mask")
			dispense_mask(user)
		if("suit")
			dispense_suit(user)
	. = TRUE
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_uv(datum/act/op/A) as num
	var/mob/user = A.actor
	start_UV(user)
	. = TRUE
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_lock(datum/act/op/A) as num
	var/mob/user = A.actor
	toggle_lock(user)
	. = TRUE
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_eject_guy(datum/act/op/A) as num
	var/mob/user = A.actor
	eject_occupant(user)
	. = TRUE

	// Panel Open stuff
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_toggleuv(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!panelopen)
		return FALSE
	toggleUV(user)
	. = TRUE
	add_fingerprint(user)

/obj/machinery/suit_storage_unit/proc/ui_act_togglesafeties(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!panelopen)
		return FALSE
	togglesafeties(user)
	. = TRUE
	add_fingerprint(user)


/obj/machinery/suit_storage_unit/proc/toggleUV(mob/user as mob) as null
	if(!panelopen)
		return

	else  //welp, the guy is protected, we can continue
		if(issuperUV)
			set_issuperUV(0)
		else
			set_issuperUV(1)
		return


/obj/machinery/suit_storage_unit/proc/togglesafeties(mob/user as mob) as null
	if(!panelopen) //Needed check due to bugs
		return

	else
		set_safetieson(!safetieson)


/obj/machinery/suit_storage_unit/proc/dispense_helmet(mob/user as mob) as null
	if(!HELMET)
		return //Do I even need this sanity check? Nyoro~n
	else
		HELMET.forceMove(get_turf(src))
		rel_take(src, nameof(HELMET))
		return


/obj/machinery/suit_storage_unit/proc/dispense_suit(mob/user as mob) as null
	if(!SUIT)
		return
	else
		SUIT.forceMove(get_turf(src))
		rel_take(src, nameof(SUIT))
		return


/obj/machinery/suit_storage_unit/proc/dispense_mask(mob/user as mob) as null
	if(!MASK)
		return
	else
		MASK.forceMove(get_turf(src))
		rel_take(src, nameof(MASK))
		return


/obj/machinery/suit_storage_unit/proc/dump_everything() as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	set_islocked(0) //locks go free
	if(SUIT)
		SUIT.forceMove(get_turf(src))
		rel_take(src, nameof(SUIT))
	if(HELMET)
		HELMET.forceMove(get_turf(src))
		rel_take(src, nameof(HELMET))
	if(MASK)
		MASK.forceMove(get_turf(src))
		rel_take(src, nameof(MASK))
	if(OCCUPANT)
		eject_occupant(OCCUPANT)
	return


/obj/machinery/suit_storage_unit/proc/toggle_open(mob/user) as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	if(islocked || isUV)
		to_chat(user, span_warning("Unable to open unit."))
		return
	if(OCCUPANT)
		eject_occupant(user)
		return  // eject_occupant opens the door, so we need to return
	set_isopen(!isopen)
	return


/obj/machinery/suit_storage_unit/proc/toggle_lock(mob/user) as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	if(OCCUPANT && safetieson)
		to_chat(user, span_warning("The Unit's safety protocols disallow locking when a biological form is detected inside its compartments."))
		return
	if(isopen)
		return
	set_islocked(!islocked)
	return


/obj/machinery/suit_storage_unit/proc/start_UV(mob/user) as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	if(isUV || isopen) //I'm bored of all these sanity checks
		return
	if(OCCUPANT && safetieson)
		to_chat(user, span_warning(span_bold("WARNING:") + "Biological entity detected in the confines of the Unit's storage. Cannot initiate cycle."))
		return
	if(!HELMET && !MASK && !SUIT && !OCCUPANT) //shit's empty yo
		to_chat(user, span_warning("Unit storage bays empty. Nothing to disinfect -- Aborting."))
		return
	cycletime_left = 20
	set_isUV(1)
	if(OCCUPANT && !islocked)
		set_islocked(1) //Let's lock it for good measure

	after(src, 5 SECONDS, PROC_REF(uv_cycle_step), with = list(0))

/// One five-second pass of the cauterisation cycle; pass 3 ends it.
/obj/machinery/suit_storage_unit/proc/uv_cycle_step(i as num) as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	if(OCCUPANT)
		OCCUPANT.apply_effect(50, IRRADIATE)
		var/obj/item/organ/internal/diona/nutrients/rad_organ = locate_in_list(OCCUPANT.internal_organ_list(), /obj/item/organ/internal/diona/nutrients)
		if(!rad_organ)
			if(OCCUPANT.can_feel_pain())
				OCCUPANT.emote("scream")
			if(issuperUV)
				var/burndamage = rand(28,35)
				OCCUPANT.injure(INJURY_BURN, burndamage, null, src)
			else
				var/burndamage = rand(6,10)
				OCCUPANT.injure(INJURY_BURN, burndamage, null, src)
	if(i==3) //End of the cycle
		if(!issuperUV)
			if(HELMET)
				HELMET.wash(CLEAN_SCRUB)
			if(SUIT)
				SUIT.wash(CLEAN_SCRUB)
			if(MASK)
				MASK.wash(CLEAN_SCRUB)
		else //It was supercycling, destroy everything
			if(HELMET)
				destroyed(HELMET, src, BURN)
				rel_take(src, nameof(HELMET))
			if(SUIT)
				destroyed(SUIT, src, BURN)
				rel_take(src, nameof(SUIT))
			if(MASK)
				destroyed(MASK, src, BURN)
				rel_take(src, nameof(MASK))
			visible_message(span_danger("With a loud whining noise, the Suit Storage Unit's door grinds open. Puffs of ashen smoke come out of its chamber."), 3, chat_type = MESSAGE_TYPE_WARNING)
			set_isbroken(1)
			set_isopen(1)
			set_islocked(0)
			eject_occupant(OCCUPANT) //Mixing up these two lines causes bug. DO NOT DO IT.
		set_isUV(0) //Cycle ends
	if(i < 3)
		after(src, 5 SECONDS, PROC_REF(uv_cycle_step), with = list(i + 1))
		return

/obj/machinery/suit_storage_unit/proc/cycletimeleft() as num
	if(cycletime_left >= 1)
		cycletime_left--
	return cycletime_left


/obj/machinery/suit_storage_unit/proc/eject_occupant(mob/user as mob) as null
	var/mob/living/carbon/human/OCCUPANT = src?.slot_item(OCCUPANT_SLOT_SUIT_STORAGE)
	if(islocked)
		return

	if(!OCCUPANT)
		return

	if(OCCUPANT.client)
		if(user != OCCUPANT)
			to_chat(OCCUPANT, span_notice("The machine kicks you out!"))
		if(user.loc != src.loc)
			to_chat(OCCUPANT, span_notice("You leave the not-so-cozy confines of the SSU."))
	slot_remove(OCCUPANT, get_turf(src))
	if(!isopen)
		set_isopen(1)
	return


/obj/machinery/suit_storage_unit/proc/interaction_get_out(datum/act/op/A) as num
	var/mob/user = A.actor
	if(user.stat != 0)
		return TRUE
	eject_occupant(user)
	add_fingerprint(user)
	return TRUE

/// Requirement for hiding inside: null, or why not.
/obj/machinery/suit_storage_unit/proc/can_move_inside(datum/act/op/A) as text
	var/mob/user = A.actor
	if(user.stat != CONSCIOUS)
		return null // the effect declines silently
	if(!isopen)
		return "the unit's doors are shut"
	if(!ispowered || isbroken)
		return "the unit is not operational"
	if(slot_item(OCCUPANT_SLOT_SUIT_STORAGE) || HELMET || SUIT)
		return "it's too cluttered inside for you to fit in"
	return null

/// The mob dragged onto the unit is the one dragging: climbing in.
/obj/machinery/suit_storage_unit/proc/self_dragged(datum/act/op/A) as num
	return isliving(A.dragged) && A.dragged == A.actor

/// The one hiding inside pressing a direction climbs out (a locked unit keeps them: eject_occupant() refuses).
/obj/machinery/suit_storage_unit/relaymove(mob/user, direction as num)
	if(user.stat || user != slot_item(OCCUPANT_SLOT_SUIT_STORAGE))
		return
	log_game("SUIT_STORAGE: [key_name(user)] tried to climb out of [src] ([x],[y],[z]) by moving[islocked ? " (locked)" : ""]")
	eject_occupant(user)

/obj/machinery/suit_storage_unit/proc/storage_conscious(datum/act/op/A) /*returns: path*/
	return (A.actor.stat == CONSCIOUS) ? null : MSG(req_failed)

/obj/machinery/suit_storage_unit/proc/storage_entry_started(datum/act/op/A) as null
	act_message(A.actor, null, others = span_info("%U% starts squeezing into the suit storage unit!"))

/obj/machinery/suit_storage_unit/proc/interaction_move_inside(datum/act/op/A) as num
	return interaction_move_inside_timed_done(A.actor)

// Non-grab loads keep their original immediate path and the same public op key.
/obj/machinery/suit_storage_unit/proc/storage_load_duration(datum/act/op/A) as num
	var/obj/item/grab/G = A.held
	return istype(G) && G.grab_target() ? 2 SECONDS : 0

/obj/machinery/suit_storage_unit/proc/storage_grab_powered(datum/act/op/A) /*returns: path*/
	return (!istype(A.held, /obj/item/grab) || ispowered) ? null : MSG(req_failed)

/obj/machinery/suit_storage_unit/proc/storage_grab_reason(datum/act/op/A) as text
	var/obj/held_item = A.held
	if(!istype(held_item, /obj/item/grab))
		return null
	var/obj/item/grab/G = held_item
	if(!G.grab_target())
		return null
	if(!isopen)
		return "The unit's doors are shut."
	if(!ispowered || isbroken)
		return "The unit is not operational."
	if(slot_item(OCCUPANT_SLOT_SUIT_STORAGE) || HELMET || SUIT)
		return "The unit's storage area is too cluttered."
	return null

/obj/machinery/suit_storage_unit/proc/storage_grab_started(datum/act/op/A) as null
	var/obj/item/grab/G = A.held
	var/mob/grabbed = G.grab_target()
	act_message(A.actor, null, others = span_notice("%U% starts putting [grabbed.name] into the Suit Storage Unit."))

/obj/machinery/suit_storage_unit/proc/interaction_move_inside_timed_done(mob/user) as num
	user.stop_pulling()
	if(!move_into(src, OCCUPANT_SLOT_SUIT_STORAGE, user, user))
		return TRUE
	set_isopen(0) //Close the thing after the guy gets inside

	add_fingerprint(user)
	return TRUE

/obj/machinery/suit_storage_unit/proc/interaction_use_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(!ispowered)
		return TRUE
	if(istype(I, /obj/item/grab))
		return interaction_use_item_timed_done(user, I)
	if(istype(I,/obj/item/clothing/suit/space))
		if(!isopen)
			return TRUE
		var/obj/item/clothing/suit/space/S = I
		if(SUIT)
			to_chat(user, span_notice("The unit already contains a suit."))
			return TRUE
		to_chat(user, span_info("You load the [S.name] into the storage compartment."))
		if(!move_into(src, nameof(src.SUIT), S, user))
			return TRUE
		return TRUE
	if(istype(I,/obj/item/clothing/head/helmet))
		if(!isopen)
			return TRUE
		var/obj/item/clothing/head/helmet/H = I
		if(HELMET)
			to_chat(user, span_notice("The unit already contains a helmet."))
			return TRUE
		to_chat(user, span_info("You load the [H.name] into the storage compartment."))
		if(!move_into(src, nameof(src.HELMET), H, user))
			return TRUE
		return TRUE
	if(istype(I,/obj/item/clothing/mask))
		if(!isopen)
			return TRUE
		var/obj/item/clothing/mask/M = I
		if(MASK)
			to_chat(user, span_notice("The unit already contains a mask."))
			return TRUE
		to_chat(user, span_info("You load the [M.name] into the storage compartment."))
		if(!move_into(src, nameof(src.MASK), M, user))
			return TRUE
		return TRUE
	return TRUE

/obj/machinery/suit_storage_unit/proc/interaction_use_item_timed_done(mob/user, obj/item/grab/G) as num
	if(!G || !G?.grab_target()) return TRUE //derpcheck
	var/mob/M = G?.grab_target()
	if(!move_into(src, OCCUPANT_SLOT_SUIT_STORAGE, M, user))
		return TRUE
	set_isopen(0) //close ittt

	add_fingerprint(user)
	consume(G, user)
	return TRUE

/obj/machinery/suit_storage_unit/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!ispowered)
		return OP_OK
	set_panelopen(!panelopen)
	playsound(src, sounds_of(tool).use, 100, TRUE)
	to_chat(user, span_notice("You [panelopen ? "open up" : "close"] the unit's maintenance panel."))
	return OP_OK


//////////////////////////////REMINDER: Make it lock once you place some fucker inside.

//God this entire file is fucking awful //Yes

/obj/machinery/suit_storage_unit/proc/lose_power() as null
	set_ispowered(0)
	set_islocked(0)
	set_isopen(1)
	dump_everything()
