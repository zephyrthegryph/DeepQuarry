// vore_fx: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, vore_fx, field), write with STATE_SET(M, vore_fx, field, value), end it with vore_fx_clear(M).

/datum/vore_fx_state
	/// /mob/living
	var/absorbing_prey = 0 as num
	var/appendage_alt_setting = FALSE as num
	var/digestion_in_progress = FALSE as num
	var/drain_finalized = 0 as num
	var/eggs = 0 as num
	var/flight_vore = FALSE as num
	var/liquidbelly_visuals = TRUE as num
	var/prey_controlled = FALSE as num
	var/stuffing_feeder = FALSE as num
	/// / Set while a vomit is on its way (between the first wave of nausea and puke_recovered()).
	var/vomiting //: num|null

/mob/living
	var/datum/vore_fx_state/vore_fx
