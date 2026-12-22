/obj/structure/ladder_assembly
	desc = "An unfinished ladder."
	name = "ladder assembly"
	icon = 'icons/obj/structures_vr.dmi'
	icon_state = "ladder00"
	density = FALSE
	opacity = 0
	anchored = FALSE
	w_class = ITEMSIZE_HUGE

	var/state = 0 as num
	var/created_name = null as text|null


CAPABILITIES(/obj/structure/ladder_assembly)
	op("name_ladder", item(/obj/item/pen),
		asks(/datum/prompt/text, fields = list("question" = "Enter the name for the ladder.", "title" = "Ladder Name", "default" = nameof(created_name), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0), step = "k15"),
		then(PROC_REF(interaction_item)))
	// unanchored, bolted (the wrench), welded (the welder; welded at both ends the ladder is built)
	stages(nameof(state),
		stage_step(LADDER_CONSTRUCTION_UNANCHORED, LADDER_CONSTRUCTION_WRENCHED, tool(TOOL_WRENCH), label("Secure the reinforcing bolts"), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle))), wait(0), then(PROC_REF(bolted)), key = "bolt"),
		stage_step(LADDER_CONSTRUCTION_WRENCHED, LADDER_CONSTRUCTION_UNANCHORED, tool(TOOL_WRENCH), label("Undo the reinforcing bolts"), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle))), wait(0), then(PROC_REF(unbolted)), key = "unbolt"),
		stage_step(LADDER_CONSTRUCTION_WRENCHED, LADDER_CONSTRUCTION_WELDED, tool(TOOL_WELDER), label("Weld to the floor"), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle)), req_welder_lit()), costs(RES_FUEL, 0), begins(PROC_REF(weld_down_begins)), plays(SFX_ITEMS_WELDER2, at_start = TRUE), wait(2 SECONDS), then(PROC_REF(weld_down_done)), key = "weld_down"),
		stage_step(LADDER_CONSTRUCTION_WELDED, LADDER_CONSTRUCTION_WRENCHED, tool(TOOL_WELDER), label("Cut free from the floor"), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle)), req_welder_lit()), costs(RES_FUEL, 0), begins(PROC_REF(weld_up_begins)), plays(SFX_ITEMS_WELDER2, at_start = TRUE), wait(2 SECONDS), then(PROC_REF(weld_up_done)), key = "weld_up"))
	op("weld_unanchored", tool(TOOL_WELDER), when(req_stage(nameof(state), LADDER_CONSTRUCTION_UNANCHORED)), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle)), req(PROC_REF(bolts_refusal))), wait(0))
	op("wrench_welded", tool(TOOL_WRENCH), when(req_stage(nameof(state), LADDER_CONSTRUCTION_WELDED)), needs(req(PROC_REF(not_on_shuttle), because = MSG(ladder_assembly/on_shuttle)), req(PROC_REF(unweld_refusal))), wait(0))

MSG_DEF_SELF(ladder_assembly/on_shuttle, span_warning("%T% cannot be constructed on a shuttle."))

/// Requirement: the assembly does not stand on a shuttle.
/obj/structure/ladder_assembly/proc/not_on_shuttle(datum/act/op/A) /*returns: path*/
	return (read_once(!istype(get_area(src), /area/shuttle))) ? null : /datum/msg/req_failed

/// A welder on a loose assembly: the bolts come first.
/obj/structure/ladder_assembly/proc/bolts_refusal(datum/act/op/A) as text
	return "the reinforcing bolts need to be secured"

/// A wrench on a welded assembly: the weld comes first.
/obj/structure/ladder_assembly/proc/unweld_refusal(datum/act/op/A) as text
	return "\the [src] needs to be unwelded"

/obj/structure/ladder_assembly/proc/bolted(datum/act/op/A) as num
	play_sfx(src, SFX_ITEMS_RATCHET, 1.5)
	act_message(A.actor, src, MSG_SELF("You secure the reinforcing bolts."), MSG_OTHERS("%U% secures %T%'s reinforcing bolts."), MSG_BLIND("You hear a ratchet"))
	set_anchored(TRUE)
	return OP_OK

