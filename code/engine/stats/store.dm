// Holds: runtime contributions to a stat (doc/rewrite/final_api.html, section 5 "Holds: runtime contributions", "Sources", "Clock and units";
// section 19 "E3, stats").
//
//	hold(E, STAT_X, value, source, lasts =, priority =, clock =, reason =, outlives_source =)   hold_until(E, STAT_X, value, source, until =, ...)
//	hold_override(E, STAT_X, value, source, priority =)   release(E, STAT_X, source)   release_all(E, source)
//	held_by(E, STAT_X)   held_by_source(E, STAT_X, source)   hold_left(E, STAT_X, source)
//
// A hold is a row in the entity's stat record: (stat, source, value, deadline, priority, flags, clock, reason, serial). The source is required: a
// datum or a SOURCE_DEF flyweight (SRC_*), and null or text is an error, so no hold is unreleasable. One source holds once per stat; holding again
// follows the stat's reapply rule. A hold on a boolean stat takes no value: on an ALL stat it is a veto, on an ANY stat a force; the other direction
// can never change anything and is refused. A hold is released when its datum source dies (stat_sources_teardown from the destroy transaction), timed or not, unless it
// was placed with outlives_source = TRUE (a stun from a projectile that deleted itself on hit still lasts its four seconds).
//
// The recompute is inline (recompute.dm): when hold() returns, the stat, and the stats that read it on the entity, hold their settled values.
//
// The hold store here is the stat layer's own rows (stat, source, value, expiry, key); every runtime contribution to a number, a flag or a clock
// rate is a hold on a stat declared with STAT.

/// Everything the stat layer keeps for one entity, in its reaction state (allocated on the first hold or the first init).
/datum/stat_record
	/// The hold rows, oldest first.
	var/list/holds //: list(list(json|path|/datum))
	/// "[stat id]" -> the rows of that stat, oldest first: the same row lists `holds` keeps, so a recompute or a lookup of one stat visits only its
	/// own rows. Kept by stat_rows_add() and stat_hold_remove() alone.
	var/list/by_stat //: list(text = list(json|path|/datum))
	/// "[stat id]" -> list(sum, row count) of a SUM stat whose every row is a plain non-negative whole number below STAT_SUM_LIMIT (so adding and taking away is
	/// exact in any order, and equals the recompute's sum): kept by the row writers below, dropped by anything else that changes a row, rebuilt by stat_compute().
	var/list/sum_cache //: list(text = list(num))
	/// stat id ("[id]") -> the value of a virtual stat (a stat with no var of its own).
	var/list/virtual //: list(text = num|text|path)
	/// stat id ("[id]") -> TRUE while the stat waits in the marked queue.
	var/list/marked //: list(text = num)
	/// "[stat id]" -> the stat def whose settle the running init frame queued for this entity (stat_settle_defer()); null with nothing queued.
	var/list/pending //: list(num|text)
	/// A stat's map-edited constant: "[id]" -> the value the var held when the entity initialized, when it differed from the type's.
	var/list/constants //: list(text = num|text|path)
	/// TRUE once the entity's stats have been computed silently at init.
	var/inited = FALSE as num
	/// contributes_to entries: "[serial]" -> the slot of the entity currently holding this entity's contribution.
	var/list/ct_targets //: list(text = null|num)
	/// The slots of the entities holding rows that name this datum as their source (so its deletion can release them; slot_datums() reads them back).
	var/list/held_on //: list(null|num)
	/// Hop readers naming this datum through a single-valued relation: rel var -> the readers (the reverse of what the readers' relation vars name).
	var/list/hop_in //: list(text = list(num))
	/// What this datum's own hop relations name now: rel var -> the target's slot, so a change finds the list to leave.
	var/list/hop_targets //: list(text = null|num)
	/// clock (as text) -> the expiry its stat_expiry timer is armed for (stat_expiry_arm()).
	var/list/expiry_armed //: list(text = num)

/datum/rx_state
	/// The stat layer's record, or null.
	var/datum/stat_record/stats

