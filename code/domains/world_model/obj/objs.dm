/obj
	layer = OBJ_LAYER
	plane = OBJ_PLANE
	vis_flags = VIS_INHERIT_PLANE //when this be added to vis_contents of something it inherit something.plane, important for visualisation of obj in openspace.
	//Used to store information about the contents of the object.
	var/w_class as num|null // Size of the object.
	animate_movement = 2
	var/tmp/in_use = 0 as num // If we have a user using us, this will be set on. We will check if the user has stopped using us, and thus stop updating and LAGGING EVERYTHING!


/obj/proc/set_economic_provenance(department as text, export_value as num, producer_account = 0 as num) as null
	STATE_SET(src, economy, economic_department, department)
	STATE_SET(src, economy, economic_export_value, max(1, round(export_value)))
	STATE_SET(src, economy, economic_producer_account, producer_account)
	emit_contract_event(CONTRACT_EVENT_ITEM_PRODUCED, list(
		"actor_account" = producer_account,
		"department" = department,
		"origin_department" = department,
		"physical_item_id" = handle_of(src),
		"item_type" = type,
		"item_name" = name,
		"fact_id" = "production:[handle_text(handle_of(src))]",
		"fact_revision" = 1,
		"fact_active" = TRUE,
		"metrics" = list("value" = STATE_PEEK(src, economy, economic_export_value)),
		"detail" = "Fabricated [name] for [department].",
	), "item-produced:[handle_text(handle_of(src))]", src)
	// Preserve specialized export valuation and never count an object twice.
	make_sellable(/datum/sellable/manufactured)

/// Phase 1 (unbind): an object that blocked air reopens its tile. It is
/// already QDELETED (phase 0), so the recomputed air_block_mask() skips it.
/obj/lifecycle_unbind()
	. = ..()
	if(can_atmos_pass != ATMOS_PASS_YES && isturf(loc))
		update_nearby_tiles()

/// Native subtype ending hooks chain here.
/obj/proc/ending_consequences(cause as text, datum/by) as null
	return

/// The ending of a micro target (configure(obj_rules(micro_target = TRUE)); a type declares on_ending(TYPE_PROC_REF(/obj, micro_occupants_out)) beside it): the
/// micros inside it tumble out to where it was (to the belly's holder when a belly holds it).
/obj/proc/micro_occupants_out(cause, datum/by) as null
	for(var/thing in contents_of(src))
		if(!ismob(thing))
			continue
		var/mob/m = thing
		if(isbelly(src.loc))
			m.forceMove(src.loc)
		else
			m.forceMove(get_turf(src.loc))
		act_message(m, src, others = span_notice("%U% tumbles out of %T%!"))

/obj/on_destroy(force as num)
	if(istype(src, /obj/item))
		var/obj/item/I = src
		if(I.possessed_voice && I.possessed_voice.len)
			for(var/mob/living/voice/V in I.possessed_voice)
				if(!V.tf_mob_holder)
					V.ghostize(0)
					V.set_stat(DEAD)
					destroyed(V)

	material_records_teardown(src)
	..()

/// The tgui state an href action on this obj is checked against (topic_usable()).
/obj/proc/topic_state() as /datum/tgui_state
	return GLOB.tgui_default_state

// Every href action on an obj needs the user able to interact with it (CanUseTopic()): topic_usable(), a requirement of every topic op (extend(TAG_TOPIC) in CAPABILITIES(/obj), code/datums/behaviours/burning.dm). A type narrows or
// replaces it by overriding topic_usable(); the fingerprint a successful link leaves is an early effect.
/obj/proc/topic_usable(datum/act/op/A) /*returns: path*/
	var/mob/user = A.actor
	if(!user || !user.CanUseObjTopic(src))
		return MSG(op/topic_gate)
	return (CanUseTopic(user, topic_state()) == STATUS_INTERACTIVE) ? null : MSG(op/topic_gate)

/obj/proc/topic_touched(datum/act/op/A) as num
	CouldUseTopic(A.actor)
	return OP_OK

/obj/op_topic_refused(mob/actor, key as text, reason /*: /datum/msg|path|text */, list/href_list /*: list(text = text) */)
	..()
	if(reason == /datum/msg/op/topic_gate)
		if(actor && !actor.CanUseObjTopic(src))
			obj_access_denied(actor, src)
		CouldNotUseTopic(actor)

/obj/proc/CouldUseTopic(mob/user) as null
	var/atom/host = tgui_host()
	host.add_hiddenprint(user)

/obj/proc/CouldNotUseTopic(mob/user) as null
	// Nada

/obj/CanUseTopic(mob/user, datum/tgui_state/state = GLOB.tgui_default_state)
	if(user.CanUseObjTopic(src))
		return ..()
	obj_access_denied(user, src)
	return STATUS_CLOSE

