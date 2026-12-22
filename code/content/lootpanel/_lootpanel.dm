/**
 * ## Loot panel
 * A datum that stores info containing the contents of a turf.
 * Handles opening the lootpanel UI and searching the turf for items.
 */
/datum/lootpanel
	/// The owner of the panel
	var/tmp/client/owner
	/// The list of all search objects indexed (owned).
	var/list/datum/search_object/searchables = list() // ALLOW(instance_list): the search results are live per-panel state: always in use, so a lazy list saves nothing
	/// The search_objects needing processed (a relation list: searchables owns them)
	var/list/datum/search_object/to_image
	/// We've been notified about client version
	var/notified = FALSE as num
	/// The turf being searched
	var/tmp/turf/source_turf
	/// TRUE while icons are left to generate (was SSlooting): the step runs on its own until the queue is empty.
	var/tmp/imaging = FALSE as num

CAPABILITIES(/datum/lootpanel)
	owns_many(nameof(searchables), /datum/search_object)
	ref_many(nameof(to_image), /datum/search_object)
	every(0.5 SECONDS, then(PROC_REF(image_step)), when = nameof(imaging))
	interface("LootPanel")
	ui_shape(contents = list_of(row(icon_state = nullable(schema_text()), icon = nullable(schema_text()), name = schema_text(), path = nullable(schema_text()), ref = num())), is_blind = bool(), searching = int())
	op("refresh", ui_act("refresh"), then(PROC_REF(ui_act_refresh)))
	op("grab", ui_act("grab", arg("ref", schema_ref(/datum/search_object)), arg("ctrl", bool(), optional = TRUE), arg("middle", bool(), optional = TRUE), arg("shift", bool(), optional = TRUE), arg("alt", bool(), optional = TRUE), arg("right", bool(), optional = TRUE)), then(PROC_REF(ui_act_grab)))
	ref_one(nameof(owner))
	ref_one(nameof(source_turf))

/datum/lootpanel/New(client/owner)
	. = ..()

	rel_set(src, nameof(owner), owner)

// its searched contents are reset.
/datum/lootpanel/on_destroy(force as num)
	reset_contents()
	..()

/datum/lootpanel/tgui_close(mob/user)
	. = ..()

	rel_clear(src, nameof(source_turf))
	reset_contents()

/// /datum/lootpanel's window data.
/datum/lootpanel/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()

	data["contents"] = get_contents()
	data["is_blind"] = !!user.is_blind()
	data["searching"] = length(to_image)

	return data

/datum/lootpanel/tgui_status(mob/user, datum/tgui_state/state)
	// note: different from /tg/, we prohibit non-viewers from trying to update the window and close it automatically for them
	if(!(user in exterior_viewers(source_turf())))
		return STATUS_CLOSE

	if(user.incapacitated())
		return STATUS_DISABLED

	return STATUS_INTERACTIVE

/datum/lootpanel/proc/ui_act_refresh(datum/act/op/A) as null
	return populate_contents()

/// The source_turf this refers to (a relation view: null once that is deleted).
/datum/lootpanel/proc/source_turf() as /turf
	return source_turf

/// The owner this refers to (a relation view: null once that is deleted).
/datum/lootpanel/proc/owner() as /client
	return owner

