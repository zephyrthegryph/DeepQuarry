// atom_misc: lazy state of /atom (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, atom_misc, field), write with STATE_SET(A, atom_misc, field, value), end it with atom_misc_clear(A).

/datum/atom_misc_state
	parent_type = /datum/lazy_state
	/// / Per-instance catalogue scan delay, or unset for the per-type default.
	var/catalogue_delay //: num|null
	var/examine_icon_snapshot //: /icon|/image|null
	/// / Bitflags of lighting-related atom properties (LIGHT_ATTACHED, ...): a lazy state field, since almost no atom has any. Read with STATE_PEEK(A, atom_misc, light_flags).
	var/light_flags = NONE as num
	/// base_vars wave 3
	var/map_json_data //: json|null
	/// Integrity while the atom is below max_integrity; null while it is intact (get_integrity()).
	var/atom_integrity //: num|null
	/// Surface germs; null while the type's default (germs() / set_germs()).
	var/surface_germs //: num|null
	var/list/atom_colours //: list(text|list(num)|null)
	var/list/observer_listeners //: list(text = list(/datum = /proc))
	var/list/z_update_images //: list(/image)
	var/armor_override //: /datum/armor|null

CAPABILITIES(/datum/atom_misc_state)
	ref_one(nameof(armor_override), /datum/armor, weak = TRUE)

