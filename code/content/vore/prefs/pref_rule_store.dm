// Rule storage: the rule rows of a character (/datum/record/vore_prefs pref_rules / pref_global_rules), their validation and the
// edit API the settings panel uses. A row is always checked on the way in (pref_rule_clean()), whether it comes from the panel or a
// saved file, so the evaluator only ever sees a well-formed one: the right kinds, typed arguments, the caps of PREF_MAX_*.
// Rows are never edited in place: an edit builds a new list and writes it, so two records that share rows stay apart.

/// Whether `key` names a rule list: the global one or a mechanic's.
/proc/pref_rule_key_valid(key) as num
	return key == PREF_RULES_GLOBAL || !isnull(GLOB.pref_mechanics[key])

/// The most rules the list of `key` holds.
/proc/pref_rule_cap(key as text) as num
	return key == PREF_RULES_GLOBAL ? PREF_MAX_GLOBAL_RULES : PREF_MAX_RULES

/// The rules of one list, in order (a list the caller must not edit).
/proc/pref_rules_of(datum/record/vore_prefs/R, key as text) as /list /*returns: list(record(v = num, c = list(record(k = text, n = num, a = text|null, p = num))))*/
	if(key == PREF_RULES_GLOBAL)
		return R.pref_global_rules || list()
	return R.pref_rules?[key] || list()

/// Writes one list of rules (already clean and within the cap).
/proc/pref_rules_write(datum/record/vore_prefs/R, key as text, list/rules) as null
	if(key == PREF_RULES_GLOBAL)
		record_write(R, "pref_global_rules", length(rules) ? rules : null)
		return
	var/list/all = R.pref_rules ? R.pref_rules.Copy() : list()
	if(length(rules))
		all[key] = rules
	else
		all -= key
	record_write(R, "pref_rules", length(all) ? all : null)

/// The clean form of one rule row, or null when it is not valid.
/proc/pref_rule_clean(list/rule) as /list /*returns: list(text = json)*/
	if(!islist(rule))
		return null
	var/verdict = rule[PRK_VERDICT]
	if(!isnum(verdict) || verdict < PREF_NO || verdict > PREF_ASK)
		return null
	var/list/raw = rule[PRK_CONDITIONS]
	if(!islist(raw) || !length(raw) || length(raw) > PREF_MAX_CONDITIONS)
		return null
	var/list/conditions = list()
	for(var/entry in raw)
		var/list/clean = pref_condition_clean(entry)
		if(!clean)
			return null
		conditions += list(clean)
	return list(PRK_VERDICT = round(verdict), PRK_CONDITIONS = conditions)

/// The clean form of one condition, or null: the kind is one of the menu, the argument and amount have the kind's types.
/proc/pref_condition_clean(list/condition) as /list /*returns: list(text = json)*/
	if(!islist(condition))
		return null
	var/kind = condition[PRK_KIND]
	var/arg = condition[PRK_ARG]
	var/amount = condition[PRK_AMOUNT]
	var/negate = condition[PRK_NEGATE] ? 1 : 0
	switch(kind)
		if(PRC_SIZE_REL, PRC_WEIGHT_REL)
			if(!(arg in list(PRA_SMALLER, PRA_SAME, PRA_LARGER)))
				return null
			amount = isnum(amount) ? clamp(round(amount), 0, PREF_AMOUNT_MAX) : 0
		if(PRC_SIZE_UNDER, PRC_SIZE_OVER)
			if(!isnum(amount))
				return null
			arg = null
			amount = clamp(round(amount), 1, PREF_AMOUNT_MAX)
		if(PRC_ACTOR_KIND)
			if(!(arg in list(PRA_PLAYER, PRA_AI)))
				return null
			amount = 0
		if(PRC_MY_STATE)
			if(!(arg in list(PRA_AWAKE, PRA_ASLEEP, PRA_AFK, PRA_RESTRAINED, PRA_DEAD)))
				return null
			amount = 0
		if(PRC_LOCATION)
			if(!(arg in list(PRA_PRIVATE, PRA_PUBLIC)))
				return null
			amount = 0
		if(PRC_ON_LIST)
			if(!(arg in list(PRA_ALLOW_LIST, PRA_BLOCK_LIST)))
				return null
			amount = 0
		if(PRC_MY_ROLE)
			if(!(arg in list(PRA_PREY, PRA_PRED)))
				return null
			amount = 0
		if(PRC_ACTOR_SPECIES)
			if(!islist(arg) || !length(arg) || length(arg) > PREF_MAX_SPECIES)
				return null
			var/list/species /*: list(text) */ = list()
			for(var/name in arg)
				if(!istext(name) || !(name in GLOB.all_species))
					return null
				species |= name
			arg = species
			amount = 0
		else
			return null
	return list(PRK_KIND = kind, PRK_NEGATE = negate, PRK_ARG = arg, PRK_AMOUNT = amount)

