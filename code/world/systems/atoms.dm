SYSTEM_DEF(atoms)
	name = "Atoms"
	needs = list(
		/datum/system/garbage,
		// The early assets load before the atoms (they set the tracked init state the atoms then read).
		/datum/system/early_assets,
		/datum/system/mapping,
		/datum/system/job,
		// Mapload resleeving machines register with the transcore databases (was a SStranscore dependency).
		/datum/system/transcore,
		// Planets register their floors and walls as turfs initialize (fold wave F4; was SSplanets).
		/datum/system/planets,
		// Mapload R&D servers connect to the science techweb in Initialize() (the boot order no longer happens to put it first).
		/datum/system/research,
	)

	/// A stack of list(source, desired initialized state)
	/// We read the source of init changes from the last entry, and assert that all changes will come with a reset
	var/list/initialized_state = list() //: list(list(num|text))
	var/base_initialized as num|null

	var/atom_initialized = INITIALIZATION_INSSATOMS as num

	var/list/BadInitializeCalls = list() //: list(path = num)

	///InitAtom() adds the movables it creates from a template here while the running
	///InitializeAtoms() call was given a list to populate. Saved and restored per call.
	var/list/created_atoms //: list(/atom)

	/// While a map-load batch initializes, anchored power machines queue their node here
	/// (machine -> TRUE) instead of one vg_power_bind_machine() each; the outermost
	/// InitializeAtoms() binds them in one vg_power_bind_machine_list() call after its frame's
	/// cable binds (doc/rewrite/init_and_turfs.md sec 4.6). Null outside a batch.
	var/list/deferred_machine_binds //: list(/obj/machinery)

	/// Map resolvers that need the whole load in place (map_resolve_later()): list(proc, loc, path,
	/// varedits) rows, run after the outermost InitializeAtoms() of the load created its atoms.
	var/list/deferred_resolvers //: list(list(/datum|path|text|num))
	/// InitializeAtoms() nesting depth; deferred resolvers flush when it returns to 0.
	var/initialize_depth = 0 as num
	/// TRUE while the boot map loads (initialize()): its settling drain is the first kernel tick's.
	var/booting = FALSE as num

	var/init_start_time = 0 as num

	/// The table warm-up job (table_warm_start(), after boot): TABLE_WARM_READS, TABLE_WARM_STATICS, TABLE_WARM_MEMOS, or 0 (not running).
	var/table_warm_stage = 0 as num
	/// What the stage walks: the bake's type texts (reads), the atom types (static tables) or the tables still without memos; null between.
	var/list/table_warm_items //: list(text|path|/datum/type_table)
	/// The stage's next index into table_warm_items.
	var/table_warm_index = 1 as num
	/// Per stage: ms spent and items done; and the bake records made and links registered before the job.
	var/list/table_warm_ms //: list(text = num)
	var/list/table_warm_done //: list(text = num)
	var/table_warm_made_before = 0 as num
	var/table_warm_links_before = 0 as num

	#ifdef PROFILE_MAPLOAD_INIT_ATOM
	var/list/mapload_init_times = list()
	var/list/mapload_init_counts = list()
	#endif

	atom_initialized = INITIALIZATION_INSSATOMS

/datum/system/atoms/initialize()
	STAMP(src, init_start_time, CLOCK_WORLD)

	atom_initialized = INITIALIZATION_INNEW_MAPLOAD
	booting = TRUE
	var/atoms_phase_start = REALTIMEOFDAY
	var/list/lazy_before /*: list(text = num) */ = lazy_system_init_ds?.Copy()
	InitializeAtoms()
	log_world("Atoms boot: InitializeAtoms (map atoms) took [(REALTIMEOFDAY - atoms_phase_start) / 10]s.")
	log_world("Atoms boot split (map atoms): [atoms_boot_split_text(lazy_before)]")
	boot_phase_report("map atoms")
	ctor_plan_census_report("map atoms")
	ctor_plan_census_scanned_report("map atoms")
	rx_enrol_census_report("map atoms")
	log_world("Atoms boot: hook capabilities: [length(GLOB.hook_caps_interned)] built, [GLOB.hook_caps_reused] reused from the pool (each reuse skipped a datum_signature() walk).")
	booting = FALSE
	atom_initialized = INITIALIZATION_INNEW_REGULAR

	// Services that set up on the initialized map declare needs = list(/datum/system/atoms) (pai, xenoarch,
	// events, night shift, antagonists, radio, crew transfer); the boot DAG boots them next.
	atoms_phase_start = REALTIMEOFDAY
	validate_property_registry()
	log_world("Atoms boot: validate_property_registry took [(REALTIMEOFDAY - atoms_phase_start) / 10]s.")
	// An ownership table is built from the first instance of its type (a declaration conflict is reported then; the unit tests build every
	// one): what the map load built so far. The other per-type tables are warmed after boot (table_warm_start()).
	static_entries_report("atoms")