/obj/structure/ladder_assembly/proc/unbolted(datum/act/op/A) as num
	play_sfx(src, SFX_ITEMS_RATCHET, 1.5)
	act_message(A.actor, src, MSG_SELF("You undo the reinforcing bolts."), MSG_OTHERS("%U% unsecures %T%'s reinforcing bolts."), MSG_BLIND("You hear a ratchet"))
	set_anchored(FALSE)
	return OP_OK

/obj/structure/ladder_assembly/proc/weld_down_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start to weld %T% to the floor.", "%U% starts to weld %T% to the floor.", "You hear welding")

/obj/structure/ladder_assembly/proc/weld_up_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start to cut %T% free from the floor.", "%U% starts to cut %T% free from the floor.", "You hear welding")

/obj/structure/ladder_assembly/proc/weld_down_done(datum/act/op/A) as num
	to_chat(A.actor, "You weld \the [src] to the floor.")
	try_construct(A.actor)
	return OP_OK

/obj/structure/ladder_assembly/proc/weld_up_done(datum/act/op/A) as num
	to_chat(A.actor, "You cut \the [src] free from the floor.")
	return OP_OK

/// Old attackby: a pen names the ladder (the click goes on).
/obj/structure/ladder_assembly/proc/interaction_item(datum/act/op/A) as num
	var/t = sanitizeSafe(A.step_value("k15"), MAX_NAME_LEN)
	if(in_range(src, A.actor))
		set_created_name(t)
	return OP_PASS

// Try to construct this into a real stairway.
// It must have a matching ladder assembly above and/or below, and both must be welded in place
// NOTE - Currently this design only supports three story tall ladders.  Its fine for our map tho.
// A better way would search upwards until finding the top, then call a proc on that to build the string.
/obj/structure/ladder_assembly/proc/try_construct(mob/user) as null
	var/obj/structure/ladder_assembly/below
	var/obj/structure/ladder_assembly/above

	for(var/direction in list(DOWN, UP))
		var/turf/T = get_zstep(src, direction)
		if(!T) continue
		var/obj/structure/ladder_assembly/LA = locate(/obj/structure/ladder_assembly, T)
		if(!LA) continue
		if(direction == DOWN && (src.z in using_map.below_blocked_levels)) continue
		if(direction == UP && (LA.z in using_map.below_blocked_levels)) continue
		if(LA.state != LADDER_CONSTRUCTION_WELDED)
			to_chat(user, span_warning("\The [LA] [direction == UP ? "above" : "below"] must be secured and welded."))
			return
		if(direction == UP)
			above = LA
		if(direction == DOWN)
			below = LA

	if(!above && !below)
		to_chat(user, span_notice("\The [src] is ready to be connected to from above or below."))
		return

	// Construct them from bottom to top, because they initialize from top to bottom.
	// If we made bottom last, nothing would initialize it.
	var/obj/structure/ladder_assembly/me = src
	src = null // So we can delete ourselves etc.

	if(below)
		var/obj/structure/ladder/L = new(get_turf(below))
		L.set_allowed_directions(UP)
		if(below.created_name) L.name = below.created_name
		L.attempt_connection()
		spent(below, user)

	if(me)
		var/obj/structure/ladder/L = new(get_turf(me))
		L.set_allowed_directions((below ? DOWN : 0) | (above ? UP : 0))
		if(me.created_name) L.name = me.created_name
		L.attempt_connection()
		spent(me, user)

	if(above)
		var/obj/structure/ladder/L = new(get_turf(above))
		L.set_allowed_directions(DOWN)
		if(above.created_name) L.name = above.created_name
		L.attempt_connection()
		spent(above, user)

// Make them constructable in hand
/transformation/stack/steel__ladder_assembly
CAPABILITIES(/transformation/stack/steel__ladder_assembly)
	configure(transformation(takes = list(stack_term(STACK_SELF, 4)), makes = list(item_term(/obj/structure/ladder_assembly, 1)),
		chosen = chosen(title = "ladder assembly",
			subject = /datum/material/steel,
			build_time = 50,
			one_per_turf = 1,
			on_floor = 1)))

