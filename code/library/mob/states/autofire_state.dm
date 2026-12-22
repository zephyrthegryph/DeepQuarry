// autofire: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, autofire, field), write with STATE_SET(M, autofire, field, value), end it with autofire_clear(M).

/datum/autofire_state
	var/autofire_delay = 0 as num
	var/autofire_params //: text|null
	var/autofire_target //: num|text|null

CAPABILITIES(/datum/autofire_state)
	ref_one(nameof(autofire_target), /atom, weak = TRUE)


/mob/living
	var/datum/autofire_state/autofire
