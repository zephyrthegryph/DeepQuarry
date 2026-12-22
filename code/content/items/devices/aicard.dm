/obj/item/aicard
	name = "intelliCore"
	desc = "Used to preserve and transport an AI."
	icon = 'icons/obj/pda.dmi'
	icon_state = "aicard" // aicard-full
	item_state = "aicard"
	w_class = ITEMSIZE_NORMAL

	var/flush = null as num|null

	var/mob/living/silicon/ai/carded_ai

/obj/item/aicard/attack(mob/living/M, mob/living/user, target_zone as text, attack_modifier as num)
	if(!istype(M, /mob/living/silicon/decoy))
		return ..()
	else
		var/mob/living/silicon/decoy/decoy = M
		decoy.death()
		to_chat(user, span_infoplain(span_bold("ERROR ERROR ERROR")))
		return ITEM_INTERACT_SUCCESS

CAPABILITIES(/obj/item/aicard)
	configure(obj_rules(show_messages = 0))
	configure(item_handling(preserve = 1))
	configure(item_worn(slots = SLOT_BELT))
	op("view_ai", in_hand(), opens_ui())
	interface("AICard", state = nameof(GLOB.tgui_inventory_state))
	ui_shape(has_ai = bool(), name = schema_text(), integrity = num(), backup_capacitor = num(), radio = bool(), wireless = bool(), flushing = bool(), laws = list_of(schema_text()), has_laws = bool())
	without("ui_open")
	// Transferring an AI in: started by grab_ai() from the AI's own verb, the AI fixer and the rig module, which pass the AI.
	op("grab_ai", ai(), takes("ai"), wait(10 SECONDS), then(PROC_REF(grab_ai_timed_done)))
	op("wipe", ui_act("wipe"), then(PROC_REF(ui_act_wipe)))
	op("radio", ui_act("radio"), then(PROC_REF(ui_act_radio)))
	op("wireless", ui_act("wireless"), then(PROC_REF(ui_act_wireless)))
	ref_one(nameof(carded_ai), /mob/living/silicon/ai)

/// /obj/item/aicard's window data.
/obj/item/aicard/ui_data(datum/act/eval/A)
	var/list/data = list(
		"has_ai" = FALSE,
		"name" = "",
		"integrity" = 0,
		"backup_capacitor" = 0,
		"radio" = FALSE,
		"wireless" = FALSE,
		"flushing" = FALSE,
		"laws" = list(),
		"has_laws" = FALSE,
	)

	data["has_ai"] = carded_ai() != null
	if(carded_ai())
		data["name"] = carded_ai().name
		data["integrity"] = carded_ai().hardware_integrity()
		data["backup_capacitor"] = carded_ai().backup_capacitor()
		data["radio"] = !carded_ai().aiRadio.disabledAi
		data["wireless"] = !carded_ai().control_disabled
		data["flushing"] = flush

		var/list/laws /*: list(text) */ = list()
		for(var/datum/ai_law/law in carded_ai().laws.all_laws())
			if(law in carded_ai().laws.ion_laws) // If we're an ion law, give it an ion index code
				laws.Add(ionnum() + ". " + law.law)
			else
				laws.Add(num2text(law.get_index()) + ". " + law.law)
		data["laws"] = laws
		data["has_laws"] = length(carded_ai().laws.all_laws())

	return data

/obj/item/aicard/proc/ui_gate(datum/act/op/A) as num
	if(!carded_ai())
		return FALSE
	return TRUE

