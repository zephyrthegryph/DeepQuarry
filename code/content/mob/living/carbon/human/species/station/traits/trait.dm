/// A prototype made once at world setup and shared, never deleted in a round: a reference to one cannot pin a deleted object (relations proposal wave 2).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/trait)
/datum/trait
	var/name as text|null
	var/desc = "Contact a developer if you see this trait." as text
	var/tutorial = "This trait has no detailed tutorial yet. Suggest one at #Dev-Suggestions on the discord!" as text //Use <br> for newlines, NOT \n

	var/cost = 0 as num
	var/sort = TRAIT_SORT_NORMAL as num	// Sort order, 1 before 2 before 3 etc. Alphabetical is used for same-group traits.
	var/category = TRAIT_TYPE_NEUTRAL as num	// What category this trait is. -1 is Negative, 0 is Neutral, 1 is Positive
	var/list/var_changes /* A list to apply to the custom species vars. */ //: list(text = num|text|path|list(path /datum/unarmed_attack)|list(text)|list(text = list(text)))
	var/alist/factors /* Body factors (stat id -> value) this trait grants the species. See code/modules/body/factors.dm. */ //: alist(num = num)
	var/list/var_changes_pref /* A list to apply to the preference vars. */ //: list(text = num)
	var/list/excludes /* Store a list of paths of traits to exclude, but done automatically if they change the same vars. */ //: list(path)
	var/can_take = ORGANICS|SYNTHETICS as num	// Can freaking synths use those.
	var/list/banned_species /* A list of species that can't take this trait */ //: list(path|text)
	var/list/allowed_species /* A list of species that CAN take this trait, use this if only a few species can use it. -shark */ //: list(text)
	var/custom_only = TRUE as num			// Trait only available for custom species
	var/varchange_type = TRAIT_VARCHANGE_ALWAYS_OVERRIDE as num	//Mostly used for non-custom species.
	var/has_preferences /* if set, should be a list of the preferences for this trait in the format: list("identifier/name of var to edit" = list(typeofpref, "text to display in prefs", TRAIT_NO_VAREDIT_TARGET/TRAIT_VAREDIT_TARGET_SPECIES/etc, (optional: default value)), etc) typeofpref should follow the defines in _traits.dm (eg. TRAIT_PREF_TYPE_BOOLEAN) */ //: list(text = json)|null
	var/special_env = FALSE as num
	var/added_component_path /* What per-mob state (a /datum/trait_state path, see species_state_add()) this trait applies, if any. */ //: path|null
	var/added_capability /* What capability (a /datum/capability path: a disability, absorbent, slip prone) this trait grants, with itself as the source. */ //: path|null


	// Traitgenes Traits can toggle mutations and disabilities

	///////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////
	// IMPORTANT - in 99% of situations you should NOT need to edit gene code when adding a new traitgene. Genes only handle the on/off state of traits, traits control the changes and behaviors!
	// Just keep pretending genecode doesn't exist and you should be fine. Traitgenes were made with that in mind, and are not intended to be something you need to edit every time you add a traitgene.
	// Traitgenes only require that your trait has both an apply() and unapply() if it does anything like adding verbs. Otherwise, you don't even need to add trait exceptions. traitgenes handle it automatically.
	// You probably shouldn't mark traits as traitgenes if they are custom species only, species locked, or species banned traits however... - Willbird
	///////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////

	var/is_genetrait = FALSE as num // When their trait's datum is init, it will be added to the library of genes a carbon can be mutated to have or not have
	var/list/activity_bounds = DNA_DEFAULT_BOUNDS /* Activation requirement for trait to turn on/off. Dna is automatically configured for this when first spawned */ //: list(num)
	var/hidden = FALSE as num  // If a trait does not show on the list, only useful for genetics only traits that cannot be taken at character creation
	var/mutation = 0 as num 	// Mutation to give (or 0)
	var/disability = 0 as num 	// Disability to give (or 0)
	var/sdisability = 0 as num // SDisability to give (or 0)
	var/addiction = null as text|null // Addiction reagent, null otherwise
	var/activation_message = null as text|null // If not null, shows a message when activated as a gene
	var/deactivation_message = null as text|null // If not null, shows a message when deactivated as a gene
	var/list/primitive_expression_messages /* Monkey's custom emote when they have this gene! */ //: list(text)

	var/datum/gene/trait/linked_gene = null // Internal use, do not assign.

	var/list/multiple_choice //: list(text)




