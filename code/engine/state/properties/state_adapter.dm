// The one coupling point between properties and the state schema (track L,
// doc/rewrite/state.md §2). Property values that come from saved state are
// read only through here, and here only through the schema API
// (code/engine/state/schema.dm).

/// Current value of saved var `var_name` on `D`, or null if it isn't part of D's saved state.
/proc/property_state_value(datum/D, var_name as text) /*returns: field(D,var_name)|num*/
	if(!state_is_saved(D, var_name))
		return null
	if(isatom(D) && var_name == OP_KEY_CAP_STATE)
		var/atom/holder = D
		return capability_bits(holder)
	return D.get_var_by_name(var_name)

/// Whether `var_name` is part of `D`'s saved state.
/proc/property_state_has_var(datum/D, var_name as text) as num
	return state_is_saved(D, var_name)

/// The variant overrides that apply to instance `D`, or null.
/proc/property_instance_variant_vars(datum/D) as /list /*returns: list(text = json|path|/datum)*/
	return D.state_variant_baseline()
