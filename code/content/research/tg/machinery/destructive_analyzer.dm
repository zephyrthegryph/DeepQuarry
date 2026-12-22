///The 'ID' for deconstructing items for Research points instead of nodes.
#define DESTRUCTIVE_ANALYZER_DESTROY_POINTS "research_points"

/*
Destructive Analyzer

It is used to destroy hand-held objects and advance technological research. Used to perform /datum/experiment/physical/destructive_analysis experiments.
*/

MSG_DEF_SELF(analyzer/busy, "It's busy right now.")

/obj/machinery/rnd/destructive_analyzer
	desc = "Destroys an object to learn from it, earning research."
	name = "destructive analyzer"
	icon_state = "d_analyzer"
	var/decon_mod = 0 as num
	use_power = USE_POWER_IDLE
	var/rped_recycler_ready = TRUE as num
	var/datum/remote_materials/rmat

/// Busy analysing an item (or recycling parts).
/obj/machinery/rnd/destructive_analyzer/var/busy = FALSE as num

///Reset the state of this machine
/obj/machinery/rnd/destructive_analyzer/proc/reset_busy() as null
	set_busy(FALSE)

CAPABILITIES(/obj/machinery/rnd/destructive_analyzer)
	setup(PROC_REF(attach_experiment_handler))
	setup(PROC_REF(configure_initial_scan_parts))
	configure(uses_power(idle = 30, active = 2500))
	owns_one(nameof(rmat), /datum/remote_materials, starts = PROC_REF(make_rmat))
	interface("DestructiveAnalyzer")
	ui_shape(research_point_id = schema_text(), server_connected = bool(), node_data = nullable(list_of(row(node_name = schema_text(), node_id = schema_text(), node_hidden = bool()))), item_icon = nullable(schema_text()), indestructible = bool(), loaded_item = nullable(schema_text()), already_deconstructed = bool(), recoverable_points = nullable(schema_text()))
	extend("ui_open", needs(req_is(STAT_DISABLED, FALSE, because = MSG(rnd/disabled))))
	extend("part_replacement.replace", needs(req(PROC_REF(idle), because = MSG(analyzer/busy))))
	op("eject_item", ui_act("eject_item"), then(PROC_REF(ui_act_eject_item)))
	// An item goes in through the closed hatch while it is idle (not a cyborg's module item); a part replacer dragged onto it recycles its lowest parts.
	op("load", item(/obj/item), label("Load"), priority(OP_PRIORITY_DEFAULT), when(req(PROC_REF(hatch_shut))), when(req_actor_kind(/mob/living/silicon/robot, not = TRUE)),
		needs(req(PROC_REF(idle), because = MSG(analyzer/busy))), then(PROC_REF(interaction_load)))
	op("recycle", item(/obj/item/storage/part_replacer), gesture(GESTURE_DRAG), label("Recycle parts"), then(PROC_REF(interaction_recycle)))
	op("deconstruct", ui_act("deconstruct", arg("deconstruct_id", schema_text(4096))), then(PROC_REF(ui_act_deconstruct)))
	configure(machine_rules(circuit_type = VARIANT(/obj/item/circuitboard/destructive_analyzer)))

/// Its link to the ore silo (owns_one(starts =)): it takes nothing in through it.
/obj/machinery/rnd/destructive_analyzer/proc/make_rmat(current /*: /datum|path|null */, mapload as num) as /datum/remote_materials
	return new /datum/remote_materials(src, mapload, mat_container_flags = MATCONTAINER_NO_INSERT)

/// Its destructive-scan experiment handler, once it is made (setup()).
/obj/machinery/rnd/destructive_analyzer/proc/attach_experiment_handler() as null
	//Destructive analysis
	var/static/list/destructive_events /*: list(path = /datum/entry|null) */ = list(
		/datum/notice/machinery_destructive_scan = then(TYPE_PROC_REF(/datum/experiment_handler, try_run_destructive_experiment)),
	)

	new /datum/experiment_handler(src, \
		config_mode = EXPERIMENT_CONFIG_ALTCLICK, \
		allowed_experiments = list(/datum/experiment/scanning),\
		config_flags = EXPERIMENT_CONFIG_ALWAYS_ACTIVE|EXPERIMENT_CONFIG_SILENT_FAIL,\
		experiment_events = destructive_events, \
	)

