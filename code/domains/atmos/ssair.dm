SYSTEM_DEF(air)
	name = "Atmospherics"
	phase = KERNEL_PHASE_N
	latency_class = LATENCY_L0
	init_stage = INITSTAGE_MAIN
	needs = list(
		/datum/system/mapping,
		/datum/system/atoms,
		// The machine world service initializes at the top of initialize() (it was
		// SSmachines, which depended on points_of_interest; POIs now load at the end of SSholomaps).
		/datum/system/holomaps,
	)
	wait = 0.5 SECONDS
	periodic_runlevels = RUNLEVEL_GAME | RUNLEVEL_POSTGAME

	var/phase_cost = 0 as num
	/// Set once the turfs are registered in the Rust arena (setup_allturfs()): gas watches armed before wait for it (defer_gas_watch()).
	var/turfs_registered = FALSE as num
	/// Rows list(the watch's handle, the mixture's entity handle, channel bits) of the gas world watches armed before the turfs registered.
	var/list/early_gas_watches = list()
	/// The last run stopped for budget in the middle of `currentpart`: the next run resumes it.
	var/resuming = FALSE as num

	// cost_atoms / atom_process / process_atoms removed alongside
	// /atom/proc/process_exposure. /tg/'s atom-exposure pipeline (paper
	// burning, etc.) isn't wired on this fork — atoms use FLUFF's fire_act
	// dispatch instead. Strip the SSAIR_PROCESS_ATOMS step + atom_process
	// list (nothing was ever registered) so the dispatcher's hot loop only
	// touches code that does work.
	/// Main-thread cost of the native gas frame (step plus event delivery), in milliseconds, MC average; read from the native system's frame timer.
	var/cost_turfs = 0 as num
	var/cost_highpressure = 0 as num
	var/cost_superconductivity = 0 as num
	var/cost_pipenets = 0 as num
	/// Pipenet-stage breakdown (ms, MC average): topology commit (the device step is a frame period; cost_pipe_devices stays 0).
	var/cost_pipe_commit = 0 as num
	var/cost_pipe_devices = 0 as num
	var/cost_rebuilds = 0 as num
	// Informational counters read by the stat panel, the profiler and benches.
	var/low_pressure_turfs = 0 as num
	var/high_pressure_turfs = 0 as num
	var/num_group_turfs_processed = 0 as num
	var/num_equalize_processed = 0 as num

	/// Turf gas runs on the Rust gas field (verdigris/domains/gas, M1b): each
	/// fire pins the newest frame, starts the next, and pushes its events
	/// (reactions, visuals, spacewind) as typed events -- the native system
	/// (code/datums/native/system.dm) dispatches them to SSvg's on_gas_cell_*() overrides, same as every
	/// other domain's events (rust_architecture.md §4.8).
	/// Gas frames started so far (vg_gas_stats()[1]).
	var/gas_frames = 0 as num
	/// Events dispatched by the last fire.
	var/gas_events_last = 0 as num
	/// Reaction, visual and spacewind events dispatched by the last fire.
	var/gas_reactions_last = 0 as num
	var/gas_visuals_last = 0 as num
	var/gas_pressure_last = 0 as num

	// hotspots stays as a registry (counts, admin panel); they burn as kernel work items (LINDA_fire.dm). networks stays
	// (pipe network wrappers). The rebuild/expansion queues below are unchanged.
	var/list/datum/pipe_network/networks = list()
	var/list/rebuild_queue = list()
	//Subservient to rebuild queue
	var/list/expansion_queue = list()
	/// Turfs that requested a high-pressure spacewind push this tick
	/// (consider_pressure_difference, from GAS_EVENT_PRESSURE); the DM
	/// high-pressure step drains it.
	var/list/high_pressure_delta = list()

	var/list/pipe_init_dirs_cache = list()
	//atmos singletons
	/// The reaction registry the Rust arena reads at hook_init (it looks this var up by name). Left empty: the reactions run in DM from gas_rules.
	var/list/gas_reactions = list()
	/// The compiled gas reactions (xform_rules_in(MEDIUM_GAS, REGIME_GAS)), in the order they run; filled at init.
	var/list/gas_rules = list()
	var/list/atmos_gen
	var/list/planetary = list() //Lets cache static planetary mixes
	/// List of gas string -> canonical gas mixture
	var/list/strings_to_mix = list()


	//Special functions lists
	// Turf heat is the heat domain (vg-heat, code/modules/heat/heat.dm): the
	// SSAIR_SUPERCONDUCTIVITY fire() step below is a marker only: the frame steps heat.
	// high_pressure_delta moved up next to the auxmos tunables (auxmos appends to it).
	// atom_process removed; see cost_atoms comment.
	/// Reactions which will contribute to a hotspot's size.
	var/list/hotspot_reactions

	/// A cache of objects that perisists between processing runs when resumed == TRUE. Dangerous, qdel'd objects not cleared from this may cause runtimes on processing.
	var/list/currentrun = list()
	var/currentpart = SSAIR_PIPENETS as num

	var/map_loading = TRUE as num
	var/list/queued_for_activation
	var/display_all_groups = FALSE as num



