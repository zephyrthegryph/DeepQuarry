/// The screen shows the ghost invitation (a ghost flashed the unoccupied cards), instead of a face.
#define PAI_EMOTION_GHOST_ALERT 17
/// The card of a pAI that died: the screen is off and cracked.
#define PAI_EMOTION_DEAD 18

/obj/item/paicard
	name = "personal AI device"
	desc = "A pocket-sized personal AI. Insert it in your hand to ask a pAI personality to join; it can then talk, read records and run its software."
	icon = 'icons/obj/pda.dmi'
	icon_state = "pai"
	item_state = "electronic"
	w_class = ITEMSIZE_SMALL

	var/obj/item/radio/borg/pai/radio
	var/mob/living/silicon/pai/pai
	/// The tint of the screen's face (the occupant's eye colour).
	var/face_color = "#00ff0d" as text
	var/screen_color = "#00ff0d" as text
	var/current_emotion = 1 as num
	COOLDOWN_DECLARE(notify_cooldown)
	var/screen_msg as text|null

	// Parts and upgrades
	var/panel_open = FALSE as num
	var/cell = PP_FUNCTIONAL as num				//critical- power
	var/processor = PP_FUNCTIONAL as num			//critical- the thinky part
	var/board = PP_FUNCTIONAL as num				//critical- makes everything work
	var/capacitor = PP_FUNCTIONAL as num			//critical- power processing
	var/projector = PP_FUNCTIONAL as num			//non-critical- affects unfolding
	var/emitter = PP_FUNCTIONAL as num				//non-critical- affects unfolding
	var/speech_synthesizer = PP_FUNCTIONAL as num	//non-critical- affects speech

	///Var for attack_self chain
	var/special_handling = FALSE as num
	var/selected_pai as text|null

	// Special modules
	var/emagged = FALSE as num
	var/has_emag_toolkit = TRUE as num
	var/obj/item/multitool/multitool
	var/obj/item/assembly/signaler/signaler

	//Currently selected SubSystem
	var/static/list/systems_list = list("pAI","MultiTool","Emag","Signaler") //: list(text)
	var/selected_system = "pAI" as text


