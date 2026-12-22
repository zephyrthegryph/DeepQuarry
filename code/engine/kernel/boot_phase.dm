/// TRUE while the boot phase timers run (`-params boot_phase_timers=1`, code/defines/engine/boot_phase.dm).
GLOBAL_VAR_INIT(boot_phase_on, text2num(world.params?["boot_phase_timers"] || world.params?["bench_boot_phase_timers"] || "0")) /* bench_ : `build.sh bench --arg=boot_phase_timers=1` */ //: num|null
/// TRUE: the engine's per-call diagnostic counters count (each shared cache's misses, builds and evictions; rel_set()'s specialized-path
/// hits). Off in a release boot, so a hot path makes no shared counter write (per-object work stays inside its own region,
/// doc/rewrite/proposals/generated_station_regions.md). It starts on in a test build (its tests read the counters) and a -DSHARED_CACHE_STATS
/// build, else only with the boot phase timers (the boot's debug tracing reads them). The build flags are tested here, not in a defines
/// file: UNIT_TESTS is defined by _compile_options.dm, after the defines. A real global, not GLOB: the shared caches count while the
/// globals are still being made. A debugger may set it at run time; the counts then start from there.
GLOBAL_REAL_VAR(engine_counting) = engine_counting_default() //: num|null

/// engine_counting's starting value.
/proc/engine_counting_default() as num
#if defined(SHARED_CACHE_STATS) || defined(SPACEMAN_DMM)
	return TRUE
#elif defined(UNIT_TESTS) && !defined(BENCHMARK)
	return TRUE
#else
	return text2num(world.params?["boot_phase_timers"] || world.params?["bench_boot_phase_timers"] || "0") ? TRUE : FALSE
#endif
#if defined(BENCHMARK)
/// TRUE (`build.sh bench --arg=cow_lists_eager=1`) makes every copy_on_write starting list bind a private copy at init instead of the shared table: the old per-instance
/// allocation, in the same build, so a boot with and without the sharing can be timed side by side (code/engine/lifeforms/per_type.dm). Bench builds only; production has no such path.
GLOBAL_VAR_INIT(cow_lists_eager, text2num(world.params?["bench_cow_lists_eager"] || "0"))
#endif
/// phase -> microseconds, and phase -> calls.
GLOBAL_LIST_EMPTY(boot_phase_us) //: list(text = num)
GLOBAL_LIST_EMPTY(boot_phase_calls) //: list(text = num)

/// phase -> type -> microseconds: the same rows split by the type of the atom that ran the phase.
GLOBAL_LIST_EMPTY(boot_phase_type_us) //: list(text = list(path = num))
/// phase -> microseconds spent by the first instance of each type that ran it: the once-per-type warm-up (a table built on first use), not per-instance work.
GLOBAL_LIST_EMPTY(boot_phase_first_us) //: list(text = num)

/// " (space)", " (turf)", " (mob)" or " (obj)": the row suffix BOOT_KIND() gives an atom (a turf says whether it is space through is_space()).
/proc/boot_kind(atom/A) as text
	if(isturf(A))
		var/turf/T = A
		return T.is_space() ? " (space)" : " (turf)"
	return ismob(A) ? " (mob)" : " (obj)"

/// Adds one timed phase of `A` (an atom, or null).
/proc/boot_phase_add(phase as text, us as num, datum/A) as null
	GLOB.boot_phase_us[phase] += us
	GLOB.boot_phase_calls[phase]++
	if(A)
		var/list/by_type = GLOB.boot_phase_type_us[phase]
		if(!by_type)
			by_type = list()
			GLOB.boot_phase_type_us[phase] = by_type
		if(isnull(by_type[A.type]))
			GLOB.boot_phase_first_us[phase] += us
		by_type[A.type] += us

/// phase -> calls, for what is counted and not timed (the report's "counted" rows).
GLOBAL_LIST_EMPTY(boot_phase_counts) //: list(text = num)

