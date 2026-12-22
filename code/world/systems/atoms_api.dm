// The atoms system's API (code/controllers/subsystems/atoms.dm declares the system).
//
//   SSatoms.suppress_materialize() / resume_materialize()    new_unmaterialized() nests these around a creation
//   SSatoms.set_atom_initialized(state)                       INITIALIZATION_* state new atoms read in New()
//   SSatoms.defer_resolver(row) / take_deferred_resolvers()   map resolvers that wait for the load's atoms
//   atoms_*()                                                 reads (code/contracts/accessors/accessors.dm)

/datum/system/atoms/proc/suppress_materialize() as null
	materialize_suppressed++

/datum/system/atoms/proc/resume_materialize() as null
	materialize_suppressed--

/// Sets the state atoms are created in; returns the previous one.
/datum/system/atoms/proc/set_atom_initialized(state as num) as num
	. = atom_initialized
	atom_initialized = state

/// Queues one map-resolver row (proc path, location token, path, varedits).
/datum/system/atoms/proc/defer_resolver(list/row) as null
	LAZYADD(deferred_resolvers, list(row))

/// Hands over the queued map-resolver rows and clears the queue.
/datum/system/atoms/proc/take_deferred_resolvers() as /list /*returns: list(list(/datum|path|text|num))*/
	. = deferred_resolvers
	deferred_resolvers = null

/// Whether any deferred resolver rows are waiting.
/datum/system/atoms/proc/has_deferred_resolvers() as num
	return length(deferred_resolvers) > 0

/// Sets the system's initialization state (INITIALIZATION_*; INITIALIZE_IMMEDIATE types borrow INNEW_MAPLOAD while they initialize).
/datum/system/atoms/proc/change_initialized(state as num) as null
	initialized = state

/// The system's initialization state (INITIALIZATION_*; TRUE/FALSE-like until it has run).
/datum/system/atoms/proc/is_initialized() as num
	return initialized

/// Starts the table warm-up job once the boot is done (Kernel host, after "Initializations complete"): every baked type's table and block
/// table, then every atom type's static table, then the memos of every read table (baked_tables.dm), in slices at 10% of a tick, so a
/// first init after it (a generated station's, made on demand long after boot) reads them and builds none
/// (doc/rewrite/proposals/generated_station_regions.md). It adds nothing to the boot. A first init before it ends builds what it needs
/// lazily, as before: the same objects, which the job then finds made. Nothing in the bake world, which builds its own tables.
/datum/system/atoms/proc/table_warm_start() as null
	if(table_warm_stage || declare_tables_baking())
		return
	var/list/B /*: list(text = num) */ = declare_tables()
	if(!B)
		return
	table_warm_stage = TABLE_WARM_READS
	var/list/types = B["types"]
	table_warm_items = types
	table_warm_index = 1
	table_warm_ms = list("reads" = 0, "statics" = 0, "memos" = 0)
	table_warm_done = list("reads" = 0, "statics" = 0, "memos" = 0)
	table_warm_made_before = declare_bake_made_count(B)
	table_warm_links_before = length(link_decls_cache())
	job(src, PROC_REF(table_warm_step), budget = 10, then = PROC_REF(table_warm_finished))