/// D's stat record, made when first needed.
/proc/stat_record_of(datum/D) as /datum/stat_record
	var/datum/rx_state/rx = rx_of(D)
	if(!rx.stats)
		rx.stats = new // ALLOW(ownership): a bookkeeping record the framework owns
	return rx.stats

GLOBAL_VAR_INIT(stat_hold_serial, 0) //: num|null
GLOBAL_VAR(stat_dead_source) /* never set: a hold whose datum source is gone keeps null */ //: /datum|null

/// The time on `clock` for entity E: the scheduler's for WORLD and OWN, the entity's biological clock for BIO. Deciseconds.
/proc/stat_clock_now(datum/E, clock as num) as num
	if(clock == HOLD_CLOCK_BIO)
		return clock_now(E, CLOCK_BIO)
	return scheduler_time_of(E)

// ---- validation ----

/// Why a hold cannot be placed, as a report; null when it can. Pure.
/proc/stat_hold_refusal(datum/E, datum/stat_def/def, source /*: num|/datum */, value as num|text, lasts as num, clock as num, override as num, key /*: path|text */) as text
	if(!isdatum(E) || QDELETED(E))
		return "the holder is deleted or not a datum"
	if(!def)
		return "the stat is not declared"
	if(!stat_declared_on(E.type, def))
		return "[E.type] does not declare stat [def.name]"
	if(!source_is_valid(source))
		return "the source must be a live datum or a SOURCE_DEF id, got [isnull(source) ? "null" : "[source]"]"
	if(!isnull(lasts) && (!isnum(lasts) || lasts <= 0))
		return "lasts must be a positive number of deciseconds, got [lasts]"
	if((def.name == "clock_rate" || def.name == "clock_rate_bio") && clock != HOLD_CLOCK_WORLD)
		return "a hold on [def.name] takes CLOCK_WORLD only: a stasis hold on the clock it feeds would stretch its own duration"
	if(def.keyed)
		if(isnull(key))
			return "a hold on the SUM_PER_KEY stat [def.name] needs a key"
		if(!isnum(value))
			return "a hold on the SUM_PER_KEY stat [def.name] needs a number, got [isnull(value) ? "null" : "[value]"]"
		if(override)
			return "a SUM_PER_KEY stat has no override: hold or release a key"
	else if(!isnull(key))
		return "key = is for a SUM_PER_KEY stat; [def.name] is [def.rule]"
	if(stat_rule_is_boolean(def.rule) && !isnull(value) && !override)
		var/forcing = stat_forcing_value(def)
		if(!!value != !!forcing)
			return "a hold on the [def.rule] stat [def.name] forces [forcing ? "TRUE" : "FALSE"]; holding the other way can never change anything"
	if(!stat_rule_is_boolean(def.rule) && isnull(value) && !override)
		return "a hold on the [def.rule] stat [def.name] needs a value"
	if(def.schema && !isnull(value) && !stat_rule_is_boolean(def.rule))
		var/list/checked = schema_check(def.schema, value)
		if(checked[1] == SCHEMA_REJECT || checked[2])
			return "the value [value] does not satisfy the schema of [def.name] ([checked[2]])"
	return null

// ---- the verbs ----

/// A runtime contribution to a stat, kept by `source` (a SUM_PER_KEY stat also takes `key`: the hold adds `value` to that key's total, one hold per (source, key)); `lasts` is a duration (deciseconds) on `clock`. Returns TRUE when it is placed, or null
/// with the reason reported when it is refused.
/proc/hold(datum/E, stat as num, value as num|text, source /*: num|/datum */, lasts as num, priority = PRIORITY_DEFAULT as num, clock as num, reason /*: path|text */, outlives_source = FALSE as num, key /*: path|text */ = null) as num
	return stat_hold_place(E, stat, value, source, lasts, null, priority, clock, reason, outlives_source, FALSE, FALSE, key)

/// A hold that ends at an exact deadline on `clock` and, unlike hold(), replaces the value and may shorten: what status_set and status_adjust use.
/proc/hold_until(datum/E, stat as num, value as num, source /*: num|/datum */, until as num, priority = PRIORITY_DEFAULT as num, clock as num, reason as text, outlives_source = FALSE as num) as num
	return stat_hold_place(E, stat, value, source, null, until, priority, clock, reason, outlives_source, FALSE, TRUE)

