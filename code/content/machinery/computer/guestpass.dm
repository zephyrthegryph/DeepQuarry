
/////////////////////////////////////////////
//Guest pass ////////////////////////////////
/////////////////////////////////////////////
/obj/item/card/id/guest
	name = "guest pass"
	desc = "Allows temporary access to station areas."
	icon_state = "guest"
	initial_sprite_stack = list()

	var/list/temp_access /* to prevent agent cards stealing access as permanent */ //: list(text|num)
	COOLDOWN_DECLARE(expiration_time)
	var/expired = 0 as num
	var/reason = "NOT SPECIFIED" as text
	special_handling = TRUE

/// Draws none of what the providers above draw.
/obj/item/card/id/guest/look_parts(datum/look/look)
	return

/obj/item/card/id/guest/GetAccess()
	if(COOLDOWN_LAPSED(src, expiration_time))
		return access
	else
		LAZYINITLIST(temp_access)
		return temp_access

/obj/item/card/id/guest/examine(mob/user)
	. = ..()
	if(COOLDOWN_RUNNING(src, expiration_time))
		. += span_notice("This pass expires at [worldtime2stationtime(expiration_time)].")
	else
		. += span_warning("It expired at [worldtime2stationtime(expiration_time)].")

/obj/item/card/id/guest/id_read_effect(mob/user)
	if(!Adjacent(user))
		return //Too far to read
	if(COOLDOWN_LAPSED(src, expiration_time))
		to_chat(user, span_notice("This pass expired at [worldtime2stationtime(expiration_time)]."))
	else
		to_chat(user, span_notice("This pass expires at [worldtime2stationtime(expiration_time)]."))

	to_chat(user, span_notice("It grants access to following areas:"))
	for (var/A in temp_access)
		to_chat(user, span_notice("[SSaccess.get_access_desc(A)]."))
	to_chat(user, span_notice("Issuing reason: [reason]."))
	return

// Replaces the card's own flash: the old override ran both and flashed the pass twice.
MSG_DEF_SELF(guest_pass/deactivation_unavailable, "this guest pass is already deactivated or no longer carried")

CAPABILITIES(/obj/item/card/id/guest)
	configure(light_glow(color = "#0099ff"))
	after_init(0, then(PROC_REF(pass_lapsed)))
	without("show")
	op("show_pass", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), stance(I_HELP, I_DISARM, I_GRAB), label("Show"), then(PROC_REF(interaction_guest_pass_show)))
	op("deactivate_pass", in_hand(), priority(OP_PRIORITY_DEFAULT - 1), stance(I_HURT), label("Deactivate"), needs(req(PROC_REF(deactivation_allowed))),
		asks(/datum/prompt/yes_no, fields = list("title" = "Confirm Deactivation", "question" = "Do you really want to deactivate this guest pass? (you can't reactivate it)", "timeout" = 0)), then(PROC_REF(interaction_guest_pass_deactivate)))

/// Old attack_self outside combat mode: flash the pass.
/obj/item/card/id/guest/proc/interaction_guest_pass_show(datum/act/op/A) as null
	var/mob/user = A.actor
	act_message(user, null, MSG_SELF("You flash your ID card: [icon2html(src, user.client)] [src.name]. The assignment on the card: [src.assignment]"), \
		MSG_OTHERS("%U% shows you: [icon2html(src,exterior_viewers(src))] [src.name]. The assignment on the card: [src.assignment]"))

	src.add_fingerprint(user)

/// Old attack_self in combat mode: deactivate the pass.
/obj/item/card/id/guest/proc/deactivation_allowed(datum/act/op/A) /*returns: path*/
	var/mob/living/user = A.actor
	return (istype(user) && (src in contents_of(user)) && !user.incapacitated() && !expired) ? null : MSG(guest_pass/deactivation_unavailable)

/obj/item/card/id/guest/proc/interaction_guest_pass_deactivate(datum/act/op/A) as num
	if(!A.answer?.value)
		return OP_OK
	var/mob/user = A.actor
	if(!expired)
		//rip guest pass </3
		act_message(user, src, others = span_infoplain(span_bold("%U%") + "deactivates %T%."))
		set_icon_state("guest-invalid")
		cancel_after(src, "lapse")
		COOLDOWN_START(src, expiration_time, 0)
		set_expired(TRUE)

/// Starts the pass: it runs out `duration` from now and turns red then.
/obj/item/card/id/guest/proc/begin_expiry(duration as num) as null
	COOLDOWN_START(src, expiration_time, duration)
	after(src, duration, PROC_REF(pass_lapsed), key = "lapse")

