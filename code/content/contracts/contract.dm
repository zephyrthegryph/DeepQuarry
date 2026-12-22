/datum/contract_audit_entry
	var/time = 0 as num
	var/category //: text|null
	var/detail //: text|null

/datum/contract_audit_entry/New(_category as text, _detail as text)
	. = ..()
	STAMP(src, time, CLOCK_WORLD)
	category = _category
	detail = _detail

/proc/contract_unit_test_mode() as num
	#ifdef CITESTING
	return TRUE
	#else
	return FALSE
	#endif

/// One selectable term within a generic contract negotiation clause.
/datum/contract_clause_option
	var/id //: text|null
	var/title //: text|null
	var/description //: text|null
	var/station_reward_delta = 0 as num
	var/department_reward_delta = 0 as num
	var/staff_reward_delta = 0 as num
	var/station_reputation_delta = 0 as num
	var/department_reputation_delta = 0 as num
	var/staff_reputation_delta = 0 as num
	var/deadline_delta = 0 as num
	/// Generic gameplay semantics selected by this option. Contract subtypes
	/// consume named values without coupling the negotiation engine to content.
	var/list/effects //: list(text = num|text|list(text = num))

/datum/contract_clause_option/New(_id as text, _title as text, _description as text)
	. = ..()
	id = _id
	title = _title
	description = _description
	effects = list()

/proc/make_contract_clause_option(id as text, title as text, description as text, station_money = 0 as num, department_money = 0 as num, staff_money = 0 as num, station_rep = 0 as num, department_rep = 0 as num, staff_rep = 0 as num, deadline_change = 0 as num, list/effects) as /datum/contract_clause_option
	var/datum/contract_clause_option/option = new(id, title, description)
	option.station_reward_delta = station_money
	option.department_reward_delta = department_money
	option.staff_reward_delta = staff_money
	option.station_reputation_delta = station_rep
	option.department_reputation_delta = department_rep
	option.staff_reputation_delta = staff_rep
	option.deadline_delta = deadline_change
	option.effects = effects?.Copy() || list()
	return option

/// A mutually-exclusive group of terms. Definitions may add any number of these.
/datum/contract_negotiation_clause
	var/id //: text|null
	var/title //: text|null
	var/description //: text|null
	var/default_option_id //: text|null
	var/list/options //: list(text = /datum/contract_clause_option)

CAPABILITIES(/datum/contract_negotiation_clause)
	owns_many(nameof(options))

/datum/contract_negotiation_clause/New(_id as text, _title as text, _description as text)
	. = ..()
	id = _id
	title = _title
	description = _description
	rel_take_all(src, nameof(options))


/datum/contract_negotiation_clause/proc/add_option(datum/contract_clause_option/option, make_default = FALSE as num) as num
	if(!option?.id || options?[option.id])
		return FALSE
	rel_add(src, nameof(options), option, option.id)
	if(make_default || !default_option_id)
		default_option_id = option.id
	return TRUE

/// A definition made once by its system at world setup and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/contract_definition)
/// Immutable authoring datum. Gameplay content will subtype this later; the
/// infrastructure intentionally registers no concrete definitions yet.
/datum/contract_definition
	abstract_type = /datum/contract_definition
	var/id as text|null
	var/title = "Contract" as text
	var/description = "" as text
	var/scope = CONTRACT_SCOPE_STATION as text
	var/department as text|null
	var/issuer_name = "External issuer" as text
	var/issuer_faction as text|null
	var/reward = 0 as num
	var/initial_offers = 0 as num
	var/offer_duration = 15 MINUTES as num
	/// Expected completion window used to curate a mix of quick and strategic
	/// work before the concrete contract is materialized.
	var/expected_duration = 40 MINUTES as num
	var/offer_kind = CONTRACT_OFFER_OPPORTUNITY as text
	var/offer_cooldown = CONTRACT_DEFAULT_OFFER_COOLDOWN as num
	var/repeat_cooldown = CONTRACT_DEFAULT_REPEAT_COOLDOWN as num
	var/candidate_duration = 15 MINUTES as num
	var/auto_replace = FALSE as num
	var/max_simultaneous = 1 as num
	var/deadline_grace_duration = CONTRACT_DEFAULT_GRACE_DURATION as num
	var/contract_type = /datum/contract //: path

/datum/contract_definition/proc/is_available(list/context /*: list(text = json|path|/datum) */) as num
	return TRUE

/datum/contract_definition/proc/candidate_key(list/context /*: record(offer_key = text|null, * = json|path|/datum) */) as text
	return context?["offer_key"] || id

