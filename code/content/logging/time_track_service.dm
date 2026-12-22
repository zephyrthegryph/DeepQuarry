// Time dilation and sendmaps tracking (was SStime_track): sampled every 10 s into the perf log.
SYSTEM_DEF(time_track)
	name = "Time Tracking"
	needs = list(/datum/system/dbcore)
	periodic_runlevels = RUNLEVEL_LOBBY | RUNLEVELS_DEFAULT

	var/time_dilation_current = 0 as num

	var/time_dilation_avg_fast = 0 as num
	var/time_dilation_avg = 0 as num
	var/time_dilation_avg_slow = 0 as num

	var/first_run = TRUE as num
	/// Stop only the profile export after malformed JSON. The live tick meter stays running.
	var/disabled = FALSE as num

	var/last_tick_realtime = 0 as num
	var/last_tick_byond_time = 0 as num
	var/last_tick_tickcount = 0 as num
	var/last_target_fps = 0 as num
	var/measured_tps = -1 as num
	var/clock_drift = 0 as num
	var/list/sendmaps_names_map = list( //: list(text = text)
		"SendMaps" = "send_maps",
		"SendMaps: Initial housekeeping" = "initial_house",
		"SendMaps: Cleanup" = "cleanup",
		"SendMaps: Client loop" = "client_loop",
		"SendMaps: Per client" = "per_client",
		"SendMaps: Per client: Deleted images" = "deleted_images",
		"SendMaps: Per client: HUD update" = "hud_update",
		"SendMaps: Per client: Statpanel update" = "statpanel_update",
		"SendMaps: Per client: Map data" = "map_data",
		"SendMaps: Per client: Map data: Check eye position" = "check_eye_pos",
		"SendMaps: Per client: Map data: Update chunks" = "update_chunks",
		"SendMaps: Per client: Map data: Send turfmap updates" = "turfmap_updates",
		"SendMaps: Per client: Map data: Send changed turfs" = "changed_turfs",
		"SendMaps: Per client: Map data: Send turf chunk info" = "turf_chunk_info",
		"SendMaps: Per client: Map data: Send obj changes" = "obj_changes",
		"SendMaps: Per client: Map data: Send mob changes" = "mob_changes",
		"SendMaps: Per client: Map data: Send notable turf visual contents" = "send_turf_vis_conts",
		"SendMaps: Per client: Map data: Send pending animations" = "pending_animations",
		"SendMaps: Per client: Map data: Look for movable changes" = "look_for_movable_changes",
		"SendMaps: Per client: Map data: Look for movable changes: Check notable turf visual contents" = "check_turf_vis_conts",
		"SendMaps: Per client: Map data: Look for movable changes: Check HUD/image visual contents" = "check_hud/image_vis_contents",
		"SendMaps: Per client: Map data: Look for movable changes: Loop through turfs in range" = "turfs_in_range",
		"SendMaps: Per client: Map data: Look for movable changes: Movables examined" = "movables_examined",
	)

/// The status panel samples completed ticks independently of the heavier profile export.
/datum/system/time_track/reactions()
	. = ..()
	. += work_every(2 SECONDS, PROC_REF(sample_ticks), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)
	. += work_every(10 SECONDS, PROC_REF(sample_time), when_proc = PROC_REF(work_ready), lane = LANE_SIMULATION)

/datum/system/time_track/initialize()
	initialized = TRUE
	//GLOB.perf_log = "[GLOB.log_directory]/perf-[GLOB.round_id ? GLOB.round_id : "NULL"]-[SSmapping.current_map.map_name].csv"
	GLOB.perf_log = "[GLOB.log_directory]/perf-[GLOB.round_id ? GLOB.round_id : "NULL"]-[using_map.name].csv"
	world.Profile(PROFILE_RESTART, type = "sendmaps")
	//Need to do the sendmaps stuff in its own file, since it works different then everything else
	var/list/sendmaps_headers /*: list(text) */ = list()
	for(var/proper_name in sendmaps_names_map)
		sendmaps_headers += sendmaps_names_map[proper_name]
		sendmaps_headers += "[sendmaps_names_map[proper_name]]_count"
	log_perf(
		list(
			"time",
			"players",
			"tidi",
			"tidi_fastavg",
			"tidi_avg",
			"tidi_slowavg",
			"maptick",
			"num_timers",
			"air_turf_cost",
			"air_highpressure_cost",
			"air_superconductivity_cost",
			"air_pipenets_cost",
			"air_rebuilds_cost",
			"air_gas_frames",
			"air_gas_events",
			"air_gas_reactions",
			"air_gas_visuals",
			"air_gas_pressure_pushes",
			"air_hotspot_count",
			"air_network_count",
			"air_delta_count",
			"air_subsystem_cost",
			"air_subsystem_ticks",
			"air_subsystem_overrun",
			"machine_cost",
			"powernet_cost",
			"power_object_cost",
			"machine_active_count",
			"powernet_count",
			"machines_subsystem_cost",
			"machines_subsystem_ticks",
			"machines_subsystem_overrun",
			"machines_gas_wakes",
			"behaviours_subsystem_cost",
			"behaviours_subsystem_ticks",
			"behaviours_subsystem_overrun",
			"mob_count",
			"ai_subsystem_cost",
			"timers_subsystem_cost",
			"all_queries",
			"queries_active",
			"queries_standby"
		) + sendmaps_headers
	)