/// One slice of the table warm-up job: a few dozen table reads or static tables, or a few tables' memos (about a millisecond each).
/datum/system/atoms/proc/table_warm_step(datum/act/timer/A) as num
	if(!table_warm_stage)
		return JOB_DONE
	rustg_time_reset("table_warm")
	var/stage_name
	var/from = table_warm_index
	switch(table_warm_stage)
		if(TABLE_WARM_READS)
			stage_name = "reads"
			table_warm_index = declare_tables_read_some(table_warm_items, from, 32)
		if(TABLE_WARM_STATICS)
			stage_name = "statics"
			var/last = min(from + 63, length(table_warm_items))
			for(var/i in from to last)
				static_table_of(table_warm_items[i])
			table_warm_index = last + 1
		if(TABLE_WARM_MEMOS)
			stage_name = "memos"
			var/last = min(from + 3, length(table_warm_items))
			for(var/i in from to last)
				declare_table_memos_make(table_warm_items[i])
			table_warm_index = last + 1
	table_warm_done[stage_name] += table_warm_index - from
	table_warm_ms[stage_name] += rustg_time_milliseconds("table_warm")
	if(table_warm_index <= length(table_warm_items))
		return JOB_MORE
	table_warm_index = 1
	switch(table_warm_stage)
		if(TABLE_WARM_READS)
			table_warm_stage = TABLE_WARM_STATICS
			table_warm_items = typesof(/atom)
		if(TABLE_WARM_STATICS)
			table_warm_stage = TABLE_WARM_MEMOS
			table_warm_items = declare_table_memos_pending()
		if(TABLE_WARM_MEMOS)
			table_warm_stage = 0
			table_warm_items = null
			return JOB_DONE
	return JOB_MORE

/// The table warm-up job is done: its counts and times.
/datum/system/atoms/proc/table_warm_finished(datum/act/timer/A) as null
	var/list/B /*: list(text = num) */ = declare_tables()
	var/list/all_made = B?["made"]
	log_world("Atoms: table warm-up done: [table_warm_done["reads"]] baked types in [table_warm_ms["reads"]] ms ([declare_bake_made_count(B) - table_warm_made_before] more of [length(all_made)] records made, [length(link_decls_cache()) - table_warm_links_before] more links registered); the static tables of [table_warm_done["statics"]] atom types in [table_warm_ms["statics"]] ms; the memos of [table_warm_done["memos"]] tables in [table_warm_ms["memos"]] ms")

/// Runs the rest of the table warm-up job now (tests that need every table warmed; the job's next step then finds nothing left).
/datum/system/atoms/proc/table_warm_drain() as null
	if(!table_warm_stage && !table_warm_ms)
		table_warm_start()
	while(table_warm_stage)
		table_warm_step(null)


