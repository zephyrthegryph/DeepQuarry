SYSTEM_DEF(ticker)
	name = "Ticker"
	phase = KERNEL_PHASE_K
	latency_class = LATENCY_L0
	init_stage = INITSTAGE_MAIN
	wait = 1 SECOND
	periodic_runlevels = RUNLEVEL_LOBBY | RUNLEVEL_SETUP | RUNLEVEL_GAME

	/// state of current round (used by process()) Use the defines GAME_STATE_* !
	var/current_state = GAME_STATE_STARTUP as num
	/// How many times the lobby windows were pushed (a state change or an immediate-start change); tests read it.
	var/lobby_refreshes = 0 as num
	/// Boolean to track if round should be forcibly ended next ticker tick.
	/// Set by admin intervention ([ADMIN_FORCE_END_ROUND])
	/// or a "round-ending" event, like summoning Nar'Sie, a blob victory, the nuke going off, etc. ([FORCE_END_ROUND])
	var/force_ending = END_ROUND_AS_NORMAL as num
	/// If TRUE, there is no lobby phase, the game starts immediately.
	var/start_immediately = FALSE as num
	/// The lobby was told the round waits for the map's first draws (once).
	var/draws_wait_announced = FALSE as num
	/// Boolean to track and check if our subsystem setup is done.
	var/setup_done = FALSE as num

	var/datum/game_mode/mode = null

	var/list/datum/mind/minds = list() //The characters in the game. Used for objective tracking.

	var/delay_end = FALSE as num //if set true, the round will not restart on it's own
	var/admin_delay_notice = "" as text //a message to display to anyone who tries to restart the world after a delay
	var/ready_for_reboot = FALSE as num //all roundend preparation done with, all that's left is reboot

	var/tipped = FALSE as num //Did we broadcast the tip of the day yet?

	/// The stage setup() is in, and when it began (setup_stage()).
	var/setup_stage_name as text|null
	var/setup_stage_at = 0 as num

	var/timeLeft as num|null //pregame timer
	COOLDOWN_DECLARE(start_at)


	/// Num of players, used for pregame stats on statpanel
	var/totalPlayers = 0 as num
	/// Num of ready players, used for pregame stats on statpanel (only viewable by admins)
	var/totalPlayersReady = 0 as num
	/// Num of ready admins, used for pregame stats on statpanel (only viewable by admins)
	var/total_admins_ready = 0 as num

	var/list/queued_players = list() /* used for join queues when the server exceeds the hard population cap */ //: list(/mob/new_player)


	var/roundend_check_paused = FALSE as num

	var/round_start_time = 0 as num
	/// The /datum/round_start_call rows OnRoundstart() queued before the round began.
	var/list/round_start_events //: list(/datum/round_start_call)
	var/end_state = "undefined" as text

	/// People who have been commended and will receive a heart
	var/list/hearts //: list(text|num|/datum)



	/// ### LEGACY VARS ###
	/// Default time to wait before rebooting in desiseconds.
	var/const/restart_timeout = 4 MINUTES
	/// Track where we are ending game/round
	var/end_game_state = END_GAME_NOT_OVER as num
	/// Time remaining until restart in desiseconds
	var/restart_timeleft as num|null
	/// world.time of last restart warning.
	var/last_restart_notify = 0 as num

/// Time left until a scheduled reboot; announce_countdown() counts it down while it is above zero.
/datum/system/ticker/var/tmp/reboot_countdown_left = 0 as num

/// Sets the time left and arms (or, at zero, cancels) the countdown's next announcement.
/datum/system/ticker/proc/set_reboot_countdown_left(value as num) as null
	reboot_countdown_left = value
	tracked_changed(src, nameof(reboot_countdown_left))
	if(value > 0)
		after(src, reboot_countdown_delay(), PROC_REF(announce_countdown), key = "reboot_countdown")
	else
		cancel_after(src, "reboot_countdown")