//Proc can be overridden lower to include special changes, make sure to call up though for the vars changes
/datum/trait/proc/apply(datum/species/S,mob/living/carbon/human/H, trait_prefs = null) as null
	ASSERT(S)
	if(factors)
		S.grant_factors(factors)
		H?.body?.sync_species_factors()
	if(var_changes)
		for(var/V in var_changes)
			if(V == "flags") // Is bitflag, implimentation means traits can only GIVE you flags, not remove them.
				S.set_var_by_name(V, S.get_var_by_name(V) | var_changes[V])
			else
				if(!S.set_acceptance_shape_field(V, var_changes[V]))
					S.set_var_by_name(V, var_changes[V])
	if (trait_prefs)
		for (var/trait in trait_prefs)
			switch(has_preferences[trait][3])
				if(TRAIT_NO_VAREDIT_TARGET)
					continue
				if(TRAIT_VAREDIT_TARGET_SPECIES)
					if(!S.set_acceptance_shape_field(trait, trait_prefs[trait]))
						S.set_var_by_name(trait, trait_prefs[trait])
				if(TRAIT_VAREDIT_TARGET_MOB)
					if(trait in H.vars)
						H.set_var_by_name(trait, trait_prefs[trait])
					else // a lazy state field or trait field of the mob
						vars_write(H, trait, trait_prefs[trait])
	// Traitgenes Traits can toggle mutations and disabilities
	if(mutation)
		if(!(H.has_mutation(mutation)))
			H.add_mutation(mutation)
	if(disability)
		H.add_disabilities(disability) // bitflag
	if(sdisability)
		H.set_sdisabilities(H.sdisabilities | (sdisability)) // bitflag
	grant(H, granted_verb(/mob/living/carbon/human/proc/trait_tutorial), src)
	if(special_env)
		rel_add(S, nameof(S.env_traits), src)
	if(added_component_path && !species_state_has(H, added_component_path))
		species_state_add(H, added_component_path)
	if(added_capability)
		grant(H, added_capability, src)
	return

/// Verbs a mob has while its species carries this trait (read by human granted_verbs()). Pure. A trait
/// sets its own with TYPE_TABLE(/datum/trait/x, granted_verb_list, list(/mob/living/proc/y)). Shared and read-only.
TYPE_TABLE_DECLARE(/datum/trait, granted_verb_list, null) //: list(path = list(text))

/datum/trait/proc/granted_verbs() as /list /*returns: list(text)*/
	return TYPE_TABLE_GET(src, granted_verb_list)

/mob/living/carbon/human/granted_verbs()
	. = ..()
	for(var/trait_type in species?.traits)
		var/datum/trait/T = GLOB.all_traits[trait_type]
		var/list/verbs_of_trait /*: list(text) */ = T?.granted_verbs()
		if(verbs_of_trait)
			. |= verbs_of_trait