/datum/contract_definition/proc/board_key(list/context /*: list(text = json|path|/datum) */) as text
	switch(scope)
		if(CONTRACT_SCOPE_STATION)
			return CONTRACT_SCOPE_STATION
		if(CONTRACT_SCOPE_DEPARTMENT)
			var/target_department = department || context?["department"]
			return target_department ? "[CONTRACT_SCOPE_DEPARTMENT]:[target_department]" : null
		if(CONTRACT_SCOPE_PERSONAL)
			var/owner_account = context?["owner_account"]
			return owner_account ? "[CONTRACT_SCOPE_PERSONAL]:[owner_account]" : null

/datum/contract_definition/proc/offer_remains_available(datum/contract/contract) as num
	return is_available(contract.offer_context)

/datum/contract_definition/proc/active_remains_possible(datum/contract/contract) as num
	return TRUE

/// Final event-driven feasibility reconciliation at acceptance time. Definitions
/// may scale terms to the live crew or reject a missing hard dependency.
/datum/contract_definition/proc/prepare_accept(datum/contract/contract, datum/money_account/accepting_account, mob/living/user, atom/source) as num
	return TRUE

/// Return TRUE after making a viable amendment. Returning FALSE withdraws the
/// impossible contract without penalty.
/datum/contract_definition/proc/amend_impossible_contract(datum/contract/contract, reason as text) as num
	return FALSE

/datum/contract_definition/proc/create_contract(list/context /*: list(text = json|path|/datum) */) as /datum/contract
	if(!is_available(context))
		return null
	var/datum/contract/contract = new contract_type
	contract.title = title
	contract.description = description
	contract.scope = scope
	contract.department = department
	contract.issuer_name = issuer_name
	contract.issuer_faction = issuer_faction
	contract.reward = reward
	contract.definition_id = id
	contract.offer_kind = text_or_null(context?["offer_kind"]) || offer_kind
	contract.offer_key = text_or_null(context?["offer_key"]) || candidate_key(context)
	contract.offer_reason = text_or_null(context?["offer_reason"]) || "Direct offer creation"
	contract.board_key = text_or_null(context?["board_key"]) || board_key(context)
	contract.offer_context = context ? deepCopyList(context) : list()
	contract.deadline_grace_duration = deadline_grace_duration
	configure_contract(contract, context)
	finalize_contract_authoring(contract, context)
	if(!contract.finalize_offer(offer_duration))
		spent(contract)
		return null
	return contract

/datum/contract_definition/proc/configure_contract(datum/contract/contract, list/context /*: list(text = json|path|/datum) */) as null
	return

/// Last authoring pass after a concrete definition has added its objectives.
/// Families use this to derive negotiation choices from the finished contract.
/datum/contract_definition/proc/finalize_contract_authoring(datum/contract/contract, list/context /*: list(text = json|path|/datum) */) as null
	return

/datum/contract
	var/id as text|null
	var/definition_id as text|null
	var/title = "Untitled contract" as text
	var/description = "" as text
	var/scope = CONTRACT_SCOPE_STATION as text
	var/state = CONTRACT_OFFERED as text
	var/issuer_name = "External issuer" as text
	var/issuer_faction //: text|null
	var/department //: text|null
	var/owner_account_number as num|null
	var/funding_mode = CONTRACT_FUNDING_EXTERNAL as text
	var/datum/money_account/funding_account
	var/reward = 0 as num
	var/escrow_balance = 0 as num
	/// Cumulative award already settled through project milestones. Final
	/// settlement pays only the remainder, so every tranche is exactly-once.
	var/paid_reward = 0 as num
	var/paid_station_reward = 0 as num
	var/paid_department_reward = 0 as num
	var/paid_staff_reward = 0 as num
	/// Set only after every planned recipient has accepted the complete payout.
	/// This prevents a later lifecycle error from paying the same contract twice.
	var/payout_distributed = FALSE as num
	var/station_share = 1 as num
	var/department_share = 0 as num
	var/contributor_share = 0 as num
	var/station_reputation_reward = 0 as num
	var/department_reputation_reward = 0 as num
	var/personal_reputation_reward = 0 as num
	COOLDOWN_DECLARE(deadline)
	var/deadline_duration = 0 as num
	var/deadline_grace_duration = CONTRACT_DEFAULT_GRACE_DURATION as num
	COOLDOWN_DECLARE(grace_until)
	COOLDOWN_DECLARE(offer_expires_at)
	var/accepted_at = 0 as num
	var/accepted_by_account = 0 as num
	var/closed_at = 0 as num
	var/offer_kind = CONTRACT_OFFER_OPPORTUNITY as text
	var/offer_key //: text|null
	var/board_key //: text|null
	var/offer_reason //: text|null
	var/closure_code //: text|null
	var/list/offer_context //: list(text = json)
	var/list/requirements //: list(/datum/contract_requirement)
	var/list/children //: list(/datum/contract)
	var/datum/contract/parent
	var/list/contributions //: list(text = num)
	var/list/contributor_names //: list(text = text)
	var/list/audit_log //: list(/datum/contract_audit_entry)
	var/list/negotiation_clauses //: list(text = /datum/contract_negotiation_clause)
	var/list/negotiation_selections //: list(text = text)
	var/list/negotiated_effects //: list(text = num|text|list(text = num))
	var/negotiation_locked = FALSE as num
	var/base_terms_captured = FALSE as num
	var/base_reward = 0 as num
	var/base_deadline_duration = 0 as num
	var/base_station_reputation_reward = 0 as num
	var/base_department_reputation_reward = 0 as num
	var/base_personal_reputation_reward = 0 as num
	var/negotiated_station_bonus = 0 as num
	var/negotiated_department_bonus = 0 as num
	var/negotiated_staff_bonus = 0 as num
	var/standing_score = 0 as num
	var/standing_tier = AFFILIATION_NEUTRAL as text
	var/standing_reward_modifier = 0 as num
	/// Additional station-level faction consequences selected by negotiation.
	var/list/secondary_faction_reputation_rewards //: list(text = num)

