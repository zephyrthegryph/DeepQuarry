// The one transfer verb (doc/rewrite/final_api.html sections 6, 9 and 17):
//
//   move_into(holder, slot_id, item, actor = null, ...)
//
// puts `item` into the holder's place `slot_id`, taking it out of wherever it is. One call does:
//   1. the checks, both sides: the item can leave its current place (a mob's hand or equip slot:
//      can_unequip and NODROP; a storage item's or any other ledger slot's removal rules) and it can
//      enter the holder (the holder's ledger slot, its capacity and accepts). The holder's
//      /datum/act/insert hooks run as well, so a requirement written as extend(/datum/act/insert,
//      needs(...)) refuses a transfer like any other insert. A refusal changes nothing and returns FALSE
//      (move_into_reason() and move_into_attempt() answer why); with an `actor` the actor is told why;
//   2. the release: the current place lets the item go through its own procs, so its bookkeeping runs (a
//      mob's HUD, slot redraw and dropped(); a storage's HUD and on_exit_storage()), and it lands in
//      the holder (in `ledger_slot` when given);
//   3. the adoption, when `slot_id` names a declared owned var of the holder: another holder's owned var
//      naming the item lets it go, and the holder takes it through the tracked write of the var's declared
//      shape (owns_one: set; owns_many: add; with `key`, put under the key of an associative owns_many).
//      The var is the holder's one-item slot (op_var_slot()); any other `slot_id` is a ledger slot id and
//      the item is only placed there (null: the holder's default slot);
//   3b. a quantity (move_into(amount = N | QUANTITY_ALL), into a slot declared quantity = TRUE): only as many units as the slot has room for
//      (slot_room()) are checked and then split off the thing (slot_split(): the rest stays where it was, nothing is taken before every check
//      passed), and the call returns how many units landed (a number above 0 is also TRUE);
//   4. the record: state_changed(holder), the fingerprint and, with `log`, the log line (dispatch_record()),
//      when an `actor` did it; the insert action's notice goes out.
//
// `force` (an admin undress, a worn item swallowing the one under it) skips the checks and the hooks; the
// release and the bookkeeping still run. Refusals are written to the world log ("MOVE_INTO: ...") so a
// transfer that does nothing can be found.
//
// What a call moves, when `slot_id` is an owned var: the item always moves in, off a turf too, unless it is
// already inside the holder (then it only moves between the holder's own ledger slots when `ledger_slot` names another).
// A var that must adopt an item that stays where it is (a beam, a projector's field, a pAI cable) is written with
// rel_set()/rel_add(): those never move anything.

/// Why `item` can't be moved into `holder`'s place `slot_id` (its ledger slot `ledger_slot`) by `actor`, or null.
/// Checks both sides and changes nothing; the same reason move_into() gives.
/// `units`: a partial insert's unit count (see move_into(amount =)).
/proc/move_into_refusal(datum/holder, slot_id as text, datum/item, mob/actor = null, ledger_slot = null, units = null as num|text) /*returns: text|path|/datum/msg*/
	if(!ismovable(item) || QDELETED(item))
		return "it is gone"
	var/atom/movable/thing = item
	var/is_var = move_into_var_place(holder, slot_id)
	if(!is_var && isatom(holder) && !slot_defs_for(holder))
		return "[holder] can't hold anything"
	if(!is_var && thing.loc == holder) // between the holder's own ledger slots (an equip slot to another): only the slot rules apply
		return ledger_refusal(thing, holder, ledger_slot || slot_id, actor, units = units)
	return own_transfer_refusal(holder, thing, is_var ? ledger_slot : (ledger_slot || slot_id), actor, units)

/// Puts `item` into `holder`'s place `slot_id`: the one transfer. TRUE when it is there now (or already was; a quantity move answers the units that
/// landed), FALSE when refused (nothing changed; `actor` was told). See the header for the full contract.
/proc/move_into(datum/holder, slot_id as text, datum/item, mob/actor = null, ledger_slot = null, force = FALSE as num, log = null as num, key = null as text, amount = null as num) /*returns: num|text|/datum/act_refusal*/
	var/result = move_into_attempt(holder, slot_id, item, actor, ledger_slot, force, log, key, amount)
	return istype(result, /datum/act_refusal) ? FALSE : result

