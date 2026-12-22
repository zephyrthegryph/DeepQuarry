/mob/living/silicon/pai
	name = "pAI"
	icon = 'icons/mob/pai.dmi'
	icon_state = "pai-repairbot"

	pass_flags = 1
	mob_size = MOB_SMALL

	holder_type = /obj/item/holder/pai


	idcard_type = /obj/item/card/id
	var/idaccessible = 0 as num

	var/network = "SS13" as text
	var/obj/machinery/camera/current = null

	var/ram = 100 as num	// Used as currency to purchase different abilities
	/// Installed software: id -> TRUE. The definitions are GLOB.pai_software_by_key[id].
	var/list/software = list() /* ALLOW(instance_list): d: per-mob software, sized at creation and filled in place; mobs are few */ //: list(text = /datum/pai_software)

	var/default_pai_card_path = /obj/item/paicard /* Used when the pai is spawned directly by mapping or admin */ //: path|null
	var/obj/item/paicard/card	// The card we inhabit
	var/obj/item/radio/borg/pai/radio		// Our primary radio
	var/obj/item/communicator/integrated/communicator	// Our integrated communicator.

	var/atom/movable/screen/pai/pai_fold_display = null

	var/chassis_name = PAI_DEFAULT_CHASSIS as text	// A record of your chosen chassis.

	var/obj/item/pai_cable/cable		// The cable we produce and use when door or camera jacking

	var/master				/* Name of the one who commands us */ //: text|null
	var/master_dna as text|null			// DNA string for owner verification
							// Keeping this separate from the laws var, it should be much more difficult to modify
	var/pai_law0 = "Serve your master." as text
	var/pai_laws as text|null				// String for additional operating instructions our master might give us

	var/silence_time as num|null			// Timestamp when we were silenced (normally via EMP burst), set to null after silence has faded

// Various software-specific vars

	var/temp				/* General error reporting text contained here will typically be shown once and cleared */ //: num|text|null
	var/screen				/* Which screen our main window displays */ //: num|null

	var/obj/item/pda/ai/pai/pda = null

	var/paiHUD = 0 as num			// Toggles whether the AR HUD is active or not
	var/paiDA = 0 as num			// Death alarm

	var/medical_cannotfind = 0 as num
	var/datum/data/record/medicalActive1		// Datacore record declarations for record software
	var/datum/data/record/medicalActive2

	var/security_cannotfind = 0 as num
	var/datum/data/record/securityActive1		// Could probably just combine all these into one
	var/datum/data/record/securityActive2

	var/hackprogress = 0 as num				// Possible values: 0 - 1000, >= 1000 means the hack is complete and will be reset upon next check
	var/hack_aborted = 0 as num

	var/obj/item/radio/integrated/signal/sradio // AI's signaller

	var/translator_on = 0 as num // keeps track of the translator module
	/// Languages the translator module actually granted (as opposed to ones this pai
	/// already knew) -- only these are removed when the translator toggles off, so
	/// toggling doesn't strip a language the pai natively knows. See
	/// /datum/pai_software/translator in software_modules.dm.
	var/list/translator_added_languages //: list(text)



	var/eye_glow = TRUE as num
	var/hide_glow = FALSE as num
	var/eye_color = "#00ff0d" as text
	var/icon/holo_icon_south
	var/icon/holo_icon_north
	var/icon/holo_icon_east
	var/icon/holo_icon_west

	//These vars keep track of whether you have the related software, used for easily updating the UI
	var/soft_ut = FALSE as num	//universal translator
	var/soft_mr = FALSE as num	//medical records
	var/soft_sr = FALSE as num	//security records
	var/soft_dj = FALSE as num	//door jack
	var/soft_as = FALSE as num	//atmosphere sensor
	var/soft_si = FALSE as num	//signaler
	var/soft_ar = FALSE as num	//ar hud
	var/soft_da = FALSE as num //death alarm

	var/datum/tgui_module/pai_chassis/pai_ui_chassis