CAPABILITIES(/datum/contract)
	ref_one(nameof(funding_account), /datum/money_account)
	// Parent and child references clear when either end disappears.
	links(/datum/contract::parent, /datum/contract::children, b_many = TRUE)
	owns_many(nameof(audit_log))
	owns_many(nameof(requirements))
	owns_many(nameof(negotiation_clauses))

/datum/contract/New()
	. = ..()
	contributions = list()
	contributor_names = list()
	rel_take_all(src, nameof(audit_log))
	rel_take_all(src, nameof(negotiation_clauses))
	negotiation_selections = list()
	negotiated_effects = list()
	secondary_faction_reputation_rewards = list()


// an active contract unsubscribes and leaves SScontracts (before phase 4
// deletes its owned requirements, which unsubscribing still reads).
/datum/contract/lifecycle_dematerialize()
	..()
	if(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE))
		unsubscribe_events()
	SScontracts?.unregister_contract(src)


/datum/contract/proc/finalize_offer(duration as num) as num
	if(state != CONTRACT_OFFERED || !isnum(duration) || duration <= 0)
		return FALSE
	capture_base_terms()
	recalculate_negotiated_terms()
	if(validate() || (!id && !SScontracts.register_contract(src)))
		return FALSE
	if(!length(audit_log))
		audit(CONTRACT_AUDIT_CREATED, "Contract offered by [issuer_name].")
	audit(CONTRACT_AUDIT_OFFER, "Published on [board_key || "the contract board"]: [offer_reason || "eligible offer"].")
	COOLDOWN_START(src, offer_expires_at, duration)
	after(src, duration, PROC_REF(expire_offer), key = "offer_timer")
	return TRUE

/datum/contract/proc/expire_offer() as null
	if(state == CONTRACT_OFFERED)
		close(CONTRACT_CANCELLED, CONTRACT_AUDIT_CANCELLED, "The offer expired without acceptance.", CONTRACT_CLOSE_EXPIRED)

/datum/contract/proc/audit(category as text, detail as text) as null
	rel_add(src, nameof(audit_log), new /datum/contract_audit_entry(category, detail))

/datum/contract/proc/add_requirement(datum/contract_requirement/requirement) as num
	if(!requirement || state != CONTRACT_OFFERED)
		return FALSE
	rel_set(requirement, nameof(requirement.contract), src)
	rel_add(src, nameof(requirements), requirement)
	return TRUE

/datum/contract/proc/add_child(datum/contract/child) as num
	if(!child || child == src || child.parent)
		return FALSE
	rel_set(child, nameof(child.parent), src)
	return TRUE

/datum/contract/proc/add_negotiation_clause(datum/contract_negotiation_clause/clause) as num
	if(!clause?.id || state != CONTRACT_OFFERED || negotiation_clauses?[clause.id] || !length(clause.options))
		return FALSE
	rel_add(src, nameof(negotiation_clauses), clause, clause.id)
	negotiation_selections[clause.id] = clause.default_option_id
	return TRUE