CAPABILITIES(/obj/item/paicard)
	configure(obj_rules(show_messages = 0))
	configure(item_handling(preserve = 1))
	configure(item_worn(slots = SLOT_BELT | SLOT_HOLSTER))
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_DEVICE, drop = SFX_ITEMS_DROP_DEVICE))
	after_init(0, then(PROC_REF(paicard_after_init)))
	ref_one(nameof(pai), /mob/living/silicon/pai)
	emag(list(needs(req(PROC_REF(emag_refusal))), then(PROC_REF(on_emag))), repeatable = TRUE, powered = FALSE)
	blast_contents()
	owns_one(nameof(multitool), /obj/item/multitool)
	owns_one(nameof(radio), /obj/item/radio/borg/pai)
	owns_one(nameof(signaler), /obj/item/assembly/signaler)
	interface("PAICard", title = "Personal AI Device")
	ui_shape(active_pai_data = nullable(row(name = schema_text(), color = schema_text(), chassis = schema_text(), health = num(), law_zero = schema_text(), law_extra = nullable(schema_text()), master_name = nullable(schema_text()), master_dna = nullable(schema_text()), screen_msg = nullable(schema_text()), radio_data = nullable(row(radio_transmit = bool(), radio_recieve = bool())), sprite_datum_class = schema_text(), sprite_datum_size = schema_text(), emag_data = nullable(row(emag_systems = list_of(schema_text()), selected_system = schema_text())))), selected_pai_data = nullable(row(ref = num(), name = schema_text(), gender = schema_text(), role = schema_text(), ad = schema_text(), eyecolor = schema_text(), chassis = schema_text(), emotion = schema_text(), sprite_datum_class = schema_text(), sprite_datum_size = schema_text(), description = schema_text(), comments = schema_text())), available_pais = nullable(list_of(row(ref = num(), name = schema_text(), gender = schema_text(), role = schema_text(), ad = schema_text(), eyecolor = schema_text(), chassis = schema_text(), emotion = schema_text(), sprite_datum_class = schema_text(), sprite_datum_size = schema_text()))), waiting_for_response = bool())
	without("ui_open")
	op("preview", ui_act("preview", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_preview)))
	op("clear_preview", ui_act("clear_preview"), then(PROC_REF(ui_act_clear_preview)))
	op("setdna", ui_act("setdna"), then(PROC_REF(ui_act_setdna)))
	op("cleardna", ui_act("cleardna"), then(PROC_REF(ui_act_cleardna)))
	op("wires", ui_act("wires", arg("wires", num())), then(PROC_REF(ui_act_wires)))
	op("setlaws", ui_act("setlaws", arg("directive", schema_text(4096))), then(PROC_REF(ui_act_setlaws)))
	op("clearlaws", ui_act("clearlaws"), then(PROC_REF(ui_act_clearlaws)))
	op("select_pai", ui_act("select_pai", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_select_pai)))
	op("select_tool", ui_act("select_tool", arg("tool")), then(PROC_REF(ui_act_select_tool)))
	op("activate_tool", ui_act("activate_tool"), then(PROC_REF(ui_act_activate_tool)))
	// screwdriver on a closed card with a pAI in it opens the panel after a moment
	op("open_panel", tool(TOOL_SCREWDRIVER), priority(OP_PRIORITY_PART + 2), label("Open panel"), when(req(PROC_REF(can_open_panel))), wait(3 SECONDS), then(PROC_REF(panel_opened)))
	// the parts go in after a moment, one op for each socket
	op("install_cell", item(/obj/item/paiparts/cell), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(cell_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_cell)))
	op("install_processor", item(/obj/item/paiparts/processor), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(processor_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_processor)))
	op("install_board", item(/obj/item/paiparts/board), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(board_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_board)))
	op("install_capacitor", item(/obj/item/paiparts/capacitor), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(capacitor_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_capacitor)))
	op("install_projector", item(/obj/item/paiparts/projector), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(projector_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_projector)))
	op("install_emitter", item(/obj/item/paiparts/emitter), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(emitter_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_emitter)))
	op("install_synthesizer", item(/obj/item/paiparts/speech_synthesizer), priority(OP_PRIORITY_PART + 2), label("Install part"), needs(req(PROC_REF(synthesizer_missing), because = MSG(paicard/remove_first))), wait(3 SECONDS), then(PROC_REF(install_synthesizer)))
	// the old attackby: tools, analyzers, parts and IDs (each branch does its own thing; any item is taken)
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	// a multitool on an open panel checks the part chosen
	op("check_part", tool(TOOL_MULTITOOL), wait(0), label("Check part"),
		asks(/datum/prompt/choice, fields = list("title" = "Check part", "question" = "Which part would you like to check?", "choices" = computed(PROC_REF(removable_parts)), "timeout" = 0), when_proc = PROC_REF(panel_is_open)),
		then(PROC_REF(check_part)))
	// an ID adds its access to the pAI's, or clears it (when the pAI accepts changes); otherwise the item goes on to the card's other uses
	op("id_access", item(/obj/item), label("Use"), priority(OP_PRIORITY_PART + 1),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(id_access_question)), "choices" = list("Add Access", "Remove Access", "Cancel"), "buttons" = TRUE, "timeout" = 0), when_proc = PROC_REF(asks_id_access)),
		then(PROC_REF(id_access_chosen)))
	// the old attack_self: the card's window, or (panel open) pick a part to take out
	op("use", in_hand(), label("Use"),
		asks(/datum/prompt/choice, fields = list("title" = "Remove part", "question" = "Which part would you like to remove?", "choices" = computed(PROC_REF(removable_parts)), "timeout" = 0), when_proc = PROC_REF(panel_is_open)),
		starts(PROC_REF(remove_started)), wait(PROC_REF(remove_time)), then(PROC_REF(interaction_self)))
	// the old attack_ghost: a ghost loads itself into an empty card, after a yes (an occupied card falls to the ghost's default)
	op("inhabit", observer(), label("Inhabit"), needs(req(PROC_REF(can_inhabit))),
		asks(/datum/prompt/choice/pai_inhabit, fields = list("question" = computed(PROC_REF(inhabit_question))), when_proc = PROC_REF(card_is_empty)),
		then(PROC_REF(paicard_observer_inhabit)))

/obj/item/paicard/relaymove(mob/user, direction as num)
	if(user.stat || user.has_status(STAT_STUNNED))
		return
	var/obj/item/equipped_item = src.get_rig()
	if(istype(equipped_item, /obj/item/rig))
		var/obj/item/rig/rig = equipped_item
		rig.forced_move(direction, user)

/obj/item/paicard/proc/paicard_after_init(datum/act/timer/A) as null
	setEmotion(16)

// the pAI dies with its card (no throwing friend pAIs into the singularity to respawn).
/obj/item/paicard/on_destroy(force as num)
	if(!QDELETED(pai))
		pai.death(0)
	..()

/// Requirement: the ghost may load into this card (an occupied card passes: the handler declines it).
/obj/item/paicard/proc/can_inhabit(datum/act/op/A) as text
	if(pai)
		return null
	if(is_damage_critical())
		return "That card is too damaged to activate."
	return pai_join_refusal(A.actor)

/// Why the ghost `user` may not load into an empty card, or null.
/proc/pai_join_refusal(mob/user) as text
	READS_FROM() // respawn timers, bans and preferences are asked when the ghost clicks
	var/time_till_respawn = user.time_till_respawn()
	if(time_till_respawn == RESPAWN_NEVER)
		return "Respawning is not allowed!"
	if(time_till_respawn > 0) // Nonzero time to respawn
		return "You can't do that yet! You died too recently. You need to wait another [round(time_till_respawn/10/60, 0.1)] minutes."
	if(jobban_isbanned(user, JOB_PAI))
		return "You cannot join a pAI card when you are banned from playing as a pAI."
	if(SSpai.check_is_already_pai(user.ckey))
		return "You can't just rejoin any old pAI card!!! Your card still exists."
	var/pai_name = user.client?.prefs.read_preference(/datum/preference/text/pai_name)
	if(!pai_name || pai_name == PAI_UNSET)
		return "You have no pai name set."
	return null

