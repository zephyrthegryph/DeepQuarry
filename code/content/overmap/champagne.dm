//
// Champagne bottle for creating new landable ship shuttles in game from scratch.
// Note: It depends on the area being sane.  In theory players could use this to make pretty much any room a shuttle.
//
/obj/item/champagne/get_mechanics_info(list/additional_information /*: list(text) */)
	return ..(list("Creates a new overmap shuttle from scratch. The shuttle must already be constructed with a single area defined (use the blueprints).") + additional_information)

/obj/item/champagne
	name = "bottle of champagne"
	desc = "Made from grapes grown in the champagne asteroid belt, the bubbly liquid inside is softly glowing.  Suitable for christening boats, not so much for drinking."
	icon = 'icons/obj/drinks.dmi'
	icon_state = "champagne"
	var/min_name_len = 4 as num		// Refuse if shuttle tag is shorter than this.
	var/max_name_len = 32 as num		// Refuse if shuttle tag is longer than this.
	var/max_area_turfs = 256 as num	// Refuse if area has more than this many turfs.

CAPABILITIES(/obj/item/champagne)
	configure(item_combat(attack_verbs = list("attacked", "bonked", "hit")))
	op("christen", at_target(/obj/machinery/computer/shuttle_control/explore), label("Christen a shuttle"),
		needs(req_adjacent(), req(PROC_REF(christen_unlinked))),
		starts(PROC_REF(christen_started)),
		asks(/datum/prompt/text, fields = list("question" = "Choose a name for the shuttle", "title" = "New Shuttle Name", "timeout" = 0), step = "k30"),
		then(PROC_REF(christen)))

/// The bottle is only lifted over a console no shuttle is linked to.
/obj/item/champagne/proc/christen_unlinked(datum/act/op/A) as text
	var/obj/machinery/computer/shuttle_control/explore/comp = A.target
	var/linked_tag = read_once(comp.shuttle_tag)
	if(linked_tag)
		return span_warning("[comp] is already configured to link with [linked_tag]")
	return null

/obj/item/champagne/proc/christen_started(datum/act/op/A) as null
	act_message(A.actor, src, others = span_notice("%U% lifts %T% bottle over [A.target]!"))

/// The shuttle's name is answered: the bottle goes over the console.
/obj/item/champagne/proc/christen(datum/act/op/A) as num
	var/mob/user = A.actor
	var/obj/machinery/computer/shuttle_control/explore/comp = A.target
	var/shuttle_name = A.step_value("k30")
	if(!shuttle_name || QDELETED(src) || QDELETED(comp) || comp.shuttle_tag || user.incapacitated())
		return OP_OK // After input() safety re-checks

	// Tons of safety checks here.  Make sure they don't destroy everything.
	if(length(shuttle_name) < min_name_len || length(shuttle_name) > max_name_len)
		to_chat(user, span_warning("Name length must be between [min_name_len] and [max_name_len]."))
		return OP_OK
	if(shuttle_name in shuttles_shuttles())
		to_chat(user, span_warning("Invalid name: Already in use."))
		return OP_OK

	var/area/my_area = get_area(comp)
	if(!my_area || istype(my_area, /area/space))
		to_chat(user, span_warning("[comp] must be in a valid area to become a shuttle."))
		return OP_OK
	if(my_area in shuttles_shuttle_areas())
		to_chat(user, span_warning("[comp] is already in a shuttle."))
		return OP_OK
	// Count turfs in the area
	var/list/turfs /*: list(/turf) */ = get_current_area_turfs(my_area)
	if(turfs.len > max_area_turfs)
		to_chat(user, span_warning("The new shuttle area is too large."))
		return OP_OK

	var/turf/comp_turf = get_turf(comp)
	var/datum/shuttle/autodock/S = create_landable_shuttle(shuttle_name, comp_turf, my_area)
	play_sfx(src, SFX_EFFECTS_GLASSBR3, vary = FALSE)
	act_message(user, src, MSG_SELF(span_info("You smash %T% on [comp], christening a new landable ship named [S.name]")), \
		MSG_OTHERS(span_notice("%U% smashes %T% on [comp]")), \
		MSG_BLIND(span_notice("You hear glass shattering")))
	log_and_message_admins("Created a new shuttle [S.name]. [ADMIN_JMP(comp_turf)]", user)
	after(comp_turf, 1 SECOND, GLOBAL_PROC_REF(playsound), with = list(comp_turf, 'sound/voice/Serithi/shuttlehere.ogg', 75, 0))
	consume(src, user)

	return OP_OK

/obj/item/champagne/proc/create_landable_shuttle(shuttle_name, turf/start_loc, area/shuttle_area) as /datum/shuttle/autodock/overmap
	// First things first, create the starting location landmark.
	// WARNING - We can't figure out a good base_area or base_turf from inspecttion, as the shuttle is already built!
	// For now its going to just do world.area and z level base turf. Beware!
	var/area/base_area = world.area
	var/base_turf = get_base_turf(get_z(start_loc))
	var/obj/effect/shuttle_landmark/automatic/champagne/starting_landmark = new(start_loc, base_area, base_turf)

	// Okay first things first create the shuttle Override to no areas to prevent runtimes, then add them in.
	var/datum/shuttle/autodock/overmap/shuttle = new /datum/shuttle/autodock/overmap{shuttle_area = list()}(shuttle_name, starting_landmark)
	shuttle.add_shuttle_area(shuttle_area)
	shuttle.refresh_fuel_ports_list() // We added area, refresh
	shuttle.set_docking_codes(null)  // It doesn't get to magically know docking codes.

	// Unfortunately we can't simply call initialize_shuttle because it takes a typepath.
	// I Don't want to rewrite that right now, so we must emulate. This is a special case anyway.
	// Emulation of SSshuttles.initialize_shuttle(): All it does is add to shuttle areas and populate objects
	SSshuttles.note_shuttle_areas(shuttle.shuttle_area)
	shuttle.populate_shuttle_objects()

	// Okay now create the SHIP part
	var/obj/effect/overmap/visitable/ship/landable/champagne/newship = new(start_loc, shuttle_name, shuttle_name)
	// It automatically registers itself with SSshuttles

	log_world("Created new ship [newship] for shuttle [shuttle] at landmark [starting_landmark]")
	return shuttle

//
// Shuttle landmark dynamically generated at runtime by champagne bottle.
//
/obj/effect/shuttle_landmark/automatic/champagne
	flags = SLANDMARK_FLAG_ZERO_G // Don't auto-set

CAPABILITIES(/obj/effect/shuttle_landmark/automatic/champagne)
	param(nameof(base_area), pos = 1)
	param(nameof(base_turf), pos = 2)

//
// Landable ship dynamically created at runtime by champagne bottle.
//
/obj/effect/overmap/visitable/ship/landable/champagne
	desc = "Newly minted space faring vessel."

CAPABILITIES(/obj/effect/overmap/visitable/ship/landable/champagne)
	param(nameof(name), pos = 1)
	param(nameof(shuttle), pos = 2)

