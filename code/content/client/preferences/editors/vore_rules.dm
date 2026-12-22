// The rules panel of the Preferences tab: each consent mechanic's setting and its ordered rules (code/content/vore/prefs/), the rules
// for every mechanic, and a tester that asks "what would happen if this character did that to me". The rules live in the character's
// vore record (pref_rules / pref_global_rules); this editor only edits them through pref_rule_add() and its relatives, then writes the
// vore save like the rest of the tab. Everything the player picks is a choice from the condition menu, never typed text.

/datum/preference_editor/vore_rules
	key = "vore_rules"
	data_reads_outside_prefs = TRUE // the body's vore state and the belly setup body, not only the settings
	category = "preferences"
	sort_order = 11
	/// The tester's last answer per player (ckey -> list(partner, mechanic, role, allowed, lines)); view state of the open window only.
	var/list/test_results //: list(text = record(partner = text, mechanic = text, role = num, allowed = num, lines = list(text)))

UI_SCHEMA(pref_rule_row, row(verdict = int(), sentence = schema_text(), conditions = list_of(row(k = schema_text(), n = int(), a = nullable(schema_any()), p = int()))))

/// The wire shape of /datum/preference_editor/vore_rules's build_ui_data(): null while the player has no body to hold the rules.
UI_SCHEMA(pref_editor_vore_rules, row(global_rules = list_of(pref_rule_row()), mechanics = list_of(row(id = schema_text(), name = schema_text(), group = schema_text(), setting = int(), can_ask = bool(), rules = list_of(pref_rule_row()))), menu = row(kinds = list_of(row(id = schema_text(), label = schema_text(), args = list_of(row(id = schema_text(), label = schema_text())), amounts = list_of(int()), amount_mode = int())), species = list_of(schema_text()), caps = row(rules = int(), global_rules = int(), conditions = int(), species = int())), partners = list_of(row(id = schema_text(), name = schema_text(), allow = bool(), block = bool())), lists = row(allow = list_of(row(name = schema_text(), legacy = bool())), block = list_of(row(name = schema_text(), legacy = bool())), cap = int()), tested = nullable(row(partner = schema_text(), mechanic = schema_text(), role = int(), allowed = bool(), lines = list_of(schema_text())))))

/datum/preference_editor/vore_rules/build_ui_data(datum/preferences/preferences)
	var/mob/M = preferences.client()?.mob
	var/datum/record/vore_prefs/R = M ? pref_record_of(M) : null
	if(!R)
		return null
	var/list/mechanics = list()
	for(var/id in GLOB.pref_mechanics)
		var/datum/pref_mechanic/mech = GLOB.pref_mechanics[id]
		mechanics += list(list("id" = mech.id, "name" = mech.name, "group" = mech.group, "setting" = pref_setting_of(R, mech), "can_ask" = pref_can_ask(mech), "rules" = vore_rules_wire(pref_rules_of(R, mech.id))))
	return list(
		"global_rules" = vore_rules_wire(pref_rules_of(R, PREF_RULES_GLOBAL)),
		"mechanics" = mechanics,
		"menu" = vore_rules_menu(),
		"partners" = vore_rules_partners(M, R),
		"lists" = list("allow" = pref_names_wire(R, PREF_LIST_ALLOW), "block" = pref_names_wire(R, PREF_LIST_BLOCK), "cap" = PREF_MAX_NAMES),
		"tested" = test_results?[M.ckey],
	)

/// Rules as the window shows them: the row and its sentence.
/proc/vore_rules_wire(list/rules) as /list /*returns: list(list(text = json))*/
	var/list/wire = list()
	for(var/list/rule as anything in rules)
		wire += list(list("verdict" = rule[PRK_VERDICT], "sentence" = pref_rule_sentence(rule), "conditions" = rule[PRK_CONDITIONS]))
	return wire

/// The condition menu and the caps, for the editor's dropdowns.
/proc/vore_rules_menu() as /list /*returns: list(text = list(text)|list(list(text = list(list(text = text))|list(num)|num|text))|list(text = num))*/
	var/list/kinds = list()
	for(var/kind in GLOB.pref_condition_menu)
		var/list/row = GLOB.pref_condition_menu[kind]
		var/list/arg_rows = list() // not `args`: a local of that name is "duplicate definition" in DreamMaker
		for(var/arg in row["args"])
			arg_rows += list(list("id" = arg, "label" = row["args"][arg]))
		kinds += list(list("id" = kind, "label" = row["label"], "args" = arg_rows, "amounts" = row["amounts"], "amount_mode" = row["amount_mode"]))
	var/list/species /*: list(text) */ = list()
	for(var/name in GLOB.all_species)
		species += name
	return list("kinds" = kinds, "species" = species, "caps" = list("rules" = PREF_MAX_RULES, "global_rules" = PREF_MAX_GLOBAL_RULES, "conditions" = PREF_MAX_CONDITIONS, "species" = PREF_MAX_SPECIES))