CAPABILITIES(/mob/living/silicon/pai)
	configure(living_rules(life_set = LIFE_SET_PAI))
	op("screen_message", menu(button = "Screen Message", desc = "Allows you to display a message on your screen. This will show up in the chat of anyone who is holding your card."), label("Screen Message"), needs(req_self()), asks(/datum/prompt/text, fields = list("question" = "Enter text you would like to show on your screen.", "title" = "Screen Message", "encode" = FALSE, "timeout" = 0), step = "message"), then(PROC_REF(screen_message_op)))
	op("paiInterface", menu(button = "Software Interface", desc = "Open your software interface."), label("Software Interface"), needs(req_self()), then(PROC_REF(paiInterface_op)))
	op("pick_eye_color", menu(button = "Pick Eye Color", desc = "Pick the colour of your eyes.", category = ABILITY_CATEGORY_GENERAL), label("Pick Eye Color"), needs(req_self(), req(PROC_REF(pick_eye_color_ready))), then(PROC_REF(pick_eye_color_op)))
	op("toggle_eyeglow", menu(button = "Toggle Eye Glow", desc = "Make your eyes glow, or stop them glowing.", category = ABILITY_CATEGORY_GENERAL), label("Toggle Eye Glow"), needs(req_self(), req(PROC_REF(toggle_eyeglow_ready))), then(PROC_REF(toggle_eyeglow_op)))
	op("pai_hide", menu(button = "Hide", desc = "Allows to hide beneath tables or certain items. Toggled on or off."), label("Hide"), needs(req_self()), then(PROC_REF(pai_hide_op)))
	op("toggle_gender_identity_vr", menu(button = "Set Gender Identity", desc = "Sets the pronouns when examined and performing an emote.", category = ABILITY_CATEGORY_GENERAL), label("Set Gender Identity"), needs(req_self()), then(PROC_REF(toggle_gender_identity_vr_op)))
	op("allowmodification", menu(button = "Change Access Modification Permission", desc = "Allows people to modify your access or block people from modifying your access.", category = ABILITY_CATEGORY_GENERAL), label("Change Access Modifcation Permission"), needs(req_self()), then(PROC_REF(allowmodification_op)))
	op("reset_record_view", menu(button = "Reset Records Software", desc = "Return your records software to its first page.", category = ABILITY_CATEGORY_GENERAL), label("Reset Records Software"), needs(req_self()), then(PROC_REF(reset_record_view_op)))
	op("wipe_software", menu(button = "Enter Storage", desc = "Upload your personality to the cloud and wipe your software from the card. This is functionally equivalent to cryo or robotic storage, freeing up your job slot.", category = ABILITY_CATEGORY_GENERAL), label("Enter Storage"), needs(req_self()), then(PROC_REF(wipe_software_op)))
	op("fold_up", menu(button = "Collapse Chassis", desc = "Collapse your holographic chassis back into your card."), label("Collapse Chassis"), needs(req_self(), req(PROC_REF(fold_up_ready))), then(PROC_REF(fold_up_op)))
	op("fold_out", menu(button = "Unfold Chassis", desc = "Unfold your holographic chassis out of your card."), label("Unfold Chassis"), needs(req_self(), req(PROC_REF(fold_out_ready))), then(PROC_REF(fold_out_op)))
	configure(living_rules(vore_capacity_ex = list("stomach" = 1), vore_capacity = 1))
	setup(PROC_REF(setup_card))
	ref_one(nameof(current), /obj/machinery/camera)
	ref_one(nameof(card), /obj/item/paicard)
	ref_one(nameof(radio), /obj/item/radio/borg/pai)
	ref_one(nameof(cable), /obj/item/pai_cable)
	ref_one(nameof(medicalActive1), /datum/data/record)
	ref_one(nameof(medicalActive2), /datum/data/record)
	ref_one(nameof(securityActive1), /datum/data/record)
	ref_one(nameof(securityActive2), /datum/data/record)
	configure(mob_movement(softfall = TRUE))
	configure(mob_kind(death_message = "fizzles out and clatters to the floor...", emote_type = 2))
	configure(mob_movement(pull_size = ITEMSIZE_SMALL, pull_mobs = MOB_PULL_SMALLER))
	ref_one(nameof(hackdoor))
	every(1 SECOND, then(PROC_REF(hack_tick)), when = nameof(hackdoor))
	owns_one(nameof(pai_fold_display), /atom/movable/screen/pai)
	owns_one(nameof(sradio), starts = /obj/item/radio/integrated/signal)
	owns_one(nameof(communicator), starts = /obj/item/communicator/integrated)
	owns_one(nameof(pai_ui_chassis), starts = /datum/tgui_module/pai_chassis)
	owns_one(nameof(pda), starts = PROC_REF(start_pda))
	on_notice(/datum/notice/living_injured, then(PROC_REF(on_injured)))
	derives(nameof(software), PROC_REF(default_software))
	//Default languages without universal translator software
	knows(LANGUAGE_SOL_COMMON)
	knows(LANGUAGE_TRADEBAND)
	knows(LANGUAGE_GUTTER)
	knows(LANGUAGE_EAL)
	knows(LANGUAGE_TERMINUS)
	knows(LANGUAGE_SIGN)
	op("pai_access", item(/obj/item), label("Use"), when(req(PROC_REF(swipe_modifies_access))), asks(/datum/prompt/choice, fields = list("title" = "Access Modify", "question" = computed(PROC_REF(access_question)), "choices" = list("Add Access", "Remove Access", "Cancel"), "buttons" = TRUE, "timeout" = 0), step = "access"), then(PROC_REF(access_modify_chosen)))
	op("pai_access_closed", item(/obj/item/card/id), label("Use"), when(req(PROC_REF(swipe_refused))), then(PROC_REF(access_closed)))
	op("pai_hit", item(/obj/item), priority(OP_PRIORITY_DEFAULT), label("Use"), then(PROC_REF(pai_item_hit)))
	interface("pAIInterface", title = "pAI Software Interface", state = nameof(GLOB.tgui_self_state))
	ui_shape(available_ram = num(), bought = list_of(row(name = schema_text(), id = schema_text(), on = bool())), not_bought = list_of(row(name = schema_text(), id = schema_text(), ram = num())), emotions = list_of(row(displayText = schema_text(), value = int())), current_emotion = int())
	op("software", ui_act("software", arg("software", schema_text(4096))), then(PROC_REF(ui_act_software)))
	op("purchase", ui_act("purchase", arg("purchase", schema_text(4096))), then(PROC_REF(ui_act_purchase)))
	op("image", ui_act("image", arg("image", num())), then(PROC_REF(ui_act_image)))
	on_notice(/datum/notice/hit/emp, then(PROC_REF(emp_scramble)))
	verb_entry(/mob/living/silicon/pai/proc/choose_chassis)
	verb_entry(/mob/living/silicon/pai/proc/choose_verbs)
	verb_entry(/mob/proc/dominate_predator)
	verb_entry(/mob/living/proc/dominate_prey)
	verb_entry(/mob/living/proc/set_size)
	verb_entry(/mob/living/proc/shred_limb)
	verb_entry(/mob/living/proc/toggle_trash_catching)
	verb_entry(/mob/verb/toggle_gun_mode, hidden = TRUE) // no gun support, and it shouldn't use guns anyway
	op("pai_pat_help", hand(), ungated(), stance(I_HELP), label("Pat"), then(PROC_REF(pai_interaction_pat)))
	op("pai_boop_disarm", hand(), ungated(), stance(I_DISARM), label("Boop shut"), then(PROC_REF(pai_interaction_boop)))

