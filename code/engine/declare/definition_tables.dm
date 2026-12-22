// Table-first declarations (doc/rewrite/archive/object_model_core.md, "Tables").
//
// DM cannot read a type's list vars without an instance, so entity tables live
// on small singleton datums instead of on the entity type itself:
//
//	/datum/definition_decl/recharger
//		of = /obj/machinery/recharger
//		include = list(/datum/definition_bundle/powered_machine)
//		ticks = list(/obj/machinery/recharger/proc/charge = list(every = 2 SECONDS))
//		inputs = list("charge")
//
// A decl applies to `of` and every subtype, so base-type families supply
// defaults; a more specific decl adds to them. Bundles are the same rows with
// no `of`, included by decls, other bundles, and relations. Every row is
// parsed once when the registry builds; a malformed row is a boot error.

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/definition_bundle)
/datum/definition_bundle
	parent_type = /datum/core_definition
	abstract_type = /datum/definition_bundle
	/// Bundles merged into this one (nesting allowed; cycles are boot errors).
	var/list/include //: list(path)
	/// Global clock domains: id -> list(min=, max=).
	var/list/clocks //: list(text = list(text = num))
	/// Named checks: name -> check spec (usable anywhere a spec is).
	var/list/checks //: list(text = list(text|path|/datum|num))
	/// DERIVE*() rows (derived values, names are global).
	var/list/derived //: list(list(text = json|path))
	/// /type/proc/x = channel mask: calls E.x(changes) on change.
	var/list/reacts //: list(path = num)
	/// /type/proc/x = list(every=, clock=, lane=, max_interval=, max_dt=, relevance=, order_after=): calls E.x(dt).
	var/list/ticks //: list(path = record(every = num, clock = num|null, lane = num|null, max_interval = num|null, max_dt = num|null, * = json|path))
	/// Full behaviour types attached to the entity.
	var/list/behaviours //: list(path /datum/scheduled_behaviour)
	/// Pipeline stages this entity type runs besides its pipelines' own (each stage names its
	/// pipeline; a family root listed here resolves to the entity's variant).
	var/list/stages //: list(path /datum/work_stage)
	/// UI binding rows: list(list(target = /type/proc/x, watch = mask)).
	var/list/ui //: list(list(text = path|num))

	/// Compiled by the registry: inline behaviours synthesised from this bundle's own rows.
	var/list/compiled_behaviours //: list(/datum/scheduled_behaviour)

/// A bundle bound to an entity type.
/datum/definition_decl
	parent_type = /datum/definition_bundle
	abstract_type = /datum/definition_decl
	/// Entity type (and subtypes) these rows apply to, or a list of types.
	var/of //: path|null

/// Compiled once from the declarations and never deleted in a round: a reference to one cannot pin a deleted object (relations proposal D8).
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/scheduler_type_table)
/// The compiled table for one concrete entity type: what entity_start() attaches.
/datum/scheduler_type_table
	/// Behaviour defs, sorted by id (run order).
	var/list/behaviours //: list(/datum/scheduled_behaviour)
	/// Stage types from `stages` rows (pipeline.dm).
	var/list/stages //: list(path /datum/work_stage)
	/// UI rows.
	var/list/ui //: list(list(text = path|num))
	/// Global observer mask for this type (services).
	var/service_mask = 0 as num
	/// Cross-entity derived inputs ("rel.field", fields.dm): stride 2, relation var name, field name.
	var/list/derived_relays //: list(text)
	/// The channels of those relation vars: a raise resubscribes (scheduler_field_derived_relink()).
	var/relay_mask = 0 as num
	/// Services observing this type.
	var/list/services //: list(/datum/service_definition)
	/// Parallel to services: the channels each service observes on this type (per-(service, type) mask).
	var/list/service_masks //: list(num)

// ---- Combinators (plain lists; used by checks and derived rows). ----


/// Resolves a table value against its holder: FROM_VAR("x") reads holder.x,
/// FROM_DERIVED("n") reads a derived value.
/// Anything else is returned as is.
/proc/definition_read(datum/holder, spec) /*returns: json|path|/datum*/
	if(!islist(spec))
		return spec
	var/list/L = spec
	if(length(L) != 2 || !istext(L[1]))
		return spec
	switch(L[1])
		if("var")
			if(!holder)
				return null
			return holder.get_var_by_name(L[2])
		if("derived")
			return holder && derived_derived(holder, L[2])
	return spec

/datum/scheduler_type_table/New()
	if(!behaviours)
		behaviours = list()
	if(!stages)
		stages = list()
	if(!ui)
		ui = list()
	..()
