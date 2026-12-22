/obj/machinery/computer/robotics
	name = "robotics control console"
	desc = "Used to remotely lockdown or detonate linked cyborgs."
	icon_keyboard = "tech_key"
	icon_screen = "robot"
	req_access = list(ACCESS_ROBOTICS)
	var/safety = 1 as num

MSG_DEF_SELF(robotics/access_denied, "Access denied.")
MSG_DEF_SELF(robotics/cannot_hack, "You cannot hack that.")
MSG_DEF_SELF(robotics/silicon_denied, "Access Denied (silicon detected)")

/obj/machinery/computer/robotics/proc/interaction_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!operable())
		return OP_OK
	tgui_interact(user)
	return OP_OK

/obj/machinery/computer/robotics/proc/is_authenticated(mob/user) as num
	if(!istype(user))
		return FALSE
	if(isobserver(user))
		var/mob/observer/dead/D = user
		if(D.can_admin_interact())
			return TRUE
	if(allowed(user))
		return TRUE
	return FALSE

/**
 * Does this borg show up in the console
 *
 * Returns TRUE if a robot will show up in the console
 * Returns FALSE if a robot will not show up in the console
 * Arguments:
 * * R - The [mob/living/silicon/robot] to be checked
 */
/obj/machinery/computer/robotics/proc/console_shows(mob/living/silicon/robot/R) as num
	if(!istype(R))
		return FALSE
	if(istype(R, /mob/living/silicon/robot/drone))
		return FALSE
	if(R.scrambledcodes)
		return FALSE
	if(!AreConnectedZLevels(get_z(src), get_z(R)))
		return FALSE
	return TRUE

MSG_DEF_SELF(robotics/unlinked_control, "AIs can only control cyborgs which are linked to them.")
MSG_DEF_SELF(robotics/other_cyborg_control, "Cyborgs cannot control other cyborgs.")