/// Replaces the composed value of a stat until released (not on a SET stat). An admin's VV edit of a stat is one of these, sourced SRC_VV. Placing it again from the same source replaces the value, up or down (exact), whatever the stat's reapply rule.
/proc/hold_override(datum/E, stat as num, value as num, source /*: num|/datum */, priority = PRIORITY_ADMIN as num) as num
	return stat_hold_place(E, stat, value, source, null, null, priority, HOLD_CLOCK_OWN, null, FALSE, TRUE, TRUE)

/// The one place a hold is placed. `exact` is hold_until's replace-and-may-shorten; `override` the replace-the-composed-value flag.
/proc/stat_hold_place(datum/E, stat as num, value as num|text, source /*: num|/datum */, lasts as num, until as num, priority as num, clock as num, reason /*: path|text */, outlives_source as num, override as num, exact as num, key /*: path|text */ = null) as num
	OP_PURE_GUARD("a hold on [E?.type] was placed")
	var/datum/stat_def/def = stat_def_of(stat)
	if(isnull(clock))
		clock = HOLD_CLOCK_OWN
	var/problem = stat_hold_refusal(E, def, source, value, lasts, clock, override, key)
	if(!problem && override && def.rule == STAT_RULE_SET)
		problem = "a SET stat has no override: grant or revoke instead"
	// An untimed hold that outlives its source would have no source, no end and nothing release() can name once the source dies.
	if(!problem && outlives_source && isnull(lasts) && isnull(until))
		problem = "outlives_source = TRUE needs lasts = or until =: an untimed hold that outlived its source could never be released"
	if(problem)
		declare_report("hold([E?.type], [def ? def.name : stat]): [problem]")
		return null
	// A status's immunity refuses a new hold (a hold already running keeps its clock while the immunity lasts).
	if(def.units && stat_status_immune(E, def))
		return null
	if(isnull(value) && stat_rule_is_boolean(def.rule))
		value = stat_forcing_value(def)
	var/datum/stat_record/rec = stat_record_of(E)
	var/now = stat_clock_now(E, clock)
	var/expires = 0
	if(!isnull(until))
		expires = until
	else if(lasts)
		expires = now + lasts
	var/flags = (outlives_source ? HF_OUTLIVES : 0) | (override ? HF_OVERRIDE : 0)
	var/list/row = stat_hold_find(rec, def.id, source, key)
	if(row && !override == !(row[H_FLAGS] & HF_OVERRIDE))
		stat_hold_reapply(E, def, row, value, expires, now, lasts, exact, priority, reason, flags)
	else if(row)
		// The same (stat, source) placed again with the other override flag: the one row is replaced outright, never a second row beside it that
		// release() might leave behind.
		log_world("STAT: hold on [E.type] [def.name] from [source] changed override [!!(row[H_FLAGS] & HF_OVERRIDE)] -> [!!override]: the existing row was replaced")
		stat_sum_dirty(E, row)
		row[H_VALUE] = value
		row[H_EXPIRES] = expires
		row[H_PRIORITY] = priority
		row[H_FLAGS] = flags
		row[H_CLOCK] = clock
		row[H_REASON] = reason || row[H_REASON]
	else
		row = list(def.id, source, value, expires, priority, flags, clock, reason, ++GLOB.stat_hold_serial, key, null)
		stat_rows_add(rec, row)
		if(isdatum(source))
			var/datum/stat_record/src_rec = stat_record_of(source)
			var/member_slot = SLOT(E)
			LAZYOR(src_rec.held_on, member_slot)
	if(expires)
		stat_expiry_reschedule(E)
	TEST_REC_DELTA(E, "hold:[def.name]", null, value)
	stat_settle_def(E, def)
	return TRUE

