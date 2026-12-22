// machinery_misc: lazy state of /obj/machinery (storage contract, doc/rewrite/storage_contract.md): a row of an engine table keyed by the holder's slot, no var on the holder.
// read a field with STATE_PEEK(A, machinery_misc, field), write with STATE_SET(A, machinery_misc, field, value), end it with machinery_misc_clear(A).

/datum/machinery_misc_state
	parent_type = /datum/lazy_state
	/// /obj/machinery
	var/gas_dependency_wake_count = 0 as num
	var/heat_output_now = 0 as num
	/// Whole-machine EMP rejection supplied by insulating component materials: lazy state field material_emp_resistance (default 0).
	var/material_emp_resistance = 0 as num
	var/rebuilding //: num|null
	/// A mapped machine's board while it is still data: the path or VARIANT() its type names, until board() makes the item (null once real).
	var/stock_circuit //: path|null
	var/recursive_set = FALSE as num
	var/list/material_component_manifest //: list(text)