/// Prints every phase, longest first, and the write counters the map load ran up, to the world log. Does nothing while the timers are off.
/proc/boot_phase_report(label as text) as null
	// `-params boot_profile_dump=1` with AUTO_PROFILE in the config: the BYOND proc profile of the boot so far is written to <log dir>/profiler/ here, without the timers.
	boot_phase_cache_report(label)
	if(text2num(world.params?["boot_profile_dump"] || "0") && CONFIG_GET(flag/auto_profile))
		SSprofiler.DumpFile(allow_yield = FALSE)
		log_world("Atoms boot phase ([label]): proc profile dumped to [GLOB.log_directory]/profiler")
	if(!GLOB.boot_phase_on)
		return
	var/list/totals = GLOB.boot_phase_us.Copy()
	totals = sortTim(totals, GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	for(var/phase in totals)
		if(totals[phase] < 50000) // under 0.05 s: the rows are many (a relation row per type and var) and these are timer noise
			break
		var/calls = GLOB.boot_phase_calls[phase]
		var/phase_line = "Atoms boot phase ([label]): [phase] [round(totals[phase] / 1000000, 0.01)]s over [calls] calls ([round(totals[phase] / max(calls, 1), 0.1)] us each, [round(GLOB.boot_phase_first_us[phase] / 1000000, 0.01)]s of it the first call of each type)"
		log_world(phase_line)
		text2file("[phase_line]\n", "[GLOB.log_directory]/boot_phase.log") // the bench harness keeps no world log: the timed rows are kept here with the counted row below
	// The types that spend the most in each of the forty longest phases.
	var/shown = 0
	for(var/phase in totals)
		if(++shown > 40)
			break
		var/list/by_type = GLOB.boot_phase_type_us[phase]
		if(!length(by_type))
			continue
		by_type = sortTim(by_type.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
		var/line = ""
		for(var/i in 1 to min(8, length(by_type)))
			line += " [by_type[i]]=[round(by_type[by_type[i]] / 1000000, 0.01)]s"
		log_world("Atoms boot phase ([label]): top types of [phase]:[line]")
	var/list/counted = sortTim(GLOB.boot_phase_counts.Copy(), GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
	var/count_line = ""
	for(var/i in 1 to min(80, length(counted)))
		count_line += " [counted[i]]=[counted[counted[i]]]"
	log_world("Atoms boot phase ([label]): counted:[count_line]")
	text2file("Atoms boot phase ([label]): counted:[count_line]\n", "[GLOB.log_directory]/boot_phase.log") // the bench harness keeps no world log; this file is what a counted run reads
	log_world("Atoms boot phase ([label]): counters: state_changed pre-init skips [GLOB.state_changed_preinit_skipped], own_field_changed memo spared [GLOB.own_field_memo_spared], reader probes [GLOB.plan_reader_probes]")

/// The shared caches that missed most so far (name, misses, builds, entries), longest first: a cache whose misses far exceed its entries has keys that never hit.
/proc/boot_phase_cache_report(label as text) as null
	var/line = " not counted (engine_counting is off; -params boot_phase_timers=1 counts them)"
	if(engine_counting)
		var/list/misses = list()
		for(var/datum/shared_cache/C as anything in shared_cache_registry)
			if(C.misses)
				misses[C.name] = C.misses
		misses = sortTim(misses, GLOBAL_PROC_REF(cmp_numeric_desc), associative = TRUE)
		line = ""
		for(var/i in 1 to min(15, length(misses)))
			var/datum/shared_cache/C = global_var_by_name("_sc_[misses[i]]")
			line += " [misses[i]]=[C.misses]m/[C.builds]b/[C.entry_count()]e"
	log_world("Atoms boot phase ([label]): shared cache misses/builds/entries:[line]")
	log_world("Atoms boot phase ([label]): op plans built [GLOB.op_plans_built], shared from a parent table's index [GLOB.op_plans_inherited]")

// ---- The boot split (always on): where the boot map load's InitializeAtoms() time goes, in run order ----
// One line, `Atoms boot split (map atoms): ...`, logged by the atoms system after the boot map load. The rows are exclusive and add up to the run:
// the atom inits by kind of the outermost atom (its nested inits count to it; the map scan meets the kinds in long runs, so a clock read is taken
// only where the kind changes), then each step of closing the load frame. A lazily initialized system that first booted inside the run (chemistry
// from the first holder that reads it) is named with its own seconds, which are part of the row that triggered it.

/// Boot map load only: step -> microseconds, in run order (the atoms system fills it while `booting`).
GLOBAL_LIST_EMPTY(atoms_boot_split) //: list(text = num)
/// Boot map load only: kind of the outermost atom -> atoms initialized by the map scan.
GLOBAL_LIST_EMPTY(atoms_boot_split_counts) //: list(text = num)
/// System name -> deciseconds of its lazy initialize() (datum/system/proc/ready()). A real global: a lazy system may be first used while the globals are made.
GLOBAL_REAL_VAR(list/lazy_system_init_ds) //: list(text = num)

/// Adds the microseconds since `since` (an ATOMS_SPLIT_CLOCK reading) to the boot split row `step` and returns the clock now, the next step's start.
/proc/atoms_boot_split_add(step as text, since as num) as num
	var/now = rustg_time_microseconds(ATOMS_SPLIT_CLOCK)
	GLOB.atoms_boot_split[step] += now - since
	return now

/// The boot split as one line: each row's seconds (with the atom count of a kind row), the total, then the lazy system inits that ran inside the run.
/proc/atoms_boot_split_text(list/lazy_before /*: list(text = num) */) as text
	var/list/parts /*: list(text) */ = list()
	var/total = 0
	for(var/step in GLOB.atoms_boot_split)
		var/us = GLOB.atoms_boot_split[step]
		total += us
		var/count = GLOB.atoms_boot_split_counts[step]
		parts += "[step] [round(us / 1000000, 0.01)]s[count ? " ([count] atoms)" : ""]"
	var/list/lazy /*: list(text) */ = list()
	for(var/name in lazy_system_init_ds)
		var/ds = lazy_system_init_ds[name] - (lazy_before?[name] || 0)
		if(ds > 0)
			lazy += "[name] [ds / 10]s"
	return "[jointext(parts, ", ")]; total [round(total / 1000000, 0.01)]s[length(lazy) ? "; lazy system inits inside it: [jointext(lazy, ", ")]" : ""]"