/// Access feedback belongs to direct UI checks or actual topic refusal dispatch, never requirement evaluation.
/proc/obj_access_denied(mob/user, obj/O) as null
	READS_FROM()
	user.access_denied_feedback(O)

/mob/proc/access_denied_feedback(obj/O) as null
	to_chat(src, span_danger("[icon2html(O, client)]Access Denied!"), type = MESSAGE_TYPE_WARNING)

/mob/living/silicon/CanUseObjTopic(obj/O)
	var/id = src.GetIdCard()
	return O.check_access(id)

/mob/proc/CanUseObjTopic() as num
	return 1

/obj/item/proc/is_used_on(obj/O, mob/user) as num

/obj/assume_air(datum/gas_mixture/giver)
	if(loc)
		return loc.assume_air(giver)
	else
		return null

/obj/remove_air(amount as num)
	if(loc)
		return loc.remove_air(amount)
	else
		return null

/obj/return_air()
	if(loc)
		return loc.return_air()
	else
		return null


/// The turf's tiles came or went (levelupdate()), or a wall or its builder hides it: a thing that hides under flooring goes out of sight under intact
/// tiles (hide_under_floor()); anything else stays as it is. A type overrides this only for state of its own beyond its invisibility.
/obj/proc/hide(h as num) as null
	if(hides_under_flooring())
		hide_under_floor(src, h)

/obj/proc/hides_under_flooring() as num
	return 0

/obj/proc/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text) as null
	var/datum/talking_atom/talker = talking_atom()
	if(talker)
		talker.catchMessage(multilingual_to_message(message_pieces), M)
/*
	var/mob/mo = locate(/mob) in src
	if(mo)
		var/rendered = span_game(span_say(span_name("[M.name]:") + " " + span_message("[text]"))))
		mo.show_message(rendered, 2)
		*/
	return

/obj/proc/hear_signlang(mob/M as mob, text as text, verb /*: /datum/language */, datum/language/speaking) as num // Saycode gets worse every day.
	return FALSE

/obj/proc/see_emote(mob/M as mob, text as text, emote_type as num) as null
	return
// Used to mark a turf as containing objects that are dangerous to step onto.
/obj/proc/register_dangerous_to_step() as null
	var/turf/T = get_turf(src)
	if(T)
		T.register_dangerous_object(src)

/obj/proc/unregister_dangerous_to_step() as null
	var/turf/T = get_turf(src)
	if(T)
		T.unregister_dangerous_object(src)

// Test for if stepping on a tile containing this obj is safe to do, used for things like landmines and cliffs.
/obj/proc/is_safe_to_step(mob/living/L) as num
	return TRUE

/obj/proc/container_resist(mob/living) as null
	return

// If returns true, pai can interact with the object with a click
/obj/proc/allow_pai_interaction(mob/living/silicon/pai/user, proximity_flag as num) as num
	return FALSE

//To be called from things that spill objects on the floor.
//Makes an object move around randomly for a couple of tiles
/obj/proc/tumble(dist = 2 as num) as null
	if (dist >= 1)
		scatter_steps(dist + rand(0,1))

// Gives the object a shake animation.
/obj/proc/animate_shake() as null
	var/init_px = pixel_x
	var/shake_dir = pick(-1, 1)
	animate(src, transform=turn(matrix(), 8*shake_dir), pixel_x=init_px + 2*shake_dir, time=1)
	animate(transform=null, pixel_x=init_px, time=6, easing=ELASTIC_EASING)

/obj/item/wash(clean_types as num)
	. = ..()
	if(gurgled && clean_types & CLEAN_WASH)
		set_gurgled(FALSE)
	// phoron contamination wash branch removed; .contaminated +
	// GLOB.contamination_overlay are gone (ZAS contamination machinery wasn't
	// ported under LINDA). Restore if contamination gameplay returns.

/obj/vv_get_dropdown()
	. = ..()
	VV_DROPDOWN_OPTION("", "---")
	VV_DROPDOWN_OPTION(VV_HK_MASS_DEL_TYPE, "Delete all of type")
	VV_DROPDOWN_OPTION(VV_HK_FAKE_CONVO, "Add Fake Prop Conversation")


/obj/item/pda/proc/vv_topic_fake_convo(datum/act/op/A) as num
	var/mob/user = A.actor
	createPropFakeConversation_admin(user)
	return TRUE

/datum/prompt/choice/mass_delete_scope
	choices = list("Strict type","Type and subtypes","Cancel")
	buttons = TRUE
	rights = R_DEBUG|R_SERVER
	timeout = 0

/datum/prompt/choice/mass_delete_scope/prepare(datum/act/A)
	..()
	question = "Strict type ([owner.type]) or type and all subtypes?"

/datum/prompt/yes_no/mass_delete
	rights = R_DEBUG|R_SERVER
	timeout = 0
	var/scope //: text|null
	/// The second, final confirmation.
	var/second = FALSE as num