/obj/item/paicard/proc/card_is_empty(datum/act/op/A) as num
	return !pai

/obj/item/paicard/proc/inhabit_question(datum/act/op/A) as text
	var/pai_name = A.actor.client?.prefs.read_preference(/datum/preference/text/pai_name)
	return "Do you want to inhabit this pAI using \"[pai_name]\"?"

/// Old attack_ghost: a ghost loads itself into an empty card. An occupied card falls to the ghost's default.
/obj/item/paicard/proc/paicard_observer_inhabit(datum/act/op/A) as num
	if(pai) //Have a person in them already?
		return OP_DECLINE
	if(A.actor.time_till_respawn() == RESPAWN_NEVER) // Special case, never allowed to respawn
		to_chat(A.actor, span_warning("Respawning is not allowed!"))
		return OP_DECLINE
	var/datum/request/R = A.answer
	if(R?.value == "Load pAI Data")
		ghost_inhabit(A.actor)
	return OP_OK

/// A ghost loading into an empty card. Re-checked on the answer: still has a client, the card is still empty.
/datum/prompt/choice/pai_inhabit
	title = "Load pAI"
	choices = list("Load pAI Data", "Cancel")
	buttons = TRUE
	timeout = 0

/datum/prompt/choice/pai_inhabit/recheck_extra()
	if(!istype(answerer, /mob) || !answerer.client)
		return "nobody is playing it"
	var/obj/item/paicard/card = owner
	return card.pai ? "already inhabited" : null

/obj/item/paicard/proc/ghost_inhabit(mob/user) as /mob/living/silicon/pai
	var/pai_name = user.client?.prefs.read_preference(/datum/preference/text/pai_name)
	if(!pai_name || pai_name == PAI_UNSET) // Lets avoid "None Set" pais joining
		to_chat(user, span_danger("You have no pai name set."), type = MESSAGE_TYPE_WARNING)
		return
	// Setup pai
	var/mob/living/silicon/pai/new_pai = new(src)
	bind_player(new_pai, user.key)
	LAZYOR(GLOB.paikeys, new_pai.ckey)
	setPersonality(new_pai)
	new_pai.apply_preferences(new_pai.client)
	return new_pai

/obj/item/paicard/ui_prepare(mob/user, datum/tgui/ui)
	if(is_damage_critical())
		to_chat(user, span_warning("WARNING: CRITICAL HARDWARE FAILURE, SERVICE DEVICE IMMEDIATELY"))
		return FALSE

	return TRUE

/obj/item/paicard/ui_assets(mob/user)
	return list(
		get_asset_datum(/datum/asset/spritesheet_batched/pai_icons),
	)

/// /obj/item/paicard's window data.
/obj/item/paicard/ui_data(datum/act/eval/A)
	var/list/data = list(
		"active_pai_data" = null,
		"selected_pai_data" = null,
		"available_pais" = null,
		"waiting_for_response" = in_use,
	)

	if(pai) // Only set pai data if we have one
		data["active_pai_data"] = get_active_data()
		return data

	if(selected_pai)
		data["selected_pai_data"] = SSpai.get_detailed_invite_data(selected_pai)
	// Only get the invite list if we can browse for them
	data["available_pais"] = SSpai.get_invite_list_data()
	return data

/obj/item/paicard/proc/get_active_data() as /list /*returns: list(text = list(text = list(text)|text)|list(text = num)|null|num|text)*/
	var/list/radio_data /*: list(text = num) */
	if(radio)
		radio_data = list(
			"radio_transmit" = radio.broadcasting,
			"radio_recieve" = radio.listening,
		)

	var/list/emag_data /*: list(text = list(text)|text) */
	if(emagged && has_emag_toolkit) // Special pAI tools
		emag_data = list(
			"emag_systems" = systems_list,
			"selected_system" = selected_system
		)

	var/datum/asset/spritesheet_batched/pai_icons/spritesheet = get_asset_datum(/datum/asset/spritesheet_batched/pai_icons)
	var/datum/pai_sprite/sprite_datum = SSpai.chassis_data(pai.chassis_name)
	var/css_class = sanitize_css_class_name("[sprite_datum.type]")
	return list(
		"name" = pai.name,
		"color" = screen_color,
		"chassis" = pai.chassis_name,
		"health" = round(pai.vitality() * 100),
		"law_zero" = pai.pai_law0,
		"law_extra" = pai.pai_laws,
		"master_name" = pai.master,
		"master_dna" = pai.master_dna,
		"screen_msg" = screen_msg,
		"radio_data" = radio_data,
		"sprite_datum_class" = css_class,
		"sprite_datum_size" = spritesheet.icon_size_id(css_class + "S"), // just get the south icon's size, the rest will be the same
		"emag_data" = emag_data,
	)

/obj/item/paicard/proc/ui_gate(datum/act/op/A) as num
	var/mob/user = A.actor
	if(is_damage_critical())
		return FALSE
	add_fingerprint(user)
	return TRUE