/datum/system/ticker/initialize()
	lifecycle_decls_init(src) // a non-atom has no materialize
	// A human's first medical step consults these world-wide tables.
	// Populate the existing caches before opening admission. Match the
	// exclusions in check_chem_conditions() for generated strains.
	var/started = TICK_USAGE_REAL
	var/list/triggers /*: list(/datum/affliction_trigger) */ = affliction_triggers_registry()
	var/list/effects = GLOBAL_TABLE_GET(medical_effect_registry)
	var/registry_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)
	var/prototypes = 0
	for(var/T /*: path /datum/affliction */ in subtypesof(/datum/affliction))
		if(!ispath(T, /datum/affliction/contagion))
			proto_of(T)
			prototypes++
	log_world("LIFE_PREP: [length(triggers)] triggers and [length(effects)] effects in [round(registry_ms, 0.1)] ms, [prototypes] prototypes in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started) - registry_ms, 0.1)] ms")
	COOLDOWN_START(src, start_at, (CONFIG_GET_NUMBER(lobby_countdown) * 10))

/// The round state machine runs every `wait` (phase K).
/datum/system/ticker/reactions()
	. = ..()
	. += work_every(1 SECOND, PROC_REF(round_step), when_proc = PROC_REF(work_ready), phase = KERNEL_PHASE_K, lane = LANE_SIMULATION)

/datum/system/ticker/proc/round_step(dt as num) as null
	switch(current_state)
		if(GAME_STATE_STARTUP)
			COOLDOWN_START(src, start_at, (CONFIG_GET_NUMBER(lobby_countdown) * 10))
			for(var/client/C in GLOB.clients)
				window_flash(C, ignorepref = TRUE) //let them know lobby has opened up.
			to_chat(world, span_boldnotice("Welcome to [station_name()]!"))
			for(var/channel_tag in CONFIG_GET(str_list/channel_announce_new_game))
				send2chat(new /datum/tgs_message_content("New round starting on [using_map.full_name] ([using_map.name])!"), channel_tag)
			set_current_state(GAME_STATE_PREGAME)

			round_step(0)
		if(GAME_STATE_PREGAME)
			//lobby stats for statpanels
			if(isnull(timeLeft))
				timeLeft = max(0,start_at - world.time)
				to_chat(world, span_notice("Round starting in [round(timeLeft / 10)] Seconds!"))
			totalPlayers = REGISTRY_COUNT(REGISTRY_NEW_PLAYERS)
			totalPlayersReady = 0
			total_admins_ready = 0
			for(var/mob/new_player/player as anything in REGISTRY_MEMBERS(REGISTRY_NEW_PLAYERS))
				if(player.ready == PLAYER_READY_TO_PLAY)
					++totalPlayersReady
					if(admin_can(player.client, 0))
						++total_admins_ready

			if(start_immediately)
				timeLeft = 0

			//countdown
			if(timeLeft < 0)
				return

			// Do not count down the time, if the game start is delayed
			if(GLOB.round_progressing && dt > 0)
				// A negative value explicitly suspends the timer. Keep an expired
				// countdown at zero so the map readiness gate is retried next tick.
				timeLeft = max(0, timeLeft - wait)

			if(timeLeft <= 0 && round_start_blocked())
				return
			if(timeLeft <= 0)
				set_current_state(GAME_STATE_SETTING_UP)
				SSadmin_verbs.refresh_round_verbs()
				Kernel.SetRunLevel(RUNLEVEL_SETUP)
				if(start_immediately)
					round_step(0)

		if(GAME_STATE_SETTING_UP)
			if(!setup())
				//setup failed
				set_current_state(GAME_STATE_STARTUP)
				SSadmin_verbs.refresh_round_verbs()
				COOLDOWN_START(src, start_at, (CONFIG_GET_NUMBER(lobby_countdown) * 10))
				timeLeft = null
				Kernel.SetRunLevel(RUNLEVEL_LOBBY)

		if(GAME_STATE_PLAYING)
			// The mode's own periodic work (latespawn, meteor waves) runs as the mode's every()
			// (mode_step), armed by mode_running when the round starts (setup()).
			if(mode.explosion_in_progress)
				return // wait until explosion is done.

			if(force_ending)
				set_current_state(GAME_STATE_FINISHED)
				mode.set_mode_running(FALSE)
				declare_completion(force_ending)
				Kernel.SetRunLevel(RUNLEVEL_POSTGAME)
			else
				// Calculate if game and/or mode are finished (Complicated by the continuous_rounds config option)
				var/game_finished = FALSE
				var/mode_finished = FALSE
				if (CONFIG_GET(flag/continuous_rounds)) // Game keeps going after mode ends.
					game_finished = (SSemergency_shuttle.returned() || mode.station_was_nuked)
					mode_finished = ((end_game_state >= END_GAME_MODE_FINISHED) || mode.check_finished()) // Short circuit if already finished.
				else // Game ends when mode does
					game_finished = (mode.check_finished() || (SSemergency_shuttle.returned() && SSemergency_shuttle.is_evacuation())) || GLOB.universe_has_ended
					mode_finished = game_finished

				if(game_finished && mode_finished)
					end_game_state = END_GAME_READY_TO_END
					set_current_state(GAME_STATE_FINISHED)
					mode.set_mode_running(FALSE)
					Kernel.SetRunLevel(RUNLEVEL_POSTGAME)
					declare_completion() // its SQL and TGS chat run off-thread (io_job, send2chat)
				else if (mode_finished && (end_game_state < END_GAME_MODE_FINISHED))
					end_game_state = END_GAME_MODE_FINISHED // Only do this cleanup once!
					mode.cleanup()
					//call a transfer shuttle vote
					to_chat(world, span_boldannounce("The round has ended!"))
					SSvote.start_vote(new /datum/vote/crew_transfer)

		// FIXME: IMPROVE THIS LATER!
		if(GAME_STATE_FINISHED)
			post_game_tick()

			if (ELAPSED(src, last_restart_notify, CLOCK_WORLD) >= 1 MINUTE && !delay_end)
				to_chat(world, span_boldannounce("Restarting in [round(restart_timeleft/600, 1)] minute\s."))
				STAMP(src, last_restart_notify, CLOCK_WORLD)