/// The cyborg a handle names: one the window lists (the ones this console shows).
/obj/machinery/computer/robotics/proc/cyborg_of(handle as num) as /datum
	var/list/listed /*: list(/mob/living/silicon/robot) */ = list()
	for(var/mob/living/silicon/robot/R in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(read_once(console_shows(R)))
			listed += R
	return ui_member(handle, listed, /mob/living/silicon/robot)

/// Both controls operate only on a live cyborg the console currently shows.
/obj/machinery/computer/robotics/proc/control_target_available(datum/act/op/A) /*returns: path*/
	return read_once(console_shows(hack_target(A))) ? null : MSG(req_silent)

/// Applied only to the AI actor kind by the declared requirements below.
/obj/machinery/computer/robotics/proc/control_linked_to_actor(datum/act/op/A) /*returns: path*/
	var/mob/living/silicon/robot/R = hack_target(A)
	return R && R.connected_ai == A.actor ? null : MSG(robotics/unlinked_control)

/// Applied only to a cyborg actor; it controls itself, never another cyborg.
/obj/machinery/computer/robotics/proc/control_is_actor(datum/act/op/A) /*returns: path*/
	return hack_target(A) == A.actor ? null : MSG(robotics/other_cyborg_control)

/**
 * Check if the user is the right kind of entity to be able to hack borgs
 *
 * Returns TRUE if a user is a traitor AI, or aghost
 * Returns FALSE otherwise
 * Arguments:
 * * user - The [mob/user] to be checked
 */
/obj/machinery/computer/robotics/proc/can_hack_any(mob/user) as num|text
	if(!istype(user))
		return FALSE
	if(isobserver(user))
		var/mob/observer/dead/D = user
		if(D.can_admin_interact())
			return TRUE
	if(!isAI(user))
		return FALSE
	var/mob/living/original = user.mind.original_character
	return (user.mind.special_role && (original && original == user))

/**
 * Check if the user is allowed to hack a specific borg
 *
 * Returns TRUE if a user can hack the specific cyborg
 * Returns FALSE if a user cannot
 * Arguments:
 * * user - The [mob/user] to be checked
 * * R - The [mob/living/silicon/robot] to be checked
 */
/obj/machinery/computer/robotics/proc/can_hack(mob/user, mob/living/silicon/robot/R) as num
	if(!can_hack_any(user))
		return FALSE
	if(!istype(R))
		return FALSE
	if(R.emagged)
		return FALSE
	if(R.connected_ai != user)
		return FALSE
	return TRUE

CAPABILITIES(/obj/machinery/computer/robotics)
	configure(light_glow(color = "#a97faa"))
	interface("RoboticsControlConsole")
	ui_shape(safety = bool(), auth = bool(), can_hack = bool(), cyborgs = list_of(row(name = schema_text(), ref = int(), locked_down = bool(), locstring = schema_text(), status = int(), health = num(), charge = nullable(num()), cell_capacity = nullable(num()), module = schema_text(), synchronization = nullable(schema_text()), is_hacked = bool(), emagged = bool(), hackable = bool())), show_detonate_all = bool())
	op("arm", ui_act("arm"), needs(req_actor_kind(/mob/living/silicon, not = TRUE, because = MSG(robotics/silicon_denied))), then(PROC_REF(ui_act_arm)))
	op("nuke", ui_act("nuke"), needs(req_actor_kind(/mob/living/silicon, not = TRUE, because = MSG(robotics/silicon_denied))), then(PROC_REF(ui_act_nuke)))
	op("killbot", ui_act("killbot", arg("ref", num())), needs(req(/mob, of = ON_ACTOR, silent = TRUE), req(PROC_REF(control_target_available), silent = TRUE), any_of(req_actor_kind(/mob/living/silicon/ai, not = TRUE, because = MSG(robotics/unlinked_control)), req(PROC_REF(control_linked_to_actor))), any_of(req_actor_kind(/mob/living/silicon/robot, not = TRUE, because = MSG(robotics/other_cyborg_control)), req(PROC_REF(control_is_actor)))), then(PROC_REF(ui_act_killbot)))
	op("stopbot", ui_act("stopbot", arg("ref", num())), needs(req_actor_kind(/mob/living/silicon/robot, not = TRUE, because = MSG(robotics/access_denied))), needs(req(/mob, of = ON_ACTOR, silent = TRUE), req(PROC_REF(control_target_available), silent = TRUE), any_of(req_actor_kind(/mob/living/silicon/ai, not = TRUE, because = MSG(robotics/unlinked_control)), req(PROC_REF(control_linked_to_actor))), any_of(req_actor_kind(/mob/living/silicon/robot, not = TRUE, because = MSG(robotics/other_cyborg_control)), req(PROC_REF(control_is_actor)))), then(PROC_REF(ui_act_stopbot)))
	op("hackbot", ui_act("hackbot", arg("ref", num())), needs(req(PROC_REF(hack_possible))), asks(/datum/prompt/yes_no, fields = list("title" = "Hack?", "question" = "Really hack this cyborg? This cannot be undone.")), then(PROC_REF(ui_act_hackbot)))
	extend(TAG_UI, needs(req(PROC_REF(ui_authenticated))))
	op("use", hand(), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(interaction_use)))
	op("robotics_console_robot_use", remote(), when(req_actor_kind(/mob/living/silicon/robot)), priority(OP_PRIORITY_DEFAULT - 1), label("Use"), then(PROC_REF(robotics_console_robot_use)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/robotics)))