/datum/system/atoms/proc/InitializeAtoms(list/atoms /*: list(/atom) */, list/atoms_to_return /*: list(/atom) */) as null
	// -params bench_construction_census=1: the hook-firing census of construction writes, with construction publishing as before (refresh.dm).
	if(!GLOB.published_write_census && text2num(world.params?["bench_published_census"]))
		GLOB.published_write_census = TRUE
	if(!GLOB.stat_template_census && text2num(world.params?["bench_stat_template_census"]))
		GLOB.stat_template_census = TRUE // the stat template census (recompute.dm)
	if(!GLOB.construction_census && text2num(world.params?["bench_construction_census"]))
		GLOB.construction_census = TRUE
		GLOB.silent_construction = FALSE
	var/list/run = initialize_atoms_begin(atoms_to_return)
	if(!run)
		return
	// This may look a bit odd, but if the actual atom creation runtimes for some reason, we absolutely need to set initialized BACK
	CreateAtoms(run[ATOM_RUN_BATCH], atoms)
	initialize_atoms_finish(run, atoms_to_return)

/// TRUE while the boot map load's own frame runs (not a nested load inside it): the boot split (code/engine/kernel/boot_phase.dm) times its steps.
/datum/system/atoms/proc/boot_split_on() as num
	return booting && initialize_depth == 1

/// Opens the frame for one InitializeAtoms() run and returns its context list (ATOM_RUN_*), or null when
/// atoms are not being initialized yet. The sync InitializeAtoms() and the chunked atom_init_job (below) share
/// this, so a chunked run does exactly what the sync one does.
/datum/system/atoms/proc/initialize_atoms_begin(list/atoms_to_return /*: list(/atom) */) as /list /*returns: list(/datum/materialize_batch|list(/atom)|num|text)*/
	if(atom_initialized == INITIALIZATION_INSSATOMS)
		return null

	// Generate a unique mapload source for this run of InitializeAtoms
	var/static/uid = 0
	uid = (uid + 1) % (SHORT_REAL_LIMIT - 1)
	var/source = "subsystem init [uid]"
	set_tracked_initalized(INITIALIZATION_INNEW_MAPLOAD, source)

	// One frame per call (atoms_batch.dm): it owns the deferred work unless it joined a
	// running frame, and yields only between chunks.
	var/datum/materialize_batch/batch = batch_open(source)
	initialize_depth++
	var/list/outer_created /*: list(/atom) */ = created_atoms
	created_atoms = atoms_to_return ? list() : null
	batch.created_atoms = created_atoms
	var/machine_owner = isnull(deferred_machine_binds)
	if(machine_owner)
		deferred_machine_binds = list()
	var/decl_bind_owner = isnull(deferred_decl_binds)
	if(decl_bind_owner)
		deferred_decl_binds = list()
	// Heat bodies created by the batch take pre-reserved handles and configure in one call (heat_bind_batch.dm).
	heat_bind_begin()
	var/list/run /*: list(/datum/materialize_batch|list(/atom)|num|text) */ = new /list(ATOM_RUN_FIELDS)
	run[ATOM_RUN_SOURCE] = source
	run[ATOM_RUN_BATCH] = batch
	run[ATOM_RUN_OUTER_CREATED] = outer_created
	run[ATOM_RUN_MACHINE_OWNER] = machine_owner
	run[ATOM_RUN_DECL_OWNER] = decl_bind_owner
	return run