/obj/machinery/rnd/destructive_analyzer/proc/configure_initial_scan_parts() as null
	default_apply_parts()
	add_trait(src, TRAIT_ALT_CLICK_BLOCKER, ROUNDSTART_TRAIT)

/obj/machinery/rnd/destructive_analyzer/RefreshParts()
	var/T = total_component_rating_of_type(/obj/item/stock_parts)
	T *= 0.1
	decon_mod = clamp(T, 0, 1)

/// Its open panel and the item it holds have their own states.
/obj/machinery/rnd/destructive_analyzer/draw(datum/look/look)
	..()
	look.hide(LOOK_PANEL_OPEN)
	if(panel_open(src))
		look.state("d_analyzer_t")
	else if(loaded_item)
		look.state("d_analyzer_l")
	else
		look.state("d_analyzer")

/// Not busy analysing (a requirement of the part replacer).
/obj/machinery/rnd/destructive_analyzer/proc/idle(datum/act/A) /*returns: path*/
	return (!busy) ? null : MSG(analyzer/busy)

/// Its maintenance hatch is shut (an item goes in only then).
/obj/machinery/rnd/destructive_analyzer/proc/hatch_shut(datum/act/op/A) /*returns: path*/
	return (!panel_open(src)) ? null : /datum/msg/req_failed