// Traitgenes Disabling traits, genes can be turned off after all!
/datum/trait/proc/unapply(datum/species/S,mob/living/carbon/human/H, trait_prefs = null) as null
	ASSERT(S)
	if(factors)
		S.revoke_factors(factors)
		H?.body?.sync_species_factors()
	if(var_changes)
		for(var/V in var_changes)
			if(V == "flags") // Is bitflag, this assumes traits can only ever GIVE you flags.
				if(!(S.initial_var_by_name(V) & var_changes[V]))
					S.set_var_by_name(V, S.get_var_by_name(V) & ~var_changes[V])
			else
				if(!S.set_acceptance_shape_field(V, S.initial_var_by_name(V)))
					S.set_var_by_name(V, S.initial_var_by_name(V))
	if (trait_prefs)
		for (var/trait in trait_prefs)
			switch(has_preferences[trait][3])
				if(TRAIT_NO_VAREDIT_TARGET)
					continue
				if(TRAIT_VAREDIT_TARGET_SPECIES)
					if(!S.set_acceptance_shape_field(trait, S.initial_var_by_name(trait)))
						S.set_var_by_name(trait, S.initial_var_by_name(trait))
				if(TRAIT_VAREDIT_TARGET_MOB)
					if(trait in H.vars)
						H.set_var_by_name(trait, H.initial_var_by_name(trait))
					else // a lazy state field or trait field of the mob: back to its default
						vars_write(H, trait, vv_var_default(H, trait))
	if(mutation)
		H.remove_mutation(mutation)
	if(disability)
		H.remove_disabilities(disability) // bitflag
	if(sdisability)
		H.set_sdisabilities(H.sdisabilities & (~sdisability)) // bitflag
	if(special_env)
		rel_remove(S, nameof(S.env_traits), src)
	if(added_capability && H)
		revoke(H, added_capability, src)
	if(added_component_path)
		if(species_state_has(H, added_component_path))
			if(LAZYLEN(S.species_component))
				//Species_component is a list of paths.
				for(var/checked_species_component in S.species_component)
					//Ex: ACP = /datum/trait_state/radioactive/type2 CSC = /datum/trait_state/radioactive. This returns.
					if(ispath(added_component_path, checked_species_component))
						return
					//Ex: ACP = /datum/trait_state/radioactive CSC = /datum/trait_state/radioactive/shadekin. This passes.
					if(ispath(checked_species_component, added_component_path))
						return
			species_state_remove(H, added_component_path)
	return

/datum/trait/proc/send_message(mob/living/carbon/human/H, enabled as num) as null
	if(enabled)
		if(!activation_message)
			return
		to_chat(H,activation_message)
	else
		if(!deactivation_message)
			return
		to_chat(H,deactivation_message)

//Applying trait to preferences rather than just us.
/datum/trait/proc/apply_pref(datum/preferences/P) as null
	ASSERT(P)
	if(var_changes_pref)
		// route through /datum/preference when the key has been migrated
		for(var/V in var_changes_pref)
			var/datum/preference/migrated = GLOB.preference_entries_by_key[V]
			if(migrated)
				P.update_preference_by_type(migrated.type, var_changes_pref[V])
			else
				P.set_var_by_name(V, var_changes_pref[V])
	return

//Similar to the above, but for removing. Probably won't be called often/ever.
/datum/trait/proc/remove(datum/species/S) as null
	ASSERT(S)
	return

//Similar to the above, but for removing.
/datum/trait/proc/remove_pref(datum/preferences/P) as null
	ASSERT(P)
	if(var_changes_pref)
		// reset migrated keys to their /datum/preference default
		for(var/V in var_changes_pref)
			var/datum/preference/migrated = GLOB.preference_entries_by_key[V]
			if(migrated)
				P.update_preference_by_type(migrated.type, migrated.create_default_value())
			else
				P.set_var_by_name(V, P.initial_var_by_name(V))
	return

/datum/trait/proc/get_default_prefs() as /list /*returns: list(text = json)*/
	if (!LAZYLEN(has_preferences))
		return null
	var/list/prefs = list()
	for (var/j in has_preferences)
		var/default = default_value_for_pref(j)
		prefs[j] = default
	return prefs

/datum/trait/proc/default_value_for_pref(pref as text) as num|text
	if (length(has_preferences[pref]) > 3) //custom default
		return has_preferences[pref][4]
	switch(has_preferences[pref][1])
		if(TRAIT_PREF_TYPE_BOOLEAN) //boolean
			return TRUE
		if(TRAIT_PREF_TYPE_COLOR) //color
			return "#ffffff"
		if(TRAIT_PREF_TYPE_STRING) //string
			return ""
		if(TRAIT_PREF_TYPE_LIST) //list
			return ""
	return

/datum/trait/proc/apply_sanitization_to_string(pref, input) as num|text
	if (has_preferences[pref][1] != TRAIT_PREF_TYPE_STRING || length(input) <= 0)
		return default_value_for_pref(pref)
	input = sanitizeSafe(input, MAX_NAME_LEN)
	if (length(input) <= 0)
		return default_value_for_pref(pref)
	return input

/datum/trait/proc/environment_effects(mob/living/carbon/human/H) as null
	return

CAPABILITIES(/datum/trait)
	links(/datum/trait::linked_gene, /datum/gene/trait::linked_trait)
