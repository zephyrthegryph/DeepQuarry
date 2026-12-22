// airborne: lazy state of /atom/movable (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, airborne, field), write with STATE_SET(A, airborne, field, value), end it with airborne_clear(A).

/datum/airborne_state
	parent_type = /datum/lazy_state
	/// The fields of one holder's row.
	var/hovering //: num|null
	var/parachute = FALSE as num
	var/parachuting //: num|null
	var/softfall //: num|null