/datum/contract/proc/capture_base_terms() as null
	if(base_terms_captured)
		return
	base_terms_captured = TRUE
	base_reward = reward
	base_deadline_duration = deadline_duration
	base_station_reputation_reward = station_reputation_reward
	base_department_reputation_reward = department_reputation_reward
	base_personal_reputation_reward = personal_reputation_reward

/datum/contract/proc/select_negotiation_option(clause_id as text, option_id as text, actor_name as text) as num
	if(state != CONTRACT_OFFERED || negotiation_locked)
		return FALSE
	var/datum/contract_negotiation_clause/clause = negotiation_clauses?[clause_id]
	var/datum/contract_clause_option/option = clause?.options?[option_id]
	if(!option)
		return FALSE
	capture_base_terms()
	negotiation_selections[clause_id] = option_id
	recalculate_negotiated_terms()
	audit(CONTRACT_AUDIT_NEGOTIATION, "[actor_name || "An authorized representative"] selected [clause.title]: [option.title].")
	return TRUE

/datum/contract/proc/recalculate_negotiated_terms() as null
	if(!base_terms_captured)
		return
	negotiated_station_bonus = 0
	negotiated_department_bonus = 0
	negotiated_staff_bonus = 0
	station_reputation_reward = base_station_reputation_reward
	department_reputation_reward = base_department_reputation_reward
	personal_reputation_reward = base_personal_reputation_reward
	deadline_duration = base_deadline_duration
	negotiated_effects.Cut()
	secondary_faction_reputation_rewards.Cut()
	for(var/clause_id in negotiation_clauses)
		var/datum/contract_negotiation_clause/clause = negotiation_clauses?[clause_id]
		var/datum/contract_clause_option/option = clause.options?[negotiation_selections[clause_id]]
		if(!option)
			continue
		negotiated_station_bonus += option.station_reward_delta
		negotiated_department_bonus += option.department_reward_delta
		negotiated_staff_bonus += option.staff_reward_delta
		station_reputation_reward += option.station_reputation_delta
		department_reputation_reward += option.department_reputation_delta
		personal_reputation_reward += option.staff_reputation_delta
		deadline_duration += option.deadline_delta
		for(var/effect_key in option.effects)
			negotiated_effects[effect_key] = LAZYACCESS(option.effects, effect_key)
		var/list/other_reputation = LAZYACCESS(option.effects, "other_faction_reputation")
		for(var/faction_id in other_reputation)
			var/change = other_reputation[faction_id]
			if(!isnum(change) || !change)
				continue
			if(faction_id == issuer_faction)
				station_reputation_reward += change
			else
				secondary_faction_reputation_rewards[faction_id] = (secondary_faction_reputation_rewards[faction_id] || 0) + change
	reward = base_reward + negotiated_station_bonus + negotiated_department_bonus + negotiated_staff_bonus
	on_negotiated_terms_changed()

/// Content may project declarative clause effects into its visible objectives.
/// This is called while an offer is mutable and must not create gameplay state.
/datum/contract/proc/on_negotiated_terms_changed() as null
	return

/datum/contract/proc/negotiated_effect(effect_key as text, fallback as num|text) /*returns: num|text|list(text = num)*/
	return (effect_key in negotiated_effects) ? negotiated_effects[effect_key] : fallback

/datum/contract/proc/negotiated_station_amount() as num
	capture_base_terms()
	return max(0, floor(base_reward * station_share) + negotiated_station_bonus)

/datum/contract/proc/negotiated_department_amount() as num
	capture_base_terms()
	return max(0, floor(base_reward * department_share) + negotiated_department_bonus)

/datum/contract/proc/negotiated_staff_amount() as num
	capture_base_terms()
	var/base_station_amount = floor(base_reward * station_share)
	var/base_department_amount = min(base_reward - base_station_amount, floor(base_reward * department_share))
	return max(0, base_reward - base_station_amount - base_department_amount + negotiated_staff_bonus)

/datum/contract/proc/negotiation_complete() as num
	for(var/clause_id in negotiation_clauses)
		var/datum/contract_negotiation_clause/clause = negotiation_clauses?[clause_id]
		if(!clause.options?[negotiation_selections[clause_id]])
			return FALSE
	return TRUE