/datum/prompt/yes_no/mass_delete/prepare(datum/act/A)
	..()
	question = second ? "Second confirmation required. Delete?" : "Are you really sure you want to delete all objects of type [owner.type]?"

/// The mass delete questions after the scope are asked unless the scope was "Cancel".
/obj/proc/mass_delete_not_cancelled(datum/act/op/A) as num
	return A.step_value("scope") != "Cancel"

/// "Delete all of type" (VV): the scope, then two confirmations; this runs when all three are answered.
/obj/proc/vv_topic_mass_delete_type(datum/act/op/A) as null
	var/mob/user = A.actor
	var/action_type = A.step_value("scope")
	if(action_type == "Cancel")
		return
	var/O_type = type
	switch(action_type)
		if("Strict type")
			var/i = 0
			for(var/obj/Obj in world)
				if(Obj.type == O_type)
					i++
					spent(Obj)
				CHECK_TICK
			if(!i)
				to_chat(user, "No objects of this type exist")
				return
			log_admin("[key_name(user)] deleted all objects of type [O_type] ([i] objects deleted) ")
			message_admins(span_notice("[key_name(user)] deleted all objects of type [O_type] ([i] objects deleted) "))
		if("Type and subtypes")
			var/i = 0
			for(var/obj/Obj in world)
				if(istype(Obj,O_type))
					i++
					spent(Obj)
				CHECK_TICK
			if(!i)
				to_chat(user, "No objects of this type exist")
				return
			log_admin("[key_name(user)] deleted all objects of type or subtype of [O_type] ([i] objects deleted) ")
			message_admins(span_notice("[key_name(user)] deleted all objects of type or subtype of [O_type] ([i] objects deleted) "))




CAPABILITIES(/obj)
	section(lazy_state, "Rare state, one lazy row per feature in an engine table (storage contract): economy, fire_fx, obj_misc")
	lazy_state(economy, /datum/economy_state)
	lazy_state(fire_fx, /datum/fire_fx_state)
	lazy_state(obj_misc, /datum/obj_misc_state)
	configure(atom_rules(uses_integrity = TRUE))
	configure(movable_motion(unacidable = FALSE))
	obj_rules(tk_reach = TRUE, redgate_allowed = TRUE, micro_target = FALSE, surgery_cleanliness = 0) // its per-type rules: a type trait (code/game/objects/obj_rules.dm)
	extend(TAG_TOPIC, needs(req(PROC_REF(topic_usable), because = MSG(op/topic_gate), id = "topic_usable")))
	extend(TAG_TOPIC, then(PROC_REF(topic_touched), early = TRUE))
	op("micro_interact", menu(inspect_only = TRUE, desc = "Micros can enter, or move between objects with this! Non-micros can reach into objects to search for micros!"), label("Micro Interact"), needs(req(PROC_REF(micro_interact_ready), fails = FAILS_HIDDEN)), then(PROC_REF(micro_interact_op)))
	op("micro_interact_inside", menu(inspect_only = TRUE, desc = "Exit, or move to another micro-enterable object."), label("Micro Interact"), needs(req(PROC_REF(micro_inside_ready), fails = FAILS_HIDDEN)), asks(/datum/prompt/choice/micro_action, fields = list("timeout" = 0), step = "action"), then(PROC_REF(micro_inside_chosen)))
	op("melee_hit", item(/obj/item), hostile(), priority(OP_PRIORITY_DEFAULT - 9), label("Hit"), then(PROC_REF(melee_hit)))
	links(LINK_END(/obj, LK_DISPOSAL_CONNECTION), LINK_END(/datum/disposal_system_connection, LK_DISPOSAL_CONNECTION_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the disposal network connection, gone with the object (disposal_connection())
	links(LINK_END(/obj, LK_REACTIVE_ICON), LINK_END(/datum/reactive_icon_update, LK_REACTIVE_ICON_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the reactive icon, gone with its object (reactive_icon())
	links(LINK_END(/obj, LK_TALKING_ATOM), LINK_END(/datum/talking_atom, LK_TALKING_ATOM_OF), sparse = TRUE, b_on_other_deleted = OTHER_DELETE_ME) // the speech state of a talking find, gone with it (talking_atom())
	op("vv_mass_delete_type", topic_in(VV_TOPIC, VV_HK_MASS_DEL_TYPE), needs(req_rights(R_DEBUG|R_SERVER)), asks(/datum/prompt/choice/mass_delete_scope, step = "scope"), asks(/datum/prompt/yes_no/mass_delete, step = "sure", when_proc = PROC_REF(mass_delete_not_cancelled), ends_on_no = TRUE), asks(/datum/prompt/yes_no/mass_delete, fields = list("second" = TRUE), step = "again", when_proc = PROC_REF(mass_delete_not_cancelled), ends_on_no = TRUE), then(PROC_REF(vv_topic_mass_delete_type)))