/// The pass turns red when its expiry lapses. A pass nobody started (admin spawn, map) has no expiry running, so it lapses as it initializes.
/obj/item/card/id/guest/proc/pass_lapsed(datum/act/A) as null
	if(expired || COOLDOWN_RUNNING(src, expiration_time))
		return
	visible_message(span_warning("\The [src] flashes a few times before turning red."))
	set_icon_state("guest-invalid")
	set_expired(TRUE)

/////////////////////////////////////////////
//Guest pass terminal////////////////////////
/////////////////////////////////////////////

/obj/machinery/computer/guestpass
	name = "guest pass terminal"
	desc = "Used to print temporary passes for people. Handy!"
	icon_state = "guest"
	layer = ABOVE_WINDOW_LAYER
	vis_flags = VIS_HIDE // They have an emissive that looks bad in openspace due to their wall-mounted nature
	icon_keyboard = null
	icon_screen = "pass"
	density = FALSE
	flags = WALL_ITEM

	var/obj/item/card/id/giver
	var/list/accesses //: list(num)
	var/giv_name = "NOT SPECIFIED" as text
	var/reason = "NOT SPECIFIED" as text
	var/duration = 5 as num

	var/list/internal_log //: list(text)
	mode = 0  // 0 - making pass, 1 - viewing logs

/// Rolled before init (rolls(), code/engine/lifeforms/rolls.dm): what the old Initialize() drew from the world RNG.
/obj/machinery/computer/guestpass/proc/roll_uid(datum/roller/R) as text
	return "[R.number(100, 999)]-G[R.number(10, 99)]"

/obj/machinery/computer/guestpass/proc/interaction_reject_guest_card(datum/act/op/A) as num
	var/mob/user = A.actor
	to_chat(user, span_warning("The guest pass terminal denies to accept the guest pass."))
	return TRUE

/// Requirement: checking for power here so crowbar and screwdriver and stuff still work.
/obj/machinery/computer/guestpass/proc/can_insert_id(datum/act/op/A) as text
	if(power_lost())
		return "the terminal refuses your ID as it is unpowered"
	return null

/obj/machinery/computer/guestpass/proc/interaction_insert_id(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/item/held = A.held
	if(!giver && move_into(src, nameof(src.giver), held, user))
		SStgui.update_uis(src)
	else if(giver)
		to_chat(user, span_warning("There is already ID card inside."))
	return TRUE

/obj/machinery/computer/guestpass/proc/interaction_eject_id(datum/act/op/A) as num
	var/mob/user = A.actor
	if(giver)
		to_chat(user, span_notice("You remove \the [giver] from \the [src]."))
		giver.forceMove(get_turf(src))
		if(!user.get_active_hand() && ishuman(user))
			user.put_in_hands(giver)
		else
			giver.forceMove(src.loc)
		rel_take(src, nameof(giver))
		clear_accesses()
	else
		to_chat(user, span_warning("There is nothing to remove from the console."))
	return TRUE

/// Retains the old living-only restraint/full-buckle gate; req_capable has different semantics.
/obj/machinery/computer/guestpass/proc/actor_may_act(datum/act/op/A) as text
	var/mob/actor = A.actor
	READS_FROM(actor)
	if(!isliving(actor) || actor.incapacitated())
		return "you can't do that right now"
	return null

CAPABILITIES(/obj/machinery/computer/guestpass)
	interface("GuestPass")
	ui_shape(giver = nullable(schema_text()), giveName = schema_text(), reason = schema_text(), duration = num(), uid = int(), area = list_of(row(area = int(), area_name = schema_text(), on = bool())), mode = int(), log = list_of(schema_text()))
	op("mode", ui_act("mode", arg("mode", num())), then(PROC_REF(ui_act_mode)))
	op("giv_name", ui_act("giv_name"), asks(/datum/prompt/text, fields = list("title" = "Name", "question" = "Person pass is issued to", "default" = nameof(giv_name))), then(PROC_REF(ui_act_giv_name)))
	op("reason", ui_act("reason"), asks(/datum/prompt/text, fields = list("title" = "Reason", "question" = "Reason why pass is issued", "default" = nameof(reason))), then(PROC_REF(ui_act_reason)))
	op("duration", ui_act("duration"), asks(/datum/prompt/number, fields = list("title" = "Duration", "question" = "Duration (in minutes) during which pass is valid (up to 360 minutes).", "min_value" = 0, "max_value" = 360)), then(PROC_REF(ui_act_duration)))
	op("access", ui_act("access", arg("access", num())), then(PROC_REF(ui_act_access)))
	op("id", ui_act("id"), then(PROC_REF(ui_act_id)))
	op("print", ui_act("print"), then(PROC_REF(ui_act_print)))
	op("issue", ui_act("issue"), then(PROC_REF(ui_act_issue)))
	rolls(nameof(uid), PROC_REF(roll_uid))
	op("reject_guest_card", item(/obj/item/card/id/guest), priority(OP_PRIORITY_DEFAULT - 1), label("Insert ID"), then(PROC_REF(interaction_reject_guest_card)))
	op("insert_id", item(/obj/item/card/id), priority(OP_PRIORITY_DEFAULT - 1), label("Insert ID"), needs(req(PROC_REF(can_insert_id))), then(PROC_REF(interaction_insert_id)))
	op("eject_id", inputs(hand(), menu()), ungated(), answers(INTENT_EJECT), priority(OP_PRIORITY_DEFAULT - 1), label("Eject ID Card"), needs(req_adjacent(), req_capable(), req(PROC_REF(actor_may_act))), then(PROC_REF(interaction_eject_id)))
	owns_one(nameof(giver), on_destroy = ON_DESTROY_CONTAINED)
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/guestpass)))

