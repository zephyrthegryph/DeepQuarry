// trait_injection: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, trait_injection, field), write with STATE_SET(M, trait_injection, field, value), end it with trait_injection_clear(M).

/datum/trait_injection_state
	var/trait_injection_amount = 5 as num
	var/trait_injection_selected //: text|null
	var/trait_injection_verb = "bite" as text
	var/list/trait_injection_reagents //: list(text)

/mob/living
	var/datum/trait_injection_state/trait_injection