/datum/system/air/stat_entry(msg)
	var/list/diag = vg_auxmos_diagnostics()
	var/list/stats = vg_gas_stats()
	msg += "\n  Cost:{"
	msg += "GAS:[round(cost_turfs,1)]|"
	msg += "HP:[round(cost_highpressure,1)]|"
	msg += "PN:[round(cost_pipenets,1)]|"
	msg += "} "
	msg += "\n  Count:{HS:[REGISTRY_COUNT(REGISTRY_HOTSPOTS)]|HPD:[high_pressure_delta.len]|PN:[networks.len]"
	msg += "|EV:[gas_events_last]|RX:[gas_reactions_last]|VIS:[gas_visuals_last]|PUSH:[gas_pressure_last]}"
	if(length(stats) >= 17)
		msg += "\n  Field:{FRAMES:[stats[1]]|CMD:[stats[2]]|FRAMEus:[round(stats[9], 1)]|BACKLOG:[stats[10]]|OVERLAY:[stats[11]]|AGE:[stats[12]]|SKIP:[stats[13]]|SHORT:[round(stats[14], 0.001)]|MODE:[stats[17] ? "fallback" : "overlay"]}"
	if(length(diag) >= 10)
		msg += "\n  Gas:{MIX:[diag[1]]/[diag[2]]|PIPE:[diag[3]]/[diag[4]]|TURF:[diag[5]]|CB:[diag[7]]|HEAT:[diag[8]]/[diag[9]]/[diag[10]]us}"
	return ..()


/// Milliseconds per Initialize() phase (name -> ms), for the boot profile.
/datum/system/air/var/list/init_phase_ms

/datum/system/air/proc/init_phase_mark(name)
	init_phase_ms[name] = rustg_time_milliseconds("ssair_init_phase")
	rustg_time_reset("ssair_init_phase")

/datum/system/air/initialize()
	init_phase_ms = list()
	rustg_time_reset("ssair_init_phase")
	map_loading = FALSE
	// The machine world service's boot step (power, gas wakes, pump commit), where SSmachines
	// used to initialize: before any atmos machinery setup below.
	kernel_boot_system(SSmachines)
	init_phase_mark("machine_service")

	// Register the gas roster in the Rust arena FIRST — reaction setup
	// (init_gas_reactions -> build_min_requirements) and everything else that
	// touches gas ops needs the registry populated, or lookups fail with "Invalid
	// gas ID" (and a throwing reaction New() would leave gas_reactions null).
	// gas_reactions is still empty (SSair default) at this point, so hook_init's
	// reaction parser reads nothing — reactions run in DM via /datum/gas_mixture/react().
	// Idempotent: in practice the very first turf air (created during mapload,
	// before this runs) already triggered registration via gas_mixture/New().
	ensure_auxmos_gas_registry()
	init_phase_mark("gas_registry")

	// The gas field was sized at world start (vg_configure_world); make sure it
	// covers the map as loaded before registering turfs.
	vg_configure_world(world.maxx, world.maxy, world.maxz)
	init_phase_mark("configure_world")

	// Fill GLOB.gas_data.overlays now that meta_gas_info's overlay objects exist,
	// so the Rust turf-processing visuals path can render gas clouds.
	build_gas_data_overlays()
	init_phase_mark("gas_overlays")

	gas_rules = xform_rules_in(MEDIUM_GAS, REGIME_GAS)
	hotspot_reactions = init_hotspot_reactions()
	init_phase_mark("reactions")

	build_multiz_atmos_levels()
	init_phase_mark("multiz")