/datum/contract/proc/validate() as text
	capture_base_terms()
	recalculate_negotiated_terms()
	if(!length(title) || !(scope in list(CONTRACT_SCOPE_STATION, CONTRACT_SCOPE_DEPARTMENT, CONTRACT_SCOPE_PERSONAL)))
		return "Invalid identity or scope."
	if(scope == CONTRACT_SCOPE_DEPARTMENT && !department)
		return "Department contracts require a department."
	if(scope == CONTRACT_SCOPE_PERSONAL && !owner_account_number)
		return "Personal contracts require an owner account."
	if(reward < 0 || station_share < 0 || department_share < 0 || contributor_share < 0)
		return "Invalid reward distribution."
	if(abs((station_share + department_share + contributor_share) - 1) > 0.001)
		return "Reward shares must total 100%."
	if(!negotiation_complete())
		return "Every negotiation clause requires a selected term."
	if(negotiated_station_amount() + negotiated_department_amount() + negotiated_staff_amount() != reward)
		return "Negotiated reward terms do not reconcile."
	if(!length(requirements) && !length(children))
		return "Contracts require at least one requirement or child milestone."
	return null

/datum/contract/proc/accept(datum/money_account/accepting_account, mob/living/user, atom/source) as num
	var/datum/contract_definition/definition = SScontracts?.definitions[definition_id]
	if(state != CONTRACT_OFFERED || (definition && !definition.prepare_accept(src, accepting_account, user, source)) || validate())
		return FALSE
	if(offer_expires_at && COOLDOWN_LAPSED(src, offer_expires_at))
		expire_offer()
		return FALSE
	if(scope == CONTRACT_SCOPE_PERSONAL && accepting_account?.account_number != owner_account_number)
		return FALSE
	if(!id && !SScontracts.register_contract(src))
		return FALSE
	if(funding_mode == CONTRACT_FUNDING_INTERNAL && reward > 0)
		if(!funding_account?.debit(reward, "Contract escrow [id]", title, "Contracts", FALSE))
			return FALSE
		escrow_balance = reward
	negotiation_locked = TRUE
	var/old_state = state
	if(after_pending(src, "offer_timer"))
		cancel_after(src, "offer_timer")
	offer_expires_at = 0
	state = CONTRACT_ACTIVE
	STAMP(src, accepted_at, CLOCK_WORLD)
	accepted_by_account = accepting_account?.account_number || contract_account_for_mob(user)?.account_number
	if(deadline_duration > 0)
		COOLDOWN_START(src, deadline, deadline_duration)
	if(COOLDOWN_RUNNING(src, deadline))
		after(src, deadline - world.time, PROC_REF(check_deadline), key = "deadline_timer")
	SScontracts.set_contract_state(src, old_state, state)
	subscribe_events()
	for(var/datum/contract_requirement/requirement in requirements)
		requirement.on_contract_activated()
	// on_accepted() may discover the contract cannot actually run (no market
	// route, no operative authorization, ...) and withdraw it. In that case the
	// contract was never accepted: no audit line, no broadcast, no TRUE.
	if(!on_accepted(user, source))
		return FALSE
	audit(CONTRACT_AUDIT_ACCEPTED, "Contract accepted.")
	SScontracts?.handle_contract_accepted(src)
	if(offer_kind == CONTRACT_OFFER_OPPORTUNITY)
		SScontracts?.replay_post_trigger_events(src)
	return TRUE

/// Post-activation hook. Return FALSE (after withdrawing) to abort the
/// acceptance; the contract is then reported to the caller as not accepted.
/datum/contract/proc/on_accepted(mob/living/user, atom/source) as num
	return TRUE

/datum/contract/proc/ui_details(mob/living/user) as /list /*returns: list(text = json)*/
	return null

/datum/contract/proc/check_deadline() as null
	if(state == CONTRACT_ACTIVE && deadline && COOLDOWN_LAPSED(src, deadline))
		if(deadline_grace_duration > 0)
			enter_grace()
		else
			fail("The deadline expired.")
	else if(state == CONTRACT_GRACE && grace_until && COOLDOWN_LAPSED(src, grace_until))
		fail("The evidence grace period expired.")

/datum/contract/proc/enter_grace() as num
	if(state != CONTRACT_ACTIVE || deadline_grace_duration <= 0)
		return FALSE
	var/old_state = state
	state = CONTRACT_GRACE
	COOLDOWN_START(src, grace_until, deadline_grace_duration)
	after(src, deadline_grace_duration, PROC_REF(check_deadline), key = "deadline_timer")
	SScontracts.set_contract_state(src, old_state, state)
	audit(CONTRACT_AUDIT_GRACE, "The operational deadline passed; already-prepared evidence has [DisplayTimeText(deadline_grace_duration)] to arrive.")
	SScontracts?.notify_contract(src, "Contract [id] entered its evidence grace period.")
	return TRUE

