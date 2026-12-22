// Shared effect procs of ops (doc/rewrite/interactions.md §5a): types point their then() at these instead of writing the same two-line effect each.

// ---- The shared effects as op handlers ----
// A converted type's op names one of these in its then() where its legacy interaction named the shared effect above
// (tools/dx/codemods/interact_declare.py, SHARED_OPS): op_<name> does what interaction_<name> did.

/atom/proc/op_open_ui(datum/act/op/A) as null
	tgui_interact(A.actor)

/obj/machinery/proc/op_open_ui_powered(datum/act/op/A) as null
	if(!operable())
		return
	tgui_interact(A.actor)

/obj/machinery/proc/op_open_ui_powered_fingerprint(datum/act/op/A) as null
	add_fingerprint(A.actor)
	op_open_ui_powered(A)

/atom/proc/op_interact(datum/act/op/A) as null
	interact(A.actor)

/// Takes the input and does nothing with it.
/atom/proc/op_swallow(datum/act/op/A) as null
	return

/// The item (or the silicon's use) as an empty-hand touch.
/atom/proc/op_as_touch(datum/act/op/A) as null
	attack_hand(A.actor)

/// A fingerprint, and the next op takes the input.
/atom/proc/op_fingerprint(datum/act/op/A) as num
	add_fingerprint(A.actor)
	return OP_DECLINE

/// A rapid part exchange device swaps the machine's parts; one that swapped nothing lets the next op take the input.
/obj/machinery/proc/op_part_replacement(datum/act/op/A) as num
	return default_part_replacement(A.actor, A.held) ? OP_OK : OP_DECLINE
