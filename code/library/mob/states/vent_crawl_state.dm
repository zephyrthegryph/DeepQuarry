// vent_crawl: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, vent_crawl, field), write with STATE_SET(M, vent_crawl, field, value), end it with vent_crawl_clear(M).

/datum/vent_crawl_state
	var/is_ventcrawling = FALSE as num
	var/ventcrawl_layer = 3 as num

/mob/living
	var/datum/vent_crawl_state/vent_crawl