/obj/machinery/rnd/destructive_analyzer/proc/interaction_load(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/O = A.held
	var/current_item = loaded_item
	if(current_item)
		to_chat(user, span_notice("There is something already loaded into \the [src]."))
	else
		if(is_type_in_list(O, GLOB.item_deconstruction_blacklist))
			to_chat(user, span_notice("The machine rejects \the [O]!"))
			return
		if((worn_of(O).flags & DROPDEL) || (worn_of(O).flags & NOSTRIP))
			to_chat(user, span_notice("The machine rejects \the [O]!"))
			return
		if(O?.tether_host())
			to_chat(user, span_notice("The machine rejects \the [O]!"))
			return
		if(LAZYLEN(O.contents))
			var/bad_item = FALSE
			for(var/obj/item/thing in contents_of(O))
				if(worn_of(thing).flags & ABSTRACT)
					continue
				bad_item = TRUE
				break
			if(bad_item)
				to_chat(user, span_notice("The machine rejects \the [O]! You need to clear it of all items first!"))
				return
		set_busy(TRUE)
		if(!move_into(src, nameof(src.loaded_item), O, user))
			return
		SStgui.update_uis(src)
		to_chat(user, span_notice("You add \the [O] to \the [src]."))
		flick("d_analyzer_la", src)
		after(src, 1 SECONDS, PROC_REF(analyze_finish))

/obj/machinery/rnd/destructive_analyzer/proc/analyze_finish() as null
	SHOULD_NOT_OVERRIDE(TRUE)
	PRIVATE_PROC(TRUE)
	reset_busy()

///////////////////////////////////////////////////////////////////////////////////////////////////////
// RPED recycling
///////////////////////////////////////////////////////////////////////////////////////////////////////
/obj/machinery/rnd/destructive_analyzer/proc/interaction_recycle(datum/act/op/A) as null
	var/mob/user = A.actor
	var/obj/item/storage/part_replacer/replacer = A.dragged
	replacer.hide_from(user)
	if(!rped_recycler_ready)
		to_chat(user, span_notice("\The [src]'s stock parts recycler isn't ready yet."))
		return

	// We want the lowest-part tier rating in the RPED so we only recycle the lowest-tier parts.
	var/lowest_rating = INFINITY
	for(var/obj/item/B in contents_of(replacer))
		if(B.rped_rating() < lowest_rating)
			lowest_rating = B.rped_rating()
	if(lowest_rating == INFINITY)
		atom_say("Mass part deconstruction attempt canceled - no valid parts for recycling detected.")
		return
	// Sending salvaged materials to the silo
	var/datum/material_container/materials = get_silo_material_container_datum(TRUE)
	if(!materials)
		return
	for(var/obj/item/B in contents_of(replacer))
		if(B.rped_rating() > lowest_rating)
			continue
		materials.insert_item(B, decon_mod, src)
	// Feedback
	play_sfx(get_turf(src), SFX_MACHINES_CLICK)
	rped_recycler_ready = FALSE
	after(src, 5 SECONDS, PROC_REF(rped_ready))
	to_chat(user, span_notice("You deconstruct all the parts of rating [lowest_rating] in [replacer] with [src]."))

/obj/machinery/rnd/destructive_analyzer/proc/rped_ready() as null
	PRIVATE_PROC(TRUE)
	SHOULD_NOT_OVERRIDE(TRUE)

	rped_recycler_ready = TRUE
	play_sfx(get_turf(src), SFX_MACHINES_CHIME)

/obj/machinery/rnd/destructive_analyzer/proc/get_silo_material_container_datum(verbose as num) as /datum/material_container
	var/datum/material_container/materials = rmat.mat_container()
	if(!materials)
		if(verbose)
			atom_say("No access to material storage, please contact the quartermaster.")
		return null
	if(rmat.on_hold())
		if(verbose)
			atom_say("Mineral access is on hold, please contact the quartermaster.")
		return null
	return materials

///////////////////////////////////////////////////////////////////////////////////////////////////////
// Handling deconstruction
///////////////////////////////////////////////////////////////////////////////////////////////////////

/// /obj/machinery/rnd/destructive_analyzer's window data.
/obj/machinery/rnd/destructive_analyzer/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["server_connected"] = !!stored_research
	data["node_data"] = null
	data["item_icon"] = null
	data["indestructible"] = FALSE
	data["already_deconstructed"] = FALSE
	data["recoverable_points"] = null
	var/obj/item/current_item = loaded_item
	if(current_item)
		data["item_icon"] = icon2base64(getFlatIcon(image(icon = current_item.icon, icon_state = current_item.icon_state), no_anim = TRUE))
		data["indestructible"] = is_type_in_list(current_item, GLOB.item_deconstruction_blacklist) ? TRUE : FALSE
		data["loaded_item"] = current_item.name
		data["already_deconstructed"] = !!LAZYACCESS(stored_research.deconstructed_items, current_item.type)
		var/list/points = techweb_item_point_check(current_item)
		data["recoverable_points"] = techweb_point_display_generic(points)

		var/list/boostable_nodes = techweb_item_unlock_check(current_item)
		for(var/id in boostable_nodes)
			var/datum/techweb_node/unlockable_node = SSresearch.techweb_node_by_id(id)
			var/list/node_data /*: list(text = num|text) */ = list()
			node_data["node_name"] = unlockable_node.display_name
			node_data["node_id"] = unlockable_node.id
			node_data["node_hidden"] = !!LAZYACCESS(stored_research.hidden_nodes, unlockable_node.id)
			data["node_data"] += list(node_data)
	else
		data["loaded_item"] = null
	return data

/obj/machinery/rnd/destructive_analyzer/ui_static_data(datum/act/eval/A)
	var/list/data /*: list(text = text) */ = list()
	data["research_point_id"] = DESTRUCTIVE_ANALYZER_DESTROY_POINTS
	return data

/obj/machinery/rnd/destructive_analyzer/proc/ui_act_eject_item(datum/act/op/A) as num
	var/mob/user = A.actor
	var/current_item = loaded_item
	if(busy)
		balloon_alert(user, "already busy!")
		return TRUE
	if(current_item)
		unload_item()
		return TRUE

/obj/machinery/rnd/destructive_analyzer/proc/ui_act_deconstruct(datum/act/op/A, deconstruct_id as text) as num
	var/mob/user = A.actor
	if(!user_try_decon_id(deconstruct_id))
		balloon_alert(user, "analysis failed!")
	return TRUE

///Drops the loaded item where it can and nulls it.
/obj/machinery/rnd/destructive_analyzer/proc/unload_item() as num
	var/obj/item/current_item = rel_take(src, nameof(loaded_item))
	if(!current_item)
		return FALSE
	current_item.forceMove(drop_location())
	return TRUE

/**
 * Destroys an item by going through all its contents (including itself) and calling destroy_item_individual
 * Args:
 * gain_research_points - Whether deconstructing each individual item should check for research points to boost.
 */
/obj/machinery/rnd/destructive_analyzer/proc/destroy_item(gain_research_points = FALSE as num) as num
	var/obj/item/current_item = loaded_item
	if(!current_item || QDELETED(src))
		return FALSE
	set_busy(TRUE)
	after(src, 2.4 SECONDS, PROC_REF(reset_busy))
	use_power(power_of(src).active)
	// Destroy items inside
	rel_take(src, nameof(loaded_item)) // destroyed below
	var/list/destructing /*: list(/atom/movable|/obj/item) */ = list()
	destructing += current_item
	for(var/atom/movable/AM in contents_of(current_item))
		AM.forceMove(get_turf(src))
		destructing += AM
	for(var/atom/thing_destroying in destructing) // For all contents and itself
		destroy_item_individual(thing_destroying, gain_research_points)
	// feedback
	play_sfx(src, SFX_MACHINES_DESTRUCTIVE_ANALYZER)
	return TRUE

/**
 * Destroys the individual provided item
 * Args:
 * thing - The thing being destroyed. Generally an object, but it can be a mob too, such as intellicards and pAIs.
 * gain_research_points - Whether deconstructing this should give research points to the stored techweb, if applicable.
 */
/obj/machinery/rnd/destructive_analyzer/proc/destroy_item_individual(obj/item/thing, gain_research_points = FALSE as num) as null
	if(isliving(thing))
		var/mob/living/mob_thing = thing
		var/turf/turf_to_dump_to = get_turf(src)
		log_and_message_admins("made an attempt to kill [mob_thing] in a destructive analyzer was made at [ADMIN_VERBOSEJMP(turf_to_dump_to)]", null)
		visible_message(span_warning("A loud buzz sounds out from \the [src] as it rejects and spits out \the [mob_thing]!"))
		mob_thing.forceMove(turf_to_dump_to)
		return
	//Safety.
	if(is_type_in_list(thing, GLOB.item_deconstruction_blacklist))
		var/turf/turf_to_dump_to = get_turf(src)
		log_and_message_admins("made an attempt to destroy [thing] in a destructive analyzer was made at [ADMIN_VERBOSEJMP(turf_to_dump_to)]", null)
		visible_message(span_warning("A loud buzz sounds out from \the [src] as it rejects and spits out \the [thing]!"))
		thing.forceMove(turf_to_dump_to)
		return

	//Perform experiment
	techweb_item_generate_points(thing, stored_research)
	PUBLISH(src, machinery_destructive_scan, scanned_atoms = thing)

	//Finally, let's add it to the material silo, if applicable.
	var/datum/material_container/materials = get_silo_material_container_datum(FALSE)
	if(materials)
		materials.insert_item(thing, decon_mod, src, FALSE)
	consumed(thing, src)

/**
 * Attempts to destroy the loaded item using a provided research id.
 * Args:
 * id - The techweb ID node that we're meant to unlock if applicable.
 */
/obj/machinery/rnd/destructive_analyzer/proc/user_try_decon_id(id as text) as num
	var/obj/item/current_item = loaded_item
	if(!istype(current_item))
		return FALSE
	if(LAZYLEN(current_item.contents))
		visible_message(span_notice("A warning blares from \the [src]: The [current_item] still has items inside it!"))
		return FALSE
	if(isnull(id))
		return FALSE

	if(id == DESTRUCTIVE_ANALYZER_DESTROY_POINTS)
		if(!destroy_item(gain_research_points = TRUE))
			return FALSE
		return TRUE

	var/datum/techweb_node/node_to_discover = SSresearch.techweb_node_by_id(id)
	if(!istype(node_to_discover))
		return FALSE
	if(!destroy_item())
		return FALSE
	stored_research.unhide_node(node_to_discover)
	return TRUE

#undef DESTRUCTIVE_ANALYZER_DESTROY_POINTS

