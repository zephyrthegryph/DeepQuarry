// The mob system (was SSmobs). Mob Life runs on engine pipelines
// (code/modules/mob/living/life/life_membership.dm; doc/rewrite/archive/life_sequence_origin.md). What is left here is death
// reporting and the two-minute Life profile summary, read from the core scheduler's stage profile
// and pipeline counters, run every 2 s by report_step. The mob hibernation / pipeline missed-wake audit runs from
// SSbehaviours (code/controllers/subsystems/behaviours.dm).

SYSTEM_DEF(mobs)
	name = "Mobs"
	periodic_runlevels = RUNLEVEL_GAME | RUNLEVEL_POSTGAME

	var/list/death_list = list() //: list(list(text = null|num|text))
	/// ckey -> the /datum/respawn_timer of a player who may not respawn yet (the system owns them).
	var/list/respawn_timers //: list(text = /datum/respawn_timer)
	/// Pipeline counters at the last summary (parks, unparks, missed wakes), for the deltas.
	var/list/last_counts = list(0, 0, 0) //: list(num)
	/// The profile lines worked out by dump_profile() and not written yet (it writes within the tick's budget and resumes), and when it began and what it spent.
	var/list/profile_lines //: list(text)
	var/profile_dump_started = 0 as num
	var/profile_dump_ms = 0 as num

CAPABILITIES(/datum/system/mobs)
	owns_many(nameof(respawn_timers), /datum/respawn_timer)

/// How long a player must wait to respawn, counted from when it was set.
/datum/respawn_timer
	var/duration = 0 as num
	/// This player may never respawn, whatever the duration says (an admin clears the record to allow it).
	var/forbidden = FALSE as num
	var/started_at = 0 as num

/// Starts (or restarts) the respawn wait of `ckey`; `forbidden` means they may never respawn. A forbidden record is kept until an admin clears it.
/datum/system/mobs/proc/set_respawn_wait(ckey as text, duration as num, forbidden = FALSE as num) as null
	if(respawn_forbidden(ckey))
		return
	var/datum/respawn_timer/timer = new
	timer.duration = duration
	timer.forbidden = forbidden
	STAMP(timer, started_at, CLOCK_WORLD)
	rel_add(src, nameof(respawn_timers), timer, key = ckey)

/// The ckeys that are still waiting to respawn.
/datum/system/mobs/proc/respawn_waiters() as /list /*returns: list(text)*/
	return assoc_to_keys(respawn_timers)

/// Whether `ckey` has a record that forbids ever respawning.
/datum/system/mobs/proc/respawn_forbidden(ckey as text) as num
	var/datum/respawn_timer/timer = LAZYACCESS(respawn_timers, ckey)
	return timer?.forbidden

/// Lets `ckey` respawn now.
/datum/system/mobs/proc/clear_respawn_wait(ckey as text) as null
	var/datum/respawn_timer/timer = LAZYACCESS(respawn_timers, ckey)
	if(timer)
		rel_remove(src, nameof(respawn_timers), timer)

/datum/system/mobs/stat_entry(msg as text)
	var/datum/sequence/life = sequence_def(/datum/sequence/life)
	return "[..()]P: [REGISTRY_COUNT(REGISTRY_MOBS)] | parked: [members_total(life.parked_key)] | frames: [life.frames] | D: [length(death_list)]"

/datum/system/mobs/reactions()
	. = ..()
	. += work_every(2 SECONDS, PROC_REF(report_step), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)
	. += work_every(2 MINUTES, PROC_REF(dump_profile), when_proc = PROC_REF(work_ready), lane = LANE_BACKGROUND)

/datum/system/mobs/proc/report_step(dt as num) as num
	if(length(death_list)) // Don't contact DB if this list is empty
		var/list/batch /*: list(list(text = null|num|text)) */ = death_list
		death_list = list()
		insert_deaths(batch)
	return STEP_DONE

/// The database insert sleeps, so the lane hands it off (the lane itself must not sleep).
/// Queues the batch as one io_job insert: returns at once, nothing here waits on SQL.
/datum/system/mobs/proc/insert_deaths(list/batch) as null
	if(!CONFIG_GET(flag/sql_enabled))
		return
	if(!SSdbcore.IsConnected())
		log_game("SQL ERROR during death reporting. Failed to connect.")
		return
	SSdbcore.mass_insert_io(null, format_table_name("death"), batch)

/// MOB_STEP_PROFILE lines (sampled cost per Life step, every LIFE_PROFILE_STRIDEth frame) and one MOB_PARK_SUMMARY
/// line, every two minutes. The lines are worked out at once (the counters reset there) and written within the tick's budget: a write that stalls
/// (a log line once took 670 ms) holds back only the lines behind it, which resume at the next tick, in order.
/datum/system/mobs/proc/dump_profile(dt as num) as num
	var/started = TICK_USAGE_REAL
	if(!length(profile_lines))
		var/datum/sequence/life = sequence_def(/datum/sequence/life)
		var/list/steps /*: list(text = num) */ = list()
		for(var/i in 1 to length(life.slot_keys))
			steps[life.slot_keys[i]] = life.step_ms[i]
		sortTim(steps, /proc/cmp_numeric_desc, TRUE)
		var/rank = 0
		for(var/key in steps)
			var/i = life.slot_of[key]
			var/step_line = "MOB_STEP_PROFILE step=[key] estimated_cost_ms=[round(steps[key], 0.01)] estimated_calls=[life.step_calls[i]]"
			LAZYADD(profile_lines, step_line)
			if(++rank >= 30)
				break
		for(var/i in 1 to length(life.slot_keys))
			life.step_ms[i] = 0
			life.step_calls[i] = 0
		var/list/now /*: list(num) */ = list(life.parks, life.unparks, life.missed)
		var/summary_line = "MOB_PARK_SUMMARY parked=[members_total(life.parked_key)] parks=[now[1] - last_counts[1]] unparks=[now[2] - last_counts[2]] missed_wakes=[now[3] - last_counts[3]]"
		LAZYADD(profile_lines, summary_line)
		last_counts = now
		profile_dump_started = started
		profile_dump_ms = 0
	var/written = 0
	while(length(profile_lines))
		log_runtime(profile_lines[1])
		profile_lines.Cut(1, 2)
		written++
		if(written >= MOB_PROFILE_MIN_LINES && KERNEL_OVER_BUDGET && length(profile_lines))
			break
	profile_dump_ms += TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	if(length(profile_lines))
		return STEP_YIELD
	// What the dump cost in all, so a stalled write shows as the one step it was in (the lines are in runtime.log; this one is in the world log).
	log_world("MOB_PROFILE_DUMP: [written] line(s) in the last step, [round(profile_dump_ms, 0.1)] ms of work in all, [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - profile_dump_started), 0.1)] ms from the first line to the last")
	profile_lines = null
	return STEP_DONE