/datum/system/ticker/proc/setup() as num
	to_chat(world, span_boldannounce("Starting game..."))
	var/init_start = world.timeofday
#ifdef BENCHMARK
	benchmark_rust_mark("ticker: setup start")
#endif

	CHECK_TICK
	setup_stage("choose the game mode")
	setup_choose_gamemode()
	// TODO

	CHECK_TICK
	setup_stage("economy")
	setup_economy()
	setup_stage("create the characters")
	create_characters() //Create player characters
	setup_stage("collect the minds")
	collect_minds()
	setup_stage("equip the characters")
	equip_characters()

	setup_stage("round start events")
	for(var/datum/round_start_call/row as anything in round_start_events)
		round_start_fire(row)
	rel_clear(src, nameof(round_start_events))

	//otherwise round_start_time would be 0 for the signals
	STAMP(src, round_start_time, CLOCK_WORLD)
	GLOB.round_start_time = REALTIMEOFDAY
	SSserver_metrics.round_started()

	// Spawn randomized items
	setup_stage("multi point items")
	spawn_multi_point_items()
	setup_stage("AI cores, docking codes, solars")

	// Place empty AI cores once we know who is playing AI
	for(var/obj/effect/landmark/start/S in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		if(S.name != JOB_AI)
			continue
		if(locate_within(S.loc, /mob/living))
			continue
		registry_join(REGISTRY_EMPTY_AI_CORES, new /obj/structure/AIcore/deactivated(get_turf(S)))

	// Final init, these things need round to start for their info to be ready
	for(var/obj/item/paper/dockingcodes/dcp as anything in REGISTRY_MEMBERS(REGISTRY_DOCKING_CODE_PAPERS))
		dcp.populate_info()
	for(var/obj/machinery/power/solar_control/SC as anything in REGISTRY_MEMBERS(REGISTRY_SOLAR_CONTROLS))
		SC.auto_start()

	setup_stage(null)
	log_world("Game start took [(world.timeofday - init_start)/10]s")
	SSdbcore.SetRoundStart() // an io_job write; returns at once

	to_chat(world, span_notice(span_bold("Welcome to [station_name()], enjoy your stay!")))
	play_simple_announcement(world, ANNOUNCER_MSG_ROUND_START)

	set_current_state(GAME_STATE_PLAYING)
	mode.set_mode_running(TRUE)
	Kernel.SetRunLevel(RUNLEVEL_GAME)

	//Holiday Round-start stuff	~Carn
	Holiday_Game_Start()

	// TODO END

	PostSetup()
#ifdef BENCHMARK
	benchmark_rust_mark("ticker: setup done")
	benchmark_mark_seconds(14)
#endif

	return TRUE

/// The stage of setup() that begins now (null: setup is over): the one before it is closed and its real time logged, so a round start that holds the
/// server (82 s on 2026-11-13, most of it five logins of one player) names where. Real time, not tick usage: a stage can run over several ticks.
/datum/system/ticker/proc/setup_stage(stage as text) as null
	if(setup_stage_name)
		log_world("ROUND_SETUP: [setup_stage_name] took [round((REALTIMEOFDAY - setup_stage_at) / 10, 0.1)] s")
	setup_stage_name = stage
	setup_stage_at = REALTIMEOFDAY

/datum/system/ticker/proc/PostSetup() as null
	mode.post_setup()
	// TODO

	var/list/adm = get_admin_counts()
	var/list/allmins = adm["present"]
	send2adminchat("Server", "Round [GLOB.round_id ? "#[GLOB.round_id]" : ""] has started[length(allmins) ? ".":" with no active admins online!"]")

	setup_done = TRUE
	// TODO START

	// TODO END
	for(var/obj/effect/landmark/start/S in REGISTRY_MEMBERS(REGISTRY_LANDMARKS))
		//Deleting Startpoints but we need the ai point to AI-ize people later
		if (S.name != "AI")
			spent(S)

	if(CONFIG_GET(flag/sql_enabled))
		statistic_cycle() // Polls population totals regularly and stores them in an SQL DB -- TLE

//These callbacks will fire after roundstart key transfer
/// Runs `handler` at the start of the round, as after(owner, delay, handler, with = with) does from then on: a PROC_REF on `owner`, or a
/// GLOBAL_PROC_REF (owner null) called with `with`. Already started: it is scheduled at once.
/datum/system/ticker/proc/OnRoundstart(datum/owner, handler /*: /proc|text */, list/with /*: list(num) */ = null, delay = 0 as num) as null
	PROC_SLOT(handler)
	var/datum/round_start_call/row = new(owner, handler, with, delay)
	if(!HasRoundStarted())
		rel_add(src, nameof(round_start_events), row)
	else
		round_start_fire(row)

/datum/system/ticker/proc/round_start_fire(datum/round_start_call/row) as null
	var/datum/owner = row.owner
	if(row.owned && !owner)
		return
	after(owner, row.delay, row.handler, with = row.with)

/// One OnRoundstart() call waiting for the round to start. `handler` is a proc-ref slot field (New()'s slot).
/datum/round_start_call
	var/datum/owner
	/// TRUE when the call was given an owner: a gone owner drops it.
	var/owned = FALSE as num
	var/handler //: text|/proc|null
	var/list/with //: list(/datum|text|path|num|list(json))
	var/delay = 0 as num

CAPABILITIES(/datum/round_start_call)
	ref_one(nameof(owner))

/datum/round_start_call/New(datum/owner, handler /*: /proc|text */, list/with /*: list(/datum|text|path|num|list(json)) */, delay = 0 as num)
	PROC_SLOT(handler)
	owned = !isnull(owner)
	if(owner)
		rel_set(src, nameof(owner), owner)
	src.handler = handler
	src.with = with
	src.delay = delay

// Formerly the first half of setup() - The part that chooses the game mode.
// Returns 0 if failed to pick a mode, otherwise 1
/datum/system/ticker/proc/setup_choose_gamemode() as num
	rel_set(src, nameof(mode), config.pick_mode(GLOB.master_mode))

	if(!src.mode)
		to_chat(world, span_boldannounce("Serious error in mode setup! Reverting to pregame lobby.")) //Uses setup instead of set up due to computational context.
		return 0

	SSjob.reset_occupations()
	src.mode.create_antagonists()
	src.mode.pre_setup()
	SSjob.divide_occupations() // Apparently important for new antagonist system to register specific job antags properly.

	if(!src.mode.can_start())
		to_chat(world, span_filter_system(span_bold("Unable to start [mode.name].") + " Not enough players readied, [CONFIG_GET(keyed_list/player_requirements)[mode.config_tag]] players needed. Reverting to pregame lobby."))
		mode.fail_setup()
		rel_clear(src, nameof(mode))
		SSjob.reset_occupations()
		return 0

	src.mode.announce()
	return 1

// Called during GAME_STATE_FINISHED (RUNLEVEL_POSTGAME)
/datum/system/ticker/proc/post_game_tick() as null
	switch(end_game_state)
		if(END_GAME_READY_TO_END)
			callHook("roundend") // TODO, remove all hooks that use this in favor of global signal

			if (mode.station_was_nuked)
				feedback_set_details("end_proper", "nuke")
				restart_timeleft = 1 MINUTE // No point waiting five minutes if everyone's dead.
				if(!delay_end)
					to_chat(world, span_boldannounce("Rebooting due to destruction of [station_name()] in [round(restart_timeleft/600)] minute\s."))
					STAMP(src, last_restart_notify, CLOCK_WORLD)
			else
				feedback_set_details("end_proper", "proper completion")
				restart_timeleft = restart_timeout

			if(GLOB.blackbox)
				GLOB.blackbox.save_all_data_to_sql()	// TODO - Blackbox or statistics subsystem

			end_game_state = END_GAME_ENDING
			return

/datum/system/ticker/proc/create_characters() as null
	for(var/mob/new_player/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(player && player.ready && player.mind?.assigned_role)
			var/datum/job/J = SSjob.get_job(player.mind.assigned_role)

			// Ask their new_player mob to spawn them
			if(!player.spawn_checks_vr(player.mind.assigned_role))
				var/datum/job/job_datum = SSjob.get_job(J.title)
				job_datum.set_current_positions(job_datum.current_positions - 1)
				player.mind.set_assigned_role(null)
				continue

			// Snowflakey AI treatment
			if(J?.mob_type & JOB_SILICON_AI)
				player.close_spawn_windows()
				player.AIize(move = TRUE)
				continue

			var/mob/living/carbon/human/new_char = player.create_character()

			// Created their playable character, delete their /mob/new_player
			if(new_char)
				replaced_by(player, new_char)
				if(new_char.client)
					new_char.client.init_verbs()

			// If they're a carbon, they can get manifested
			if(J?.mob_type & JOB_CARBON)
				GLOB.data_core.manifest_inject(new_char)
		CHECK_TICK

/datum/system/ticker/proc/collect_minds() as null
	for(var/mob/living/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(player.mind)
			rel_add(src, nameof(minds), player.mind)
		CHECK_TICK

/datum/system/ticker/proc/equip_characters() as null
	var/captainless=1
	for(var/mob/living/carbon/human/player in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
		if(player && player.mind && player.mind.assigned_role)
			if(player.mind.assigned_role == JOB_SITE_MANAGER)
				captainless=0
			if(!SSantag.player_is_antag(player.mind, only_offstation_roles = 1))
				SSjob.equip_rank(player, player.mind.assigned_role, 0)
				UpdateFactionList(player)
				// equip_custom_items(player) // Removal
				// player.apply_traits() // Removal
		// ition Start
		if(player.client)
			if(player.client.prefs.read_preference(/datum/preference/toggle/human/auto_backup_implant)) // migrated pref
				var/obj/item/implant/backup/imp = new(src)

				if(imp.handle_implant(player,hud_of(player)?.zone_sel?.selecting))
					imp.post_implant(player)
		// ition End
		CHECK_TICK
	if(captainless)
		for(var/mob/M in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
			if(!isnewplayer(M))
				to_chat(M, span_notice("Site Management is not forced on anyone."))

///Whether the game has started, including roundend.
/datum/system/ticker/proc/HasRoundStarted() as num
	return current_state >= GAME_STATE_PLAYING

///Whether the game is currently in progress, excluding roundend
/datum/system/ticker/proc/IsRoundInProgress() as num
	return current_state == GAME_STATE_PLAYING

///Whether the game is currently in progress, excluding roundend
/datum/system/ticker/proc/IsPostgame() as num
	return current_state == GAME_STATE_FINISHED

/// Puts the Master's run level back where the round state says it is (a recreated Master starts at the lobby's).
/datum/system/ticker/proc/restore_runlevel() as null
	if (Kernel)
		switch (current_state)
			if(GAME_STATE_SETTING_UP)
				Kernel.SetRunLevel(RUNLEVEL_SETUP)
			if(GAME_STATE_PLAYING)
				Kernel.SetRunLevel(RUNLEVEL_GAME)
			if(GAME_STATE_FINISHED)
				Kernel.SetRunLevel(RUNLEVEL_POSTGAME)

/datum/system/ticker/proc/Reboot(reason as text, end_string as text, delay as num, client/admin) as null
	if(admin && !admin_require(admin, R_SERVER, "ticker.reboot"))
		return

	if(!delay)
		delay = CONFIG_GET(number/round_end_countdown) SECONDS
		if(delay >= 60 SECONDS)
			set_reboot_countdown_left(delay)

	var/skip_delay = admin_can(admin, null)
	if(delay_end && !skip_delay)
		to_chat(world, span_boldannounce("An admin has delayed the round end."))
		return

	to_chat(world, span_boldannounce("Rebooting World in [DisplayTimeText(delay)]. [reason]"))

	after(src, delay, PROC_REF(reboot_callback), key = "reboot_timer", with = list(reason, end_string))

/// The wait before the next countdown step: a minute, or what is left of the last one.
/datum/system/ticker/proc/reboot_countdown_delay() as num
	return min(60 SECONDS, reboot_countdown_left)

/// One countdown step (re-armed by set_reboot_countdown_left() while time is left).
/datum/system/ticker/proc/announce_countdown() as null
	var/remaining_time = reboot_countdown_left - reboot_countdown_delay()
	if(remaining_time > 0)
		set_reboot_countdown_left(remaining_time)
		if(remaining_time > 60 SECONDS)
			to_chat(world, span_boldannounce("Rebooting World in [DisplayTimeText(remaining_time)]."))
		return
	set_reboot_countdown_left(0)
	if(!delay_end)
		to_chat(world, span_boldannounce("Rebooting World."))

/datum/system/ticker/proc/reboot_callback(reason as text, end_string as text) as null
	if(end_string)
		end_state = end_string

	log_game(span_boldannounce("Rebooting World. [reason]"))

	world.Reboot()

/**
 * Deletes the current reboot timer and nulls the var
 *
 * Arguments:
 * * user - the user that cancelled the reboot, may be null
 */
/datum/system/ticker/proc/cancel_reboot(mob/user) as num
	if(!after_pending(src, "reboot_timer"))
		to_chat(user, span_warning("There is no pending reboot!"))
		return FALSE
	to_chat(world, span_boldannounce("An admin has delayed the round end."))
	cancel_after(src, "reboot_timer")
	set_reboot_countdown_left(0)
	return TRUE

/**
 * Helper proc that delays the roundend for us.
 * This proc will trigger a reboot if the delay is 'toggled off'.
 * Use with care.
 */
/datum/system/ticker/proc/toggle_delay() as null
	delay_end = !delay_end

	set_reboot_countdown_left(0)
	if(after_pending(src, "reboot_timer"))
		cancel_after(src, "reboot_timer")
	else
		Reboot("World reboot after administrative delay.")

CAPABILITIES(/datum/system/ticker)
	ref_one(nameof(mode))
	ref_many(nameof(minds), /datum/mind)
	owns_many(nameof(round_start_events), /datum/round_start_call)

/// Why the round may not start yet (null: it may): the map's deferred first draws are still being made (boot_draws_pending()).
/datum/system/ticker/proc/round_start_blocked() as text
	if(boot_draws_pending())
		if(!draws_wait_announced)
			draws_wait_announced = TRUE
			to_chat(world, span_notice("Finishing the map before the round starts..."))
		return "the map is still being drawn"
	return null