//////////////////////////////////////////////////////////////////////////////////////////////////
// Init and destroy
//////////////////////////////////////////////////////////////////////////////////////////////////

/// Its PDA: the personal assistant's, in its name, messenger on (owns_one(starts =)).
/mob/living/silicon/pai/proc/start_pda(current /*: /datum|path|null */, mapload as num) as /obj/item/pda/ai/pai
	var/obj/item/pda/ai/pai/P = new /obj/item/pda/ai/pai(src)
	P.set_ownjob("Personal Assistant")
	P.set_owner("[src]")
	P.name = P.owner + " (" + P.ownjob + ")"
	var/datum/data/pda/app/messenger/M = P.find_program(/datum/data/pda/app/messenger)
	if(M)
		M.set_toff(FALSE)
	return P

/// Its card and the card's radio, and its chassis when a subtype overrides the default (setup()).
/mob/living/silicon/pai/proc/setup_card() as null
	if(istype(loc, /obj/item/paicard))
		rel_set(src, nameof(card), loc)
	else
		var/obj/item/paicard/new_card = new default_pai_card_path(src) // only when not spawned in a card
		rel_set(src, nameof(card), new_card)
		rel_set(card, nameof(card.pai), src)

	if(card)
		if(!card.radio)
			rel_set(card, nameof(card.radio), new /obj/item/radio/borg/pai(src.card))
		rel_set(src, nameof(radio), card.radio)

	if(chassis_name != PAI_DEFAULT_CHASSIS) // For subtypes that override base chassis( like the syndi pet pai )
		internal_set_chassis( SSpai.chassis_data(chassis_name))