/datum/contract/proc/subscribe_events() as null
	for(var/datum/contract_requirement/requirement in requirements)
		for(var/event_type in requirement.event_types)
			SScontracts.subscribe(src, event_type)

/datum/contract/proc/unsubscribe_events() as null
	for(var/datum/contract_requirement/requirement in requirements)
		for(var/event_type in requirement.event_types)
			SScontracts.unsubscribe(src, event_type)
		requirement.on_contract_closed()

/datum/contract/proc/receive_event(datum/contract_event/event) as num
	if(!(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	if(state == CONTRACT_ACTIVE && deadline && ELAPSED(src, deadline, CLOCK_WORLD) > 0)
		check_deadline()
	if(!(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	var/matched = FALSE
	for(var/datum/contract_requirement/requirement in requirements)
		if(event.event_type in requirement.event_types)
			matched = requirement.handle_event(event) || matched
	return matched

/datum/contract/proc/record_contribution(account_number as num, amount as num, detail as text, contributor_name as text) as num
	if(!account_number || !isnum(amount) || amount <= 0)
		return FALSE
	var/key = "[account_number]"
	contributions[key] = (contributions[key] || 0) + amount
	if(!contributor_name)
		var/datum/money_account/account = get_account(account_number)
		contributor_name = account?.owner_name
	if(contributor_name)
		contributor_names[key] = contributor_name
	if(detail)
		audit(CONTRACT_AUDIT_PROGRESS, "[contributor_name || "Account [account_number]"]: [detail]")
	return TRUE

/datum/contract/proc/reconcile_completion() as num
	if(!(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	for(var/datum/contract_requirement/requirement in requirements)
		if(requirement.required && requirement.state != CONTRACT_REQUIREMENT_COMPLETE)
			return FALSE
	for(var/datum/contract/child in children)
		if(child.state != CONTRACT_COMPLETED)
			return FALSE
	return complete()

/datum/contract/proc/complete() as num
	if(!(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	if(!payout())
		// Gameplay is already complete. An unavailable finance account must not
		// turn an otherwise successful contract into a deadline failure while it
		// waits for the account-status signal that retries payment.
		if(after_pending(src, "deadline_timer"))
			cancel_after(src, "deadline_timer")
		deadline = 0
		grace_until = 0
		audit(CONTRACT_AUDIT_PAYMENT, "Completion is verified, but payment is deferred until every recipient account can accept its share.")
		SScontracts?.notify_contract(src, "Contract [id] completed its requirements, but payment is waiting on an unavailable recipient account.")
		return FALSE
	// Graded internal contracts may settle below their original escrowed ceiling.
	// Return the unearned remainder instead of silently consuming it.
	if(funding_mode == CONTRACT_FUNDING_INTERNAL && escrow_balance > 0)
		refund_escrow()
	SScontracts?.record_contract_completion(src)
	close(CONTRACT_COMPLETED, CONTRACT_AUDIT_COMPLETED, "All required conditions completed.", CONTRACT_CLOSE_COMPLETED)
	if(issuer_faction)
		adjust_station_faction_reputation(issuer_faction, station_reputation_reward)
		if(department)
			adjust_department_faction_reputation(department, issuer_faction, department_reputation_reward)
	for(var/faction_id in secondary_faction_reputation_rewards)
		adjust_station_faction_reputation(faction_id, secondary_faction_reputation_rewards[faction_id])
	var/list/reputation_recipients = reward_recipient_weights()
	var/total_reputation_weight = 0
	for(var/key in reputation_recipients)
		total_reputation_weight += reputation_recipients[key]
	var/reputation_distributed = 0
	for(var/key in reputation_recipients)
		var/reputation_share = total_reputation_weight > 0 ? round(personal_reputation_reward * reputation_recipients[key] / total_reputation_weight) : 0
		reputation_share = min(reputation_share, personal_reputation_reward - reputation_distributed)
		if(reputation_share && adjust_personal_faction_reputation(text2num(key), issuer_faction, reputation_share))
			reputation_distributed += reputation_share
	SScontracts?.maybe_queue_reputation_followup(src)
	parent?.reconcile_completion()
	return TRUE

/datum/contract/proc/find_mob_by_account(account_number as num) as /mob/living
	for(var/mob/living/living_mob in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(living_mob.mind?.initial_account()?.account_number == account_number)
			return living_mob

/// Contributor evidence remains the preferred distribution. Some outcomes,
/// such as stable reactor operation, are intentionally machine-authenticated
/// and have no trustworthy single operator; those awards fall back to the
/// active department roster instead of silently diverting the staff share to
/// station reserves. Personal contracts always fall back to their owner.
/datum/contract/proc/reward_recipient_weights() as /list /*returns: list(text = num)*/
	if(length(contributions))
		var/list/normalized /*: list(text = num) */ = list()
		for(var/account_number in contributions)
			// Evidence uses incomparable units: currency, joules, items and people.
			// Logarithmic weighting preserves meaningful effort without allowing a
			// large currency counter to erase every other contributor.
			normalized[account_number] = 1 + log(1 + max(0, contributions[account_number]))
		return normalized
	var/list/recipients /*: list(text = num) */ = list()
	if(scope == CONTRACT_SCOPE_PERSONAL && owner_account_number)
		recipients["[owner_account_number]"] = 1
		return recipients
	for(var/mob/living/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(!player.client || player.stat == DEAD)
			continue
		if(department && department_for_mob(player) != department)
			continue
		var/datum/money_account/account = contract_account_for_mob(player)
		if(account)
			recipients["[account.account_number]"] = 1
	return recipients

/datum/contract/proc/fail(reason as text) as num
	if(!(state in list(CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	close(CONTRACT_FAILED, CONTRACT_AUDIT_FAILED, reason, CONTRACT_CLOSE_FAILED)
	refund_escrow()
	apply_failure_reputation()
	return TRUE

/datum/contract/proc/apply_failure_reputation() as null
	if(!issuer_faction)
		return
	var/station_penalty = -max(1, round(max(1, station_reputation_reward) * CONTRACT_DEFAULT_FAILURE_REPUTATION_FACTOR))
	adjust_station_faction_reputation(issuer_faction, station_penalty)
	if(department)
		var/department_penalty = -max(1, round(max(1, department_reputation_reward) * CONTRACT_DEFAULT_FAILURE_REPUTATION_FACTOR))
		adjust_department_faction_reputation(department, issuer_faction, department_penalty)
	if(accepted_by_account && personal_reputation_reward)
		adjust_personal_faction_reputation(accepted_by_account, issuer_faction, -max(1, round(personal_reputation_reward * CONTRACT_DEFAULT_FAILURE_REPUTATION_FACTOR)))

/datum/contract/proc/cancel(reason = "Cancelled by issuer." as text) as num
	if(!(state in list(CONTRACT_OFFERED, CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	close(CONTRACT_CANCELLED, CONTRACT_AUDIT_CANCELLED, reason, CONTRACT_CLOSE_CANCELLED)
	refund_escrow()
	return TRUE

/datum/contract/proc/decline(mob/living/user) as num
	if(state != CONTRACT_OFFERED)
		return FALSE
	close(CONTRACT_CANCELLED, CONTRACT_AUDIT_CANCELLED, "Offer declined by [user?.real_name || "an authorized representative"].", CONTRACT_CLOSE_DECLINED)
	return TRUE

/datum/contract/proc/withdraw(reason as text) as num
	if(!(state in list(CONTRACT_OFFERED, CONTRACT_ACTIVE, CONTRACT_GRACE)))
		return FALSE
	close(CONTRACT_CANCELLED, CONTRACT_AUDIT_CANCELLED, reason || "The offer was withdrawn because it was no longer fulfillable.", CONTRACT_CLOSE_INELIGIBLE)
	refund_escrow()
	return TRUE

/datum/contract/proc/close(new_state as text, category as text, detail as text, _closure_code = CONTRACT_CLOSE_CANCELLED as text) as null
	var/old_state = state
	if(old_state in list(CONTRACT_ACTIVE, CONTRACT_GRACE))
		unsubscribe_events()
	if(after_pending(src, "deadline_timer"))
		cancel_after(src, "deadline_timer")
	if(after_pending(src, "offer_timer"))
		cancel_after(src, "offer_timer")
	offer_expires_at = 0
	grace_until = 0
	state = new_state
	closure_code = _closure_code
	STAMP(src, closed_at, CLOCK_WORLD)
	SScontracts.set_contract_state(src, old_state, state)
	audit(category, detail)
	SScontracts?.on_contract_closed(src)
	SScontracts?.schedule_contract_evidence_prune(id)

/datum/contract/proc/refund_escrow() as num
	if(escrow_balance <= 0 || !funding_account)
		return FALSE
	var/refund_amount = escrow_balance
	if(!funding_account.credit(refund_amount, "Contracts", "Refund: [title]", "Contracts", FALSE, TRUE))
		return FALSE
	audit(CONTRACT_AUDIT_PAYMENT, "[escrow_balance] Thalers returned to issuer.")
	escrow_balance = 0
	return TRUE

/datum/contract/proc/payout() as num
	if(payout_distributed)
		return TRUE
	return payout_to_amount(reward, "Final settlement")

/// Settle a cumulative portion of the currently authored award. This is a
/// cumulative target rather than a delta so duplicate/replayed milestone
/// events cannot issue the same money twice.
/datum/contract/proc/payout_to_fraction(fraction, reason = "Project milestone" as text) as num
	if(!isnum(fraction))
		return FALSE
	return payout_to_amount(round(reward * clamp(fraction, 0, 1)), reason)

/datum/contract/proc/payout_to_amount(target_paid as num, reason = "Project milestone" as text) as num
	if(payout_distributed)
		return target_paid <= paid_reward
	target_paid = clamp(round(target_paid), 0, reward)
	if(target_paid <= paid_reward)
		payout_distributed = paid_reward >= reward
		return TRUE
	if(reward <= 0)
		payout_distributed = TRUE
		return TRUE
	var/tranche = target_paid - paid_reward
	var/available = funding_mode == CONTRACT_FUNDING_INTERNAL ? escrow_balance : tranche
	if(available < tranche)
		return FALSE
	var/total_station_amount = negotiated_station_amount()
	var/total_department_amount = negotiated_department_amount()
	var/total_staff_amount = negotiated_staff_amount()
	var/station_amount = round(total_station_amount * target_paid / reward) - paid_station_reward
	var/department_amount = round(total_department_amount * target_paid / reward) - paid_department_reward
	var/contributor_amount = tranche - station_amount - department_amount
	if(target_paid == reward)
		station_amount = total_station_amount - paid_station_reward
		department_amount = total_department_amount - paid_department_reward
		contributor_amount = total_staff_amount - paid_staff_reward
	if(station_amount < 0 || department_amount < 0 || contributor_amount < 0)
		return FALSE
	var/external_funding = funding_mode != CONTRACT_FUNDING_INTERNAL
	var/list/planned_payouts = list()
	if(station_amount > 0)
		if(!GLOB.station_account || GLOB.station_account.suspended)
			return FALSE
		planned_payouts[GLOB.station_account] = station_amount
	if(department_amount > 0)
		var/datum/money_account/department_account = GLOB.department_accounts[department]
		if(!department_account || department_account.suspended)
			return FALSE
		planned_payouts[department_account] = (planned_payouts[department_account] || 0) + department_amount
	var/list/recipient_weights = reward_recipient_weights()
	var/total_contribution = 0
	for(var/key in recipient_weights)
		total_contribution += recipient_weights[key]
	var/paid = 0
	if(contributor_amount > 0 && total_contribution > 0)
		for(var/key in recipient_weights)
			var/datum/money_account/account = get_account(text2num(key))
			if(!account)
				continue
			if(account.suspended)
				return FALSE
			var/share = round(contributor_amount * recipient_weights[key] / total_contribution)
			share = min(share, contributor_amount - paid)
			if(share > 0)
				planned_payouts[account] = (planned_payouts[account] || 0) + share
				paid += share
	var/unclaimed = contributor_amount - paid
	if(unclaimed > 0)
		if(!GLOB.station_account || GLOB.station_account.suspended)
			return FALSE
		planned_payouts[GLOB.station_account] = (planned_payouts[GLOB.station_account] || 0) + unclaimed
	var/planned_total = 0
	for(var/datum/money_account/account as anything in planned_payouts)
		var/account_amount = planned_payouts[account]
		if(QDELETED(account) || account.suspended || !isnum(account_amount) || account_amount <= 0)
			return FALSE
		planned_total += account_amount
	if(planned_total != tranche)
		return FALSE
	// DM cannot interleave another account mutation here: every credit is
	// preflighted above and credit() does not sleep. The batch is therefore
	// atomic with respect to account availability.
	for(var/datum/money_account/account as anything in planned_payouts)
		if(!account.credit(planned_payouts[account], issuer_name, "Contract [id]: [title] — [reason]", "Contracts", external_funding))
			return FALSE
	if(funding_mode == CONTRACT_FUNDING_INTERNAL)
		escrow_balance -= planned_total
	paid_reward += planned_total
	paid_station_reward += station_amount
	paid_department_reward += department_amount
	paid_staff_reward += contributor_amount
	payout_distributed = paid_reward >= reward
	audit(CONTRACT_AUDIT_PAYMENT, "[reason]: distributed [planned_total] Thalers ([paid_reward]/[reward] settled).")
	return TRUE