#ifdef BENCHMARK
	benchmark_rust_mark("air: before turfs")
#endif
	setup_allturfs()
	early_air_report()
	gas_turfs_registered()
	init_phase_mark("turfs")
#ifdef BENCHMARK
	benchmark_rust_mark("air: turfs registered")
#endif
	setup_atmos_machinery()
	init_phase_mark("machinery")
#ifdef BENCHMARK
	benchmark_rust_mark("air: pipenets")
#endif
	// Rust setup is the sole pipenet topology build. Compatibility wrappers are
	// materialized from its connected-region publication.
	// atmos_handbooks_init() removed. /tg/'s gas handbook is an
	// in-game wiki UI that FluffStation doesn't ship; the call had nothing to do.


/// The atmospherics pass runs every `wait` (it was SSair's SS_BACKGROUND fire()).
/datum/system/air/reactions()
	. = ..()
	. += work_every(0.5 SECONDS, PROC_REF(atmos_step), when_proc = PROC_REF(work_ready), phase = KERNEL_PHASE_N, lane = LANE_SIMULATION)

/datum/system/air/proc/atmos_step(dt)
	var/resumed = resuming
	resuming = FALSE
	var/timer = TICK_USAGE_REAL
#ifdef BENCHMARK
	// The Rust heap peaks in the first frames after init (init_and_turfs.md sec 0.2a).
	var/static/benchmark_fires = 0
	if(benchmark_fires < 8 && !resumed)
		benchmark_fires++
		benchmark_rust_mark("air: fire [benchmark_fires]")
#endif

	//Rebuilds can happen at any time, so this needs to be done outside of the normal system
	cost_rebuilds = 0

	// Drain the Rust->DM callback queue (errors reported from Rust).
	if(initialized)
		vg_atmos_callback_handle(min(max(SSAIR_REMAINING_MS, 1), 3))

	if(currentpart == SSAIR_PIPENETS || !resumed)
		timer = TICK_USAGE_REAL
		if(!resumed)
			phase_cost = 0
		var/pipenets_paused = process_pipenets(resumed)
		phase_cost += TICK_USAGE_REAL - timer
		if(pipenets_paused)
			resuming = TRUE
			return STEP_YIELD
		cost_pipenets = KERNEL_AVERAGE(cost_pipenets, TICK_DELTA_TO_MS(phase_cost))
		resumed = FALSE
		currentpart = SSAIR_TURFS

	// === Turf gas (the TurfGas field on the shared Rust World) ===
	// The world is stepped by the native system's frame (once a tick, from the
	// scheduler); its reaction, visual and spacewind notifications are typed
	// events, dispatched to SSvg's on_gas_cell_*() overrides below.
	if(currentpart == SSAIR_TURFS)
		gas_events_last = 0
		gas_reactions_last = 0
		gas_visuals_last = 0
		gas_pressure_last = 0
		gas_frames++
		// The frame (step plus event delivery) runs in the native system; its own timer is the cost.
		cost_turfs = KERNEL_AVERAGE(cost_turfs, native_system().last_frame_ms)
		resumed = FALSE
		currentpart = SSAIR_HIGHPRESSURE

	// Spacewind. consider_pressure_difference (called from the FINALIZE_TURFS /
	// EQUALIZE callbacks above) populates high_pressure_delta; drain it here.
	if(currentpart == SSAIR_HIGHPRESSURE)
		timer = TICK_USAGE_REAL
		if(!resumed)
			phase_cost = 0
		var/highpressure_paused = process_high_pressure_delta(resumed)
		phase_cost += TICK_USAGE_REAL - timer
		if(highpressure_paused)
			resuming = TRUE
			return STEP_YIELD
		cost_highpressure = KERNEL_AVERAGE(cost_highpressure, TICK_DELTA_TO_MS(phase_cost))
		resumed = FALSE
		currentpart = SSAIR_SUPERCONDUCTIVITY

	// The heat domain (turf<->turf conduction, radiation to space, turf<->air and
	// heat bodies) runs in the Rust world; its watch wakes leave in the frame.
	if(currentpart == SSAIR_SUPERCONDUCTIVITY)
		resumed = FALSE

	// SSAIR_PROCESS_ATOMS step removed; see cost_atoms comment.

	currentpart = SSAIR_PIPENETS
	SStgui.update_uis(SSair) //Lightning fast debugging motherfucker