/// move_into() that answers why: null when `item` is in `holder`'s `slot_id` now, else the refusal reason (text or a /datum/msg).
/proc/move_into_reason(datum/holder, slot_id as text, datum/item, mob/actor = null, ledger_slot = null, force = FALSE as num, log = null as num, key = null, amount = null as num) /*returns: text|path*/
	var/result = move_into_attempt(holder, slot_id, item, actor, ledger_slot, force, log, key, amount)
	if(!istype(result, /datum/act_refusal))
		return null
	var/datum/act_refusal/refused = result
	return refused.reason || /datum/msg/op/not_available

/// The transfer itself: TRUE or the units that landed, or a /datum/act_refusal (its outcome says whether a hook refused or took the insert over).
/proc/move_into_attempt(datum/holder, slot_id as text, datum/item, mob/actor = null, ledger_slot = null, force = FALSE as num, log = null as num, key = null as text, amount = null as num) /*returns: num|text|/datum/act_refusal*/
	if(!isdatum(holder) || QDELETED(holder) || !isdatum(item))
		return act_refusal_of(ACT_REFUSED, "there is nowhere to put it")
	var/atom/movable/thing = ismovable(item) ? item : null
	var/is_var = move_into_var_place(holder, slot_id)
	var/list/entry = null
	var/shape = MOVE_SHAPE_LEDGER
	if(is_var)
		// No first-write learning: the type declares the var owns_one / owns_many (its shape comes from the declaration).
		var/datum/own_table/own_decls = own_table_of(holder)
		entry = own_decls.entries[slot_id]
		if(!entry || entry[OWNE_KIND] != OWNK_OWN)
			OWN_REPORT("move_into: [holder.type].[slot_id] is not declared owns_one/owns_many")
			return act_refusal_of(ACT_REFUSED, "[slot_id] isn't an owned var of [holder.type]")
		if(!own_guard(holder, item, "move_into([slot_id])") || !own_type_ok(holder, slot_id, entry, item))
			return act_refusal_of(ACT_REFUSED, "it doesn't go there")
		shape = !isnull(key) ? MOVE_SHAPE_KEYED : (entry[OWNE_LIST] ? MOVE_SHAPE_MANY : MOVE_SHAPE_ONE)
		if(shape == MOVE_SHAPE_ONE && holder.get_var_by_name(slot_id) == item)
			return TRUE // already the var's value: nothing to move or write
	else if(!thing)
		return act_refusal_of(ACT_REFUSED, "it can't be moved")
	var/into_slot = is_var ? ledger_slot : (ledger_slot || slot_id)
	// A quantity: how many units go, decided before anything is touched (the checks below are asked about exactly that many).
	var/units = null
	var/atom/movable/whole = null
	if(!isnull(amount) && thing && !is_var)
		var/plan = move_into_units(holder, into_slot, thing, amount)
		if(istext(plan))
			return move_into_failed(holder, slot_id, item, actor, plan)
		units = plan
	var/moves = is_var ? (!!thing && own_wants_transfer(holder, slot_id, thing, entry, actor, TRUE, ledger_slot)) : TRUE
	// The checks, both sides, and then the insert action's hooks.
	var/reason = null
	var/datum/act/insert/F = null
	var/hook_outcome = ACT_REFUSED
	if(!force)
		if(moves)
			reason = move_into_refusal(holder, slot_id, item, actor, ledger_slot, units)
		if(!reason && thing && moves)
			rel_set(GLOB, nameof(GLOB.act_next_actor), actor)
			F = ACT_ATTEMPT(holder, insert, thing, is_var ? slot_id : into_slot, units)
			rel_clear(GLOB, nameof(GLOB.act_next_actor))
			if(ACT_REFUSED_BY(F))
				var/datum/act_refusal/hooked = F
				F = null
				hook_outcome = hooked.outcome // refused or taken over by a hook: put_in() reports the two differently
				reason = hooked.reason || "it can't go there"
	if(reason)
		act_cancel(F)
		return move_into_failed(holder, slot_id, item, actor, reason, hook_outcome)
	// Every check passed: now the part leaves the whole (it stays in its place with the rest of its units).
	if(units && units < thing.slot_units())
		whole = thing
		thing = whole.slot_split(units)
		if(!thing)
			act_cancel(F)
			return move_into_failed(holder, slot_id, item, actor, "it can't be split")
		item = thing
	var/atom/from = whole ? whole.loc : thing?.loc
	if(moves)
		var/landed = FALSE
		if(!is_var && from == holder) // already in the holder: the ledger slot changes, nothing is released
			landed = ledger_commit(thing, holder, into_slot)
			if(!landed)
				transfer_feedback_provider().send(actor, holder, thing, "\The [thing] won't go into \the [holder].", raw = TRUE)
		else
			landed = own_transfer_land(holder, slot_id, thing, into_slot, actor, force)
		if(!landed)
			log_world("MOVE_INTO: [item] from [from || "nullspace"] didn't land in [holder] ([slot_id || "default"])")
			if(whole)
				whole.slot_unsplit(thing)
			act_cancel(F)
			return move_into_failed(holder, slot_id, item, null, "it won't go into [holder]")
		if(is_var)
			own_release_previous(holder, slot_id, thing)
	if(is_var)
		var/adopted = null
		switch(shape)
			if(MOVE_SHAPE_ONE)
				adopted = _own_set(holder, slot_id, item)
			if(MOVE_SHAPE_MANY)
				adopted = _own_add(holder, slot_id, item)
			if(MOVE_SHAPE_KEYED)
				adopted = _own_put(holder, slot_id, key, item)
		if(isnull(adopted))
			log_world("MOVE_INTO: [holder] ([holder.type]) refused to adopt [item] into [slot_id] after the move")
			act_cancel(F)
			return move_into_failed(holder, slot_id, item, null, "[holder] won't take it")
	if(force)
		log_world("MOVE_INTO: FORCED [item] into [holder] ([slot_id || "default"]) by [actor ? key_name(actor) : "the game"]")
	TEST_REC_TRANSFER(item, from, holder, slot_id)
	if(actor)
		own_transfer_record(holder, item, actor, log)
	act_done(F)
	return units || TRUE

