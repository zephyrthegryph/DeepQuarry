// item_misc: lazy state of /obj/item (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, item_misc, field), write with STATE_SET(A, item_misc, field, value), end it with item_misc_clear(A).

/datum/item_misc_state
	parent_type = /datum/lazy_state
	/// base_vars wave 3
	var/cleaving = FALSE as num
	var/clothing_channel_colors //: text|null
	var/d_mult_old = 1 as num
	var/digest_stage //: num|null
	var/item_tf_spawn_allowed = FALSE as num
	var/tether_path //: path|null
	var/trash_eatable = TRUE as num
	var/worn_layer //: num|null
	/// / TRUE while the item is held up to zoom (a scope, binoculars): set and cleared by the item_zoom remote view.
	var/zoom = FALSE as num
	var/list/ckeys_allowed_itemspawn //: list(text)
	var/list/user_vars_remembered //: list(text = json|path|/datum|/client|/file|/icon)
	var/list/user_vars_to_edit //: list(text = json|path|/datum|/client|/file|/icon)
	var/list/warned_of_possession //: list(text)