/// Closes the frame `initialize_atoms_begin()` opened: deferred resolvers, the frame's deferred work, binds,
/// late loaders and the queued deletions.
/datum/system/atoms/proc/initialize_atoms_finish(list/run /*: list(/datum/materialize_batch|list(/atom)|num|text) */, list/atoms_to_return /*: list(/atom) */) as null
	var/source = run[ATOM_RUN_SOURCE]
	var/datum/materialize_batch/batch = run[ATOM_RUN_BATCH]
	var/list/outer_created = run[ATOM_RUN_OUTER_CREATED]
	var/machine_owner = run[ATOM_RUN_MACHINE_OWNER]
	var/decl_bind_owner = run[ATOM_RUN_DECL_OWNER]
	var/split = boot_split_on()
	var/split_at = split ? rustg_time_microseconds(ATOMS_SPLIT_CLOCK) : 0
	// Deferred map resolvers run once the outermost load's atoms exist, still inside its frame
	// (what they create initializes as mapload and joins the batch).
	if(initialize_depth == 1 && (deferred_resolvers || length(GLOB.map_resolve_scratch)))
		map_resolve_flush_deferred()
	if(split)
		split_at = atoms_boot_split_add("deferred map resolvers", split_at)
	clear_tracked_initalize(source)
	var/list/created /*: list(/atom) */ = batch.created_atoms
	created_atoms = outer_created
	batch_close(batch)
	if(split)
		split_at = rustg_time_microseconds(ATOMS_SPLIT_CLOCK) // batch_close() timed its own steps
	// The frame flushed walls and cables; machines bind after the cables so they join the knots.
	if(machine_owner)
		flush_machine_binds()
	if(split)
		split_at = atoms_boot_split_add("machine power binds", split_at)
	// Decl binds run inside the heat bind scope, so bodies they create batch too.
	if(decl_bind_owner)
		flush_decl_binds()
	heat_bind_end()
	if(split)
		split_at = atoms_boot_split_add("decl and heat binds", split_at)

	after_init_flush(batch) // the frame's map-loaded instances run their after_init() entries, after its last atom
	if(split)
		split_at = atoms_boot_split_add("after_init entries", split_at)

	if(created)
		atoms_to_return += created

	initialize_depth--
	// The load is complete: one settling drain runs the hooks and marked stats its atoms' init owes (doc section 7, "Initial evaluation is
	// silent"). At boot the first kernel tick's drain is that drain: the systems that boot after the atoms must exist before a hook runs.
	if(!initialize_depth && !booting)
		stat_drain_point()

	testing("[length(queued_deletions)] atoms were queued for deletion.")
	for (var/atom/queued as anything in queued_deletions?.Copy())
		spent(queued)
	rel_clear(src, nameof(queued_deletions))
	if(split)
		atoms_boot_split_add("queued deletions", split_at)

	#ifdef PROFILE_MAPLOAD_INIT_ATOM
	rustg_file_write(json_encode(mapload_init_times), "[GLOB.log_directory]/init_times.json")
	rustg_file_write(json_encode(mapload_init_counts), "[GLOB.log_directory]/init_counts.json")
	#endif

/// Binds every power machine node the batch queued in one Rust call (after the cables, so the
/// machines join the batch's knots).
/datum/system/atoms/proc/flush_machine_binds() as null
	var/list/queued /*: list(/obj/machinery) */ = deferred_machine_binds
	deferred_machine_binds = null
	if(length(queued))
		power_bind_machines(queued)