/// Re-applying from the same source follows the stat's reapply rule: REAPPLY_MAX keeps the stronger value for the rule and the later expiry (never
/// shortens), REAPPLY_EXTEND takes the new value and adds the new duration to the time remaining, REAPPLY_REPLACE takes the new value and expiry.
/// An exact hold (hold_until) always replaces both.
/proc/stat_hold_reapply(datum/E, datum/stat_def/def, list/row, value as num|text, expires as num, now as num, lasts as num, exact as num, priority as num, reason /*: path|text */, flags as num) as null
	stat_sum_dirty(E, row)
	var/old_expires = row[H_EXPIRES]
	if(exact || def.reapply == REAPPLY_REPLACE)
		row[H_VALUE] = value
		row[H_EXPIRES] = expires
	else if(def.reapply == REAPPLY_EXTEND)
		row[H_VALUE] = value
		if(lasts)
			row[H_EXPIRES] = (old_expires ? max(old_expires, now) : now) + lasts
		else
			row[H_EXPIRES] = old_expires
	else
		row[H_VALUE] = stat_stronger(def, row[H_VALUE], value)
		if(!old_expires)
			row[H_EXPIRES] = 0 // a hold with no deadline stays one
		else if(!expires)
			row[H_EXPIRES] = 0 // an untimed re-hold outlasts any deadline
		else
			row[H_EXPIRES] = max(old_expires, expires)
	row[H_PRIORITY] = priority
	row[H_REASON] = reason || row[H_REASON]
	row[H_FLAGS] = flags

/// The stronger of two values for the stat's rule: the larger for MAX, SUM, PRODUCT and the boolean forces, the smaller for MIN, else the new one.
/proc/stat_stronger(datum/stat_def/def, old_value as num|text, new_value as num|text) as num|text
	switch(def.rule)
		if(STAT_RULE_MAX, STAT_RULE_SUM, STAT_RULE_PRODUCT, STAT_RULE_ANY, STAT_RULE_MASK_OR)
			return (isnum(old_value) && isnum(new_value)) ? max(old_value, new_value) : new_value
		if(STAT_RULE_MIN)
			return (isnum(old_value) && isnum(new_value)) ? min(old_value, new_value) : new_value
	return new_value

/// The most a cached running total may reach: whole numbers below it add and subtract exactly in a DM number, so the running total is the recompute's sum.
#define STAT_SUM_LIMIT 16777216

/// Whether a row can sit in a running total: a plain, non-negative whole number below the limit (no override, no value computed at read time).
/proc/stat_sum_row_ok(list/row) as num
	if(row[H_SPEC] || (row[H_FLAGS] & HF_OVERRIDE))
		return FALSE
	var/v = row[H_VALUE]
	return isnum(v) && v >= 0 && v < STAT_SUM_LIMIT && v == round(v)

/// A row was added to the record: its stat's running total takes it, or is dropped when it cannot.
/proc/stat_sum_added(datum/stat_record/rec, list/row) as null
	if(!rec.sum_cache)
		return
	var/skey = "[row[H_STAT]]"
	var/list/cache = rec.sum_cache[skey]
	if(!cache)
		return
	if(!stat_sum_row_ok(row) || cache[1] + row[H_VALUE] >= STAT_SUM_LIMIT)
		if(rec.sum_cache)
			rec.sum_cache -= skey
		return
	cache[1] += row[H_VALUE]
	cache[2]++

/// A row is leaving the record (called before it is gone, with its last value).
/proc/stat_sum_removed(datum/stat_record/rec, list/row) as null
	if(!rec.sum_cache)
		return
	var/skey = "[row[H_STAT]]"
	var/list/cache = rec.sum_cache[skey]
	if(!cache)
		return
	if(!stat_sum_row_ok(row))
		if(rec.sum_cache)
			rec.sum_cache -= skey
		return
	cache[1] -= row[H_VALUE]
	cache[2]--

/// A row of the record is about to change in place by a writer that does not keep the running total: drop it (the next recompute rebuilds it).
/proc/stat_sum_dirty(datum/E, list/row) as null
	var/datum/stat_record/rec = E.rx?.stats
	if(rec?.sum_cache)
		rec.sum_cache?.Remove("[row[H_STAT]]")

/// The row of (stat, source, key) in the record, or null.
/proc/stat_hold_find(datum/stat_record/rec, stat_id as num|text, source /*: num|/datum */, key /*: path|text */) as /list /*returns: list(json|path|/datum)*/
	for(var/list/row as anything in rec.by_stat?["[stat_id]"])
		if(row[H_SOURCE] == source && row[H_KEY] == key)
			return row
	return null