/// Test hook: runs `frames` gas frames to completion, deterministically (no
/// wall clock), and dispatches their events like the frame does (the native
/// system's drain()).
/datum/system/air/proc/run_gas_frames(frames = 1 as num)
	gas_events_last = 0
	gas_reactions_last = 0
	gas_visuals_last = 0
	gas_pressure_last = 0
	vg_world_run_steps(frames)
	native_system().drain()
	gas_frames += frames
	process_high_pressure_delta()

/datum/system/air/proc/process_pipenets(resumed = FALSE as num) as num
	if (!resumed)
		var/stage_timer = TICK_USAGE_REAL
		rust_commit_pending_pipenets()
		cost_pipe_commit = KERNEL_AVERAGE(cost_pipe_commit, TICK_DELTA_TO_MS(TICK_USAGE_REAL - stage_timer))
		// The pipe devices step inside the frame (a period on it), not here.
		src.currentrun = networks.Copy()
	//cache for sanic speed (lists are references anyways)
	var/list/currentrun = src.currentrun
	while(currentrun.len)
		var/datum/pipe_network/thing = currentrun[currentrun.len]
		currentrun.len--
		if(thing) // a deleted network leaves SSair.networks on its own (ref_many)
			thing.reconcile()
		if(KERNEL_OVER_BUDGET)
			return TRUE
	return FALSE

// add_to_rebuild_queue / add_to_expansion / remove_from_expansion removed —
// /tg/-style pipenet rebuild queues are unused under FLUFF's /datum/pipe_network
// pipeline model.

// process_atoms removed alongside atom_process / process_exposure.
// process_atmos_machinery removed; see vars block comment.

// process_super_conductivity removed — LINDA's DM superconduction engine is
// deleted; auxmos' Rust heat subsystem is not wired.

/datum/system/air/proc/process_high_pressure_delta(resumed = FALSE as num) as num
	while (high_pressure_delta.len)
		var/turf/open/T = high_pressure_delta[high_pressure_delta.len]
		high_pressure_delta.len--
		T.high_pressure_movements()
		T.pressure_difference = 0
		if(KERNEL_OVER_BUDGET)
			return TRUE
	return FALSE

// process_active_turfs / process_excited_groups removed — transactional turf FDM
// sharing now lives in the Rust arena (process_turfs_auxtools, driven from fire()).

// process_rebuilds + expand_pipeline removed — /tg/-style pipenet expansion
// (rebuild_pipes / set_pipenet / replace_pipenet / pipeline_expansion / etc.)
// is replaced by FLUFF's /datum/pipe_network/build_network, which runs in the
// pipe's own Initialize chain.

// === active-turf API compat shims ===
//
// add_to_active / remove_from_active / sleep_active_turf were the DM active-turf
// bookkeeping API. ~50 call sites across the codebase (doors, canisters, vents,
// ChangeTurf, pipelines, mining, admin verbs) still call them meaning "this
// turf's air changed — reconsider it". The DM active-turf list is gone, so these
// now just push the turf's current air ref into the Rust arena via update_air_ref;
// auxmos decides activity itself. The blockchanges/excited-group args are ignored
// (excited groups are arena-side).

///Legacy API: a turf's air changed and should be reconsidered. Pushes its air
///ref to the Rust arena. (Was: add to the DM active-turf list.)
/datum/system/air/proc/add_to_active(turf/open/activate, blockchanges = FALSE as num)
	if(!activate)
		return
	// During mapload we can't register turfs whose air isn't set up yet; queue
	// them and register on StopLoadingMap, preserving the old load-time behaviour.
	if(map_loading && !(activate.flags & ATOM_INITIALIZED))
		if(queued_for_activation)
			queued_for_activation[activate] = activate // ALLOW(ownership): scratch list of the air system, written only by its own procs and emptied each pass
		return
	// flag >= 0 registers/updates the turf in the arena; the Rust side reads
	// blocks_air / air / planetary_atmos and figures out whether it's an airless
	// wall, space, planet, or a regular turf on its own.
	activate.update_air_ref(0)

