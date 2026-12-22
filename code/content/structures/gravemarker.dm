/obj/structure/gravemarker
	name = "grave marker"
	desc = "An object used in marking graves."
	icon_state = "gravemarker"

	density = TRUE
	anchored = TRUE

	layer = ABOVE_JUNK_LAYER

	//Maybe make these calculate based on material?
	max_integrity = 100

	var/grave_name = "" as text		//Name of the intended occupant
	var/epitaph = "" as text		//A quick little blurb

	var/datum/material/material

CAPABILITIES(/obj/structure/gravemarker)
	rotatable()
	configure(atom_rules(throwpass = 1))
	climb()
	op("carve", tool(TOOL_SCREWDRIVER), label("Carve"), wait(0),
		asks(/datum/prompt/text, fields = list("title" = "Gravestone Naming", "question" = computed(PROC_REF(name_question)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0), step = "name"),
		asks(/datum/prompt/text, fields = list("title" = "Epitaph Carving", "question" = computed(PROC_REF(epitaph_question)), "max_len" = MAX_NAME_LEN, "name_text" = TRUE, "encode" = FALSE, "timeout" = 0), step = "epitaph"),
		then(PROC_REF(carved)))
	op("use_wrench", tool(TOOL_WRENCH), begins(PROC_REF(wrench_begins)), wait(PROC_REF(wrench_duration)), then(PROC_REF(wrench_act_tool_done)))
	param(nameof(marker_material), pos = 1, apply = PROC_REF(build_of))

/// The marker's material (its constructor param).
/obj/structure/gravemarker/var/marker_material = MAT_WOOD as text

/// Applied at init from its constructor param (param(apply =), code/engine/lifeforms/params.dm).
/obj/structure/gravemarker/proc/build_of(material_name /*: text */) as null
	material = get_material_by_name("[material_name || MAT_WOOD]")
	if(!material)
		stack_trace("Material of type: [material_name] does not exist.")
		spent(src)
		return
	set_color(material.icon_colour)

/obj/structure/gravemarker/examine(mob/user)
	. = ..()
	if(grave_name && exterior_dist(src, user) < 4)
		. += "Here Lies [grave_name]"
	if(epitaph && exterior_dist(src, user) < 2)
		. += epitaph

/obj/structure/gravemarker/CanPass(atom/movable/mover, turf/target)
	if(istype(mover) && mover.checkpass(PASSTABLE))
		return TRUE
	if(get_dir(mover, target) == GLOB.reverse_dir[dir]) // From elsewhere to here, can't move against our dir
		return !density
	return TRUE

/obj/structure/gravemarker/Uncross(atom/movable/mover, turf/target)
	if(istype(mover) && mover.checkpass(PASSTABLE))
		return TRUE
	if(get_dir(mover, target) == dir) // From here to elsewhere, can't move in our dir
		return !density
	return TRUE

/// The name and the epitaph are asked, then carved.
/obj/structure/gravemarker/proc/name_question(datum/act/A) as text
	return "Who is \the [src.name] for?"

/obj/structure/gravemarker/proc/epitaph_question(datum/act/A) as text
	return "What message should \the [src.name] have?"

/// The answers are carved in.
/obj/structure/gravemarker/proc/carved(datum/act/op/A) as num
	var/datum/prompt/name_answer = A.step_answer("name")
	var/datum/prompt/epitaph_answer = A.step_answer("epitaph")
	var/carving_1 = sanitizeSafe(name_answer?.value, MAX_NAME_LEN)
	var/carving_2 = sanitizeSafe(epitaph_answer?.value, MAX_NAME_LEN)
	if(!carving_1 && !carving_2)
		return OP_OK
	act_message(A.actor, null, MSG_SELF("You carve your message into \the [src.name]."), MSG_OTHERS("%U% carves something into \the [src.name]."))
	if(carving_1)
		grave_name += carving_1
	if(carving_2)
		epitaph += carving_2
	return OP_OK

/obj/structure/gravemarker/proc/wrench_begins(datum/act/op/A) as /list /*returns: list(text)*/
	return msg_text("You start taking down \the [src.name].", "[A.actor] starts taking down \the [src.name].")

/obj/structure/gravemarker/proc/wrench_duration(datum/act/op/A) as num
	return material.strength

/obj/structure/gravemarker/proc/wrench_act_tool_done(datum/act/op/A) as null
	var/mob/user = A.actor
	act_message(user, null, MSG_SELF("You take down \the [src.name]."), MSG_OTHERS("%U% takes down \the [src.name]."))
	dismantle(user)

/obj/structure/gravemarker/atom_destruction(damage_flag as num|text)
	visible_message(span_danger("\The [src] falls apart!"))
	dismantle()
	return ..()

/obj/structure/gravemarker/proc/dismantle(mob/user) as null
	material.place_dismantled_product(get_turf(src))
	consume(src, user)
	return