/// Adds a row to the record: the one list of every row and the index of its stat.
/proc/stat_rows_add(datum/stat_record/rec, list/row) as null
	LAZYADD(rec.holds, list(row))
	stat_sum_added(rec, row)
	if(!rec.by_stat)
		rec.by_stat = list()
	var/skey = "[row[H_STAT]]"
	var/list/mine = rec.by_stat[skey]
	if(!mine)
		mine = list()
		rec.by_stat[skey] = mine
	mine += list(row)

/// The hold row of (stat, source, key) on `E`, or null when `E` holds none. The record is the engine's own state: callers outside the engine ask here.
/proc/stat_hold_row_of(datum/E, stat_id as num, source /*: num|text|/datum */, key = null) as /list /*returns: list(json|path|/datum)*/
	var/datum/stat_record/rec = isdatum(E) ? E.rx?.stats : null
	return rec ? stat_hold_find(rec, stat_id, source, key) : null

/// Releases `source`'s hold on a stat (SRC_ALL drops every source's); on a SUM_PER_KEY stat `key` limits it to that key (null: every key of the source). TRUE when something was released.
/proc/release(datum/E, stat as num|text, source /*: num|/datum */, key = null as text) as num
	OP_PURE_GUARD("a hold on [E?.type] was released")
	var/datum/stat_def/def = stat_def_of(stat)
	if(!def)
		// hold() reports an unknown stat; a release of one would leave the real hold in place for the rest of the round with nothing said.
		declare_report("release([E?.type], [stat]): no such stat")
		return FALSE
	if(!isdatum(E))
		return FALSE
	var/datum/stat_record/rec = E.rx?.stats
	if(!rec?.holds)
		return FALSE
	var/removed = FALSE
	var/list/mine = rec.by_stat?[def.skey]
	for(var/list/row as anything in mine?.Copy())
		if(def.keyed ? (!isnull(key) && row[H_KEY] != key) : row[H_KEY])
			continue
		if(source == SRC_ALL || row[H_SOURCE] == source)
			stat_hold_remove(E, rec, row)
			removed = TRUE
	if(removed)
		stat_expiry_reschedule(E)
		stat_settle_def(E, def)
	return removed

/// Releases everything one source holds on E, all at once: the slicing this once did left the rest held (its drain was deleted with the subsystems).
/proc/release_all(datum/E, source /*: num|/datum */) as num
	var/datum/stat_record/rec = E?.rx?.stats
	if(!rec?.holds)
		return 0
	var/list/mine = list()
	for(var/list/row as anything in rec.holds)
		if(row[H_SOURCE] == source)
			mine += list(row)
	if(!length(mine))
		return 0
	return stat_release_rows(E, rec, mine)

/// Removes rows and settles each stat they touched once.
/proc/stat_release_rows(datum/E, datum/stat_record/rec, list/rows) as num
	var/list/touched /*: list(/datum/stat_def) */ = list()
	for(var/list/row as anything in rows)
		var/datum/stat_def/def = stat_def_of(row[H_STAT])
		if(def && !(def in touched))
			touched += def
		stat_hold_remove(E, rec, row)
	stat_expiry_reschedule(E)
	stat_settle(E, touched)
	return length(rows)

/// Takes one row out of the record, and its source's index of where it holds.
/proc/stat_hold_remove(datum/E, datum/stat_record/rec, list/row) as null
	if(rec.holds)
		rec.holds -= list(row)
	stat_sum_removed(rec, row)
	var/skey = "[row[H_STAT]]"
	var/list/mine = rec.by_stat?[skey]
	if(mine)
		mine -= list(row)
		if(!length(mine))
			if(rec.by_stat)
				rec.by_stat -= skey
	if(!length(rec.holds))
		rec.holds = null
		rec.by_stat = null
		rec.sum_cache = null
	var/source = row[H_SOURCE]
	if(isdatum(source))
		var/datum/src_datum = source
		var/datum/stat_record/src_rec = src_datum.rx?.stats
		if(src_rec?.held_on)
			var/still = FALSE
			for(var/list/other as anything in rec.holds)
				if(other[H_SOURCE] == source)
					still = TRUE
					break
			if(!still)
				var/member_slot = SLOT_KNOWN(E)
				if(src_rec.held_on)
					src_rec.held_on -= member_slot
				if(!length(src_rec.held_on))
					src_rec.held_on = null
	if(row[H_STAT] == HOLD_STANDING)
		standing_row_removed(E, row) // a standing row: the entity's cached standings are stale (standings.dm)