/obj/machinery/computer/robotics/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	data["safety"] = !!safety
	data["auth"] = !!is_authenticated(user)
	data["can_hack"] = !!can_hack_any(user)
	data["cyborgs"] = list()
	for(var/mob/living/silicon/robot/R in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(!console_shows(R))
			continue
		var/area/cyborg_area = get_area(R)
		var/turf/T = get_turf(R)
		var/list/cyborg_data = list(
			name = R.name,
			ref = handle_of(R),
			locked_down = !!R.lockcharge,
			locstring = "[cyborg_area.name] ([T.x], [T.y])",
			status = R.stat,
			health = round(R.vitality() * 100, 0.1),
			charge = R.cell ? round(R.cell.percent()) : null,
			cell_capacity = R.cell ? R.cell.maxcharge : null,
			module = R.module ? R.module.name : "No Module Detected",
			synchronization = R.connected_ai?.name,
			is_hacked = !!(R.connected_ai && R.emagged),
			emagged = !!R.emagged,
			hackable = !!can_hack(user, R),
		)
		data["cyborgs"] += list(cyborg_data)
	data["show_detonate_all"] = !!(data["auth"] && length(data["cyborgs"]) > 0 && ishuman(user))
	return data

/// Every button needs the operator to be authenticated (the old window guard).
/obj/machinery/computer/robotics/proc/ui_authenticated(datum/act/op/A) /*returns: path*/
	return (is_authenticated(A.actor)) ? null : MSG(robotics/access_denied)

/obj/machinery/computer/robotics/proc/ui_act_arm(datum/act/op/A) as num
	set_safety(!safety)
	. = TRUE

/obj/machinery/computer/robotics/proc/ui_act_nuke(datum/act/op/A) as num
	if(safety)
		to_chat(A.actor, span_danger("Self-destruct aborted - safety active"), type = MESSAGE_TYPE_WARNING)
		return
	message_admins(span_notice("[key_name_admin(A.actor)] detonated all cyborgs!"))
	log_game(span_notice("[key_name(A.actor)] detonated all cyborgs!"))
	for(var/mob/living/silicon/robot/R in REGISTRY_MEMBERS(REGISTRY_MOBS))
		if(istype(R, /mob/living/silicon/robot/drone))
			continue
		// Ignore antagonistic cyborgs
		if(R.scrambledcodes)
			continue
		to_chat(R, span_danger("Self-destruct command received."), type = MESSAGE_TYPE_WARNING)
		if(R.connected_ai)
			to_chat(R.connected_ai, "<br><br>[span_alert("ALERT - Cyborg detonation detected: [R.name]")]<br>")
		R.self_destruct()
	. = TRUE

/obj/machinery/computer/robotics/proc/ui_act_killbot(datum/act/op/A, ref as num) as num
	var/mob/living/silicon/robot/R = cyborg_of(ref)
	if(R.mind && R.mind.special_role && R.emagged)
		to_chat(R, span_userdanger("Extreme danger!  Termination codes detected.  Scrambling security codes and automatic AI unlink triggered."))
		R.ResetSecurityCodes()
		. = TRUE
		return
	var/turf/T = get_turf(R)
	message_admins(span_notice("[key_name_admin(A.actor)] detonated [key_name_admin(R)] ([ADMIN_COORDJMP(T)])!"))
	log_game(span_notice("[key_name(A.actor)] detonated [key_name(R)]!"))
	to_chat(R, span_danger("Self-destruct command received."), type = MESSAGE_TYPE_WARNING)
	if(R.connected_ai)
		to_chat(R.connected_ai, "<br><br>[span_alert("ALERT - Cyborg detonation detected: [R.name]")]<br>")
	R.self_destruct()
	. = TRUE

/obj/machinery/computer/robotics/proc/ui_act_stopbot(datum/act/op/A, ref as num) as num
	var/mob/living/silicon/robot/R = cyborg_of(ref)
	message_admins(span_notice("[ADMIN_LOOKUPFLW(A.actor)] [!R.lockcharge ? "locked down" : "released"] [ADMIN_LOOKUPFLW(R)]!"))
	log_game("[key_name(A.actor)] [!R.lockcharge ? "locked down" : "released"] [key_name(R)]!")
	R.SetLockdown(!R.lockcharge)
	to_chat(R, "[!R.lockcharge ? span_notice("Your lockdown has been lifted!") : span_alert("You have been locked down!")]")
	if(R.connected_ai)
		to_chat(R.connected_ai, "[!R.lockcharge ? span_notice("NOTICE - Cyborg lockdown lifted") : span_alert("ALERT - Cyborg lockdown detected")]: <a href='byond://?src=[REF(R.connected_ai)];track=[html_encode(R.name)]'>[R.name]</a><br>")
	. = TRUE

/// The cyborg the window button named, when the console shows it.
/obj/machinery/computer/robotics/proc/hack_target(datum/act/op/A) as /datum
	return cyborg_of(A.args["ref"])

/obj/machinery/computer/robotics/proc/hack_possible(datum/act/op/A) /*returns: path*/
	return (can_hack(A.actor, hack_target(A))) ? null : MSG(robotics/cannot_hack)

/obj/machinery/computer/robotics/proc/ui_act_hackbot(datum/act/op/A, ref as num) as num
	var/datum/request/answer = A.answer
	if(!answer?.value)
		return OP_OK
	var/mob/living/silicon/robot/R = cyborg_of(ref)
	if(!can_hack(A.actor, R))
		return OP_REFUSED
	log_game("[key_name(A.actor)] emagged [key_name(R)] using robotic console!")
	message_admins(span_notice("[key_name_admin(A.actor)] emagged [key_name_admin(R)] using robotic console!"))
	R.set_emagged(TRUE)
	to_chat(R, span_notice("Failsafe protocols overridden. New tools available."))
	return OP_OK

// A cyborg with access interfaces remotely as the AI does (FALSE: the robot adapter's default); without it, only by hand from next to it.

/obj/machinery/computer/robotics/proc/robotics_console_robot_use(datum/act/op/A) as num
	var/mob/user = A.actor
	if(allowed(user))
		return OP_DECLINE
	if(Adjacent(user))
		attack_hand(user)
	return OP_OK
