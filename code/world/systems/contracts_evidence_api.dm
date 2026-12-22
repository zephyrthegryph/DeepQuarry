// Contract-system operations moved from code/modules/contracts/contract_evidence.dm.

/datum/system/contracts/proc/subject_identity(mob/living/subject) as /datum/contract_subject_identity
	if(!subject)
		return null
	var/body_key = "body:[REF(subject)]"
	var/key = subject.mind ? "mind:[REF(subject.mind)]" : body_key
	var/datum/contract_subject_identity/identity = subject_identities[key]
	// A patient may be scanned before a player takes the body. Preserve every
	// existing document/evidence reference by migrating that body's identity to
	// the newly assigned mind instead of minting a second subject ID.
	if(!identity && subject.mind)
		identity = subject_identities[body_key]
		if(identity)
			if(subject_identities)
				subject_identities -= body_key
			subject_identities[key] = identity
	if(!identity)
		identity = new("FS-SUB-[next_serial(contract_subject)]", subject)
		subject_identities[key] = identity
		subject_identities[identity.id] = identity
	else
		identity.update(subject)
	return identity

/datum/system/contracts/proc/resolve_subject(subject_id as text) as /mob/living
	var/datum/contract_subject_identity/identity = subject_identities[subject_id]
	return identity?.current_mob()

/datum/system/contracts/proc/find_mob_by_account(account_number as num) as /mob/living
	for(var/mob/living/subject in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(subject.mind?.initial_account()?.account_number == account_number)
			return subject

/datum/system/contracts/proc/register_evidence(kind as text, subject_id as text, creator_account as num, atom/source, list/payload) as text
	if(!kind)
		return null
	var/id = "FS-EV-[next_serial(contract_evidence)]"
	var/datum/contract_evidence/evidence = new(id, kind, subject_id, creator_account, source, payload)
	rel_add(src, nameof(evidence_by_id), evidence, id)
	emit_contract_event(CONTRACT_EVENT_EVIDENCE_REGISTERED, list(
		"subject_id" = subject_id,
		"actor_account" = creator_account,
		"contract_id" = payload?["contract_id"],
		"evidence_kind" = kind,
		"evidence_ids" = list(id),
	), "evidence-registered:[id]", source)
	return id

/datum/system/contracts/proc/retain_evidence(evidence_id as text) as num
	var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
	if(!evidence)
		return FALSE
	evidence.reference_count++
	return TRUE

/datum/system/contracts/proc/release_evidence(evidence_id as text) as null
	var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
	if(!evidence)
		return
	evidence.reference_count = max(0, evidence.reference_count - 1)
	if(!evidence.reference_count && !evidence.consumed_by)
		unregister_evidence(evidence)

/datum/system/contracts/proc/unregister_evidence(datum/contract_evidence/evidence) as null
	if(!evidence || evidence_by_id[evidence.id] != evidence)
		return
	rel_take(src, nameof(evidence_by_id), key = evidence.id)
	spent(evidence)

/datum/system/contracts/proc/void_evidence(evidence_id as text, reason as text) as num
	var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
	if(!evidence || evidence.consumed_by)
		return FALSE
	evidence.void_reason = reason || "Voided by the issuing office."
	if(!evidence.reference_count)
		unregister_evidence(evidence)
	return TRUE

/datum/system/contracts/proc/bind_evidence_subject(evidence_id as text, subject_id as text) as num
	var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
	if(!evidence || evidence.consumed_by || (evidence.subject_id && evidence.subject_id != subject_id))
		return FALSE
	evidence.subject_id = subject_id
	return TRUE

/// Atomic consume: either every supplied record is available and bound, or none are consumed.
/datum/system/contracts/proc/consume_evidence(list/evidence_ids /*: list(null|text) */, contract_id as text) as num
	if(!evidence_available(evidence_ids) || !contract_id)
		return FALSE
	var/list/unique_ids = list()
	for(var/evidence_id in evidence_ids)
		unique_ids += evidence_id
	for(var/evidence_id in unique_ids)
		var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
		evidence.consumed_by = contract_id
		STAMP(evidence, consumed_at, CLOCK_WORLD)
	emit_contract_event(CONTRACT_EVENT_EVIDENCE_CONSUMED, list(
		"contract_id" = contract_id,
		"evidence_ids" = unique_ids.Copy(),
		"metrics" = list("evidence_count" = length(unique_ids)),
		"detail" = "Authenticated evidence consumed by [contract_id]",
	), "evidence-consumed:[contract_id]:[jointext(unique_ids, ",")]" )
	return TRUE

/datum/system/contracts/proc/evidence_available(list/evidence_ids /*: list(null|text) */) as num
	if(!length(evidence_ids))
		return FALSE
	var/list/unique_ids /*: list(text) */ = list()
	for(var/evidence_id in evidence_ids)
		if(!evidence_id || (evidence_id in unique_ids))
			return FALSE
		var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
		if(!evidence || evidence.consumed_by || evidence.void_reason)
			return FALSE
		unique_ids += evidence_id
	return TRUE

/datum/system/contracts/proc/evidence_summary(contract_id as text) as /list /*returns: list(text = num)*/
	var/registered = 0
	var/consumed = 0
	for(var/id in evidence_by_id)
		var/datum/contract_evidence/evidence = evidence_by_id[id]
		registered++
		if(evidence.consumed_by == contract_id)
			consumed++
	return list("registered" = registered, "consumed" = consumed)

/datum/system/contracts/proc/authenticated_scan_payload(obj/item/paper/paper) as /list /*returns: list(text = json)*/
	var/evidence_id = paper?.medical_scan_evidence?["evidence_id"]
	var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
	if(!evidence || evidence.kind != CONTRACT_EVIDENCE_MEDICAL_SCAN || evidence.consumed_by || evidence.void_reason)
		return null
	var/list/result = deepCopyList(evidence.payload)
	result["evidence_id"] = evidence.id
	return result

/// TRUE when an authenticated scan payload claims a time that has not come yet (a scan cannot be from the future).
/datum/system/contracts/proc/scan_is_from_the_future(list/scan_evidence) as num
	var/datum/contract_evidence/evidence = evidence_by_id[scan_evidence["evidence_id"]]
	return evidence && ELAPSED(evidence, occurred_at, CLOCK_WORLD) < 0

/datum/system/contracts/proc/schedule_contract_evidence_prune(contract_id as text) as null
	after(src, CONTRACT_EVIDENCE_RETENTION, PROC_REF(prune_contract_evidence), with = list(contract_id))

/datum/system/contracts/proc/prune_contract_evidence(contract_id as text) as null
	for(var/evidence_id in evidence_by_id.Copy())
		var/datum/contract_evidence/evidence = evidence_by_id[evidence_id]
		if(evidence.consumed_by == contract_id || evidence.payload?["contract_id"] == contract_id)
			unregister_evidence(evidence)