/obj/item/aicard/proc/ui_act_wipe(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	msg_admin_attack("[key_name_admin(user)] wiped [key_name_admin(AI_DEPT)] with \the [src].")
	add_attack_logs(user,carded_ai(),"Purged from AI Card")
	wipe_ai()
	return TRUE

/obj/item/aicard/proc/ui_act_radio(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	carded_ai().aiRadio.disabledAi = !carded_ai().aiRadio.disabledAi
	to_chat(carded_ai(), span_warning("Your Subspace Transceiver has been [carded_ai().aiRadio.disabledAi ? "disabled" : "enabled"]!"))
	to_chat(user, span_notice("You [carded_ai().aiRadio.disabledAi ? "disable" : "enable"] the AI's Subspace Transceiver."))
	return TRUE

/obj/item/aicard/proc/ui_act_wireless(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	carded_ai().control_disabled = !carded_ai().control_disabled
	to_chat(carded_ai(), span_warning("Your wireless interface has been [carded_ai().control_disabled ? "disabled" : "enabled"]!"))
	to_chat(user, span_notice("You [carded_ai().control_disabled ? "disable" : "enable"] the AI's wireless interface."))
	if(carded_ai().control_disabled && carded_ai().deployed_shell)
		carded_ai().disconnect_shell("Disconnecting from remote shell due to [src] wireless access interface being disabled.")
	return TRUE

/obj/item/aicard/draw(datum/look/look)
	..()
	if(carded_ai())
		if (!carded_ai().control_disabled)
			look.overlay("aicard-on")
		if(carded_ai().stat)
			look.state("aicard-404")
		else
			look.state("aicard-full")
	else
		look.state("aicard")

/obj/item/aicard/proc/grab_ai(mob/living/silicon/ai/ai, mob/living/user) as num
	if(!ai.client && !ai.deployed_shell)
		to_chat(user, span_danger("ERROR:") + " AI [ai.name] is offline. Unable to transfer.", type = MESSAGE_TYPE_WARNING)
		return 0

	if(carded_ai())
		to_chat(user, span_danger("Transfer failed:") + " Existing AI found on remote device. Remove existing AI to install a new one.", type = MESSAGE_TYPE_WARNING)
		return 0

	if(!user.IsAdvancedToolUser() && isanimal(user))
		var/mob/living/simple_mob/S = user
		if(!S.IsHumanoidToolUser(src))
			return 0

	act_message(user, src, MSG_SELF("You start transferring \the [ai] into %T%..."), MSG_OTHERS("%U% starts transferring \the [ai] into %T%..."))
	show_message(span_critical("\The [user] is transferring you into \the [src]!"))

	perform_op(user, src, "grab_ai", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL, with = list("ai" = ai))
	return 1

/obj/item/aicard/proc/grab_ai_timed_done(datum/act/op/A) as num
	var/mob/living/silicon/ai/ai = A.arg("ai")
	var/mob/user = A.actor
	if(QDELETED(ai))
		return OP_REFUSED
	if(carded_ai())
		to_chat(user, span_danger("Transfer failed:") + " Existing AI found on remote device. Remove existing AI to install a new one.", type = MESSAGE_TYPE_WARNING)
		return OP_FAILED
	if(istype(ai.loc, /turf/))
		new /obj/structure/AIcore/deactivated(get_turf(ai))

	ai.carded = 1
	add_attack_logs(user,ai,"Extracted into AI Card")
	src.name = "[initial(name)] - [ai.name]"

	ai.forceMove(src)
	ai.destroy_eyeobj(src)
	ai.cancel_camera()
	ai.control_disabled = 1
	ai.set_aiRestorePowerRoutine(0)
	rel_set(src, nameof(carded_ai), ai)
	ai.disconnect_shell("Disconnected from remote shell due to core intelligence transfer.") //If the AI is controlling a borg, force the player back to core!

	if(ai.client)
		to_chat(ai, span_infoplain("You have been transferred into a mobile core. Remote access lost."))
	if(user.client)
		to_chat(ai, span_notice(span_bold("Transfer successful:")) + " [ai.name] extracted from current device and placed within mobile core.")

	ai.set_canmove(1)
	return OP_OK

/obj/item/aicard/proc/clear() as null
	if(carded_ai() && istype(carded_ai().loc, /turf))
		carded_ai().set_canmove(0)
		carded_ai().carded = 0
	name = initial(name)
	rel_clear(src, nameof(carded_ai))

/obj/item/aicard/see_emote(mob/living/M, text as text)
	if(carded_ai() && carded_ai().client)
		var/rendered = span_message("[text]")
		carded_ai().show_message(rendered, 2)
	..()

/obj/item/aicard/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)
	if(carded_ai() && carded_ai().client)
		var/rendered = span_message("[msg]")
		carded_ai().show_message(rendered, type, chat_type = chat_type)
	..()

/obj/item/aicard/relaymove(mob/user, direction as num)
	if(user.stat || user.has_status(STAT_STUNNED))
		return
	var/obj/item/equipped_item = src.get_rig()
	if(istype(equipped_item, /obj/item/rig))
		var/obj/item/rig/rig = equipped_item
		rig.forced_move(direction, user)

/obj/item/aicard/proc/wipe_ai() as null
	var/mob/living/silicon/ai/our_ai = carded_ai()
	set_flush(TRUE)
	STATE_SET(our_ai, mob_misc, suiciding, TRUE)
	to_chat(our_ai, "Your power has been disabled!")
	wipe_ai_tick(our_ai, 0)

/// Once a second while the carded AI dies: the shell link fails more and more.
/obj/item/aicard/proc/wipe_ai_tick(mob/living/silicon/ai/our_ai, power_lost as num) as null
	if(QDELETED(our_ai) || our_ai.stat == DEAD)
		set_flush(FALSE)
		return
	// This is absolutely evil and I love it.
	if(our_ai.deployed_shell && prob(power_lost)) //You feel it creeping? Eventually will reach 100, resulting in the second half of the AI's remaining life being lonely.
		our_ai.disconnect_shell("Disconnecting from remote shell due to insufficent power.")
	if(!after(src, 1 SECOND, PROC_REF(wipe_ai_tick), with = list(our_ai, power_lost + 2), keeps_dead = TRUE))
		set_flush(FALSE)

/// Relation view: carded ai (reads null once it is gone).
/obj/item/aicard/proc/carded_ai() as /mob/living/silicon/ai
	return carded_ai