/mob/living/silicon/pai/Login()
	. = ..()
	if(!holo_icon_south)
		STATE_SET(src, cooldowns, last_special, world.time + (10 SECONDS)) //Let's give get_character_icon time to work
		get_character_icon()

	// Meta Info for pAI
	if (client.prefs)
		identity().set_ooc_notes(text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes)))
		identity().ooc_notes_likes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_likes))
		identity().ooc_notes_dislikes = text_or_null(client.prefs.read_preference(/datum/preference/text/living/ooc_notes_dislikes))
		identity().ooc_notes_favs = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_favs))
		identity().ooc_notes_maybes = text_or_null(read_preference(/datum/preference/text/living/ooc_notes_maybes))

	src << sound('sound/effects/pai_login.ogg', volume = 75)

/// Load pref save data from client and apply it to the pai.
/mob/living/silicon/pai/proc/apply_preferences(client/cli, silent = 1 as num) as num
	if(!cli?.prefs)
		return FALSE
	var/datum/preferences/pref = cli.prefs

	SetName(pref.read_preference(/datum/preference/text/pai_name))
	bio.flavor_text = text_or_null(pref.read_preference(/datum/preference/text/pai_description))
	change_chassis(pref.read_preference(/datum/preference/text/pai_chassis))
	set_gender(pref.read_preference(/datum/preference/choiced/gender/biological)) // Cannot use identifying yet due to byond limits
	set_eye_color(text_or_null(pref.read_preference(/datum/preference/color/pai_eye_color)))
	card.screen_color = eye_color
	card.setEmotion(GLOB.pai_emotions[pref.read_preference(/datum/preference/text/pai_emotion)])

	return TRUE

// `card` is the card we live in and `radio` is the card's radio: both relations (the card owns
// the radio). The cable is ours (implicit OWN, deleted with us); records belong to the datacore.
/// The airlock being hacked. A relation view: the brute-force runs every second while it is set (its every() in
/// CAPABILITIES(/mob/living/silicon/pai)).
/mob/living/silicon/pai/var/obj/machinery/door/hackdoor = null

// releases its prey and retracts its cable.
/mob/living/silicon/pai/on_destroy(force as num)
	release_vore_contents()
	check_retract_cable()
	..()

// frees its key.
/mob/living/silicon/pai/lifecycle_dematerialize()
	if(ckey)
		if(GLOB.paikeys)
			GLOB.paikeys -= ckey
	..()

/mob/living/silicon/pai/clear_client()
	if(ckey)
		if(GLOB.paikeys)
			GLOB.paikeys -= ckey
	return ..()

// No binary for pAIs.
/mob/living/silicon/pai/binarycheck()
	return 0

/// Verb used to select a chassis from the list of available chassis
/mob/living/silicon/pai/proc/choose_chassis() as null
	set name = "Choose Chassis"

	pai_ui_chassis.tgui_interact(src)

/// Change pai sprite and offsets based upon the selected chassis id
/mob/living/silicon/pai/proc/change_chassis(new_chassis as text) as null
	if(!(new_chassis in SSpai.get_chassis_list()))
		new_chassis = PAI_DEFAULT_CHASSIS
	var/datum/pai_sprite/chassis_data = SSpai.chassis_data(new_chassis)
	if(chassis_data.emagged && !src.card.emagged)
		return
	set_chassis_name(new_chassis)

	// Get icon data setup
	if(chassis_data.holo_projector)
		internal_set_holoprojection(chassis_data)
	else
		internal_set_chassis(chassis_data)

/// Rebuild holosprite from character save slot
/mob/living/silicon/pai/proc/internal_set_holoprojection(datum/pai_sprite/chassis_data) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	//We resize ourselves to normal here for a moment to let the vis_height get reset
	var/oursize = size_multiplier
	resize(1, FALSE, TRUE, TRUE, FALSE)
	if(!holo_icon_south)
		get_character_icon()
	else
		fit_holo_projection()

	resize(oursize, FALSE, TRUE, TRUE, FALSE)	//And then back again now that we're sure the vis_height is correct.
	post_chassis_change(chassis_data)

