// carbon_misc: lazy owned state of /mob/living/carbon (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, carbon_misc, field), write with STATE_SET(M, carbon_misc, field, value), end it with carbon_misc_clear(M).

/datum/carbon_misc_state
	var/breath_cycle = 0 as num
	var/germs_rolled_at //: num|null
	/// /mob/living/carbon
	var/last_taste_text = "" as text
	var/synth_reag_processing = TRUE as num
	var/list/addiction_counters //: list(text = num)

/mob/living/carbon
	var/datum/carbon_misc_state/carbon_misc