/// How many units of `thing` a move_into(amount =) into ledger slot `slot_id` of `holder` carries: a number of whole units, or a reason text when
/// none fit. Null when the slot takes no quantities (the thing goes whole, as ever). The unit count is what the slot has room for (slot_room()), at
/// most the `amount` asked (QUANTITY_ALL: everything) and at most what the thing carries.
/proc/move_into_units(datum/holder, slot_id as text, atom/movable/thing, amount as num) as num|text
	var/atom/place = holder
	var/datum/ledger/L = isatom(place) ? ledger_probe(place) : null
	var/datum/relation_definition/slot/def = L?.def_by_id(slot_id || L.default_id)
	if(!def?.quantity)
		return null
	var/have = thing.slot_units()
	var/units = min(amount, have, def.room_for(place, thing))
	if(units < 1)
		return "there's no room for it"
	return round(units)

/// Is `slot_id` a var of the holder (an owned one-item or list place), rather than a ledger slot id?
/proc/move_into_var_place(datum/holder, slot_id as text) as num
	if(!istext(slot_id) || !(slot_id in holder.vars))
		return FALSE
	return !isatom(holder) || op_var_slot(holder, slot_id)

/// What a holder adds to the log line of a refused transfer (its numbers, so a "no room" shows how much room there was).
/datum/proc/move_refusal_detail(datum/item) as text
	return ""

/// A transfer that did not happen (the caller already cancelled its insert action, whose own reason ours replaces): the world log has the line and
/// `actor` is told why (null: already told). Returns the /datum/act_refusal move_into_attempt() answers.
/proc/move_into_failed(datum/holder, slot_id as text, datum/item, mob/actor, reason as text, outcome = ACT_REFUSED as num) as /datum/act_refusal
	var/refusal = "MOVE_INTO: [item] into [holder] ([slot_id || "default"]) refused: [reason][holder?.move_refusal_detail(item)]"
	boot_noise_note(refusal)
	log_world(refusal)
	transfer_feedback_provider().send(actor, holder, item, reason)
	return act_refusal_of(outcome, reason)