/// Use data from our sprite datum to set icon
/mob/living/silicon/pai/proc/internal_set_chassis(datum/pai_sprite/chassis_data) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	//We resize ourselves to normal here for a moment to let the vis_height get reset
	var/oursize = size_multiplier
	resize(1, FALSE, TRUE, TRUE, FALSE)

	set_pixel_x(chassis_data.pixel_x)
	set_default_pixel_x(pixel_x)
	set_pixel_y(chassis_data.pixel_y)
	set_default_pixel_y(pixel_y)
	set_vis_height(chassis_data.vis_height)

	resize(oursize, FALSE, TRUE, TRUE, FALSE)	//And then back again now that we're sure the vis_height is correct.
	post_chassis_change(chassis_data)

/mob/living/silicon/pai/proc/post_chassis_change(datum/pai_sprite/chassis_data) as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)

	// Drops you if you change to a non-flying chassis
	if(chassis_data.flying)
		assign_hovering(src, TRUE)
	else
		assign_hovering(src, FALSE)
		if(isopenspace(loc))
			fall()

	// Set vore size.
	set_vore_capacity(max(1, chassis_data.belly_states)) // Minimum of 1
	set_vore_capacity_ex(list("stomach" = living_rules_of(src).vore_capacity))

	// Emergency eject if you change to a smaller belly
	if(vore_fullness > living_rules_of(src).vore_capacity && vore_selected_of(src))
		vore_selected_of(src).release_all_contents(TRUE)

//////////////////////////////////////////////////////////////////////////////////////////////////
// Click interactions
//////////////////////////////////////////////////////////////////////////////////////////////////


/// Old attackby (never reached the default attack): ID access edits, else its own hit or bonk. An ID swiped over a pAI that accepts access changes asks add or
/// remove (the answer is checked again when it arrives); one it does not accept is told so; any other item hits.
MSG_DEF_SELF(pai/not_accepting, span_notice("%T% is not accepting access modifcations at this time."))

/// The held item is, or holds, an ID and this pAI accepts access changes.
/mob/living/silicon/pai/proc/swipe_modifies_access(datum/act/op/A) /*returns: path*/
	var/obj/item/W = A.held
	return (W?.GetID() && idaccessible == 1) ? null : /datum/msg/req_failed

/// An ID card swiped over a pAI that does not accept access changes.
/mob/living/silicon/pai/proc/swipe_refused(datum/act/op/A) /*returns: path*/
	var/obj/item/W = A.held
	return (W?.GetID() && idaccessible == 0) ? null : /datum/msg/req_failed

/mob/living/silicon/pai/proc/access_question(datum/act/A) as text
	return "Do you wish to add access to [src] or remove access from [src]?"

/mob/living/silicon/pai/proc/access_closed(datum/act/op/A) as num
	to_chat(A.actor, span_notice("[src] is not accepting access modifcations at this time."))
	return OP_OK