/obj/item/paicard/proc/ui_act_preview(datum/act/op/A, ref as text) as num
	if(!ui_gate(A))
		return FALSE
	if(pai)
		return FALSE
	if(in_use)
		return FALSE
	var/new_selection = ref
	if(!istext(new_selection))
		return FALSE
	set_selected_pai(new_selection)
	return TRUE

/obj/item/paicard/proc/ui_act_clear_preview(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(pai)
		return FALSE
	if(in_use)
		return FALSE
	set_selected_pai(null)
	return TRUE

/obj/item/paicard/proc/ui_act_setdna(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(!pai)
		return FALSE
	if(pai.master_dna)
		return FALSE

	var/mob/M = user
	var/has_dna = FALSE
	if(istype(M, /mob/living/carbon))
		var/mob/living/carbon/carby = M
		var/datum/species/spec = carby.species
		has_dna = TRUE
		if(spec.flags & NO_DNA)
			has_dna = FALSE

	if(has_dna)
		var/datum/dna/dna = M.dna
		pai.master = M.real_name
		pai.master_dna = dna.unique_enzymes
		to_chat(pai, span_warning(span_large("You have been bound to a new master.")))
		return TRUE
	to_chat(user, span_notice("You don't have any DNA, or your DNA is incompatible with this device."))
	return FALSE

/obj/item/paicard/proc/ui_act_cleardna(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!pai)
		return FALSE
	pai.master = null
	pai.master_dna = null
	return TRUE

/obj/item/paicard/proc/ui_act_wires(datum/act/op/A, wires as num) as num
	if(!ui_gate(A))
		return FALSE
	if(!pai)
		return FALSE
	switch(wires)
		if(4)
			radio.ToggleBroadcast()
			return TRUE
		if(2)
			radio.ToggleReception()
			return TRUE
	return FALSE

/obj/item/paicard/proc/ui_act_setlaws(datum/act/op/A, directive as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!pai)
		return FALSE
	if(in_use)
		return FALSE
	var/newlaws = sanitize(directive, MAX_MESSAGE_LEN, FALSE, FALSE, TRUE)
	if(newlaws)
		pai.pai_laws = newlaws
		show_laws(TRUE)
	return TRUE

/obj/item/paicard/proc/ui_act_clearlaws(datum/act/op/A) as num
	if(!ui_gate(A))
		return FALSE
	if(!pai)
		return FALSE
	pai.pai_laws = null
	return TRUE

/obj/item/paicard/proc/ui_act_select_pai(datum/act/op/A, ref as text) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(pai)
		return FALSE
	if(in_use)
		return FALSE
	set_in_use(TRUE)
	SSpai.invite_ghost(user, ref, src)
	set_in_use(FALSE)
	set_selected_pai(null)
	return TRUE

/obj/item/paicard/proc/ui_act_select_tool(datum/act/op/A, tool as text) as num
	if(!ui_gate(A))
		return FALSE
	if(!emagged || !has_emag_toolkit)
		return FALSE
	var/new_tool = tool
	if(!(new_tool in systems_list))
		return FALSE
	set_selected_system(new_tool)
	return TRUE

/obj/item/paicard/proc/ui_act_activate_tool(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!ui_gate(A))
		return FALSE
	if(!emagged || !has_emag_toolkit || !selected_system)
		return FALSE
	switch(selected_system)
		if("MultiTool")
			multitool.attack_self(user)
			return TRUE
		if("Signaler")
			signaler.attack_self(user)
			return TRUE
	return FALSE

/obj/item/paicard/pre_attack(atom/A, mob/user, params as text)
	if(emagged && has_emag_toolkit)
		// Perform builtin tool actions if we have a emag system selected
		switch(selected_system)
			if("Emag")
				if(istype(A,/obj/machinery/door))
					return TRUE //for doors use the doorjack
				return emag_target(A, 1,user,src)
			if("MultiTool")
				A.attackby(multitool,user)
				return TRUE
			if("Signaler")
				A.attackby(signaler,user)
				return TRUE
	. = ..()

/obj/item/paicard/proc/show_laws(updated = FALSE as num) as null
	to_chat(pai, examine_block(span_notice((updated ? "Your supplemental directives have been updated. Your new" : "Your") + " directives are:") + "<br>" + "Prime Directive: [span_info(pai.pai_law0)]<br>Supplemental Directives: [span_info(pai.pai_laws)]"))

/obj/item/paicard/proc/setPersonality(mob/living/silicon/pai/personality) as null
	rel_set(src, nameof(pai), personality)
	setEmotion(1)

/obj/item/paicard/proc/removePersonality() as null
	rel_clear(src, nameof(pai))
	setEmotion(16)

/obj/item/paicard/proc/setEmotion(emotion as num) as null
	set_face_color(pai ? pai.eye_color : initial(screen_color))
	set_current_emotion(emotion)

/// The face the card's screen shows for the current emotion, tinted with the occupant's eye colour.
/obj/item/paicard/draw(datum/look/look)
	..()
	var/static/list/faces /*: list(text) */ = list(
		"pai-neutral", "pai-what", "pai-happy", "pai-cat", "pai-extremely-happy", "pai-face", "pai-laugh", "pai-sad",
		"pai-angry", "pai-silly", "pai-nose", "pai-smirk", "pai-exclamation", "pai-question", "pai-blank", "pai-off",
		"pai-ghostalert", "pai-off") // indexed by emotion; 17 is PAI_EMOTION_GHOST_ALERT, 18 PAI_EMOTION_DEAD
	var/face = (current_emotion >= 1 && current_emotion <= length(faces)) ? faces[current_emotion] : null
	// The ghost invitation is untinted; a dead card is cracked over its dark screen.
	look.overlay(look_overlay_image(icon, face, color = (current_emotion == PAI_EMOTION_GHOST_ALERT) ? null : face_color), when = !isnull(face))
	look.overlay("pai-dead", when = (current_emotion == PAI_EMOTION_DEAD))

/obj/item/paicard/proc/alertUpdate() as null
	if(pai)
		return
	if(!COOLDOWN_TIMELEFT(src, notify_cooldown))
		audible_message(span_notice("\The [src] flashes a message across its screen, \"Additional personalities available for download.\""), hearing_distance = world.view, runemessage = "bleeps!")
		COOLDOWN_START(src, notify_cooldown, 5 MINUTES)
/*
*/
/obj/item/paicard/see_emote(mob/living/M, text as text)
	if(pai && pai.client && !pai.canmove)
		var/rendered = span_message("[text]")
		pai.show_message(rendered, 2)
	..()

/obj/item/paicard/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)
	if(pai && pai.client)
		var/rendered = span_message("[msg]")
		pai.show_message(rendered, type, chat_type = chat_type)
	..()

/obj/item/paicard/proc/clear_invite_overlay() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	if(pai) // Don't wipe emotion if a pai was invited
		return
	setEmotion(16)

/// Old attackby: the panel, the parts, and an ID's access.
/obj/item/paicard/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(I.has_tool_quality(TOOL_SCREWDRIVER))
		if(panel_open)
			set_panel_open(FALSE)
			act_message(user, src, others = span_notice("%U% secured %T%'s maintenance panel."))
			play_sfx(src, SFX_ITEMS_SCREWDRIVER)
	if(istype(I,/obj/item/robotanalyzer))
		if(!panel_open)
			to_chat(user, span_warning("The panel isn't open. You will need to unscrew it to open it."))
		else
			if(cell == PP_FUNCTIONAL)
				to_chat(user,"Power cell: " + span_notice("functional"))
			else if(cell == PP_BROKEN)
				to_chat(user,"Power cell: " + span_warning("damaged - CRITICAL"))
			else
				to_chat(user,"Power cell: " + span_warning("missing - CRITICAL"))

			if(processor == PP_FUNCTIONAL)
				to_chat(user,"Processor: " + span_notice("functional"))
			else if(processor == PP_BROKEN)
				to_chat(user,"Processor: " + span_warning("damaged - CRITICAL"))
			else
				to_chat(user,"Processor: " + span_warning("missing - CRITICAL"))

			if(board == PP_FUNCTIONAL)
				to_chat(user,"Board: " + span_notice("functional"))
			else if(board == PP_BROKEN)
				to_chat(user,"Board: " + span_warning("damaged - CRITICAL"))
			else
				to_chat(user,"Board: " + span_warning("missing - CRITICAL"))

			if(capacitor == PP_FUNCTIONAL)
				to_chat(user,"Capacitors: " + span_notice("functional"))
			else if(capacitor == PP_BROKEN)
				to_chat(user,"Capacitors: " + span_warning("damaged - CRITICAL"))
			else
				to_chat(user,"Capacitors: " + span_warning("missing - CRITICAL"))

			if(projector == PP_FUNCTIONAL)
				to_chat(user,"Projectors: " + span_notice("functional"))
			else if(projector == PP_BROKEN)
				to_chat(user,"Projectors: " + span_warning("damaged"))
			else
				to_chat(user,"Projectors: " + span_warning("missing"))

			if(emitter == PP_FUNCTIONAL)
				to_chat(user,"Emitters: " + span_notice("functional"))
			else if(emitter == PP_BROKEN)
				to_chat(user,"Emitters: " + span_warning("damaged"))
			else
				to_chat(user,"Emitters: " + span_warning("missing"))

			if(speech_synthesizer == PP_FUNCTIONAL)
				to_chat(user,"Speech Synthesizer: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Speech Synthesizer: " + span_warning("damaged"))
			else
				to_chat(user,"Speech Synthesizer: " + span_warning("missing"))


	return OP_OK

/// The multitool's reading of the part chosen.
/obj/item/paicard/proc/check_part(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!panel_open)
		to_chat(user, span_warning("You can't do that in this state."))
		return OP_OK
	var/datum/request/R = A.answer
	if(!R?.value)
		return OP_OK
	var/choice = R.value
	switch(choice)
		if("cell")
			if(cell == PP_FUNCTIONAL)
				to_chat(user,"Power cell: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Power cell: " + span_warning("damaged"))
			else
				to_chat(user,"Power cell: " + span_warning("missing"))

		if("processor")
			if(processor == PP_FUNCTIONAL)
				to_chat(user,"Processor: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Processor: " + span_warning("damaged"))
			else
				to_chat(user,"Processor: " + span_warning("missing"))

		if("board")
			if(board == PP_FUNCTIONAL)
				to_chat(user,"Board: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Board: " + span_warning("damaged"))
			else
				to_chat(user,"Board: " + span_warning("missing"))

		if("capacitor")
			if(capacitor == PP_FUNCTIONAL)
				to_chat(user,"Capacitors: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Capacitors: " + span_warning("damaged"))
			else
				to_chat(user,"Capacitors: " + span_warning("missing"))

		if("projector")
			if(projector == PP_FUNCTIONAL)
				to_chat(user,"Projectors: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Projectors: " + span_warning("damaged"))
			else
				to_chat(user,"Projectors: " + span_warning("missing"))

		if("emitter")
			if(emitter == PP_FUNCTIONAL)
				to_chat(user,"Emitters: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Emitters: " + span_warning("damaged"))
			else
				to_chat(user,"Emitters: " + span_warning("missing"))

		if("speech synthesizer")
			if(speech_synthesizer == PP_FUNCTIONAL)
				to_chat(user,"Speech Synthesizer: " + span_notice("functional"))
			else if(speech_synthesizer == PP_BROKEN)
				to_chat(user,"Speech Synthesizer: " + span_warning("damaged"))
			else
				to_chat(user,"Speech Synthesizer: " + span_warning("missing"))
	return OP_OK

MSG_DEF_SELF(paicard/remove_first, span_warning("You would need to remove the installed %I% first!"))

/obj/item/paicard/proc/can_open_panel(datum/act/op/A) /*returns: path*/
	return (!panel_open && pai) ? null : /datum/msg/req_failed

/obj/item/paicard/proc/panel_opened(datum/act/op/A) as null
	set_panel_open(TRUE)
	act_message(A.actor, src, others = span_warning("%U% opened %T%'s maintenance panel."))
	play_sfx(src, SFX_ITEMS_SCREWDRIVER)

/obj/item/paicard/proc/cell_missing(datum/act/op/A) /*returns: path*/
	return cell == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/processor_missing(datum/act/op/A) /*returns: path*/
	return processor == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/board_missing(datum/act/op/A) /*returns: path*/
	return board == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/capacitor_missing(datum/act/op/A) /*returns: path*/
	return capacitor == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/projector_missing(datum/act/op/A) /*returns: path*/
	return projector == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/emitter_missing(datum/act/op/A) /*returns: path*/
	return emitter == PP_MISSING ? null : /datum/msg/paicard/remove_first

/obj/item/paicard/proc/synthesizer_missing(datum/act/op/A) /*returns: path*/
	return speech_synthesizer == PP_MISSING ? null : /datum/msg/paicard/remove_first

/// The part goes into the card: false when the held part could not be taken.
/obj/item/paicard/proc/part_installed(datum/act/op/A) as num
	var/obj/item/I = A.held
	var/part_name = "\the [I]"
	if(!consume(I, A.actor))
		return FALSE
	act_message(A.actor, src, MSG_SELF(span_notice("You install [part_name] into %T%.")), MSG_OTHERS(span_notice("%U% installs [part_name] into %T%.")))
	return TRUE

/obj/item/paicard/proc/install_cell(datum/act/op/A) as null
	if(part_installed(A))
		set_cell(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_processor(datum/act/op/A) as null
	if(part_installed(A))
		set_processor(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_board(datum/act/op/A) as null
	if(part_installed(A))
		set_board(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_capacitor(datum/act/op/A) as null
	if(part_installed(A))
		set_capacitor(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_projector(datum/act/op/A) as null
	if(part_installed(A))
		set_projector(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_emitter(datum/act/op/A) as null
	if(part_installed(A))
		set_emitter(PP_FUNCTIONAL)

/obj/item/paicard/proc/install_synthesizer(datum/act/op/A) as null
	if(part_installed(A))
		set_speech_synthesizer(PP_FUNCTIONAL)

/// Old attack_self: the card's window, or (panel open) take out the part chosen, after a moment.
/obj/item/paicard/proc/interaction_self(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!panel_open)
		tgui_interact(user)
		return OP_OK
	var/datum/request/R = A.answer
	if(!R?.value)
		return OP_OK
	attack_self_timed_done(user, R.value)
	return OP_OK

/// Taking a part out takes a moment once one is chosen.
/obj/item/paicard/proc/remove_time(datum/act/op/A) as num
	return panel_open && A.answer?.value ? 3 SECONDS : 0

/obj/item/paicard/proc/remove_started(datum/act/op/A) as null
	play_sfx(src, SFX_ITEMS_PICKUP_COMPONENT, volume = 0)

/obj/item/paicard/proc/panel_is_open(datum/act/op/A) as num
	return panel_open

/// The parts still in the card.
/obj/item/paicard/proc/removable_parts(datum/act/op/A) as /list /*returns: list(text)*/
	. = list()
	if(cell != PP_MISSING)
		. |= "cell"
	if(processor != PP_MISSING)
		. |= "processor"
	if(board != PP_MISSING)
		. |= "board"
	if(capacitor != PP_MISSING)
		. |= "capacitor"
	if(projector != PP_MISSING)
		. |= "projector"
	if(emitter != PP_MISSING)
		. |= "emitter"
	if(speech_synthesizer != PP_MISSING)
		. |= "speech synthesizer"

/// An ID held to the card: asked only while the pAI accepts access changes.
/obj/item/paicard/proc/asks_id_access(datum/act/op/A) as num
	return A.held?.GetID() && pai && pai.idaccessible == 1

/obj/item/paicard/proc/id_access_question(datum/act/op/A) as text
	return "Do you wish to add access to [src] or remove access from [src]?"

/obj/item/paicard/proc/id_access_chosen(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	var/obj/item/card/id/ID = I?.GetID()
	if(!ID || !pai)
		return OP_DECLINE
	if(pai.idaccessible == 0)
		to_chat(user, span_notice("[src] is not accepting access modifications at this time."))
		return OP_OK
	if(pai.idaccessible != 1)
		return OP_DECLINE
	var/datum/request/R = A.answer
	switch(R?.value)
		if("Add Access")
			pai.idcard.include_access(ID.access)
			to_chat(user, span_notice("You add the access from the [I] to [src]."))
		if("Remove Access")
			pai.idcard.set_access(list())
			to_chat(user, span_notice("You remove the access from [src]."))
	return OP_OK

/obj/item/paicard/proc/attack_self_timed_done(mob/user, choice) as null
	switch(choice)
		if("cell")
			if(cell == PP_FUNCTIONAL)
				new /obj/item/paiparts/cell(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_cell(PP_MISSING)
		if("processor")
			if(processor == PP_FUNCTIONAL)
				new /obj/item/paiparts/processor(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_processor(PP_MISSING)
		if("board")
			if(board == PP_FUNCTIONAL)
				new /obj/item/paiparts/board(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			set_board(PP_MISSING)
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))

		if("capacitor")
			if(capacitor == PP_FUNCTIONAL)
				new /obj/item/paiparts/capacitor(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_capacitor(PP_MISSING)
		if("projector")
			if(projector == PP_FUNCTIONAL)
				new /obj/item/paiparts/projector(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_projector(PP_MISSING)
		if("emitter")
			if(emitter == PP_FUNCTIONAL)
				new /obj/item/paiparts/emitter(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_emitter(PP_MISSING)
		if("speech synthesizer")
			if(speech_synthesizer == PP_FUNCTIONAL)
				new /obj/item/paiparts/speech_synthesizer(get_turf(user))
			else
				new /obj/item/paiparts(get_turf(user))
			act_message(user, src, MSG_SELF(span_warning("You remove \the [choice] from %T%.")), MSG_OTHERS(span_warning("%U% removes \the [choice] from %T%.")))
			set_speech_synthesizer(PP_MISSING)

/obj/item/paicard/proc/death_damage() as null
	var/number = rand(1,4)
	while(number)
		number --
		switch(rand(1,4))
			if(1)
				set_cell(PP_BROKEN)
			if(2)
				set_processor(PP_BROKEN)
			if(3)
				set_board(PP_BROKEN)
			if(4)
				set_capacitor(PP_BROKEN)

/obj/item/paicard/proc/damage_random_component(nonfatal = FALSE as num) as null
	fx_sparks(src, 2)
	if(prob(80) || nonfatal)	//Way more likely to be non-fatal part damage
		switch(rand(1,3))
			if(1)
				set_projector(PP_BROKEN)
			if(2)
				set_emitter(PP_BROKEN)
			if(3)
				set_speech_synthesizer(PP_BROKEN)
	else
		switch(rand(1,4))
			if(1)
				set_cell(PP_BROKEN)
			if(2)
				set_processor(PP_BROKEN)
			if(3)
				set_board(PP_BROKEN)
			if(4)
				set_capacitor(PP_BROKEN)

/obj/item/paicard/proc/is_damage_critical() as num
	if(cell != PP_FUNCTIONAL || processor != PP_FUNCTIONAL || board != PP_FUNCTIONAL || capacitor != PP_FUNCTIONAL)
		return TRUE
	return FALSE

/// Why the card can't be emagged, or null: it needs a pAI (an emagged one is only declined, with nothing said).
/obj/item/paicard/proc/emag_refusal(datum/act/op/A) as /datum/msg/instance
	if(emagged)
		return null
	return pai ? null : msg_reason("Without a pAI inhabiting \the [src] nothing happens.")

/obj/item/paicard/proc/on_emag(datum/act/op/A) as num
	if(!pai || emagged)
		return OP_DECLINE
	var/mob/user = A.actor
	if(user)
		to_chat(user, span_notice("\The [src] buzzes and beeps."))
		play_sfx(src, SFX_MACHINES_BUZZBEEP)
	set_emagged(TRUE)
	// Add tools
	if(has_emag_toolkit)
		rel_set(src, nameof(multitool), new /obj/item/multitool(src))
		rel_set(src, nameof(signaler), new /obj/item/assembly/signaler(src))
	return OP_OK

///////////////////////////////
//////////pAI Parts  //////////
///////////////////////////////
/obj/item/paiparts
	name = "broken pAI component"
	desc = "It's broken scrap from a pAI card!"
	icon = 'icons/obj/paicard.dmi'
	icon_state = "broken"

CAPABILITIES(/obj/item/paiparts)
	configure(item_sounds(pickup = SFX_ITEMS_PICKUP_CARD, drop = SFX_ITEMS_DROP_CARD))
	rolls(ROLL_PIXEL, PIXEL_JITTER(10))

/obj/item/paiparts/cell
	name = "pAI power cell"
	desc = "It's very small and efficient! It powers the pAI!"
	icon_state = "cell"

/obj/item/paiparts/processor
	name = "pAI processor"
	desc = "It's the brain of your computer friend!"
	icon_state = "processor"

/obj/item/paiparts/board
	name = "pAI board"
	desc = "It's the thing all the other parts get attatched to!"
	icon_state = "board"

/obj/item/paiparts/capacitor
	name = "pAI capacitor"
	desc = "It helps regulate power flow!"
	icon_state = "capacitor"

/obj/item/paiparts/projector
	name = "pAI projector"
	desc = "It projects the pAI's form!"
	icon_state = "projector"

/obj/item/paiparts/emitter
	name = "pAI emitter"
	desc = "It emits the fields to help the pAI get around!"
	icon_state = "emitter"

/obj/item/paiparts/speech_synthesizer
	name = "pAI speech synthesizer"
	desc = "It's a little voice box!"
	icon_state = "speech_synthesizer"

///////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
// This adds a var and proc for all machines to take a pAI. (The pAI can't control anything, it's just for RP.)
// You need to add usage of the proc to each machine to actually add support. For an example of this, see code\modules\food\kitchen\microwave.dm
///////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
/obj/machinery
	var/obj/item/paicard/paicard = null

/obj/machinery/proc/insertpai(mob/user, obj/item/paicard/card) as null
	var/mob/living/silicon/pai/AI = card.pai
	if(paicard)
		to_chat(user, span_notice("This bot is already under PAI Control!"))
		return
	if(!istype(card)) // TODO: Add sleevecard support.
		return
	if(!card.pai)
		to_chat(user, span_notice("This card does not currently have a personality!"))
		return
	if(!move_into(src, nameof(src.paicard), card, user))
		return
	AI.reset_perspective(src) // focus this machine
	to_chat(AI, span_notice("Your location is [card.loc].")) // DEBUG. TODO: Make unfolding the chassis trigger an eject.
	name = AI.name
	to_chat(AI, span_notice("You feel a tingle in your circuits as your systems interface with \the [initial(src.name)]."))

/obj/machinery/proc/ejectpai(mob/user) as null
	if(paicard)
		paicard.forceMove(get_turf(src))
		var/mob/living/silicon/pai/AI = paicard.pai
		AI.reset_perspective() // return to the card
		rel_take(src, nameof(paicard))
		name = initial(src.name)
		to_chat(AI, span_notice("You feel a tad claustrophobic as your mind closes back into your card, ejecting from \the [initial(src.name)]."))
		if(user)
			to_chat(user, span_notice("You eject the card from \the [initial(src.name)]."))

///////////////////////////////
//////////pAI Radios//////////
///////////////////////////////
//Thanks heroman!

/obj/item/radio/borg/pai
	name = "integrated radio"
	icon = 'icons/obj/robot_component.dmi' // Cyborgs radio icons should look like the component.
	icon_state = "radio"
	loudspeaker = FALSE

CAPABILITIES(/obj/item/radio/borg/pai)
	without("insert_key")

/obj/item/radio/borg/pai/recalculateChannels()
	if(!istype(loc,/obj/item/paicard))
		return
	var/obj/item/paicard/card = loc
	rel_clear(src, nameof(secure_radio_connections))
	set_channels(list())

	for(var/internal_chan in internal_channels)
		var/ch_name = GLOB.radio_channels_by_freq[internal_chan]
		if(has_channel_access(card.pai, internal_chan))
			add_channels(ch_name)
			set_channels_at(ch_name, 1)
			rel_add(src, nameof(secure_radio_connections), SSradio.add_object(src, GLOB.radiochannels[ch_name],  RADIO_CHAT), ch_name)

/obj/item/paicard/typeb
	name = "personal AI device"
	icon = 'icons/obj/paicard.dmi'

/obj/random/paicard
	name = "personal AI device spawner"
	icon = 'icons/obj/paicard.dmi'
	icon_state = "pai"

CAPABILITIES(/obj/random/paicard)
	loot(table = list(/obj/item/paicard, /obj/item/paicard/typeb))

/obj/item/paicard/digest_act(atom/movable/item_storage = null)
	if(pref_allowed(pai, item_storage, PREF_DIGEST))
		return ..()