/// A saved or sent list of rules, cleaned: invalid rows are dropped, the list is cut to its cap.
/proc/pref_rule_list_clean(list/raw, key as text) as /list /*returns: list(list(text = json))*/
	var/list/rules = list()
	if(!islist(raw))
		return rules
	for(var/entry in raw)
		var/list/clean = pref_rule_clean(entry)
		if(clean && length(rules) < pref_rule_cap(key))
			rules += list(clean)
	return rules

/// Cleans both rule fields of a freshly loaded record (a save's JSON can hold anything).
/proc/pref_rules_sanitize(datum/record/vore_prefs/R) as null
	var/list/global_rules = pref_rule_list_clean(R.pref_global_rules, PREF_RULES_GLOBAL)
	record_write(R, "pref_global_rules", length(global_rules) ? global_rules : null)
	var/list/all = list()
	if(islist(R.pref_rules))
		for(var/key in R.pref_rules)
			if(!istext(key) || isnull(GLOB.pref_mechanics[key]))
				continue
			var/list/rules = pref_rule_list_clean(R.pref_rules[key], key)
			if(length(rules))
				all[key] = rules
	record_write(R, "pref_rules", length(all) ? all : null)

/// Adds a rule to the end of a list. Returns null when done, else why not.
/proc/pref_rule_add(mob/owner, key as text, list/rule) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || !pref_rule_key_valid(key))
		return "unknown list"
	var/list/clean = pref_rule_clean(rule)
	if(!clean)
		return "not a valid rule"
	var/list/rules = pref_rules_of(R, key).Copy()
	if(length(rules) >= pref_rule_cap(key))
		return "too many rules"
	rules += list(clean)
	pref_rules_write(R, key, rules)
	return null

/// Replaces the rule at `index` (1-based).
/proc/pref_rule_replace(mob/owner, key as text, index as num, list/rule) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || !pref_rule_key_valid(key))
		return "unknown list"
	var/list/clean = pref_rule_clean(rule)
	if(!clean)
		return "not a valid rule"
	var/list/rules = pref_rules_of(R, key).Copy()
	if(!isnum(index) || index < 1 || index > length(rules))
		return "no such rule"
	rules[index] = clean
	pref_rules_write(R, key, rules)
	return null

/// Removes the rule at `index`.
/proc/pref_rule_remove(mob/owner, key, index as num) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || !pref_rule_key_valid(key))
		return "unknown list"
	var/list/rules = pref_rules_of(R, key).Copy()
	if(!isnum(index) || index < 1 || index > length(rules))
		return "no such rule"
	rules.Cut(index, index + 1)
	pref_rules_write(R, key, rules)
	return null

/// Moves the rule at `index` up (delta -1) or down (delta 1) the order.
/proc/pref_rule_move(mob/owner, key as text, index as num, delta as num) as text
	var/datum/record/vore_prefs/R = pref_record_of(owner)
	if(!R || !pref_rule_key_valid(key))
		return "unknown list"
	var/list/rules = pref_rules_of(R, key).Copy()
	var/target = index + delta
	if(!isnum(index) || index < 1 || index > length(rules) || target < 1 || target > length(rules) || !(delta in list(-1, 1)))
		return "no such rule"
	rules.Swap(index, target)
	pref_rules_write(R, key, rules)
	return null
