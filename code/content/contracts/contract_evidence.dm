/// A round-stable identity follows a mind through cloning and resleeving.
/datum/contract_subject_identity
	var/id //: num|text|null
	/// The subject's mind (a relation view: follows cloning and resleeving, null once it is deleted).
	var/datum/mind/subject_mind
	var/account_number as num|null
	var/display_name //: text|null
	/// The body last seen (a relation view).
	var/mob/living/body
	/// When custody last ended (0 = never).
	var/custody_ended_at = 0 as num

CAPABILITIES(/datum/contract_subject_identity)
	ref_one(nameof(subject_mind), /datum/mind)
	ref_one(nameof(body), /mob/living)

/datum/contract_subject_identity/New(_id as num|text, mob/living/subject)
	. = ..()
	id = _id
	update(subject)

/datum/contract_subject_identity/proc/update(mob/living/subject) as null
	if(!subject)
		return
	if(subject.mind)
		rel_set(src, nameof(subject_mind), subject.mind)
		account_number = subject.mind.initial_account()?.account_number
	display_name = subject.real_name
	rel_set(src, nameof(body), subject)

/datum/contract_subject_identity/proc/current_mob() as /mob/living
	if(subject_mind)
		if(istype(subject_mind.current))
			return subject_mind.current
	if(account_number)
		return SScontracts?.find_mob_by_account(account_number)
	if(istype(body))
		return body

/// Immutable evidence provenance. Payloads are copied on registration.
/datum/contract_evidence
	var/id //: num|text|null
	var/kind //: num|text|null
	var/subject_id //: text|null
	var/created_at = 0 as num
	/// When the thing the evidence shows happened (a body scan's time, from its payload; 0 when it carries none).
	var/occurred_at = 0 as num
	var/creator_account //: num|text|null
	var/source_ref //: num|text|null
	var/consumed_by as text|null
	var/consumed_at = 0 as num
	var/reference_count = 0 as num
	var/void_reason //: text|null
	var/list/payload //: list(text = json)

/datum/contract_evidence/New(_id as num|text, _kind as num|text, _subject_id as text, _creator_account as num|text, atom/source, list/_payload)
	. = ..()
	id = _id
	kind = _kind
	subject_id = _subject_id
	creator_account = _creator_account
	source_ref = source ? handle_of(source) : null
	STAMP(src, created_at, CLOCK_WORLD)
	payload = _payload ? deepCopyList(_payload) : list()
	if(isnum(payload["scan_time"]))
		occurred_at = num_or_null(payload["scan_time"])

/obj/item/paper/proc/attach_contract_evidence(evidence_id as text) as num
	if(!evidence_id)
		return FALSE
	if(carried_evidence_id != evidence_id)
		release_carried_evidence()
		if(SScontracts.retain_evidence(evidence_id))
			carried_evidence_id = evidence_id
	medical_scan_evidence = list("evidence_id" = evidence_id)
	return TRUE
