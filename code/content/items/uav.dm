#define UAV_OFF 0
#define UAV_ON 1
#define UAV_PAIRING 2
#define UAV_PACKED 3

/obj/item/uav
	name = "recon skimmer"
	desc = "A semi-portable reconnaissance drone that folds into a backpack-sized carrying case."
	icon = 'icons/obj/uav.dmi'
	icon_state = "uav"

	var/obj/item/cell/cell
	var/cell_type = null /* Can put a starting cell here */ //: path /obj/item/cell|null

	density = TRUE //Is dense, but not anchored, so you can swap with it

	max_integrity = 100

	var/power_per_process = 50 as num // About 6.5 minutes of use on a high-cell (10,000)

	var/datum/effect/effect/system/ion_trail_follow/ion_trail

	/// The mobs flying it (ref_many): they hear what the UAV hears and can move it. A deleted mob drops out.
	var/tmp/list/masters //: list(/mob)

	// So you know which is which
	var/nickname = "Unnamed UAV" as text

	// Radial menu
	var/static/image/radial_pickup = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_pickup")
	var/static/image/radial_wrench = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_wrench")
	var/static/image/radial_power = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_power")
	var/static/image/radial_pair = image(icon = 'icons/mob/radial.dmi', icon_state = "radial_pair")

	// Movement cooldown
	COOLDOWN_DECLARE(next_move)

	// Idle shutdown time
	var/no_masters_time = 0 as num

