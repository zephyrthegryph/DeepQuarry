/// Contract lookup preserves the registered datum's identity.
/datum/system/contracts/proc/contract_by_id(id as text) as /datum/contract
	return contracts_by_id[id]

/// Consoles walk detached keys, never a mutable reference to the owner's registry.
/datum/system/contracts/proc/contract_ids() as /list /*returns: list(/datum/contract|null)*/
	var/list/ids /*: list(/datum/contract|null) */ = list()
	for(var/id in contracts_by_id)
		ids += id
	return ids

/// A human arrived in or left the brig (/area/security/brig Entered()/Exited()): their physical custody may start or end.
/proc/contracts_custody_moved(mob/living/carbon/human/subject) as null
	SScontracts?.refresh_physical_custody(subject)
