/datum/preference/faction_affiliations
	savefile_key = "faction_affiliations"
	savefile_identifier = PREFERENCE_CHARACTER
	category = "identity"
	group = "affiliations"
	widget = PREF_WIDGET_HIDDEN
	can_randomize = FALSE

/datum/preference/faction_affiliations/create_default_value()
	var/list/result /*: list(text = text) */ = list()
	for(var/faction_id in GLOB.reputation_factions)
		result[faction_id] = AFFILIATION_NEUTRAL
	return result

/datum/preference/faction_affiliations/pref_deserialize(input /*: json */, datum/preferences/preferences)
	var/list/result = create_default_value()
	if(!islist(input))
		return result
	var/list/source = reputation_migrate_legacy_ids(input, "faction_affiliations preference [preferences?.client_ckey]")
	var/list/choices /*: list(text) */ = GLOB.reputation_affiliation_choices
	for(var/faction_id in GLOB.reputation_factions)
		if(source[faction_id] in choices)
			result[faction_id] = source[faction_id]
	if(reputation_affiliation_total(result) > REPUTATION_AFFILIATION_NET_CAP)
		for(var/faction_id in GLOB.reputation_factions)
			if(reputation_for_affiliation(result[faction_id]) <= 0)
				continue
			result[faction_id] = AFFILIATION_NEUTRAL
			if(reputation_affiliation_total(result) <= REPUTATION_AFFILIATION_NET_CAP)
				break
	return result

/datum/preference/faction_affiliations/pref_serialize(input /*: json */)
	if(!islist(input))
		return create_default_value()
	var/list/affiliations = input
	return affiliations.Copy()

/datum/preference/faction_affiliations/is_valid(value /*: json */)
	if(!islist(value))
		return FALSE
	var/list/choices /*: list(text) */ = GLOB.reputation_affiliation_choices
	for(var/faction_id in GLOB.reputation_factions)
		if(!(value[faction_id] in choices))
			return FALSE
	return reputation_affiliation_total(value) <= REPUTATION_AFFILIATION_NET_CAP

/datum/preference/faction_affiliations/apply_to_human(mob/living/carbon/human/target, value /*: list(text = json) */)
	target.set_faction_affiliations(value)

/datum/preference/faction_affiliations/apply_to_silicon(mob/living/silicon/target, value /*: list(text = json) */)
	target.set_faction_affiliations(value)

/datum/preference/faction_affiliations/apply_to_animal(mob/living/simple_mob/target, value /*: list(text = json) */)
	target.set_faction_affiliations(value)
