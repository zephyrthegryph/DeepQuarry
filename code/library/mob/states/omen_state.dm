// omen: lazy owned state of /mob/living (storage contract, doc/rewrite/storage_contract.md). It does not exist until the first write;
// read a field with STATE_GET(M, omen, field), write with STATE_SET(M, omen, field, value), end it with omen_clear(M).

/datum/omen_state
	/// / Base damage from negative events (lazy state field omen_damage, default 1). Cursed take 25% of this damage.
	var/omen_damage = 1 as num
	/// / If we want to do more evil events, such as spontaneous combustion (lazy state field omen_evil, default TRUE).
	var/omen_evil = TRUE as num
	var/omen_incidents = INFINITY as num
	var/omen_luck = 1 as num
	var/omen_safe_disposals = FALSE as num
	var/omen_vorish = TRUE as num

/mob/living
	var/datum/omen_state/omen