/obj/machinery/computer/guestpass/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["giver"] = giver?.name
	data["giveName"] = giv_name
	data["reason"] = reason
	data["duration"] = duration
	data["uid"] = uid

	var/list/area_list = list()

	if(giver && giver.GetAccess())
		for (var/acc in giver.GetAccess())
			if(acc in accesses)
				area_list.Add(list(list("area" = acc, "area_name" = SSaccess.get_access_desc(acc), "on" = TRUE)))
			else
				area_list.Add(list(list("area" = acc, "area_name" = SSaccess.get_access_desc(acc), "on" = FALSE)))
	data["area"] = area_list

	data["mode"] = mode
	data["log"] = (internal_log || list())

	return data

/obj/machinery/computer/guestpass/proc/ui_act_mode(datum/act/op/A, new_mode as num) as num
	set_mode(new_mode)
	add_fingerprint(A.actor)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_giv_name(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/datum/request/R = A.answer
	var/nam = sanitizeName(R?.value)
	if(nam)
		set_giv_name(nam)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_reason(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/datum/request/R = A.answer
	if(R?.value)
		set_reason(text_or_null(R.value))
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_duration(datum/act/op/A) as num
	add_fingerprint(A.actor)
	var/datum/request/R = A.answer
	var/dur = num_or_null(R?.value)
	if(dur > 0 && dur <= 360)
		set_duration(dur)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_access(datum/act/op/A, access as num) as num
	var/selected = access
	if(selected in accesses)
		remove_accesses(selected)
	else
		if(selected in giver?.GetAccess())	//Let's make sure the ID card actually has the access.
			add_accesses(selected)
		else
			to_chat(A.actor, span_warning("Invalid selection, please consult technical support if there are any issues."))
			log_admin("[key_name_admin(A.actor)] tried selecting an invalid guest pass terminal option.")
	add_fingerprint(A.actor)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_id(datum/act/op/A) as num
	if(giver)
		if(ishuman(A.actor))
			giver.forceMove(A.actor.loc)
			if(!A.actor.get_active_hand())
				A.actor.put_in_hands(giver)
			rel_take(src, nameof(/obj/machinery/computer/guestpass::giver))
		else
			giver.forceMove(src.loc)
			rel_take(src, nameof(/obj/machinery/computer/guestpass::giver))
		clear_accesses()
	else
		var/obj/item/I = A.actor.get_active_hand()
		if(istype(I, /obj/item/card/id))
			move_into(src, nameof(src.giver), I, A.actor)
	add_fingerprint(A.actor)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_print(datum/act/op/A) as num
	var/dat = "<h3>Activity log of guest pass terminal #[uid]</h3><br>"
	for (var/entry in internal_log)
		dat += "[entry]<br><hr>"
	var/obj/item/paper/P = new/obj/item/paper( loc )
	P.name = "activity log"
	P.set_info(dat)
	add_fingerprint(A.actor)
	return TRUE

/obj/machinery/computer/guestpass/proc/ui_act_issue(datum/act/op/A) as num
	if(giver)
		var/number = add_zero("[rand(0,9999)]", 4)
		var/entry = "\[[stationtime2text()]\] Pass #[number] issued by [giver.registered_name] ([giver.assignment]) to [giv_name]. Reason: [reason]. Grants access to following areas: "
		for (var/i=1 to length(accesses))
			var/granted = LAZYACCESS(accesses, i)
			if(granted)
				var/area = SSaccess.get_access_desc(granted)
				entry += "[i > 1 ? ", [area]" : "[area]"]"
		entry += ". Expires at [worldtime2stationtime(world.time + duration*10*60)]."
		add_internal_log(entry)

		var/obj/item/card/id/guest/pass = new(src.loc)
		pass.set_temp_access(LAZYCOPY(accesses))
		pass.set_registered_name(giv_name)
		pass.begin_expiry(duration MINUTES)
		pass.reason = reason
		pass.name = "guest pass #[number]"
	else
		to_chat(A.actor, span_warning("Cannot issue pass without issuing ID."))
	add_fingerprint(A.actor)
	return TRUE