CAPABILITIES(/obj/item/uav)
	cell_grid(w = 1, h = 2, holds = nameof(cell), access = needs(req(PROC_REF(grid_screwdriver_held))))
	configure(item_worn(worn_factors = alist(STAT_ITEM_ENCUMBRANCE = 1.5)))
	configure(atom_rules(light_system = MOVABLE_LIGHT_DIRECTIONAL))
	configure(movable_motion(cone_y = 5))
	setup(PROC_REF(prepare_ion_trail))
	look_glow(GLOW(4, 4, null), when_proc = PROC_REF(is_flying)) // it lights while it flies, whatever put it in that state
	ref_many(nameof(masters), /mob)
	every(2 SECONDS, then(PROC_REF(uav_step)), when_proc = PROC_REF(is_flying))
	owns_one(nameof(cell), /obj/item/cell, starts = nameof(cell_type))
	owns_one(nameof(ion_trail), /datum/effect/effect/system/ion_trail_follow, starts = /datum/effect/effect/system/ion_trail_follow)
	op("use_screwdriver", tool(TOOL_SCREWDRIVER), needs(req(PROC_REF(has_cell), silent = TRUE)), wait(3 SECONDS), then(PROC_REF(screwdriver_used)))
	// packing or unpacking it takes ten seconds beside it (chosen from the handle radial below)
	op("repack", ai(), wait(10 SECONDS), then(PROC_REF(repacked)))
	// the old attack_hand: on the floor, a radial of what to do with it (elsewhere the click declines to the ordinary hand)
	op("handle", hand(), label("Handle"),
		asks(/datum/prompt/choice, fields = list("choices" = computed(PROC_REF(handle_options)), "radial" = TRUE, "autopick_single_option" = TRUE, "timeout" = 0), when_proc = PROC_REF(uav_on_floor)),
		then(PROC_REF(option_chosen)))
	// the old attackby: a pairing computer pairs it, a cell goes in
	op("item", item(/obj/item), label("Use"), then(PROC_REF(interaction_item)))
	// a cell goes into one that has none
	op("insert_cell", item(/obj/item/cell), label("Insert the cell"), when(not(req(PROC_REF(has_cell)))), priority(OP_PRIORITY_PART), wait(3 SECONDS), then(PROC_REF(cell_inserted)))
	// a pen writes its nickname
	op("nickname", inputs(item(/obj/item/pen), item(/obj/item/flashlight/pen)), label("Nickname"), priority(OP_PRIORITY_PART + 1),
		asks(/datum/prompt/text, fields = list("title" = "Nickname", "question" = computed(PROC_REF(nickname_question)), "default" = computed(PROC_REF(current_nickname)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "timeout" = 0)),
		then(PROC_REF(nickname_entered)))

/obj/item/uav/loaded
	cell_type = /obj/item/cell/high

/// Declared setup: prepare ion trail, after its parents initialize.
/obj/item/uav/proc/prepare_ion_trail() as null


	ion_trail.set_up(src)
	ion_trail.stop()


/obj/item/uav/examine(mob/user)
	. = ..()
	if(Adjacent(user))
		. += "It has <i>'[nickname]'</i> scribbled on the side."
	if(!cell)
		. += span_warning("It appears to be missing a power cell.")

	if(get_integrity() <= (max_integrity/4))
		. += span_warning("It looks like it might break at any second!")
	else if(get_integrity() <= (max_integrity/2))
		. += span_warning("It looks pretty beaten up...")

/obj/item/uav/proc/uav_on_floor(datum/act/op/A) as num
	return lies_on_floor(src)

/obj/item/uav/proc/handle_options(datum/act/op/A) as /list /*returns: list(text = /image)*/
	return list(
		"Pick Up" = radial_pickup,
		"(Dis)Assemble" = radial_wrench,
		"Toggle Power" = radial_power,
		"Pairing Mode" = radial_pair)

/obj/item/uav/proc/nickname_question(datum/act/op/A) as text
	return "Enter a nickname for [src]"

/obj/item/uav/proc/current_nickname(datum/act/op/A) as text
	return nickname

/// Old attack_hand: the radial's choice (it has to be on the ground to work with it properly).
/obj/item/uav/proc/option_chosen(datum/act/op/A) as num
	if(!isturf(loc))
		return OP_DECLINE
	var/mob/user = A.actor
	var/datum/request/R = A.answer
	if(!R?.value || user.incapacitated())
		return OP_OK
	switch(R.value)
		// Can pick up when off or packed
		if("Pick Up")
			if(state == UAV_OFF || state == UAV_PACKED)
				// The standard hand pickup (the item's "Pick up" interaction), with all its checks.
				if(isliving(user) && user.Adjacent(src))
					pick_up_by_hand(user)
			else
				to_chat(user,span_warning("Turn [nickname] off or pack it first!"))
		// Can disasemble or reassemble from packed or off (and this one takes time)
		if("(Dis)Assemble")
			var/refusal = transition_refusal(state == UAV_PACKED ? UAV_OFF : UAV_PACKED)
			if(refusal)
				to_chat(user, span_warning(refusal))
			else
				act_message(user, src, MSG_SELF(span_info("You start [state == UAV_PACKED ? "unpacking" : "packing"] [src].")), MSG_OTHERS(span_infoplain(span_bold("%U%") + " starts [state == UAV_PACKED ? "unpacking" : "packing"] [src].")))
				perform_op(user, src, "repack", null, ORIGIN_AI, AUTH_AI | AUTH_PHYSICAL)
		// Can toggle power from on and off
		if("Toggle Power")
			var/refusal = transition_refusal(state == UAV_ON ? UAV_OFF : UAV_ON)
			if(refusal)
				to_chat(user, span_warning(refusal))
			else
				toggle_power(user)
		// Can pair when off
		if("Pairing Mode")
			var/refusal = transition_refusal(state == UAV_PAIRING ? UAV_OFF : UAV_PAIRING)
			if(refusal)
				to_chat(user, span_warning(refusal))
			else
				toggle_pairing(user)
	return OP_OK

/obj/item/uav/proc/repacked(datum/act/op/A) as num
	toggle_packed(A.actor)
	return OP_OK

/// Old attackby.
/obj/item/uav/proc/interaction_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/I = A.held
	if(istype(I, /obj/item/modular_computer) && state == UAV_PAIRING)
		var/obj/item/modular_computer/MC = I
		rel_add(MC, nameof(MC.paired_uavs), src)
		play_sfx(src, SFX_MACHINES_BUTTONBEEP)
		act_message(user, src, others = span_notice("%U% pairs [I] to [nickname]"))
		toggle_pairing()

	else
		return OP_DECLINE
	return OP_PASS

/obj/item/uav/proc/nickname_entered(datum/act/op/A) as num
	var/datum/request/R = A.answer
	if(!R)
		return OP_PASS
	var/mob/user = A.actor
	var/tmp_label = text_or_null(R.value)
	if(length(tmp_label) > 50 || length(tmp_label) < 3)
		to_chat(user, span_notice("The nickname must be between 3 and 50 characters."))
	else
		to_chat(user, span_notice("You scribble your new nickname on the side of [src]."))
		nickname = tmp_label
		desc = initial(desc) + " This one has "  + span_notice("'[nickname]'") + " scribbled on the side."
	return OP_PASS

/obj/item/uav/proc/cell_inserted(datum/act/op/A) as null
	var/obj/item/I = A.held
	var/mob/user = A.actor
	if(cell)
		return
	to_chat(user, span_notice("You insert [I] into [nickname]."))
	play_sfx(src, SFX_ITEMS_DECONSTRUCT)
	power_down()
	move_into(src, nameof(src.cell), I, user)

/// Requirement: a cell is in the drone.
/obj/item/uav/proc/has_cell(datum/act/op/A) /*returns: path*/
	return (!isnull(cell)) ? null : /datum/msg/req_silent

/obj/item/uav/proc/screwdriver_used(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/tool = A.held
	if(!cell)
		return OP_OK
	to_chat(user, span_notice("You remove [cell] from [nickname]."))
	playsound(src, sounds_of(tool).use, 50, 1)
	power_down()
	cell.forceMove(get_turf(src))
	rel_take(src, nameof(cell))

/// Why the drone cannot go from its state to `new_state`, or null when it can. Never prints: the menu choice that asked shows it.
/obj/item/uav/proc/transition_refusal(new_state as num) as text
	switch(state) //Current one
		if(UAV_ON)
			if(new_state == UAV_OFF || new_state == UAV_PACKED)
				return null
		if(UAV_OFF)
			if(new_state == UAV_ON || new_state == UAV_PACKED || new_state == UAV_PAIRING)
				return null
		if(UAV_PAIRING)
			if(new_state == UAV_OFF)
				return null
		if(UAV_PACKED)
			if(new_state == UAV_OFF)
				return null
	return "You can't do that while [nickname] is in this state."

/obj/item/uav/proc/appearance_uav_suffix() as text
	switch(state)
		if(UAV_ON)
			return "_on"
		if(UAV_PACKED)
			return "_packed"
	return ""

/// The look (the draw sweep: from its template and its layers).
/obj/item/uav/draw(datum/look/look)
	..()
	look.state("[initial(icon_state)][appearance_uav_suffix()]")
	if(state == 2)
		look.overlay("uav_pairing")

// "2" is UAV_PAIRING.

/obj/item/uav/var/state = UAV_OFF as num

/// Whether it flies (the every() gate, polled).
/obj/item/uav/proc/is_flying(datum/act/A) as num
	return state == UAV_ON

/// Drains its cell and watches for masters every 2 s while flying.
/obj/item/uav/proc/uav_step(datum/act/timer/A) as null
	if(cell?.use(power_per_process) != power_per_process)
		visible_message(span_warning("[src] sputters and thuds to the ground, inert."))
		play_sfx(src, SFX_ITEMS_DROP_METALBOOTS)
		power_down()
		take_damage(max_integrity*0.25, sound_effect = FALSE) //Lose 25% of your original health

	if(length(masters))
		no_masters_time = 0
	else if(no_masters_time++ > 50)
		power_down()

/obj/item/uav/proc/toggle_pairing() as num
	switch(state)
		if(UAV_PAIRING)
			set_state(UAV_OFF)
			return TRUE
		if(UAV_OFF)
			set_state(UAV_PAIRING)
			return TRUE
	return FALSE

/obj/item/uav/proc/toggle_power() as num
	switch(state)
		if(UAV_OFF)
			power_up()
			return TRUE
		if(UAV_ON)
			power_down()
			return TRUE
	return FALSE

/obj/item/uav/proc/toggle_packed() as num
	if(state == UAV_ON)
		power_down()
	switch(state)
		if(UAV_OFF) //Packing
			set_state(UAV_PACKED)
			set_w_class(ITEMSIZE_LARGE)
			set_worn_factor(STAT_ITEM_ENCUMBRANCE, 0.5)
			set_density(FALSE)
			return TRUE
		if(UAV_PACKED) //Unpacking
			set_state(UAV_OFF)
			set_w_class(ITEMSIZE_HUGE)
			set_worn_factor(STAT_ITEM_ENCUMBRANCE, 1.5)
			set_density(TRUE)
			return TRUE
	return FALSE

/obj/item/uav/proc/power_up() as null
	if(state != UAV_OFF || !isturf(loc))
		return
	if(cell?.use(power_per_process) != power_per_process)
		visible_message(span_warning("[src] sputters and chugs as it tries, and fails, to power up."))
		return

	set_state(UAV_ON)
	start_hover()
	no_masters_time = 0
	visible_message(span_notice("[nickname] buzzes and lifts into the air."))

/obj/item/uav/proc/power_down() as null
	if(state != UAV_ON)
		return

	set_state(UAV_OFF)
	stop_hover()
	clear_masters()
	visible_message(span_notice("[nickname] gracefully settles onto the ground."))

//////////////// Helpers
/obj/item/uav/get_cell()
	return cell

/obj/item/uav/relaymove(mob/user, direction as num, signal = 1 as num)
	if(signal && state == UAV_ON && (user in masters))
		if(COOLDOWN_FINISHED(cooldowns_view(src), next_move))
			COOLDOWN_START(src, next_move, (1 SECOND/signal))
			step(src, direction)
		return TRUE // Even if we couldn't step, we're taking credit for absorbing the move
	return FALSE

/obj/item/uav/proc/get_status_string() as text
	return "[nickname] - [get_x(src)],[get_y(src)],[get_z(src)] - I:[get_integrity()]/[max_integrity] - C:[cell ? "[cell.charge]/[cell.maxcharge]" : "Not Installed"]"

/obj/item/uav/proc/add_master(mob/living/M) as null
	rel_add(src, nameof(masters), M)

/obj/item/uav/proc/remove_master(mob/living/M) as null
	rel_remove(src, nameof(masters), M)

/obj/item/uav/proc/clear_masters() as null
	for(var/mob/living/M as anything in masters?.Copy())
		remove_master(M)

/obj/item/uav/proc/start_hover() as null
	if(!ion_trail.on) //We'll just use this to store if we're floating or not
		ion_trail.start()
		var/amplitude = 2 //maximum displacement from original position
		var/period = 36 //time taken for the mob to go up >> down >> original position, in deciseconds. Should be multiple of 4

		var/top = amplitude
		var/bottom = -amplitude
		var/half_period = period / 2
		var/quarter_period = period / 4

		animate(src, pixel_y = top, time = quarter_period, easing = SINE_EASING | EASE_OUT, loop = -1)		//up
		animate(pixel_y = bottom, time = half_period, easing = SINE_EASING, loop = -1)						//down
		animate(pixel_y = 0, time = quarter_period, easing = SINE_EASING | EASE_IN, loop = -1)			//back

/obj/item/uav/proc/stop_hover() as null
	if(ion_trail.on)
		ion_trail.stop()
		animate(src, pixel_y = 0, time = 5, easing = SINE_EASING | EASE_IN) //halt animation

/obj/item/uav/hear_talk(mob/M, list/message_pieces /*: list(/datum/multilingual_say_piece) */, verb as text)
	var/name_used = M.GetVoice()
	for(var/mob/master as anything in masters)
		var/list/combined = master.combine_message(message_pieces, verb, M)
		var/message = combined["formatted"]
		var/rendered = span_game(span_say(span_italics("UAV received: " + span_name("[name_used]") + " [message]")))
		master.show_message(rendered, 2)

/obj/item/uav/see_emote(mob/living/M, text as text)
	for(var/mob/master as anything in masters)
		var/rendered = span_game(span_say(span_italics("UAV received, " + span_message("[text]"))))
		master.show_message(rendered, 2)

/obj/item/uav/show_message(msg as text, type as num|text, alt as num|text, alt_type as num, chat_type as text)
	for(var/mob/master as anything in masters)
		var/rendered = span_game(span_say(span_italics("UAV received, " + span_message("[msg]"))))
		master.show_message(rendered, type, chat_type = chat_type)

/obj/item/uav/atom_destruction(damage_flag as num|text)
	. = ..()
	die()

/obj/item/uav/proc/die() as null
	visible_message(span_danger("[src] shorts out and explodes!"), chat_type = MESSAGE_TYPE_WARNING)
	power_down()
	var/turf/T = get_turf(src)
	destroyed(src)
	explosion(T, -1, 0, 1, 2) //Not very large

#undef UAV_OFF
#undef UAV_ON
#undef UAV_PAIRING
#undef UAV_PACKED
