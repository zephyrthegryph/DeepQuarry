/// Every capability's hidden verbs plus the type's own hidden_verbs().
/proc/caps_hidden_verbs(atom/holder) as /list /*returns: list(path)*/
	. = list()
	for(var/datum/capability/C as anything in caps_all(holder))
		var/list/hidden /*: list(path) */ = C.hidden_verbs(holder)
		if(hidden)
			. |= hidden


/// The engine's lazy per-atom records, kept in the atom's cap_data under this datum's type so that an atom spends no
/// base-type var on a feature it is not using: a capability entry's cooldowns and look_flash()'s transient visuals.
/// Made on first write (cap_engine_state_make()), read without making one (cap_engine_state_of()); cap_data's teardown
/// (caps_destroy()) deletes it with the atom.
/datum/cap_engine_state
	/// state -> TRUE for the overlays look_flash() is showing now. Lazy.
	var/list/look_flashes //: list(/image|text = num)
	/// The base state look_flash(as_state = TRUE) is showing now, or null.
	var/look_flash_state //: /image|text|null
	/// state -> the token of the flash that owns it, so look_flash_end() ends only its own. Lazy.
	var/list/look_flash_tokens //: list(/image|text = text)
	/// Slots of the entities the atom's draw reads (look.watch()): state_changed() on any of them marks the atom. Lazy.
	var/list/look_watching //: list(text)
	/// The subset of look_watching the draw shows worn or held (look.watch_worn()): each counts in its rx_state.worn_watched. Lazy.
	var/list/look_watching_worn //: list(null|num)
	/// The types look.neighbours() asked for: a turf the atom watches tells it only of a mover of one of these (null: every change). Lazy.
	var/list/look_neighbour_types //: list(path)
	/// Slots of the atoms whose look the atom's draw composes (look.watch_look()): look_published() on any of them marks the atom. Lazy.
	var/alist/look_watching_looks //: alist(num = num)
	/// Slot -> count of the atoms whose draw composes THIS atom's look (look.watch_look()); look_published() marks them. Lazy.
	var/alist/look_watchers //: alist(num = num)
	/// How many times look_published() announced this atom's look (only counted while someone composes it): a draw that composes it keeps the number in its change key.
	var/look_serial = 0 as num

/// A's engine record, or null when the engine has kept nothing for it.
/proc/cap_engine_state_of(atom/A) as /datum/cap_engine_state
	return capability_data(A)?[/datum/cap_engine_state]

/// A's engine record, made when it has none.
/proc/cap_engine_state_make(atom/A) as /datum/cap_engine_state
	var/datum/cap_engine_state/state = capability_data(A)?[/datum/cap_engine_state]
	if(!state)
		state = new
		LAZYSET(capability_runtime(A).data, /datum/cap_engine_state, state)
	return state


// ---- ordering (M1) ----

/// A's capabilities in draw or examine order: list order unless some set layer_order/examine_order.
/// Cached per type (extras append in their own order).
/proc/caps_ordered(atom/A, which as text) as /list /*returns: list(/datum/capability)*/
	var/key = "[A.type]|[which]"
	var/list/ordered = GLOB.caps_order_cache[key]
	if(!ordered)
		ordered = caps_sort(caps_of(A), which)
		GLOB.caps_order_cache[key] = ordered
	return capability_extras(A) ? ordered + caps_sort(capability_extras(A), which) : ordered

GLOBAL_LIST_EMPTY(caps_order_cache) /* ALLOW(cache): a per-(type, order) memo of sorted capability lists, filled on first use and never invalidated */ //: list(text = list(/datum/capability))

/proc/caps_sort(list/caps /*: list(/datum/capability) */, which as text) as /list /*returns: list(/datum/capability)*/
	var/any = FALSE
	for(var/datum/capability/C as anything in caps)
		if(!isnull(which == CAP_ORDER_DRAW ? C.layer_order : C.examine_order))
			any = TRUE
			break
	if(!any)
		return caps
	// Stable: entries without an explicit order keep their list index as the order.
	var/list/keyed = list()
	for(var/i in 1 to length(caps))
		var/datum/capability/C = caps[i]
		var/order = which == CAP_ORDER_DRAW ? C.layer_order : C.examine_order
		keyed += list(list(isnull(order) ? i : order, i, C))
	keyed = sortTim(keyed, GLOBAL_PROC_REF(caps_order_cmp))
	. = list()
	for(var/list/row as anything in keyed)
		. += row[3]

/proc/caps_order_cmp(list/a /*: tuple(num, num, /datum/capability) */, list/b /*: tuple(num, num, /datum/capability) */) as num
	if(a[1] != b[1])
		return a[1] - b[1]
	return a[2] - b[2]


/datum/capability/proc/draw(atom/holder, datum/look/look) as null
	return


/datum/capability/proc/hidden_verbs(atom/holder) as /list /*returns: list(path)*/
	return null


/datum/capability/proc/verbs() as /list /*returns: list(path)*/
	return null
