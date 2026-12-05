// vitals_slot: lazy owned state of /mob/living/carbon/human (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, vitals_slot, field), write with STATE_SET(M, vitals_slot, field, value), end it with vitals_clear(M).

/datum/vitals_slot_state
	var/last_bodytemperature
	var/last_neural_load
	var/last_radiation

/mob/living/carbon/human
	var/datum/vitals_slot_state/vitals_slot
