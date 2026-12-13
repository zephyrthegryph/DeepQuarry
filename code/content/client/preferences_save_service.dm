// The preference save system (was SScharacter_setup): queued saves are written every
// second on the background lane, parked while the queue is empty.
SYSTEM_DEF(character_setup)
	name = "Character Setup"
	periodic_runlevels = RUNLEVEL_LOBBY | RUNLEVELS_DEFAULT

	var/list/prefs_awaiting_setup = list()
	var/list/preferences_datums = list()
	var/list/newplayers_requiring_init = list()

	/// Preferences waiting to be saved, a REL_LIST view: the client owns them.
	var/list/save_queue
	/// In-flight character preview renders (owned /datum/preview_poll), see preview_async.dm.
	var/list/preview_polls

CAPABILITIES(/datum/system/character_setup)
	owns_many(nameof(preview_polls))
	ref_many(nameof(save_queue))

/datum/system/character_setup/reactions()
	. = ..()
	. += work_every(1 SECOND, PROC_REF(save_queued), when_proc = PROC_REF(work_ready), lane = LANE_BACKGROUND)

/// Writes the queued preference saves; parks the item when the queue is empty.
/datum/system/character_setup/proc/save_queued(dt)
	while(length(save_queue))
		var/datum/preferences/prefs = save_queue[length(save_queue)]
		rel_remove(src, nameof(save_queue), prefs)

		// Can't save prefs without client, because the sanitize functions will be
		// unable to validate their whitelist status due to being unable to check
		// 'holder' admin status, etc. Will result in Bad Times.
		if(!QDELETED(prefs) && prefs.client())
			prefs.save_preferences()

		if(KERNEL_OVER_BUDGET)
			return STEP_YIELD
	return length(save_queue) ? STEP_DONE : STEP_PARK

/datum/system/character_setup/stat_entry(msg)
	return "[..()]Save queue: [length(save_queue)]"

/// Pending saves: drained by save_queued(); deleted prefs are skipped there.

// ---- the creator warm-up: what the first character setup used to pay for inside its answers ----
//
// Started once every system is ready (on_members_ready()), as a job owned by this system: one piece of work per step, each timed and
// logged (SPECIES_WARMUP / CREATOR_WARMUP). The species thumbnails that need a mannequin (the species picker's catalog took 3.2 s at
// first open building them), then one preview mannequin built and flattened in every direction (the first preview render took 5.7 s:
// the first human body, its icons and their metadata, the runtime icon copies iconforge reads). The steps wait while a client is joining.

/datum/system/character_setup
	/// Species names whose thumbnail the warm-up still has to build.
	var/list/warmup_species
	/// The preview mannequin warm-up is done (or is not wanted: a test warming only thumbnails).
	var/warmup_mannequin_done = FALSE as num
	var/warmup_running = FALSE as num
	/// The warm-up last started has finished (the warm-up test waits on it).
	var/warmup_done = FALSE as num
	var/warmup_built = 0 as num
	var/warmup_waits = 0 as num

/datum/system/character_setup/on_members_ready()
	start_creator_warmup(GLOB.species_preview_slow_pending.Copy(), TRUE)

/// Starts (or restarts) the warm-up for `species_names`, and the preview mannequin when `with_mannequin`.
/datum/system/character_setup/proc/start_creator_warmup(list/species_names, with_mannequin = FALSE)
	warmup_species = species_names?.Copy() || list()
	warmup_mannequin_done = !with_mannequin
	warmup_done = FALSE
	warmup_built = 0
	warmup_waits = 0
	log_world("CREATOR_WARMUP: started: [length(warmup_species)] species thumbnail(s) to build[with_mannequin ? ", then the preview mannequin" : ""]")
	resume_creator_warmup()

/datum/system/character_setup/proc/resume_creator_warmup()
	if(warmup_running)
		return
	warmup_running = TRUE
	job(src, PROC_REF(creator_warmup_step), budget = 10, then = PROC_REF(creator_warmup_paused))

/// One thumbnail, or the mannequin. JOB_DONE ends the job: finished, or waiting for a joining client (then resumed in 2 s).
/datum/system/character_setup/proc/creator_warmup_step(datum/act/timer/A)
	if(!length(warmup_species) && warmup_mannequin_done)
		return JOB_DONE
	if(species_preview_someone_joining())
		warmup_waits++
		return JOB_DONE
	if(length(warmup_species))
		var/species_name = warmup_species[1]
		warmup_species.Cut(1, 2)
		var/datum/species/S = GLOB.all_species[species_name]
		if(!S || GLOB.species_preview_cache[species_name])
			return JOB_MORE
		var/started = TICK_USAGE_REAL
		species_preview_b64(S)
		warmup_built++
		GLOB.species_preview_slow_pending -= species_name
		log_world("SPECIES_WARMUP built the [species_name] thumbnail mannequin in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.1)] ms ([length(warmup_species)] left)")
		return JOB_MORE
	warm_preview_mannequin()
	warmup_mannequin_done = TRUE
	return JOB_DONE

/// The job ended: done, or paused for a joining client (resumed in 2 s).
/datum/system/character_setup/proc/creator_warmup_paused(datum/act/timer/A)
	warmup_running = FALSE
	if(length(warmup_species) || !warmup_mannequin_done)
		after(src, 2 SECONDS, PROC_REF(resume_creator_warmup), key = "creator_warmup")
		return
	log_world("SPECIES_WARMUP done: [warmup_built] species built in the background, [warmup_waits] steps waited for a joining client")
	warmup_done = TRUE

/// Builds one human preview mannequin and flattens it in every direction the way a preview render does, then lets it go: the first
/// body's icons, their rust-g metadata and the on-disk copies of its runtime icons are made here instead of in a player's first render.
/datum/system/character_setup/proc/warm_preview_mannequin()
	var/started = TICK_USAGE_REAL
	try
		var/mob/living/carbon/human/dummy/mannequin/M = get_mannequin("__creator_warmup__")
		if(!M.dna)
			rel_set(M, nameof(M.dna), new /datum/dna(null))
		// Construction supplies a human body. A species change also makes
		// its own organs. Only an early, incomplete dummy needs repair.
		M.set_species(SPECIES_HUMAN)
		if(!M.organs_by_name?[BP_TORSO])
			M.species.create_organs(M)
		var/built_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
		var/datum/preview_flattener/flattener = new
		for(var/dir in GLOB.cardinal)
			M.set_dir(dir)
			draw_now(M)
			flattener.flatten(M, dir)
		log_world("CREATOR_WARMUP: preview mannequin built in [round(built_ms, 0.1)] ms, flattened in every direction in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) - built_ms, 0.1)] ms[flattener.unsupported ? " (a direction would fall back: [flattener.unsupported])" : ""]")
	catch(var/exception/e)
		report_caught_exception(e, "the creator warm-up's preview mannequin")
	del_mannequin("__creator_warmup__")