///Legacy API: remove a turf's air from arena processing (Read: it became a wall
///or is being torn down). flag < 0 unregisters.
/datum/system/air/proc/remove_from_active(turf/open/T)
	if(!T)
		return
	T.update_air_ref(-1)

/datum/system/air/StartLoadingMap()
	LAZYINITLIST(queued_for_activation)
	map_loading = TRUE

/datum/system/air/StopLoadingMap()
	map_loading = FALSE
	// Turfs deferred during a mid-round map load (submaps, expedition z-levels).
	// Now that the whole batch exists, register each with its air-block mask; Rust
	// builds the adjacency regardless of order.
	for(var/turf/T as anything in queued_for_activation)
		T.update_air_ref(0, T.air_block_mask())
	LAZYCLEARLIST(queued_for_activation)

/// Bridge the movement-multiz connection data (SSmapping.z_links_up, populated by
/// /obj/effect/landmark/map_data during mapload) into SSmapping.multiz_levels and
/// on to Rust, which only links turfs vertically across linked z-levels.
/// No-op on single-z maps, where HasAbove/HasBelow return 0 for every z.
/// Re-runnable when the z-level layout changes.
/datum/system/air/proc/build_multiz_atmos_levels()
	if(!SSmapping)
		return
	if(length(mapping_multiz_levels()) < world.maxz)
		SSmapping.set_multiz_level_count(world.maxz)
	for(var/z in 1 to world.maxz)
		// Z_LEVEL_UP / Z_LEVEL_DOWN are the numeric direction constants UP (16)
		// and DOWN (32); the per-z list is read POSITIONALLY, so it must be at
		// least Z_LEVEL_DOWN entries long. Slot 16 = up-connected, 32 = down.
		var/list/traits = new /list(Z_LEVEL_DOWN)
		traits[Z_LEVEL_UP] = HasAbove(z) ? TRUE : FALSE
		traits[Z_LEVEL_DOWN] = HasBelow(z) ? TRUE : FALSE
		SSmapping.set_multiz_level_traits(z, traits)
	push_z_links()

/// Update only a newly-added dynamic level and its immediate boundary. A full
/// rebuild is appropriate during round initialization, but mid-round template
/// loads must not replace authored traits on unrelated shuttle/sector levels.
/datum/system/air/proc/update_dynamic_multiz_atmos_level(z)
	if(!SSmapping || z < 1 || z > world.maxz)
		return
	if(length(mapping_multiz_levels()) < world.maxz)
		SSmapping.set_multiz_level_count(world.maxz)
	for(var/level in max(1, z - 1) to min(world.maxz, z + 1))
		var/list/traits = new /list(Z_LEVEL_DOWN)
		traits[Z_LEVEL_UP] = HasAbove(level) ? TRUE : FALSE
		traits[Z_LEVEL_DOWN] = HasBelow(level) ? TRUE : FALSE
		SSmapping.set_multiz_level_traits(level, traits)
	push_z_links()

/// Sends Rust one UP|DOWN link mask per z-level from SSmapping.multiz_levels.
/// Rust re-syncs vertical adjacency across the whole map, so call it only when
/// the z-level layout changes.
/datum/system/air/proc/push_z_links()
	var/list/links = new /list(world.maxz)
	for(var/z in 1 to world.maxz)
		var/list/traits = length(mapping_multiz_levels()) >= z ? mapping_multiz_levels()[z] : null
		if(!traits)
			links[z] = NONE
			continue
		links[z] = (traits[Z_LEVEL_UP] ? UP : NONE) | (traits[Z_LEVEL_DOWN] ? DOWN : NONE)
	vg_set_z_links(links)

/// Air reads and gas watches made before the turfs registered (they read, and watch, the right air: see /turf/open/return_air()); logged so a rise is seen.
GLOBAL_VAR_INIT(early_air_reads, 0)
GLOBAL_VAR_INIT(early_air_made, 0)

