/// One eligible offer waiting for capacity on its station, department, or
/// personal board. Candidates are deliberately cheaper than live contracts:
/// no timers, requirements, physical supplies, or event subscriptions exist
/// until the lifecycle engine admits them.
/datum/contract_offer_candidate
	var/id //: num|text|null
	var/definition_id //: text|null
	var/offer_key //: text|null
	var/board_key //: text|null
	var/offer_kind //: text|null
	var/reason //: text|null
	var/created_at = 0 as num
	COOLDOWN_DECLARE(expires_at)
	var/priority = 50 as num
	var/list/context //: list(text = json)

/datum/contract_offer_candidate/New(_id as num|text, _definition_id as text, _offer_key as text, _board_key as text, _offer_kind as text, _reason as text, list/_context, _expires_at as num, _priority as num)
	. = ..()
	id = _id
	definition_id = _definition_id
	offer_key = _offer_key
	board_key = _board_key
	offer_kind = _offer_kind
	reason = _reason
	STAMP(src, created_at, CLOCK_WORLD)
	expires_at = _expires_at
	priority = _priority
	context = _context ? deepCopyList(_context) : list()

/datum/contract_lifecycle_entry
	var/time = 0 as num
	var/action //: text|null
	var/contract_id //: text|null
	var/definition_id //: text|null
	var/offer_key //: text|null
	var/board_key //: text|null
	var/reason //: text|null

/datum/contract_lifecycle_entry/New(_action as text, _contract_id as text, _definition_id as text, _offer_key as text, _board_key as text, _reason as text)
	. = ..()
	STAMP(src, time, CLOCK_WORLD)
	action = _action
	contract_id = _contract_id
	definition_id = _definition_id
	offer_key = _offer_key
	board_key = _board_key
	reason = _reason
