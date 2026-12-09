// capture: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, capture, field), write with STATE_SET(M, capture, field, value), end it with capture_clear(M).

/datum/capture_state
	/// /mob/living
	var/capture_caught = FALSE as num
	/// TRUE once the mob has got out of a crystal on its own: it is not caught again (whether it may be caught at all is pref_allows(PREF_CAPTURE_CRYSTAL)).
	var/capture_escaped = FALSE as num

/mob/living
	var/datum/capture_state/capture