/datum/system/air/proc/early_air_report()
	log_world("AIR_EARLY_READS: [GLOB.early_air_reads] turf air reads and [length(early_gas_watches)] gas watches before the turfs registered ([GLOB.early_air_made] turfs had their air made by an early read)")

/// A gas world watch armed before the turfs registered (gas_world_watch()): its mixture moves into the turf's field cell when the turf registers, so
/// Rust is told of the watch then, on the mixture's handle as it is by that time.
/datum/system/air/proc/defer_gas_watch(datum/native_watch/world/W, datum/gas_mixture/mixture, channels)
	early_gas_watches += list(list(W.handle, handle_of(mixture), channels))

/// The turfs are registered: the watches armed before are registered with Rust on the handles their mixtures hold now, and later ones go straight in.
/datum/system/air/proc/gas_turfs_registered()
	turfs_registered = TRUE
	SSsense.air_ready()
	var/list/rows = early_gas_watches
	early_gas_watches = list()
	for(var/list/row as anything in rows)
		var/datum/native_watch/world/W = kernel_native_native_watch_of(row[1])
		var/datum/gas_mixture/mixture = handle_get(row[2])
		if(!W || QDELETED(W) || !istype(mixture) || QDELETED(mixture) || W.token)
			continue
		var/id = mixture.arena_id()
		if(isnull(id))
			continue
		world_watch_attach(W, list(VG_GAS_HANDLES, id), row[3])

/datum/system/air/proc/setup_allturfs()
	set_times_fired(times_fired + 1)

	// Round-start turf init: the Rust atmos core walks every turf itself (vg_hook_register_world_turfs(): air cell, air-block
	// mask with the z rule from air_z_open, solid-heat cell), one call. DM is asked only for the objects that decide air
	// passage in a proc (windows, doors, firedoors): their turfs' masks are recomputed here and republished.
	var/list/asking = vg_hook_register_world_turfs(world.maxx, world.maxy, world.maxz)
	var/list/turf_masks = list()
	for(var/turf/open/open_setup as anything in asking)
		turf_masks[open_setup] = open_setup.air_block_mask()
	if(length(turf_masks))
		auxmos_register_turfs_bulk(turf_masks)
	log_world("AIR_INIT: turfs registered by the Rust core; [length(turf_masks)] turf(s) asked their objects for air passage")

/// A z-level made while the round runs (/world/proc/increment_max_z()): the atmos core registers its turfs in one call, as
/// setup_allturfs() does the map's; DM asks only the objects that decide air passage in a proc.
/datum/system/air/proc/register_level_turfs(z)
	GLOB.air_bulk_levels["[z]"] = TRUE
	var/list/asking = vg_hook_register_level_turfs(z, world.maxx, world.maxy)
	var/list/turf_masks = list()
	for(var/turf/open/open_setup as anything in asking)
		turf_masks[open_setup] = open_setup.air_block_mask()
	if(length(turf_masks))
		auxmos_register_turfs_bulk(turf_masks)

// log_active_turfs / resolve_active_graph removed — they existed only to service
// the DM roundstart active-turf diffing pass, which is gone (auxmos discovers
// active turfs from the arena).

// single-pass init for every map-loaded /obj/machinery/atmospherics.
// /tg/ ran this off SSair.atmos_machinery (which doubled as the per-tick
// process queue). On this fork devices run on the machine pipeline, so we don't
// need a duplicate registry — REGISTRY_MEMBERS(REGISTRY_MACHINES) already holds every
// /obj/machinery, and /obj/machinery/Initialize populates it during SSatoms.
// SSair runs after SSatoms (mapping/atoms deps), so by the time this fires
// every atmos device exists with init_dir() done; it's safe to wire nodes.
/datum/system/air/proc/setup_atmos_machinery()
	var/started = REALTIMEOFDAY
	var/count = 0
	var/ended = 0
	// Node links, port datums and the pipelines' members are relation writes to the same few holders over and over: their publishing waits for
	// one commit at the end (rel_write_batch_begin(), code/engine/refs/table.dm), so each (holder, var) publishes once.
	rel_write_batch_begin()
	for (var/obj/machinery/atmospherics/AM in REGISTRY_MEMBERS(REGISTRY_MACHINES))
		AM.atmos_init()
		count++
		if(QDELETED(AM))
			ended++
	log_world("AIR_INIT: atmos_init (node matching) for [count] machine(s) took [(REALTIMEOFDAY - started) / 10]s; [ended] of them ended themselves (an orphan pipe with no neighbour)")
	setup_rust_pipenets()
	started = REALTIMEOFDAY
	rel_write_batch_commit()
	log_world("AIR_INIT: the batched relation writes published in [(REALTIMEOFDAY - started) / 10]s")

