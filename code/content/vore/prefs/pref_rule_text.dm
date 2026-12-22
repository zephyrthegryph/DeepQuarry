// The words of the rules: the one table of the condition menu (what the panel offers and how a condition reads as a sentence).

/// The settings, as words.
/proc/pref_setting_word(setting) as text
	switch(setting)
		if(PREF_YES)
			return "yes"
		if(PREF_ASK)
			return "ask"
	return "no"

/// How a rule's verdict starts its sentence.
/proc/pref_verdict_word(verdict) as text
	switch(verdict)
		if(PREF_YES)
			return "Allow"
		if(PREF_ASK)
			return "Ask"
	return "Refuse"

/// The condition menu: kind -> list(label, args (arg -> phrase), amounts, amount_mode). Everything the panel offers is here, and the
/// sentences are built from the same rows, so the menu and the words cannot disagree.
GLOBAL_LIST_INIT(pref_condition_menu, pref_condition_menu_build()) //: list(text = record(label = text, args = list(text = text), amounts = list(num), amount_mode = num))

/// The percents a relation can be given ("at least 150% of mine") and the ones an absolute size is compared with.
GLOBAL_LIST_INIT(pref_relation_amounts, list(10, 25, 50, 75, 100, 125, 150, 200, 300, 500)) //: list(num)
GLOBAL_LIST_INIT(pref_absolute_amounts, list(25, 50, 75, 90, 100, 110, 125, 150, 200, 300, 500)) //: list(num)

/proc/pref_condition_menu_build() as /list /*returns: list(text = json)*/
	var/list/relation_amounts /*: list(num) */ = GLOB.pref_relation_amounts
	var/list/absolute_amounts /*: list(num) */ = GLOB.pref_absolute_amounts
	var/list/menu = list()
	menu[PRC_SIZE_REL] = list("label" = "Their size", "args" = list(PRA_SMALLER = "is smaller than mine", PRA_SAME = "is about the same as mine", PRA_LARGER = "is larger than mine"), "amounts" = relation_amounts, "amount_mode" = PREF_AMOUNT_OPTIONAL)
	menu[PRC_WEIGHT_REL] = list("label" = "Their weight", "args" = list(PRA_SMALLER = "is lighter than mine", PRA_SAME = "is about the same as mine", PRA_LARGER = "is heavier than mine"), "amounts" = relation_amounts, "amount_mode" = PREF_AMOUNT_OPTIONAL)
	menu[PRC_SIZE_UNDER] = list("label" = "Their size is under", "args" = list(), "amounts" = absolute_amounts, "amount_mode" = PREF_AMOUNT_REQUIRED)
	menu[PRC_SIZE_OVER] = list("label" = "Their size is over", "args" = list(), "amounts" = absolute_amounts, "amount_mode" = PREF_AMOUNT_REQUIRED)
	menu[PRC_ACTOR_KIND] = list("label" = "They are", "args" = list(PRA_PLAYER = "a player", PRA_AI = "an AI (nobody at the keyboard)"), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	menu[PRC_ACTOR_SPECIES] = list("label" = "Their species is", "args" = list(), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	menu[PRC_MY_STATE] = list("label" = "I am", "args" = list(PRA_AWAKE = "awake", PRA_ASLEEP = "asleep", PRA_AFK = "away from the keyboard", PRA_RESTRAINED = "restrained", PRA_DEAD = "dead"), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	menu[PRC_LOCATION] = list("label" = "We are in", "args" = list(PRA_PRIVATE = "a private area", PRA_PUBLIC = "a public area"), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	menu[PRC_ON_LIST] = list("label" = "They are on my", "args" = list(PRA_ALLOW_LIST = "allow list", PRA_BLOCK_LIST = "block list"), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	menu[PRC_MY_ROLE] = list("label" = "My role is", "args" = list(PRA_PREY = "the prey", PRA_PRED = "the predator"), "amounts" = list(), "amount_mode" = PREF_AMOUNT_NONE)
	return menu

/// One condition as words ("their size is larger than mine by at least 150%").
/proc/pref_condition_sentence(list/condition) as text
	var/kind = condition[PRK_KIND]
	var/arg = condition[PRK_ARG]
	var/amount = condition[PRK_AMOUNT]
	var/text
	switch(kind)
		if(PRC_SIZE_REL, PRC_WEIGHT_REL)
			var/noun = kind == PRC_SIZE_REL ? "size" : "weight"
			switch(arg)
				if(PRA_SMALLER)
					text = amount ? "their [noun] is at most [amount]% of mine" : "their [noun] is [kind == PRC_SIZE_REL ? "smaller" : "lighter"] than mine"
				if(PRA_LARGER)
					text = amount ? "their [noun] is at least [amount]% of mine" : "their [noun] is [kind == PRC_SIZE_REL ? "larger" : "heavier"] than mine"
				else
					text = "their [noun] is within [amount ? amount : PREF_SAME_TOLERANCE]% of mine"
		if(PRC_SIZE_UNDER)
			text = "their size is under [amount]%"
		if(PRC_SIZE_OVER)
			text = "their size is over [amount]%"
		if(PRC_ACTOR_KIND)
			text = "they are [arg == PRA_PLAYER ? "a player" : "an AI"]"
		if(PRC_ACTOR_SPECIES)
			text = "their species is [english_list(arg, and_text = " or ")]"
		if(PRC_MY_STATE)
			text = "I am [arg == PRA_AFK ? "away from the keyboard" : arg]"
		if(PRC_LOCATION)
			text = "we are in a [arg] area"
		if(PRC_ON_LIST)
			text = "they are on my [arg == PRA_ALLOW_LIST ? "allow" : "block"] list"
		if(PRC_MY_ROLE)
			text = "I am the [arg == PRA_PREY ? "prey" : "predator"]"
		else
			text = "(unknown condition)"
	return condition[PRK_NEGATE] ? "it is not true that [text]" : text

/// A rule as one sentence ("Refuse when their size is larger than mine and they are a player.").
/proc/pref_rule_sentence(list/rule) as text
	var/list/parts /*: list(null|text) */ = list()
	for(var/list/condition as anything in rule[PRK_CONDITIONS])
		parts += pref_condition_sentence(condition)
	return "[pref_verdict_word(rule[PRK_VERDICT])] when [english_list(parts, and_text = " and ")]."
