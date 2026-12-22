// Properties that change while the game runs, for rules (rules.md §4).
//
// Temperature is channel-backed (PROP_SOURCE_DOMAIN): rules over it compile to
// reactor watches on the object's heat node. Integrity is DM-owned: it
// publishes a reactor key when it changes, and rules over it re-evaluate then.

// ---- Channel-backed (domain) providers ----

/// A base provider whose value lives on a reactor channel of a per-object node.
/datum/property_provider/domain
	source = PROP_SOURCE_DOMAIN
	/// RX_CH_* channel on the node.
	var/channel as num|null

/// The node handle for `D`, creating it when `create`. Null if it has none.
/datum/property_provider/domain/proc/node_of(datum/D, create as num) as /datum/rx_node
	return rule_node(D, property, create ? src : null)

/datum/property_provider/domain/instance_value(datum/D)
	var/handle = node_of(D, FALSE)
	return isnull(handle) ? null : rx_node_read(handle, channel)

/datum/property_provider/domain/test_write(datum/D, value)
	var/handle = node_of(D, FALSE)
	if(isnull(handle))
		return FALSE
	// rx_node_write() flushes deterministically itself (reactor_adapter.dm)
	// so this doesn't need its own rx_flush().
	rx_node_write(handle, channel, value)
	return TRUE

/datum/property_def/temperature
	id = PROP_TEMPERATURE
	name = "Temperature"
	desc = "The object's own temperature, from its heat node."
	unit = PROP_UNIT_KELVIN
	aggregator = PROP_AGG_MAX
	min_value = 0
	high_word = "hot"
	low_word = "cold"

/// An object's temperature is its heat body's, or its surroundings' at rest
/// (M4). Rules over it watch the body (reactor_adapter.dm).
/datum/property_provider/domain/heat
	property = PROP_TEMPERATURE
	applies_to = /obj
	unit = PROP_UNIT_KELVIN
	channel = RX_CH_TEMPERATURE

/datum/property_provider/domain/heat/instance_value(datum/D)
	var/atom/A = D
	return A.get_temperature()

/datum/property_provider/domain/heat/test_write(datum/D, value)
	var/atom/A = D
	if(!A.create_heat_body())
		return FALSE
	heat_body_couple(A.heat_body, 0, HEAT_TARGET_NONE, 0, 0)
	heat_body_set_temperature(A.heat_body, value)
#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)
	// See /datum/property_provider/domain/test_write(): flush here too, so
	// PROP_TEMPERATURE writes on /obj (the common case -- paper ignition, the
	// generated threshold tests) are deterministically observed without every
	// caller adding its own rx_flush(). Guarded for the same reason: only
	// exists in a test/lint build.
	rx_flush()
#endif
	return TRUE

// ---- DM-owned: integrity ----

/datum/property_def/integrity_ratio
	id = PROP_INTEGRITY_RATIO
	name = "Integrity"
	desc = "Current integrity as a fraction of the maximum."
	unit = PROP_UNIT_RATIO
	aggregator = PROP_AGG_MIN
	min_value = 0
	max_value = 1
	low_word = "damaged"
	dm_key_kind = RULE_KEY_INTEGRITY

/datum/property_provider/integrity_ratio
	property = PROP_INTEGRITY_RATIO
	source = PROP_SOURCE_TYPE
	applies_to = /atom
	unit = PROP_UNIT_RATIO

/datum/property_provider/integrity_ratio/type_value(path /*: path */, list/variant_vars /*: list(text = json|path) */)
	var/atom/A /*: path /atom */ = path
	return (atom_rules_of_type(A).uses_integrity && initial(A.max_integrity) > 0) ? 1 : null

/datum/property_provider/integrity_ratio/instance_value(datum/D)
	var/atom/A = D
	if(!atom_rules_of(A).uses_integrity || A.max_integrity <= 0)
		return null
	return A.get_integrity() / A.max_integrity

/datum/property_provider/integrity_ratio/test_write(datum/D, value)
	var/atom/A = D
	if(!atom_rules_of(A).uses_integrity || A.max_integrity <= 0)
		return FALSE
	A.update_integrity(value * A.max_integrity)
	return TRUE

/datum/property_def/integrity_failure
	id = PROP_INTEGRITY_FAILURE
	name = "Breaking point"
	desc = "Integrity fraction at or below which the object is broken (0: never)."
	unit = PROP_UNIT_RATIO
	min_value = 0
	max_value = 1

/datum/property_provider/type_var/integrity_failure
	property = PROP_INTEGRITY_FAILURE
	applies_to = /atom
	unit = PROP_UNIT_RATIO

/datum/property_provider/type_var/integrity_failure/read_initial(path /*: path */)
	return atom_rules_of_type(path).integrity_failure

// ---- J7: TAG_CLOCKED, a dynamic tag ----

/datum/property_def/tag/clocked
	id = TAG_CLOCKED
	name = "Clocked"
	desc = "Running on a holder-provided clock (FluffStation Medical K1) right now."

/// Reads live, unlike a type/material tag: instance_value() is only ever
/// re-read when something asks (aggregate(), recompute()), never on a timer of its own. Source
/// is TYPE, same as integrity_ratio above -- no type declares this possible
/// yet (type_value() answers FALSE for all of them), and instance_value()
/// is the whole point.
/datum/property_provider/clocked
	property = TAG_CLOCKED
	source = PROP_SOURCE_TYPE
	applies_to = /atom/movable

/datum/property_provider/clocked/type_value(path /*: path */, list/variant_vars /*: list(text = json|path) */)
	return FALSE

/datum/property_provider/clocked/instance_value(datum/D)
	return D.is_lifecycle_clocked() ? TRUE : FALSE

/// Hook point for FluffStation Medical's clock framework (K1): whether `src` is
/// running on a holder-provided clock right now. False for everything until
/// that track overrides it.
/datum/proc/is_lifecycle_clocked() as num
	return FALSE

// ---- Fixed per-type values ----

/// A constant for a type that has no var or material to read it from yet.
/datum/property_provider/constant
	source = PROP_SOURCE_TYPE
	var/value as num|null

/datum/property_provider/constant/type_value(path /*: path */, list/variant_vars /*: list(text = json|path) */)
	return value

/// Paper has no `matter`; its ignition point is book paper's (about 506 K).
/// Replace with a paper material when composition lands.
/datum/property_provider/constant/paper_ignition_point
	property = PROP_IGNITION_POINT
	applies_to = /obj/item/paper
	unit = PROP_UNIT_KELVIN
	value = T0C + 233
	overrides = list(/datum/property_provider/material/ignition_point)
