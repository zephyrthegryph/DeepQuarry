// The rule evaluator: walks a character's saved rule rows (pref_rule_store.dm) for one mechanic. It is a small evaluator of its own, not
// an engine requirement tree: a rule is data, a condition is one of the fixed kinds below.
//
// A rule decides when every one of its conditions holds (a condition may be negated). A condition that cannot be judged (it names
// the actor and there is none, or a role nobody plays) does not hold, negated or not, so the rule is skipped.

/// The verdict (PREF_YES / PREF_NO / PREF_ASK) of the first rule that matches, the global rules before the mechanic's own; null when none does.
/proc/pref_rules_decide(datum/record/vore_prefs/R, mob/owner, atom/actor, datum/pref_mechanic/M, role as num, list/explain = null, prefix = "" as text) as num
	if(!length(R.pref_global_rules) && !length(R.pref_rules))
		return null
	var/list/own = R.pref_rules ? R.pref_rules[M.id] : null
	for(var/list/rule as anything in R.pref_global_rules)
		if(pref_rule_matches(rule, owner, actor, role))
			return pref_rule_decided(rule, owner, actor, M, PREF_RULES_GLOBAL, explain, prefix)
	for(var/list/rule as anything in own)
		if(pref_rule_matches(rule, owner, actor, role))
			return pref_rule_decided(rule, owner, actor, M, M.id, explain, prefix)
	return null

/proc/pref_rule_decided(list/rule, mob/owner, atom/actor, datum/pref_mechanic/M, list_key as text, list/explain, prefix as text) as num
	var/verdict = rule[PRK_VERDICT]
	explain?.Add("[prefix]a [list_key == PREF_RULES_GLOBAL ? "rule for every mechanic" : "rule of this mechanic"] decided: [pref_rule_sentence(rule)]")
	log_vore("PREF RULE: [owner] ([owner?.ckey]) decided [M.id] as [verdict] for [actor] by a [list_key] rule")
	return verdict

/// Whether every condition of a rule holds.
/proc/pref_rule_matches(list/rule, mob/owner, atom/actor, role as num) as num
	var/list/conditions = rule[PRK_CONDITIONS]
	if(!length(conditions))
		return FALSE
	for(var/list/condition as anything in conditions)
		var/holds = pref_condition_holds(condition, owner, actor, role)
		if(isnull(holds))
			return FALSE
		if(condition[PRK_NEGATE])
			holds = !holds
		if(!holds)
			return FALSE
	return TRUE

/// TRUE or FALSE for one condition, or null when it cannot be judged.
/proc/pref_condition_holds(list/condition, mob/owner, atom/actor, role as num) as num
	var/kind = condition[PRK_KIND]
	var/arg = condition[PRK_ARG]
	var/amount = condition[PRK_AMOUNT]
	switch(kind)
		if(PRC_SIZE_REL)
			return pref_ratio_holds(pref_size_of(actor), pref_size_of(owner), arg, amount)
		if(PRC_WEIGHT_REL)
			return pref_ratio_holds(pref_weight_of(actor), pref_weight_of(owner), arg, amount)
		if(PRC_SIZE_UNDER)
			var/size = pref_size_of(actor)
			return isnull(size) ? null : size * 100 < amount
		if(PRC_SIZE_OVER)
			var/size = pref_size_of(actor)
			return isnull(size) ? null : size * 100 > amount
		if(PRC_ACTOR_KIND)
			if(!ismob(actor))
				return null
			var/mob/who = actor
			var/is_player = !!(who.client || who.ckey)
			return arg == PRA_PLAYER ? is_player : !is_player
		if(PRC_ACTOR_SPECIES)
			if(!ishuman(actor))
				return null
			var/mob/living/carbon/human/H = actor
			return (H.species?.name in arg) ? TRUE : FALSE
		if(PRC_MY_STATE)
			return pref_state_holds(owner, arg)
		if(PRC_LOCATION)
			var/area/A = get_area(owner)
			if(!A)
				return null
			var/private = A.flag_check(AREA_SOUNDPROOF)
			return arg == PRA_PRIVATE ? private : !private
		if(PRC_ON_LIST)
			if(!ismob(actor))
				return null
			return pref_name_listed(pref_record_of(owner), arg == PRA_ALLOW_LIST ? PREF_LIST_ALLOW : PREF_LIST_BLOCK, actor)
		if(PRC_MY_ROLE)
			if(role == PREF_ROLE_NONE)
				return null
			return (arg == PRA_PREY) == (role == PREF_ROLE_PREY)
	return null

/// One accessor for every size condition: the effective size (code/content/vore/resizing/resize.dm), null for something that is no body.
/proc/pref_size_of(atom/A) as num
	if(!isliving(A))
		return null
	var/mob/living/L = A
	return L.get_effective_size(FALSE)

/// One accessor for every weight condition: the effective weight.
/proc/pref_weight_of(atom/A) as num
	if(!isliving(A))
		return null
	var/mob/living/L = A
	return L.get_effective_weight()

/// Whether the actor's measure stands in the relation to the owner's: "smaller" and "larger" are strict, or at most / at least `percent`
/// of the owner's when one is given; "same" is within `percent` (10 when none) either way.
/proc/pref_ratio_holds(actor_measure as num, owner_measure as num, relation, percent as num) as num
	if(isnull(actor_measure) || isnull(owner_measure) || owner_measure <= 0)
		return null
	var/ratio = actor_measure / owner_measure
	switch(relation)
		if(PRA_SMALLER)
			return percent ? ratio <= percent / 100 : ratio < 1
		if(PRA_LARGER)
			return percent ? ratio >= percent / 100 : ratio > 1
		if(PRA_SAME)
			return abs(ratio - 1) <= (percent ? percent : PREF_SAME_TOLERANCE) / 100
	return null

/// The owner's state, for the "my state" condition.
/proc/pref_state_holds(mob/owner, state) as num
	switch(state)
		if(PRA_DEAD)
			return owner.is_dead()
		if(PRA_ASLEEP)
			return owner.stat == UNCONSCIOUS
		if(PRA_AFK)
			return pref_owner_is_away(owner)
		if(PRA_RESTRAINED)
			return !!owner.restrained()
		if(PRA_AWAKE)
			return !owner.is_dead() && owner.stat == CONSCIOUS && !pref_owner_is_away(owner)
	return null