/datum/system/time_track/proc/sample_ticks(dt as num) as num
	record_ticks(REALTIMEOFDAY, world.time, km_meter().total_ticks, world.fps)
	return STEP_DONE

/// Percent of target ticks missed. A server that skips ahead in world.time
/// still completed only one iteration. Keep clock lag as a separate metric.
/datum/system/time_track/proc/record_ticks(real_now as num, game_now as num, completed as num, target_fps as num) as null
	var/elapsed = real_now - last_tick_realtime
	var/ticks = completed - last_tick_tickcount
	if(first_run || target_fps <= 0 || target_fps != last_target_fps || elapsed < 0 || ticks < 0)
		measured_tps = -1
		first_run = FALSE
	else if(!elapsed)
		return
	else
		measured_tps = ticks * (1 SECOND) / elapsed
		time_dilation_current = clamp(100 * (1 - measured_tps / target_fps), 0, 100)
		clock_drift = 100 * (elapsed - (game_now - last_tick_byond_time)) / elapsed
		time_dilation_avg_fast = KERNEL_AVERAGE_FAST(time_dilation_avg_fast, time_dilation_current)
		time_dilation_avg = KERNEL_AVERAGE(time_dilation_avg, time_dilation_avg_fast)
		time_dilation_avg_slow = KERNEL_AVERAGE_SLOW(time_dilation_avg_slow, time_dilation_avg)
	last_tick_realtime = real_now
	last_tick_byond_time = game_now
	last_tick_tickcount = completed
	last_target_fps = target_fps

/datum/system/time_track/proc/sample_time(dt as num) as num
	if(disabled)
		return STEP_DONE

	var/sendmaps_json = world.Profile(PROFILE_REFRESH, type = "sendmaps", format="json")
	var/list/send_maps_data /*: json */ = null
	try
		send_maps_data = json_decode(sendmaps_json)
	catch
		text2file(sendmaps_json,"bad_sendmaps.json")
		disabled = TRUE
		log_world("Profile export stopped: malformed sendmaps profile JSON (bad_sendmaps.json).")
		return STEP_DONE
	var/send_maps_sort = send_maps_data.Copy() //Doing it like this guarantees us a properly sorted list

	for(var/list/packet in send_maps_data)
		send_maps_sort[packet["name"]] = packet

	var/list/send_maps_values = list()
	for(var/entry_name in sendmaps_names_map)
		var/list/packet = send_maps_sort[entry_name]
		if(!packet) //If the entry does not have a value for us, just put in 0 for both
			send_maps_values += 0
			send_maps_values += 0
			continue
		send_maps_values += packet["value"]
		send_maps_values += packet["calls"]

	log_perf(
		list(
			world.time,
			length(GLOB.clients),
			time_dilation_current,
			time_dilation_avg_fast,
			time_dilation_avg,
			time_dilation_avg_slow,
			MAPTICK_LAST_INTERNAL_TICK_USAGE,
			0, // SStimer timers: gone (after() timers live on their owners)
			air_profile_cost_turfs(),
			air_profile_cost_highpressure(),
			air_profile_cost_superconductivity(),
			air_profile_cost_pipenets(),
			air_profile_cost_rebuilds(),
			air_profile_gas_frames(),
			air_profile_gas_events_last(),
			air_profile_gas_reactions_last(),
			air_profile_gas_visuals_last(),
			air_profile_gas_pressure_last(),
			REGISTRY_COUNT(REGISTRY_HOTSPOTS),
			SSair.pipenet_count(),
			SSair.high_pressure_delta_count(),
			SSair.profile_fire_cost(),
			SSair.profile_ticks(),
			SSair.profile_tick_overrun(),
			machines_cost_machinery(),
			machines_cost_powernets(),
			0, // power objects: gone (powersinks drain on their own periodic step)
			0, // parked machines: none (a machine's work is a stat-gated every())
			length(machines_power_grids()),
			SSmachines.profile_fire_cost(),
			SSmachines.cycles_run(),
			0, // tick overrun: the machine service runs inside SSbehaviours' budget
			machines_gas_woken_last(),
			SSbehaviours.profile_fire_cost(),
			SSbehaviours.profile_ticks(),
			SSbehaviours.profile_tick_overrun(),
			REGISTRY_COUNT(REGISTRY_MOBS),
			round(GLOB.ai_brain_cost_ms, 0.01),
			0, // SStimer cost: gone
			0, // all_queries: the query pump is gone (I/O lane jobs are counted by SSdb)
			0, // queries_active
			0 // queries_standby
		) + send_maps_values
	)

	return STEP_DONE

/// Tick shortfall and game clock drift have different meanings on a catch-up scheduler.
/datum/metrics_source/time_dilation

/datum/metrics_source/time_dilation/collect(datum/system/server_metrics/M, dt as num)
	if(SStime_track.measured_tps < 0)
		return
	M.gauge("server/time_dilation/completed_tps", SStime_track.measured_tps, METRICS_CAT_SERVER, "time_dilation", "ticks/s")
	M.gauge("server/time_dilation/clock_drift", SStime_track.clock_drift, METRICS_CAT_SERVER, "time_dilation", "%")
	M.gauge("server/time_dilation/current", SStime_track.time_dilation_current, METRICS_CAT_SERVER, "time_dilation", "%")
	M.gauge("server/time_dilation/avg", SStime_track.time_dilation_avg, METRICS_CAT_SERVER, "time_dilation", "%")