/// The characters the tester and the lists can pick: the other living characters of connected players. Each is offered by a pick token
/// (the body's handle_of(), as text), never its player's key; vore_rules_partner() resolves a token again and takes only a character this list would offer
/// now. `allow` / `block` say whether the character is on that list of `R` already.
/proc/vore_rules_partners(mob/owner, datum/record/vore_prefs/R = null) as /list /*returns: list(list(text = null|num|text))*/
	var/list/partners /*: list(list(text = null|num|text)) */ = list()
	for(var/client/C as anything in GLOB.clients)
		var/mob/living/who = C.mob
		if(!vore_rules_partner_offered(owner, who) || length(partners) >= 100)
			continue
		partners += list(list("id" = vore_rules_pick_token(who), "name" = who.real_name || who.name, "allow" = pref_name_listed(R, PREF_LIST_ALLOW, who), "block" = pref_name_listed(R, PREF_LIST_BLOCK, who)))
	return partners

/// The pick token of a character: its handle as whole-number text (num2text with enough digits: "[]" would print a large handle in exponent form).
/proc/vore_rules_pick_token(mob/who) as text
	return num2text(handle_of(who), 12)

/// Whether `who` is a character vore_rules_partners() offers `owner`: another living body a connected player drives.
/proc/vore_rules_partner_offered(mob/owner, mob/living/who) as num
	return istype(who) && who != owner && !isnull(who.client)

/// The character a pick token names (see vore_rules_partners()), or null: a token that is no offered character's handle (a key, a typed
/// name, a body nobody drives) names nobody.
/proc/vore_rules_partner(mob/owner, token /*: text */) as /mob/living
	if(!istext(token))
		return null
	var/datum/referent = handle_get(token)
	if(!istype(referent, /mob/living))
		return null
	var/mob/living/who = referent
	if(vore_rules_pick_token(who) != token || !vore_rules_partner_offered(owner, who))
		return null
	return who

/datum/preference_editor/vore_rules/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	if(!user?.client || user.client != preferences.client())
		return PREF_UPDATE_REJECTED
	return apply_action(user, action, params)

/// Runs one action on the user's own rules (the window's actions, reached through handle_action()).
/datum/preference_editor/vore_rules/proc/apply_action(mob/user, action as text, list/params /*: list(text = json) */) as num
	var/list/typed
	var/problem
	switch(action)
		if("set_setting")
			typed = payload_args(src, params, list("mechanic" = schema_text(), "setting" = int()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			var/datum/pref_mechanic/mech = GLOB.pref_mechanics[typed["mechanic"]]
			if(!mech || !(typed["setting"] in list(PREF_YES, PREF_NO, PREF_ASK)) || (typed["setting"] == PREF_ASK && !pref_can_ask(mech)))
				return PREF_UPDATE_REJECTED
			pref_set(user, mech.id, typed["setting"])
		if("rule_save")
			typed = payload_args(src, params, list("key" = schema_text(), "index" = int(), "rule" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			problem = typed["index"] > 0 ? pref_rule_replace(user, typed["key"], typed["index"], typed["rule"]) : pref_rule_add(user, typed["key"], typed["rule"])
		if("rule_remove")
			typed = payload_args(src, params, list("key" = schema_text(), "index" = int()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			problem = pref_rule_remove(user, typed["key"], typed["index"])
		if("rule_move")
			typed = payload_args(src, params, list("key" = schema_text(), "index" = int(), "delta" = int()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			problem = pref_rule_move(user, typed["key"], typed["index"], typed["delta"])
		if("name_add")
			typed = payload_args(src, params, list("list" = schema_text(), "partner" = schema_text()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			var/mob/living/partner = vore_rules_partner(user, typed["partner"])
			problem = partner ? pref_name_add(user, typed["list"], partner) : "that character is not here"
		if("name_remove")
			typed = payload_args(src, params, list("list" = schema_text(), "index" = int()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			problem = pref_name_remove(user, typed["list"], typed["index"])
		if("test")
			typed = payload_args(src, params, list("partner" = schema_text(), "mechanic" = schema_text(), "role" = int()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			return run_test(user, typed["partner"], typed["mechanic"], typed["role"])
		else
			return PREF_UPDATE_UNCHANGED
	if(problem)
		to_chat(user, span_warning("The change was not saved: [problem]."))
		return PREF_UPDATE_REJECTED
	if(!user.save_vore_settings())
		to_chat(user, span_warning("This body is not your character, so the change applies to it only. Save it from the Vore Panel to keep it."))
	log_vore("[key_name(user)] changed their preference rules ([action]) in character setup")
	return PREF_UPDATE_ACCEPTED

/// Asks pref_allows() what it would answer for another character, and keeps the answer for the window.
/datum/preference_editor/vore_rules/proc/run_test(mob/user, partner_id /*: text */, mechanic as text, role as num) as num
	var/mob/living/partner = vore_rules_partner(user, partner_id)
	if(!partner || !GLOB.pref_mechanics[mechanic] || role < PREF_ROLE_NONE || role > PREF_ROLE_PRED)
		return PREF_UPDATE_REJECTED
	var/list/lines = list()
	var/refusal = pref_allows(user, partner, mechanic, role, lines)
	LAZYINITLIST(test_results)
	test_results[user.ckey] = list("partner" = partner_id, "mechanic" = mechanic, "role" = role, "allowed" = isnull(refusal), "lines" = lines)
	return PREF_UPDATE_ACCEPTED