/// Initializes the frame's atoms (or every uninitialized atom in the world) chunk by chunk.
/// Exists solely so a runtime in the creation logic doesn't cause initialized to totally break.
/datum/system/atoms/proc/CreateAtoms(datum/materialize_batch/batch, list/atoms /*: list(/atom) */) as null
	var/list/mapload_arg /*: list(num) */ = list(TRUE)
	var/last_type
	var/last_bits = 0
	#ifdef TESTING
	var/count = 0
	#endif

	if(atoms)
		var/total = length(atoms)
		var/index = 1
		while(index <= total)
			var/chunk_end = min(total, index + MATERIALIZE_CHUNK_SIZE - 1)
			for(var/I in index to chunk_end)
				var/atom/A = atoms[I]
				if(!(A.flags & ATOM_INITIALIZED))
					PROFILE_INIT_ATOM_BEGIN()
					// The type's plan, read again only where the type changes (a load meets its types in runs): an inert type's atom takes the lean
					// InitAtomInert(), every other InitAtom().
					if(A.type != last_type)
						last_type = A.type
						last_bits = ctor_plan_of(A)
					if((last_bits & CTOR_INERT) && !A.color && !QDELING(A))
						InitAtomInert(A, last_bits, mapload_arg, TRUE)
						ctor_inert_inits++
					else
						InitAtom(A, TRUE, mapload_arg)
					PROFILE_INIT_ATOM_END(A)
					#ifdef TESTING
					count++
					#endif
			batch.chunks++
			index = chunk_end + 1
			if(index <= total)
				batch_yield_point(batch)
	else
		var/in_chunk = 0
		// The boot split: the scan's time by kind of atom, a clock read only where the kind changes (the scan meets them in long runs).
		var/split = boot_split_on()
		var/split_kind
		var/split_run = 0
		var/split_at = split ? rustg_time_microseconds(ATOMS_SPLIT_CLOCK) : 0
		// The census of what the scan initializes, by type (ctor_plan_census_scanned_report()): counted by run of one type, written where the type changes.
		var/census_type
		var/census_run = 0
		for(var/atom/A as anything in world)
			if(!(A.flags & ATOM_INITIALIZED))
				if(A.type != census_type)
					if(census_run)
						ctor_plan_census_scanned(census_type, census_run)
					census_type = A.type
					census_run = 0
				census_run++
				if(split)
					var/kind = isturf(A) ? "turfs" : isobj(A) ? "objs" : ismob(A) ? "mobs" : isarea(A) ? "areas" : "other atoms"
					if(kind != split_kind)
						if(split_kind)
							split_at = atoms_boot_split_add(split_kind, split_at)
							GLOB.atoms_boot_split_counts[split_kind] += split_run
						split_kind = kind
						split_run = 0
					split_run++
				PROFILE_INIT_ATOM_BEGIN()
				// One atom's throw is reported with its type and the scan goes on: an abort here left every later atom uninitialized.
				try
					if(A.type != last_type)
						last_type = A.type
						last_bits = ctor_plan_of(A)
					if((last_bits & CTOR_INERT) && !A.color && !QDELING(A))
						InitAtomInert(A, last_bits, mapload_arg, FALSE)
						ctor_inert_inits++
					else
						InitAtom(A, FALSE, mapload_arg)
				catch(var/exception/scan_e)
					A.flags |= ATOM_INITIALIZED
					LAZYADD(GLOB.boot_system_failures, "world scan: [A.type] at [A.x],[A.y],[A.z]: [scan_e.name]")
					report_caught_exception(scan_e, "world scan init of [A.type] at [A.x],[A.y],[A.z]")
				PROFILE_INIT_ATOM_END(A)
				#ifdef TESTING
				count++
				#endif
				if(++in_chunk >= MATERIALIZE_CHUNK_SIZE)
					in_chunk = 0
					batch.chunks++
					batch_yield_point(batch)
		if(in_chunk)
			batch.chunks++
		if(census_run)
			ctor_plan_census_scanned(census_type, census_run)
		if(split_kind)
			atoms_boot_split_add(split_kind, split_at)
			GLOB.atoms_boot_split_counts[split_kind] += split_run

	#ifdef TESTING
	testing("Initialized [count] atoms in [batch.chunks] chunks, [batch.yields] yields")
	#endif
	init_plan_trace("atom init batch") // logs only when this batch compiled new plans

/datum/system/atoms/proc/map_loader_begin(source as text) as null
	set_tracked_initalized(INITIALIZATION_INSSATOMS, source)

/datum/system/atoms/proc/map_loader_stop(source as text) as null
	clear_tracked_initalize(source)

/// Returns the source currently modifying SSatom's init behavior
/datum/system/atoms/proc/get_initialized_source() as num|text
	var/state_length = length(initialized_state)
	if(!state_length)
		return null
	return initialized_state[state_length][1]

/// Use this to set initialized to prevent error states where the old initialized is overridden, and we end up losing all context
/// Accepts a state and a source, the most recent state is used, sources exist to prevent overriding old values accidentally
/datum/system/atoms/proc/set_tracked_initalized(state as num, source as text) as null
	if(!length(initialized_state))
		base_initialized = atom_initialized
	initialized_state += list(list(source, state))
	atom_initialized = state

/datum/system/atoms/proc/clear_tracked_initalize(source as text) as null
	if(!length(initialized_state))
		return
	for(var/i in length(initialized_state) to 1 step -1)
		if(initialized_state[i][1] == source)
			initialized_state.Cut(i, i+1)
			break

	if(!length(initialized_state))
		atom_initialized = base_initialized
		base_initialized = INITIALIZATION_INNEW_REGULAR
		return
	atom_initialized = num_or_null(initialized_state[length(initialized_state)][2])