/// The sources holding a stat: a fresh list, safe to hold while releasing.
/proc/held_by(datum/E, stat as num) as /list /*returns: list(/datum|json|path)*/
	. = list()
	var/datum/stat_def/def = stat_def_of(stat)
	for(var/list/row as anything in E?.rx?.stats?.holds)
		if(def && row[H_STAT] == def.id && !isnull(row[H_SOURCE]))
			. |= list(row[H_SOURCE])

/// The sources holding `key` of a SUM_PER_KEY stat: a new list, empty when none does.
/proc/hold_sources(datum/E, stat as num, key as text) as /list /*returns: list(/datum|json|path)*/
	READS_FROM(E)
	. = list()
	var/datum/stat_def/def = stat_def_of(stat)
	if(!def)
		return
	for(var/list/row as anything in E?.rx?.stats?.holds)
		if(row[H_STAT] == def.id && row[H_KEY] == key && !isnull(row[H_SOURCE]))
			. |= list(row[H_SOURCE])

/// TRUE if `source` holds the stat. Allocates nothing.
/proc/held_by_source(datum/E, stat as num, source /*: /mob|num */) as num
	READS_FROM(E)
	var/datum/stat_def/def = stat_def_of(stat)
	if(!def)
		return FALSE
	for(var/list/row as anything in E?.rx?.stats?.holds)
		if(row[H_STAT] == def.id && row[H_SOURCE] == source)
			return TRUE
	return FALSE

/// Time left on a timed hold, in deciseconds of the hold's clock (null: no such hold, 0: it has no deadline).
/proc/hold_left(datum/E, stat as num, source /*: num|/datum */) as num
	READS_FROM(E)
	var/datum/stat_def/def = stat_def_of(stat)
	if(!def)
		return null
	var/datum/stat_record/rec = E?.rx?.stats
	var/list/row = rec ? stat_hold_find(rec, def.id, source, null) : null
	if(!row)
		return null
	if(!row[H_EXPIRES])
		return 0
	return max(row[H_EXPIRES] - stat_clock_now(E, row[H_CLOCK]), 0)

// ---- expiry ----

/// The entity's next deadline is one timer per clock. Arms it for the earliest hold that has one. The expiry each timer is armed for is kept on the
/// record, so a hold that lands after the earliest one (the usual case) or a release of another row touches no timer: only a changed earliest expiry
/// (or none left) re-arms or cancels. `rearm` forces every timer to be set again (a clock rate moved under it).
/proc/stat_expiry_reschedule(datum/E, rearm = FALSE as num) as null
	var/datum/stat_record/rec = E.rx?.stats
	var/world_at
	var/own_at
	var/bio_at
	for(var/list/row as anything in rec?.holds)
		var/at = row[H_EXPIRES]
		if(!at)
			continue
		switch(row[H_CLOCK])
			if(HOLD_CLOCK_WORLD)
				if(isnull(world_at) || at < world_at)
					world_at = at
			if(HOLD_CLOCK_OWN)
				if(isnull(own_at) || at < own_at)
					own_at = at
			if(HOLD_CLOCK_BIO)
				if(isnull(bio_at) || at < bio_at)
					bio_at = at
	stat_expiry_arm(E, rec, HOLD_CLOCK_WORLD, world_at, rearm)
	stat_expiry_arm(E, rec, HOLD_CLOCK_OWN, own_at, rearm)
	stat_expiry_arm(E, rec, HOLD_CLOCK_BIO, bio_at, rearm)