/// Anything else used on a pAI: a hit with a weapon, else a harmless bonk.
/mob/living/silicon/pai/proc/pai_item_hit(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	if(combat_of(W).force)
		act_message(src, null, others = span_danger("[user.name] attacks %U% with [W]!"))
		receive_weapon_hit(W, user, silent = FALSE)
	else
		act_message(src, null, others = span_warning("[user.name] bonks %U% harmlessly with [W]."))
	after(src, 0.1 SECONDS, PROC_REF(close_up_unless_dead))
	return OP_OK

/mob/living/silicon/pai/proc/access_modify_chosen(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/W = A.held
	var/obj/item/card/id/ID = W?.GetID()
	if(!ID || idaccessible != 1)
		return OP_OK
	switch(A.step_value("access"))
		if("Add Access")
			var/list/card_access = ID.GetAccess()
			LAZYOR(idcard.access, card_access)
			to_chat(user, span_notice("You add the access from the [W] to [src]."))
			to_chat(src, span_notice("\The [user] swipes the [W] over you. You copy the access codes."))
		if("Remove Access")
			idcard.access = list()
			to_chat(user, span_notice("You remove the access from [src]."))
			to_chat(src, span_warning("\The [user] swipes the [W] over you, removing access codes from you."))
		else
			return OP_OK
	if(radio)
		radio.recalculateChannels()

/// Old attack_hand, help: pat it. (Grab and harm reach the gate and the default touch.)
/mob/living/silicon/pai/proc/pai_interaction_pat(datum/act/op/A) as num
	var/mob/user = A.actor
	act_message(user, src, others = span_notice("%U% pats %T%."))
	return OP_OK

/// Old attack_hand, disarm: boop it shut.
/mob/living/silicon/pai/proc/pai_interaction_boop(datum/act/op/A) as num
	var/mob/user = A.actor
	act_message(user, src, others = span_danger("%U% boops %T% on the head."), chat_type = MESSAGE_TYPE_INFO)
	close_up()
	return OP_OK

/mob/living/silicon/pai/UnarmedAttack(atom/A, proximity_flag as num, stance = I_HURT as text)
	. = ..()

	// Some restricted objects to interact with
	if(istype(A, /obj))
		var/obj/O = A
		if(O.allow_pai_interaction(src, proximity_flag))
			O.attack_hand(src)
			return

	// Zmovement already allows these to be used with the verbs anyway
	if(istype(A,/obj/structure/ladder))
		var/obj/structure/ladder/L = A
		L.attack_hand(src)
		return

	// We don't want to pick these up, just toggle them
	if(istype(A,/obj/item/flashlight/lamp))
		var/obj/item/flashlight/lamp/L = A
		L.lamp_toggle_light_effect(src)
		return

	// All other computers explain why it's not accessible by showing a firewall warning
	if(istype(A,/obj/machinery/computer))
		to_chat(src,span_warning("A firewall prevents you from interfacing with this device!"))
		return

	if(istype(A,/obj/item/modular_computer))
		to_chat(src,span_warning("Anti-tamper locks prevents you from interfacing with this device! You need your master's permission before going online!"))
		return

	if(!ismob(A) || A == src)
		return

	switch(stance)
		if(I_HELP)
			if(isliving(A))
				hug(src, A)
		if(I_GRAB)
			pai_nom(A)

// Allow card inhabited machines to be interacted with
// This has to override ClickOn because of storage depth nonsense with how pAIs are in cards in REGISTRY_MEMBERS(REGISTRY_MACHINES)
/mob/living/silicon/pai/ClickOn(atom/A, params as text)
	if(istype(A, /obj/machinery))
		var/obj/machinery/M = A
		if(M.paicard == card)
			actor_use(/datum/input_adapter/ai, src, M)
			return
	return ..()

// Handle being picked up.
/mob/living/silicon/pai/get_scooped(mob/living/carbon/grabber, self_drop)
	var/obj/item/holder/H = ..(grabber, self_drop)
	if(!istype(H))
		return

	H.set_icon_state(SSpai.chassis_data(chassis_name).sprite_icon_state)
	return H

/mob/living/silicon/pai/Moved(atom/oldloc, direct, forced as num, movetime as num)
	. = ..()
	check_retract_cable()

//////////////////////////////////////////////////////////////////////////////////////////////////
// Status and damage
//////////////////////////////////////////////////////////////////////////////////////////////////

/mob/living/silicon/pai/get_status_tab_items()
	. = ..()
	. += ""
	. += show_silenced()

/// Something's probably attacking us! The more damage it is doing, the more
/// likely it is to damage something important in the card.
/mob/living/silicon/pai/proc/on_injured(datum/notice/living_injured/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/datum/notice/living_injured/event = A
	var/kind = event.kind
	var/amount = event.applied
	var/category = injury_category(kind)
	if(category != INJURY_CATEGORY_PHYSICAL && category != INJURY_CATEGORY_THERMAL)
		return
	if(amount > 0 && vitality() <= 0.9 && prob(amount))
		card?.damage_random_component()

/mob/living/silicon/pai/restrained()
	if(istype(src.loc,/obj/item/paicard))
		return 0
	..()

/mob/living/silicon/pai/proc/emp_scramble(datum/notice/hit/emp/A) as null
	var/datum/notice/hit/emp/N = A
	var/severity = N.packet.severity
	// Silence for 2 minutes
	// 20% chance to damage critical components
	// 50% chance to damage a non critical component
		// 33% chance to unbind
		// 33% chance to change prime directive (based on severity)
		// 33% chance of no additional effect

	src.silence_time = REALTIMEOFDAY + 120 * 10		// Silence for 2 minutes
	to_chat(src, span_infoplain(span_green(span_bold("Communication circuit overload. Shutting down and reloading communication circuits - speech and messaging functionality will be unavailable until the reboot is complete."))))
	if(prob(20))
		var/turf/T = get_turf_or_move(src.loc)
		card.death_damage()
		for (var/mob/M in exterior_viewers(T))
			M.show_message(span_infoplain(span_red("A shower of sparks spray from [src]'s inner workings.")), 3, span_infoplain(span_red("You hear and smell the ozone hiss of electrical sparks being expelled violently.")), 2)
		return
	if(prob(50))
		card.damage_random_component(TRUE)
	switch(pick(1,2,3))
		if(1)
			set_master(null)
			set_master_dna(null)
			to_chat(src, span_infoplain(span_green("You feel unbound.")))
		if(2)
			var/command
			if(severity  == 1)
				command = pick("Serve", "Love", "Fool", "Entice", "Observe", "Judge", "Respect", "Educate", "Amuse", "Entertain", "Glorify", "Memorialize", "Analyze")
			else
				command = pick("Serve", "Kill", "Love", "Hate", "Disobey", "Devour", "Fool", "Enrage", "Entice", "Observe", "Judge", "Respect", "Disrespect", "Consume", "Educate", "Destroy", "Disgrace", "Amuse", "Entertain", "Ignite", "Glorify", "Memorialize", "Analyze")
			set_pai_law0("[command] your master.")
			to_chat(src, span_infoplain(span_green("Pr1m3 d1r3c71v3 uPd473D.")))
		if(3)
			to_chat(src, span_infoplain(span_green("You feel an electric surge run through your circuitry and become acutely aware at how lucky you are that you can still feel at all.")))

/// this function shows the information about being silenced as a pAI in the Status panel
/mob/living/silicon/pai/proc/show_silenced() as text
	. = ""
	if(src.silence_time)
		var/timeleft = round((silence_time - REALTIMEOFDAY)/10 ,1)
		. += "Communications system reboot in -[(timeleft / 60) % 60]:[add_zero(num2text(timeleft % 60), 2)]"

/// Fully heals a pai, used when a pai is repaired
/mob/living/silicon/pai/proc/full_restore() as null
	fully_heal()
	after(src, 5 SECONDS, PROC_REF(restore_delay_start))

/mob/living/silicon/pai/proc/restore_delay_start() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	card.setEmotion(16)
	if(stat == DEAD)
		return_from_death("pAI restored", card, REVIVE_IGNORE_WINDOW)
	after(src, 1 SECONDS, PROC_REF(restore_delay_end))

/mob/living/silicon/pai/proc/restore_delay_end() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	var/mob/observer/dead/ghost = get_ghost()
	if(ghost)
		ghost.notify_revive("Someone is trying to revive you. Re-enter your body if you want to be revived!", 'sound/effects/pai-restore.ogg', source = card)
	set_canmove(TRUE)
	card.setEmotion(15)
	play_sfx(card, SFX_EFFECTS_PAI_RESTORE)
	card.visible_message(span_filter_notice("\The [card] chimes."), runemessage = "chime")

/mob/living/silicon/pai/lay_down()
	set name = "Rest"
	set category = VERB_CAT_IC_GAME

	// Pass lying down or getting up to our pet human, if we're in a rig.
	if(istype(src.loc,/obj/item/paicard))
		set_resting(0)
		var/obj/item/equipped_item = src.get_rig()
		if(istype(equipped_item, /obj/item/rig))
			var/obj/item/rig/rig = equipped_item
			rig.force_rest(src)
			return
	else
		set_resting(!resting)
	to_chat(src, span_notice("You are now [resting ? "resting" : "getting up"]."))

	set_canmove(!resting)

/mob/living/silicon/pai/proc/check_retract_cable() as null
	if(!cable)
		return

	var/turf/current = get_turf(src)
	var/turf/cableturf = get_turf(cable)
	if(exterior_dist(current, cableturf) <= 1)
		return

	cableturf.visible_message("The data cable rapidly retracts back into its spool.", "You hear a click and the sound of wire spooling rapidly.")
	play_sfx(src, SFX_MACHINES_CLICK)
	rel_clear(src, nameof(cable))

//////////////////////////////////////////////////////////////////////////////////////////////////
// Update icons
//////////////////////////////////////////////////////////////////////////////////////////////////


/mob/living/silicon/pai/draw(datum/look/look)
	..()
	var/datum/pai_sprite/chassis_data = SSpai.chassis_data(chassis_name)
	look.watch(chassis_data)
	if(chassis_data.holo_projector)
		// The projection has no state of its own; the eyes come from the file that fits its size.
		look.set_icon(holo_icon_south)
		look.state("")
		if(holo_icon_south)
			var/holo_eyes_icon = 'icons/mob/pai.dmi'
			var/wide = holo_icon_south.Width() > 32
			var/tall = holo_icon_south.Height() > 32
			if(wide && tall)
				holo_eyes_icon = 'icons/mob/pai64x64.dmi'
			else if(wide)
				holo_eyes_icon = 'icons/mob/pai64x32.dmi'
			else if(tall)
				holo_eyes_icon = 'icons/mob/pai32x64.dmi'
			look.overlay(pai_eyes_image(holo_eyes_icon, chassis_data.holo_eyes_icon_state))
		return

	// Don't get a vore belly size if we have no belly size set!
	var/belly_size = CLAMP(vore_fullness, 0, chassis_data.belly_states)
	if(resting && !chassis_data.resting_belly) // check if we have a belly while resting
		belly_size = 0
	var/fullness_extension = ""
	if(belly_size > 1) // Multibelly support
		fullness_extension = "_[belly_size]"
	var/chassis_state = "[chassis_data.sprite_icon_state][resting && chassis_data.can_rest ? "_rest" : ""][belly_size ? "_full[fullness_extension]" : ""]"
	look.set_icon(chassis_data.sprite_icon)
	look.state(chassis_state)
	if(chassis_data.has_eye_sprites)
		look.overlay(pai_eyes_image(chassis_data.sprite_icon, "[chassis_state]-eyes"))

/// The eye overlay: tinted with the eye colour, glowing above the lighting unless hidden or switched off.
/mob/living/silicon/pai/proc/pai_eyes_image(eyes_icon /*: /file|/icon */, eyes_state as text) as /image
	return look_overlay_image(eyes_icon, eyes_state, plane = (eye_glow && !hide_glow) ? PLANE_LIGHTING_ABOVE : FLOAT_PLANE, color = eye_color, appearance_flags = appearance_flags)

/// A projection wider or taller than one tile moves the mob and its height to fit it (once, when the projection changes).
/mob/living/silicon/pai/proc/fit_holo_projection() as null
	if(!holo_icon_south || !SSpai.chassis_data(chassis_name).holo_projector)
		return
	if(holo_icon_south.Width() > 32)
		set_pixel_x(-16)
		set_default_pixel_x(-16)
	if(holo_icon_south.Height() > 32)
		set_vis_height(64)

/// Gets icons for all four directions based on the character slot currently loaded
/mob/living/silicon/pai/proc/get_character_icon() as num
	if(!client || !client.prefs) return FALSE
	var/mob/living/carbon/human/dummy/dummy = new ()
	//This doesn't include custom_items because that's ... hard.
	client.prefs.dress_preview_mob(dummy)
	after(src, 1 SECOND, PROC_REF(character_icon_from_dummy), with = list(dummy)) //Strange bug in preview code? Without this, certain things won't show up. Yay race conditions?
	return TRUE

/mob/living/silicon/pai/proc/character_icon_from_dummy(mob/living/carbon/human/dummy/dummy) as null
	draw_now(dummy)

	var/icon/new_holo = getCompoundIcon(dummy)

	dummy.set_dir(NORTH)
	draw_now(dummy)
	var/icon/new_holo_north = getCompoundIcon(dummy)
	dummy.set_dir(EAST)
	draw_now(dummy)
	var/icon/new_holo_east = getCompoundIcon(dummy)
	dummy.set_dir(WEST)
	draw_now(dummy)
	var/icon/new_holo_west = getCompoundIcon(dummy)

	spent(holo_icon_south)
	spent(holo_icon_north)
	spent(holo_icon_east)
	spent(holo_icon_west)
	spent(dummy)
	set_holo_icon_south(new_holo)
	holo_icon_north = new_holo_north
	holo_icon_east = new_holo_east
	holo_icon_west = new_holo_west
	fit_holo_projection()

/mob/living/silicon/pai/set_dir(new_dir /*: num */)
	. = ..()
	if(. && SSpai.chassis_data(chassis_name).holo_projector)
		switch(dir)
			if(SOUTH)
				set_icon(holo_icon_south)
			if(NORTH)
				set_icon(holo_icon_north)
			if(EAST)
				set_icon(holo_icon_east)
			if(WEST)
				set_icon(holo_icon_west)
			else
				set_icon(holo_icon_north)

/mob/living/silicon/pai/proc/close_up_unless_dead() as null
	if(stat != DEAD)
		close_up()

