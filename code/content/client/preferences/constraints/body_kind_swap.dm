// Switching a character between an organic, robot and pAI body keeps each body's look: the look of the body left
// is stored and the look of the body entered is put back (types/character/body_kinds.dm).

/datum/preference_constraint/body_kind_swap
	triggers = list("play_mode")
	affects = list("body_stores", "species", "custom_species", "custom_base", "h_style", "f_style", "body_markings", "age")

/datum/preference_constraint/body_kind_swap/apply(datum/preferences/preferences, changed_key as text, old_value as text, new_value /*: json|path|list(path) */)
	preferences.swap_body_kind(body_kind_of_play_mode(old_value), body_kind_of_play_mode(new_value))