/// The timer of `clock` on E, set for the earliest expiry `at` (null: no timed hold on that clock) unless it is armed for that expiry already.
/proc/stat_expiry_arm(datum/E, datum/stat_record/rec, clock as num, at, rearm as num) as null
	var/key = "stat_expiry:[clock]"
	var/armed = rec?.expiry_armed?["[clock]"]
	if(isnull(at))
		if(!isnull(armed) || rearm)
			cancel_after(E, key)
			if(rec?.expiry_armed)
				rec.expiry_armed?.Remove("[clock]")
		return
	if(!rearm && armed == at)
		return
	var/remaining = max(at - stat_clock_now(E, clock), 1)
	after(E, remaining, GLOBAL_PROC_REF(stat_expire), key = key, clock = (clock == HOLD_CLOCK_WORLD ? CLOCK_WORLD : CLOCK_OWN), with = list(E, clock), keeps_dead = TRUE)
	if(rec)
		LAZYSET(rec.expiry_armed, "[clock]", at)

/// A deadline fired: every hold of that clock that is due ends, and its stats settle.
/proc/stat_expire(datum/E, clock as num) as null
	if(!E || QDELETED(E))
		return
	var/datum/stat_record/rec = E.rx?.stats
	if(!rec?.holds)
		return
	if(rec.expiry_armed) // this timer has fired: nothing is armed on the clock until the reschedule below sets it again
		rec.expiry_armed?.Remove("[clock]")
	var/now = stat_clock_now(E, clock)
	var/list/due = list()
	for(var/list/row as anything in rec.holds)
		if(row[H_CLOCK] == clock && row[H_EXPIRES] && row[H_EXPIRES] <= now)
			due += list(row)
	if(length(due))
		stat_release_rows(E, rec, due)
	else
		stat_expiry_reschedule(E)

// ---- teardown ----

/// Takes a destroyed entity out of the reader sets of the systems it reads through a SYSTEM_ACCESSOR (the sets hold a strong ref).
/proc/stat_sys_forget(datum/E) as null
	var/datum/stat_type_info/I /*: /datum/stat_type_info|num */ = stat_type_of(E)
	if(!I)
		return
	for(var/datum/stat_hop/sys as anything in I.hops["sys"])
		var/list/readers = GLOB.stat_sys_index[sys.system]
		if(readers)
			readers -= E

/// The destroy transaction's call for a dying datum, as a source and as a holder. As a source: every hold it keeps on any
/// entity ends, unless it was placed with outlives_source = TRUE (its source is then forgotten). As a holder: its rows go, and the sources' indexes forget it.
/proc/stat_sources_teardown(datum/D) as null
	var/datum/stat_record/rec = D.rx?.stats
	if(!rec)
		return
	for(var/datum/target as anything in slot_datums(rec.held_on))
		if(QDELETED(target))
			continue
		var/datum/stat_record/trec = target.rx?.stats
		if(!trec?.holds)
			continue
		var/list/gone = list()
		for(var/list/row as anything in trec.holds)
			if(row[H_SOURCE] != D)
				continue
			if(!(row[H_FLAGS] & HF_OUTLIVES))
				gone += list(row)
			else
				row[H_SOURCE] = null // outlives_source = TRUE: it runs its course (or stays, if untimed), with nothing to release it by
				log_world("STAT: hold on [target.type] [row[H_STAT]] outlived its source [D.type] (outlives_source)")
		if(length(gone))
			stat_release_rows(target, trec, gone)
	rec.held_on = null
	stat_sys_forget(D)
	stat_hop_teardown(D, rec)
	// As a holder.
	for(var/list/row as anything in rec.holds)
		var/source = row[H_SOURCE]
		if(isdatum(source))
			var/datum/src_datum = source
			var/datum/stat_record/src_rec = src_datum.rx?.stats
			if(src_rec?.held_on)
				var/member_slot = SLOT_KNOWN(D)
				if(src_rec.held_on)
					src_rec.held_on -= member_slot
	rec.holds = null
	rec.by_stat = null
	rec.sum_cache = null
	// The contributes_to rows this entity placed on other entities leave with it (their source is this datum, released above); forget the targets.
	rec.ct_targets = null
