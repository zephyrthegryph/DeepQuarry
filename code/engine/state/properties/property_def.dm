// Property definitions (doc/rewrite/rules.md §1).
//
// A property is declared once as a /datum/property_def subtype: its id, kind
// (measure or tag), SI unit and aggregator. Its values come from providers
// (providers.dm). The registry (registry.dm) builds every definition and
// provider once, validates them, and answers reads.
//
// Families are declared in code/datums/properties/families/.

/datum/property_def
	/// PROP_* or TAG_* id. A subtype without an id is abstract.
	var/id as text|null
	var/name as text|null
	var/desc as text|null
	/// PROP_KIND_MEASURE or PROP_KIND_TAG.
	var/kind = PROP_KIND_MEASURE as num
	/// PROP_UNIT_*. Tags have none.
	var/unit as text|null
	/// PROP_AGG_*: how values combine across contributors and contents.
	var/aggregator = PROP_AGG_NONE as num
	var/min_value = -INFINITY as num
	var/max_value = INFINITY as num
	/// Predicate reasons (predicates.dm): "too [high_word]" when a value is
	/// too large, "too [low_word]" when too small. Null: "<name> too high".
	var/high_word as text|null
	var/low_word as text|null
	/// Tags: how reasons describe it ("must be [adjective]"). Null: lowercase name.
	var/adjective as text|null
	/// Test fixtures set this so the global registry skips them.
	var/test_only = FALSE as num
	/// DM-owned properties: the reactor key kind published when the value
	/// changes (reactor.md §4), so rules re-evaluate on it (rules.md §4).
	var/dm_key_kind as num|null

/// Tags: capability flags, TRUE or FALSE, combined with OR.
/datum/property_def/tag
	kind = PROP_KIND_TAG
	aggregator = PROP_AGG_OR
	min_value = 0
	max_value = 1

/// Format a numeric property in its declared unit, preserving refusal text.
/proc/format_measure(value, unit as text) as text
	if(isnull(value))
		return "unknown"
	var/text = "[round(value, 0.01)]"
	switch(unit)
		if(PROP_UNIT_SIZE_CLASS)
			return "size [text]"
		if(PROP_UNIT_RATIO, null)
			return text
	return "[text] [unit]"
