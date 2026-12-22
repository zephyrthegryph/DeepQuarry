// /datum/perk base class.
//
// Each perk belongs to a tree (visual grouping); each tree belongs to a category
// (pool bucket). The perk's *category* (the PERK_KIND_* it draws from) is derived
// from the tree's parent category, but stored on the perk for fast lookup so the
// validator and apply hook don't have to chase indirections.
//
// Body perks declare `var_changes` (assoc list of species/mob vars → values) and the
// apply hook applies them the same way traits apply theirs. Mind perks override
// grant(target, prefs) / revoke(target, prefs).

/datum/perk
	abstract_type = /datum/perk

	var/name = "Unnamed Perk" as text
	var/desc = "This perk has no description yet." as text

	/// FontAwesome icon name shown on the perk card. Defaults to a neutral circle so
	/// unset perks still render something.
	var/icon_name = "circle-dot" as text

	/// PERK_KIND_BODY or PERK_KIND_MIND. Tells the budget code which side draws this perk.
	var/perk_kind = PERK_KIND_MIND as text

	/// PERK_CATEGORY_* id of the parent category. Pool draws this on lookup.
	var/category = null as text|null

	/// PERK_TREE_* id of the visual grouping the perk lives in.
	var/tree = null as text|null

	/// Point cost out of the category's pool. Typical range 1-3.
	var/cost = 1 as num

	/// Optional: list of other /datum/perk subpaths that must already be selected.
	var/list/requires = null //: list(path)

	/// Body var_changes — assoc list mirroring /datum/trait.var_changes. Applied to
	/// the synthesized species datum. Leave null for Mind perks and override grant().
	var/list/var_changes = null //: list(text = num)
	/// Body factors (stat id -> value) granted to the species, like a trait's.
	var/alist/factors //: alist(num = num)

	/// Optional per-mob state (a /datum/trait_state path, see species_state_add()) to add on grant / remove on revoke.
	var/added_component_path = null //: path|null

	/// Sort priority used by the React tree layout to order perks within a tier.
	/// Lower comes first (top-most or left-most). Default 0; perks within the same
	/// tier with equal sort_priority fall back to name-based ordering. Useful for
	/// putting chain-head perks before standalones or stamping "this perk should
	/// be the first thing players see in this tree".
	var/sort_priority = 0 as num

	/// Explicit column position in the tree layout (in column units). null means
	/// "auto-layout decides". When set, the React side places the perk at exactly
	/// this column instead of computing one from the subtree algorithm.
	var/tree_x = null //: num|null

	/// Explicit row position (tier) in the tree layout. null means auto-derive
	/// from the requires DAG. Allows the author to lift a perk to a specific tier
	/// regardless of its requires chain depth.
	var/tree_y = null //: num|null

/datum/perk/proc/grant(mob/living/carbon/human/target, datum/preferences/preferences) as null
	if(added_component_path && !species_state_has(target, added_component_path))
		species_state_add(target, added_component_path)

/datum/perk/proc/revoke(mob/living/carbon/human/target, datum/preferences/preferences) as null
	if(added_component_path && species_state_has(target, added_component_path))
		species_state_remove(target, added_component_path)

/// Apply this perk's var_changes and body factors to the synthesized species.
/datum/perk/proc/apply_var_changes(datum/species/S) as null
	if(!S)
		return
	if(factors)
		S.grant_factors(factors)
	if(!var_changes)
		return
	for(var/V in var_changes)
		if(V == "flags") // Bitflag merge, like traits.
			S.set_var_by_name(V, S.get_var_by_name(V) | var_changes[V])
		else
			S.set_var_by_name(V, var_changes[V])

/datum/perk/body
	abstract_type = /datum/perk/body
	perk_kind = PERK_KIND_BODY

/datum/perk/mind
	abstract_type = /datum/perk/mind
	perk_kind = PERK_KIND_MIND