// setup_pipenets removed — see Initialize() comment.

GLOBAL_LIST_EMPTY(colored_turfs)
GLOBAL_LIST_EMPTY(colored_images)
/// The debug overlay images (one set per contrast colour and plane offset), built the first time an admin switches the overlay on.
/datum/system/air/proc/debug_overlay_images()
	if(length(GLOB.colored_images))
		return GLOB.colored_images
	for(var/sharp_color in GLOB.contrast_colors)
		var/list/add_to = list()
		GLOB.colored_turfs += list(add_to)
		for(var/offset in 0 to mapping_max_plane_offset())
			var/obj/effect/overlay/atmos_excited/suger_high = new()
			SET_PLANE_W_SCALAR(suger_high, HIGH_GAME_PLANE, offset)
			add_to += suger_high
			var/image/shiny = new('icons/effects/effects.dmi', suger_high, "atmos_top")
			SET_PLANE_W_SCALAR(shiny, HIGH_GAME_PLANE, offset)
			shiny.color = sharp_color
			GLOB.colored_images += shiny
	return GLOB.colored_images

// setup_template_machinery removed — no callers, /tg/-style pipenet init not used.


// /tg/'s SSair.get_init_dirs(type, dir, init_dir) removed — FLUFF pipe
// construction caches via SSmachines.get_init_dirs (game/machinery/pipe/
// construction.dm:226) and atmospherics.dm's /obj/machinery/atmospherics/get_init_dirs.
// LINDA's variant was unused.

/datum/system/air/proc/generate_atmos()
	atmos_gen = list()
	for(var/T in subtypesof(/datum/atmosphere))
		var/datum/atmosphere/atmostype = T
		atmos_gen[initial(atmostype.id)] = new atmostype // ALLOW(ownership): scratch list of the air system, written only by its own procs and emptied each pass

/// Takes a gas string, returns the matching mutable gas_mixture
/datum/system/air/proc/parse_gas_string(gas_string, gastype = /datum/gas_mixture)
	var/cache_key = "[gas_string]-[gastype]"
	var/datum/gas_mixture/cached = strings_to_mix[cache_key]

	if(cached)
		if(istype(cached, /datum/gas_mixture/immutable))
			return cached
		return cached.copy()

	var/datum/gas_mixture/canonical_mix = new gastype()
	// We set here so any future key changes don't fuck us
	strings_to_mix[cache_key] = canonical_mix // ALLOW(ownership): scratch list of the air system, written only by its own procs and emptied each pass
	gas_string = preprocess_gas_string(gas_string)

	// Moles/temperature live in the Rust arena now — write through the arena-backed
	// setters (set_moles stringifies the gas path per the get_strid contract;
	// set_temperature clamps + refreshes the DM mirror). immutable mixtures parse
	// through their own parse_string_immutable path instead.
	var/list/gas = gas_string_to_list(gas_string)
	if(gas["TEMP"])
		heat_set(canonical_mix, text2num(gas["TEMP"]))
		gas -= "TEMP"
	else // if we do not have a temp in the new gas mix lets assume room temp.
		heat_set(canonical_mix, T20C)
	for(var/id in gas)
		var/path = id
		if(!ispath(path))
			path = gas_id2path(path) //a lot of these strings can't have embedded expressions (especially for mappers), so support for IDs needs to stick around
		canonical_mix.set_moles(path, text2num(gas[id]))

	if(istype(canonical_mix, /datum/gas_mixture/immutable))
		return canonical_mix
	return canonical_mix.copy()