/datum/system/atoms/proc/InitLog() as text
	. = ""
	for(var/path in BadInitializeCalls)
		. += "Path : [path] \n"
		var/fails = BadInitializeCalls[path]
		if(fails & BAD_INIT_DIDNT_INIT)
			. += "- Didn't call atom/Initialize(mapload)\n"
		if(fails & BAD_INIT_NO_HINT)
			. += "- Didn't return an Initialize hint\n"
		if(fails & BAD_INIT_QDEL_BEFORE)
			. += "- Qdel'd before Initialize proc ran\n"
		if(fails & BAD_INIT_SLEPT)
			. += "- Slept during Initialize()\n"

/// Prepares an atom to be deleted once the atoms SS is initialized.
/datum/system/atoms/proc/prepare_deletion(atom/target) as null
	if (atom_initialized == INITIALIZATION_INNEW_REGULAR)
		// Atoms SS has already completed, just kill it now.
		spent(target)
	else
		rel_add(src, nameof(queued_deletions), target)

/datum/system/atoms/on_shutdown()
	var/initlog = InitLog()
	if(initlog)
		text2file(initlog, "[GLOB.log_directory]-initialize.log")

CAPABILITIES(/datum/system/atoms)
	ref_many(nameof(queued_deletions))

/// Atoms to delete once init finishes: a relation list view (a member deleted early leaves it).
/datum/system/atoms/var/list/atom/queued_deletions

// ---- after_init() (code/engine/actions/after_init.dm): armed when an instance's init is complete ----

/datum/system/atoms
	/// Instances whose init has run their engine init but not yet finished Initialize(): instance -> TRUE. InitAtom() takes each out when its
	/// Initialize() returns and arms its after_init() entries (now, or at the close of the map-load frame).
	var/list/after_init_pending //: list(/atom = num)
	/// Map-loaded instances with after_init() entries, made outside any frame: the next frame to close arms them.
	var/list/after_init_loose //: list(/atom)

/// after_init_note(): `A` has after_init() entries and its Initialize() is running.
/datum/system/atoms/proc/after_init_wait(atom/A) as null
	if(!after_init_pending)
		after_init_pending = list()
	after_init_pending[A] = TRUE

/// InitAtom(): `A`'s Initialize() returned. A map-loaded instance waits for its frame to close; any other is armed now.
/datum/system/atoms/proc/after_init_initialized(atom/A, mapload as num) as null
	if(after_init_pending)
		after_init_pending -= A
	if(!length(after_init_pending))
		after_init_pending = null
	if(QDELETED(A))
		return
	if(mapload)
		init_open_begin(A) // not drawn from a viewer's hold until its after_init() entries have run (after_init_flush())
		var/datum/materialize_batch/batch = active_batch
		if(batch)
			LAZYADD(batch.after_inits, A)
		else
			LAZYADD(after_init_loose, A)
		return
	after_init_arm(A, FALSE)

/// A frame closed (initialize_atoms_finish(), after its deferred work and binds): every map-loaded instance it holds is armed.
/datum/system/atoms/proc/after_init_flush(datum/materialize_batch/batch) as null
	var/list/armed = batch.after_inits
	batch.after_inits = null
	if(length(after_init_loose))
		armed = (armed || list()) + after_init_loose
		after_init_loose = null
	for(var/atom/A as anything in armed)
		if(QDELETED(A))
			init_open_end(A)
			continue
		#ifdef BENCHMARK_DEEP_PROFILE
		var/bench_depth = benchmark_init_frame_begin()
		#endif
		after_init_arm(A, TRUE)
		init_open_end(A)
		#ifdef BENCHMARK_DEEP_PROFILE
		benchmark_late_frame_end(bench_depth, A.type)
		#endif

/// TRUE while a map load is in progress: a load frame is open (InitializeAtoms(), or a chunked load suspended between its steps). The engine's
/// drains wait for the load to complete (stat_drain_point()).
/datum/system/atoms/proc/map_loading() as num
	return initialize_depth > 0
