/**
 * ## Search Object
 * An object for content lists. Compacted item data.
 */
/datum/search_object
	/// Item we're indexing
	var/tmp/atom/item
	/// Url to the image of the object
	var/icon as text|null
	/// Icon state, for inexpensive icons
	var/icon_state as text|null
	/// Name of the original object
	var/name as text|null
	/// Typepath of the original object for ui grouping
	var/path //: path|null

CAPABILITIES(/datum/search_object)
	ref_one(nameof(item), /atom)

/datum/search_object/New(client/owner, atom/item)
	. = ..()

	rel_set(src, nameof(item), item)
	name = item.name
	if(isobj(item))
		path = item.type

	if(isturf(item))
		observe(item, /datum/notice/turf_change, src, then(PROC_REF(on_turf_change)))
	else
		// Lest we find ourselves here again, this is intentionally stupid.
		// It tracks items going out and user actions, otherwise they can refresh the lootpanel.
		// If this is to be made to track everything, we'll need to make a new signal to specifically create/delete a search object
		observe(item, /datum/notice/item_pickup, src, then(PROC_REF(on_item_moved)))
		observe(item, /datum/notice/moved, src, then(PROC_REF(on_item_moved)))
		observe(item, /datum/notice/qdeleting, src, then(PROC_REF(on_item_moved)))

	// Icon generation conditions //////////////
	// Condition 1: Icon is complex
	if(ismob(item) || length(item.overlays) > 0)
		return

	// Condition 2: Can't get icon path
	if(!isfile(item.icon) || !length("[item.icon]"))
		return

	// Condition 3: Using opendream
#if defined(OPENDREAM) || defined(UNIT_TESTS)
	return
#else
	// Condition 4: Using older byond version
	var/build = owner.byond_build
	var/version = owner.byond_version
	if(build < 515 || (build == 515 && version < 1635))
		icon = "n/a"
		return

	icon = "[item.icon]"
	icon_state = item.icon_state
#endif

/// Generates the icon for the search object. This is the expensive part.
/datum/search_object/proc/generate_icon(client/owner) as null
	set_icon(costly_icon2html(item(), owner, sourceonly = TRUE))

/// Parent item has been altered, search object no longer valid
/datum/search_object/proc/on_item_moved(datum/act/notice/N) as null
	SHOULD_NOT_SLEEP(TRUE)

	if(QDELETED(src))
		return

	spent(src)

/// Parent tile has been altered, entire search needs reset
/datum/search_object/proc/on_turf_change(datum/notice/turf_change/A) as null
	SHOULD_NOT_SLEEP(TRUE)
	turf_change_then(A.post_change_callbacks, src, PROC_REF(turf_changed))

/// The parent tile has changed (post_change_callbacks): this search is stale and goes.
/datum/search_object/proc/turf_changed(turf/new_turf) as null
	spent(src)

/// The item this refers to (a relation view: null once that is deleted).
/datum/search_object/proc/item() as /atom
	return item