/datum/system/air/proc/preprocess_gas_string(gas_string)
	if(!atmos_gen)
		generate_atmos()
	if(!atmos_gen[gas_string])
		return gas_string
	var/datum/atmosphere/mix = atmos_gen[gas_string]
	return mix.gas_string

/// Parses the semicolon-delimited mapping format without URL-decoding its values.
/datum/system/air/proc/gas_string_to_list(gas_string)
	var/list/parsed = list()
	for(var/entry in splittext(gas_string, ";"))
		var/separator = findtext(entry, "=")
		if(!separator)
			continue
		var/key = copytext(entry, 1, separator)
		var/value = copytext(entry, separator + 1)
		parsed[key] = value
	return parsed

// start_processing_machine / stop_processing_machine removed.
// See vars block comment: SSair never owned device processing on this fork.

// This fork's TGUI base calls tgui_state / tgui_interact / tgui_data / tgui_act
// on the src object (see code/modules/tgui/external.dm), NOT the /tg/ ui_* names.
// These were previously declared as ui_* procs, so the framework never called them
// and the panel was dead. Renamed to the fork convention + opened by an admin verb
// (code/modules/admin/verbs/debug.dm: "Debug Atmospherics").
CAPABILITIES(/datum/system/air)
	ref_many(nameof(networks), /datum/pipe_network)
	ref_many(nameof(rust_pipe_region_networks), /datum/pipe_network)
	interface("AtmosControlPanel", title = "Atmospherics Debug", rights = R_DEBUG)
	ui_shape(frozen = bool(), fire_count = int(), excited_groups = list_of(row(jump_to = schema_text(), group = schema_text(), area = schema_text(), breakdown = num(), dismantle = num(), size = int(), should_show = bool(), max_share = num())), active_size = int(), hotspots_size = int(), excited_size = int(), conducting_size = int(), show_all = bool(), display_max = bool(), showing_user = bool())
	op("move-to-target", ui_act("move-to-target", arg("spot", schema_text())), then(PROC_REF(ui_move_to_target)))
	op("toggle-freeze", ui_act("toggle-freeze"), then(PROC_REF(ui_toggle_freeze)))
	op("toggle_show_all", ui_act("toggle_show_all"), then(PROC_REF(ui_toggle_show_all)))
	op("toggle_user_display", ui_act("toggle_user_display"), then(PROC_REF(ui_toggle_user_display)))

/// The window's data. Excited groups and the active-turf lists live in the Rust arena and aren't enumerable from DM: it shows the per-tick
/// auxmos counters the binds report back instead.
/datum/system/air/ui_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = list()
	data["frozen"] = can_fire ? TRUE : FALSE
	data["fire_count"] = times_fired
	data["excited_groups"] = list()
	data["active_size"] = num_group_turfs_processed + num_equalize_processed
	data["hotspots_size"] = REGISTRY_COUNT(REGISTRY_HOTSPOTS)
	data["excited_size"] = num_group_turfs_processed
	data["conducting_size"] = 0
	data["show_all"] = display_all_groups ? TRUE : FALSE
	#ifdef TRACK_MAX_SHARE
	data["display_max"] = TRUE
	#else
	data["display_max"] = FALSE
	#endif
	data["showing_user"] = user?.hud_used?.atmos_debug_overlays ? TRUE : FALSE
	return data

/datum/system/air/proc/ui_move_to_target(datum/act/op/A, spot) as num
	var/turf/target = locate(spot)
	if(!istype(target))
		return OP_FAILED
	var/mob/user = A.actor
	user.forceMove(target)
	return OP_OK

/datum/system/air/proc/ui_toggle_freeze(datum/act/op/A) as num
	set_can_fire(!can_fire)
	return OP_OK

/datum/system/air/proc/ui_toggle_show_all(datum/act/op/A) as num
	set_display_all_groups(!display_all_groups)
	return OP_OK

/datum/system/air/proc/ui_toggle_user_display(datum/act/op/A) as num
	var/mob/user = A.actor
	user.hud_used.set_atmos_debug_overlays(!user.hud_used.atmos_debug_overlays)
	if(user.hud_used.atmos_debug_overlays)
		client_images_add(user.client, debug_overlay_images())
	else
		client_images_remove(user.client, GLOB.colored_images)
	return OP_OK
