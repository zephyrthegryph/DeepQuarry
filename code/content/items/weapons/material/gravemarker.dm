/obj/item/material/gravemarker
	name = "grave marker"
	desc = "An object used in marking graves."
	icon_state = "gravemarker"
	w_class = ITEMSIZE_LARGE
	fragile = 1
	force_divisor = 0.65
	thrown_force_divisor = 0.25

	var/icon_changes = 1 as num	//Does the sprite change when you put words on it?
	var/grave_name = "" as text		//Name of the intended occupant
	var/epitaph = "" as text		//A quick little blurb


/// The name and the epitaph are asked, then carved.
/obj/item/material/gravemarker/proc/name_question(datum/act/A) as text
	return "Who is \the [src.name] for?"

/obj/item/material/gravemarker/proc/epitaph_question(datum/act/A) as text
	return "What message should \the [src.name] have?"

/// The answers are carved in.
/obj/item/material/gravemarker/proc/carved(datum/act/op/A) as num
	var/datum/prompt/name_answer = A.step_answer("name")
	var/datum/prompt/epitaph_answer = A.step_answer("epitaph")
	var/carving_1 = sanitizeSafe(name_answer?.value, MAX_NAME_LEN)
	var/carving_2 = sanitizeSafe(epitaph_answer?.value, MAX_NAME_LEN)
	if(!carving_1 && !carving_2)
		return OP_OK
	act_message(A.actor, src, MSG_SELF("You carve your message into %T%."), MSG_OTHERS("%U% carves something into %T%."))
	if(carving_1)
		set_grave_name(grave_name + carving_1)
	if(carving_2)
		set_epitaph(epitaph + carving_2)
	return OP_OK

/obj/item/material/gravemarker/proc/wrench_started(datum/act/op/A) as null
	playsound(src, sounds_of(A.held).use, 50, TRUE)

/obj/item/material/gravemarker/proc/wrench_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start carving \the [src.name].", "[A.actor] starts carving \the [src.name].")

/obj/item/material/gravemarker/proc/wrench_duration(datum/act/op/A) as num
	return material.strength

/obj/item/material/gravemarker/proc/wrench_act_tool_done(datum/act/op/A) as null
	var/mob/user = A.actor
	var/datum/material/refund_material = material
	var/turf/location = get_turf(src)
	var/marker_name = "\the [src]"
	if(!consume(src, user))
		return
	refund_material.place_dismantled_product(location)
	act_message(user, location, MSG_SELF("You dismantle [marker_name]."), MSG_OTHERS("%U% dismantles down [marker_name]."))

/obj/item/material/gravemarker/examine(mob/user)
	. = ..()
	if(grave_name && exterior_dist(src, user) < 4)
		. += "Here Lies [grave_name]"
	if(epitaph && exterior_dist(src, user) < 2)
		. += epitaph

/obj/item/material/gravemarker/draw(datum/look/look)
	if(icon_changes)
		if(grave_name && epitaph)
			look.state("[initial(icon_state)]_3")
		else if(grave_name)
			look.state("[initial(icon_state)]_1")
		else if(epitaph)
			look.state("[initial(icon_state)]_2")
		else
			look.state(initial(icon_state))

	..()

CAPABILITIES(/obj/item/material/gravemarker)
	op("self", in_hand(), needs(req(PROC_REF(on_turf), silent = TRUE), req(PROC_REF(spot_free), because = MSG(gravemarker/occupied))),
		begins(MSG(gravemarker/placing)), wait(1 SECOND), then(PROC_REF(place_done)))
	op("carve", tool(TOOL_SCREWDRIVER), label("Carve"), wait(0),
		asks(/datum/prompt/text, fields = list("title" = "Gravestone Naming", "question" = computed(PROC_REF(name_question)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0), step = "name"),
		asks(/datum/prompt/text, fields = list("title" = "Epitaph Carving", "question" = computed(PROC_REF(epitaph_question)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0), step = "epitaph"),
		then(PROC_REF(carved)))
	op("use_wrench", tool(TOOL_WRENCH), starts(PROC_REF(wrench_started)), begins(PROC_REF(wrench_begins)), wait(PROC_REF(wrench_duration)), then(PROC_REF(wrench_act_tool_done)))

MSG_DEF_SELF(gravemarker/placing, "You begin to place %T%.")
MSG_DEF_SELF(gravemarker/occupied, "There's already something there.")

/// Requirement: the actor stands on a turf.
/obj/item/material/gravemarker/proc/on_turf(datum/act/op/A) /*returns: path*/
	return (read_once(isturf(A.actor.loc))) ? null : /datum/msg/req_silent // where the actor stands is asked when the click is made

/// Requirement: no marker stands where the actor does.
/obj/item/material/gravemarker/proc/spot_free(datum/act/op/A) /*returns: path*/
	return (!read_once(locate(/obj/structure/gravemarker, A.actor.loc))) ? null : MSG(gravemarker/occupied) // what stands where the actor does is asked when the click is made

/obj/item/material/gravemarker/proc/place_done(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!isturf(user.loc) || locate(/obj/structure/gravemarker, user.loc))
		return OP_OK
	var/obj/structure/gravemarker/G = new /obj/structure/gravemarker/(user.loc, src.get_material_name())
	to_chat(user, span_notice("You place [src.name]."))
	G.grave_name = grave_name
	G.epitaph = epitaph
	G.add_fingerprint(user)
	G.set_dir(user.dir)
	QDEL_NULL(src)
	return
