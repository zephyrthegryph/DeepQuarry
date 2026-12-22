// fire_fx: lazy state of /obj (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, fire_fx, field), write with STATE_SET(A, fire_fx, field, value), end it with fire_fx_clear(A).

/datum/fire_fx_state
	parent_type = /datum/lazy_state
	/// The fields of one holder's row.
	var/burn_ended_by //: text|null
	var/burn_fuel = 0 as num
	var/burn_overlay //: /mutable_appearance|null
	var/burn_particle_type //: path|null
	var/burning_particles //: /particles|null
	var/custom_fire_overlay //: /mutable_appearance|null
